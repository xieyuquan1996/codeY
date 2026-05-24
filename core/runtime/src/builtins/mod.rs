use std::path::PathBuf;
use std::sync::Arc;

use crate::SandboxPolicy;
use crate::ToolRegistry;

pub mod fs_read;
pub mod fs_write;
pub mod http_get;
pub mod shell_run;
pub mod text_concat;

pub fn register_builtins(registry: &mut ToolRegistry, allowed_roots: Arc<Vec<PathBuf>>) {
    registry.register(Arc::new(fs_read::FsRead::new(allowed_roots.clone())));
    registry.register(Arc::new(fs_write::FsWrite::new(allowed_roots)));
    registry.register(Arc::new(http_get::HttpGet::new()));
    registry.register(Arc::new(text_concat::TextConcat::new()));
}

pub fn register_builtins_with_shell(
    registry: &mut ToolRegistry,
    allowed_roots: Arc<Vec<PathBuf>>,
    sandbox_policy: Arc<SandboxPolicy>,
) {
    register_builtins(registry, allowed_roots);
    registry.register(Arc::new(shell_run::ShellRun::new(sandbox_policy)));
}
