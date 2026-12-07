#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    coin, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps, DepsMut, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel", alias = "kyc_level")]
    kyc_level: String,
}

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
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
        ExecuteMsg::Release { payee, amount } => execute_release(deps, info, payee, amount),
    }
}

fn execute_release(
    deps: DepsMut,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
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
            amount: vec![coin(amount.u128(), cfg.denom)],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
}

/// Encode a protobuf message with a single string field number 1.
fn encode_did_request(address: &str) -> Vec<u8> {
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

fn kyc_rank(level: &str) -> u32 {
    let name = level.strip_prefix("KYC_LEVEL_").unwrap_or(level);
    match name {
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
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_did_request(payee)),
    };
    let raw = to_json_vec(&request)?;
    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
        _ => return Err(ContractError::DidNotFound {}),
    };
    let resp: DidResponse =
        cosmwasm_std::from_json(&data).map_err(|_| ContractError::DidNotFound {})?;
    let info = resp.info.ok_or(ContractError::DidNotFound {})?;
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive {});
    }
    if kyc_rank(&info.kyc_level) < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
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
