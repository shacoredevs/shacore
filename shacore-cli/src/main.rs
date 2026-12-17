//! shacore CLI entrypoint.
//!
//! Subcommands: `shacore app create`, `shacore dev`, `shacore run`,
//! `shacore build`, `shacore deploy`, `shacore sdk`, `shacore check`, `shacore auth`. This
//! binary is the local orchestration layer: it scaffolds new services,
//! drives Docker-based infra emulators, runs one or many service
//! binaries locally, invokes the compile-time macro/AST introspection
//! pipeline, and talks to `shacore-cloud` for deployment.
//!
//! See `CLI_DESIGN.md` at the workspace root for which commands are in
//! scope today and, deliberately, which Encore-CLI-inspired commands are
//! not — most need cloud/daemon infrastructure shacore doesn't have yet.
//!
//! Install with `cargo install shacore-cli`; the installed binary is
//! named `shacore` (see the `[[bin]]` section of this crate's
//! `Cargo.toml`).

/// Subcommand implementations: `app`, `dev`, `run`, `build`, `sdk`, `deploy`/`auth`.
mod commands;

/// OpenAPI/SDK generation, invoked by `shacore build` and `shacore sdk`.
mod generator;

/// TypeScript client generation from an OpenAPI document.
mod sdk_ts;

/// Local infrastructure emulation, invoked by `shacore dev`.
mod dev_server;

use clap::{Parser, Subcommand};

/// Top-level CLI argument parser, powered by `clap`'s derive API.
#[derive(Parser)]
#[command(
    name = "shacore",
    version,
    about = "The shacore Rust backend engine CLI"
)]
struct Cli {
    /// Which subcommand to run.
    #[command(subcommand)]
    command: Commands,
}

/// The set of top-level `shacore` subcommands.
#[derive(Subcommand)]
enum Commands {
    /// Commands to create and manage shacore apps/services
    App {
        #[command(subcommand)]
        command: AppCommands,
    },
    /// Bring up local infra (Postgres, Redis) declared for this workspace
    Dev,
    /// Build and run every service in the workspace, with prefixed logs
    Run,
    /// Build the application and generate an OpenAPI spec
    Build,
    /// Deploy to a configured cloud environment
    Deploy,
    /// Generate a typed client SDK from the service's OpenAPI spec
    Sdk {
        /// Target language (only `typescript` today).
        #[arg(short, long, default_value = "typescript")]
        lang: String,

        /// Output directory for the generated client.
        #[arg(short, long, default_value = "sdk")]
        out: std::path::PathBuf,

        /// Use an existing OpenAPI JSON file instead of building the
        /// service and introspecting it.
        #[arg(long)]
        spec: Option<std::path::PathBuf>,
    },
    /// Verify the app follows the layout rules of SHACORE_APP_STRUCTURE.md
    Check {
        /// Application root (defaults to the current directory).
        path: Option<std::path::PathBuf>,
    },
    /// Manage authentication with shacore cloud
    Auth,
}

/// `shacore app` subcommands. Only `create` is implemented today — see
/// `CLI_DESIGN.md` for why `clone`/`init`/`link` (Encore's other three)
/// all need `shacore-cloud` to actually exist first, and aren't stubbed
/// here rather than being present-but-nonfunctional.
#[derive(Subcommand)]
enum AppCommands {
    /// Create a new shacore app or add a new service to the current workspace
    Create {
        /// Name of the app (if creating a new workspace) or service (if
        /// run from inside an existing shacore workspace).
        name: String,

        /// Scaffold starter LLM assistant rules for a specific tool.
        /// One of ("cursor" or "claudecode").
        #[arg(short = 'r', long = "llm-rules")]
        llm_rules: Option<String>,
    },
}

/// CLI entrypoint: initialize logging via `shacore-core`'s shared
/// telemetry setup, parse arguments, and dispatch to the selected
/// subcommand's handler in [`commands`].
///
/// Async (via `#[tokio::main]`) specifically because `shacore run` needs
/// a runtime to manage several concurrent child processes and forward
/// Ctrl-C to all of them at once — every other subcommand is a quick,
/// one-shot synchronous operation and is called directly (not awaited)
/// even though `main` itself is async.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    shacore_core::telemetry::init("shacore-cli")?;
    let cli = Cli::parse();

    match cli.command {
        Commands::App { command } => match command {
            AppCommands::Create { name, llm_rules } => {
                commands::app::create(&name, llm_rules.as_deref())
            }
        },
        Commands::Dev => commands::dev::run(),
        Commands::Run => commands::run::run().await,
        Commands::Build => commands::build::run(),
        Commands::Deploy => commands::cloud::deploy(),
        Commands::Sdk { lang, out, spec } => commands::sdk::run(&lang, &out, spec.as_deref()),
        Commands::Check { path } => commands::check::run(path.as_deref()),
        Commands::Auth => commands::cloud::auth(),
    }
}
