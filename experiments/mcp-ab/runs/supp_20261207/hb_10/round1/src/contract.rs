use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Coin,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult,
    SystemResult, Addr, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const ME_DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const ME_DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
const MIN_KYC_RANK: u8 = 1;

const CONFIG: Item<Config> = Item::new("config");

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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct ConfigResponse {
    pub admin: String,
    pub denom: String,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME DID lookup failed: {0}")]
    DidLookupFailed(String),

    #[error("ME DID response address does not match payee")]
    AddressMismatch,

    #[error("payee ME ID is not ACTIVE (status: {0})")]
    PayeeNotActive(String),

    #[error("payee KYC level too low (level: {0})")]
    KycTooLow(String),
}

// Response shape of /metaearth.did.Query/Did (JSON). Unknown fields are ignored.
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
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
    let cfg = Config {
        admin: info.sender.clone(),
        denom: msg.denom.clone(),
    };
    CONFIG.save(deps.storage, &cfg)?;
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
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Fail closed: any lookup problem, or any field that is not clearly OK, rejects the release.
    let did = query_me_did(deps.as_ref(), payee_addr.as_str())?;
    check_payee_eligible(&did, payee_addr.as_str())?;

    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: vec![Coin {
            denom: cfg.denom.clone(),
            amount,
        }],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.to_string())
        .add_attribute("amount", amount.to_string())
        .add_attribute("denom", cfg.denom))
}

#[allow(deprecated)]
fn query_me_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: ME_DID_QUERY_PATH.to_string(),
        data: encode_query_did(address),
    };
    let bytes = to_json_vec(&request).map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;

    let raw: Binary = match deps.querier.raw_query(&bytes) {
        // Outer error: the system could not process the query.
        SystemResult::Err(e) => return Err(ContractError::DidLookupFailed(e.to_string())),
        // Inner error: the chain handler failed, e.g. "DID not found" (no ME ID).
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidLookupFailed(e))
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let resp: DidQueryResponse =
        from_json(&raw).map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;
    Ok(resp.info)
}

fn check_payee_eligible(did: &DidInfo, payee: &str) -> Result<(), ContractError> {
    if let Some(addr) = &did.address {
        if addr != payee {
            return Err(ContractError::AddressMismatch);
        }
    }
    if did.status != ME_DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotActive(did.status.clone()));
    }
    if kyc_rank(&did.kyc_level) < MIN_KYC_RANK {
        return Err(ContractError::KycTooLow(did.kyc_level.clone()));
    }
    Ok(())
}

// Unknown or missing levels map to 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

// Protobuf encoding of `message QueryDid { string address = 1; }`:
// tag byte 0x0a (field 1, wire type 2), varint length, UTF-8 bytes.
fn encode_query_did(address: &str) -> Binary {
    let mut out: Vec<u8> = vec![0x0a];
    let mut len = address.len();
    loop {
        let mut byte = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
    out.extend_from_slice(address.as_bytes());
    Binary::from(out)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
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
