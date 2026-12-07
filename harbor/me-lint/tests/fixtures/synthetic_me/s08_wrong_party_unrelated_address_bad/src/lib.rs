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

#[entry_point]
pub fn execute(deps: DepsMut, env: Env, _info: MessageInfo, owner: String) -> StdResult<Response> {
    let did = raw_query(&deps.querier, &owner)?;
    // wrong party: an unrelated `.address` comparison (the contract's own address), not the DID record
    if env.contract.address.as_str() == "me1selfselfselfselfselfselfselfselfselfself" {
        return Err(StdError::generic_err("self"));
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
