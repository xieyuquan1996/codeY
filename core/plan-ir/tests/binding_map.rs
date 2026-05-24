use codey_plan_ir::Binding;
use serde_json::json;

#[test]
fn map_roundtrips() {
    let b: Binding = serde_json::from_value(json!({
        "map": {
            "over": {"ref": {"node": "files", "path": "$.list"}},
            "as": "file",
            "do": {"ref": {"node": "$file", "path": "$.size"}}
        }
    }))
    .unwrap();
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s["map"]["as"], "file");
}
