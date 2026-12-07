use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("insufficient contract balance")]
    InsufficientFunds {},

    #[error("ME ID lookup failed: {reason}")]
    DidLookupFailed { reason: String },

    #[error("ME ID address does not match payee")]
    DidAddressMismatch {},

    #[error("payee ME ID is not active")]
    DidNotActive {},

    #[error("payee ME ID KYC level is below level 1")]
    KycTooLow {},
}
