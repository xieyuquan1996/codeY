use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use codey_agent::{Client, Session, SessionOutcome};
use codey_runtime::builtins::register_builtins;
use codey_runtime::{InMemoryCache, ToolRegistry};
use serde_json::json;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

#[tokio::test]
async fn session_executes_submit_plan_and_returns_final_output() {
    let Some(server) = start_mock_server_or_skip().await else {
        return;
    };
    let calls = Arc::new(AtomicUsize::new(0));
    Mock::given(method("POST"))
        .respond_with(HappyPathResponses {
            calls: calls.clone(),
        })
        .mount(&server)
        .await;

    let mut session = Session::new(
        Client::new("test-key").with_base_url(server.uri()),
        registry(),
        Arc::new(InMemoryCache::new()),
    );

    let outcome = session.run("concat hi and world").await.unwrap();

    assert_eq!(
        outcome,
        SessionOutcome::PlanOutput {
            output: json!("hi world"),
            text: Some("Done.".into())
        }
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

fn registry() -> Arc<ToolRegistry> {
    let mut registry = ToolRegistry::new();
    register_builtins(&mut registry, Arc::new(Vec::<PathBuf>::new()));
    Arc::new(registry)
}

struct HappyPathResponses {
    calls: Arc<AtomicUsize>,
}

async fn start_mock_server_or_skip() -> Option<MockServer> {
    if TcpListener::bind(("127.0.0.1", 0)).is_err() {
        eprintln!("skipping mock HTTP test: localhost listener unavailable");
        return None;
    }
    Some(MockServer::start().await)
}

impl Respond for HappyPathResponses {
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
                        "nodes": [{
                            "id": "concat",
                            "tool": "text.concat",
                            "inputs": {
                                "first": { "lit": "hi " },
                                "second": { "lit": "world" }
                            }
                        }],
                        "output": { "ref": { "node": "concat", "path": "$.text" } }
                    }
                }],
                "stop_reason": "tool_use",
                "stop_sequence": null
            })),
            1 => ResponseTemplate::new(200).set_body_json(json!({
                "id": "msg_2",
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
