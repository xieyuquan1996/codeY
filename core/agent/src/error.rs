use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("missing ANTHROPIC_API_KEY env var")]
    MissingApiKey,
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Anthropic API error (status {status}): {body}")]
    Api { status: u16, body: String },
    #[error("response did not contain a plan tool_use: {0}")]
    NoPlanToolUse(String),
    #[error("plan parse error: {0}")]
    PlanParse(#[from] serde_json::Error),
    #[error("compile error: {0}")]
    Compile(String),
    #[error("execution error: {0}")]
    Exec(String),
    #[error("maximum agent iterations reached")]
    MaxIterationsReached,
    #[error("protocol violation: {0}")]
    ProtocolViolation(String),
}
