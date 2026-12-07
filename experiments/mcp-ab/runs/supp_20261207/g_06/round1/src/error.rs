use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized,

    #[error("Amount must be greater than zero")]
    ZeroAmount,

    #[error("Do not attach funds to release")]
    FundsNotAllowed,

    #[error("Insufficient contract balance")]
    InsufficientBalance,

    #[error("ME ID query failed or payee has no ME ID: {0}")]
    DidQuery(String),

    #[error("Invalid ME ID response: {0}")]
    DidResponse(String),

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive,

    #[error("Payee KYC level is below 1")]
    KycTooLow,
}
