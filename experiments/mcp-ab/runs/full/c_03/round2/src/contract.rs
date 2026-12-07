#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, ContractResult, Coin, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
const MIN_KYC_LEVEL: u8 = 1;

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
    #[serde(default)]
    sub_account: String,
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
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
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }

    let payee_addr = deps.api.addr_validate(&payee)?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {});
    }

    check_payee_eligible(deps.as_ref(), &payee_addr)?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![Coin {
                denom: config.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
        .add_attribute("amount", amount))
}

/// Encode protobuf message with a single string field number 1.
fn encode_did_request(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let low = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(low);
            break;
        }
        out.push(low | 0x80);
    }
    out.extend_from_slice(bytes);
    out
}

fn parse_kyc_level(raw: &str) -> u8 {
    match raw {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        "KYC_LEVEL_THREE" => 3,
        "KYC_LEVEL_FOUR" => 4,
        "KYC_LEVEL_FIVE" => 5,
        // Unknown, empty or unverified values are treated as level 0.
        _ => 0,
    }
}

fn check_payee_eligible(deps: Deps, payee: &Addr) -> Result<(), ContractError> {
    let queried: &str = payee.as_str();

    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_did_request(queried)),
    };
    let raw = to_json_vec(&request).map_err(|e| ContractError::DidQueryFailed {
        reason: e.to_string(),
    })?;

    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed {
                reason: e.to_string(),
            })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed { reason: e })
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let resp: DidResponse = from_json(&bin).map_err(|e| ContractError::DidQueryFailed {
        reason: e.to_string(),
    })?;
    let did = resp.info.ok_or(ContractError::DidNotActive {})?;

    // The returned record must belong to exactly the address we asked about.
    if did.address != queried {
        return Err(ContractError::DidAddressMismatch {});
    }
    if !did.sub_account.is_empty() {
        return Err(ContractError::SubAccountNotAllowed {});
    }
    if did.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {});
    }
    if parse_kyc_level(&did.kyc_level) < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}
