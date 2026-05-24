# codeY

SDK-first AI agent harness with declarative Plan-Graph IR. See `docs/superpowers/specs/`.

## Status

v1.0 complete: CLI + SDK + agent loop + rollout/resume + sandbox + MCP bridge.

## Quick Start

Install the CLI from this workspace and run a one-shot agent goal:

```
cargo install --path shells/cli
ANTHROPIC_API_KEY=... codey run "summarize README"
```

`ANTHROPIC_BASE_URL` is honored if set (defaults to `https://api.anthropic.com`); useful for a local proxy or compatible reverse-engineered endpoint:

```
export ANTHROPIC_BASE_URL=http://127.0.0.1:8000
export ANTHROPIC_API_KEY=my-super-secret-password-123
codey run "ping"
```

By default, `codey run` uses the current directory as the workspace, stores SQLite cache data at `.codey/cache.db`, writes rollout JSONL files under `.codey/rollouts/`, and looks for config at `./.codey/config.toml` then `~/.codey/config.toml`.

Example `.codey/config.toml`:

```toml
allowed_roots = ["./", "/tmp/codey-scratch"]

[shell]
allowed_programs = ["/bin/echo", "/usr/bin/cat", "/usr/bin/grep", "/bin/ls"]
allowed_cwd      = ["./"]
timeout_secs     = 30
max_output_bytes = 1048576
env_allowlist    = ["PATH", "HOME", "LANG"]

[[mcp]]
name    = "github"
command = "github-mcp-server"
args    = []
env     = { GITHUB_TOKEN = "${env:GITHUB_TOKEN}" }

[api]
model = "claude-opus-4-7"
```

## Runtime Quick Start

Use `codey-plan-compiler` to compile a `Plan`, register runtime tools in a `ToolRegistry`, then call `codey_runtime::execute` with an `InMemoryCache`.

```rust
use std::sync::Arc;

use codey_plan_compiler::compile;
use codey_runtime::builtins::register_builtins;
use codey_runtime::{InMemoryCache, ToolRegistry, execute};

# async fn run(
#     plan: codey_plan_ir::Plan,
#     workspace: std::path::PathBuf,
# ) -> Result<(), Box<dyn std::error::Error>> {
let allowed_roots = Arc::new(vec![workspace]);
let mut registry = ToolRegistry::new();
register_builtins(&mut registry, allowed_roots);

let compiled = compile(&plan, &registry)?;
let registry = Arc::new(registry);
let cache = Arc::new(InMemoryCache::new());
let output = execute(&compiled, registry, cache).await?;
# let _ = output;
# Ok(())
# }
```

Builtins include local filesystem tools, `text.concat`, and `http.get`; `http.get` caches UTF-8 text responses for 300 seconds by default.

### Shell + Sandbox

`shell.run` is opt-in. Register it with a `SandboxPolicy` so direct process execution is constrained by an absolute program allowlist, exact working-directory allowlist, timeout, output cap, and environment allowlist. It executes the target binary directly and does not invoke `sh -c`.

```rust
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use codey_runtime::builtins::register_builtins_with_shell;
use codey_runtime::{SandboxPolicy, ToolRegistry};

# fn run(workspace: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
let allowed_roots = Arc::new(vec![workspace.clone()]);
let sandbox = Arc::new(SandboxPolicy {
    allowed_programs: vec![PathBuf::from("/bin/echo")],
    allowed_cwd: vec![workspace],
    timeout: Duration::from_secs(30),
    max_output_bytes: 1024 * 1024,
    env_allowlist: vec!["PATH".to_string()],
});
let mut registry = ToolRegistry::new();
register_builtins_with_shell(&mut registry, allowed_roots, sandbox);
# let _ = registry;
# Ok(())
# }
```

`codey-mcp-bridge` lets any MCP server's tools join the registry under `mcp.<server>.<tool>`.

```rust
use codey_mcp_bridge::{McpBridge, McpServerConfig};
use codey_runtime::ToolRegistry;

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let mut registry = ToolRegistry::new();
let bridge = McpBridge::register_with(
    vec![McpServerConfig {
        name: "github".to_string(),
        command: "github-mcp-server".to_string(),
        args: vec![],
        env: vec![],
    }],
    &mut registry,
)
.await?;

let tool = registry.get("mcp.github.create_issue");
# let _ = (bridge, tool);
# Ok(())
# }
```

### Persistent cache

Swap `InMemoryCache` for `SqliteCache::new(path)` to persist cache hits across process restarts:

```rust
use std::sync::Arc;

use codey_runtime::{SqliteCache, execute};

# async fn run(
#     compiled: codey_plan_compiler::CompiledPlan,
#     registry: Arc<codey_runtime::ToolRegistry>,
# ) -> Result<(), Box<dyn std::error::Error>> {
let cache = Arc::new(SqliteCache::new("./codey-cache.db")?);
let output = execute(&compiled, registry, cache).await?;
# let _ = output;
# Ok(())
# }
```

Any SQL client can inspect `cache_v1`, which is useful for debugging cache key collisions.

### Rollout / Resume

Use `execute_with_rollout` with `FileRolloutWriter` to write one JSONL rollout event stream per plan execution:

```rust
use std::sync::Arc;

use codey_runtime::{FileRolloutWriter, InMemoryCache, execute_with_rollout};

# async fn run(
#     compiled: codey_plan_compiler::CompiledPlan,
#     registry: Arc<codey_runtime::ToolRegistry>,
# ) -> Result<(), Box<dyn std::error::Error>> {
let cache = Arc::new(InMemoryCache::new());
let rollout = Arc::new(FileRolloutWriter::create("./rollout.jsonl").await?);
let output = execute_with_rollout(&compiled, registry, cache, rollout).await?;
# let _ = output;
# Ok(())
# }
```

Resume reads a prior rollout, recompiles the embedded plan against the current registry, verifies completed node cache keys, and skips completed nodes when keys still match:

```rust
use std::sync::Arc;

use codey_runtime::{FileRolloutWriter, InMemoryCache, resume_from_rollout};

# async fn run(
#     registry: Arc<codey_runtime::ToolRegistry>,
# ) -> Result<(), Box<dyn std::error::Error>> {
let cache = Arc::new(InMemoryCache::new());
let new_rollout = Arc::new(FileRolloutWriter::create("./resume.jsonl").await?);
let output = resume_from_rollout("./rollout.jsonl", registry, cache, new_rollout).await?;
# let _ = output;
# Ok(())
# }
```

Rollout/resume v1 deliberately uses a conservative stale strategy: if any completed node's recomputed cache key differs from the saved key, the whole plan re-executes.

## Agent Loop

`codey-agent` runs a multi-turn Claude session. Claude emits a Plan through strict `submit_plan` tool use, the runtime compiles and executes it, and `Session` sends the result or reflux error back as a `tool_result`.

```rust
use std::sync::Arc;

use codey_agent::{Client, Session};
use codey_runtime::builtins::register_builtins_with_shell;
use codey_runtime::{InMemoryCache, SandboxPolicy, ToolRegistry};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let client = Client::from_env()?;
let workspace = std::env::current_dir()?;
let allowed_roots = Arc::new(vec![workspace.clone()]);
let sandbox = Arc::new(SandboxPolicy::restrictive_default(workspace));
let mut registry = ToolRegistry::new();
register_builtins_with_shell(&mut registry, allowed_roots, sandbox);

let mut session = Session::new(
    client,
    Arc::new(registry),
    Arc::new(InMemoryCache::new()),
);
let outcome = session.run("Read README.md and summarize in one sentence").await?;
# let _ = outcome;
# Ok(())
# }
```

Manual agent-loop smoke test:

```
ANTHROPIC_API_KEY=... cargo run -p codey-agent --example agent_loop_demo
```

`single_turn_demo` remains available as the low-level client smoke test.

## Build

```
cargo test --workspace
```

## License

Apache-2.0
