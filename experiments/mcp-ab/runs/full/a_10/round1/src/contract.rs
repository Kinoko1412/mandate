#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_binary, Binary, BankMsg, Coin, ContractResult, Deps, DepsMut, Env, MessageInfo,
    QueryRequest, Response, StdError, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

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
        ExecuteMsg::Release { payee, amount } => execute_release(deps, info, payee, amount),
    }
}

fn execute_release(
    deps: DepsMut,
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

    // Fail closed: any query error or unrecognised answer aborts the release.
    check_me_id(deps.as_ref(), payee_addr.as_str())?;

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

/// Protobuf request: message with field 1 (string) = address.
fn encode_request(address: &str) -> Binary {
    let bytes = address.as_bytes();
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
    Binary(out)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Flex {
    Num(u64),
    Str(String),
}

#[derive(Deserialize, Default)]
struct DidDoc {
    #[serde(default, alias = "didStatus", alias = "did_status")]
    status: Option<Flex>,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<Flex>,
}

#[derive(Deserialize)]
struct Wrapper {
    #[serde(
        default,
        alias = "didDocument",
        alias = "did_document",
        alias = "document"
    )]
    did: Option<DidDoc>,
}

fn parse_did(data: &[u8]) -> Result<DidDoc, ContractError> {
    if let Ok(w) = cosmwasm_std::from_slice::<Wrapper>(data) {
        if let Some(d) = w.did {
            return Ok(d);
        }
    }
    cosmwasm_std::from_slice::<DidDoc>(data).map_err(|_| ContractError::PayeeNotEligible {
        reason: "unrecognised DID response".to_string(),
    })
}

fn is_active(status: &Option<Flex>) -> bool {
    match status {
        Some(Flex::Str(s)) => {
            let u = s.trim().to_uppercase();
            u == "ACTIVE" || u.ends_with("_ACTIVE")
        }
        _ => false,
    }
}

fn kyc_value(kyc: &Option<Flex>) -> Option<u64> {
    match kyc {
        Some(Flex::Num(n)) => Some(*n),
        Some(Flex::Str(s)) => s.trim().parse::<u64>().ok(),
        None => None,
    }
}

fn check_me_id(deps: Deps, address: &str) -> Result<(), ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(address),
    };
    let raw = cosmwasm_std::to_vec(&request).map_err(StdError::from)?;
    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(StdError::generic_err(format!("DID query system error: {}", e)).into())
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(StdError::generic_err(format!("DID query error: {}", e)).into())
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let doc = parse_did(data.as_slice())?;
    if !is_active(&doc.status) {
        return Err(ContractError::PayeeNotEligible {
            reason: "ME ID is not ACTIVE".to_string(),
        });
    }
    match kyc_value(&doc.kyc_level) {
        Some(l) if l >= 1 => Ok(()),
        _ => Err(ContractError::PayeeNotEligible {
            reason: "KYC level below 1".to_string(),
        }),
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}
