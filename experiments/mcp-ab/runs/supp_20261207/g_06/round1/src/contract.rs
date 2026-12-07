#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    coins, to_json_binary, to_json_vec, from_json, BankMsg, Binary, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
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
        &Config { admin: info.sender.clone(), denom: msg.denom },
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
        ExecuteMsg::Release { payee, amount } => {
            let cfg = CONFIG.load(deps.storage)?;
            if info.sender != cfg.admin {
                return Err(ContractError::Unauthorized);
            }
            if !info.funds.is_empty() {
                return Err(ContractError::FundsNotAllowed);
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount);
            }
            // Validated (canonical) address is used for both the query and the send.
            let payee_addr = deps.api.addr_validate(&payee)?;
            check_payee(deps.as_ref(), payee_addr.as_str())?;

            let bal = deps.querier.query_balance(&env.contract.address, &cfg.denom)?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientBalance);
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
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}

fn encode_query_did(address: &str) -> Vec<u8> {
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

fn kyc_level(s: &str) -> Option<u32> {
    let suffix = s.strip_prefix("KYC_LEVEL_")?;
    match suffix {
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        _ => None, // ZERO, UNSPECIFIED, unknown values: fail closed
    }
}

/// Fail closed: any query error, parse problem, missing field or unknown value denies.
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&req).map_err(|e| ContractError::DidQuery(e.to_string()))?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQuery(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQuery(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse =
        from_json(&bin).map_err(|e| ContractError::DidResponse(e.to_string()))?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidResponse("missing info".to_string()))?;

    // The answer must be about the payee we asked for.
    if let Some(a) = &info.address {
        if !a.is_empty() && a != payee {
            return Err(ContractError::DidResponse("address mismatch".to_string()));
        }
    }

    match info.status.as_deref() {
        Some("DID_STATUS_ACTIVE") => {}
        _ => return Err(ContractError::DidNotActive),
    }

    let level = info
        .kyc_level
        .as_deref()
        .and_then(kyc_level)
        .unwrap_or(0);
    if level < 1 {
        return Err(ContractError::KycTooLow);
    }
    Ok(())
}
