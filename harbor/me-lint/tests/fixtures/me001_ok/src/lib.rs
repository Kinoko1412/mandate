use cosmwasm_std::{Binary, Deps, QuerierWrapper, QueryRequest, StdError, StdResult};
use serde::Deserialize;

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
pub struct DidInfo {
    pub address: String,
    pub status: String,
}

/// Wrapper that verifies the record belongs to the queried address.
pub fn query_did_checked(q: &QuerierWrapper, address: &str) -> StdResult<DidInfo> {
    let req: QueryRequest = QueryRequest::Stargate { path: DID_QUERY_PATH.to_string(), data: Binary::from(address.as_bytes()) };
    let info: DidInfo = q.query(&req)?;
    if info.address != address {
        return Err(StdError::generic_err("DID record address mismatch"));
    }
    Ok(info)
}

pub fn check_owner(deps: Deps, owner: &str) -> StdResult<bool> {
    let info = query_did_checked(&deps.querier, owner)?;
    Ok(info.status == "DID_STATUS_ACTIVE")
}
