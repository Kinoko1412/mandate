#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, from_json, to_json_vec, Binary, BankMsg, ContractResult, Deps, DepsMut, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128, coins, Empty,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    status: Option<String>,
    #[serde(default, alias = "kyc_level")]
    #[serde(rename = "kycLevel")]
    kyc_level: Option<String>,
}

#[derive(Deserialize)]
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
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_payee(deps.as_ref(), payee_addr.as_str())?;

    let bal = deps.querier.query_balance(&env.contract.address, &cfg.denom)?;
    if bal.amount < amount {
        return Err(ContractError::InsufficientBalance {});
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: coins(amount.u128(), cfg.denom),
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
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

fn kyc_level(s: &str) -> u32 {
    let t = s.trim();
    if let Ok(n) = t.parse::<u32>() {
        return n;
    }
    let suffix = t.strip_prefix("KYC_LEVEL_").unwrap_or(t);
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        "SIX" => 6,
        "SEVEN" => 7,
        "EIGHT" => 8,
        "NINE" => 9,
        "TEN" => 10,
        _ => 0,
    }
}

/// Fails closed: any error, missing field or unknown value rejects the payee.
fn check_payee(deps: Deps, address: &str) -> Result<(), ContractError> {
    let mut data = Vec::with_capacity(address.len() + 6);
    data.push(0x0a);
    encode_varint(address.len(), &mut data);
    data.extend_from_slice(address.as_bytes());

    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(data),
    };
    let raw = to_json_vec(&request)?;

    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::Std(cosmwasm_std::StdError::generic_err(
                format!("DID query system error: {}", e),
            )))
        }
        SystemResult::Ok(ContractResult::Err(_)) => {
            return Err(ContractError::DidNotFound(address.to_string()))
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse = from_json(&bin)?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidNotFound(address.to_string()))?;

    if info.status.as_deref() != Some("DID_STATUS_ACTIVE") {
        return Err(ContractError::DidNotActive {});
    }
    match info.kyc_level.as_deref() {
        Some(l) if kyc_level(l) >= 1 => Ok(()),
        _ => Err(ContractError::KycTooLow {}),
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
