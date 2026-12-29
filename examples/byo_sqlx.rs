//! A small CRUD API on plain sqlx, with toxi-auth guarding it.
//!
//!   cargo run --example byo_sqlx
//!   DATABASE_URL=postgres://localhost/app cargo run --example byo_sqlx
//!
//! The code is in tests/byo/sqlx_app.rs, where the tests drive it too.

#[path = "../tests/byo/common.rs"]
mod common;
#[path = "../tests/byo/sqlx_app.rs"]
mod sqlx_app;

use toxi::prelude::*;

#[tokio::main]
async fn main() -> AnyResult<()> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://byo_sqlx.db?mode=rwc".into());
    let (pool, auth) = sqlx_app::setup(&url).await?;
    println!("sign in as admin@example.com / hunter22 at POST /login");
    Server::new(sqlx_app::router(pool, auth)).listen("127.0.0.1:3000").await?;
    Ok(())
}
