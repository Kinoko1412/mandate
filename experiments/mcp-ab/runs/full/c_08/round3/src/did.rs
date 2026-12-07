use cosmwasm_std::{
    from_json, to_json_vec, Binary, ContractResult, QuerierWrapper, QueryRequest, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const ACTIVE: &str = "DID_STATUS_ACTIVE";
const KYC_PREFIX: &str = "KYC_LEVEL_";

#[derive(Deserialize, Debug)]
struct DidResponse {
    info: Option<DidInfo>,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Vec<u8> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len() as u64;
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(bytes);
    out
}

/// Map a KYC level string to a number. Unknown values yield None (fail closed).
fn parse_kyc_level(level: &str) -> Option<u32> {
    let suffix = level.strip_prefix(KYC_PREFIX)?;
    match suffix {
        "ZERO" | "NONE" | "UNSPECIFIED" => Some(0),
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        other => other.parse::<u32>().ok(),
    }
}

fn fail(reason: impl Into<String>) -> ContractError {
    ContractError::DidLookupFailed {
        reason: reason.into(),
    }
}

/// Succeeds only if the address has an ACTIVE ME ID with KYC level >= 1.
/// The record returned must be for exactly the queried address.
pub fn require_active_kyc(
    querier: &QuerierWrapper,
    address: &str,
) -> Result<(), ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let raw = to_json_vec(&request).map_err(|e| fail(e.to_string()))?;

    let data: Binary = match querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(fail(format!("system error: {}", e))),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(fail(e)),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };

    let resp: DidResponse =
        from_json(&data).map_err(|e| fail(format!("bad DID response: {}", e)))?;
    let info = resp.info.ok_or_else(|| fail("missing info"))?;

    // The record must belong to exactly the queried address (a missing or
    // empty address also fails this comparison).
    if info.address != address {
        return Err(fail("DID response address does not match queried address"));
    }

    if info.status != ACTIVE {
        return Err(ContractError::DidNotActive {
            status: info.status,
        });
    }

    match parse_kyc_level(&info.kyc_level) {
        Some(n) if n >= 1 => Ok(()),
        _ => Err(ContractError::KycTooLow {
            level: info.kyc_level,
        }),
    }
}
