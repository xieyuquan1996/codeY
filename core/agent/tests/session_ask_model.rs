use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use codey_agent::{Client, Session, SessionOutcome};
use codey_runtime::builtins::register_builtins;
use codey_runtime::{InMemoryCache, Tool, ToolError, ToolRegistry};
use serde_json::{Value as JsonValue, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

struct FailingTool {
    input_schema: JsonValue,
    output_schema: JsonValue,
}

impl FailingTool {
    fn new() -> Self {
        Self {
            input_schema: json!({ "type": "object" }),
            output_schema: json!({ "type": "object" }),
        }
    }
}

#[async_trait]
impl Tool for FailingTool {
    fn name(&self) -> &str {
        "failing.tool"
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
        true
    }

    async fn invoke(&self, _inputs: &JsonValue) -> Result<JsonValue, ToolError> {
        Err(ToolError::Other("boom".into()))
    }
}

#[tokio::test]
async fn session_refluxes_ask_model_with_partial_outputs() {
    let Some(server) = start_mock_server_or_skip().await else {
        return;
    };
    let calls = Arc::new(AtomicUsize::new(0));
    Mock::given(method("POST"))
        .respond_with(AskModelResponses {
            calls: calls.clone(),
        })
        .mount(&server)
        .await;

    let mut session = Session::new(
        Client::new("test-key").with_base_url(server.uri()),
        registry(),
        Arc::new(InMemoryCache::new()),
    );

    let outcome = session.run("recover from a failing tool").await.unwrap();

    assert_eq!(
        outcome,
        SessionOutcome::PlanOutput {
            output: json!("recovered"),
            text: Some("Done.".into())
        }
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    let second_body: JsonValue = serde_json::from_slice(&requests[1].body).unwrap();
    let messages = second_body["messages"].as_array().unwrap();
    assert!(messages.iter().any(has_ask_model_tool_result));
}

fn registry() -> Arc<ToolRegistry> {
    let mut registry = ToolRegistry::new();
    register_builtins(&mut registry, Arc::new(Vec::<PathBuf>::new()));
    registry.register(Arc::new(FailingTool::new()));
    Arc::new(registry)
}

fn has_ask_model_tool_result(message: &JsonValue) -> bool {
    message["role"] == "user"
        && message["content"]
            .as_array()
            .is_some_and(|blocks| blocks.iter().any(is_ask_model_tool_result))
}

fn is_ask_model_tool_result(block: &JsonValue) -> bool {
    block["type"] == "tool_result"
        && block["is_error"] == true
        && block["content"].as_array().is_some_and(|content| {
            content.iter().any(|item| {
                item["type"] == "text"
                    && item["text"].as_str().is_some_and(|text| {
                        text.contains("ask_model")
                            && text.contains("partial_outputs")
                            && text.contains("survivor")
                    })
            })
        })
}

struct AskModelResponses {
    calls: Arc<AtomicUsize>,
}

async fn start_mock_server_or_skip() -> Option<MockServer> {
    if TcpListener::bind(("127.0.0.1", 0)).is_err() {
        eprintln!("skipping mock HTTP test: localhost listener unavailable");
        return None;
    }
    Some(MockServer::start().await)
}

impl Respond for AskModelResponses {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        match call {
            0 => ResponseTemplate::new(200).set_body_json(json!({
                "id": "msg_1",
                "model": "claude-opus-4-7",
                "role": "assistant",
                "content": [{
                    "type": "tool_use",
                    "id": "tu_1",
                    "name": "submit_plan",
                    "input": {
                        "version": "1.0",
                        "nodes": [
                            {
                                "id": "failure",
                                "tool": "failing.tool",
                                "inputs": {},
                                "on_error": { "kind": "ask_model" }
                            },
                            {
                                "id": "survivor",
                                "tool": "text.concat",
                                "inputs": {
                                    "first": { "lit": "sur" },
                                    "second": { "lit": "vived" }
                                }
                            }
                        ],
                        "output": { "ref": { "node": "survivor", "path": "$.text" } }
                    }
                }],
                "stop_reason": "tool_use",
                "stop_sequence": null
            })),
            1 => ResponseTemplate::new(200).set_body_json(json!({
                "id": "msg_2",
                "model": "claude-opus-4-7",
                "role": "assistant",
                "content": [{
                    "type": "tool_use",
                    "id": "tu_2",
                    "name": "submit_plan",
                    "input": {
                        "version": "1.0",
                        "nodes": [{
                            "id": "concat",
                            "tool": "text.concat",
                            "inputs": {
                                "first": { "lit": "recov" },
                                "second": { "lit": "ered" }
                            }
                        }],
                        "output": { "ref": { "node": "concat", "path": "$.text" } }
                    }
                }],
                "stop_reason": "tool_use",
                "stop_sequence": null
            })),
            2 => ResponseTemplate::new(200).set_body_json(json!({
                "id": "msg_3",
                "model": "claude-opus-4-7",
                "role": "assistant",
                "content": [{ "type": "text", "text": "Done." }],
                "stop_reason": "end_turn",
                "stop_sequence": null
            })),
            _ => ResponseTemplate::new(500).set_body_string("unexpected request"),
        }
    }
}
