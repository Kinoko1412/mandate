#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
struct DidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: String,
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
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_payee(deps.as_ref(), payee_addr.as_str())?;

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

fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn encode_query_did(address: &str) -> Vec<u8> {
    let mut v = vec![0x0a];
    encode_varint(address.len(), &mut v);
    v.extend_from_slice(address.as_bytes());
    v
}

fn kyc_level_number(s: &str) -> u32 {
    let suffix = s.strip_prefix("KYC_LEVEL_").unwrap_or(s);
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

#[allow(deprecated)]
fn check_payee(deps: Deps, address: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let raw = cosmwasm_std::to_json_vec(&req)?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: DidResponse = cosmwasm_std::from_json(&bin)
        .map_err(|e| ContractError::DidParseFailed(e.to_string()))?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidParseFailed("missing info".to_string()))?;

    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive {});
    }
    let level = info.kyc_level.as_deref().map(kyc_level_number).unwrap_or(0);
    if level < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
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
