use cosmwasm_std::StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized {},

    #[error("denom must not be empty")]
    EmptyDenom {},

    #[error("amount must be greater than zero")]
    ZeroAmount {},

    #[error("payee is not an ACTIVE ME ID with KYC level >= 1: {reason}")]
    PayeeNotVerified { reason: String },
}
