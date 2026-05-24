use codey_plan_ir::Plan;
use std::io::Read;

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let plan: Plan = serde_json::from_str(&buf).expect("parse plan");
    println!(
        "Parsed plan with {} node(s), version {}",
        plan.nodes.len(),
        plan.version
    );
    for n in &plan.nodes {
        println!("  - {} ({})", n.id, n.tool.as_str());
    }
}
