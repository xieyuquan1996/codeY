use codey_plan_ir::Binding;
use serde_json::json;

#[test]
fn when_with_then_only() {
    let b: Binding = serde_json::from_value(json!({
        "when": {
            "cond": {"ref": {"node": "check", "path": "$.ok"}},
            "then": {"lit": "yes"}
        }
    }))
    .unwrap();
    match b {
        Binding::When { when } => {
            assert!(when.else_branch.is_none());
        }
        _ => panic!("expected when"),
    }
}

#[test]
fn when_with_then_and_else() {
    let b: Binding = serde_json::from_value(json!({
        "when": {
            "cond": {"lit": true},
            "then": {"lit": "yes"},
            "else": {"lit": "no"}
        }
    }))
    .unwrap();
    let s = serde_json::to_value(&b).unwrap();
    assert!(s["when"]["else"].is_object());
}
