use std::collections::BTreeMap;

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

/// Loosely typed JSON tree so the response shape can be searched for
/// `status` and `kyc_level` wherever they are nested.
#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum Node {
    Null(()),
    Bool(bool),
    Uint(u64),
    Int(i64),
    Str(String),
    Arr(Vec<Node>),
    Obj(BTreeMap<String, Node>),
}

fn norm(k: &str) -> String {
    k.chars()
        .filter(|c| *c != '_' && *c != '-')
        .collect::<String>()
        .to_lowercase()
}

fn find<'a>(node: &'a Node, keys: &[&str]) -> Option<&'a Node> {
    match node {
        Node::Obj(m) => {
            for (k, v) in m {
                if keys.contains(&norm(k).as_str()) {
                    return Some(v);
                }
            }
            for v in m.values() {
                if let Some(r) = find(v, keys) {
                    return Some(r);
                }
            }
            None
        }
        Node::Arr(a) => a.iter().find_map(|v| find(v, keys)),
        _ => None,
    }
}

fn is_active(n: &Node) -> bool {
    match n {
        Node::Str(s) => {
            let u = s.trim().to_uppercase();
            u == "ACTIVE" || u.ends_with("_ACTIVE")
        }
        _ => false,
    }
}

fn kyc_value(n: &Node) -> Option<u64> {
    match n {
        Node::Uint(u) => Some(*u),
        Node::Int(i) if *i >= 0 => Some(*i as u64),
        Node::Str(s) => s.trim().parse::<u64>().ok(),
        Node::Obj(_) => find(n, &["level", "kyclevel"]).and_then(kyc_value),
        _ => None,
    }
}

fn did_request(id: &str) -> Binary {
    // protobuf: field 1 (string) = id
    let bytes = id.as_bytes();
    let mut out = vec![0x0a];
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
    Binary::from(out)
}

fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: did_request(payee),
    };
    let tree: Node = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::DidQueryFailed {
            reason: e.to_string(),
        })?;

    let status = find(&tree, &["status"]).ok_or(ContractError::MissingField {
        field: "status".to_string(),
    })?;
    if !is_active(status) {
        return Err(ContractError::DidNotActive {});
    }
    let kyc = find(&tree, &["kyclevel", "kyc"])
        .and_then(kyc_value)
        .ok_or(ContractError::MissingField {
            field: "kyc_level".to_string(),
        })?;
    if kyc < 1 {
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
                .add_attribute("amount", amount.to_string()))
        }
    }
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
