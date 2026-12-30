# toxi

A web framework for Rust. One crate gives you routing, an ORM for SQLite,
PostgreSQL and MySQL, authentication, templates, WebSockets, background
jobs, caching, file storage and email. Turn off what you do not need, or
use any piece on its own as a separate crate.

## Install

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

The default features are `database`, `auth`, `templates` and `utils`. Add
`features = ["full"]` for everything. See [Features](#features).

The `toxi` command line tool scaffolds projects, runs migrations and more:

```text
curl -fsSL https://rust-toxi.dev/cli.sh | sh   # or: cargo install toxi-cli
toxi new my-app
```

## Quick start

```rust,no_run
use toxi::prelude::*;

async fn hello(_req: Request) -> Result<Response> {
    Ok(Response::text("Hello, Toxi!"))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::load().unwrap());
    app.router_mut().get("/", hello);
    app.run().await
}
```

`Config::load()` reads `toxi.toml` and environment variables. Values in
`toxi.toml` can refer to environment variables as `$NAME`, `${NAME}` or
`${NAME:-default}`.

## Use your own data layer

Toxi's ORM is optional. The router, extractors, middleware and error type
work with any database library: sqlx, diesel, sea-orm, an HTTP API, or your
own code.

```toml
# HTTP, routing and extractors only.
toxi = { version = "4", default-features = false }

# Add auth (JWT, sessions, password hashing) without the ORM.
toxi = { version = "4", default-features = false, features = ["auth"] }

# Or use the core crate directly.
toxi-core = "4"
```

A handler can return a plain `Response`, your own error type, or
`AnyResult<Response>` to use `?` on any error:

```rust,no_run
use toxi::prelude::*;

#[derive(Serialize, sqlx::FromRow)]
struct Widget {
    id: i64,
    name: String,
}

async fn health() -> Response {
    Response::json_val(json!({"status": "ok"}))
}

async fn show(State(pool): State<SqlitePool>) -> AnyResult<Response> {
    let w: Widget = sqlx::query_as("select id, name from widgets where id = 1")
        .fetch_one(&pool)
        .await?;
    Ok(Response::json(w))
}
```

`AnyResult` answers 500. Use `Error::with_status(StatusCode::CONFLICT, err)`
to choose the status. For your own error type, implement
`From<MyError> for toxi::Error` and return `Result<Response, MyError>`.

`toxi new <name> --type bare` creates a project like this: one `main.rs`,
no ORM and no migrations.

## Common tasks

| Task | Guide |
| --- | --- |
| Build your first app | [Getting started](https://github.com/toxi-rs/toxi/blob/main/docs/guides/getting-started.md) |
| Models, queries and migrations | [Database](https://github.com/toxi-rs/toxi/blob/main/docs/guides/database.md) |
| Use sqlx, diesel or sea-orm instead | [Bring your own](https://github.com/toxi-rs/toxi/blob/main/docs/guides/bring-your-own.md) |
| Log users in | [Authentication](https://github.com/toxi-rs/toxi/blob/main/docs/guides/authentication.md) |
| Roles and permissions | [Authorization](https://github.com/toxi-rs/toxi/blob/main/docs/guides/authorization.md) |
| API keys | [API keys](https://github.com/toxi-rs/toxi/blob/main/docs/guides/api-keys.md) |
| Server-rendered pages | [Templating](https://github.com/toxi-rs/toxi/blob/main/docs/guides/templating.md) |
| Serve static files | [Static files](https://github.com/toxi-rs/toxi/blob/main/docs/guides/static-files.md) |
| A full app with forms and uploads | [Full-stack app](https://github.com/toxi-rs/toxi/blob/main/docs/guides/fullstack.md) |
| WebSockets and server-sent events | [Realtime](https://github.com/toxi-rs/toxi/blob/main/docs/guides/realtime.md) |
| Background jobs | [Background jobs](https://github.com/toxi-rs/toxi/blob/main/docs/guides/background-jobs.md) |
| The `toxi` command | [CLI](https://github.com/toxi-rs/toxi/blob/main/docs/guides/cli.md) |

## Features

| Feature | Adds |
| --- | --- |
| `database` | ORM, migrations, `Model` derive, and database-backed roles, permissions and API keys. Default |
| `auth` | JWT, sessions, password hashing, 2FA. Default |
| `templates` | Server-side templates and static files. Default |
| `utils` | String, date and validation helpers. Default |
| `auth-oauth2` | OAuth2 client and provider |
| `auth-redis` | Redis session store |
| `queue` | Background jobs, in memory |
| `queue-postgres` | The PostgreSQL queue backend |
| `queue-redis` | The Redis queue backend |
| `cache` | In-memory cache |
| `cache-redis` | Redis cache |
| `realtime` | WebSocket rooms, presence and SSE |
| `mail` | Email over SMTP |
| `storage` | File storage on local disk |
| `storage-s3` | S3 storage |
| `graphql` | GraphQL. With `database`, the context can carry the database |
| `openapi` | OpenAPI 3.1 written from your routes, with a docs page |
| `plugin` | Plugins |
| `security` | Encryption, hashing, HMAC signing, secure tokens, HTML escaping |
| `security-sanitize` | `sanitize_html` and `strip_tags`, on ammonia. Turns on `security` |
| `ws` | WebSocket messages |
| `multipart` | File uploads |
| `client` | Outbound HTTP client with retries and a circuit breaker |
| `grpc` | gRPC server and client. Not in `full` |
| `lambda` | AWS Lambda runtime |
| `serverless` | Run a `Router` as a Vercel Function. Off by default, not in `full` |
| `idle-exit` | `Server::exit_when_idle`, for hosts that restart a stopped machine on the next request. Off by default, not in `full` |
| `http3` | HTTP/3. Not in `full` |
| `webtransport` | WebTransport sessions over HTTP/3. Not in `full` |
| `acme` | Automatic HTTPS: certificates from Let's Encrypt, renewed for you. Not in `full` |
| `tower-http-full` | All tower-http layers, including `CompressionLayer` |
| `sqlx-full` | sqlx's `query!`, `query_as!` and `migrate!` macros |
| `tls-ring` | TLS with ring. Used unless you pick `tls-aws-lc` |
| `tls-aws-lc` | TLS with aws-lc-rs (needs cmake and a C compiler) |
| `full` | Everything above except `grpc`, `lambda`, `serverless`, `idle-exit`, `http3`, `webtransport`, `acme` and `tls-aws-lc` |

## Upgrading from 3.x

The default feature set is smaller in 4.0. If your 3.x code used queue,
cache, realtime, mail, storage, graphql, plugin or security, either enable
those features or use `full`. For `sanitize_html` and `strip_tags`, the
feature is `security-sanitize`:

```toml
toxi = { version = "4", features = ["full"] }
```

Some features are now separate:

- OAuth2 is `auth-oauth2` and the Redis session store is `auth-redis`.
- S3 is `storage-s3`; `storage` is local disk only.
- `RedisCache` is `cache-redis`; `cache` is in memory only.
- The Postgres and Redis queue backends are `queue-postgres` and
  `queue-redis`; `queue` is in memory only.
- `graphql` no longer brings a database driver. `database` alongside it
  gives the context its database handle.
- `middleware::tower_http::*` and `prelude::CompressionLayer` need
  `tower-http-full`. `Compress` and `CompressLayer` work without it.
- `sqlx::query!`, `query_as!` and `migrate!` through `toxi::db::sqlx` need
  `sqlx-full`.

Two signatures changed: `QueryBuilder::build()` returns a `Result`, and
`RequireRole::check` and `RequirePermission::check` return `Granted`
instead of `bool`.

See
[BREAKING-4.0.0.md](https://github.com/toxi-rs/toxi/blob/main/BREAKING-4.0.0.md)
for the full list.

## The crates

`toxi-core`, `toxi-db`, `toxi-auth`, `toxi-middleware`, `toxi-config`,
`toxi-macros`, `toxi-utils`, `toxi-template`, `toxi-realtime`, `toxi-queue`,
`toxi-cache`, `toxi-storage`, `toxi-mail`, `toxi-openapi`, `toxi-graphql`,
`toxi-plugin`, `toxi-security`, `toxi-testing`, `toxi-cli`.

[API docs](https://rust-toxi.dev/docs/toxi) ·
[Repo](https://github.com/toxi-rs/toxi) ·
[Changelog](https://github.com/toxi-rs/toxi/blob/main/CHANGELOG.md)
