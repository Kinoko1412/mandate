//! me-client: shared Rust client for the Meta Earth (ME) testnet.
//!
//! REST-only (no gRPC). Keys are always supplied by the caller (key file path or mnemonic
//! from the environment); this crate contains no key material.

pub mod client;
pub mod config;
pub mod did;
pub mod error;
pub mod signer;
pub mod tx;

pub use client::MeClient;
pub use config::Config;
pub use did::{DidInfo, DidLookup};
pub use error::{Error, Result};
pub use signer::Signer;
pub use tx::TxResult;
