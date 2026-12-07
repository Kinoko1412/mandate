#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut,
    Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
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
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    verify_payee(deps.as_ref(), payee_addr.as_str())?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![Coin {
                denom: cfg.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
}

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

fn kyc_at_least_one(level: &str) -> bool {
    match level {
        "KYC_LEVEL_ONE" | "KYC_LEVEL_TWO" | "KYC_LEVEL_THREE" | "KYC_LEVEL_FOUR"
        | "KYC_LEVEL_FIVE" => true,
        other => {
            // tolerate numeric forms such as "1", "2" or "KYC_LEVEL_2"
            let digits = other.strip_prefix("KYC_LEVEL_").unwrap_or(other);
            match digits.parse::<u32>() {
                Ok(n) => n >= 1,
                Err(_) => false,
            }
        }
    }
}

#[allow(deprecated)]
fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request)?;
    let res = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidLookup(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidLookup(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };
    let parsed: DidResponse =
        from_json(&res).map_err(|e| ContractError::DidLookup(e.to_string()))?;
    let info = parsed
        .info
        .ok_or_else(|| ContractError::DidLookup("missing info".to_string()))?;

    if info.address != payee {
        return Err(ContractError::DidAddressMismatch);
    }
    if info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::DidNotActive);
    }
    if !kyc_at_least_one(&info.kyc_level) {
        return Err(ContractError::KycTooLow);
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: cfg.admin,
                denom: cfg.denom,
            })
        }
    }
}
