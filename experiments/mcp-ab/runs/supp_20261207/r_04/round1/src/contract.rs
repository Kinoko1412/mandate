#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Coin, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
    Uint128,
};
use cosmwasm_schema::cw_serde;
use cw_storage_plus::Item;
use serde::Deserialize;
use thiserror::Error;

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

#[cw_serde]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

pub const CONFIG: Item<Config> = Item::new("config");

#[cw_serde]
pub struct InstantiateMsg {
    pub denom: String,
}

#[cw_serde]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[cw_serde]
pub enum QueryMsg {
    Config {},
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized")]
    Unauthorized {},
    #[error("amount must be greater than zero")]
    ZeroAmount {},
    #[error("payee has no valid ME ID: {0}")]
    DidLookupFailed(String),
    #[error("payee ME ID address mismatch")]
    AddressMismatch {},
    #[error("payee ME ID is not active")]
    NotActive {},
    #[error("payee KYC level is below 1")]
    InsufficientKyc {},
}

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
}

fn varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn encode_query_did(address: &str) -> Binary {
    let mut buf = vec![0x0a];
    varint(address.len(), &mut buf);
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

fn kyc_rank(s: &str) -> u32 {
    let t = s.trim();
    let suffix = t.strip_prefix("KYC_LEVEL_").unwrap_or(t);
    match suffix {
        "ONE" | "1" => 1,
        "TWO" | "2" => 2,
        "THREE" | "3" => 3,
        "FOUR" | "4" => 4,
        "FIVE" | "5" => 5,
        _ => 0,
    }
}

#[allow(deprecated)]
fn query_did(deps: Deps, payee: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let bytes = to_json_vec(&request)?;
    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => return Err(ContractError::DidLookupFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidLookupFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse =
        from_json(&raw).map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;
    resp.info
        .ok_or_else(|| ContractError::DidLookupFailed("empty response".to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    CONFIG.save(
        deps.storage,
        &Config {
            admin: info.sender,
            denom: msg.denom,
        },
    )?;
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
        ExecuteMsg::Release { payee, amount } => {
            let cfg = CONFIG.load(deps.storage)?;
            if info.sender != cfg.admin {
                return Err(ContractError::Unauthorized {});
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount {});
            }
            let did = query_did(deps.as_ref(), &payee)?;
            if did.address != payee {
                return Err(ContractError::AddressMismatch {});
            }
            if did.status != "DID_STATUS_ACTIVE" {
                return Err(ContractError::NotActive {});
            }
            if kyc_rank(&did.kyc_level) < 1 {
                return Err(ContractError::InsufficientKyc {});
            }
            Ok(Response::new()
                .add_message(BankMsg::Send {
                    to_address: payee.clone(),
                    amount: vec![Coin {
                        denom: cfg.denom,
                        amount,
                    }],
                })
                .add_attribute("action", "release")
                .add_attribute("payee", payee))
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
