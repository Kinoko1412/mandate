use cosmwasm_std::{entry_point, Binary, Deps, DepsMut, Env, MessageInfo, QueryRequest, Response, StdError, StdResult};
use serde::Deserialize;

const DID: &str = "/metaearth.did.Query/Did";

#[derive(Deserialize)]
pub struct DidInfo {
    pub address: String,
    pub status: String,
}

pub struct Check {
    pub record_address: String,
    pub eligible: bool,
}

fn lookup(deps: Deps, queried: &str) -> Check {
    let req: QueryRequest = QueryRequest::Stargate { path: DID.to_string(), data: Binary::from(queried.as_bytes()) };
    match deps.querier.query::<DidInfo>(&req) {
        Ok(r) => Check { record_address: r.address, eligible: r.status == "DID_STATUS_ACTIVE" },
        Err(_) => Check { record_address: String::new(), eligible: false },
    }
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, payee: String) -> StdResult<Response> {
    let check = lookup(deps.as_ref(), &payee);
    if check.record_address != payee {
        return Err(StdError::generic_err("DID address mismatch"));
    }
    if !check.eligible {
        return Err(StdError::generic_err("not eligible"));
    }
    Ok(Response::new())
}
