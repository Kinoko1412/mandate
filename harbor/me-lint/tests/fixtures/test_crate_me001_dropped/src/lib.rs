use cosmwasm_std::{Binary, Deps, QuerierWrapper, QueryRequest, StdResult};

pub struct DidInfo {
    pub address: String,
    pub status: String,
}

fn raw(q: &QuerierWrapper, a: &str) -> StdResult<DidInfo> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.did.Query/Did".to_string(), data: Binary::from(a.as_bytes()) };
    q.query(&req)
}

pub fn helper(deps: Deps, owner: &str) -> StdResult<bool> {
    let did = raw(&deps.querier, owner)?;
    Ok(did.status == "DID_STATUS_ACTIVE")
}
