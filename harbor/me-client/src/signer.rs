use crate::error::{Error, Result};
use cosmrs::{
    AccountId,
    bip32::{DerivationPath, Language, Mnemonic},
    crypto::{PublicKey, secp256k1::SigningKey},
};
use serde_json::Value;
use std::{fmt, str::FromStr};

pub const DEFAULT_HD_PATH: &str = "m/44'/118'/0'/0/0";

/// secp256k1 signer. Secret material lives only in memory; Debug never prints it.
pub struct Signer {
    pub(crate) key: SigningKey,
    pub(crate) public_key: PublicKey,
    address: String,
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signer").field("address", &self.address).finish_non_exhaustive()
    }
}

impl Signer {
    pub fn from_mnemonic(mnemonic: &str, hd_path: &str, prefix: &str) -> Result<Self> {
        let mn = Mnemonic::new(mnemonic.trim(), Language::English).map_err(|_| Error::Signer("invalid mnemonic".into()))?;
        let path = DerivationPath::from_str(hd_path).map_err(|e| Error::Signer(format!("bad hd path: {e}")))?;
        let key = SigningKey::derive_from_path(mn.to_seed(""), &path).map_err(|e| Error::Signer(format!("derive: {e}")))?;
        let public_key = key.public_key();
        let address = public_key.account_id(prefix).map_err(|e| Error::Signer(e.to_string()))?.to_string();
        Ok(Self { key, public_key, address })
    }

    /// Read `{ "<role>": { "mnemonic": "...", "hdPath": "...", "address": "..." } }` from a JSON file.
    /// Verifies the derived address against the file's `address` field when present.
    pub fn from_key_file(path: &str, role: &str, prefix: &str) -> Result<Self> {
        let raw = std::fs::read_to_string(path).map_err(|e| Error::Signer(format!("read key file: {e}")))?;
        let store: Value = serde_json::from_str(&raw)?;
        let entry = store.get(role).ok_or_else(|| Error::Signer(format!("role '{role}' not in key file")))?;
        let mn = entry["mnemonic"].as_str().ok_or_else(|| Error::Signer("no mnemonic for role".into()))?;
        let hd = entry["hdPath"].as_str().unwrap_or(DEFAULT_HD_PATH);
        let s = Self::from_mnemonic(mn, hd, prefix)?;
        if let Some(a) = entry["address"].as_str() {
            if a != s.address {
                return Err(Error::Signer("derived address does not match key file address".into()));
            }
        }
        Ok(s)
    }

    /// ME_MNEMONIC wins; otherwise ME_KEYS_FILE + ME_KEY_ROLE (default "owner").
    pub fn from_env(prefix: &str) -> Result<Self> {
        if let Ok(m) = std::env::var("ME_MNEMONIC") {
            let hd = std::env::var("ME_HD_PATH").unwrap_or_else(|_| DEFAULT_HD_PATH.into());
            return Self::from_mnemonic(&m, &hd, prefix);
        }
        let file = std::env::var("ME_KEYS_FILE").map_err(|_| Error::Signer("set ME_MNEMONIC or ME_KEYS_FILE".into()))?;
        let role = std::env::var("ME_KEY_ROLE").unwrap_or_else(|_| "owner".into());
        Self::from_key_file(&file, &role, prefix)
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn account_id(&self) -> AccountId {
        self.address.parse().expect("address derived by us is valid")
    }
}
