//! Public data model: findings, report, options, rule catalogue.

use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
}

impl Severity {
    pub fn parse(s: &str) -> Option<Severity> {
        match s.to_ascii_lowercase().as_str() {
            "info" => Some(Severity::Info),
            "low" => Some(Severity::Low),
            "medium" => Some(Severity::Medium),
            "high" => Some(Severity::High),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "INFO",
            Severity::Low => "LOW",
            Severity::Medium => "MEDIUM",
            Severity::High => "HIGH",
        }
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Serialize, Clone, Debug)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    pub confidence: Confidence,
    /// Path relative to the lint target (forward slashes).
    pub file: String,
    /// 1-based; 0 for findings without a source position (wasm).
    pub line: usize,
    pub column: usize,
    /// Enclosing function / item / wasm location, when known.
    pub symbol: Option<String>,
    pub title: &'static str,
    pub message: String,
    pub suggestion: String,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub tool: &'static str,
    pub version: &'static str,
    pub target: String,
    pub files_scanned: usize,
    pub wasm_scanned: Vec<String>,
    pub parse_errors: Vec<String>,
    pub findings: Vec<Finding>,
    /// rule code -> count
    pub summary: BTreeMap<String, usize>,
}

impl Report {
    pub fn max_severity(&self) -> Option<Severity> {
        self.findings.iter().map(|f| f.severity).max()
    }
    pub fn has_rule(&self, code: &str) -> bool {
        self.findings.iter().any(|f| f.rule == code)
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Rule codes to skip, e.g. ["ME005"].
    pub allow: Vec<String>,
    /// Scan artifacts/*.wasm for float opcodes (ME003).
    pub scan_wasm: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { allow: vec![], scan_wasm: true }
    }
}

pub struct RuleInfo {
    pub code: &'static str,
    pub title: &'static str,
    pub severity: Severity,
    pub summary: &'static str,
}

pub const RULES: &[RuleInfo] = &[
    RuleInfo { code: "ME001", title: "DID address not compared with queried address", severity: Severity::High, summary: "Result of /metaearth.did.Query/Did is used without checking info.address == queried address (DID re-issue / sub-account confusion)." },
    RuleInfo { code: "ME002", title: "Stargate/gRPC path outside the ME whitelist", severity: Severity::High, summary: "Only /metaearth.did.Query/Did, /metaearth.wstaking.Query/FixedDeposit and /metaearth.wstaking.Query/Region are accepted by the chain." },
    RuleInfo { code: "ME003", title: "Floating-point risk (wasmvm 1.4.1 rejects floats)", severity: Severity::High, summary: "f32/f64, serde untagged/flatten/deserialize_any in source, or float opcodes in a .wasm artifact." },
    RuleInfo { code: "ME004", title: "MEC treated as 10^6 units", severity: Severity::Medium, summary: "MEC has 8 decimals (1 MEC = 1e8 umec); 1_000_000 near mec/umec is probably the wrong factor." },
    RuleInfo { code: "ME005", title: "Hardcoded fee below the minimum", severity: Severity::Medium, summary: "A fee constant below ~10000 umec (heuristic, low confidence)." },
];

pub fn rule_info(code: &str) -> Option<&'static RuleInfo> {
    RULES.iter().find(|r| r.code == code)
}
