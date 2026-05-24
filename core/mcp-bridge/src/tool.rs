use std::sync::Arc;

use async_trait::async_trait;
use codey_runtime::{Tool, ToolError};
use serde_json::{Value as JsonValue, json};

use crate::client::McpClient;
use crate::protocol::{CallToolResult, McpContentBlock};

pub struct McpTool {
    client: Arc<McpClient>,
    name: String,
    server_tool_name: String,
    version: String,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl McpTool {
    pub fn new(
        client: Arc<McpClient>,
        name: impl Into<String>,
        server_tool_name: impl Into<String>,
        input_schema: JsonValue,
    ) -> Self {
        Self {
            client,
            name: name.into(),
            server_tool_name: server_tool_name.into(),
            version: "1.0.0".to_string(),
            input_schema,
            output_schema: json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string" }
                },
                "required": ["text"]
            }),
        }
    }
}

#[async_trait]
impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn version(&self) -> &str {
        &self.version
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
        let result = self
            .client
            .call_tool(&self.server_tool_name, inputs)
            .await
            .map_err(|error| ToolError::Other(format!("mcp: {error}")))?;
        if result.is_error.unwrap_or(false) {
            return Err(ToolError::Other(format!(
                "mcp: tool error: {}",
                extract_text(&result)
            )));
        }

        Ok(result_to_output(&result))
    }
}

fn result_to_output(result: &CallToolResult) -> JsonValue {
    let text = extract_text(result);
    let extra_block_count = extra_block_count(&result.content);
    if extra_block_count == 0 {
        json!({ "text": text })
    } else {
        json!({ "text": text, "extra_block_count": extra_block_count })
    }
}

fn extract_text(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|block| {
            if block.block_type == "text" {
                block.text.as_deref()
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn extra_block_count(content: &[McpContentBlock]) -> usize {
    content
        .iter()
        .filter(|block| block.block_type != "text")
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call_result(value: JsonValue) -> CallToolResult {
        serde_json::from_value(value).expect("valid call result")
    }

    #[test]
    fn extract_text_joins_text_blocks() {
        let result = call_result(json!({
            "content": [
                { "type": "text", "text": "one" },
                { "type": "text", "text": "two" }
            ]
        }));

        assert_eq!(extract_text(&result), "one\ntwo");
        assert_eq!(result_to_output(&result), json!({ "text": "one\ntwo" }));
    }

    #[test]
    fn output_counts_non_text_blocks() {
        let result = call_result(json!({
            "content": [
                { "type": "text", "text": "visible" },
                { "type": "image", "data": "abc" },
                { "type": "resource_link", "uri": "file:///tmp/a" }
            ]
        }));

        assert_eq!(
            result_to_output(&result),
            json!({ "text": "visible", "extra_block_count": 2 })
        );
    }

    #[test]
    fn extract_text_ignores_textless_or_unknown_blocks() {
        let result = call_result(json!({
            "content": [
                { "type": "text" },
                { "type": "unknown", "value": true }
            ]
        }));

        assert_eq!(extract_text(&result), "");
        assert_eq!(
            result_to_output(&result),
            json!({ "text": "", "extra_block_count": 1 })
        );
    }
}
