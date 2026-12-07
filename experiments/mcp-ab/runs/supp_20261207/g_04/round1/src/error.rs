use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized {},

    #[error("Invalid amount")]
    InvalidAmount {},

    #[error("Invalid denom")]
    InvalidDenom {},

    #[error("Payee has no ME ID or DID query failed")]
    DidQueryFailed {},

    #[error("Payee ME ID response invalid or mismatched")]
    DidInvalid {},

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level insufficient")]
    KycInsufficient {},
}
