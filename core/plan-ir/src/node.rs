use crate::binding::Binding;
use crate::policy::{CachePolicy, ErrorPolicy};
use crate::tool_ref::ToolRef;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Node {
    pub id: String,
    pub tool: ToolRef,
    #[serde(default)]
    pub inputs: IndexMap<String, Binding>,
    #[serde(default)]
    pub cache: CachePolicy,
    #[serde(default)]
    pub on_error: ErrorPolicy,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub timeout_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub label: Option<String>,
}
