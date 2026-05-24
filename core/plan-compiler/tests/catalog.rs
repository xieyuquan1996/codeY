use codey_plan_compiler::tool_catalog::{StaticToolCatalog, ToolCatalog, ToolSchema};
use codey_plan_ir::ToolRef;
use serde_json::json;

#[test]
fn static_catalog_lookup() {
    let cat = StaticToolCatalog::from_iter([(
        ToolRef::from("fs.read"),
        ToolSchema {
            input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
            output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
            pure: true,
            version: "0.1.0".into(),
        },
    )]);
    let s = cat.lookup(&ToolRef::from("fs.read")).expect("should exist");
    assert!(s.pure);
    assert!(cat.lookup(&ToolRef::from("nonexistent")).is_none());
}
