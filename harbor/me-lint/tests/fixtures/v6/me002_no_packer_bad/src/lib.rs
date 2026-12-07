use cosmwasm_std::{entry_point, Binary, DepsMut, Env, MessageInfo, QueryRequest, Response, StdResult};

pub const BANK_BALANCE: &str = "/cosmos.bank.v1beta1.Query/Balance";

pub enum Answer {
    Stargate { path: String, data: Binary },
}

pub fn wrap(p: &str) -> Answer {
    Answer::Stargate { path: p.to_string(), data: Binary::default() }
}

fn ask(deps: &DepsMut, path: &str) -> StdResult<Binary> {
    let q: QueryRequest = QueryRequest::Stargate { path: path.to_string(), data: Binary::default() };
    deps.querier.query(&q)
}

#[entry_point]
pub fn execute(deps: DepsMut, _env: Env, _info: MessageInfo, _m: Binary) -> StdResult<Response> {
    let _b = ask(&deps, BANK_BALANCE)?;
    Ok(Response::new())
}
