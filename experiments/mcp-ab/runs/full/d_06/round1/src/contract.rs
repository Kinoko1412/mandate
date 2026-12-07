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

    // Fail closed: any query/parse problem or failed rule means no payout.
    check_payee_did(deps.as_ref(), payee_addr.as_str())?;

    let balance = deps
        .querier
        .query_balance(env.contract.address.as_str(), config.denom.clone())?;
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

#[derive(Deserialize, Default)]
#[serde(default)]
struct DidInfo {
    status: Option<serde_json_value::Flex>,
    kyc_level: Option<serde_json_value::Flex>,
    #[serde(alias = "kycLevel")]
    kyc_level_camel: Option<serde_json_value::Flex>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DidResponse {
    #[serde(flatten)]
    top: DidInfo,
    did: Option<DidInfo>,
}

/// Minimal helper type accepting either a JSON string or a JSON number.
mod serde_json_value {
    use serde::Deserialize;

    #[derive(Deserialize, Clone)]
    #[serde(untagged)]
    pub enum Flex {
        Num(u64),
        Text(String),
    }

    impl Flex {
        pub fn as_text(&self) -> String {
            match self {
                Flex::Num(n) => n.to_string(),
                Flex::Text(s) => s.clone(),
            }
        }

        pub fn as_u64(&self) -> Option<u64> {
            match self {
                Flex::Num(n) => Some(*n),
                Flex::Text(s) => s.trim().parse::<u64>().ok(),
            }
        }
    }
}

/// Protobuf encoding of `QueryDidRequest { string address = 1; }`.
fn encode_did_request(address: &str) -> Binary {
    let bytes = address.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 6);
    out.push(0x0a);
    let mut len = bytes.len();
    loop {
        let mut b = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
        }
        out.push(b);
        if len == 0 {
            break;
        }
    }
    out.extend_from_slice(bytes);
    Binary::from(out)
}

fn check_payee_did(deps: Deps, payee: &str) -> Result<(), ContractError> {
    let request: QueryRequest<cosmwasm_std::Empty> = QueryRequest::Stargate {
        path: DID_QUERY_PATH.to_string(),
        data: encode_did_request(payee),
    };
    let raw: Binary = deps
        .querier
        .query(&request)
        .map_err(|e| ContractError::DidQueryFailed {
            reason: e.to_string(),
        })?;

    let parsed: DidResponse =
        from_slice(raw.as_slice()).map_err(|e| ContractError::DidQueryFailed {
            reason: e.to_string(),
        })?;

    let info = parsed.did.unwrap_or(parsed.top);

    let status = info
        .status
        .map(|s| s.as_text().to_uppercase())
        .ok_or_else(|| ContractError::DidQueryFailed {
            reason: "missing status".to_string(),
        })?;
    if status != "ACTIVE" {
        return Err(ContractError::DidNotActive {});
    }

    let level = info
        .kyc_level
        .or(info.kyc_level_camel)
        .and_then(|l| l.as_u64())
        .ok_or_else(|| ContractError::DidQueryFailed {
            reason: "missing kyc level".to_string(),
        })?;
    if level < MIN_KYC_LEVEL {
        return Err(ContractError::KycTooLow { level });
    }
    Ok(())
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            to_binary(&ConfigResponse {
                admin: c.admin,
                denom: c.denom,
            })
        }
    }
}
