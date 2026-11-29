//! Management and lifecycle: T11-T15, T28-T34.

use soroban_sdk::{testutils::Events as _, Address, Event, IntoVal, Map};

use super::*;
use crate::{RecipientGuardError as E, RecipientStatus, MAX_DELAY_LEDGERS, MAX_RECIPIENTS};

/// Strict-mode install for `account` with its own targeted auth.
fn install_with_auth(s: &Setup, account: &Address, recipients: &[Recipient]) {
    let params = s.params(DELAY, recipients);
    let rule = s.rule(RULE);
    s.mock_auth(
        account,
        "install",
        (params.clone(), rule.clone(), account.clone()).into_val(&s.env),
    );
    s.client.install(&params, &rule, account);
}

// ---------- T11: separation in management (auth is the subject) ----------

#[test]
fn t11_account_manages_own_list_allowed() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    install_with_auth(&s, &s.account, &[]);
    s.mock_auth(
        &s.account,
        "add_recipient",
        (s.account.clone(), RULE, plain(&x)).into_val(&s.env),
    );
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Pending(START + DELAY)
    );
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t11_manage_other_account_list_rejected() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    install_with_auth(&s, &b, &[]);
    // Only account A authorizes; the call targets B's list.
    s.mock_auth(
        &s.account,
        "add_recipient",
        (b.clone(), RULE, plain(&x)).into_val(&s.env),
    );
    s.client.add_recipient(&b, &RULE, &plain(&x));
}

// ---------- T12: uninstall ----------

#[test]
fn t12_uninstall_removes_storage() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.uninstall(&s.rule(RULE), &s.account);
    let key = s.key(&s.account, RULE);
    let exists = s
        .env
        .as_contract(&s.policy, || s.env.storage().persistent().has(&key));
    assert!(!exists);
}

#[test]
fn t12_calls_after_uninstall_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.uninstall(&s.rule(RULE), &s.account);
    assert_contract_err(s.try_enforce(RULE, &s.transfer(&x, 10)), E::NotInstalled);
    assert_contract_err(
        s.client.try_get_recipients(&s.account, &RULE),
        E::NotInstalled,
    );
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &plain(&x)),
        E::NotInstalled,
    );
}

#[test]
fn t12_second_uninstall_rejected() {
    let s = setup();
    s.install(RULE, &[]);
    s.client.uninstall(&s.rule(RULE), &s.account);
    assert_contract_err(
        s.client.try_uninstall(&s.rule(RULE), &s.account),
        E::NotInstalled,
    );
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t12_uninstall_without_account_auth_rejected() {
    let s = setup_strict();
    install_with_auth(&s, &s.account, &[]);
    // No auth mocked for `uninstall`.
    s.env.mock_auths(&[]);
    s.client.uninstall(&s.rule(RULE), &s.account);
}

// A `try_` call only sees `Error(Context, InvalidAction)` for an auth failure
// (host narrows it, NOTES §12.8); the exact code is checked in the test above.
#[test]
fn t12_uninstall_without_auth_keeps_storage() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    install_with_auth(&s, &s.account, &[plain(&x)]);
    s.env.mock_auths(&[]);
    assert!(s.client.try_uninstall(&s.rule(RULE), &s.account).is_err());

    let mut expected = Map::new(&s.env);
    expected.set(plain(&x), START);
    assert_eq!(s.client.get_recipients(&s.account, &RULE), expected);
    assert_eq!(s.client.get_delay_ledgers(&s.account, &RULE), DELAY);
}

#[test]
fn t12_uninstall_without_install_rejected() {
    let s = setup();
    assert_contract_err(
        s.client.try_uninstall(&s.rule(RULE), &s.account),
        E::NotInstalled,
    );
}

// ---------- T13: reinstall ----------

#[test]
fn t13_reinstall_start_list_active() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.uninstall(&s.rule(RULE), &s.account);
    s.install(RULE, &[plain(&y)]);
    s.enforce(RULE, &s.transfer(&y, 10));
}

#[test]
fn t13_old_recipients_gone_after_reinstall() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    let z = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.add_recipient(&s.account, &RULE, &plain(&z)); // pending
    s.client.uninstall(&s.rule(RULE), &s.account);
    s.install(RULE, &[plain(&y)]);
    s.set_ledger(START + DELAY); // z's old delay has passed
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientNotAllowed,
    );
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&z, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T14: cancelled (removed while pending) recipient ----------

#[test]
fn t14_remove_pending_recipient_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::NotListed
    );
}

#[test]
fn t14_removed_pending_recipient_rejected_after_delay() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + DELAY);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T15: maximum recipients ----------

#[test]
fn t15_max_recipients_via_start_list_allowed() {
    let s = setup();
    s.install(RULE, &recipients(&s.env, MAX_RECIPIENTS));
    assert_eq!(
        s.client.get_recipients(&s.account, &RULE).len(),
        MAX_RECIPIENTS
    );
}

#[test]
fn t15_max_recipients_via_add_allowed() {
    let s = setup();
    s.install(RULE, &[]);
    for r in recipients(&s.env, MAX_RECIPIENTS) {
        s.client.add_recipient(&s.account, &RULE, &r);
    }
    assert_eq!(
        s.client.get_recipients(&s.account, &RULE).len(),
        MAX_RECIPIENTS
    );
}

#[test]
fn t15_add_beyond_max_rejected() {
    let s = setup();
    s.install(RULE, &recipients(&s.env, MAX_RECIPIENTS));
    let extra = plain(&Address::generate(&s.env));
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &extra),
        E::TooManyRecipients,
    );
}

#[test]
fn t15_start_list_beyond_max_rejected() {
    let s = setup();
    let list = recipients(&s.env, MAX_RECIPIENTS + 1);
    let res = s
        .client
        .try_install(&s.params(DELAY, &list), &s.rule(RULE), &s.account);
    assert_contract_err(res, E::TooManyRecipients);
}

// ---------- T28: add ----------

#[test]
fn t28_add_with_auth_is_pending() {
    // Auth is the subject: targeted mocks.
    let s = setup_strict();
    let x = Address::generate(&s.env);
    install_with_auth(&s, &s.account, &[]);
    s.mock_auth(
        &s.account,
        "add_recipient",
        (s.account.clone(), RULE, plain(&x)).into_val(&s.env),
    );
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Pending(START + DELAY)
    );
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t28_add_without_auth_rejected() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    install_with_auth(&s, &s.account, &[]);
    s.env.mock_auths(&[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
}

#[test]
fn t28_add_pending_recipient_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &plain(&x)),
        E::RecipientAlreadyListed,
    );
}

#[test]
fn t28_add_active_recipient_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &plain(&x)),
        E::RecipientAlreadyListed,
    );
}

// ---------- T29: re-add ----------

#[test]
fn t29_readd_after_remove_restarts_delay() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + 10);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Pending(START + 10 + DELAY)
    );
    s.set_ledger(START + 10 + DELAY);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t29_readd_transfer_before_new_active_from_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x)); // pending
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + 10);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    // The old active_from (START + DELAY) no longer counts.
    s.set_ledger(START + DELAY);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientPending,
    );
}

// ---------- T30: room after removal ----------

#[test]
fn t30_add_after_remove_when_full_allowed() {
    let s = setup();
    let list = recipients(&s.env, MAX_RECIPIENTS);
    s.install(RULE, &list);
    s.client.remove_recipient(&s.account, &RULE, &list[0]);
    let extra = plain(&Address::generate(&s.env));
    s.client.add_recipient(&s.account, &RULE, &extra);
    assert_eq!(
        s.client.get_recipients(&s.account, &RULE).len(),
        MAX_RECIPIENTS
    );
}

#[test]
fn t30_add_when_full_rejected() {
    let s = setup();
    s.install(RULE, &recipients(&s.env, MAX_RECIPIENTS));
    let extra = plain(&Address::generate(&s.env));
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &extra),
        E::TooManyRecipients,
    );
}

// add_recipient step 1 before step 2.
#[test]
fn t30_already_listed_checked_before_full() {
    let s = setup();
    let list = recipients(&s.env, MAX_RECIPIENTS);
    s.install(RULE, &list);
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &list[0]),
        E::RecipientAlreadyListed,
    );
}

// ---------- T31: remove in both states ----------

#[test]
fn t31_remove_active_and_pending_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]); // x active
    s.client.add_recipient(&s.account, &RULE, &plain(&y)); // y pending

    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.env.events().all(),
        [crate::RecipientRemoved {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            recipient: plain(&x),
            previous_status: RecipientStatus::Active,
        }
        .to_xdr(&s.env, &s.policy)]
    );

    s.client.remove_recipient(&s.account, &RULE, &plain(&y));
    assert_eq!(
        s.env.events().all(),
        [crate::RecipientRemoved {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            recipient: plain(&y),
            previous_status: RecipientStatus::Pending(START + DELAY),
        }
        .to_xdr(&s.env, &s.policy)]
    );

    s.set_ledger(START + DELAY);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientNotAllowed,
    );
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&y, 10)),
        E::RecipientNotAllowed,
    );
}

#[test]
fn t31_remove_unknown_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    assert_contract_err(
        s.client.try_remove_recipient(&s.account, &RULE, &plain(&x)),
        E::RecipientNotListed,
    );
}

#[test]
fn t31_remove_twice_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    assert_contract_err(
        s.client.try_remove_recipient(&s.account, &RULE, &plain(&x)),
        E::RecipientNotListed,
    );
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t31_remove_without_auth_rejected() {
    // Auth is the subject: no mock for remove_recipient.
    let s = setup_strict();
    let x = Address::generate(&s.env);
    install_with_auth(&s, &s.account, &[plain(&x)]);
    s.env.mock_auths(&[]);
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
}

// ---------- T32: remove around active_from ----------

#[test]
fn t32_remove_one_ledger_before_active_from_is_pending() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + DELAY - 1);
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.env.events().all(),
        [crate::RecipientRemoved {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            recipient: plain(&x),
            previous_status: RecipientStatus::Pending(START + DELAY),
        }
        .to_xdr(&s.env, &s.policy)]
    );
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientNotAllowed,
    );
}

#[test]
fn t32_remove_on_active_from_is_active() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + DELAY);
    s.client.remove_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.env.events().all(),
        [crate::RecipientRemoved {
            smart_account: s.account.clone(),
            context_rule_id: RULE,
            recipient: plain(&x),
            previous_status: RecipientStatus::Active,
        }
        .to_xdr(&s.env, &s.policy)]
    );
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T33: management without install ----------

#[test]
fn t33_add_without_install_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &plain(&x)),
        E::NotInstalled,
    );
}

#[test]
fn t33_remove_without_install_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    assert_contract_err(
        s.client.try_remove_recipient(&s.account, &RULE, &plain(&x)),
        E::NotInstalled,
    );
}

// Authorization before the installed check: no auth and no install gives the auth error, not 3900.
#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t33_add_auth_checked_before_not_installed() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
}

// ---------- T34: overflow ----------

#[test]
fn t34_add_at_normal_sequence_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    assert_eq!(
        s.client.get_recipient_status(&s.account, &RULE, &plain(&x)),
        RecipientStatus::Pending(START + DELAY)
    );
}

#[test]
fn t34_add_overflow_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install_for(&s.account, RULE, MAX_DELAY_LEDGERS, &[]);
    // Test host limits (NOTES §12.8): auth expires at `sequence + max_entry_ttl` and an
    // expired entry is restored to `sequence + min_persistent_entry_ttl`; both must stay
    // below u32::MAX, while `sequence + MAX_DELAY_LEDGERS` overflows.
    s.env.ledger().set_max_entry_ttl(5_000);
    s.set_ledger(u32::MAX - 10_000);
    assert_contract_err(
        s.client.try_add_recipient(&s.account, &RULE, &plain(&x)),
        E::MathOverflow,
    );
}
