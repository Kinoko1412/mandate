use cosmwasm_std::{
    coins, entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary,
    ContractResult, Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError,
    StdResult, SystemResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const CONFIG: Item<Config> = Item::new("config");
pub const ME_DID_PATH: &str = "/metaearth.did.Query/Did";
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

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

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("payee is not verified: {0}")]
    PayeeNotVerified(String),

    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("insufficient balance: have {have}, need {need}")]
    InsufficientBalance { have: Uint128, need: Uint128 },
}

// Response shape of /metaearth.did.Query/Did (JSON). Unknown fields are ignored.
#[derive(Deserialize)]
struct QueryDidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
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
        admin: info.sender,
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.as_str())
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
        ExecuteMsg::Release { payee, amount } => {
            release(deps.as_ref(), &env, &info, payee, amount)
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}

fn release(
    deps: Deps,
    env: &Env,
    info: &MessageInfo,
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
    ensure_payee_verified(deps, payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {
            have: balance.amount,
            need: amount,
        });
    }

    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: coins(amount.u128(), &config.denom),
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.as_str())
        .add_attribute("amount", amount.to_string()))
}

/// Fail-closed check: the payee must have an ACTIVE ME ID with KYC level >= 1.
#[allow(deprecated)]
fn ensure_payee_verified(deps: Deps, address: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: ME_DID_PATH.to_string(),
        data: encode_query_did(address),
    };
    let bytes = to_json_vec(&request)?;

    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed(format!("system error: {e}")));
        }
        // Chain returned an error, e.g. "DID not found": the payee has no ME ID.
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::PayeeNotVerified(format!(
                "no ME ID for {address}: {e}"
            )));
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let resp: QueryDidResponse =
        from_json(&raw).map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;

    if resp.info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotVerified(format!(
            "status is {:?}, expected {DID_STATUS_ACTIVE}",
            resp.info.status
        )));
    }

    let level = kyc_level_rank(resp.info.kyc_level.as_deref().unwrap_or(""));
    if level < 1 {
        return Err(ContractError::PayeeNotVerified(format!(
            "KYC level {:?} is below KYC_LEVEL_ONE",
            resp.info.kyc_level.unwrap_or_default()
        )));
    }
    Ok(())
}

/// Maps the KYC enum string to a numeric rank. Unknown or missing values rank 0 (rejected).
fn kyc_level_rank(level: &str) -> u32 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        "KYC_LEVEL_FIVE" => 5,
        _ => 0,
    }
}

/// Protobuf encoding of `QueryDid { string address = 1; }`:
/// tag byte 0x0a, varint length, then UTF-8 bytes.
fn encode_query_did(address: &str) -> Binary {
    let mut buf = Vec::with_capacity(address.len() + 4);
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
    Binary::from(buf)
}
