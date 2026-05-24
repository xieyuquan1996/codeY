use codey_plan_ir::Binding;
use serde_json::json;

#[test]
fn local_roundtrips() {
    let raw = json!({ "local": { "name": "p", "path": "$.content" } });
    let b: Binding = serde_json::from_value(raw.clone()).unwrap();
    match &b {
        Binding::Local { local } => {
            assert_eq!(local.name, "p");
            assert_eq!(local.path, "$.content");
        }
        _ => panic!("expected Local"),
    }
    assert_eq!(serde_json::to_value(&b).unwrap(), raw);
}

#[test]
fn local_with_root_path() {
    let raw = json!({ "local": { "name": "x", "path": "$" } });
    let b: Binding = serde_json::from_value(raw.clone()).unwrap();
    assert!(matches!(b, Binding::Local { .. }));
    assert_eq!(serde_json::to_value(&b).unwrap(), raw);
}
