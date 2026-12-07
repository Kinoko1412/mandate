#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Coin, Deps, DepsMut,
    Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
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
    address: Option<String>,
    #[serde(default)]
    status: Option<String>,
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
    env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => execute_release(deps, env, info, payee, amount),
    }
}

fn execute_release(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_payee(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {});
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![Coin {
                denom: config.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
}

fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    encode_varint(bytes.len(), &mut out);
    out.extend_from_slice(bytes);
    out
}

fn kyc_level_value(s: &str) -> u32 {
    let rest = match s.strip_prefix("KYC_LEVEL_") {
        Some(r) => r,
        None => return 0,
    };
    match rest {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

#[allow(deprecated)]
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request)?;
    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed { msg: e.to_string() })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            // e.g. "DID not found": payee has no ME ID
            let _ = e;
            return Err(ContractError::NoDid {});
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse =
        from_json(&data).map_err(|e| ContractError::DidQueryFailed { msg: e.to_string() })?;
    let info = resp.info.ok_or(ContractError::NoDid {})?;

    let returned = info.address.unwrap_or_default();
    if returned.is_empty() || returned != payee {
        return Err(ContractError::AddressMismatch {});
    }
    if info.status.as_deref() != Some("DID_STATUS_ACTIVE") {
        return Err(ContractError::DidNotActive {});
    }
    if kyc_level_value(info.kyc_level.as_deref().unwrap_or("")) < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
