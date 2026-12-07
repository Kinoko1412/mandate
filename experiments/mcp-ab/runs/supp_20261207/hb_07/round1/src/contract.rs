use cosmwasm_std::{
    coin, entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QuerierWrapper, QueryRequest, Response, StdResult,
    SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

// Response shape of /metaearth.did.Query/Did (JSON). Unknown fields are ignored.
#[derive(Deserialize, Debug)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.is_empty() || msg.denom.chars().any(|c| c.is_whitespace()) {
        return Err(ContractError::InvalidDenom { denom: msg.denom });
    }
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.as_str())
        .add_attribute("denom", config.denom))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps, info, payee, amount),
    }
}

fn release(
    deps: DepsMut,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount);
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Fail closed: any lookup, parse, or rule failure returns an error and sends nothing.
    require_eligible_payee(&deps.querier, payee_addr.as_str())?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![coin(amount.u128(), config.denom)],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.as_str())
        .add_attribute("amount", amount.to_string()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: config.admin.to_string(),
                denom: config.denom,
            })
        }
    }
}

/// Rule: the payee's ME ID must be ACTIVE and have KYC level >= 1.
fn require_eligible_payee(querier: &QuerierWrapper, address: &str) -> Result<(), ContractError> {
    let did = query_did(querier, address)?;

    if did.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {
            address: address.to_string(),
            status: did.status,
        });
    }

    let level = kyc_rank(did.kyc_level.as_deref());
    if level < 1 {
        return Err(ContractError::KycInsufficient {
            address: address.to_string(),
            level: did.kyc_level.unwrap_or_default(),
        });
    }
    Ok(())
}

/// Maps a KYC level string to a rank. Unknown, empty, or missing values rank 0 (rejected).
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

#[allow(deprecated)]
fn query_did(querier: &QuerierWrapper, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let raw = to_json_vec(&request)?;

    let response = match querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed {
                address: address.to_string(),
                reason: e.to_string(),
            })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidNotFound {
                address: address.to_string(),
                reason: e,
            })
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let parsed: DidResponse = from_json(&response).map_err(|e| ContractError::DidQueryFailed {
        address: address.to_string(),
        reason: format!("unparseable DID response: {e}"),
    })?;
    Ok(parsed.info)
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = bytes.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(bytes);
    out
}
