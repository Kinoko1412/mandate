use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut,
    Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    address: Option<String>,
    status: Option<String>,
    #[serde(rename = "kycLevel")]
    kyc_level: Option<String>,
}

#[cfg_attr(not(feature = "library"), cosmwasm_std::entry_point)]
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

#[cfg_attr(not(feature = "library"), cosmwasm_std::entry_point)]
pub fn execute(
    deps: DepsMut,
    env: Env,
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
            // Normalise/validate: the exact canonical string is what we query and pay.
            let payee_addr = deps.api.addr_validate(&payee)?;

            let balance = deps
                .querier
                .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
            if balance.amount < amount {
                return Err(ContractError::InsufficientBalance {});
            }

            check_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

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
    }
}

#[cfg_attr(not(feature = "library"), cosmwasm_std::entry_point)]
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

/// Fail closed: any query error, missing field or unknown value rejects the payment.
fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let info = query_did(deps, payee)?;

    // Response must be about the address we asked for.
    match info.address.as_deref() {
        Some(a) if a == payee => {}
        _ => return Err(ContractError::DidAddressMismatch {}),
    }

    // Exact match only; any other / missing status is not active.
    if info.status.as_deref() != Some(STATUS_ACTIVE) {
        return Err(ContractError::DidNotActive {});
    }

    match info.kyc_level.as_deref().and_then(parse_kyc_level) {
        Some(level) if level >= 1 => Ok(()),
        _ => Err(ContractError::KycInsufficient {}),
    }
}

fn parse_kyc_level(s: &str) -> Option<u32> {
    let rest = s.strip_prefix("KYC_LEVEL_")?;
    match rest {
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        _ => {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                rest.parse::<u32>().ok()
            } else {
                None
            }
        }
    }
}

/// protobuf: field 1 (string) = tag 0x0a, varint length, bytes.
fn encode_query_did(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len() as u64;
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
    Binary::from(out)
}

#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(address),
    };
    let raw = to_json_vec(&req).map_err(|e| ContractError::DidQuery(e.to_string()))?;
    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(ContractError::DidQuery(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => Err(ContractError::DidQuery(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => {
            let resp: DidResponse =
                from_json(&bin).map_err(|e| ContractError::DidQuery(e.to_string()))?;
            resp.info.ok_or(ContractError::DidMissing {})
        }
    }
}
