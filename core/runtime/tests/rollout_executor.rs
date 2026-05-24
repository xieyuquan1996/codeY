use std::sync::Arc;

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::builtins::text_concat::TextConcat;
use codey_runtime::{
    InMemoryCache, RolloutEvent, RolloutWriter, ToolRegistry, execute_with_rollout,
};
use serde_json::json;
use tokio::sync::Mutex;

#[derive(Default)]
struct MemoryRolloutWriter {
    events: Mutex<Vec<RolloutEvent>>,
}

#[async_trait]
impl RolloutWriter for MemoryRolloutWriter {
    async fn write(&self, event: RolloutEvent) {
        self.events.lock().await.push(event);
    }
}

impl MemoryRolloutWriter {
    async fn events(&self) -> Vec<RolloutEvent> {
        self.events.lock().await.clone()
    }
}

#[tokio::test]
async fn execute_with_rollout_emits_plan_and_node_events() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(TextConcat::new()));
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "first",
                "tool": "text.concat",
                "inputs": {
                    "first": { "lit": "hello" },
                    "second": { "lit": " " }
                }
            },
            {
                "id": "second",
                "tool": "text.concat",
                "inputs": {
                    "first": { "ref": { "node": "first", "path": "$.text" } },
                    "second": { "lit": "world" }
                }
            }
        ],
        "output": { "ref": { "node": "second", "path": "$.text" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let writer = Arc::new(MemoryRolloutWriter::default());

    let output = execute_with_rollout(&compiled, registry, cache, writer.clone())
        .await
        .unwrap();

    assert_eq!(output, json!("hello world"));
    let events = writer.events().await;
    assert!(matches!(
        events.first(),
        Some(RolloutEvent::PlanStarted { .. })
    ));
    assert!(matches!(
        events.last(),
        Some(RolloutEvent::PlanCompleted { output, .. }) if output == &json!("hello world")
    ));

    let node_started = events
        .iter()
        .filter(|event| matches!(event, RolloutEvent::NodeStarted { .. }))
        .count();
    let node_completed = events
        .iter()
        .filter(|event| matches!(event, RolloutEvent::NodeCompleted { .. }))
        .count();
    assert_eq!(node_started, 2);
    assert_eq!(node_completed, 2);

    for node_id in ["first", "second"] {
        let started_at = events
            .iter()
            .position(|event| {
                matches!(event, RolloutEvent::NodeStarted { node_id: id, .. } if id == node_id)
            })
            .unwrap();
        let completed_at = events
            .iter()
            .position(|event| {
                matches!(event, RolloutEvent::NodeCompleted { node_id: id, cache_hit: false, .. } if id == node_id)
            })
            .unwrap();
        assert!(started_at < completed_at);
    }
}
