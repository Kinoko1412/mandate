use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only admin may release funds")]
    Unauthorized {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("insufficient contract balance: have {have}, need {need}")]
    InsufficientFunds { have: String, need: String },

    #[error("payee has no ME ID or the DID query failed: {reason}")]
    DidLookupFailed { reason: String },

    #[error("DID record address mismatch: queried {queried}, record belongs to {returned}")]
    DidAddressMismatch { queried: String, returned: String },

    #[error("payee ME ID is not active (status: {status})")]
    DidNotActive { status: String },

    #[error("payee KYC level is below 1 (kycLevel: {level})")]
    KycTooLow { level: String },
}
