use codey_plan_compiler::{
    CompileError, StaticToolCatalog, ToolSchema, static_checks::check_plan_types,
};
use codey_plan_ir::{Plan, ToolRef};
use serde_json::json;

fn make_catalog() -> StaticToolCatalog {
    StaticToolCatalog::from_iter([(
        ToolRef::from("fs.read"),
        ToolSchema {
            input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
            output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
            pure: true,
            version: "0.1.0".into(),
        },
    )])
}

fn p(v: serde_json::Value) -> Plan {
    serde_json::from_value(v).unwrap()
}

#[test]
fn ok_plan_typechecks() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "fs.read", "inputs": {"path": {"lit": "x"}}}
        ],
        "output": {"ref": {"node": "r", "path": "$.content"}}
    }));
    assert_eq!(check_plan_types(&plan, &cat), Ok(()));
}

#[test]
fn missing_required_input_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "fs.read", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert!(matches!(check_plan_types(&plan, &cat),
        Err(CompileError::MissingInput { field, .. }) if field == "path"));
}

#[test]
fn unknown_tool_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "ghost.fn", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert!(matches!(
        check_plan_types(&plan, &cat),
        Err(CompileError::UnknownTool(_))
    ));
}

#[test]
fn unknown_output_ref_path_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "fs.read", "inputs": {"path": {"lit": "x"}}}
        ],
        "output": {"ref": {"node": "r", "path": "$.missing"}}
    }));
    assert_eq!(
        check_plan_types(&plan, &cat),
        Err(CompileError::UnknownNodePath {
            node: "r".into(),
            path: "$.missing".into()
        })
    );
}

#[test]
fn coalesce_mixed_branch_types_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "r",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "coalesce": [
                            {"lit": "fallback"},
                            {"lit": 42}
                        ]
                    }
                }
            }
        ],
        "output": {"lit": null}
    }));
    assert_eq!(
        check_plan_types(&plan, &cat),
        Err(CompileError::CoalesceTypeMismatch {
            expected: "string".into(),
            found: "number".into()
        })
    );
}

#[test]
fn coalesce_all_string_branches_accepted_as_string_input() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "r",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "coalesce": [
                            {"lit": "primary"},
                            {"lit": "fallback"}
                        ]
                    }
                }
            }
        ],
        "output": {"lit": null}
    }));
    assert_eq!(check_plan_types(&plan, &cat), Ok(()));
}
