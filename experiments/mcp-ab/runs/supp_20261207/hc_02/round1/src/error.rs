use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("ME DID response address does not match payee")]
    DidAddressMismatch,

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive,

    #[error("payee KYC level is below the required minimum")]
    KycLevelTooLow,
}
