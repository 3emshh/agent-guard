use soroban_sdk::{
    auth::Context, contract, contractimpl, panic_with_error, symbol_short, Address, Env, Map,
    MuxedAddress, TryFromVal, Val, Vec,
};
use stellar_accounts::{
    policies::Policy,
    smart_account::{ContextRule, ContextRuleType, Signer},
};

use crate::{
    errors::RecipientGuardError,
    events::{
        RecipientAdded, RecipientGuardInstalled, RecipientGuardUninstalled, RecipientRemoved,
    },
    types::{
        Recipient, RecipientGuardData, RecipientGuardParams, RecipientGuardStorageKey,
        RecipientStatus, MAX_DELAY_LEDGERS, MAX_RECIPIENTS, TTL_EXTEND_TO, TTL_THRESHOLD,
    },
};

#[contract]
pub struct RecipientGuard;

fn fail(e: &Env, error: RecipientGuardError) -> ! {
    panic_with_error!(e, error)
}

fn key(smart_account: &Address, context_rule_id: u32) -> RecipientGuardStorageKey {
    RecipientGuardStorageKey::AccountContext(smart_account.clone(), context_rule_id)
}

/// Extends the entry and, with the same constants, this contract's own instance and
/// WASM code (SPEC §4): otherwise the shared contract archives even while in daily use.
fn extend_ttl(e: &Env, key: &RecipientGuardStorageKey) {
    e.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
    e.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

/// Reads the entry or fails with `NotInstalled`. Does not extend the TTL:
/// callers do that after their own checks pass (a failing call rolls back anyway).
fn load(e: &Env, key: &RecipientGuardStorageKey) -> RecipientGuardData {
    e.storage()
        .persistent()
        .get(key)
        .unwrap_or_else(|| fail(e, RecipientGuardError::NotInstalled))
}

fn save(e: &Env, key: &RecipientGuardStorageKey, data: &RecipientGuardData) {
    e.storage().persistent().set(key, data);
    extend_ttl(e, key);
}

/// Read for the getters: load and extend the TTL (SPEC §3.6, §4).
fn read(e: &Env, smart_account: &Address, context_rule_id: u32) -> RecipientGuardData {
    let key = key(smart_account, context_rule_id);
    let data = load(e, &key);
    extend_ttl(e, &key);
    data
}

/// Decodes `args[i]` as `T`; a missing or undecodable argument is `NotAllowed`.
fn arg<T: TryFromVal<Env, Val>>(e: &Env, args: &Vec<Val>, i: u32) -> T {
    args.get(i)
        .and_then(|v| T::try_from_val(e, &v).ok())
        .unwrap_or_else(|| fail(e, RecipientGuardError::NotAllowed))
}

fn status(e: &Env, active_from: Option<u32>) -> RecipientStatus {
    match active_from {
        None => RecipientStatus::NotListed,
        Some(n) if e.ledger().sequence() < n => RecipientStatus::Pending(n),
        Some(_) => RecipientStatus::Active,
    }
}

#[contractimpl]
impl Policy for RecipientGuard {
    type AccountParams = RecipientGuardParams;

    fn enforce(
        e: &Env,
        context: Context,
        authenticated_signers: Vec<Signer>,
        context_rule: ContextRule,
        smart_account: Address,
    ) {
        use RecipientGuardError::{
            InvalidAmount, NoSigners, NotAllowed, RecipientNotAllowed, RecipientPending,
        };

        // Checks 1-14 in the exact order of SPEC §3.4; the first failure decides the error.
        smart_account.require_auth(); // 1
        if authenticated_signers.is_empty() {
            fail(e, NoSigners); // 2 (OZ#975)
        }
        let key = key(&smart_account, context_rule.id);
        let data = load(e, &key); // 3
        let ContextRuleType::CallContract(token) = context_rule.context_type else {
            fail(e, NotAllowed) // 4
        };
        let Context::Contract(call) = context else {
            fail(e, NotAllowed) // 5
        };
        if call.contract != token {
            fail(e, NotAllowed); // 5
        }
        if call.fn_name != symbol_short!("transfer") {
            fail(e, NotAllowed); // 6
        }
        let args = call.args;
        if args.len() != 3 {
            fail(e, NotAllowed); // 7
        }
        // `Address`, not `MuxedAddress`: a muxed `from` is not the account itself.
        let from: Address = arg(e, &args, 0); // 8
        if from != smart_account {
            fail(e, NotAllowed); // 8
        }
        let amount: i128 = arg(e, &args, 2); // 9
        if amount <= 0 {
            fail(e, InvalidAmount); // 10
        }
        // `MuxedAddress` accepts both plain and muxed `to` (NOTES §9, §11 B1).
        let to: MuxedAddress = arg(e, &args, 1); // 11
        let recipient = Recipient {
            address: to.address(),
            id: to.id(),
        };
        let Some(active_from) = data.recipients.get(recipient) else {
            fail(e, RecipientNotAllowed) // 12
        };
        if e.ledger().sequence() < active_from {
            fail(e, RecipientPending); // 13
        }
        extend_ttl(e, &key); // 14
    }

    // Concrete type instead of `Self::AccountParams`: the generated client
    // cannot resolve associated types (stellar-accounts policies/mod.rs:165-185).
    fn install(
        e: &Env,
        install_params: RecipientGuardParams,
        context_rule: ContextRule,
        smart_account: Address,
    ) {
        smart_account.require_auth();

        let ContextRuleType::CallContract(target) = context_rule.context_type else {
            fail(e, RecipientGuardError::OnlyCallContractAllowed)
        };
        if target == smart_account || target == e.current_contract_address() {
            fail(e, RecipientGuardError::InvalidRuleTarget);
        }
        let key = key(&smart_account, context_rule.id);
        if e.storage().persistent().has(&key) {
            fail(e, RecipientGuardError::AlreadyInstalled);
        }
        let delay_ledgers = install_params.delay_ledgers;
        if delay_ledgers == 0 || delay_ledgers > MAX_DELAY_LEDGERS {
            fail(e, RecipientGuardError::InvalidDelay);
        }
        // Length first, so the duplicate loop below is bounded by MAX_RECIPIENTS.
        if install_params.recipients.len() > MAX_RECIPIENTS {
            fail(e, RecipientGuardError::TooManyRecipients);
        }
        let now = e.ledger().sequence();
        let mut recipients = Map::new(e);
        // `try_iter`: the SDK decodes Vec elements lazily; `iter()` would trap on a bad one.
        for recipient in install_params.recipients.try_iter() {
            let recipient = recipient.unwrap_or_else(|_| fail(e, RecipientGuardError::NotAllowed));
            if recipients.contains_key(recipient.clone()) {
                fail(e, RecipientGuardError::DuplicateRecipient);
            }
            recipients.set(recipient, now);
        }

        save(
            e,
            &key,
            &RecipientGuardData {
                delay_ledgers,
                recipients,
            },
        );
        RecipientGuardInstalled {
            smart_account,
            context_rule_id: context_rule.id,
            delay_ledgers,
            recipients: install_params.recipients,
        }
        .publish(e);
    }

    fn uninstall(e: &Env, context_rule: ContextRule, smart_account: Address) {
        smart_account.require_auth();

        // Bounded on purpose (SPEC §3.4): one read, one remove, no loop, no external call.
        let key = key(&smart_account, context_rule.id);
        if !e.storage().persistent().has(&key) {
            fail(e, RecipientGuardError::NotInstalled);
        }
        e.storage().persistent().remove(&key);
        RecipientGuardUninstalled {
            smart_account,
            context_rule_id: context_rule.id,
        }
        .publish(e);
    }
}

#[contractimpl]
impl RecipientGuard {
    pub fn add_recipient(
        e: Env,
        smart_account: Address,
        context_rule_id: u32,
        recipient: Recipient,
    ) {
        smart_account.require_auth();

        let key = key(&smart_account, context_rule_id);
        let mut data = load(&e, &key);
        if data.recipients.contains_key(recipient.clone()) {
            fail(&e, RecipientGuardError::RecipientAlreadyListed);
        }
        if data.recipients.len() >= MAX_RECIPIENTS {
            fail(&e, RecipientGuardError::TooManyRecipients);
        }
        let active_from = e
            .ledger()
            .sequence()
            .checked_add(data.delay_ledgers)
            .unwrap_or_else(|| fail(&e, RecipientGuardError::MathOverflow));

        data.recipients.set(recipient.clone(), active_from);
        save(&e, &key, &data);
        RecipientAdded {
            smart_account,
            context_rule_id,
            recipient,
            active_from,
        }
        .publish(&e);
    }

    pub fn remove_recipient(
        e: Env,
        smart_account: Address,
        context_rule_id: u32,
        recipient: Recipient,
    ) {
        smart_account.require_auth();

        let key = key(&smart_account, context_rule_id);
        let mut data = load(&e, &key);
        let Some(active_from) = data.recipients.get(recipient.clone()) else {
            fail(&e, RecipientGuardError::RecipientNotListed)
        };
        let previous_status = status(&e, Some(active_from));

        data.recipients.remove(recipient.clone());
        save(&e, &key, &data);
        RecipientRemoved {
            smart_account,
            context_rule_id,
            recipient,
            previous_status,
        }
        .publish(&e);
    }

    pub fn get_recipients(
        e: Env,
        smart_account: Address,
        context_rule_id: u32,
    ) -> Map<Recipient, u32> {
        read(&e, &smart_account, context_rule_id).recipients
    }

    pub fn get_recipient_status(
        e: Env,
        smart_account: Address,
        context_rule_id: u32,
        recipient: Recipient,
    ) -> RecipientStatus {
        let data = read(&e, &smart_account, context_rule_id);
        status(&e, data.recipients.get(recipient))
    }

    pub fn get_delay_ledgers(e: Env, smart_account: Address, context_rule_id: u32) -> u32 {
        read(&e, &smart_account, context_rule_id).delay_ledgers
    }
}
