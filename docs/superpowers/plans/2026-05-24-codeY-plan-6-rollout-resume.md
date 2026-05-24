# Plan 6 — Rollout / Resume

**前置 tag**：`v0.5.0-plan-5-complete`。
**目标 tag**：`v0.6.0-plan-6-complete`。

**范围**：spec §5.4。每次 plan 执行写一份 `rollout.jsonl`；resume 时读它，跳过已完成（且 cache key 一致的）节点，从断点继续。

不在 Plan 6 范围（推后）：prompt caching / streaming / extended thinking（这三个属于 Claude API 优化，放 Plan 7 之后或 v1 polish）；rollout 跨进程 watch / 远端同步。

---

## 设计要点（先锁）

### 1. RolloutEvent 形态

`.jsonl` 每行一个事件。Event 用 serde tagged enum（`type` 字段）：

```rust
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RolloutEvent {
    PlanStarted {
        plan: Plan,
        started_at_unix_ms: i64,
    },
    NodeStarted {
        node_id: String,
        inputs: JsonValue,
        cache_key: Option<String>,
        started_at_unix_ms: i64,
    },
    NodeCompleted {
        node_id: String,
        output: JsonValue,
        tool_version: String,
        exec_ms: u64,
        cache_hit: bool,
        completed_at_unix_ms: i64,
    },
    NodeFailed {
        node_id: String,
        error: String,         // Display of ExecError
        failed_at_unix_ms: i64,
    },
    PlanCompleted {
        output: JsonValue,
        completed_at_unix_ms: i64,
    },
    PlanFailed {
        error: String,
        failed_at_unix_ms: i64,
    },
}
```

写入顺序保证：PlanStarted 是第一行；之后 NodeStarted 总在 NodeCompleted/NodeFailed 之前；PlanCompleted/PlanFailed 是最后一行。

### 2. RolloutWriter trait + 实现

```rust
#[async_trait]
pub trait RolloutWriter: Send + Sync {
    async fn write(&self, event: RolloutEvent);
}

pub struct FileRolloutWriter {
    inner: Mutex<tokio::fs::File>,
}

impl FileRolloutWriter {
    pub async fn create(path: impl AsRef<Path>) -> std::io::Result<Self>;
}

#[async_trait]
impl RolloutWriter for FileRolloutWriter {
    async fn write(&self, event: RolloutEvent) {
        let line = serde_json::to_string(&event).unwrap() + "\n";
        let mut f = self.inner.lock().await;
        let _ = f.write_all(line.as_bytes()).await;
        let _ = f.flush().await;
    }
}

pub struct NullRolloutWriter; // 默认，无副作用
#[async_trait]
impl RolloutWriter for NullRolloutWriter {
    async fn write(&self, _event: RolloutEvent) {}
}
```

写入永不返回错误（log 失败但不让 plan 因 rollout 写失败而 abort）。

### 3. Executor 集成

新增公开签名（不破坏现有 `execute`）：

```rust
pub async fn execute_with_rollout(
    compiled: &CompiledPlan,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    rollout: Arc<dyn RolloutWriter>,
) -> Result<JsonValue, ExecError>;
```

原 `execute` 改为 `execute_with_rollout(..., Arc::new(NullRolloutWriter))` 的薄壳。

events emit 点：
- 入函数：`PlanStarted { plan: compiled.plan.clone(), started_at_unix_ms: now() }`
- `execute_node` 入：`NodeStarted { node_id, inputs, cache_key, started_at_unix_ms: now() }`
- cache hit 路径：`NodeCompleted { ..., cache_hit: true }`
- 真正 invoke 完成：`NodeCompleted { ..., cache_hit: false }`
- 节点失败（含 AskModel）：`NodeFailed { node_id, error: format!("{:#}", err), ... }`
- 出函数 Ok：`PlanCompleted { output, ... }`
- 出函数 Err：`PlanFailed { error, ... }`

### 4. Resume

新增公开签名：

```rust
pub async fn resume_from_rollout(
    rollout_path: impl AsRef<Path>,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    new_rollout: Arc<dyn RolloutWriter>,
) -> Result<JsonValue, ResumeError>;
```

`ResumeError` 新增 enum：覆盖 io / serde / missing_plan_started / plan_recompile_failed / etc.

**Resume 算法**：

1. 读 rollout 文件，逐行 parse `RolloutEvent`
2. 找 `PlanStarted`，拿 plan；`compile(&plan, &registry)` → 失败 = `ResumeError::Recompile`
3. 收集所有 `NodeCompleted` events → map `node_id → (output, cache_key, tool_version)`
4. 对每个完成节点：
   a. 用当前 registry 重新计算 cache_key（用 `cache::cache_key(tool_id, current_tool_version, inputs_for_node)`）。inputs 用 stored from NodeStarted。
   b. 如果 cache_key 与 rollout 中保存的一致：把 output 注入 `prefilled_outputs: HashMap<String, JsonValue>`
   c. 否则：把这个节点 ID 加入 `stale_set`；该节点的所有下游也算 stale（用 compiled.levels 的拓扑算）
5. 从 prefilled_outputs 开始执行剩余节点（stale + 未完成）。修改 `execute_with_rollout` 接收一个 optional `prefilled: HashMap<String, JsonValue>` 参数（内部用），跳过这些 ID 直接注入 outputs。
6. 写 new_rollout（resume 视作一次新的执行）

简化：v1 的 Resume 不处理 PlanFailed（直接报 ResumeError），不处理跨执行 sqlite cache 替换（输入是 rollout，不是另一个 sqlite）。

### 5. Session 集成（可选；本 plan 不做）

Session 不直接耦合 rollout。codeY-agent 后续 plan 再决定（Plan 8 的 CLI 会用 rollout 给 resume subcommand）。

---

## Task 拆分（6 个）

### Task A — RolloutEvent + RolloutWriter trait + FileRolloutWriter + NullRolloutWriter

**Files**：
- `core/runtime/src/rollout.rs` (new)
- `core/runtime/src/lib.rs`：`pub mod rollout;` + re-export `RolloutEvent, RolloutWriter, FileRolloutWriter, NullRolloutWriter`
- `core/runtime/Cargo.toml`：无新增 dep（tokio 已有 fs + io-util）

**单元测试**（同文件或 `core/runtime/tests/rollout_writer.rs`）：
- 写 3 个 event 到 tempfile，读回反序列化，断言完全一致

**验收**：build 通过 + 至少 1 个 unit/integration test。

**Commit msg**：`feat(runtime): RolloutEvent + RolloutWriter trait + FileRolloutWriter`

### Task B — execute_with_rollout 集成

**Files**：
- `core/runtime/src/executor.rs`：抽出 `execute_with_rollout` 函数；原 `execute` 改为薄壳调用之。`execute_node` 也加 `Arc<dyn RolloutWriter>` 参数；按上述设计 emit events。
- `core/runtime/src/lib.rs`：re-export `execute_with_rollout`

**关键细节**：
- AskModel 时 emit `NodeFailed` for the failing node；partial outputs 通过 prior `NodeCompleted` events 已经记录，不重复
- cache hit 也算"完成"，要 emit NodeCompleted（cache_hit=true）
- 时间戳：复用现有 `now_unix_ms()` helper

**单元/集成测试**：
- `core/runtime/tests/rollout_executor.rs`：跑一个 2-node plan（text.concat + text.concat），收集到 in-memory writer，断言 events 顺序：PlanStarted, NodeStarted, NodeStarted, NodeCompleted, NodeCompleted, PlanCompleted（节点顺序看 level）

**Commit msg**：`feat(runtime): execute_with_rollout — wire RolloutWriter into the executor`

### Task C — Resume reader + replay 逻辑

**Files**：
- `core/runtime/src/resume.rs` (new)：`resume_from_rollout` + `ResumeError`
- `core/runtime/src/lib.rs` re-export
- `core/runtime/src/executor.rs`：加私有 `execute_internal(compiled, registry, cache, rollout, prefilled: HashMap<String, JsonValue>)`，把 prefilled 注入初始 node_outputs；prefilled 中的节点不 spawn。
  - level 调度需要 skip prefilled 节点（在 spawn 之前 filter）

**关键细节**：
- recompute cache key：需要重算节点的 inputs。从 rollout 拿到 NodeStarted 的 inputs 即可；但 inputs 包含的 ref/local 已被 eval 过，所以可以直接用。
- stale 传播：节点 X stale → 所有 X 的下游（用 compiled.levels 找拓扑后继）也 stale
- 简化：第一版的 stale 传播实现成"任何 stale 节点存在 → 整个 plan 全跑"。然后下一个 commit 优化成精确下游传播。本 plan **不做精确传播**，写"完整重跑 if any stale"作为 v1（这是合法的回退；test 也容易写）。

**Commit msg**：`feat(runtime): resume_from_rollout — replay completed nodes when cache keys match`

### Task D — Resume integration test

**Files**：
- `core/runtime/tests/resume_from_rollout.rs`：
  1. 跑 plan A（2 nodes，FileRolloutWriter 写 `/tmp/<uuid>.jsonl`）→ 完成
  2. `resume_from_rollout(同 path, registry, cache, new_writer)` → 期望瞬间完成（所有节点都 prefilled），output 与第一次一致
  3. 第二个测试：跑一个 always-fail plan（注册一个 fail 工具）→ 期望 PlanFailed 记录在 rollout
  4. 第三个测试（stale）：跑 plan A 后修改某个 tool 的 version；resume → 期望全跑（cache key mismatch）

**Commit msg**：`test(runtime): resume_from_rollout — happy path + recompute on tool version bump`

### Task E — Session 把 RolloutWriter 选项透传

**Files**：
- `core/agent/src/session.rs`：`Session::with_rollout(mut self, w: Arc<dyn RolloutWriter>) -> Self`；run 用 `execute_with_rollout` 而非 `execute`
- 默认仍是 NullRolloutWriter
- 无新集成测试（行为不变；rollout 是旁路）

**Commit msg**：`feat(agent): Session::with_rollout — opt-in rollout sink for plan executions`

### Task F — README + spec + tag

**Files**：
- README：加 Rollout / Resume 段，给 `FileRolloutWriter::create` 用法 + `resume_from_rollout` 用法
- spec §5.4：标 "已落地 Plan 6"，注明 v1 简化（stale 触发整体重跑而非精确下游传播）
- fmt + clippy + tag `v0.6.0-plan-6-complete`

**Commit msg**：`docs: Plan 6 cleanup — README + spec — rollout/resume v1 landed`

---

## 验收清单

- [ ] `cargo test --workspace` 全绿（98 + ~5 = 约 103）
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` 干净
- [ ] `cargo fmt --all -- --check` 干净
- [ ] resume 测试：写 + 读 + 重跑一致；version bump 后整体重跑
- [ ] tag `v0.6.0-plan-6-complete` 存在

---

## 已知简化

- stale 传播粗粒度：任一 stale → 整 plan 重跑（精确传播留 v2）
- rollout 不做并发安全（一个 plan 执行用一个 writer，文件不被并发写）
- rollout 不做 size cap / rotation
- 不支持从 rollout 中途的 PlanFailed 之后续跑
- Session 不持久化对话；resume 仅针对单次 plan 执行
- 不写 metrics / event hooks（rollout 本身就是事件流，外面可消费）
