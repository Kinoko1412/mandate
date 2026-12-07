pub const MAX_BATCH_BYTES: usize = 1_000_000;

pub fn within_limit(len: usize) -> bool {
    len <= MAX_BATCH_BYTES
}

pub fn pay_mec(amount_umec: u128) -> u128 {
    amount_umec
}
