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

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive {},

    #[error("Payee KYC level {level} is below required level 1")]
    KycTooLow { level: u64 },

    #[error("DID record belongs to {found}, not to queried address {queried}")]
    DidAddressMismatch { queried: String, found: String },

    #[error("Could not verify payee ME ID: {reason}")]
    DidLookupFailed { reason: String },
}
