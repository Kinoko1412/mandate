#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    coins, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
    kyc_level: String,
}

#[derive(Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.is_empty() {
        return Err(StdError::generic_err("denom must not be empty").into());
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
            if amount.is_zero() {
                return Err(ContractError::InvalidAmount);
            }
            let payee_addr = deps.api.addr_validate(&payee)?;

            check_payee(deps.as_ref(), payee_addr.as_str())?;

            let bal = deps
                .querier
                .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientFunds);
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

fn check_payee(deps: Deps, addr: &str) -> Result<(), ContractError> {
    let resp = query_did(deps, addr)?;
    let info = resp.info.ok_or(ContractError::NoDid)?;
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow);
    }
    Ok(())
}

fn kyc_rank(level: &str) -> u32 {
    let s = level.trim();
    let s = s.strip_prefix("KYC_LEVEL_").unwrap_or(s);
    match s {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u32>().unwrap_or(0),
    }
}

fn encode_string_field1(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = vec![0x0a];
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

#[allow(deprecated)]
fn query_did(deps: Deps, addr: &str) -> Result<DidResponse, ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_string_field1(addr)),
    };
    let raw = to_json_vec(&req)?;
    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => from_json::<DidResponse>(&bin)
            .map_err(|e| ContractError::DidQueryFailed(e.to_string())),
    }
}
