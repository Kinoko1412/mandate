#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest, Response,
    StdResult, Uint128,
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

    // Fail closed: any query/parse problem is an error and no funds move.
    let (active, kyc) = query_did(deps.as_ref(), payee_addr.as_str())?;
    if !active {
        return Err(ContractError::DidNotActive {});
    }
    if kyc < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow(kyc));
    }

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

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// ME DID Stargate query
// ---------------------------------------------------------------------------

/// Returns (is_active, kyc_level).
fn query_did(deps: Deps, id: &str) -> Result<(bool, u64), ContractError> {
    // Protobuf request: message { string id = 1; }
    let mut data = Vec::new();
    data.push(0x0a);
    write_varint(&mut data, id.len() as u64);
    data.extend_from_slice(id.as_bytes());

    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(data),
    };
    let raw = cosmwasm_std::to_vec(&req)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let res = match deps.querier.raw_query(&raw) {
        cosmwasm_std::SystemResult::Ok(cosmwasm_std::ContractResult::Ok(b)) => b,
        cosmwasm_std::SystemResult::Ok(cosmwasm_std::ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed(e))
        }
        cosmwasm_std::SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed(e.to_string()))
        }
    };

    parse_did_response(res.as_slice()).ok_or(ContractError::DidParseFailed {})
}

#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
enum Flex {
    N(u64),
    S(String),
}

#[derive(Deserialize, Default, Debug)]
struct DidJson {
    status: Option<Flex>,
    #[serde(alias = "kycLevel", alias = "kyc")]
    kyc_level: Option<Flex>,
    did: Option<Box<DidJson>>,
    #[serde(alias = "didDocument", alias = "did_document")]
    did_document: Option<Box<DidJson>>,
}

fn flex_u64(f: &Flex) -> Option<u64> {
    match f {
        Flex::N(n) => Some(*n),
        Flex::S(s) => s
            .trim()
            .parse::<u64>()
            .ok()
            .or_else(|| s.rsplit(|c| c == '_' || c == '-').next()?.parse().ok()),
    }
}

fn status_active(f: &Flex) -> bool {
    match f {
        Flex::N(n) => *n == 1,
        Flex::S(s) => {
            let u = s.trim().to_ascii_uppercase();
            u == "1" || (u.ends_with("ACTIVE") && !u.ends_with("INACTIVE") && !u.contains("NOT_"))
        }
    }
}

fn parse_did_response(bytes: &[u8]) -> Option<(bool, u64)> {
    // JSON form (used by some gateways / mocks).
    if let Ok(mut j) = cosmwasm_std::from_slice::<DidJson>(bytes) {
        loop {
            if let (Some(s), Some(k)) = (&j.status, &j.kyc_level) {
                return Some((status_active(s), flex_u64(k)?));
            }
            if let Some(inner) = j.did.take().or_else(|| j.did_document.take()) {
                j = *inner;
            } else {
                return None;
            }
        }
    }
    // Protobuf form. Assumed layout (unverified against chain proto):
    // QueryDidResponse { Did did = 1; }  Did { ... status = 3 (varint), kyc_level = 4 (varint) }
    parse_pb_did(bytes, 0)
}

enum PbVal<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

fn parse_pb(mut b: &[u8]) -> Option<Vec<(u64, PbVal<'_>)>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let (key, n) = read_varint(b)?;
        b = &b[n..];
        let field = key >> 3;
        match key & 7 {
            0 => {
                let (v, n) = read_varint(b)?;
                b = &b[n..];
                out.push((field, PbVal::Varint(v)));
            }
            1 => {
                b = b.get(8..)?;
            }
            2 => {
                let (len, n) = read_varint(b)?;
                b = &b[n..];
                let len = len as usize;
                out.push((field, PbVal::Bytes(b.get(..len)?)));
                b = &b[len..];
            }
            5 => {
                b = b.get(4..)?;
            }
            _ => return None,
        }
    }
    Some(out)
}

fn parse_pb_did(bytes: &[u8], depth: u8) -> Option<(bool, u64)> {
    if depth > 3 {
        return None;
    }
    let fields = parse_pb(bytes)?;
    let mut status = None;
    let mut kyc = None;
    for (f, v) in &fields {
        if let PbVal::Varint(n) = v {
            match f {
                3 => status = Some(*n),
                4 => kyc = Some(*n),
                _ => {}
            }
        }
    }
    if let (Some(s), Some(k)) = (status, kyc) {
        return Some((s == 1, k));
    }
    for (f, v) in &fields {
        if *f == 1 {
            if let PbVal::Bytes(inner) = v {
                if let Some(r) = parse_pb_did(inner, depth + 1) {
                    return Some(r);
                }
            }
        }
    }
    None
}

fn read_varint(b: &[u8]) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for (i, byte) in b.iter().enumerate().take(10) {
        v |= ((byte & 0x7f) as u64) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

fn write_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
