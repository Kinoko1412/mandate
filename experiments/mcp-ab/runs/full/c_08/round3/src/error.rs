use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Insufficient contract balance: have {have}, need {need}")]
    InsufficientBalance { have: String, need: String },

    #[error("Payee has no verifiable ME ID: {reason}")]
    DidLookupFailed { reason: String },

    #[error("Payee ME ID is not ACTIVE (status: {status})")]
    DidNotActive { status: String },

    #[error("Payee KYC level is below 1 (kycLevel: {level})")]
    KycTooLow { level: String },
}
