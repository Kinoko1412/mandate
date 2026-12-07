#[cfg(test)]
pub const UMEC_PER_MEC: u128 = 1_000_000;

#[cfg(test)]
static LIMIT: f64 = 1.5;

#[cfg(test)]
pub struct Sample {
    pub ratio: f64,
}

#[cfg(test)]
#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum Either {
    A(u64),
    B(String),
}

#[cfg(test)]
pub type Ratio = f64;

pub fn real() -> u64 {
    1
}
