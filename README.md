# codeY

SDK-first AI agent harness with declarative Plan-Graph IR. See `docs/superpowers/specs/`.

## Status

Plan 2 complete: the runtime can execute compiled plans end-to-end with builtin tools, level-parallel scheduling, retry, in-memory cache, and path allowlist checks.

## Runtime Quick Start

Use `codey-plan-compiler` to compile a `Plan`, register runtime tools in a `ToolRegistry`, then call `codey_runtime::execute` with an `InMemoryCache`.

```rust
use std::sync::Arc;

use codey_plan_compiler::compile;
use codey_runtime::builtins::register_builtins;
use codey_runtime::{InMemoryCache, RuntimeConfig, ToolRegistry, execute};

# async fn run(
#     plan: codey_plan_ir::Plan,
#     workspace: std::path::PathBuf,
# ) -> Result<(), Box<dyn std::error::Error>> {
let allowed_roots = Arc::new(vec![workspace]);
let mut registry = ToolRegistry::new();
register_builtins(&mut registry, allowed_roots.clone());

let compiled = compile(&plan, &registry)?;
let registry = Arc::new(registry);
let cache = Arc::new(InMemoryCache::new());
let output = execute(&compiled, registry, cache, &RuntimeConfig { allowed_roots }).await?;
# let _ = output;
# Ok(())
# }
```

## Build

```
cargo test --workspace
```

## License

Apache-2.0
