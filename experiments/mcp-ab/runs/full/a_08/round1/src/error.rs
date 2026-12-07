use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Payee ME ID is not eligible: {reason}")]
    NotEligible { reason: String },

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Insufficient contract balance")]
    InsufficientBalance {},
}
