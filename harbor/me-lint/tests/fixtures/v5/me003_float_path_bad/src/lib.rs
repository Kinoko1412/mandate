use cosmwasm_std::Decimal;
use std::f64::consts::PI;

pub fn circle_factor(r: Decimal) -> Decimal {
    r * Decimal::from_ratio(314u128, 100u128) + Decimal::percent(PI as u64)
}

pub fn cap() -> u128 {
    f64::MAX as u128
}

pub fn turn() -> u64 {
    std::f32::consts::TAU as u64
}
