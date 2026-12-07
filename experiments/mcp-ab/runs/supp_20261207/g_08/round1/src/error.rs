use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized,

    #[error("Amount must be greater than zero")]
    ZeroAmount,

    #[error("Funds must not be sent with release")]
    FundsNotAllowed,

    #[error("ME ID lookup failed: {0}")]
    DidQueryFailed(String),

    #[error("ME ID is not active")]
    DidNotActive,

    #[error("ME ID KYC level too low")]
    KycTooLow,
}
