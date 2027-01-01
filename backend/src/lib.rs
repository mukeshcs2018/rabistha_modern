#![forbid(unsafe_code)]

pub mod app;
pub mod config;
pub mod error;
pub mod extract;
pub mod jobs;
pub mod middleware;
pub mod modules;
pub mod routes;
pub mod state;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn run_migrations(
    pool: &sqlx::PgPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    MIGRATOR.run(pool).await?;
    apalis_postgres::PostgresStorage::setup(pool).await?;
    Ok(())
}
