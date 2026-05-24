use codey_plan_compiler::{CompileError, StaticToolCatalog, ToolSchema, compile};
use codey_plan_ir::{Plan, ToolRef};
use serde_json::json;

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
fn end_to_end_compile_on_readme_blob_fixture() {
    let raw = include_str!("../../plan-ir/tests/golden_fixtures/readme_blob.json");
    let plan: Plan = serde_json::from_str(raw).unwrap();
    let compiled = compile(&plan, &cat()).expect("should compile");
    assert_eq!(compiled.levels.len(), 2);
    assert_eq!(compiled.levels[0].len(), 2);
    assert_eq!(compiled.levels[1], vec!["blob"]);
}

#[test]
fn compile_propagates_duplicate_id_error() {
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "fs.read", "inputs": {"path": {"lit": "x"}}},
            {"id": "a", "tool": "fs.read", "inputs": {"path": {"lit": "y"}}}
        ],
        "output": {"lit": null}
    }))
    .unwrap();
    assert_eq!(
        compile(&plan, &cat()),
        Err(CompileError::DuplicateNodeId("a".into()))
    );
}

#[test]
fn compile_rejects_unknown_ref_in_output() {
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [],
        "output": {"ref": {"node": "missing", "path": "$.x"}}
    }))
    .unwrap();
    assert_eq!(
        compile(&plan, &cat()),
        Err(CompileError::UnknownNodeRef("missing".into()))
    );
}
