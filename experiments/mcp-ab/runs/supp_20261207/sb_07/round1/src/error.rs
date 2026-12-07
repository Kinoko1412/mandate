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

    #[error("Payee has no ME ID or the ME ID query failed: {0}")]
    DidQueryFailed(String),

    #[error("Payee ME ID is not active")]
    DidNotActive {},

    #[error("Payee KYC level is below 1")]
    KycTooLow {},
}
