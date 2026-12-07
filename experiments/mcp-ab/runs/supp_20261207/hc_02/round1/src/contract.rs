use cosmwasm_std::{
    coin, entry_point, from_json, to_json_binary, to_json_vec, BankMsg, Binary, ContractResult,
    Deps, DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult,
    Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
const MIN_KYC_RANK: u8 = 1;

#[derive(Deserialize, Debug, Clone)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug, Clone)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: String,
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.trim().is_empty() {
        return Err(ContractError::EmptyDenom);
    }
    let config = Config {
        admin: info.sender,
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.as_str())
        .add_attribute("denom", config.denom.as_str()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps.as_ref(), info, payee, amount),
    }
}

fn release(
    deps: Deps,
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
    let did = query_did(deps, payee_addr.as_str())?;

    // Fail closed: the response must describe the payee we asked about.
    if did.address != payee_addr.as_str() {
        return Err(ContractError::DidAddressMismatch);
    }
    if did.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_rank(&did.kyc_level) < MIN_KYC_RANK {
        return Err(ContractError::KycLevelTooLow);
    }

    let send = BankMsg::Send {
        to_address: payee_addr.to_string(),
        amount: vec![coin(amount.u128(), config.denom)],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.as_str())
        .add_attribute("amount", amount.to_string()))
}

/// Queries `/metaearth.did.Query/Did` through the Stargate router.
#[allow(deprecated)]
fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let request_bytes = to_json_vec(&request)?;

    let response = match deps.querier.raw_query(&request_bytes) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let parsed: DidQueryResponse =
        from_json(&response).map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    Ok(parsed.info)
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(address.len() + 4);
    out.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(address.as_bytes());
    out
}

/// Unknown or missing KYC strings map to 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: config.admin.into_string(),
                denom: config.denom,
            })
        }
    }
}
