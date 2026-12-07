#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdError, StdResult, Uint128,
};
use cosmwasm_schema::cw_serde;
use cw_storage_plus::Item;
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
}

/// Flexible number/string value (chains may encode ints as strings).
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Flex {
    Num(u64),
    Text(String),
}

#[derive(serde::Deserialize, Default)]
struct DidFields {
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
    status: Option<Flex>,
    #[serde(default)]
    kyc_level: Option<Flex>,
}

fn is_active(f: &Flex) -> bool {
    match f {
        Flex::Num(n) => *n == 1,
        Flex::Text(s) => {
            let u = s.to_ascii_uppercase();
            u == "ACTIVE" || u == "DID_STATUS_ACTIVE"
        }
    }
}

fn kyc_value(f: &Flex) -> u64 {
    match f {
        Flex::Num(n) => *n,
        Flex::Text(s) => s.trim().parse::<u64>().unwrap_or(0),
    }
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

/// Fails closed: any query error or unparsable response means not eligible.
fn payee_eligible(deps: Deps, payee: &str) -> bool {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let raw = match deps.querier.query::<DidResponse>(&req) {
        Ok(r) => r,
        Err(_) => return false,
    };
    let (status, kyc) = match raw.did {
        Some(d) => (d.status, d.kyc_level),
        None => (raw.status, raw.kyc_level),
    };
    match (status, kyc) {
        (Some(s), Some(k)) => is_active(&s) && kyc_value(&k) >= MIN_KYC_LEVEL,
        _ => false,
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
            if !payee_eligible(deps.as_ref(), payee_addr.as_str()) {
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
