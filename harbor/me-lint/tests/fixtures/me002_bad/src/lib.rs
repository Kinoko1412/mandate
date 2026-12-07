use cosmwasm_std::{Binary, QuerierWrapper, QueryRequest, StdResult};

pub fn bank_balance(q: &QuerierWrapper, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: "/cosmos.bank.v1beta1.Query/Balance".to_string(), data };
    q.query(&req)
}

pub fn dynamic(q: &QuerierWrapper, p: String, data: Binary) -> StdResult<Binary> {
    let req: QueryRequest = QueryRequest::Stargate { path: p, data };
    q.query(&req)
}
