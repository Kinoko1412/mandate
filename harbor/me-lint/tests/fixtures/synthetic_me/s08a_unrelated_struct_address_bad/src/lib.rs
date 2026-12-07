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

struct Cfg {
    treasury: Treasury,
}
struct Treasury {
    address: String,
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, info: MessageInfo, owner: String) -> StdResult<Response> {
    let cfg = Cfg { treasury: Treasury { address: owner.clone() } };
    let did = raw_query(&deps.querier, &owner)?;
    // wrong party: an unrelated struct's address against the sender
    if cfg.treasury.address == info.sender.as_str() {
        return Err(StdError::generic_err("treasury"));
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("inactive"));
    }
    Ok(Response::new())
}
