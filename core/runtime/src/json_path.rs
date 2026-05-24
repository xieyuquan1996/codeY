use serde_json::Value as JsonValue;

pub fn pick(value: &JsonValue, path: &str) -> Option<JsonValue> {
    if path == "$" {
        return Some(value.clone());
    }
    let rest = path.strip_prefix("$.")?;
    let mut current = value.clone();

    for segment in rest.split('.') {
        if let Some(field) = segment.strip_suffix("[*]") {
            let array_value = if field.is_empty() {
                current
            } else {
                current.get(field)?.clone()
            };
            let items = array_value.as_array()?;
            current = JsonValue::Array(items.clone());
        } else {
            current = current.get(segment)?.clone();
        }
    }

    Some(current)
}
