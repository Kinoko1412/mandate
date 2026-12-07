use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only admin may release funds")]
    Unauthorized {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("insufficient contract balance")]
    InsufficientBalance {},

    #[error("ME ID query failed: {0}")]
    DidQueryFailed(String),

    #[error("invalid ME ID response: {0}")]
    DidResponseInvalid(String),

    #[error("ME ID address mismatch")]
    DidAddressMismatch {},

    #[error("payee ME ID is not active")]
    DidNotActive {},

    #[error("payee KYC level is insufficient")]
    KycInsufficient {},
}
