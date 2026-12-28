# Bring your own everything

Toxi's ORM is optional. The router, extractors, middleware and error type
do not depend on `toxi-db`, so you can use any data layer: sqlx, diesel,
sea-orm, rbatis, an HTTP API, or your own code.

## Choosing what to include

```toml
# 1. The whole thing. Routing, ORM, auth, templates, helpers.
toxi = "4"

# 2. HTTP, routing and extractors. No ORM, no auth, no templates.
toxi = { version = "4", default-features = false }

# 3. Auth without the ORM: JWT, sessions, OAuth2, Argon2 hashing.
toxi = { version = "4", default-features = false, features = ["auth"] }

# 4. One crate, no facade.
toxi-core = "4"
```

`toxi new <name> --type bare` scaffolds number 2 for you: one `main.rs`,
no models directory, no migrations directory, no `[database]` section.

## What a handler returns

There are three options, and you can mix them in one router.

### It cannot fail

```rust,no_run
use toxi::prelude::*;

async fn health() -> Response {
    Response::json_val(json!({"status": "ok"}))
}
```

### It has its own error type

Write one `From` impl to decide the status for each case.

```rust,no_run
use toxi::prelude::*;

#[derive(Serialize, sqlx::FromRow)]
struct Widget {
    id: i64,
    name: String,
}

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("no widget {0}")]
    Missing(i64),
    #[error(transparent)]
    Store(#[from] sqlx::Error),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        match err {
            AppError::Missing(_) => Error::NotFound(err.to_string()),
            AppError::Store(e) => Error::internal(e),
        }
    }
}

async fn load(pool: &SqlitePool, id: i64) -> std::result::Result<Widget, AppError> {
    sqlx::query_as("select id, name from widgets where id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::Missing(id))
}

async fn show(
    State(pool): State<SqlitePool>,
    Path(id): Path<i64>,
) -> std::result::Result<Response, AppError> {
    let w = load(&pool, id).await?;
    Ok(Response::json(w))
}
```

### It uses another library's errors

With `AnyResult<Response>`, `?` works on any error type without a `From`
impl.

```rust,no_run
use toxi::prelude::*;

#[derive(Serialize, sqlx::FromRow)]
struct Widget {
    id: i64,
    name: String,
}

async fn show(State(pool): State<SqlitePool>) -> AnyResult<Response> {
    let w: Widget = sqlx::query_as("select id, name from widgets where id = ?")
        .bind(1)
        .fetch_one(&pool)
        .await?;
    Ok(Response::json(w))
}
```

`AnyResult` answers 500. A Toxi `Error` keeps its own status, so
`Err(Error::NotFound(..))?` is still a 404. To give another error a
different status:

```rust,no_run
use toxi::prelude::*;

fn conflict(err: sqlx::Error) -> Error {
    Error::with_status(StatusCode::CONFLICT, err)
}
```

The original error is kept as the source.

## Holding a pool

The `State` extractor takes anything `Clone + Send + Sync + 'static`.
Connection pools usually already are.

```rust,no_run
use toxi::prelude::*;

async fn show(State(pool): State<SqlitePool>, Path(id): Path<i64>) -> AnyResult<Response> {
    let name: String = sqlx::query_scalar("select name from widgets where id = ?")
        .bind(id)
        .fetch_one(&pool)
        .await?;
    Ok(Response::text(name))
}

#[tokio::main]
async fn main() -> AnyResult<()> {
    let pool = SqlitePool::connect("sqlite::memory:").await?;

    let mut app = Application::new(Config::default());
    app.router_mut().with_state(pool);
    app.router_mut().get("/widgets/:id", show);
    app.run().await?;
    Ok(())
}
```

Something that is not `Clone`, a single diesel connection for example,
goes in an `Arc<Mutex<_>>` like anywhere else.

## diesel

This example is `ignore` because diesel is not a dependency of this
crate.

```rust,ignore
use std::sync::{Arc, Mutex};

use diesel::prelude::*;
use toxi::prelude::*;

diesel::table! {
    widgets (id) {
        id -> BigInt,
        name -> Text,
    }
}

#[derive(Serialize, Queryable, Selectable)]
#[diesel(table_name = widgets)]
struct Widget {
    id: i64,
    name: String,
}

type Conn = Arc<Mutex<SqliteConnection>>;

async fn show(State(conn): State<Conn>, Path(id): Path<i64>) -> AnyResult<Response> {
    let mut c = conn.lock().unwrap();
    let w: Widget = widgets::table
        .find(id)
        .select(Widget::as_select())
        .first(&mut *c)?;
    Ok(Response::json(w))
}
```

## sea-orm

This example is `ignore` because sea-orm is not a dependency of this
crate.

```rust,ignore
use sea_orm::entity::prelude::*;
use sea_orm::DatabaseConnection;
use toxi::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
#[sea_orm(table_name = "widgets")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

async fn show(State(db): State<DatabaseConnection>, Path(id): Path<i64>) -> AnyResult<Response> {
    match Entity::find_by_id(id).one(&db).await? {
        Some(w) => Ok(Response::json(w)),
        None => Err(Error::NotFound(format!("widget {id}")).into()),
    }
}
```

## Both at once

toxi-db where it suits and raw SQL everywhere else, against the same pool:

```rust,no_run
use toxi::db::Model;
use toxi::prelude::*;

#[derive(Serialize, Model, sqlx::FromRow)]
#[model(table = "widgets")]
struct Widget {
    id: i64,
    name: String,
}

async fn show(State(db): State<DbPool>, Path(id): Path<i64>) -> AnyResult<Response> {
    Ok(Response::json(Widget::find(&db, id).await?))
}

async fn count(State(db): State<DbPool>) -> AnyResult<Response> {
    let n: i64 = sqlx::query_scalar("select count(*) from widgets")
        .fetch_one(db.pool())
        .await?;
    Ok(Response::json_val(json!({ "count": n })))
}
```

`DbPool::pool()` hands you the `sqlx::AnyPool` underneath. Note that
`#[derive(Model)]` needs `sqlx::FromRow` alongside it, and sqlx's derive
emits `::sqlx::` paths, so a crate using the derive needs `sqlx` in its
own `Cargo.toml` even though `toxi::db::sqlx` re-exports the types.

## What you give up

Without `database`:

- `toxi::db` and the `Model` derive
- toxi-auth's database-backed parts: `AuthorizationService`,
  `RequireRole`, `RequirePermission`, `ApiKey`, `ApiKeyMiddleware`, the
  token stores in `security`, and `Role::permissions` /
  `Role::has_permission`
- `RateLimiter::with_db`
- `toxi migrate`, `toxi seed` and `toxi make model`, unless you point
  them at your own tool (see the CLI docs)

Everything else still works: the router, every extractor, the error
type, sessions, JWT, OAuth2, password hashing, templates, the queue,
cache, realtime, storage, mail and the CLI's `dev`, `serve` and `build`.
