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
use crate::tool::{Tool, ToolRegistry};

pub async fn execute(
    compiled: &CompiledPlan,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
) -> Result<JsonValue, ExecError> {
    let nodes: HashMap<String, Node> = compiled
        .plan
        .nodes
        .iter()
        .cloned()
        .map(|node| (node.id.clone(), node))
        .collect();
    let mut node_outputs = HashMap::new();

    for level in &compiled.levels {
        let mut set = JoinSet::new();
        for node_id in level {
            let node = nodes
                .get(node_id)
                .cloned()
                .ok_or_else(|| ExecError::UnknownNode(node_id.clone()))?;
            let registry = registry.clone();
            let cache = cache.clone();
            let visible_outputs = node_outputs.clone();
            set.spawn(async move { execute_node(node, registry, cache, visible_outputs).await });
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
    node_outputs: HashMap<String, JsonValue>,
) -> Result<(String, JsonValue), ExecError> {
    let inputs = eval_inputs(&node, &node_outputs)?;
    let tool_id = node.tool.as_str().to_string();
    let tool = registry
        .get(&tool_id)
        .ok_or_else(|| ExecError::UnknownTool(tool_id.clone()))?;

    let use_cache = tool.is_pure() && node.cache != CachePolicy::None;
    let key = use_cache.then(|| cache_key(&tool_id, tool.version(), &inputs));
    if let Some(key) = &key {
        if let Some(entry) = cache.get(key).await {
            let expired = match tool.cache_ttl_secs() {
                None => false,
                Some(ttl) => now_unix_ms() > entry.created_at_unix_ms + (ttl as i64) * 1000,
            };
            if !expired {
                validate_output_schema(&node.id, &entry.output, tool.output_schema())?;
                return Ok((node.id, entry.output));
            }
        }
    }

    let started = Instant::now();
    let output = invoke_with_policy(&node.id, tool.clone(), &inputs, &node.on_error).await?;
    validate_output_schema(&node.id, &output, tool.output_schema())?;

    if let Some(key) = key {
        cache
            .put(
                key,
                CacheEntry {
                    output: output.clone(),
                    tool_version: tool.version().to_string(),
                    exec_ms: started.elapsed().as_millis() as u64,
                    created_at_unix_ms: now_unix_ms(),
                },
            )
            .await;
    }

    Ok((node.id, output))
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
