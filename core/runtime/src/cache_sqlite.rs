use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rusqlite::Connection;
use serde_json::Value as JsonValue;

use crate::cache::{Cache, CacheEntry};

const SCHEMA_V1: &str = "
    CREATE TABLE IF NOT EXISTS cache_v1 (
        key                TEXT PRIMARY KEY NOT NULL,
        output             BLOB NOT NULL,
        tool_version       TEXT NOT NULL,
        exec_ms            INTEGER NOT NULL,
        created_at_unix_ms INTEGER NOT NULL
    );
";

pub struct SqliteCache {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteCache {
    pub fn new(path: impl AsRef<Path>) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA_V1)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// In-memory sqlite, convenient for tests.
    pub fn in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA_V1)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
}

#[async_trait]
impl Cache for SqliteCache {
    async fn get(&self, key: &str) -> Option<CacheEntry> {
        let conn = self.conn.clone();
        let key = key.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().expect("sqlite mutex poisoned");
            conn.query_row(
                "SELECT output, tool_version, exec_ms, created_at_unix_ms
                 FROM cache_v1 WHERE key = ?1",
                [&key],
                |row| {
                    let blob: Vec<u8> = row.get(0)?;
                    let output: JsonValue = serde_json::from_slice(&blob).map_err(|source| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Blob,
                            Box::new(source),
                        )
                    })?;
                    Ok(CacheEntry {
                        output,
                        tool_version: row.get(1)?,
                        exec_ms: row.get::<_, i64>(2)? as u64,
                        created_at_unix_ms: row.get(3)?,
                    })
                },
            )
            .ok()
        })
        .await
        .ok()
        .flatten()
    }

    async fn put(&self, key: String, entry: CacheEntry) {
        let conn = self.conn.clone();
        let blob = match serde_json::to_vec(&entry.output) {
            Ok(blob) => blob,
            Err(_) => return,
        };
        let _ = tokio::task::spawn_blocking(move || {
            let conn = conn.lock().expect("sqlite mutex poisoned");
            conn.execute(
                "INSERT OR REPLACE INTO cache_v1
                 (key, output, tool_version, exec_ms, created_at_unix_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    key,
                    blob,
                    entry.tool_version,
                    entry.exec_ms as i64,
                    entry.created_at_unix_ms,
                ],
            )
        })
        .await;
    }
}
