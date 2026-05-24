use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use codey_plan_compiler::compile;
use codey_plan_ir::{Node, Plan};
use serde_json::Value as JsonValue;
use thiserror::Error;

use crate::cache::{Cache, cache_key};
use crate::error::ExecError;
use crate::executor::execute_with_rollout_prefilled;
use crate::rollout::{RolloutEvent, RolloutWriter};
use crate::tool::ToolRegistry;

#[derive(Debug, Error)]
pub enum ResumeError {
    #[error("failed to read rollout: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse rollout line {line}: {source}")]
    Serde {
        line: usize,
        source: serde_json::Error,
    },
    #[error("rollout is missing plan_started")]
    MissingPlanStarted,
    #[error("rollout ended with plan_failed: {0}")]
    PlanFailed(String),
    #[error("failed to recompile rollout plan: {0}")]
    Recompile(#[from] codey_plan_compiler::CompileError),
    #[error("failed to execute resumed plan: {0}")]
    Exec(#[from] ExecError),
}

pub async fn resume_from_rollout(
    rollout_path: impl AsRef<Path>,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    new_rollout: Arc<dyn RolloutWriter>,
) -> Result<JsonValue, ResumeError> {
    let contents = tokio::fs::read_to_string(rollout_path).await?;
    let events = parse_events(&contents)?;
    let plan = find_plan(&events)?;
    let compiled = compile(&plan, registry.as_ref())?;
    let nodes = compiled
        .plan
        .nodes
        .iter()
        .map(|node| (node.id.clone(), node))
        .collect::<HashMap<_, _>>();

    let started = collect_started_inputs(&events);
    let completed = collect_completed_outputs(&events);
    let prefilled = prefilled_outputs(&nodes, &registry, &started, &completed);

    execute_with_rollout_prefilled(&compiled, registry, cache, new_rollout, prefilled)
        .await
        .map_err(ResumeError::Exec)
}

fn parse_events(contents: &str) -> Result<Vec<RolloutEvent>, ResumeError> {
    contents
        .lines()
        .enumerate()
        .map(|(idx, line)| {
            serde_json::from_str(line).map_err(|source| ResumeError::Serde {
                line: idx + 1,
                source,
            })
        })
        .collect()
}

fn find_plan(events: &[RolloutEvent]) -> Result<Plan, ResumeError> {
    for event in events.iter().rev() {
        if let RolloutEvent::PlanFailed { error, .. } = event {
            return Err(ResumeError::PlanFailed(error.clone()));
        }
    }

    for event in events {
        if let RolloutEvent::PlanStarted { plan, .. } = event {
            return Ok(plan.clone());
        }
    }
    Err(ResumeError::MissingPlanStarted)
}

fn collect_started_inputs(events: &[RolloutEvent]) -> HashMap<String, (JsonValue, Option<String>)> {
    let mut started = HashMap::new();
    for event in events {
        if let RolloutEvent::NodeStarted {
            node_id,
            inputs,
            cache_key,
            ..
        } = event
        {
            started.insert(node_id.clone(), (inputs.clone(), cache_key.clone()));
        }
    }
    started
}

fn collect_completed_outputs(events: &[RolloutEvent]) -> HashMap<String, JsonValue> {
    let mut completed = HashMap::new();
    for event in events {
        if let RolloutEvent::NodeCompleted {
            node_id, output, ..
        } = event
        {
            completed.insert(node_id.clone(), output.clone());
        }
    }
    completed
}

fn prefilled_outputs(
    nodes: &HashMap<String, &Node>,
    registry: &ToolRegistry,
    started: &HashMap<String, (JsonValue, Option<String>)>,
    completed: &HashMap<String, JsonValue>,
) -> HashMap<String, JsonValue> {
    let mut prefilled = HashMap::new();
    for (node_id, output) in completed {
        let Some(node) = nodes.get(node_id) else {
            return HashMap::new();
        };
        let Some((inputs, Some(stored_key))) = started.get(node_id) else {
            return HashMap::new();
        };
        let Some(tool) = registry.get(node.tool.as_str()) else {
            return HashMap::new();
        };
        let current_key = cache_key(node.tool.as_str(), tool.version(), inputs);
        if current_key != *stored_key {
            return HashMap::new();
        }
        prefilled.insert(node_id.clone(), output.clone());
    }
    prefilled
}
