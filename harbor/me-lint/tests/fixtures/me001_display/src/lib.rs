use cosmwasm_std::{Binary, Deps, DepsMut, Env, MessageInfo, QuerierWrapper, QueryRequest, Response, StdResult};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct DidInfo {
    pub address: String,
    pub status: String,
}

pub fn query_did(q: &QuerierWrapper, address: &str) -> StdResult<DidInfo> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.did.Query/Did".to_string(), data: Binary::from(address.as_bytes()) };
    q.query(&req)
}

#[entry_point]
pub fn query(deps: Deps, _env: Env) -> StdResult<String> {
    let info = query_did(&deps.querier, "me1owner")?;
    Ok(info.status)
}

#[entry_point]
pub fn execute(_deps: DepsMut, _env: Env, _info: MessageInfo) -> StdResult<Response> {
    Ok(Response::new())
}
