use cosmwasm_std::{
    entry_point, to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdError, StdResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID Stargate query path and the protobuf request field (QueryDid { string address = 1; }).
const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

const CONFIG: Item<Config> = Item::new("config");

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

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("denom must not be empty")]
    EmptyDenom,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME DID lookup failed: {0}")]
    DidLookupFailed(String),

    #[error("ME DID record address does not match payee")]
    DidAddressMismatch,

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive,

    #[error("payee KYC level is below 1")]
    KycTooLow,

    #[error("insufficient contract balance")]
    InsufficientBalance,
}

// Response of /metaearth.did.Query/Did (JSON). Unknown fields are ignored by serde.
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    // Unverified accounts have no kycLevel field at all.
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
}

/// Protobuf-encode QueryDid { string address = 1; }
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 8);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    // varint length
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

/// Returns the KYC rank: ONE => 1, TWO => 2, anything else (or missing) => 0.
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

#[allow(deprecated)]
fn fetch_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    // A chain-side error (e.g. "DID not found") surfaces as Err here.
    let resp: DidQueryResponse = deps
        .querier
        .query(&request)
        .map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;
    Ok(resp.info)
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
        .add_attribute("admin", cfg.admin)
        .add_attribute("denom", cfg.denom))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps, env, info, payee, amount),
    }
}

fn release(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    // 1. Admin only.
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }

    // 2. Basic input checks.
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // 3. ME ID gate: the DID record must belong to the payee, be ACTIVE, and have KYC >= 1.
    let did = fetch_did(deps.as_ref(), payee_addr.as_str())?;
    if did.address != payee_addr.as_str() {
        return Err(ContractError::DidAddressMismatch);
    }
    if did.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(did.kyc_level.as_deref()) < 1 {
        return Err(ContractError::KycTooLow);
    }

    // 4. Contract must hold enough funds (checked before emitting the send).
    let balance: Coin = deps
        .querier
        .query_balance(env.contract.address.as_str(), cfg.denom.as_str())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance);
    }

    // 5. Pay out from the contract's own bank balance.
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
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount.to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&cfg)
        }
    }
}
