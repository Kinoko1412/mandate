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

    #[error("Do not attach funds to release")]
    FundsNotAllowed {},

    #[error("Insufficient contract balance")]
    InsufficientBalance {},

    #[error("Payee ME ID check failed: {reason}")]
    PayeeNotEligible { reason: String },
}
