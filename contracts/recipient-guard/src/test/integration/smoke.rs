//! Phase 1: the harness itself, without recipient-guard. A `CallContract(token)`
//! rule with only the agent and no policies.

extern crate std;

use soroban_sdk::{Bytes, Map};
use stellar_accounts::smart_account::ContextRuleType;

use super::{auth_failed, bad_signature, code, err_of, world, World, BALANCE};

fn plain_agent_rule(w: &World) -> u32 {
    w.add_rule(
        ContextRuleType::CallContract(w.token.clone()),
        None,
        &[&w.agent],
        Map::new(&w.env),
    )
}

#[test]
fn smoke_real_signature_transfers() {
    let w = world();
    let rule = plain_agent_rule(&w);
    let x = w.new_address();

    assert_eq!(w.check(&[rule], &[&w.agent], &[w.transfer(&x, 10)]), Ok(()));
    assert_eq!(w.pay(rule, &x, 10), Ok(()));
    assert_eq!(w.tok.balance(&x), 10);
    assert_eq!(w.tok.balance(&w.account), BALANCE - 10);
}

#[test]
fn smoke_wrong_key_rejected() {
    let w = world();
    let rule = plain_agent_rule(&w);
    let x = w.new_address();
    let digest = w.digest(&[rule]);

    // Signature by another key, claimed for the agent signer. The OZ ed25519
    // verifier calls the host's `ed25519_verify`, which traps instead of
    // returning false, so the error is the host's, not 3003.
    let sigs = std::vec![(w.agent.signer.clone(), w.stranger.sign(&w.env, &digest))];
    assert_eq!(
        w.check_sigs(&[rule], sigs, &[w.transfer(&x, 10)]),
        Err(bad_signature())
    );

    // End-to-end: the transfer fails and no balance moves.
    let args = soroban_sdk::vec![
        &w.env,
        w.account.to_val(),
        x.to_val(),
        soroban_sdk::IntoVal::into_val(&10i128, &w.env)
    ];
    w.authorize_by(&w.agent, &w.stranger, rule, &w.token, "transfer", args);
    assert_eq!(
        err_of(w.tok.try_transfer(&w.account, &x, &10)),
        auth_failed()
    );
    assert_eq!(w.tok.balance(&x), 0);
}

#[test]
fn smoke_signing_raw_payload_rejected() {
    let w = world();
    let rule = plain_agent_rule(&w);
    let x = w.new_address();

    // Signing the raw payload instead of the AuthDigestPreimage digest.
    let raw = soroban_sdk::BytesN::from_array(&w.env, &[7; 32]);
    let sigs = std::vec![(w.agent.signer.clone(), w.agent.sign(&w.env, &raw))];
    assert_eq!(
        w.check_sigs(&[rule], sigs, &[w.transfer(&x, 10)]),
        Err(bad_signature())
    );
}

#[test]
fn smoke_missing_signature_rejected() {
    let w = world();
    let rule = plain_agent_rule(&w);
    let x = w.new_address();

    // No policies: every rule signer must sign → 3002 UnvalidatedContext.
    let none: std::vec::Vec<(stellar_accounts::smart_account::Signer, Bytes)> = std::vec![];
    assert_eq!(
        w.check_sigs(&[rule], none, &[w.transfer(&x, 10)]),
        Err(code(3002))
    );
}
