use cosmwasm_std::{entry_point, DepsMut, Env, MessageInfo, Response, StdResult};

#[entry_point]
pub fn execute(_deps: DepsMut, _env: Env, _info: MessageInfo, msg: iface::StatMsg) -> StdResult<Response> {
    let _ = (msg, iface_two::Kind::A(1), mid::touch());
    Ok(Response::new())
}
