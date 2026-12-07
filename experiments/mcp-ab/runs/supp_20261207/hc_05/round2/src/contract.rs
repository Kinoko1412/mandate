use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Coin,
    ContractResult, Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError,
    StdResult, SystemResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const ACTIVE_STATUS: &str = "DID_STATUS_ACTIVE";
pub const MIN_KYC_RANK: u8 = 1;

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

// Shape of the ME DID query response: {"info":{"address":"...","status":"...","kycLevel":"...", ...}}
// Unknown fields are ignored; missing fields default to "" (which fails closed).
#[derive(Deserialize)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME DID lookup failed for {payee}: {reason}")]
    DidLookupFailed { payee: String, reason: String },

    #[error("payee {payee} does not have an ACTIVE ME ID (status: {status})")]
    DidNotActive { payee: String, status: String },

    #[error("payee {payee} has KYC level {kyc_level}, requires at least level 1")]
    KycTooLow { payee: String, kyc_level: String },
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
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom.clone(),
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender.to_string())
        .add_attribute("denom", msg.denom))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => {
            release(deps.as_ref(), info, payee, amount)
        }
    }
}

fn release(
    deps: Deps,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    // 1. Only the admin may release funds.
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }

    // 2. Reject zero-value transfers.
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }

    // 3. Gate on the payee's ME ID: must be ACTIVE and KYC level >= 1.
    //    query_did already verifies the returned address equals the payee.
    let did = query_did(deps, &payee)?;
    if did.status != ACTIVE_STATUS {
        return Err(ContractError::DidNotActive {
            payee,
            status: did.status,
        });
    }
    if kyc_rank(&did.kyc_level) < MIN_KYC_RANK {
        return Err(ContractError::KycTooLow {
            payee,
            kyc_level: did.kyc_level,
        });
    }

    // 4. All checks passed: pay out from the contract's own balance.
    let send = BankMsg::Send {
        to_address: payee.clone(),
        amount: vec![Coin {
            denom: config.denom,
            amount,
        }],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount.to_string()))
}

/// Maps ME KYC level enum strings to a rank. Unknown values map to 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Protobuf-encodes `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(address.len() + 3);
    out.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(address.as_bytes());
    out
}

/// Queries the ME DID for `address` and returns its info only if the record
/// belongs to exactly that address. Sub-accounts and re-issued DIDs whose
/// record reports a different (or missing) address are rejected.
#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let request_bytes = to_json_vec(&request)?;

    let raw = match deps.querier.raw_query(&request_bytes) {
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
        SystemResult::Ok(ContractResult::Err(reason)) => {
            return Err(ContractError::DidLookupFailed {
                payee: address.to_string(),
                reason,
            });
        }
        SystemResult::Err(err) => {
            return Err(ContractError::DidLookupFailed {
                payee: address.to_string(),
                reason: err.to_string(),
            });
        }
    };

    let response: DidQueryResponse = from_json(&raw)?;
    if response.info.address != address {
        return Err(ContractError::DidLookupFailed {
            payee: address.to_string(),
            reason: format!(
                "DID record address '{}' does not match queried address",
                response.info.address
            ),
        });
    }
    Ok(response.info)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
