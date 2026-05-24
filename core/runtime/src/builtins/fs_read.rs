use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value as JsonValue, json};

use crate::error::ToolError;
use crate::path_guard::check_allowed;
use crate::tool::Tool;

pub struct FsRead {
    allowed_roots: Arc<Vec<PathBuf>>,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl FsRead {
    pub fn new(allowed_roots: Arc<Vec<PathBuf>>) -> Self {
        Self {
            allowed_roots,
            input_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            output_schema: json!({
                "type": "object",
                "properties": {
                    "content": { "type": "string" },
                    "bytes": { "type": "number" }
                },
                "required": ["content", "bytes"]
            }),
        }
    }
}

#[async_trait]
impl Tool for FsRead {
    fn name(&self) -> &str {
        "fs.read"
    }

    fn version(&self) -> &str {
        "0.1.0"
    }

    fn input_schema(&self) -> &JsonValue {
        &self.input_schema
    }

    fn output_schema(&self) -> &JsonValue {
        &self.output_schema
    }

    async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let path = inputs
            .get("path")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("path must be a string".into()))?;
        let path = check_allowed(&PathBuf::from(path), &self.allowed_roots)?;
        let content = tokio::fs::read_to_string(path).await?;
        Ok(json!({
            "bytes": content.len(),
            "content": content
        }))
    }
}
