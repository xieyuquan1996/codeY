use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value as JsonValue, json};

use crate::error::ToolError;
use crate::path_guard::check_canonical_allowed;
use crate::tool::Tool;

pub struct FsWrite {
    allowed_roots: Arc<Vec<PathBuf>>,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl FsWrite {
    pub fn new(allowed_roots: Arc<Vec<PathBuf>>) -> Self {
        Self {
            allowed_roots,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
            output_schema: json!({
                "type": "object",
                "properties": { "bytes": { "type": "number" } },
                "required": ["bytes"]
            }),
        }
    }
}

#[async_trait]
impl Tool for FsWrite {
    fn name(&self) -> &str {
        "fs.write"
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

    fn is_pure(&self) -> bool {
        false
    }

    async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let path = inputs
            .get("path")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("path must be a string".into()))?;
        let content = inputs
            .get("content")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("content must be a string".into()))?;

        let path = PathBuf::from(path);
        let parent = path
            .parent()
            .ok_or_else(|| ToolError::InvalidInput("path must have a parent directory".into()))?;
        let parent = parent.canonicalize()?;
        check_canonical_allowed(&parent, &self.allowed_roots)?;
        let file_name = path
            .file_name()
            .ok_or_else(|| ToolError::InvalidInput("path must include a file name".into()))?;
        let allowed_path = parent.join(file_name);

        if let Ok(meta) = tokio::fs::symlink_metadata(&allowed_path).await {
            if meta.file_type().is_symlink() {
                return Err(ToolError::PathNotAllowed(format!(
                    "refusing to follow symlink: {}",
                    allowed_path.display()
                )));
            }
        }

        tokio::fs::write(&allowed_path, content).await?;
        Ok(json!({ "bytes": content.len() }))
    }
}
