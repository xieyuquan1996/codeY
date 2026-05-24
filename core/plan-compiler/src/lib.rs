pub mod compiled;
pub mod error;
pub mod path_resolve;
pub mod static_checks;
pub mod tool_catalog;
pub mod topo;
pub mod validator;

pub use compiled::CompiledPlan;
pub use error::CompileError;
pub use tool_catalog::{StaticToolCatalog, ToolCatalog, ToolSchema};

use codey_plan_ir::Plan;

pub fn compile(plan: &Plan, cat: &dyn ToolCatalog) -> Result<CompiledPlan, CompileError> {
    validator::check_unique_ids(plan)?;
    let levels = topo::topo_levels(plan)?;
    static_checks::check_plan_types(plan, cat)?;
    Ok(CompiledPlan {
        plan: plan.clone(),
        levels,
    })
}
