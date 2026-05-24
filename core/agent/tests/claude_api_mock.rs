use codey_agent::{AgentError, Client, ContentBlock, Message, MessagesRequest};
use serde_json::json;
use std::net::TcpListener;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn send_parses_text_response() {
    let Some(server) = start_mock_server_or_skip().await else {
        return;
    };
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "x",
            "model": "y",
            "role": "assistant",
            "content": [{ "type": "text", "text": "hi" }],
            "stop_reason": "end_turn",
            "stop_sequence": null
        })))
        .mount(&server)
        .await;
    let client = Client::new("test-key").with_base_url(server.uri());

    let response = client.send(&minimal_request()).await.unwrap();

    assert_eq!(response.id, "x");
    assert_eq!(response.model, "y");
    assert_eq!(response.role, "assistant");
    assert!(matches!(
        response.content.first(),
        Some(ContentBlock::Text { text }) if text == "hi"
    ));
}

#[tokio::test]
async fn send_parses_tool_use_response() {
    let Some(server) = start_mock_server_or_skip().await else {
        return;
    };
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "x",
            "model": "y",
            "role": "assistant",
            "content": [{
                "type": "tool_use",
                "id": "toolu_1",
                "name": "submit_plan",
                "input": { "version": "1.0", "nodes": [], "output": { "lit": null } }
            }],
            "stop_reason": "tool_use",
            "stop_sequence": null
        })))
        .mount(&server)
        .await;
    let client = Client::new("test-key").with_base_url(server.uri());

    let response = client.send(&minimal_request()).await.unwrap();

    assert_eq!(
        response.find_tool_use("submit_plan"),
        Some(&json!({ "version": "1.0", "nodes": [], "output": { "lit": null } }))
    );
    assert_eq!(response.find_tool_use("other"), None);
}

#[tokio::test]
async fn send_propagates_non_2xx_status_as_api_error() {
    let Some(server) = start_mock_server_or_skip().await else {
        return;
    };
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_string("bad request"))
        .mount(&server)
        .await;
    let client = Client::new("test-key").with_base_url(server.uri());

    let err = client.send(&minimal_request()).await.unwrap_err();

    match err {
        AgentError::Api { status, body } => {
            assert_eq!(status, 400);
            assert_eq!(body, "bad request");
        }
        other => panic!("expected AgentError::Api, got {other:?}"),
    }
}

fn minimal_request() -> MessagesRequest {
    MessagesRequest {
        model: "claude-opus-4-7".into(),
        max_tokens: 128,
        system: None,
        messages: vec![Message {
            role: "user".into(),
            content: json!("hello"),
        }],
        tools: vec![],
    }
}

async fn start_mock_server_or_skip() -> Option<MockServer> {
    if TcpListener::bind(("127.0.0.1", 0)).is_err() {
        eprintln!("skipping mock HTTP test: localhost listener unavailable");
        return None;
    }
    Some(MockServer::start().await)
}
