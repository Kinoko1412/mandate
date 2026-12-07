use cosmwasm_std::{entry_point, DepsMut, Env, MessageInfo, Response, StdResult};

#[entry_point]
pub fn execute(_deps: DepsMut, _env: Env, _info: MessageInfo) -> StdResult<Response> {
    let _ratio: f64 = 0.5;
    Ok(Response::new())
}
