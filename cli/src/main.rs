//! API Client CLI — headless execution, diffing, and Git integration.
//!
//! Shares the same core crates as the desktop app. Designed for:
//! - CI/CD pipelines (run requests, check assertions, output JUnit)
//! - Git integration (merge driver, pre-commit hook)
//! - Developer workflow (diff, lint, inspect)
//!
//! Exit codes (per architecture.md):
//!   0 — All requests succeeded, all assertions passed
//!   1 — At least one assertion failed
//!   2 — At least one request failed (network, timeout, TLS)
//!   3 — Policy violation (execution blocked)
//!   4 — Configuration error (missing env, invalid file, decryption failure)
//!  10 — Internal error (bug)

mod commands;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "apiclient",
    version,
    about = "Git-native API client — CLI companion"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Verbose output (debug logging)
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Execute requests, folders, or chains
    Run(commands::run::RunArgs),

    /// Show semantic diff between current state and Git HEAD
    Diff(commands::diff::DiffArgs),

    /// Git merge driver (called by Git, not users)
    MergeDriver(commands::merge_driver::MergeDriverArgs),

    /// Validate collection structure and file consistency
    Lint(commands::lint::LintArgs),
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    // Initialize logging
    let filter = if cli.verbose {
        "apiclient=debug,info"
    } else {
        "apiclient=warn"
    };

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(filter)),
        )
        .with_target(false)
        .init();

    let exit_code = match cli.command {
        Commands::Run(args) => commands::run::execute(args).await,
        Commands::Diff(args) => commands::diff::execute(args).await,
        Commands::MergeDriver(args) => commands::merge_driver::execute(args),
        Commands::Lint(args) => commands::lint::execute(args),
    };

    std::process::exit(exit_code);
}
