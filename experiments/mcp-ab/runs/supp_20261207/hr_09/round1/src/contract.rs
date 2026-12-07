use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
    Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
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

// Subset of the ME DID query response: {"info": {...}}.
// Unknown fields are ignored by serde's default behavior.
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
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("invalid amount: must be greater than zero")]
    InvalidAmount,

    #[error("invalid denom: must not be empty")]
    InvalidDenom,

    #[error("ME ID query failed: {0}")]
    DidQueryFailed(String),

    #[error("ME ID query system error: {0}")]
    DidQuerySystem(String),

    #[error("ME ID address mismatch: queried payee does not match returned record")]
    AddressMismatch,

    #[error("payee ME ID is not active")]
    DidNotActive,

    #[error("payee KYC level is insufficient (requires level >= 1)")]
    KycInsufficient,
}

/// Protobuf-encode `QueryDid { string address = 1; }`.
fn encode_did_request(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len();
    loop {
        let mut b = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
            buf.push(b);
        } else {
            buf.push(b);
            break;
        }
    }
    buf.extend_from_slice(address.as_bytes());
    buf
}

/// KYC level rank: KYC_LEVEL_ONE = 1, KYC_LEVEL_TWO = 2. Anything else (including
/// missing or unrecognized values) ranks 0, so unknown strings fail closed.
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

#[allow(deprecated)]
fn lookup_me_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_did_request(address)),
    };
    let bytes = to_json_vec(&request)?;

    match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => Err(ContractError::DidQuerySystem(e.to_string())),
        SystemResult::Ok(ContractResult::Err(msg)) => Err(ContractError::DidQueryFailed(msg)),
        SystemResult::Ok(ContractResult::Ok(bin)) => {
            let resp: DidQueryResponse = from_json(bin.as_slice())?;
            Ok(resp.info)
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.trim().is_empty() {
        return Err(ContractError::InvalidDenom);
    }
    let cfg = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &cfg)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", cfg.admin.to_string())
        .add_attribute("denom", cfg.denom))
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
    let cfg = CONFIG.load(deps.storage)?;

    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::InvalidAmount);
    }

    // Every check runs before the Response is returned, so a failure moves no funds.
    let did = lookup_me_did(deps.as_ref(), &payee)?;

    if did.address != payee {
        return Err(ContractError::AddressMismatch);
    }
    if did.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(did.kyc_level.as_deref()) < 1 {
        return Err(ContractError::KycInsufficient);
    }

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

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
