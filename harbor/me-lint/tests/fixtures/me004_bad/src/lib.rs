pub const UMEC_PER_MEC: u128 = 1_000_000;

pub fn mec_to_umec(mec: u128) -> u128 {
    mec * 1_000_000
}
