use async_trait::async_trait;
use reqwest::Client;
use serde_json::{Value as JsonValue, json};

use crate::error::ToolError;
use crate::tool::Tool;

pub struct HttpGet {
    client: Client,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl HttpGet {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "headers": { "type": "object" }
                },
                "required": ["url"]
            }),
            output_schema: json!({
                "type": "object",
                "properties": {
                    "status": { "type": "number" },
                    "text": { "type": "string" },
                    "headers": { "type": "object" }
                },
                "required": ["status", "text", "headers"]
            }),
        }
    }
}

impl Default for HttpGet {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for HttpGet {
    fn name(&self) -> &str {
        "http.get"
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
        true
    }

    fn cache_ttl_secs(&self) -> Option<u64> {
        Some(300)
    }

    async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let url = inputs
            .get("url")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("url must be a string".into()))?;
        let mut req = self.client.get(url);
        if let Some(headers) = inputs.get("headers").and_then(JsonValue::as_object) {
            for (key, value) in headers {
                if let Some(value) = value.as_str() {
                    req = req.header(key, value);
                }
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|err| ToolError::Other(format!("http.get send: {err}")))?;
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .filter_map(|(key, value)| {
                value
                    .to_str()
                    .ok()
                    .map(|value| (key.as_str().to_string(), json!(value)))
            })
            .collect::<serde_json::Map<String, JsonValue>>();
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| ToolError::Other(format!("http.get body: {err}")))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| ToolError::InvalidInput("response body is not utf-8".into()))?
            .to_string();

        Ok(json!({
            "status": status,
            "text": text,
            "headers": headers
        }))
    }
}
