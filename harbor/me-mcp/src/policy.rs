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

pub fn check_amount(amount_umec: u128, max: u128) -> Result<(), String> {
    if amount_umec == 0 {
        Err("refused: amount must be > 0".into())
    } else if amount_umec > max {
        Err(format!("refused: {amount_umec} umec exceeds the cap of {max} umec"))
    } else {
        Ok(())
    }
}

/// Allowed roots for `lint_contract`: `ME_LINT_ROOTS` (path-list separated like PATH), default = current dir.
/// A root that is a filesystem root is ignored by `check_lint_path`.
pub fn lint_roots() -> Vec<std::path::PathBuf> {
    match std::env::var_os("ME_LINT_ROOTS") {
        Some(v) if !v.is_empty() => std::env::split_paths(&v).collect(),
        _ => std::env::current_dir().into_iter().collect(),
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
