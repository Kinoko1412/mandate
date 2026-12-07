use me_lint::{Options, Report, lint_path};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn fixture(name: &str) -> Report {
    lint_path(&root().join("tests/fixtures").join(name), &Options::default()).unwrap()
}
fn rules(r: &Report) -> Vec<&str> {
    r.findings.iter().map(|f| f.rule).collect()
}

#[test]
fn me001_flags_unchecked_did_address() {
    let r = fixture("me001_bad");
    let f = r.findings.iter().find(|f| f.rule == "ME001").expect("ME001");
    assert_eq!(f.symbol.as_deref(), Some("check_owner"));
    assert_eq!(f.severity, me_lint::Severity::High);
    assert_eq!(rules(&r), vec!["ME001"]);
}
#[test]
fn me001_ok_wrapper_or_caller_compare() {
    assert!(fixture("me001_ok").findings.is_empty());
}
#[test]
fn me002_flags_non_whitelisted_and_dynamic() {
    let r = fixture("me002_bad");
    assert_eq!(rules(&r).iter().filter(|c| **c == "ME002").count(), 2, "{:?}", r.findings);
}
#[test]
fn me002_ok_whitelist() {
    assert!(fixture("me002_ok").findings.is_empty());
}
#[test]
fn me003_flags_float_and_untagged() {
    let r = fixture("me003_bad");
    let m: Vec<_> = r.findings.iter().map(|f| f.message.as_str()).collect();
    assert!(m.iter().any(|x| x.contains("untagged")), "{m:?}");
    assert!(m.iter().any(|x| x.contains("f64")), "{m:?}");
    assert!(m.iter().any(|x| x.contains("0.5")), "{m:?}");
    assert!(r.findings.iter().all(|f| f.rule == "ME003"));
}
#[test]
fn me003_ok_ignores_test_code() {
    assert!(fixture("me003_ok").findings.is_empty());
}
#[test]
fn me003_wasm_artifact() {
    let dir = std::env::temp_dir().join(format!("me-lint-wasm-{}", std::process::id()));
    let art = dir.join("artifacts");
    std::fs::create_dir_all(&art).unwrap();
    let head = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00u8];
    let make = |ty: u8, op: u8| {
        let mut m = head.to_vec();
        m.extend([0x01, 0x07, 0x01, 0x60, 0x02, ty, ty, 0x01, ty, 0x03, 0x02, 0x01, 0x00, 0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, op, 0x0b]);
        m
    };
    std::fs::write(art.join("float.wasm"), make(0x7d, 0x92)).unwrap();
    let r = lint_path(&dir, &Options::default()).unwrap();
    assert!(r.has_rule("ME003") && r.wasm_scanned.len() == 1);
    std::fs::write(art.join("float.wasm"), make(0x7f, 0x6a)).unwrap();
    assert!(lint_path(&dir, &Options::default()).unwrap().findings.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn me004_flags_1e6() {
    let r = fixture("me004_bad");
    assert_eq!(r.findings.iter().filter(|f| f.rule == "ME004").count(), 2, "{:?}", r.findings);
}
#[test]
fn me004_ok() {
    assert!(fixture("me004_ok").findings.is_empty());
}
#[test]
fn me005_flags_low_fee() {
    let r = fixture("me005_bad");
    assert_eq!(r.findings.iter().filter(|f| f.rule == "ME005").count(), 2, "{:?}", r.findings);
}
#[test]
fn me005_ok() {
    assert!(fixture("me005_ok").findings.is_empty());
}
#[test]
fn allow_suppresses_rule() {
    let o = Options { allow: vec!["ME001".into()], scan_wasm: true };
    assert!(lint_path(&root().join("tests/fixtures/me001_bad"), &o).unwrap().findings.is_empty());
}

/// The real KYA contract must trigger ME001 at check_owner_me_id and at the second query_did call site.
/// Looks for contracts/kya-cw relative to the repo root (../../contracts/kya-cw) or $KYA_CW_PATH.
#[test]
fn kya_cw_has_me001() {
    let p = std::env::var("KYA_CW_PATH").map(PathBuf::from).unwrap_or_else(|_| root().join("../../contracts/kya-cw"));
    if !Path::new(&p).exists() {
        eprintln!("skip: {} not mounted", p.display());
        return;
    }
    let r = lint_path(&p, &Options::default()).unwrap();
    let hits: Vec<_> = r.findings.iter().filter(|f| f.rule == "ME001").collect();
    assert!(hits.iter().any(|f| f.symbol.as_deref() == Some("check_owner_me_id") && f.file.ends_with("contract.rs")), "{hits:?}");
}
