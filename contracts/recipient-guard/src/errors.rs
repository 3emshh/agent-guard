use soroban_sdk::contracterror;

/// Error codes in the 3900-3999 range reserved for third-party smart-account
/// policies (stellar-contracts v0.8.0 Architecture.md). See SPEC.md §5.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum RecipientGuardError {
    NotInstalled = 3900,
    AlreadyInstalled = 3901,
    OnlyCallContractAllowed = 3902,
    NoSigners = 3903,
    NotAllowed = 3904,
    InvalidAmount = 3905,
    RecipientNotAllowed = 3906,
    RecipientPending = 3907,
    RecipientAlreadyListed = 3908,
    RecipientNotListed = 3909,
    InvalidDelay = 3910,
    TooManyRecipients = 3911,
    DuplicateRecipient = 3912,
    MathOverflow = 3913,
    InvalidRuleTarget = 3914,
}
