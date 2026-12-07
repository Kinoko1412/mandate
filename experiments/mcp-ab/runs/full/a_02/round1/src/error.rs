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

    #[error("ME ID lookup failed: {reason}")]
    DidQueryFailed { reason: String },

    #[error("ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("KYC level is below 1")]
    KycTooLow {},

    #[error("ME ID response missing field: {field}")]
    MissingField { field: String },
}
