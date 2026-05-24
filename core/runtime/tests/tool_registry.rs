use std::sync::Arc;

use async_trait::async_trait;
use codey_plan_compiler::{ToolCatalog, compile};
use codey_plan_ir::Plan;
use codey_runtime::{Tool, ToolError, ToolRegistry};
use serde_json::{Value as JsonValue, json};

struct StubTool {
    input_schema: JsonValue,
    output_schema: JsonValue,
}

#[async_trait]
impl Tool for StubTool {
    fn name(&self) -> &str {
        "stub.echo"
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
        Ok(json!({ "text": inputs["text"].clone() }))
    }
}

fn registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(StubTool {
        input_schema: json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"]
        }),
        output_schema: json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"]
        }),
    }));
    registry
}

#[tokio::test]
async fn registry_registers_and_invokes_tool() {
    let registry = registry();
    let tool = registry.get("stub.echo").expect("registered tool");

    let output = tool.invoke(&json!({ "text": "hello" })).await.unwrap();

    assert_eq!(output, json!({ "text": "hello" }));
}

#[test]
fn registry_implements_tool_catalog_for_compile() {
    let registry = registry();
    assert!(registry.lookup(&"stub.echo".into()).is_some());

    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "echo",
            "tool": "stub.echo",
            "inputs": { "text": { "lit": "hello" } }
        }],
        "output": { "ref": { "node": "echo", "path": "$.text" } }
    }))
    .unwrap();

    let compiled = compile(&plan, &registry).expect("plan should compile with runtime registry");
    assert_eq!(compiled.levels, vec![vec!["echo".to_string()]]);
}
