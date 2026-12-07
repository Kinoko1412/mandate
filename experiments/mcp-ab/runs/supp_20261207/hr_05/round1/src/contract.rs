use cosmwasm_std::{
    entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
    Uint128, Addr,
};
use cw_storage_plus::Item;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID Stargate query path (protobuf request `QueryDid { string address = 1; }`).
const ME_DID_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
const MIN_KYC_RANK: u8 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    pub denom: String,
    pub admin: Addr,
}

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ConfigResponse {
    pub denom: String,
    pub admin: String,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] cosmwasm_std::StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("invalid denom")]
    InvalidDenom,

    #[error("invalid payee")]
    InvalidPayee,

    #[error("amount must be greater than zero")]
    ZeroAmount,

    #[error("ME DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("DID not found for payee")]
    DidNotFound,

    #[error("DID returned for a different address than the payee")]
    AddressMismatch,

    #[error("DID status is not ACTIVE")]
    DidNotActive,

    #[error("payee KYC level is below the required minimum")]
    KycTooLow,
}

// Response shape of `/metaearth.did.Query/Did` (JSON). Unknown fields are ignored.
#[derive(Deserialize)]
struct QueryDidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    address: String,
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
        return Err(ContractError::InvalidDenom);
    }
    let cfg = Config {
        denom: msg.denom,
        admin: info.sender,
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

    // 1. Only the admin may release.
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    // 2. Validate the amount.
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    // 3. Payee must have an ACTIVE ME ID with KYC level >= 1.
    verify_payee(deps, &payee)?;

    // 4. Only now move funds out of the contract's own balance.
    let send = BankMsg::Send {
        to_address: payee.clone(),
        amount: vec![Coin {
            denom: cfg.denom,
            amount,
        }],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount.to_string()))
}

fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    if payee.is_empty() {
        return Err(ContractError::InvalidPayee);
    }

    let info = query_me_did(deps, payee)?;

    // The DID record must be for exactly the address we asked about.
    if info.address != payee {
        return Err(ContractError::AddressMismatch);
    }
    if info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(&info.kyc_level) < MIN_KYC_RANK {
        return Err(ContractError::KycTooLow);
    }
    Ok(())
}

/// Maps the KYC enum string to a rank. Unknown or missing values rank 0 (rejected).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

#[allow(deprecated)]
fn query_me_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: ME_DID_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let bytes = to_json_vec(&request)?;

    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => {
            // The chain returns an error such as "DID not found" for addresses with no ME ID.
            return Err(ContractError::DidQueryFailed(e));
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: QueryDidResponse = from_json(raw.as_slice())?;
    resp.info.ok_or(ContractError::DidNotFound)
}

/// Protobuf-encodes `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(address.len() + 4);
    out.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len();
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
    out
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                denom: cfg.denom,
                admin: cfg.admin.to_string(),
            })
        }
    }
}
