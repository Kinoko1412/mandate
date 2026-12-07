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

    #[error("ME ID query failed for payee: {0}")]
    DidQuery(String),

    #[error("Payee ME ID record address does not match the payee address")]
    AddressMismatch {},

    #[error("Payee ME ID is not active")]
    DidNotActive {},

    #[error("Payee KYC level is insufficient (need at least level 1)")]
    KycInsufficient {},
}
