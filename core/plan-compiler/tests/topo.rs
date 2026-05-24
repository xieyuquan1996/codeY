use codey_plan_compiler::{CompileError, topo::topo_levels};
use codey_plan_ir::Plan;
use serde_json::json;

fn p(v: serde_json::Value) -> Plan {
    serde_json::from_value(v).unwrap()
}

#[test]
fn independent_nodes_same_level() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "b", "tool": "x", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    let levels = topo_levels(&plan).unwrap();
    assert_eq!(levels.len(), 1);
    assert_eq!(levels[0].len(), 2);
}

#[test]
fn chain_two_levels() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "b", "tool": "x", "inputs": {"in": {"ref": {"node": "a", "path": "$"}}}}
        ],
        "output": {"ref": {"node": "b", "path": "$"}}
    }));
    let levels = topo_levels(&plan).unwrap();
    assert_eq!(levels, vec![vec!["a".to_string()], vec!["b".to_string()]]);
}

#[test]
fn cycle_rejected() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {"in": {"ref": {"node": "b", "path": "$"}}}},
            {"id": "b", "tool": "x", "inputs": {"in": {"ref": {"node": "a", "path": "$"}}}}
        ],
        "output": {"lit": null}
    }));
    assert!(matches!(topo_levels(&plan), Err(CompileError::Cycle(_))));
}

#[test]
fn unknown_ref_rejected() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {"in": {"ref": {"node": "ghost", "path": "$"}}}}
        ],
        "output": {"lit": null}
    }));
    assert_eq!(
        topo_levels(&plan),
        Err(CompileError::UnknownNodeRef("ghost".into()))
    );
}

#[test]
fn topo_does_not_treat_local_as_node_ref() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "list",
                "tool": "fs.glob",
                "inputs": {
                    "pattern": {
                        "lit": "**/*.rs"
                    }
                }
            }
        ],
        "output": {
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
    }));
    let levels = topo_levels(&plan).unwrap();
    assert_eq!(levels, vec![vec!["list".to_string()]]);
}
