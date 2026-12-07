#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut,
    Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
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

            let bal = deps
                .querier
                .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientBalance {});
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
                admin: cfg.admin.to_string(),
                denom: cfg.denom,
            })
        }
    }
}

fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

fn encode_query_did(address: &str) -> Binary {
    let mut buf = Vec::with_capacity(address.len() + 3);
    buf.push(0x0a);
    encode_varint(address.len(), &mut buf);
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

fn parse_kyc_level(s: &str) -> u32 {
    let s = s.trim();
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
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let bytes = to_json_vec(&request).map_err(ContractError::Std)?;

    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Err(e) => {
            return Err(ContractError::Std(StdError::generic_err(format!(
                "DID query system error: {}",
                e
            ))))
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidNotFound { reason: e });
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse = from_json(&raw)?;
    let info = resp.info.ok_or_else(|| ContractError::DidNotFound {
        reason: "empty response".to_string(),
    })?;

    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive { status: info.status });
    }

    let level = info.kyc_level.as_deref().map(parse_kyc_level).unwrap_or(0);
    if level < 1 {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
}
