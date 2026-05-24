use crate::binding::Binding;
use crate::node::Node;
use serde::{Deserialize, Deserializer, Serialize};

const SUPPORTED_VERSION: &str = "1.0";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default, schemars::JsonSchema)]
pub struct PlanMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Plan {
    #[serde(deserialize_with = "deserialize_version")]
    pub version: String,
    pub nodes: Vec<Node>,
    pub output: Binding,
    #[serde(default)]
    pub meta: PlanMeta,
}

fn deserialize_version<'de, D>(d: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(d)?;
    if s != SUPPORTED_VERSION {
        return Err(serde::de::Error::custom(format!(
            "unsupported Plan version: {s}, expected {SUPPORTED_VERSION}"
        )));
    }
    Ok(s)
}
