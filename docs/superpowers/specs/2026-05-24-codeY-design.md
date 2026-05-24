# codeY — 设计说明书

- 状态：draft v0.1（待用户审阅）
- 日期：2026-05-24
- 作者：协同设计于 brainstorming 会话
- 工作目录：`/home/exieyuq/my-project/cybernetics/workspace/codeY/`

---

## 0. TL;DR

codeY 是一个**以 SDK 为核心**的 AI agent harness，跟 Claude Code / Codex / Gemini CLI 同生态位，但用一个**独立的「Plan-Graph IR」中间层**把依赖链思维做进 harness。模型不直接发 tool call，而是发**带类型的有向无环依赖图**，由 harness 编译、调度、并行执行、内容寻址缓存、可恢复。

核心断言：现有三家 harness CLI 的 agent loop 都没有独立的依赖图 IR，依赖关系完全隐式在对话里；codeY 把这一层显式化，就拿到了「可审计、可重放、可并行、可跨会话缓存」的全部红利。

---

## 1. 已锁定的设计前提（来自 brainstorming 决策）

| 维度 | 决策 | 含义 |
|---|---|---|
| 主形态 | SDK 是核心，CLI 是 SDK 的薄壳 | 所有外壳（CLI / IDE 插件 / MCP server）共用同一个内核 |
| 依赖表达 | 反向数据流 / 声明式 | 模型发 plan，harness 算依赖；不是模型自己 await 串联 |
| 首要场景 | 代码 / 工程自动化（类 Claude Code） | v1 tool 集中在 fs / shell / git / mcp |
| 模型后端 | 深绑 Anthropic Claude | 利用 strict tool use / prompt cache / extended thinking / MCP 原生 |
| 接入姿势 | v1 不固定，由 SDK + CLI 满足 | SDK 暴露给二次集成方；其他接入形式（MCP server / LSP）为 v2+ |
| 表达层方案 | A+C 融合：v1 = Plan-Graph（A），v2 = 自动 promote 成 Skill-Recipe（C） | v1 模型现场画图；v2 harness 把高频图固化成命名 recipe |

---

## 2. 竞品对位

| 维度 | Claude Code | Codex CLI | Gemini CLI | **codeY** |
|---|---|---|---|---|
| 主语言 | TypeScript | Rust | TypeScript | **Rust** |
| Agent 模型 | message loop + coordinator/worker | message loop + code-mode（JS-as-plan） | message loop + a2a-agents | **Plan-Graph + DAG runtime** |
| 依赖表达 | 隐式（对话里） | 命令式（JS await） | 隐式 | **声明式 IR + 静态分析** |
| 复用粒度 | 单会话 | 单会话（store/load API） | 单会话 | **跨会话内容寻址缓存 → 可 promote 成 recipe** |
| 沙箱 | 浅 | landlock / bwrap / seatbelt（完善） | 浅 | **v1 复用 codex sandbox crate；v2 原生** |
| Skill | Markdown 提示词 | Markdown 提示词 | 类似 | **v1 同；v2 升级为可执行 Skill-Recipe IR** |
| MCP 支持 | 客户端 | 客户端 | 客户端 | **客户端 + v2 自身可作 server** |
| 独有壁垒 | Anthropic 一方 | OpenAI 一方 + code-mode | Google 一方 + a2a 协议 | **声明式 IR + 内容寻址执行** |

---

## 3. 分层架构

```
┌────────────────────────────────────────────────────────────────┐
│ L5  Adapter Shells  ─ CLI / MCP server / LSP / VS Code / CI    │
├────────────────────────────────────────────────────────────────┤
│ L4  Public SDK      ─ Rust crate / Python (PyO3) / TS (napi)   │
│                       start_session, run_goal, stream_events   │
├────────────────────────────────────────────────────────────────┤
│ L3  Agent Loop      ─ Claude-bound conversation manager        │
│                       strict tool use, prompt cache, thinking  │
├────────────────────────────────────────────────────────────────┤
│ L2  Plan-Graph IR   ─ AST + Compiler + Validator + Serializer  │
│                       ★ 这是「依赖链思维」的承载层 ★         │
├────────────────────────────────────────────────────────────────┤
│ L1  DAG Runtime     ─ Scheduler / Executor / Cache / Sandbox   │
│                       parallel, retries, content-hash memo     │
├────────────────────────────────────────────────────────────────┤
│ L0  Tool Substrate  ─ Typed tool registry + MCP bridge         │
│                       fs / shell / git / lsp / mcp:* / recipe:* │
└────────────────────────────────────────────────────────────────┘
                                  ▲
                          side-car services
                          ────────────────
                          - Skill Library (recipes, v2)
                          - Event Bus (hooks / observability)
                          - Identity & Permission Policy
                          - Rollout Store (resume / replay)
```

分层契约（自顶向下）：
- 上层只能依赖下层；同层不交叉
- L0/L2/L4 是稳定 API 边界（语义化版本）
- L1/L3 是实现细节，允许小步迭代
- side-car 通过 trait + event bus 与主链解耦

---

## 4. Plan-Graph IR 规范（L2 的核心，最关键）

### 4.1 顶层结构

```rust
// 用 Rust 类型表达；JSON 形态见 4.4
struct Plan {
    version: SemVer,         // "1.0"
    nodes: Vec<Node>,
    output: Binding,         // 整个 plan 的最终对外输出
    meta: PlanMeta,          // 标签 / 来源 / 注释（不参与缓存哈希）
}

struct Node {
    id: NodeId,                                  // 在 plan 内唯一
    tool: ToolRef,                               // "fs.read" | "recipe:commit" | ...
    inputs: BTreeMap<String, Binding>,           // 按字段名喂参数
    cache: CachePolicy,                          // memo | session | none
    on_error: ErrorPolicy,                       // JSON 形态：{"kind": "fail"} | {"kind": "retry", "times": 3} | {"kind": "skip"} | {"kind": "ask_model"}
    timeout_ms: Option<u32>,
    label: Option<String>,                       // 调试 UI 用
}
```

### 4.2 Binding 六原语（唯一允许的依赖表达）

| 原语 | 形态 | 语义 |
|---|---|---|
| `lit` | `{lit: <json>}` | 字面量 |
| `ref` | `{ref: {node, path}}` | 引用某节点输出的 JSONPath 子树（**唯一建立 DAG 依赖边的方式**） |
| `local` | `{local: {name, path}}` | 引用由 `map.as`（未来 `let`/`reduce`）引入的作用域局部变量；**不建立 DAG 边** |
| `coalesce` | `{coalesce: [B1, B2, ...]}` | 从左到右取第一个成功（fallback 链） |
| `when` | `{when: {cond, then, else?}}` | 条件分支（条件 must 是 boolean Binding） |
| `map` | `{map: {over, as, do}}` | 对 collection 做 fan-out 并行；`as` 在 `do` 子树内引入 `local` |

**故意不要的**：
- 循环 / 递归（用 re-plan 替代）
- 可变状态 / 副作用变量
- 用户定义函数

这三件事一旦引入，缓存不可判定、并行度不可静态分析、IR 退化成另一门图灵完备小语言。Lock-in 越多越得不偿失。

### 4.3 静态保证（Plan Compiler 强制）

编译期拒绝任何不满足下列条件的 plan：
1. 节点 ID 唯一
2. 所有 `ref.node` 存在且不形成环（拓扑排序成功）
3. 所有 `ref.path` 在目标 tool 的 `output_schema` 上可解析
4. 所有 `inputs` 字段类型匹配目标 tool 的 `input_schema`
5. `when.cond` 的类型必须是 boolean
6. `map.over` 必须是 array 类型
7. `local.name` 必须在词法作用域中可见（由外层 `map.as` 引入；嵌套同名 `as` 内层遮蔽外层）
8. `local.path` 在 `map.over` 的元素类型上可解析

任一失败 → 不执行，把错误回灌给 Claude 让它重发 plan。

**作用域规则**：`map.as` 只在 `map.do` 子树内有效，不在 `map.over` 中可见（`over` 的求值发生在迭代之前）。`plan.output` 处于全局作用域，因此其内部不能出现 `local`。

### 4.4 JSON 序列化示例（真实任务）

任务："并行读 README 和 package.json，再把两者拼接成一个上下文 blob 留给后续节点用"：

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

`readme` 和 `pkg` 静态可证无依赖 → DAG Runtime 并行执行；`blob` 拓扑等待两者。

**map + local 示例**（对一组路径并行读文件，再把每份内容包成 `{path, content}`）：

```json
{
  "version": "1.0",
  "nodes": [
    { "id": "list", "tool": "fs.glob",
      "inputs": { "pattern": { "lit": "src/**/*.rs" } } },
    { "id": "wrap", "tool": "json.object",
      "inputs": {
        "items": { "map": {
          "over": { "ref": { "node": "list", "path": "$.paths" } },
          "as": "p",
          "do": { "lit": {
            "path":    { "local": { "name": "p", "path": "$" } },
            "content": { "local": { "name": "p", "path": "$" } }
          } }
        } }
      } }
  ],
  "output": { "ref": { "node": "wrap", "path": "$.items" } }
}
```

`local.name = "p"` 指向当前迭代项；`local` 不产生新的 DAG 边——map 整体只依赖 `list`，runtime 在迭代时把 `p` 压入帧栈即可。

注：此例中所有节点都是 v1 builtin tool（fs / text），不涉及"LLM 作为 tool 被调用"——v1 内**只在 L3 的 agent loop 里**调用 Claude，Plan 内部不会再嵌套 LLM 调用。这是有意的简化（避免无界 LLM 调用嵌套和成本失控）；如果某个节点需要 LLM 处理，模型应该在下一回合发 plan 而不是把 LLM 调用放进当前 plan。

### 4.5 Schema 演化策略

- IR 的 `version` 字段：major bump 破坏兼容；harness 同时支持 N 和 N-1
- Tool schema：遵守 MCP 演化规则（加非必填字段允许；删字段或改类型必须 bump tool version）
- Recipe（v2）：用 BLAKE3 内容哈希做版本，跟代码无关

---

## 5. DAG Runtime 规范（L1）

> **v1.0 MVE 范围**（Plan 3）：§5.1 调度模型 + §5.2 Cache（in-memory + sqlite 后端）+ 路径白名单兜底（替代 §5.3 沙箱）。`on_error` 实现 `Fail + Retry`。
> **v1.0 推后**（Plan 4+）：shell.run、§5.3 沙箱 (→ v1.1)、§5.4 Rollout/Resume、`on_error::Skip / AskModel`。

### 5.1 调度模型

- 拓扑排序后按 level 推进；同 level 节点并发（Tokio `JoinSet`）
- 每节点执行前查 cache（按 `tool_id + normalized_inputs` 的 BLAKE3 哈希）
- 节点输出固化前先经 schema 验证；不通过算 failed
- 失败按 `on_error` 处理；不可恢复失败 → 整图暂停 + 写 rollout
- 全部节点完成后，evaluate `plan.output`（也是 Binding）拿到最终结果返回

**v1.0 已知简化**（end-of-Plan-2 review 后明确）：
- 节点 output schema 校验仅比较 top-level `"type"` 字段；嵌套 properties/items 不校验。Plan 3+ 升级为递归 schema 校验。
- `map` 内部 fan-out 在 evaluator 中串行展开；不在同 map 内并行。Plan 3+ 可视吞吐需要升级。
- 路径白名单作为唯一沙箱手段；`fs.write` 在写入前用 `symlink_metadata` 拒绝 leaf symlink，但仍存在 TOCTOU 窗口。`O_NOFOLLOW`-based 原子修复在 v1.1 沙箱 plan 中处理。

### 5.2 Cache 设计

- 后端：**sqlite**（v1 决策）。理由：sled 速度更快但调试/检视工具链贫瘠；cache 命中可视化对早期 debug 极重要，sqlite 用任何 SQL 客户端就能看
  - v1.0 已落地 `InMemoryCache` 与 `SqliteCache` 两个后端；sqlite 使用 `cache_v1` 表持久化，可跨进程重启命中
- Key：`blake3(tool_id || ":" || tool_version || ":" || canonical_json(inputs))`
  - `tool_id`：tool 注册名，如 `"fs.read"`
  - `tool_version`：tool 实现的语义版本字符串；tool 自身升级即 cache 自动失效
  - `canonical_json`：JCS（RFC 8785）规范化序列化，避免同义 JSON 不同 hash
- Value：`{output: JsonValue, exec_ms, tool_version, created_at}`
- TTL：Plan 4a 已落地；默认无限，tool 可用 `cache_ttl_secs` 声明过期时间（e.g. `http.get` 默认 300s）。Runtime 在命中 cache 后检查 `created_at + ttl`，过期则视为 miss 并重新执行。
- 不缓存的 tool 由**工具自身声明** `purity = impure`（在 Tool trait 上）；runtime 强制不查 cache、不写 cache。`shell.run` / `fs.write` / `git.commit` 全部声明为 impure

### 5.3 沙箱

- v1：已落地 userspace `SandboxPolicy`：`shell.run` 只能直接执行绝对路径白名单中的程序，`cwd` 必须命中 allowlist，子进程有墙钟 timeout，stdout/stderr 各自有输出上限，环境变量先 `env_clear()` 再按 `env_allowlist` 注入
- v1 不解析 `$PATH`、不走 `sh -c`、不支持模型指定 env override / timeout；调用方负责传 canonical 绝对路径并配置 policy
- v2：强化为 kernel-level sandbox，集成 landlock / seccomp / bwrap，并加 Windows / macOS 一等支持
- 模型不能绕过沙箱：所有 `shell.run` 都通过 runtime builtin，runtime 强制套 `SandboxPolicy`

### 5.4 Rollout / Resume

> Plan 6 已落地：runtime 提供 `RolloutEvent`、`RolloutWriter`、`FileRolloutWriter`、`execute_with_rollout`、`resume_from_rollout`，Session 可用 `with_rollout` 透传 rollout sink。

- 参考 Codex `rollout.rs`：每个 plan 执行写一份 `rollout.jsonl`
- 包含：plan 原文 + 每节点 input/output + 时间戳 + 缓存命中标记 + 工具版本
- Resume 协议：
  1. 加载 rollout 文件，反序列化 plan
  2. 重新编译 plan（用当前 tool registry）；如果 schema 不兼容，标记为 "stale" 并询问用户
  3. 对每个已完成节点：用 5.2 的 cache key 重新计算 → 与 rollout 中的 hash 比对；一致则视为 cache 命中，跳过；不一致则视为 stale
  4. 从断点（第一个未完成节点）继续执行

Plan 6 v1 简化：任一已完成节点 stale 时，整体 plan 重跑；精确下游传播留到后续版本。

---

## 6. Agent Loop 规范（L3）

### 6.1 单回合协议

> Plan 4b 已落地：Session + system prompt + submit_plan tool decl + 单回合 dispatch + 多回合 loop + 三路 reflux (validator/exec/ask_model)。Streaming / prompt caching / extended thinking 仍推后到 Plan 6。

```
1. system_prompt = base_prompt
                 + plan_grammar (IR docs + few-shot)
                 + tool_catalog (input/output schema)
                 + project_context (CLAUDE.md / AGENTS.md)
2. send Claude {messages, tools=[PlanTool], strict=true}
3. receive Plan JSON (strict tool use 保证 schema)
4. Plan Compiler 校验
   - 失败 → 把 validator error 拼回 messages，回到第 2 步
   - 成功 → 进入 DAG Runtime
5. DAG Runtime 执行
   - 成功 → output 返回给 Claude
   - 部分失败 → partial state + error 返回给 Claude，回到第 2 步
6. Claude 决定继续（发新 plan）或 stop_reason=end_turn
```

### 6.2 Claude 能力利用

| 能力 | 用法 |
|---|---|
| `strict tool use` | 强制 Plan schema 严格匹配，杜绝非法 IR |
| Prompt caching | tool catalog + plan_grammar 作为长 cache prefix；每会话只付费一次 |
| Extended thinking | 给 Claude 在 emit plan 之前做 reasoning 的空间 |
| Fine-grained tool streaming | Plan 流式 parse，前几个节点可以提前下推到 Runtime |
| MCP connector | L0 的 mcp-bridge 直接对接 |
| Skills（Anthropic 概念） | v2 与 Skill-Recipe 对齐 |

### 6.3 不做的事

- 不抽象 Provider trait（深绑 Claude 是显式决策）
- 不内建多模型 fallback
- 不做 server-side state（Anthropic API 是 stateless，自己管 messages）

---

## 7. 组件清单 / Repo 结构

```
codeY/
├── Cargo.toml             workspace
├── core/                  L1 + L2
│   ├── plan-ir/           AST + serde + JSON schema 生成
│   ├── plan-compiler/     校验 / 拓扑 / 静态分析 / dead-code elim
│   ├── dag-runtime/       Tokio scheduler + 并行 + retry + cancel
│   ├── cache/             content-addressed (BLAKE3) + sled
│   └── sandbox/           re-export of codex-sandboxing
├── agent/                 L3
│   ├── claude-client/     Anthropic API + prompt cache + streaming
│   ├── runner/            对话循环 + plan 提交 + 错误回灌（不用 `loop` 避开 Rust 关键字）
│   └── prompts/           plan-emission system prompt + few-shot
├── tools/                 L0
│   ├── tool-trait/        统一 Tool trait + 注册表（含 purity / cache_ttl 元数据）
│   ├── builtin/           v1: fs / shell / git / text；v2: + http / lsp
│   ├── mcp-bridge/        MCP client → 自动转换为 plan tool
│   └── recipe/            Skill-Recipe 解析 + 注册（v2）
├── sdk/                   L4
│   ├── rust/              原生 crate（cargo add codey）
│   ├── python/            PyO3 binding
│   └── typescript/        napi-rs binding
├── shells/                L5
│   ├── cli/               主 CLI（默认壳，v1）
│   └── ...                v2: mcp-server / lsp / vscode-ide-companion
├── side-car/
│   ├── event-bus/         hook 触发 + 调试 UI 数据源（v1）
│   ├── policy/            权限策略评估（v1）
│   ├── rollout-store/     rollout.jsonl 写入与重放（v1）
│   └── ...                v2: skill-library / plan-inspector-ui
└── docs/
    └── superpowers/specs/ 本文件所在
```

约束：
- mcp-bridge 已落地 v1 stdio transport（Plan 5）；HTTP/SSE 和 resource/prompt 在 v2。
- L0/L1/L2 是 `no_std`-friendly Rust（除 dag-runtime 用 Tokio）
- Adapter 都是薄壳：CLI 总代码 < 5% 主仓
- 所有 crate 严格 deny `unsafe`（除 sandbox crate 在已审计模块）

---

## 8. 错误处理矩阵

| 错误类型 | 处理 | 谁能见 |
|---|---|---|
| Plan schema 不合法 | 拒收，把 validator error 回灌 Claude，让重发 | Claude |
| 节点静态校验失败（ref 指向不存在的 node / path） | 同上 | Claude |
| Tool 抛 user-facing error（权限被拒、文件不存在） | 节点 failed，按 `on_error` 走 | event bus + Claude |
| Tool panic / harness bug | 整 plan 中止；rollout 标记 crashed；通知用户 | 用户 |
| 部分节点失败 | 已完成结果保留；未完成的节点取消；partial state 整体回灌给 Claude | Claude |
| 超时 | 节点取消，按 `on_error` 走 | 同上 |
| Claude API 5xx / 限流 | 指数退避重试；超阈值 → 暂停 + rollout | 用户 |
| 缓存命中但 schema 不匹配（tool version 升级） | 视为 miss，重新执行 | 透明 |
| 安全策略拒绝（sandbox / policy） | 节点立刻 failed，原因明示给 Claude | Claude + 用户 |

---

## 9. 测试策略

| 层 | 测试形态 |
|---|---|
| Plan-IR | JSON schema 兼容性测试 + property-based test（quickcheck 生成 plan） |
| Plan-Compiler | 黄金测试：一组 plan → 期望 compile 结果（成功/具体错误） |
| DAG-Runtime | 黄金测试：一组 plan → 期望执行轨迹；loom / turmoil 跑并发竞态 |
| Cache | property-based：随机 plan → 第二次执行必命中且结果一致 |
| Claude Client | 录制真实 Claude 响应做回放（VCR 风格）；少量 e2e |
| Agent Loop | 注入 fake claude-client，验证 re-plan 行为 |
| Tools | 每个 builtin tool 独立单元测试；mcp-bridge 走 mock MCP server |
| End-to-end | 一组真实任务（"读项目并总结"、"在 demo repo 上做 commit"） |

CI 必跑：单测 + 黄金测试 + clippy + rustfmt。可选：e2e（需 ANTHROPIC_API_KEY）。

---

## 10. v1 / v2 切片

### v1 范围（目标：3-4 个月单人 / 6-8 周三人）

**包含**：
- L0：fs / text / http / mcp-bridge 已落地；`shell.run` 已通过 `SandboxPolicy` 落地；git / lsp 推后
- L1：单机 DAG runtime + sqlite cache + userspace sandbox v1（argv/cwd/env allowlist + timeout + output cap）；kernel-level sandbox 推到 v2
- L2：**完整** Plan-Graph IR + compiler（核心，不可砍）
- L3：Claude 4.x agent loop + plan re-emit on error + prompt cache
- L4：Rust crate + TypeScript 绑定（napi-rs）；Python 推后到 v2
- L5：CLI 一种壳
- Rollout / Resume：**包含**（约 1-2 周投入，长任务必备）

TypeScript 优先于 Python 的理由：v1 主接入面是 IDE 插件 / CI 脚本 / Web 工具链，这些都在 Node 生态；Python 绑定可作为 v2 第一个补充。

**显式不做**：
- Skill-Recipe（Library / promotion / 自定义 DSL）
- 把自己暴露为 MCP server
- LSP / IDE 插件 / 远程 agent
- 多模型 / Provider 抽象
- Web UI / 团队协作
- 原生跨平台 sandbox（Windows / macOS 原生）

### v2 范围

- Skill-Recipe Library：plan promotion 算法 + recipe DSL + 跨用户共享
- MCP server adapter（让自己被别人调）
- 多语言 SDK 补齐（Python + TS 双绑定）
- 原生 sandbox 集成（Windows / macOS）
- 调试 UI（基于 event bus 的 web dashboard）

---

## 11. 已拍板的次级决策

下表是 brainstorming 末尾用户隐式批准的默认值；未来若反悔可改：

| # | 项 | 决策 | 理由 |
|---|---|---|---|
| 1 | 产品名 | `codeY` 暂用至 v1 ship 前 | pre-release 改名零成本，不阻塞设计 |
| 2 | CLI 默认出参 | 人类可读 + `--json` flag | 跟 Codex/Claude Code/Gemini 三家一致；脚本场景显式加 flag 更安全 |
| 3 | License | Apache 2.0 | 跟 Codex 一致；专利许可条款对企业接入友好 |
| 4 | Anthropic API key 管理 | 复用 codex `keyring-store` crate + env var fallback | 不重造轮子；OAuth 留 v2 |
| 5 | v1 plan inspector UI | 不做 | 2-3 周投入对 v1 边际收益低；event bus 留好 hook 供 v1.x 加；CLI 文本树打印 plan 已够调试 |

## 11.5 实现委派约定（来自用户）

写实际产品代码（`.rs` / `.ts` 实现逻辑）走 **codex skill**；设计/spec/plan/文档由主 agent 自己写。详见 memory `feedback_codex_for_coding.md`。

---

## 12. 风险

| 风险 | 影响 | 缓解 |
|---|---|---|
| Claude 在 strict tool use 模式下不能稳定 emit Plan IR | 全盘破产 | v1 早期做 prompt eval 验证；备选用 JSON mode + 自定义校验 |
| Plan-Graph 表达力不够，需要循环 / 递归 | 用户体验下降 | 用 re-plan 模式弥补；保留 v2 引入 `fold` 原语的设计空间 |
| 内容寻址缓存的 normalize 漏洞（同义 JSON 不同 hash） | 缓存命中率低 | 用 canonical JSON 序列化 + tool 自定义 normalize hook |
| Codex sandbox crate API 不稳定 | v1 沙箱被拖累 | fork / vendoring + 跟上游 sync |
| 单一 provider 锁定让企业客户犹豫 | 商业化受限 | v1 不解决；v2 可考虑 OpenAI provider |

---

## 附录 A：与官方文档的对照

- Claude tool use API 文档（`docs.claude.com/en/docs/build-with-claude/tool-use/overview`）：codeY 把 `tool_use` block 收窄成单一 `PlanTool`，所有具体工具藏在 Plan 内部；这样既走 Claude 原生 tool use loop，又避开了对话级别的依赖混乱。
- Claude `strict: true`：codeY 的 Plan schema 必须开 strict，否则非法 IR 会污染 cache。
- Claude prompt caching：tool catalog + plan grammar 必须作为可缓存的 prefix。默认 5 分钟 TTL 已足够覆盖一个对话回合；若用户希望整会话复用 cache（跨多回合），可走 Anthropic 的 extended cache（1 小时 TTL，付费）——cache 命中由 Anthropic 用量响应字段返回，runtime 据此显式上报。
- OpenAI Responses API（2026 加入 shell tool / agent loop / container workspace / context compaction / reusable agent skills）：codeY 的 L2 + L1 + Skill-Recipe 概念跟 OpenAI 的方向同向，但 codeY 把"agent loop"和"skill"做成独立 IR 而不是一团黑盒。OpenAI 的方向某种程度上**反过来证明**了 codeY 的赌注是对的。

## 附录 B：与 Claude Code / Codex / Gemini CLI 的具体取代点

- 取代 Claude Code 的 `coordinatorMode` + worker 派发：在 codeY 里这两者都是 Plan 的 fan-out 节点，不需要单独的 coordinator/worker prompt
- 取代 Codex `code-mode` 的 V8 isolate 执行：codeY 用静态 IR + 原生 Rust runtime，跑得更快、更可调试
- 取代 Gemini CLI 的 a2a-agents：在 codeY 里多 agent 协作就是另一 plan + recipe 组合
- 复用：codex 的 sandboxing / execpolicy / rollout 思路；Claude Code 的 hooks 概念；Gemini CLI 的 a2a 协议（仅作为 v2 远程 agent 备选）
