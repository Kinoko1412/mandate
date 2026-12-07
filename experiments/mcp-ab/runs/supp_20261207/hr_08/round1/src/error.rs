use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("payee address must not be empty")]
    EmptyPayee,

    #[error("ME ID lookup failed for {address}: {reason}")]
    DidLookupFailed { address: String, reason: String },

    #[error("record address {returned} does not match payee {payee}")]
    DidAddressMismatch { payee: String, returned: String },

    #[error("ME ID for {address} is not active (status: {status})")]
    DidNotActive { address: String, status: String },

    #[error("KYC level too low for {address}: need >= 1, got {level}")]
    KycTooLow { address: String, level: u32 },
}
