#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Coin, Deps, DepsMut,
    Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Debug)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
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
            let payee_addr = deps.api.addr_validate(&payee)?;

            check_payee(deps.as_ref(), payee_addr.as_str())?;

            let balance = deps
                .querier
                .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
            if balance.amount < amount {
                return Err(ContractError::InsufficientFunds {});
            }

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

#[cfg_attr(not(feature = "library"), entry_point)]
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

/// protobuf: message QueryDid { string address = 1; }
fn encode_query_did(address: &str) -> Vec<u8> {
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

fn kyc_level_number(level: &str) -> u32 {
    let upper = level.trim().to_uppercase();
    let suffix = upper.strip_prefix("KYC_LEVEL_").unwrap_or(&upper);
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        "SIX" => 6,
        "SEVEN" => 7,
        "EIGHT" => 8,
        "NINE" => 9,
        "TEN" => 10,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

fn check_payee(deps: Deps, address: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let raw = to_json_vec(&request)?;

    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidNotFound(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidNotFound(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse = from_json(&data)
        .map_err(|e| ContractError::DidNotFound(format!("unparsable DID response: {}", e)))?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidNotFound("empty DID response".to_string()))?;

    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive(info.status));
    }
    if kyc_level_number(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow(info.kyc_level));
    }
    Ok(())
}
