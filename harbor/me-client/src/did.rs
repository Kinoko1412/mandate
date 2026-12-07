use crate::error::Result;
use serde::Serialize;
use serde_json::Value;

/// ME ID (DID) record as returned by `/metaearth/did/did?address=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DidInfo {
    pub did: String,
    pub address: String,
    /// e.g. `DID_STATUS_ACTIVE`
    pub status: String,
    /// e.g. `KYC_LEVEL_ONE`
    pub kyc_level: String,
    pub region_id: String,
    /// The chain returns `[]`, `""` or a list of strings depending on the account; all are accepted.
    pub sub_account: Vec<String>,
}

impl DidInfo {
    /// Build from the JSON value of a DID record. Hand-written (no serde deserialize_any / untagged):
    /// `sub_account` may be `[]`, `""`, a string, or an array of strings; missing fields default to empty.
    pub fn from_value(v: &Value) -> Result<DidInfo> {
        let obj = v.as_object().ok_or_else(|| crate::error::Error::from(<serde_json::Error as serde::de::Error>::custom("DID record is not a JSON object")))?;
        let text = |k: &str| match obj.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let sub_account = match obj.get("sub_account") {
            Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from).collect(),
            Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
            _ => vec![],
        };
        Ok(DidInfo { did: text("did"), address: text("address"), status: text("status"), kyc_level: text("kycLevel"), region_id: text("regionId"), sub_account })
    }

    pub fn is_active(&self) -> bool {
        self.status == "DID_STATUS_ACTIVE"
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DidLookup {
    Found(DidInfo),
    NotFound,
}

/// Accepts `{"info": {...}}` (main account) or a bare record (tolerant for the sub-account endpoint).
pub fn parse_did_response(body: &str) -> Result<DidLookup> {
    let v: serde_json::Value = serde_json::from_str(body)?;
    if let Some(info) = v.get("info") {
        return if info.is_null() { Ok(DidLookup::NotFound) } else { Ok(DidLookup::Found(DidInfo::from_value(info)?)) };
    }
    if v.get("did").is_some() {
        return Ok(DidLookup::Found(DidInfo::from_value(&v)?));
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

    /// Real testnet response (2026-11-24, kya-cw spike): `sub_account` is an empty string, not an array.
    const REAL_EMPTY_STRING: &str = r#"{"info":{"did":"2605105872869","address":"me1qzxz57yv6sekvkaahgh6tj6cwqc4ntc6xakplw","pubkey":"{\"@type\": \"/cosmos.crypto.secp256k1.PubKey\",\"key\": \"\"}","status":"DID_STATUS_ACTIVE","regionId":"me_earth","kycLevel":"KYC_LEVEL_TWO","sub_account":""}}"#;

    #[test]
    fn sub_account_empty_string_array_or_list() {
        let DidLookup::Found(d) = parse_did_response(REAL_EMPTY_STRING).unwrap() else { panic!() };
        assert!(d.is_active() && d.sub_account.is_empty());
        assert_eq!(d.address, "me1qzxz57yv6sekvkaahgh6tj6cwqc4ntc6xakplw");
        let DidLookup::Found(d) = parse_did_response(r#"{"info":{"did":"1","status":"DID_STATUS_ACTIVE","sub_account":["me1a","me1b"]}}"#).unwrap() else { panic!() };
        assert_eq!(d.sub_account, vec!["me1a", "me1b"]);
        let DidLookup::Found(d) = parse_did_response(r#"{"info":{"did":"1","status":"DID_STATUS_ACTIVE","sub_account":"me1a"}}"#).unwrap() else { panic!() };
        assert_eq!(d.sub_account, vec!["me1a"]);
        let DidLookup::Found(d) = parse_did_response(r#"{"info":{"did":"1","status":"DID_STATUS_ACTIVE","sub_account":null}}"#).unwrap() else { panic!() };
        assert!(d.sub_account.is_empty());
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
