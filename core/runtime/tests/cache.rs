use codey_runtime::cache::{Cache, CacheEntry, InMemoryCache, cache_key};
use serde_json::json;

#[tokio::test]
async fn memory_cache_put_then_get() {
    let cache = InMemoryCache::new();
    let entry = CacheEntry {
        output: json!({ "text": "hello" }),
        tool_version: "0.1.0".into(),
        exec_ms: 7,
        created_at_unix_ms: 0,
    };

    cache.put("k".into(), entry.clone()).await;

    assert_eq!(cache.get("k").await, Some(entry));
    assert_eq!(cache.get("missing").await, None);
}

#[test]
fn cache_key_changes_with_inputs() {
    let a = cache_key("text.concat", "0.1.0", &json!({ "first": "a" }));
    let b = cache_key("text.concat", "0.1.0", &json!({ "first": "b" }));

    assert_ne!(a, b);
}

#[test]
fn cache_key_canonicalizes_object_key_order() {
    let a = cache_key("text.concat", "0.1.0", &json!({ "a": 1, "b": 2 }));
    let b = cache_key("text.concat", "0.1.0", &json!({ "b": 2, "a": 1 }));

    assert_eq!(a, b);
}
