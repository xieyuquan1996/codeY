use std::collections::HashMap;

use codey_plan_ir::Binding;
use serde_json::Value as JsonValue;

use crate::error::EvalError;
use crate::json_path::pick;

#[derive(Default)]
pub struct EvalScope {
    frames: Vec<(String, JsonValue)>,
}

impl EvalScope {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, name: &str, value: &JsonValue) {
        self.frames.push((name.to_string(), value.clone()));
    }

    pub fn pop(&mut self) {
        self.frames.pop();
    }

    pub fn lookup(&self, name: &str) -> Option<&JsonValue> {
        self.frames
            .iter()
            .rev()
            .find(|(frame_name, _)| frame_name == name)
            .map(|(_, value)| value)
    }
}

pub fn eval(
    binding: &Binding,
    node_outputs: &HashMap<String, JsonValue>,
    scope: &mut EvalScope,
) -> Result<JsonValue, EvalError> {
    match binding {
        Binding::Lit { lit } => Ok(lit.clone()),
        Binding::Ref { r#ref } => {
            let value = node_outputs
                .get(&r#ref.node)
                .ok_or_else(|| EvalError::NoSuchRef(r#ref.node.clone()))?;
            pick(value, &r#ref.path).ok_or_else(|| EvalError::NoSuchPath {
                target: r#ref.node.clone(),
                path: r#ref.path.clone(),
            })
        }
        Binding::Local { local } => {
            let value = scope
                .lookup(&local.name)
                .ok_or_else(|| EvalError::NoSuchLocal(local.name.clone()))?;
            pick(value, &local.path).ok_or_else(|| EvalError::NoSuchPath {
                target: local.name.clone(),
                path: local.path.clone(),
            })
        }
        Binding::Coalesce { coalesce } => {
            for branch in coalesce {
                if let Ok(value) = eval(branch, node_outputs, scope) {
                    return Ok(value);
                }
            }
            Err(EvalError::CoalesceAllFailed)
        }
        Binding::When { when } => {
            let cond = eval(&when.cond, node_outputs, scope)?;
            match cond.as_bool() {
                Some(true) => eval(&when.then, node_outputs, scope),
                Some(false) => match &when.else_branch {
                    Some(else_branch) => eval(else_branch, node_outputs, scope),
                    None => Ok(JsonValue::Null),
                },
                None => Err(EvalError::TypeMismatch {
                    expected: "bool".into(),
                    found: value_type(&cond).into(),
                }),
            }
        }
        Binding::Map { map } => {
            let over = eval(&map.over, node_outputs, scope)?;
            let items = over.as_array().ok_or_else(|| EvalError::TypeMismatch {
                expected: "array".into(),
                found: value_type(&over).into(),
            })?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                scope.push(&map.r#as, item);
                let value = eval(&map.r#do, node_outputs, scope);
                scope.pop();
                out.push(value?);
            }
            Ok(JsonValue::Array(out))
        }
    }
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
