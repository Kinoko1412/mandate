#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps, DepsMut, Empty,
    Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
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
    if msg.denom.trim().is_empty() {
        return Err(ContractError::InvalidDenom {});
    }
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
        ExecuteMsg::Release { payee, amount } => execute_release(deps, info, payee, amount),
    }
}

fn execute_release(
    deps: DepsMut,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::InvalidAmount {});
    }
    // Validate + normalize the address; the same normalized string is queried and paid.
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_did(deps.as_ref(), payee_addr.as_str())?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![cosmwasm_std::coin(amount.u128(), cfg.denom)],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
}

fn varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn encode_query_did(address: &str) -> Binary {
    let mut buf = Vec::with_capacity(address.len() + 3);
    buf.push(0x0a);
    varint(address.len(), &mut buf);
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

/// Fail closed: any error, missing field, mismatch or unknown value rejects.
fn check_did(deps: Deps, address: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(address),
    };
    let raw = to_json_vec(&req).map_err(|_| ContractError::DidQueryFailed {})?;
    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(b)) => b,
        _ => return Err(ContractError::DidQueryFailed {}),
    };
    let resp: DidResponse = from_json(&data).map_err(|_| ContractError::DidInvalid {})?;
    let did = resp.info.ok_or(ContractError::DidInvalid {})?;

    // The returned record must belong to the address we asked about.
    match &did.address {
        Some(a) if a.eq_ignore_ascii_case(address) => {}
        _ => return Err(ContractError::DidInvalid {}),
    }

    // Exact match on the live status only.
    match did.status.as_deref() {
        Some("DID_STATUS_ACTIVE") => {}
        _ => return Err(ContractError::DidNotActive {}),
    }

    // KYC >= 1: whitelist known positive levels; absent/unknown/zero is rejected.
    match did.kyc_level.as_deref() {
        Some("KYC_LEVEL_ONE")
        | Some("KYC_LEVEL_TWO")
        | Some("KYC_LEVEL_THREE")
        | Some("KYC_LEVEL_FOUR")
        | Some("KYC_LEVEL_FIVE") => Ok(()),
        _ => Err(ContractError::KycInsufficient {}),
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}
