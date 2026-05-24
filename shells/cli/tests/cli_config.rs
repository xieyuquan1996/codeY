#[path = "../src/config.rs"]
mod config;

use std::fs;
use std::path::PathBuf;

use config::{
    CliConfig, ensure_parent_dir, resolve_cache_path, resolve_existing_path, resolve_workspace,
};

#[test]
fn load_from_path_parses_config_and_interpolates_mcp_env() {
    let dir = tempfile::tempdir().expect("tempdir should be created");
    let path = dir.path().join("codey.toml");
    fs::write(
        &path,
        r#"
allowed_roots = ["./", "/tmp/codey-scratch"]

[shell]
allowed_programs = ["/bin/echo", "/usr/bin/cat"]
allowed_cwd      = ["./"]
timeout_secs     = 30
max_output_bytes = 1048576
env_allowlist    = ["PATH", "HOME", "LANG"]

[[mcp]]
name    = "github"
command = "github-mcp-server"
args    = ["--stdio"]
env     = { GITHUB_TOKEN = "${env:PATH}", LITERAL = "value" }

[api]
model = "claude-opus-4-7"
"#,
    )
    .expect("sample config should be written");

    let loaded = CliConfig::load_from_path(&path).expect("config should parse");

    assert_eq!(loaded.allowed_roots.len(), 2);
    let shell = loaded.shell.expect("shell config should be present");
    assert_eq!(
        shell.allowed_programs[0],
        std::path::PathBuf::from("/bin/echo")
    );
    assert_eq!(shell.allowed_cwd[0], std::path::PathBuf::from("./"));
    assert_eq!(shell.timeout_secs, 30);
    assert_eq!(shell.max_output_bytes, 1_048_576);
    assert_eq!(
        shell.env_allowlist,
        vec!["PATH".to_string(), "HOME".to_string(), "LANG".to_string()]
    );

    assert_eq!(loaded.mcp.len(), 1);
    assert_eq!(loaded.mcp[0].name, "github");
    assert_eq!(loaded.mcp[0].command, "github-mcp-server");
    assert_eq!(loaded.mcp[0].args, vec!["--stdio".to_string()]);
    assert_eq!(
        loaded.mcp[0].env.get("GITHUB_TOKEN"),
        Some(&std::env::var("PATH").expect("PATH should exist"))
    );
    assert_eq!(loaded.mcp[0].env.get("LITERAL"), Some(&"value".to_string()));
    assert_eq!(loaded.api.model, "claude-opus-4-7");
}

#[test]
fn defaults_and_path_helpers_use_workspace_conventions() {
    let dir = tempfile::tempdir().expect("tempdir should be created");
    let workspace = dir.path().canonicalize().expect("workspace should exist");

    let defaulted =
        CliConfig::load_or_default(&workspace, None).expect("missing config should default");
    assert_eq!(defaulted.allowed_roots, vec![workspace.clone()]);
    assert!(defaulted.shell.is_none());
    assert!(defaulted.mcp.is_empty());

    assert_eq!(
        resolve_existing_path(&workspace, std::path::Path::new("./"))
            .expect("workspace-relative path should resolve"),
        workspace
    );
    assert_eq!(
        resolve_workspace(Some(dir.path().to_path_buf())).expect("workspace should resolve"),
        workspace
    );

    let cache_path = resolve_cache_path(&workspace, None);
    assert_eq!(cache_path, workspace.join(".codey/cache.db"));
    ensure_parent_dir(&cache_path).expect("cache parent should be created");
    assert!(workspace.join(".codey").is_dir());

    let explicit_cache = resolve_cache_path(&workspace, Some(PathBuf::from("custom/cache.db")));
    assert_eq!(explicit_cache, workspace.join("custom/cache.db"));
}
