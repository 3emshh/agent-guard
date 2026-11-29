//! `install`: T22-T27.

use soroban_sdk::{Address, BytesN, IntoVal, Map};
use stellar_accounts::smart_account::ContextRuleType;

use super::*;
use crate::{RecipientGuardError as E, MAX_DELAY_LEDGERS, MAX_RECIPIENTS};

// ---------- T22: rule type ----------

#[test]
fn t22_install_on_call_contract_rule_allowed() {
    let s = setup();
    s.install(RULE, &[]);
    assert_eq!(s.client.get_delay_ledgers(&s.account, &RULE), DELAY);
}

#[test]
fn t22_install_on_default_rule_rejected() {
    let s = setup();
    let rule = s.rule_of_type(RULE, ContextRuleType::Default);
    let res = s
        .client
        .try_install(&s.params(DELAY, &[]), &rule, &s.account);
    assert_contract_err(res, E::OnlyCallContractAllowed);
}

#[test]
fn t22_install_on_create_contract_rule_rejected() {
    let s = setup();
    let rule = s.rule_of_type(
        RULE,
        ContextRuleType::CreateContract(BytesN::from_array(&s.env, &[3; 32])),
    );
    let res = s
        .client
        .try_install(&s.params(DELAY, &[]), &rule, &s.account);
    assert_contract_err(res, E::OnlyCallContractAllowed);
}

#[test]
fn t22_install_on_rule_targeting_account_rejected() {
    let s = setup();
    let rule = s.rule_of_type(RULE, ContextRuleType::CallContract(s.account.clone()));
    let res = s
        .client
        .try_install(&s.params(DELAY, &[]), &rule, &s.account);
    assert_contract_err(res, E::InvalidRuleTarget);
}

#[test]
fn t22_install_on_rule_targeting_policy_rejected() {
    let s = setup();
    let rule = s.rule_of_type(RULE, ContextRuleType::CallContract(s.policy.clone()));
    let res = s
        .client
        .try_install(&s.params(DELAY, &[]), &rule, &s.account);
    assert_contract_err(res, E::InvalidRuleTarget);
}

// Install step 1 comes first. Only `CallContract` has a target, so step 2 cannot
// fail together with step 1; this pins step 1 before steps 3 and 4.
#[test]
fn t22_rule_type_checked_before_target() {
    let s = setup();
    s.install(RULE, &[]);
    let rule = s.rule_of_type(RULE, ContextRuleType::Default);
    let res = s.client.try_install(&s.params(0, &[]), &rule, &s.account);
    assert_contract_err(res, E::OnlyCallContractAllowed);
}

// Install step 2 before step 3.
#[test]
fn t22_target_checked_before_already_installed() {
    let s = setup();
    s.install(RULE, &[]);
    let rule = s.rule_of_type(RULE, ContextRuleType::CallContract(s.account.clone()));
    let res = s
        .client
        .try_install(&s.params(DELAY, &[]), &rule, &s.account);
    assert_contract_err(res, E::InvalidRuleTarget);
}

// ---------- T23: double install ----------

#[test]
fn t23_first_install_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_eq!(s.client.get_recipients(&s.account, &RULE).len(), 1);
}

#[test]
fn t23_second_install_rejected() {
    let s = setup();
    s.install(RULE, &[]);
    let res = s
        .client
        .try_install(&s.params(DELAY, &[]), &s.rule(RULE), &s.account);
    assert_contract_err(res, E::AlreadyInstalled);
}

// Install step 3 before step 4.
#[test]
fn t23_already_installed_checked_before_delay() {
    let s = setup();
    s.install(RULE, &[]);
    let res = s
        .client
        .try_install(&s.params(0, &[]), &s.rule(RULE), &s.account);
    assert_contract_err(res, E::AlreadyInstalled);
}

// ---------- T24: delay bounds ----------

#[test]
fn t24_delay_one_allowed() {
    let s = setup();
    s.install_for(&s.account, RULE, 1, &[]);
    assert_eq!(s.client.get_delay_ledgers(&s.account, &RULE), 1);
}

#[test]
fn t24_delay_max_allowed() {
    let s = setup();
    s.install_for(&s.account, RULE, MAX_DELAY_LEDGERS, &[]);
    assert_eq!(
        s.client.get_delay_ledgers(&s.account, &RULE),
        MAX_DELAY_LEDGERS
    );
}

#[test]
fn t24_delay_zero_rejected() {
    let s = setup();
    let res = s
        .client
        .try_install(&s.params(0, &[]), &s.rule(RULE), &s.account);
    assert_contract_err(res, E::InvalidDelay);
}

#[test]
fn t24_delay_above_max_rejected() {
    let s = setup();
    let res = s.client.try_install(
        &s.params(MAX_DELAY_LEDGERS + 1, &[]),
        &s.rule(RULE),
        &s.account,
    );
    assert_contract_err(res, E::InvalidDelay);
}

// Install step 4 before step 5.
#[test]
fn t24_delay_checked_before_length() {
    let s = setup();
    let list = recipients(&s.env, MAX_RECIPIENTS + 1);
    let res = s
        .client
        .try_install(&s.params(0, &list), &s.rule(RULE), &s.account);
    assert_contract_err(res, E::InvalidDelay);
}

// ---------- T25: start list ----------

#[test]
fn t25_empty_list_allowed() {
    let s = setup();
    s.install(RULE, &[]);
    assert_eq!(s.client.get_recipients(&s.account, &RULE).len(), 0);
}

#[test]
fn t25_empty_list_rejects_every_transfer() {
    let s = setup();
    s.install(RULE, &[]);
    let plain_to = Address::generate(&s.env);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&plain_to, 10)),
        E::RecipientNotAllowed,
    );
    let muxed_to = muxed(&account_address(&s.env), 5);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(muxed_to, 10)),
        E::RecipientNotAllowed,
    );
}

#[test]
fn t25_max_unique_recipients_allowed() {
    let s = setup();
    let list = recipients(&s.env, MAX_RECIPIENTS);
    s.install(RULE, &list);
    assert_eq!(
        s.client.get_recipients(&s.account, &RULE).len(),
        MAX_RECIPIENTS
    );
}

#[test]
fn t25_plain_and_muxed_same_address_allowed() {
    let s = setup();
    let g = account_address(&s.env);
    s.install(RULE, &[plain(&g), muxed_entry(&g, 5)]);
    assert_eq!(s.client.get_recipients(&s.account, &RULE).len(), 2);
}

#[test]
fn t25_duplicate_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let res = s.client.try_install(
        &s.params(DELAY, &[plain(&x), plain(&x)]),
        &s.rule(RULE),
        &s.account,
    );
    assert_contract_err(res, E::DuplicateRecipient);
}

// Install step 5 before step 6.
#[test]
fn t25_length_checked_before_duplicates() {
    let s = setup();
    let mut list = recipients(&s.env, MAX_RECIPIENTS);
    list.push(list[0].clone());
    let res = s
        .client
        .try_install(&s.params(DELAY, &list), &s.rule(RULE), &s.account);
    assert_contract_err(res, E::TooManyRecipients);
}

// SPEC §5: a start-list element that does not decode as `Recipient` is a
// contract error, not a host trap. The SDK only checks that `recipients` is a
// Vec; its elements are decoded while iterating.
#[test]
fn t25_malformed_start_list_element_rejected() {
    let s = setup();
    let env = &s.env;
    let params: Map<Symbol, Val> = Map::from_array(
        env,
        [
            (Symbol::new(env, "delay_ledgers"), DELAY.into_val(env)),
            (
                Symbol::new(env, "recipients"),
                vec![env, 1u32].into_val(env),
            ),
        ],
    );
    let res = env.try_invoke_contract::<(), Error>(
        &s.policy,
        &Symbol::new(env, "install"),
        vec![
            env,
            params.into_val(env),
            s.rule(RULE).into_val(env),
            s.account.into_val(env),
        ],
    );
    assert_contract_err(res, E::NotAllowed);
}

// ---------- T26: start list active immediately ----------

#[test]
fn t26_start_list_active_on_install_ledger() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    // Same ledger as install, no delay.
    s.enforce(RULE, &s.transfer(&x, 10));
}

// ---------- T27: auth on install (auth is the subject: targeted mocks) ----------

#[test]
fn t27_install_with_account_auth_allowed() {
    let s = setup_strict();
    let params = s.params(DELAY, &[]);
    let rule = s.rule(RULE);
    s.mock_auth(
        &s.account,
        "install",
        (params.clone(), rule.clone(), s.account.clone()).into_val(&s.env),
    );
    s.client.install(&params, &rule, &s.account);
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t27_install_without_account_auth_rejected() {
    let s = setup_strict();
    s.client
        .install(&s.params(DELAY, &[]), &s.rule(RULE), &s.account);
}
