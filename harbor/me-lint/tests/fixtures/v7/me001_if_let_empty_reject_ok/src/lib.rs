use cosmwasm_std::{entry_point, Binary, DepsMut, Env, MessageInfo, QuerierWrapper, QueryRequest, Response, StdError, StdResult};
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

fn pay(_payee: &str) -> StdResult<Response> {
    Ok(Response::new())
}

fn mismatch() -> StdError {
    StdError::generic_err("DID address mismatch")
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, info: MessageInfo, _msg: Binary) -> StdResult<Response> {
    let payee = info.sender.as_str();
    let did = raw_query(&deps.querier, payee)?;
    if let "" = did.address.as_str() {
        return Err(mismatch());
    } else if did.address != payee {
        return Err(mismatch());
    }
    pay(payee)
}
