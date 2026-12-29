//! diesel-async on Postgres with toxi and toxi-auth, no toxi-db involved.
#![cfg(feature = "auth")]

mod byo {
    pub mod common;
    pub mod drive;
    pub mod diesel_async_app;
}

use byo::{drive, diesel_async_app};

#[tokio::test]
async fn diesel_async_on_postgres() {
    let Some(url) = drive::postgres_url() else { return };
    let (pool, auth) = diesel_async_app::setup(&url).await.unwrap();
    drive::exercise(diesel_async_app::router(pool, auth)).await;
}
