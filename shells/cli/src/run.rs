use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use codey_agent::{Client, Session, SessionOutcome};
use codey_mcp_bridge::{McpBridge, McpServerConfig};
use codey_runtime::builtins::{register_builtins, register_builtins_with_shell};
use codey_runtime::{
    Cache, FileRolloutWriter, RolloutWriter, SandboxPolicy, SqliteCache, ToolRegistry,
};

use crate::config::{self, CliConfig};

pub struct RunOptions {
    pub goal: String,
    pub workspace: Option<PathBuf>,
    pub cache: Option<PathBuf>,
    pub rollout_dir: Option<String>,
    pub max_iterations: u32,
    pub config: Option<PathBuf>,
}

pub async fn run(options: RunOptions) -> Result<()> {
    let workspace = config::resolve_workspace(options.workspace)?;
    let config = CliConfig::load_or_default(&workspace, options.config.as_deref())?;
    let cache_path = config::resolve_cache_path(&workspace, options.cache);
    config::ensure_parent_dir(&cache_path)?;

    let mut registry = ToolRegistry::new();
    let allowed_roots = Arc::new(resolve_allowed_roots(&workspace, &config)?);
    if let Some(shell) = &config.shell {
        let sandbox = Arc::new(SandboxPolicy {
            allowed_programs: shell.allowed_programs.clone(),
            allowed_cwd: resolve_allowed_cwd(&workspace, &shell.allowed_cwd)?,
            timeout: Duration::from_secs(shell.timeout_secs),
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
    let rollout = rollout_writer(&workspace, options.rollout_dir.as_deref()).await?;
    let client = Client::from_env().context("failed to initialize Anthropic client")?;

    let mut session = Session::new(client, registry, cache)
        .with_model(config.api.model)
        .with_max_iterations(options.max_iterations);
    if let Some(writer) = rollout {
        session = session.with_rollout(writer);
    }

    let outcome = session.run(&options.goal).await?;
    print_outcome(outcome)
}

fn resolve_allowed_roots(workspace: &Path, config: &CliConfig) -> Result<Vec<PathBuf>> {
    if config.allowed_roots.is_empty() {
        return Ok(vec![workspace.to_path_buf()]);
    }
    config
        .allowed_roots
        .iter()
        .map(|path| config::resolve_existing_path(workspace, path))
        .collect()
}

fn resolve_allowed_cwd(workspace: &Path, paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    paths
        .iter()
        .map(|path| config::resolve_existing_path(workspace, path))
        .collect()
}

async fn rollout_writer(
    workspace: &Path,
    rollout_dir: Option<&str>,
) -> Result<Option<Arc<dyn RolloutWriter>>> {
    if rollout_dir == Some("none") {
        return Ok(None);
    }

    let dir = match rollout_dir {
        Some(dir) => PathBuf::from(dir),
        None => workspace.join(".codey/rollouts"),
    };
    let dir = if dir.is_absolute() {
        dir
    } else {
        workspace.join(dir)
    };
    tokio::fs::create_dir_all(&dir)
        .await
        .with_context(|| format!("failed to create rollout directory {}", dir.display()))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|source| anyhow!("system clock before unix epoch: {source}"))?
        .as_millis();
    let path = dir.join(format!("rollout-{now}.jsonl"));
    let writer = FileRolloutWriter::create(&path)
        .await
        .with_context(|| format!("failed to create rollout {}", path.display()))?;
    Ok(Some(Arc::new(writer)))
}

fn print_outcome(outcome: SessionOutcome) -> Result<()> {
    match outcome {
        SessionOutcome::PlanOutput { output, text } => {
            if let Some(text) = text {
                println!("{text}");
            }
            println!("{}", serde_json::to_string_pretty(&output)?);
        }
        SessionOutcome::TextOnly(text) => println!("{text}"),
        SessionOutcome::MaxIterationsReached => println!("max iterations reached"),
    }
    Ok(())
}
