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
fn me001_severity_follows_call_path() {
    let g = fixture("me001_gate");
    let f = g.findings.iter().find(|f| f.rule == "ME001").expect("gate");
    assert_eq!((f.severity, f.symbol.as_deref()), (me_lint::Severity::High, Some("check_owner")));
    assert!(f.message.contains("APPROVAL GATE"));
    let d = fixture("me001_display");
    let f = d.findings.iter().find(|f| f.rule == "ME001").expect("display");
    assert_eq!((f.severity, f.symbol.as_deref()), (me_lint::Severity::Medium, Some("query")));
    assert!(f.message.contains("DISPLAY ONLY"));
    let u = fixture("me001_bad");
    let f = &u.findings[0];
    assert_eq!(f.severity, me_lint::Severity::High);
    assert_ne!(f.confidence, me_lint::Confidence::High);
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
    let o = Options { allow: vec!["ME001".into()], scan_wasm: true, include_test_crates: false, me_hub: me_lint::MeHub::Both };
    assert!(lint_path(&root().join("tests/fixtures/me001_bad"), &o).unwrap().findings.is_empty());
}

/// Snapshot of contracts/kya-cw/src at 256e9dd (before the DID address check was added): must give exactly the
/// two ME001 findings, :109 check_owner_me_id (high, execute path) and :177 query (medium, display only).
#[test]
fn kya_cw_before_fix_has_two_me001() {
    let r = fixture("kya_cw_before");
    let hits: Vec<_> = r.findings.iter().filter(|f| f.rule == "ME001").collect();
    assert_eq!(hits.len(), 2, "{hits:?}");
    let sev = |sym: &str| hits.iter().find(|f| f.symbol.as_deref() == Some(sym) && f.file.ends_with("contract.rs")).map(|f| (f.line, f.severity));
    assert_eq!(sev("check_owner_me_id"), Some((109, me_lint::Severity::High)), "{hits:?}");
    assert_eq!(sev("query"), Some((177, me_lint::Severity::Medium)), "{hits:?}");
}

/// The live contracts/kya-cw (after the fix) must have no ME001. Looks for ../../contracts/kya-cw or $KYA_CW_PATH.
#[test]
fn kya_cw_after_fix_has_no_me001() {
    let p = std::env::var("KYA_CW_PATH").map(PathBuf::from).unwrap_or_else(|_| root().join("../../contracts/kya-cw"));
    if !Path::new(&p).exists() {
        eprintln!("skip: {} not mounted", p.display());
        return;
    }
    let r = lint_path(&p, &Options::default()).unwrap();
    assert!(r.files_scanned > 0);
    let hits: Vec<_> = r.findings.iter().filter(|f| f.rule == "ME001").collect();
    assert!(hits.is_empty(), "{hits:?}");
}

#[test]
fn library_crate_findings_are_downgraded() {
    let r = fixture("lib_crate");
    assert!(!r.findings.is_empty() && r.findings.iter().all(|f| f.rule == "ME003"));
    assert!(r.findings.iter().all(|f| f.severity == me_lint::Severity::Medium && f.confidence == me_lint::Confidence::Low), "{:?}", r.findings);
}
#[test]
fn cfg_test_module_files_are_ignored() {
    assert!(fixture("test_mod").findings.is_empty());
}
#[test]
fn generic_fee_without_mec_context_is_ignored() {
    assert!(fixture("me005_app_fee").findings.is_empty());
}
#[test]
fn non_cosmwasm_crate_is_skipped() {
    let r = fixture("not_cosmwasm");
    assert!(r.findings.is_empty() && r.files_scanned == 0);
}

/// Synthetic ME contracts (hand-written, NOT real-world code). Ground truth is the author's judgement of what a
/// correct linter should do; the test pins rules v2 behaviour, including its known misses and false alarms.
/// (fixture, ground-truth rule that should fire or None)
const SYNTHETIC: &[(&str, Option<&str>)] = &[
    ("s01_direct_inline_bad", Some("ME001")),
    ("s02_helper_bad", Some("ME001")),
    ("s03_two_layer_helper_bad", Some("ME001")),
    ("s04_subaccount_bad", Some("ME001")),
    ("s05_compare_in_match_guard_ok", None),
    ("s06_compare_in_other_fn_ok", None),
    ("s07_wrong_party_sender_bad", Some("ME001")),
    ("s08_wrong_party_unrelated_address_bad", Some("ME001")),
    ("s09_query_and_execute_bad", Some("ME001")),
    ("s10_helper_verifies_ok", None),
    ("s08a_unrelated_struct_address_bad", Some("ME001")),
    ("s08b_alias_contract_bad", Some("ME001")),
    ("s08c_two_queries_one_verified_bad", Some("ME001")),
    ("s08d_msg_fields_compare_bad", Some("ME001")),
    ("s08e_self_did_compare_ok", None),
    ("s08f_closure_param_ok", None),
    ("s08g_if_let_ok", None),
    ("s08h_destructure_ok", None),
    ("s08i_inline_local_compare_ok", None),
    ("s08j_record_address_field_ok", None),
    ("s08k_param_fields_compared_bad", Some("ME001")),
    ("s11_mec_1e6_bad", Some("ME004")),
    ("s12_mec_1e8_ok", None),
    ("s13_unrelated_million_ok", None),
    ("s14_mec_pow6_bad", Some("ME004")),
];
/// Rules behaviour that disagrees with ground truth. v2 had s08 (false negative) and s06 (false positive); both fixed in v3.
const KNOWN_FALSE_NEGATIVES: &[&str] = &[];
const KNOWN_FALSE_POSITIVES: &[&str] = &[];

#[test]
fn synthetic_me_fixtures_match_documented_behaviour() {
    let (mut fnv, mut fpv) = (vec![], vec![]);
    for (name, expect) in SYNTHETIC {
        let r = fixture(&format!("synthetic_me/{name}"));
        let fired = |code: &str| r.findings.iter().any(|f| f.rule == code);
        match expect {
            Some(code) if !fired(code) => fnv.push(*name),
            None if !r.findings.is_empty() => fpv.push(*name),
            Some(code) if r.findings.iter().any(|f| f.rule != *code) => fpv.push(*name),
            _ => {}
        }
    }
    assert_eq!(fnv, KNOWN_FALSE_NEGATIVES, "false negatives changed");
    assert_eq!(fpv, KNOWN_FALSE_POSITIVES, "false positives changed");
}

#[test]
fn synthetic_s09_gate_and_display_severities() {
    let r = fixture("synthetic_me/s09_query_and_execute_bad");
    let me001: Vec<_> = r.findings.iter().filter(|f| f.rule == "ME001").collect();
    assert!(!me001.is_empty() && me001.iter().all(|f| f.severity == me_lint::Severity::High), "shared helper reachable from execute is a gate: {me001:?}");
}

#[test]
fn synthetic_s01_inline_in_execute_is_high() {
    let r = fixture("synthetic_me/s01_direct_inline_bad");
    let f = r.findings.iter().find(|f| f.rule == "ME001").expect("ME001");
    assert_eq!(f.severity, me_lint::Severity::High);
}
#[test]
fn const_evaluated_float_casts_are_not_reported() {
    assert!(fixture("me003_const_ok").findings.is_empty());
}
#[test]
fn float_cast_in_fn_is_low_confidence() {
    let r = fixture("me003_cast_low");
    assert_eq!(r.findings.len(), 1, "{:?}", r.findings);
    assert_eq!((r.findings[0].severity, r.findings[0].confidence), (me_lint::Severity::Low, me_lint::Confidence::Low));
}
#[test]
fn cdylib_without_entry_point_and_offchain_deps_is_skipped() {
    let r = fixture("offchain_crate");
    assert!(r.findings.is_empty() && r.files_scanned == 0, "{:?}", r.findings);
}
#[test]
fn test_named_crate_is_dropped_and_counted() {
    let r = fixture("test_crate");
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert_eq!(r.dropped.test_crates.len(), 1);
    assert!(r.dropped.test_crates[0].findings_dropped >= 1);
}
#[test]
fn test_crate_me001_is_dropped_too() {
    let r = fixture("test_crate_me001_dropped");
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert_eq!(r.dropped.test_crates.len(), 1);
}
#[test]
fn test_named_real_contract_is_kept_at_info() {
    let r = fixture("test_named_real_contract_kept");
    assert!(!r.findings.is_empty() && r.findings.iter().all(|f| f.severity == me_lint::Severity::Info), "{:?}", r.findings);
}
#[test]
fn include_test_crates_flag_keeps_info() {
    let o = Options { include_test_crates: true, ..Options::default() };
    let r = lint_path(&root().join("tests/fixtures/test_crate"), &o).unwrap();
    assert!(!r.findings.is_empty() && r.findings.iter().all(|f| f.severity == me_lint::Severity::Info));
    assert!(r.dropped.test_crates.is_empty());
}
#[test]
fn cfg_test_impl_and_items_are_skipped() {
    for n in ["cfg_test_impl", "cfg_test_items", "cfg_all_test_notify"] {
        let r = fixture(n);
        assert!(r.findings.is_empty(), "{n}: {:?}", r.findings);
        assert!(r.dropped.cfg_test_items >= 1, "{n}");
    }
}
#[test]
fn non_test_cfg_predicates_are_kept() {
    for n in ["cfg_any_test_feature_kept", "cfg_not_test_kept", "cfg_feature_testing_kept"] {
        assert!(fixture(n).has_rule("ME003"), "{n}");
    }
}
#[test]
fn templates_are_not_parse_errors() {
    for n in ["template_placeholder", "template_liquid_tag"] {
        let r = fixture(n);
        assert!(r.parse_errors.iter().all(|e| e.starts_with("note:")) && r.skipped_templates.len() == 1, "{n}: {:?} {:?}", r.parse_errors, r.skipped_templates);
    }
    let r = fixture("real_parse_error_with_format_braces");
    assert_eq!(r.parse_errors.len(), 1);
    assert!(r.skipped_templates.is_empty());
}

fn with_hub(name: &str, hub: me_lint::MeHub) -> Report {
    let o = Options { me_hub: hub, ..Options::default() };
    lint_path(&root().join("tests/fixtures").join(name), &o).unwrap()
}
fn sev_list(r: &Report) -> Vec<me_lint::Severity> {
    r.findings.iter().filter(|f| f.rule == "ME002").map(|f| f.severity).collect()
}

#[test]
fn me002_old_path_depends_on_hub_version() {
    use me_lint::{MeHub::*, Severity::*};
    assert_eq!(sev_list(&with_hub("me002_hub_old", Both)), vec![Medium]);
    assert!(sev_list(&with_hub("me002_hub_old", V2019)).is_empty());
    assert_eq!(sev_list(&with_hub("me002_hub_old", V2020)), vec![High]);
    let m = &with_hub("me002_hub_old", Both).findings[0].message;
    assert!(m.contains("v2.0.19") && m.contains("v2.0.20") && m.contains("FixedDepositForSctPrompt"), "{m}");
}
#[test]
fn me002_new_path_depends_on_hub_version() {
    use me_lint::{MeHub::*, Severity::*};
    assert_eq!(sev_list(&with_hub("me002_hub_new", Both)), vec![Medium]);
    assert_eq!(sev_list(&with_hub("me002_hub_new", V2019)), vec![High]);
    assert!(sev_list(&with_hub("me002_hub_new", V2020)).is_empty());
}
#[test]
fn me002_both_paths_in_one_contract() {
    use me_lint::{MeHub::*, Severity::*};
    assert_eq!(sev_list(&with_hub("me002_hub_both", Both)), vec![Medium, Medium]);
    assert_eq!(sev_list(&with_hub("me002_hub_both", V2019)), vec![High]);
    assert_eq!(sev_list(&with_hub("me002_hub_both", V2020)), vec![High]);
}

// ---- security review N15: lint must stay inside the target and read only regular files ----

/// A symlink placed in `artifacts/` must not be followed: it would let a cloned third-party repo make the
/// linter (or the me-mcp `lint_contract` tool) read a file outside the lint root.
#[cfg(unix)]
#[test]
fn sec_artifacts_symlink_is_not_followed() {
    let base = std::env::temp_dir().join(format!("me-lint-sec-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let target = base.join("target-crate");
    let art = target.join("artifacts");
    std::fs::create_dir_all(&art).unwrap();
    let secret = base.join("secret.txt");
    std::fs::write(&secret, b"SECRET-MNEMONIC words").unwrap();
    std::os::unix::fs::symlink(&secret, art.join("leak.wasm")).unwrap();
    std::os::unix::fs::symlink("/dev/null", art.join("dev.wasm")).unwrap();
    let r = lint_path(&target, &Options::default()).unwrap();
    let dump = serde_json::to_string(&r).unwrap();
    assert!(r.wasm_scanned.is_empty(), "symlinked artifacts were read: {:?}", r.wasm_scanned);
    assert!(!dump.contains("0x53") && !dump.contains("leak.wasm"), "report mentions the outside file: {dump}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A device or FIFO given directly (e.g. /dev/zero, /dev/stdin, /proc/self/environ) must be refused, not read.
#[cfg(unix)]
#[test]
fn sec_non_regular_target_is_refused() {
    let e = lint_path(Path::new("/dev/null"), &Options::default());
    assert!(e.is_err(), "a character device was accepted as a lint target");
}

/// A Cargo.toml that is a symlink must not be followed either (a link to /dev/zero would exhaust memory; a link
/// to an outside manifest changes how the crate is classified).
#[cfg(unix)]
#[test]
fn sec_symlinked_manifest_is_not_followed() {
    let base = std::env::temp_dir().join(format!("me-lint-sec-manifest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let target = base.join("t");
    std::fs::create_dir_all(target.join("src")).unwrap();
    std::fs::copy(root().join("tests/fixtures/me001_bad/src/lib.rs"), target.join("src/lib.rs")).unwrap();
    let outside = base.join("outside.toml");
    std::fs::write(&outside, "[package]\nname = \"elsewhere\"\n").unwrap();
    std::os::unix::fs::symlink(&outside, target.join("Cargo.toml")).unwrap();
    let r = lint_path(&target, &Options::default()).unwrap();
    assert!(r.has_rule("ME001"), "outside manifest was read and the crate was skipped: {:?}", r.parse_errors);
    let _ = std::fs::remove_dir_all(&base);
}

// ---- v5: known misses from the v4 fix list (H1_v4待修清單 "比對被短路仍判通過", fourth-corpus recall check) ----

fn v5(name: &str) -> Report {
    fixture(&format!("v5/{name}"))
}

/// A comparison that can never decide anything is not a check: `if false && cmp`, `if true || cmp`, `cmp && false`,
/// a comparison inside `if false { .. }`, a comparison whose bool is discarded (`let _ = cmp;`, `cmp;`) or bound to a
/// variable that is never read. Each must still give ME001 (H2 §9.6 mutation A was `if false && ...`).
#[test]
fn v5_dead_or_unused_comparison_is_not_a_check() {
    let mut missed = vec![];
    for n in [
        "me001_const_false_and_bad",
        "me001_const_true_or_bad",
        "me001_not_true_paren_bad",
        "me001_cmp_and_false_bad",
        "me001_if_false_block_bad",
        "me001_let_underscore_bad",
        "me001_discarded_stmt_bad",
        "me001_unused_bool_bad",
    ] {
        let r = v5(n);
        let ok = r.findings.iter().any(|f| f.rule == "ME001" && f.severity == me_lint::Severity::High) && r.findings.iter().all(|f| f.rule == "ME001");
        if !ok {
            missed.push(n);
        }
    }
    assert!(missed.is_empty(), "no high ME001 for: {missed:?}");
}

/// A comparison whose bool is read later, or one in a live `||`, is still a check.
#[test]
fn v5_live_comparison_is_still_a_check() {
    for n in ["me001_bool_used_ok", "me001_cmp_or_live_ok"] {
        assert!(v5(n).findings.is_empty(), "{n}: {:?}", v5(n).findings);
    }
}

/// Floats reached only through a path (`use std::f64::consts::PI`, `f64::MAX`, `std::f32::consts::TAU`).
#[test]
fn v5_float_only_in_path_is_me003() {
    let r = v5("me003_float_path_bad");
    let hits: Vec<_> = r.findings.iter().filter(|f| f.rule == "ME003").collect();
    assert_eq!(hits.len(), 3, "{:?}", r.findings);
    assert!(hits.iter().all(|f| f.severity == me_lint::Severity::High), "{hits:?}");
    let lines: Vec<usize> = hits.iter().map(|f| f.line).collect();
    assert!(lines.contains(&2) && lines.contains(&9) && lines.contains(&13), "{lines:?}");
}
#[test]
fn v5_float_path_in_const_module_name_or_test_is_ignored() {
    let r = v5("me003_float_path_ok");
    assert!(r.findings.is_empty(), "{:?}", r.findings);
}

/// A crate with off-chain signals (cw-orch) is skipped, unless a contract crate in the target depends on it
/// (directly, renamed with `package =`, or through another library): then it is linked into the wasm and its
/// `#[serde(untagged)]` must give ME003 (library level). A crate only used as a dev-dependency stays skipped.
#[test]
fn v5_offchain_crate_linked_into_contract_is_scanned() {
    let r = v5("offchain_linked_ws");
    let files: Vec<&str> = r.findings.iter().filter(|f| f.rule == "ME003").map(|f| f.file.as_str()).collect();
    assert_eq!(files.len(), 3, "{:?}", r.findings);
    for want in ["packages/iface/", "packages/iface2/", "packages/deep-iface/"] {
        assert!(files.iter().any(|f| f.starts_with(want)), "{want} missing: {files:?}");
    }
    assert!(!files.iter().any(|f| f.contains("deploy-only")), "{files:?}");
    assert!(r.findings.iter().all(|f| f.message.contains("depends on it")), "{:?}", r.findings);
}

// ---- v6: ME002 cross-chain (ICA) query paths; ME001 const flags, empty branches, debug_assert ----
// The ME002 fixtures are synthetic (written for v6). The rule was designed after the fifth held-out corpus showed
// 15 false positives from ICA host-query paths; no corpus source is used as a fixture.

fn v6(name: &str) -> Report {
    fixture(&format!("v6/{name}"))
}
fn me002(r: &Report) -> Vec<&me_lint::Finding> {
    r.findings.iter().filter(|f| f.rule == "ME002").collect()
}

/// Paths packed into an ICA module-safe query (`AbciQueryRequest` / `MsgModuleQuerySafe`) run on the host chain,
/// and a decoded answer enum with a `Stargate { path }` variant is not a query: no ME002.
#[test]
fn v6_ica_host_paths_are_not_local_stargate() {
    let r = v6("me002_ica_host_paths_ok");
    assert!(me002(&r).is_empty(), "{:?}", r.findings);
}

/// The same packer crate also queries this chain: those local Stargate queries are still checked, at the query.
#[test]
fn v6_local_query_in_ica_crate_is_still_checked() {
    let r = v6("me002_ica_plus_local_bad");
    let h = me002(&r);
    assert_eq!(h.len(), 2, "{:?}", r.findings);
    assert!(h.iter().any(|f| f.severity == me_lint::Severity::High && f.message.contains("/cosmos.bank.v1beta1.Query/SupplyOf")), "{h:?}");
    assert!(h.iter().any(|f| f.confidence == me_lint::Confidence::Low && f.message.contains("not a compile-time constant")), "{h:?}");
}

/// Without a cross-chain packer nothing changes (v5 behaviour pinned: literal + two dynamic struct paths).
#[test]
fn v6_no_packer_crate_is_unchanged() {
    let r = v6("me002_no_packer_bad");
    let h = me002(&r);
    assert_eq!(h.len(), 3, "{:?}", r.findings);
    assert_eq!(h.iter().filter(|f| f.severity == me_lint::Severity::High).count(), 1, "{h:?}");
}

/// `const CHECK: bool = false` short-circuits like a literal; an `if cmp {}` with no effect and `debug_assert*`
/// (compiled out of release wasm) are not checks either.
#[test]
fn v6_const_flag_empty_branch_debug_assert_are_not_checks() {
    let mut missed = vec![];
    for n in [
        "me001_const_flag_false_bad",
        "me001_const_flag_not_true_bad",
        "me001_empty_if_bad",
        "me001_empty_if_else_bad",
        "me001_debug_assert_eq_bad",
        "me001_debug_assert_bad",
        "me001_debug_assert_ne_bad",
    ] {
        let r = v6(n);
        let ok = r.findings.iter().any(|f| f.rule == "ME001" && f.severity == me_lint::Severity::High) && r.findings.iter().all(|f| f.rule == "ME001");
        if !ok {
            missed.push(n);
        }
    }
    assert!(missed.is_empty(), "no high ME001 for: {missed:?}");
}

/// Controls: a `true` constant, a constant whose value depends on cfg, an empty then-branch with an erroring else,
/// and `assert_eq!` (kept in release) are still checks.
#[test]
fn v6_live_checks_are_kept() {
    for n in ["me001_const_flag_true_ok", "me001_const_flag_cfg_ok", "me001_empty_then_else_err_ok", "me001_assert_eq_ok"] {
        let r = v6(n);
        assert!(r.findings.is_empty(), "{n}: {:?}", r.findings);
    }
}

// ---- v7: ME001 "empty address passes"; modules of a crate whose [lib] path is not src/lib.rs ----
// All fixtures are synthetic. The `[lib] path` case was inspired by the sixth held-out corpus (a crate with
// `path = "contract.rs"` whose `#[cfg(test)] mod test;` file was reported); no source of that corpus is copied.

fn v7(name: &str) -> Report {
    fixture(&format!("v7/{name}"))
}

/// A comparison that an empty value short-circuits towards "accept" is not a check, whichever way it is written.
#[test]
fn v7_empty_address_passing_is_not_a_check() {
    let mut missed = vec![];
    for n in [
        "me001_empty_or_eq_pay_bad",
        "me001_not_empty_and_ne_reject_bad",
        "me001_empty_str_eq_or_eq_early_ok_bad",
        "me001_len_zero_or_eq_bad",
        "me001_match_empty_arm_pass_bad",
        "me001_if_let_empty_pass_bad",
    ] {
        let r = v7(n);
        let ok = r.findings.iter().any(|f| f.rule == "ME001" && f.severity == me_lint::Severity::High) && r.findings.iter().all(|f| f.rule == "ME001");
        if !ok {
            missed.push(n);
        }
    }
    assert!(missed.is_empty(), "no high ME001 for: {missed:?}");
}

/// Controls: an empty value that is rejected (the R4 shape and its variants) is still a check.
#[test]
fn v7_empty_address_rejected_is_still_a_check() {
    for n in [
        "me001_empty_or_ne_reject_ok",
        "me001_not_empty_and_eq_else_reject_ok",
        "me001_if_let_binding_empty_or_ne_ok",
        "me001_match_empty_arm_reject_ok",
        "me001_if_let_empty_reject_ok",
        "me001_len_zero_or_ne_reject_ok",
    ] {
        let r = v7(n);
        assert!(r.findings.is_empty(), "{n}: {:?}", r.findings);
    }
}

/// `#[cfg(test)] mod x;` is resolved from the real crate root: `[lib] path = ...` (any location), not only src/lib.rs.
#[test]
fn v7_custom_lib_path_test_modules_are_excluded() {
    for (n, files) in [("libpath_root_contract_rs_bad", 1), ("libpath_nested_dir_bad", 1)] {
        let r = v7(n);
        assert!(r.findings.is_empty(), "{n}: {:?}", r.findings);
        assert_eq!(r.dropped.cfg_test_module_files, files, "{n}");
    }
    // `./app/root.rs`: the directory-style test module is dropped; the plain module `helper` is still analysed
    let r = v7("libpath_dot_prefix_and_submodule_bad");
    assert_eq!(r.dropped.cfg_test_module_files, 2, "{:?}", r.parse_errors);
    assert!(!r.findings.is_empty() && r.findings.iter().all(|f| f.file == "app/helper.rs"), "{:?}", r.findings);
}

/// Controls: a `mod test;` without cfg(test) is part of the crate; the default src/lib.rs and a plain module that
/// happens to be called `contract` keep their v6 behaviour.
#[test]
fn v7_lib_path_controls() {
    let r = v7("libpath_custom_test_not_cfg_ok");
    assert!(!r.findings.is_empty() && r.findings.iter().all(|f| f.file == "test.rs"), "{:?}", r.findings);
    assert_eq!(r.dropped.cfg_test_module_files, 0);
    for n in ["libpath_default_lib_ok", "libpath_regular_module_named_like_root_ok"] {
        let r = v7(n);
        assert!(r.findings.is_empty(), "{n}: {:?}", r.findings);
        assert_eq!(r.dropped.cfg_test_module_files, 1, "{n}");
    }
}
