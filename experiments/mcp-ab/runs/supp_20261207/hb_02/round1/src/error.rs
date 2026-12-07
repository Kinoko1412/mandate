use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("payee has no ME ID (DID not found): {0}")]
    DidNotFound(String),

    #[error("DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("payee is not an ACTIVE ME ID with KYC level >= 1")]
    PayeeNotEligible,

    #[error("amount must be greater than zero")]
    InvalidAmount,

    #[error("denom must not be empty")]
    InvalidDenom,

    #[error("insufficient contract balance")]
    InsufficientBalance,
}
