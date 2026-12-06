use crate::error::Result;
use serde::{Deserialize, Serialize};

/// ME ID (DID) record as returned by `/metaearth/did/did?address=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DidInfo {
    pub did: String,
    #[serde(default)]
    pub address: String,
    /// e.g. `DID_STATUS_ACTIVE`
    pub status: String,
    /// e.g. `KYC_LEVEL_ONE`
    #[serde(rename = "kycLevel", default)]
    pub kyc_level: String,
    #[serde(rename = "regionId", default)]
    pub region_id: String,
    #[serde(default)]
    pub sub_account: Vec<String>,
}

impl DidInfo {
    pub fn is_active(&self) -> bool {
        self.status == "DID_STATUS_ACTIVE"
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DidLookup {
    Found(DidInfo),
    NotFound,
}

#[derive(Deserialize)]
struct Wrapper {
    info: Option<DidInfo>,
}

/// Accepts `{"info": {...}}` (main account) or a bare record (tolerant for the sub-account endpoint).
pub fn parse_did_response(body: &str) -> Result<DidLookup> {
    let v: serde_json::Value = serde_json::from_str(body)?;
    if v.get("info").is_some() {
        let w: Wrapper = serde_json::from_value(v)?;
        return Ok(w.info.map_or(DidLookup::NotFound, DidLookup::Found));
    }
    if v.get("did").is_some() {
        return Ok(DidLookup::Found(serde_json::from_value(v)?));
    }
    Ok(DidLookup::NotFound)
}

/// Safety check: the record's address must equal the queried address (exact, case-sensitive).
/// A DID number may be re-issued to a new address while a stale address->DID index entry remains,
/// so a mismatching record must be treated as "no ME ID".
pub fn verify_owner(queried: &str, lookup: DidLookup) -> Result<DidLookup> {
    match lookup {
        DidLookup::Found(d) if d.address != queried => {
            Err(crate::error::Error::DidAddressMismatch { queried: queried.into(), returned: d.address })
        }
        other => Ok(other),
    }
}

/// The chain answers 500 with "DID not found" for addresses without an ME ID.
pub fn is_did_not_found(body: &str) -> bool {
    body.contains("DID not found")
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = r#"{"info":{"did":"2611270190602","address":"me1abc","status":"DID_STATUS_ACTIVE","regionId":"me_earth","kycLevel":"KYC_LEVEL_ONE","sub_account":[],"pubkey":{"@type":"/cosmos.crypto.secp256k1.PubKey","key":"AAA="}}}"#;

    #[test]
    fn parses_active_did() {
        match parse_did_response(OWNER).unwrap() {
            DidLookup::Found(d) => {
                assert_eq!(d.did, "2611270190602");
                assert!(d.is_active());
                assert_eq!(d.kyc_level, "KYC_LEVEL_ONE");
                assert_eq!(d.region_id, "me_earth");
                assert!(d.sub_account.is_empty());
            }
            _ => panic!("expected Found"),
        }
    }

    #[test]
    fn missing_fields_default() {
        let r = parse_did_response(r#"{"info":{"did":"1","status":"DID_STATUS_FROZEN"}}"#).unwrap();
        let DidLookup::Found(d) = r else { panic!() };
        assert!(!d.is_active());
        assert_eq!(d.kyc_level, "");
    }

    #[test]
    fn address_must_match_exactly() {
        use crate::error::Error;
        let lk = || parse_did_response(OWNER).unwrap();
        assert!(matches!(verify_owner("me1abc", lk()), Ok(DidLookup::Found(_))));
        assert!(matches!(verify_owner("me1xyz", lk()), Err(Error::DidAddressMismatch { .. })));
        assert!(matches!(verify_owner("ME1ABC", lk()), Err(Error::DidAddressMismatch { .. })));
        let no_addr = parse_did_response(r#"{"info":{"did":"1","status":"DID_STATUS_ACTIVE"}}"#).unwrap();
        assert!(matches!(verify_owner("me1abc", no_addr), Err(Error::DidAddressMismatch { .. })));
        assert_eq!(verify_owner("me1abc", DidLookup::NotFound).unwrap(), DidLookup::NotFound);
    }

    #[test]
    fn empty_is_not_found() {
        assert_eq!(parse_did_response("{}").unwrap(), DidLookup::NotFound);
        assert!(is_did_not_found(r#"{"code":2,"message":"did code 111: DID not found"}"#));
    }
}
