use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Zero amount")]
    ZeroAmount {},

    #[error("Insufficient contract balance")]
    InsufficientBalance {},

    #[error("ME ID lookup failed or response unreadable: {0}")]
    DidQueryFailed(String),

    #[error("ME ID record address does not match the queried address")]
    DidAddressMismatch {},

    #[error("ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("KYC level too low: {level}")]
    KycTooLow { level: u64 },
}
