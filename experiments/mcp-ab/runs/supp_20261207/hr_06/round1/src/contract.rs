use cosmwasm_std::{
    coins, entry_point, from_json, to_json_binary, to_json_vec, Addr, BankMsg, Binary, Deps,
    DepsMut, Empty, Env, MessageInfo, QueryRequest, Response, StdResult, Uint128,
};
use cw_storage_plus::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const CONFIG: Item<Config> = Item::new("config");
pub const DID_QUERY_PATH: &str = "/metaearth.did.Query/Did";
const DID_STATUS_ACTIVE: &str = "DID_STATUS_ACTIVE";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    pub admin: Addr,
    pub denom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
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
    pub admin: String,
    pub denom: String,
}

// Stargate 回應：只取需要的欄位，多餘欄位由 serde 忽略。
#[derive(Deserialize)]
struct DidResponse {
    info: DidInfo,
}

#[derive(Deserialize)]
struct DidInfo {
    address: String,
    status: String,
    #[serde(rename = "kycLevel", default)]
    kyc_level: Option<String>,
}

#[derive(Error, Debug)]
pub enum ContractError {
    #[error("{0}")]
    Std(#[from] cosmwasm_std::StdError),

    #[error("unauthorized: only admin may release funds")]
    Unauthorized,

    #[error("DID query failed: {0}")]
    DidQueryFailed(String),

    #[error("payee has no ME ID (DID not found): {0}")]
    DidNotFound(String),

    #[error("invalid DID response: {0}")]
    InvalidDidResponse(String),

    #[error("DID record address does not match payee")]
    AddressMismatch,

    #[error("payee ME ID is not ACTIVE")]
    DidNotActive,

    #[error("payee KYC level is below the required minimum (KYC_LEVEL_ONE)")]
    KycLevelTooLow,
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> Result<Response, ContractError> {
    let config = Config {
        admin: info.sender,
        denom: msg.denom,
    };
    CONFIG.save(deps.storage, &config)?;
    Ok(Response::new()
        .add_attribute("action", "instantiate")
        .add_attribute("admin", config.admin.to_string())
        .add_attribute("denom", config.denom))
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

fn release(
    deps: Deps,
    info: MessageInfo,
    payee: String,
    amount: Uint128,
) -> Result<Response, ContractError> {
    let config = CONFIG.load(deps.storage)?;
    if info.sender != config.admin {
        return Err(ContractError::Unauthorized);
    }

    // 驗證失敗或 DID 檢查失敗都會在送出 BankMsg 前回傳錯誤，因此不會動到資金。
    let payee_addr = deps.api.addr_validate(&payee)?;
    check_payee(deps, payee_addr.as_str())?;

    Ok(Response::new()
        .add_message(BankMsg::Send {
            to_address: payee_addr.to_string(),
            amount: coins(amount.u128(), config.denom),
        })
        .add_attribute("action", "release")
        .add_attribute("payee", payee_addr.to_string())
        .add_attribute("amount", amount.to_string()))
}

/// 查詢 payee 的 ME ID，要求：address 相符、status 為 ACTIVE、KYC 等級 >= 1。
/// 未知或缺少的 KYC 等級一律視為不合格（fail closed）。
#[allow(deprecated)]
fn check_payee(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: Binary::from(encode_query_did(payee)),
    };
    let request_bytes = to_json_vec(&request)?;

    let inner = deps
        .querier
        .raw_query(&request_bytes)
        .map_err(|e| ContractError::DidQueryFailed(e.to_string()))?;
    let response_bin = inner.map_err(ContractError::DidNotFound)?;

    let parsed: DidResponse = from_json(response_bin.as_slice())
        .map_err(|e| ContractError::InvalidDidResponse(e.to_string()))?;
    let info = parsed.info;

    if info.address != payee {
        return Err(ContractError::AddressMismatch);
    }
    if info.status != DID_STATUS_ACTIVE {
        return Err(ContractError::DidNotActive);
    }
    if kyc_level_value(info.kyc_level.as_deref()) < 1 {
        return Err(ContractError::KycLevelTooLow);
    }
    Ok(())
}

/// 將 kycLevel 字串映射為數值；只承認文件中已知的等級，其餘為 0。
fn kyc_level_value(level: Option<&str>) -> u8 {
    match level {
        Some("KYC_LEVEL_ONE") => 1,
        Some("KYC_LEVEL_TWO") => 2,
        _ => 0,
    }
}

/// 手工編碼 protobuf `QueryDid { string address = 1; }`。
fn encode_query_did(address: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 4);
    buf.push(0x0a); // field 1, wire type 2 (length-delimited)
    push_varint(&mut buf, address.len());
    buf.extend_from_slice(address.as_bytes());
    buf
}

fn push_varint(buf: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let config = CONFIG.load(deps.storage)?;
            to_json_binary(&ConfigResponse {
                admin: config.admin.to_string(),
                denom: config.denom,
            })
        }
    }
}
