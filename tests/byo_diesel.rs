//! Synchronous Diesel, on the blocking pool with toxi and toxi-auth, no toxi-db involved.
#![cfg(feature = "auth")]

mod byo {
    pub mod common;
    pub mod drive;
    pub mod diesel_app;
}

use byo::{drive, diesel_app};

#[tokio::test]
async fn diesel_on_sqlite() {
    let (_dir, path) = drive::sqlite_file("diesel");
    let (pool, auth) = diesel_app::setup(&path).await.unwrap();
    drive::exercise(diesel_app::router(pool, auth)).await;
}
