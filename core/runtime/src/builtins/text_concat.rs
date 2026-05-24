use async_trait::async_trait;
use serde_json::{Value as JsonValue, json};

use crate::error::ToolError;
use crate::tool::Tool;

pub struct TextConcat {
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl TextConcat {
    pub fn new() -> Self {
        Self {
            input_schema: json!({
                "type": "object",
                "properties": {
                    "first": { "type": "string" },
                    "second": { "type": "string" }
                },
                "required": ["first", "second"]
            }),
            output_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        }
    }
}

impl Default for TextConcat {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for TextConcat {
    fn name(&self) -> &str {
        "text.concat"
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
        let first = inputs
            .get("first")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("first must be a string".into()))?;
        let second = inputs
            .get("second")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("second must be a string".into()))?;

        Ok(json!({ "text": format!("{first}{second}") }))
    }
}
