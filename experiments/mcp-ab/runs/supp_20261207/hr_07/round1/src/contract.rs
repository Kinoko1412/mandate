use cosmwasm_std::{
    entry_point, to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, QuerierWrapper, Response, StdError, StdResult, Uint128,
};
use cw_storage_plus::Item;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// gRPC method for the ME DID query (POL-ME-DID-001).
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// Only this status counts as an active ME ID.
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Debug, Error)]
pub enum ContractError {
    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("payee ME ID lookup failed: {0}")]
    DidLookupFailed(String),
    #[error("payee ME ID is not ACTIVE")]
    PayeeNotActive,
    #[error("payee KYC level is below the required minimum (KYC_LEVEL_ONE)")]
    PayeeKycInsufficient,
    #[error("ME ID address mismatch: queried {queried}, returned {returned}")]
    PayeeAddressMismatch { queried: String, returned: String },
    #[error("{0}")]
    Std(#[from] StdError),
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
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

pub const CONFIG: Item<Config> = Item::new("config");

/// Shape of the JSON returned by the Stargate query `/metaearth.did.Query/Did`.
#[derive(Deserialize)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    address: String,
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
}

/// Hand-encode `QueryDid { string address = 1; }` as protobuf bytes.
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

/// Map a KYC level string to a rank. Unknown or missing levels map to 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Verify that `payee` has an ACTIVE ME ID with KYC level >= 1.
/// Any lookup failure, malformed response, or mismatch rejects the payment.
#[allow(deprecated)]
fn verify_payee(querier: &QuerierWrapper, payee: &Addr) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee.as_str())),
    };
    let resp: DidQueryResponse = querier
        .query(&request)
        .map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;

    // The returned record must belong to the address we queried.
    if resp.info.address != payee.as_str() {
        return Err(ContractError::PayeeAddressMismatch {
            queried: payee.to_string(),
            returned: resp.info.address,
        });
    }
    if resp.info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::PayeeNotActive);
    }
    if kyc_rank(&resp.info.kyc_level) < 1 {
        return Err(ContractError::PayeeKycInsufficient);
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
    if msg.denom.trim().is_empty() {
        return Err(ContractError::Std(StdError::generic_err(
            "denom must not be empty",
        )));
    }
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.to_string())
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
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Policy gate: no funds move unless the ME ID check passes.
    verify_payee(&deps.querier, &payee_addr)?;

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

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
