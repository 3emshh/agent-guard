//! Phase 3: recipient-guard combined with the account: T07, T39-T45.

extern crate std;

use soroban_sdk::{
    auth::Context,
    testutils::Events as _,
    vec,
    xdr::{ContractEvent, ContractEventBody, ScAddress, ScSymbol, ScVal},
    Address, Event, IntoVal, Map, Val, Vec,
};
use stellar_accounts::{
    policies::spending_limit::SpendingLimitAccountParams, smart_account::ContextRuleType,
};

use super::{auth_failed, code, err_of, world, SpendingLimitClient, World, BALANCE, DELAY};
use crate::{
    test::{assert_contract_err, call_ctx, plain, transfer_ctx},
    RecipientGuardError as E, RecipientGuardUninstalled, RecipientStatus,
};

fn rg_ctx(w: &World, fn_name: &str, args: Vec<Val>) -> Context {
    call_ctx(&w.env, &w.policy, fn_name, args)
}

/// The management calls the agent must never get through, as contexts on recipient-guard.
fn rg_mgmt_contexts(w: &World, rule: u32, x: &Address) -> std::vec::Vec<Context> {
    let env = &w.env;
    let r = w.rule(rule);
    let (rv, a) = (r.into_val(env), w.account.to_val());
    std::vec![
        rg_ctx(w, "add_recipient", w.mgmt_args(rule, &plain(x))),
        rg_ctx(w, "remove_recipient", w.mgmt_args(rule, &plain(x))),
        rg_ctx(w, "uninstall", vec![env, rv, a]),
        rg_ctx(
            w,
            "install",
            vec![env, w.rg_params(&[plain(x)]).into_val(env), rv, a]
        ),
    ]
}

// ---------- T07 ----------

#[test]
fn t07_owner_adds_recipient_via_admin_rule() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[]);
    let s = w.env.ledger().sequence();

    w.owner_add(rule, &plain(&x));
    assert_eq!(
        w.rg.get_recipient_status(&w.account, &rule, &plain(&x)),
        RecipientStatus::Pending(s + DELAY)
    );
}

#[test]
fn t07_agent_cannot_manage_recipient_guard() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[]);
    // Admin rule WITH a policy: CallContract(recipient-guard), owner + simple_threshold.
    let admin2 = w.add_rule(
        ContextRuleType::CallContract(w.policy.clone()),
        None,
        &[&w.owner],
        w.only(&w.threshold, w.threshold_param(1)),
    );

    for ctx in rg_mgmt_contexts(&w, rule, &x) {
        let ctx = [ctx];
        // Token rule: type CallContract(token) does not match the policy address.
        assert_eq!(w.check(&[rule], &[&w.agent], &ctx), Err(code(3002)));
        // Admin rule without policies: the owner must sign, is missing.
        assert_eq!(w.check(&[w.admin], &[&w.agent], &ctx), Err(code(3002)));
        // Admin rule with a policy: context validates, agent is not a rule signer.
        assert_eq!(w.check(&[admin2], &[&w.agent], &ctx), Err(code(3016)));
    }

    // End-to-end: the agent's add_recipient fails and nothing is listed.
    w.authorize(
        &w.agent,
        rule,
        &w.policy,
        "add_recipient",
        w.mgmt_args(rule, &plain(&x)),
    );
    assert_eq!(
        err_of(w.rg.try_add_recipient(&w.account, &rule, &plain(&x))),
        auth_failed()
    );
    assert_eq!(
        w.rg.get_recipient_status(&w.account, &rule, &plain(&x)),
        RecipientStatus::NotListed
    );
}

#[test]
fn t07_agent_cannot_remove_policy_on_account() {
    let w = world();
    let rule = w.agent_rule(&[]);
    let env = &w.env;
    let pid = w.rg_policy_id(rule);
    let ctx = [call_ctx(
        env,
        &w.account,
        "remove_policy",
        vec![env, rule.into_val(env), pid.into_val(env)],
    )];

    assert_eq!(w.check(&[rule], &[&w.agent], &ctx), Err(code(3002)));
    assert_eq!(w.check(&[w.admin], &[&w.agent], &ctx), Err(code(3002)));
    // Rule on the account itself WITH a policy: context validates, agent is not a rule signer.
    let account_admin = w.add_rule(
        ContextRuleType::CallContract(w.account.clone()),
        None,
        &[&w.owner],
        w.only(&w.threshold, w.threshold_param(1)),
    );
    assert_eq!(
        w.check(&[account_admin], &[&w.agent], &ctx),
        Err(code(3016))
    );
    assert_eq!(w.rg_policy_id(rule), pid);
}

// ---------- T39 ----------

#[test]
fn t39_multiple_contexts_in_one_auth_entry() {
    let w = world();
    let (x, y) = (w.new_address(), w.new_address());
    let rule = w.agent_rule(&[plain(&x)]);
    let other = transfer_ctx(&w.env, &w.token2, &w.account, &x, 10);

    assert_eq!(
        w.check(
            &[rule, rule],
            &[&w.agent],
            &[w.transfer(&x, 10), w.transfer(&x, 20)]
        ),
        Ok(())
    );
    assert_eq!(
        w.check(
            &[rule, rule],
            &[&w.agent],
            &[w.transfer(&x, 10), w.transfer(&y, 10)]
        ),
        Err(E::RecipientNotAllowed.into())
    );
    assert_eq!(
        w.check(&[rule, rule], &[&w.agent], &[w.transfer(&x, 10), other]),
        Err(code(3002))
    );
}

// ---------- T40 ----------

#[test]
fn t40_expired_rule_rejected() {
    let w = world();
    let x = w.new_address();
    let valid_until = w.env.ledger().sequence() + 50;
    let rule = w.agent_rule_with(Some(valid_until), &[&w.agent], &[plain(&x)]);

    w.set_ledger(valid_until);
    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    w.set_ledger(valid_until + 1);
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]),
        Err(code(3002))
    );
}

// ---------- T41 ----------

#[test]
fn t41_together_with_spending_limit() {
    let w = world();
    let (x, y, z) = (w.new_address(), w.new_address(), w.new_address());
    let rule = w.agent_rule(&[plain(&x)]);
    let limit = SpendingLimitAccountParams {
        spending_limit: 1_000,
        period_ledgers: 17_280,
    };
    w.add_policy_setup(rule, &w.spending, limit.into_val(&w.env));
    let sl = SpendingLimitClient::new(&w.env, &w.spending);

    assert_eq!(w.pay(rule, &x, 400), Ok(()));
    assert_eq!(w.tok.balance(&x), 400);
    let history = sl.get_spending_limit_data(&rule, &w.account);

    // Managing the allowlist leaves spending_limit's history alone.
    w.owner_add(rule, &plain(&z));
    w.owner_remove(rule, &plain(&z));
    assert_eq!(sl.get_spending_limit_data(&rule, &w.account), history);

    // Over the limit to an active recipient: spending_limit refuses.
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&x, 700)]),
        Err(code(3221))
    );
    // Under the limit to an unlisted recipient: recipient-guard refuses.
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&y, 10)]),
        Err(E::RecipientNotAllowed.into())
    );
}

// ---------- T42 ----------

/// The agent runs `fn_name(args)` on recipient-guard end-to-end under `rule`.
fn agent_on_rg(w: &World, rule: u32, fn_name: &str, args: Vec<Val>) {
    w.authorize(&w.agent, rule, &w.policy, fn_name, args);
}

#[test]
fn t42_agent_key_in_rule_on_recipient_guard_bypasses_delay() {
    let w = world();
    let (x, y) = (w.new_address(), w.new_address());
    let rule = w.agent_rule(&[]);
    // Misconfiguration (violates integrator requirement 1): M = CallContract(recipient-guard) with the agent key.
    let m = w.add_rule(
        ContextRuleType::CallContract(w.policy.clone()),
        None,
        &[&w.agent],
        Map::new(&w.env),
    );
    let env = &w.env;
    let s = env.ledger().sequence();

    agent_on_rg(&w, m, "add_recipient", w.mgmt_args(rule, &plain(&x)));
    w.rg.add_recipient(&w.account, &rule, &plain(&x));
    assert_eq!(
        w.rg.get_recipient_status(&w.account, &rule, &plain(&x)),
        RecipientStatus::Pending(s + DELAY)
    );

    // uninstall + install with a fresh start list: no delay at all.
    let r = w.rule(rule);
    agent_on_rg(
        &w,
        m,
        "uninstall",
        vec![env, r.into_val(env), w.account.to_val()],
    );
    w.rg.uninstall(&r, &w.account);
    let params = w.rg_params(&[plain(&y)]);
    agent_on_rg(
        &w,
        m,
        "install",
        vec![
            env,
            params.into_val(env),
            r.into_val(env),
            w.account.to_val(),
        ],
    );
    w.rg.install(&params, &r, &w.account);

    assert_eq!(
        w.rg.get_recipient_status(&w.account, &rule, &plain(&y)),
        RecipientStatus::Active
    );
    assert_eq!(w.pay(rule, &y, 10), Ok(()));
    assert_eq!(w.tok.balance(&y), 10);
}

#[test]
fn t42_without_misconfigured_rule_rejected() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[]);

    for ctx in rg_mgmt_contexts(&w, rule, &x) {
        assert_eq!(w.check(&[rule], &[&w.agent], &[ctx]), Err(code(3002)));
    }
}

// ---------- T43 ----------

fn uninstalled_event(w: &World, rule: u32) -> ContractEvent {
    RecipientGuardUninstalled {
        smart_account: w.account.clone(),
        context_rule_id: rule,
    }
    .to_xdr(&w.env, &w.policy)
}

/// The owner uninstalls directly on recipient-guard; exactly our event goes out.
fn owner_uninstall_direct(w: &World, rule: u32) {
    let env = &w.env;
    let r = w.rule(rule);
    w.authorize(
        &w.owner,
        w.admin,
        &w.policy,
        "uninstall",
        vec![env, r.into_val(env), w.account.to_val()],
    );
    w.rg.uninstall(&r, &w.account);
    assert_eq!(env.events().all().events(), [uninstalled_event(w, rule)]);
    assert_contract_err(w.rg.try_get_recipients(&w.account, &rule), E::NotInstalled);
}

/// `policy_removed` from the account, for exactly this rule.
fn has_policy_removed(w: &World, events: &[ContractEvent], rule: u32) -> bool {
    let ScAddress::Contract(account_id) = ScAddress::from(&w.account) else {
        panic!("smart account is a contract")
    };
    let topics = [
        ScVal::Symbol(ScSymbol("policy_removed".try_into().unwrap())),
        ScVal::U32(rule),
    ];
    events.iter().any(|e| {
        let ContractEventBody::V0(body) = &e.body;
        e.contract_id.as_ref() == Some(&account_id) && body.topics.as_slice() == topics
    })
}

#[test]
fn t43_uninstall_is_recoverable() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[plain(&x)]);
    let env = &w.env;
    owner_uninstall_direct(&w, rule);

    // remove_policy still succeeds: the account's try_uninstall swallows NotInstalled.
    let pid = w.rg_policy_id(rule);
    w.owner_on_account(
        "remove_policy",
        vec![env, rule.into_val(env), pid.into_val(env)],
    );
    w.sa.remove_policy(&rule, &pid);
    let all = env.events().all();
    assert!(!all.events().contains(&uninstalled_event(&w, rule)));
    assert!(has_policy_removed(&w, all.events(), rule));
    assert!(w.rule(rule).policies.first_index_of(&w.policy).is_none());
}

#[test]
fn t43_remove_context_rule_after_direct_uninstall() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[plain(&x)]);
    let env = &w.env;
    owner_uninstall_direct(&w, rule);

    // recipient-guard is still on the rule: remove_context_rule calls its
    // uninstall, gets NotInstalled, and goes on (try_uninstall).
    assert!(w.rule(rule).policies.first_index_of(&w.policy).is_some());
    w.owner_on_account("remove_context_rule", vec![env, rule.into_val(env)]);
    w.sa.remove_context_rule(&rule);
    assert!(!env
        .events()
        .all()
        .events()
        .contains(&uninstalled_event(&w, rule)));
    assert_eq!(err_of(w.sa.try_get_context_rule(&rule)), code(3000));
}

// ---------- T44 ----------

#[test]
fn t44_after_remove_policy_agent_is_unrestricted() {
    let w = world();
    let (x, y) = (w.new_address(), w.new_address());
    let rule = w.agent_rule(&[plain(&x)]);
    let env = &w.env;
    let (a, yv, amt) = (w.account.to_val(), y.to_val(), 10i128.into_val(env));
    let approve = call_ctx(
        env,
        &w.token,
        "approve",
        vec![env, a, yv, amt, 1_000u32.into_val(env)],
    );

    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&y, 10)]),
        Err(E::RecipientNotAllowed.into())
    );
    assert_eq!(
        w.check(&[rule], &[&w.agent], core::slice::from_ref(&approve)),
        Err(E::NotAllowed.into())
    );

    let pid = w.rg_policy_id(rule);
    w.owner_on_account(
        "remove_policy",
        vec![env, rule.into_val(env), pid.into_val(env)],
    );
    w.sa.remove_policy(&rule, &pid);

    // Characterization (integrator requirement 6): both now pass.
    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&y, 10)]), Ok(()));
    assert_eq!(w.check(&[rule], &[&w.agent], &[approve]), Ok(()));
    assert_eq!(w.pay(rule, &y, 10), Ok(()));
    assert_eq!(w.tok.balance(&w.account), BALANCE - 10);
}

// ---------- T45 ----------

#[test]
fn t45_rule_ids_not_reused() {
    let w = world();
    let x = w.new_address();
    let r1 = w.agent_rule(&[plain(&x)]);
    let env = &w.env;

    w.owner_on_account("remove_context_rule", vec![env, r1.into_val(env)]);
    w.sa.remove_context_rule(&r1);
    // remove_context_rule uninstalled recipient-guard for r1.
    assert_contract_err(w.rg.try_get_recipients(&w.account, &r1), E::NotInstalled);

    let r2 = w.add_rule(
        ContextRuleType::CallContract(w.token.clone()),
        None,
        &[&w.agent],
        w.only(&w.threshold, w.threshold_param(1)),
    );
    assert_ne!(r2, r1);
    assert_contract_err(w.rg.try_get_recipients(&w.account, &r2), E::NotInstalled);
    assert_contract_err(w.rg.try_get_delay_ledgers(&w.account, &r2), E::NotInstalled);
    assert_contract_err(
        w.rg.try_get_recipient_status(&w.account, &r2, &plain(&x)),
        E::NotInstalled,
    );

    let rule = w.rule(r2);
    let signers = vec![env, w.agent.signer.clone()];
    let res = env.as_contract(&w.account, || {
        w.rg.try_enforce(&w.transfer(&x, 10), &signers, &rule, &w.account)
    });
    assert_contract_err(res, E::NotInstalled);
}
