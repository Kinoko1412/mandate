#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, Binary, BankMsg, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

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
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    let payee_addr = deps.api.addr_validate(&payee)?;

    // Fail closed: any query/parse/mismatch failure rejects the release.
    check_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.as_str(), cfg.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {});
    }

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

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default, alias = "kycLevel")]
    kyc_level: Option<u32>,
}

#[derive(Deserialize)]
struct DidWrapper {
    #[serde(alias = "didDocument", alias = "did_document", alias = "me_id")]
    did: DidInfo,
}

fn status_is_active(s: &str) -> bool {
    let s = s.trim();
    s.eq_ignore_ascii_case("ACTIVE") || s.eq_ignore_ascii_case("DID_STATUS_ACTIVE")
}

fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    // QueryDidRequest { string address = 1; } encoded by hand as protobuf.
    let queried_address: String = payee.to_string();
    let req = encode_string_field(1, &queried_address);
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(req),
    };
    let raw: Binary = deps
        .querier
        .query(&request)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;

    let info = parse_did(raw.as_slice())?;
    let info_address: String = match info.address.clone() {
        Some(a) => a,
        None => return Err(ContractError::DidAddressMismatch {}),
    };

    // The returned record must belong to exactly the address we queried
    // (sub-accounts are not found by the query, so they are rejected too).
    if info_address != queried_address {
        return Err(ContractError::DidAddressMismatch {});
    }

    let active = info.status.as_deref().map(status_is_active).unwrap_or(false);
    if !active {
        return Err(ContractError::DidNotActive {});
    }
    let level = u64::from(info.kyc_level.unwrap_or(0));
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
}

fn parse_did(data: &[u8]) -> Result<DidInfo, ContractError> {
    if let Ok(w) = cosmwasm_std::from_json::<DidWrapper>(data) {
        return Ok(w.did);
    }
    cosmwasm_std::from_json::<DidInfo>(data)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))
}

fn encode_string_field(field: u32, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(((field << 3) | 2) as u8);
    let mut len = value.len() as u64;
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
    out.extend_from_slice(value.as_bytes());
    out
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
