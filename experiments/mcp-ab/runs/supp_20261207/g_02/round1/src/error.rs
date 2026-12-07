use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized")]
    Unauthorized {},

    #[error("invalid denom")]
    InvalidDenom {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("insufficient contract balance")]
    InsufficientBalance {},

    #[error("ME ID query failed: {0}")]
    DidQuery(String),

    #[error("payee has no ME ID")]
    DidMissing {},

    #[error("ME ID address mismatch")]
    DidAddressMismatch {},

    #[error("ME ID is not active")]
    DidNotActive {},

    #[error("ME ID KYC level insufficient")]
    KycInsufficient {},
}
