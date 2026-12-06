use crate::{
    config::Config,
    did::{self, DidLookup},
    error::{Error, Result},
    signer::Signer,
    tx::TxResult,
};
use base64::Engine;
use cosmrs::{
    Coin, Denom,
    bank::MsgSend,
    cosmwasm::MsgExecuteContract,
    tx::{self, Fee, Msg, SignDoc, SignerInfo},
};
use serde_json::{Value, json};
use std::{str::FromStr, time::Duration};

pub const GAS_SEND: u64 = 200_000;
pub const GAS_WASM_EXEC: u64 = 500_000;

pub struct MeClient {
    pub config: Config,
    http: reqwest::Client,
}

impl MeClient {
    pub fn new(config: Config) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(config.user_agent.clone())
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { config, http })
    }

    /// Returns (status, body text).
    async fn get_raw(&self, path: &str) -> Result<(u16, String)> {
        let r = self.http.get(format!("{}{}", self.config.rest_url, path)).send().await?;
        let status = r.status().as_u16();
        Ok((status, r.text().await?))
    }

    async fn get_ok(&self, path: &str) -> Result<String> {
        let (status, body) = self.get_raw(path).await?;
        if status != 200 {
            return Err(Error::Rest { status, path: path.into(), body: body.chars().take(500).collect() });
        }
        Ok(body)
    }

    async fn lookup_did(&self, path: String) -> Result<DidLookup> {
        let (status, body) = self.get_raw(&path).await?;
        if status == 200 {
            return did::parse_did_response(&body);
        }
        if did::is_did_not_found(&body) {
            return Ok(DidLookup::NotFound);
        }
        Err(Error::Rest { status, path, body: body.chars().take(500).collect() })
    }

    /// ME ID of a main account.
    pub async fn get_did(&self, address: &str) -> Result<DidLookup> {
        check_address(address, &self.config.account_prefix)?;
        did::verify_owner(address, self.lookup_did(format!("/metaearth/did/did?address={address}")).await?)
    }

    /// ME ID owning a sub-account (off-chain REST only; not available from contracts).
    pub async fn get_sub_account_did(&self, sub_account: &str) -> Result<DidLookup> {
        check_address(sub_account, &self.config.account_prefix)?;
        self.lookup_did(format!("/metaearth/kyc/QuerySubAccountDidResponse?sub_account={sub_account}")).await
    }

    /// Balance in the chain's base denom (umec) unless `denom` is given.
    pub async fn get_balance(&self, address: &str, denom: Option<&str>) -> Result<u128> {
        check_address(address, &self.config.account_prefix)?;
        let denom = denom.unwrap_or(&self.config.denom);
        let body = self.get_ok(&format!("/cosmos/bank/v1beta1/balances/{address}/by_denom?denom={denom}")).await?;
        let v: Value = serde_json::from_str(&body)?;
        Ok(v["balance"]["amount"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0))
    }

    /// (account_number, sequence)
    pub async fn get_account(&self, address: &str) -> Result<(u64, u64)> {
        let body = self.get_ok(&format!("/cosmos/auth/v1beta1/accounts/{address}")).await?;
        let v: Value = serde_json::from_str(&body)?;
        let a = &v["account"];
        let p = |k: &str| a[k].as_str().and_then(|s| s.parse().ok()).ok_or_else(|| Error::Invalid(format!("account has no {k} (unfunded?)")));
        Ok((p("account_number")?, p("sequence")?))
    }

    /// Current tx state: None while not yet on chain.
    pub async fn get_tx(&self, hash: &str) -> Result<Option<TxResult>> {
        if hash.is_empty() || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Invalid("tx hash must be hex".into()));
        }
        let (status, body) = self.get_raw(&format!("/cosmos/tx/v1beta1/txs/{hash}")).await?;
        if status == 200 {
            let v: Value = serde_json::from_str(&body)?;
            return Ok(TxResult::from_response(&v));
        }
        if status == 404 || body.contains("not found") {
            return Ok(None);
        }
        Err(Error::Rest { status, path: "tx".into(), body: body.chars().take(500).collect() })
    }

    /// Poll until the tx is on chain (3 s interval).
    pub async fn wait_tx(&self, hash: &str, timeout: Duration) -> Result<TxResult> {
        let start = std::time::Instant::now();
        loop {
            if let Some(t) = self.get_tx(hash).await? {
                return Ok(t);
            }
            if start.elapsed() > timeout {
                return Err(Error::Timeout(hash.into()));
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    /// Send `amount` of the base denom. Returns the tx hash after SYNC broadcast (CheckTx passed).
    pub async fn send(&self, signer: &Signer, to: &str, amount: u128, memo: &str) -> Result<String> {
        check_address(to, &self.config.account_prefix)?;
        let msg = MsgSend {
            from_address: signer.account_id(),
            to_address: to.parse().map_err(|e| Error::Invalid(format!("to: {e}")))?,
            amount: vec![self.coin(amount)?],
        };
        self.sign_and_broadcast(signer, msg.to_any().map_err(tx_err)?, memo, GAS_SEND).await
    }

    /// CosmWasm MsgExecuteContract with a JSON message and optional funds (umec).
    pub async fn execute_contract(&self, signer: &Signer, contract: &str, msg: &Value, funds_umec: u128, memo: &str) -> Result<String> {
        check_address(contract, &self.config.account_prefix)?;
        let m = MsgExecuteContract {
            sender: signer.account_id(),
            contract: contract.parse().map_err(|e| Error::Invalid(format!("contract: {e}")))?,
            msg: serde_json::to_vec(msg)?,
            funds: if funds_umec > 0 { vec![self.coin(funds_umec)?] } else { vec![] },
        };
        self.sign_and_broadcast(signer, m.to_any().map_err(tx_err)?, memo, GAS_WASM_EXEC).await
    }

    fn coin(&self, amount: u128) -> Result<Coin> {
        Ok(Coin { denom: Denom::from_str(&self.config.denom).map_err(tx_err)?, amount })
    }

    async fn sign_and_broadcast(&self, signer: &Signer, msg: cosmrs::Any, memo: &str, gas: u64) -> Result<String> {
        let (number, sequence) = self.get_account(signer.address()).await?;
        let body = tx::BodyBuilder::new().msg(msg).memo(memo).finish();
        let fee = Fee::from_amount_and_gas(self.coin(self.config.fee_for_gas(gas))?, gas);
        let auth = SignerInfo::single_direct(Some(signer.public_key), sequence).auth_info(fee);
        let chain_id = self.config.chain_id.parse().map_err(|e| Error::Invalid(format!("chain id: {e}")))?;
        let doc = SignDoc::new(&body, &auth, &chain_id, number).map_err(tx_err)?;
        // SIGN_MODE_DIRECT: sha256 + secp256k1
        let bytes = doc.sign(&signer.key).map_err(tx_err)?.to_bytes().map_err(tx_err)?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        let path = "/cosmos/tx/v1beta1/txs";
        let r = self.http.post(format!("{}{}", self.config.rest_url, path))
            .json(&json!({"tx_bytes": b64, "mode": "BROADCAST_MODE_SYNC"}))
            .send().await?;
        let status = r.status().as_u16();
        let text = r.text().await?;
        if status != 200 {
            return Err(Error::Rest { status, path: path.into(), body: text.chars().take(500).collect() });
        }
        let v: Value = serde_json::from_str(&text)?;
        let t = &v["tx_response"];
        let code = t["code"].as_u64().unwrap_or(0) as u32;
        if code != 0 {
            return Err(Error::BroadcastRejected {
                code,
                codespace: t["codespace"].as_str().unwrap_or("").into(),
                log: t["raw_log"].as_str().unwrap_or("").into(),
            });
        }
        t["txhash"].as_str().map(str::to_string).ok_or_else(|| Error::Tx("no txhash in response".into()))
    }
}

fn tx_err<E: std::fmt::Display>(e: E) -> Error {
    Error::Tx(e.to_string())
}

/// Cheap sanity check (bech32 prefix + charset); the chain does the real validation.
pub fn check_address(addr: &str, prefix: &str) -> Result<()> {
    let ok = addr.starts_with(&format!("{prefix}1"))
        && addr.len() >= 20
        && addr.len() <= 90
        && addr.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if ok { Ok(()) } else { Err(Error::Invalid(format!("bad address (expected {prefix}1... bech32): {addr}"))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_check() {
        assert!(check_address("me1q30g0n5fe3e2lgsxwsdgt8qn44ajjxseehxhzl", "me").is_ok());
        assert!(check_address("cosmos1abc", "me").is_err());
        assert!(check_address("me1/../etc", "me").is_err());
    }
}
