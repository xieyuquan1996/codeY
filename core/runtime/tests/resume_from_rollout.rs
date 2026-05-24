use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::{
    Cache, CacheEntry, ExecError, FileRolloutWriter, InMemoryCache, ResumeError, RolloutEvent,
    Tool, ToolError, ToolRegistry, execute_with_rollout, resume_from_rollout,
};
use serde_json::{Value as JsonValue, json};
use tempfile::tempdir;

struct CountingTextTool {
    calls: AtomicUsize,
    version: &'static str,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl CountingTextTool {
    fn new(version: &'static str) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            version,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "first": { "type": "string" },
                    "second": { "type": "string" }
                }
            }),
            output_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Tool for CountingTextTool {
    fn name(&self) -> &str {
        "test.concat"
    }

    fn version(&self) -> &str {
        self.version
    }

    fn input_schema(&self) -> &JsonValue {
        &self.input_schema
    }

    fn output_schema(&self) -> &JsonValue {
        &self.output_schema
    }

    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let first = _inputs
            .get("first")
            .and_then(JsonValue::as_str)
            .unwrap_or_default();
        let second = _inputs
            .get("second")
            .and_then(JsonValue::as_str)
            .unwrap_or_default();
        Ok(json!({ "text": format!("{first}{second}") }))
    }
}

struct FailingTool {
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl FailingTool {
    fn new() -> Self {
        Self {
            input_schema: json!({ "type": "object", "properties": {} }),
            output_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        }
    }
}

#[async_trait]
impl Tool for FailingTool {
    fn name(&self) -> &str {
        "test.fail"
    }

    fn version(&self) -> &str {
        "1.0.0"
    }

    fn input_schema(&self) -> &JsonValue {
        &self.input_schema
    }

    fn output_schema(&self) -> &JsonValue {
        &self.output_schema
    }

    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        Err(ToolError::Other("boom".into()))
    }
}

struct CountingCache {
    inner: Arc<InMemoryCache>,
    puts: AtomicUsize,
}

impl CountingCache {
    fn new(inner: Arc<InMemoryCache>) -> Self {
        Self {
            inner,
            puts: AtomicUsize::new(0),
        }
    }

    fn puts(&self) -> usize {
        self.puts.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Cache for CountingCache {
    async fn get(&self, key: &str) -> Option<CacheEntry> {
        self.inner.get(key).await
    }

    async fn put(&self, key: String, entry: CacheEntry) {
        self.puts.fetch_add(1, Ordering::SeqCst);
        self.inner.put(key, entry).await;
    }
}

fn two_node_plan() -> Plan {
    serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "first",
                "tool": "test.concat",
                "inputs": {
                    "first": { "lit": "hello" },
                    "second": { "lit": " " }
                }
            },
            {
                "id": "second",
                "tool": "test.concat",
                "inputs": {
                    "first": { "ref": { "node": "first", "path": "$.text" } },
                    "second": { "lit": "world" }
                }
            }
        ],
        "output": { "ref": { "node": "second", "path": "$.text" } }
    }))
    .unwrap()
}

fn failing_plan() -> Plan {
    serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "fail",
            "tool": "test.fail",
            "inputs": {}
        }],
        "output": { "ref": { "node": "fail", "path": "$.text" } }
    }))
    .unwrap()
}

#[tokio::test]
async fn resume_from_rollout_prefills_completed_nodes_when_cache_keys_match() {
    let dir = tempdir().unwrap();
    let rollout_path = dir.path().join("rollout.jsonl");
    let new_rollout_path = dir.path().join("resume.jsonl");
    let tool = Arc::new(CountingTextTool::new("1.0.0"));
    let mut registry = ToolRegistry::new();
    registry.register(tool.clone());
    let plan = two_node_plan();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let first_writer = Arc::new(FileRolloutWriter::create(&rollout_path).await.unwrap());

    let first_output =
        execute_with_rollout(&compiled, registry.clone(), cache.clone(), first_writer)
            .await
            .unwrap();

    let resume_cache = Arc::new(CountingCache::new(Arc::new(InMemoryCache::new())));
    let resume_writer = Arc::new(FileRolloutWriter::create(&new_rollout_path).await.unwrap());
    let resumed_output =
        resume_from_rollout(&rollout_path, registry, resume_cache.clone(), resume_writer)
            .await
            .unwrap();

    assert_eq!(resumed_output, first_output);
    assert_eq!(first_output, json!("hello world"));
    assert_eq!(tool.calls(), 2);
    assert_eq!(resume_cache.puts(), 0);
}

#[tokio::test]
async fn failed_plan_records_plan_failed_in_rollout() {
    let dir = tempdir().unwrap();
    let rollout_path = dir.path().join("failed.jsonl");
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FailingTool::new()));
    let plan = failing_plan();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let writer = Arc::new(FileRolloutWriter::create(&rollout_path).await.unwrap());

    let err = execute_with_rollout(&compiled, registry, cache, writer)
        .await
        .unwrap_err();

    assert!(matches!(err, ExecError::ToolFailed { .. }));
    let contents = tokio::fs::read_to_string(&rollout_path).await.unwrap();
    let events = contents
        .lines()
        .map(|line| serde_json::from_str::<RolloutEvent>(line).unwrap())
        .collect::<Vec<_>>();
    assert!(matches!(
        events.last(),
        Some(RolloutEvent::PlanFailed { error, .. }) if error.contains("boom")
    ));
}

#[tokio::test]
async fn resume_from_rollout_reexecutes_all_nodes_when_tool_version_changes() {
    let dir = tempdir().unwrap();
    let rollout_path = dir.path().join("rollout.jsonl");
    let new_rollout_path = dir.path().join("resume.jsonl");
    let first_tool = Arc::new(CountingTextTool::new("1.0.0"));
    let mut registry = ToolRegistry::new();
    registry.register(first_tool);
    let plan = two_node_plan();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let first_writer = Arc::new(FileRolloutWriter::create(&rollout_path).await.unwrap());

    execute_with_rollout(&compiled, registry, cache, first_writer)
        .await
        .unwrap();

    let bumped_tool = Arc::new(CountingTextTool::new("2.0.0"));
    let mut bumped_registry = ToolRegistry::new();
    bumped_registry.register(bumped_tool.clone());
    let bumped_registry = Arc::new(bumped_registry);
    let resume_cache = Arc::new(InMemoryCache::new());
    let resume_writer = Arc::new(FileRolloutWriter::create(&new_rollout_path).await.unwrap());

    let output = resume_from_rollout(&rollout_path, bumped_registry, resume_cache, resume_writer)
        .await
        .unwrap();

    assert_eq!(output, json!("hello world"));
    assert_eq!(bumped_tool.calls(), 2);
}

#[tokio::test]
async fn resume_from_failed_rollout_returns_plan_failed_error() {
    let dir = tempdir().unwrap();
    let rollout_path = dir.path().join("failed.jsonl");
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FailingTool::new()));
    let plan = failing_plan();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let writer = Arc::new(FileRolloutWriter::create(&rollout_path).await.unwrap());
    let _ = execute_with_rollout(&compiled, registry.clone(), cache, writer).await;
    let resume_writer = Arc::new(
        FileRolloutWriter::create(dir.path().join("resume.jsonl"))
            .await
            .unwrap(),
    );

    let err = resume_from_rollout(
        &rollout_path,
        registry,
        Arc::new(InMemoryCache::new()),
        resume_writer,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, ResumeError::PlanFailed(error) if error.contains("boom")));
}
