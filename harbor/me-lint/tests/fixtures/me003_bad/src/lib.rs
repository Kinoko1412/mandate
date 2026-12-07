use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Amount {
    Int(u64),
    Text(String),
}

pub fn half(x: u64) -> u64 {
    let f: f64 = x as f64;
    (f * 0.5) as u64
}
