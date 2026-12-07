use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Coin,
    ContractResult, Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError,
    StdResult, SystemResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID gRPC query path (Stargate).
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// The only DID status that counts as live.
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("payee {0} does not have an active ME ID with KYC level >= 1")]
    PayeeNotEligible(String),

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("contract balance is insufficient")]
    InsufficientBalance,

    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("invalid ME DID response: {0}")]
    InvalidDidResponse(String),
}

/// Top-level JSON returned by `/metaearth.did.Query/Did`.
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    address: String,
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
    #[serde(default)]
    sub_account: String,
}

/// Protobuf-encode `QueryDid { string address = 1; }`.
fn encode_did_request(address: &str) -> Binary {
    let mut buf: Vec<u8> = Vec::with_capacity(address.len() + 4);
    // field 1, wire type 2 (length-delimited)
    buf.push(0x0a);
    // varint length
    let mut len = address.len();
    loop {
        let low = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            buf.push(low);
            break;
        }
        buf.push(low | 0x80);
    }
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

/// Queries the ME DID for `address` and returns the record only if it
/// belongs to exactly that address and is a primary (non-sub) account.
#[allow(deprecated)]
fn query_did_info(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_did_request(address),
    };
    let bytes = to_json_vec(&request)?;
    let raw: Binary = match deps.querier.raw_query(&bytes) {
        // The system could not process the query at all.
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        // The chain returned an error, e.g. "DID not found": no ME ID, so not eligible.
        SystemResult::Ok(ContractResult::Err(_)) => {
            return Err(ContractError::PayeeNotEligible(address.to_string()))
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };
    let resp: DidQueryResponse =
        from_json(&raw).map_err(|e| ContractError::InvalidDidResponse(e.to_string()))?;
    let info = resp.info;

    // The record must belong to the address we asked about. A mismatch means the
    // DID record is not this account's, so the data cannot be trusted.
    if info.address != address {
        return Err(ContractError::InvalidDidResponse(format!(
            "address mismatch: expected {}, got {}",
            address, info.address
        )));
    }
    // Sub-accounts are not primary ME IDs; reject them explicitly.
    if !info.sub_account.is_empty() {
        return Err(ContractError::PayeeNotEligible(address.to_string()));
    }
    Ok(info)
}

/// KYC level rank: ONE => 1, TWO => 2; missing or unknown values => 0 (fail closed).
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

fn ensure_eligible(info: &DidInfo, payee: &str) -> Result<(), ContractError> {
    if info.status != DID_STATUS_ACTIVE || kyc_rank(info.kyc_level.as_deref()) < 1 {
        return Err(ContractError::PayeeNotEligible(payee.to_string()));
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.trim().is_empty() {
        return Err(StdError::generic_err("denom must not be empty").into());
    }
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender.to_string())
        .add_attribute("denom", config.denom))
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
    env: Env,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }

    // query_did_info checks the record's address and sub-account status against payee.
    let did = query_did_info(deps.as_ref(), payee_addr.as_str())?;
    ensure_eligible(&did, payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance);
    }

    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: vec![Coin {
            denom: config.denom,
            amount,
        }],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.to_string())
        .add_attribute("amount", amount.to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
