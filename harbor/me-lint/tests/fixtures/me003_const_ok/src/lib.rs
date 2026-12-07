use cosmwasm_std::Decimal;

pub const MIN_PERCENT: Decimal = Decimal::raw(1e16 as u128);
pub static LIMIT: u128 = (1e6 * 1e18) as u128;

pub fn one() -> u64 {
    1
}
