#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Coin, Deps, DepsMut,
    Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: Option<String>,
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
            verify_payee(deps.as_ref(), &payee)?;
            Ok(Response::new()
                .add_message(BankMsg::Send {
                    to_address: payee.clone(),
                    amount: vec![Coin {
                        denom: cfg.denom,
                        amount,
                    }],
                })
                .add_attribute("action", "release")
                .add_attribute("payee", payee)
                .add_attribute("amount", amount))
        }
    }
}

fn not_eligible<T>(reason: impl Into<String>) -> Result<T, ContractError> {
    Err(ContractError::PayeeNotEligible {
        reason: reason.into(),
    })
}

/// protobuf: QueryDid { string address = 1; }
fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let b = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
    out.extend_from_slice(bytes);
    out
}

/// Returns the numeric KYC level; unknown / missing values yield 0 (fail closed).
fn parse_kyc_level(level: &Option<String>) -> u32 {
    let s = match level {
        Some(s) => s.as_str(),
        None => return 0,
    };
    let suffix = s.strip_prefix("KYC_LEVEL_").unwrap_or(s);
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

#[allow(deprecated)]
fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request)?;
    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return not_eligible(format!("system error: {}", e)),
        SystemResult::Ok(ContractResult::Err(e)) => {
            return not_eligible(format!("DID query failed: {}", e))
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse = match from_json(&data) {
        Ok(r) => r,
        Err(e) => return not_eligible(format!("invalid DID response: {}", e)),
    };
    let did = resp.info;
    if did.address != payee {
        return not_eligible("DID record address does not match payee");
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return not_eligible("ME ID is not active");
    }
    if parse_kyc_level(&did.kyc_level) < 1 {
        return not_eligible("KYC level below 1");
    }
    Ok(())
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
