use cosmwasm_std::{
    coin, entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary,
    ContractResult, Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError,
    StdResult, SystemResult, Uint128,
};
use cw_storage_plus::Item;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// ME DID Stargate query path (protobuf request: QueryDid { string address = 1; }).
const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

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
    pub admin: String,
    pub denom: String,
}

#[derive(Debug, Error)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,
    #[error("denom must not be empty")]
    EmptyDenom,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("payee has no ACTIVE ME ID with KYC level >= 1")]
    PayeeNotVerified,
    #[error("insufficient contract balance")]
    InsufficientBalance,
}

// Response of /metaearth.did.Query/Did (JSON). Unknown fields are ignored.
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
    #[serde(default)]
    sub_account: String,
}

/// Maps the KYC level string enum to a rank. Unknown or missing levels map to 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Protobuf-encodes QueryDid { string address = 1; }: tag 0x0a, varint length, UTF-8 bytes.
fn encode_query_did(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 8);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let low = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(low);
            break;
        }
        out.push(low | 0x80);
    }
    out.extend_from_slice(bytes);
    Binary::from(out)
}

/// Returns Ok only if the DID record returned for `payee` is for exactly `payee`,
/// is not a sub-account, is ACTIVE, and has KYC level >= 1.
/// Every failure path (system error, chain error such as "DID not found", bad JSON,
/// address mismatch, sub-account, wrong status, low KYC) is treated as not verified.
#[allow(deprecated)]
fn ensure_payee_verified(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let raw = to_json_vec(&request)?;
    let bytes = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(b)) => b,
        _ => return Err(ContractError::PayeeNotVerified),
    };
    let resp: DidQueryResponse =
        from_json(bytes.as_slice()).map_err(|_| ContractError::PayeeNotVerified)?;
    let info = resp.info;
    if info.address != payee {
        return Err(ContractError::PayeeNotVerified);
    }
    if !info.sub_account.is_empty() {
        return Err(ContractError::PayeeNotVerified);
    }
    if info.status == DID_STATUS_ACTIVE && kyc_rank(&info.kyc_level) >= 1 {
        Ok(())
    } else {
        Err(ContractError::PayeeNotVerified)
    }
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
        denom: msg.denom,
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
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;
    // Verify the payee before any funds move; on error nothing is sent.
    ensure_payee_verified(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.clone(), cfg.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance);
    }

    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: vec![coin(amount.u128(), cfg.denom.clone())],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.to_string())
        .add_attribute("amount", amount.to_string())
        .add_attribute("denom", cfg.denom))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: cfg.admin.into_string(),
                denom: cfg.denom,
            })
        }
    }
}
