#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use cuppedo_core::{CreateAdminInput, create_admin_user};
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
    /// Admin account management commands.
    Admin {
        #[command(subcommand)]
        command: AdminCommands,
    },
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
enum AdminCommands {
    /// Create a new Admin account with Argon2id password hashing.
    Create {
        /// Admin email address (case-insensitive unique).
        #[arg(long)]
        email: String,
        /// Admin first name.
        #[arg(long, default_value = "Admin")]
        first_name: String,
        /// Admin last name.
        #[arg(long, default_value = "Cuppedo")]
        last_name: String,
        /// Admin role code (`super_admin`, `admin`, or `operator`).
        #[arg(long, default_value = "super_admin")]
        role: String,
        /// Plaintext password (prefer `--password-env` or interactive stdin in shared environments).
        #[arg(long)]
        password: Option<String>,
        /// Name of an environment variable containing the Admin password (recommended for CI/scripts).
        #[arg(long)]
        password_env: Option<String>,
        /// Exit cleanly with code 0 if an Admin with the same email already exists (idempotent scripting).
        #[arg(long, default_value_t = false)]
        if_not_exists: bool,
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
        Commands::Admin {
            command:
                AdminCommands::Create {
                    email,
                    first_name,
                    last_name,
                    role,
                    password,
                    password_env,
                    if_not_exists,
                },
        } => {
            let resolved_password = resolve_admin_password(password, password_env)?;
            let db_url = resolve_database_url(cli.database_url, false)?;
            let pool = cuppedo_core::connect_pool(&db_url, 4).await?;
            let input = CreateAdminInput {
                email: email.clone(),
                password: resolved_password,
                first_name,
                last_name,
                role_code: role,
            };
            match create_admin_user(&pool, &input).await {
                Ok(admin) => {
                    let rendered = serde_json::to_string_pretty(&admin).map_err(|err| {
                        CuppedoError::Internal {
                            message: format!("failed to serialize admin user: {err}"),
                        }
                    })?;
                    println!("{rendered}");
                    Ok(())
                }
                Err(CuppedoError::Conflict { ref code, .. })
                    if if_not_exists && code == "admin_email_already_exists" =>
                {
                    println!("Admin user '{email}' already exists (--if-not-exists); skipping.");
                    Ok(())
                }
                Err(err) => Err(err),
            }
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

fn resolve_admin_password(
    password_flag: Option<String>,
    password_env: Option<String>,
) -> Result<String, CuppedoError> {
    if let Some(pw) = password_flag {
        return Ok(pw);
    }
    if let Some(env_name) = password_env {
        return std::env::var(&env_name).map_err(|_| CuppedoError::Validation {
            code: "missing_password_env".to_owned(),
            message: format!("environment variable '{env_name}' is not set"),
            fields: BTreeMap::new(),
        });
    }
    if let Ok(pw) = std::env::var("CUPPEDO_ADMIN_PASSWORD")
        && !pw.is_empty()
    {
        return Ok(pw);
    }

    eprint!("Admin password (min 12 chars): ");
    let _ = io::stderr().flush();
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|err| CuppedoError::Internal {
            message: format!("failed to read admin password from stdin: {err}"),
        })?;
    let trimmed = line.trim_end_matches(['\r', '\n']).to_owned();
    if trimmed.is_empty() {
        return Err(CuppedoError::Validation {
            code: "missing_password".to_owned(),
            message: "admin password must be supplied via --password, --password-env, CUPPEDO_ADMIN_PASSWORD, or stdin".to_owned(),
            fields: BTreeMap::new(),
        });
    }
    Ok(trimmed)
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
