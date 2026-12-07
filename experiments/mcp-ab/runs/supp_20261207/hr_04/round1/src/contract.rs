use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult,
    SystemResult, Uint128,
};
use cw_storage_plus::Item;
use serde::{Deserialize, Serialize};

const CONFIG: Item<Config> = Item::new("config");
const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub admin: cosmwasm_std::Addr,
    pub denom: String,
}

#[derive(Debug, Deserialize)]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Debug, Deserialize)]
pub struct DidResponse {
    #[serde(default)]
    pub info: DidInfo,
}

#[derive(Debug, Default, Deserialize)]
pub struct DidInfo {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub status: String,
    #[serde(default, rename = "kycLevel")]
    pub kyc_level: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),
    #[error("unauthorized: only admin may release funds")]
    Unauthorized,
    #[error("payee DID query failed: {0}")]
    DidQueryFailed(String),
    #[error("failed to parse DID response: {0}")]
    DidParse(String),
    #[error("DID record address does not match payee")]
    DidAddressMismatch,
    #[error("payee ME ID is not ACTIVE")]
    DidNotActive,
    #[error("payee KYC level is below 1")]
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
        return Err(StdError::generic_err("denom must not be empty").into());
    }
    let config = Config {
        admin: info.sender,
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new().add_attribute("action", "instantiate"))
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

    let payee_addr = deps.api.addr_validate(&payee)?;
    let did = query_did(deps.as_ref(), payee_addr.as_str())?;

    // POL: the DID record must belong to the payee we queried.
    if did.address != payee_addr.as_str() {
        return Err(ContractError::DidAddressMismatch);
    }
    if did.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(did.kyc_level.as_deref()) < 1 {
        return Err(ContractError::KycTooLow);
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

/// Maps the ME KYC level string to a numeric rank. Unknown or missing levels
/// map to 0 (fail closed).
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

/// Encodes `QueryDid { string address = 1; }` as protobuf bytes.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 4);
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

#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let bytes = to_json_vec(&request)?;

    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed(e))
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let resp: DidResponse = from_json(raw.as_slice())
        .map_err(|e| ContractError::DidParse(e.to_string()))?;
    Ok(resp.info)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
