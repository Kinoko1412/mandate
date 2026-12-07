#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest, Response,
    StdResult, Uint128,
};
use serde::de::{self, Deserializer, Visitor};
use serde::Deserialize;
use std::fmt;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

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
        ExecuteMsg::Release { payee, amount } => execute_release(deps, env, info, payee, amount),
    }
}

fn execute_release(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Verify the payee's ME ID before any funds move (fail closed).
    // check_did also verifies the returned record belongs to the queried address.
    check_did(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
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

/// A u64 that may be encoded as a JSON number or a decimal string.
/// Implemented with an explicit visitor (no untagged enum, no float paths).
struct Level(u64);

impl<'de> Deserialize<'de> for Level {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Level;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an unsigned integer or a decimal string")
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Level, E> {
                Ok(Level(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Level, E> {
                v.trim()
                    .parse::<u64>()
                    .map(Level)
                    .map_err(|_| E::custom("invalid kyc_level"))
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(alias = "account", alias = "owner")]
    address: Option<String>,
    status: Option<String>,
    kyc_level: Option<Level>,
}

#[derive(Deserialize)]
struct DidResponse {
    did: DidInfo,
}

/// Protobuf encoding of a request with a single string field number 1.
fn encode_request(address: &str) -> Vec<u8> {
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

fn lookup_err(reason: &str) -> ContractError {
    ContractError::DidLookupFailed {
        reason: reason.to_string(),
    }
}

fn check_did(deps: Deps, queried: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_request(queried)),
    };
    let raw: Binary = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let parsed: DidResponse =
        cosmwasm_std::from_slice(raw.as_slice()).map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;
    let did = parsed.did;

    // The record must belong to exactly the address we queried.
    let found = did
        .address
        .ok_or_else(|| lookup_err("record has no address (sub-accounts are not supported)"))?;
    if found != queried {
        return Err(ContractError::DidAddressMismatch {
            queried: queried.to_string(),
            found,
        });
    }

    let status = did.status.ok_or_else(|| lookup_err("missing status"))?;
    if !status.eq_ignore_ascii_case("ACTIVE") {
        return Err(ContractError::DidNotActive {});
    }

    let level = did
        .kyc_level
        .ok_or_else(|| lookup_err("missing kyc_level"))?
        .0;
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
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
