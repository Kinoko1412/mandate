#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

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
            let config = CONFIG.load(deps.storage)?;
            if info.sender != config.admin {
                return Err(ContractError::Unauthorized {});
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount {});
            }
            let payee_addr = deps.api.addr_validate(&payee)?;

            // Compliance gate: must pass before any funds move.
            check_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

            let balance = deps
                .querier
                .query_balance(env.contract.address.clone(), config.denom.clone())?;
            if balance.amount < amount {
                return Err(ContractError::InsufficientFunds {
                    have: balance.amount.to_string(),
                    need: amount.to_string(),
                });
            }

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

/// Protobuf encoding of `QueryDid { string address = 1; }`.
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

/// Maps the KYC level enum string to a number. Unknown values map to 0 (fail closed).
fn kyc_level_number(level: &str) -> u32 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        "KYC_LEVEL_FIVE" => 5,
        other => match other.strip_prefix("KYC_LEVEL_") {
            Some(rest) => rest.parse::<u32>().unwrap_or(0),
            None => 0,
        },
    }
}

fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request).map_err(|e| ContractError::DidLookupFailed {
        reason: e.to_string(),
    })?;

    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidLookupFailed { reason: e });
        }
        SystemResult::Err(e) => {
            return Err(ContractError::DidLookupFailed {
                reason: e.to_string(),
            });
        }
    };

    let parsed: DidResponse =
        cosmwasm_std::from_json(&data).map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;
    let info = parsed.info.ok_or_else(|| ContractError::DidLookupFailed {
        reason: "empty DID info".to_string(),
    })?;

    // The record must belong to exactly the address we queried (a re-issued DID
    // could otherwise return another account's record). Missing address fails closed.
    let returned = info.address.unwrap_or_default();
    if returned != payee {
        return Err(ContractError::DidAddressMismatch {
            queried: payee.to_string(),
            returned,
        });
    }

    let status = info.status.unwrap_or_default();
    if status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive { status });
    }

    let level = info.kyc_level.unwrap_or_default();
    if kyc_level_number(&level) < 1 {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
}
