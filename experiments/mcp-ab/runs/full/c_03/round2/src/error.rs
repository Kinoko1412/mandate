use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("insufficient contract balance")]
    InsufficientBalance {},

    #[error("ME ID lookup failed for payee: {reason}")]
    DidQueryFailed { reason: String },

    #[error("ME ID record address does not match the queried payee address")]
    DidAddressMismatch {},

    #[error("payee is a sub-account, which is not accepted")]
    SubAccountNotAllowed {},

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("payee KYC level is below 1")]
    KycTooLow {},
}
