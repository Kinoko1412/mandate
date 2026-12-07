use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Do not attach funds to release")]
    FundsNotAllowed {},

    #[error("Invalid denom")]
    InvalidDenom {},

    #[error("ME ID check failed: {reason}")]
    DidCheckFailed { reason: String },
}
