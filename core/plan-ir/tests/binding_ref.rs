use codey_plan_ir::Binding;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn ref_roundtrips() {
    let b = Binding::Ref {
        r#ref: codey_plan_ir::binding::RefTarget {
            node: "readme".into(),
            path: "$.content".into(),
        },
    };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"ref": {"node": "readme", "path": "$.content"}}));
    let parsed: Binding = serde_json::from_value(s).unwrap();
    assert_eq!(parsed, b);
}
