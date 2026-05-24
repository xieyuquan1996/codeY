use std::sync::Arc;

use codey_mcp_bridge::{McpBridge, McpClient, McpServerConfig};
use codey_runtime::{ToolError, ToolRegistry};
use serde_json::json;

fn mock_config() -> McpServerConfig {
    McpServerConfig {
        name: "mock".to_string(),
        command: env!("CARGO_BIN_EXE_mock_mcp_server").to_string(),
        args: vec![],
        env: vec![],
    }
}

async fn mock_registry() -> (McpBridge, ToolRegistry) {
    let mut registry = ToolRegistry::new();
    let bridge = McpBridge::register_with(vec![mock_config()], &mut registry)
        .await
        .expect("register mock MCP server");
    (bridge, registry)
}

#[tokio::test]
async fn client_initializes_and_lists_mock_tools() {
    let client = McpClient::spawn(env!("CARGO_BIN_EXE_mock_mcp_server"), &[], &[])
        .await
        .expect("spawn mock server");

    let init = client
        .initialize("test-client", "0.1")
        .await
        .expect("initialize");
    let tools = client.list_tools().await.expect("list tools");

    assert_eq!(init.protocol_version, "2024-11-05");
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0].name, "echo");
    assert_eq!(tools[1].name, "fail");
}

#[tokio::test]
async fn bridge_registers_mock_tools() {
    let (_bridge, registry) = mock_registry().await;

    assert!(registry.get("mcp.mock.echo").is_some());
    assert!(registry.get("mcp.mock.fail").is_some());
}

#[tokio::test]
async fn bridge_invokes_echo_and_fail_tools() {
    let (bridge, registry) = mock_registry().await;
    let echo = registry.get("mcp.mock.echo").expect("echo tool");
    let fail = registry.get("mcp.mock.fail").expect("fail tool");

    let echoed = echo
        .invoke(&json!({ "msg": "hello" }))
        .await
        .expect("echo invocation");
    assert_eq!(echoed, json!({ "text": "hello" }));

    let error = fail.invoke(&json!({})).await.expect_err("fail invocation");
    match error {
        ToolError::Other(message) => assert!(message.contains("boom")),
        other => panic!("unexpected error: {other}"),
    }

    drop((bridge, Arc::clone(&echo), Arc::clone(&fail)));
}
