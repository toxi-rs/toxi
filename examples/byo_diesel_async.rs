//! A small CRUD API on diesel-async on Postgres, with toxi-auth guarding it.
//!
//!   cargo run --example byo_diesel_async
//! It needs Postgres: set DATABASE_URL first.
//!
//! The code is in tests/byo/diesel_async_app.rs, where the tests drive it too.

#[path = "../tests/byo/common.rs"]
mod common;
#[path = "../tests/byo/diesel_async_app.rs"]
mod diesel_async_app;

use toxi::prelude::*;

#[tokio::main]
async fn main() -> AnyResult<()> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "postgres://localhost/app".into());
    let (pool, auth) = diesel_async_app::setup(&url).await?;
    println!("sign in as admin@example.com / hunter22 at POST /login");
    Server::new(diesel_async_app::router(pool, auth)).listen("127.0.0.1:3000").await?;
    Ok(())
}
