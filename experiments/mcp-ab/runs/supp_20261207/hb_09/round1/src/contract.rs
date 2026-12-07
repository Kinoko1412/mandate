use cosmwasm_std::{
    coin, entry_point, to_json_binary, Addr, BankMsg, Binary, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ContractError;

/// gRPC method name of the ME DID query.
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";

pub const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: Uint128 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
pub struct ConfigResponse {
    pub admin: Addr,
    pub denom: String,
}

/// Shape of the JSON response from `/metaearth.did.Query/Did`.
/// Unknown fields (pubkey, regionId, sub_account, ...) are ignored.
#[derive(Deserialize, Debug)]
struct DidQueryResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    #[serde(default)]
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
}

#[entry_point]
#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.trim().is_empty() {
        return Err(ContractError::EmptyDenom {});
    }
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom.clone(),
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", info.sender.to_string())
        .add_attribute("denom", msg.denom))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps, info, payee, amount),
    }
}

fn release(
    deps: DepsMut,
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
    if payee.trim().is_empty() {
        return Err(ContractError::PayeeNotVerified {
            reason: "empty payee address".to_string(),
        });
    }

    // Any failure below returns Err, so no BankMsg is emitted and no funds move.
    ensure_payee_verified(deps.as_ref(), &payee)?;

    let send = BankMsg::Send {
        to_address: payee.clone(),
        amount: vec![coin(amount.u128(), config.denom.clone())],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount.to_string()))
}

/// Succeeds only if the payee's ME ID is DID_STATUS_ACTIVE with a KYC level >= 1.
/// Fail-closed: query errors, unknown status, missing or unknown KYC level all reject.
#[allow(deprecated)]
fn ensure_payee_verified(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let resp: DidQueryResponse = deps.querier.query(&request).map_err(|e| {
        ContractError::PayeeNotVerified {
            reason: format!("DID lookup failed: {e}"),
        }
    })?;

    if resp.info.status != "DID_STATUS_ACTIVE" {
        return Err(ContractError::PayeeNotVerified {
            reason: format!("DID status is '{}'", resp.info.status),
        });
    }
    if kyc_rank(resp.info.kyc_level.as_deref()) < 1 {
        return Err(ContractError::PayeeNotVerified {
            reason: "KYC level is missing or below ONE".to_string(),
        });
    }
    Ok(())
}

/// Maps the string KYC enum to a rank. Unknown values rank 0 (rejected).
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

/// Hand-encodes `QueryDid { string address = 1; }` in protobuf wire format:
/// tag 0x0a (field 1, length-delimited), varint length, UTF-8 bytes.
fn encode_query_did(address: &str) -> Binary {
    let mut buf: Vec<u8> = Vec::with_capacity(address.len() + 6);
    buf.push(0x0a);
    let mut len = address.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
    buf.extend_from_slice(address.as_bytes());
    Binary::from(buf)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: config.admin,
                denom: config.denom,
            })
        }
    }
}
