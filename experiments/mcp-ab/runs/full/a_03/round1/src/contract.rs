#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest, Response,
    StdResult,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

/// Value that may arrive as a string or a number.
#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
enum Flex {
    Num(u64),
    Text(String),
}

#[derive(Deserialize, Debug, Default)]
struct DidDoc {
    #[serde(default)]
    status: Option<Flex>,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<Flex>,
}

#[derive(Deserialize, Debug, Default)]
struct DidResponse {
    #[serde(default)]
    did: Option<DidDoc>,
    #[serde(default)]
    status: Option<Flex>,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<Flex>,
}

/// Protobuf encoding of a request with field 1 (string) = id.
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

fn is_active(status: &Option<Flex>) -> bool {
    match status {
        Some(Flex::Text(s)) => {
            let u = s.trim().to_uppercase();
            u == "ACTIVE" || u == "DID_STATUS_ACTIVE" || u == "STATUS_ACTIVE"
        }
        _ => false,
    }
}

fn kyc_value(k: &Option<Flex>) -> u64 {
    match k {
        Some(Flex::Num(n)) => *n,
        Some(Flex::Text(s)) => s.trim().parse::<u64>().unwrap_or(0),
        None => 0,
    }
}

fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let resp: DidResponse = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;

    let (status, kyc) = match resp.did {
        Some(d) => (d.status.or(resp.status), d.kyc_level.or(resp.kyc_level)),
        None => (resp.status, resp.kyc_level),
    };
    if !is_active(&status) {
        return Err(ContractError::DidNotActive {});
    }
    if kyc_value(&kyc) < 1 {
        return Err(ContractError::KycTooLow {});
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
        ExecuteMsg::Release { payee, amount } => {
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
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let cfg = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: cfg.admin,
                denom: cfg.denom,
            })
        }
    }
}
