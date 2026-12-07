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
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
pub const MIN_KYC_LEVEL: u8 = 1;

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    pub admin: Addr,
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ConfigResponse {
    pub admin: String,
    pub denom: String,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,
    #[error("invalid denom")]
    InvalidDenom,
    #[error("payee address is empty")]
    EmptyPayee,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),
    #[error("payee is not an ACTIVE ME ID with KYC level >= 1: {0}")]
    PayeeNotVerified(String),
}

// Response of /metaearth.did.Query/Did (JSON). Only the fields we need are read;
// unknown fields are ignored.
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
    #[serde(rename = "sub_account", default)]
    sub_account: String,
}

/// Protobuf-encode `QueryDid { string address = 1; }`.
pub fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len() as u64;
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

/// Maps the KYC level enum string to a number. Unknown or missing values map to 0 (fail closed).
fn kyc_level_value(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        _ => 0,
    }
}

/// Fails closed: any query error, parse error, address mismatch, sub-account,
/// non-ACTIVE status or KYC level < 1 is an error.
#[allow(deprecated)]
fn verify_payee(deps: &Deps<'_>, payee: &str) -> Result<(), ContractError> {
    if payee.is_empty() {
        return Err(ContractError::EmptyPayee);
    }

    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request)?;

    let bin: Binary = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::PayeeNotVerified(e));
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let resp: DidQueryResponse = from_json(&bin).map_err(|e| {
        ContractError::PayeeNotVerified(format!("unparseable DID response: {e}"))
    })?;

    // The returned record must belong to the address we queried.
    if resp.info.address != payee {
        return Err(ContractError::PayeeNotVerified(format!(
            "DID record belongs to '{}', not the queried payee",
            resp.info.address
        )));
    }

    // Sub-accounts are not found by the Did query; reject them explicitly.
    if !resp.info.sub_account.is_empty() {
        return Err(ContractError::PayeeNotVerified(
            "payee is a sub-account".to_string(),
        ));
    }

    if resp.info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotVerified(format!(
            "DID status is '{}'",
            resp.info.status
        )));
    }

    let level = kyc_level_value(&resp.info.kyc_level);
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::PayeeNotVerified(format!(
            "KYC level '{}' is below minimum",
            resp.info.kyc_level
        )));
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
        return Err(ContractError::InvalidDenom);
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
        ExecuteMsg::Release { payee, amount } => release(deps.as_ref(), info, payee, amount),
    }
}

fn release(
    deps: Deps<'_>,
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

    verify_payee(&deps, &payee)?;

    let send = BankMsg::Send {
        to_address: payee.clone(),
        amount: vec![Coin {
            denom: config.denom.clone(),
            amount,
        }],
    };

    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount.to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps<'_>, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: cfg.admin.to_string(),
                denom: cfg.denom,
            })
        }
    }
}
