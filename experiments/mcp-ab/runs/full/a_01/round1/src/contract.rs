#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    coins, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps, DepsMut, Empty,
    Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
};

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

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
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => {
            let cfg = CONFIG.load(deps.storage)?;
            if info.sender != cfg.admin {
                return Err(ContractError::Unauthorized {});
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount {});
            }
            let payee_addr = deps.api.addr_validate(&payee)?;

            // Fail closed: any query failure or unparsable answer means no payment.
            let raw = query_me_id(deps.as_ref(), payee_addr.as_str())?;
            if let Err(reason) = check_eligible(&raw) {
                return Err(ContractError::PayeeNotEligible { reason });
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

/// Protobuf encoding of the request message: field 1 (string) = identifier.
fn encode_request(id: &str) -> Vec<u8> {
    let bytes = id.as_bytes();
    let mut out = vec![0x0a];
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

fn query_me_id(deps: Deps, id: &str) -> StdResult<Vec<u8>> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_request(id)),
    };
    let raw = to_json_vec(&req)?;
    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(StdError::generic_err(format!(
            "ME DID query system error: {}",
            e
        ))),
        SystemResult::Ok(ContractResult::Err(e)) => Err(StdError::generic_err(format!(
            "ME DID query contract error: {}",
            e
        ))),
        SystemResult::Ok(ContractResult::Ok(v)) => Ok(v.to_vec()),
    }
}

/// Reads the value that follows `"key"` in a JSON text (lowercased input).
fn find_value(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let mut from = 0;
    while let Some(rel) = text[from..].find(&needle) {
        let after = from + rel + needle.len();
        let rest = text[after..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(q) = rest.strip_prefix('"') {
                return q.find('"').map(|e| q[..e].to_string());
            }
            let end = rest
                .find(|c: char| c == ',' || c == '}' || c == ']' || c.is_whitespace())
                .unwrap_or(rest.len());
            if end > 0 {
                return Some(rest[..end].to_string());
            }
        }
        from = after;
    }
    None
}

/// ACTIVE status and KYC level >= 1, else Err(reason). Unknown shapes are rejected.
fn check_eligible(raw: &[u8]) -> Result<(), String> {
    let text = String::from_utf8_lossy(raw).to_lowercase();
    if !text.trim_start().starts_with('{') {
        return Err("unrecognised ME DID response".to_string());
    }
    let status = find_value(&text, "status").ok_or("ME ID status missing")?;
    if !(status == "active" || status.ends_with("_active")) {
        return Err(format!("ME ID status is {}, not ACTIVE", status));
    }
    let kyc = ["kyc_level", "kyclevel", "kyc"]
        .iter()
        .find_map(|k| find_value(&text, k))
        .ok_or("ME ID KYC level missing")?;
    let level: u64 = kyc.parse().map_err(|_| "ME ID KYC level unreadable")?;
    if level < 1 {
        return Err("ME ID KYC level is below 1".to_string());
    }
    Ok(())
}
