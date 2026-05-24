use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use codey_mcp_bridge::{McpBridge, McpServerConfig};
use codey_runtime::builtins::{register_builtins, register_builtins_with_shell};
use codey_runtime::{
    Cache, NullRolloutWriter, RolloutWriter, SandboxPolicy, SqliteCache, ToolRegistry,
    resume_from_rollout,
};

use crate::config::{self, CliConfig};

pub struct ResumeOptions {
    pub rollout: PathBuf,
    pub workspace: Option<PathBuf>,
    pub cache: Option<PathBuf>,
    pub config: Option<PathBuf>,
}

pub async fn resume(options: ResumeOptions) -> Result<()> {
    let workspace = config::resolve_workspace(options.workspace)?;
    let config = CliConfig::load_or_default(&workspace, options.config.as_deref())?;
    let cache_path = config::resolve_cache_path(&workspace, options.cache);
    config::ensure_parent_dir(&cache_path)?;

    let mut registry = ToolRegistry::new();
    let allowed_roots = Arc::new(if config.allowed_roots.is_empty() {
        vec![workspace.clone()]
    } else {
        config
            .allowed_roots
            .iter()
            .map(|path| config::resolve_existing_path(&workspace, path))
            .collect::<Result<Vec<_>>>()?
    });

    if let Some(shell) = &config.shell {
        let sandbox = Arc::new(SandboxPolicy {
            allowed_programs: shell.allowed_programs.clone(),
            allowed_cwd: shell
                .allowed_cwd
                .iter()
                .map(|path| config::resolve_existing_path(&workspace, path))
                .collect::<Result<Vec<_>>>()?,
            timeout: std::time::Duration::from_secs(shell.timeout_secs),
            max_output_bytes: shell.max_output_bytes,
            env_allowlist: shell.env_allowlist.clone(),
        });
        register_builtins_with_shell(&mut registry, allowed_roots, sandbox);
    } else {
        register_builtins(&mut registry, allowed_roots);
    }

    let mcp_configs = config
        .mcp
        .iter()
        .map(|server| McpServerConfig {
            name: server.name.clone(),
            command: server.command.clone(),
            args: server.args.clone(),
            env: server
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        })
        .collect::<Vec<_>>();
    let _bridge = McpBridge::register_with(mcp_configs, &mut registry)
        .await
        .context("failed to register MCP servers")?;

    let registry = Arc::new(registry);
    let cache: Arc<dyn Cache + Send + Sync> =
        Arc::new(SqliteCache::new(&cache_path).context("failed to open sqlite cache")?);
    let rollout: Arc<dyn RolloutWriter> = Arc::new(NullRolloutWriter);
    let output = resume_from_rollout(options.rollout, registry, cache, rollout).await?;
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
