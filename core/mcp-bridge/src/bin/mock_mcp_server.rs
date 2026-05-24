use serde_json::{Value as JsonValue, json};
use std::io::{self, BufRead, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }

        let message: JsonValue = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let id = message.get("id").cloned();
        let method = message
            .get("method")
            .and_then(JsonValue::as_str)
            .unwrap_or_default();

        if id.is_none() {
            continue;
        }

        if method == "shutdown" || method == "exit" {
            break;
        }

        let response = match method {
            "initialize" => ok_response(
                id,
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "mock", "version": "0.1" }
                }),
            ),
            "tools/list" => ok_response(
                id,
                json!({
                    "tools": [
                        {
                            "name": "echo",
                            "description": "echoes input",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "msg": { "type": "string" }
                                },
                                "required": ["msg"]
                            }
                        },
                        {
                            "name": "fail",
                            "description": "always errors",
                            "inputSchema": {
                                "type": "object",
                                "properties": {}
                            }
                        }
                    ]
                }),
            ),
            "tools/call" => handle_tool_call(id, message.get("params")),
            _ => error_response(id, -32601, "method not found"),
        };

        stdout.write_all(serde_json::to_string(&response)?.as_bytes())?;
        stdout.write_all(b"\n")?;
        stdout.flush()?;
    }

    Ok(())
}

fn handle_tool_call(id: Option<JsonValue>, params: Option<&JsonValue>) -> JsonValue {
    let name = params
        .and_then(|value| value.get("name"))
        .and_then(JsonValue::as_str)
        .unwrap_or_default();
    match name {
        "echo" => {
            let msg = params
                .and_then(|value| value.get("arguments"))
                .and_then(|value| value.get("msg"))
                .and_then(JsonValue::as_str)
                .unwrap_or_default();
            ok_response(
                id,
                json!({
                    "content": [{ "type": "text", "text": msg }],
                    "isError": false
                }),
            )
        }
        "fail" => ok_response(
            id,
            json!({
                "content": [{ "type": "text", "text": "boom" }],
                "isError": true
            }),
        ),
        _ => error_response(id, -32602, "unknown tool"),
    }
}

fn ok_response(id: Option<JsonValue>, result: JsonValue) -> JsonValue {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn error_response(id: Option<JsonValue>, code: i64, message: &str) -> JsonValue {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}
