#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_schema::cw_serde;
use cosmwasm_std::{
    to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdError, StdResult, Uint128,
};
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
    #[error("DID record address does not match the queried payee address")]
    DidAddressMismatch,
}

/// Concrete typed DID record (String / u64 fields only).
#[derive(serde::Deserialize, Default)]
struct DidFields {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    kyc_level: u64,
}

#[derive(serde::Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    did: DidFields,
}

/// Result of a DID lookup: the address the record belongs to and the verdict.
struct DidCheck {
    record_address: String,
    eligible: bool,
}

fn is_active(status: &str) -> bool {
    let u = status.to_ascii_uppercase();
    u == "ACTIVE" || u == "DID_STATUS_ACTIVE"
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

/// Queries the DID record of `queried`. Fails closed: any query error yields
/// an empty record address (which never equals the queried address).
fn query_did(deps: Deps, queried: &str) -> DidCheck {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(queried),
    };
    match deps.querier.query::<DidResponse>(&req) {
        Ok(r) => DidCheck {
            eligible: is_active(&r.did.status) && r.did.kyc_level >= MIN_KYC_LEVEL,
            record_address: r.did.address,
        },
        Err(_) => DidCheck {
            record_address: String::new(),
            eligible: false,
        },
    }
}

/// Ok only when the record belongs to the queried address, is ACTIVE and KYC >= 1.
fn payee_eligible(deps: Deps, queried: &str) -> Result<bool, ContractError> {
    let check = query_did(deps, queried);
    if check.record_address != queried {
        return Err(ContractError::DidAddressMismatch);
    }
    Ok(check.eligible)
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
            let queried = payee_addr.to_string();
            let check = query_did(deps.as_ref(), &queried);
            if check.record_address != queried {
                return Err(ContractError::DidAddressMismatch);
            }
            if !check.eligible {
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
                    to_address: queried.clone(),
                    amount: vec![Coin {
                        denom: cfg.denom,
                        amount,
                    }],
                })
                .add_attribute("action", "release")
                .add_attribute("payee", queried))
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
