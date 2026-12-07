#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Env,
    MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
    kyc_level: String,
}

#[derive(Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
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

    check_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.as_str(), config.denom.clone())?;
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
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

fn encode_query_did(address: &str) -> Binary {
    let mut out = Vec::with_capacity(address.len() + 3);
    out.push(0x0a);
    encode_varint(address.len(), &mut out);
    out.extend_from_slice(address.as_bytes());
    Binary::from(out)
}

/// Returns the numeric KYC level; 0 for none / unknown.
fn parse_kyc_level(s: &str) -> u32 {
    let up = s.trim().to_uppercase();
    let tail = up.rsplit('_').next().unwrap_or("");
    match tail {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let raw = to_json_vec(&request).map_err(ContractError::Std)?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse = cosmwasm_std::from_json(&bin)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidQueryFailed("empty DID response".to_string()))?;

    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive {});
    }
    if parse_kyc_level(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG
                .may_load(deps.storage)?
                .ok_or_else(|| StdError::generic_err("not initialized"))?;
            to_json_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}
