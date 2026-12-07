use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME ID lookup failed: {0}")]
    DidLookup(String),

    #[error("ME ID address does not match payee")]
    DidAddressMismatch,

    #[error("ME ID is not active")]
    DidNotActive,

    #[error("ME ID KYC level is below 1")]
    KycTooLow,
}
