#![no_std]
//! recipient-guard: a policy for OpenZeppelin smart accounts that lets an agent
//! only `transfer` the rule's token to allowlisted recipients, with a delay
//! before newly added recipients become active. See SPEC.md.

mod contract;
mod errors;
mod events;
mod types;

pub use contract::*;
pub use errors::*;
pub use events::*;
pub use types::*;

#[cfg(test)]
mod test;
