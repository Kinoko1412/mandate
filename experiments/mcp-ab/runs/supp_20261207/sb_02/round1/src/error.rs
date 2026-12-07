use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only admin may release")]
    Unauthorized,

    #[error("invalid amount")]
    InvalidAmount,

    #[error("insufficient contract balance")]
    InsufficientFunds,

    #[error("ME ID query failed: {0}")]
    DidQueryFailed(String),

    #[error("payee has no ME ID")]
    NoDid,

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive,

    #[error("payee KYC level below 1")]
    KycTooLow,
}
