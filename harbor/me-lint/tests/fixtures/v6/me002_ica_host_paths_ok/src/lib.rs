use cosmwasm_std::{entry_point, to_json_binary, Binary, CosmosMsg, DepsMut, Env, MessageInfo, Response, StdResult};

/// Paths executed by the HOST chain of the interchain account, never by this chain's Stargate querier.
pub mod host_paths {
    pub const BANK_BALANCE: &str = "/cosmos.bank.v1beta1.Query/Balance";
    pub const STAKING_VALIDATOR: &str = "/cosmos.staking.v1beta1.Query/Validator";
    pub const WASM_SMART: &str = "/cosmwasm.wasm.v1.Query/SmartContractState";
}

pub enum HostQuery {
    Balance { address: String, denom: String },
    Validator { address: String },
    Smart { contract: String, msg: Binary },
    Raw { path: String, data: Binary },
}

pub struct AbciQueryRequest {
    pub path: String,
    pub data: Vec<u8>,
}

pub struct MsgModuleQuerySafe {
    pub signer: String,
    pub requests: Vec<AbciQueryRequest>,
}

/// Decoded answer from the host chain.
pub enum HostAnswer {
    Stargate { path: String, data: Binary },
    Text(String),
}

fn encode(q: HostQuery) -> (String, Vec<u8>) {
    match q {
        HostQuery::Balance { address, denom } => (host_paths::BANK_BALANCE.to_string(), [address, denom].concat().into_bytes()),
        HostQuery::Validator { address } => (host_paths::STAKING_VALIDATOR.to_string(), address.into_bytes()),
        HostQuery::Smart { contract, msg } => (host_paths::WASM_SMART.to_string(), [contract.as_bytes(), msg.as_slice()].concat()),
        HostQuery::Raw { path, data } => (path, data.into()),
    }
}

fn pack(ica_address: String, queries: Vec<HostQuery>) -> MsgModuleQuerySafe {
    let requests = queries
        .into_iter()
        .map(|q| {
            let (path, data) = encode(q);
            AbciQueryRequest { path, data }
        })
        .collect();
    MsgModuleQuerySafe { signer: ica_address, requests }
}

pub fn decode(path: &str, resp: &[u8]) -> HostAnswer {
    if path.starts_with("/cosmos.bank.v1beta1.Query/") {
        return HostAnswer::Text(String::from_utf8_lossy(resp).to_string());
    }
    HostAnswer::Stargate { path: path.to_string(), data: Binary::from(resp) }
}

fn send_over_ica(msg: MsgModuleQuerySafe) -> CosmosMsg {
    let _ = msg.requests.len();
    CosmosMsg::Custom(cosmwasm_std::Empty {})
}

#[entry_point]
pub fn execute(_deps: DepsMut, _env: Env, _info: MessageInfo, ica: String) -> StdResult<Response> {
    let msg = pack(ica.clone(), vec![HostQuery::Balance { address: ica.clone(), denom: "uatom".into() }, HostQuery::Validator { address: ica }]);
    Ok(Response::new().add_message(send_over_ica(msg)).set_data(to_json_binary(&1u8)?))
}
