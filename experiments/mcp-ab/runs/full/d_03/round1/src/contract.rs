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

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

/// Lenient view of the DID query response (JSON form).
#[derive(Deserialize, Default)]
struct DidDoc {
    #[serde(default)]
    status: Option<serde_json_compat::StatusValue>,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<serde_json_compat::LevelValue>,
}

#[derive(Deserialize)]
struct DidResponse {
    #[serde(default, alias = "didDocument", alias = "did_document", alias = "document")]
    did: Option<DidDoc>,
    #[serde(default)]
    status: Option<serde_json_compat::StatusValue>,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<serde_json_compat::LevelValue>,
}

mod serde_json_compat {
    use serde::Deserialize;

    #[derive(Deserialize)]
    #[serde(untagged)]
    pub enum StatusValue {
        Text(String),
        Num(u64),
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    pub enum LevelValue {
        Num(u64),
        Text(String),
    }

    impl StatusValue {
        pub fn is_active(&self) -> bool {
            match self {
                StatusValue::Text(s) => {
                    let s = s.trim();
                    s.eq_ignore_ascii_case("ACTIVE") || s.eq_ignore_ascii_case("DID_STATUS_ACTIVE")
                }
                StatusValue::Num(_) => false,
            }
        }
    }

    impl LevelValue {
        pub fn as_u64(&self) -> Option<u64> {
            match self {
                LevelValue::Num(n) => Some(*n),
                LevelValue::Text(s) => s.trim().parse::<u64>().ok(),
            }
        }
    }
}

/// Protobuf encoding of a request with a single string field number 1.
fn encode_request(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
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
    Binary::from(out)
}

/// Fail-closed check: any query or parse problem is an error, never approval.
fn assert_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let raw = deps
        .querier
        .query::<Binary>(&request)
        .map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let parsed: DidResponse =
        from_slice(raw.as_slice()).map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let (status, level) = match parsed.did {
        Some(doc) => (doc.status.or(parsed.status), doc.kyc_level.or(parsed.kyc_level)),
        None => (parsed.status, parsed.kyc_level),
    };

    match status {
        Some(s) if s.is_active() => {}
        _ => return Err(ContractError::DidNotActive {}),
    }

    let level = level
        .and_then(|l| l.as_u64())
        .ok_or(ContractError::KycTooLow { level: 0 })?;
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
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

    assert_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address, config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {});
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
