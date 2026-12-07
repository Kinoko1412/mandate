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

pub struct Party {
    pub address: String,
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, from: Party, to: Party) -> StdResult<Response> {
    let did = raw_query(&deps.querier, &from.address)?;
    // compares two message fields with each other, never the DID record
    if from.address == to.address {
        return Err(StdError::generic_err("same party"));
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
