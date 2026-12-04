#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use cuppedo_api::AppState;
use cuppedo_payment_bank_transfer::{BankTransferConfig, BankTransferProvider};
use cuppedo_types::CuppedoError;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();
    init_tracing();

    match serve().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "cuppedo-server terminated with error");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,cuppedo=debug,tower_http=info"));
    let log_format = std::env::var("CUPPEDO_LOG_FORMAT").unwrap_or_else(|_| "json".to_owned());

    if log_format.eq_ignore_ascii_case("pretty") {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt()
            .json()
            .with_current_span(true)
            .with_span_list(false)
            .with_env_filter(filter)
            .init();
    }
}

fn load_bank_transfer_provider() -> Result<Arc<BankTransferProvider>, CuppedoError> {
    let mut cfg = BankTransferConfig::default();
    if let Ok(v) = std::env::var("CUPPEDO_BANK_TRANSFER_ACCOUNT_HOLDER")
        && !v.trim().is_empty()
    {
        cfg.account_holder = v;
    }
    if let Ok(v) = std::env::var("CUPPEDO_BANK_TRANSFER_BANK_NAME")
        && !v.trim().is_empty()
    {
        cfg.bank_name = v;
    }
    if let Ok(v) = std::env::var("CUPPEDO_BANK_TRANSFER_IBAN")
        && !v.trim().is_empty()
    {
        cfg.iban = v;
    }
    if let Ok(v) = std::env::var("CUPPEDO_BANK_TRANSFER_BIC")
        && !v.trim().is_empty()
    {
        cfg.bic = v;
    }
    if let Ok(v) = std::env::var("CUPPEDO_BANK_TRANSFER_EXPIRATION_DAYS")
        && let Ok(days) = v.trim().parse::<i64>()
    {
        cfg.expiration_days = days;
    }
    Ok(Arc::new(BankTransferProvider::new(cfg)?))
}

async fn serve() -> Result<(), CuppedoError> {
    let database_url = std::env::var("DATABASE_URL").map_err(|_| CuppedoError::Validation {
        code: "missing_database_url".to_owned(),
        message: "DATABASE_URL environment variable must be set".to_owned(),
        fields: Default::default(),
    })?;

    let bind_raw =
        std::env::var("CUPPEDO_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
    let bind_addr: SocketAddr = bind_raw.parse().map_err(|err| CuppedoError::Validation {
        code: "invalid_bind_addr".to_owned(),
        message: format!("invalid CUPPEDO_BIND_ADDR '{bind_raw}': {err}"),
        fields: Default::default(),
    })?;

    let demo_mode = std::env::var("CUPPEDO_DEMO_MODE")
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);

    let bank_transfer = load_bank_transfer_provider()?;
    let pool = cuppedo_core::connect_pool(&database_url, 16).await?;
    let state = AppState::with_payment_provider(pool, demo_mode, bank_transfer);
    let app = cuppedo_api::build_router(state);

    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|err| CuppedoError::Internal {
            message: format!("failed to bind {bind_addr}: {err}"),
        })?;

    tracing::info!(
        %bind_addr,
        demo_mode,
        "cuppedo-server listening (Sprint 1: /api/admin/v1 restricted to loopback peers)"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .map_err(|err| CuppedoError::Internal {
        message: format!("server error: {err}"),
    })?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            let _ = sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    tracing::info!("shutdown signal received, draining connections");
}
