use cosmwasm_std::{
    entry_point, from_json, to_binary, to_json_vec, Addr, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult,
    SystemResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Full gRPC method name of the ME DID query (Stargate).
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// Only this status counts as a live ME ID.
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
/// Minimum KYC level required for a payee.
pub const MIN_KYC_LEVEL: u8 = 1;

const CONFIG: Item<Config> = Item::new("config");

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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct ConfigResponse {
    pub admin: Addr,
    pub denom: String,
}

/// Subset of the ME DID query response: {"info":{"address":...,"status":...,"kycLevel":...,...}}
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default, rename = "kycLevel")]
    kyc_level: Option<String>,
    #[serde(default)]
    sub_account: Option<String>,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("payee is not a verified ME ID: {0}")]
    PayeeNotVerified(String),

    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("invalid ME DID query response: {0}")]
    InvalidDidResponse(String),

    #[error("ME DID record address '{returned}' does not match queried address '{queried}'")]
    DidAddressMismatch { queried: String, returned: String },

    #[error("denom must not be empty")]
    EmptyDenom,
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
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.to_string())
        .add_attribute("denom", config.denom))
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

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: config.admin,
                denom: config.denom,
            })
        }
    }
}

fn release(
    deps: Deps,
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

    // Gate: the payee must be an ACTIVE ME ID with KYC level >= MIN_KYC_LEVEL.
    // Any error here returns before a BankMsg is created, so no funds move.
    ensure_payee_verified(deps, &payee_addr)?;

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
        .add_attribute("amount", amount.to_string())
        .add_attribute("denom", config.denom))
}

fn ensure_payee_verified(deps: Deps, payee: &Addr) -> Result<(), ContractError> {
    // query_did already checks that the returned record belongs to `payee`
    // and is not a sub-account.
    let did = query_did(deps, payee.as_str())?;

    let status = did.status.as_deref().unwrap_or("");
    if status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotVerified(format!(
            "status is '{}', expected {}",
            status, DID_STATUS_ACTIVE
        )));
    }

    // Unknown or missing KYC strings map to 0 (fail closed).
    let rank = kyc_level_rank(did.kyc_level.as_deref());
    if rank < MIN_KYC_LEVEL {
        return Err(ContractError::PayeeNotVerified(format!(
            "KYC level {:?} is below required level {}",
            did.kyc_level, MIN_KYC_LEVEL
        )));
    }
    Ok(())
}

/// Maps the string KYC enum to a numeric rank. Unknown values rank 0.
fn kyc_level_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

/// Calls the chain's ME DID Stargate query for `address` and returns the record.
/// Fails if the returned record's address differs from `address`, or if the
/// record is a sub-account (sub-accounts are not the payee's own ME ID).
#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let raw = to_json_vec(&request)?;
    let response = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };
    let parsed: DidQueryResponse = from_json(&response)
        .map_err(|e| ContractError::InvalidDidResponse(e.to_string()))?;
    let info = parsed.info;

    let returned = info.address.as_deref().unwrap_or("");
    if returned != address {
        return Err(ContractError::DidAddressMismatch {
            queried: address.to_string(),
            returned: returned.to_string(),
        });
    }

    let sub_account = info.sub_account.as_deref().unwrap_or("");
    if !sub_account.is_empty() {
        return Err(ContractError::PayeeNotVerified(
            "payee is a sub-account, not a primary ME ID".to_string(),
        ));
    }

    Ok(info)
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 3);
    // field 1, wire type 2 (length-delimited)
    buf.push(0x0a);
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
