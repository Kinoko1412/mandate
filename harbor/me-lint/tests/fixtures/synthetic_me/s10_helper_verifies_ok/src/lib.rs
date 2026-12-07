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

fn query_did_checked(q: &QuerierWrapper, address: &str) -> StdResult<DidInfo> {
    let did = raw_query(q, address)?;
    if did.address != address {
        return Err(StdError::generic_err("DID address mismatch"));
    }
    Ok(did)
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, owner: String) -> StdResult<Response> {
    let did = query_did_checked(&deps.querier, &owner)?;
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
