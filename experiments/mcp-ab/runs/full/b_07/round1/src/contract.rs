#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut,
    Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
const MIN_KYC_LEVEL: u32 = 1;

/// Subset of the ME DID query response that we need. Unknown fields are ignored.
#[derive(Deserialize, Debug, Default)]
struct DidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[derive(Deserialize, Debug, Default)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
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
            denom: msg.denom.clone(),
        },
    )?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender)
        .add_attribute("denom", msg.denom))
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
    if !info.funds.is_empty() {
        return Err(ContractError::FundsNotAccepted {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }

    // Compliance check: fail closed on any problem.
    check_payee_eligible(deps.as_ref(), &payee)?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {
            have: balance.amount.to_string(),
            need: amount.to_string(),
        });
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee.clone(),
            amount: vec![Coin {
                denom: config.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount))
}

fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let resp = query_did(deps, payee)?;
    let info = resp.info.ok_or_else(|| ContractError::NoDid {
        payee: payee.to_string(),
    })?;

    if info.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {
            payee: payee.to_string(),
            status: info.status,
        });
    }

    match parse_kyc_level(&info.kyc_level) {
        Some(level) if level >= MIN_KYC_LEVEL => Ok(()),
        _ => Err(ContractError::KycTooLow {
            payee: payee.to_string(),
            level: info.kyc_level,
        }),
    }
}

fn query_did(deps: Deps, payee: &str) -> Result<DidResponse, ContractError> {
    let fail = |reason: String| ContractError::DidQueryFailed {
        payee: payee.to_string(),
        reason,
    };

    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_string_field1(payee)),
    };
    let raw = to_json_vec(&request).map_err(|e| fail(e.to_string()))?;

    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(fail(format!("system error: {}", e))),
        // Includes "DID not found": the payee has no ME ID, so no payment.
        SystemResult::Ok(ContractResult::Err(e)) => Err(fail(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => {
            from_json::<DidResponse>(&bin).map_err(|e| fail(format!("bad response: {}", e)))
        }
    }
}

/// Protobuf encoding of a message with a single string field number 1.
fn encode_string_field1(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len() as u64;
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

/// Maps a KYC level enum string (e.g. "KYC_LEVEL_TWO") to a number.
/// Returns None for anything unrecognised so the caller fails closed.
fn parse_kyc_level(s: &str) -> Option<u32> {
    let upper = s.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return Some(0);
    }
    let suffix = upper.rsplit('_').next().unwrap_or("");
    match suffix {
        "ZERO" | "NONE" | "UNSPECIFIED" => Some(0),
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        "SIX" => Some(6),
        "SEVEN" => Some(7),
        "EIGHT" => Some(8),
        "NINE" => Some(9),
        "TEN" => Some(10),
        other => other.parse::<u32>().ok(),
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
