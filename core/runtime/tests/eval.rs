use std::collections::HashMap;

use codey_plan_ir::Binding;
use codey_runtime::EvalError;
use codey_runtime::eval::{EvalScope, eval};
use codey_runtime::json_path::pick;
use serde_json::{Value as JsonValue, json};

fn binding(value: JsonValue) -> Binding {
    serde_json::from_value(value).unwrap()
}

#[test]
fn json_path_picks_root_fields_and_array_wildcard() {
    let value = json!({ "a": { "b": "x" }, "items": [1, 2] });

    assert_eq!(pick(&value, "$"), Some(value.clone()));
    assert_eq!(pick(&value, "$.a.b"), Some(json!("x")));
    assert_eq!(pick(&value, "$.items[*]"), Some(json!([1, 2])));
    assert_eq!(pick(&value, "$.missing"), None);
}

#[test]
fn eval_ref_and_literal_bindings() {
    let outputs = HashMap::from([("n1".into(), json!({ "text": "hello" }))]);
    let mut scope = EvalScope::new();

    assert_eq!(
        eval(&binding(json!({ "lit": "direct" })), &outputs, &mut scope).unwrap(),
        json!("direct")
    );
    assert_eq!(
        eval(
            &binding(json!({ "ref": { "node": "n1", "path": "$.text" } })),
            &outputs,
            &mut scope
        )
        .unwrap(),
        json!("hello")
    );
}

#[test]
fn coalesce_returns_first_success_including_null() {
    let outputs = HashMap::new();
    let mut scope = EvalScope::new();

    let value = eval(
        &binding(json!({
            "coalesce": [
                { "ref": { "node": "missing", "path": "$.x" } },
                { "lit": null },
                { "lit": "fallback" }
            ]
        })),
        &outputs,
        &mut scope,
    )
    .unwrap();

    assert_eq!(value, JsonValue::Null);
}

#[test]
fn when_requires_bool_condition_and_defaults_false_without_else_to_null() {
    let outputs = HashMap::new();
    let mut scope = EvalScope::new();

    assert_eq!(
        eval(
            &binding(json!({ "when": { "cond": { "lit": false }, "then": { "lit": "x" } } })),
            &outputs,
            &mut scope
        )
        .unwrap(),
        JsonValue::Null
    );

    assert_eq!(
        eval(
            &binding(json!({ "when": { "cond": { "lit": "no" }, "then": { "lit": "x" } } })),
            &outputs,
            &mut scope
        )
        .unwrap_err(),
        EvalError::TypeMismatch {
            expected: "bool".into(),
            found: "string".into()
        }
    );
}

#[test]
fn map_evaluates_with_lexical_scope_and_shadowing() {
    let outputs = HashMap::from([(
        "src".into(),
        json!({ "items": [{ "value": "a" }, { "value": "b" }] }),
    )]);
    let mut scope = EvalScope::new();

    let value = eval(
        &binding(json!({
            "map": {
                "over": { "ref": { "node": "src", "path": "$.items[*]" } },
                "as": "item",
                "do": { "local": { "name": "item", "path": "$.value" } }
            }
        })),
        &outputs,
        &mut scope,
    )
    .unwrap();

    assert_eq!(value, json!(["a", "b"]));

    let outer = json!("outer");
    scope.push("item", &outer);
    let shadowed = eval(
        &binding(json!({
            "map": {
                "over": { "lit": ["inner"] },
                "as": "item",
                "do": { "local": { "name": "item", "path": "$" } }
            }
        })),
        &outputs,
        &mut scope,
    )
    .unwrap();
    scope.pop();

    assert_eq!(shadowed, json!(["inner"]));
}
