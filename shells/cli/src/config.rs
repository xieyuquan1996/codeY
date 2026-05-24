use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;

const DEFAULT_MODEL: &str = "claude-opus-4-7";

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CliConfig {
    #[serde(default)]
    pub allowed_roots: Vec<PathBuf>,
    #[serde(default)]
    pub shell: Option<ShellConfig>,
    #[serde(default)]
    pub mcp: Vec<McpConfig>,
    #[serde(default)]
    pub api: ApiConfig,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ShellConfig {
    pub allowed_programs: Vec<PathBuf>,
    pub allowed_cwd: Vec<PathBuf>,
    pub timeout_secs: u64,
    pub max_output_bytes: usize,
    pub env_allowlist: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct McpConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ApiConfig {
    pub model: String,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            model: DEFAULT_MODEL.to_string(),
        }
    }
}

impl CliConfig {
    pub fn load_or_default(workspace: &Path, config_path: Option<&Path>) -> Result<Self> {
        if let Some(path) = config_path {
            return Self::load_from_path(path);
        }

        let workspace_config = workspace.join(".codey/config.toml");
        if workspace_config.exists() {
            return Self::load_from_path(&workspace_config);
        }

        if let Some(home) = std::env::var_os("HOME") {
            let home_config = PathBuf::from(home).join(".codey/config.toml");
            if home_config.exists() {
                return Self::load_from_path(&home_config);
            }
        }

        Ok(Self::default_for_workspace(workspace))
    }

    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let contents = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read config {}", path.display()))?;
        let mut config: Self = toml::from_str(&contents)
            .with_context(|| format!("failed to parse config {}", path.display()))?;
        config.interpolate_mcp_env()?;
        Ok(config)
    }

    pub fn default_for_workspace(workspace: &Path) -> Self {
        Self {
            allowed_roots: vec![workspace.to_path_buf()],
            shell: None,
            mcp: Vec::new(),
            api: ApiConfig::default(),
        }
    }

    fn interpolate_mcp_env(&mut self) -> Result<()> {
        for server in &mut self.mcp {
            for value in server.env.values_mut() {
                if let Some(name) = parse_env_template(value) {
                    *value = std::env::var(name)
                        .with_context(|| format!("missing environment variable {name}"))?;
                }
            }
        }
        Ok(())
    }
}

fn parse_env_template(value: &str) -> Option<&str> {
    let name = value
        .strip_prefix("${env:")
        .and_then(|rest| rest.strip_suffix('}'))?;
    is_valid_env_name(name).then_some(name)
}

fn is_valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first == '_' || first.is_ascii_uppercase()) {
        return false;
    }
    chars.all(|ch| ch == '_' || ch.is_ascii_uppercase() || ch.is_ascii_digit())
}

pub fn resolve_existing_path(workspace: &Path, path: &Path) -> Result<PathBuf> {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        workspace.join(path)
    };
    joined
        .canonicalize()
        .with_context(|| format!("failed to canonicalize {}", joined.display()))
}

pub fn resolve_workspace(workspace: Option<PathBuf>) -> Result<PathBuf> {
    let raw = match workspace {
        Some(path) => path,
        None => std::env::current_dir().context("failed to read current directory")?,
    };
    raw.canonicalize()
        .with_context(|| format!("failed to canonicalize workspace {}", raw.display()))
}

pub fn resolve_cache_path(workspace: &Path, cache: Option<PathBuf>) -> PathBuf {
    match cache {
        Some(path) if path.is_absolute() => path,
        Some(path) => workspace.join(path),
        None => workspace.join(".codey/cache.db"),
    }
}

pub fn ensure_parent_dir(path: &Path) -> Result<()> {
    let Some(parent) = path.parent() else {
        return Err(anyhow!("path has no parent: {}", path.display()));
    };
    std::fs::create_dir_all(parent)
        .with_context(|| format!("failed to create directory {}", parent.display()))
}
