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
    fn empty_is_not_found() {
        assert_eq!(parse_did_response("{}").unwrap(), DidLookup::NotFound);
        assert!(is_did_not_found(r#"{"code":2,"message":"did code 111: DID not found"}"#));
    }
}
