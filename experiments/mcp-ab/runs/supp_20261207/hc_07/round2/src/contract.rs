use cosmwasm_std::{
    entry_point, to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, Uint128,
};
use cw_storage_plus::Item;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
pub const MIN_KYC_RANK: u8 = 1;

const CONFIG: Item<Config> = Item::new("config");

#[derive(Debug, Error)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] cosmwasm_std::StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("invalid payee address: {0}")]
    InvalidPayee(String),

    #[error("ME ID lookup failed for {payee}: {reason}")]
    DidLookupFailed { payee: String, reason: String },

    #[error("payee {payee} ME ID is not active (status: {status})")]
    DidNotActive { payee: String, status: String },

    #[error("payee {payee} KYC level too low (level: {level})")]
    KycTooLow { payee: String, level: String },

    #[error("DID query for {queried} returned a record for {returned}")]
    DidAddressMismatch { queried: String, returned: String },

    #[error("payee {payee} is a sub-account; sub-accounts are not allowed as payees")]
    SubAccountNotAllowed { payee: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ConfigResponse {
    pub admin: String,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

// Response of /metaearth.did.Query/Did (JSON). Unknown fields are ignored.
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug, Default)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
    #[serde(default)]
    sub_account: String,
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.trim().is_empty() {
        return Err(ContractError::EmptyDenom);
    }
    let cfg = Config {
        admin: info.sender.clone(),
        denom: msg.denom.clone(),
    };
    CONFIG.save(deps.storage, &cfg)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", cfg.admin.to_string())
        .add_attribute("denom", cfg.denom.clone()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps, env, info, payee, amount),
    }
}

fn release(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }

    // Fail closed: any lookup error or failed rule returns Err before any BankMsg is built.
    check_payee_kyc(deps.as_ref(), &payee)?;

    let send = BankMsg::Send {
        to_address: payee.clone(),
        amount: vec![Coin {
            denom: cfg.denom.clone(),
            amount,
        }],
    };

    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount.to_string())
        .add_attribute("denom", cfg.denom))
}

#[allow(deprecated)]
fn check_payee_kyc(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let data = encode_did_query(payee)?;
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data,
    };
    let resp: DidQueryResponse = deps.querier.query(&request).map_err(|e| {
        ContractError::DidLookupFailed {
            payee: payee.to_string(),
            reason: e.to_string(),
        }
    })?;

    let did = resp.info;

    // The chain may return a record for a different address (e.g. re-issued DID).
    // Only accept the record if it belongs to the exact address we queried.
    if did.address != payee {
        return Err(ContractError::DidAddressMismatch {
            queried: payee.to_string(),
            returned: did.address,
        });
    }
    // Sub-accounts are not reachable via the Did query; reject them explicitly.
    if !did.sub_account.is_empty() {
        return Err(ContractError::SubAccountNotAllowed {
            payee: payee.to_string(),
        });
    }
    if did.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {
            payee: payee.to_string(),
            status: did.status,
        });
    }
    if kyc_rank(&did.kyc_level) < MIN_KYC_RANK {
        return Err(ContractError::KycTooLow {
            payee: payee.to_string(),
            level: did.kyc_level,
        });
    }
    Ok(())
}

// QueryDid { string address = 1; } encoded as protobuf.
// Field 1, wire type 2 => tag 0x0a. Addresses shorter than 128 bytes use a one-byte length.
fn encode_did_query(address: &str) -> Result<Binary, ContractError> {
    if address.is_empty() {
        return Err(ContractError::InvalidPayee(address.to_string()));
    }
    let len = u8::try_from(address.len())
        .ok()
        .filter(|l| *l < 0x80)
        .ok_or_else(|| ContractError::InvalidPayee(address.to_string()))?;
    let mut buf = Vec::with_capacity(address.len() + 2);
    buf.push(0x0a);
    buf.push(len);
    buf.extend_from_slice(address.as_bytes());
    Ok(Binary::from(buf))
}

fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        // Unknown or missing level: treated as unverified (fail closed).
        _ => 0,
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: cfg.admin.into_string(),
                denom: cfg.denom,
            })
        }
    }
}
