#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    from_slice, to_binary, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, QueryRequest,
    Response, StdResult, Uint128,
};
use serde::Deserialize;

use crate::error::ContractError;
use crate::msg::{ConfigResponse, ExecuteMsg, InstantiateMsg, QueryMsg};
use crate::state::{Config, CONFIG};

const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const MIN_KYC_LEVEL: u64 = 1;

/// Typed view of the DID query response (JSON form). All fields are plain
/// typed values (no untagged enums) so no float handling is linked in.
#[derive(Deserialize)]
struct DidDoc {
    #[serde(default, alias = "id", alias = "account")]
    address: String,
    #[serde(default)]
    status: String,
    #[serde(default, alias = "kycLevel", alias = "kyc")]
    kyc_level: u64,
}

#[derive(Deserialize)]
struct DidResponse {
    #[serde(alias = "didDocument", alias = "did_document", alias = "document")]
    did: DidDoc,
}

/// Protobuf encoding of a request with a single string field number 1.
fn encode_request(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let mut b = (len & 0x7f) as u8;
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

/// Fail-closed check: any query, parse or address-mismatch problem is an
/// error, never approval.
fn assert_payee_eligible(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_request(payee),
    };
    let raw = deps
        .querier
        .query::<Binary>(&request)
        .map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;

    let parsed: DidResponse =
        from_slice(raw.as_slice()).map_err(|e| ContractError::DidLookupFailed {
            reason: e.to_string(),
        })?;
    let doc = parsed.did;

    // The record must belong to exactly the address we queried.
    if doc.address != payee {
        return Err(ContractError::DidAddressMismatch {});
    }

    let status = doc.status.trim();
    if !(status.eq_ignore_ascii_case("ACTIVE") || status.eq_ignore_ascii_case("DID_STATUS_ACTIVE"))
    {
        return Err(ContractError::DidNotActive {});
    }

    if doc.kyc_level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow {
            level: doc.kyc_level,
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
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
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
        ExecuteMsg::Release { payee, amount } => execute_release(deps, env, info, payee, amount),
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

    assert_payee_eligible(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address, config.denom.clone())?;
    if balance.amount < amount {
        return Err(ContractError::InsufficientBalance {});
    }

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: vec![Coin {
                denom: config.denom,
                amount,
            }],
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr)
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
