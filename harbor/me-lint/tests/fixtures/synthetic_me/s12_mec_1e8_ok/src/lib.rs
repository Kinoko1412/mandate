pub const UMEC_PER_MEC: u128 = 100_000_000;

pub fn price_in_umec(mec: u128) -> u128 {
    mec * UMEC_PER_MEC
}
