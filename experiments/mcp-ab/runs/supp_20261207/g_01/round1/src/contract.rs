#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    coin, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps, DepsMut,
    Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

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
            execute_release(deps, env, info, payee, amount.u128())
        }
    }
}

fn execute_release(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    payee: String,
    amount: u128,
) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    if !info.funds.is_empty() {
        return Err(ContractError::FundsNotAllowed);
    }
    if amount == 0 {
        return Err(ContractError::ZeroAmount);
    }

    // addr_validate also rejects non-canonical (e.g. upper-case) forms, so the
    // string we query is exactly the string we pay.
    let payee_addr = deps
        .api
        .addr_validate(&payee)
        .map_err(|_| ContractError::InvalidPayee)?;
    if payee_addr == env.contract.address {
        return Err(ContractError::InvalidPayee);
    }

    // Fail closed: any error from the DID query aborts the whole tx.
    check_me_id(deps.as_ref(), payee_addr.as_str())?;

    let bal = deps
        .querier
        .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
    if bal.amount.u128() < amount {
        return Err(ContractError::InsufficientBalance);
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![coin(amount, cfg.denom)],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount.to_string()))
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

fn encode_query_did(address: &str) -> Binary {
    let mut v = Vec::with_capacity(address.len() + 3);
    v.push(0x0a);
    encode_varint(address.len(), &mut v);
    v.extend_from_slice(address.as_bytes());
    Binary::from(v)
}

fn kyc_rank(level: &str) -> u32 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        "KYC_LEVEL_FIVE" => 5,
        // Unknown / empty / unspecified / zero: treated as unverified (fail closed).
        _ => 0,
    }
}

#[allow(deprecated)]
fn check_me_id(deps: Deps, address: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(address),
    };
    let raw = to_json_vec(&req)?;
    let bytes = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse = from_json(&bytes)
        .map_err(|e| ContractError::DidResponseInvalid(e.to_string()))?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidResponseInvalid("missing info".to_string()))?;

    // The record must belong to the payee we are paying.
    if info.address != address {
        return Err(ContractError::DidResponseInvalid(
            "address mismatch".to_string(),
        ));
    }
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow);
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
