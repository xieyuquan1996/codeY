use codey_plan_compiler::{CompileError, validator::check_unique_ids};
use codey_plan_ir::Plan;
use serde_json::json;

fn plan(value: serde_json::Value) -> Plan {
    serde_json::from_value(value).unwrap()
}

#[test]
fn unique_ids_ok() {
    let p = plan(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "b", "tool": "x", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert_eq!(check_unique_ids(&p), Ok(()));
}

#[test]
fn duplicate_ids_err() {
    let p = plan(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "a", "tool": "y", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert_eq!(
        check_unique_ids(&p),
        Err(CompileError::DuplicateNodeId("a".into()))
    );
}
