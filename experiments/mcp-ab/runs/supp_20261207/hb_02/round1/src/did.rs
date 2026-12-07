use cosmwasm_std::{
    from_json, to_json_vec, Binary, ContractResult, Deps, Empty, QueryRequest, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;

/// gRPC method for the ME DID query.
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct DidResponse {
    pub info: DidInfo,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct DidInfo {
    #[serde(default)]
    pub status: String,
    #[serde(rename = "kycLevel", default)]
    pub kyc_level: String,
}

/// Protobuf-encode `QueryDid { string address = 1; }`.
/// Tag = (field 1 << 3) | wire type 2 = 0x0a, followed by a varint length and the bytes.
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a);
    let mut len = address.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
    buf.extend_from_slice(address.as_bytes());
    buf
}

/// Query `/metaearth.did.Query/Did` through the chain's gRPC query router.
#[allow(deprecated)]
pub fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(address)),
    };
    let bytes = to_json_vec(&request)?;

    let response = match deps.querier.raw_query(&bytes) {
        // The system could not process the query at all.
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        // The chain's handler returned an error, e.g. "DID not found".
        SystemResult::Ok(ContractResult::Err(e)) => return Err(ContractError::DidNotFound(e)),
        SystemResult::Ok(ContractResult::Ok(bin)) => bin,
    };

    let parsed: DidResponse = from_json(response.as_slice())?;
    Ok(parsed.info)
}

/// KYC level as a rank. Unknown or unspecified values count as 0 (not verified).
pub fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Eligible only if the ME ID is ACTIVE and KYC level >= 1.
pub fn is_eligible(info: &DidInfo) -> bool {
    info.status == "DID_STATUS_ACTIVE" && kyc_rank(&info.kyc_level) >= 1
}
