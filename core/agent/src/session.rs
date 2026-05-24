use std::sync::Arc;

use codey_plan_compiler::compile;
use codey_plan_ir::Plan;
use codey_runtime::{Cache, NullRolloutWriter, RolloutWriter, ToolRegistry};
use serde::Serialize;
use serde_json::Value as JsonValue;
use serde_json::json;

use crate::claude_api::{Client, ContentBlock, Message, MessagesRequest, MessagesResponse};
use crate::error::AgentError;
use crate::submit_plan_decl::submit_plan_decl;
use crate::system_prompt;

const DEFAULT_MODEL: &str = "claude-opus-4-7";
const DEFAULT_MAX_ITERATIONS: u32 = 10;

pub struct Session {
    client: Client,
    registry: Arc<ToolRegistry>,
    cache: Arc<dyn Cache + Send + Sync>,
    rollout: Option<Arc<dyn RolloutWriter>>,
    messages: Vec<Message>,
    model: String,
    max_iterations: u32,
    system: String,
}

impl Session {
    pub fn new(
        client: Client,
        registry: Arc<ToolRegistry>,
        cache: Arc<dyn Cache + Send + Sync>,
    ) -> Self {
        Self {
            client,
            registry,
            cache,
            rollout: None,
            messages: Vec::new(),
            model: DEFAULT_MODEL.into(),
            max_iterations: DEFAULT_MAX_ITERATIONS,
            system: String::new(),
        }
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    pub fn with_max_iterations(mut self, n: u32) -> Self {
        self.max_iterations = n;
        self
    }

    pub fn with_rollout(mut self, writer: Arc<dyn RolloutWriter>) -> Self {
        self.rollout = Some(writer);
        self
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub async fn run(&mut self, goal: &str) -> Result<SessionOutcome, AgentError> {
        self.system = system_prompt::build(goal, &self.registry);
        self.messages.push(Message {
            role: "user".into(),
            content: json!(goal),
        });

        let mut last_output = None;
        for _ in 0..self.max_iterations {
            let resp = self.client.send(&self.build_request()).await?;
            self.append_assistant(&resp)?;
            let text = extract_text(&resp);

            if let Some((tool_use_id, plan_json)) = find_submit_plan(&resp) {
                match self.execute_plan(plan_json).await {
                    PlanExecution::Success(output) => {
                        last_output = Some(output.clone());
                        self.append_tool_result(
                            tool_use_id,
                            &json!({ "status": "ok", "output": output }).to_string(),
                            false,
                        );
                    }
                    PlanExecution::Reflux { body } => {
                        self.append_tool_result(tool_use_id, &body, true);
                    }
                }
                continue;
            }

            if resp.stop_reason.as_deref() == Some("end_turn") {
                return Ok(match last_output {
                    Some(output) => SessionOutcome::PlanOutput { output, text },
                    None => SessionOutcome::TextOnly(text.unwrap_or_default()),
                });
            }

            return Err(AgentError::NoPlanToolUse(format!(
                "stop_reason={:?}",
                resp.stop_reason
            )));
        }

        Ok(SessionOutcome::MaxIterationsReached)
    }

    fn build_request(&self) -> MessagesRequest {
        MessagesRequest {
            model: self.model.clone(),
            max_tokens: 4096,
            system: Some(self.system.clone()),
            messages: self.messages.clone(),
            tools: vec![submit_plan_decl()],
        }
    }

    fn append_assistant(&mut self, resp: &MessagesResponse) -> Result<(), AgentError> {
        self.messages.push(Message {
            role: "assistant".into(),
            content: serde_json::to_value(&resp.content)?,
        });
        Ok(())
    }

    fn append_tool_result(&mut self, tool_use_id: String, body: &str, is_error: bool) {
        let mut block = json!({
            "type": "tool_result",
            "tool_use_id": tool_use_id,
            "content": [{ "type": "text", "text": body }]
        });
        if is_error {
            block["is_error"] = json!(true);
        }
        self.messages.push(Message {
            role: "user".into(),
            content: json!([block]),
        });
    }

    async fn execute_plan(&self, plan_json: JsonValue) -> PlanExecution {
        let plan = match serde_json::from_value::<Plan>(plan_json) {
            Ok(plan) => plan,
            Err(source) => {
                return PlanExecution::reflux("compile_error", source.to_string());
            }
        };
        let compiled = match compile(&plan, self.registry.as_ref()) {
            Ok(compiled) => compiled,
            Err(source) => {
                return PlanExecution::reflux("compile_error", source.to_string());
            }
        };
        let rollout = self
            .rollout
            .clone()
            .unwrap_or_else(|| Arc::new(NullRolloutWriter));
        match codey_runtime::execute_with_rollout(
            &compiled,
            self.registry.clone(),
            self.cache.clone(),
            rollout,
        )
        .await
        {
            Ok(output) => PlanExecution::Success(output),
            Err(codey_runtime::ExecError::AskModel {
                node,
                source,
                partial_outputs,
            }) => {
                let body = AskModelBody {
                    status: "ask_model",
                    failed_node: &node,
                    error: &source.to_string(),
                    partial_outputs,
                };
                PlanExecution::Reflux {
                    body: serde_json::to_string(&body)
                        .expect("ask_model tool result body should serialize"),
                }
            }
            Err(source) => PlanExecution::reflux("exec_error", format!("{source:#}")),
        }
    }
}

enum PlanExecution {
    Success(JsonValue),
    Reflux { body: String },
}

impl PlanExecution {
    fn reflux(status: &'static str, error: String) -> Self {
        PlanExecution::Reflux {
            body: json!({ "status": status, "error": error }).to_string(),
        }
    }
}

#[derive(Serialize)]
struct AskModelBody<'a> {
    status: &'a str,
    failed_node: &'a str,
    error: &'a str,
    partial_outputs: std::collections::HashMap<String, JsonValue>,
}

fn find_submit_plan(resp: &MessagesResponse) -> Option<(String, JsonValue)> {
    resp.content.iter().find_map(|block| match block {
        ContentBlock::ToolUse { id, name, input } if name == "submit_plan" => {
            Some((id.clone(), input.clone()))
        }
        _ => None,
    })
}

fn extract_text(resp: &MessagesResponse) -> Option<String> {
    let text = resp
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionOutcome {
    PlanOutput {
        output: JsonValue,
        text: Option<String>,
    },
    TextOnly(String),
    MaxIterationsReached,
}
