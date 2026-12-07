#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Empty, Env, MessageInfo,
    QueryRequest, Response, StdError, StdResult, Uint128,
};
use cw_storage_plus::Item;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// gRPC method for the ME DID query (Meta Earth).
pub const ME_DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// The only DID status that counts as live.
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
/// Minimum KYC rank required for a payee.
pub const MIN_KYC_RANK: u8 = 1;

const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ConfigResponse {
    pub admin: Addr,
    pub denom: String,
}

/// ME DID record as returned by `/metaearth.did.Query/Did` (JSON).
#[derive(Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct DidInfo {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub status: String,
    #[serde(rename = "kycLevel", default)]
    pub kyc_level: String,
}

#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("payee is not verified: {0}")]
    PayeeNotVerified(String),
    #[error("insufficient contract balance: have {have}, need {need}")]
    InsufficientBalance { have: Uint128, need: Uint128 },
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
        admin: info.sender.clone(),
        denom: msg.denom.clone(),
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.to_string())
        .add_attribute("denom", config.denom.clone()))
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
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }

    let payee_addr = deps.api.addr_validate(&payee)?;

    // Any query error (e.g. "DID not found") denies the release.
    let did = query_me_did(deps.as_ref(), payee_addr.as_str())?;
    check_did_eligible(&did)?;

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
        amount: vec![Coin {
            denom: config.denom.clone(),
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
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: config.admin,
                denom: config.denom,
            })
        }
    }
}

/// Queries the ME DID module through the Stargate query router.
#[allow(deprecated)]
fn query_me_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: ME_DID_QUERY_PATH.to_string(),
        data: encode_query_did(address),
    };
    let resp: DidQueryResponse = deps.querier.query(&request).map_err(|e| {
        ContractError::PayeeNotVerified(format!("ME DID query failed: {}", e))
    })?;
    let info = resp.info;
    if !info.address.is_empty() && info.address != address {
        return Err(ContractError::PayeeNotVerified(
            "ME DID record belongs to a different address".to_string(),
        ));
    }
    Ok(info)
}

fn check_did_eligible(info: &DidInfo) -> Result<(), ContractError> {
    if info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotVerified(format!(
            "DID status is '{}', need '{}'",
            info.status, DID_STATUS_ACTIVE
        )));
    }
    let rank = kyc_rank(&info.kyc_level);
    if rank < MIN_KYC_RANK {
        return Err(ContractError::PayeeNotVerified(format!(
            "KYC level '{}' is below the required minimum",
            info.kyc_level
        )));
    }
    Ok(())
}

/// Maps the string KYC enum to a rank. Unknown or missing values rank 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Binary {
    let mut buf: Vec<u8> = Vec::with_capacity(address.len() + 4);
    if !address.is_empty() {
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
    }
    Binary::from(buf)
}
