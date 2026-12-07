use cosmwasm_std::{
    coin, entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
    Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct Config {
    pub admin: cosmwasm_std::Addr,
    pub denom: String,
}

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
    Std(#[from] cosmwasm_std::StdError),

    #[error("unauthorized: only admin may release")]
    Unauthorized,

    #[error("amount must be greater than zero")]
    InvalidAmount,

    #[error("denom must not be empty")]
    InvalidDenom,

    #[error("payee {payee} does not have an ACTIVE ME ID")]
    PayeeNotActive { payee: String },

    #[error("payee {payee} KYC level is below the required level 1")]
    KycTooLow { payee: String },

    #[error("DID lookup failed: {0}")]
    DidLookupFailed(String),

    #[error("DID response address does not match payee")]
    DidAddressMismatch,
}

/// Response of `/metaearth.did.Query/Did`, JSON form.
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
        return Err(ContractError::InvalidAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Fail closed: any problem with the DID check aborts the release before a message is created.
    verify_payee(deps.as_ref(), payee_addr.as_str())?;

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

#[allow(deprecated)]
fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let bytes = to_json_vec(&request)?;

    let resp = match deps.querier.raw_query(&bytes) {
        // System-level failure: cannot verify, so refuse.
        SystemResult::Err(e) => return Err(ContractError::DidLookupFailed(e.to_string())),
        // Chain returned an error, e.g. "DID not found": payee has no ME ID.
        SystemResult::Ok(ContractResult::Err(_)) => {
            return Err(ContractError::PayeeNotActive {
                payee: payee.to_string(),
            })
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let parsed: DidQueryResponse = from_json(resp.as_slice())?;
    let info = parsed.info;

    if !info.address.is_empty() && info.address != payee {
        return Err(ContractError::DidAddressMismatch);
    }
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::PayeeNotActive {
            payee: payee.to_string(),
        });
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow {
            payee: payee.to_string(),
        });
    }
    Ok(())
}

/// Maps the string KYC enum to a rank. Unknown values map to 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        _ => 0,
    }
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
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
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
