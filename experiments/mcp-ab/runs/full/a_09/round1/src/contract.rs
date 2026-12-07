#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdError, StdResult, SystemResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

/// ME DID Stargate query path.
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
/// Minimum KYC level required.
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

    // Fails closed: any query/parse problem is an error and no funds move.
    check_payee(deps.as_ref(), payee_addr.as_str())?;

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

// ---------- ME DID check ----------

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct DidFields {
    #[serde(alias = "didStatus", alias = "did_status")]
    status: Option<Flex>,
    #[serde(alias = "kycLevel", alias = "kyc_lvl")]
    kyc_level: Option<Flex>,
    kyc: Option<KycFields>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct KycFields {
    level: Option<Flex>,
    #[serde(alias = "kycLevel")]
    kyc_level: Option<Flex>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct DidResponse {
    #[serde(flatten)]
    top: DidFields,
    did: Option<DidFields>,
    #[serde(alias = "didDocument", alias = "did_document")]
    document: Option<DidFields>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
enum Flex {
    Num(u64),
    Str(String),
}

impl Flex {
    fn as_level(&self) -> Option<u64> {
        match self {
            Flex::Num(n) => Some(*n),
            Flex::Str(s) => s.trim().parse::<u64>().ok(),
        }
    }

    fn is_active(&self) -> bool {
        match self {
            Flex::Str(s) => {
                let up = s.trim().to_ascii_uppercase();
                let stripped = up
                    .strip_prefix("DID_STATUS_")
                    .or_else(|| up.strip_prefix("STATUS_"))
                    .unwrap_or(&up);
                stripped == "ACTIVE"
            }
            // Numeric enum values are not interpreted: fail closed.
            Flex::Num(_) => false,
        }
    }
}

fn encode_request(payee: &str) -> Vec<u8> {
    // protobuf: field 1 (string) = payee
    let bytes = payee.as_bytes();
    let mut out = vec![0x0a];
    let mut len = bytes.len() as u64;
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
    out
}

fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary(encode_request(payee)),
    };
    let raw = to_json_binary(&req)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let res: Binary = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidQueryFailed(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let parsed: DidResponse = cosmwasm_std::from_json(&res)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;

    let DidResponse { top, did, document } = parsed;
    let fields = [Some(top), did, document]
        .into_iter()
        .flatten()
        .find(|f| f.status.is_some())
        .ok_or_else(|| ContractError::DidQueryFailed("missing status".to_string()))?;

    let active = fields.status.as_ref().map(|s| s.is_active()).unwrap_or(false);
    if !active {
        return Err(ContractError::DidNotActive {});
    }

    let level = fields
        .kyc_level
        .as_ref()
        .and_then(|l| l.as_level())
        .or_else(|| {
            fields.kyc.as_ref().and_then(|k| {
                k.level
                    .as_ref()
                    .or(k.kyc_level.as_ref())
                    .and_then(|l| l.as_level())
            })
        })
        .ok_or_else(|| ContractError::DidQueryFailed("missing kyc level".to_string()))?;

    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow(level));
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

#[allow(dead_code)]
fn _unused(_: StdError) {}
