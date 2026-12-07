//! Safety policy for the MCP send tool: testnet-only and a hard amount cap.

pub const ALLOWED_CHAIN_ID: &str = "mechain_400-1";
/// 100000 umec = 0.001 MEC.
pub const MAX_SEND_UMEC: u128 = 100_000;

pub fn check_chain(chain_id: &str) -> Result<(), String> {
    if chain_id == ALLOWED_CHAIN_ID { Ok(()) } else { Err(format!("refused: chain '{chain_id}' is not the allowed testnet '{ALLOWED_CHAIN_ID}'")) }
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
