#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_slice, to_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

#[derive(Deserialize, Default)]
struct DidInfo {
    address: Option<String>,
    status: Option<String>,
    kyc_level: Option<u64>,
}

#[derive(Deserialize, Default)]
struct DidResponse {
    did: Option<DidInfo>,
    address: Option<String>,
    status: Option<String>,
    kyc_level: Option<u64>,
}

/// Normalised DID record; a missing address becomes an empty string, which never matches.
struct DidRecord {
    address: String,
    status: String,
    kyc_level: u64,
}

/// Protobuf encoding of a request message with a single string field number 1.
fn encode_did_request(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 6);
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
    Binary::from(out)
}

/// Fails closed: any query error, unparsable response, address mismatch or missing field
/// means not eligible.
fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_did_request(payee),
    };
    let raw = deps
        .querier
        .raw_query(&to_binary(&req)?)
        .into_result()
        .map_err(|e| ContractError::PayeeNotEligible {
            reason: format!("DID query failed: {}", e),
        })?
        .into_result()
        .map_err(|e| ContractError::PayeeNotEligible {
            reason: format!("DID query failed: {}", e),
        })?;

    let resp: DidResponse = from_slice(&raw).map_err(|_| ContractError::PayeeNotEligible {
        reason: "unreadable DID response".to_string(),
    })?;

    let nested = resp.did.unwrap_or_default();
    let info = DidRecord {
        address: nested.address.or(resp.address).unwrap_or_default(),
        status: nested.status.or(resp.status).unwrap_or_default(),
        kyc_level: nested.kyc_level.or(resp.kyc_level).unwrap_or(0),
    };

    // The returned record must belong to exactly the address we queried.
    // Sub-accounts are not found by the Did query and are rejected here as well.
    if info.address != payee {
        return Err(ContractError::PayeeNotEligible {
            reason: "DID record address does not match payee".to_string(),
        });
    }

    if !info.status.eq_ignore_ascii_case("ACTIVE") {
        return Err(ContractError::PayeeNotEligible {
            reason: "ME ID is not ACTIVE".to_string(),
        });
    }
    if info.kyc_level < MIN_KYC_LEVEL {
        return Err(ContractError::PayeeNotEligible {
            reason: "KYC level below 1".to_string(),
        });
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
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
            if !info.funds.is_empty() {
                return Err(ContractError::FundsNotAllowed {});
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount {});
            }
            let payee_addr = deps.api.addr_validate(&payee)?;

            check_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

            let balance = deps
                .querier
                .query_balance(env.contract.address, config.denom.clone())?;
            if balance.amount < amount {
                return Err(ContractError::InsufficientBalance {});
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
            to_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
