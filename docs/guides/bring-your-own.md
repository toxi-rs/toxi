# Bring your own everything

Toxi ships batteries. It does not weld them in. Nothing in the request
path, the extractors, the middleware, the router or the error type knows
what `toxi-db` is, so the data layer is yours to pick: sqlx, diesel,
sea-orm, rbatis, welds, ormlite, a REST client, a text file, or something
that does not exist yet.

This is a supported path, not a workaround. Everything below compiles.

## Four ways to take less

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

Three shapes. Pick per handler, mix them in one router.

### It cannot fail

```rust
use toxi::prelude::*;

async fn health() -> Response {
    Response::json_val(json!({"status": "ok"}))
}
```

### It has its own error type

Write one `From` impl and the handler never mentions a framework type
again. The impl is where you decide what status each case answers with.

```rust
#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("no widget {0}")]
    Missing(u64),
    #[error(transparent)]
    Store(#[from] sqlx::Error),
}

impl From<AppError> for toxi::Error {
    fn from(err: AppError) -> Self {
        match err {
            AppError::Missing(_) => toxi::Error::NotFound(err.to_string()),
            AppError::Store(e) => toxi::Error::internal(e),
        }
    }
}

async fn show(State(pool): State<SqlitePool>, Path(id): Path<u64>) -> Result<Response, AppError> {
    let w = load(&pool, id).await?;
    Ok(Response::json(w))
}
```

### It talks to something Toxi has never heard of

`AnyResult<Response>` takes any error at all, so `?` works with no `From`
impl anywhere.

```rust
async fn show(State(pool): State<SqlitePool>) -> AnyResult<Response> {
    let w: Widget = sqlx::query_as("select id, name from widgets where id = ?")
        .bind(1)
        .fetch_one(&pool)
        .await?;
    Ok(Response::json(w))
}
```

`AnyResult` answers 500. A Toxi `Error` put through it keeps its own
status, so `Err(Error::NotFound(..))?` inside one of these is still a 404.
For a foreign error that should not be a 500:

```rust
Error::with_status(StatusCode::CONFLICT, err)
```

which picks the status and keeps the original error in the source chain.

## Holding a pool

The `State` extractor takes anything `Clone + Send + Sync + 'static`.
Connection pools usually already are.

```rust
let pool = SqlitePool::connect("sqlite::memory:").await?;
let mut app = Application::new(Config::default());
app.router_mut().with_state(pool);
app.router_mut().get("/widgets/:id", show);
app.run().await
```

Something that is not `Clone`, a single diesel connection for example,
goes in an `Arc<Mutex<_>>` like anywhere else.

## diesel

```rust
type Conn = Arc<Mutex<SqliteConnection>>;

async fn show(State(conn): State<Conn>, Path(p): Path<IdPath>) -> AnyResult<Response> {
    let mut c = conn.lock().unwrap();
    let w: Widget = widgets::table.find(p.id).select(Widget::as_select()).first(&mut *c)?;
    Ok(Response::json(w))
}
```

## sea-orm

```rust
async fn show(State(db): State<DatabaseConnection>, Path(p): Path<IdPath>) -> AnyResult<Response> {
    match Entity::find_by_id(p.id).one(&db).await? {
        Some(w) => Ok(Response::json(w)),
        None => Err(Error::NotFound(format!("widget {}", p.id)).into()),
    }
}
```

## Both at once

toxi-db where it suits and raw SQL everywhere else, against the same pool:

```rust
async fn show(State(db): State<DbPool>, Path(p): Path<IdPath>) -> AnyResult<Response> {
    Ok(Response::json(Widget::find(&db, p.id).await?))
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
- toxi-auth's `AuthorizationService`, `RequireRole`, `RequirePermission`,
  `ApiKey`, `ApiKeyMiddleware`, the token stores in `security`, and
  `Role::permissions` / `Role::has_permission`. They read a toxi-db
  database and there is nothing to read
- `RateLimiter::with_db`
- `toxi migrate`, `toxi seed` and `toxi make model`, which all talk to a
  toxi-db database

Everything else is untouched: the router, every extractor, the error
type, sessions, JWT, OAuth2, password hashing, templates, the queue,
cache, realtime, storage, mail and the CLI's `dev`, `serve` and `build`.
