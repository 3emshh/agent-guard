use soroban_sdk::{contractevent, Address, Vec};

use crate::types::{Recipient, RecipientStatus};

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipientGuardInstalled {
    #[topic]
    pub smart_account: Address,
    #[topic]
    pub context_rule_id: u32,
    pub delay_ledgers: u32,
    pub recipients: Vec<Recipient>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipientGuardUninstalled {
    #[topic]
    pub smart_account: Address,
    #[topic]
    pub context_rule_id: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipientAdded {
    #[topic]
    pub smart_account: Address,
    #[topic]
    pub context_rule_id: u32,
    pub recipient: Recipient,
    pub active_from: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipientRemoved {
    #[topic]
    pub smart_account: Address,
    #[topic]
    pub context_rule_id: u32,
    pub recipient: Recipient,
    /// Always `Pending(active_from)` or `Active`, never `NotListed`.
    pub previous_status: RecipientStatus,
}
