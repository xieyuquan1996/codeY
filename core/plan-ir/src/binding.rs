use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefTarget {
    pub node: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Binding {
    Lit { lit: JsonValue },
    Ref { r#ref: RefTarget },
    Coalesce { coalesce: Vec<Binding> },
}
