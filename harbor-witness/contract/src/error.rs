use cosmwasm_std::{StdError, Uint128};
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized")]
    Unauthorized {},

    #[error("invalid: {msg}")]
    Invalid { msg: String },

    #[error("event {id} not found")]
    EventNotFound { id: u64 },

    #[error("witness has no ME ID on chain: {reason}")]
    NoMeId { reason: String },

    #[error("ME ID address mismatch: DID {did} is bound to {bound}, not to {expected} (possible DID re-issuance)")]
    DidAddressMismatch { did: String, bound: String, expected: String },

    #[error("ME ID not eligible: status={status} kyc_level={kyc_level} (need ACTIVE and >= {min})")]
    NotEligible { status: String, kyc_level: u8, min: u8 },

    #[error("DID {did} already witnessed event {event_id}")]
    DuplicateDid { did: String, event_id: u64 },

    #[error("event {event_id} is full ({max} commits)")]
    EventFull { event_id: u64, max: u32 },

    #[cfg(feature = "test-only-witness")]
    #[error("TEST ONLY slot not allowed: {msg}")]
    TestOnly { msg: String },

    #[error("deposit must be exactly {expected} (got {got})")]
    WrongDeposit { expected: Uint128, got: Uint128 },

    #[error("payment must be exactly {expected} (got {got})")]
    WrongPayment { expected: Uint128, got: Uint128 },

    #[error("score {score} is below the event minimum {min}")]
    ScoreTooLow { score: u32, min: u32 },

    #[error("license already bought by this buyer for event {event_id}")]
    AlreadyLicensed { event_id: u64 },

    #[error("objective violation (no deposit to forfeit, so the commit is rejected): {reason}")]
    Violation { reason: String },

    #[error("photo sha256 {sha} was already submitted for event {event_id} by another witness")]
    DuplicatePhoto { sha: String, event_id: u64 },

    #[error("the buyer is a witness (or the borrowed-DID address of a witness) of event {event_id}")]
    BuyerIsWitness { event_id: u64 },

    #[error("nothing to claim")]
    NothingToClaim {},

    #[error("deposit can be claimed only after the event window ends")]
    WindowNotEnded {},

    #[error("a license can be bought only after the event window ends (block time > {window_end})")]
    LicenseWindowOpen { window_end: u64 },

    #[error("forfeited deposits go to the creator only after the grace period (block time > {claimable_after})")]
    GraceNotOver { claimable_after: u64 },
}
