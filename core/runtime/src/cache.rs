use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::Value as JsonValue;
use tokio::sync::RwLock;

#[async_trait]
pub trait Cache: Send + Sync {
    async fn get(&self, key: &str) -> Option<CacheEntry>;
    async fn put(&self, key: String, entry: CacheEntry);
}

#[derive(Clone, Debug, PartialEq)]
pub struct CacheEntry {
    pub output: JsonValue,
    pub tool_version: String,
    pub exec_ms: u64,
    pub created_at_unix_ms: i64,
}

#[derive(Default)]
pub struct InMemoryCache {
    inner: RwLock<HashMap<String, CacheEntry>>,
}

impl InMemoryCache {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl Cache for InMemoryCache {
    async fn get(&self, key: &str) -> Option<CacheEntry> {
        self.inner.read().await.get(key).cloned()
    }

    async fn put(&self, key: String, entry: CacheEntry) {
        self.inner.write().await.insert(key, entry);
    }
}

pub fn cache_key(tool_id: &str, tool_version: &str, inputs: &JsonValue) -> String {
    let canonical = serde_jcs::to_string(inputs).expect("json canonicalization should succeed");
    let mut hasher = blake3::Hasher::new();
    hasher.update(tool_id.as_bytes());
    hasher.update(b":");
    hasher.update(tool_version.as_bytes());
    hasher.update(b":");
    hasher.update(canonical.as_bytes());
    hasher.finalize().to_hex().to_string()
}
