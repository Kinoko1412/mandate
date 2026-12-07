//! me-lint: static safety checks for CosmWasm contracts that run on Meta Earth (ME).
//!
//! Source rules use a `syn` AST; ME003 additionally scans built wasm with `wasmparser`.

mod model;
mod scan;
mod wasm;

pub use model::{Confidence, Finding, Options, Report, RuleInfo, Severity, RULES, rule_info};
pub use wasm::{FloatHit, scan_wasm_bytes};

use scan::{FnFacts, Scanner, collect_consts};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use syn::visit::Visit;

const MAX_FILES: usize = 2000;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const SKIP_DIRS: [&str; 5] = ["target", ".git", "node_modules", "tests", "benches"];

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
                        if w.path().extension().map(|x| x == "wasm").unwrap_or(false) {
                            wasm.push(w.path());
                        }
                    }
                }
                walk(&p, rs, wasm, depth + 1)?;
            }
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            rs.push(p);
        }
    }
    Ok(())
}

/// Lint a contract crate directory, a workspace directory, a single `.rs` file or a `.wasm` file.
pub fn lint_path(target: &Path, opts: &Options) -> Result<Report, String> {
    let meta = fs::metadata(target).map_err(|e| format!("{}: {e}", target.display()))?;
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
    let mut parsed: Vec<(String, syn::File)> = vec![];
    for p in &rs {
        if fs::metadata(p).map(|m| m.len() > MAX_FILE_BYTES).unwrap_or(true) {
            parse_errors.push(format!("{}: skipped (unreadable or larger than {MAX_FILE_BYTES} bytes)", rel(target, p)));
            continue;
        }
        let src = fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        match syn::parse_file(&src) {
            Ok(f) => parsed.push((rel(target, p), f)),
            Err(e) => parse_errors.push(format!("{}: {e}", rel(target, p))),
        }
    }

    let mut consts = HashMap::new();
    for (_, f) in &parsed {
        collect_consts(f, &mut consts);
    }

    let mut findings: Vec<Finding> = vec![];
    let mut facts: Vec<FnFacts> = vec![];
    for (name, f) in &parsed {
        let mut sc = Scanner::new(name, &consts);
        sc.visit_file(f);
        findings.append(&mut sc.out);
        facts.append(&mut sc.facts);
    }
    findings.extend(me001(&facts));

    let mut wasm_scanned = vec![];
    if opts.scan_wasm {
        for w in &wasm_files {
            let name = rel(target, w);
            if fs::metadata(w).map(|m| m.len() > 64 * 1024 * 1024).unwrap_or(true) {
                parse_errors.push(format!("{name}: skipped (unreadable or larger than 64 MiB)"));
                continue;
            }
            let bytes = fs::read(w).map_err(|e| format!("{name}: {e}"))?;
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
        findings,
        summary,
    })
}

/// ME001: a function that queries /metaearth.did.Query/Did is a "wrapper". A wrapper that never compares a
/// `.address` field is unsafe, and every caller that does not compare either is reported at the call site.
fn me001(facts: &[FnFacts]) -> Vec<Finding> {
    let unsafe_wrappers: HashSet<&str> = facts.iter().filter(|f| f.mentions_did_path && !f.compares_address).map(|f| f.name.as_str()).collect();
    let mut out = vec![];
    let mut called: HashSet<&str> = HashSet::new();
    for f in facts {
        for c in &f.calls {
            if unsafe_wrappers.contains(c.name.as_str()) && c.name != f.name {
                called.insert(c.name.as_str());
                if !f.compares_address {
                    out.push(Finding {
                        rule: "ME001",
                        severity: Severity::High,
                        confidence: Confidence::High,
                        file: f.file.clone(),
                        line: c.line,
                        column: c.col,
                        symbol: Some(f.name.clone()),
                        title: "DID address not compared with queried address",
                        message: format!("`{}` uses the result of the DID query `{}` (/metaearth.did.Query/Did) without comparing `info.address` to the address it queried. If the DID was re-issued, the record returned for address A can belong to address B (or to a different owner), so ACTIVE / KYC checks pass for the wrong account.", f.name, c.name),
                        suggestion: format!("After the query add `if info.address != <queried address> {{ return Err(...) }}` (compare the same string you passed in), or make `{}` return an error itself when they differ. Note sub-accounts are not found by the Did query, so reject them explicitly.", c.name),
                    });
                }
            }
        }
    }
    for f in facts {
        if f.mentions_did_path && !f.compares_address && !called.contains(f.name.as_str()) {
            out.push(Finding {
                rule: "ME001",
                severity: Severity::Medium,
                confidence: Confidence::Medium,
                file: f.file.clone(),
                line: f.line,
                column: f.col,
                symbol: Some(f.name.clone()),
                title: "DID address not compared with queried address",
                message: format!("`{}` queries /metaearth.did.Query/Did and returns the record without comparing `info.address` to the queried address, and no caller in this crate compares either.", f.name),
                suggestion: "Compare the returned `address` with the queried address inside this function and return an error on mismatch.".into(),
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
