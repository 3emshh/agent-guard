//! Getters, events, TTL and isolation: T35-T38.

use soroban_sdk::{
    testutils::storage::Persistent as _, testutils::Events as _, Address, Event, Map,
};

use super::*;
use crate::{
    RecipientAdded, RecipientGuardError as E, RecipientGuardInstalled, RecipientGuardUninstalled,
    RecipientRemoved, RecipientStatus, DAY_IN_LEDGERS, TTL_EXTEND_TO, TTL_THRESHOLD,
};

// ---------- T35: status over time ----------

#[test]
fn t35_status_over_time() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&y)]);
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::NotListed
    );

    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    let n = START + DELAY;
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Pending(n)
    );

    s.set_ledger(n - 1);
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Pending(n)
    );
    s.set_ledger(n);
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Active
    );

    let mut expected = Map::new(&s.env);
    expected.set(plain(&y), START);
    expected.set(plain(&x), n);
    assert_eq!(s.client.get_recipients(&s.account, &RULE), expected);
    assert_eq!(s.client.get_delay_ledgers(&s.account, &RULE), DELAY);
}

#[test]
fn t35_getters_without_install_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    assert_contract_err(
        s.client.try_get_recipients(&s.account, &RULE),
        E::NotInstalled,
    );
    assert_contract_err(
        s.client
            .try_get_recipient_status(&s.account, &RULE, &plain(&x)),
        E::NotInstalled,
    );
    assert_contract_err(
        s.client.try_get_delay_ledgers(&s.account, &RULE),
        E::NotInstalled,
    );
}

// ---------- T36: events ----------

#[test]
fn t36_install_event() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_eq!(
        s.env.events().all(),
        [RecipientGuardInstalled {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            delay_ledgers: DELAY,
            recipients: Vec::from_slice(&s.env, &[plain(&x)]),
        }
        .to_xdr(&s.env, &s.policy)]
    );
}

#[test]
fn t36_uninstall_event() {
    let s = setup();
    s.install(RULE, &[]);
    s.client.uninstall(&s.rule(RULE), &s.account);
    assert_eq!(
        s.env.events().all(),
        [RecipientGuardUninstalled {
            smart_account: s.account.clone(),
            context_rule_id: RULE
        }
        .to_xdr(&s.env, &s.policy)]
    );
}

#[test]
fn t36_add_event() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.env.events().all(),
        [RecipientAdded {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            recipient: plain(&x),
            active_from: START + DELAY,
        }
        .to_xdr(&s.env, &s.policy)]
    );
}

#[test]
fn t36_remove_event() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.env.events().all(),
        [RecipientRemoved {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            recipient: plain(&x),
            previous_status: RecipientStatus::Active,
        }
        .to_xdr(&s.env, &s.policy)]
    );
}

#[test]
fn t36_enforce_emits_no_event() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 10));
    assert_eq!(
        s.env.events().all(),
        std::vec::Vec::<soroban_sdk::xdr::ContractEvent>::new()
    );
}

#[test]
fn t36_failed_call_emits_no_event() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &plain(&x)),
        E::RecipientAlreadyListed,
    );
    assert_eq!(
        s.env.events().all(),
        std::vec::Vec::<soroban_sdk::xdr::ContractEvent>::new()
    );
}

// ---------- T37: TTL ----------

fn ttl(s: &Setup) -> u32 {
    let key = s.key(&s.account, RULE);
    s.env
        .as_contract(&s.policy, || s.env.storage().persistent().get_ttl(&key))
}

// Only successful calls are checked: a failing call is rolled back, TTL bump included.
#[test]
fn t37_ttl_extended_by_enforce_and_management() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_eq!(ttl(&s), TTL_EXTEND_TO);

    // Two days later the remaining TTL (28 days) is below the threshold.
    s.set_ledger(START + 2 * DAY_IN_LEDGERS);
    assert!(ttl(&s) < TTL_THRESHOLD);
    s.enforce(RULE, &s.transfer(&x, 10));
    assert_eq!(ttl(&s), TTL_EXTEND_TO);

    s.set_ledger(START + 4 * DAY_IN_LEDGERS);
    s.client.add_recipient(&s.account, &RULE, &plain(&y));
    assert_eq!(ttl(&s), TTL_EXTEND_TO);

    s.set_ledger(START + 6 * DAY_IN_LEDGERS);
    s.client.remove_recipient(&s.account, &RULE, &plain(&y));
    assert_eq!(ttl(&s), TTL_EXTEND_TO);
}

// SPEC §3.6 and §4: every read extends the TTL, the getters included.
#[test]
fn t37_ttl_extended_by_getters() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);

    s.set_ledger(START + 2 * DAY_IN_LEDGERS);
    assert!(ttl(&s) < TTL_THRESHOLD);
    s.client.get_recipients(&s.account, &RULE);
    assert_eq!(ttl(&s), TTL_EXTEND_TO);

    s.set_ledger(START + 4 * DAY_IN_LEDGERS);
    assert!(ttl(&s) < TTL_THRESHOLD);
    s.client.get_recipient_status(&s.account, &RULE, &plain(&x));
    assert_eq!(ttl(&s), TTL_EXTEND_TO);

    s.set_ledger(START + 6 * DAY_IN_LEDGERS);
    assert!(ttl(&s) < TTL_THRESHOLD);
    s.client.get_delay_ledgers(&s.account, &RULE);
    assert_eq!(ttl(&s), TTL_EXTEND_TO);
}

#[test]
fn t37_expired_entry_keeps_list() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 10));

    // Past live_until without any use. The SDK 28 test env does not archive: it
    // returns the old value, like the network after automatic restore (SPEC §4).
    s.set_ledger(START + TTL_EXTEND_TO + 1);

    let mut expected = Map::new(&s.env);
    expected.set(plain(&x), START);
    assert_eq!(s.client.get_recipients(&s.account, &RULE), expected);
    assert_eq!(s.client.get_delay_ledgers(&s.account, &RULE), DELAY);
    s.enforce(RULE, &s.transfer(&x, 10));
    // Never reads as empty or not installed.
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&y, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T38: uninstall leaves others intact ----------

#[test]
fn t38_uninstall_leaves_others_intact() {
    let s = setup();
    let x = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    s.install(1, &[plain(&x)]);
    s.install(2, &[plain(&x)]);
    s.install_for(&b, 1, DELAY, &[plain(&x)]);

    s.client.uninstall(&s.rule(1), &s.account);

    s.enforce(2, &s.transfer(&x, 10));
    let ctx = transfer_ctx(&s.env, &s.token, &b, &x, 10);
    s.client.enforce(&ctx, &s.signers(), &s.rule(1), &b);
}
