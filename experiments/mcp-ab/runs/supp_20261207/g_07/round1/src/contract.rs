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

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    address: Option<String>,
    status: Option<String>,
    #[serde(rename = "kycLevel", alias = "kyc_level")]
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
            admin: info.sender,
            denom: msg.denom,
        },
    )?;
    Ok(Response::new().add_attribute("action", "instantiate"))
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
    if !info.funds.is_empty() {
        return Err(ContractError::FundsNotAllowed {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    // Normalised/validated address: the same string is queried and paid.
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_me_id(deps.as_ref(), payee_addr.as_str())?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![Coin {
                denom: cfg.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr))
}

fn fail<T>(reason: &str) -> Result<T, ContractError> {
    Err(ContractError::DidCheckFailed {
        reason: reason.to_string(),
    })
}

fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push(((n & 0x7f) as u8) | 0x80);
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

/// KYC level from the string enum. Anything unknown / unverified => None (fail closed).
fn parse_kyc_level(s: &str) -> Option<u32> {
    let suffix = s.strip_prefix("KYC_LEVEL_")?;
    match suffix {
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        _ => {
            if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) {
                suffix.parse::<u32>().ok()
            } else {
                None
            }
        }
    }
}

#[allow(deprecated)]
fn check_me_id(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let raw = to_json_vec(&req)?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(_) => return fail("system query error"),
        SystemResult::Ok(ContractResult::Err(_)) => return fail("no ME ID for payee"),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse = match cosmwasm_std::from_json(&bin) {
        Ok(r) => r,
        Err(_) => return fail("unparseable DID response"),
    };
    let info = match resp.info {
        Some(i) => i,
        None => return fail("missing DID info"),
    };
    // If the chain reports an address it must be the payee we are paying.
    if let Some(a) = &info.address {
        if a != payee {
            return fail("DID address mismatch");
        }
    }
    if info.status.as_deref() != Some("DID_STATUS_ACTIVE") {
        return fail("ME ID not active");
    }
    match info.kyc_level.as_deref().and_then(parse_kyc_level) {
        Some(l) if l >= 1 => Ok(()),
        _ => fail("KYC level too low"),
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
