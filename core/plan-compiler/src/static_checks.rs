use crate::error::CompileError;
use crate::path_resolve::resolve_path_schema;
use crate::tool_catalog::ToolCatalog;
use codey_plan_ir::{Binding, Plan};
use serde_json::{Value as JsonValue, json};
use std::collections::HashMap;

pub fn check_plan_types(plan: &Plan, cat: &dyn ToolCatalog) -> Result<(), CompileError> {
    let mut node_output: HashMap<&str, &serde_json::Value> = HashMap::new();
    for n in &plan.nodes {
        let schema = cat
            .lookup(&n.tool)
            .ok_or_else(|| CompileError::UnknownTool(n.tool.clone()))?;
        node_output.insert(n.id.as_str(), &schema.output);
    }
    for n in &plan.nodes {
        let schema = cat.lookup(&n.tool).unwrap();
        let input_props = schema.input.get("properties").and_then(|v| v.as_object());
        let required: Vec<&str> = schema
            .input
            .get("required")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        for req in &required {
            if !n.inputs.contains_key(*req) {
                return Err(CompileError::MissingInput {
                    tool: n.tool.clone(),
                    field: (*req).to_string(),
                });
            }
        }
        for (field, binding) in &n.inputs {
            let Some(expected) = input_props.and_then(|m| m.get(field)) else {
                return Err(CompileError::UnknownInputField {
                    tool: n.tool.clone(),
                    field: field.clone(),
                });
            };
            let got = binding_type(binding, &node_output, &mut Vec::new())?;
            if !schema_compatible(&got, expected) {
                return Err(CompileError::InputTypeMismatch {
                    tool: n.tool.clone(),
                    field: field.clone(),
                    got: serde_json::to_string(&got).expect("schema serializes"),
                    expected: serde_json::to_string(expected).expect("schema serializes"),
                });
            }
        }
    }
    binding_type(&plan.output, &node_output, &mut Vec::new())?;
    Ok(())
}

fn binding_type<'a>(
    b: &'a Binding,
    node_output: &HashMap<&str, &serde_json::Value>,
    scope: &mut Vec<(&'a str, JsonValue)>,
) -> Result<JsonValue, CompileError> {
    Ok(match b {
        Binding::Lit { lit } => json!({"type": json_value_type(lit)}),
        Binding::Ref { r#ref } => {
            let out = node_output
                .get(r#ref.node.as_str())
                .ok_or_else(|| CompileError::UnknownNodeRef(r#ref.node.clone()))?;
            resolve_path_schema(out, &r#ref.path)
                .map_err(|_| CompileError::UnknownNodePath {
                    node: r#ref.node.clone(),
                    path: r#ref.path.clone(),
                })?
                .clone()
        }
        Binding::Local { local } => {
            if let Some((_, element_schema)) =
                scope.iter().rev().find(|(name, _)| *name == local.name)
            {
                resolve_path_schema(element_schema, &local.path)
                    .map_err(|_| CompileError::UnknownLocalPath {
                        name: local.name.clone(),
                        path: local.path.clone(),
                    })?
                    .clone()
            } else {
                return Err(CompileError::UnknownLocalRef(local.name.clone()));
            }
        }
        Binding::Coalesce { coalesce } => {
            let mut branch_schemas = Vec::with_capacity(coalesce.len());
            for x in coalesce {
                branch_schemas.push(binding_type(x, node_output, scope)?);
            }
            coalesce_schema(branch_schemas)?
        }
        Binding::When { when } => {
            let c = binding_type(&when.cond, node_output, scope)?;
            let cond_type = schema_type(&c);
            if cond_type != "boolean" && cond_type != "any" {
                return Err(CompileError::WhenCondNotBool(cond_type.into()));
            }
            let then_schema = binding_type(&when.then, node_output, scope)?;
            if let Some(otherwise) = &when.else_branch {
                let else_schema = binding_type(otherwise, node_output, scope)?;
                coalesce_schema(vec![then_schema, else_schema])?
            } else {
                then_schema
            }
        }
        Binding::Map { map } => {
            let o = binding_type(&map.over, node_output, scope)?;
            let over_type = schema_type(&o);
            if over_type != "array" && over_type != "any" {
                return Err(CompileError::MapOverNotArray(over_type.into()));
            }
            let element_schema = o
                .get("items")
                .cloned()
                .unwrap_or_else(|| json!({"type": "any"}));
            scope.push((map.r#as.as_str(), element_schema));
            let do_type = binding_type(&map.r#do, node_output, scope);
            scope.pop();
            json!({"type": "array", "items": do_type?})
        }
    })
}

fn json_value_type(v: &serde_json::Value) -> &'static str {
    match v {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

fn schema_type(schema: &JsonValue) -> &str {
    schema.get("type").and_then(|v| v.as_str()).unwrap_or("any")
}

fn coalesce_schema(schemas: Vec<JsonValue>) -> Result<JsonValue, CompileError> {
    let mut selected: Option<JsonValue> = None;
    let mut expected_type: Option<String> = None;
    for schema in schemas {
        let found = schema_type(&schema);
        if found == "any" {
            continue;
        }
        if let Some(expected) = &expected_type {
            if found != expected {
                return Err(CompileError::CoalesceTypeMismatch {
                    expected: expected.clone(),
                    found: found.into(),
                });
            }
        } else {
            expected_type = Some(found.into());
            selected = Some(schema);
        }
    }
    Ok(selected.unwrap_or_else(|| json!({"type": "any"})))
}

fn schema_compatible(got: &JsonValue, expected: &JsonValue) -> bool {
    let Some(expected_type) = expected.get("type").and_then(|v| v.as_str()) else {
        return true;
    };
    let got_type = schema_type(got);
    got_type == expected_type || got_type == "any" || expected_type == "any"
}
