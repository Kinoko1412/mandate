use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Insufficient contract balance")]
    InsufficientBalance {},

    #[error("Payee has no ME ID or the DID query failed: {reason}")]
    DidQueryFailed { reason: String },

    #[error("DID record address mismatch: queried {queried}, got {returned}")]
    DidAddressMismatch { queried: String, returned: String },

    #[error("Payee ME ID is not active (status: {status})")]
    DidNotActive { status: String },

    #[error("Payee KYC level is insufficient (level: {level})")]
    KycTooLow { level: String },
}
