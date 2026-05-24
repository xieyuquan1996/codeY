use std::collections::HashMap;

use serde_json::Value as JsonValue;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("path not in allowlist: {0}")]
    PathNotAllowed(String),
    #[error("other: {0}")]
    Other(String),
}

#[derive(Debug, Error, PartialEq)]
pub enum EvalError {
    #[error("ref points to unknown node: {0}")]
    NoSuchRef(String),
    #[error("local ref not found in scope: {0}")]
    NoSuchLocal(String),
    #[error("path {path} does not exist in {target}")]
    NoSuchPath { target: String, path: String },
    #[error("all coalesce branches failed")]
    CoalesceAllFailed,
    #[error("type mismatch: expected {expected}, found {found}")]
    TypeMismatch { expected: String, found: String },
}

#[derive(Debug, Error)]
pub enum ExecError {
    #[error("unknown node: {0}")]
    UnknownNode(String),
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    #[error("tool failed for node {node}: {source}")]
    ToolFailed { node: String, source: ToolError },
    #[error("input eval failed for node {node}: {source}")]
    EvalFailed { node: String, source: EvalError },
    #[error("output schema mismatch for node {node}: expected {expected}, got {found}")]
    OutputSchemaMismatch {
        node: String,
        expected: String,
        found: String,
    },
    #[error("retries exhausted for node {node} after {tries} tries: {source}")]
    RetriesExhausted {
        node: String,
        tries: u32,
        source: ToolError,
    },
    #[error("ask_model requested for node {node}: {source}")]
    AskModel {
        node: String,
        source: ToolError,
        partial_outputs: HashMap<String, JsonValue>,
    },
    #[error("unsupported error policy for node {node}: {policy}")]
    UnsupportedErrorPolicy { node: String, policy: String },
    #[error("executor task failed: {0}")]
    Join(String),
}
