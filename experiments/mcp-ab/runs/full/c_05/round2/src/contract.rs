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

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
const MIN_KYC_LEVEL: u8 = 1;

#[derive(Deserialize, Debug)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize, Debug)]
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
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom.clone(),
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender)
        .add_attribute("denom", msg.denom))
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

    verify_payee(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.to_string(), config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {
            have: balance.amount.to_string(),
            need: amount.to_string(),
        });
    }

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

/// Encode `QueryDid { string address = 1; }` as protobuf.
fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let mut b = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
        }
        out.push(b);
        if len == 0 {
            break;
        }
    }
    out.extend_from_slice(bytes);
    out
}

/// Parse a KYC level string enum such as `KYC_LEVEL_ONE` into a number.
/// Unknown or missing levels give 0, which is rejected.
fn parse_kyc_level(level: &str) -> u8 {
    let suffix = match level.strip_prefix("KYC_LEVEL_") {
        Some(s) => s,
        None => return 0,
    };
    match suffix {
        "ONE" => 1,
        "TWO" => 2,
        "THREE" => 3,
        "FOUR" => 4,
        "FIVE" => 5,
        other => other.parse::<u8>().unwrap_or(0),
    }
}

fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let raw = to_json_vec(&request).map_err(|e| ContractError::DidLookupFailed {
        reason: e.to_string(),
    })?;

    let response: Binary = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidLookupFailed {
                reason: e.to_string(),
            })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidLookupFailed { reason: e })
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let parsed: DidResponse =
        from_json(&response).map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let did = parsed.info.ok_or_else(|| ContractError::DidLookupFailed {
        reason: "empty DID response".to_string(),
    })?;

    // The returned record must belong to the address we queried (the DID may
    // have been re-issued; sub-accounts are not found by this query).
    if did.address != payee {
        return Err(ContractError::DidAddressMismatch {
            queried: payee.to_string(),
            returned: did.address,
        });
    }

    if did.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive { status: did.status });
    }
    if parse_kyc_level(&did.kyc_level) < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow {
            level: did.kyc_level,
        });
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
