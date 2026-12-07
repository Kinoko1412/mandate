use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum DeployCfg {
    A(u64),
    B(String),
}
