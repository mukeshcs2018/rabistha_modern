#![forbid(unsafe_code)]

pub mod app;
pub mod config;
pub mod error;
pub mod extract;
pub mod middleware;
pub mod modules;
pub mod routes;
pub mod state;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
