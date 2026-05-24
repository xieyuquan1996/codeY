#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use codey_runtime::builtins::shell_run::ShellRun;
use codey_runtime::{SandboxPolicy, Tool, ToolError};
use serde_json::{Value as JsonValue, json};

fn path_if_exists(path: &str) -> Option<PathBuf> {
    let path = PathBuf::from(path);
    path.exists().then_some(path)
}

fn required_path(path: &str) -> PathBuf {
    path_if_exists(path).unwrap_or_else(|| panic!("required test binary missing: {path}"))
}

fn policy(programs: Vec<PathBuf>, cwd: &Path) -> SandboxPolicy {
    SandboxPolicy {
        allowed_programs: programs,
        allowed_cwd: vec![cwd.to_path_buf()],
        timeout: Duration::from_secs(5),
        max_output_bytes: 1024 * 1024,
        env_allowlist: vec!["PATH".to_string()],
    }
}

async fn invoke(tool: &ShellRun, program: &Path, args: Vec<&str>, cwd: &Path) -> JsonValue {
    tool.invoke(&json!({
        "program": program.display().to_string(),
        "args": args,
        "cwd": cwd.display().to_string()
    }))
    .await
    .expect("shell.run should succeed")
}

#[tokio::test]
async fn runs_allowlisted_program_in_allowlisted_cwd() {
    let echo = required_path("/bin/echo");
    let cwd = PathBuf::from("/tmp");
    let tool = ShellRun::new(Arc::new(policy(vec![echo.clone()], &cwd)));

    let output = invoke(&tool, &echo, vec!["hello"], &cwd).await;

    assert_eq!(output["exit_code"], 0);
    assert_eq!(output["stdout"], "hello\n");
    assert_eq!(output["stderr"], "");
    assert_eq!(output["truncated"], false);
}

#[tokio::test]
async fn rejects_program_outside_allowlist() {
    let echo = required_path("/bin/echo");
    let cwd = PathBuf::from("/tmp");
    let tool = ShellRun::new(Arc::new(policy(Vec::new(), &cwd)));

    let err = tool
        .invoke(&json!({
            "program": echo.display().to_string(),
            "args": ["hello"],
            "cwd": cwd.display().to_string()
        }))
        .await
        .expect_err("shell.run should reject non-allowlisted program");

    assert!(
        matches!(err, ToolError::Other(message) if message.contains("program not in allowlist"))
    );
}

#[tokio::test]
async fn rejects_cwd_outside_allowlist() {
    let echo = required_path("/bin/echo");
    let allowed_cwd = PathBuf::from("/tmp");
    let rejected_cwd = PathBuf::from("/");
    let tool = ShellRun::new(Arc::new(policy(vec![echo.clone()], &allowed_cwd)));

    let err = tool
        .invoke(&json!({
            "program": echo.display().to_string(),
            "args": ["hello"],
            "cwd": rejected_cwd.display().to_string()
        }))
        .await
        .expect_err("shell.run should reject non-allowlisted cwd");

    assert!(matches!(err, ToolError::PathNotAllowed(_)));
}

#[tokio::test]
async fn times_out_long_running_program() {
    let sleep = required_path("/bin/sleep");
    let cwd = PathBuf::from("/tmp");
    let mut sandbox = policy(vec![sleep.clone()], &cwd);
    sandbox.timeout = Duration::from_millis(200);
    let tool = ShellRun::new(Arc::new(sandbox));

    let err = tool
        .invoke(&json!({
            "program": sleep.display().to_string(),
            "args": ["60"],
            "cwd": cwd.display().to_string()
        }))
        .await
        .expect_err("shell.run should time out");

    assert!(matches!(err, ToolError::Other(message) if message.contains("timeout")));
}

#[tokio::test]
async fn truncates_large_stdout() {
    let seq = required_path("/usr/bin/seq");
    let cwd = PathBuf::from("/tmp");
    let mut sandbox = policy(vec![seq.clone()], &cwd);
    sandbox.max_output_bytes = 1024;
    let tool = ShellRun::new(Arc::new(sandbox));

    let output = invoke(&tool, &seq, vec!["1", "100000"], &cwd).await;
    let stdout = output["stdout"].as_str().expect("stdout should be string");

    assert_eq!(output["exit_code"], 0);
    assert_eq!(output["truncated"], true);
    assert!(stdout.ends_with("...[truncated]"));
    assert!(stdout.len() <= 1024 + "...[truncated]".len());
}

#[tokio::test]
async fn allowlisted_environment_is_the_only_environment_visible_to_child() {
    let env = required_path("/usr/bin/env");
    let cwd = PathBuf::from("/tmp");
    let tool = ShellRun::new(Arc::new(policy(vec![env.clone()], &cwd)));

    unsafe {
        std::env::set_var("FOO", "bar");
    }
    let output = invoke(&tool, &env, Vec::new(), &cwd).await;
    let stdout = output["stdout"].as_str().expect("stdout should be string");

    assert!(!stdout.contains("FOO="));
    if std::env::var_os("PATH").is_some() {
        assert!(stdout.contains("PATH="));
    }
}
