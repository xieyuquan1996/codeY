use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::cache::{Cache, CacheEntry, InMemoryCache, cache_key};
use codey_runtime::executor::execute;
use codey_runtime::{Tool, ToolError, ToolRegistry};
use serde_json::{Value as JsonValue, json};

struct TickingTool {
    calls: AtomicUsize,
    ttl_secs: Option<u64>,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl TickingTool {
    fn new(ttl_secs: Option<u64>) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            ttl_secs,
            input_schema: json!({ "type": "object", "properties": {} }),
            output_schema: json!({
                "type": "object",
                "properties": { "tick": { "type": "number" } },
                "required": ["tick"]
            }),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Tool for TickingTool {
    fn name(&self) -> &str {
        "test.ticking"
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

    fn cache_ttl_secs(&self) -> Option<u64> {
        self.ttl_secs
    }

    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let tick = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(json!({ "tick": tick }))
    }
}

#[tokio::test]
async fn entry_within_ttl_returns_cached() {
    let tool = Arc::new(TickingTool::new(Some(1)));
    let (compiled, registry) = compile_ticking_plan(tool.clone());
    let cache = Arc::new(InMemoryCache::new());

    let first = execute(&compiled, registry.clone(), cache.clone())
        .await
        .unwrap();
    let second = execute(&compiled, registry, cache).await.unwrap();

    assert_eq!(first, json!(1));
    assert_eq!(second, json!(1));
    assert_eq!(tool.calls(), 1);
}

#[tokio::test]
async fn entry_beyond_ttl_re_invokes() {
    let tool = Arc::new(TickingTool::new(Some(1)));
    let (compiled, registry) = compile_ticking_plan(tool.clone());
    let cache = Arc::new(InMemoryCache::new());
    let key = cache_key("test.ticking", "0.1.0", &json!({}));
    cache
        .put(
            key,
            CacheEntry {
                output: json!({ "tick": 99 }),
                tool_version: "0.1.0".into(),
                exec_ms: 0,
                created_at_unix_ms: now_unix_ms() - 2_000,
            },
        )
        .await;

    let output = execute(&compiled, registry, cache).await.unwrap();

    assert_eq!(output, json!(1));
    assert_eq!(tool.calls(), 1);
}

#[tokio::test]
async fn tool_with_no_ttl_uses_cache_indefinitely() {
    let tool = Arc::new(TickingTool::new(None));
    let (compiled, registry) = compile_ticking_plan(tool.clone());
    let cache = Arc::new(InMemoryCache::new());
    let key = cache_key("test.ticking", "0.1.0", &json!({}));
    cache
        .put(
            key,
            CacheEntry {
                output: json!({ "tick": 42 }),
                tool_version: "0.1.0".into(),
                exec_ms: 0,
                created_at_unix_ms: now_unix_ms() - 31_536_000_000,
            },
        )
        .await;

    let output = execute(&compiled, registry, cache).await.unwrap();

    assert_eq!(output, json!(42));
    assert_eq!(tool.calls(), 0);
}

fn compile_ticking_plan(
    tool: Arc<TickingTool>,
) -> (codey_plan_compiler::CompiledPlan, Arc<ToolRegistry>) {
    let mut registry = ToolRegistry::new();
    registry.register(tool);
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "tick",
            "tool": "test.ticking",
            "inputs": {},
            "cache": "memo"
        }],
        "output": { "ref": { "node": "tick", "path": "$.tick" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    (compiled, Arc::new(registry))
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
