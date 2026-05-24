use crate::error::CompileError;
use codey_plan_ir::Plan;
use std::collections::HashSet;

pub fn check_unique_ids(plan: &Plan) -> Result<(), CompileError> {
    let mut seen = HashSet::new();
    for n in &plan.nodes {
        if !seen.insert(n.id.as_str()) {
            return Err(CompileError::DuplicateNodeId(n.id.clone()));
        }
    }
    Ok(())
}
