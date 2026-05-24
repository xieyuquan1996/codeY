use std::process::Stdio;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Value as JsonValue, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

use crate::error::McpError;
use crate::jsonrpc::{JsonRpcNotification, JsonRpcRequest, JsonRpcResponse};
use crate::protocol::{
    CallToolParams, CallToolResult, ImplementationInfo, InitializeParams, InitializeResult,
    ListToolsResult, PROTOCOL_VERSION, ToolDescriptor,
};

pub struct McpClient {
    inner: Arc<Mutex<ClientInner>>,
}

struct ClientInner {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpClient {
    pub async fn spawn(
        cmd: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<Self, McpError> {
        let mut command = Command::new(cmd);
        command
            .args(args)
            .envs(env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());

        let mut child = command.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| McpError::UnexpectedResponse("child stdin unavailable".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::UnexpectedResponse("child stdout unavailable".to_string()))?;

        Ok(Self {
            inner: Arc::new(Mutex::new(ClientInner {
                child,
                stdin,
                stdout: BufReader::new(stdout),
                next_id: 0,
            })),
        })
    }

    pub async fn initialize(
        &self,
        client_name: &str,
        client_version: &str,
    ) -> Result<InitializeResult, McpError> {
        let params = InitializeParams {
            protocol_version: PROTOCOL_VERSION.to_string(),
            capabilities: json!({}),
            client_info: ImplementationInfo {
                name: client_name.to_string(),
                version: client_version.to_string(),
            },
        };
        let result = self
            .send_request("initialize", Some(serde_json::to_value(params)?))
            .await?;
        self.send_notification("notifications/initialized", None)
            .await?;
        Ok(result)
    }

    pub async fn list_tools(&self) -> Result<Vec<ToolDescriptor>, McpError> {
        let result: ListToolsResult = self.send_request("tools/list", None).await?;
        Ok(result.tools)
    }

    pub async fn call_tool(
        &self,
        name: &str,
        arguments: &JsonValue,
    ) -> Result<CallToolResult, McpError> {
        let params = CallToolParams {
            name: name.to_string(),
            arguments: arguments.clone(),
        };
        self.send_request("tools/call", Some(serde_json::to_value(params)?))
            .await
    }

    async fn send_request<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Option<JsonValue>,
    ) -> Result<T, McpError> {
        let mut inner = self.inner.lock().await;
        inner.next_id += 1;
        let id = inner.next_id;
        let request = JsonRpcRequest::new(id, method, params);
        let line = serde_json::to_string(&request)?;
        inner.stdin.write_all(line.as_bytes()).await?;
        inner.stdin.write_all(b"\n").await?;
        inner.stdin.flush().await?;

        loop {
            let mut line = String::new();
            let bytes = inner.stdout.read_line(&mut line).await?;
            if bytes == 0 {
                return Err(McpError::UnexpectedResponse(format!(
                    "server closed stdout while waiting for response id {id}"
                )));
            }
            if line.trim().is_empty() {
                continue;
            }

            let response: JsonRpcResponse = serde_json::from_str(&line)?;
            if response.id != Some(id) {
                continue;
            }
            if let Some(error) = response.error {
                return Err(error.into());
            }
            let result = response.result.ok_or_else(|| {
                McpError::UnexpectedResponse(format!("response id {id} had no result or error"))
            })?;
            return Ok(serde_json::from_value(result)?);
        }
    }

    async fn send_notification(
        &self,
        method: &str,
        params: Option<JsonValue>,
    ) -> Result<(), McpError> {
        let mut inner = self.inner.lock().await;
        let notification = JsonRpcNotification::new(method, params);
        let line = serde_json::to_string(&notification)?;
        inner.stdin.write_all(line.as_bytes()).await?;
        inner.stdin.write_all(b"\n").await?;
        inner.stdin.flush().await?;
        Ok(())
    }
}

impl Drop for ClientInner {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn list_tools_reads_matching_jsonrpc_response() {
        let script = r#"read line; echo '{"jsonrpc":"2.0","method":"ignored"}'; echo '{"jsonrpc":"2.0","id":1,"result":{"tools":[]}}'"#;
        let client = McpClient::spawn("bash", &[String::from("-c"), script.to_string()], &[])
            .await
            .expect("spawn bash responder");

        let tools = client.list_tools().await.expect("list tools");

        assert!(tools.is_empty());
    }
}
