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

    #[error("ME ID query failed: {reason}")]
    DidQueryFailed { reason: String },

    #[error("ME ID record address does not match payee")]
    AddressMismatch {},

    #[error("ME ID is not active")]
    DidNotActive {},

    #[error("ME ID KYC level is insufficient")]
    KycTooLow {},
}
