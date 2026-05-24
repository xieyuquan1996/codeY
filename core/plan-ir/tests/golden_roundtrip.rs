use codey_plan_ir::Plan;
use pretty_assertions::assert_eq;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_fixtures")
}

fn roundtrip(name: &str) {
    let path = fixture_dir().join(name);
    let raw = std::fs::read_to_string(&path).unwrap();
    let parsed: Plan = serde_json::from_str(&raw).unwrap();
    let back = serde_json::to_string_pretty(&parsed).unwrap();
    let reparsed: Plan = serde_json::from_str(&back).unwrap();
    assert_eq!(
        parsed, reparsed,
        "fixture {} did not roundtrip semantically",
        name
    );
}

#[test]
fn readme_blob_roundtrips() {
    roundtrip("readme_blob.json");
}

#[test]
fn fanout_map_roundtrips() {
    roundtrip("fanout_map.json");
}
