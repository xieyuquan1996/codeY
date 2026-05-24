use codey_plan_ir::Binding;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn coalesce_roundtrips() {
    let b = Binding::Coalesce {
        coalesce: vec![
            Binding::Lit { lit: json!(null) },
            Binding::Lit {
                lit: json!("fallback"),
            },
        ],
    };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"coalesce": [{"lit": null}, {"lit": "fallback"}]}));
}

#[test]
fn coalesce_can_nest_refs() {
    let b: Binding = serde_json::from_value(json!({
        "coalesce": [
            {"ref": {"node": "a", "path": "$.x"}},
            {"lit": "default"}
        ]
    }))
    .unwrap();
    match b {
        Binding::Coalesce { coalesce } => assert_eq!(coalesce.len(), 2),
        _ => panic!("expected coalesce"),
    }
}
