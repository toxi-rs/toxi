//! A small CRUD API on Synchronous Diesel, with toxi-auth guarding it.
//!
//!   cargo run --example byo_diesel
//!
//! The code is in tests/byo/diesel_app.rs, where the tests drive it too.

#[path = "../tests/byo/common.rs"]
mod common;
#[path = "../tests/byo/diesel_app.rs"]
mod diesel_app;

use toxi::prelude::*;

#[tokio::main]
async fn main() -> AnyResult<()> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "byo_diesel.db".into());
    let (pool, auth) = diesel_app::setup(&url).await?;
    println!("sign in as admin@example.com / hunter22 at POST /login");
    Server::new(diesel_app::router(pool, auth)).listen("127.0.0.1:3000").await?;
    Ok(())
}
