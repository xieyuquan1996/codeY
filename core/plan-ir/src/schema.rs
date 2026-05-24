use crate::plan::Plan;
use schemars::schema::RootSchema;

pub fn plan_json_schema() -> RootSchema {
    schemars::schema_for!(Plan)
}
