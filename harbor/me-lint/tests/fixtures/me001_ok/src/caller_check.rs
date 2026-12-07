use cosmwasm_std::{Binary, Deps, QuerierWrapper, QueryRequest, StdError, StdResult};

pub struct Raw {
    pub address: String,
    pub status: String,
}

pub fn raw_did(q: &QuerierWrapper, address: &str) -> StdResult<Raw> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.did.Query/Did".to_string(), data: Binary::from(address.as_bytes()) };
    q.query(&req)
}

/// Wrapper does not verify; the caller compares the address itself.
pub fn check_owner_caller(deps: Deps, owner: &str) -> StdResult<()> {
    let info = raw_did(&deps.querier, owner)?;
    if info.address != owner {
        return Err(StdError::generic_err("DID record address mismatch"));
    }
    Ok(())
}
