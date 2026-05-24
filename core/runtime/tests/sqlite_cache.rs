use codey_runtime::{Cache, CacheEntry, SqliteCache};
use serde_json::{Value as JsonValue, json};
use tempfile::tempdir;

fn entry_with_output(output: JsonValue) -> CacheEntry {
    CacheEntry {
        output,
        tool_version: "0.1.0".into(),
        exec_ms: 5,
        created_at_unix_ms: 123,
    }
}

#[tokio::test]
async fn put_then_get_returns_entry() {
    let cache = SqliteCache::in_memory().unwrap();
    cache
        .put("k1".into(), entry_with_output(json!({ "v": 1 })))
        .await;

    let got = cache.get("k1").await.unwrap();

    assert_eq!(got.output, json!({ "v": 1 }));
    assert_eq!(got.tool_version, "0.1.0");
    assert_eq!(got.exec_ms, 5);
    assert_eq!(got.created_at_unix_ms, 123);
}

#[tokio::test]
async fn get_unknown_key_is_none() {
    let cache = SqliteCache::in_memory().unwrap();

    assert!(cache.get("nope").await.is_none());
}

#[tokio::test]
async fn entries_persist_across_reopens() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("c.db");
    {
        let cache = SqliteCache::new(&path).unwrap();
        cache
            .put("k".into(), entry_with_output(json!({ "persisted": true })))
            .await;
    }

    let cache = SqliteCache::new(&path).unwrap();
    let got = cache.get("k").await.unwrap();

    assert_eq!(got.output, json!({ "persisted": true }));
    assert_eq!(got.created_at_unix_ms, 123);
}

#[tokio::test]
async fn put_with_same_key_replaces() {
    let cache = SqliteCache::in_memory().unwrap();
    cache.put("k".into(), entry_with_output(json!(1))).await;
    cache.put("k".into(), entry_with_output(json!(2))).await;

    assert_eq!(cache.get("k").await.unwrap().output, json!(2));
}
