use codey_plan_ir::Binding;
use proptest::prelude::*;
use serde_json::Value as JsonValue;

prop_compose! {
    fn arb_lit_binding()(v in arb_json()) -> Binding {
        Binding::Lit { lit: v }
    }
}

fn arb_json() -> impl Strategy<Value = JsonValue> {
    let leaf = prop_oneof![
        Just(JsonValue::Null),
        any::<bool>().prop_map(JsonValue::Bool),
        any::<i32>().prop_map(JsonValue::from),
        ".*".prop_map(JsonValue::from),
    ];
    leaf.prop_recursive(3, 16, 5, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(JsonValue::Array),
            prop::collection::hash_map("[a-z]{1,5}", inner, 0..4)
                .prop_map(|m| JsonValue::Object(m.into_iter().collect()))
        ]
    })
}

proptest! {
    #[test]
    fn binding_lit_roundtrips_any_json(b in arb_lit_binding()) {
        let s = serde_json::to_string(&b).unwrap();
        let back: Binding = serde_json::from_str(&s).unwrap();
        prop_assert_eq!(b, back);
    }
}
