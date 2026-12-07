use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized: only admin may release funds")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("ME ID lookup failed for payee: {0}")]
    DidQueryFailed(String),

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level {0} is below required level 1")]
    KycTooLow(u64),

    #[error("Insufficient contract balance")]
    InsufficientBalance {},
}
