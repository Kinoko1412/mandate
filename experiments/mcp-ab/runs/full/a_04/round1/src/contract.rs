#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_slice, to_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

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

    // Fail closed: any lookup/parse problem is an error.
    check_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

    let bal = deps.querier.query_balance(&env.contract.address, &cfg.denom)?;
    if bal.amount < amount {
        return Err(ContractError::InsufficientFunds {
            have: bal.amount.to_string(),
            need: amount.to_string(),
        });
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

/// A value that may arrive as a JSON string or number.
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
enum Flex {
    Str(String),
    Num(u64),
}

#[derive(Deserialize, Default, Debug)]
struct DidRecord {
    #[serde(default, alias = "state")]
    status: Option<Flex>,
    #[serde(default, alias = "kycLevel", alias = "kyc", alias = "level")]
    kyc_level: Option<Flex>,
}

#[derive(Deserialize, Default, Debug)]
struct DidResponse {
    #[serde(default)]
    did: Option<DidRecord>,
    #[serde(flatten)]
    flat: DidRecord,
}

/// Minimal protobuf request: field 1 (string) = identifier.
fn encode_request(id: &str) -> Binary {
    let bytes = id.as_bytes();
    let mut out = vec![0x0a];
    let mut len = bytes.len();
    loop {
        let b = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
    out.extend_from_slice(bytes);
    Binary::from(out)
}

fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let raw: Binary = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::DidQueryFailed {
            reason: e.to_string(),
        })?;
    let resp: DidResponse = from_slice(raw.as_slice()).map_err(|e| ContractError::DidQueryFailed {
        reason: e.to_string(),
    })?;
    let rec = match resp.did {
        Some(r) => r,
        None => resp.flat,
    };

    let active = match &rec.status {
        Some(Flex::Str(s)) => {
            let u = s.trim().to_uppercase();
            u.ends_with("ACTIVE") && !u.contains("INACTIVE")
        }
        _ => false,
    };
    if !active {
        return Err(ContractError::DidNotActive {});
    }

    let kyc: u64 = match &rec.kyc_level {
        Some(Flex::Num(n)) => *n,
        Some(Flex::Str(s)) => s.trim().parse::<u64>().unwrap_or(0),
        None => 0,
    };
    if kyc < 1 {
        return Err(ContractError::KycTooLow {});
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
