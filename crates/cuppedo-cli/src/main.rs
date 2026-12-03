#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use cuppedo_types::CuppedoError;

#[derive(Debug, Parser)]
#[command(
    name = "cuppedo-cli",
    version,
    about = "Cuppedo native e-commerce administration CLI"
)]
struct Cli {
    /// Override database connection URL (defaults to MIGRATOR_DATABASE_URL then DATABASE_URL).
    #[arg(long, global = true)]
    database_url: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Apply all pending PostgreSQL 18+ core migrations (requires `cuppedo_migrator` role).
    Migrate,
    /// Idempotently seed baseline reference data (FR/EU countries, currencies, default legal entity, channel, store, root category, VAT rules, attribute set, customer groups).
    Seed,
    /// Demo store commands.
    Demo {
        #[command(subcommand)]
        command: DemoCommands,
    },
    /// OpenAPI 3.1 contract commands.
    Openapi {
        #[command(subcommand)]
        command: OpenapiCommands,
    },
}

#[derive(Debug, Subcommand)]
enum DemoCommands {
    /// Install Cuppedo demo store fixtures (strictly refuses any non-empty database).
    Install,
}

#[derive(Debug, Subcommand)]
enum OpenapiCommands {
    /// Export the compiled OpenAPI 3.1 specification as JSON.
    Export {
        /// Destination file path (use `-` to print to stdout).
        #[arg(short, long, default_value = "openapi.json")]
        output: PathBuf,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<(), CuppedoError> {
    match cli.command {
        Commands::Migrate => {
            let db_url = resolve_database_url(cli.database_url, true)?;
            let pool = cuppedo_core::connect_pool(&db_url, 4).await?;
            cuppedo_core::run_migrations(&pool).await?;
            println!("Migrations applied cleanly to `_sqlx_migrations_core`.");
            Ok(())
        }
        Commands::Seed => {
            let db_url = resolve_database_url(cli.database_url, false)?;
            let pool = cuppedo_core::connect_pool(&db_url, 4).await?;
            let summary = cuppedo_core::seed_baseline(&pool).await?;
            let rendered =
                serde_json::to_string_pretty(&summary).map_err(|err| CuppedoError::Internal {
                    message: format!("failed to serialize seed summary: {err}"),
                })?;
            println!("{rendered}");
            Ok(())
        }
        Commands::Demo {
            command: DemoCommands::Install,
        } => {
            let db_url = resolve_database_url(cli.database_url, false)?;
            let pool = cuppedo_core::connect_pool(&db_url, 4).await?;
            let report = cuppedo_core::install_demo_data(&pool).await?;
            let rendered =
                serde_json::to_string_pretty(&report).map_err(|err| CuppedoError::Internal {
                    message: format!("failed to serialize demo report: {err}"),
                })?;
            println!("{rendered}");
            Ok(())
        }
        Commands::Openapi {
            command: OpenapiCommands::Export { output },
        } => {
            let spec = cuppedo_api::openapi_json()?;
            if output.as_os_str() == "-" {
                println!("{spec}");
            } else {
                std::fs::write(&output, format!("{spec}\n")).map_err(|err| {
                    CuppedoError::Internal {
                        message: format!("failed to write {}: {err}", output.display()),
                    }
                })?;
                println!("OpenAPI 3.1 contract written to {}", output.display());
            }
            Ok(())
        }
    }
}

fn resolve_database_url(
    override_url: Option<String>,
    prefer_migrator: bool,
) -> Result<String, CuppedoError> {
    if let Some(url) = override_url {
        return Ok(url);
    }

    let order: &[&str] = if prefer_migrator {
        &["MIGRATOR_DATABASE_URL", "DATABASE_URL"]
    } else {
        &["DATABASE_URL", "MIGRATOR_DATABASE_URL"]
    };

    for var in order {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            return Ok(val);
        }
    }

    Err(CuppedoError::Validation {
        code: "missing_database_url".to_owned(),
        message: "set --database-url, MIGRATOR_DATABASE_URL, or DATABASE_URL".to_owned(),
        fields: Default::default(),
    })
}
