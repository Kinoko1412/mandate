use cosmwasm_std::{
    entry_point, from_json, to_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
    Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID gRPC query path (Stargate).
pub const DID_PATH: &str = "/metaearth.did.Query/Did";
/// Required DID status.
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct Config {
    pub admin: cosmwasm_std::Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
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
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME DID query failed for {address}: {reason}")]
    DidQueryFailed { address: String, reason: String },

    #[error("payee {address} is not eligible: {reason}")]
    PayeeNotEligible { address: String, reason: String },
}

/// Response of `/metaearth.did.Query/Did`, e.g.
/// {"info":{"did":"...","status":"DID_STATUS_ACTIVE","kycLevel":"KYC_LEVEL_TWO",...}}
/// Unknown fields are ignored; missing fields fall back to empty strings (fail closed).
#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
}

/// Encode `QueryDid { string address = 1; }` as protobuf bytes.
fn encode_did_request(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 8);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
    buf.extend_from_slice(address.as_bytes());
    buf
}

fn did_query_failed(address: &str, reason: impl Into<String>) -> ContractError {
    ContractError::DidQueryFailed {
        address: address.to_string(),
        reason: reason.into(),
    }
}

fn payee_not_eligible(address: &str, reason: impl Into<String>) -> ContractError {
    ContractError::PayeeNotEligible {
        address: address.to_string(),
        reason: reason.into(),
    }
}

/// Map a KYC level enum string to a numeric rank. Unknown or missing levels map to 0.
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        _ => 0,
    }
}

/// Fetch the ME ID info for `address` via the Stargate query. Any failure is an error.
#[allow(deprecated)]
fn fetch_did_info(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_did_request(address)),
    };
    let raw = to_json_vec(&request)?;

    let response: Binary = match deps.querier.raw_query(&raw) {
        // System-level failure: the query could not be processed at all.
        SystemResult::Err(e) => return Err(did_query_failed(address, format!("system error: {e}"))),
        // Chain-level failure, e.g. "DID not found" for an address without an ME ID.
        SystemResult::Ok(ContractResult::Err(e)) => return Err(did_query_failed(address, e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let parsed: DidResponse = from_json(response.as_slice())
        .map_err(|e| did_query_failed(address, format!("cannot parse response: {e}")))?;
    Ok(parsed.info)
}

/// The only eligibility rule: ACTIVE ME ID with KYC level >= 1.
fn ensure_payee_eligible(deps: Deps, address: &str) -> Result<(), ContractError> {
    let info = fetch_did_info(deps, address)?;
    if info.status != DID_STATUS_ACTIVE {
        return Err(payee_not_eligible(
            address,
            format!("DID status is '{}', expected {}", info.status, DID_STATUS_ACTIVE),
        ));
    }
    let rank = kyc_rank(&info.kyc_level);
    if rank < 1 {
        return Err(payee_not_eligible(
            address,
            format!("KYC level '{}' is below the required level 1", info.kyc_level),
        ));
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
        return Err(ContractError::Std(StdError::generic_err("denom must not be empty")));
    }
    let config = Config {
        admin: info.sender,
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.as_str())
        .add_attribute("denom", config.denom.as_str()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps.as_ref(), info, payee, amount),
    }
}

fn release(
    deps: Deps,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    // 1. Only the admin may call release.
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }

    // 2. Amount must be positive.
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }

    // 3. Payee must be a valid address and have an eligible ME ID.
    let payee_addr = deps.api.addr_validate(&payee)?;
    ensure_payee_eligible(deps, payee_addr.as_str())?;

    // 4. Only now is a BankMsg emitted; any earlier error moves no funds.
    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: vec![Coin {
            denom: config.denom.clone(),
            amount,
        }],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.as_str())
        .add_attribute("amount", amount.to_string())
        .add_attribute("denom", config.denom))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_binary(&CONFIG.load(deps.storage)?),
    }
}
