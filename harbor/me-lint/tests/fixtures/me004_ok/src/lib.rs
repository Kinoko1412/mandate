pub const UMEC_PER_MEC: u128 = 100_000_000;

pub fn mec_to_umec(mec: u128) -> u128 {
    mec * UMEC_PER_MEC
}

/// One million is fine when nothing mentions MEC.
pub fn nanos_per_ms() -> u64 {
    1_000_000
}
