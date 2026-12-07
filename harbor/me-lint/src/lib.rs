//! me-lint: static safety checks for CosmWasm contracts that run on Meta Earth (ME).
//!
//! Source rules use a `syn` AST; ME003 additionally scans built wasm with `wasmparser`.

mod model;
mod scan;
mod wasm;

pub use model::{Confidence, Finding, MeHub, Options, Report, RuleInfo, Severity, RULES, rule_info};
pub use wasm::{FloatHit, scan_wasm_bytes};

use scan::{Cmp, FnFacts, Operand, Scanner, collect_consts};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use syn::visit::Visit;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CrateKind {
    Contract,
    Library,
    NotCosmwasm,
}

#[derive(Clone)]
struct CrateInfo {
    kind: CrateKind,
    /// Crate name or path (inside the lint target) says test/mock: findings are downgraded to info.
    testish: bool,
    /// Depends on cw-multi-test in [dependencies] (not dev): a test harness, even if it has entry points.
    harness: bool,
    /// Crate directory relative to the lint target (for the `dropped` report).
    rel: String,
    /// Package name (normalised: `_` -> `-`).
    name: String,
    /// Normal (non-dev, non-build) dependency package names, normalised.
    deps: Vec<String>,
    /// Has cosmwasm-std but was skipped for off-chain signals (cw-orch, tokio, src/main.rs, ...).
    offchain: bool,
    /// v5: off-chain-signalled crate that a contract crate in the target depends on (name of one such contract).
    linked_from: Option<String>,
}

fn norm_crate(n: &str) -> String {
    n.trim().trim_matches('"').replace('_', "-")
}

/// Package names listed in `[dependencies]`, `[dependencies.NAME]` and `[target.'cfg(..)'.dependencies]`
/// (not dev- or build-dependencies). A `package = "x"` rename gives `x`.
fn manifest_deps(t: &str) -> Vec<String> {
    let mut out = vec![];
    let mut in_deps = false;
    let mut table_dep: Option<usize> = None;
    for raw in t.lines() {
        let ln = raw.split('#').next().unwrap_or("").trim();
        if ln.is_empty() {
            continue;
        }
        if ln.starts_with('[') {
            let sec = ln.trim_matches(|c| c == '[' || c == ']').trim();
            table_dep = None;
            in_deps = sec == "dependencies" || (sec.starts_with("target.") && sec.ends_with(".dependencies"));
            if let Some(name) = sec.strip_prefix("dependencies.") {
                out.push(norm_crate(name));
                table_dep = Some(out.len() - 1);
            }
            continue;
        }
        let package = ln.split_once("package").and_then(|(_, r)| r.trim_start().strip_prefix('=')).and_then(|r| r.trim().strip_prefix('"')).and_then(|r| r.split('"').next()).map(norm_crate);
        if let Some(k) = table_dep {
            if ln.starts_with("package") {
                if let Some(p) = package {
                    out[k] = p;
                }
            }
            continue;
        }
        if in_deps {
            if let Some((key, _)) = ln.split_once('=') {
                let key = key.trim().split('.').next().unwrap_or("").trim().trim_matches('"');
                if !key.is_empty() {
                    out.push(package.unwrap_or_else(|| norm_crate(key)));
                }
            }
        }
    }
    out
}

fn any_rs_contains(dir: &Path, needle: &str, depth: usize) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if depth < 8 && name != "target" && name != ".git" && any_rs_contains(&p, needle, depth + 1) {
                return true;
            }
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) && fs::metadata(&p).map(|m| m.len() < MAX_FILE_BYTES).unwrap_or(false) {
            if fs::read_to_string(&p).map(|t| t.contains(needle)).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

fn is_testish(words_src: &str) -> bool {
    scan::words(words_src).iter().any(|w| matches!(w.as_str(), "test" | "tests" | "testing" | "mock" | "mocks" | "testutils" | "fixtures"))
}

/// Nearest Cargo.toml at or above `dir` (not above `top`).
/// - no cosmwasm dependency: not a contract at all (skipped)
/// - cdylib AND an `entry_point` in its sources: contract
/// - off-chain signals (src/main.rs, or tokio/clap/cw-orch/reqwest/tonic/cosmrs in [dependencies]) without that: skipped
/// - anything else with cosmwasm-std: library (downgraded)
/// No manifest (loose files, fixtures) counts as contract.
fn crate_kind(dir: &Path, top: &Path, cache: &mut HashMap<PathBuf, CrateInfo>) -> CrateInfo {
    if let Some(k) = cache.get(dir) {
        return k.clone();
    }
    let k = match read_manifest(&dir.join("Cargo.toml")) {
        Some(t) if t.contains("[package]") => {
            let rel_dir = dir.strip_prefix(top).unwrap_or(dir).to_string_lossy().to_string();
            let name = t.lines().find_map(|l| l.trim().strip_prefix("name").map(|r| r.trim_start_matches([' ', '=', '"']).trim_end_matches('"').to_string())).unwrap_or_default();
            let testish = is_testish(&name) || is_testish(&rel_dir);
            let has_cw = t.contains("cosmwasm-std") || t.contains("cosmwasm_std") || t.contains("cw-storage");
            let mut offchain_skip = false;
            let kind = if !has_cw {
                CrateKind::NotCosmwasm
            } else if t.contains("cdylib") && any_rs_contains(dir, "entry_point", 0) {
                CrateKind::Contract
            } else {
                let deps = t.split("[dev-dependencies]").next().unwrap_or(&t);
                let offchain = dir.join("src/main.rs").exists()
                    || ["tokio", "clap", "cw-orch", "cw_orch", "reqwest", "tonic", "cosmrs"]
                        .iter()
                        .any(|d| deps.lines().any(|ln| (ln.starts_with(&format!("{d} ")) || ln.starts_with(&format!("{d}=")) || ln.starts_with(&format!("{d}."))) && !ln.contains("optional")));
                offchain_skip = offchain;
                if offchain { CrateKind::NotCosmwasm } else { CrateKind::Library }
            };
            let harness = t.split("[dev-dependencies]").next().map(|d| d.contains("cw-multi-test") || d.contains("cw_multi_test")).unwrap_or(false);
            CrateInfo { kind, testish, harness, rel: rel_dir.replace('\\', "/"), name: norm_crate(&name), deps: manifest_deps(&t), offchain: offchain_skip, linked_from: None }
        }
        _ => match dir.parent() {
            Some(par) if dir != top && par.starts_with(top) => crate_kind(par, top, cache),
            _ => CrateInfo { kind: CrateKind::Contract, testish: false, harness: false, rel: String::new(), name: String::new(), deps: vec![], offchain: false, linked_from: None },
        },
    };
    cache.insert(dir.to_path_buf(), k.clone());
    k
}

fn has_placeholder_outside_strings(src: &str) -> bool {
    let mut out = String::with_capacity(src.len());
    let (mut in_str, mut esc) = (false, false);
    for ch in src.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else {
            out.push(ch);
        }
    }
    out.contains("{{") || out.contains("{%")
}

/// A file that failed to parse is a cargo-generate style template when a `cargo-generate.toml` sits in one of its
/// ancestor directories (inside the target) or it has `{{..}}` / `{% .. %}` placeholders outside string literals.
fn is_template(p: &Path, top: &Path, src: &str) -> bool {
    let base = if top.is_file() { top.parent().unwrap_or(top) } else { top };
    let mut d = p.parent();
    while let Some(dir) = d {
        if dir.join("cargo-generate.toml").exists() {
            return true;
        }
        if dir == base {
            break;
        }
        d = dir.parent();
    }
    has_placeholder_outside_strings(src)
}

const MAX_FILES: usize = 2000;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const SKIP_DIRS: [&str; 12] = ["target", ".git", "node_modules", "tests", "benches", "testing", "test-suite", "test_suite", "test-helpers", "test_helpers", "e2e", "ci"];

/// Remove `.` and resolve `..` textually (no filesystem access, no symlinks).
fn lexical_clean(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `path = "..."` values of `[lib]`, `[[bin]]`, `[[example]]`, `[[test]]` and `[[bench]]` tables.
fn manifest_target_paths(t: &str) -> Vec<String> {
    let mut out = vec![];
    let mut in_target = false;
    for raw in t.lines() {
        let ln = raw.split('#').next().unwrap_or("").trim();
        if ln.starts_with('[') {
            let sec = ln.trim_matches(|c| c == '[' || c == ']').trim();
            in_target = matches!(sec, "lib" | "bin" | "example" | "test" | "bench");
            continue;
        }
        if in_target {
            if let Some((k, v)) = ln.split_once('=') {
                if k.trim() == "path" {
                    let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
                    if !v.is_empty() {
                        out.push(v.to_string());
                    }
                }
            }
        }
    }
    out
}

/// Crate root files of the package whose manifest is nearest to `dir` (not above `top`): the paths named in the
/// manifest, the defaults src/lib.rs and src/main.rs, and src/bin/*.rs. Empty when there is no manifest.
fn crate_root_files(dir: &Path, top: &Path, cache: &mut HashMap<PathBuf, HashSet<PathBuf>>) -> HashSet<PathBuf> {
    let mut cur = dir;
    loop {
        if let Some(r) = cache.get(cur) {
            return r.clone();
        }
        if let Some(t) = read_manifest(&cur.join("Cargo.toml")) {
            if t.contains("[package]") {
                let mut roots: HashSet<PathBuf> = HashSet::new();
                roots.insert(lexical_clean(&cur.join("src/lib.rs")));
                roots.insert(lexical_clean(&cur.join("src/main.rs")));
                for p in manifest_target_paths(&t) {
                    roots.insert(lexical_clean(&cur.join(p.replace('\\', "/"))));
                }
                if let Ok(rd) = fs::read_dir(cur.join("src/bin")) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.extension().map(|x| x == "rs").unwrap_or(false) {
                            roots.insert(lexical_clean(&p));
                        }
                    }
                }
                cache.insert(cur.to_path_buf(), roots.clone());
                return roots;
            }
        }
        match cur.parent() {
            Some(par) if cur != top && par.starts_with(top) => cur = par,
            _ => return HashSet::new(),
        }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    let base = if root.is_file() { root.parent().unwrap_or(root) } else { root };
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn walk(dir: &Path, rs: &mut Vec<PathBuf>, wasm: &mut Vec<PathBuf>, depth: usize) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let ft = e.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            continue; // never follow links out of the target
        }
        if ft.is_dir() {
            if depth < 12 && !SKIP_DIRS.contains(&name.as_str()) {
                if name == "artifacts" {
                    for w in fs::read_dir(&p).map_err(|e| e.to_string())?.flatten() {
                        // regular files only: a symlink (or device/FIFO) here could point outside the target
                        let regular = w.file_type().map(|t| t.is_file()).unwrap_or(false);
                        if regular && w.path().extension().map(|x| x == "wasm").unwrap_or(false) {
                            wasm.push(w.path());
                        }
                    }
                }
                walk(&p, rs, wasm, depth + 1)?;
            }
        } else if ft.is_file() && p.extension().map(|x| x == "rs").unwrap_or(false) {
            rs.push(p);
        }
    }
    Ok(())
}

/// A crate manifest, only when it is a regular file (not a symlink) of sane size.
fn read_manifest(p: &Path) -> Option<String> {
    if !fs::symlink_metadata(p).map(|m| m.file_type().is_file()).unwrap_or(false) {
        return None;
    }
    read_capped(p, MAX_FILE_BYTES).ok().flatten().and_then(|b| String::from_utf8(b).ok())
}

/// Read at most `max` bytes; None when the file is larger (devices and /proc files report a size of 0, so the
/// metadata length alone is not a bound).
fn read_capped(p: &Path, max: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    let mut buf = vec![];
    fs::File::open(p)?.take(max + 1).read_to_end(&mut buf)?;
    Ok(if buf.len() as u64 > max { None } else { Some(buf) })
}

/// Lint a contract crate directory, a workspace directory, a single `.rs` file or a `.wasm` file.
pub fn lint_path(target: &Path, opts: &Options) -> Result<Report, String> {
    let meta = fs::metadata(target).map_err(|e| format!("{}: {e}", target.display()))?;
    if !meta.is_dir() && !meta.is_file() {
        return Err(format!("{}: not a regular file or directory", target.display()));
    }
    let (mut rs, mut wasm_files) = (vec![], vec![]);
    if meta.is_dir() {
        walk(target, &mut rs, &mut wasm_files, 0)?;
    } else if target.extension().map(|x| x == "wasm").unwrap_or(false) {
        wasm_files.push(target.to_path_buf());
    } else {
        rs.push(target.to_path_buf());
    }
    if rs.len() > MAX_FILES {
        return Err(format!("too many source files ({} > {MAX_FILES})", rs.len()));
    }

    let mut parse_errors = vec![];
    let mut skipped_templates: Vec<String> = vec![];
    let mut parsed: Vec<(String, PathBuf, syn::File)> = vec![];
    for p in &rs {
        if fs::metadata(p).map(|m| m.len() > MAX_FILE_BYTES).unwrap_or(true) {
            parse_errors.push(format!("{}: skipped (unreadable or larger than {MAX_FILE_BYTES} bytes)", rel(target, p)));
            continue;
        }
        let src = match read_capped(p, MAX_FILE_BYTES).map_err(|e| format!("{}: {e}", p.display()))? {
            Some(b) => String::from_utf8(b).map_err(|e| format!("{}: {e}", p.display()))?,
            None => {
                parse_errors.push(format!("{}: skipped (unreadable or larger than {MAX_FILE_BYTES} bytes)", rel(target, p)));
                continue;
            }
        };
        match syn::parse_file(&src) {
            Ok(f) => parsed.push((rel(target, p), p.clone(), f)),
            Err(e) => {
                if is_template(p, target, &src) {
                    skipped_templates.push(rel(target, p));
                } else {
                    parse_errors.push(format!("{}: {e}", rel(target, p)));
                }
            }
        }
    }

    // Drop modules declared as `#[cfg(test)] mod x;` (their files are never compiled into the contract).
    let mut test_files: HashSet<PathBuf> = HashSet::new();
    let mut test_dirs: Vec<PathBuf> = vec![];
    let top_dir = if meta.is_dir() { target.to_path_buf() } else { target.parent().unwrap_or(Path::new(".")).to_path_buf() };
    let mut roots_cache: HashMap<PathBuf, HashSet<PathBuf>> = HashMap::new();
    for (_, p, f) in &parsed {
        let dir = p.parent().unwrap_or(Path::new("."));
        let stem = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        // v7: a crate root file (`[lib] path`, `[[bin]] path`, src/bin/*.rs, src/lib.rs, src/main.rs) resolves `mod x;` next
        // to itself, whatever its name; any other `foo.rs` resolves it in `foo/`.
        let is_root = crate_root_files(dir, &top_dir, &mut roots_cache).contains(&lexical_clean(p));
        let base = if is_root || matches!(stem.as_str(), "lib" | "main" | "mod") { dir.to_path_buf() } else { dir.join(&stem) };
        for it in &f.items {
            if let syn::Item::Mod(m) = it {
                if m.content.is_none() && scan::attrs_are_test(&m.attrs) {
                    let n = m.ident.to_string();
                    test_files.insert(base.join(format!("{n}.rs")));
                    test_files.insert(base.join(&n).join("mod.rs"));
                    test_dirs.push(base.join(&n));
                }
            }
        }
    }
    let mut excluded_test_modules = 0usize;
    parsed.retain(|(_, p, _)| {
        let gone = test_files.contains(p) || test_dirs.iter().any(|d| p.starts_with(d));
        excluded_test_modules += gone as usize;
        !gone
    });

    // Classify each file by its crate manifest: contract (cdylib), library, or not CosmWasm at all (skipped).
    let mut kinds: HashMap<String, CrateInfo> = HashMap::new();
    let mut cache: HashMap<PathBuf, CrateInfo> = HashMap::new();
    let top = if meta.is_dir() { target.to_path_buf() } else { target.parent().unwrap_or(Path::new(".")).to_path_buf() };
    let mut not_cosmwasm = 0usize;
    let file_kinds: Vec<CrateInfo> = parsed.iter().map(|(_, p, _)| crate_kind(p.parent().unwrap_or(Path::new(".")), &top, &mut cache)).collect();
    // v5: a crate skipped for off-chain signals (cw-orch etc.) is still linked into the wasm when a contract crate in
    // the target depends on it, directly or through other crates of the target (normal dependencies only).
    let linked = linked_offchain(&file_kinds);
    let mut file_kinds = file_kinds.into_iter();
    parsed.retain(|(name, _, _)| {
        let mut k = file_kinds.next().expect("one kind per parsed file");
        if k.kind == CrateKind::NotCosmwasm && k.offchain {
            if let Some(c) = linked.get(&k.name) {
                k.kind = CrateKind::Library;
                k.linked_from = Some(c.clone());
            }
        }
        if k.kind == CrateKind::NotCosmwasm {
            not_cosmwasm += 1;
            return false;
        }
        kinds.insert(name.clone(), k);
        true
    });
    if excluded_test_modules + not_cosmwasm > 0 {
        parse_errors.push(format!("note: {excluded_test_modules} file(s) in #[cfg(test)] modules and {not_cosmwasm} file(s) of non-CosmWasm crates were not analysed"));
    }

    let mut consts = HashMap::new();
    for (_, _, f) in &parsed {
        collect_consts(f, &mut consts);
    }
    let mut bool_named: HashMap<String, Option<bool>> = HashMap::new();
    for (_, _, f) in &parsed {
        scan::collect_bool_consts(f, &mut bool_named);
    }
    let bool_consts: HashMap<String, bool> = bool_named.into_iter().filter_map(|(k, v)| v.map(|b| (k, b))).collect();
    // v6: crates (by manifest dir) that pack gRPC queries for another chain
    let packer_crates: HashSet<String> = parsed.iter().filter(|(_, _, f)| scan::file_packs_remote_queries(f)).filter_map(|(n, _, _)| kinds.get(n).map(|k| k.rel.clone())).collect();

    let mut cfg_test_items = 0usize;
    let mut findings: Vec<Finding> = vec![];
    let mut facts: Vec<FnFacts> = vec![];
    for (name, _, f) in &parsed {
        let mut sc = Scanner::new(name, &consts, scan::file_mentions_mec(f), opts.me_hub);
        sc.bool_consts = bool_consts.clone();
        sc.remote_packer = kinds.get(name).map(|k| packer_crates.contains(&k.rel)).unwrap_or(false);
        sc.visit_file(f);
        let info = kinds.get(name).cloned().unwrap_or(CrateInfo { kind: CrateKind::Contract, testish: false, harness: false, rel: String::new(), name: String::new(), deps: vec![], offchain: false, linked_from: None });
        let lib = info.kind == CrateKind::Library;
        for mut fi in std::mem::take(&mut sc.out) {
            if lib && fi.rule != "ME001" {
                // Library crates only matter if linked into a contract wasm: drop weak guesses, downgrade the rest.
                if fi.confidence == Confidence::Low && (fi.rule == "ME002" || fi.rule == "ME003") {
                    continue;
                }
                fi.severity = match fi.severity {
                    Severity::High => Severity::Medium,
                    Severity::Medium => Severity::Low,
                    _ => Severity::Info,
                };
                fi.confidence = Confidence::Low;
                if let Some(c) = &info.linked_from {
                    fi.message.push_str(&format!(" [crate has off-chain signals (e.g. cw-orch) but contract crate `{c}` depends on it, so it is linked into that wasm]"));
                }
                fi.message.push_str(" [library crate: only matters if it is linked into a contract wasm]");
            }
            findings.push(fi);
        }
        cfg_test_items += sc.cfg_dropped;
        facts.append(&mut sc.facts);
    }
    for f in facts.iter_mut() {
        derive_compares(f);
    }
    findings.extend(me001(&facts));

    // Test/mock crates: dropped (counted in `dropped`), unless the crate is a real contract (cdylib + entry_point)
    // or --include-test-crates is set, in which case non-ME001 findings are kept at info level.
    let mut dropped_by_crate: BTreeMap<String, usize> = BTreeMap::new();
    let mut kept: Vec<Finding> = Vec::with_capacity(findings.len());
    for mut fi in findings {
        let info = kinds.get(&fi.file).cloned();
        match info {
            Some(ci) if ci.testish => {
                if (ci.kind == CrateKind::Contract && !ci.harness) || opts.include_test_crates {
                    if fi.rule != "ME001" {
                        fi.severity = Severity::Info;
                        fi.confidence = Confidence::Low;
                        fi.message.push_str(" [test/mock-named crate]");
                    }
                    if ci.kind == CrateKind::Contract && !ci.harness {
                        *dropped_by_crate.entry(format!("{} (kept at info: has entry_point)", ci.rel)).or_insert(0) += 0;
                    }
                    kept.push(fi);
                } else {
                    *dropped_by_crate.entry(ci.rel.clone()).or_insert(0) += 1;
                }
            }
            _ => kept.push(fi),
        }
    }
    let mut findings = kept;

    let mut wasm_scanned = vec![];
    if opts.scan_wasm {
        for w in &wasm_files {
            let name = rel(target, w);
            if fs::metadata(w).map(|m| m.len() > 64 * 1024 * 1024).unwrap_or(true) {
                parse_errors.push(format!("{name}: skipped (unreadable or larger than 64 MiB)"));
                continue;
            }
            let Some(bytes) = read_capped(w, 64 * 1024 * 1024).map_err(|e| format!("{name}: {e}"))? else {
                parse_errors.push(format!("{name}: skipped (unreadable or larger than 64 MiB)"));
                continue;
            };
            wasm_scanned.push(name.clone());
            match scan_wasm_bytes(&bytes) {
                Ok(Some(h)) => findings.push(Finding {
                    rule: "ME003",
                    severity: Severity::High,
                    confidence: Confidence::High,
                    file: name,
                    line: 0,
                    column: 0,
                    symbol: Some(format!("code body #{}", h.first_body)),
                    title: "Floating-point risk (wasmvm 1.4.1 rejects floats)",
                    message: format!("wasm contains {} float operator(s), first `{}` in code body #{}. ME runs wasmvm 1.4.1 (CosmWasm < 1.5), which rejects floats at store time, although a recent cosmwasm-check reports this wasm as valid.", h.count, h.first_op, h.first_body),
                    suggestion: "Remove f32/f64 and serde untagged/flatten/deserialize_any from the contract, rebuild with cosmwasm/optimizer, and re-run me-lint on artifacts/.".into(),
                    mitigation: None,
                }),
                Ok(None) => {}
                Err(e) => parse_errors.push(format!("{name}: wasm parse error: {e}")),
            }
        }
    }

    findings.retain(|f| !opts.allow.iter().any(|a| a.eq_ignore_ascii_case(f.rule)));
    findings.sort_by(|a, b| (a.file.as_str(), a.line, a.column, a.rule).cmp(&(b.file.as_str(), b.line, b.column, b.rule)));
    findings.dedup_by(|a, b| a.rule == b.rule && a.file == b.file && a.line == b.line && a.column == b.column && a.message == b.message);
    findings.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| (a.file.as_str(), a.line).cmp(&(b.file.as_str(), b.line))));

    let mut summary = BTreeMap::new();
    for f in &findings {
        *summary.entry(f.rule.to_string()).or_insert(0usize) += 1;
    }
    Ok(Report {
        tool: "me-lint",
        version: env!("CARGO_PKG_VERSION"),
        target: target.to_string_lossy().replace('\\', "/"),
        files_scanned: parsed.len(),
        wasm_scanned,
        parse_errors,
        skipped_templates,
        dropped: model::Dropped { test_crates: dropped_by_crate.into_iter().map(|(path, findings_dropped)| model::DroppedCrate { path, findings_dropped }).collect(), cfg_test_items, cfg_test_module_files: excluded_test_modules },
        findings,
        summary,
    })
}

/// Off-chain-signalled crates (by package name) reachable from a contract crate through normal dependencies of crates
/// inside the target, mapped to the name of one contract that reaches them.
fn linked_offchain(kinds: &[CrateInfo]) -> HashMap<String, String> {
    let mut by_name: HashMap<&str, &CrateInfo> = HashMap::new();
    for k in kinds {
        if !k.name.is_empty() {
            by_name.entry(k.name.as_str()).or_insert(k);
        }
    }
    let mut out: HashMap<String, String> = HashMap::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for root in kinds.iter().filter(|k| k.kind == CrateKind::Contract && !k.name.is_empty()) {
        if !seen.insert(root.name.as_str()) {
            continue;
        }
        let mut stack: Vec<&str> = root.deps.iter().map(|d| d.as_str()).collect();
        let mut visited: HashSet<&str> = HashSet::new();
        while let Some(n) = stack.pop() {
            if !visited.insert(n) {
                continue;
            }
            let Some(k) = by_name.get(n) else { continue };
            if k.kind == CrateKind::NotCosmwasm && !k.offchain {
                continue; // plain Rust crate without cosmwasm-std: still skipped, do not walk through it
            }
            if k.offchain {
                out.entry(k.name.clone()).or_insert_with(|| root.name.clone());
            }
            stack.extend(k.deps.iter().map(|d| d.as_str()));
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Reach {
    Gate,
    Display,
}

/// Entry points are roots; edges into them are ignored (`.query()` method calls must not point at `fn query`).
fn entry_kind(f: &FnFacts, attr_mode: bool) -> Option<Reach> {
    if attr_mode && !f.entry_attr {
        return None;
    }
    match f.name.as_str() {
        "execute" | "instantiate" | "migrate" | "sudo" | "reply" => Some(Reach::Gate),
        "query" => Some(Reach::Display),
        _ => None,
    }
}

/// Which entry-point kinds reach each function name via the by-name call graph.
fn reachability(facts: &[FnFacts]) -> (HashSet<String>, HashSet<String>, bool) {
    let attr_mode = facts.iter().any(|f| f.entry_attr && entry_kind(f, false).is_some());
    let entries: Vec<(&FnFacts, Reach)> = facts.iter().filter_map(|f| entry_kind(f, attr_mode).map(|k| (f, k))).collect();
    let mut by_name: HashMap<&str, Vec<&FnFacts>> = HashMap::new();
    for f in facts {
        by_name.entry(f.name.as_str()).or_default().push(f);
    }
    let entry_names: HashSet<&str> = entries.iter().map(|(f, _)| f.name.as_str()).collect();
    let (mut gate, mut display) = (HashSet::new(), HashSet::new());
    for (root, kind) in &entries {
        let seen = if *kind == Reach::Gate { &mut gate } else { &mut display };
        let mut stack = vec![root.name.clone()];
        while let Some(n) = stack.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            for f in by_name.get(n.as_str()).into_iter().flatten() {
                for c in &f.calls {
                    if by_name.contains_key(c.name.as_str()) && !entry_names.contains(c.name.as_str()) {
                        stack.push(c.name.clone());
                    }
                }
            }
        }
    }
    (gate, display, !entries.is_empty())
}

/// Taint closure of a binding inside one function: names that hold (a part of) the DID record obtained at `start`,
/// and names that hold an address copied out of it.
/// A function that queries the DID record itself (raw query, typed response) and compares an address taken from a
/// *local* record variable (`let returned = info.address..; if returned != queried`) verifies it. v3 only saw a literal
/// `.address` inside the comparison. Message/parameter fields are not locals, so `from.address == to.address` does not count.
fn derive_compares(f: &mut FnFacts) {
    if !f.mentions_did_path || f.compares_address {
        return;
    }
    let locals: HashSet<String> = f.binds.iter().flat_map(|b| b.vars.iter().cloned()).collect();
    let is_local_root = |r: &String| locals.contains(r) && r != "env" && r != "_env";
    let mut ad: HashSet<String> = HashSet::new();
    loop {
        let mut grew = false;
        for b in &f.binds {
            let seeds = b.addr_roots.iter().any(is_local_root) || b.mentions.iter().any(|m| ad.contains(m)) || b.vars.iter().any(|v| ad.contains(v));
            if seeds || !b.addr_vars.is_empty() {
                for v in b.vars.iter().chain(b.addr_vars.iter()) {
                    grew |= ad.insert(v.clone());
                }
            }
        }
        if !grew {
            break;
        }
    }
    let side = |o: &Operand| o.addr_roots.iter().any(is_local_root) || o.bare.as_ref().map(|x| ad.contains(x)).unwrap_or(false);
    let ok = f.cmps.iter().any(|Cmp { a, b }| (side(a) && !b.is_lit) || (side(b) && !a.is_lit));
    if ok {
        f.compares_address = true;
    }
}

fn taint(f: &FnFacts, start: usize) -> (HashSet<String>, HashSet<String>) {
    let mut t: HashSet<String> = f.binds[start].vars.iter().cloned().collect();
    let mut ad: HashSet<String> = f.binds[start].addr_vars.iter().cloned().collect();
    loop {
        let mut grew = false;
        for (i, b) in f.binds.iter().enumerate() {
            if i == start {
                continue;
            }
            if b.mentions.iter().any(|m| t.contains(m)) {
                for v in &b.vars {
                    grew |= t.insert(v.clone());
                }
                for v in &b.addr_vars {
                    grew |= ad.insert(v.clone());
                }
                if b.addr_roots.iter().any(|r| t.contains(r)) {
                    for v in &b.vars {
                        grew |= ad.insert(v.clone());
                    }
                }
            }
        }
        if !grew {
            break;
        }
    }
    (t, ad)
}

fn side_is_record_address(o: &Operand, t: &HashSet<String>, ad: &HashSet<String>) -> bool {
    o.addr_roots.iter().any(|r| t.contains(r)) || o.bare.as_ref().map(|b| ad.contains(b)).unwrap_or(false)
}

fn other_side_ok(o: &Operand, t: &HashSet<String>) -> bool {
    !o.is_lit && !o.idents.iter().any(|i| t.contains(i)) && !o.addr_roots.iter().any(|r| t.contains(r))
}

/// Is the DID record bound at `bind` compared (`.address` of the record against a non-literal that is not the
/// record itself) anywhere in the function?
fn bind_verified(f: &FnFacts, bind: usize) -> bool {
    let (t, ad) = taint(f, bind);
    f.cmps.iter().any(|Cmp { a, b }| (side_is_record_address(a, &t, &ad) && other_side_ok(b, &t)) || (side_is_record_address(b, &t, &ad) && other_side_ok(a, &t)))
}

/// ME001: a function that queries /metaearth.did.Query/Did is a "wrapper". A wrapper that never compares a
/// `.address` field is unsafe, and every caller that does not compare either is reported at the call site.
/// Severity follows the call path: reachable from execute/instantiate/migrate/sudo/reply = approval gate (high);
/// only reachable from query = display only (medium); unknown = high with lower confidence.
fn me001(facts: &[FnFacts]) -> Vec<Finding> {
    let (gate, display, have_entries) = reachability(facts);
    let unsafe_wrappers: HashSet<&str> = facts.iter().filter(|f| f.mentions_did_path && !f.compares_address).map(|f| f.name.as_str()).collect();
    // A function that compares an `.address` and takes the wrapper's return type as a parameter is a "verifier":
    // callers that hand the record to it count as verified.
    const STD: [&str; 14] = ["Result", "StdResult", "Option", "Vec", "String", "Box", "Addr", "Binary", "Response", "Self", "bool", "Deps", "DepsMut", "QuerierWrapper"];
    let wrapper_ret: HashSet<&str> = facts.iter().filter(|f| unsafe_wrappers.contains(f.name.as_str())).flat_map(|f| f.ret_idents.iter().map(|s| s.as_str())).filter(|s| !STD.contains(s)).collect();
    let verifiers: HashSet<&str> = facts
        .iter()
        .filter(|f| f.compares_address && !f.mentions_did_path && f.param_idents.iter().any(|p| wrapper_ret.contains(p.as_str())))
        .map(|f| f.name.as_str())
        .collect();
    let mut out = vec![];
    let mut called: HashSet<&str> = HashSet::new();
    for f in facts {
        let calls_verifier = f.calls.iter().any(|c| verifiers.contains(c.name.as_str()));
        for c in &f.calls {
            if unsafe_wrappers.contains(c.name.as_str()) && c.name != f.name {
                called.insert(c.name.as_str());
                // Traced call (value bound to a variable): the record must be compared. Untraceable call (inline use):
                // fall back to the function-level "some .address comparison exists" flag.
                let verified = calls_verifier || if c.binds.is_empty() { f.compares_address } else { c.binds.iter().any(|b| bind_verified(f, *b)) };
                if !verified {
                    let (severity, confidence, role) = if gate.contains(&f.name) {
                        (Severity::High, Confidence::High, "APPROVAL GATE: reachable from an execute/instantiate/migrate/sudo/reply entry point, so a wrong record can let a payment or state change through.")
                    } else if display.contains(&f.name) {
                        (Severity::Medium, Confidence::High, "DISPLAY ONLY: reachable only from a query entry point, so the damage is a wrongly displayed ME ID status, not an approved action.")
                    } else {
                        (Severity::High, if have_entries { Confidence::Medium } else { Confidence::Low }, "UNKNOWN PATH: could not trace this function to an entry point, assuming it can gate an action.")
                    };
                    out.push(Finding {
                        rule: "ME001",
                        severity,
                        confidence,
                        file: f.file.clone(),
                        line: c.line,
                        column: c.col,
                        symbol: Some(f.name.clone()),
                        title: "DID address not compared with queried address",
                        message: format!("`{}` uses the result of the DID query `{}` (/metaearth.did.Query/Did) without comparing `info.address` to the address it queried. If the DID was re-issued, the record returned for address A can belong to address B, so ACTIVE / KYC data is read from the wrong account. {role}", f.name, c.name),
                        suggestion: format!("After the query add `if info.address != <queried address> {{ return Err(...) }}` (compare the same string you passed in), or make `{}` return an error itself when they differ (one fix covers every call site). Note sub-accounts are not found by the Did query, so reject them explicitly.", c.name),
                        mitigation: None,
                    });
                }
            }
        }
    }
    for f in facts {
        if f.mentions_did_path && !f.compares_address && !called.contains(f.name.as_str()) {
            out.push(Finding {
                rule: "ME001",
                severity: if gate.contains(&f.name) { Severity::High } else { Severity::Medium },
                confidence: Confidence::Medium,
                file: f.file.clone(),
                line: f.line,
                column: f.col,
                symbol: Some(f.name.clone()),
                title: "DID address not compared with queried address",
                message: format!("`{}` queries /metaearth.did.Query/Did and returns the record without comparing `info.address` to the queried address, and no caller in this crate compares either.", f.name),
                suggestion: "Compare the returned `address` with the queried address inside this function and return an error on mismatch.".into(),
                mitigation: None,
            });
        }
    }
    out
}

/// Plain-text rendering.
pub fn format_human(r: &Report) -> String {
    let mut s = format!("me-lint {}  target: {}\nscanned {} source file(s), {} wasm file(s)\n", r.version, r.target, r.files_scanned, r.wasm_scanned.len());
    for e in &r.parse_errors {
        s.push_str(&format!("warning: {e}\n"));
    }
    if r.findings.is_empty() {
        s.push_str("\nno findings\n");
        return s;
    }
    for f in &r.findings {
        let loc = if f.line == 0 { f.file.clone() } else { format!("{}:{}:{}", f.file, f.line, f.column) };
        let sym = f.symbol.as_deref().map(|x| format!(" ({x})")).unwrap_or_default();
        s.push_str(&format!("\n[{}] {} {}{}\n  {} [confidence: {:?}]\n  {}\n  fix: {}\n", f.severity.label(), f.rule, loc, sym, f.title, f.confidence, f.message, f.suggestion));
    }
    let parts: Vec<String> = r.summary.iter().map(|(k, v)| format!("{k} x{v}")).collect();
    s.push_str(&format!("\n{} finding(s): {}\n", r.findings.len(), parts.join(", ")));
    s
}
