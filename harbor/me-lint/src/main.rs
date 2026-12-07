use me_lint::{Options, Severity, format_human, lint_path, RULES};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: me-lint [--format human|json] [--fail-on info|low|medium|high|none] [--allow ME005,..] [--no-wasm] [--include-test-crates] [--me-hub-version both|2.0.19|2.0.20] <path>\n       me-lint --list-rules\nexit: 0 clean (or below --fail-on), 1 findings at/above --fail-on (default high), 2 usage or I/O error";

fn main() -> ExitCode {
    let mut format = "human".to_string();
    let mut fail_on = Some(Severity::High);
    let mut opts = Options::default();
    let mut path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--format" => format = args.next().unwrap_or_default(),
            "--fail-on" => {
                let v = args.next().unwrap_or_default();
                fail_on = if v == "none" { None } else { match Severity::parse(&v) { Some(s) => Some(s), None => { eprintln!("{USAGE}"); return ExitCode::from(2); } } };
            }
            "--allow" => opts.allow.extend(args.next().unwrap_or_default().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty())),
            "--no-wasm" => opts.scan_wasm = false,
            "--include-test-crates" => opts.include_test_crates = true,
            "--me-hub-version" => {
                let v = args.next().unwrap_or_default();
                match me_lint::MeHub::parse(&v) {
                    Some(h) => opts.me_hub = h,
                    None => {
                        eprintln!("{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            "--list-rules" => {
                for r in RULES {
                    println!("{}  {:<6}  {}\n       {}", r.code, r.severity.label(), r.title, r.summary);
                }
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with("--") => {
                eprintln!("unknown option {a}\n{USAGE}");
                return ExitCode::from(2);
            }
            _ => path = Some(PathBuf::from(a)),
        }
    }
    let Some(path) = path else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if format != "human" && format != "json" {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let report = match lint_path(&path, &opts) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("me-lint: {e}");
            return ExitCode::from(2);
        }
    };
    if format == "json" {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        print!("{}", format_human(&report));
    }
    match (fail_on, report.max_severity()) {
        (Some(t), Some(m)) if m >= t => ExitCode::from(1),
        _ => ExitCode::SUCCESS,
    }
}
