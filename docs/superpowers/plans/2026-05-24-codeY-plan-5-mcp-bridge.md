# Plan 5 — MCP Bridge

**前置 tag**：`v0.4.0-plan-4-complete`。
**目标 tag**：`v0.5.0-plan-5-complete`。

**范围**：spec §7 的 `tools/mcp-bridge/`。把 MCP server 的 tools 自动注册到 `ToolRegistry`，让 plan 能 `mcp.<server>.<tool>` 调它们。v1 范围：

- **Transport**：仅 stdio（subprocess + JSON-RPC over stdin/stdout）。HTTP/SSE 推后到 v2。
- **能力**：仅 `tools/*`。`resources` / `prompts` 推后到 v2。
- **依赖**：自己实现 MCP client（~300 行）；不引第三方 MCP crate。理由：协议简单，行为可控。
- **错误**：MCP tool 失败 → `ToolError::Other("mcp: ...")`；transport 错误也归 `ToolError::Other`。
- **purity**：所有 MCP tool 都 `is_pure() = false`、`cache_ttl_secs = None`（外部状态，不缓存）。
- **output 简化**：MCP `CallToolResult.content` 是 `Vec<ContentBlock>`，v1 把所有 `type:"text"` 的 text 字段 join("\n") 后包成 `{"text": "..."}`；非 text block 丢弃但保留在 `{"text": "...", "extra_block_count": N}`。
- **output_schema**：固定 `{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}`。
- **input_schema**：直接透传 MCP server 给的 `inputSchema`。
- **注册命名**：`mcp.<server_name>.<tool_name>`（点分；server_name 由 config 给）。
- **生命周期**：`McpBridge::register_with` 同步阻塞地 spawn 所有 server + initialize + list_tools；server 一直跑到 bridge drop（每个 McpTool 持 `Arc<McpClient>`，client drop 时 kill child）。

## MCP 协议子集（v1 用到的）

```
initialize  (request)  → server returns capabilities + serverInfo
initialized (notification, client → server, no id)
tools/list  (request)  → { tools: [{ name, description?, inputSchema }] }
tools/call  (request)  → { content: [{type, ...}], isError? }
```

protocolVersion：固定字符串 `"2024-11-05"`。

JSON-RPC 2.0 wire format：每个 message 是一行 JSON（`\n` 分隔）。我们 read line-by-line。

---

## 设计骨架（先锁）

```
core/mcp-bridge/
├── Cargo.toml          # tokio + serde + serde_json + thiserror + async-trait
│                       # path: codey-runtime (for Tool trait), codey-plan-ir 不需要
├── src/
│   ├── lib.rs          # re-exports
│   ├── jsonrpc.rs      # JsonRpcRequest, JsonRpcResponse, JsonRpcError types
│   ├── protocol.rs     # MCP type wrappers: InitializeParams/Result,
│   │                   #   ToolDescriptor, CallToolResult, ContentBlock
│   ├── client.rs       # McpClient: spawn + send_request + initialize + list_tools + call_tool
│   ├── tool.rs         # McpTool adapter implementing codey_runtime::Tool
│   ├── bridge.rs       # McpBridge::register_with(configs, registry)
│   └── error.rs        # McpError
└── src/bin/
│   └── mock_mcp_server.rs   # 测试用的 stdio MCP server stub
└── tests/
    ├── client_initialize.rs
    └── bridge_register_and_invoke.rs
```

### McpClient

```rust
pub struct McpClient {
    inner: Arc<Mutex<ClientInner>>,
}

struct ClientInner {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    stdout: tokio::io::BufReader<tokio::process::ChildStdout>,
    next_id: u64,
}

impl McpClient {
    pub async fn spawn(cmd: &str, args: &[String], env: &[(String,String)]) -> Result<Self, McpError>;
    pub async fn initialize(&self, client_name: &str, client_version: &str) -> Result<InitializeResult, McpError>;
    pub async fn list_tools(&self) -> Result<Vec<ToolDescriptor>, McpError>;
    pub async fn call_tool(&self, name: &str, arguments: &JsonValue) -> Result<CallToolResult, McpError>;
}
```

`send_request` is private：take stdin lock, write `serde_json::to_string(&req) + "\n"`, flush; then read lines from stdout until we get one whose `id` matches; deserialize result. Notifications (no id) we just write and don't await.

Sequencing：因为我们 lock，请求实际是串行的。简化了多请求并发对应 id 的复杂度。代价是每个 server 一次只能跑一个 tool 调用，但 v1 OK（plan 调度自然分散）。

### McpTool

```rust
pub struct McpTool {
    client: Arc<McpClient>,
    /// 注册名 e.g. "mcp.github.create_issue"
    name: String,
    /// 在 server 那边的 name e.g. "create_issue"
    server_tool_name: String,
    version: String,                       // "1.0.0"（MCP 不约束，固定值）
    input_schema: JsonValue,
    output_schema: JsonValue,
}

#[async_trait]
impl Tool for McpTool {
    fn name(&self) -> &str { &self.name }
    fn version(&self) -> &str { &self.version }
    fn input_schema(&self) -> &JsonValue { &self.input_schema }
    fn output_schema(&self) -> &JsonValue { &self.output_schema }
    fn is_pure(&self) -> bool { false }
    async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let result = self.client.call_tool(&self.server_tool_name, inputs).await
            .map_err(|e| ToolError::Other(format!("mcp: {e}")))?;
        if result.is_error.unwrap_or(false) {
            return Err(ToolError::Other(format!("mcp tool error: {}", extract_text(&result))));
        }
        Ok(serde_json::json!({ "text": extract_text(&result) }))
    }
}

fn extract_text(result: &CallToolResult) -> String { /* join all text blocks */ }
```

### McpBridge

```rust
pub struct McpServerConfig {
    pub name: String,                    // registry namespace
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub struct McpBridge {
    /// keeps clients alive (drop = kill children)
    _clients: Vec<Arc<McpClient>>,
}

impl McpBridge {
    pub async fn register_with(
        configs: Vec<McpServerConfig>,
        registry: &mut ToolRegistry,
    ) -> Result<Self, McpError>;
}
```

`register_with` 流程：对每个 config，`spawn` → `initialize` → `list_tools` → 对每个 tool，构造 `McpTool` 注册到 registry。所有 client 收进 `_clients`，让 Bridge 拿着 ownership。

### mock_mcp_server (bin)

stdio loop 读 line → 解 JSON-RPC → 根据 method 应答：

```
- initialize       → { protocolVersion, capabilities: { tools: {} }, serverInfo: { name: "mock", version: "0.1" } }
- notifications/initialized → drop
- tools/list       → { tools: [
                        { name: "echo", description: "echoes input", inputSchema: {"type":"object", "properties":{"msg":{"type":"string"}}, "required":["msg"]} },
                        { name: "fail", description: "always errors", inputSchema: {"type":"object","properties":{}} }
                      ]}
- tools/call name=echo    → { content: [{ type: "text", text: <args.msg> }], isError: false }
- tools/call name=fail    → { content: [{ type: "text", text: "boom" }], isError: true }
- shutdown / exit  → 进程退出
- unknown method   → JSON-RPC error -32601
```

bin path: `core/mcp-bridge/src/bin/mock_mcp_server.rs`。Cargo 自动生成 `CARGO_BIN_EXE_mock_mcp_server` env var 给 integration tests 用。

---

## Task 拆分（6 个）

### Task A — Crate scaffolding + JSON-RPC + protocol types

**Files**：
- `core/mcp-bridge/Cargo.toml`：name=`codey-mcp-bridge`, edition workspace, deps: serde + serde_json + thiserror + tokio (rt + macros + io-util + process + sync) + async-trait + codey-runtime (path)
- `core/mcp-bridge/src/lib.rs`：`pub mod jsonrpc; pub mod protocol; pub mod error; pub mod client; pub mod tool; pub mod bridge;` + re-exports
- `core/mcp-bridge/src/jsonrpc.rs`：`JsonRpcRequest`, `JsonRpcResponse`, `JsonRpcNotification`, `JsonRpcError`（标准 wire types，serde）
- `core/mcp-bridge/src/protocol.rs`：`InitializeParams`, `InitializeResult`, `ToolDescriptor` (含 inputSchema), `CallToolParams`, `CallToolResult`, `McpContentBlock`（tag = type, 至少 text 变体；其余 fallback 到 Unknown(serde_json::Value)）
- `core/mcp-bridge/src/error.rs`：`McpError`，覆盖 io / serde / json-rpc-error / unexpected-response / timeout
- Workspace `Cargo.toml` 加 `"core/mcp-bridge"` member
- `core/mcp-bridge/src/{client,tool,bridge}.rs`：先放 `pub struct ... {}` 空 stub，让 lib.rs 编译过

**验收**：`cargo build --workspace` 通过；现有 91 测试不变。

**Commit msg**：`feat(mcp-bridge): crate scaffolding + JSON-RPC + MCP protocol types`

### Task B — McpClient (spawn + initialize + list_tools + call_tool)

**Files**：
- `core/mcp-bridge/src/client.rs`：full impl
- `core/mcp-bridge/tests/client_helpers.rs` 或 `tests/common/mod.rs`：辅助函数（找 mock server bin path）
- 还不能写完整 integration test（mock server 在 Task E 才写），所以本 task 只用 simple `bash -c "echo ..."` 或类似把 client 的 send_request error path 测一测

**关键实现细节**：
- `spawn`: `tokio::process::Command::new(cmd).args(args).envs(env).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()`
- stdin: `BufWriter` 不需要（每条都 flush）；stdout: `BufReader::new(child.stdout.take().unwrap())`
- `send_request`：取 lock → `next_id += 1` → serialize request → 写一行 → flush → 循环 `read_line` 直到拿到匹配 id 的 response。中间收到 notification（无 id）就 drop。
- `initialize`：发 `initialize` request，等结果，然后发 `notifications/initialized` notification（无需等待）。
- `list_tools` / `call_tool`：直接 send_request 解 result 字段为对应 struct。
- 超时：v1 不加，假设 server 响应。

**验收**：`cargo build -p codey-mcp-bridge` 通过；至少 1 个 client 单元测试通过（可以是构造 + drop 不 panic 的 sanity）。

**Commit msg**：`feat(mcp-bridge): McpClient — stdio JSON-RPC + initialize/list_tools/call_tool`

### Task C — McpTool adapter

**Files**：
- `core/mcp-bridge/src/tool.rs`：full impl + `extract_text` 辅助 + 单元测试覆盖 extract_text 各种 content shape

**验收**：`cargo build -p codey-mcp-bridge` 通过；tool.rs 单元测试通过。

**Commit msg**：`feat(mcp-bridge): McpTool adapter wrapping a remote MCP tool as codey_runtime::Tool`

### Task D — McpBridge + 注册逻辑

**Files**：
- `core/mcp-bridge/src/bridge.rs`：full impl。`register_with` async，按 config 顺序 spawn → init → list → 注册。
- `core/mcp-bridge/src/lib.rs` re-export `McpBridge`, `McpServerConfig`

**验收**：build 通过，没新测试也 OK。

**Commit msg**：`feat(mcp-bridge): McpBridge::register_with — spawn + initialize + register tools`

### Task E — Mock MCP server bin + integration test

**Files**：
- `core/mcp-bridge/src/bin/mock_mcp_server.rs`：tokio stdio loop 实现上述 echo + fail + initialize + list_tools。约 80-120 行。
- `core/mcp-bridge/tests/bridge_register_and_invoke.rs`：
  1. 拿 `env!("CARGO_BIN_EXE_mock_mcp_server")` 路径
  2. 构造 `McpServerConfig { name: "mock", command: path, args: vec![], env: vec![] }`
  3. `let mut registry = ToolRegistry::new(); let bridge = McpBridge::register_with(vec![cfg], &mut registry).await?;`
  4. 断言 registry 有 `mcp.mock.echo` 和 `mcp.mock.fail`
  5. 拿到 echo tool，调 `invoke(json!({"msg": "hello"}))` → 期望 `Ok(json!({"text":"hello"}))`
  6. 拿到 fail tool，调 invoke → 期望 `Err(ToolError::Other(...))`
  7. `drop(bridge)` 让 child 被 kill

**Cargo.toml binary 部分**：
```
[[bin]]
name = "mock_mcp_server"
path = "src/bin/mock_mcp_server.rs"
```

**验收**：`cargo test -p codey-mcp-bridge` 全绿，至少新增 3 个测试（list tools + invoke echo + invoke fail）。

**Commit msg**：`test(mcp-bridge): mock MCP server bin + bridge integration test`

### Task F — README + spec + tag

**Files**：
- `README.md`：在 Builtins 段后加 MCP 段："`codey-mcp-bridge` lets any MCP server's tools join the registry under `mcp.<server>.<tool>`."；给个 `McpBridge::register_with` snippet
- `docs/superpowers/specs/2026-05-24-codeY-design.md`：spec §7 mcp-bridge 描述补一行 "已落地 v1 stdio transport（Plan 5）；HTTP/SSE 和 resource/prompt 在 v2"
- fmt + clippy 干净
- `git tag -a v0.5.0-plan-5-complete -m "..."`

**Commit msg**：`docs: Plan 5 cleanup — README + spec — mcp-bridge v1 landed`

---

## 验收清单

- [ ] `cargo test --workspace` 全绿（91 + ~5 新增 = 约 96）
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` 干净
- [ ] `cargo fmt --all -- --check` 干净
- [ ] `cargo run -p codey-mcp-bridge --bin mock_mcp_server` 能跑（手动 echo `{"jsonrpc":"2.0","id":1,"method":"initialize",...}\n` 给它，验证回 initialize result）
- [ ] tag `v0.5.0-plan-5-complete` 存在

---

## 已知简化（推到 v2）

- 不做 HTTP / SSE transport
- 不做 MCP `resources` / `prompts`
- 不做 timeout / cancellation / 重连
- 不做 notification 路由（initialize 之后忽略 server 主动通知）
- 不做 multi-server tool name 冲突检查（codey-mcp-bridge 让 server 名字唯一即可避免）
- 不做并发 tool call 优化（每 server 串行）
- 不做 `inputSchema` 静态校验（依赖 server 自己 enforce）
- output 只取 text；image / resource_link 等 block 类型在 extract_text 里 silent drop
