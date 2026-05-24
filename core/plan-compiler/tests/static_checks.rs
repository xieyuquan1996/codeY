use codey_plan_compiler::{
    CompileError, StaticToolCatalog, ToolSchema, compile, static_checks::check_plan_types,
};
use codey_plan_ir::{Plan, ToolRef};
use serde_json::json;

fn make_catalog() -> StaticToolCatalog {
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
            ToolRef::from("fs.glob"),
            ToolSchema {
                input: json!({"type": "object", "properties": {"pattern": {"type": "string"}}, "required": ["pattern"]}),
                output: json!({"type": "object", "properties": {"paths": {"type": "array", "items": {"type": "string"}}}, "required": ["paths"]}),
                pure: true,
                version: "0.1.0".into(),
            },
        ),
        (
            ToolRef::from("json.identity"),
            ToolSchema {
                input: json!({"type": "object", "properties": {"items": {"type": "any"}}, "required": ["items"]}),
                output: json!({"type": "object", "properties": {"items": {"type": "any"}}, "required": ["items"]}),
                pure: true,
                version: "0.1.0".into(),
            },
        ),
        (
            ToolRef::from("json.string_array_identity"),
            ToolSchema {
                input: json!({"type": "object", "properties": {"items": {"type": "array", "items": {"type": "string"}}}, "required": ["items"]}),
                output: json!({"type": "object", "properties": {"items": {"type": "array", "items": {"type": "string"}}}, "required": ["items"]}),
                pure: true,
                version: "0.1.0".into(),
            },
        ),
        (
            ToolRef::from("people.list"),
            ToolSchema {
                input: json!({"type": "object", "properties": {}, "required": []}),
                output: json!({
                    "type": "object",
                    "properties": {
                        "people": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": {"type": "string"}
                                }
                            }
                        }
                    },
                    "required": ["people"]
                }),
                pure: true,
                version: "0.1.0".into(),
            },
        ),
    ])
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

#[test]
fn local_outside_map_in_node_input_errors() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "a",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "local": {
                            "name": "p",
                            "path": "$"
                        }
                    }
                }
            }
        ],
        "output": {
            "lit": null
        }
    }));
    assert!(matches!(
        compile(&plan, &cat),
        Err(CompileError::UnknownLocalRef(ref n)) if n == "p"
    ));
}

#[test]
fn local_outside_map_in_plan_output_errors() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "a",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "lit": "x"
                    }
                }
            }
        ],
        "output": {
            "local": {
                "name": "p",
                "path": "$"
            }
        }
    }));
    assert!(matches!(
        compile(&plan, &cat),
        Err(CompileError::UnknownLocalRef(ref n)) if n == "p"
    ));
}

#[test]
fn local_inside_map_resolves_to_element_schema() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "list",
                "tool": "fs.glob",
                "inputs": {
                    "pattern": {
                        "lit": "src/**/*.rs"
                    }
                }
            },
            {
                "id": "wrap",
                "tool": "json.string_array_identity",
                "inputs": {
                    "items": {
                        "map": {
                            "over": {
                                "ref": {
                                    "node": "list",
                                    "path": "$.paths"
                                }
                            },
                            "as": "p",
                            "do": {
                                "local": {
                                    "name": "p",
                                    "path": "$"
                                }
                            }
                        }
                    }
                }
            }
        ],
        "output": {
            "ref": {
                "node": "wrap",
                "path": "$.items"
            }
        }
    }));
    assert_eq!(compile(&plan, &cat).map(|_| ()), Ok(()));
}

#[test]
fn local_with_invalid_path_in_element_type_errors() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "list",
                "tool": "people.list",
                "inputs": {}
            },
            {
                "id": "wrap",
                "tool": "json.identity",
                "inputs": {
                    "items": {
                        "map": {
                            "over": {
                                "ref": {
                                    "node": "list",
                                    "path": "$.people"
                                }
                            },
                            "as": "person",
                            "do": {
                                "local": {
                                    "name": "person",
                                    "path": "$.nonexistent"
                                }
                            }
                        }
                    }
                }
            }
        ],
        "output": {"lit": null}
    }));

    assert_eq!(
        compile(&plan, &cat),
        Err(CompileError::UnknownLocalPath {
            name: "person".into(),
            path: "$.nonexistent".into()
        })
    );
}

#[test]
fn when_then_else_type_mismatch_errors() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "r",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "when": {
                            "cond": {"lit": true},
                            "then": {"lit": "x"},
                            "else": {"lit": 1}
                        }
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
fn when_without_else_returns_then_type() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "r",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "when": {
                            "cond": {"lit": true},
                            "then": {"lit": "x"}
                        }
                    }
                }
            }
        ],
        "output": {"lit": null}
    }));

    assert_eq!(check_plan_types(&plan, &cat), Ok(()));
}

#[test]
fn when_with_else_resolves_to_common_type() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "source",
                "tool": "fs.read",
                "inputs": {
                    "path": {"lit": "source.txt"}
                }
            },
            {
                "id": "r",
                "tool": "fs.read",
                "inputs": {
                    "path": {
                        "when": {
                            "cond": {"lit": false},
                            "then": {"lit": "fallback.txt"},
                            "else": {
                                "ref": {
                                    "node": "source",
                                    "path": "$.content"
                                }
                            }
                        }
                    }
                }
            }
        ],
        "output": {"lit": null}
    }));

    assert_eq!(check_plan_types(&plan, &cat), Ok(()));
}

#[test]
fn unknown_input_field_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "r",
                "tool": "fs.read",
                "inputs": {
                    "path": {"lit": "x"},
                    "mode": {"lit": "text"}
                }
            }
        ],
        "output": {"lit": null}
    }));

    assert_eq!(
        check_plan_types(&plan, &cat),
        Err(CompileError::UnknownInputField {
            tool: ToolRef::from("fs.read"),
            field: "mode".into()
        })
    );
}
