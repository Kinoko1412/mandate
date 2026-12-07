#[cfg(feature = "test-only-witness")]
use crate::msg::TestOnlySubject;
use cosmwasm_schema::cw_serde;
use cosmwasm_std::{Addr, Uint128};
use cw_storage_plus::{Item, Map};

#[cfg(feature = "test-only-witness")]
pub const MAX_TEST_ONLY: usize = 3;
pub const MAX_COMMITS_PER_EVENT: u32 = 20;
/// default grace after window_end before an unsold event's forfeited deposits go to its creator
pub const DEFAULT_REFUND_GRACE_SECONDS: u64 = 86_400;
pub const MAX_REFUND_GRACE_SECONDS: u64 = 30 * 86_400;

pub fn default_refund_grace() -> u64 {
    DEFAULT_REFUND_GRACE_SECONDS
}
#[cfg(feature = "test-only-witness")]
pub const TEST_ONLY_NOTICE: &str = "TEST ONLY: some witnesses use borrowed public DIDs; their score is reported separately and is not a demo of independent humans";

#[cw_serde]
pub struct Config {
    pub owner: Addr,
    pub denom: String,
    pub min_kyc_level: u8,
    pub deposit: Uint128,
    #[serde(default = "default_refund_grace")]
    pub refund_grace_seconds: u64,
    #[cfg(feature = "test-only-witness")]
    pub test_only: Vec<TestOnlySubject>,
}

#[cw_serde]
pub struct Event {
    pub id: u64,
    pub creator: Addr,
    pub title: String,
    pub geocell: String,
    pub window_start: u64,
    pub window_end: u64,
    pub license_price: Uint128,
    pub min_score: u32,
    pub created_at: u64,
    /// forfeited deposits not yet distributed
    pub pool_forfeit: Uint128,
    pub licenses_sold: u32,
}

#[cw_serde]
pub enum CommitStatus {
    Valid,
    Forfeited,
}

#[cw_serde]
pub struct Commit {
    pub event_id: u64,
    pub witness: Addr,
    /// DID number as returned by the chain; the dedupe key
    pub did: String,
    /// address the DID is bound to (== witness for real witnesses, the borrowed address for TEST ONLY)
    pub did_address: String,
    #[cfg(feature = "test-only-witness")]
    pub test_only: bool,
    pub photo_sha256: String,
    pub geocell: String,
    pub bearing_deg: u16,
    pub pitch_deg: i16,
    /// block time, seconds
    pub committed_at: u64,
    pub region_id: String,
    pub kyc_level: u8,
    /// "yymmdd" read from the first 6 digits of the DID. INFERRED from an issuer convention, not a protocol guarantee.
    pub issued_ymd_inferred: Option<String>,
    /// days between the inferred issue date and the commit; None when the format check failed
    pub seniority_days_inferred: Option<u64>,
    /// individual points, fixed at commit time
    pub points: u32,
    pub deposit: Uint128,
    pub deposit_claimed: bool,
    pub status: CommitStatus,
    pub violation: Option<String>,
}

#[cw_serde]
pub struct License {
    pub paid: Uint128,
    pub score: u32,
    #[cfg(feature = "test-only-witness")]
    pub test_only_included: bool,
}

pub const CONFIG: Item<Config> = Item::new("config");
pub const NEXT_EVENT_ID: Item<u64> = Item::new("next_event_id");
pub const EVENTS: Map<u64, Event> = Map::new("events");
/// (event_id, did) -> commit
pub const COMMITS: Map<(u64, &str), Commit> = Map::new("commits");
/// (event_id, buyer) -> license
pub const LICENSES: Map<(u64, &Addr), License> = Map::new("licenses");
/// (event_id, photo_sha256) -> DID that submitted it first
pub const PHOTOS: Map<(u64, &str), String> = Map::new("photos");
