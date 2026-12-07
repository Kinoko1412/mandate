#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, BankMsg, Binary, Coin, Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest,
    Response, StdResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
    kyc_level: String,
}

/// protobuf encoding of `message { string address = 1; }`
fn encode_query_did(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 6);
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
    Binary::from(out)
}

/// Numeric KYC level from the enum string. Unknown values fail closed (None).
fn parse_kyc_level(s: &str) -> Option<u32> {
    let suffix = s.strip_prefix("KYC_LEVEL_").unwrap_or(s);
    match suffix {
        "" | "ZERO" | "NONE" | "UNSPECIFIED" | "0" => Some(0),
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        other => other.parse::<u32>().ok(),
    }
}

#[allow(deprecated)]
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let resp: DidResponse = deps
        .querier
        .query(&request)
        .map_err(|e| ContractError::DidQueryFailed {
            reason: e.to_string(),
        })?;

    if resp.info.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {
            status: resp.info.status,
        });
    }
    match parse_kyc_level(&resp.info.kyc_level) {
        Some(level) if level >= 1 => Ok(()),
        _ => Err(ContractError::KycInsufficient {
            level: resp.info.kyc_level,
        }),
    }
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
                .add_attribute("amount", amount.to_string()))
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
