# API keys

Long random strings you hand to another server or a developer so it can
call your API without a password. Toxi generates them, stores only a
hash, and looks one up per request.

For human logins see [Authentication](authentication.md), and for what a
caller may do once identified see [Authorization](authorization.md).

## Install

```toml
[dependencies]
toxi = "4"
```

Keys live in a table, so this page needs the `database` feature, which
`toxi = "4"` has. The types are `toxi::auth::ApiKey` and
`toxi::auth::ApiKeyMiddleware`.

## Table

Write the migration yourself. These are the columns the queries use, in
SQLite syntax.

```sql
CREATE TABLE api_keys (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id      INTEGER NOT NULL,
    key_hash     TEXT NOT NULL UNIQUE,
    name         TEXT NOT NULL,
    last_used_at INTEGER,
    expires_at   INTEGER,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
```

`user_id` and every timestamp are `i64`, timestamps in Unix seconds. A key
belongs to an integer user id.

## Issuing a key

```rust,no_run
use toxi::auth::ApiKey;
use toxi::prelude::*;

async fn issue(db: &DbPool) -> AnyResult<()> {
    let (record, plain) = ApiKey::create_for_user(
        db,
        42,            // user_id
        "ci-server",   // the name you show in your UI
        None,          // expires_at: Option<i64>, Unix seconds
    )
    .await?;

    println!("id {} belongs to {}", record.id, record.user_id);
    println!("{plain}");   // show this once, then forget it
    Ok(())
}
```

The `String` is the only moment the full key exists. What the table gets
is its SHA-256. A key is `ox_` followed by 43 URL-safe base64 characters,
32 random bytes in all.

Show it once, on the screen that created it, and tell the user to copy it.
There is no way to read it back, which is the point.

## The ApiKey API

Associated functions, all taking the database first. `db` is anything
implementing `toxi::db::Database`.

| Function | Returns | Notes |
|---|---|---|
| `ApiKey::create_for_user(db, user_id, name, expires_at)` | `(ApiKey, String)` | Insert, and hand back the record with the plain key |
| `ApiKey::verify_key(db, key)` | `Option<ApiKey>` | `None` when unknown or expired |
| `ApiKey::revoke(db, key_id, user_id)` | `bool` | Deletes only that user's key; `true` when a row went |
| `ApiKey::get_user_keys(db, user_id)` | `Vec<ApiKey>` | Newest first, hashes only |
| `ApiKey::generate_key()` | `String` | A fresh key, nothing stored |
| `ApiKey::hash_key(key)` | `String` | Lowercase hex SHA-256 |

Every fallible one is a `toxi::db::Result`.

```rust,no_run
use toxi::auth::ApiKey;
use toxi::prelude::*;

async fn lifecycle(db: &DbPool) -> AnyResult<()> {
    let (record, plain) = ApiKey::create_for_user(db, 42, "ci-server", None).await?;

    let found: Option<ApiKey> = ApiKey::verify_key(db, &plain).await?;
    let all: Vec<ApiKey> = ApiKey::get_user_keys(db, 42).await?;
    let removed: bool = ApiKey::revoke(db, record.id, 42).await?;

    Ok(())
}
```

`verify_key` also refreshes `last_used_at`, at most once every five
minutes per key, so a busy key costs one read per request rather than a
read and a write. Treat that timestamp as approximate.

A plain SHA-256 is right here. The key is 256 random bits, so there is
nothing to brute force, and an unsalted hash is what lets a lookup find
the row. Passwords are the opposite case and use Argon2.

## Authenticating a request

`ApiKeyMiddleware` pulls the key off the request, verifies it, and puts
the owner's `i64` user id into the request extensions.

```rust,no_run
use std::sync::Arc;
use toxi::auth::ApiKeyMiddleware;
use toxi::prelude::*;

#[derive(Clone)]
struct AppState {
    keys: Arc<ApiKeyMiddleware>,
}

async fn orders(mut req: Request) -> Result<Response> {
    let State(state): State<AppState> = State::from_request(&mut req).await?;
    let user_id: i64 = state.keys.authenticate(&mut req).await?;

    Ok(Response::json_val(json!({ "user": user_id })))
}

#[tokio::main]
async fn main() -> Result<()> {
    let pool = DbPool::connect("sqlite://app.db")
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?;
    let db: Arc<dyn Database> = Arc::new(pool);

    let mut app = Application::new(Config::default());
    app.router_mut().with_state(AppState { keys: Arc::new(ApiKeyMiddleware::new(db)) });
    app.router_mut().get("/api/orders", orders);
    app.run().await
}
```

Build it once with an `Arc<dyn Database>` and keep it in your state.
`authenticate(&mut req)` answers the user id, or:

| Case | Error |
|---|---|
| No key on the request | `Unauthorized("API key required")` |
| Unknown or expired | `Unauthorized("Invalid or expired API key")` |
| Query failed | `InternalServerError("Database error")` |

### Where the key is read from

Headers, first match wins:

1. `Authorization: Bearer <key>`
2. `X-API-Key: <key>`

```bash
curl -H "Authorization: Bearer ox_..." http://localhost:3000/api/orders
curl -H "X-API-Key: ox_..."            http://localhost:3000/api/orders
```

`Bearer` is checked first, so on a route that also takes JWTs the two
cannot be told apart by header alone. Ask for keys on `X-API-Key` when a
route accepts both, or branch on the `ox_` prefix before deciding which
check to run.

`allow_query_param()` also accepts `?api_key=<key>`:

```rust,no_run
use std::sync::Arc;
use toxi::auth::ApiKeyMiddleware;
use toxi::prelude::*;

fn keys(db: Arc<dyn Database>) -> ApiKeyMiddleware {
    // only for clients that cannot set a header
    ApiKeyMiddleware::new(db).allow_query_param()
}
```

A key in a URL is written to your access logs, to proxy and CDN logs, to
browser history and to the `Referer` header sent to third parties, and
RFC 6750 deprecates it. Turn it on only for a client that cannot set a
header, and treat every key that arrives that way as already disclosed.

## Guarding a group of routes

To check every route in a router rather than calling `authenticate` at the
top of each handler, wrap them in an `Endpoint` layer:

```rust,no_run
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use toxi::auth::ApiKeyMiddleware;
use toxi::middleware::tower::Layer;
use toxi::prelude::*;
use toxi::router::{Endpoint, EndpointService};

struct ApiKeyGate {
    inner: EndpointService,
    keys: Arc<ApiKeyMiddleware>,
}

impl Endpoint for ApiKeyGate {
    fn call(&self, mut req: Request) -> Pin<Box<dyn Future<Output = Result<Response>> + Send>> {
        let keys = self.keys.clone();
        let inner = self.inner.clone();
        Box::pin(async move {
            keys.authenticate(&mut req).await?;
            inner.call(req).await
        })
    }
}

struct ApiKeyGateLayer {
    keys: Arc<ApiKeyMiddleware>,
}

impl Layer<EndpointService> for ApiKeyGateLayer {
    type Service = ApiKeyGate;

    fn layer(&self, inner: EndpointService) -> Self::Service {
        ApiKeyGate { inner, keys: self.keys.clone() }
    }
}

fn api_routes(db: Arc<dyn Database>) -> Router {
    let keys = Arc::new(ApiKeyMiddleware::new(db));
    let mut router = Router::new().layer(ApiKeyGateLayer { keys });

    router.get("/api/orders", |req: Request| async move {
        let user_id = req.extensions().get::<i64>().copied().unwrap_or_default();
        Response::json_val(json!({ "user": user_id }))
    });

    router
}
```

`layer` applies to routes registered after it, so call it before `get` and
`post`. The gate leaves the user id on the request, and handlers read it
back with `req.extensions().get::<i64>()`.

## Letting users manage their own keys

Two handlers: one lists, one revokes. Neither ever sees a plain key.

```rust,no_run
use toxi::auth::ApiKey;
use toxi::prelude::*;

#[derive(Serialize)]
struct KeyRow {
    id: i64,
    name: String,
    last_used_at: Option<i64>,
    expires_at: Option<i64>,
}

#[derive(Clone)]
struct AppState {
    db: DbPool,
}

async fn list_keys(mut req: Request) -> Result<Response> {
    let State(state): State<AppState> = State::from_request(&mut req).await?;
    let user_id = *req
        .extensions()
        .get::<i64>()
        .ok_or_else(|| Error::Unauthorized("sign in first".to_string()))?;

    let keys = ApiKey::get_user_keys(&state.db, user_id)
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?;

    let rows: Vec<KeyRow> = keys
        .into_iter()
        .map(|k| KeyRow {
            id: k.id,
            name: k.name,
            last_used_at: k.last_used_at,
            expires_at: k.expires_at,
        })
        .collect();

    Ok(Response::json(&rows))
}

#[derive(Deserialize)]
struct KeyPath {
    id: i64,
}

async fn revoke_key(mut req: Request) -> Result<Response> {
    let State(state): State<AppState> = State::from_request(&mut req).await?;
    let Path(path): Path<KeyPath> = Path::from_request(&mut req).await?;
    let user_id = *req
        .extensions()
        .get::<i64>()
        .ok_or_else(|| Error::Unauthorized("sign in first".to_string()))?;

    let removed = ApiKey::revoke(&state.db, path.id, user_id)
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?;

    if removed {
        Ok(Response::no_content())
    } else {
        Err(Error::NotFound("no such key".to_string()))
    }
}
```

`revoke` matches on the key id and the user id together, so a caller
cannot delete someone else's key by guessing an id. A revoked key stops
working on the next request, because every request looks the row up.

## Handling keys well

Set `expires_at` when you issue a key, even far out. A key with an end
date gets rotated; one without never does.

Never log the plain key, and never mail it. Show it once and let the user
copy it.

Give each integration its own key, named after it. Then one leak is one
revocation rather than a rotation across every system you run.

A key carries the full authority of its user, and carries it to every
route that accepts keys. Narrow that with
[Authorization](authorization.md), keyed by the user id the gate leaves on
the request, and put a rate limiter on the same id.

## Next

- [Authorization](authorization.md) to scope what a key may reach
- [Authentication](authentication.md) for human logins
- [Database](database.md) for the migration that creates the table
