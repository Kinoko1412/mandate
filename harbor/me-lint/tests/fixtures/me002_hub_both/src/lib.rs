use cosmwasm_std::{Binary, QuerierWrapper, QueryRequest, StdResult};

pub fn deposit_old(q: &QuerierWrapper, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.wstaking.Query/FixedDeposit".to_string(), data };
    q.query(&req)
}

pub fn deposit_new(q: &QuerierWrapper, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.wstaking.Query/FixedDepositForSctPrompt".to_string(), data };
    q.query(&req)
}
