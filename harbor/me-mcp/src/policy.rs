//! Safety policy for the MCP send tool: testnet-only and a hard amount cap.

pub const ALLOWED_CHAIN_ID: &str = "mechain_400-1";
/// 100000 umec = 0.001 MEC.
pub const MAX_SEND_UMEC: u128 = 100_000;

pub fn check_chain(chain_id: &str) -> Result<(), String> {
    if chain_id == ALLOWED_CHAIN_ID { Ok(()) } else { Err(format!("refused: chain '{chain_id}' is not the allowed testnet '{ALLOWED_CHAIN_ID}'")) }
}

/// Fee ceiling per send (10x the 10000 umec testnet minimum). The fee comes from ME_GAS_PRICE, which the amount cap
/// does not cover.
pub const MAX_FEE_UMEC: u128 = 100_000;

pub fn check_fee(fee_umec: u128) -> Result<(), String> {
    if fee_umec > MAX_FEE_UMEC {
        Err(format!("refused: fee {fee_umec} umec exceeds the cap of {MAX_FEE_UMEC} umec (check ME_GAS_PRICE)"))
    } else {
        Ok(())
    }
}

/// Per-process total for send_mec (amount + fee of every send since the server started).
pub const DEFAULT_SEND_TOTAL_CAP_UMEC: u128 = 1_000_000;
pub const SEND_TOTAL_CAP_ENV: &str = "ME_SEND_TOTAL_CAP_UMEC";

/// The total cap from `ME_SEND_TOTAL_CAP_UMEC`: may lower the default, never raise it. Anything else is an error
/// (and send_mec then refuses every send).
pub fn send_total_cap(v: Option<&str>) -> Result<u128, String> {
    let Some(v) = v else { return Ok(DEFAULT_SEND_TOTAL_CAP_UMEC) };
    let n: u128 = v.trim().parse().map_err(|_| format!("refused: {SEND_TOTAL_CAP_ENV}='{v}' is not a whole number of umec"))?;
    if n > DEFAULT_SEND_TOTAL_CAP_UMEC {
        return Err(format!("refused: {SEND_TOTAL_CAP_ENV}={n} is above the maximum {DEFAULT_SEND_TOTAL_CAP_UMEC} umec (it can only lower the cap)"));
    }
    Ok(n)
}

/// Running total of what send_mec has spent in this process.
pub struct SendBudget {
    cap: u128,
    used: std::sync::Mutex<u128>,
}

impl SendBudget {
    pub fn new(cap: u128) -> Self {
        Self { cap, used: std::sync::Mutex::new(0) }
    }
    pub fn used(&self) -> u128 {
        *self.used.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Reserve `umec` before broadcasting; refuses when the total would pass the cap.
    pub fn reserve(&self, umec: u128) -> Result<(), String> {
        let mut used = self.used.lock().unwrap_or_else(|e| e.into_inner());
        match used.checked_add(umec) {
            Some(t) if t <= self.cap => {
                *used = t;
                Ok(())
            }
            _ => Err(format!(
                "refused: this send ({umec} umec incl. fee) would bring the total sent by this server to more than {} umec ({} used); restart the server or lower usage ({SEND_TOTAL_CAP_ENV})",
                self.cap, *used
            )),
        }
    }
    /// Give back a reservation whose transaction was never accepted by the node.
    pub fn release(&self, umec: u128) {
        let mut used = self.used.lock().unwrap_or_else(|e| e.into_inner());
        *used = used.saturating_sub(umec);
    }
}

pub fn check_amount(amount_umec: u128, max: u128) -> Result<(), String> {
    if amount_umec == 0 {
        Err("refused: amount must be > 0".into())
    } else if amount_umec > max {
        Err(format!("refused: {amount_umec} umec exceeds the cap of {max} umec"))
    } else {
        Ok(())
    }
}

/// Allowed roots for `lint_contract`: `ME_LINT_ROOTS` (path-list separated like PATH). Required: without it the
/// server refuses to lint (it used to fall back to the current directory, which may be `/` or a home folder).
/// A root that is a filesystem root is ignored by `check_lint_path`.
pub fn lint_roots() -> Result<Vec<std::path::PathBuf>, String> {
    lint_roots_from(std::env::var_os("ME_LINT_ROOTS"))
}

pub fn lint_roots_from(v: Option<std::ffi::OsString>) -> Result<Vec<std::path::PathBuf>, String> {
    match v {
        Some(v) if !v.is_empty() => Ok(std::env::split_paths(&v).collect()),
        _ => Err("refused: ME_LINT_ROOTS is not set, so lint_contract may read nothing. Set it to the folder(s) to lint \
(path list like PATH), e.g. Docker: `docker run -i --rm -e ME_LINT_ROOTS=/work -v /abs/contracts:/work:ro me-mcp`; \
native: start me-mcp with the environment variable ME_LINT_ROOTS=/abs/contracts (see QUICKSTART.md)."
            .into()),
    }
}

/// Resolve `requested` (symlinks and `..` resolved) and require it to sit inside one of `roots`.
pub fn check_lint_path(requested: &str, roots: &[std::path::PathBuf]) -> Result<std::path::PathBuf, String> {
    let p = std::fs::canonicalize(requested).map_err(|e| format!("refused: cannot resolve '{requested}': {e}"))?;
    for r in roots {
        if let Ok(rc) = std::fs::canonicalize(r) {
            // a filesystem root ("/", "C:\\") would open the whole disk, e.g. when the client starts us with cwd "/"
            if rc.parent().is_none() {
                continue;
            }
            if p.starts_with(&rc) {
                return Ok(p);
            }
        }
    }
    Err(format!("refused: '{requested}' is outside the allowed lint roots (set ME_LINT_ROOTS)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amount_cap() {
        assert!(check_amount(1000, MAX_SEND_UMEC).is_ok());
        assert!(check_amount(MAX_SEND_UMEC, MAX_SEND_UMEC).is_ok());
        assert!(check_amount(MAX_SEND_UMEC + 1, MAX_SEND_UMEC).is_err());
        assert!(check_amount(0, MAX_SEND_UMEC).is_err());
    }
    #[test]
    fn chain_guard() {
        assert!(check_chain("mechain_400-1").is_ok());
        assert!(check_chain("mechain_1-1").is_err());
    }
    /// N15: the per-call cap must also bound the fee, which comes from ME_GAS_PRICE (any f64, incl. "inf").
    #[test]
    fn fee_is_capped() {
        assert!(check_fee(10_000).is_ok());
        assert!(check_fee(MAX_FEE_UMEC).is_ok());
        assert!(check_fee(MAX_FEE_UMEC + 1).is_err());
        assert!(check_fee(u128::MAX).is_err());
    }
    /// N15: a filesystem root (cwd "/" or "C:\" when ME_LINT_ROOTS is unset) must not open the whole disk.
    #[test]
    fn filesystem_root_is_not_an_allowed_root() {
        let root = std::path::PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" });
        let inside = std::env::temp_dir();
        assert!(check_lint_path(inside.to_str().unwrap(), &[root]).is_err());
    }
    /// N15 Q5: without ME_LINT_ROOTS the server refuses to lint, and says how to set it.
    #[test]
    fn lint_roots_must_be_set() {
        for v in [None, Some(std::ffi::OsString::new())] {
            let e = lint_roots_from(v).unwrap_err();
            assert!(e.contains("ME_LINT_ROOTS") && e.contains("-e ME_LINT_ROOTS=/work"), "{e}");
        }
        let r = lint_roots_from(Some(std::ffi::OsString::from("/a"))).unwrap();
        assert_eq!(r, vec![std::path::PathBuf::from("/a")]);
    }
    /// N15 Q6: per-process total for send_mec; the env value may lower the default, never raise it.
    #[test]
    fn send_total_cap_from_env() {
        assert_eq!(send_total_cap(None), Ok(DEFAULT_SEND_TOTAL_CAP_UMEC));
        assert_eq!(send_total_cap(Some("250000")), Ok(250_000));
        assert_eq!(send_total_cap(Some(" 0 ")), Ok(0));
        assert!(send_total_cap(Some("1000001")).is_err());
        assert!(send_total_cap(Some("-5")).is_err());
        assert!(send_total_cap(Some("lots")).is_err());
    }
    #[test]
    fn send_budget_accumulates_and_refuses() {
        let b = SendBudget::new(1_000_000);
        for _ in 0..9 {
            b.reserve(110_000).unwrap(); // 100000 amount + 10000 fee
        }
        assert_eq!(b.used(), 990_000);
        assert!(b.reserve(110_000).is_err(), "the 10th send would pass the total");
        assert_eq!(b.used(), 990_000, "a refused send reserves nothing");
        b.reserve(10_000).unwrap();
        assert!(b.reserve(1).is_err());
        b.release(10_000); // a send that failed before broadcast gives its share back
        b.reserve(10_000).unwrap();
        assert!(b.reserve(u128::MAX).is_err());
    }
    #[test]
    fn lint_path_confined() {
        let base = std::env::temp_dir().join(format!("me-mcp-roots-{}", std::process::id()));
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(root.join("c")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let roots = vec![root.clone()];
        assert!(check_lint_path(root.join("c").to_str().unwrap(), &roots).is_ok());
        assert!(check_lint_path(outside.to_str().unwrap(), &roots).is_err());
        let dotdot = format!("{}/../outside", root.display());
        assert!(check_lint_path(&dotdot, &roots).is_err());
        assert!(check_lint_path(base.join("nope").to_str().unwrap(), &roots).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
