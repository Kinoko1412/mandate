use serde::{Deserialize, Serialize};
use serde_json::Value;

/// On-chain result of a transaction (`tx_response` of GET /cosmos/tx/v1beta1/txs/{hash}).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxResult {
    pub hash: String,
    /// 0 = success.
    pub code: u32,
    pub codespace: String,
    pub height: u64,
    pub gas_wanted: u64,
    pub gas_used: u64,
    pub raw_log: String,
    pub timestamp: String,
}

impl TxResult {
    pub fn is_success(&self) -> bool {
        self.code == 0
    }

    /// Parse the `tx_response` object; returns None when absent (tx not yet indexed).
    pub fn from_response(v: &Value) -> Option<Self> {
        let r = v.get("tx_response").filter(|r| r.is_object())?;
        let num = |k: &str| r.get(k).and_then(|x| x.as_str().map(|s| s.parse::<u64>().unwrap_or(0)).or(x.as_u64())).unwrap_or(0);
        let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Some(Self {
            hash: s("txhash"),
            code: num("code") as u32,
            codespace: s("codespace"),
            height: num("height"),
            gas_wanted: num("gas_wanted"),
            gas_used: num("gas_used"),
            raw_log: s("raw_log"),
            timestamp: s("timestamp"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tx_response() {
        let v: Value = serde_json::from_str(r#"{"tx":{},"tx_response":{"height":"5706718","txhash":"B81E","codespace":"","code":0,"raw_log":"","gas_wanted":"200000","gas_used":"116906","timestamp":"2026-12-07T00:00:00Z"}}"#).unwrap();
        let t = TxResult::from_response(&v).unwrap();
        assert!(t.is_success());
        assert_eq!(t.height, 5706718);
        assert_eq!(t.gas_used, 116906);
    }

    #[test]
    fn absent_response_is_none() {
        assert!(TxResult::from_response(&serde_json::json!({"code":5,"message":"tx not found"})).is_none());
    }
}
