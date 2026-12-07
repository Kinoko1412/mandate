use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("invalid denom: {denom:?}")]
    InvalidDenom { denom: String },

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME ID query failed for {address}: {reason}")]
    DidQueryFailed { address: String, reason: String },

    #[error("payee {address} has no ME ID: {reason}")]
    DidNotFound { address: String, reason: String },

    #[error("ME ID of {address} is not active (status: {status:?})")]
    DidNotActive { address: String, status: String },

    #[error("ME ID of {address} lacks required KYC level (need at least KYC_LEVEL_ONE, got {level:?})")]
    KycInsufficient { address: String, level: String },
}
