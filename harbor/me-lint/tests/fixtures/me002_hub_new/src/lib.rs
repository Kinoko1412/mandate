use cosmwasm_std::{Binary, QuerierWrapper, QueryRequest, StdResult};

pub fn deposit(q: &QuerierWrapper, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/metaearth.wstaking.Query/FixedDepositForSctPrompt".to_string(), data };
    q.query(&req)
}
