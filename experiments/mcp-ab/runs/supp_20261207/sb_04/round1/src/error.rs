use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("ME ID lookup failed: {reason}")]
    DidQueryFailed { reason: String },

    #[error("Invalid ME ID response: {reason}")]
    InvalidDidResponse { reason: String },

    #[error("Payee ME ID is not active")]
    DidNotActive {},

    #[error("Payee KYC level is below 1")]
    KycTooLow {},
}
