use std::sync::Arc;

use codey_runtime::{Tool, ToolRegistry};

use crate::client::McpClient;
use crate::error::McpError;
use crate::tool::McpTool;

pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub struct McpBridge {
    _clients: Vec<Arc<McpClient>>,
}

impl McpBridge {
    pub async fn register_with(
        configs: Vec<McpServerConfig>,
        registry: &mut ToolRegistry,
    ) -> Result<Self, McpError> {
        let mut clients = Vec::new();

        for config in configs {
            let client =
                Arc::new(McpClient::spawn(&config.command, &config.args, &config.env).await?);
            client
                .initialize("codey-mcp-bridge", env!("CARGO_PKG_VERSION"))
                .await?;

            for descriptor in client.list_tools().await? {
                let registry_name = format!("mcp.{}.{}", config.name, descriptor.name);
                let tool: Arc<dyn Tool> = Arc::new(McpTool::new(
                    Arc::clone(&client),
                    registry_name,
                    descriptor.name,
                    descriptor.input_schema,
                ));
                registry.register(tool);
            }

            clients.push(client);
        }

        Ok(Self { _clients: clients })
    }
}
