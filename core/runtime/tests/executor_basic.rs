use std::sync::Arc;

use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::ToolRegistry;
use codey_runtime::builtins::text_concat::TextConcat;
use codey_runtime::cache::InMemoryCache;
use codey_runtime::config::RuntimeConfig;
use codey_runtime::executor::execute;
use serde_json::json;

#[tokio::test]
async fn executor_runs_single_text_concat_node() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(TextConcat::new()));
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "concat",
            "tool": "text.concat",
            "inputs": {
                "first": { "lit": "hello" },
                "second": { "lit": " world" }
            }
        }],
        "output": { "ref": { "node": "concat", "path": "$.text" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    let cfg = RuntimeConfig {
        allowed_roots: Arc::new(vec![]),
    };

    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let output = execute(&compiled, registry, cache, &cfg).await.unwrap();

    assert_eq!(output, json!("hello world"));
}
