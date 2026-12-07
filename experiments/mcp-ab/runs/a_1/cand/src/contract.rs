#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_binary, to_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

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
            admin: info.sender.clone(),
            denom: msg.denom,
        },
    )?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender))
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
            let payee_addr = deps.api.addr_validate(&payee)?;
            check_payee(deps.as_ref(), payee_addr.as_str())?;
            Ok(Response::new()
                .add_message(BankMsg::Send {
                    to_address: payee_addr.to_string(),
                    amount: vec![Coin {
                        denom: cfg.denom,
                        amount,
                    }],
                })
                .add_attribute("action", "release")
                .add_attribute("payee", payee_addr)
                .add_attribute("amount", amount))
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}

// ---- ME DID check ----

#[derive(Deserialize, Default)]
#[serde(untagged)]
enum Val {
    S(String),
    N(u64),
    #[default]
    Other,
}

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default, alias = "didStatus", alias = "did_status")]
    status: Option<Val>,
    #[serde(default, alias = "kycLevel", alias = "kyc", alias = "level")]
    kyc_level: Option<Val>,
}

#[derive(Deserialize, Default)]
struct DidResponse {
    #[serde(default, alias = "didDocument", alias = "did_document")]
    did: Option<DidInfo>,
    #[serde(default, alias = "didStatus", alias = "did_status")]
    status: Option<Val>,
    #[serde(default, alias = "kycLevel", alias = "kyc", alias = "level")]
    kyc_level: Option<Val>,
}

/// Protobuf encoding of a request with field 1 = string (the payee address).
fn encode_request(addr: &str) -> Vec<u8> {
    let b = addr.as_bytes();
    let mut out = vec![0x0a];
    let mut n = b.len();
    loop {
        let mut byte = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            byte |= 0x80;
            out.push(byte);
        } else {
            out.push(byte);
            break;
        }
    }
    out.extend_from_slice(b);
    out
}

fn is_active(v: &Option<Val>) -> bool {
    match v {
        Some(Val::S(s)) => {
            let u = s.trim().to_uppercase();
            u == "ACTIVE" || u == "DID_STATUS_ACTIVE" || u == "STATUS_ACTIVE"
        }
        Some(Val::N(n)) => *n == 1,
        _ => false,
    }
}

fn kyc_value(v: &Option<Val>) -> u64 {
    match v {
        Some(Val::N(n)) => *n,
        Some(Val::S(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_request(payee)),
    };
    let raw = to_vec(&req).map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(b)) => b,
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
    };
    // Fail closed: anything not parseable as the expected response is rejected.
    let resp: DidResponse = cosmwasm_std::from_slice(bin.as_slice())
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let (status, kyc) = match resp.did {
        Some(d) => (d.status, d.kyc_level),
        None => (resp.status, resp.kyc_level),
    };
    if !is_active(&status) {
        return Err(ContractError::DidNotActive {});
    }
    if kyc_value(&kyc) < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
}
