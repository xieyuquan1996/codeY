# Plan 2 — DAG Runtime (MVE) 总览

**目标**：把 CompiledPlan 真正异步执行起来，跑通一个 hello-world plan（"读 README + 读 package.json + concat"）。

**范围决策（已锁）**
- MVE：只交付能跑通的最小执行层
- 沙箱：v1.0 走路径白名单兜底，OS-level 沙箱推 v1.1
- sqlite cache、shell.run、rollout/resume、MCP bridge → 拆成 Plan 3+

**架构层级**：本 plan 实现 L1 DAG Runtime + L0 Tool registry 的 builtin 部分。L3 agent loop 和 L4 MCP 不在范围。

---

## 子任务清单（按依赖顺序）

| # | 任务 | 产出 crate / 模块 |
|---|---|---|
| A | **类型系统升级**：`binding_type` 改返回 `JsonSchema subtree`；顺带清 P1（when.else、未知字段）+ §4.3 第 8 条 `local.path` 严格化 | core/plan-compiler |
| B | **Tool trait + ToolError**：`async fn invoke(&self, inputs) -> Result<Output>`，含 `purity`、`name`、`version`、`input_schema`、`output_schema` | 新 crate：core/tools |
| C | **3 个 builtin tool**：`fs.read`、`fs.write`、`text.concat`；fs 两个走路径白名单 | core/tools |
| D | **Binding evaluator**：给定 binding + node output map + local scope，求值出 `JsonValue`。executor 和 plan.output 都用这个 | 新 crate：core/runtime |
| E | **Cache trait + InMemoryCache**：`async fn get/put`，key = `blake3(tool_id || tool_version || canonical_json(inputs))`。JCS 用 `serde_jcs` | core/runtime |
| F | **Executor**：吃 `CompiledPlan` + `ToolRegistry` + `Cache` + `RuntimeConfig{ allowed_roots }`，按 level 跑（每 level 一个 `JoinSet`），完成后 evaluate `plan.output` 返回 | core/runtime |
| G | **错误传播**：节点失败按 `on_error` 处理（MVE 范围 TBD，见下） | core/runtime |
| H | **集成测试**：hello-world plan 端到端走通，含 cache 命中 / 路径白名单 reject / on_error fail 三个场景 | core/runtime/tests |
| I | **fmt + clippy + tag** v0.2.0-plan-2-complete | — |

---

## TBD（需要决策）

**TBD-1：`on_error` MVE 范围**
- 选项 A：MVE 只实现 `Fail`，Retry/Skip/AskModel 推后
- 选项 B：MVE 实现 `Fail + Retry`（Retry 在 executor 包一层循环，成本低）
- 选项 C：全实现（Skip/AskModel 都做）
- 我倾向 B：Retry 成本极低且对真实用例（http.get 等）很常见；AskModel 必须等 agent loop 接好，留 Plan 4

**TBD-2：Plan 2 是否一气呵成还是切成 2-3 个 sub-plan？**
- 选项 A：单一 Plan 2（一个 ~9-task plan 文档），节奏类似 Plan 1.5
- 选项 B：拆成 Plan 2a (类型升级 + tool 框架) + Plan 2b (executor + cache + 集成)
- 我倾向 A：MVE 总量比 Plan 1 小、且子任务高度耦合（executor 不写完没法测 cache 行为）

---

## 与 Plan 1/1.5 的接口

输入：
- `codey_plan_ir::Plan`
- `codey_plan_compiler::compile() -> CompiledPlan`
- `codey_plan_compiler::ToolCatalog`（注意：用于编译期 schema 查询；运行期 ToolRegistry 是另一个东西，但实现上 Plan 2 让 ToolRegistry 同时实现 ToolCatalog trait，一份注册两用）

输出：
- `codey_runtime::execute(compiled, registry, cache, cfg) -> Result<JsonValue, ExecError>`

---

## 工作量预估

类比 Plan 1（21 task / 2142 行 plan / ~1 工作日完成）：Plan 2 MVE 估计 9 task / ~1000 行 plan / 半工作日完成（代码量更少、设计已成形）。

---

## 后续 Plan 预告（仅作 context，不在 Plan 2 范围）

- Plan 3：sqlite cache + JCS 规范化 + cache key 文档化
- Plan 4：Agent loop (L3) + Claude API 集成 + on_error::AskModel
- Plan 5：MCP bridge (L4) + 第三方 tool 接入
- Plan 6：Rollout/resume + 调试 UI（cache 命中可视化）
- Plan 7：Sandbox (v1.1) + Linux 一等支持
- Plan 8：SDK + CLI 包装 (L5)
