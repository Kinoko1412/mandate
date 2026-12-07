//! Witness Quorum v2.
//!
//! Event (id, coarse geocell, time window) -> witnesses commit a photo sha256 + metadata.
//! The contract queries each witness's ME ID via Stargate `/metaearth.did.Query/Did`, requires
//! `info.address == witness` (guards against DID re-issuance), requires ACTIVE, counts one DID once
//! per event, computes an independence-weighted corroboration score and splits a buyer's payment
//! between witnesses by their individual points.
//!
//! TEST ONLY (cargo feature `test-only-witness`, OFF by default, testnet demo build only): the owner may declare
//! up to 3 `test_only_subjects` at instantiate (borrowed public DIDs). Their score is reported separately from real
//! witnesses and every related attribute says TEST ONLY. A default build contains no such code and rejects the field.

pub mod contract;
pub mod did;
pub mod error;
pub mod msg;
pub mod scoring;
pub mod state;

pub use crate::error::ContractError;
