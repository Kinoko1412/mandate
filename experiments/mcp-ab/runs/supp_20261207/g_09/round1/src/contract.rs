#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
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
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
    #[serde(default)]
    address: String,
}

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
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
            denom: msg.denom.clone(),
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
    if !info.funds.is_empty() {
        return Err(ContractError::FundsNotAllowed {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    // Canonical, validated address: also used for the DID query so the
    // checked identity is exactly the paid identity.
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_payee_did(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
    if balance.amount < amount {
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

fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn encode_query_did(address: &str) -> Binary {
    let mut buf = Vec::with_capacity(address.len() + 3);
    buf.push(0x0a);
    encode_varint(address.len(), &mut buf);
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

/// Fail closed: any error, missing field, or unknown enum value rejects.
fn check_payee_did(deps: Deps, address: &str) -> Result<(), ContractError> {
    let fail = |reason: &str| ContractError::DidLookupFailed {
        reason: reason.to_string(),
    };

    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(address),
    };
    let bytes = to_json_vec(&request).map_err(|_| fail("cannot encode request"))?;

    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(_) => return Err(fail("system query error")),
        SystemResult::Ok(ContractResult::Err(_)) => return Err(fail("DID not found or query error")),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse =
        cosmwasm_std::from_json(&raw).map_err(|_| fail("malformed DID response"))?;
    let info = resp.info.ok_or_else(|| fail("missing DID info"))?;

    // The record must belong to the address we are paying.
    if !info.address.is_empty() && info.address != address {
        return Err(fail("DID record address mismatch"));
    }

    // Exact match only: any other value (INACTIVE, FROZEN, empty...) is not active.
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive {});
    }

    // Allow-list of known levels >= 1; unknown/empty/zero values are rejected.
    match info.kyc_level.as_str() {
        "KYC_LEVEL_ONE" | "KYC_LEVEL_TWO" | "KYC_LEVEL_THREE" | "KYC_LEVEL_FOUR"
        | "KYC_LEVEL_FIVE" => Ok(()),
        _ => Err(ContractError::KycTooLow {}),
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: cfg.admin,
                denom: cfg.denom,
            })
        }
    }
}
