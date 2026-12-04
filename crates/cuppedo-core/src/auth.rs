//! Admin authentication (`admin_users`), OWASP `Argon2id` password hashing,
//! brute-force lockout, and PostgreSQL-backed sessions (`sessions`).

use std::collections::BTreeMap;
use std::net::IpAddr;

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use cuppedo_types::CuppedoError;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::cart::{generate_opaque_token, hash_opaque_token};

/// Minimum password length enforced when creating Admin accounts.
pub const MIN_ADMIN_PASSWORD_LEN: usize = 12;

/// Maximum consecutive failed logins before temporary lockout triggers.
pub const MAX_FAILED_LOGIN_ATTEMPTS: i32 = 5;

/// Temporary lockout window after [`MAX_FAILED_LOGIN_ATTEMPTS`] failures.
pub const LOCKOUT_DURATION_MINUTES: i64 = 15;

/// Default Admin session TTL in hours.
pub const DEFAULT_ADMIN_SESSION_TTL_HOURS: i64 = 12;

/// Allowed Admin role codes in P0/P1.
pub const ALLOWED_ADMIN_ROLES: &[&str] = &["super_admin", "admin", "operator"];

/// Public representation of an authenticated Admin user (never includes `password_hash`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUserView {
    pub id: Uuid,
    pub email: String,
    pub first_name: String,
    pub last_name: String,
    pub role_code: String,
    pub is_active: bool,
    pub last_login_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

/// Authenticated Admin session context returned after verifying the `HttpOnly` session cookie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedAdminSession {
    pub session_id: Uuid,
    pub expires_at: OffsetDateTime,
    pub admin: AdminUserView,
}

/// Outcome returned by [`authenticate_admin`], containing the raw opaque session token
/// (to set in the `HttpOnly` cookie — never stored in plaintext in PostgreSQL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminLoginResult {
    pub session_token: String,
    pub session_id: Uuid,
    pub expires_at: OffsetDateTime,
    pub admin: AdminUserView,
}

/// Input payload for creating an Admin account (used by `cuppedo-cli admin create` and tests).
#[derive(Debug, Clone)]
pub struct CreateAdminInput {
    pub email: String,
    pub password: String,
    pub first_name: String,
    pub last_name: String,
    pub role_code: String,
}

fn argon2_hasher() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default())
}

/// Hash a plaintext password with `Argon2id` and a 128-bit CSPRNG salt.
pub fn hash_password(password: &str) -> Result<String, CuppedoError> {
    let mut salt_bytes = [0_u8; 16];
    rand::rng().fill_bytes(&mut salt_bytes);
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|err| CuppedoError::Internal {
        message: format!("failed to encode Argon2id salt: {err}"),
    })?;
    let hash = argon2_hasher()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|err| CuppedoError::Internal {
            message: format!("Argon2id password hashing failed: {err}"),
        })?;
    Ok(hash.to_string())
}

/// Verify a plaintext password against a stored `Argon2id` PHC string in constant time.
#[must_use]
pub fn verify_password(password: &str, phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    argon2_hasher()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Dummy PHC hash verified when an email is unknown so login response timing does not
/// reveal whether an Admin account exists.
const DUMMY_ARGON2ID_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// Create a new Admin user with validated email, role, and `Argon2id` password hash.
///
/// Enforces case-insensitive email uniqueness (`idx_admin_users_email_lower`).
pub async fn create_admin_user(
    pool: &PgPool,
    input: &CreateAdminInput,
) -> Result<AdminUserView, CuppedoError> {
    let email = input.email.trim();
    let first_name = input.first_name.trim();
    let last_name = input.last_name.trim();
    let role_code = input.role_code.trim();

    let mut fields = BTreeMap::new();
    if email.is_empty()
        || !email.contains('@')
        || email.starts_with('@')
        || email.ends_with('@')
        || email.chars().any(char::is_whitespace)
    {
        fields.insert(
            "email".to_owned(),
            vec!["must be a valid email address".to_owned()],
        );
    }
    if first_name.is_empty() {
        fields.insert(
            "first_name".to_owned(),
            vec!["must not be empty".to_owned()],
        );
    }
    if last_name.is_empty() {
        fields.insert("last_name".to_owned(), vec!["must not be empty".to_owned()]);
    }
    if !ALLOWED_ADMIN_ROLES.contains(&role_code) {
        fields.insert(
            "role_code".to_owned(),
            vec![format!(
                "must be one of: {}",
                ALLOWED_ADMIN_ROLES.join(", ")
            )],
        );
    }
    if input.password.chars().count() < MIN_ADMIN_PASSWORD_LEN {
        fields.insert(
            "password".to_owned(),
            vec![format!(
                "must be at least {MIN_ADMIN_PASSWORD_LEN} characters long"
            )],
        );
    }

    if !fields.is_empty() {
        return Err(CuppedoError::Validation {
            code: "validation_failed".to_owned(),
            message: "invalid admin user parameters".to_owned(),
            fields,
        });
    }

    let password_hash = hash_password(&input.password)?;

    let res = sqlx::query!(
        r#"
        INSERT INTO admin_users (email, password_hash, first_name, last_name, role_code)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, email, first_name, last_name, role_code, is_active, last_login_at, created_at
        "#,
        email,
        password_hash,
        first_name,
        last_name,
        role_code,
    )
    .fetch_one(pool)
    .await;

    match res {
        Ok(row) => Ok(AdminUserView {
            id: row.id,
            email: row.email,
            first_name: row.first_name,
            last_name: row.last_name,
            role_code: row.role_code,
            is_active: row.is_active,
            last_login_at: row.last_login_at,
            created_at: row.created_at,
        }),
        Err(sqlx::Error::Database(ref db_err_info))
            if db_err_info.code().as_deref() == Some("23505")
                && db_err_info.constraint() == Some("idx_admin_users_email_lower") =>
        {
            Err(CuppedoError::Conflict {
                code: "admin_email_already_exists".to_owned(),
                message: format!("an admin user with email '{email}' already exists"),
            })
        }
        Err(err) => Err(db_err(err)),
    }
}

/// Authenticate an Admin user by case-insensitive email and password, enforcing brute-force
/// lockout (`MAX_FAILED_LOGIN_ATTEMPTS`) and issuing a PostgreSQL-backed SHA-256 hashed session.
pub async fn authenticate_admin(
    pool: &PgPool,
    email: &str,
    password: &str,
    ip_address: Option<IpAddr>,
    user_agent: Option<&str>,
    session_ttl_hours: i64,
) -> Result<AdminLoginResult, CuppedoError> {
    let trimmed_email = email.trim();
    if trimmed_email.is_empty() || password.is_empty() {
        return Err(CuppedoError::Unauthorized {
            message: "invalid email or password".to_owned(),
        });
    }

    let mut tx = pool.begin().await.map_err(db_err)?;

    let user = sqlx::query!(
        r#"
        SELECT
            id,
            email,
            password_hash,
            first_name,
            last_name,
            role_code,
            is_active,
            failed_login_attempts,
            locked_until,
            last_login_at,
            created_at,
            now() AS "db_now!"
        FROM admin_users
        WHERE LOWER(email) = LOWER($1)
        FOR UPDATE
        "#,
        trimmed_email,
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;

    let Some(user) = user else {
        tx.rollback().await.map_err(db_err)?;
        // Equalize timing for non-existent emails.
        let _ = verify_password(password, DUMMY_ARGON2ID_HASH);
        return Err(CuppedoError::Unauthorized {
            message: "invalid email or password".to_owned(),
        });
    };

    if !user.is_active {
        tx.rollback().await.map_err(db_err)?;
        let _ = verify_password(password, DUMMY_ARGON2ID_HASH);
        return Err(CuppedoError::Unauthorized {
            message: "invalid email or password".to_owned(),
        });
    }

    if let Some(locked_until) = user.locked_until
        && locked_until > user.db_now
    {
        let remaining = (locked_until - user.db_now).whole_seconds().max(1);
        tx.rollback().await.map_err(db_err)?;
        return Err(CuppedoError::TooManyRequests {
            code: "account_locked".to_owned(),
            message: "account is temporarily locked due to repeated failed login attempts"
                .to_owned(),
            retry_after_secs: Some(u64::try_from(remaining).unwrap_or(60)),
        });
    }

    if !verify_password(password, &user.password_hash) {
        // Reset counter if a previous lockout already elapsed before incrementing.
        let base_attempts = if user.locked_until.is_some_and(|lu| lu <= user.db_now) {
            0
        } else {
            user.failed_login_attempts
        };
        let next_attempts = base_attempts.saturating_add(1);
        let new_locked_until = if next_attempts >= MAX_FAILED_LOGIN_ATTEMPTS {
            Some(user.db_now + Duration::minutes(LOCKOUT_DURATION_MINUTES))
        } else {
            None
        };

        sqlx::query!(
            r#"
            UPDATE admin_users
            SET failed_login_attempts = $2,
                locked_until = $3,
                updated_at = now()
            WHERE id = $1
            "#,
            user.id,
            next_attempts,
            new_locked_until,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

        tx.commit().await.map_err(db_err)?;

        if new_locked_until.is_some() {
            return Err(CuppedoError::TooManyRequests {
                code: "account_locked".to_owned(),
                message: "account is temporarily locked due to repeated failed login attempts"
                    .to_owned(),
                retry_after_secs: Some(u64::try_from(LOCKOUT_DURATION_MINUTES * 60).unwrap_or(900)),
            });
        }

        return Err(CuppedoError::Unauthorized {
            message: "invalid email or password".to_owned(),
        });
    }

    let ttl_hours = session_ttl_hours.clamp(1, 24 * 30);
    let expires_at = user.db_now + Duration::hours(ttl_hours);
    let (session_token, token_hash) = generate_opaque_token();
    let ip_str = ip_address.map(|ip| ip.to_string());
    let ua_trimmed = user_agent
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(512).collect::<String>());

    sqlx::query!(
        r#"
        UPDATE admin_users
        SET failed_login_attempts = 0,
            locked_until = NULL,
            last_login_at = now(),
            updated_at = now()
        WHERE id = $1
        "#,
        user.id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let session_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO sessions (token_hash, subject_type, subject_id, ip_address, user_agent, expires_at)
        VALUES ($1, 'admin', $2, $3::text::inet, $4, $5)
        RETURNING id
        "#,
        token_hash,
        user.id,
        ip_str.as_deref(),
        ua_trimmed.as_deref(),
        expires_at,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    Ok(AdminLoginResult {
        session_token,
        session_id,
        expires_at,
        admin: AdminUserView {
            id: user.id,
            email: user.email,
            first_name: user.first_name,
            last_name: user.last_name,
            role_code: user.role_code,
            is_active: user.is_active,
            last_login_at: Some(user.db_now),
            created_at: user.created_at,
        },
    })
}

/// Resolve an active, non-revoked, non-expired Admin session from a raw session cookie token.
pub async fn verify_admin_session(
    pool: &PgPool,
    raw_token: &str,
) -> Result<Option<AuthenticatedAdminSession>, CuppedoError> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let token_hash = hash_opaque_token(trimmed);

    let row = sqlx::query!(
        r#"
        SELECT
            s.id AS session_id,
            s.expires_at,
            u.id AS admin_id,
            u.email,
            u.first_name,
            u.last_name,
            u.role_code,
            u.is_active,
            u.last_login_at,
            u.created_at
        FROM sessions s
        JOIN admin_users u ON u.id = s.subject_id
        WHERE s.token_hash = $1
          AND s.subject_type = 'admin'
          AND s.revoked_at IS NULL
          AND s.expires_at > now()
          AND u.is_active = TRUE
        "#,
        token_hash,
    )
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;

    Ok(row.map(|r| AuthenticatedAdminSession {
        session_id: r.session_id,
        expires_at: r.expires_at,
        admin: AdminUserView {
            id: r.admin_id,
            email: r.email,
            first_name: r.first_name,
            last_name: r.last_name,
            role_code: r.role_code,
            is_active: r.is_active,
            last_login_at: r.last_login_at,
            created_at: r.created_at,
        },
    }))
}

/// Revoke an active Admin session by its raw opaque cookie token (idempotent).
pub async fn revoke_admin_session(pool: &PgPool, raw_token: &str) -> Result<bool, CuppedoError> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    let token_hash = hash_opaque_token(trimmed);

    let res = sqlx::query!(
        r#"
        UPDATE sessions
        SET revoked_at = now()
        WHERE token_hash = $1
          AND subject_type = 'admin'
          AND revoked_at IS NULL
        "#,
        token_hash,
    )
    .execute(pool)
    .await
    .map_err(db_err)?;

    Ok(res.rows_affected() > 0)
}

fn db_err(err: sqlx::Error) -> CuppedoError {
    tracing::error!(error = %err, "admin auth database error");
    CuppedoError::Internal {
        message: format!("database error: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_hash_and_verify_round_trip() {
        let hash = hash_password("CorrectHorseBatteryStaple!2026").expect("hash password");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("CorrectHorseBatteryStaple!2026", &hash));
        assert!(!verify_password("WrongPassword!2026", &hash));
    }
}
