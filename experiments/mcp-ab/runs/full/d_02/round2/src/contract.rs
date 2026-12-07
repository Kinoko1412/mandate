#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_schema::cw_serde;
use cosmwasm_std::{
    to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdError, StdResult, Uint128,
};
use cw_storage_plus::Item;
use serde::de::{self, Deserializer, Visitor};
use thiserror::Error;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const MIN_KYC_LEVEL: u64 = 1;

#[cw_serde]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

pub const CONFIG: Item<Config> = Item::new("config");

#[cw_serde]
pub struct InstantiateMsg {
    pub denom: String,
}

#[cw_serde]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[cw_serde]
pub enum QueryMsg {
    Config {},
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized")]
    Unauthorized,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("insufficient contract balance")]
    InsufficientFunds,
    #[error("payee ME ID is not eligible (must be ACTIVE with KYC level >= 1)")]
    NotEligible,
    #[error("DID record address does not match the queried payee address")]
    DidAddressMismatch,
}

/// A value that may be encoded as an integer or a string; stored as text.
/// Hand-written visitor (no serde untagged buffering, no float handling).
#[derive(Debug, Clone, Default)]
struct Flex(String);

impl<'de> serde::Deserialize<'de> for Flex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Flex;
            fn expecting(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.write_str("an integer or a string")
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Flex, E> {
                Ok(Flex(v.to_string()))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Flex, E> {
                Ok(Flex(v.to_string()))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Flex, E> {
                Ok(Flex(v.to_string()))
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(serde::Deserialize, Default)]
struct DidFields {
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    status: Option<Flex>,
    #[serde(default)]
    kyc_level: Option<Flex>,
}

#[derive(serde::Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    did: Option<DidFields>,
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    status: Option<Flex>,
    #[serde(default)]
    kyc_level: Option<Flex>,
}

fn is_active(f: &Flex) -> bool {
    let u = f.0.to_ascii_uppercase();
    u == "ACTIVE" || u == "DID_STATUS_ACTIVE" || u == "1"
}

fn kyc_value(f: &Flex) -> u64 {
    f.0.trim().parse::<u64>().unwrap_or(0)
}

/// Protobuf encoding of a request holding a single string field number 1.
fn encode_request(id: &str) -> Binary {
    let bytes = id.as_bytes();
    let mut out: Vec<u8> = vec![0x0a];
    let mut len = bytes.len();
    loop {
        let b = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
    out.extend_from_slice(bytes);
    Binary::from(out)
}

/// Returns Ok(true) only when the DID record belongs to the queried address,
/// is ACTIVE and has KYC level >= 1. Fails closed on any error or missing field.
fn payee_eligible(deps: Deps, payee: &str) -> Result<bool, ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let raw = match deps.querier.query::<DidResponse>(&req) {
        Ok(r) => r,
        Err(_) => return Ok(false),
    };
    let (addr, status, kyc) = match raw.did {
        Some(d) => (d.address, d.status, d.kyc_level),
        None => (raw.address, raw.status, raw.kyc_level),
    };
    // The record must be bound to exactly the address we queried.
    match addr {
        Some(a) if a == payee => {}
        _ => return Err(ContractError::DidAddressMismatch),
    }
    Ok(match (status, kyc) {
        (Some(s), Some(k)) => is_active(&s) && kyc_value(&k) >= MIN_KYC_LEVEL,
        _ => false,
    })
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
            admin: info.sender,
            denom: msg.denom,
        },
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
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount);
            }
            let payee_addr = deps.api.addr_validate(&payee)?;
            if !payee_eligible(deps.as_ref(), payee_addr.as_str())? {
                return Err(ContractError::NotEligible);
            }
            let bal = deps
                .querier
                .query_balance(env.contract.address, cfg.denom.clone())?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientFunds);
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
                .add_attribute("payee", payee_addr))
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
