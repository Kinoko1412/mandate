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
    /// Why the severity was lowered (partial mitigation), if it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mitigation: Option<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct Dropped {
    /// Test/mock-named crates whose findings were dropped (count per crate).
    pub test_crates: Vec<DroppedCrate>,
    /// Items skipped because they only exist in test builds (`#[cfg(test)]`, `#[test]`).
    pub cfg_test_items: usize,
    /// Files skipped because they belong to a `#[cfg(test)] mod x;` declaration.
    pub cfg_test_module_files: usize,
}

#[derive(Serialize, Debug)]
pub struct DroppedCrate {
    pub path: String,
    pub findings_dropped: usize,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub tool: &'static str,
    pub version: &'static str,
    pub target: String,
    pub files_scanned: usize,
    pub wasm_scanned: Vec<String>,
    pub parse_errors: Vec<String>,
    /// cargo-generate style template files that do not parse as Rust (not counted as parse errors).
    pub skipped_templates: Vec<String>,
    /// What was left out of the analysis on purpose.
    pub dropped: Dropped,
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

/// Which me-hub (chain) version the Stargate whitelist is checked against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeHub {
    /// Check both: a path valid on only one version is reported (medium) with both situations explained.
    Both,
    /// me-hub v2.0.19 and earlier (testnet is v2.0.18-8).
    V2019,
    /// me-hub v2.0.20 and later.
    V2020,
}

impl MeHub {
    /// Accepts `both`, `2.0.19`, `v2.0.18-8`, `2.0.20`, ... (anything below 2.0.20 is the old whitelist).
    pub fn parse(s: &str) -> Option<MeHub> {
        let t = s.trim().trim_start_matches(['v', 'V']);
        if t.eq_ignore_ascii_case("both") || t.is_empty() {
            return Some(MeHub::Both);
        }
        let core = t.split(['-', '+']).next()?;
        let mut it = core.split('.').map(|x| x.parse::<u32>().ok());
        let v = (it.next()??, it.next()??, it.next()??);
        Some(if v >= (2, 0, 20) { MeHub::V2020 } else { MeHub::V2019 })
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Rule codes to skip, e.g. ["ME005"].
    pub allow: Vec<String>,
    /// Scan artifacts/*.wasm for float opcodes (ME003).
    pub scan_wasm: bool,
    /// Keep findings of test/mock crates (at info level) instead of dropping them.
    pub include_test_crates: bool,
    pub me_hub: MeHub,
}

impl Default for Options {
    fn default() -> Self {
        Options { allow: vec![], scan_wasm: true, include_test_crates: false, me_hub: MeHub::Both }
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
    RuleInfo { code: "ME002", title: "Stargate/gRPC path outside the ME whitelist", severity: Severity::High, summary: "Stargate whitelist (me-hub v2.0.20 app/keepers/wasm_me_query.go): /metaearth.did.Query/Did and /metaearth.wstaking.Query/Region always; /metaearth.wstaking.Query/FixedDeposit up to v2.0.19; /metaearth.wstaking.Query/FixedDepositForSctPrompt from v2.0.20. A path valid on only one version is reported as MEDIUM unless --me-hub-version picks a version." },
    RuleInfo { code: "ME003", title: "Floating-point risk (wasmvm 1.4.1 rejects floats)", severity: Severity::High, summary: "f32/f64, serde untagged/flatten/deserialize_any in source, or float opcodes in a .wasm artifact." },
    RuleInfo { code: "ME004", title: "MEC treated as 10^6 units", severity: Severity::Medium, summary: "MEC has 8 decimals (1 MEC = 1e8 umec); 1_000_000 near mec/umec is probably the wrong factor." },
    RuleInfo { code: "ME005", title: "Hardcoded fee below the minimum", severity: Severity::Medium, summary: "A fee constant below ~10000 umec (heuristic, low confidence)." },
];

pub fn rule_info(code: &str) -> Option<&'static RuleInfo> {
    RULES.iter().find(|r| r.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn me_hub_version_parsing() {
        assert_eq!(MeHub::parse("both"), Some(MeHub::Both));
        assert_eq!(MeHub::parse("2.0.19"), Some(MeHub::V2019));
        assert_eq!(MeHub::parse("v2.0.18-8"), Some(MeHub::V2019));
        assert_eq!(MeHub::parse("2.0.20"), Some(MeHub::V2020));
        assert_eq!(MeHub::parse("v2.1.0"), Some(MeHub::V2020));
        assert_eq!(MeHub::parse("banana"), None);
    }
}
