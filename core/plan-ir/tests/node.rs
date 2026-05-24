use codey_plan_ir::{Binding, CachePolicy, ErrorPolicy, Node, ToolRef};
use indexmap::IndexMap;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn node_minimal_roundtrips() {
    let s = json!({
        "id": "readme",
        "tool": "fs.read",
        "inputs": {"path": {"lit": "README.md"}}
    });
    let n: Node = serde_json::from_value(s.clone()).unwrap();
    assert_eq!(n.id, "readme");
    assert_eq!(n.tool, ToolRef::from("fs.read"));
    assert_eq!(n.cache, CachePolicy::default());
    assert_eq!(n.on_error, ErrorPolicy::default());
}

#[test]
fn node_with_all_fields() {
    let n = Node {
        id: "shell".into(),
        tool: ToolRef::from("shell.run"),
        inputs: {
            let mut m = IndexMap::new();
            m.insert("cmd".into(), Binding::Lit { lit: json!("ls") });
            m
        },
        cache: CachePolicy::None,
        on_error: ErrorPolicy::Retry { times: 3 },
        timeout_ms: Some(5000),
        label: Some("list files".into()),
    };
    let s = serde_json::to_value(&n).unwrap();
    let back: Node = serde_json::from_value(s).unwrap();
    assert_eq!(back, n);
}
