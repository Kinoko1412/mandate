use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
    Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID gRPC query path (Stargate).
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// Required status and KYC rank for a payee.
pub const REQUIRED_STATUS: &str = "DID_STATUS_ACTIVE";
pub const MIN_KYC_RANK: u8 = 1;

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),
    #[error("unauthorized: only admin may release funds")]
    Unauthorized,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("ME DID lookup failed: {0}")]
    DidLookupFailed(String),
    #[error("ME DID record address does not match payee")]
    DidAddressMismatch,
    #[error("payee ME ID is not active")]
    DidNotActive,
    #[error("payee KYC level below required minimum")]
    KycTooLow,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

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

/// JSON response of `/metaearth.did.Query/Did`: `{"info": {...}}`.
/// Unknown fields (pubkey, regionId, sub_account, did, ...) are ignored by serde.
#[derive(Deserialize, Debug)]
pub struct DidResponse {
    pub info: DidInfo,
}

#[derive(Deserialize, Debug)]
pub struct DidInfo {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub status: String,
    #[serde(rename = "kycLevel", default)]
    pub kyc_level: Option<String>,
}

/// Minimal protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_did_request(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 4);
    out.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = bytes.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(bytes);
    out
}

fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        // Unverified or unrecognised level: fail closed.
        _ => 0,
    }
}

#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_did_request(address)),
    };
    let bytes = to_json_vec(&request)?;
    match deps.querier.raw_query(&bytes) {
        // System-level failure (query could not be processed).
        SystemResult::Err(e) => Err(ContractError::DidLookupFailed(e.to_string())),
        // Chain handler returned an error, e.g. "DID not found".
        SystemResult::Ok(ContractResult::Err(e)) => Err(ContractError::DidLookupFailed(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => {
            let resp: DidResponse =
                from_json(&bin).map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;
            Ok(resp.info)
        }
    }
}

/// Payee must have an ACTIVE ME ID with KYC rank >= MIN_KYC_RANK,
/// and the DID record must belong to the queried payee address.
fn ensure_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let did = query_did(deps, payee)?;
    if did.address != payee {
        return Err(ContractError::DidAddressMismatch);
    }
    if did.status != REQUIRED_STATUS {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(did.kyc_level.as_deref()) < MIN_KYC_RANK {
        return Err(ContractError::KycTooLow);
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
    // All checks happen before any BankMsg is created; on error no funds move.
    ensure_payee_eligible(deps, payee_addr.as_str())?;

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
