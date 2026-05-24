use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::builtins::register_builtins;
use codey_runtime::{Cache, CacheEntry, SqliteCache, ToolRegistry, execute};
use serde_json::json;
use tempfile::tempdir;

fn hello_world_plan(readme: PathBuf, package: PathBuf) -> Plan {
    serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {
                "id": "readme",
                "tool": "fs.read",
                "inputs": { "path": { "lit": readme.display().to_string() } }
            },
            {
                "id": "package",
                "tool": "fs.read",
                "inputs": { "path": { "lit": package.display().to_string() } }
            },
            {
                "id": "concat",
                "tool": "text.concat",
                "inputs": {
                    "first": { "ref": { "node": "readme", "path": "$.content" } },
                    "second": { "ref": { "node": "package", "path": "$.content" } }
                }
            }
        ],
        "output": { "ref": { "node": "concat", "path": "$.text" } }
    }))
    .unwrap()
}

fn make_registry(root: PathBuf) -> ToolRegistry {
    let allowed_roots = Arc::new(vec![root]);
    let mut registry = ToolRegistry::new();
    register_builtins(&mut registry, allowed_roots);
    registry
}

#[tokio::test]
async fn sqlite_cache_hits_across_two_executions() {
    let dir = tempdir().unwrap();
    let readme = dir.path().join("README.md");
    let package = dir.path().join("package.json");
    std::fs::write(&readme, "hello").unwrap();
    std::fs::write(&package, r#"{"name":"x"}"#).unwrap();
    let cache_path = dir.path().join("cache.db");

    let registry = make_registry(dir.path().to_path_buf());
    let compiled = compile(&hello_world_plan(readme, package), &registry).unwrap();
    let registry = Arc::new(registry);

    let cache = Arc::new(SqliteCache::new(&cache_path).unwrap());
    let out1 = execute(&compiled, registry.clone(), cache).await.unwrap();

    let inner = Arc::new(SqliteCache::new(&cache_path).unwrap());
    let counting = Arc::new(CountingSqliteCache::new(inner));
    let out2 = execute(&compiled, registry, counting.clone())
        .await
        .unwrap();

    assert_eq!(out1, out2);
    assert_eq!(counting.puts(), 0);
}

struct CountingSqliteCache {
    inner: Arc<SqliteCache>,
    puts: AtomicUsize,
}

impl CountingSqliteCache {
    fn new(inner: Arc<SqliteCache>) -> Self {
        Self {
            inner,
            puts: AtomicUsize::new(0),
        }
    }

    fn puts(&self) -> usize {
        self.puts.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Cache for CountingSqliteCache {
    async fn get(&self, key: &str) -> Option<CacheEntry> {
        self.inner.get(key).await
    }

    async fn put(&self, key: String, entry: CacheEntry) {
        self.puts.fetch_add(1, Ordering::SeqCst);
        self.inner.put(key, entry).await;
    }
}
