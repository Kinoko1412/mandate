pub mod f64_compat {
    pub fn id(x: u64) -> u64 {
        x
    }
}

const BIG: u128 = f64::MAX as u128;

pub fn cap() -> u64 {
    u64::MAX
}

pub fn big() -> u128 {
    BIG + f64_compat::id(1) as u128
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;
    #[test]
    fn pi() {
        assert!(PI > 3.0);
    }
}
