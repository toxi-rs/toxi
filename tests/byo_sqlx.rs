//! Plain sqlx with toxi and toxi-auth, no toxi-db involved.
#![cfg(feature = "auth")]

mod byo {
    pub mod common;
    pub mod drive;
    pub mod sqlx_app;
}

use byo::{drive, sqlx_app};

#[tokio::test]
async fn sqlx_on_sqlite() {
    let (_dir, path) = drive::sqlite_file("sqlx");
    let (pool, auth) = sqlx_app::setup(&format!("sqlite://{path}?mode=rwc")).await.unwrap();
    drive::exercise(sqlx_app::router(pool, auth)).await;
}

#[tokio::test]
async fn sqlx_on_postgres() {
    let Some(url) = drive::postgres_url() else { return };
    let (pool, auth) = sqlx_app::setup(&url).await.unwrap();
    drive::exercise(sqlx_app::router(pool, auth)).await;
}
