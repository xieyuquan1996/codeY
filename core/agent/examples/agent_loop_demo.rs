use std::sync::Arc;

use codey_agent::{Client, Session};
use codey_runtime::ToolRegistry;
use codey_runtime::builtins::register_builtins;
use codey_runtime::cache::InMemoryCache;

mod anyhow {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = Client::from_env()?;
    let allowed_roots = Arc::new(vec![std::env::current_dir()?]);
    let mut registry = ToolRegistry::new();
    register_builtins(&mut registry, allowed_roots);

    let mut session = Session::new(client, Arc::new(registry), Arc::new(InMemoryCache::new()));
    let outcome = session
        .run("Read README.md and summarize in one sentence")
        .await?;

    println!("{outcome:?}");
    Ok(())
}
