# codeY

SDK-first AI agent harness with declarative Plan-Graph IR. See `docs/superpowers/specs/`.

## Status

Plan 3 complete: the runtime can execute compiled plans end-to-end with builtin tools, level-parallel scheduling, retry, in-memory and SQLite cache backends, and path allowlist checks.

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

## Claude API Client

`codey-agent` contains a minimal Claude Messages API client using `reqwest`. It reads `ANTHROPIC_API_KEY` from the environment and posts to the complete Messages endpoint.

Manual smoke test:

```
ANTHROPIC_API_KEY=... cargo run -p codey-agent --example single_turn_demo
```

## Build

```
cargo test --workspace
```

## License

Apache-2.0
