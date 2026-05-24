use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::builtins::register_builtins;
use codey_runtime::{Cache, CacheEntry, ExecError, InMemoryCache, RuntimeConfig, ToolError};
use codey_runtime::{ToolRegistry, execute};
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

fn registry_and_cfg(root: PathBuf) -> (ToolRegistry, RuntimeConfig) {
    let allowed_roots = Arc::new(vec![root]);
    let mut registry = ToolRegistry::new();
    register_builtins(&mut registry, allowed_roots.clone());
    (registry, RuntimeConfig { allowed_roots })
}

#[tokio::test]
async fn hello_world_reads_two_files_and_concats_contents() {
    let dir = tempdir().unwrap();
    let readme = dir.path().join("README.md");
    let package = dir.path().join("package.json");
    std::fs::write(&readme, "hello").unwrap();
    std::fs::write(&package, r#"{"name":"x"}"#).unwrap();
    let (registry, cfg) = registry_and_cfg(dir.path().to_path_buf());
    let compiled = compile(&hello_world_plan(readme, package), &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let output = execute(&compiled, registry, cache, &cfg).await.unwrap();

    assert_eq!(output, json!(r#"hello{"name":"x"}"#));
}

#[tokio::test]
async fn second_run_hits_cache_without_putting_entries() {
    let dir = tempdir().unwrap();
    let readme = dir.path().join("README.md");
    let package = dir.path().join("package.json");
    std::fs::write(&readme, "hello").unwrap();
    std::fs::write(&package, r#"{"name":"x"}"#).unwrap();
    let (registry, cfg) = registry_and_cfg(dir.path().to_path_buf());
    let compiled = compile(&hello_world_plan(readme, package), &registry).unwrap();
    let registry = Arc::new(registry);
    let base = Arc::new(InMemoryCache::new());

    execute(&compiled, registry.clone(), base.clone(), &cfg)
        .await
        .unwrap();

    let counting = Arc::new(CountingCache::new(base));
    execute(&compiled, registry, counting.clone(), &cfg)
        .await
        .unwrap();

    assert_eq!(counting.puts(), 0);
}

#[tokio::test]
async fn path_allowlist_rejects_outside_file() {
    let allowed = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let outside_file = outside.path().join("secret.txt");
    std::fs::write(&outside_file, "secret").unwrap();
    let (registry, cfg) = registry_and_cfg(allowed.path().to_path_buf());
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [{
            "id": "read",
            "tool": "fs.read",
            "inputs": { "path": { "lit": outside_file.display().to_string() } }
        }],
        "output": { "ref": { "node": "read", "path": "$.content" } }
    }))
    .unwrap();
    let compiled = compile(&plan, &registry).unwrap();
    let registry = Arc::new(registry);
    let cache = Arc::new(InMemoryCache::new());
    let err = execute(&compiled, registry, cache, &cfg).await.unwrap_err();

    assert!(matches!(
        err,
        ExecError::ToolFailed {
            source: ToolError::PathNotAllowed(_),
            ..
        }
    ));
}

struct CountingCache {
    inner: Arc<InMemoryCache>,
    puts: AtomicUsize,
}

impl CountingCache {
    fn new(inner: Arc<InMemoryCache>) -> Self {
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
impl Cache for CountingCache {
    async fn get(&self, key: &str) -> Option<CacheEntry> {
        self.inner.get(key).await
    }

    async fn put(&self, key: String, entry: CacheEntry) {
        self.puts.fetch_add(1, Ordering::SeqCst);
        self.inner.put(key, entry).await;
    }
}
