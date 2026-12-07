use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Invalid amount")]
    InvalidAmount {},

    #[error("ME ID query failed: {0}")]
    DidQueryFailed(String),

    #[error("Payee ME ID is not active")]
    DidNotActive {},

    #[error("Payee KYC level is below level 1")]
    KycTooLow {},

    #[error("ME ID record address does not match payee")]
    AddressMismatch {},

    #[error("Insufficient contract balance")]
    InsufficientBalance {},
}
