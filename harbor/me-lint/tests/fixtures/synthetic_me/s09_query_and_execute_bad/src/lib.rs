use cosmwasm_std::{entry_point, Binary, Deps, DepsMut, Env, MessageInfo, QuerierWrapper, QueryRequest, Response, StdError, StdResult};
use serde::Deserialize;

const DID: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
pub struct DidInfo {
    pub address: String,
    pub status: String,
}

fn raw_query(q: &QuerierWrapper, address: &str) -> StdResult<DidInfo> {
    let req: QueryRequest = QueryRequest::Stargate { path: DID.to_string(), data: Binary::from(address.as_bytes()) };
    q.query(&req)
}

fn owner_active(deps: Deps, owner: &str) -> StdResult<bool> {
    let did = raw_query(&deps.querier, owner)?;
    Ok(did.status == "DID_STATUS_ACTIVE")
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, owner: String) -> StdResult<Response> {
    if !owner_active(deps.as_ref(), &owner)? {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}

#[entry_point]
pub fn query(deps: Deps, _env: Env, owner: String) -> StdResult<bool> {
    owner_active(deps, &owner)
}
