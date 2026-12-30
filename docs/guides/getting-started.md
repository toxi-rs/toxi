# Getting started

Build a small server with a few routes. Nothing here needs a database.

## Install

Rust 1.75 or newer.

```bash
cargo new my-app
cd my-app
```

```toml
[dependencies]
toxi = { version = "4", default-features = false }
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

`default-features = false` gives you HTTP, routing and extractors only.
The default features add `database`, `auth`, `templates` and `utils`, and
`features = ["full"]` adds nearly everything. See the table at the bottom
of this page.

`toxi new my-app --type bare` writes this same starting point for you,
with a `toxi.toml` and a test file. Install the CLI with
`curl -fsSL https://rust-toxi.dev/cli.sh | sh` or `cargo install toxi-cli`; the binary is
called `toxi`.

## A first server

```rust,no_run
use toxi::prelude::*;

async fn hello() -> Response {
    Response::text("Hello, Toxi!")
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::load().map_err(|e| Error::InternalServerError(e.to_string()))?;
    println!(
        "listening on http://{}:{}",
        config.server.host, config.server.port
    );

    let mut app = Application::new(config);
    app.router_mut().get("/", hello);
    app.run().await
}
```

```bash
cargo run
curl localhost:3000/
```

`Config::load` reads `toxi.toml` and the environment. With neither, it
falls back to `127.0.0.1:3000`. `Application` holds the config and a
`Router`; `run` reads the host and port out of the config and serves.

## What a handler returns

There are three options, and you can mix them in one router.

A handler that cannot fail returns the response:

```rust,no_run
use toxi::prelude::*;

async fn health() -> Response {
    Response::json_val(json!({ "status": "ok" }))
}
```

A handler with its own error type returns it. A `From` impl decides the
status for each case:

```rust,no_run
use toxi::prelude::*;

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("no widget {0}")]
    Missing(u64),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        match err {
            AppError::Missing(_) => Error::NotFound(err.to_string()),
        }
    }
}

async fn widget() -> std::result::Result<Response, AppError> {
    Err(AppError::Missing(1))
}
```

A handler that returns `AnyResult` can use `?` on any error type:

```rust,no_run
use toxi::prelude::*;

async fn scratch() -> AnyResult<Response> {
    let body = std::fs::read_to_string("Cargo.toml")?;
    Ok(Response::text(body.lines().take(1).collect::<String>()))
}
```

`AnyResult` answers 500. A Toxi `Error` sent through it keeps its own
status, so `Err(Error::NotFound(..))?` is still a 404. To pick a status
for a foreign error, use `Error::with_status(StatusCode::CONFLICT, err)`,
which keeps the original in the source chain.

The most common form is `Result<Response>`, which means
`Result<Response, toxi::Error>`.

A closure handler needs its return type to be inferable. Return the
response rather than a bare `Ok(..)`:

```rust,no_run
use toxi::prelude::*;

fn routes(router: &mut Router) {
    router.get("/ping", || async { Response::text("pong") });
}
```

## Extractors

A handler takes up to twelve extractors, and they run left to right.
`Json<T>`, `Form<T>` and `RawBody<T>` each read the request body, so use
at most one of them per handler.

```rust,no_run
use toxi::prelude::*;

#[derive(Deserialize)]
struct UserPath {
    id: u32,
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    q: String,
}

#[derive(Deserialize)]
struct NewTodo {
    title: String,
}

#[derive(Serialize)]
struct Todo {
    id: u32,
    title: String,
}

// /users/:id
async fn get_user(Path(path): Path<UserPath>) -> Result<Response> {
    if path.id == 1 {
        Ok(Response::json_val(json!({ "id": 1, "name": "Ann" })))
    } else {
        Err(Error::NotFound(format!("no user {}", path.id)))
    }
}

// /search?q=...
async fn search(Query(params): Query<Search>) -> Result<Response> {
    Ok(Response::json_val(json!({ "query": params.q })))
}

// POST /todos
async fn create_todo(Json(input): Json<NewTodo>) -> Result<Response> {
    let todo = Todo { id: 1, title: input.title };
    let mut response = Response::json(&todo);
    *response.status_mut() = StatusCode::CREATED;
    Ok(response)
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    let router = app.router_mut();
    router.get("/users/:id", get_user);
    router.get("/search", search);
    router.post("/todos", create_todo);
    app.run().await
}
```

The prelude also exports `Request`, so a handler can take the raw
request: `async fn h(req: Request) -> Result<Response>`.

Each `:param` is parsed into the field type you ask for. A `String` field
takes any segment; an `i64` field answers 400 if the segment is not a
number.

The most specific route wins whatever order you registered them in, so
`/users/new` beats `/users/:id`. A `HEAD` falls back to the `GET`
handler. An unmatched path is a 404; a path that exists under another
method is a 405.

## Errors

Every `Error` variant carries a status: `BadRequest` 400, `Unauthorized`
401, `Forbidden` 403, `NotFound` 404, `MethodNotAllowed` 405, `Conflict`
409, `Validation` 422, `RateLimited` 429, `InternalServerError` 500,
`ServiceUnavailable` 503. The client gets a JSON body `{"error": "..."}`.

## Shared state

`with_state` stores one value per type and `State<T>` asks for it back.
The value has to be `Clone + Send + Sync + 'static`.

```rust,no_run
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use toxi::prelude::*;

#[derive(Clone)]
struct Counter(Arc<AtomicU64>);

async fn hits(State(counter): State<Counter>) -> Result<Response> {
    let n = counter.0.fetch_add(1, Ordering::Relaxed) + 1;
    Ok(Response::json_val(json!({ "hits": n })))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().with_state(Counter(Arc::new(AtomicU64::new(0))));
    app.router_mut().get("/hits", hits);
    app.run().await
}
```

State is looked up by type when the request runs. Asking for a type that
was never registered gives a 500, not a compile error.

## Middleware

`Application` is a shortcut for `Server::new(router).listen(addr)`. To add
layers around the router, take the router out and wrap it.

```rust,no_run
use toxi::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::load().map_err(|e| Error::InternalServerError(e.to_string()))?;
    let addr: std::net::SocketAddr = format!("{}:{}", config.server.host, config.server.port)
        .parse()
        .map_err(|e| Error::InternalServerError(format!("bad address: {e}")))?;

    let mut app = Application::new(config);
    app.router_mut().get("/", || async { Response::text("hi") });

    let service = ServiceBuilder::new()
        .layer(LoggerLayer)
        .service(app.into_router());

    Server::new(service)
        .with_cors(CorsConfig::permissive())
        .listen(addr)
        .await
}
```

Layers here work with Toxi's request and response types, so use the ones
from `toxi-middleware`: `LoggerLayer`, `MetricsLayer`, `CacheLayer` and
the rest. Set CORS on the server with `Server::with_cors`, which adds the
headers to every response, errors included. `CorsConfig::permissive()`,
`restrictive()` and the `allow_origin` / `allow_method` / `allow_header`
builders cover the usual cases.

`LoggerLayer` writes through the `log` crate, so install a logger
(`tracing_subscriber::fmt().init()`, say) or nothing prints. `println!`
is the simplest way to show your own startup line.

`Server::listen` stops on Ctrl-C or SIGTERM: it stops accepting, waits
for in-flight requests, and returns `Ok(())`.

## Features

`toxi = "4"` is `database`, `auth`, `templates` and `utils`.

| Feature | What it adds |
|---|---|
| `database` | `toxi::db`, the `Model` derive, and auth's RBAC and API keys |
| `auth` | JWT, sessions, password hashing, TOTP |
| `auth-oauth2` | the OAuth2 client and provider |
| `auth-redis` | the Redis session store |
| `templates` | server-side rendering and the static file server |
| `utils` | string, date, validation and metrics helpers |
| `queue` | background jobs |
| `cache` | in-memory and Redis caching |
| `realtime` | WebSocket rooms, presence, SSE and pub/sub |
| `ws` | WebSocket frame handling in `toxi-core` |
| `multipart` | the `Multipart` extractor for `multipart/form-data` uploads |
| `mail` | SMTP |
| `storage` | local file storage |
| `storage-s3` | the S3 backend |
| `security` | crypto primitives and HTML escaping |
| `security-sanitize` | the HTML sanitizer, `sanitize_html` and `strip_tags` |
| `graphql` | GraphQL types |
| `plugin` | the plugin lifecycle |
| `openapi` | OpenAPI 3.1 written from your routes and handler types, with a docs page |
| `tower-http-full` | every tower-http layer, and `CompressionLayer` |
| `sqlx-full` | `sqlx::query!`, `query_as!` and `migrate!` |
| `client` | outbound HTTP client |
| `grpc` | gRPC server and client |
| `lambda` | AWS Lambda runtime |
| `http3` | HTTP/3 |
| `webtransport` | WebTransport sessions over HTTP/3 |
| `acme` | automatic HTTPS from Let's Encrypt |
| `full` | everything above except `grpc`, `lambda`, `http3`, `webtransport` and `acme` |

```toml
# roughly everything
toxi = { version = "4", features = ["full"] }

# pick and choose
toxi = { version = "4", features = ["database", "auth", "queue"] }

# HTTP only
toxi = { version = "4", default-features = false }
```

## The CLI

```bash
curl -fsSL https://rust-toxi.dev/cli.sh | sh   # or: cargo install toxi-cli

toxi new myapp --type bare      # one main.rs, nothing prescribed
toxi new myapp --type api       # REST layout, models and migrations
toxi new myapp --type fullstack # the above plus templates and public/

cd myapp
toxi dev
```

`toxi generate` scaffolds a model, controller, route, middleware,
service, validator, job, policy, event, migration or seeder. `toxi
doctor` checks the environment. See the [CLI guide](cli.md).

## Next

- [Bring your own everything](bring-your-own.md) for sqlx, diesel, sea-orm
  or no ORM at all
- [Database](database.md) for the built-in ORM
- [Templating](templating.md) and [Static files](static-files.md)
- [Authentication](authentication.md), [Authorization](authorization.md),
  [API keys](api-keys.md)
- [Background jobs](background-jobs.md)
- [Real-time](realtime.md)
- [Fullstack](fullstack.md) puts the pieces together
