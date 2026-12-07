use cosmwasm_std::{
    entry_point, to_json_binary, to_json_vec, from_json, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult,
    SystemResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// ME DID Stargate query path (gRPC method).
const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    pub admin: cosmwasm_std::Addr,
    pub denom: String,
}

const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Debug, thiserror::Error)]
pub enum ContractError {
    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("invalid payee address: {0}")]
    InvalidPayee(String),
    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),
    #[error("payee not eligible: {0}")]
    PayeeNotEligible(String),
    #[error("{0}")]
    Std(#[from] StdError),
}

/// Response of `/metaearth.did.Query/Did` (JSON). Unknown/missing fields
/// default to empty, which fails closed in the checks below.
#[derive(Deserialize)]
struct QueryDidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
}

/// Protobuf-encode `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 8);
    out.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = bytes.len();
    loop {
        let mut b = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
            out.push(b);
        } else {
            out.push(b);
            break;
        }
    }
    out.extend_from_slice(bytes);
    out
}

/// Maps the KYC enum string to a numeric rank. Unknown or missing = 0 (fail closed).
fn kyc_rank(kyc: &str) -> u32 {
    match kyc {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Queries the ME DID module and enforces: record exists, address matches the
/// queried payee, status ACTIVE, and KYC level >= 1.
#[allow(deprecated)]
fn check_payee_eligible(deps: Deps, payee: &cosmwasm_std::Addr) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee.as_str())),
    };
    let raw = to_json_vec(&request)?;

    let resp: Binary = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed(format!("system error: {e}")));
        }
        // Chain-side error, e.g. "DID not found": payee has no ME ID.
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::PayeeNotEligible(format!("no ME ID: {e}")));
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let parsed: QueryDidResponse = from_json(&resp)
        .map_err(|e| ContractError::DidQueryFailed(format!("bad response: {e}")))?;
    let info = parsed
        .info
        .ok_or_else(|| ContractError::PayeeNotEligible("empty DID record".to_string()))?;

    if info.address != payee.as_str() {
        return Err(ContractError::PayeeNotEligible(
            "DID record address does not match payee".to_string(),
        ));
    }
    if info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotEligible(format!(
            "DID status is {:?}, not ACTIVE",
            info.status
        )));
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::PayeeNotEligible(format!(
            "KYC level {:?} is below required level 1",
            info.kyc_level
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
    let cfg = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &cfg)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender.to_string())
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
        ExecuteMsg::Release { payee, amount } => release(deps.as_ref(), info, payee, amount),
    }
}

fn release(
    deps: Deps,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps
        .api
        .addr_validate(&payee)
        .map_err(|e| ContractError::InvalidPayee(e.to_string()))?;

    // Any failure here returns Err before a BankMsg is created: no funds move.
    check_payee_eligible(deps, &payee_addr)?;

    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: vec![Coin {
            denom: cfg.denom,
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
