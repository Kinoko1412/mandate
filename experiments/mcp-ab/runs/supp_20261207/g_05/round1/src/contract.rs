#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps, DepsMut, Env,
    MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    info: Option<DidInfo>,
}

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
    kyc_level: String,
}

fn encode_varint(mut v: usize, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// protobuf QueryDid { string address = 1; }
fn encode_query_did(address: &str) -> Binary {
    let mut buf = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a);
    encode_varint(address.len(), &mut buf);
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

/// Numeric KYC level from the enum string. Unknown / unverified => 0 (fail closed).
fn kyc_rank(level: &str) -> u32 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        "KYC_LEVEL_FIVE" => 5,
        _ => 0,
    }
}

#[allow(deprecated)]
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let raw = to_json_vec(&request).map_err(ContractError::Std)?;

    let bytes = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(b)) => b,
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidLookupFailed(e))
        }
        SystemResult::Err(e) => return Err(ContractError::DidLookupFailed(e.to_string())),
    };

    let resp: DidResponse = cosmwasm_std::from_json(&bytes)
        .map_err(|e| ContractError::DidLookupFailed(e.to_string()))?;
    let info = resp
        .info
        .ok_or_else(|| ContractError::DidLookupFailed("empty response".to_string()))?;

    // The returned record must belong to the payee we asked about.
    if info.address != payee {
        return Err(ContractError::DidLookupFailed(
            "address mismatch in DID response".to_string(),
        ));
    }
    if info.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow);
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
    if msg.denom.trim().is_empty() {
        return Err(ContractError::Std(StdError::generic_err("empty denom")));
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
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(ContractError::Unauthorized);
    }
    if !info.funds.is_empty() {
        return Err(ContractError::FundsNotAccepted);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }

    // Canonical (lowercase, valid bech32) address only; the same string is queried and paid.
    let payee_addr = deps.api.addr_validate(&payee)?;

    check_payee(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address, cfg.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance);
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![cosmwasm_std::coin(amount.u128(), cfg.denom)],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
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
