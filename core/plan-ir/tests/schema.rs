use codey_plan_ir::schema::plan_json_schema;
use serde_json::Value;

#[test]
fn schema_generates_and_is_valid_json() {
    let s = plan_json_schema();
    let v: Value = serde_json::to_value(&s).unwrap();
    assert!(v.is_object());
    assert!(v["$schema"].is_string());
    assert!(v["properties"]["nodes"].is_object());
}

#[test]
fn schema_includes_five_binding_variants() {
    let s = plan_json_schema();
    let v: Value = serde_json::to_value(&s).unwrap();
    let dumped = serde_json::to_string(&v).unwrap();
    for kw in ["lit", "ref", "coalesce", "when", "map"] {
        assert!(dumped.contains(kw), "schema missing binding kind: {kw}");
    }
}
