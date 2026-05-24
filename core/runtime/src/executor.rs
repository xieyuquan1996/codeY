use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use codey_plan_compiler::CompiledPlan;
use codey_plan_ir::{CachePolicy, ErrorPolicy, Node};
use serde_json::{Map, Value as JsonValue};
use tokio::task::JoinSet;

use crate::cache::{Cache, CacheEntry, cache_key};
use crate::error::ExecError;
use crate::eval::{EvalScope, eval};
use crate::rollout::{NullRolloutWriter, RolloutEvent, RolloutWriter};
use crate::tool::{Tool, ToolRegistry};

pub async fn execute(
    compiled: &CompiledPlan,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
) -> Result<JsonValue, ExecError> {
    execute_with_rollout(compiled, registry, cache, Arc::new(NullRolloutWriter)).await
}

pub async fn execute_with_rollout(
    compiled: &CompiledPlan,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    rollout: Arc<dyn RolloutWriter>,
) -> Result<JsonValue, ExecError> {
    execute_with_rollout_prefilled(compiled, registry, cache, rollout, HashMap::new()).await
}

pub(crate) async fn execute_with_rollout_prefilled(
    compiled: &CompiledPlan,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    rollout: Arc<dyn RolloutWriter>,
    prefilled: HashMap<String, JsonValue>,
) -> Result<JsonValue, ExecError> {
    rollout
        .write(RolloutEvent::PlanStarted {
            plan: compiled.plan.clone(),
            started_at_unix_ms: now_unix_ms(),
        })
        .await;

    match execute_internal(compiled, registry, cache, rollout.clone(), prefilled).await {
        Ok(output) => {
            rollout
                .write(RolloutEvent::PlanCompleted {
                    output: output.clone(),
                    completed_at_unix_ms: now_unix_ms(),
                })
                .await;
            Ok(output)
        }
        Err(source) => {
            rollout
                .write(RolloutEvent::PlanFailed {
                    error: format!("{source:#}"),
                    failed_at_unix_ms: now_unix_ms(),
                })
                .await;
            Err(source)
        }
    }
}

pub(crate) async fn execute_internal(
    compiled: &CompiledPlan,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    rollout: Arc<dyn RolloutWriter>,
    prefilled: HashMap<String, JsonValue>,
) -> Result<JsonValue, ExecError> {
    let nodes: HashMap<String, Node> = compiled
        .plan
        .nodes
        .iter()
        .cloned()
        .map(|node| (node.id.clone(), node))
        .collect();
    let mut node_outputs = prefilled;

    for level in &compiled.levels {
        let mut set = JoinSet::new();
        for node_id in level {
            if node_outputs.contains_key(node_id) {
                continue;
            }
            let node = nodes
                .get(node_id)
                .cloned()
                .ok_or_else(|| ExecError::UnknownNode(node_id.clone()))?;
            let registry = registry.clone();
            let cache = cache.clone();
            let rollout = rollout.clone();
            let visible_outputs = node_outputs.clone();
            set.spawn(async move {
                execute_node(node, registry, cache, rollout, visible_outputs).await
            });
        }

        let mut level_results = Vec::with_capacity(level.len());
        let mut ask_model = None;
        while let Some(res) = set.join_next().await {
            match res.map_err(|source| ExecError::Join(source.to_string()))? {
                Ok(output) => level_results.push(output),
                Err(ExecError::AskModel { node, source, .. }) => {
                    if ask_model.is_none() {
                        ask_model = Some((node, source));
                    }
                }
                Err(source) => return Err(source),
            }
        }

        for (node_id, output) in level_results {
            node_outputs.insert(node_id, output);
        }

        if let Some((node, source)) = ask_model {
            return Err(ExecError::AskModel {
                node,
                source,
                partial_outputs: node_outputs,
            });
        }
    }

    eval(&compiled.plan.output, &node_outputs, &mut EvalScope::new()).map_err(|source| {
        ExecError::EvalFailed {
            node: "<plan.output>".into(),
            source,
        }
    })
}

async fn execute_node(
    node: Node,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    rollout: Arc<dyn RolloutWriter>,
    node_outputs: HashMap<String, JsonValue>,
) -> Result<(String, JsonValue), ExecError> {
    let inputs = match eval_inputs(&node, &node_outputs) {
        Ok(inputs) => inputs,
        Err(source) => {
            write_node_failed(rollout.as_ref(), &node.id, &source).await;
            return Err(source);
        }
    };
    let tool_id = node.tool.as_str().to_string();
    let tool = match registry.get(&tool_id) {
        Some(tool) => tool,
        None => {
            let source = ExecError::UnknownTool(tool_id.clone());
            rollout
                .write(RolloutEvent::NodeStarted {
                    node_id: node.id.clone(),
                    inputs,
                    cache_key: None,
                    started_at_unix_ms: now_unix_ms(),
                })
                .await;
            write_node_failed(rollout.as_ref(), &node.id, &source).await;
            return Err(source);
        }
    };

    let use_cache = tool.is_pure() && node.cache != CachePolicy::None;
    let key = use_cache.then(|| cache_key(&tool_id, tool.version(), &inputs));
    rollout
        .write(RolloutEvent::NodeStarted {
            node_id: node.id.clone(),
            inputs: inputs.clone(),
            cache_key: key.clone(),
            started_at_unix_ms: now_unix_ms(),
        })
        .await;
    if let Some(key) = &key {
        if let Some(entry) = cache.get(key).await {
            let expired = match tool.cache_ttl_secs() {
                None => false,
                Some(ttl) => now_unix_ms() > entry.created_at_unix_ms + (ttl as i64) * 1000,
            };
            if !expired {
                if let Err(source) =
                    validate_output_schema(&node.id, &entry.output, tool.output_schema())
                {
                    write_node_failed(rollout.as_ref(), &node.id, &source).await;
                    return Err(source);
                }
                rollout
                    .write(RolloutEvent::NodeCompleted {
                        node_id: node.id.clone(),
                        output: entry.output.clone(),
                        tool_version: tool.version().to_string(),
                        exec_ms: 0,
                        cache_hit: true,
                        completed_at_unix_ms: now_unix_ms(),
                    })
                    .await;
                return Ok((node.id, entry.output));
            }
        }
    }

    let started = Instant::now();
    let output = match invoke_with_policy(&node.id, tool.clone(), &inputs, &node.on_error).await {
        Ok(output) => output,
        Err(source) => {
            write_node_failed(rollout.as_ref(), &node.id, &source).await;
            return Err(source);
        }
    };
    if let Err(source) = validate_output_schema(&node.id, &output, tool.output_schema()) {
        write_node_failed(rollout.as_ref(), &node.id, &source).await;
        return Err(source);
    }
    let exec_ms = started.elapsed().as_millis() as u64;

    if let Some(key) = key {
        cache
            .put(
                key,
                CacheEntry {
                    output: output.clone(),
                    tool_version: tool.version().to_string(),
                    exec_ms,
                    created_at_unix_ms: now_unix_ms(),
                },
            )
            .await;
    }

    rollout
        .write(RolloutEvent::NodeCompleted {
            node_id: node.id.clone(),
            output: output.clone(),
            tool_version: tool.version().to_string(),
            exec_ms,
            cache_hit: false,
            completed_at_unix_ms: now_unix_ms(),
        })
        .await;

    Ok((node.id, output))
}

async fn write_node_failed(rollout: &dyn RolloutWriter, node_id: &str, source: &ExecError) {
    rollout
        .write(RolloutEvent::NodeFailed {
            node_id: node_id.to_string(),
            error: format!("{source:#}"),
            failed_at_unix_ms: now_unix_ms(),
        })
        .await;
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn eval_inputs(
    node: &Node,
    node_outputs: &HashMap<String, JsonValue>,
) -> Result<JsonValue, ExecError> {
    let mut object = Map::new();
    let mut scope = EvalScope::new();
    for (field, binding) in &node.inputs {
        let value =
            eval(binding, node_outputs, &mut scope).map_err(|source| ExecError::EvalFailed {
                node: node.id.clone(),
                source,
            })?;
        object.insert(field.clone(), value);
    }
    Ok(JsonValue::Object(object))
}

async fn invoke_with_policy(
    node_id: &str,
    tool: Arc<dyn Tool>,
    inputs: &JsonValue,
    policy: &ErrorPolicy,
) -> Result<JsonValue, ExecError> {
    match policy {
        ErrorPolicy::Fail => tool
            .invoke(inputs)
            .await
            .map_err(|source| ExecError::ToolFailed {
                node: node_id.to_string(),
                source,
            }),
        ErrorPolicy::Retry { times } => {
            let tries = 1 + *times;
            let mut last_error = match tool.invoke(inputs).await {
                Ok(output) => return Ok(output),
                Err(source) => source,
            };
            for _ in 1..tries {
                last_error = match tool.invoke(inputs).await {
                    Ok(output) => return Ok(output),
                    Err(source) => source,
                };
            }
            Err(ExecError::RetriesExhausted {
                node: node_id.to_string(),
                tries,
                source: last_error,
            })
        }
        ErrorPolicy::Skip => Err(ExecError::UnsupportedErrorPolicy {
            node: node_id.to_string(),
            policy: "skip".into(),
        }),
        ErrorPolicy::AskModel => tool
            .invoke(inputs)
            .await
            .map_err(|source| ExecError::AskModel {
                node: node_id.to_string(),
                source,
                partial_outputs: HashMap::new(),
            }),
    }
}

fn validate_output_schema(
    node_id: &str,
    output: &JsonValue,
    schema: &JsonValue,
) -> Result<(), ExecError> {
    let Some(expected) = schema.get("type").and_then(JsonValue::as_str) else {
        return Ok(());
    };
    let got = value_type(output);
    if schema_type_matches(expected, got) {
        Ok(())
    } else {
        Err(ExecError::OutputSchemaMismatch {
            node: node_id.to_string(),
            expected: expected.to_string(),
            found: got.to_string(),
        })
    }
}

fn schema_type_matches(expected: &str, got: &str) -> bool {
    expected == got || (expected == "boolean" && got == "bool")
}

fn value_type(value: &JsonValue) -> &'static str {
    match value {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "bool",
        JsonValue::Number(_) => "number",
        JsonValue::String(_) => "string",
        JsonValue::Array(_) => "array",
        JsonValue::Object(_) => "object",
    }
}
