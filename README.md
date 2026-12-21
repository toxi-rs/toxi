# toxi

A web framework for Rust. Routing, an ORM over hand-written SQL that runs on
SQLite, PostgreSQL and MySQL, auth, templates, WebSockets, jobs, cache,
storage and mail, in one crate. Each piece is also its own crate if you want
less.

```toml
[dependencies]
toxi = "4"
```

```rust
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

## Bring your own everything

Batteries included, batteries removable. Nothing in the request path, the
extractors, the middleware, the router or the error type knows what
`toxi-db` is, so any data layer works: sqlx, diesel, sea-orm, rbatis, a
REST client, your own code, something that does not exist yet.

```toml
# HTTP, routing and extractors. No ORM, no auth, no templates.
toxi = { version = "4", default-features = false }

# Auth without the ORM: JWT, sessions, OAuth2, password hashing.
toxi = { version = "4", default-features = false, features = ["auth"] }

# Or skip the facade and take the one crate.
toxi-core = "4"
```

A handler returns the response when it cannot fail, its own error type
when it can, or `AnyResult<Response>` when it wants `?` to work on an
error Toxi has never heard of:

```rust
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

`AnyResult` answers 500. `Error::with_status(StatusCode::CONFLICT, err)`
picks the status for a foreign error and keeps it in the source chain.
For a domain error type, `impl From<MyError> for toxi::Error` and return
`Result<Response, MyError>` instead.

`toxi new <name> --type bare` scaffolds exactly this project: one
`main.rs`, no ORM, no migrations directory, no prescribed layout.

## Read this before upgrading from 3.x

`default` is lean in 4.0.0. It is `database`, `auth`, `templates` and
`utils`, and nothing else. Queue, cache, realtime, mail, storage, graphql,
plugin and security all left it, so `toxi = "4"` on its own will not compile
3.x code that used them.

One line puts the old surface back:

```toml
[dependencies]
toxi = { version = "4", features = ["full"] }
```

Three more things moved behind features of their own, and `full` includes
all of them:

- OAuth2 is `auth-oauth2` and the Redis session store is `auth-redis`.
  `auth` alone no longer brings either.
- S3 is `storage-s3`. `storage` is local disk only.
- tower-http is cut back to `cors`, so `middleware::tower_http::*` and
  `prelude::CompressionLayer` need `tower-http-full`. `Compress` and
  `CompressLayer`, the ones that actually wrap a Toxi handler, are not
  affected and are the better choice anyway.
- `sqlx::query!`, `query_as!` and `migrate!` through `toxi::db::sqlx` need
  `sqlx-full`. Compile-time SQL checking is the most expensive part of sqlx
  to build and the framework does not use it.

Two signatures changed. `QueryBuilder::build()` returns a `Result`, because
a rejected identifier used to disappear from the statement instead of
failing. `RequireRole::check` and `RequirePermission::check` return
`Granted` rather than `bool`, so the answer cannot be thrown away by a `?`.

`grpc` on toxi-core is new and off by default. `http3` works properly for
the first time in 4.0.0 and is deliberately not in `full`, because quinn and
h3 dominate a cold build.

The full list is in
[BREAKING-4.0.0.md](https://github.com/toxi-rs/toxi/blob/main/BREAKING-4.0.0.md),
and the sub-crate changelogs carry the security fixes behind this release.

## Features

| feature | gives you |
|---|---|
| `database` | toxi-db and the `Model` derive, and toxi-auth's roles, permissions and API keys. Default |
| `auth` | toxi-auth: JWT, sessions, OAuth2, hashing. Default |
| `auth-oauth2` | the OAuth2 client and provider |
| `auth-redis` | `RedisSessionStore`, `SessionManager::new_redis` |
| `templates` | toxi-template. Default |
| `utils` | toxi-utils. Default |
| `queue` | toxi-queue |
| `cache` | toxi-cache |
| `realtime` | toxi-realtime |
| `mail` | toxi-mail |
| `storage` | toxi-storage, local disk |
| `storage-s3` | the S3 backend as well |
| `graphql` | toxi-graphql |
| `plugin` | toxi-plugin |
| `openapi` | toxi-openapi |
| `security` | toxi-security |
| `ws` | WebSocket frames in toxi-core |
| `multipart` | the `Multipart` extractor for file uploads |
| `client` | `toxi::client`: outbound HTTP, pooled and keep-alive, deadlines on by default, retry and a circuit breaker when you ask |
| `grpc` | unary gRPC in toxi-core, server and client, with deadline propagation and `grpc.health.v1`. Not in `full` |
| `tower-http-full` | every tower-http layer, `CompressionLayer` |
| `sqlx-full` | `query!`, `query_as!`, `migrate!` |
| `http3` | HTTP/3 over QUIC. Not in `full` |
| `full` | everything above except `http3` and `grpc` |
| `minimal` | nothing. An empty marker, so pair it with `default-features = false` for the server, the router and config and no more |

## The crates

`toxi-core`, `toxi-db`, `toxi-auth`, `toxi-middleware`, `toxi-config`,
`toxi-macros`, `toxi-utils`, `toxi-template`, `toxi-realtime`, `toxi-queue`,
`toxi-cache`, `toxi-storage`, `toxi-mail`, `toxi-openapi`, `toxi-graphql`,
`toxi-plugin`, `toxi-security`, `toxi-testing`, `toxi-cli`.

[Docs](https://rust-toxi.dev/docs/toxi) ·
[Repo](https://github.com/toxi-rs/toxi) ·
[Changelog](https://github.com/toxi-rs/toxi/blob/main/CHANGELOG.md)
