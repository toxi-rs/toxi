<p align="center">
  <img src="logo/toxi.svg" alt="Toxi" width="400"/>
</p>

# Toxi

A Rust web framework for APIs, services and full-stack apps, built on
hyper and tokio.

Twenty crates, one version number. The facade pulls in the ones you ask
for and nothing else.

## Install

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

`toxi = "4"` is `database`, `auth`, `templates` and `utils`.
`features = ["full"]` turns on every optional crate. `default-features =
false` leaves HTTP, routing and extractors.

## Hello

```rust,no_run
use toxi::prelude::*;

async fn hello() -> Response {
    Response::text("Hello, Toxi!")
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().get("/", hello);
    app.run().await
}
```

```bash
cargo run
curl localhost:3000/
```

## A JSON route

```rust,no_run
use toxi::prelude::*;

#[derive(Serialize)]
struct User {
    id: i64,
    name: String,
}

async fn list_users() -> Result<Response> {
    let users = vec![
        User { id: 1, name: "Ann".into() },
        User { id: 2, name: "Bo".into() },
    ];
    Ok(Response::json(&users))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().get("/api/users", list_users);
    app.run().await
}
```

## Guides

- [Getting started](guides/getting-started.md), routing, extractors,
  handler return types, state, middleware, features
- [Bring your own everything](guides/bring-your-own.md), Toxi with sqlx,
  diesel, sea-orm or no ORM
- [Database](guides/database.md), the built-in ORM and migrations
- [Templating](guides/templating.md) and [static files](guides/static-files.md)
- [Authentication](guides/authentication.md),
  [authorization](guides/authorization.md),
  [API keys](guides/api-keys.md)
- [Background jobs](guides/background-jobs.md)
- [Real-time](guides/realtime.md), WebSockets, SSE and pub/sub
- [Fullstack](guides/fullstack.md), the pieces in one app
- [CLI](guides/cli.md), `toxi new`, `generate`, `migrate`, `dev`

## Reference

- [Architecture](architecture/overview.md), how a request moves through
  the framework
- [Breaking changes in 4.0.0](../BREAKING-4.0.0.md)
- [Changelog](../CHANGELOG.md)
- [API documentation](https://docs.rs/toxi)
- [rust-toxi.dev](https://rust-toxi.dev/docs/toxi), the full reference,
  one section per crate

## Scaffolding

```bash
curl -fsSL https://rust-toxi.dev/cli.sh | sh   # or: cargo install toxi-cli

toxi new myapp --type bare       # one main.rs, nothing prescribed
toxi new myapp --type api        # REST layout with models and migrations
toxi new myapp --type fullstack  # the above plus templates and public/

cd myapp
toxi dev
```

`--type bare` is the shortest route to a working server and the best
place to start reading.
