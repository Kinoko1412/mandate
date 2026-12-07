#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_binary, Binary, BankMsg, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest, Response,
    StdResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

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

    // Verify the payee's ME ID before any funds move (fail closed).
    check_did(deps.as_ref(), payee_addr.as_str())?;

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

/// Number that may arrive as a JSON number or a string.
#[derive(Deserialize)]
#[serde(untagged)]
enum NumOrStr {
    Num(u64),
    Str(String),
}

#[derive(Deserialize)]
struct DidInfo {
    status: Option<String>,
    kyc_level: Option<NumOrStr>,
}

#[derive(Deserialize)]
struct DidResponse {
    did: Option<DidInfo>,
    status: Option<String>,
    kyc_level: Option<NumOrStr>,
}

/// Protobuf encoding of a request with a single string field number 1.
fn encode_request(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let mut b = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
            out.push(b);
        } else {
            out.push(b);
            break;
        }
    }
    out.extend_from_slice(bytes);
    out
}

fn check_did(deps: Deps, address: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_request(address)),
    };
    let raw: Binary = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let parsed: DidResponse =
        cosmwasm_std::from_slice(raw.as_slice()).map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let (status, kyc) = match parsed.did {
        Some(d) => (d.status, d.kyc_level),
        None => (parsed.status, parsed.kyc_level),
    };

    let status = status.ok_or_else(|| ContractError::DidLookupFailed {
        reason: "missing status".to_string(),
    })?;
    if !status.eq_ignore_ascii_case("ACTIVE") {
        return Err(ContractError::DidNotActive {});
    }

    let level = match kyc {
        Some(NumOrStr::Num(n)) => n,
        Some(NumOrStr::Str(s)) => s.trim().parse::<u64>().map_err(|_| {
            ContractError::DidLookupFailed {
                reason: "invalid kyc_level".to_string(),
            }
        })?,
        None => {
            return Err(ContractError::DidLookupFailed {
                reason: "missing kyc_level".to_string(),
            })
        }
    };
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
