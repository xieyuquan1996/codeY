use crate::error::CompileError;
use crate::path_resolve::resolve_path_type;
use crate::tool_catalog::ToolCatalog;
use codey_plan_ir::{Binding, Plan};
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
            let expected = input_props
                .and_then(|m| m.get(field))
                .and_then(|s| s.get("type"))
                .and_then(|s| s.as_str())
                .unwrap_or("any");
            let got = binding_type(binding, &node_output, &mut Vec::new())?;
            if !type_compatible(&got, expected) {
                return Err(CompileError::InputTypeMismatch {
                    tool: n.tool.clone(),
                    field: field.clone(),
                    got,
                    expected: expected.to_string(),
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
    scope: &mut Vec<&'a str>,
) -> Result<String, CompileError> {
    Ok(match b {
        Binding::Lit { lit } => json_value_type(lit),
        Binding::Ref { r#ref } => {
            let out = node_output
                .get(r#ref.node.as_str())
                .ok_or_else(|| CompileError::UnknownNodeRef(r#ref.node.clone()))?;
            resolve_path_type(out, &r#ref.path).map_err(|_| CompileError::UnknownNodePath {
                node: r#ref.node.clone(),
                path: r#ref.path.clone(),
            })?
        }
        Binding::Local { local } => {
            if scope.iter().rev().any(|name| *name == local.name) {
                "any".into()
            } else {
                return Err(CompileError::UnknownLocalRef(local.name.clone()));
            }
        }
        Binding::Coalesce { coalesce } => {
            let mut branch_types = Vec::with_capacity(coalesce.len());
            for x in coalesce {
                branch_types.push(binding_type(x, node_output, scope)?);
            }
            if branch_types.iter().any(|t| t == "any") {
                "any".into()
            } else {
                let mut types = branch_types.into_iter();
                let Some(expected) = types.next() else {
                    return Ok("any".into());
                };
                for found in types {
                    if found != expected {
                        return Err(CompileError::CoalesceTypeMismatch { expected, found });
                    }
                }
                expected
            }
        }
        Binding::When { when } => {
            let c = binding_type(&when.cond, node_output, scope)?;
            if c != "boolean" && c != "any" {
                return Err(CompileError::WhenCondNotBool(c));
            }
            binding_type(&when.then, node_output, scope)?
        }
        Binding::Map { map } => {
            let o = binding_type(&map.over, node_output, scope)?;
            if o != "array" && o != "any" {
                return Err(CompileError::MapOverNotArray(o));
            }
            scope.push(map.r#as.as_str());
            let do_type = binding_type(&map.r#do, node_output, scope);
            scope.pop();
            do_type?;
            "array".into()
        }
    })
}

fn json_value_type(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
    .into()
}

fn type_compatible(got: &str, expected: &str) -> bool {
    got == expected || got == "any" || expected == "any" || expected.is_empty()
}
