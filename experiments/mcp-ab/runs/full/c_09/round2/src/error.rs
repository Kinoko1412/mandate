use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized: only the admin may call this")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("Insufficient contract balance")]
    InsufficientFunds {},

    #[error("ME ID lookup failed: {reason}")]
    DidQueryFailed { reason: String },

    #[error("ME ID record address does not match the payee address")]
    DidAddressMismatch {},

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level is below 1")]
    KycTooLow {},
}
