#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty,
    Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
pub use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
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
            if !info.funds.is_empty() {
                return Err(ContractError::FundsNotAllowed {});
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount {});
            }
            let payee_addr = deps.api.addr_validate(&payee)?;
            check_payee(deps.as_ref(), payee_addr.as_str())?;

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
    }
}

fn encode_request(address: &str) -> Vec<u8> {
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
    out
}

fn kyc_rank(level: &str) -> u32 {
    let l = level.trim();
    if let Ok(n) = l.parse::<u32>() {
        return n;
    }
    let suffix = l.strip_prefix("KYC_LEVEL_").unwrap_or(l);
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

/// Fails closed: any query failure, parse failure, inactive status or KYC < 1 is an error.
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_request(payee)),
    };
    let raw = to_json_vec(&request).map_err(|e| ContractError::DidQueryFailed {
        reason: e.to_string(),
    })?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed {
                reason: e.to_string(),
            })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed { reason: e })
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse =
        cosmwasm_std::from_json(&bin).map_err(|e| ContractError::DidQueryFailed {
            reason: e.to_string(),
        })?;
    let info = resp.info.ok_or(ContractError::DidQueryFailed {
        reason: "missing info".to_string(),
    })?;
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive {});
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
