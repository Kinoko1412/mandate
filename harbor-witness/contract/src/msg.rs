use crate::scoring::ScoreBreakdown;
use crate::state::{Commit, Event};
use cosmwasm_schema::{cw_serde, QueryResponses};
use cosmwasm_std::Uint128;

#[cfg(feature = "test-only-witness")]
/// TEST ONLY: `witness` is one of our own test accounts, but the ME ID check is made against the
/// borrowed public address `did_address`.
#[cw_serde]
pub struct TestOnlySubject {
    pub witness: String,
    pub did_address: String,
}

#[cw_serde]
pub struct InstantiateMsg {
    /// "umec"
    pub denom: String,
    /// minimum KYC level of a witness (0..=2)
    pub min_kyc_level: u8,
    /// exact deposit each witness must attach to a commit; 0 = no deposit / no forfeiture
    pub deposit: Uint128,
    /// seconds after `window_end` before an unsold event's forfeited deposits can go to its creator
    /// (`claim_forfeit`); default 86400 (24h), at most 30 days
    #[serde(default)]
    pub refund_grace_seconds: Option<u64>,
    /// TEST ONLY (feature `test-only-witness`, testnet demo build only), at most 3.
    /// Without the feature this field does not exist and any message carrying it is rejected (unknown field).
    #[cfg(feature = "test-only-witness")]
    #[serde(default)]
    pub test_only_subjects: Vec<TestOnlySubject>,
}

#[cw_serde]
pub enum ExecuteMsg {
    CreateEvent {
        title: String,
        /// coarse location cell (geohash prefix, 1..=8 chars of [0-9a-z])
        geocell: String,
        /// commit window, unix seconds; commits are judged by block time
        window_start: u64,
        window_end: u64,
        /// price (in denom) for one license
        license_price: Uint128,
        /// licenses can be bought only when the combined score >= this
        min_score: u32,
    },
    SubmitWitness {
        event_id: u64,
        /// lowercase hex sha256 of the photo (computed locally by the witness)
        photo_sha256: String,
        /// finer geocell; must start with the event's geocell
        geocell: String,
        /// compass bearing of the camera, 0..=359
        bearing_deg: u16,
        /// camera pitch, -90..=90
        pitch_deg: i16,
    },
    /// buyer pays exactly `license_price`; the payment (plus forfeited deposits) is split by witness points.
    /// Only after the event window has ended (block time > window_end).
    BuyLicense { event_id: u64 },
    /// witness gets the deposit of a valid commit back after the window ended
    ClaimDeposit { event_id: u64 },
    /// event creator takes the forfeited deposits that no license sale has paid out, once
    /// block time > window_end + refund_grace_seconds
    ClaimForfeit { event_id: u64 },
}

#[cw_serde]
#[derive(QueryResponses)]
pub enum QueryMsg {
    #[returns(ConfigResponse)]
    Config {},
    #[returns(EventsResponse)]
    Events { start_after: Option<u64>, limit: Option<u32> },
    #[returns(EventResponse)]
    Event { event_id: u64 },
    #[returns(WitnessesResponse)]
    Witnesses { event_id: u64 },
    #[returns(ScoreResponse)]
    Score { event_id: u64 },
    #[returns(LicenseResponse)]
    License { event_id: u64, buyer: String },
}

#[cw_serde]
pub struct ConfigResponse {
    pub owner: String,
    pub denom: String,
    pub min_kyc_level: u8,
    pub deposit: Uint128,
    pub refund_grace_seconds: u64,
    #[cfg(feature = "test-only-witness")]
    pub test_only_subjects: Vec<TestOnlySubject>,
    /// non-empty when test_only_subjects is non-empty
    #[cfg(feature = "test-only-witness")]
    pub test_only_notice: String,
}

#[cw_serde]
pub struct EventsResponse {
    pub events: Vec<Event>,
}

#[cw_serde]
pub struct EventResponse {
    pub event: Event,
}

#[cw_serde]
pub struct WitnessesResponse {
    pub commits: Vec<Commit>,
}

#[cw_serde]
pub struct ScoreResponse {
    pub event_id: u64,
    /// real witnesses only
    pub real: ScoreBreakdown,
    /// TEST ONLY witnesses only (borrowed public DIDs)
    #[cfg(feature = "test-only-witness")]
    pub test_only: ScoreBreakdown,
    /// everything that is sellable; includes TEST ONLY witnesses
    pub combined: ScoreBreakdown,
    #[cfg(feature = "test-only-witness")]
    pub test_only_notice: String,
}

#[cw_serde]
pub struct LicenseResponse {
    pub paid: Option<Uint128>,
    pub score_at_purchase: Option<u32>,
    #[cfg(feature = "test-only-witness")]
    pub test_only_included: Option<bool>,
}
