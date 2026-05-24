use codey_plan_ir::ToolRef;
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum CompileError {
    #[error("duplicate node id: {0}")]
    DuplicateNodeId(String),
    #[error("ref points to unknown node: {0}")]
    UnknownNodeRef(String),
    #[error("unknown local ref: {0}")]
    UnknownLocalRef(String),
    #[error("local path {path} does not exist in local {name}")]
    UnknownLocalPath { name: String, path: String },
    #[error("ref points to nonexistent path {path} in node {node}")]
    UnknownNodePath { node: String, path: String },
    #[error("cycle detected involving node: {0}")]
    Cycle(String),
    #[error("unknown tool: {0:?}")]
    UnknownTool(ToolRef),
    #[error("input field `{field}` missing for tool {tool:?}")]
    MissingInput { tool: ToolRef, field: String },
    #[error("input field `{field}` is not declared for tool {tool:?}")]
    UnknownInputField { tool: ToolRef, field: String },
    #[error("input field `{field}` has type {got}, expected {expected} for tool {tool:?}")]
    InputTypeMismatch {
        tool: ToolRef,
        field: String,
        got: String,
        expected: String,
    },
    #[error("coalesce branch has type {found}, expected {expected}")]
    CoalesceTypeMismatch { expected: String, found: String },
    #[error("when.cond must resolve to boolean, got {0}")]
    WhenCondNotBool(String),
    #[error("map.over must resolve to array, got {0}")]
    MapOverNotArray(String),
}
