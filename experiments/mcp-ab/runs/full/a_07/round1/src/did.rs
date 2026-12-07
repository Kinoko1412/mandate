//! ME DID lookup through Stargate (`/metaearth.did.Query/Did`).
//! Fails closed: anything that cannot be positively read as
//! "status ACTIVE and kyc level >= 1" is rejected.
use std::collections::BTreeMap;

use cosmwasm_std::{
    from_slice, to_vec, ContractResult, Deps, Empty, QueryRequest, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum Val {
    Null(()),
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Val>),
    Obj(BTreeMap<String, Val>),
}

/// protobuf request: message { string field 1 = address }
fn encode_request(addr: &str) -> Vec<u8> {
    let b = addr.as_bytes();
    let mut out = vec![0x0a];
    let mut n = b.len();
    loop {
        let mut byte = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(b);
    out
}

fn norm(k: &str) -> String {
    k.chars()
        .filter(|c| *c != '_' && *c != '-')
        .collect::<String>()
        .to_lowercase()
}

fn is_active(v: &Val) -> bool {
    match v {
        Val::Str(s) => {
            let u = s.trim().to_uppercase();
            u == "ACTIVE" || u == "DID_STATUS_ACTIVE" || u == "STATUS_ACTIVE"
        }
        _ => false,
    }
}

fn as_level(v: &Val) -> Option<u64> {
    match v {
        Val::Num(n) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as u64),
        Val::Str(s) => s.trim().parse::<u64>().ok(),
        Val::Obj(m) => m
            .iter()
            .find(|(k, _)| norm(k) == "level")
            .and_then(|(_, v)| as_level(v)),
        _ => None,
    }
}

/// Depth-first search; collects the first status and first kyc level found.
fn scan(v: &Val, status: &mut Option<bool>, kyc: &mut Option<u64>) {
    match v {
        Val::Obj(m) => {
            for (k, child) in m {
                let nk = norm(k);
                if nk == "status" && status.is_none() {
                    if matches!(child, Val::Str(_)) {
                        *status = Some(is_active(child));
                    }
                } else if (nk == "kyclevel" || nk == "kyc") && kyc.is_none() {
                    *kyc = as_level(child);
                }
            }
            for child in m.values() {
                if matches!(child, Val::Obj(_) | Val::Arr(_)) {
                    scan(child, status, kyc);
                }
            }
        }
        Val::Arr(a) => {
            for c in a {
                scan(c, status, kyc);
            }
        }
        _ => {}
    }
}

pub fn check_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let req: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee).into(),
    };
    let raw = to_vec(&req).map_err(|e| ContractError::DidQueryFailed {
        reason: e.to_string(),
    })?;
    let bin = match deps.querier.raw_query(&raw) {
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
    let val: Val = from_slice(bin.as_slice()).map_err(|e| ContractError::DidQueryFailed {
        reason: format!("cannot parse response: {}", e),
    })?;
    let (mut status, mut kyc) = (None, None);
    scan(&val, &mut status, &mut kyc);
    match status {
        Some(true) => {}
        _ => return Err(ContractError::DidNotActive {}),
    }
    match kyc {
        Some(l) if l >= 1 => Ok(()),
        _ => Err(ContractError::KycTooLow {}),
    }
}
