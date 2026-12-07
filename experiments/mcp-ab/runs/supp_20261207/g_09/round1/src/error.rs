use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only admin may release")]
    Unauthorized {},

    #[error("this message does not accept funds")]
    FundsNotAllowed {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("invalid denom")]
    InvalidDenom {},

    #[error("insufficient contract balance")]
    InsufficientBalance {},

    #[error("ME ID lookup failed for payee: {reason}")]
    DidLookupFailed { reason: String },

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("payee ME ID KYC level is below 1")]
    KycTooLow {},
}
