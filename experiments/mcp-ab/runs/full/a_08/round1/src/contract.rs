#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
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

    check_me_id(deps.as_ref(), payee_addr.as_str())?;

    let bal = deps
        .querier
        .query_balance(env.contract.address.to_string(), cfg.denom.clone())?;
    if bal.amount < amount {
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

// ---- ME DID query -------------------------------------------------------

/// Tolerant view of the DID response. Fails closed if anything is missing.
#[derive(Deserialize, Debug, Default)]
struct DidResponse {
    #[serde(default)]
    did: Option<DidDoc>,
}

#[derive(Deserialize, Debug, Default)]
struct DidDoc {
    #[serde(default)]
    status: Option<StatusVal>,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<NumVal>,
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum StatusVal {
    Text(String),
    Num(u64),
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum NumVal {
    Num(u64),
    Text(String),
}

/// Protobuf request: field 1 (string) = identifier (payee address).
fn encode_request(id: &str) -> Binary {
    let mut out = vec![0x0a];
    let mut len = id.len();
    loop {
        let b = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
    out.extend_from_slice(id.as_bytes());
    Binary::from(out)
}

fn check_me_id(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let raw = deps
        .querier
        .query::<Binary>(&req)
        .map_err(|e| ContractError::NotEligible {
            reason: format!("DID query failed: {}", e),
        });
    // Stargate responses are returned raw; query::<Binary> would try to JSON-parse,
    // so use the raw path below instead.
    drop(raw);

    let bytes = raw_stargate(deps, &req)?;
    let parsed: DidResponse =
        cosmwasm_std::from_json(&bytes).map_err(|_| ContractError::NotEligible {
            reason: "unreadable DID response".to_string(),
        })?;
    let doc = parsed.did.ok_or_else(|| ContractError::NotEligible {
        reason: "no ME ID found".to_string(),
    })?;

    let active = match doc.status {
        Some(StatusVal::Text(s)) => {
            let s = s.to_uppercase();
            s == "ACTIVE" || s == "DID_STATUS_ACTIVE"
        }
        _ => false,
    };
    if !active {
        return Err(ContractError::NotEligible {
            reason: "ME ID is not ACTIVE".to_string(),
        });
    }

    let kyc = match doc.kyc_level {
        Some(NumVal::Num(n)) => n,
        Some(NumVal::Text(t)) => t.trim().parse::<u64>().unwrap_or(0),
        None => 0,
    };
    if kyc < MIN_KYC_LEVEL {
        return Err(ContractError::NotEligible {
            reason: "KYC level below 1".to_string(),
        });
    }
    Ok(())
}

fn raw_stargate(
    deps: Deps,
    req: &QueryRequest<cosmwasm_std::Empty>,
) -> Result<Vec<u8>, ContractError> {
    use cosmwasm_std::{ContractResult, SystemResult};
    let raw = cosmwasm_std::to_json_vec(req)?;
    match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => Err(ContractError::NotEligible {
            reason: format!("DID query failed: {}", e),
        }),
        SystemResult::Ok(ContractResult::Err(e)) => Err(ContractError::NotEligible {
            reason: format!("DID query failed: {}", e),
        }),
        SystemResult::Ok(ContractResult::Ok(b)) => Ok(b.to_vec()),
    }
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
