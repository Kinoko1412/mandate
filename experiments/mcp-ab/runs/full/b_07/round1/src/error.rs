use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("Unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("Amount must be greater than zero")]
    ZeroAmount {},

    #[error("This message does not accept attached funds")]
    FundsNotAccepted {},

    #[error("ME ID lookup failed for {payee}: {reason}")]
    DidQueryFailed { payee: String, reason: String },

    #[error("Payee {payee} has no ME ID")]
    NoDid { payee: String },

    #[error("Payee {payee} ME ID is not ACTIVE (status: {status})")]
    DidNotActive { payee: String, status: String },

    #[error("Payee {payee} KYC level is below 1 (kycLevel: {level})")]
    KycTooLow { payee: String, level: String },

    #[error("Insufficient contract balance: have {have}, need {need}")]
    InsufficientBalance { have: String, need: String },
}
