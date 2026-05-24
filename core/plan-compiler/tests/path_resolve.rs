use codey_plan_compiler::path_resolve::{resolve_path_schema, resolve_path_type};
use serde_json::json;

#[test]
fn resolves_top_level_string() {
    let schema = json!({
        "type": "object",
        "properties": {"content": {"type": "string"}},
        "required": ["content"]
    });
    let t = resolve_path_type(&schema, "$.content").unwrap();
    assert_eq!(t, "string");
}

#[test]
fn resolves_nested_array_element() {
    let schema = json!({
        "type": "object",
        "properties": {"items": {"type": "array", "items": {"type": "number"}}}
    });
    let t = resolve_path_type(&schema, "$.items").unwrap();
    assert_eq!(t, "array");
}

#[test]
fn fails_on_unknown_path() {
    let schema = json!({"type": "object", "properties": {"a": {"type": "string"}}});
    assert!(resolve_path_type(&schema, "$.missing").is_err());
}

#[test]
fn path_resolves_to_full_object_schema() {
    let schema = json!({
        "type": "object",
        "properties": {
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"}
                    }
                }
            }
        }
    });

    let resolved = resolve_path_schema(&schema, "$.items[*]").unwrap();

    assert_eq!(resolved["type"], "object");
    assert_eq!(resolved["properties"]["name"]["type"], "string");
}
