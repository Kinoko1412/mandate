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
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, owner: String) -> StdResult<Response> {
    if let Ok(i) = raw_query(&deps.querier, &owner) {
        if i.address != owner {
            return Err(StdError::generic_err("DID address mismatch"));
        }
        return Ok(Response::new());
    }
    Err(StdError::generic_err("no DID"))
}
