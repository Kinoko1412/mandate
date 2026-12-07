use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Insufficient contract balance")]
    InsufficientBalance {},

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level too low: {level}")]
    KycTooLow { level: u64 },

    #[error("DID record address {got} does not match queried address {expected}")]
    DidAddressMismatch { expected: String, got: String },

    #[error("Could not verify payee ME ID: {reason}")]
    DidQueryFailed { reason: String },
}
