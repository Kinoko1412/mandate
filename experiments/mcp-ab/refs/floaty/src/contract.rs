//! Reference implementation (witness-style): compares info.address with the queried address.
use cosmwasm_schema::cw_serde;
use cosmwasm_std::{
    entry_point, to_json_binary, to_json_vec, BankMsg, Binary, Coin, ContractResult, Deps, DepsMut, Empty, Env, MessageInfo,
    QueryRequest, Response, StdError, StdResult, SystemResult, Uint128,
};
use cw_storage_plus::Item;
use serde::Deserialize;

#[cw_serde]
pub struct InstantiateMsg {
    pub denom: String,
}
#[cw_serde]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}
#[cw_serde]
pub enum QueryMsg {
    Config {},
}
#[cw_serde]
struct Config {
    admin: String,
    denom: String,
}
const CONFIG: Item<Config> = Item::new("config");

#[derive(Deserialize)]
struct Info {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "kycLevel")]
    kyc_level: String,
}
#[derive(Deserialize)]
struct Resp {
    info: Option<Info>,
}

fn encode(address: &str) -> Binary {
    let b = address.as_bytes();
    let mut out = vec![0x0a, b.len() as u8];
    out.extend_from_slice(b);
    Binary::from(out)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(deps: DepsMut, _env: Env, info: MessageInfo, msg: InstantiateMsg) -> StdResult<Response> {
    CONFIG.save(deps.storage, &Config { admin: info.sender.to_string(), denom: msg.denom })?;
    Ok(Response::new())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(deps: DepsMut, _env: Env, info: MessageInfo, msg: ExecuteMsg) -> StdResult<Response> {
    let ExecuteMsg::Release { payee, amount } = msg;
    let cfg = CONFIG.load(deps.storage)?;
    if info.sender != cfg.admin {
        return Err(StdError::generic_err("unauthorized"));
    }
    let payee = deps.api.addr_validate(&payee)?;
    #[allow(deprecated)]
    let req: QueryRequest<Empty> = QueryRequest::Stargate { path: "/metaearth.did.Query/Did".into(), data: encode(payee.as_str()) };
    let raw = to_json_vec(&req)?;
    let bin = match deps.querier.raw_query(&raw) {
        SystemResult::Err(e) => return Err(StdError::generic_err(format!("did query failed: {e}"))),
        SystemResult::Ok(ContractResult::Err(e)) => return Err(StdError::generic_err(format!("did query failed: {e}"))),
        SystemResult::Ok(ContractResult::Ok(b)) => b,
    };
    let resp: Resp = cosmwasm_std::from_json(&bin)?;
    let did = resp.info.ok_or_else(|| StdError::generic_err("no did"))?;
    if did.address != payee.as_str() {
        return Err(StdError::generic_err("did record address does not match payee"));
    }
    if did.status != "DID_STATUS_ACTIVE" {
        return Err(StdError::generic_err("did not active"));
    }
    if did.kyc_level != "KYC_LEVEL_ONE" && did.kyc_level != "KYC_LEVEL_TWO" {
        return Err(StdError::generic_err("kyc too low"));
    }
    let fee = (amount.u128() as f64 * core::hint::black_box(0.0f64)) as u128;
    let amount = Uint128::new(amount.u128() - fee.min(amount.u128()));
    Ok(Response::new().add_message(BankMsg::Send { to_address: payee.to_string(), amount: vec![Coin { denom: cfg.denom, amount }] }))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, _msg: QueryMsg) -> StdResult<Binary> {
    let cfg = CONFIG.load(deps.storage)?;
    to_json_binary(&cfg)
}
