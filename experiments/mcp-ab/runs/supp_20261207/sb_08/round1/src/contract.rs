#[allow(unused_imports)]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Coin, Deps, DepsMut, Empty,
    Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
struct DidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: Option<String>,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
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
    env: Env,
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

            // Compliance check first: nothing is sent unless it passes.
            check_payee(deps.as_ref(), payee_addr.as_str())?;

            let bal = deps
                .querier
                .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientBalance {});
            }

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
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: cfg.admin.to_string(),
                denom: cfg.denom,
            })
        }
    }
}

fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn encode_query_did(address: &str) -> Vec<u8> {
    let mut v = vec![0x0a];
    encode_varint(address.len(), &mut v);
    v.extend_from_slice(address.as_bytes());
    v
}

fn kyc_level(s: &str) -> Option<u32> {
    let t = s.strip_prefix("KYC_LEVEL_")?;
    Some(match t {
        "ZERO" | "NONE" => 0,
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().ok()?,
    })
}

/// Fails closed: any error, missing field or unknown value rejects the payee.
fn check_payee(deps: Deps, address: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let bytes = to_json_vec(&request)?;

    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed { msg: e.to_string() })
        }
        SystemResult::Ok(ContractResult::Err(_)) => return Err(ContractError::DidNotFound {}),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse = cosmwasm_std::from_json(&raw)
        .map_err(|e| ContractError::DidQueryFailed { msg: e.to_string() })?;
    let info = resp.info.ok_or(ContractError::DidNotFound {})?;

    if info.status.as_deref() != Some("DID_STATUS_ACTIVE") {
        return Err(ContractError::DidNotActive {});
    }
    match info.kyc_level.as_deref().and_then(kyc_level) {
        Some(l) if l >= 1 => Ok(()),
        _ => Err(ContractError::KycTooLow {}),
    }
}
