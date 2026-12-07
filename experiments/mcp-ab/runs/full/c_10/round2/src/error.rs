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
    InsufficientFunds { have: String, need: String },

    #[error("Payee has no valid ME ID: {reason}")]
    DidQueryFailed { reason: String },

    #[error("DID record address mismatch: queried {queried}, got {returned}")]
    DidAddressMismatch { queried: String, returned: String },

    #[error("Payee ME ID is not ACTIVE (status: {status})")]
    DidNotActive { status: String },

    #[error("Payee KYC level too low (level {level}, need at least 1)")]
    KycTooLow { level: u8 },
}
