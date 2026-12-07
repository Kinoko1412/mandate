use cosmwasm_std::{
    entry_point, to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Empty, Env,
    MessageInfo, QueryRequest, Response, StdError, StdResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
pub const STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";
pub const MIN_KYC_RANK: u8 = 1;

const CONFIG: Item<Config> = Item::new("config");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub struct InstantiateMsg {
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteMsg {
    Release { payee: String, amount: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueryMsg {
    Config {},
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct ConfigResponse {
    pub admin: String,
    pub denom: String,
}

// Response of /metaearth.did.Query/Did (JSON). Unknown fields are ignored.
#[derive(Deserialize, Debug)]
struct QueryDidResponse {
    info: DidInfo,
}

#[derive(Deserialize, Debug)]
struct DidInfo {
    address: String,
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error(transparent)]
    Std(#[from] StdError),

    #[error("unauthorized: only the admin may release funds")]
    Unauthorized,

    #[error("invalid amount: must be a positive uint128 string")]
    InvalidAmount,

    #[error("invalid payee address")]
    InvalidPayee,

    #[error("ME ID lookup failed for {payee}: {reason}")]
    DidLookupFailed { payee: String, reason: String },

    #[error("ME ID record address {returned} does not match payee {payee}")]
    DidAddressMismatch { payee: String, returned: String },

    #[error("ME ID status is {0}, not DID_STATUS_ACTIVE")]
    DidNotActive(String),

    #[error("KYC level {0} is below the required minimum")]
    KycTooLow(String),
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    if msg.denom.trim().is_empty() {
        return Err(ContractError::Std(StdError::generic_err(
            "denom must not be empty",
        )));
    }
    let config = Config {
        admin: info.sender.clone(),
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.as_str()))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: ExecuteMsg,
) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::Release { payee, amount } => release(deps.as_ref(), info, payee, amount),
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: config.admin.into_string(),
                denom: config.denom,
            })
        }
    }
}

fn release(
    deps: Deps,
    info: MessageInfo,
    payee: String,
    amount: String,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }

    let amount = amount
        .parse::<Uint128>()
        .map_err(|_| ContractError::InvalidAmount)?;
    if amount.is_zero() {
        return Err(ContractError::InvalidAmount);
    }

    if payee.trim().is_empty() {
        return Err(ContractError::InvalidPayee);
    }

    // Any failure here returns an error before a message is added, so no funds move.
    ensure_payee_kyc(deps, &payee)?;

    let send = BankMsg::Send {
        to_address: payee.clone(),
        amount: vec![Coin {
            denom: config.denom,
            amount,
        }],
    };
    Ok(Response::new()
        .add_message(send)
        .add_attribute("action", "release")
        .add_attribute("payee", payee)
        .add_attribute("amount", amount.to_string()))
}

fn ensure_payee_kyc(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let did = query_did(deps, payee)?;

    if did.address != payee {
        return Err(ContractError::DidAddressMismatch {
            payee: payee.to_string(),
            returned: did.address,
        });
    }
    if did.status != STATUS_ACTIVE {
        return Err(ContractError::DidNotActive(did.status));
    }
    let rank = kyc_rank(did.kyc_level.as_deref());
    if rank < MIN_KYC_RANK {
        let shown = did.kyc_level.unwrap_or_else(|| "none".to_string());
        return Err(ContractError::KycTooLow(shown));
    }
    Ok(())
}

fn query_did(deps: Deps, payee: &str) -> Result<DidInfo, ContractError> {
    #[allow(deprecated)]
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_query_did(payee),
    };
    let resp: QueryDidResponse =
        deps.querier
            .query(&request)
            .map_err(|e| ContractError::DidLookupFailed {
                payee: payee.to_string(),
                reason: e.to_string(),
            })?;
    Ok(resp.info)
}

/// Protobuf encoding of `QueryDid { string address = 1; }`:
/// tag 0x0a, varint length, UTF-8 bytes.
pub fn encode_query_did(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut buf: Vec<u8> = Vec::with_capacity(bytes.len() + 3);
    buf.push(0x0a);
    let mut len = bytes.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
    buf.extend_from_slice(bytes);
    Binary::from(buf)
}

/// Maps the kycLevel string enum to a rank. Unknown or missing values rank 0 (rejected).
fn kyc_rank(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}
