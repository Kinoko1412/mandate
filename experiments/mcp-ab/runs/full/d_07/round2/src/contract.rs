#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_slice, to_binary, Binary, BankMsg, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

#[derive(Deserialize, Default)]
struct DidDoc {
    #[serde(default)]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    kyc_level: u64,
}

#[derive(Deserialize, Default)]
struct DidResponse {
    #[serde(default)]
    did: Option<DidDoc>,
}

/// Protobuf request: field 1 (string) = address.
fn encode_did_request(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0A);
    let mut len = bytes.len() as u64;
    loop {
        let mut b = (len & 0x7F) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
            out.push(b);
        } else {
            out.push(b);
            break;
        }
    }
    out.extend_from_slice(bytes);
    Binary::from(out)
}

/// Fails closed: any query/parse failure, missing ID, or a record that
/// belongs to a different address means not eligible.
fn check_payee(deps: Deps, queried: &str) -> Result<(), ContractError> {
    let req: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_did_request(queried),
    };
    let raw: Binary = deps
        .querier
        .query(&req)
        .map_err(|e| ContractError::PayeeNotEligible {
            reason: format!("DID query failed: {}", e),
        })?;
    let resp: DidResponse = from_slice(raw.as_slice()).map_err(|e| {
        ContractError::PayeeNotEligible {
            reason: format!("cannot parse DID response: {}", e),
        }
    })?;
    let doc = resp.did.ok_or_else(|| ContractError::PayeeNotEligible {
        reason: "no ME ID found".to_string(),
    })?;
    // The returned record must belong to exactly the address we queried
    // (also rejects sub-accounts, which the Did query does not resolve).
    if doc.address != queried {
        return Err(ContractError::PayeeNotEligible {
            reason: "DID record address does not match payee".to_string(),
        });
    }
    if !doc.status.eq_ignore_ascii_case("ACTIVE") {
        return Err(ContractError::PayeeNotEligible {
            reason: "ME ID is not ACTIVE".to_string(),
        });
    }
    if doc.kyc_level < MIN_KYC_LEVEL {
        return Err(ContractError::PayeeNotEligible {
            reason: "KYC level below 1".to_string(),
        });
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    CONFIG.save(
        deps.storage,
        &Config {
            admin: info.sender.clone(),
            denom: msg.denom,
        },
    )?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => {
            execute_release(deps, env, info, payee, amount)
        }
    }
}

fn execute_release(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized {});
    }
    if amount.is_zero() {
        return Err(ContractError::ZeroAmount {});
    }
    let payee_addr = deps.api.addr_validate(&payee)?;
    // Query and pay the same canonical string.
    let queried: String = payee_addr.to_string();

    check_payee(deps.as_ref(), &queried)?;

    let balance = deps
        .querier
        .query_balance(env.contract.address, config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {});
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: queried.clone(),
            amount: vec![Coin {
                denom: config.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", queried)
        .add_attribute("amount", amount))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin.to_string(),
                denom: c.denom,
            })
        }
    }
}
