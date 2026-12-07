#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Coin, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult, Uint128,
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
    did: Option<String>,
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
        return Err(StdError::generic_err("denom must not be empty").into());
    }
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
    env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps, env, info, payee, amount),
    }
}

fn release(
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
    // Canonical (validated, normalized) address is what gets queried AND paid.
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_me_id(deps.as_ref(), payee_addr.as_str())?;

    let bal = deps
        .querier
        .query_balance(env.contract.address.as_str(), cfg.denom.clone())?;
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

fn deny<T>(reason: &str) -> Result<T, ContractError> {
    Err(ContractError::PayeeNotEligible {
        reason: reason.to_string(),
    })
}

fn encode_varint(mut v: usize, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn encode_query_did(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 3);
    out.push(0x0a);
    encode_varint(bytes.len(), &mut out);
    out.extend_from_slice(bytes);
    Binary::from(out)
}

/// Fail closed: any error, missing field, unknown enum value or mismatch denies the payment.
fn check_me_id(deps: Deps, address: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(address),
    };
    let raw = to_json_vec(&req)?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(_) => return deny("DID query failed"),
        SystemResult::Ok(ContractResult::Err(_)) => return deny("ME ID not found"),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse = match cosmwasm_std::from_json(&bin) {
        Ok(r) => r,
        Err(_) => return deny("unparseable DID response"),
    };
    let info = match resp.info {
        Some(i) => i,
        None => return deny("ME ID not found"),
    };
    if info.did.as_deref().map_or(true, |d| d.is_empty()) {
        return deny("empty DID");
    }
    // The returned record must belong to the queried payee.
    if info.address.as_deref() != Some(address) {
        return deny("DID record address mismatch");
    }
    if info.status.as_deref() != Some("DID_STATUS_ACTIVE") {
        return deny("ME ID is not ACTIVE");
    }
    match info.kyc_level.as_deref().and_then(parse_kyc_level) {
        Some(level) if level >= 1 => Ok(()),
        _ => deny("KYC level below 1"),
    }
}

fn parse_kyc_level(s: &str) -> Option<u32> {
    match s {
        "KYC_LEVEL_ONE" => Some(1),
        "KYC_LEVEL_TWO" => Some(2),
        "KYC_LEVEL_THREE" => Some(3),
        "KYC_LEVEL_FOUR" => Some(4),
        "KYC_LEVEL_FIVE" => Some(5),
        // zero, unspecified, empty and unknown values all fail closed
        _ => None,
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
