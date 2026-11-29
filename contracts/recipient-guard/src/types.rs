use soroban_sdk::{contracttype, Address, Map, Vec};

/// Maximum number of recipients (active and pending together) per rule.
pub const MAX_RECIPIENTS: u32 = 20;
/// Maximum `delay_ledgers` (~30 days at ~5 s per ledger, equal to the TTL extension).
pub const MAX_DELAY_LEDGERS: u32 = 518_400;
pub const DAY_IN_LEDGERS: u32 = 17_280;
pub const TTL_EXTEND_TO: u32 = 30 * DAY_IN_LEDGERS;
pub const TTL_THRESHOLD: u32 = 29 * DAY_IN_LEDGERS;

/// An allowlist entry. `id: None` matches only non-muxed payments to
/// `address`; `id: Some(n)` matches only the muxed address `(address, n)`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recipient {
    pub address: Address,
    pub id: Option<u64>,
}

/// `Policy::AccountParams`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipientGuardParams {
    pub delay_ledgers: u32,
    /// Start list; active immediately.
    pub recipients: Vec<Recipient>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecipientStatus {
    NotListed,
    /// Carries `active_from`.
    Pending(u32),
    Active,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecipientGuardStorageKey {
    /// (smart_account, context_rule_id)
    AccountContext(Address, u32),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipientGuardData {
    pub delay_ledgers: u32,
    /// recipient -> active_from
    pub recipients: Map<Recipient, u32>,
}
