#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sqlx::{Connection, PgPool, postgres::PgPoolOptions};
use time::{Duration, OffsetDateTime};
use tokio::sync::OnceCell;
use uuid::Uuid;

use rabistha_backend::run_migrations;

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL schema tests");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("connect to PostgreSQL");

    MIGRATED_ONCE
        .get_or_init(|| async {
            run_migrations(&pool).await.expect("run migrations");
        })
        .await;

    pool
}

fn assert_pg_code(err: sqlx::Error, expected_code: &str, context: &str) {
    let db_err = err
        .as_database_error()
        .unwrap_or_else(|| panic!("{context}: expected database error, got {err:?}"));
    let actual_code = db_err.code().map(|c| c.into_owned());
    assert_eq!(
        actual_code.as_deref(),
        Some(expected_code),
        "{context}: unexpected SQLSTATE ({db_err})"
    );
}

#[tokio::test]
async fn migrations_run_idempotently_and_seed_roles_and_permissions() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;

    // Explicit re-run must be idempotent.
    run_migrations(pool)
        .await
        .expect("re-running migrations must succeed");

    let roles: Vec<String> = sqlx::query_scalar!("SELECT name FROM roles ORDER BY name ASC")
        .fetch_all(pool)
        .await
        .unwrap();
    assert_eq!(roles, vec!["admin", "customer", "staff"]);

    let customer_perms: Vec<String> = sqlx::query_scalar!(
        r#"
        SELECT p.code
        FROM role_permissions rp
        JOIN roles r ON r.id = rp.role_id
        JOIN permissions p ON p.id = rp.permission_id
        WHERE r.name = 'customer'
        ORDER BY p.code ASC
        "#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(customer_perms.contains(&"profile:read".to_owned()));
    assert!(customer_perms.contains(&"orders:create".to_owned()));
    assert!(!customer_perms.contains(&"admin:dashboard:read".to_owned()));
    assert!(!customer_perms.contains(&"users:block".to_owned()));

    let staff_perms: Vec<String> = sqlx::query_scalar!(
        r#"
        SELECT p.code
        FROM role_permissions rp
        JOIN roles r ON r.id = rp.role_id
        JOIN permissions p ON p.id = rp.permission_id
        WHERE r.name = 'staff'
        ORDER BY p.code ASC
        "#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(staff_perms.contains(&"admin:dashboard:read".to_owned()));
    assert!(staff_perms.contains(&"catalog:write".to_owned()));
    assert!(staff_perms.contains(&"orders:write".to_owned()));
    assert!(!staff_perms.contains(&"users:block".to_owned()));
    assert!(!staff_perms.contains(&"roles:manage".to_owned()));
    assert!(!staff_perms.contains(&"tax:write".to_owned()));
    assert!(!staff_perms.contains(&"audit_log:read".to_owned()));

    let total_perms: i64 = sqlx::query_scalar!("SELECT COUNT(*) FROM permissions")
        .fetch_one(pool)
        .await
        .unwrap()
        .unwrap_or(0);
    let admin_perms_count: i64 = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM role_permissions rp
        JOIN roles r ON r.id = rp.role_id
        WHERE r.name = 'admin'
        "#
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap_or(0);
    assert!(total_perms >= 20);
    assert_eq!(admin_perms_count, total_perms);
}

#[tokio::test]
async fn users_enforce_case_insensitive_unique_email_and_checks() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let mut tx = pool.begin().await.unwrap();

    let email_upper = format!("Alice.{}@Example.com", Uuid::new_v4());
    let email_lower = email_upper.to_ascii_lowercase();

    let user_id: Uuid = sqlx::query_scalar!(
        "INSERT INTO users (email) VALUES ($1) RETURNING id",
        &email_upper
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_ne!(user_id, Uuid::nil());

    // Duplicate email with different case must fail unique index (23505).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query!("INSERT INTO users (email) VALUES ($1)", &email_lower)
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23505", "case-insensitive unique email");
    }

    // Blank or untrimmed email must fail check constraint (23514).
    for bad_email in ["", "   ", " padded@example.com "] {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query("INSERT INTO users (email) VALUES ($1)")
            .bind(bad_email)
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23514", "blank or untrimmed email");
    }

    // Empty password hash must fail check constraint (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query("INSERT INTO users (email, password_hash) VALUES ($1, $2)")
            .bind(format!("pw-{}@example.com", Uuid::new_v4()))
            .bind("   ")
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23514", "blank password_hash");
    }

    // blocked_reason without blocked_at must fail check constraint (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query("INSERT INTO users (email, blocked_reason) VALUES ($1, $2)")
            .bind(format!("blk-{}@example.com", Uuid::new_v4()))
            .bind("abuse")
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23514", "blocked_reason without blocked_at");
    }

    // totp_enabled = true without totp_secret_encrypted must fail check constraint (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query("INSERT INTO users (email, totp_enabled) VALUES ($1, TRUE)")
            .bind(format!("totp-{}@example.com", Uuid::new_v4()))
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23514", "totp_enabled without secret");
    }

    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn sessions_enforce_hash_length_uniqueness_expiry_and_cascade() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let mut tx = pool.begin().await.unwrap();

    let email = format!("sess-{}@example.com", Uuid::new_v4());
    let user_id: Uuid =
        sqlx::query_scalar!("INSERT INTO users (email) VALUES ($1) RETURNING id", &email)
            .fetch_one(&mut *tx)
            .await
            .unwrap();

    let now = OffsetDateTime::now_utc();
    let idle_exp = now + Duration::minutes(30);
    let abs_exp = now + Duration::days(7);
    let valid_hash = vec![0xAB_u8; 32];

    let session_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO sessions (user_id, token_hash, client_type, idle_expires_at, expires_at, created_at)
        VALUES ($1, $2, 'web', $3, $4, $5)
        RETURNING id
        "#,
        user_id,
        &valid_hash,
        idle_exp,
        abs_exp,
        now
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_ne!(session_id, Uuid::nil());

    // Duplicate token_hash must fail (23505).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, client_type, idle_expires_at, expires_at, created_at) VALUES ($1, $2, 'mobile', $3, $4, $5)",
        )
        .bind(user_id)
        .bind(&valid_hash)
        .bind(idle_exp)
        .bind(abs_exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23505", "duplicate session token_hash");
    }

    // Non-32-byte token_hash must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let short_hash = vec![0x11_u8; 16];
        let err = sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, client_type, idle_expires_at, expires_at, created_at) VALUES ($1, $2, 'web', $3, $4, $5)",
        )
        .bind(user_id)
        .bind(short_hash)
        .bind(idle_exp)
        .bind(abs_exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "short session token_hash");
    }

    // Invalid client_type must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let other_hash = vec![0xCD_u8; 32];
        let err = sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, client_type, idle_expires_at, expires_at, created_at) VALUES ($1, $2, 'desktop', $3, $4, $5)",
        )
        .bind(user_id)
        .bind(other_hash)
        .bind(idle_exp)
        .bind(abs_exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "invalid session client_type");
    }

    // idle_expires_at > expires_at must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let other_hash = vec![0xEF_u8; 32];
        let err = sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, client_type, idle_expires_at, expires_at, created_at) VALUES ($1, $2, 'web', $3, $4, $5)",
        )
        .bind(user_id)
        .bind(other_hash)
        .bind(abs_exp + Duration::minutes(1))
        .bind(abs_exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "idle_expires_at > expires_at");
    }

    // expires_at <= created_at must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let other_hash = vec![0x01_u8; 32];
        let err = sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, client_type, idle_expires_at, expires_at, created_at) VALUES ($1, $2, 'web', $3, $4, $5)",
        )
        .bind(user_id)
        .bind(other_hash)
        .bind(now)
        .bind(now)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "expires_at <= created_at");
    }

    // Deleting user cascades to sessions.
    sqlx::query!("DELETE FROM users WHERE id = $1", user_id)
        .execute(&mut *tx)
        .await
        .unwrap();

    let remaining: i64 =
        sqlx::query_scalar!("SELECT COUNT(*) FROM sessions WHERE id = $1", session_id)
            .fetch_one(&mut *tx)
            .await
            .unwrap()
            .unwrap_or(0);
    assert_eq!(remaining, 0);

    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn otp_codes_enforce_hash_length_attempts_purpose_and_expiry() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let mut tx = pool.begin().await.unwrap();

    let now = OffsetDateTime::now_utc();
    let exp = now + Duration::minutes(10);
    let valid_hmac = vec![0x42_u8; 32];
    let email = format!("otp-{}@example.com", Uuid::new_v4());

    let otp_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO otp_codes (email, purpose, code_hash, expires_at, created_at)
        VALUES ($1, 'login', $2, $3, $4)
        RETURNING id
        "#,
        &email,
        &valid_hmac,
        exp,
        now
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_ne!(otp_id, Uuid::nil());

    // Raw 6-byte OTP (instead of 32-byte HMAC) must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO otp_codes (email, purpose, code_hash, expires_at, created_at) VALUES ($1, 'login', $2, $3, $4)",
        )
        .bind(&email)
        .bind(b"123456".to_vec())
        .bind(exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "short otp code_hash");
    }

    // Uppercase email in otp_codes must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO otp_codes (email, purpose, code_hash, expires_at, created_at) VALUES ($1, 'login', $2, $3, $4)",
        )
        .bind("Upper@Example.com")
        .bind(&valid_hmac)
        .bind(exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "non-lowercase otp email");
    }

    // Invalid purpose must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO otp_codes (email, purpose, code_hash, expires_at, created_at) VALUES ($1, 'other', $2, $3, $4)",
        )
        .bind(&email)
        .bind(&valid_hmac)
        .bind(exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "invalid otp purpose");
    }

    // attempts > 5 must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO otp_codes (email, purpose, code_hash, attempts, expires_at, created_at) VALUES ($1, 'login', $2, 6, $3, $4)",
        )
        .bind(&email)
        .bind(&valid_hmac)
        .bind(exp)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "otp attempts > max_attempts");
    }

    // expires_at <= created_at must fail (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO otp_codes (email, purpose, code_hash, expires_at, created_at) VALUES ($1, 'login', $2, $3, $4)",
        )
        .bind(&email)
        .bind(&valid_hmac)
        .bind(now)
        .bind(now)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "otp expires_at <= created_at");
    }

    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn user_roles_and_audit_log_enforce_foreign_keys_and_checks() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let mut tx = pool.begin().await.unwrap();

    let email = format!("rbac-{}@example.com", Uuid::new_v4());
    let user_id: Uuid =
        sqlx::query_scalar!("INSERT INTO users (email) VALUES ($1) RETURNING id", &email)
            .fetch_one(&mut *tx)
            .await
            .unwrap();

    let customer_role_id: i64 = sqlx::query_scalar!("SELECT id FROM roles WHERE name = 'customer'")
        .fetch_one(&mut *tx)
        .await
        .unwrap();

    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_id) VALUES ($1, $2)",
        user_id,
        customer_role_id
    )
    .execute(&mut *tx)
    .await
    .unwrap();

    // Deleting an assigned role must be restricted (23001 restrict_violation).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query!("DELETE FROM roles WHERE id = $1", customer_role_id)
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23001", "ON DELETE RESTRICT on user_roles.role_id");
    }

    // Assigning a nonexistent role_id must fail foreign key check (23503 foreign_key_violation).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query("INSERT INTO user_roles (user_id, role_id) VALUES ($1, $2)")
            .bind(user_id)
            .bind(999_999_i64)
            .execute(&mut *sp)
            .await
            .unwrap_err();
        assert_pg_code(err, "23503", "nonexistent role_id foreign key");
    }

    let audit_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO audit_log (actor_user_id, action, resource_type, resource_id, metadata)
        VALUES ($1, 'user.role_assigned', 'user', $2, '{"role":"customer"}'::jsonb)
        RETURNING id
        "#,
        user_id,
        user_id.to_string()
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();

    // audit_log.metadata must be a JSON object (23514).
    {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO audit_log (action, resource_type, metadata) VALUES ('x', 'y', '[]'::jsonb)",
        )
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_pg_code(err, "23514", "audit_log metadata array rejected");
    }

    // Deleting user cascades user_roles and sets audit_log.actor_user_id = NULL.
    sqlx::query!("DELETE FROM users WHERE id = $1", user_id)
        .execute(&mut *tx)
        .await
        .unwrap();

    let remaining_roles: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM user_roles WHERE user_id = $1",
        user_id
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap()
    .unwrap_or(0);
    assert_eq!(remaining_roles, 0);

    let actor_after_delete: Option<Uuid> = sqlx::query_scalar!(
        "SELECT actor_user_id FROM audit_log WHERE id = $1",
        audit_id
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert!(actor_after_delete.is_none());

    tx.rollback().await.unwrap();
}
