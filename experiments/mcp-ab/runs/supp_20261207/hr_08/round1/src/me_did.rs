#![allow(deprecated)]
use cosmwasm_std::{from_json, to_json_vec, ContractResult, Deps, Empty, QueryRequest, SystemResult};
use serde::Deserialize;

use crate::error::ContractError;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Deserialize)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    address: String,
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: Option<String>,
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
pub fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = vec![0x0a];
    let mut len = address.len();
    loop {
        let mut byte = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if len == 0 {
            break;
        }
    }
    buf.extend_from_slice(address.as_bytes());
    buf
}

/// Maps "KYC_LEVEL_ONE" -> 1, "KYC_LEVEL_TWO" -> 2, ...; missing/unknown -> 0.
fn kyc_level_number(level: Option<&str>) -> u32 {
    match level.and_then(|s| s.strip_prefix("KYC_LEVEL_")) {
        Some("ONE") => 1,
        Some("TWO") => 2,
        Some("THREE") => 3,
        Some("FOUR") => 4,
        Some("FIVE") => 5,
        _ => 0,
    }
}

fn lookup_err(address: &str, reason: String) -> ContractError {
    ContractError::DidLookupFailed {
        address: address.to_string(),
        reason,
    }
}

/// Returns Ok only if the payee's ME ID is ACTIVE with KYC level >= 1.
pub fn verify_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee).into(),
    };
    let raw = to_json_vec(&request)?;

    let bytes = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(lookup_err(payee, format!("system error: {e}"))),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(lookup_err(payee, e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidQueryResponse = from_json(&bytes)
        .map_err(|e| lookup_err(payee, format!("bad response: {e}")))?;
    let info = resp.info;

    if info.address != payee {
        return Err(ContractError::DidAddressMismatch {
            payee: payee.to_string(),
            returned: info.address,
        });
    }
    if info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive {
            address: payee.to_string(),
            status: info.status,
        });
    }
    let level = kyc_level_number(info.kyc_level.as_deref());
    if level < 1 {
        return Err(ContractError::KycTooLow {
            address: payee.to_string(),
            level,
        });
    }
    Ok(())
}
