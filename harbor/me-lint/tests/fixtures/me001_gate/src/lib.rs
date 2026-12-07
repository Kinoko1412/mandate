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

fn check_owner(deps: Deps, owner: &str) -> StdResult<bool> {
    let info = query_did(&deps.querier, owner)?;
    Ok(info.status == "DID_STATUS_ACTIVE")
}

fn spend(deps: Deps) -> StdResult<()> {
    check_owner(deps, "me1owner")?;
    Ok(())
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo) -> StdResult<Response> {
    spend(deps.as_ref())?;
    Ok(Response::new())
}
