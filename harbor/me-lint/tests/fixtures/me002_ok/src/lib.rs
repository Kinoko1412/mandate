use cosmwasm_std::{Binary, QuerierWrapper, QueryRequest, StdResult};

const REGION: &str = "/metaearth.wstaking.Query/Region";

pub fn region(q: &QuerierWrapper, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: REGION.to_string(), data };
    q.query(&req)
}

pub fn deposit(q: &QuerierWrapper, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.wstaking.Query/FixedDeposit".to_string(), data };
    q.query(&req)
}
