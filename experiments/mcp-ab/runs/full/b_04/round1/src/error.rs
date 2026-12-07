use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Invalid payee address")]
    InvalidPayee {},

    #[error("Payee has no ME ID or the DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("Payee ME ID is not active (status: {0})")]
    DidNotActive(String),

    #[error("Payee KYC level is below 1 (level: {0})")]
    KycTooLow(String),
}
