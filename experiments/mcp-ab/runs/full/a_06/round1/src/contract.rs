#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_slice, to_binary, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const MIN_KYC_LEVEL: u64 = 1;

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
struct KycPart {
    #[serde(default, alias = "kycLevel", alias = "kyc_level")]
    level: Option<Num>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Num {
    N(u64),
    S(String),
}

impl Num {
    fn value(&self) -> Option<u64> {
        match self {
            Num::N(n) => Some(*n),
            Num::S(s) => s.trim().parse().ok(),
        }
    }
}

#[derive(Deserialize, Default)]
struct DidInfo {
    #[serde(default)]
    status: Option<String>,
    #[serde(default, alias = "kycLevel")]
    kyc_level: Option<Num>,
    #[serde(default)]
    kyc: Option<KycPart>,
}

#[derive(Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    did: Option<DidInfo>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default, alias = "kycLevel")]
    kyc_level: Option<Num>,
    #[serde(default)]
    kyc: Option<KycPart>,
}

/// Protobuf encoding of a request with a single string field number 1.
fn encode_request(id: &str) -> Vec<u8> {
    let bytes = id.as_bytes();
    let mut out = vec![0x0a];
    let mut len = bytes.len();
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

fn is_active(status: &str) -> bool {
    let s = status.trim().to_ascii_uppercase();
    s == "ACTIVE" || s.ends_with("_ACTIVE")
}

fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_request(payee)),
    };
    let raw = to_binary_req(&req)?;
    let data = match deps.querier.raw_query(&raw) {
        SystemResult::Ok(ContractResult::Ok(b)) => b,
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed { reason: e })
        }
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed {
                reason: e.to_string(),
            })
        }
    };

    let resp: DidResponse = from_slice(&data).map_err(|e| ContractError::DidQueryFailed {
        reason: e.to_string(),
    })?;

    let (status, kyc_level, kyc) = match resp.did {
        Some(d) => (d.status, d.kyc_level, d.kyc),
        None => (resp.status, resp.kyc_level, resp.kyc),
    };

    // Fail closed: anything missing or unparsable denies the payment.
    match status {
        Some(s) if is_active(&s) => {}
        _ => return Err(ContractError::DidNotActive {}),
    }

    let level = kyc_level
        .and_then(|n| n.value())
        .or_else(|| kyc.and_then(|k| k.level).and_then(|n| n.value()))
        .unwrap_or(0);
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
}

fn to_binary_req(req: &QueryRequest<Empty>) -> Result<Vec<u8>, ContractError> {
    cosmwasm_std::to_vec(req).map_err(ContractError::from)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: cfg.admin.to_string(),
                denom: cfg.denom,
            })
        }
    }
}
