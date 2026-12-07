#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    coins, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Debug)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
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
            let cfg = CONFIG.load(deps.storage)?;
            if info.sender != cfg.admin {
                return Err(ContractError::Unauthorized {});
            }
            if amount.is_zero() {
                return Err(ContractError::InvalidAmount {});
            }
            let payee_addr = deps.api.addr_validate(&payee)?;

            let did = query_did(deps.as_ref(), payee_addr.as_str())?;

            if did.status.as_deref() != Some("DID_STATUS_ACTIVE") {
                return Err(ContractError::DidNotActive {});
            }
            if kyc_value(did.kyc_level.as_deref()) < 1 {
                return Err(ContractError::KycTooLow {});
            }
            match did.address.as_deref() {
                Some(a) if a == payee_addr.as_str() => {}
                _ => return Err(ContractError::AddressMismatch {}),
            }

            let bal = deps
                .querier
                .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientBalance {});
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

fn kyc_value(level: Option<&str>) -> u32 {
    let s = match level {
        Some(s) => s,
        None => return 0,
    };
    match s {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        "KYC_LEVEL_FIVE" => 5,
        other => other
            .strip_prefix("KYC_LEVEL_")
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0),
    }
}

/// protobuf: field 1 (string) = tag 0x0a, varint length, bytes
fn encode_query_did(address: &str) -> Vec<u8> {
    let b = address.as_bytes();
    let mut out = vec![0x0a];
    let mut len = b.len();
    loop {
        let mut byte = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            byte |= 0x80;
            out.push(byte);
        } else {
            out.push(byte);
            break;
        }
    }
    out.extend_from_slice(b);
    out
}

#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let raw = to_json_vec(&req)?;
    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => {
            let resp: DidResponse = from_json(&bin)
                .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
            Ok(resp.info)
        }
    }
}
