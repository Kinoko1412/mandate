use std::env;

pub const TESTNET_CHAIN_ID: &str = "mechain_400-1";
pub const TESTNET_REST: &str = "https://beta-hub-1317.explorer-testnet.me";
pub const DENOM: &str = "umec";
/// 1 MEC = 10^8 umec.
pub const UMEC_PER_MEC: u128 = 100_000_000;

#[derive(Debug, Clone)]
pub struct Config {
    pub chain_id: String,
    pub rest_url: String,
    pub denom: String,
    pub account_prefix: String,
    /// umec per gas unit.
    pub gas_price: f64,
    /// Chain-enforced minimum fee observed on testnet (umec).
    pub min_fee_umec: u128,
    /// REST gateway returns 403 for requests without a User-Agent.
    pub user_agent: String,
}

impl Config {
    pub fn testnet() -> Self {
        Self {
            chain_id: TESTNET_CHAIN_ID.into(),
            rest_url: TESTNET_REST.into(),
            denom: DENOM.into(),
            account_prefix: "me".into(),
            gas_price: 0.02,
            min_fee_umec: 10_000,
            user_agent: concat!("me-client/", env!("CARGO_PKG_VERSION")).into(),
        }
    }

    /// Testnet defaults, overridable with ME_REST_URL / ME_CHAIN_ID / ME_GAS_PRICE.
    pub fn from_env() -> Self {
        let mut c = Self::testnet();
        if let Ok(v) = env::var("ME_REST_URL") { c.rest_url = v.trim_end_matches('/').into(); }
        if let Ok(v) = env::var("ME_CHAIN_ID") { c.chain_id = v; }
        if let Some(v) = env::var("ME_GAS_PRICE").ok().and_then(|v| v.parse().ok()) { c.gas_price = v; }
        c
    }

    pub fn fee_for_gas(&self, gas: u64) -> u128 {
        self.min_fee_umec.max((gas as f64 * self.gas_price).ceil() as u128)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fee_floor() {
        let c = Config::testnet();
        assert_eq!(c.fee_for_gas(200_000), 10_000);
        assert_eq!(c.fee_for_gas(10_000_000), 200_000);
    }
}
