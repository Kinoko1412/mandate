use cosmwasm_std::{Binary, Deps, QuerierWrapper, QueryRequest, StdResult};
use serde::Deserialize;

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
pub struct DidInfo {
    pub address: String,
    pub status: String,
}

pub fn query_did(q: &QuerierWrapper, address: &str) -> StdResult<DidInfo> {
    let req: QueryRequest = QueryRequest::Stargate { path: DID_QUERY_PATH.to_string(), data: Binary::from(address.as_bytes()) };
    q.query(&req)
}

pub fn check_owner(deps: Deps, owner: &str) -> StdResult<bool> {
    let info = query_did(&deps.querier, owner)?;
    Ok(info.status == "DID_STATUS_ACTIVE")
}
