use codey_plan_ir::Plan;
use serde_json::Value as JsonValue;

use crate::claude_api::ToolDecl;

pub fn submit_plan_decl() -> ToolDecl {
    let schema: JsonValue = serde_json::to_value(schemars::schema_for!(Plan))
        .expect("Plan JSON schema should serialize");
    ToolDecl {
        name: "submit_plan".into(),
        description: "Submit a Plan-Graph program to execute.".into(),
        input_schema: schema,
    }
}
