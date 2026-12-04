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

fn load_bank_transfer_provider(demo_mode: bool) -> Result<Arc<BankTransferProvider>, CuppedoError> {
    let provider = build_bank_transfer_provider(demo_mode, |key| std::env::var(key).ok())?;
    if demo_mode && std::env::var("CUPPEDO_BANK_TRANSFER_IBAN").is_err() {
        tracing::warn!(
            "CUPPEDO_DEMO_MODE=true without explicit bank transfer env vars: using synthetic demo IBAN/BIC"
        );
    }
    Ok(Arc::new(provider))
}

fn build_bank_transfer_provider<F>(
    demo_mode: bool,
    get_env: F,
) -> Result<BankTransferProvider, CuppedoError>
where
    F: Fn(&str) -> Option<String>,
{
    let mut cfg = if demo_mode {
        BankTransferConfig::demo_defaults()
    } else {
        BankTransferConfig::unconfigured()
    };

    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_ENABLED")
        && !v.trim().is_empty()
    {
        cfg.enabled = matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes");
    }
    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_ACCOUNT_HOLDER")
        && !v.trim().is_empty()
    {
        cfg.account_holder = v;
    }
    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_BANK_NAME")
        && !v.trim().is_empty()
    {
        cfg.bank_name = v;
    }
    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_IBAN")
        && !v.trim().is_empty()
    {
        cfg.iban = v;
    }
    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_BIC")
        && !v.trim().is_empty()
    {
        cfg.bic = v;
    }
    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_EXPIRATION_DAYS")
        && let Ok(days) = v.trim().parse::<i64>()
    {
        cfg.expiration_days = days;
    }
    if let Some(v) = get_env("CUPPEDO_BANK_TRANSFER_INSTRUCTIONS")
        && !v.trim().is_empty()
    {
        cfg.instructions_i18n = v;
    }

    BankTransferProvider::new(cfg)
}

fn parse_admin_bind_addr(raw: &str) -> Result<SocketAddr, CuppedoError> {
    let addr: SocketAddr = raw.parse().map_err(|err| CuppedoError::Validation {
        code: "invalid_admin_bind_addr".to_owned(),
        message: format!("invalid CUPPEDO_ADMIN_BIND_ADDR '{raw}': {err}"),
        fields: Default::default(),
    })?;
    if !addr.ip().is_loopback() {
        return Err(CuppedoError::Validation {
            code: "admin_bind_addr_not_loopback".to_owned(),
            message: format!(
                "CUPPEDO_ADMIN_BIND_ADDR ('{addr}') must bind to a loopback interface (127.0.0.1 or ::1) in Sprint 1"
            ),
            fields: Default::default(),
        });
    }
    Ok(addr)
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

    let admin_bind_raw =
        std::env::var("CUPPEDO_ADMIN_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8081".to_owned());
    let admin_bind_addr = parse_admin_bind_addr(&admin_bind_raw)?;

    if admin_bind_addr == bind_addr {
        return Err(CuppedoError::Validation {
            code: "duplicate_bind_addr".to_owned(),
            message: format!(
                "CUPPEDO_ADMIN_BIND_ADDR ({admin_bind_addr}) must differ from CUPPEDO_BIND_ADDR ({bind_addr})"
            ),
            fields: Default::default(),
        });
    }

    let demo_mode = std::env::var("CUPPEDO_DEMO_MODE")
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);

    let bank_transfer = load_bank_transfer_provider(demo_mode)?;
    let pool = cuppedo_core::connect_pool(&database_url, 16).await?;
    let state = AppState::with_payment_provider(pool, demo_mode, bank_transfer);

    let storefront_app = cuppedo_api::build_storefront_router(state.clone());
    let admin_app = cuppedo_api::build_admin_router(state);

    let storefront_listener =
        TcpListener::bind(bind_addr)
            .await
            .map_err(|err| CuppedoError::Internal {
                message: format!("failed to bind storefront {bind_addr}: {err}"),
            })?;
    let admin_listener =
        TcpListener::bind(admin_bind_addr)
            .await
            .map_err(|err| CuppedoError::Internal {
                message: format!("failed to bind admin {admin_bind_addr}: {err}"),
            })?;

    tracing::info!(
        storefront_addr = %bind_addr,
        admin_addr = %admin_bind_addr,
        demo_mode,
        "cuppedo-server listening with isolated Storefront and loopback-only Admin listeners"
    );

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    let mut storefront_rx = shutdown_rx.clone();
    let mut admin_rx = shutdown_rx;

    let storefront_srv = async move {
        axum::serve(
            storefront_listener,
            storefront_app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            let _ = storefront_rx.wait_for(|v| *v).await;
        })
        .await
        .map_err(|err| CuppedoError::Internal {
            message: format!("storefront server error: {err}"),
        })
    };

    let admin_srv = async move {
        axum::serve(
            admin_listener,
            admin_app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            let _ = admin_rx.wait_for(|v| *v).await;
        })
        .await
        .map_err(|err| CuppedoError::Internal {
            message: format!("admin server error: {err}"),
        })
    };

    tokio::try_join!(storefront_srv, admin_srv)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_demo_server_refuses_unconfigured_enabled_bank_transfer() {
        let err = build_bank_transfer_provider(false, |_| None).unwrap_err();
        match err {
            CuppedoError::Validation { code, .. } => {
                assert_eq!(code, "invalid_bank_transfer_config");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
    }

    #[test]
    fn non_demo_server_allows_explicitly_disabled_bank_transfer() {
        let provider = build_bank_transfer_provider(false, |key| match key {
            "CUPPEDO_BANK_TRANSFER_ENABLED" => Some("false".to_owned()),
            _ => None,
        })
        .expect("disabled bank transfer should pass config validation");
        assert!(!provider.config().enabled);
    }

    #[test]
    fn demo_mode_provides_synthetic_demo_bank_transfer_defaults() {
        let provider = build_bank_transfer_provider(true, |_| None)
            .expect("demo mode should supply synthetic bank transfer defaults");
        assert!(provider.config().enabled);
        assert_eq!(provider.config().bic, "CUPPFR00XXX");
    }

    #[test]
    fn admin_bind_addr_strictly_requires_loopback() {
        assert!(parse_admin_bind_addr("127.0.0.1:8081").is_ok());
        assert!(parse_admin_bind_addr("[::1]:8081").is_ok());

        let err = parse_admin_bind_addr("0.0.0.0:8081").unwrap_err();
        match err {
            CuppedoError::Validation { code, .. } => {
                assert_eq!(code, "admin_bind_addr_not_loopback");
            }
            other => panic!("expected admin_bind_addr_not_loopback, got {other:?}"),
        }
    }
}
