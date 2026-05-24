use std::path::Path;

use async_trait::async_trait;
use codey_plan_ir::Plan;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RolloutEvent {
    PlanStarted {
        plan: Plan,
        started_at_unix_ms: i64,
    },
    NodeStarted {
        node_id: String,
        inputs: JsonValue,
        cache_key: Option<String>,
        started_at_unix_ms: i64,
    },
    NodeCompleted {
        node_id: String,
        output: JsonValue,
        tool_version: String,
        exec_ms: u64,
        cache_hit: bool,
        completed_at_unix_ms: i64,
    },
    NodeFailed {
        node_id: String,
        error: String,
        failed_at_unix_ms: i64,
    },
    PlanCompleted {
        output: JsonValue,
        completed_at_unix_ms: i64,
    },
    PlanFailed {
        error: String,
        failed_at_unix_ms: i64,
    },
}

#[async_trait]
pub trait RolloutWriter: Send + Sync {
    async fn write(&self, event: RolloutEvent);
}

pub struct FileRolloutWriter {
    inner: Mutex<tokio::fs::File>,
}

impl FileRolloutWriter {
    pub async fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let file = tokio::fs::File::create(path).await?;
        Ok(Self {
            inner: Mutex::new(file),
        })
    }
}

#[async_trait]
impl RolloutWriter for FileRolloutWriter {
    async fn write(&self, event: RolloutEvent) {
        let Ok(mut line) = serde_json::to_string(&event) else {
            return;
        };
        line.push('\n');

        let mut file = self.inner.lock().await;
        let _ = file.write_all(line.as_bytes()).await;
        let _ = file.flush().await;
    }
}

pub struct NullRolloutWriter;

#[async_trait]
impl RolloutWriter for NullRolloutWriter {
    async fn write(&self, _event: RolloutEvent) {}
}
