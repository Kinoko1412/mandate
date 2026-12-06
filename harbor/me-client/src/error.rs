use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("REST {status} on {path}: {body}")]
    Rest { status: u16, path: String, body: String },
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("signer error: {0}")]
    Signer(String),
    #[error("tx build/sign error: {0}")]
    Tx(String),
    #[error("broadcast rejected: code={code} codespace={codespace} log={log}")]
    BroadcastRejected { code: u32, codespace: String, log: String },
    #[error("ME ID record does not belong to the queried address (queried {queried}, record address {returned:?}); treat as no ME ID")]
    DidAddressMismatch { queried: String, returned: String },
    #[error("timed out waiting for tx {0}")]
    Timeout(String),
}
