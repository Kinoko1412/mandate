pub const MIN_TX_FEE_UMEC: u128 = 20_000;
pub const FEE_BPS: u128 = 30;

pub fn fee_for(_gas: u64) -> u128 {
    let fee = 25_000u128;
    fee
}
