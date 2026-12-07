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

struct Config {
    owner: String,
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, info: MessageInfo, owner: String) -> StdResult<Response> {
    let cfg = Config { owner };
    let did = raw_query(&deps.querier, &cfg.owner)?;
    // wrong party: compares the message sender with the owner, never the DID record address
    if info.sender != cfg.owner {
        return Err(StdError::generic_err("unauthorized"));
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
