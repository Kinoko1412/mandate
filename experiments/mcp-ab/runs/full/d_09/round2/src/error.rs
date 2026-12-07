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

    #[error("Insufficient contract balance")]
    InsufficientBalance {},

    #[error("DID query failed or returned an unparseable response: {0}")]
    DidQueryFailed(String),

    #[error("DID record address {got} does not match queried address {queried}")]
    DidAddressMismatch { got: String, queried: String },

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level {got} is below required level {required}")]
    KycTooLow { got: u64, required: u64 },
}
