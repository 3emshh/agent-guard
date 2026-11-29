// Skeleton for step 4a: signatures only, no logic yet. Remove this allow in 4b.
#![allow(unused_variables)]

use soroban_sdk::{auth::Context, contract, contractimpl, Address, Env, Map, Vec};
use stellar_accounts::{
    policies::Policy,
    smart_account::{ContextRule, Signer},
};

use crate::types::{Recipient, RecipientGuardParams, RecipientStatus};

#[contract]
pub struct RecipientGuard;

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
        unimplemented!()
    }

    // Concrete type instead of `Self::AccountParams`: the generated client
    // cannot resolve associated types (stellar-accounts policies/mod.rs:165-185).
    fn install(
        e: &Env,
        install_params: RecipientGuardParams,
        context_rule: ContextRule,
        smart_account: Address,
    ) {
        unimplemented!()
    }

    fn uninstall(e: &Env, context_rule: ContextRule, smart_account: Address) {
        unimplemented!()
    }
}

#[contractimpl]
impl RecipientGuard {
    pub fn add_recipient(e: Env, smart_account: Address, context_rule_id: u32, recipient: Recipient) {
        unimplemented!()
    }

    pub fn remove_recipient(
        e: Env,
        smart_account: Address,
        context_rule_id: u32,
        recipient: Recipient,
    ) {
        unimplemented!()
    }

    pub fn get_recipients(e: Env, smart_account: Address, context_rule_id: u32) -> Map<Recipient, u32> {
        unimplemented!()
    }

    pub fn get_recipient_status(
        e: Env,
        smart_account: Address,
        context_rule_id: u32,
        recipient: Recipient,
    ) -> RecipientStatus {
        unimplemented!()
    }

    pub fn get_delay_ledgers(e: Env, smart_account: Address, context_rule_id: u32) -> u32 {
        unimplemented!()
    }
}
