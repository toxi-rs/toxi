//! A small CRUD API on SeaORM, with toxi-auth guarding it.
//!
//!   cargo run --example byo_seaorm
//!
//! The code is in tests/byo/seaorm_app.rs, where the tests drive it too.

#[path = "../tests/byo/common.rs"]
mod common;
#[path = "../tests/byo/seaorm_app.rs"]
mod seaorm_app;

use toxi::prelude::*;

#[tokio::main]
async fn main() -> AnyResult<()> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://byo_seaorm.db?mode=rwc".into());
    let (pool, auth) = seaorm_app::setup(&url).await?;
    println!("sign in as admin@example.com / hunter22 at POST /login");
    Server::new(seaorm_app::router(pool, auth)).listen("127.0.0.1:3000").await?;
    Ok(())
}
