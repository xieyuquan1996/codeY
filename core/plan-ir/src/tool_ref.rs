use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct ToolRef(pub String);

impl From<&str> for ToolRef {
    fn from(s: &str) -> Self {
        ToolRef(s.into())
    }
}

impl From<String> for ToolRef {
    fn from(s: String) -> Self {
        ToolRef(s)
    }
}

impl ToolRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
