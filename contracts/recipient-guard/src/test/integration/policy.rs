//! Phase 2: recipient-guard on the agent rule, behind the real `__check_auth`.
//! The I side of T01-T05 and T08, plus T46 (real install through `add_policy`).

extern crate std;

use soroban_sdk::{vec, Bytes, IntoVal, Map, Vec};
use stellar_accounts::smart_account::{ContextRuleType, Signer};

use super::{auth_failed, code, world, BALANCE};
use crate::{
    test::{account_address, call_ctx, muxed, muxed_entry, plain, transfer_ctx},
    RecipientGuardError as E,
};

// ---------- policy order (NOTES §12.8) ----------

#[test]
fn policy_order_add_context_rule_sorts_by_address_add_policy_appends() {
    let w = world();

    // `add_context_rule` takes a `Map<Address, Val>`: the rule's policies come
    // out in address order, whatever order the caller had in mind.
    let both = Map::from_array(
        &w.env,
        [
            (w.policy.clone(), w.rg_param(&[])),
            (w.threshold.clone(), w.threshold_param(1)),
        ],
    );
    let rule = w.add_rule(
        ContextRuleType::CallContract(w.token.clone()),
        None,
        &[&w.agent],
        both,
    );
    let mut sorted = std::vec![w.policy.clone(), w.threshold.clone()];
    sorted.sort();
    assert_eq!(w.rule(rule).policies, Vec::from_slice(&w.env, &sorted));
    // Enforce follows that stored order: without a signature, whichever policy
    // sorts first fails first.
    let expected = if w.policy < w.threshold {
        E::NoSigners.into()
    } else {
        code(3202)
    };
    let to = w.new_address();
    assert_eq!(
        w.check_sigs(&[rule], no_sigs(), &[w.transfer(&to, 10)]),
        Err(expected)
    );

    // `add_policy` appends: threshold first, recipient-guard second.
    let rule = w.agent_rule(&[]);
    assert_eq!(
        w.rule(rule).policies,
        vec![&w.env, w.threshold.clone(), w.policy.clone()]
    );
}

// ---------- T01 ----------

#[test]
fn t01_transfer_to_active_recipient() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[plain(&x)]);

    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    assert_eq!(w.pay(rule, &x, 10), Ok(()));
    assert_eq!(w.tok.balance(&x), 10);
    assert_eq!(w.tok.balance(&w.account), BALANCE - 10);
}

#[test]
fn t01_two_recipients_both_allowed() {
    let w = world();
    let (x, y) = (w.new_address(), w.new_address());
    let rule = w.agent_rule(&[plain(&x), plain(&y)]);

    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&y, 10)]), Ok(()));
}

#[test]
fn t01_unlisted_recipient_rejected() {
    let w = world();
    let (x, y) = (w.new_address(), w.new_address());
    let rule = w.agent_rule(&[plain(&x)]);

    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&y, 10)]),
        Err(E::RecipientNotAllowed.into())
    );
    assert_eq!(w.pay(rule, &y, 10), Err(auth_failed()));
    assert_eq!(w.tok.balance(&y), 0);
    assert_eq!(w.tok.balance(&w.account), BALANCE);
}

// ---------- T02 ----------

#[test]
fn t02_added_recipient_active_after_delay() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[]);
    let s = w.env.ledger().sequence();
    w.owner_add(rule, &plain(&x));

    w.set_ledger(s + super::DELAY - 1);
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]),
        Err(E::RecipientPending.into())
    );
    assert_eq!(w.pay(rule, &x, 10), Err(auth_failed()));

    w.set_ledger(s + super::DELAY);
    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    assert_eq!(w.pay(rule, &x, 10), Ok(()));
    assert_eq!(w.tok.balance(&x), 10);
}

// ---------- T03 (local, G addresses; muxed contract addresses stay a testnet question) ----------

#[test]
fn t03_plain_entry_rejects_muxed() {
    let w = world();
    let x = account_address(&w.env);
    let rule = w.agent_rule(&[plain(&x)]);

    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(muxed(&x, 5), 10)]),
        Err(E::RecipientNotAllowed.into())
    );
}

#[test]
fn t03_muxed_entry_matches_only_its_id() {
    let w = world();
    let x = account_address(&w.env);
    let rule = w.agent_rule(&[muxed_entry(&x, 5)]);

    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(muxed(&x, 5), 10)]),
        Ok(())
    );
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(muxed(&x, 6), 10)]),
        Err(E::RecipientNotAllowed.into())
    );
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]),
        Err(E::RecipientNotAllowed.into())
    );
}

#[test]
fn t03_muxed_end_to_end() {
    let w = world();
    let x = w.holder();

    // Real SAC transfers to muxed G addresses: the host builds the context.
    let rule = w.agent_rule(&[muxed_entry(&x, 5)]);
    assert_eq!(w.pay(rule, muxed(&x, 5), 10), Ok(()));
    assert_eq!(w.tok.balance(&x), 10);
    assert_eq!(w.pay(rule, muxed(&x, 6), 10), Err(auth_failed()));
    assert_eq!(w.pay(rule, &x, 10), Err(auth_failed()));
    assert_eq!(w.tok.balance(&x), 10);

    let plain_rule = w.agent_rule(&[plain(&x)]);
    assert_eq!(w.pay(plain_rule, muxed(&x, 5), 10), Err(auth_failed()));
    assert_eq!(w.pay(plain_rule, &x, 10), Ok(()));
    assert_eq!(w.tok.balance(&x), 20);
}

// ---------- T04 ----------

#[test]
fn t04_other_token_functions_rejected() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[plain(&x)]);
    let env = &w.env;
    let (a, xv, amt) = (w.account.to_val(), x.to_val(), 10i128.into_val(env));

    for ctx in [
        call_ctx(
            env,
            &w.token,
            "approve",
            vec![env, a, xv, amt, 1_000u32.into_val(env)],
        ),
        call_ctx(env, &w.token, "transfer_from", vec![env, a, a, xv, amt]),
        call_ctx(env, &w.token, "burn", vec![env, a, amt]),
    ] {
        assert_eq!(
            w.check(&[rule], &[&w.agent], &[ctx]),
            Err(E::NotAllowed.into())
        );
    }
}

// ---------- T05 ----------

#[test]
fn t05_other_token_rejected_by_account() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule(&[plain(&x)]);

    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    // The rule is CallContract(token): the account rejects T2 before any policy runs.
    let ctx = transfer_ctx(&w.env, &w.token2, &w.account, &x, 10);
    assert_eq!(w.check(&[rule], &[&w.agent], &[ctx]), Err(code(3002)));
}

// ---------- T08 ----------

fn no_sigs() -> std::vec::Vec<(Signer, Bytes)> {
    std::vec![]
}

#[test]
fn t08_no_signature_rejected_by_recipient_guard_alone() {
    let w = world();
    let x = w.new_address();
    // Only recipient-guard: the account defers signer checks to the policies
    // (OZ#975), so our NoSigners is what stops an unsigned payment.
    let rule = w.add_rule(
        ContextRuleType::CallContract(w.token.clone()),
        None,
        &[&w.agent],
        w.only(&w.policy, w.rg_param(&[plain(&x)])),
    );
    assert_eq!(
        w.check_sigs(&[rule], no_sigs(), &[w.transfer(&x, 10)]),
        Err(E::NoSigners.into())
    );
}

#[test]
fn t08_no_signature_first_failing_policy_decides() {
    let w = world();
    let x = w.new_address();

    // Standard rule: simple_threshold was added first, so it fails first (3202).
    let rule = w.agent_rule(&[plain(&x)]);
    assert_eq!(
        w.check_sigs(&[rule], no_sigs(), &[w.transfer(&x, 10)]),
        Err(code(3202))
    );

    // Reverse order of addition: recipient-guard first → 3903.
    let rule = w.add_rule(
        ContextRuleType::CallContract(w.token.clone()),
        None,
        &[&w.agent],
        w.only(&w.policy, w.rg_param(&[plain(&x)])),
    );
    w.add_policy_setup(rule, &w.threshold, w.threshold_param(1));
    assert_eq!(
        w.check_sigs(&[rule], no_sigs(), &[w.transfer(&x, 10)]),
        Err(E::NoSigners.into())
    );
}

#[test]
fn t08_other_rule_signer_may_pay() {
    let w = world();
    let x = w.new_address();
    let rule = w.agent_rule_with(None, &[&w.agent, &w.agent2], &[plain(&x)]);

    // Integrator requirement 4: any signer of the agent rule may pay.
    assert_eq!(
        w.check(&[rule], &[&w.agent2], &[w.transfer(&x, 10)]),
        Ok(())
    );
    assert_eq!(
        w.check(&[rule], &[&w.agent, &w.agent2], &[w.transfer(&x, 10)]),
        Ok(())
    );
}

// ---------- T46 ----------

#[test]
fn t46_real_install_via_admin_rule() {
    let w = world();
    let (x, y) = (w.new_address(), w.new_address());
    let rule = w.add_rule(
        ContextRuleType::CallContract(w.token.clone()),
        None,
        &[&w.agent],
        w.only(&w.threshold, w.threshold_param(1)),
    );

    // The owner signs add_policy(rule, recipient-guard, params) end-to-end via ADMIN.
    let param = w.rg_param(&[plain(&x)]);
    let env = &w.env;
    let args = vec![env, rule.into_val(env), w.policy.to_val(), param];
    w.authorize(&w.owner, w.admin, &w.account, "add_policy", args);
    w.sa.add_policy(&rule, &w.policy, &param);

    assert_eq!(
        w.rule(rule).policies,
        vec![env, w.threshold.clone(), w.policy.clone()]
    );
    assert_eq!(w.pay(rule, &x, 10), Ok(()));
    assert_eq!(w.tok.balance(&x), 10);
    assert_eq!(
        w.check(&[rule], &[&w.agent], &[w.transfer(&y, 10)]),
        Err(E::RecipientNotAllowed.into())
    );
    assert_eq!(w.pay(rule, &y, 10), Err(auth_failed()));
    assert_eq!(w.tok.balance(&y), 0);
}
