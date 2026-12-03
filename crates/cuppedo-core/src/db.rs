use std::time::Duration;

use cuppedo_types::CuppedoError;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

/// Compile-time embedded core migrator configured via `crates/cuppedo-core/sqlx.toml`
/// (writes exclusively to `_sqlx_migrations_core`).
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Connect a PostgreSQL 18+ connection pool.
pub async fn connect_pool(
    database_url: &str,
    max_connections: u32,
) -> Result<PgPool, CuppedoError> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(|err| CuppedoError::ServiceUnavailable {
            message: format!("failed to connect to PostgreSQL: {err}"),
        })
}

/// Apply all pending core migrations to `_sqlx_migrations_core`.
///
/// Must be executed using the `cuppedo_migrator` database role.
pub async fn run_migrations(pool: &PgPool) -> Result<(), CuppedoError> {
    MIGRATOR
        .run(pool)
        .await
        .map_err(|err| CuppedoError::Internal {
            message: format!("database migration failed: {err}"),
        })
}

/// Lightweight PostgreSQL readiness probe used by `GET /health`.
pub async fn check_database_readiness(pool: &PgPool) -> Result<(), CuppedoError> {
    let ping: i32 = sqlx::query_scalar!("SELECT 1::int4 AS \"ping!\"")
        .fetch_one(pool)
        .await
        .map_err(|err| CuppedoError::ServiceUnavailable {
            message: format!("PostgreSQL readiness probe failed: {err}"),
        })?;

    if ping == 1 {
        Ok(())
    } else {
        Err(CuppedoError::ServiceUnavailable {
            message: "PostgreSQL readiness probe returned unexpected value".to_owned(),
        })
    }
}
