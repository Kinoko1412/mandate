use cosmwasm_std::{Binary, Deps, Empty, QueryRequest, StdError, StdResult};
use serde::Deserialize;

/// Full gRPC method name of the ME DID query.
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

/// The `info` object of the ME DID JSON response.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct DidInfo {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub status: String,
    #[serde(rename = "kycLevel", default)]
    pub kyc_level: String,
    #[serde(default)]
    pub sub_account: String,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct QueryDidResponse {
    pub info: DidInfo,
}

/// Protobuf-encodes `QueryDid { string address = 1; }`.
pub fn encode_query_did(address: &str) -> Binary {
    let mut buf: Vec<u8> = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    encode_varint(address.len() as u64, &mut buf);
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

fn encode_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let low = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(low);
            break;
        }
        out.push(low | 0x80);
    }
}

/// Maps the KYC enum string to a rank. Unknown or missing levels rank 0 (fail closed).
pub fn kyc_level_rank(level: &str) -> u8 {
    match level {
        "KYC_LEVEL_ONE" => 1,
        "KYC_LEVEL_TWO" => 2,
        _ => 0,
    }
}

/// Queries the ME DID module and verifies the returned record belongs to the queried address.
/// Sub-accounts are not resolved by the Did query, so a record carrying a sub_account is rejected.
#[allow(deprecated)]
pub fn query_did_info(deps: Deps, address: &str) -> StdResult<DidInfo> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(address),
    };
    let response: QueryDidResponse = deps.querier.query(&request)?;
    let info = response.info;
    if info.address != address {
        return Err(StdError::generic_err(
            "DID record address does not match queried address",
        ));
    }
    if !info.sub_account.is_empty() {
        return Err(StdError::generic_err("sub-accounts are not eligible payees"));
    }
    Ok(info)
}

/// Payee rule: DID must be ACTIVE and KYC level >= 1.
pub fn is_payee_eligible(info: &DidInfo) -> bool {
    info.status == STATUS_ACTIVE && kyc_level_rank(&info.kyc_level) >= 1
}
