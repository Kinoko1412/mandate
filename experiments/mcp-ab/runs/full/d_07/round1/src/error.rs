use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized")]
    Unauthorized {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("payee ME ID is not eligible: {reason}")]
    PayeeNotEligible { reason: String },

    #[error("insufficient contract balance")]
    InsufficientBalance {},
}
