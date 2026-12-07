use cosmwasm_std::{
    from_json, to_json_vec, Binary, ContractResult, Deps, Empty, QueryRequest, SystemResult,
};
use serde::Deserialize;

use crate::error::ContractError;

/// Full gRPC method name of the ME DID query.
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const ACTIVE_STATUS: &str = "DID_STATUS_ACTIVE";

#[derive(Deserialize)]
struct DidEnvelope {
    info: Option<DidInfo>,
}

#[derive(Deserialize)]
pub struct DidInfo {
    #[serde(default)]
    pub status: String,
    #[serde(default, rename = "kycLevel")]
    pub kyc_level: String,
}

/// Protobuf encoding of `QueryDid { string address = 1; }`.
fn encode_query_did(address: &str) -> Binary {
    let mut buf = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    let mut len = address.len() as u64;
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
    Binary::from(buf)
}

/// Maps a KYC level string to a rank. Unknown values rank 0 (fail closed).
fn kyc_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

#[allow(deprecated)]
pub fn query_did(deps: Deps, address: &str) -> Result<DidInfo, ContractError> {
    let request = QueryRequest::<Empty>::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(address),
    };
    let bytes = match deps.querier.raw_query(&to_json_vec(&request)?) {
        SystemResult::Err(e) => return Err(ContractError::DidQueryFailed(e.to_string())),
        SystemResult::Ok(ContractResult::Err(e)) => {
            return Err(ContractError::DidQueryFailed(e))
        }
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let envelope: DidEnvelope = from_json(&bytes)?;
    envelope.info.ok_or(ContractError::DidNotFound)
}

/// Fails unless the payee's ME ID is ACTIVE with KYC level >= 1.
pub fn ensure_payee_verified(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let did = query_did(deps, payee)?;
    if did.status != ACTIVE_STATUS {
        return Err(ContractError::DidNotActive(did.status));
    }
    if kyc_rank(&did.kyc_level) < 1 {
        return Err(ContractError::KycTooLow(did.kyc_level));
    }
    Ok(())
}
