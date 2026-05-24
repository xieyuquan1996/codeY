use codey_plan_compiler::{StaticToolCatalog, ToolSchema, compile};
use codey_plan_ir::{Plan, ToolRef};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

fn cat() -> StaticToolCatalog {
    StaticToolCatalog::from_iter([
        (
            ToolRef::from("fs.read"),
            ToolSchema {
                input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
                output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
                pure: true,
                version: "0.1.0".into(),
            },
        ),
        (
            ToolRef::from("text.concat"),
            ToolSchema {
                input: json!({"type": "object", "properties": {"first": {"type": "string"}, "second": {"type": "string"}}, "required": ["first", "second"]}),
                output: json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}),
                pure: true,
                version: "0.1.0".into(),
            },
        ),
    ])
}

#[test]
fn golden_readme_blob() {
    let raw = include_str!("../../plan-ir/tests/golden_fixtures/readme_blob.json");
    let plan: Plan = serde_json::from_str(raw).unwrap();
    let compiled = compile(&plan, &cat()).unwrap();
    let expected: Value =
        serde_json::from_str(include_str!("golden_fixtures/readme_blob.expected.json")).unwrap();
    let got = json!({ "levels": compiled.levels });
    assert_eq!(got, expected);
}
