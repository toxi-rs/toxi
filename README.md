# toxi

The Toxi web framework in one crate. Routing, ORM, auth, templates,
WebSockets, queues, cache, storage and mail. Each piece also lives in its
own crate if you want less.

Default is lean. It gives you routing, the ORM, auth, templates and the
helpers, and nothing else:

```toml
[dependencies]
toxi = "4"
```

Everything, which is what 3.x gave you, and the one line most people
upgrading want:

```toml
[dependencies]
toxi = { version = "4", features = ["full"] }
```

Coming from 3.x, read the migration guide first:
<https://rust-toxi.dev/docs/4.0.0/migration>. Queue, cache, realtime,
mail, storage, graphql, plugin and security left `default` in 4.0.0, so
`toxi = "4"` on its own will not compile 3.x code that used them.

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

Crates: `toxi-core`, `toxi-db`, `toxi-auth`, `toxi-realtime`,
`toxi-queue`, `toxi-cache`, `toxi-storage`, `toxi-template`,
`toxi-openapi`, `toxi-graphql`, `toxi-middleware`, `toxi-security`,
`toxi-utils`, `toxi-plugin`, `toxi-macros`, `toxi-cli`, `toxi-config`,
`toxi-testing`, `toxi-mail`.
