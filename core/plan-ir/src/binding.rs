use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RefTarget {
    pub node: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LocalRef {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct WhenBranch {
    pub cond: Box<Binding>,
    pub then: Box<Binding>,
    #[serde(rename = "else", skip_serializing_if = "Option::is_none", default)]
    pub else_branch: Option<Box<Binding>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MapBranch {
    pub over: Box<Binding>,
    pub r#as: String,
    pub r#do: Box<Binding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Binding {
    Lit { lit: JsonValue },
    Ref { r#ref: RefTarget },
    Local { local: LocalRef },
    Coalesce { coalesce: Vec<Binding> },
    When { when: WhenBranch },
    Map { map: MapBranch },
}
