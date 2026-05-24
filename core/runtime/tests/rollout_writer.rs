use codey_plan_ir::Plan;
use codey_runtime::{FileRolloutWriter, RolloutEvent, RolloutWriter};
use serde_json::json;
use tempfile::tempdir;

#[tokio::test]
async fn file_rollout_writer_writes_jsonl_events_round_trip() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("rollout.jsonl");
    let writer = FileRolloutWriter::create(&path).await.unwrap();
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [],
        "output": { "lit": "done" }
    }))
    .unwrap();
    let events = vec![
        RolloutEvent::PlanStarted {
            plan,
            started_at_unix_ms: 1,
        },
        RolloutEvent::NodeStarted {
            node_id: "n1".into(),
            inputs: json!({ "text": "hello" }),
            cache_key: Some("cache-key".into()),
            started_at_unix_ms: 2,
        },
        RolloutEvent::PlanCompleted {
            output: json!("done"),
            completed_at_unix_ms: 3,
        },
    ];

    for event in &events {
        writer.write(event.clone()).await;
    }

    let contents = tokio::fs::read_to_string(&path).await.unwrap();
    let decoded = contents
        .lines()
        .map(|line| serde_json::from_str::<RolloutEvent>(line).unwrap())
        .collect::<Vec<_>>();

    assert_eq!(decoded, events);
}
