use cosmwasm_std::{
    entry_point, from_json, to_binary, to_json_vec, Addr, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult,
    SystemResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Full gRPC method name of the ME DID query.
pub const ME_DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// Minimum KYC level required to receive funds.
pub const MIN_KYC_LEVEL: u8 = 1;

pub const CONFIG: Item<Config> = Item::new("config");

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
    #[error("ME DID lookup failed for {payee}: {reason}")]
    DidLookupFailed { payee: String, reason: String },
    #[error("payee {payee} is not ACTIVE on ME DID (status: {status})")]
    PayeeNotActive { payee: String, status: String },
    #[error("payee {payee} KYC level {level} is below required level {required}")]
    PayeeKycTooLow { payee: String, level: u8, required: u8 },
}

/// Response shape of `/metaearth.did.Query/Did` (JSON).
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
}

/// protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = vec![0x0a];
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

/// Maps the string enum to a number. Unknown or missing levels map to 0 (fail closed).
fn kyc_level_number(kyc: &str) -> u8 {
    match kyc {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

#[allow(deprecated)]
fn query_did_info(deps: Deps, payee: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: ME_DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let bytes = to_json_vec(&request)?;
    let response = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidLookupFailed {
                payee: payee.to_string(),
                reason: format!("system error: {e}"),
            })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidLookupFailed {
                payee: payee.to_string(),
                reason: format!("chain error: {e}"),
            })
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let parsed: DidQueryResponse = from_json(&response)?;
    Ok(parsed.info)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.is_empty() {
        return Err(StdError::generic_err("denom must not be empty").into());
    }
    let config = Config {
        admin: info.sender.clone(),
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

    let did = query_did_info(deps, payee_addr.as_str())?;
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::PayeeNotActive {
            payee: payee_addr.to_string(),
            status: did.status,
        });
    }
    let level = kyc_level_number(&did.kyc_level);
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::PayeeKycTooLow {
            payee: payee_addr.to_string(),
            level,
            required: MIN_KYC_LEVEL,
        });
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
        .add_attribute("payee", payee_addr.as_str())
        .add_attribute("amount", amount.to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_binary(&CONFIG.load(deps.storage)?),
    }
}
