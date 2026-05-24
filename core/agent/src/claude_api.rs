use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::error::AgentError;

const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
const MESSAGES_PATH: &str = "/v1/messages";
const API_VERSION: &str = "2023-06-01";

pub struct Client {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
}

impl Client {
    /// Reads ANTHROPIC_API_KEY (required) and ANTHROPIC_BASE_URL (optional,
    /// defaults to https://api.anthropic.com) from the environment.
    pub fn from_env() -> Result<Self, AgentError> {
        let key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| AgentError::MissingApiKey)?;
        let mut client = Self::new(key);
        if let Ok(base) = std::env::var("ANTHROPIC_BASE_URL") {
            client = client.with_base_url(base);
        }
        Ok(client)
    }

    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            http: reqwest::Client::new(),
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_string(),
        }
    }

    /// Override the base URL (scheme + host + optional port; without `/v1/messages`).
    /// Trailing slashes are stripped.
    pub fn with_base_url(mut self, url: impl Into<String>) -> Self {
        let mut base = url.into();
        while base.ends_with('/') {
            base.pop();
        }
        self.base_url = base;
        self
    }

    pub async fn send(&self, req: &MessagesRequest) -> Result<MessagesResponse, AgentError> {
        let url = format!("{}{}", self.base_url, MESSAGES_PATH);
        let resp = self
            .http
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
            .json(req)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(AgentError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<MessagesResponse>().await?)
    }
}

#[derive(Serialize, Debug)]
pub struct MessagesRequest {
    pub model: String,
    pub max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    pub messages: Vec<Message>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolDecl>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Message {
    pub role: String,
    pub content: JsonValue,
}

#[derive(Serialize, Debug, Clone)]
pub struct ToolDecl {
    pub name: String,
    pub description: String,
    pub input_schema: JsonValue,
}

#[derive(Deserialize, Debug, Clone)]
pub struct MessagesResponse {
    pub id: String,
    pub model: String,
    pub role: String,
    pub content: Vec<ContentBlock>,
    pub stop_reason: Option<String>,
    pub stop_sequence: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: JsonValue,
    },
}

impl MessagesResponse {
    /// Find the first tool_use block matching `name`, return its input.
    pub fn find_tool_use(&self, name: &str) -> Option<&JsonValue> {
        self.content.iter().find_map(|block| match block {
            ContentBlock::ToolUse {
                name: block_name,
                input,
                ..
            } if block_name == name => Some(input),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_base_url_strips_trailing_slashes() {
        let client = Client::new("k").with_base_url("http://127.0.0.1:8000///");
        assert_eq!(client.base_url, "http://127.0.0.1:8000");
    }

    #[test]
    fn default_base_url_when_unset() {
        let client = Client::new("k");
        assert_eq!(client.base_url, DEFAULT_BASE_URL);
    }
}
