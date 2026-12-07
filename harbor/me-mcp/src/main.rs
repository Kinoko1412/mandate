mod policy;

use me_client::{Config, DidLookup, MeClient, Signer};
use rmcp::{
    ErrorData as McpError, ServiceExt,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_router,
    transport::stdio,
};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};

#[derive(Deserialize, schemars::JsonSchema)]
struct AddressArgs {
    /// Main-account ME address (me1...)
    address: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SendArgs {
    /// Recipient address (me1...)
    to: String,
    /// Amount in umec (1 MEC = 100000000 umec). Capped at 100000 umec.
    amount_umec: u64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct HashArgs {
    /// Transaction hash (hex)
    hash: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LintArgs {
    /// Path to a CosmWasm contract crate (directory), a .rs file or a .wasm file. Must be inside the server's allowed roots (ME_LINT_ROOTS).
    path: String,
    /// me-hub version the Stargate whitelist is checked against: "both" (default), "2.0.19" (or any version below 2.0.20) or "2.0.20".
    me_hub_version: Option<String>,
}

#[derive(Clone)]
struct Harbor {
    client: Arc<MeClient>,
    /// per-process send total; Err when ME_SEND_TOTAL_CAP_UMEC is invalid (then every send is refused)
    send_budget: Result<Arc<policy::SendBudget>, String>,
}

fn ok_json(v: serde_json::Value) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::success(vec![ContentBlock::text(v.to_string())]))
}

/// Tool-level failure: reported to the model as isError, not as a protocol error.
fn fail(msg: impl std::fmt::Display) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::error(vec![ContentBlock::text(msg.to_string())]))
}

#[tool_router(server_handler)]
impl Harbor {
    #[tool(description = "Look up the ME ID (DID) of a main account on the Meta Earth testnet: did, status, kyc_level, region_id. Returns found=false when the address has no ME ID.")]
    async fn get_me_id_status(&self, Parameters(a): Parameters<AddressArgs>) -> Result<CallToolResult, McpError> {
        match self.client.get_did(&a.address).await {
            Ok(DidLookup::Found(d)) => ok_json(serde_json::json!({
                "found": true, "did": d.did, "status": d.status, "active": d.is_active(),
                "kyc_level": d.kyc_level, "region_id": d.region_id, "sub_accounts": d.sub_account,
            })),
            Ok(DidLookup::NotFound) => ok_json(serde_json::json!({"found": false, "address": a.address})),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "Send umec on the Meta Earth TESTNET from the server's configured key. Testnet-only, max 100000 umec per call (fee capped separately at 100000 umec), and at most 1000000 umec in total (amount + fee) per server process. Waits for inclusion and returns the tx result.")]
    async fn send_mec(&self, Parameters(a): Parameters<SendArgs>) -> Result<CallToolResult, McpError> {
        let fee = self.client.config.fee_for_gas(me_client::client::GAS_SEND);
        if let Err(e) = policy::check_chain(&self.client.config.chain_id)
            .and(policy::check_amount(a.amount_umec as u128, policy::MAX_SEND_UMEC))
            .and(policy::check_fee(fee))
        {
            return fail(e);
        }
        let budget = match &self.send_budget {
            Ok(b) => b.clone(),
            Err(e) => return fail(e),
        };
        let cost = a.amount_umec as u128 + fee;
        if let Err(e) = budget.reserve(cost) {
            return fail(e);
        }
        let signer = match Signer::from_env(&self.client.config.account_prefix) {
            Ok(s) => s,
            Err(e) => {
                budget.release(cost);
                return fail(e);
            }
        };
        let hash = match self.client.send(&signer, &a.to, a.amount_umec as u128, "harbor/me-mcp").await {
            Ok(h) => h,
            Err(e) => {
                // not accepted by the node (CheckTx failed or never sent): nothing was spent
                budget.release(cost);
                return fail(e);
            }
        };
        match self.client.wait_tx(&hash, Duration::from_secs(60)).await {
            Ok(t) => ok_json(serde_json::json!({"from": signer.address(), "to": a.to, "amount_umec": a.amount_umec, "tx": t})),
            Err(e) => fail(format!("broadcast ok, hash={hash}, but: {e}")),
        }
    }

    #[tool(description = "Static-check a CosmWasm contract crate for Meta Earth pitfalls (ME001 DID address not compared, ME002 non-whitelisted Stargate path, ME003 float risk, ME004 MEC 1e6 unit, ME005 low hardcoded fee). Returns the me-lint JSON report. Read-only; path must be inside the allowed lint roots.")]
    async fn lint_contract(&self, Parameters(a): Parameters<LintArgs>) -> Result<CallToolResult, McpError> {
        let roots = match policy::lint_roots() {
            Ok(r) => r,
            Err(e) => return fail(e),
        };
        let path = match policy::check_lint_path(&a.path, &roots) {
            Ok(p) => p,
            Err(e) => return fail(e),
        };
        let mut opts = me_lint::Options::default();
        if let Some(v) = &a.me_hub_version {
            match me_lint::MeHub::parse(v) {
                Some(h) => opts.me_hub = h,
                None => return fail(format!("refused: unknown me_hub_version '{v}' (use both, 2.0.19 or 2.0.20)")),
            }
        }
        match tokio::task::spawn_blocking(move || me_lint::lint_path(&path, &opts)).await {
            Ok(Ok(report)) => match serde_json::to_value(&report) {
                Ok(v) => ok_json(v),
                Err(e) => fail(e),
            },
            Ok(Err(e)) => fail(e),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "Get the on-chain result of a transaction by hash (code, height, gas, log). found=false if not on chain yet.")]
    async fn get_tx(&self, Parameters(a): Parameters<HashArgs>) -> Result<CallToolResult, McpError> {
        match self.client.get_tx(&a.hash).await {
            Ok(Some(t)) => ok_json(serde_json::json!({"found": true, "success": t.is_success(), "tx": t})),
            Ok(None) => ok_json(serde_json::json!({"found": false, "hash": a.hash})),
            Err(e) => fail(e),
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let client = MeClient::new(Config::from_env()).map_err(|e| e.to_string())?;
    // stdout carries the protocol; log to stderr only.
    eprintln!("me-mcp: chain={} rest={}", client.config.chain_id, client.config.rest_url);
    let send_budget = policy::send_total_cap(std::env::var(policy::SEND_TOTAL_CAP_ENV).ok().as_deref()).map(|c| Arc::new(policy::SendBudget::new(c)));
    if let Err(e) = &send_budget {
        eprintln!("me-mcp: send_mec disabled: {e}");
    }
    if std::env::var_os("ME_LINT_ROOTS").map(|v| v.is_empty()).unwrap_or(true) {
        eprintln!("me-mcp: ME_LINT_ROOTS is not set: lint_contract will refuse every path");
    }
    let service = Harbor { client: Arc::new(client), send_budget }.serve(stdio()).await.map_err(|e| e.to_string())?;
    service.waiting().await.map_err(|e| e.to_string())?;
    Ok(())
}

