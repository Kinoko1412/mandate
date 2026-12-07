use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum StatMsg {
    Int(u64),
    Text(String),
}
