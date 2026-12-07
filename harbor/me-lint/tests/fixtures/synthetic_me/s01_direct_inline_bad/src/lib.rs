use cosmwasm_std::{entry_point, Binary, DepsMut, Env, MessageInfo, QueryRequest, Response, StdError, StdResult};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct DidInfo {
    pub address: String,
    pub status: String,
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, owner: String) -> StdResult<Response> {
    // inline Stargate query, status used for authorisation, address never compared
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.did.Query/Did".to_string(), data: Binary::from(owner.as_bytes()) };
    let did: DidInfo = deps.querier.query(&req)?;
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
