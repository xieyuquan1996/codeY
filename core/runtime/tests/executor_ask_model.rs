use std::sync::Arc;

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::cache::InMemoryCache;
use codey_runtime::executor::execute;
use codey_runtime::{ExecError, Tool, ToolError, ToolRegistry};
use serde_json::{Value as JsonValue, json};

struct FailingTool {
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl FailingTool {
    fn new() -> Self {
        Self {
            input_schema: json!({ "type": "object", "properties": {} }),
            output_schema: json!({ "type": "object", "properties": {} }),
        }
    }
}

#[async_trait]
impl Tool for FailingTool {
    fn name(&self) -> &str {
        "test.fail"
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

    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        Err(ToolError::Other("planned failure".into()))
    }
}

struct OkTool {
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl OkTool {
    fn new() -> Self {
        Self {
            input_schema: json!({ "type": "object", "properties": {} }),
            output_schema: json!({
                "type": "object",
                "properties": { "ok": { "type": "bool" } },
                "required": ["ok"]
            }),
        }
    }
}

#[async_trait]
impl Tool for OkTool {
    fn name(&self) -> &str {
        "test.ok"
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

    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        Ok(json!({ "ok": true }))
    }
}

#[tokio::test]
async fn ask_model_returns_partial_outputs_from_same_level_successes() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FailingTool::new()));
    registry.register(Arc::new(OkTool::new()));
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "node1",
                "tool": "test.fail",
                "inputs": {},
                "on_error": { "kind": "ask_model" }
            },
            {
                "id": "node2",
                "tool": "test.ok",
                "inputs": {}
            }
        ],
        "output": { "ref": { "node": "node2", "path": "$" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());

    let err = execute(&compiled, registry, cache).await.unwrap_err();

    match err {
        ExecError::AskModel {
            node,
            source: ToolError::Other(message),
            partial_outputs,
        } => {
            assert_eq!(node, "node1");
            assert_eq!(message, "planned failure");
            assert_eq!(
                partial_outputs,
                [("node2".to_string(), json!({ "ok": true }))].into()
            );
        }
        other => panic!("expected ExecError::AskModel, got {other:?}"),
    }
}
