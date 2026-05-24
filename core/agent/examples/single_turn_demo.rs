use codey_agent::{Client, ContentBlock, Message, MessagesRequest, ToolDecl};
use codey_plan_ir::Plan;
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = match Client::from_env() {
        Ok(client) => client,
        Err(codey_agent::AgentError::MissingApiKey) => {
            println!("ANTHROPIC_API_KEY is not set; skipping real Claude smoke test.");
            return Ok(());
        }
        Err(err) => return Err(Box::new(err) as Box<dyn std::error::Error>),
    };

    let req = MessagesRequest {
        model: "claude-opus-4-7".into(),
        max_tokens: 1024,
        system: Some(
            "You are a planning assistant. Use the submit_plan tool to declare your plan.".into(),
        ),
        messages: vec![Message {
            role: "user".into(),
            content: json!("List the files in the current directory."),
        }],
        tools: vec![ToolDecl {
            name: "submit_plan".into(),
            description: "Submit a Plan-Graph that codeY can validate and execute.".into(),
            input_schema: serde_json::to_value(codey_plan_ir::schema::plan_json_schema())?,
        }],
    };

    let response = client.send(&req).await?;
    for block in &response.content {
        match block {
            ContentBlock::Text { text } => println!("text: {}", truncate(text, 120)),
            ContentBlock::ToolUse { id, name, input } => {
                println!(
                    "tool_use: id={id}, name={name}, input={}",
                    truncate(&input.to_string(), 120)
                );
            }
            ContentBlock::Thinking { .. } | ContentBlock::Unknown => {}
        }
    }

    if let Some(input) = response.find_tool_use("submit_plan") {
        let plan: Plan = serde_json::from_value(input.clone())?;
        println!("submit_plan nodes: {}", plan.nodes.len());
    } else {
        println!("submit_plan tool_use not found");
    }

    Ok(())
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let truncated = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{truncated}...")
    } else {
        truncated
    }
}
