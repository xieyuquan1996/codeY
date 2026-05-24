use codey_plan_ir::{Plan, PlanMeta};
use serde_json::json;

#[test]
fn plan_minimal_parses() {
    let p: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "fs.read", "inputs": {"path": {"lit": "README.md"}}}
        ],
        "output": {"ref": {"node": "a", "path": "$.content"}}
    }))
    .unwrap();
    assert_eq!(p.version, "1.0");
    assert_eq!(p.nodes.len(), 1);
    assert_eq!(p.meta, PlanMeta::default());
}

#[test]
fn plan_rejects_unknown_version() {
    let r: Result<Plan, _> = serde_json::from_value(json!({
        "version": "2.0",
        "nodes": [],
        "output": {"lit": null}
    }));
    assert!(r.is_err(), "should reject unknown version");
}
