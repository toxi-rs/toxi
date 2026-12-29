//! SeaORM with toxi and toxi-auth, no toxi-db involved.
#![cfg(feature = "auth")]

mod byo {
    pub mod common;
    pub mod drive;
    pub mod seaorm_app;
}

use byo::{drive, seaorm_app};

#[tokio::test]
async fn seaorm_on_sqlite() {
    let (_dir, path) = drive::sqlite_file("seaorm");
    let (pool, auth) = seaorm_app::setup(&format!("sqlite://{path}?mode=rwc")).await.unwrap();
    drive::exercise(seaorm_app::router(pool, auth)).await;
}

#[tokio::test]
async fn seaorm_on_postgres() {
    let Some(url) = drive::postgres_url() else { return };
    let (pool, auth) = seaorm_app::setup(&url).await.unwrap();
    drive::exercise(seaorm_app::router(pool, auth)).await;
}
