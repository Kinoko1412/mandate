use cosmwasm_std::{
    coins, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: Option<String>,
}

#[cfg_attr(not(feature = "library"), cosmwasm_std::entry_point)]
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

#[cfg_attr(not(feature = "library"), cosmwasm_std::entry_point)]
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
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }

    verify_payee(deps.as_ref(), &payee)?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee.clone(),
            amount: coins(amount.u128(), config.denom),
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount))
}

/// Fails closed: any query error, unparsable response, address mismatch,
/// non-active status or unknown/low KYC level rejects the payment.
fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let did = fetch_did(deps, payee)?;
    let info = did.info;

    if info.address != payee {
        return Err(ContractError::AddressMismatch {});
    }
    if info.status != DID_ACTIVE {
        return Err(ContractError::DidNotActive {});
    }
    let level = info
        .kyc_level
        .as_deref()
        .map(parse_kyc_level)
        .unwrap_or(0);
    if level < 1 {
        return Err(ContractError::KycInsufficient {});
    }
    Ok(())
}

fn parse_kyc_level(s: &str) -> u32 {
    let name = s.trim().strip_prefix("KYC_LEVEL_").unwrap_or(s.trim());
    match name {
        "ONE" | "1" => 1,
        "TWO" | "2" => 2,
        "THREE" | "3" => 3,
        "FOUR" | "4" => 4,
        "FIVE" | "5" => 5,
        // zero, none, unspecified, unknown => not sufficient
        _ => 0,
    }
}

fn encode_did_request(address: &str) -> Vec<u8> {
    let mut out = vec![0x0a];
    let mut len = address.len();
    loop {
        let b = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
    out.extend_from_slice(address.as_bytes());
    out
}

#[allow(deprecated)]
fn fetch_did(deps: Deps, address: &str) -> Result<DidResponse, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_did_request(address)),
    };
    let raw = to_json_vec(&request).map_err(|e| ContractError::DidQuery(e.to_string()))?;
    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(ContractError::DidQuery(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => Err(ContractError::DidQuery(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => {
            from_json::<DidResponse>(&bin).map_err(|e| ContractError::DidQuery(e.to_string()))
        }
    }
}

#[cfg_attr(not(feature = "library"), cosmwasm_std::entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
