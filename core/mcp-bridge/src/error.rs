use crate::jsonrpc::JsonRpcError;

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("json-rpc error {code}: {message}")]
    JsonRpc { code: i64, message: String },
    #[error("unexpected response: {0}")]
    UnexpectedResponse(String),
    #[error("timeout: {0}")]
    Timeout(String),
}

impl From<JsonRpcError> for McpError {
    fn from(value: JsonRpcError) -> Self {
        Self::JsonRpc {
            code: value.code,
            message: value.message,
        }
    }
}
