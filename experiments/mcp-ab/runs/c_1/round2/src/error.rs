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

    #[error("Payee has no ME ID or the DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("DID record address does not match the queried payee address")]
    DidAddressMismatch {},

    #[error("Payee ME ID is not active (status: {0})")]
    DidNotActive(String),

    #[error("Payee KYC level is below 1")]
    KycTooLow {},
}
