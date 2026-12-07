use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("payee has no ME ID (DID not found)")]
    DidNotFound,

    #[error("payee ME ID is not ACTIVE (status: {0})")]
    DidNotActive(String),

    #[error("payee KYC level too low (kycLevel: {0}); need at least KYC_LEVEL_ONE")]
    KycTooLow(String),
}
