use codey_runtime::Tool;
use codey_runtime::builtins::http_get::HttpGet;
use codey_runtime::error::ToolError;
use serde_json::json;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn http_get_returns_200_text_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("hello"))
        .mount(&server)
        .await;
    let tool = HttpGet::new();

    let output = tool.invoke(&json!({ "url": server.uri() })).await.unwrap();

    assert_eq!(output["status"], json!(200));
    assert_eq!(output["text"], json!("hello"));
    assert!(output["headers"].is_object());
}

#[tokio::test]
async fn http_get_returns_404_text_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404).set_body_string("missing"))
        .mount(&server)
        .await;
    let tool = HttpGet::new();

    let output = tool.invoke(&json!({ "url": server.uri() })).await.unwrap();

    assert_eq!(output["status"], json!(404));
    assert_eq!(output["text"], json!("missing"));
}

#[tokio::test]
async fn http_get_rejects_non_utf8_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0xff, 0xfe]))
        .mount(&server)
        .await;
    let tool = HttpGet::new();

    let err = tool
        .invoke(&json!({ "url": server.uri() }))
        .await
        .unwrap_err();

    match err {
        ToolError::InvalidInput(message) => assert_eq!(message, "response body is not utf-8"),
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}
