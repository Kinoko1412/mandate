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

    #[error("Payee has no verifiable ME ID: {reason}")]
    DidQueryFailed { reason: String },

    #[error("DID record address does not match the queried payee address")]
    DidAddressMismatch {},

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level is below 1")]
    KycTooLow {},
}
