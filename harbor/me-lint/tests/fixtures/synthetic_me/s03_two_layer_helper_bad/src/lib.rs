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

fn fetch_owner_did(deps: Deps, owner: &str) -> StdResult<DidInfo> {
    raw_query(&deps.querier, owner)
}

fn authorize(deps: Deps, owner: &str) -> StdResult<()> {
    let did = fetch_owner_did(deps, owner)?;
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(())
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, owner: String) -> StdResult<Response> {
    authorize(deps.as_ref(), &owner)?;
    Ok(Response::new())
}
