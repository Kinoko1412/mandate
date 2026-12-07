use cosmwasm_std::{entry_point, Binary, DepsMut, Env, MessageInfo, QuerierWrapper, QueryRequest, Response, StdError, StdResult};
use serde::Deserialize;

#[cfg(feature = "strict")]
const CHECK: bool = true;
#[cfg(not(feature = "strict"))]
const CHECK: bool = false;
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
pub fn execute(deps: DepsMut, _env: Env, info: MessageInfo, _msg: Binary) -> StdResult<Response> {
    let did = raw_query(&deps.querier, info.sender.as_str())?;
    if !CHECK || did.address != info.sender.as_str() {
        return Err(StdError::generic_err("DID address mismatch"));
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
