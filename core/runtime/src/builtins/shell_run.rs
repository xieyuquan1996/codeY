use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use serde_json::{Value as JsonValue, json};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::error::ToolError;
use crate::sandbox::SandboxPolicy;
use crate::tool::Tool;

const TRUNCATED_SUFFIX: &[u8] = b"...[truncated]";

pub struct ShellRun {
    policy: Arc<SandboxPolicy>,
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl ShellRun {
    pub fn new(policy: Arc<SandboxPolicy>) -> Self {
        Self {
            policy,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "program": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "cwd": { "type": "string" }
                },
                "required": ["program", "args", "cwd"]
            }),
            output_schema: json!({
                "type": "object",
                "properties": {
                    "exit_code": { "type": "integer" },
                    "stdout": { "type": "string" },
                    "stderr": { "type": "string" },
                    "duration_ms": { "type": "integer" },
                    "truncated": { "type": "boolean" }
                },
                "required": ["exit_code", "stdout", "stderr", "duration_ms", "truncated"]
            }),
        }
    }
}

#[async_trait]
impl Tool for ShellRun {
    fn name(&self) -> &str {
        "shell.run"
    }

    fn version(&self) -> &str {
        "1.0.0"
    }

    fn input_schema(&self) -> &JsonValue {
        &self.input_schema
    }

    fn output_schema(&self) -> &JsonValue {
        &self.output_schema
    }

    fn is_pure(&self) -> bool {
        false
    }

    fn cache_ttl_secs(&self) -> Option<u64> {
        None
    }

    async fn invoke(&self, inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        let program = inputs
            .get("program")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("program must be a string".into()))?;
        let args = parse_args(inputs)?;
        let cwd = inputs
            .get("cwd")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| ToolError::InvalidInput("cwd must be a string".into()))?;

        let program = PathBuf::from(program);
        if !self
            .policy
            .allowed_programs
            .iter()
            .any(|allowed| allowed == &program)
        {
            return Err(ToolError::Other(format!(
                "shell.run: program not in allowlist: {}",
                program.display()
            )));
        }

        let cwd = PathBuf::from(cwd);
        if !self
            .policy
            .allowed_cwd
            .iter()
            .any(|allowed| allowed == &cwd)
        {
            return Err(ToolError::PathNotAllowed(cwd.display().to_string()));
        }

        let mut command = Command::new(&program);
        command
            .args(args)
            .current_dir(&cwd)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in &self.policy.env_allowlist {
            command.env(name, std::env::var_os(name).unwrap_or_default());
        }

        let started = Instant::now();
        let mut child = command
            .spawn()
            .map_err(|err| ToolError::Other(format!("shell.run spawn: {err}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ToolError::Other("shell.run: missing stdout pipe".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| ToolError::Other("shell.run: missing stderr pipe".into()))?;
        let stdout_task = tokio::spawn(read_capped(stdout, self.policy.max_output_bytes));
        let stderr_task = tokio::spawn(read_capped(stderr, self.policy.max_output_bytes));

        let status = tokio::select! {
            status = child.wait() => {
                status.map_err(|err| ToolError::Other(format!("shell.run wait: {err}")))?
            }
            _ = tokio::time::sleep(self.policy.timeout) => {
                let _ = child.kill().await;
                let _ = collect_reader(stdout_task).await;
                let _ = collect_reader(stderr_task).await;
                return Err(ToolError::Other(format!(
                    "shell.run: timeout after {}s",
                    self.policy.timeout.as_secs()
                )));
            }
        };

        let stdout = collect_reader(stdout_task).await?;
        let stderr = collect_reader(stderr_task).await?;
        let truncated = stdout.truncated || stderr.truncated;
        let stdout = String::from_utf8_lossy(&stdout.bytes).into_owned();
        let stderr = String::from_utf8_lossy(&stderr.bytes).into_owned();
        let duration_ms = started.elapsed().as_millis() as u64;

        Ok(json!({
            "exit_code": status.code().unwrap_or(-1),
            "stdout": stdout,
            "stderr": stderr,
            "duration_ms": duration_ms,
            "truncated": truncated
        }))
    }
}

fn parse_args(inputs: &JsonValue) -> Result<Vec<String>, ToolError> {
    let args = inputs
        .get("args")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| ToolError::InvalidInput("args must be an array".into()))?;
    args.iter()
        .map(|arg| {
            arg.as_str()
                .map(ToString::to_string)
                .ok_or_else(|| ToolError::InvalidInput("args items must be strings".into()))
        })
        .collect()
}

struct CappedOutput {
    bytes: Vec<u8>,
    truncated: bool,
}

async fn read_capped<R>(mut reader: R, max_output_bytes: usize) -> Result<CappedOutput, String>
where
    R: AsyncRead + Unpin,
{
    let mut bytes = Vec::new();
    let mut truncated = false;
    let mut buffer = [0_u8; 8192];

    loop {
        let read = reader
            .read(&mut buffer)
            .await
            .map_err(|err| format!("shell.run read: {err}"))?;
        if read == 0 {
            break;
        }

        let would_exceed_cap = bytes.len().saturating_add(read) > max_output_bytes;
        if bytes.len() < max_output_bytes {
            let remaining = max_output_bytes - bytes.len();
            let keep = read.min(remaining);
            bytes.extend_from_slice(&buffer[..keep]);
        }
        if would_exceed_cap {
            truncated = true;
        }
    }

    if truncated {
        bytes.extend_from_slice(TRUNCATED_SUFFIX);
    }

    Ok(CappedOutput { bytes, truncated })
}

async fn collect_reader(
    task: tokio::task::JoinHandle<Result<CappedOutput, String>>,
) -> Result<CappedOutput, ToolError> {
    task.await
        .map_err(|err| ToolError::Other(format!("shell.run reader task: {err}")))?
        .map_err(ToolError::Other)
}
