use cosmwasm_std::{Binary, Deps, QueryRequest};

use crate::error::ContractError;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const REQUIRED_KYC: u64 = 1;
/// Enum value of ACTIVE in the DID status field (assumed: 1).
pub const STATUS_ACTIVE: u64 = 1;

// Assumed protobuf layout (adjust if the chain's .proto differs):
//   QueryDidRequest  { string address = 1; }
//   QueryDidResponse { Did did = 1; }
//   Did { string address = 2; ... enum status = 4; uint32 kyc_level = 5; }
const RESP_DID_FIELD: u64 = 1;
const DID_ADDRESS_FIELD: u64 = 2;
const DID_STATUS_FIELD: u64 = 4;
const DID_KYC_FIELD: u64 = 5;

pub struct DidInfo {
    pub address: String,
    pub status: u64,
    pub kyc_level: u64,
}

fn put_varint(buf: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        buf.push((v as u8) | 0x80);
        v >>= 7;
    }
    buf.push(v as u8);
}

fn encode_request(address: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(address.len() + 4);
    out.push(0x0a); // field 1, length-delimited
    put_varint(&mut out, address.len() as u64);
    out.extend_from_slice(address.as_bytes());
    out
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift = 0u32;
    loop {
        let b = *data.get(*pos)?;
        *pos += 1;
        if shift >= 64 {
            return None;
        }
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
}

/// Iterate over fields; calls f(field_no, varint_value, bytes_value).
fn walk(data: &[u8], mut f: impl FnMut(u64, Option<u64>, Option<&[u8]>)) -> Option<()> {
    let mut pos = 0usize;
    while pos < data.len() {
        let tag = read_varint(data, &mut pos)?;
        let field = tag >> 3;
        match tag & 7 {
            0 => {
                let v = read_varint(data, &mut pos)?;
                f(field, Some(v), None);
            }
            1 => {
                pos = pos.checked_add(8)?;
                if pos > data.len() {
                    return None;
                }
            }
            2 => {
                let len = read_varint(data, &mut pos)? as usize;
                let end = pos.checked_add(len)?;
                let slice = data.get(pos..end)?;
                f(field, None, Some(slice));
                pos = end;
            }
            5 => {
                pos = pos.checked_add(4)?;
                if pos > data.len() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(())
}

pub fn parse_response(data: &[u8]) -> Result<DidInfo, ContractError> {
    let bad = || ContractError::DidQueryFailed("malformed protobuf".to_string());
    let mut did_bytes: Option<Vec<u8>> = None;
    walk(data, |field, _, bytes| {
        if field == RESP_DID_FIELD {
            if let Some(b) = bytes {
                did_bytes = Some(b.to_vec());
            }
        }
    })
    .ok_or_else(bad)?;
    let did_bytes = did_bytes
        .ok_or_else(|| ContractError::DidQueryFailed("no DID in response".to_string()))?;

    let mut address: Option<String> = None;
    let mut status: Option<u64> = None;
    let mut kyc: u64 = 0; // proto3 default when omitted
    walk(&did_bytes, |field, v, bytes| {
        if let Some(v) = v {
            if field == DID_STATUS_FIELD {
                status = Some(v);
            } else if field == DID_KYC_FIELD {
                kyc = v;
            }
        } else if let Some(b) = bytes {
            if field == DID_ADDRESS_FIELD {
                address = String::from_utf8(b.to_vec()).ok();
            }
        }
    })
    .ok_or_else(bad)?;

    let address = address
        .ok_or_else(|| ContractError::DidQueryFailed("no address in DID record".to_string()))?;

    // proto3 omits zero-valued fields, so a missing status means 0 (not ACTIVE).
    Ok(DidInfo {
        address,
        status: status.unwrap_or(0),
        kyc_level: kyc,
    })
}

/// Queries the DID record and verifies it belongs to the queried address.
pub fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_request(address)),
    };
    let res: Binary = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let info = parse_response(res.as_slice())?;
    if info.address != address {
        return Err(ContractError::DidAddressMismatch {
            got: info.address,
            queried: address.to_string(),
        });
    }
    Ok(info)
}

/// Fails closed: any query/parse error, address mismatch, non-ACTIVE status or low KYC is an error.
pub fn require_eligible(deps: Deps, address: &str) -> Result<(), ContractError> {
    let info = query_did(deps, address)?;
    if info.address != address {
        return Err(ContractError::DidAddressMismatch {
            got: info.address,
            queried: address.to_string(),
        });
    }
    if info.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {});
    }
    if info.kyc_level < REQUIRED_KYC {
        return Err(ContractError::KycTooLow {
            got: info.kyc_level,
            required: REQUIRED_KYC,
        });
    }
    Ok(())
}
