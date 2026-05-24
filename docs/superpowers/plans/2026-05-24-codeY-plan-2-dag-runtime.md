# Plan 2 — DAG Runtime (MVE)

**前置 tag**：`v0.1.1-plan-1.5-complete`。完成后 tag `v0.2.0-plan-2-complete`。

**目标**：把 `CompiledPlan` 真正异步执行起来。完工标志：一个 hello-world plan（"读 README.md + 读 package.json + concat"）能端到端跑通，含 cache 命中和路径白名单两条护栏。

**Spec 参照**：`docs/superpowers/specs/2026-05-24-codeY-design.md` §5（含 v1.0 MVE 边注）。

**纪律**：每个 task TDD；commit 粒度 = task；每 commit 跑过 `cargo test --workspace`；最后整体 fmt + clippy 干净。

---

## 总览

| Task | 名称 | 主要 crate / 文件 | 预估 commit |
|---|---|---|---|
| A | 类型系统升级（binding_type → schema 子树 + 严格化） | core/plan-compiler | 3 |
| B | Tool trait + ToolRegistry + ToolError | core/runtime（新） | 1 |
| C | 3 个 builtin tool（fs.read / fs.write / text.concat） | core/runtime | 1 |
| D | Binding evaluator + JSON-path 取值 | core/runtime | 1 |
| E | Cache trait + InMemoryCache + key 计算 | core/runtime | 1 |
| F | Executor（async、levels、cache 集成） | core/runtime | 1 |
| G | on_error: Fail + Retry | core/runtime | 1 |
| H | 集成测试（hello world + cache 命中 + 白名单 reject + retry） | core/runtime/tests | 1 |
| I | fmt + clippy + README + tag | — | 1 |

总计：~11 commit。

---

## 依赖增加

更新 `Cargo.toml`（workspace.dependencies）：

```toml
tokio = { version = "1", features = ["rt-multi-thread", "macros", "fs", "io-util", "sync"] }
async-trait = "0.1"
blake3 = "1"
serde_jcs = "0.1"
```

`members` 追加 `"core/runtime"`。

---

## Task A — 类型系统升级（清 P1 + §4.3 第 8 条）

**动机**：当前 `binding_type` 返回 `String`，粒度过粗。MVE 的 input/output schema 校验、`local.path` 在 element 类型上严格解析、coalesce/when 类型合并、未知字段拒绝——都依赖完整 schema 子树。一次性升级，把之前推迟的 P1/§4.3.8 全部清掉。

**拆 3 个 commit**：A.1 path resolver / A.2 binding_type schema 化 / A.3 严格化（未知字段 + when else 同型）。

### A.1 — path_resolve 加 schema 子树返回

**文件**
- 改：`core/plan-compiler/src/path_resolve.rs`
- 改：`core/plan-compiler/tests/path_resolve.rs`

**步骤**
1. 加新函数 `pub fn resolve_path_schema(schema: &JsonValue, path: &str) -> Result<&JsonValue, String>`：和现有 `resolve_path_type` 同一套 segment 解析，但返回到达点的整个 schema 子树而非只 `"type"` 字段。
2. `resolve_path_type` 改成 thin wrapper（调 schema 版后读 `type`），保留对外接口暂不影响其他调用方。
3. 测试：追加 `path_resolves_to_full_object_schema` —— 解析 `$.items[*]` 返回的 `&JsonValue` 必须包含 `type: object` 和 `properties`。
4. 验证：`cargo test -p codey-plan-compiler` 全绿。
5. Commit：
   ```
   feat(plan-compiler): path resolver returns full schema subtree

   Prep for binding_type schema-based type checking (Plan 2 Task A).

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

### A.2 — binding_type 返回 JsonValue

**文件**
- 改：`core/plan-compiler/src/static_checks.rs`
- 改：`core/plan-compiler/src/error.rs`
- 改：`core/plan-compiler/tests/static_checks.rs`

**步骤**
1. 加 `CompileError::UnknownLocalPath { name: String, path: String }` 变体。
2. `binding_type` 签名改：返回 `Result<JsonValue, CompileError>`（owned schema 子树）。
3. `scope: &mut Vec<&'a str>` 改成 `scope: &mut Vec<(&'a str, JsonValue)>` —— 局部变量名 + 该变量的 element schema。
4. 各变体改写：
   - `Lit { lit }`：从字面量推 `{"type": "string|number|...|null"}` 的最简 schema。array/object 字面量返回 `{"type": "array"}` 或 `{"type": "object"}`（不再递归推 items/properties——这是字面量，结构在编译期已知但 v1 不展开）。
   - `Ref { ref }`：`resolve_path_schema(node_output, path).clone()`；失败照旧。
   - `Local { local }`：scope 反向查 name；找到后用 `resolve_path_schema(element_schema, local.path).clone()`；解析失败返回新加的 `UnknownLocalPath`。
   - `Coalesce`：合并所有分支 schema —— v1 简化：要求所有非-any 分支返回同一个 `type` 字段值；否则 `CoalesceTypeMismatch`（保持现有变体）。返回第一个 non-any 分支的 schema。
   - `When`：cond 类型必须是 bool 或 any；**新增**：then/else 类型必须同 type（用同 Coalesce 的合并规则）；如无 else 则允许（返回 then 的 schema）。
   - `Map`：over 类型必须是 array 或 any；从 over schema 取 `items` 作为 element schema（缺则用 `{"type": "any"}`）；scope push `(map.as, element_schema)`；递归 do 拿 do_schema；pop；返回 `{"type": "array", "items": do_schema}`。
5. 外层 `check_plan_types` 的 input 类型比较：拿 expected schema（来自 tool input_schema 的 properties[field]），got schema（来自 binding_type）；写 helper `schema_compatible(got: &JsonValue, expected: &JsonValue) -> bool`：v1 简化策略：
   - 比较 `type` 字段相等，或任一为 "any"，或 expected 缺 type
   - 不递归 items / properties（v1 范围；Plan 3+ 加深）
6. 测试更新：
   - 现有所有"对 type 字符串断言"的测试改成断言新结构（如 `InputTypeMismatch.got` 现在仍是 String，但用 `serde_json::to_string` of schema）—— **决定**：保留 `InputTypeMismatch` 的 `got: String, expected: String` 字段，用 `schema.to_string()` 填进去；好处是错误信息可读。
   - 加 `local_with_invalid_path_in_element_type_errors` 测试：fanout 一个 array of object，map.do 用 `local.path = "$.nonexistent"`，期望 `UnknownLocalPath`。
   - 加 `when_then_else_type_mismatch_errors` 测试：cond 是 bool，then 是 string lit，else 是 number lit，期望 `CoalesceTypeMismatch` 或新加错误（决定：复用 `CoalesceTypeMismatch`，因为合并规则相同）。
7. 验证：`cargo test --workspace` 全绿。Plan 1.5 标注的 `local_inside_map_resolves_to_any_v1` 测试可能需要重命名为 `local_inside_map_resolves_to_element_schema`，并断言具体类型。
8. Commit：
   ```
   feat(plan-compiler): binding_type returns full schema subtree

   Threads JSON Schema subtrees through type checking. Enables:
   - local.path strict resolution against map.over element type
     (closes spec §4.3 item 8, deferred in Plan 1.5)
   - when.then/else type unification
   - foundation for Plan 2 runtime input/output validation

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

### A.3 — 严格化：未知 input 字段 + when else 必须存在或同型

**文件**
- 改：`core/plan-compiler/src/error.rs`
- 改：`core/plan-compiler/src/static_checks.rs`
- 改：`core/plan-compiler/tests/static_checks.rs`

**步骤**
1. 加 `CompileError::UnknownInputField { tool: ToolRef, field: String }` 变体。
2. `check_plan_types` 的内层 `for (field, binding) in &n.inputs`：若 `input_props.and_then(|m| m.get(field))` 返回 None，且 input schema 没有 `additionalProperties: true`，则报 `UnknownInputField`。v1 简化：不查 additionalProperties，未列出就拒绝。
3. when 严格化（在 A.2 已做合并；A.3 在这里只是补 if-else 不平衡的边界测试）：
   - 加测试 `when_without_else_returns_then_type`：cond bool, then string, no else → 类型 string，编译通过。
   - 加测试 `when_with_else_resolves_to_common_type`：cond bool, then string lit, else string ref → 通过；then string, else number → 错。
4. 测试 `unknown_input_field_rejected`：plan 节点 inputs 里塞一个 tool schema 没声明的字段，期望 `UnknownInputField`。
5. 验证：`cargo test --workspace` 全绿。
6. Commit：
   ```
   feat(plan-compiler): reject unknown input fields, strict when branches

   Closes remaining P1 issues from end-of-Plan-1 review.

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task B — Tool trait + ToolRegistry

**新 crate**：`core/runtime`

**文件**
- 新：`core/runtime/Cargo.toml`
- 新：`core/runtime/src/lib.rs`
- 新：`core/runtime/src/tool.rs`
- 新：`core/runtime/src/error.rs`
- 新：`core/runtime/tests/tool_registry.rs`
- 改：`Cargo.toml`（workspace members + workspace.dependencies 增 tokio/async-trait）

**步骤**

1. **创建 crate**。`core/runtime/Cargo.toml`：
   ```toml
   [package]
   name = "codey-runtime"
   version = "0.1.0"
   edition.workspace = true
   rust-version.workspace = true
   license.workspace = true
   authors.workspace = true

   [dependencies]
   codey-plan-ir = { path = "../plan-ir" }
   codey-plan-compiler = { path = "../plan-compiler" }
   serde.workspace = true
   serde_json.workspace = true
   thiserror.workspace = true
   tokio = { workspace = true }
   async-trait = { workspace = true }
   blake3 = { workspace = true }
   serde_jcs = { workspace = true }

   [dev-dependencies]
   pretty_assertions.workspace = true
   tokio = { workspace = true, features = ["test-util"] }
   ```

2. **更新 workspace `Cargo.toml`**：
   - `members` 加 `"core/runtime"`
   - `[workspace.dependencies]` 加：
     ```toml
     tokio = { version = "1", features = ["rt-multi-thread", "macros", "fs", "io-util", "sync"] }
     async-trait = "0.1"
     blake3 = "1"
     serde_jcs = "0.1"
     ```

3. **Tool trait** `core/runtime/src/tool.rs`：
   ```rust
   use async_trait::async_trait;
   use serde_json::Value as JsonValue;
   use crate::error::ToolError;

   #[async_trait]
   pub trait Tool: Send + Sync {
       fn name(&self) -> &str;
       fn version(&self) -> &str;
       fn input_schema(&self) -> &JsonValue;
       fn output_schema(&self) -> &JsonValue;
       /// pure = 输出仅取决于 input，可被 cache
       fn is_pure(&self) -> bool { true }
       async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError>;
   }
   ```

4. **ToolRegistry**（同文件或新模块）：
   ```rust
   use std::collections::HashMap;
   use std::sync::Arc;

   pub struct ToolRegistry {
       tools: HashMap<String, Arc<dyn Tool>>,
   }

   impl ToolRegistry {
       pub fn new() -> Self { Self { tools: HashMap::new() } }
       pub fn register(&mut self, tool: Arc<dyn Tool>) {
           self.tools.insert(tool.name().to_string(), tool);
       }
       pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
           self.tools.get(name).cloned()
       }
   }
   ```

5. **ToolError** `core/runtime/src/error.rs`：
   ```rust
   use thiserror::Error;

   #[derive(Debug, Error)]
   pub enum ToolError {
       #[error("io error: {0}")]
       Io(#[from] std::io::Error),
       #[error("invalid input: {0}")]
       InvalidInput(String),
       #[error("path not in allowlist: {0}")]
       PathNotAllowed(String),
       #[error("other: {0}")]
       Other(String),
   }
   ```

6. **让 ToolRegistry 实现 plan_compiler::ToolCatalog**（同时给编译期用）：
   ```rust
   impl codey_plan_compiler::ToolCatalog for ToolRegistry {
       fn lookup(&self, tool: &codey_plan_ir::ToolRef) -> Option<codey_plan_compiler::ToolSchema> {
           let t = self.get(tool.as_str())?;
           Some(codey_plan_compiler::ToolSchema {
               input: t.input_schema().clone(),
               output: t.output_schema().clone(),
               pure: t.is_pure(),
               version: t.version().to_string(),
           })
       }
   }
   ```
   注意：如果 `ToolSchema` 字段不公开或 `lookup` 签名不匹配，要改 plan-compiler 暴露所需 API。**决定**：plan-compiler 现有 ToolSchema 字段都是 pub（Plan 1 已确认），直接复用。

7. **lib.rs** 导出：
   ```rust
   pub mod tool;
   pub mod error;
   pub use tool::{Tool, ToolRegistry};
   pub use error::ToolError;
   ```

8. **测试** `core/runtime/tests/tool_registry.rs`：写一个 stub Tool（返回固定 JSON），注册、lookup、调用 `invoke`，断言结果。同时断言 registry 也能当 ToolCatalog 用（构造一个 minimal Plan 通过 compile）。

9. **验证**：`cargo test -p codey-runtime`。

10. **Commit**：
    ```
    feat(runtime): Tool trait + ToolRegistry + ToolError

    New core/runtime crate. ToolRegistry doubles as plan-compiler
    ToolCatalog so the same registration is used at compile and
    run time.

    Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
    ```

---

## Task C — Builtin tools (fs.read / fs.write / text.concat)

**文件**
- 新：`core/runtime/src/builtins/mod.rs`
- 新：`core/runtime/src/builtins/fs_read.rs`
- 新：`core/runtime/src/builtins/fs_write.rs`
- 新：`core/runtime/src/builtins/text_concat.rs`
- 新：`core/runtime/src/path_guard.rs`
- 新：`core/runtime/tests/builtins.rs`

**步骤**

1. **路径白名单 helper** `path_guard.rs`：
   ```rust
   use std::path::{Path, PathBuf};

   pub fn check_allowed(path: &Path, allowed_roots: &[PathBuf]) -> Result<PathBuf, crate::ToolError> {
       // 解析 canonical path，禁止 .. 出逃
       let canon = path.canonicalize().map_err(|e| crate::ToolError::Io(e))?;
       for root in allowed_roots {
           let root_canon = root.canonicalize().map_err(|e| crate::ToolError::Io(e))?;
           if canon.starts_with(&root_canon) { return Ok(canon); }
       }
       Err(crate::ToolError::PathNotAllowed(path.display().to_string()))
   }
   ```
   注意：`canonicalize` 要求路径存在；对 `fs.write` 创建新文件的情况要先 canonicalize parent dir，再拼 file name。fs_write.rs 里走特殊逻辑。

2. **fs.read** `fs_read.rs`：
   - 输入 schema：`{type:object, properties:{path:{type:string}}, required:[path]}`
   - 输出 schema：`{type:object, properties:{content:{type:string}, bytes:{type:number}}, required:[content,bytes]}`
   - `invoke`: 取 inputs["path"] as str → check_allowed → `tokio::fs::read_to_string` → 返回 `{content, bytes}`
   - 持有 `allowed_roots: Arc<Vec<PathBuf>>`，构造时传入。

3. **fs.write** `fs_write.rs`：
   - 输入 schema：`{type:object, properties:{path:string, content:string}, required:[path,content]}`
   - 输出 schema：`{type:object, properties:{bytes:{type:number}}, required:[bytes]}`
   - `is_pure() = false`（写有副作用）
   - `invoke`: 取 path + content → canonicalize parent + 拼 → check_allowed on parent → `tokio::fs::write` → 返回 `{bytes}`

4. **text.concat** `text_concat.rs`：
   - 输入 schema：`{type:object, properties:{first:string, second:string}, required:[first,second]}`
   - 输出 schema：`{type:object, properties:{text:{type:string}}, required:[text]}`
   - 纯函数，`is_pure() = true`
   - `invoke`: 拼接 first + second 返回 `{text: ...}`

5. **builtins/mod.rs** 提供方便 helper：
   ```rust
   pub fn register_builtins(reg: &mut ToolRegistry, allowed_roots: Arc<Vec<PathBuf>>) {
       reg.register(Arc::new(fs_read::FsRead::new(allowed_roots.clone())));
       reg.register(Arc::new(fs_write::FsWrite::new(allowed_roots.clone())));
       reg.register(Arc::new(text_concat::TextConcat));
   }
   ```

6. **lib.rs** 加 `pub mod builtins; pub mod path_guard;`

7. **测试** `tests/builtins.rs`：每个 tool 一个 happy path 测试 + fs.read 一个 path-not-allowed 测试。用 `tempfile` crate 写临时文件。
   - 加 `tempfile = "3"` 到 runtime/Cargo.toml `[dev-dependencies]`。

8. **验证**：`cargo test -p codey-runtime`。

9. **Commit**：
   ```
   feat(runtime): builtin tools (fs.read, fs.write, text.concat)

   fs.read/fs.write enforce path allowlist via canonical-path
   prefix matching. text.concat is pure.

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task D — Binding evaluator + JSON-value path 解析

**文件**
- 新：`core/runtime/src/eval.rs`
- 新：`core/runtime/src/json_path.rs`
- 新：`core/runtime/tests/eval.rs`

**步骤**

1. **JSON value 路径解析** `json_path.rs`：和 plan-compiler 的 schema 路径解析平行，但作用在数据 JsonValue 上。
   ```rust
   pub fn pick(v: &JsonValue, path: &str) -> Option<JsonValue> {
       // $, $.field, $.field.sub, $.arr[*] (返回数组)
       // 支持 $.arr[N]？v1 决定：不支持 numeric index，map.over 应用 [*]
   }
   ```
   Decision: v1 支持 `$`, `$.field`, `$.field.sub`, `$.arr[*]` 四种形态——和 schema 解析对齐。`[*]` 在数据层返回包含所有元素的 array。

2. **EvalScope**：
   ```rust
   pub struct EvalScope<'a> {
       frames: Vec<(&'a str, &'a JsonValue)>,  // name → 当前迭代项
   }
   impl<'a> EvalScope<'a> {
       pub fn new() -> Self;
       pub fn push(&mut self, name: &'a str, v: &'a JsonValue);
       pub fn pop(&mut self);
       pub fn lookup(&self, name: &str) -> Option<&JsonValue>;
   }
   ```

3. **Binding evaluator** `eval.rs`：
   ```rust
   pub fn eval(
       b: &Binding,
       node_outputs: &HashMap<String, JsonValue>,
       scope: &mut EvalScope,
   ) -> Result<JsonValue, EvalError>;
   ```
   - `Lit { lit }`：直接 clone。
   - `Ref { ref }`：node_outputs.get(node) → pick(path) → 找不到返回 `EvalError::NoSuchRef` / `NoSuchPath`
   - `Local { local }`：scope.lookup(name) → pick(path) → 同上
   - `Coalesce { coalesce }`：从左到右 eval；第一个成功（不返回 Err）的返回；全失败 → `EvalError::CoalesceAllFailed`。注意 null 是合法返回，不算失败。
   - `When { when }`：eval cond → 必须 bool 否则 `TypeMismatch`；true 走 then；false 走 else 或 null。
   - `Map { map }`：eval over → 必须 array；对每个元素 push scope (map.as, &elem) → eval do → pop → collect。

4. **EvalError** 加到 `core/runtime/src/error.rs`：`NoSuchRef`, `NoSuchPath`, `CoalesceAllFailed`, `TypeMismatch { expected, found }`, etc.

5. **测试** `tests/eval.rs`：每个 Binding 变体的 happy path + 一两个 error path。重点测 map 嵌套同名 as 内层遮蔽。

6. **lib.rs** export。

7. **验证 + Commit**：
   ```
   feat(runtime): binding evaluator with lexical scope

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task E — Cache trait + InMemoryCache + key 计算

**文件**
- 新：`core/runtime/src/cache.rs`
- 新：`core/runtime/tests/cache.rs`

**步骤**

1. **Cache trait + CacheEntry**：
   ```rust
   #[async_trait]
   pub trait Cache: Send + Sync {
       async fn get(&self, key: &str) -> Option<CacheEntry>;
       async fn put(&self, key: String, entry: CacheEntry);
   }

   #[derive(Clone, Debug)]
   pub struct CacheEntry {
       pub output: JsonValue,
       pub tool_version: String,
       pub exec_ms: u64,
   }
   ```

2. **Key 计算**：
   ```rust
   pub fn cache_key(tool_id: &str, tool_version: &str, inputs: &JsonValue) -> String {
       let canon = serde_jcs::to_string(inputs).expect("JCS");
       let mut h = blake3::Hasher::new();
       h.update(tool_id.as_bytes());
       h.update(b":");
       h.update(tool_version.as_bytes());
       h.update(b":");
       h.update(canon.as_bytes());
       h.finalize().to_hex().to_string()
   }
   ```
   注意：如果 `serde_jcs` 0.1 API 不同，回退到 self-implement (sort keys recursively → serde_json::to_string)。先按 spec 用 serde_jcs，遇到 API 不匹配现场调整。

3. **InMemoryCache**：
   ```rust
   pub struct InMemoryCache {
       inner: tokio::sync::RwLock<HashMap<String, CacheEntry>>,
   }
   impl InMemoryCache { pub fn new() -> Self; }
   #[async_trait] impl Cache for InMemoryCache { ... }
   ```

4. **测试** `tests/cache.rs`：put → get 同 key 拿到；不同 input → 不同 key；JCS 验证 `{"a":1,"b":2}` 和 `{"b":2,"a":1}` 产生同一 key。

5. **Commit**：
   ```
   feat(runtime): Cache trait + InMemoryCache with JCS+blake3 keys

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task F — Executor（async、levels、cache 集成）

**文件**
- 新：`core/runtime/src/executor.rs`
- 新：`core/runtime/src/config.rs`
- 新：`core/runtime/tests/executor_basic.rs`

**步骤**

1. **RuntimeConfig** `config.rs`：
   ```rust
   pub struct RuntimeConfig {
       pub allowed_roots: Arc<Vec<PathBuf>>,
   }
   ```

2. **ExecError** 加到 `error.rs`：覆盖 `ToolFailed { node: String, source: ToolError }`, `EvalFailed { node: String, source: EvalError }`, `OutputSchemaMismatch { node }`, `RetriesExhausted { node, tries }`, etc.

3. **execute() 主入口** `executor.rs`：
   ```rust
   pub async fn execute(
       compiled: &CompiledPlan,
       registry: &ToolRegistry,
       cache: &dyn Cache,
       cfg: &RuntimeConfig,
   ) -> Result<JsonValue, ExecError>;
   ```
   主循环（伪码）：
   ```
   node_outputs: HashMap<String, JsonValue> = {}
   for level in compiled.levels:
       set = JoinSet::new()
       for node_id in level:
           clone refs needed; spawn task computing one node
       while let Some(res) = set.join_next().await:
           res?? → (node_id, output) → node_outputs.insert
   eval(compiled.plan.output, &node_outputs, &mut EvalScope::new()) → return
   ```

4. **每节点的逻辑**（task 内部）：
   - eval inputs（一个 JsonObject，每个字段是 Binding）→ resolved_inputs JsonValue
   - registry.get(tool_id) → Arc<dyn Tool>
   - 若 tool.is_pure()：
     - key = cache_key(tool_id, tool_version, &resolved_inputs)
     - cache.get(key) → 命中直接用 entry.output
   - 未命中或 impure：
     - tool.invoke(&resolved_inputs).await
     - **此处先不做 Retry**（Task G 加）
   - 校验 output 符合 output_schema 的 top-level type（v1 简化：只看 type 字段一致）
   - 若 pure，put cache
   - 返回 (node_id, output)

5. **测试** `tests/executor_basic.rs`：跑一个最小 plan（一个 text.concat 节点，input 是两个 lit），断言返回值。

6. **Commit**：
   ```
   feat(runtime): executor with level-parallel scheduling + cache lookup

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task G — on_error: Fail + Retry

**文件**
- 改：`core/runtime/src/executor.rs`
- 新或追加：`core/runtime/tests/executor_retry.rs`

**步骤**

1. 抽出 "invoke 一次" 逻辑成 helper `invoke_with_policy(tool, inputs, policy) -> Result<JsonValue, ToolError>`：
   - `ErrorPolicy::Fail`：直接 invoke，返回结果或第一个 error
   - `ErrorPolicy::Retry { times }`：循环 1+times 次；最后一次仍失败返回 `ToolError`（executor 上层包成 `ExecError::RetriesExhausted`）
   - `Skip` / `AskModel`：v1 MVE 暂返回 `ExecError::UnsupportedErrorPolicy`（明确告诉调用方未实现）

2. **测试** `tests/executor_retry.rs`：用一个内部 mock tool（在 dev-dependencies 加 std-only 或就在测试模块定义），第 1 次 invoke 返回 Err，第 2 次返回 Ok；plan 节点 on_error = Retry{times:1}；断言整体成功。

3. **测试** retries_exhausted：mock tool 永远失败；on_error = Retry{times:2}；断言 `ExecError::RetriesExhausted { tries: 3 }`。

4. **Commit**：
   ```
   feat(runtime): on_error::Retry implementation

   Skip and AskModel return UnsupportedErrorPolicy in v1 MVE
   (deferred to Plan 4 / agent loop).

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task H — 集成测试：hello world end-to-end

**文件**
- 新：`core/runtime/tests/integration_hello_world.rs`
- 新：`core/runtime/tests/fixtures/`（如需要存 plan JSON）

**步骤**

1. **场景 1 — hello world**：
   - 在 tempdir 放两个文件：`README.md`（"hello"）、`package.json`（'{"name":"x"}'）
   - 构造 plan：两个 fs.read 节点 + 一个 text.concat 节点；output ref 到 concat.text
   - 注册 builtins 到 ToolRegistry；allowed_roots = [tempdir]
   - compile + execute → 断言 output 等于 'hello' + '{"name":"x"}'

2. **场景 2 — cache 命中**：
   - 用 InMemoryCache，跑同 plan 两次
   - 第二次跑前用 wrapper 包 cache 记录 put 次数；断言第二次 put 0 次（全部命中）

3. **场景 3 — 路径白名单 reject**：
   - 设 allowed_roots = [tempdir]
   - plan 里 fs.read 一个 tempdir 外的路径（如 `/etc/hostname`）
   - 期望 `ExecError::ToolFailed` 内含 `ToolError::PathNotAllowed`

4. **场景 4 — on_error retry 端到端**（如不在 Task G 已覆盖，可省）。

5. **Commit**：
   ```
   test(runtime): hello-world + cache hit + path allowlist integration

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task I — 收尾：fmt + clippy + README + tag

**步骤**

1. `cargo fmt --all`
2. `cargo clippy --workspace --all-targets -- -D warnings` → 修
3. 更新 README.md：把 "Plan 1 in progress" 改成 "Plan 2 complete; runtime can execute compiled plans end-to-end"，加一段 quick start（如何注册 builtins 跑 hello world）
4. Commit:
   ```
   chore: rustfmt + clippy clean, README updated for Plan 2

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```
5. Tag:
   ```bash
   git tag -a v0.2.0-plan-2-complete -m "Plan 2 complete: DAG runtime MVE

   - Type system upgraded (binding_type returns full schema subtrees)
   - Closes deferred items: §4.3 #8 local.path strict resolution,
     P1 unknown input fields, P1 when else type unification
   - Tool trait + ToolRegistry; 3 builtin tools (fs.read/write/text.concat)
   - Binding evaluator with lexical scope
   - InMemoryCache with JCS+blake3 keys
   - Async executor with level-parallel scheduling
   - on_error: Fail + Retry (Skip/AskModel deferred to Plan 4)
   - Path allowlist as v1.0 security baseline (OS sandbox deferred to Plan 7)

   Plan 2 complete. Plan 3 (sqlite cache backend) can begin."
   ```

---

## 完工检查清单

- [ ] A.1 path_resolve schema 子树返回
- [ ] A.2 binding_type 返回 JsonValue + local.path 严格化
- [ ] A.3 未知 input 字段拒绝 + when else 严格化
- [ ] B Tool trait + ToolRegistry + ToolError
- [ ] C 3 个 builtin tool + 路径白名单
- [ ] D Binding evaluator + JSON path
- [ ] E Cache trait + InMemoryCache
- [ ] F Executor 主循环
- [ ] G on_error Fail + Retry
- [ ] H 集成测试 hello world / cache / 白名单
- [ ] I fmt + clippy + README + tag

## 已知 v1.0 范围外（明确推后）

- sqlite cache backend → Plan 3
- shell.run tool → Plan 4（必须先有 sandbox 或者用 path allowlist 兜底；本 plan 不做）
- on_error::Skip → Plan 4
- on_error::AskModel → Plan 4（agent loop 接好后）
- Rollout / Resume → Plan 6
- OS-level sandbox（landlock/seatbelt/bwrap）→ Plan 7
- MCP tool bridge → Plan 5
