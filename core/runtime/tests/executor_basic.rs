use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::builtins::text_concat::TextConcat;
use codey_runtime::cache::InMemoryCache;
use codey_runtime::executor::execute;
use codey_runtime::{Tool, ToolError, ToolRegistry};
use serde_json::{Value as JsonValue, json};

#[tokio::test]
async fn executor_runs_single_text_concat_node() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(TextConcat::new()));
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "concat",
            "tool": "text.concat",
            "inputs": {
                "first": { "lit": "hello" },
                "second": { "lit": " world" }
            }
        }],
        "output": { "ref": { "node": "concat", "path": "$.text" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let output = execute(&compiled, registry, cache).await.unwrap();

    assert_eq!(output, json!("hello world"));
}

struct CountingImpureTool {
    calls: AtomicUsize,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl CountingImpureTool {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
            input_schema: json!({ "type": "object", "properties": {} }),
            output_schema: json!({
                "type": "object",
                "properties": { "n": { "type": "number" } },
                "required": ["n"]
            }),
        }
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Tool for CountingImpureTool {
    fn name(&self) -> &str {
        "test.impure"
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
        false
    }
    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(json!({ "n": n }))
    }
}

#[tokio::test]
async fn impure_tool_bypasses_cache_on_second_run() {
    let tool = Arc::new(CountingImpureTool::new());
    let mut registry = ToolRegistry::new();
    registry.register(tool.clone());
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "tick",
            "tool": "test.impure",
            "inputs": {},
            "cache": "memo"
        }],
        "output": { "ref": { "node": "tick", "path": "$.n" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());

    let first = execute(&compiled, registry.clone(), cache.clone())
        .await
        .unwrap();
    let second = execute(&compiled, registry, cache).await.unwrap();

    assert_eq!(first, json!(1));
    assert_eq!(second, json!(2));
    assert_eq!(tool.calls(), 2);
}
