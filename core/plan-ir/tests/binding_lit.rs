use codey_plan_ir::Binding;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn lit_string_roundtrips() {
    let b = Binding::Lit {
        lit: json!("hello"),
    };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"lit": "hello"}));
    let parsed: Binding = serde_json::from_value(s).unwrap();
    assert_eq!(parsed, b);
}

#[test]
fn lit_object_roundtrips() {
    let b = Binding::Lit {
        lit: json!({"k": 1, "v": [true, null]}),
    };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"lit": {"k": 1, "v": [true, null]}}));
}
