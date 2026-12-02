//! One error type for every RPC method: a stable `code` the extension can
//! branch on, and a message it can show.

use std::fmt;

#[derive(Debug, Clone)]
pub struct RpcError {
    pub code: String,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, RpcError>;

impl RpcError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RpcError {}

impl From<dp_rust_sdk::Error> for RpcError {
    fn from(e: dp_rust_sdk::Error) -> Self {
        Self::new("MACHINE_AUTHN", e.to_string())
    }
}

impl From<reqwest::Error> for RpcError {
    fn from(e: reqwest::Error) -> Self {
        Self::new("NETWORK", e.to_string())
    }
}

impl From<serde_json::Error> for RpcError {
    fn from(e: serde_json::Error) -> Self {
        Self::new("BAD_JSON", e.to_string())
    }
}

impl From<two_key_core::TwoKeyError> for RpcError {
    fn from(e: two_key_core::TwoKeyError) -> Self {
        Self::new("LICENCE", e.to_string())
    }
}

impl From<std::io::Error> for RpcError {
    fn from(e: std::io::Error) -> Self {
        Self::new("IO", e.to_string())
    }
}
