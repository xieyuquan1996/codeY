use codey_plan_ir::Plan;

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledPlan {
    pub plan: Plan,
    pub levels: Vec<Vec<String>>,
}
