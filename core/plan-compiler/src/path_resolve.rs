use serde_json::Value as JsonValue;

/// Resolve a simple JSONPath against a JSON Schema fragment and return the
/// JSON Schema subtree at that location.
///
/// Supported subset: `$`, `$.field`, `$.field.sub`, `$.field[*]`.
pub fn resolve_path_schema<'a>(schema: &'a JsonValue, path: &str) -> Result<&'a JsonValue, String> {
    let segments = parse_path(path)?;
    let mut cur = schema;
    for seg in segments {
        match seg {
            Segment::Root => {}
            Segment::Field(name) => {
                let props = cur
                    .get("properties")
                    .and_then(|v| v.as_object())
                    .ok_or_else(|| format!("no properties at segment .{name}"))?;
                cur = props
                    .get(&name)
                    .ok_or_else(|| format!("unknown property .{name}"))?;
            }
            Segment::AnyIndex => {
                cur = cur
                    .get("items")
                    .ok_or_else(|| "array has no items schema".to_string())?;
            }
        }
    }
    Ok(cur)
}

/// Resolve a simple JSONPath against a JSON Schema fragment and return the
/// JSON Schema `type` keyword at that location.
///
/// Supported subset: `$`, `$.field`, `$.field.sub`, `$.field[*]`.
pub fn resolve_path_type(schema: &JsonValue, path: &str) -> Result<String, String> {
    let cur = resolve_path_schema(schema, path)?;
    let t = cur
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("any")
        .to_string();
    Ok(t)
}

enum Segment {
    Root,
    Field(String),
    AnyIndex,
}

fn parse_path(path: &str) -> Result<Vec<Segment>, String> {
    if !path.starts_with('$') {
        return Err(format!("path must start with $: {path}"));
    }
    let mut out = vec![Segment::Root];
    let mut rest = &path[1..];
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('.') {
            let end = stripped.find(['.', '[']).unwrap_or(stripped.len());
            out.push(Segment::Field(stripped[..end].to_string()));
            rest = &stripped[end..];
        } else if let Some(stripped) = rest.strip_prefix("[*]") {
            out.push(Segment::AnyIndex);
            rest = stripped;
        } else {
            return Err(format!("unsupported path segment: {rest}"));
        }
    }
    Ok(out)
}
