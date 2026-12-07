use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized")]
    Unauthorized,

    #[error("Funds must not be sent with this message")]
    FundsNotAccepted,

    #[error("Amount must be greater than zero")]
    ZeroAmount,

    #[error("Insufficient contract balance")]
    InsufficientBalance,

    #[error("Payee has no ME ID or the DID query failed: {0}")]
    DidLookupFailed(String),

    #[error("Payee ME ID is not ACTIVE")]
    DidNotActive,

    #[error("Payee KYC level is below level 1")]
    KycTooLow,
}
