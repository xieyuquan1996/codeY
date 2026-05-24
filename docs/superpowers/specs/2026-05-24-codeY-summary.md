# codeY 设计 — 一页摘要

完整 spec 见同目录 `2026-05-24-codeY-design.md`。本文件 60 秒读完。

## 一句话定位
**一个 SDK-first 的 AI agent harness，靠"声明式 Plan-Graph IR"在 harness 层把依赖链显式化——Claude Code / Codex / Gemini CLI 都没有这一层。**

## 已锁定的 6 个决策
| | 决策 |
|---|---|
| 主形态 | SDK 是核心，CLI 是壳 |
| 依赖表达 | 声明式 Plan-Graph（反向数据流）|
| 首要场景 | 代码 / 工程自动化（类 Claude Code）|
| 模型后端 | 深绑 Anthropic Claude |
| 表达层路线 | v1 = Plan-Graph；v2 = 自动 promote 成 Skill-Recipe |
| 实现语言 | Rust 单体仓 |

## 核心技术赌注
模型每回合不发零散 `tool_use`，而发**带类型的 DAG**：
```
nodes: [...], edges via $ref bindings, output: <binding>
```
harness 校验 → 拓扑排序 → 并行执行 → 内容寻址缓存（BLAKE3 + sqlite）→ 失败回灌 partial state → Claude 重 plan。
五个原语足够：`lit / ref / coalesce / when / map`。**没有循环、没有递归、没有可变状态**——换 acyclic + 可判定缓存 + 可静态并行。

## 6 层架构
```
L5 Adapters    CLI / (v2: MCP server / LSP / IDE)
L4 SDK         Rust + TypeScript (napi-rs); Python v2
L3 Agent Loop  Claude-bound + strict tool use + prompt cache
L2 Plan-IR     ★ 独有壁垒 ★
L1 DAG Runtime Tokio + sqlite cache + 复用 codex sandbox
L0 Tools       fs / shell / git / text / mcp-bridge
```

## v1 切片（3-4 月 / 单人 · 6-8 周 / 三人）
- 完整 L0-L5 但每层最小集
- 包含：resume（rollout.jsonl）、Anthropic prompt cache、mcp-bridge
- 不做：Skill-Recipe、MCP server、LSP、IDE、Python 绑定、多模型、Web UI、原生 Windows/macOS 沙箱

## 跟三家 CLI 的差异（关键一行）
- vs Claude Code coordinator/worker：codeY 用 plan 的 fan-out 节点替代，无须二级 prompt
- vs Codex code-mode（V8 isolate）：codeY 用静态 IR + 原生 Rust，更快更可调
- vs Gemini a2a-agents：codeY 把多 agent 协作做成 plan + recipe 组合

## 5 个待确认开放项（推荐默认已给）
1. 名字 codeY 暂用 ← **暂定**
2. CLI 默认人类可读 + `--json` flag ← **采纳**
3. License Apache 2.0 ← **采纳**
4. API key 用 codex keyring-store + env fallback ← **采纳**
5. v1 不做 plan inspector UI（event bus 留 hook） ← **采纳**

## 用户决策需求
**回 "全 OK" 或 "改第 N 个"** → 我把默认值写进 spec section 11 并调 writing-plans skill。
