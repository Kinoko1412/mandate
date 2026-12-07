use serde::Deserialize;

#[derive(Deserialize)]
pub enum Amount {
    Int(u64),
    Text(String),
}

pub fn half(x: u64) -> u64 {
    x / 2
}

#[cfg(test)]
mod tests {
    #[test]
    fn floats_in_tests_are_fine() {
        let _x: f64 = 0.5;
    }
}
