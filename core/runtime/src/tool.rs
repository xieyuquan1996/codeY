use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use codey_plan_compiler::{ToolCatalog, ToolSchema};
use codey_plan_ir::ToolRef;
use serde_json::Value as JsonValue;

use crate::error::ToolError;

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn version(&self) -> &str;
    fn input_schema(&self) -> &JsonValue;
    fn output_schema(&self) -> &JsonValue;
    fn is_pure(&self) -> bool {
        true
    }
    /// Cache entries older than this are treated as miss.
    /// None = no expiry (pure deterministic tools).
    fn cache_ttl_secs(&self) -> Option<u64> {
        None
    }
    async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError>;
}

#[derive(Clone, Default)]
pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn Tool>>,
    schemas: HashMap<ToolRef, ToolSchema>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        let name = tool.name().to_string();
        self.schemas.insert(
            ToolRef::from(name.clone()),
            ToolSchema {
                input: tool.input_schema().clone(),
                output: tool.output_schema().clone(),
                pure: tool.is_pure(),
                version: tool.version().to_string(),
            },
        );
        self.tools.insert(name, tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn iter(&self) -> impl Iterator<Item = Arc<dyn Tool>> + '_ {
        self.tools.values().cloned()
    }
}

impl ToolCatalog for ToolRegistry {
    fn lookup(&self, tool: &ToolRef) -> Option<&ToolSchema> {
        self.schemas.get(tool)
    }
}
