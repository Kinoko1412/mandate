use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized,

    #[error("Zero amount")]
    ZeroAmount,

    #[error("Insufficient contract balance")]
    InsufficientBalance,

    #[error("Do not attach funds to release")]
    FundsNotAllowed,

    #[error("Invalid payee")]
    InvalidPayee,

    #[error("ME ID query failed: {0}")]
    DidQueryFailed(String),

    #[error("ME ID response invalid: {0}")]
    DidResponseInvalid(String),

    #[error("ME ID is not active")]
    DidNotActive,

    #[error("ME ID KYC level too low")]
    KycTooLow,
}
