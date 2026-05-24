use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CachePolicy {
    #[default]
    Memo,
    Session,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ErrorPolicy {
    #[default]
    Fail,
    Retry {
        times: u32,
    },
    Skip,
    AskModel,
}
