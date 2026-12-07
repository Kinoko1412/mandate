use cosmwasm_schema::{cw_serde, QueryResponses};
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Coin, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult,
    Uint128,
};
use cw_storage_plus::Item;
use serde::Deserialize;
use thiserror::Error;

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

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
#[derive(QueryResponses)]
pub enum QueryMsg {
    #[returns(Config)]
    Config {},
}

#[derive(Error, Debug, PartialEq)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] StdError),
    #[error("unauthorized")]
    Unauthorized,
    #[error("funds must not be sent with this message")]
    FundsNotAllowed,
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("insufficient contract balance")]
    InsufficientBalance,
    #[error("payee has no valid ME ID")]
    NoDid,
    #[error("payee ME ID is not active")]
    DidNotActive,
    #[error("payee KYC level is insufficient")]
    KycInsufficient,
}

#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    did: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
}

fn varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn encode_query_did(address: &str) -> Binary {
    let mut data = vec![0x0a];
    varint(address.len(), &mut data);
    data.extend_from_slice(address.as_bytes());
    Binary::from(data)
}

/// Fail closed: only known enum names with level >= 1 are accepted.
fn kyc_at_least_one(level: &str) -> bool {
    matches!(
        level,
        "KYC_LEVEL_ONE"
            | "KYC_LEVEL_TWO"
            | "KYC_LEVEL_THREE"
            | "KYC_LEVEL_FOUR"
            | "KYC_LEVEL_FIVE"
    )
}

fn check_payee(deps: Deps, payee: &Addr) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee.as_str()),
    };
    let bytes = to_json_vec(&req)?;
    let raw = match deps.querier.raw_query(&bytes) {
        SystemResult::Ok(ContractResult::Ok(b)) => b,
        // any failure (incl. "DID not found") denies payment
        _ => return Err(ContractError::NoDid),
    };
    let resp: DidResponse = from_json(&raw).map_err(|_| ContractError::NoDid)?;
    if resp.info.did.is_empty() {
        return Err(ContractError::NoDid);
    }
    if resp.info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive);
    }
    if !kyc_at_least_one(&resp.info.kyc_level) {
        return Err(ContractError::KycInsufficient);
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
            if !info.funds.is_empty() {
                return Err(ContractError::FundsNotAllowed);
            }
            if amount.is_zero() {
                return Err(ContractError::ZeroAmount);
            }
            let payee = deps.api.addr_validate(&payee)?;
            let bal = deps
                .querier
                .query_balance(env.contract.address.clone(), cfg.denom.clone())?;
            if bal.amount < amount {
                return Err(ContractError::InsufficientBalance);
            }
            check_payee(deps.as_ref(), &payee)?;
            Ok(Response::new()
                .add_message(BankMsg::Send {
                    to_address: payee.to_string(),
                    amount: vec![Coin {
                        denom: cfg.denom,
                        amount,
                    }],
                })
                .add_attribute("action", "release")
                .add_attribute("payee", payee))
        }
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => to_json_binary(&CONFIG.load(deps.storage)?),
    }
}
