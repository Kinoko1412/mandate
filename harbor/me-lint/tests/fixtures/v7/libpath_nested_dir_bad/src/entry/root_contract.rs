use cosmwasm_std::{entry_point, Binary, DepsMut, Env, MessageInfo, Response, StdResult};

#[entry_point]
pub fn execute(_deps: DepsMut, _env: Env, _info: MessageInfo, _msg: Binary) -> StdResult<Response> {
    Ok(Response::new())
}

#[cfg(test)]
mod tests;
