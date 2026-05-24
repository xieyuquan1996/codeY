use codey_plan_ir::ToolRef;
use indexmap::IndexMap;
use serde_json::Value as JsonValue;

#[derive(Clone, Debug, PartialEq)]
pub struct ToolSchema {
    pub input: JsonValue,
    pub output: JsonValue,
    pub pure: bool,
    pub version: String,
}

pub trait ToolCatalog {
    fn lookup(&self, tool: &ToolRef) -> Option<&ToolSchema>;
}

#[derive(Clone, Debug, Default)]
pub struct StaticToolCatalog {
    map: IndexMap<ToolRef, ToolSchema>,
}

impl FromIterator<(ToolRef, ToolSchema)> for StaticToolCatalog {
    fn from_iter<I: IntoIterator<Item = (ToolRef, ToolSchema)>>(iter: I) -> Self {
        StaticToolCatalog {
            map: iter.into_iter().collect(),
        }
    }
}

impl ToolCatalog for StaticToolCatalog {
    fn lookup(&self, tool: &ToolRef) -> Option<&ToolSchema> {
        self.map.get(tool)
    }
}
