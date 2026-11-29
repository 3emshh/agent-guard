//! Layer U (unit) tests from SPEC.md §6. The policy contract is called
//! directly; the smart account is a plain test address. Layer I (real
//! `__check_auth`) comes in a later step.

extern crate std;

use core::fmt::Debug;

use soroban_sdk::{
    auth::{Context, ContractContext},
    testutils::{Address as _, Ledger, MockAuth, MockAuthInvoke, MuxedAddress as _},
    vec,
    xdr::{ScErrorCode, ScErrorType},
    Address, Bytes, Env, Error, IntoVal, MuxedAddress, String, Symbol, Val, Vec,
};
use stellar_accounts::smart_account::{ContextRule, ContextRuleType, Signer};

use crate::{
    Recipient, RecipientGuard, RecipientGuardClient, RecipientGuardError, RecipientGuardParams,
    RecipientGuardStorageKey,
};

mod enforce;
mod install;
mod manage;
mod misc;

/// Start ledger, high enough that `active_from - 1` stays meaningful.
pub const START: u32 = 1_000;
/// Default `delay_ledgers` in tests.
pub const DELAY: u32 = 100;
/// Default context rule id.
pub const RULE: u32 = 1;

pub struct Setup {
    pub env: Env,
    pub client: RecipientGuardClient<'static>,
    /// Address of the recipient-guard policy contract.
    pub policy: Address,
    /// The smart account (plain address in layer U).
    pub account: Address,
    /// The token of the `CallContract(token)` rule.
    pub token: Address,
    /// ed25519 verifier contract of the `External` signers (plain address in layer U).
    pub verifier: Address,
    /// The agent signer: `External` ed25519, as SPEC §2 integrator requirement 3 demands.
    pub agent: Signer,
}

/// Setup for tests where authorization is NOT the subject.
pub fn setup() -> Setup {
    let s = setup_strict();
    // Auth is not under test here; tests that check auth use `setup_strict`.
    s.env.mock_all_auths();
    s
}

/// Setup without any auth mocking; tests must call `mock_auth` themselves.
pub fn setup_strict() -> Setup {
    let env = Env::default();
    env.ledger().set_sequence_number(START);
    let policy = env.register(RecipientGuard, ());
    let client = RecipientGuardClient::new(&env, &policy);
    let verifier = Address::generate(&env);
    Setup {
        account: Address::generate(&env),
        token: Address::generate(&env),
        agent: ed25519_signer(&env, &verifier, 1),
        verifier,
        client,
        policy,
        env,
    }
}

impl Setup {
    /// `CallContract(token)` rule with the agent as only signer.
    pub fn rule(&self, id: u32) -> ContextRule {
        self.rule_of_type(id, ContextRuleType::CallContract(self.token.clone()))
    }

    pub fn rule_of_type(&self, id: u32, context_type: ContextRuleType) -> ContextRule {
        ContextRule {
            id,
            context_type,
            name: String::from_str(&self.env, "agent"),
            signers: vec![&self.env, self.agent.clone()],
            signer_ids: vec![&self.env, 0],
            policies: vec![&self.env, self.policy.clone()],
            policy_ids: vec![&self.env, 0],
            valid_until: None,
        }
    }

    /// The authenticated signers as the account passes them: just the agent.
    pub fn signers(&self) -> Vec<Signer> {
        vec![&self.env, self.agent.clone()]
    }

    /// Another `External` ed25519 signer on the same verifier.
    pub fn ed25519(&self, seed: u8) -> Signer {
        ed25519_signer(&self.env, &self.verifier, seed)
    }

    pub fn params(&self, delay_ledgers: u32, recipients: &[Recipient]) -> RecipientGuardParams {
        RecipientGuardParams {
            delay_ledgers,
            recipients: Vec::from_slice(&self.env, recipients),
        }
    }

    /// Install for `self.account` on rule `id` with `DELAY`.
    pub fn install(&self, id: u32, recipients: &[Recipient]) {
        self.install_for(&self.account, id, DELAY, recipients);
    }

    pub fn install_for(&self, account: &Address, id: u32, delay: u32, recipients: &[Recipient]) {
        self.client.install(&self.params(delay, recipients), &self.rule(id), account);
    }

    /// `transfer(account, to, amount)` on the rule's token.
    pub fn transfer(&self, to: impl IntoVal<Env, Val>, amount: i128) -> Context {
        transfer_ctx(&self.env, &self.token, &self.account, to, amount)
    }

    /// Enforce on `self.account` / rule `id` with the agent as signer; panics on error.
    pub fn enforce(&self, id: u32, context: &Context) {
        self.client.enforce(context, &self.signers(), &self.rule(id), &self.account);
    }

    pub fn try_enforce(
        &self,
        id: u32,
        context: &Context,
    ) -> Result<Result<(), soroban_sdk::ConversionError>, Result<Error, soroban_sdk::InvokeError>> {
        self.client.try_enforce(context, &self.signers(), &self.rule(id), &self.account)
    }

    pub fn set_ledger(&self, seq: u32) {
        self.env.ledger().set_sequence_number(seq);
    }

    pub fn key(&self, account: &Address, id: u32) -> RecipientGuardStorageKey {
        RecipientGuardStorageKey::AccountContext(account.clone(), id)
    }

    /// Mock exactly one auth: `who` authorizes `fn_name(args)` on the policy.
    pub fn mock_auth(&self, who: &Address, fn_name: &str, args: Vec<Val>) {
        self.env.mock_auths(&[MockAuth {
            address: who,
            invoke: &MockAuthInvoke {
                contract: &self.policy,
                fn_name,
                args,
                sub_invokes: &[],
            },
        }]);
    }
}

/// A `Context::Contract` exactly as the smart account hands it to `enforce`.
pub fn call_ctx(env: &Env, contract: &Address, fn_name: &str, args: Vec<Val>) -> Context {
    Context::Contract(ContractContext {
        contract: contract.clone(),
        fn_name: Symbol::new(env, fn_name),
        args,
    })
}

pub fn transfer_ctx(
    env: &Env,
    token: &Address,
    from: &Address,
    to: impl IntoVal<Env, Val>,
    amount: i128,
) -> Context {
    call_ctx(
        env,
        token,
        "transfer",
        vec![env, from.into_val(env), to.into_val(env), amount.into_val(env)],
    )
}

/// `External` ed25519 signer. Layer U never verifies a signature, so a fixed
/// 32-byte public key is enough; layer I needs a real key pair.
pub fn ed25519_signer(env: &Env, verifier: &Address, seed: u8) -> Signer {
    Signer::External(verifier.clone(), Bytes::from_array(env, &[seed; 32]))
}

/// Plain (non-muxed) allowlist entry.
pub fn plain(address: &Address) -> Recipient {
    Recipient { address: address.clone(), id: None }
}

pub fn muxed_entry(address: &Address, id: u64) -> Recipient {
    Recipient { address: address.clone(), id: Some(id) }
}

/// A fresh account (G) address; muxing only works on account addresses in SDK 28.
pub fn account_address(env: &Env) -> Address {
    MuxedAddress::generate(env).address()
}

pub fn muxed(address: &Address, id: u64) -> MuxedAddress {
    MuxedAddress::new(address.clone(), id)
}

/// `n` distinct plain recipients.
pub fn recipients(env: &Env, n: u32) -> std::vec::Vec<Recipient> {
    (0..n).map(|_| plain(&Address::generate(env))).collect()
}

/// Assert a `try_*` call failed with exactly this contract error code.
pub fn assert_contract_err<T: Debug, E: Debug>(
    res: Result<T, Result<Error, E>>,
    expected: RecipientGuardError,
) {
    match res {
        Err(Ok(err)) => assert_eq!(err, Error::from(expected), "wrong error"),
        other => panic!("expected {expected:?} ({}), got {other:?}", expected as u32),
    }
}

/// Assert a `try_*` call failed on a missing `require_auth`.
pub fn assert_auth_err<T: Debug, E: Debug>(res: Result<T, Result<Error, E>>) {
    let auth = Error::from_type_and_code(ScErrorType::Auth, ScErrorCode::InvalidAction);
    match res {
        Err(Ok(err)) => assert_eq!(err, auth, "expected auth error"),
        other => panic!("expected auth error, got {other:?}"),
    }
}
