# Plan 4a — Tool TTL + http.get + Claude API Client

**前置 tag**：`v0.3.0-plan-3-complete`。完成后 tag `v0.4.0-plan-4a-complete`。

**目标**：把 v1 关键路径的"基础设施层"搞定——Tool TTL 系统、第一个网络 tool（`http.get`）、和 Claude Messages API 的最小可工作 client。4a 不做 agent loop（4b 做）；4a 完工时可以手动构造 messages 给 Claude 发请求拿到 tool_use 并解出 Plan。

**TBD 已拍**（来自 overview）：
- 拆 Plan 4a + 4b
- conversation 仅内存（4b 再做）
- http.get 仅 utf-8 text（非 utf-8 报错）
- 自实现 Claude HTTP client（reqwest + serde）
- v1 不做 streaming / prompt cache / extended thinking
- API key 从 env 读
- 单测用 wiremock（不调真 Claude）
- http.get 默认 ttl=300s

---

## 文件改动总览

```
Cargo.toml                              — 加 reqwest, wiremock
core/runtime/src/tool.rs                — Tool trait 加 cache_ttl_secs()
core/runtime/src/executor.rs            — get cache 后做 TTL 判定
core/runtime/tests/executor_ttl.rs      — 新：TTL 过期/未过期/None 三场景
core/runtime/Cargo.toml                 — 加 reqwest
core/runtime/src/builtins/http_get.rs   — 新
core/runtime/src/builtins/mod.rs        — register 时加 http.get
core/runtime/tests/http_get.rs          — 新：wiremock 测 200/404/非 utf-8
core/agent/Cargo.toml                   — 新 crate
core/agent/src/lib.rs                   — 新
core/agent/src/error.rs                 — 新：AgentError
core/agent/src/claude_api.rs            — 新：Client + types
core/agent/tests/claude_api_mock.rs     — 新：wiremock 测 send/parse
core/agent/examples/single_turn_demo.rs — 新：可选跑，需 ANTHROPIC_API_KEY
README.md                               — quick-start 加 http.get + Claude API client 一节
docs/superpowers/specs/2026-05-24-codeY-design.md — §5.2 TTL 落地；§6 注 v1.0 范围
```

总计 6 commit。

---

## 依赖增加

`Cargo.toml` workspace.dependencies：
```toml
reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
wiremock = "0.6"
```

注：`reqwest` 关 default features 是为了避免 native-tls 的 OpenSSL 依赖；走 rustls。

---

## Task A — Tool TTL 系统

**文件**
- 改：`core/runtime/src/tool.rs`
- 改：`core/runtime/src/executor.rs`
- 新：`core/runtime/tests/executor_ttl.rs`

**步骤**

1. **Tool trait 加 default method** (`tool.rs`)：
   ```rust
   #[async_trait]
   pub trait Tool: Send + Sync {
       // ... existing ...
       /// Cache entries older than this are treated as miss.
       /// None = no expiry (pure deterministic tools).
       fn cache_ttl_secs(&self) -> Option<u64> { None }
   }
   ```

2. **executor TTL 判定** (`executor.rs`, in `execute_node` after cache.get)：
   ```rust
   if let Some(key) = &key {
       if let Some(entry) = cache.get(key).await {
           let expired = match tool.cache_ttl_secs() {
               None => false,
               Some(ttl) => {
                   let now = now_unix_ms();
                   now > entry.created_at_unix_ms + (ttl as i64) * 1000
               }
           };
           if !expired {
               validate_output_schema(&node.id, &entry.output, tool.output_schema())?;
               return Ok((node.id, entry.output));
           }
           // expired → fall through to invoke
       }
   }
   ```
   把 `SystemTime::now()` 的获取抽成 `fn now_unix_ms() -> i64`，供 put 时也用。

3. **测试** (`executor_ttl.rs`)：写一个 stub pure tool `TickingTool`，每次 invoke 输出 `{tick: N}` 且 `cache_ttl_secs() = Some(1)`（1 秒过期）：
   - 测试 1 `entry_within_ttl_returns_cached`：put 后立刻执行同 plan，断言 tool 只被 invoke 一次（cache 命中）
   - 测试 2 `entry_beyond_ttl_re_invokes`：put 一个 created_at_unix_ms 在 2 秒前的 entry（手动构造），跑 plan，断言 tool 被 invoke（cache miss）
   - 测试 3 `tool_with_no_ttl_uses_cache_indefinitely`：tool 返回 `cache_ttl_secs() = None`，put 一个 1 年前的 entry，断言命中

   测试 2 用 `Arc<InMemoryCache>` 自己 put 一个过期 entry 而不是等 1 秒（避免 sleep）。

4. **验证**：`cargo test -p codey-runtime executor_ttl` 全绿。

5. **Commit**：
   ```
   feat(runtime): Tool::cache_ttl_secs() + executor TTL expiry check

   None = no expiry (current behavior preserved for builtins
   that don't override). Some(N) seconds → entries older than
   created_at_unix_ms + N*1000 are treated as miss.

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task B — http.get tool + 测试

**文件**
- 改：`core/runtime/Cargo.toml`（加 reqwest）
- 新：`core/runtime/src/builtins/http_get.rs`
- 改：`core/runtime/src/builtins/mod.rs`
- 新：`core/runtime/tests/http_get.rs`

**步骤**

1. **加 reqwest dep** (`core/runtime/Cargo.toml`)：
   ```toml
   reqwest = { workspace = true }
   ```
   dev-dependencies 加 wiremock：
   ```toml
   wiremock = { workspace = true }
   ```

2. **http.get tool** (`http_get.rs`)：
   ```rust
   use async_trait::async_trait;
   use reqwest::Client;
   use serde_json::{Value as JsonValue, json};

   use crate::error::ToolError;
   use crate::tool::Tool;

   pub struct HttpGet {
       client: Client,
       input_schema: JsonValue,
       output_schema: JsonValue,
   }

   impl HttpGet {
       pub fn new() -> Self {
           Self {
               client: Client::new(),
               input_schema: json!({
                   "type": "object",
                   "properties": {
                       "url": { "type": "string" },
                       "headers": { "type": "object" }
                   },
                   "required": ["url"]
               }),
               output_schema: json!({
                   "type": "object",
                   "properties": {
                       "status": { "type": "number" },
                       "text":   { "type": "string" },
                       "headers": { "type": "object" }
                   },
                   "required": ["status", "text", "headers"]
               }),
           }
       }
   }

   #[async_trait]
   impl Tool for HttpGet {
       fn name(&self) -> &str { "http.get" }
       fn version(&self) -> &str { "0.1.0" }
       fn input_schema(&self) -> &JsonValue { &self.input_schema }
       fn output_schema(&self) -> &JsonValue { &self.output_schema }
       fn is_pure(&self) -> bool { true }
       fn cache_ttl_secs(&self) -> Option<u64> { Some(300) }

       async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError> {
           let url = inputs.get("url").and_then(JsonValue::as_str)
               .ok_or_else(|| ToolError::InvalidInput("url must be a string".into()))?;
           let mut req = self.client.get(url);
           if let Some(headers) = inputs.get("headers").and_then(JsonValue::as_object) {
               for (k, v) in headers {
                   if let Some(s) = v.as_str() {
                       req = req.header(k, s);
                   }
               }
           }
           let resp = req.send().await
               .map_err(|e| ToolError::Other(format!("http.get send: {e}")))?;
           let status = resp.status().as_u16();
           let headers_obj: serde_json::Map<String, JsonValue> = resp.headers().iter()
               .filter_map(|(k, v)| {
                   v.to_str().ok().map(|s| (k.as_str().to_string(), json!(s)))
               })
               .collect();
           let bytes = resp.bytes().await
               .map_err(|e| ToolError::Other(format!("http.get body: {e}")))?;
           let text = std::str::from_utf8(&bytes)
               .map_err(|_| ToolError::InvalidInput("response body is not utf-8".into()))?
               .to_string();
           Ok(json!({
               "status": status,
               "text": text,
               "headers": headers_obj
           }))
       }
   }
   ```

3. **register** (`builtins/mod.rs`)：在 `register_builtins` 加 `reg.register(Arc::new(http_get::HttpGet::new()));`，并 `pub mod http_get;`。

4. **测试** (`tests/http_get.rs`)：用 wiremock 模拟一个 server，三个场景：
   - 200 + body "hello" → 断言 output 包含 status=200, text="hello"
   - 404 → status=404, text 是 mock 返回的 body
   - 非 utf-8 body → InvalidInput 错

5. **验证**：`cargo test -p codey-runtime http_get`。
6. **Commit**：
   ```
   feat(runtime): http.get tool with 300s default TTL

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task C — core/agent crate + claude_api module 框架

**文件**
- 改：`Cargo.toml`（workspace members 加 core/agent）
- 新：`core/agent/Cargo.toml`
- 新：`core/agent/src/lib.rs`
- 新：`core/agent/src/error.rs`
- 新：`core/agent/src/claude_api.rs`

**步骤**

1. **新 crate manifest** (`core/agent/Cargo.toml`)：
   ```toml
   [package]
   name = "codey-agent"
   version = "0.1.0"
   edition.workspace = true
   rust-version.workspace = true
   license.workspace = true
   authors.workspace = true

   [dependencies]
   codey-plan-ir = { path = "../plan-ir" }
   codey-plan-compiler = { path = "../plan-compiler" }
   codey-runtime = { path = "../runtime" }
   serde.workspace = true
   serde_json.workspace = true
   thiserror.workspace = true
   tokio = { workspace = true }
   reqwest = { workspace = true }
   async-trait = { workspace = true }

   [dev-dependencies]
   pretty_assertions.workspace = true
   wiremock = { workspace = true }
   tokio = { workspace = true, features = ["test-util"] }
   ```

2. **workspace 加 member** (`Cargo.toml`)：`"core/agent"` 加到 members。

3. **AgentError** (`error.rs`)：
   ```rust
   use thiserror::Error;

   #[derive(Debug, Error)]
   pub enum AgentError {
       #[error("missing ANTHROPIC_API_KEY env var")]
       MissingApiKey,
       #[error("http error: {0}")]
       Http(#[from] reqwest::Error),
       #[error("Anthropic API error (status {status}): {body}")]
       Api { status: u16, body: String },
       #[error("response did not contain a plan tool_use: {0}")]
       NoPlanToolUse(String),
       #[error("plan parse error: {0}")]
       PlanParse(#[from] serde_json::Error),
   }
   ```

4. **claude_api module** (`claude_api.rs`)：
   ```rust
   use serde::{Deserialize, Serialize};
   use serde_json::Value as JsonValue;

   use crate::error::AgentError;

   const API_URL: &str = "https://api.anthropic.com/v1/messages";
   const API_VERSION: &str = "2023-06-01";

   pub struct Client {
       http: reqwest::Client,
       api_key: String,
       base_url: String,  // 测试用 mock server 时覆盖
   }

   impl Client {
       pub fn from_env() -> Result<Self, AgentError> {
           let key = std::env::var("ANTHROPIC_API_KEY")
               .map_err(|_| AgentError::MissingApiKey)?;
           Ok(Self::new(key))
       }
       pub fn new(api_key: impl Into<String>) -> Self {
           Self {
               http: reqwest::Client::new(),
               api_key: api_key.into(),
               base_url: API_URL.to_string(),
           }
       }
       /// For tests: override base URL to point at wiremock server.
       pub fn with_base_url(mut self, url: impl Into<String>) -> Self {
           self.base_url = url.into();
           self
       }

       pub async fn send(&self, req: &MessagesRequest) -> Result<MessagesResponse, AgentError> {
           let resp = self.http.post(&self.base_url)
               .header("x-api-key", &self.api_key)
               .header("anthropic-version", API_VERSION)
               .header("content-type", "application/json")
               .json(req)
               .send().await?;
           let status = resp.status();
           if !status.is_success() {
               let body = resp.text().await.unwrap_or_default();
               return Err(AgentError::Api { status: status.as_u16(), body });
           }
           Ok(resp.json::<MessagesResponse>().await?)
       }
   }

   #[derive(Serialize, Debug)]
   pub struct MessagesRequest {
       pub model: String,
       pub max_tokens: u32,
       #[serde(skip_serializing_if = "Option::is_none")]
       pub system: Option<String>,
       pub messages: Vec<Message>,
       #[serde(skip_serializing_if = "Vec::is_empty")]
       pub tools: Vec<ToolDecl>,
   }

   #[derive(Serialize, Deserialize, Debug, Clone)]
   pub struct Message {
       pub role: String,  // "user" | "assistant"
       pub content: JsonValue,  // string or list of content blocks
   }

   #[derive(Serialize, Debug)]
   pub struct ToolDecl {
       pub name: String,
       pub description: String,
       pub input_schema: JsonValue,
   }

   #[derive(Deserialize, Debug)]
   pub struct MessagesResponse {
       pub id: String,
       pub model: String,
       pub role: String,
       pub content: Vec<ContentBlock>,
       pub stop_reason: Option<String>,
       pub stop_sequence: Option<String>,
   }

   #[derive(Deserialize, Debug)]
   #[serde(tag = "type", rename_all = "snake_case")]
   pub enum ContentBlock {
       Text { text: String },
       ToolUse { id: String, name: String, input: JsonValue },
   }

   impl MessagesResponse {
       /// Find the first tool_use block matching `name`, return its input.
       pub fn find_tool_use(&self, name: &str) -> Option<&JsonValue> {
           self.content.iter().find_map(|b| match b {
               ContentBlock::ToolUse { name: n, input, .. } if n == name => Some(input),
               _ => None,
           })
       }
   }
   ```

5. **lib.rs**：
   ```rust
   pub mod claude_api;
   pub mod error;
   pub use claude_api::{Client, ContentBlock, Message, MessagesRequest, MessagesResponse, ToolDecl};
   pub use error::AgentError;
   ```

6. **验证**：`cargo build --workspace`。
7. **Commit**：
   ```
   feat(agent): new crate with Claude Messages API client (no streaming)

   - Client::from_env() reads ANTHROPIC_API_KEY
   - with_base_url() for wiremock-based tests
   - MessagesRequest / MessagesResponse types
   - ContentBlock { Text, ToolUse } + find_tool_use helper

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task D — claude_api mock 测试

**文件**
- 新：`core/agent/tests/claude_api_mock.rs`

**步骤**

1. 三个测试场景：
   - **send_parses_text_response**：mock POST 返回 `{"id":"x","model":"y","role":"assistant","content":[{"type":"text","text":"hi"}],"stop_reason":"end_turn"}`，断言解析正确
   - **send_parses_tool_use_response**：mock 返回包含一个 tool_use block 名为 `"submit_plan"`，断言 `find_tool_use("submit_plan")` 返回 Some(input)
   - **send_propagates_non_2xx_status_as_api_error**：mock 返回 400 + error body，断言返回 `AgentError::Api { status: 400, .. }`

2. 用 wiremock：
   ```rust
   let server = MockServer::start().await;
   Mock::given(method("POST"))
       .respond_with(ResponseTemplate::new(200).set_body_json(json!({...})))
       .mount(&server)
       .await;
   let client = Client::new("test-key").with_base_url(format!("{}/v1/messages", server.uri()));
   // ...
   ```
   注意：wiremock 的 `server.uri()` 是 base URL，我们直接传给 `with_base_url` 即可（不需要 join `/v1/messages`，因为 `base_url` 整个被 POST 用）。等等，spec 里 `base_url = "https://api.anthropic.com/v1/messages"` 是完整 URL，所以测试也传完整 URL：`format!("{}/messages", server.uri())` 或直接 `server.uri()`。

   **决定**：让 `base_url` 是完整 POST endpoint，测试传 `server.uri()`（mock 在 `/` 上注册）。

3. **验证**：`cargo test -p codey-agent claude_api_mock`。
4. **Commit**：
   ```
   test(agent): wiremock-based claude_api roundtrip + error path

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task E — single_turn_demo example（可选跑）

**文件**
- 新：`core/agent/examples/single_turn_demo.rs`

**步骤**

1. 写一个 binary：
   - 从 env 读 API key（失败则 print 提示 + exit 0；不算测试失败）
   - 构造 `MessagesRequest`：
     - model: `"claude-opus-4-7"`
     - max_tokens: 1024
     - system: "You are a planning assistant. Use the submit_plan tool to declare your plan."
     - messages: `[{role: "user", content: "List the files in the current directory."}]`
     - tools: `[ToolDecl { name: "submit_plan", description: "Submit a Plan-Graph...", input_schema: plan_json_schema() }]`
       — `plan_json_schema()` 已存在于 `codey_plan_ir::plan_json_schema()`
   - 发请求，print response.content 的概要
   - 尝试 `find_tool_use("submit_plan")`，如有 plan，try parse into `codey_plan_ir::Plan` 并 print 节点数

2. README 加一行：`ANTHROPIC_API_KEY=... cargo run -p codey-agent --example single_turn_demo`

3. **不写测试**——这是手动 smoke test。

4. **Commit**：
   ```
   feat(agent): single_turn_demo example (manual smoke test with real Claude)

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task F — README + spec + fmt + clippy + tag

**步骤**

1. README quick-start 加 http.get 一行 + Claude API client 一节。
2. spec §5.2 注 TTL 已落地；§6.1 加边注"v1.0 范围（Plan 4a）：仅基础 client；§6.1 完整 agent loop 在 Plan 4b 落地"。
3. `cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings`。
4. **Commit**：
   ```
   docs: Plan 4a cleanup — README + spec notes

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```
5. **Tag**：
   ```bash
   git tag -a v0.4.0-plan-4a-complete -m "Plan 4a complete: TTL + http.get + Claude API client

   - Tool::cache_ttl_secs(); executor expires entries past TTL
   - http.get builtin (pure, ttl=300s)
   - new core/agent crate with Claude Messages API client
   - wiremock-based unit tests; single_turn_demo example for manual smoke

   Plan 4b (agent loop multi-turn + AskModel) can begin."
   ```

---

## 完工检查清单

- [ ] A: TTL system + 3 测试
- [ ] B: http.get + 3 mock 测试
- [ ] C: core/agent crate + claude_api module
- [ ] D: claude_api mock 测试
- [ ] E: single_turn_demo example
- [ ] F: README + spec + tag

## 不在 Plan 4a 范围

- Agent loop multi-turn → Plan 4b
- ExecError::AskModel + 触发逻辑 → Plan 4b
- Validator / Exec error 回灌 → Plan 4b
- 端到端集成测试 → Plan 4b
- Streaming / prompt cache / extended thinking → Plan 6
- CLI → Plan 8
