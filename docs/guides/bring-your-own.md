# Bring your own everything

Toxi's ORM is optional. The router, extractors, middleware, error type,
auth and `toxi migrate` work with any data layer: Diesel (sync or
diesel-async), SeaORM, plain sqlx, rbatis, an HTTP API, or your own code.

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

Something that is not `Clone`, a single connection for example, goes in
an `Arc<Mutex<_>>` like anywhere else. A pool is usually the better fit.

## Diesel

Diesel's own connections are synchronous, so run queries on tokio's
blocking pool. An r2d2 pool goes in router state like any other value, and
an extractor hands each handler a connection:

```rust,no_run
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool, PooledConnection};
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

type Manager = ConnectionManager<SqliteConnection>;

/// One pooled connection for the request.
struct Conn(PooledConnection<Manager>);

impl FromRequest for Conn {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(pool) = State::<Pool<Manager>>::from_request(req).await?;
        // r2d2 waits for a free connection by blocking
        let conn = tokio::task::spawn_blocking(move || pool.get())
            .await
            .map_err(Error::internal)?
            .map_err(Error::internal)?;
        Ok(Conn(conn))
    }
}

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error(transparent)]
    Db(#[from] diesel::result::Error),
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        use diesel::result::{DatabaseErrorKind, Error as D};
        match err {
            AppError::Db(D::NotFound) => Error::NotFound("no such widget".into()),
            AppError::Db(D::DatabaseError(DatabaseErrorKind::UniqueViolation, _)) => {
                Error::with_status(StatusCode::CONFLICT, err)
            }
            other => Error::internal(other),
        }
    }
}

async fn show(Conn(mut c): Conn, Path(id): Path<i64>) -> std::result::Result<Response, AppError> {
    let w = tokio::task::spawn_blocking(move || {
        widgets::table.find(id).select(Widget::as_select()).first(&mut c)
    })
    .await??;
    Ok(Response::json(w))
}

// One transaction: both names or neither.
async fn pair(Conn(mut c): Conn) -> std::result::Result<Response, AppError> {
    tokio::task::spawn_blocking(move || {
        c.transaction(|c| {
            diesel::insert_into(widgets::table).values(widgets::name.eq("left")).execute(c)?;
            diesel::insert_into(widgets::table).values(widgets::name.eq("right")).execute(c)
        })
    })
    .await??;
    Ok(Response::no_content())
}

#[tokio::main]
async fn main() -> AnyResult<()> {
    let pool = Pool::builder().build(Manager::new("app.db"))?;

    let mut app = Application::new(Config::default());
    app.router_mut().with_state(pool);
    app.router_mut().get("/widgets/:id", show);
    app.router_mut().post("/widgets/pair", pair);
    app.run().await?;
    Ok(())
}
```

With diesel-async there is no blocking pool to think about. The extractor
takes a connection from a deadpool pool and the handlers `.await` queries:

```rust,no_run
use diesel::prelude::*;
use diesel_async::pooled_connection::deadpool::{Object, Pool};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use toxi::prelude::*;

diesel::table! {
    widgets (id) {
        id -> BigInt,
        name -> Text,
    }
}

struct Conn(Object<AsyncPgConnection>);

impl FromRequest for Conn {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(pool) = State::<Pool<AsyncPgConnection>>::from_request(req).await?;
        Ok(Conn(pool.get().await.map_err(Error::internal)?))
    }
}

async fn count(Conn(mut c): Conn) -> AnyResult<Response> {
    let n: i64 = widgets::table.count().get_result(&mut c).await?;
    Ok(Response::json_val(json!({ "count": n })))
}
```

`examples/byo_diesel.rs` and `examples/byo_diesel_async.rs` in the toxi
repository are complete apps of each kind, with sign-in and an admin-only
route on top.

## SeaORM

`DatabaseConnection` pools inside itself and is `Clone`, so it goes straight
into router state:

```rust,no_run
use sea_orm::entity::prelude::*;
use sea_orm::{Database, DatabaseConnection, Set, TransactionTrait};
use toxi::prelude::*;

mod widget {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "widgets")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("no widget {0}")]
    Missing(i64),
    #[error(transparent)]
    Db(#[from] DbErr),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        match &err {
            AppError::Missing(_) => Error::NotFound(err.to_string()),
            AppError::Db(e) if matches!(e.sql_err(), Some(sea_orm::SqlErr::UniqueConstraintViolation(_))) => {
                Error::with_status(StatusCode::CONFLICT, err)
            }
            _ => Error::internal(err),
        }
    }
}

async fn show(
    State(db): State<DatabaseConnection>,
    Path(id): Path<i64>,
) -> std::result::Result<Response, AppError> {
    let w = widget::Entity::find_by_id(id).one(&db).await?.ok_or(AppError::Missing(id))?;
    Ok(Response::json(w))
}

// Both rows or neither.
async fn pair(State(db): State<DatabaseConnection>) -> std::result::Result<Response, AppError> {
    let tx = db.begin().await?;
    for name in ["left", "right"] {
        widget::ActiveModel { name: Set(name.into()), ..Default::default() }.insert(&tx).await?;
    }
    tx.commit().await?;
    Ok(Response::no_content())
}

#[tokio::main]
async fn main() -> AnyResult<()> {
    let db = Database::connect("sqlite://app.db?mode=rwc").await?;

    let mut app = Application::new(Config::default());
    app.router_mut().with_state(db);
    app.router_mut().get("/widgets/:id", show);
    app.router_mut().post("/widgets/pair", pair);
    app.run().await?;
    Ok(())
}
```

`examples/byo_seaorm.rs` is the complete app.

SeaORM 1.1 is built on sqlx 0.8, the same line toxi-db uses. SeaORM 2 moves
to sqlx 0.9, and two sqlx lines cannot both link SQLite into one binary. With
SeaORM 2 on SQLite, leave toxi's `database` feature off.

## Signing in on any ORM

toxi-auth's role guards and API key middleware read through two small
traits, `RoleStore` and `ApiKeyStore`. Implement them over your ORM and
everything in toxi-auth works on it, with or without the `database`
feature:

```rust,no_run
use sea_orm::{ConnectionTrait, DatabaseConnection, Statement};
use toxi::auth::{RequireRole, RoleStore, StoreResult};
use toxi::prelude::*;

struct Roles(DatabaseConnection);

#[async_trait::async_trait]
impl RoleStore for Roles {
    async fn has_role(&self, user_id: i64, role: &str) -> StoreResult<bool> {
        let backend = self.0.get_database_backend();
        let row = self
            .0
            .query_one(Statement::from_sql_and_values(
                backend,
                "select 1 from users where id = $1 and role = $2",
                [user_id.into(), role.into()],
            ))
            .await?;
        Ok(row.is_some())
    }

    async fn has_permission(&self, user_id: i64, _permission: &str) -> StoreResult<bool> {
        self.has_role(user_id, "admin").await
    }
}

/// Lets the handler run only for admins. The id comes from your sign-in
/// step, a JWT or a session, which puts it in the request extensions.
struct Admin;

impl FromRequest for Admin {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(db) = State::<DatabaseConnection>::from_request(req).await?;
        RequireRole::new("admin", Roles(db)).require(req).await?;
        Ok(Admin)
    }
}
```

JWTs, sessions, password hashing, TOTP and OAuth2 never touch a database,
so they need nothing at all.

## Migrations with each ORM

`toxi migrate` hands the work to your ORM's own tool. It reads
`[migrations] tool` in `toxi.toml`, or works it out from `Cargo.toml` when
that is not set:

```toml
[database]
url = "sqlite://app.db?mode=rwc"   # passed to the tool as DATABASE_URL

[migrations]
tool = "diesel"   # or "sea-orm", "sqlx", "refinery", "toxi-db"
```

| Command | Diesel | SeaORM | sqlx |
|---|---|---|---|
| `toxi migrate run` | `diesel migration run` | `up` in `./migration` | `sqlx migrate run` |
| `toxi migrate revert` | `diesel migration revert` | `down` | `sqlx migrate revert` |
| `toxi migrate status` | `diesel migration list` | `status` | `sqlx migrate info` |
| `toxi generate migration x` | `diesel migration generate x` | `generate x` | `sqlx migrate add -r x` |

When the tool is missing, toxi says so and prints the install command.
`toxi new app --orm diesel` (or `seaorm`, `sqlx`) scaffolds a project with
all of this set up.

Your app can also apply migrations itself when it starts. With Diesel:

```rust,no_run
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::SqliteConnection;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};

const MIGRATIONS: EmbeddedMigrations = embed_migrations!("tests/byo/migrations");

fn migrate(pool: &Pool<ConnectionManager<SqliteConnection>>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    pool.get()?.run_pending_migrations(MIGRATIONS)?;
    Ok(())
}
```

With SeaORM, call your migration crate's `Migrator::up(&db, None)`:

```rust,no_run
use sea_orm_migration::prelude::*;

struct Migrator;

impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![]
    }
}

async fn migrate(db: &sea_orm::DatabaseConnection) -> Result<(), DbErr> {
    Migrator::up(db, None).await
}
```

With sqlx, `sqlx::migrate!("./migrations").run(&pool).await?`.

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

## What stays with toxi-db

Without `database`:

- `toxi::db` and the `Model` derive
- the toxi-db helpers in toxi-auth: `AuthorizationService`,
  `ApiKey::create_for_user` and the other key helpers that write rows, the
  token stores in `security`, and `Role::permissions` /
  `Role::has_permission`. The guards and the API key middleware stay;
  give them a `RoleStore` or `ApiKeyStore` of your own (see above)
- `RateLimiter::with_db`
- `toxi generate model` and `toxi make-migrations`, which write and read
  toxi-db models

Everything else works: the router, every extractor, the error type,
sessions, JWT, OAuth2, password hashing, the role guards and API keys over
your own store, templates, the queue, cache, realtime, storage, mail, and
the CLI's `dev`, `serve`, `build`, `migrate` and `seed`.
