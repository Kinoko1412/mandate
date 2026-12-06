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
}
