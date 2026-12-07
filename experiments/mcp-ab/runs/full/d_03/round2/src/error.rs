use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized")]
    Unauthorized {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("insufficient contract balance")]
    InsufficientBalance {},

    #[error("ME ID lookup failed: {reason}")]
    DidLookupFailed { reason: String },

    #[error("ME ID record belongs to a different address than the payee")]
    DidAddressMismatch {},

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("payee KYC level {level} is below required level 1")]
    KycTooLow { level: u64 },
}
