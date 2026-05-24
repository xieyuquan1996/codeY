# Plan 4 — Agent Loop + Claude API（总览）

**前置 tag**：`v0.3.0-plan-3-complete`。

**目标**：把 L3 接好——Claude 通过 strict tool use 发 Plan，harness 编译 + 执行 + 把结果反馈回 Claude，Claude 决定继续发 plan 还是 end_turn。v1 关键路径的最后一块产品价值。

**附带交付**：`http.get` tool（第一个需要 TTL 的 tool）+ Tool trait 加 `cache_ttl_secs` + executor TTL 判定。

---

## 决策（已锁，沿用之前讨论）
- Anthropic 一方深绑，使用 Claude API（messages endpoint）
- Plan 内不嵌套 LLM 调用，LLM 只在 L3 agent loop 里调
- spec §6.1 单回合协议已定型，本 plan 是实现

## 拟决策（已在 brainstorm 中我倾向，但未拍）
- **Rust SDK 选型**：自己实现（reqwest + serde + ~200 行），不引第三方 Anthropic SDK
  - 理由：API 简单，依赖 SDK 反而锁死版本节奏
- **Streaming**：v1 **不**做，整 response 拿到再处理
- **Prompt caching + extended thinking**：v1 **不**做（先把基础串通），后续 plan polish
- **API key**：从 env `ANTHROPIC_API_KEY` 读，配置文件留 CLI（Plan 8）
- **测试**：单测用 mock HTTP server (`wiremock`)；不在 CI 调真 Claude
- **http.get**：纯 pure + TTL（默认 300s），允许任意 URL（开发工具，不做 SSRF 防护）
- **on_error::AskModel**：executor 抛 `ExecError::AskModel { node, partial_outputs, error }`，agent loop 捕获后构造下一回合 message

---

## 关键 TBD（需要你拍）

**TBD-1：Plan 4 拆 vs 不拆？**

| 选项 | 范围 | 估 task | 风险 |
|---|---|---|---|
| **A**（推荐）**拆 Plan 4a + 4b** | 4a：Tool TTL + http.get + Claude API client + single-turn demo<br>4b：Agent loop multi-turn + AskModel + 集成测试 | 4a≈8 / 4b≈10 | 低，每次 codex round 可控 |
| **B 一锅端** | 全部 | ≈16-18 | 中，codex 一次性写 1500+ 行风险高（Plan 2 经验） |

我倾向 A：Plan 2 的 codex 表现告诉我们任务越大幻觉越多；分两次能在 4a 完工时插入 review。

**TBD-2：v1 conversation 持久化在哪？**

| 选项 | 描述 |
|---|---|
| **A**（推荐） 仅内存 | `Session` struct 拿 `messages: Vec<Message>` 跑；进程结束就丢 |
| **B** sqlite 持久化 | 跨进程恢复对话；和 Plan 6 rollout 拼起来 |

我倾向 A：Plan 6 才是正经的 rollout/resume；Plan 4 只先把"能跑"做好。

**TBD-3：http.get 输出是否含 binary body？**

| 选项 | 描述 |
|---|---|
| **A**（推荐） 仅 utf-8 text | `{status, headers, text}`；非 utf-8 报错 |
| **B** binary 兼容 | base64 编码 body |

我倾向 A：v1 主要用例是 fetch JSON / Markdown / HTML，binary 极少。Plan 6+ 再加。

---

## 总 Task 概览（拆 A+B 模式下）

**Plan 4a（http.get + TTL + Claude API client）**
1. Tool trait 加 `cache_ttl_secs`；executor 加 TTL 判定
2. http.get tool 实现（pure + ttl=300s）
3. http.get 测试（mock server）
4. `claude_api` 模块（messages.create 包装，types + error）
5. claude_api 测试（mock）
6. demo binary 或测试：手动构造 messages → 发请求 → 拿 tool_use → 解出 Plan
7. README + spec §6 注明 v1 范围
8. fmt + clippy + tag `v0.4.0-plan-4a-complete`

**Plan 4b（Agent loop + AskModel + 集成）**
1. `Session` struct + multi-turn conversation manager
2. ExecError::AskModel 变体 + executor 触发逻辑
3. agent loop 主循环（compile-execute-feedback 单回合实现）
4. agent loop multi-turn（Claude end_turn 退出 / 继续发 plan）
5. on_error::AskModel 端到端串通
6. validator error 回灌（plan 编译失败时）
7. ExecError 回灌（部分执行失败时）
8. 集成测试 1：单回合 plan 执行
9. 集成测试 2：多回合 + ask_model
10. fmt + clippy + tag `v0.4.0-plan-4-complete`

---

## 与既有的接口

- 输入：`codey_runtime::execute` + `ToolRegistry`（已有）
- 新增 crate：`core/agent`（依赖 runtime + plan-compiler）
- 暴露：`codey_agent::Session::new(api_key, registry, cache).run(goal: &str) -> Result<JsonValue>`

---

## 不在 Plan 4 范围（推后）

- Streaming → Plan 6
- Prompt caching → Plan 6
- Extended thinking → Plan 6
- CLI 入口 → Plan 8
- MCP tool bridge → Plan 5
- Rollout/Resume → Plan 6
- Sandbox → Plan 7
