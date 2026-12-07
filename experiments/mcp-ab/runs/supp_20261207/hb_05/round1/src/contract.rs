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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

const CONFIG: Item<Config> = Item::new("config");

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

    #[error("DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("payee has no ME ID: {0}")]
    PayeeNoDid(String),

    #[error("payee ME ID is not ACTIVE (status: {0})")]
    PayeeNotActive(String),

    #[error("payee KYC level too low (level: {0:?}); need >= KYC_LEVEL_ONE")]
    PayeeKycTooLow(String),
}

#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
}

/// Maps a KYC level enum name to a rank. Unknown or missing levels map to 0 (fail closed).
fn kyc_rank(level: &str) -> u32 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        _ => 0,
    }
}

/// Protobuf-encodes `QueryDid { string address = 1; }`.
fn encode_did_request(address: &str) -> Binary {
    let mut out: Vec<u8> = vec![0x0a];
    let mut len = address.len() as u64;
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
    Binary::from(out)
}

/// Returns Ok only if the payee's ME ID is ACTIVE and KYC level >= 1.
#[allow(deprecated)]
fn check_payee_did(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_did_request(payee),
    };
    let bytes = to_json_vec(&request)?;

    let resp: Binary = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::PayeeNoDid(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let parsed: DidResponse =
        from_json(&resp).map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;

    if parsed.info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotActive(parsed.info.status));
    }
    if kyc_rank(&parsed.info.kyc_level) < 1 {
        return Err(ContractError::PayeeKycTooLow(parsed.info.kyc_level));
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
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender))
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
            let config = CONFIG.load(deps.storage)?;
            if info.sender != config.admin {
                return Err(ContractError::Unauthorized);
            }

            let payee_addr = deps.api.addr_validate(&payee)?;
            check_payee_did(deps.as_ref(), payee_addr.as_str())?;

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
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
