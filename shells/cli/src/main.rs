mod config;
mod resume;
mod run;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "codey", version, about = "codeY Plan-Graph agent CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run an agent loop for a goal.
    Run {
        /// Goal to send to the agent.
        goal: String,
        /// Working directory for filesystem tools.
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// SQLite cache path.
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Rollout output directory, or "none" to disable rollout.
        #[arg(long)]
        rollout_dir: Option<String>,
        /// Maximum agent loop iterations.
        #[arg(long, default_value_t = 10)]
        max_iterations: u32,
        /// Configuration file path.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Resume execution from a rollout JSONL file.
    Resume {
        /// Rollout JSONL file to resume.
        rollout: PathBuf,
        /// Working directory for filesystem tools.
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// SQLite cache path.
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Configuration file path.
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    match run_cli().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            if is_io_error(&error) {
                ExitCode::from(2)
            } else {
                ExitCode::from(1)
            }
        }
    }
}

async fn run_cli() -> Result<()> {
    match Cli::parse().command {
        Commands::Run {
            goal,
            workspace,
            cache,
            rollout_dir,
            max_iterations,
            config,
        } => {
            run::run(run::RunOptions {
                goal,
                workspace,
                cache,
                rollout_dir,
                max_iterations,
                config,
            })
            .await
        }
        Commands::Resume {
            rollout,
            workspace,
            cache,
            config,
        } => {
            resume::resume(resume::ResumeOptions {
                rollout,
                workspace,
                cache,
                config,
            })
            .await
        }
    }
}

fn is_io_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.is::<std::io::Error>())
}
