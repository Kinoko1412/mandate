use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
    Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID gRPC query path, used through the Stargate query router.
pub const ME_DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// Minimum KYC level a payee must hold (KYC_LEVEL_ONE = 1).
pub const MIN_KYC_LEVEL: u8 = 1;
/// Status string that means the ME ID is live.
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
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

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,
    #[error("denom must not be empty")]
    EmptyDenom,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("payee ME ID lookup failed: {0}")]
    DidLookupFailed(String),
    #[error("payee ME ID is not active")]
    DidNotActive,
    #[error("payee KYC level is below the required minimum")]
    KycTooLow,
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
        .add_attribute("admin", config.admin.as_str())
        .add_attribute("denom", config.denom.clone()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps, info, payee, amount),
    }
}

fn release(
    deps: DepsMut,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Gate: payee must have an ACTIVE ME ID with KYC level >= MIN_KYC_LEVEL.
    // Any lookup failure (including "DID not found", address mismatch,
    // or sub-account) denies the release.
    ensure_payee_verified(deps.as_ref(), payee_addr.as_str())?;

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
        .add_attribute("payee", payee_addr.to_string())
        .add_attribute("amount", amount.to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}

#[derive(Deserialize)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    sub_account: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: Option<String>,
}

fn ensure_payee_verified(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let info = query_did(deps, payee)?;
    if info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_level_value(info.kyc_level.as_deref()) < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow);
    }
    Ok(())
}

/// Maps the KYC level string to a number. Unknown or missing values map to 0
/// (fail closed).
fn kyc_level_value(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

/// Queries the ME DID for `address` and returns the record only if it
/// belongs to exactly that address and is not a sub-account.
#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: ME_DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let bytes = to_json_vec(&request)?;
    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => return Err(ContractError::DidLookupFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidLookupFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidQueryResponse = from_json(raw.as_slice())?;
    if resp.info.address != address {
        return Err(ContractError::DidLookupFailed(
            "returned DID record does not belong to the queried address".to_string(),
        ));
    }
    if !resp.info.sub_account.is_empty() {
        return Err(ContractError::DidLookupFailed(
            "payee is a sub-account, not a primary ME ID".to_string(),
        ));
    }
    Ok(resp.info)
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 4);
    // field 1, wire type 2 (length-delimited)
    out.push(0x0a);
    let mut len = bytes.len();
    while len >= 0x80 {
        out.push(((len as u8) & 0x7f) | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(bytes);
    out
}
