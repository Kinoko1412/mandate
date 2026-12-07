#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult,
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
    status: Option<String>,
    #[serde(rename = "kycLevel")]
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
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => {
            let config = CONFIG.load(deps.storage)?;
            if info.sender != config.admin {
                return Err(ContractError::Unauthorized {});
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount {});
            }
            if payee.trim().is_empty() {
                return Err(ContractError::InvalidPayee {});
            }

            check_payee_eligible(deps.as_ref(), &payee)?;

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

/// protobuf: message with a single string field number 1.
fn encode_query_did(address: &str) -> Vec<u8> {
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
    out
}

fn kyc_level_value(level: &str) -> u32 {
    let l = level.trim().to_ascii_uppercase();
    let suffix = l.strip_prefix("KYC_LEVEL_").unwrap_or(&l);
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request).map_err(ContractError::Std)?;

    let res = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let parsed: DidResponse = cosmwasm_std::from_json(&res)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let info = parsed
        .info
        .ok_or_else(|| ContractError::DidQueryFailed("missing info".to_string()))?;

    let status = info.status.unwrap_or_default();
    if status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive(status));
    }

    let level = info.kyc_level.unwrap_or_default();
    if kyc_level_value(&level) < 1 {
        return Err(ContractError::KycTooLow(level));
    }
    Ok(())
}
