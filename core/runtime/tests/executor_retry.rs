use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::cache::InMemoryCache;
use codey_runtime::config::RuntimeConfig;
use codey_runtime::executor::execute;
use codey_runtime::{ExecError, Tool, ToolError, ToolRegistry};
use serde_json::{Value as JsonValue, json};

struct FlakyTool {
    failures_before_success: usize,
    calls: AtomicUsize,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl FlakyTool {
    fn new(failures_before_success: usize) -> Self {
        Self {
            failures_before_success,
            calls: AtomicUsize::new(0),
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
impl Tool for FlakyTool {
    fn name(&self) -> &str {
        "test.flaky"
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
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        if call < self.failures_before_success {
            Err(ToolError::Other("not yet".into()))
        } else {
            Ok(json!({ "ok": true }))
        }
    }
}

fn plan(on_error: JsonValue) -> Plan {
    serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "flaky",
            "tool": "test.flaky",
            "inputs": {},
            "on_error": on_error
        }],
        "output": { "ref": { "node": "flaky", "path": "$.ok" } }
    }))
    .unwrap()
}

fn cfg() -> RuntimeConfig {
    RuntimeConfig {
        allowed_roots: Arc::new(vec![]),
    }
}

#[tokio::test]
async fn retry_policy_succeeds_after_transient_failure() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FlakyTool::new(1)));
    let compiled = compile(&plan(json!({ "kind": "retry", "times": 1 })), &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());

    let output = execute(&compiled, registry, cache, &cfg()).await.unwrap();

    assert_eq!(output, json!(true));
}

#[tokio::test]
async fn retry_policy_reports_retries_exhausted() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FlakyTool::new(99)));
    let compiled = compile(&plan(json!({ "kind": "retry", "times": 2 })), &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());

    let err = execute(&compiled, registry, cache, &cfg())
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ExecError::RetriesExhausted {
            node,
            tries,
            source: ToolError::Other(message),
        } if node == "flaky" && tries == 3 && message == "not yet"
    ));
}

#[tokio::test]
async fn skip_policy_is_explicitly_unsupported() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FlakyTool::new(0)));
    let compiled = compile(&plan(json!({ "kind": "skip" })), &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());

    let err = execute(&compiled, registry, cache, &cfg())
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ExecError::UnsupportedErrorPolicy { node, policy }
            if node == "flaky" && policy == "skip"
    ));
}
