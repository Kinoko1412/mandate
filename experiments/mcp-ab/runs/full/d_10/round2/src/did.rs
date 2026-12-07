use cosmwasm_std::{to_binary, Binary, ContractResult, Deps, QueryRequest, SystemResult};

use crate::error::ContractError;

pub const DID_PATH: &str = "/metaearth.did.Query/Did";
pub const MIN_KYC_LEVEL: u64 = 1;
/// Enum value of ACTIVE in the ME DID status field (assumed: 1).
pub const STATUS_ACTIVE: u64 = 1;

#[derive(Debug, PartialEq, Eq)]
pub struct DidInfo {
    pub address: String,
    pub status: u64,
    pub kyc_level: u64,
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    loop {
        let byte = *buf.get(*pos)?;
        *pos += 1;
        if shift >= 64 {
            return None;
        }
        result |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
}

/// Encode a request with a single string field 1 (address).
pub fn encode_request(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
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

/// Walk a protobuf message and call `f(field, wire_type, varint_value, bytes)`.
fn walk<F: FnMut(u64, u8, u64, &[u8])>(buf: &[u8], mut f: F) -> Option<()> {
    let mut pos = 0usize;
    while pos < buf.len() {
        let tag = read_varint(buf, &mut pos)?;
        let field = tag >> 3;
        let wt = (tag & 7) as u8;
        match wt {
            0 => {
                let v = read_varint(buf, &mut pos)?;
                f(field, wt, v, &[]);
            }
            2 => {
                let len = read_varint(buf, &mut pos)? as usize;
                let end = pos.checked_add(len)?;
                let slice = buf.get(pos..end)?;
                pos = end;
                f(field, wt, 0, slice);
            }
            1 => {
                pos = pos.checked_add(8)?;
                if pos > buf.len() {
                    return None;
                }
            }
            5 => {
                pos = pos.checked_add(4)?;
                if pos > buf.len() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(())
}

/// Response layout assumed: QueryDidResponse { Did did = 1 };
/// Did { string address = 1; varint status = 2; varint kyc_level = 3 }.
/// Parsing fails closed: anything unexpected yields None.
pub fn parse_response(data: &[u8]) -> Option<DidInfo> {
    let mut inner: Option<Vec<u8>> = None;
    walk(data, |field, wt, _v, bytes| {
        if field == 1 && wt == 2 {
            inner = Some(bytes.to_vec());
        }
    })?;
    let inner = inner?;
    let mut address: Option<String> = None;
    let mut status: Option<u64> = None;
    let mut kyc: u64 = 0;
    walk(&inner, |field, wt, v, b| {
        if wt == 2 && field == 1 {
            address = String::from_utf8(b.to_vec()).ok();
        } else if wt == 0 && field == 2 {
            status = Some(v);
        } else if wt == 0 && field == 3 {
            kyc = v;
        }
    })?;
    Some(DidInfo {
        address: address?,
        status: status?,
        kyc_level: kyc,
    })
}

/// Query the DID record for `address`. Errors if the returned record does
/// not belong to exactly the queried address.
pub fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_PATH.to_string(),
        data: Binary::from(encode_request(address)),
    };
    let raw = to_binary(&request)?;
    let info = match deps.querier.raw_query(raw.as_slice()) {
        SystemResult::Err(e) => {
            return Err(ContractError::DidQueryFailed {
                reason: e.to_string(),
            })
        }
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed { reason: e })
        }
        SystemResult::Ok(ContractResult::Ok(bin)) => parse_response(bin.as_slice())
            .ok_or_else(|| ContractError::DidQueryFailed {
                reason: "could not decode DID response".to_string(),
            })?,
    };
    if info.address != address {
        return Err(ContractError::DidQueryFailed {
            reason: "DID record address does not match queried address".to_string(),
        });
    }
    Ok(info)
}

pub fn ensure_eligible(deps: Deps, address: &str) -> Result<(), ContractError> {
    let info = query_did(deps, address)?;
    if info.address != address {
        return Err(ContractError::PayeeNotEligible {
            reason: "DID record belongs to a different address".to_string(),
        });
    }
    if info.status != STATUS_ACTIVE {
        return Err(ContractError::PayeeNotEligible {
            reason: "ME ID is not ACTIVE".to_string(),
        });
    }
    if info.kyc_level < MIN_KYC_LEVEL {
        return Err(ContractError::PayeeNotEligible {
            reason: "KYC level below 1".to_string(),
        });
    }
    Ok(())
}
