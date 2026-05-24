# codeY Plan 1 — Plan-IR & Plan-Compiler Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the foundational Plan-Graph IR (L2) — two Rust crates (`plan-ir` and `plan-compiler`) that together parse a Plan JSON, validate it against tool schemas, run static checks, topologically sort it, and emit a `CompiledPlan` ready for execution. No execution, no Claude, no I/O.

**Architecture:** Single Cargo workspace. `plan-ir` defines the AST + serde JSON + JSON-Schema generation. `plan-compiler` consumes a `Plan` plus a `ToolCatalog` trait object and returns `Result<CompiledPlan, CompileError>`. Pure logic — no async, no filesystem, no network. Everything tested via golden + property-based tests.

**Tech Stack:** Rust 2024 edition · `serde` + `serde_json` · `schemars` (JSON Schema) · `thiserror` · `petgraph` (topo sort) · `jsonpath_lib` (Binding ref resolution) · `proptest` (property tests) · `pretty_assertions` (golden test diffs).

**Implementation delegation:** Per user preference (memory `feedback-codex-for-coding`), all `.rs` implementation code should be written via `codex` skill / `codex:codex-rescue` agent. The plan author can write `Cargo.toml`, `.gitignore`, and other config files directly. Each "implement" step that touches `.rs` files should be dispatched to codex with the test as the contract.

---

## File Structure

```
codeY/
├── Cargo.toml                          # workspace root
├── rust-toolchain.toml                 # pin toolchain
├── .gitignore
├── core/
│   ├── plan-ir/
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── lib.rs                  # re-exports
│   │   │   ├── binding.rs              # Binding enum + serde
│   │   │   ├── node.rs                 # Node struct + serde
│   │   │   ├── plan.rs                 # Plan struct + serde
│   │   │   ├── tool_ref.rs             # ToolRef wrapper
│   │   │   ├── policy.rs               # CachePolicy, ErrorPolicy enums
│   │   │   └── schema.rs               # JSON Schema generation
│   │   ├── tests/
│   │   │   ├── golden_roundtrip.rs     # parse → re-serialize → byte-equal
│   │   │   ├── golden_fixtures/        # *.json sample plans
│   │   │   └── property_tests.rs       # quickcheck/proptest
│   │   └── examples/
│   │       └── parse_plan.rs           # CLI utility for manual testing
│   └── plan-compiler/
│       ├── Cargo.toml
│       ├── src/
│       │   ├── lib.rs                  # public entry: compile()
│       │   ├── error.rs                # CompileError enum
│       │   ├── tool_catalog.rs         # ToolCatalog trait + ToolSchema
│       │   ├── validator.rs            # ID uniqueness + ref existence
│       │   ├── topo.rs                 # cycle detection + level order
│       │   ├── static_checks.rs        # type checks on bindings
│       │   ├── path_resolve.rs         # JSONPath against tool output schema
│       │   └── compiled.rs             # CompiledPlan struct
│       └── tests/
│           ├── golden_compile.rs       # plan + catalog → CompiledPlan or error
│           ├── golden_fixtures/        # paired *.plan.json + *.expected.json
│           └── property_tests.rs
```

Responsibility split:
- `plan-ir` = the data model (parseable + serializable). Knows nothing about tools.
- `plan-compiler` = takes a parsed `Plan` plus a `ToolCatalog` and produces a `CompiledPlan` (a topologically sorted DAG ready for an executor).

---

## Task 1 — Workspace Bootstrap

**Files:**
- Create: `Cargo.toml` (workspace root)
- Create: `rust-toolchain.toml`
- Create: `.gitignore`

- [ ] **Step 1: Verify directory and tool availability**

Run: `ls /home/exieyuq/my-project/cybernetics/workspace/codeY && rustc --version && cargo --version`
Expected: directory listing + `rustc 1.8x.x` + `cargo 1.8x.x`

- [ ] **Step 2: Create workspace `Cargo.toml`**

Write `/home/exieyuq/my-project/cybernetics/workspace/codeY/Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = [
    "core/plan-ir",
    "core/plan-compiler",
]

[workspace.package]
edition = "2024"
rust-version = "1.85"
license = "Apache-2.0"
authors = ["codeY contributors"]

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
schemars = "0.8"
thiserror = "1"
petgraph = "0.6"
jsonpath_lib = "0.3"
proptest = "1"
pretty_assertions = "1"
indexmap = { version = "2", features = ["serde"] }
```

- [ ] **Step 3: Create `rust-toolchain.toml`**

Write `/home/exieyuq/my-project/cybernetics/workspace/codeY/rust-toolchain.toml`:

```toml
[toolchain]
channel = "1.85"
components = ["rustfmt", "clippy"]
```

- [ ] **Step 4: Create `.gitignore`**

Write `/home/exieyuq/my-project/cybernetics/workspace/codeY/.gitignore`:

```
/target
/.idea
**/*.rs.bk
*.swp
.DS_Store
```

- [ ] **Step 5: Init git, verify workspace parses**

```bash
cd /home/exieyuq/my-project/cybernetics/workspace/codeY
git init
cargo metadata --no-deps > /dev/null
```
Expected: no errors. The workspace currently has no members yet — that's fine, `cargo metadata` will still parse the manifest.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml rust-toolchain.toml .gitignore
git commit -m "chore: bootstrap codeY cargo workspace"
```

---

## Task 2 — `plan-ir` Crate Skeleton + `Binding::Lit`

**Files:**
- Create: `core/plan-ir/Cargo.toml`
- Create: `core/plan-ir/src/lib.rs`
- Create: `core/plan-ir/src/binding.rs`
- Create: `core/plan-ir/tests/binding_lit.rs`

- [ ] **Step 1: Create crate `Cargo.toml`**

Write `core/plan-ir/Cargo.toml`:

```toml
[package]
name = "codey-plan-ir"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true
license.workspace = true

[dependencies]
serde.workspace = true
serde_json.workspace = true
schemars.workspace = true
thiserror.workspace = true
indexmap.workspace = true

[dev-dependencies]
pretty_assertions.workspace = true
proptest.workspace = true
```

- [ ] **Step 2: Stub `lib.rs`**

Write `core/plan-ir/src/lib.rs`:

```rust
pub mod binding;
pub use binding::Binding;
```

- [ ] **Step 3: Write the failing test**

Write `core/plan-ir/tests/binding_lit.rs`:

```rust
use codey_plan_ir::Binding;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn lit_string_roundtrips() {
    let b = Binding::Lit { lit: json!("hello") };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"lit": "hello"}));
    let parsed: Binding = serde_json::from_value(s).unwrap();
    assert_eq!(parsed, b);
}

#[test]
fn lit_object_roundtrips() {
    let b = Binding::Lit { lit: json!({"k": 1, "v": [true, null]}) };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"lit": {"k": 1, "v": [true, null]}}));
}
```

- [ ] **Step 4: Run to verify failure**

Run: `cargo test -p codey-plan-ir`
Expected: compile error — `Binding::Lit` doesn't exist.

- [ ] **Step 5: Implement minimal `Binding` (delegate to codex)**

Write `core/plan-ir/src/binding.rs`:

```rust
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Binding {
    Lit { lit: JsonValue },
}
```

- [ ] **Step 6: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: 2 tests pass.

- [ ] **Step 7: Commit**

```bash
git add core/plan-ir Cargo.toml
git commit -m "feat(plan-ir): bootstrap crate with Binding::Lit"
```

---

## Task 3 — `Binding::Ref`

**Files:**
- Modify: `core/plan-ir/src/binding.rs`
- Create: `core/plan-ir/tests/binding_ref.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/binding_ref.rs`:

```rust
use codey_plan_ir::Binding;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn ref_roundtrips() {
    let b = Binding::Ref {
        r#ref: codey_plan_ir::binding::RefTarget {
            node: "readme".into(),
            path: "$.content".into(),
        },
    };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"ref": {"node": "readme", "path": "$.content"}}));
    let parsed: Binding = serde_json::from_value(s).unwrap();
    assert_eq!(parsed, b);
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test binding_ref`
Expected: compile error — no `Ref` variant.

- [ ] **Step 3: Extend `Binding` (delegate to codex)**

Modify `core/plan-ir/src/binding.rs`:

```rust
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefTarget {
    pub node: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Binding {
    Lit { lit: JsonValue },
    Ref { r#ref: RefTarget },
}
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all tests pass (3 total).

- [ ] **Step 5: Commit**

```bash
git add core/plan-ir/src/binding.rs core/plan-ir/tests/binding_ref.rs
git commit -m "feat(plan-ir): add Binding::Ref variant"
```

---

## Task 4 — `Binding::Coalesce`

**Files:**
- Modify: `core/plan-ir/src/binding.rs`
- Create: `core/plan-ir/tests/binding_coalesce.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/binding_coalesce.rs`:

```rust
use codey_plan_ir::Binding;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn coalesce_roundtrips() {
    let b = Binding::Coalesce {
        coalesce: vec![
            Binding::Lit { lit: json!(null) },
            Binding::Lit { lit: json!("fallback") },
        ],
    };
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s, json!({"coalesce": [{"lit": null}, {"lit": "fallback"}]}));
}

#[test]
fn coalesce_can_nest_refs() {
    let b: Binding = serde_json::from_value(json!({
        "coalesce": [
            {"ref": {"node": "a", "path": "$.x"}},
            {"lit": "default"}
        ]
    })).unwrap();
    match b {
        Binding::Coalesce { coalesce } => assert_eq!(coalesce.len(), 2),
        _ => panic!("expected coalesce"),
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test binding_coalesce`
Expected: compile error.

- [ ] **Step 3: Extend `Binding`**

Append variant to `core/plan-ir/src/binding.rs`:

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Binding {
    Lit { lit: JsonValue },
    Ref { r#ref: RefTarget },
    Coalesce { coalesce: Vec<Binding> },
}
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-ir
git commit -m "feat(plan-ir): add Binding::Coalesce variant"
```

---

## Task 5 — `Binding::When`

**Files:**
- Modify: `core/plan-ir/src/binding.rs`
- Create: `core/plan-ir/tests/binding_when.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/binding_when.rs`:

```rust
use codey_plan_ir::Binding;
use serde_json::json;

#[test]
fn when_with_then_only() {
    let b: Binding = serde_json::from_value(json!({
        "when": {
            "cond": {"ref": {"node": "check", "path": "$.ok"}},
            "then": {"lit": "yes"}
        }
    })).unwrap();
    match b {
        Binding::When { when } => {
            assert!(when.else_branch.is_none());
        }
        _ => panic!("expected when"),
    }
}

#[test]
fn when_with_then_and_else() {
    let b: Binding = serde_json::from_value(json!({
        "when": {
            "cond": {"lit": true},
            "then": {"lit": "yes"},
            "else": {"lit": "no"}
        }
    })).unwrap();
    let s = serde_json::to_value(&b).unwrap();
    assert!(s["when"]["else"].is_object());
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test binding_when`
Expected: compile error.

- [ ] **Step 3: Extend `Binding`**

Append to `core/plan-ir/src/binding.rs`:

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhenBranch {
    pub cond: Box<Binding>,
    pub then: Box<Binding>,
    #[serde(rename = "else", skip_serializing_if = "Option::is_none", default)]
    pub else_branch: Option<Box<Binding>>,
}

// Add to enum:
//     When { when: WhenBranch },
```

(Codex must update the `Binding` enum to add the variant `When { when: WhenBranch }`.)

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-ir
git commit -m "feat(plan-ir): add Binding::When variant"
```

---

## Task 6 — `Binding::Map`

**Files:**
- Modify: `core/plan-ir/src/binding.rs`
- Create: `core/plan-ir/tests/binding_map.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/binding_map.rs`:

```rust
use codey_plan_ir::Binding;
use serde_json::json;

#[test]
fn map_roundtrips() {
    let b: Binding = serde_json::from_value(json!({
        "map": {
            "over": {"ref": {"node": "files", "path": "$.list"}},
            "as": "file",
            "do": {"ref": {"node": "$file", "path": "$.size"}}
        }
    })).unwrap();
    let s = serde_json::to_value(&b).unwrap();
    assert_eq!(s["map"]["as"], "file");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test binding_map`
Expected: compile error.

- [ ] **Step 3: Extend `Binding`**

Append to `core/plan-ir/src/binding.rs`:

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapBranch {
    pub over: Box<Binding>,
    pub r#as: String,
    pub r#do: Box<Binding>,
}

// Add to enum:
//     Map { map: MapBranch },
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-ir
git commit -m "feat(plan-ir): add Binding::Map variant — 5 primitives complete"
```

---

## Task 7 — `Node` Struct + Policy Enums

**Files:**
- Create: `core/plan-ir/src/policy.rs`
- Create: `core/plan-ir/src/tool_ref.rs`
- Create: `core/plan-ir/src/node.rs`
- Modify: `core/plan-ir/src/lib.rs`
- Create: `core/plan-ir/tests/node.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/node.rs`:

```rust
use codey_plan_ir::{Binding, CachePolicy, ErrorPolicy, Node, ToolRef};
use indexmap::IndexMap;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn node_minimal_roundtrips() {
    let s = json!({
        "id": "readme",
        "tool": "fs.read",
        "inputs": {"path": {"lit": "README.md"}}
    });
    let n: Node = serde_json::from_value(s.clone()).unwrap();
    assert_eq!(n.id, "readme");
    assert_eq!(n.tool, ToolRef::from("fs.read"));
    assert_eq!(n.cache, CachePolicy::default()); // = Memo
    assert_eq!(n.on_error, ErrorPolicy::default()); // = Fail
}

#[test]
fn node_with_all_fields() {
    let n = Node {
        id: "shell".into(),
        tool: ToolRef::from("shell.run"),
        inputs: {
            let mut m = IndexMap::new();
            m.insert("cmd".into(), Binding::Lit { lit: json!("ls") });
            m
        },
        cache: CachePolicy::None,
        on_error: ErrorPolicy::Retry { times: 3 },
        timeout_ms: Some(5000),
        label: Some("list files".into()),
    };
    let s = serde_json::to_value(&n).unwrap();
    let back: Node = serde_json::from_value(s).unwrap();
    assert_eq!(back, n);
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test node`
Expected: compile errors.

- [ ] **Step 3: Implement `policy.rs`**

Write `core/plan-ir/src/policy.rs`:

```rust
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CachePolicy {
    #[default]
    Memo,
    Session,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ErrorPolicy {
    #[default]
    Fail,
    Retry { times: u32 },
    Skip,
    AskModel,
}
```

- [ ] **Step 4: Implement `tool_ref.rs`**

Write `core/plan-ir/src/tool_ref.rs`:

```rust
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ToolRef(pub String);

impl From<&str> for ToolRef {
    fn from(s: &str) -> Self { ToolRef(s.into()) }
}

impl From<String> for ToolRef {
    fn from(s: String) -> Self { ToolRef(s) }
}

impl ToolRef {
    pub fn as_str(&self) -> &str { &self.0 }
}
```

- [ ] **Step 5: Implement `node.rs` (delegate to codex)**

Write `core/plan-ir/src/node.rs`:

```rust
use crate::binding::Binding;
use crate::policy::{CachePolicy, ErrorPolicy};
use crate::tool_ref::ToolRef;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub tool: ToolRef,
    #[serde(default)]
    pub inputs: IndexMap<String, Binding>,
    #[serde(default)]
    pub cache: CachePolicy,
    #[serde(default)]
    pub on_error: ErrorPolicy,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub timeout_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub label: Option<String>,
}
```

- [ ] **Step 6: Re-export in `lib.rs`**

Modify `core/plan-ir/src/lib.rs`:

```rust
pub mod binding;
pub mod node;
pub mod policy;
pub mod tool_ref;

pub use binding::Binding;
pub use node::Node;
pub use policy::{CachePolicy, ErrorPolicy};
pub use tool_ref::ToolRef;
```

- [ ] **Step 7: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all pass.

- [ ] **Step 8: Commit**

```bash
git add core/plan-ir
git commit -m "feat(plan-ir): add Node struct with cache + error policies"
```

---

## Task 8 — `Plan` Struct + `version` Validation

**Files:**
- Create: `core/plan-ir/src/plan.rs`
- Modify: `core/plan-ir/src/lib.rs`
- Create: `core/plan-ir/tests/plan.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/plan.rs`:

```rust
use codey_plan_ir::{Plan, PlanMeta};
use serde_json::json;

#[test]
fn plan_minimal_parses() {
    let p: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "fs.read", "inputs": {"path": {"lit": "README.md"}}}
        ],
        "output": {"ref": {"node": "a", "path": "$.content"}}
    })).unwrap();
    assert_eq!(p.version, "1.0");
    assert_eq!(p.nodes.len(), 1);
    assert_eq!(p.meta, PlanMeta::default());
}

#[test]
fn plan_rejects_unknown_version() {
    let r: Result<Plan, _> = serde_json::from_value(json!({
        "version": "2.0",
        "nodes": [],
        "output": {"lit": null}
    }));
    assert!(r.is_err(), "should reject unknown version");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test plan`
Expected: compile error.

- [ ] **Step 3: Implement `plan.rs` (delegate to codex)**

Write `core/plan-ir/src/plan.rs`:

```rust
use crate::binding::Binding;
use crate::node::Node;
use serde::{Deserialize, Deserializer, Serialize};

const SUPPORTED_VERSION: &str = "1.0";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct PlanMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    #[serde(deserialize_with = "deserialize_version")]
    pub version: String,
    pub nodes: Vec<Node>,
    pub output: Binding,
    #[serde(default)]
    pub meta: PlanMeta,
}

fn deserialize_version<'de, D>(d: D) -> Result<String, D::Error>
where D: Deserializer<'de>
{
    let s = String::deserialize(d)?;
    if s != SUPPORTED_VERSION {
        return Err(serde::de::Error::custom(format!(
            "unsupported Plan version: {s}, expected {SUPPORTED_VERSION}"
        )));
    }
    Ok(s)
}
```

- [ ] **Step 4: Re-export**

Append to `core/plan-ir/src/lib.rs`:

```rust
pub mod plan;
pub use plan::{Plan, PlanMeta};
```

- [ ] **Step 5: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all pass.

- [ ] **Step 6: Commit**

```bash
git add core/plan-ir
git commit -m "feat(plan-ir): add Plan struct with version gate"
```

---

## Task 9 — Golden Roundtrip Tests on Real Fixtures

**Files:**
- Create: `core/plan-ir/tests/golden_fixtures/readme_blob.json`
- Create: `core/plan-ir/tests/golden_fixtures/fanout_map.json`
- Create: `core/plan-ir/tests/golden_roundtrip.rs`

- [ ] **Step 1: Create fixture 1**

Write `core/plan-ir/tests/golden_fixtures/readme_blob.json`:

```json
{
  "version": "1.0",
  "nodes": [
    { "id": "readme", "tool": "fs.read",
      "inputs": { "path": { "lit": "README.md" } },
      "cache": "memo" },
    { "id": "pkg", "tool": "fs.read",
      "inputs": { "path": { "lit": "package.json" } },
      "cache": "memo" },
    { "id": "blob", "tool": "text.concat",
      "inputs": {
        "parts": { "lit": [
          { "ref": { "node": "readme", "path": "$.content" } },
          { "ref": { "node": "pkg", "path": "$.content" } }
        ] }
      },
      "cache": "memo" }
  ],
  "output": { "ref": { "node": "blob", "path": "$.text" } }
}
```

- [ ] **Step 2: Create fixture 2**

Write `core/plan-ir/tests/golden_fixtures/fanout_map.json`:

```json
{
  "version": "1.0",
  "nodes": [
    { "id": "list", "tool": "fs.glob",
      "inputs": { "pattern": { "lit": "src/**/*.rs" } } },
    { "id": "sizes", "tool": "text.collect",
      "inputs": {
        "items": {
          "map": {
            "over": { "ref": { "node": "list", "path": "$.paths" } },
            "as": "p",
            "do": { "ref": { "node": "$p", "path": "$" } }
          }
        }
      } }
  ],
  "output": { "ref": { "node": "sizes", "path": "$.items" } }
}
```

- [ ] **Step 3: Write the roundtrip test**

Write `core/plan-ir/tests/golden_roundtrip.rs`:

```rust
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
    assert_eq!(parsed, reparsed, "fixture {} did not roundtrip semantically", name);
}

#[test] fn readme_blob_roundtrips() { roundtrip("readme_blob.json"); }
#[test] fn fanout_map_roundtrips() { roundtrip("fanout_map.json"); }
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-ir --test golden_roundtrip`
Expected: both pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-ir/tests/golden_fixtures core/plan-ir/tests/golden_roundtrip.rs
git commit -m "test(plan-ir): add golden roundtrip fixtures"
```

---

## Task 10 — JSON Schema Generation

**Files:**
- Create: `core/plan-ir/src/schema.rs`
- Modify: `core/plan-ir/src/lib.rs`
- Modify: all type files to add `JsonSchema` derive
- Create: `core/plan-ir/tests/schema.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-ir/tests/schema.rs`:

```rust
use codey_plan_ir::schema::plan_json_schema;
use serde_json::Value;

#[test]
fn schema_generates_and_is_valid_json() {
    let s = plan_json_schema();
    let v: Value = serde_json::to_value(&s).unwrap();
    assert!(v.is_object());
    assert!(v["$schema"].is_string());
    assert!(v["properties"]["nodes"].is_object());
}

#[test]
fn schema_includes_five_binding_variants() {
    let s = plan_json_schema();
    let v: Value = serde_json::to_value(&s).unwrap();
    let dumped = serde_json::to_string(&v).unwrap();
    for kw in ["lit", "ref", "coalesce", "when", "map"] {
        assert!(dumped.contains(kw), "schema missing binding kind: {kw}");
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-ir --test schema`
Expected: compile error.

- [ ] **Step 3: Add `JsonSchema` derive to all IR types (delegate to codex)**

For each of `binding.rs`, `node.rs`, `plan.rs`, `policy.rs`, `tool_ref.rs`: add `schemars::JsonSchema` to derive list. Use `#[schemars(deny_unknown_fields)]` where applicable.

Sample for `binding.rs`:

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Binding { /* ... */ }
```

- [ ] **Step 4: Implement `schema.rs`**

Write `core/plan-ir/src/schema.rs`:

```rust
use crate::plan::Plan;
use schemars::schema::RootSchema;

pub fn plan_json_schema() -> RootSchema {
    schemars::schema_for!(Plan)
}
```

- [ ] **Step 5: Re-export**

Append to `core/plan-ir/src/lib.rs`:

```rust
pub mod schema;
```

- [ ] **Step 6: Run, verify pass**

Run: `cargo test -p codey-plan-ir`
Expected: all pass.

- [ ] **Step 7: Commit**

```bash
git add core/plan-ir
git commit -m "feat(plan-ir): generate JSON Schema for Plan"
```

---

## Task 11 — `plan-compiler` Crate Skeleton + `ToolCatalog` Trait

**Files:**
- Create: `core/plan-compiler/Cargo.toml`
- Create: `core/plan-compiler/src/lib.rs`
- Create: `core/plan-compiler/src/tool_catalog.rs`
- Create: `core/plan-compiler/src/error.rs`
- Create: `core/plan-compiler/tests/catalog.rs`

- [ ] **Step 1: Create crate `Cargo.toml`**

Write `core/plan-compiler/Cargo.toml`:

```toml
[package]
name = "codey-plan-compiler"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true
license.workspace = true

[dependencies]
codey-plan-ir = { path = "../plan-ir" }
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
indexmap.workspace = true
petgraph.workspace = true
jsonpath_lib.workspace = true

[dev-dependencies]
pretty_assertions.workspace = true
```

- [ ] **Step 2: Write the failing test**

Write `core/plan-compiler/tests/catalog.rs`:

```rust
use codey_plan_compiler::tool_catalog::{StaticToolCatalog, ToolCatalog, ToolSchema};
use codey_plan_ir::ToolRef;
use serde_json::json;

#[test]
fn static_catalog_lookup() {
    let cat = StaticToolCatalog::from_iter([(
        ToolRef::from("fs.read"),
        ToolSchema {
            input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
            output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
            pure: true,
            version: "0.1.0".into(),
        },
    )]);
    let s = cat.lookup(&ToolRef::from("fs.read")).expect("should exist");
    assert!(s.pure);
    assert!(cat.lookup(&ToolRef::from("nonexistent")).is_none());
}
```

- [ ] **Step 3: Run to verify failure**

Run: `cargo test -p codey-plan-compiler`
Expected: compile error.

- [ ] **Step 4: Implement `tool_catalog.rs` + `error.rs` + `lib.rs` (delegate to codex)**

Write `core/plan-compiler/src/error.rs`:

```rust
use codey_plan_ir::ToolRef;
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum CompileError {
    #[error("duplicate node id: {0}")]
    DuplicateNodeId(String),
    #[error("ref points to unknown node: {0}")]
    UnknownNodeRef(String),
    #[error("ref points to nonexistent path {path} in node {node}")]
    UnknownNodePath { node: String, path: String },
    #[error("cycle detected involving node: {0}")]
    Cycle(String),
    #[error("unknown tool: {0:?}")]
    UnknownTool(ToolRef),
    #[error("input field `{field}` missing for tool {tool:?}")]
    MissingInput { tool: ToolRef, field: String },
    #[error("input field `{field}` has type {got}, expected {expected} for tool {tool:?}")]
    InputTypeMismatch { tool: ToolRef, field: String, got: String, expected: String },
    #[error("when.cond must resolve to boolean, got {0}")]
    WhenCondNotBool(String),
    #[error("map.over must resolve to array, got {0}")]
    MapOverNotArray(String),
}
```

Write `core/plan-compiler/src/tool_catalog.rs`:

```rust
use codey_plan_ir::ToolRef;
use indexmap::IndexMap;
use serde_json::Value as JsonValue;

#[derive(Clone, Debug, PartialEq)]
pub struct ToolSchema {
    pub input: JsonValue,
    pub output: JsonValue,
    pub pure: bool,
    pub version: String,
}

pub trait ToolCatalog {
    fn lookup(&self, tool: &ToolRef) -> Option<&ToolSchema>;
}

#[derive(Clone, Debug, Default)]
pub struct StaticToolCatalog {
    map: IndexMap<ToolRef, ToolSchema>,
}

impl FromIterator<(ToolRef, ToolSchema)> for StaticToolCatalog {
    fn from_iter<I: IntoIterator<Item = (ToolRef, ToolSchema)>>(iter: I) -> Self {
        StaticToolCatalog { map: iter.into_iter().collect() }
    }
}

impl ToolCatalog for StaticToolCatalog {
    fn lookup(&self, tool: &ToolRef) -> Option<&ToolSchema> {
        self.map.get(tool)
    }
}
```

Write `core/plan-compiler/src/lib.rs`:

```rust
pub mod error;
pub mod tool_catalog;

pub use error::CompileError;
pub use tool_catalog::{StaticToolCatalog, ToolCatalog, ToolSchema};
```

- [ ] **Step 5: Run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: 1 test passes.

- [ ] **Step 6: Commit**

```bash
git add core/plan-compiler Cargo.toml
git commit -m "feat(plan-compiler): bootstrap crate with ToolCatalog + CompileError"
```

---

## Task 12 — Validator: Unique Node IDs

**Files:**
- Create: `core/plan-compiler/src/validator.rs`
- Modify: `core/plan-compiler/src/lib.rs`
- Create: `core/plan-compiler/tests/validator_ids.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-compiler/tests/validator_ids.rs`:

```rust
use codey_plan_compiler::{CompileError, validator::check_unique_ids};
use codey_plan_ir::Plan;
use serde_json::json;

fn plan(value: serde_json::Value) -> Plan {
    serde_json::from_value(value).unwrap()
}

#[test]
fn unique_ids_ok() {
    let p = plan(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "b", "tool": "x", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert_eq!(check_unique_ids(&p), Ok(()));
}

#[test]
fn duplicate_ids_err() {
    let p = plan(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "a", "tool": "y", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert_eq!(check_unique_ids(&p), Err(CompileError::DuplicateNodeId("a".into())));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-compiler --test validator_ids`
Expected: compile error.

- [ ] **Step 3: Implement (delegate to codex)**

Write `core/plan-compiler/src/validator.rs`:

```rust
use crate::error::CompileError;
use codey_plan_ir::Plan;
use std::collections::HashSet;

pub fn check_unique_ids(plan: &Plan) -> Result<(), CompileError> {
    let mut seen = HashSet::new();
    for n in &plan.nodes {
        if !seen.insert(n.id.as_str()) {
            return Err(CompileError::DuplicateNodeId(n.id.clone()));
        }
    }
    Ok(())
}
```

Append to `lib.rs`:

```rust
pub mod validator;
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-compiler
git commit -m "feat(plan-compiler): validator for unique node IDs"
```

---

## Task 13 — Validator: All `ref.node` Exist + No Cycles (Topo Sort)

**Files:**
- Create: `core/plan-compiler/src/topo.rs`
- Modify: `core/plan-compiler/src/lib.rs`
- Create: `core/plan-compiler/tests/topo.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-compiler/tests/topo.rs`:

```rust
use codey_plan_compiler::{CompileError, topo::topo_levels};
use codey_plan_ir::Plan;
use serde_json::json;

fn p(v: serde_json::Value) -> Plan { serde_json::from_value(v).unwrap() }

#[test]
fn independent_nodes_same_level() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "b", "tool": "x", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    let levels = topo_levels(&plan).unwrap();
    assert_eq!(levels.len(), 1);
    assert_eq!(levels[0].len(), 2);
}

#[test]
fn chain_two_levels() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {}},
            {"id": "b", "tool": "x", "inputs": {"in": {"ref": {"node": "a", "path": "$"}}}}
        ],
        "output": {"ref": {"node": "b", "path": "$"}}
    }));
    let levels = topo_levels(&plan).unwrap();
    assert_eq!(levels, vec![vec!["a".to_string()], vec!["b".to_string()]]);
}

#[test]
fn cycle_rejected() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {"in": {"ref": {"node": "b", "path": "$"}}}},
            {"id": "b", "tool": "x", "inputs": {"in": {"ref": {"node": "a", "path": "$"}}}}
        ],
        "output": {"lit": null}
    }));
    assert!(matches!(topo_levels(&plan), Err(CompileError::Cycle(_))));
}

#[test]
fn unknown_ref_rejected() {
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "x", "inputs": {"in": {"ref": {"node": "ghost", "path": "$"}}}}
        ],
        "output": {"lit": null}
    }));
    assert_eq!(topo_levels(&plan), Err(CompileError::UnknownNodeRef("ghost".into())));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-compiler --test topo`
Expected: compile error.

- [ ] **Step 3: Implement (delegate to codex)**

Write `core/plan-compiler/src/topo.rs`:

```rust
use crate::error::CompileError;
use codey_plan_ir::{Binding, Plan};
use petgraph::algo::toposort;
use petgraph::graphmap::DiGraphMap;
use std::collections::{BTreeMap, HashSet};

/// Walk a Binding and collect all referenced node IDs.
pub(crate) fn collect_refs(b: &Binding, out: &mut HashSet<String>) {
    match b {
        Binding::Lit { .. } => {}
        Binding::Ref { r#ref } => { out.insert(r#ref.node.clone()); }
        Binding::Coalesce { coalesce } => for x in coalesce { collect_refs(x, out); }
        Binding::When { when } => {
            collect_refs(&when.cond, out);
            collect_refs(&when.then, out);
            if let Some(e) = &when.else_branch { collect_refs(e, out); }
        }
        Binding::Map { map } => {
            collect_refs(&map.over, out);
            collect_refs(&map.r#do, out);
        }
    }
}

pub fn topo_levels(plan: &Plan) -> Result<Vec<Vec<String>>, CompileError> {
    let ids: HashSet<&str> = plan.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut g: DiGraphMap<&str, ()> = DiGraphMap::new();
    for n in &plan.nodes {
        g.add_node(n.id.as_str());
    }
    for n in &plan.nodes {
        let mut refs = HashSet::new();
        for b in n.inputs.values() {
            collect_refs(b, &mut refs);
        }
        for r in &refs {
            if !ids.contains(r.as_str()) {
                return Err(CompileError::UnknownNodeRef(r.clone()));
            }
            g.add_edge(r.as_str(), n.id.as_str(), ());
        }
    }
    // Cycle check via toposort.
    if let Err(c) = toposort(&g, None) {
        return Err(CompileError::Cycle(c.node_id().to_string()));
    }
    // Compute levels (Kahn).
    let mut indeg: BTreeMap<&str, usize> = ids.iter().map(|s| (*s, 0)).collect();
    for (u, v, _) in g.all_edges() {
        *indeg.get_mut(v).unwrap() += 1;
        let _ = u; // silence unused warn if compiler complains
    }
    let mut levels: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<&str> = indeg.iter().filter(|(_, &d)| d == 0).map(|(k, _)| *k).collect();
    while !current.is_empty() {
        levels.push(current.iter().map(|s| s.to_string()).collect());
        let mut next: Vec<&str> = Vec::new();
        for u in &current {
            for v in g.neighbors(u) {
                let d = indeg.get_mut(v).unwrap();
                *d -= 1;
                if *d == 0 { next.push(v); }
            }
            indeg.remove(u);
        }
        current = next;
    }
    Ok(levels)
}
```

Append to `lib.rs`:

```rust
pub mod topo;
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-compiler
git commit -m "feat(plan-compiler): topo sort with cycle + unknown-ref detection"
```

---

## Task 14 — Static Check: `ref.path` Resolves Against Output Schema

**Files:**
- Create: `core/plan-compiler/src/path_resolve.rs`
- Modify: `core/plan-compiler/src/lib.rs`
- Create: `core/plan-compiler/tests/path_resolve.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-compiler/tests/path_resolve.rs`:

```rust
use codey_plan_compiler::path_resolve::resolve_path_type;
use serde_json::json;

#[test]
fn resolves_top_level_string() {
    let schema = json!({
        "type": "object",
        "properties": {"content": {"type": "string"}},
        "required": ["content"]
    });
    let t = resolve_path_type(&schema, "$.content").unwrap();
    assert_eq!(t, "string");
}

#[test]
fn resolves_nested_array_element() {
    let schema = json!({
        "type": "object",
        "properties": {"items": {"type": "array", "items": {"type": "number"}}}
    });
    let t = resolve_path_type(&schema, "$.items").unwrap();
    assert_eq!(t, "array");
}

#[test]
fn fails_on_unknown_path() {
    let schema = json!({"type": "object", "properties": {"a": {"type": "string"}}});
    assert!(resolve_path_type(&schema, "$.missing").is_err());
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-compiler --test path_resolve`
Expected: compile error.

- [ ] **Step 3: Implement (delegate to codex)**

Write `core/plan-compiler/src/path_resolve.rs`:

```rust
use serde_json::Value as JsonValue;

/// Resolve a simple JSONPath against a JSON Schema fragment and return the
/// JSON Schema `type` keyword at that location.
///
/// Supports only the subset we emit in tool schemas:
///   - `$`, `$.field`, `$.field.sub`, `$.field[*]`
///
/// Returns the type string ("object", "string", "number", "array", "boolean", "null", "any")
/// or an error if the path doesn't resolve.
pub fn resolve_path_type(schema: &JsonValue, path: &str) -> Result<String, String> {
    let segments = parse_path(path)?;
    let mut cur = schema;
    for seg in segments {
        match seg {
            Segment::Root => {}
            Segment::Field(name) => {
                let props = cur.get("properties").and_then(|v| v.as_object())
                    .ok_or_else(|| format!("no properties at segment .{name}"))?;
                cur = props.get(&name)
                    .ok_or_else(|| format!("unknown property .{name}"))?;
            }
            Segment::AnyIndex => {
                cur = cur.get("items")
                    .ok_or_else(|| "array has no items schema".to_string())?;
            }
        }
    }
    let t = cur.get("type").and_then(|v| v.as_str()).unwrap_or("any").to_string();
    Ok(t)
}

enum Segment { Root, Field(String), AnyIndex }

fn parse_path(path: &str) -> Result<Vec<Segment>, String> {
    if !path.starts_with('$') { return Err(format!("path must start with $: {path}")); }
    let mut out = vec![Segment::Root];
    let mut rest = &path[1..];
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('.') {
            let end = stripped.find(|c: char| c == '.' || c == '[').unwrap_or(stripped.len());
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
```

Append to `lib.rs`:

```rust
pub mod path_resolve;
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-compiler
git commit -m "feat(plan-compiler): JSONPath type resolution against tool output schema"
```

---

## Task 15 — Static Checks: Input Field Types, `when.cond` bool, `map.over` array

**Files:**
- Create: `core/plan-compiler/src/static_checks.rs`
- Modify: `core/plan-compiler/src/lib.rs`
- Create: `core/plan-compiler/tests/static_checks.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-compiler/tests/static_checks.rs`:

```rust
use codey_plan_compiler::{
    CompileError, StaticToolCatalog, ToolCatalog, ToolSchema,
    static_checks::check_plan_types,
};
use codey_plan_ir::{Plan, ToolRef};
use serde_json::json;

fn make_catalog() -> StaticToolCatalog {
    StaticToolCatalog::from_iter([
        (ToolRef::from("fs.read"), ToolSchema {
            input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
            output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
            pure: true, version: "0.1.0".into(),
        }),
    ])
}

fn p(v: serde_json::Value) -> Plan { serde_json::from_value(v).unwrap() }

#[test]
fn ok_plan_typechecks() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "fs.read", "inputs": {"path": {"lit": "x"}}}
        ],
        "output": {"ref": {"node": "r", "path": "$.content"}}
    }));
    assert_eq!(check_plan_types(&plan, &cat), Ok(()));
}

#[test]
fn missing_required_input_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "fs.read", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert!(matches!(check_plan_types(&plan, &cat),
        Err(CompileError::MissingInput { field, .. }) if field == "path"));
}

#[test]
fn unknown_tool_rejected() {
    let cat = make_catalog();
    let plan = p(json!({
        "version": "1.0",
        "nodes": [
            {"id": "r", "tool": "ghost.fn", "inputs": {}}
        ],
        "output": {"lit": null}
    }));
    assert!(matches!(check_plan_types(&plan, &cat), Err(CompileError::UnknownTool(_))));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-compiler --test static_checks`
Expected: compile error.

- [ ] **Step 3: Implement (delegate to codex)**

Write `core/plan-compiler/src/static_checks.rs`:

```rust
use crate::error::CompileError;
use crate::path_resolve::resolve_path_type;
use crate::tool_catalog::ToolCatalog;
use codey_plan_ir::{Binding, Plan};
use std::collections::HashMap;

pub fn check_plan_types(plan: &Plan, cat: &dyn ToolCatalog) -> Result<(), CompileError> {
    // Index node -> output schema by tool catalog lookup.
    let mut node_output: HashMap<&str, &serde_json::Value> = HashMap::new();
    for n in &plan.nodes {
        let schema = cat.lookup(&n.tool)
            .ok_or_else(|| CompileError::UnknownTool(n.tool.clone()))?;
        node_output.insert(n.id.as_str(), &schema.output);
    }
    for n in &plan.nodes {
        let schema = cat.lookup(&n.tool).unwrap();
        let input_props = schema.input.get("properties").and_then(|v| v.as_object());
        let required: Vec<&str> = schema.input.get("required")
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
            let got = binding_type(binding, &node_output)?;
            if !type_compatible(&got, expected) {
                return Err(CompileError::InputTypeMismatch {
                    tool: n.tool.clone(),
                    field: field.clone(),
                    got, expected: expected.to_string(),
                });
            }
        }
    }
    Ok(())
}

fn binding_type(b: &Binding, node_output: &HashMap<&str, &serde_json::Value>) -> Result<String, CompileError> {
    Ok(match b {
        Binding::Lit { lit } => json_value_type(lit),
        Binding::Ref { r#ref } => {
            let out = node_output.get(r#ref.node.as_str())
                .ok_or_else(|| CompileError::UnknownNodeRef(r#ref.node.clone()))?;
            resolve_path_type(out, &r#ref.path)
                .map_err(|_| CompileError::UnknownNodePath { node: r#ref.node.clone(), path: r#ref.path.clone() })?
        }
        Binding::Coalesce { coalesce } => {
            for x in coalesce { binding_type(x, node_output)?; }
            "any".into()
        }
        Binding::When { when } => {
            let c = binding_type(&when.cond, node_output)?;
            if c != "boolean" && c != "any" {
                return Err(CompileError::WhenCondNotBool(c));
            }
            binding_type(&when.then, node_output)?
        }
        Binding::Map { map } => {
            let o = binding_type(&map.over, node_output)?;
            if o != "array" && o != "any" {
                return Err(CompileError::MapOverNotArray(o));
            }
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
    }.into()
}

fn type_compatible(got: &str, expected: &str) -> bool {
    got == expected || got == "any" || expected == "any" || expected.is_empty()
}
```

Append to `lib.rs`:

```rust
pub mod static_checks;
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-compiler
git commit -m "feat(plan-compiler): type checks for inputs, when.cond, map.over"
```

---

## Task 16 — `CompiledPlan` + Top-Level `compile()` Pipeline

**Files:**
- Create: `core/plan-compiler/src/compiled.rs`
- Modify: `core/plan-compiler/src/lib.rs`
- Create: `core/plan-compiler/tests/compile.rs`

- [ ] **Step 1: Write the failing test**

Write `core/plan-compiler/tests/compile.rs`:

```rust
use codey_plan_compiler::{compile, CompileError, StaticToolCatalog, ToolSchema};
use codey_plan_ir::{Plan, ToolRef};
use serde_json::json;

fn cat() -> StaticToolCatalog {
    StaticToolCatalog::from_iter([
        (ToolRef::from("fs.read"), ToolSchema {
            input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
            output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
            pure: true, version: "0.1.0".into(),
        }),
        (ToolRef::from("text.concat"), ToolSchema {
            input: json!({"type": "object", "properties": {"parts": {"type": "array"}}, "required": ["parts"]}),
            output: json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}),
            pure: true, version: "0.1.0".into(),
        }),
    ])
}

#[test]
fn end_to_end_compile_on_readme_blob_fixture() {
    let raw = include_str!("../../plan-ir/tests/golden_fixtures/readme_blob.json");
    let plan: Plan = serde_json::from_str(raw).unwrap();
    let compiled = compile(&plan, &cat()).expect("should compile");
    assert_eq!(compiled.levels.len(), 2);
    assert_eq!(compiled.levels[0].len(), 2); // readme, pkg parallel
    assert_eq!(compiled.levels[1], vec!["blob"]);
}

#[test]
fn compile_propagates_duplicate_id_error() {
    let plan: Plan = serde_json::from_value(json!({
        "version": "1.0",
        "nodes": [
            {"id": "a", "tool": "fs.read", "inputs": {"path": {"lit": "x"}}},
            {"id": "a", "tool": "fs.read", "inputs": {"path": {"lit": "y"}}}
        ],
        "output": {"lit": null}
    })).unwrap();
    assert_eq!(compile(&plan, &cat()), Err(CompileError::DuplicateNodeId("a".into())));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p codey-plan-compiler --test compile`
Expected: compile error.

- [ ] **Step 3: Implement (delegate to codex)**

Write `core/plan-compiler/src/compiled.rs`:

```rust
use codey_plan_ir::Plan;

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledPlan {
    pub plan: Plan,
    pub levels: Vec<Vec<String>>,
}
```

Append to `core/plan-compiler/src/lib.rs`:

```rust
pub mod compiled;
pub use compiled::CompiledPlan;

use codey_plan_ir::Plan;
use crate::tool_catalog::ToolCatalog;

pub fn compile(plan: &Plan, cat: &dyn ToolCatalog) -> Result<CompiledPlan, CompileError> {
    validator::check_unique_ids(plan)?;
    let levels = topo::topo_levels(plan)?;
    static_checks::check_plan_types(plan, cat)?;
    Ok(CompiledPlan { plan: plan.clone(), levels })
}
```

- [ ] **Step 4: Run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add core/plan-compiler
git commit -m "feat(plan-compiler): top-level compile() pipeline + CompiledPlan"
```

---

## Task 17 — Property Tests on IR

**Files:**
- Create: `core/plan-ir/tests/property_tests.rs`

- [ ] **Step 1: Write the property tests**

Write `core/plan-ir/tests/property_tests.rs`:

```rust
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
        any::<i32>().prop_map(|i| JsonValue::from(i)),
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
```

- [ ] **Step 2: Run, verify pass**

Run: `cargo test -p codey-plan-ir --test property_tests`
Expected: 1 proptest passes (default 256 cases).

- [ ] **Step 3: Commit**

```bash
git add core/plan-ir/tests/property_tests.rs
git commit -m "test(plan-ir): proptest for Binding::Lit JSON roundtrip"
```

---

## Task 18 — Golden Compile Tests

**Files:**
- Create: `core/plan-compiler/tests/golden_fixtures/readme_blob.expected.json`
- Create: `core/plan-compiler/tests/golden_compile.rs`

- [ ] **Step 1: Create expected fixture**

Write `core/plan-compiler/tests/golden_fixtures/readme_blob.expected.json`:

```json
{
  "levels": [
    ["pkg", "readme"],
    ["blob"]
  ]
}
```

(Note: level 0 is sorted alphabetically for determinism; codex must ensure `topo_levels` outputs alphabetically-sorted level contents — update topo.rs if not.)

- [ ] **Step 2: Write the failing test**

Write `core/plan-compiler/tests/golden_compile.rs`:

```rust
use codey_plan_compiler::{compile, StaticToolCatalog, ToolSchema};
use codey_plan_ir::{Plan, ToolRef};
use pretty_assertions::assert_eq;
use serde_json::{json, Value};

fn cat() -> StaticToolCatalog {
    StaticToolCatalog::from_iter([
        (ToolRef::from("fs.read"), ToolSchema {
            input: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
            output: json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["content"]}),
            pure: true, version: "0.1.0".into(),
        }),
        (ToolRef::from("text.concat"), ToolSchema {
            input: json!({"type": "object", "properties": {"parts": {"type": "array"}}, "required": ["parts"]}),
            output: json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}),
            pure: true, version: "0.1.0".into(),
        }),
    ])
}

#[test]
fn golden_readme_blob() {
    let raw = include_str!("../../plan-ir/tests/golden_fixtures/readme_blob.json");
    let plan: Plan = serde_json::from_str(raw).unwrap();
    let compiled = compile(&plan, &cat()).unwrap();
    let expected: Value = serde_json::from_str(include_str!("golden_fixtures/readme_blob.expected.json")).unwrap();
    let got = json!({ "levels": compiled.levels });
    assert_eq!(got, expected);
}
```

- [ ] **Step 3: Run, verify pass**

Run: `cargo test -p codey-plan-compiler --test golden_compile`
Expected: pass (if topo_levels sorts alphabetically) or actionable diff to fix.

- [ ] **Step 4: If diff fails, fix topo.rs (delegate to codex)**

If the test fails on ordering, modify `topo.rs` so each level's `Vec<String>` is sorted before being pushed — `current.sort();` before `levels.push(...)`.

- [ ] **Step 5: Re-run, verify pass**

Run: `cargo test -p codey-plan-compiler`
Expected: all pass.

- [ ] **Step 6: Commit**

```bash
git add core/plan-compiler
git commit -m "test(plan-compiler): golden compile test on shared fixture"
```

---

## Task 19 — Clippy + Rustfmt Clean

**Files:**
- All `.rs` files

- [ ] **Step 1: Run rustfmt**

Run: `cargo fmt --all -- --check`
Expected: no diffs. If diffs exist: `cargo fmt --all` then commit.

- [ ] **Step 2: Run clippy with workspace warnings as errors**

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: zero warnings. If any, fix (delegate to codex).

- [ ] **Step 3: Commit any cleanup**

```bash
git add -u
git commit -m "chore: rustfmt + clippy clean across workspace" || echo "no changes"
```

---

## Task 20 — README + Manual Example

**Files:**
- Create: `core/plan-ir/examples/parse_plan.rs`
- Create: `README.md` (project root)

- [ ] **Step 1: Create example utility**

Write `core/plan-ir/examples/parse_plan.rs`:

```rust
use codey_plan_ir::Plan;
use std::io::Read;

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let plan: Plan = serde_json::from_str(&buf).expect("parse plan");
    println!("Parsed plan with {} node(s), version {}", plan.nodes.len(), plan.version);
    for n in &plan.nodes {
        println!("  - {} ({})", n.id, n.tool.as_str());
    }
}
```

- [ ] **Step 2: Run it on a fixture**

Run:
```bash
cat core/plan-ir/tests/golden_fixtures/readme_blob.json | cargo run -q -p codey-plan-ir --example parse_plan
```
Expected output:
```
Parsed plan with 3 node(s), version 1.0
  - readme (fs.read)
  - pkg (fs.read)
  - blob (text.concat)
```

- [ ] **Step 3: Write minimal README**

Write `/home/exieyuq/my-project/cybernetics/workspace/codeY/README.md`:

```markdown
# codeY

SDK-first AI agent harness with declarative Plan-Graph IR. See `docs/superpowers/specs/`.

## Status

Plan 1 (Plan-IR + Plan-Compiler) implementation in progress.

## Build

\`\`\`
cargo test --workspace
\`\`\`

## License

Apache-2.0
```

- [ ] **Step 4: Commit**

```bash
git add core/plan-ir/examples README.md
git commit -m "docs: add README and parse_plan example"
```

---

## Task 21 — Final Verification

- [ ] **Step 1: Full test run**

Run: `cargo test --workspace`
Expected: all tests pass; report task counts in commit msg if helpful.

- [ ] **Step 2: Confirm crate structure matches plan**

Run:
```bash
find core -name '*.rs' | sort
ls core/plan-ir/tests/golden_fixtures core/plan-compiler/tests/golden_fixtures
```
Expected: file list matches the File Structure section at top of this plan.

- [ ] **Step 3: Tag end-of-Plan-1**

```bash
git tag v0.1.0-plan-1-complete
```

- [ ] **Step 4: Plan handoff**

State explicitly in the final commit message that **Plan 1 is complete and Plan 2 (DAG Runtime) can begin**. Plan 2 will depend on:
- `codey_plan_ir::Plan` (data model)
- `codey_plan_compiler::compile()` (returns `CompiledPlan`)
- `codey_plan_compiler::tool_catalog::ToolCatalog` (executor will call tools through this trait)

---

## Self-Review Notes

**Spec coverage check (against `2026-05-24-codeY-design.md`):**
- §4.1 Plan top-level struct → Task 8 ✓
- §4.2 Five Binding primitives → Tasks 2-6 ✓
- §4.3 Static guarantees:
  - unique node IDs → Task 12 ✓
  - refs exist + no cycles → Task 13 ✓
  - ref.path resolves → Task 14 ✓
  - input types match → Task 15 ✓
  - when.cond is boolean → Task 15 ✓
  - map.over is array → Task 15 ✓
- §4.4 JSON example → Task 9 fixture ✓
- §4.5 Schema versioning → Task 8 (`deserialize_version`) ✓ + Task 10 (`plan_json_schema`)

**Out of scope for Plan 1** (correctly deferred):
- Cache key computation → Plan 2
- Sandbox/rollout → Plan 2/3
- Agent loop / Claude → Plan 5
- Tool execution → Plan 3

**Placeholder scan:** none found. Every step has runnable test code, runnable command, or concrete config.

**Type consistency:** `CompileError` variants used in tests (Tasks 12, 13, 15) match definition (Task 11). `Binding` variants match across all tests. `compile()` signature consistent throughout.
