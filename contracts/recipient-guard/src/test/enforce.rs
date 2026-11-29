//! `enforce`: T01-T06, T08-T10, T16-T21.

use soroban_sdk::{
    auth::{
        Context, ContractExecutable, CreateContractHostFnContext,
        CreateContractWithConstructorHostFnContext,
    },
    vec, Address, BytesN, IntoVal, Vec,
};
use stellar_accounts::smart_account::ContextRuleType;

use super::*;
use crate::RecipientGuardError as E;

// ---------- T01: unapproved address ----------

#[test]
fn t01_listed_recipient_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t01_every_listed_recipient_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&x), plain(&y)]);
    s.enforce(RULE, &s.transfer(&x, 10));
    s.enforce(RULE, &s.transfer(&y, 10));
}

#[test]
fn t01_unlisted_recipient_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let y = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&y, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T02: active before the delay ----------

#[test]
fn t02_recipient_active_at_active_from() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + DELAY);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t02_recipient_pending_before_active_from() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[]);
    s.client.add_recipient(&s.account, &RULE, &plain(&x));
    s.set_ledger(START + DELAY - 1);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, 10)),
        E::RecipientPending,
    );
}

// ---------- T03: muxed address, exact match ----------

#[test]
fn t03_plain_entry_allows_plain_address() {
    let s = setup();
    let g = account_address(&s.env);
    s.install(RULE, &[plain(&g)]);
    s.enforce(RULE, &s.transfer(&g, 10));
}

#[test]
fn t03_muxed_entry_allows_exact_id() {
    let s = setup();
    let g = account_address(&s.env);
    s.install(RULE, &[muxed_entry(&g, 5)]);
    s.enforce(RULE, &s.transfer(muxed(&g, 5), 10));
}

#[test]
fn t03_plain_entry_rejects_muxed() {
    let s = setup();
    let g = account_address(&s.env);
    s.install(RULE, &[plain(&g)]);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(muxed(&g, 5), 10)),
        E::RecipientNotAllowed,
    );
}

#[test]
fn t03_muxed_entry_rejects_other_id() {
    let s = setup();
    let g = account_address(&s.env);
    s.install(RULE, &[muxed_entry(&g, 5)]);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(muxed(&g, 6), 10)),
        E::RecipientNotAllowed,
    );
}

#[test]
fn t03_muxed_entry_rejects_plain_address() {
    let s = setup();
    let g = account_address(&s.env);
    s.install(RULE, &[muxed_entry(&g, 5)]);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&g, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T04: other function ----------

#[test]
fn t04_transfer_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t04_approve_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    // approve(from, spender, amount, expiration_ledger)
    let ctx = call_ctx(
        env,
        &s.token,
        "approve",
        vec![
            env,
            s.account.into_val(env),
            x.into_val(env),
            10i128.into_val(env),
            2_000u32.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t04_transfer_from_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    // transfer_from(spender, from, to, amount)
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer_from",
        vec![
            env,
            s.account.into_val(env),
            s.account.into_val(env),
            x.into_val(env),
            10i128.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t04_burn_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    // burn(from, amount)
    let ctx = call_ctx(
        env,
        &s.token,
        "burn",
        vec![env, s.account.into_val(env), 10i128.into_val(env)],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

// ---------- T05: other token ----------

#[test]
fn t05_rule_token_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &transfer_ctx(&s.env, &s.token, &s.account, &x, 10));
}

#[test]
fn t05_other_token_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let other_token = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let ctx = transfer_ctx(&s.env, &other_token, &s.account, &x, 10);
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

// ---------- T06: amount ----------

#[test]
fn t06_amount_one_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 1));
}

#[test]
fn t06_amount_max_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, i128::MAX));
}

#[test]
fn t06_amount_zero_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(s.try_enforce(RULE, &s.transfer(&x, 0)), E::InvalidAmount);
}

#[test]
fn t06_amount_negative_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(s.try_enforce(RULE, &s.transfer(&x, -1)), E::InvalidAmount);
}

#[test]
fn t06_amount_min_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&x, i128::MIN)),
        E::InvalidAmount,
    );
}

// ---------- T08: signer set ----------

#[test]
fn t08_single_signer_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let signers = vec![&s.env, s.agent.clone()];
    s.client
        .enforce(&s.transfer(&x, 10), &signers, &s.rule(RULE), &s.account);
}

#[test]
fn t08_two_signers_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    let b = s.ed25519(2);
    s.install(RULE, &[plain(&x)]);
    let mut rule = s.rule(RULE);
    rule.signers.push_back(b.clone());
    rule.signer_ids.push_back(1);
    let signers = vec![&s.env, s.agent.clone(), b];
    s.client
        .enforce(&s.transfer(&x, 10), &signers, &rule, &s.account);
}

// Integrator requirement 4 (SPEC §2): any signer of the rule may pay, also one added after install.
#[test]
fn t08_other_rule_signer_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    let b = s.ed25519(2);
    s.install(RULE, &[plain(&x)]);
    let mut rule = s.rule(RULE);
    rule.signers.push_back(b.clone());
    rule.signer_ids.push_back(1);
    let signers = vec![&s.env, b];
    s.client
        .enforce(&s.transfer(&x, 10), &signers, &rule, &s.account);
}

#[test]
fn t08_empty_signers_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let res = s.client.try_enforce(
        &s.transfer(&x, 10),
        &Vec::new(&s.env),
        &s.rule(RULE),
        &s.account,
    );
    assert_contract_err(res, E::NoSigners);
}

// ---------- T09: separation between accounts ----------

#[test]
fn t09_listed_for_own_account_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.install_for(&b, RULE, DELAY, &[]);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t09_other_account_same_rule_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.install_for(&b, RULE, DELAY, &[]);
    let ctx = transfer_ctx(&s.env, &s.token, &b, &x, 10);
    let res = s.client.try_enforce(&ctx, &s.signers(), &s.rule(RULE), &b);
    assert_contract_err(res, E::RecipientNotAllowed);
}

#[test]
fn t09_other_account_not_installed_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let ctx = transfer_ctx(&s.env, &s.token, &b, &x, 10);
    let res = s.client.try_enforce(&ctx, &s.signers(), &s.rule(RULE), &b);
    assert_contract_err(res, E::NotInstalled);
}

// ---------- T10: separation between rules ----------

#[test]
fn t10_listed_for_own_rule_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(1, &[plain(&x)]);
    s.install(2, &[]);
    s.enforce(1, &s.transfer(&x, 10));
}

#[test]
fn t10_other_rule_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(1, &[plain(&x)]);
    s.install(2, &[]);
    assert_contract_err(
        s.try_enforce(2, &s.transfer(&x, 10)),
        E::RecipientNotAllowed,
    );
}

// ---------- T16: other `from` ----------

#[test]
fn t16_from_is_smart_account_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &transfer_ctx(&s.env, &s.token, &s.account, &x, 10));
}

#[test]
fn t16_other_from_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let other = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let ctx = transfer_ctx(&s.env, &s.token, &other, &x, 10);
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

// Check 8: `args[0]` must decode as a plain `Address`; a muxed `from` on the
// account's own G address is not the account.
#[test]
fn t16_muxed_from_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    let a = account_address(&s.env);
    s.install_for(&a, RULE, DELAY, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            muxed(&a, 1).into_val(env),
            x.into_val(env),
            10i128.into_val(env),
        ],
    );
    let res = s.client.try_enforce(&ctx, &s.signers(), &s.rule(RULE), &a);
    assert_contract_err(res, E::NotAllowed);
}

// ---------- T17: not installed ----------

#[test]
fn t17_enforce_after_install_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t17_enforce_without_install_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    assert_contract_err(s.try_enforce(RULE, &s.transfer(&x, 10)), E::NotInstalled);
}

// ---------- T18: account auth (auth is the subject: targeted mocks) ----------

#[test]
fn t18_enforce_with_account_auth_allowed() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    let params = s.params(DELAY, &[plain(&x)]);
    let rule = s.rule(RULE);
    s.mock_auth(
        &s.account,
        "install",
        (params.clone(), rule.clone(), s.account.clone()).into_val(&s.env),
    );
    s.client.install(&params, &rule, &s.account);

    let ctx = s.transfer(&x, 10);
    let signers = s.signers();
    s.mock_auth(
        &s.account,
        "enforce",
        (
            ctx.clone(),
            signers.clone(),
            rule.clone(),
            s.account.clone(),
        )
            .into_val(&s.env),
    );
    s.client.enforce(&ctx, &signers, &rule, &s.account);
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t18_enforce_without_account_auth_rejected() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    let params = s.params(DELAY, &[plain(&x)]);
    let rule = s.rule(RULE);
    s.mock_auth(
        &s.account,
        "install",
        (params.clone(), rule.clone(), s.account.clone()).into_val(&s.env),
    );
    s.client.install(&params, &rule, &s.account);

    // No auth mocked for `enforce`.
    s.env.mock_auths(&[]);
    s.enforce(RULE, &s.transfer(&x, 10));
}

// Check 1 before check 2.
#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn t21_auth_checked_before_empty_signers() {
    let s = setup_strict();
    let x = Address::generate(&s.env);
    let params = s.params(DELAY, &[plain(&x)]);
    let rule = s.rule(RULE);
    s.mock_auth(
        &s.account,
        "install",
        (params.clone(), rule.clone(), s.account.clone()).into_val(&s.env),
    );
    s.client.install(&params, &rule, &s.account);

    s.env.mock_auths(&[]);
    s.client
        .enforce(&s.transfer(&x, 10), &Vec::new(&s.env), &rule, &s.account);
}

// ---------- T19: context type ----------

#[test]
fn t19_contract_context_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    s.enforce(RULE, &s.transfer(&x, 10));
}

#[test]
fn t19_create_contract_context_rejected() {
    let s = setup();
    s.install(RULE, &[]);
    let ctx = Context::CreateContractHostFn(CreateContractHostFnContext {
        executable: ContractExecutable::Wasm(BytesN::from_array(&s.env, &[1; 32])),
        salt: BytesN::from_array(&s.env, &[2; 32]),
    });
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t19_create_contract_with_ctor_context_rejected() {
    let s = setup();
    s.install(RULE, &[]);
    let ctx = Context::CreateContractWithCtorHostFn(CreateContractWithConstructorHostFnContext {
        executable: ContractExecutable::Wasm(BytesN::from_array(&s.env, &[1; 32])),
        salt: BytesN::from_array(&s.env, &[2; 32]),
        constructor_args: Vec::new(&s.env),
    });
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

// Check 4: `enforce` does not rely on `install` having rejected other rule types.
#[test]
fn t19_enforce_on_default_rule_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let rule = s.rule_of_type(RULE, ContextRuleType::Default);
    let res = s
        .client
        .try_enforce(&s.transfer(&x, 10), &s.signers(), &rule, &s.account);
    assert_contract_err(res, E::NotAllowed);
}

// ---------- T20: shape of the args ----------

#[test]
fn t20_well_formed_args_allowed() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            s.account.into_val(env),
            x.into_val(env),
            10i128.into_val(env),
        ],
    );
    s.enforce(RULE, &ctx);
}

#[test]
fn t20_two_args_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![env, s.account.into_val(env), x.into_val(env)],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t20_four_args_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            s.account.into_val(env),
            x.into_val(env),
            10i128.into_val(env),
            1u32.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t20_to_not_address_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            s.account.into_val(env),
            7i128.into_val(env),
            10i128.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t20_amount_not_i128_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            s.account.into_val(env),
            x.into_val(env),
            x.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

#[test]
fn t20_from_not_address_rejected() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            1u32.into_val(env),
            x.into_val(env),
            10i128.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

// ---------- T21: order of checks ----------

#[test]
fn t21_empty_signers_checked_before_recipient() {
    let s = setup();
    let x = Address::generate(&s.env);
    let unknown = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let res = s.client.try_enforce(
        &s.transfer(&unknown, 10),
        &Vec::new(&s.env),
        &s.rule(RULE),
        &s.account,
    );
    assert_contract_err(res, E::NoSigners);
}

#[test]
fn t21_function_checked_before_amount() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "approve",
        vec![
            env,
            s.account.into_val(env),
            x.into_val(env),
            0i128.into_val(env),
            2_000u32.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotAllowed);
}

// Check 2 before check 3.
#[test]
fn t21_empty_signers_checked_before_not_installed() {
    let s = setup();
    let x = Address::generate(&s.env);
    let res = s.client.try_enforce(
        &s.transfer(&x, 10),
        &Vec::new(&s.env),
        &s.rule(RULE),
        &s.account,
    );
    assert_contract_err(res, E::NoSigners);
}

// Check 3 before check 6.
#[test]
fn t21_not_installed_checked_before_function() {
    let s = setup();
    let x = Address::generate(&s.env);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "approve",
        vec![
            env,
            s.account.into_val(env),
            x.into_val(env),
            10i128.into_val(env),
            2_000u32.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::NotInstalled);
}

// Check 10 before check 12.
#[test]
fn t21_amount_checked_before_recipient() {
    let s = setup();
    let x = Address::generate(&s.env);
    let unknown = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    assert_contract_err(
        s.try_enforce(RULE, &s.transfer(&unknown, 0)),
        E::InvalidAmount,
    );
}

// Check 10 before check 11: `to` is an `i128`, amount is 0.
#[test]
fn t21_amount_checked_before_to_decode() {
    let s = setup();
    let x = Address::generate(&s.env);
    s.install(RULE, &[plain(&x)]);
    let env = &s.env;
    let ctx = call_ctx(
        env,
        &s.token,
        "transfer",
        vec![
            env,
            s.account.into_val(env),
            7i128.into_val(env),
            0i128.into_val(env),
        ],
    );
    assert_contract_err(s.try_enforce(RULE, &ctx), E::InvalidAmount);
}
