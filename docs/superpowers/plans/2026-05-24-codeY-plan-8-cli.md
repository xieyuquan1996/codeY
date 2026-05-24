# Plan 8 — CLI Shell

**前置 tag**：`v0.7.0-plan-7-complete`。
**目标 tag**：`v1.0.0-plan-8-complete`（v1 完工标记）。

**范围**：spec §7 的 `shells/cli/`。L5 薄壳，把 SDK（runtime + agent + mcp-bridge）的能力打包成一个 `codey` 可执行文件。CLI 必须 < 5% 主仓代码（spec §7 约束）。

不在范围（v2）：interactive TUI、命令补全、远端 daemon、子命令插件、`codey mcp` server 模式。

---

## 设计要点（先锁）

### 1. 子命令

```
codey run <goal>           # 启动 agent loop，跑到 end_turn
codey resume <rollout>     # 从 rollout.jsonl 续跑（仅 plan-level resume，不是对话续跑）
codey --version
codey --help
```

`codey run`：
- 必选位置参数 `<goal>` (string)
- `--workspace <dir>` 工作目录（默认 cwd）
- `--cache <path>` SQLite 缓存文件路径（默认 `<workspace>/.codey/cache.db`）
- `--rollout-dir <dir>` rollout 输出目录（默认 `<workspace>/.codey/rollouts/`；设为 `none` 关闭 rollout）
- `--max-iterations <n>` 默认 10
- `--config <path>` 配置文件路径（默认 `./.codey/config.toml`，找不到再 `~/.codey/config.toml`）
- 退出码：成功=0，AgentError=1，IO=2

`codey resume <rollout>`：
- 位置参数 rollout 文件路径
- 其他与 `run` 共享（`--workspace --cache`）
- 不调用 Claude — 纯 resume 已有 plan

### 2. 配置文件 `codey.toml`

```toml
# allowed filesystem roots for fs.read/fs.write (default: workspace only)
allowed_roots = ["./", "/tmp/codey-scratch"]

# shell.run policy
[shell]
allowed_programs = ["/bin/echo", "/usr/bin/cat", "/usr/bin/grep", "/bin/ls"]
allowed_cwd      = ["./"]                       # resolved relative to workspace
timeout_secs     = 30
max_output_bytes = 1048576
env_allowlist    = ["PATH", "HOME", "LANG"]

# MCP servers to spawn
[[mcp]]
name    = "github"
command = "github-mcp-server"
args    = []
env     = { GITHUB_TOKEN = "${env:GITHUB_TOKEN}" }   # 简化版：env: prefix 取自宿主 env

# Claude API
[api]
model           = "claude-opus-4-7"
# api_key 通过 ANTHROPIC_API_KEY env 读，不放配置文件
```

### 3. 默认行为（无配置文件）

如果找不到 config 文件：
- allowed_roots = `[<workspace>]`
- 不注册 shell.run
- 不注册 MCP
- model = `"claude-opus-4-7"`

让最简的 `codey run "summarize README"` 直接能跑（只需要 ANTHROPIC_API_KEY env）。

### 4. Crate 结构

```
shells/cli/
├── Cargo.toml          # clap + tokio + serde + toml + anyhow + codey-* (workspace path deps)
├── src/
│   ├── main.rs         # clap parse + dispatch
│   ├── config.rs       # toml 解析 + 默认值合并
│   ├── run.rs          # run subcommand 实现
│   └── resume.rs       # resume subcommand 实现
```

clap derive 模式（更短）。

### 5. 错误处理

CLI 用 `anyhow::Result<()>`。Errors 走 `eprintln!` + non-zero exit。

---

## Task 拆分（4 个）

### Task A — Crate scaffolding + clap CLI + config 解析

**Files**：
- 工作区 `Cargo.toml`：member 加 `"shells/cli"`
- `shells/cli/Cargo.toml`：name=`codey`, deps: clap (derive), tokio, serde, toml, anyhow, codey-runtime, codey-agent, codey-mcp-bridge, codey-plan-compiler, codey-plan-ir (workspace path)
- `shells/cli/src/main.rs`：clap CLI + dispatch（subcommand 暂时 stub）
- `shells/cli/src/config.rs`：CliConfig struct + load_or_default
- 配置：`anyhow = "1"` + `toml = "0.8"` 加到 workspace deps

**验收**：
- `cargo build -p codey` 通过
- `cargo run -p codey -- --help` 显示帮助
- `cargo run -p codey -- run "test"` stub 报"not yet implemented"或类似

**Commit msg**：`feat(cli): codey binary — clap subcommands + config loader`

### Task B — `run` subcommand 实现

**Files**：
- `shells/cli/src/run.rs`：
  - 读 config
  - 构造 SandboxPolicy（如果有 [shell] 段）
  - 注册 builtins (+shell.run if configured)
  - 注册 MCP 服务器（McpBridge::register_with）
  - 实例化 SqliteCache（用 `--cache` 参数）
  - 实例化 FileRolloutWriter（除非 `--rollout-dir none`）
  - Session::new(...).with_max_iterations(...).with_rollout(...).run(goal)
  - 打印 outcome（PlanOutput.output / TextOnly / MaxIterationsReached）

**关键细节**：
- env 变量插值 `${env:VAR}`：用简单 string replace 实现（不引模板引擎）
- allowed_cwd 路径解析：相对 path → 相对 workspace → canonicalize
- McpBridge 的 ownership：CLI 持有 bridge 直到 Session::run 结束

**Commit msg**：`feat(cli): codey run — full agent loop end-to-end with SDK wiring`

### Task C — `resume` subcommand + 集成测试

**Files**：
- `shells/cli/src/resume.rs`：读 rollout 路径，调 `resume_from_rollout`，打印 output
- `shells/cli/tests/cli_help.rs`：spawn `codey --help` via `assert_cmd` 或纯 `Command::new(env!("CARGO_BIN_EXE_codey")).arg("--help").output()`，断言 stdout 包含 "Usage" 和 "run" 与 "resume"
- `shells/cli/tests/cli_config.rs`：把一个 sample `codey.toml` 解析，断言字段值

**测试不做**：完整 e2e（需要 mocked Claude API；那是 agent_loop_demo 的事）

**Commit msg**：`feat(cli): codey resume + CLI smoke tests (help + config parse)`

### Task D — README + spec + tag v1.0.0

**Files**：
- README：把整段 Status 改成 "v1.0 complete: CLI + SDK + agent loop + rollout/resume + sandbox + MCP bridge"
- README：加 Quick Start：`cargo install --path shells/cli && ANTHROPIC_API_KEY=... codey run "summarize README"`
- README：完整 config.toml 示例
- spec §7 crate tree 用 ✓ 标记每个已落地 crate；shells/cli 标已落地
- spec §10 v1 范围：每条用 ✓ 标记
- fmt + clippy
- `git tag -a v1.0.0-plan-8-complete -m "v1.0.0 — codeY ships"`

**Commit msg**：`docs: Plan 8 cleanup — README + spec — v1.0 ships`

---

## 验收清单

- [ ] `cargo test --workspace` 全绿（111 + ~2 = 约 113）
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` 干净
- [ ] `cargo fmt --all -- --check` 干净
- [ ] `cargo build --release -p codey` 产出 `target/release/codey`
- [ ] `target/release/codey --help` 正常
- [ ] `target/release/codey --version` 正常
- [ ] tag `v1.0.0-plan-8-complete` 存在

---

## 已知简化（v2）

- 无 interactive TUI；只能 one-shot
- config 文件 `${env:VAR}` 插值是简单字符串替换，不支持其他模板语法
- 没有 `codey config print` 一类调试子命令
- 没有 shell 补全（bash/zsh/fish）
- 没有 `codey mcp` server 模式（v1 codeY 只作为 client）
- `codey resume` 不接续 agent 对话，只 resume plan execution
- 错误信息走 stderr，没结构化（不出 JSON 给程序解析）
