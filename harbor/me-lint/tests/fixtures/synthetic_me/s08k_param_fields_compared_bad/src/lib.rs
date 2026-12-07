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

fn gate(deps: Deps, from: Party, to: Party) -> StdResult<bool> {
    let did = raw_query(&deps.querier, &from.address)?;
    if from.address == to.address {
        return Err(StdError::generic_err("same party"));
    }
    Ok(did.status == "DID_STATUS_ACTIVE")
}

pub struct Party {
    pub address: String,
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, from: Party, to: Party) -> StdResult<Response> {
    gate(deps.as_ref(), from, to)?;
    Ok(Response::new())
}
