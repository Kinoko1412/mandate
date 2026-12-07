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

    #[error("Payee has no valid ME ID: {reason}")]
    DidNotFound { reason: String },

    #[error("Payee ME ID is not active (status: {status})")]
    DidNotActive { status: String },

    #[error("Payee KYC level too low (level: {level})")]
    KycTooLow { level: u32 },
}
