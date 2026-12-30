# Breaking and behaviour changes for 4.0.0

Toxi 4.0 is faster, does more in one binary, and builds smaller by default.
This page lists what to change when upgrading from 3.x, including behaviour
changes that still compile.

## The one line answer

```toml
# 3.x
toxi = "3"

# 4.0.0, roughly the old surface
toxi = { version = "4", features = ["full"] }
```

`full` turns on every optional crate, the OAuth2 and Redis parts of auth, the S3
backend, every tower-http layer and the sqlx macros. If that is what you want,
you are done, and the rest of this file is for people taking the lean build.

A default build compiles fewer crates, uses less peak memory and leaves a
smaller target directory.

## Bring your own everything

Batteries included means batteries removable. Nothing in the request path,
the extractors, the middleware, the router or the error type knows what
toxi-db is, and a handler can now carry an error from a library Toxi has
never heard of.

```toml
# HTTP, routing and extractors. No ORM, no auth, no templates.
toxi = { version = "4", default-features = false }

# Auth without the ORM: JWT, sessions, OAuth2, password hashing.
toxi = { version = "4", default-features = false, features = ["auth"] }
```

### A handler's error type

```rust
// 3.x: every handler returned the framework's error, and `?` on a
// sqlx, diesel or sea-orm error did not compile. You wrote this:
async fn show(State(pool): State<SqlitePool>) -> Result<Response> {
    let row = sqlx::query_as("select ...").fetch_one(&pool).await
        .map_err(Error::internal)?;
    Ok(Response::json(row))
}

// 4.0.0: three ways, pick one.

// your own error type, straight out of the handler
async fn show(State(pool): State<SqlitePool>) -> Result<Response, MyError> { ... }

// any error at all, and `?` works with no From impl anywhere
async fn show(State(pool): State<SqlitePool>) -> AnyResult<Response> {
    let row = sqlx::query_as("select ...").fetch_one(&pool).await?;
    Ok(Response::json(row))
}

// a handler that cannot fail returns the response
async fn health() -> Response {
    Response::json_val(json!({"status": "ok"}))
}
```

`Result<Response, E>` works for any `E: Into<Error>`, so
`impl From<MyError> for toxi::Error` is all a domain error type needs, and
it chooses its own status. `AnyResult<Response>` needs nothing at all and
answers 500; a Toxi `Error` put through it keeps its own status, so
`Err(Error::NotFound(..))?` is still a 404. For a foreign error that should
not be a 500, `Error::with_status(StatusCode::CONFLICT, err)` picks the
status and keeps the source in the chain.

### Auth without the ORM

```toml
# 3.x: `auth` implied `database` on the facade, and toxi-auth always
# depended on toxi-db.
toxi = { version = "3", features = ["auth"] }   # compiles toxi-db too

# 4.0.0
toxi = { version = "4", default-features = false, features = ["auth"] }
```

Without `database`, toxi-auth gives you JWT, sessions (in memory and
Redis), OAuth2, Argon2 hashing, the `Role` and `Permission` types and the
TOTP maths, and the role guards and API key middleware over a
`RoleStore` or `ApiKeyStore` you implement for your own ORM. What it does
not give you is the toxi-db side: the toxi-db implementations of those
traits, `AuthorizationService`, the `ApiKey` helpers that write rows, the
token stores in `security`, and `Role::permissions` /
`Role::has_permission`. `toxi = { version = "4" }` is unchanged:
`database` turns toxi-auth's `database` back on.

Using toxi-auth directly, the feature is on by default, so only a lean
build has to say anything:

```toml
toxi-auth = { version = "4", default-features = false, features = ["redis", "oauth2"] }
```

## Features you now have to ask for

| what you used | 3.x | 4.0.0 |
|---|---|---|
| queue, cache, realtime, mail, storage, graphql, plugin, security | in `default` | opt in, or `full` |
| OAuth2 client and provider | `auth` | `auth-oauth2` |
| `RedisSessionStore`, `SessionManager::new_redis` | `auth` | `auth-redis` |
| S3 storage backend | `storage` | `storage-s3` |
| tower-http layers past `cors`, `prelude::CompressionLayer` | always | `tower-http-full` |
| `sqlx::query!`, `query_as!`, `migrate!` | always | `sqlx-full` |
| `RateLimiter::with_db` | always | `database` on the facade, `db-rate-limit` on toxi-middleware |
| `RedisCache` | `cache` | `cache-redis` on the facade, `redis` on toxi-cache |
| `PostgresBackend`, `prelude::PostgresBackend` | `queue` | `queue-postgres` on the facade, `postgres` on toxi-queue |
| `RedisBackend` | `queue` | `queue-redis` on the facade, `redis` on toxi-queue |
| `graphql::Context::with_database` | `graphql` | `graphql` with `database` on the facade, `database` on toxi-graphql |
| `sanitize_html`, `strip_tags` | `security` | `security-sanitize` on the facade, `sanitize` on toxi-security |

### New in 4.0.0, off until you ask

Nothing here changes an existing app. Each is a feature on the facade that
passes through to toxi-core, or plain API.

| feature or API | what it adds |
|---|---|
| `http3` | an HTTP/3 server on QUIC beside the TLS listener |
| `webtransport` | WebTransport sessions on the HTTP/3 server (`Http3Server::webtransport`) |
| `acme` | `SecureServer::auto_tls`: certificates from Let's Encrypt or any ACME directory, cached and renewed |
| `grpc` | gRPC server and client over the existing h2 paths |
| `client` | a pooled outbound HTTP client with deadlines, retries and a circuit breaker |
| `lambda` | `serverless::serve` and `serve_events` for AWS Lambda |
| `serverless` | `serverless::vercel::serve` for Vercel Functions |
| `idle-exit` | `Server::exit_when_idle`, for hosts that start a machine on the next request |
| `openapi` | an OpenAPI 3.1 document and docs page from your routes |
| `ws`, `multipart` | WebSocket sockets and streamed file uploads |
| unix sockets (no feature) | `Server::listen("unix:/path")` serves on a socket file, on unix |
| `HttpService` (no feature) | `Server::new` takes any `HttpService`: a `Router`, or a router under tower and tower-http layers. Existing `Server::new(router)` calls are unchanged |

### Default feature set

```toml
# 3.x: default was full
toxi = "3"

# 4.0.0: default is database, auth, templates, utils
toxi = { version = "4", features = ["queue", "cache", "realtime"] }
```

### OAuth2 and Redis sessions

```toml
# 3.x
toxi = { version = "3", features = ["auth"] }

# 4.0.0
toxi = { version = "4", features = ["auth", "auth-oauth2", "auth-redis"] }
```

Using toxi-auth directly:

```toml
# 3.x
toxi-auth = "3"

# 4.0.0, both features are on by default here, so this is only for the lean build
toxi-auth = { version = "4", default-features = false }
```

### S3 storage

```toml
# 3.x, s3 was a default feature
toxi-storage = "3"

# 4.0.0
toxi-storage = { version = "4", features = ["s3"] }
```

Through the facade, `storage` becomes `storage-s3`.

### tower-http layers and CompressionLayer

```toml
# 3.x
toxi = { version = "3", features = ["full"] }

# 4.0.0
toxi = { version = "4", features = ["tower-http-full"] }
```

`toxi::prelude::CompressionLayer` and `toxi::middleware::tower_http::*` are
behind that feature. `Compress` and `CompressLayer`, which are the ones that
actually wrap a Toxi handler, are not, and they are the better choice.

### sqlx macros

```toml
# 3.x
toxi = { version = "3", features = ["database"] }

# 4.0.0
toxi = { version = "4", features = ["sqlx-full"] }
```

Compile time SQL checking is the most expensive part of sqlx to build, which is
why it is opt in now. Nothing changes for `toxi_db::query` and the `_sql`
methods, which is how the framework itself talks to the database.

### Redis cache, queue backends, GraphQL and the database

`cache`, `queue` and `graphql` are the light versions now: an in-memory
cache, an in-memory queue, and GraphQL with no database driver. The
persistent backends are features of their own, so a build compiles only the
driver it talks to.

```toml
# 3.x
toxi = { version = "3", features = ["cache", "queue", "graphql"] }

# 4.0.0, the same backends
toxi = { version = "4", features = ["cache-redis", "queue-postgres", "queue-redis", "graphql", "database"] }
```

Using the crates directly:

```toml
toxi-cache = { version = "4", features = ["redis"] }
toxi-queue = { version = "4", features = ["postgres", "redis"] }
toxi-graphql = { version = "4", features = ["database"] }
```

`full` turns all of them on.

### RateLimiter::with_db

```toml
# 3.x
toxi-middleware = "3"

# 4.0.0, on by default here, so this is only if you turned defaults off
toxi-middleware = { version = "4", features = ["db-rate-limit"] }
```

Through the facade it comes with `database`, which is on by default.

## Will not compile

| what | crate | why |
|---|---|---|
| `extract::Body<T>` is `extract::RawBody<T>` | toxi-core, toxi | `Body` at the crate root and in the prelude is the body type every request and response carries |
| `Job::name` is `fn name() -> &'static str` | toxi-queue | a registry maps a stored name back to a type before it has an instance to ask. An `impl Job` that overrides it drops the `&self` |
| `QueueBackend::fail` returns `Failure` | toxi-queue | the backend decides between another attempt and the dead letter queue, so it is the only thing that can say which gauge moved. An external backend has to report `Requeued`, `DeadLettered` or `Unknown` |
| `reclaim` is a required method on `QueueBackend` | toxi-queue | there is no default, so a backend outside the crate says what it does with abandoned jobs |
| `RequireRole::new`, `RequirePermission::new` and `ApiKeyMiddleware::new` take `impl RoleStore` / `impl ApiKeyStore` | toxi-auth | so they work over any ORM. `Arc<dyn Database>`, `DbPool` and `Arc<DbPool>` still compile unchanged. A type of your own that implements `Database` needs `RoleStore` or `ApiKeyStore` too, or wrap it in `Arc<dyn Database>` |
| `RequireRole::check` and `RequirePermission::check` return `Granted` | toxi-auth | `Granted` is `#[must_use]`, so `guard.check(&req).await?;` warns instead of dropping the answer. Use `require()` to refuse, or `check()?.granted()` to inspect |
| the request id in `http::Extensions` is `RequestId`, not `String` | toxi-middleware | extensions are keyed by type, and a dedicated type keeps the id apart from any other `String` a layer stores |
| `GraphQLHandler` is generic over the root types | toxi-graphql | so it serves an application's own schema. The context comes from `Q::Context`; `with_context` covers a context with no `Default` |
| `ResolverExtension` and `ResolverRegistry` are generic over the context | toxi-graphql | so they work with an application's own context |
| `PluginLoader::load_from_file` and `load_from_directory` are `unsafe` and not `async` | toxi-plugin | they run native code out of a shared library, and none of the work is asynchronous. `PluginManager::load_plugins_from_directory` likewise |
| `PluginConfig::auto_reload` is gone | toxi-plugin | remove the field from your config |
| `PluginManager::load_plugins_from_directory` returns `LoadReport`, `PluginLoader::load_from_directory` returns `DirectoryLoad` | toxi-plugin | the new types carry what loaded and a `LoadFailure` (path and error) per library that did not, and one bad library no longer stops the directory. See below |
| `RealtimeError` has a new `ChannelMismatch` variant | toxi-realtime | only an exhaustive `match`. Add an arm or a `_` |
| `RealtimeError::ChannelNotFound` is gone | toxi-realtime | no call returned it: `publish` and `subscribe` create a channel on first use, and `subscriber_count` answers `None` for one that does not exist. Delete match arms that name it |
| a `Router` as a `tower::Service` answers `http::Response<Body>`, not `ToxiResponse`, and takes `http::Request<B>` for any body of bytes | toxi-core, toxi | so tower-http layers wrap it directly. Middleware of your own written as `S: Service<Request, Response = ToxiResponse>` asks for `S::Response: IntoServiceResponse` instead and wraps the call in `service::normalize`; see `toxi_core::service`. Handlers and `Router::handle` are unchanged. A `ServiceExt` adapter called on a router needs the request type named, `ServiceExt::<Request>::map_response(router, ..)` |
| toxi middleware layers (`LoggerLayer`, `RequestIdLayer`, `AuthLayer` and the rest) answer `http::Response<Body>` | toxi-middleware, toxi-auth | code that called one directly and used a `ToxiResponse`-only method on the result, such as `into_inner()`, drops that call |
| `RedisCache`, `toxi_cache::redis` and `CacheError::Redis` are behind `redis` | toxi-cache | `cache-redis` on the facade |
| `PostgresBackend`, `RedisBackend` and their modules are behind `postgres` and `redis` | toxi-queue | `queue-postgres` and `queue-redis` on the facade. `prelude::PostgresBackend` needs `queue-postgres` |
| `graphql::Context::database` and `with_database` are behind `database` | toxi-graphql | off by default on the crate now, and `database` on the facade turns it on |
| `CacheStats` carries `evictions` | toxi-cache | a value built field by field needs the extra field |
| toxi-testing no longer depends on toxi-db | toxi-testing | a test build stops compiling the Postgres, MySQL and SQLite drivers it never used. Depend on toxi-db directly if a test needs it |
| `QueryBuilder::build()` returns `Result<String, OrmError>` | toxi-db | identifiers are checked, and dropping a rejected clause would silently widen the query |
| `escape_sql_literal` takes a `DatabaseType` | toxi-db | internal, listed for completeness |
| `Body` is a concrete enum, not `BoxBody` | toxi-core | carried over from 3.2.0 |
| `RedisSessionStore` and `SessionManager::new_redis` are behind `redis` | toxi-auth | the facade asks for it with `auth-redis` |
| the `oauth2` module is behind `oauth2` | toxi-auth | the facade asks for it with `auth-oauth2` |
| `RateLimiter::with_db` is behind `db-rate-limit` | toxi-middleware | on by default on the crate, comes with `database` on the facade |
| `CompressionLayer` is behind `tower-http-full` | toxi-middleware, toxi | `Compress` is unaffected |
| `sqlx::query!`, `query_as!`, `migrate!` through `toxi_db::sqlx` are behind `sqlx-full` | toxi-db, toxi | |
| `S3Storage` and the `s3` module are behind `s3` | toxi-storage | `storage-s3` on the facade |
| a closure handler with a bare `Ok(..)` and no declared return type | toxi-core | the handler output is generic now, so the error type no longer infers |
| `AuthorizationService`, `RequireRole`, `RequirePermission`, `ApiKey`, `ApiKeyMiddleware`, the `security` token stores and `Role::permissions` are behind `database` | toxi-auth | on by default on the crate, and `database` on the facade turns it on |
| `sanitize_html` and `strip_tags` need a feature | toxi-security | `security-sanitize` on the facade, `sanitize` on the crate. `security` alone keeps encryption, hashing, HMAC, tokens and `escape_html` |
| `SecurityError` has a new `WeakKey` variant | toxi-security | only an exhaustive `match` on the enum. Add an arm or a `_` |
| `WebSocketConnection::new` returns `(Self, Subscription)` | toxi-realtime | in place of `(Self, broadcast::Receiver<Message>)`. See below |
| `WebSocketError` has a new `Closed` variant | toxi-realtime | only an exhaustive `match`. Add an arm or a `_` |
| `render_ignition_error` is gone | toxi-core | error responses are JSON on every path |
| `Router::with_cors` is gone | toxi-core | move the call to `Server::with_cors` or `SecureServer::with_cors`, which also reach error responses |
| `impl_handler_for_fn!` is no longer exported | toxi-core, toxi | the orphan rule (E0210) refuses the impl it writes outside toxi-core. Past twelve extractors, bundle some into one `FromRequest` type |
| `two_factor::generate_provisioning_uri` returns `Result<String>` | toxi-auth | a secret not in the form `generate_secret` issues is an error, since it cannot produce a working URI |
| the relation methods return `OrmResult` | toxi-macros | the code `#[has_many]` and `#[has_one]` generate returns `OrmResult` for both the lazy and the eager halves, so both share one error type |

Fix for `QueryBuilder`:

```rust
// 3.x
let sql = qb.select(&["id", "name"]).where_eq("id", "1").build();

// 4.0.0
let sql = qb.select(&["id", "name"]).where_eq("id", "1").build()?;
```

A rejected identifier is an error, so the statement is never built without the
clause you asked for.

Fix for a closure handler:

```rust
// 3.x
router.get("/", || async { Ok(Response::text("hi")) });

// 4.0.0
router.get("/", || async { Response::text("hi") });
```

A handler that cannot fail returns the response directly.

### Loading a plugin directory

```rust
// 3.x
let count = manager.load_plugins_from_directory("plugins").await?;

// 4.0.0
let report = unsafe { manager.load_plugins_from_directory("plugins")? };
for failure in &report.failures {
    eprintln!("skipped {}: {}", failure.path.display(), failure.error);
}
let count = report.registered.len();
```

A library that fails to load, or declares an id that is already taken, is
reported and skipped; the rest of the directory still loads.

### QueueBackend::reclaim

Every `impl QueueBackend` outside this crate has to add one method. The three
backends in the crate implement it already.

```rust
// 3.x
#[async_trait]
impl QueueBackend for MyBackend {
    async fn dequeue(&self) -> Result<Option<JobWrapper>> { .. }
    async fn complete(&self, job_id: &str) -> Result<()> { .. }
    // ..
}

// 4.0.0
#[async_trait]
impl QueueBackend for MyBackend {
    async fn dequeue(&self) -> Result<Option<JobWrapper>> { .. }
    async fn complete(&self, job_id: &str) -> Result<()> { .. }
    // ..

    async fn reclaim(&self, older_than: std::time::Duration) -> Result<u64> {
        // Put every job that has been running longer than `older_than`
        // back to pending, and return how many moved.
    }
}
```

There is no default, so that a job abandoned by a killed worker is always
handled. If your backend cannot hand jobs back, write `Ok(0)` yourself so the
decision is in your code.

`Worker` now sweeps on a 15 minute window by default and will call this. If
your jobs run longer than that, raise it with `Worker::reclaim_after`, or turn
the sweep off with `Worker::no_reclaim`, otherwise a job that is still being
worked on gets handed to a second worker as well.

### The WebSocket connection buffer

The application sizes a connection's buffer, and a reader that falls behind
is told so in the ordinary result.

```rust
// 3.x
let (conn, mut rx) = WebSocketConnection::new(None);
loop {
    match rx.recv().await {
        Ok(msg) => send(msg).await,
        // A gap in the stream arrives as an error.
        Err(RecvError::Lagged(n)) => log::warn!("{n} dropped"),
        Err(RecvError::Closed) => break,
    }
}
```

```rust
// 4.0.0
let (conn, mut sub) = WebSocketConnection::with_capacity(None, 1024);
while let Ok(item) = sub.recv().await {
    match item {
        Received::Message(msg) => send(msg).await,
        // Not an error: the connection is fine and messages are still
        // coming. Use it to resynchronise the client.
        Received::Lagged { count } => resend_snapshot(count).await,
    }
}
```

The smallest possible migration keeps the old loop:

```rust
let (conn, sub) = WebSocketConnection::new(None);
let mut rx = sub.into_inner();
```

`WebSocketConnection::new` still buffers `DEFAULT_CHANNEL_CAPACITY`, which is
100, so nothing changes about what is kept unless you ask for more.

### toxi-openapi document types

The maps in the document types are `BTreeMap` now, so the JSON comes out
in the same order every run. `Schema` has `Ref` and `Json` variants so
it reads back what it wrote, and `ToSchema` is implemented for every
`JsonSchema` type.

```rust,ignore
// 3.x
let mut paths: HashMap<String, PathItem> = spec.paths;
impl ToSchema for UserId { fn schema() -> Schema { Schema::integer() } }

// 4.0.0
let mut paths: BTreeMap<String, PathItem> = spec.paths;
#[derive(JsonSchema)]
struct UserId(u64);
```

A `match` on `Schema` needs arms for `Schema::Ref` and `Schema::Json`.
`Schema::object` takes any iterator of pairs, so passing a `HashMap` still
works. Most apps do not need to write a document by hand:
`router.openapi("/openapi.json")` writes it from the routes.

## The sanitizer in toxi-security

`sanitize_html` and `strip_tags` are behind a feature now. They keep their
signatures and change their output.

```toml
# 3.x
toxi = { version = "3", features = ["security"] }

# 4.0.0
toxi = { version = "4", features = ["security-sanitize"] }

# or the crate on its own
toxi-security = { version = "4", features = ["sanitize"] }
```

`security` alone is encryption, hashing, HMAC, tokens and `escape_html`,
without ammonia and its HTML parser. `full` includes `security-sanitize`.

Both run on [`ammonia`](https://docs.rs/ammonia), which parses with
html5ever the way a browser does.

```rust
// 3.x
sanitize_html(r#"<img src=x onerronclick="x"or=alert(1)>"#);
// "<img src=x onerror=alert(1)>"
sanitize_html(r#"<a href="javascrjavascript:ipt:alert(1)">x</a>"#);
// "<a href=\"javascript:alert(1)\">x</a>"

// 4.0.0
sanitize_html(r#"<img src=x onerronclick="x"or=alert(1)>"#);
// "<img src=\"x\">"
sanitize_html(r#"<a href="javascrjavascript:ipt:alert(1)">x</a>"#);
// "<a rel=\"noopener noreferrer\">x</a>"
```

The allowlist is the other visible change. 4.0.0 keeps a named list of tags
and drops the rest, where 3.x removed six tags by name and kept the others.

```rust
// 3.x
sanitize_html(r#"<marquee ontoggle="x">hi</marquee>"#);
// "<marquee ontoggle=\"x\">hi</marquee>"

// 4.0.0 keeps the words
// "hi"
```

What survives: common formatting, lists, tables, headings, `div`, `span`,
`img`, and `a` with http, https, mailto, tel and a short list of other non
scripting schemes. Links come back with `rel="noopener noreferrer"`.
Relative URLs pass through unchanged. There is no configuration; depend on
`ammonia` directly if you need a different list.

`strip_tags` returns an escaped HTML fragment rather than raw text, and drops
the text inside `<script>` and `<style>` along with the tag.

```rust
// 3.x
strip_tags(r#"<b c=">" onerror="alert(1)" d=">"#);
// "\" onerror=\"alert(1)\" d=\""
strip_tags("<script>alert(1)</script>hello");
// "alert(1)hello"

// 4.0.0
// ""
// "hello"
```

## The MemoryCache ceiling

`MemoryCache` is bounded. By default it holds 10,000 entries and evicts to
stay there, so a cache keyed on caller input cannot grow without limit.

```rust
// 3.x: unbounded
let cache = MemoryCache::new();

// 4.0.0: same line, 10,000 entries, CLOCK second chance eviction
let cache = MemoryCache::new();

// your own ceiling and policy
let cache = MemoryCache::builder()
    .capacity(200_000)
    .eviction(EvictionPolicy::Fifo)
    .default_ttl(Duration::from_secs(300))
    .build();

// did the ceiling cost you anything
let thrashing = cache.stats().evictions;
```

Each entry carries its place in the eviction order and its expiry deadline,
so a full cache uses a little more memory per entry than 3.x. In return the
expiry sweep touches only entries that are due.

## Streaming a response body

In 3.x the crate root and the prelude exported the extractor `extract::Body<T>`
under the name `Body`. In 4.0.0 the extractor is `RawBody<T>`, and `Body` is
the body type every request and response carries. Code that names the old
extractor fails with:

```
error[E0107]: missing generics for struct `toxi::Body`
```

```rust
// 3.x
async fn webhook(Body(raw): Body<String>) -> Result<Response> { ... }

// 4.0.0
async fn webhook(RawBody(raw): RawBody<String>) -> Result<Response> { ... }
```

The body type is reachable from the prelude, and `toxi::core` is a re-export of
`toxi-core` for anything the facade does not name individually.

To stream a response, use the channel:

```rust
use toxi::prelude::*;

async fn events() -> Result<Response> {
    let (tx, body) = Body::channel();
    tokio::spawn(async move {
        loop {
            // Err here means the client went away. Check it, or you keep
            // producing for a reader that stopped reading.
            if tx.send("data: tick\n\n").await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    Ok(Response::event_stream(body))
}
```

`Body::from_stream` takes a `Stream` instead, and `BodySender::abort` ends a
stream as a failure, so the client can tell an incomplete body from a
complete one.

## Compiles, behaves differently

| what | crate | who notices |
|---|---|---|
| `Model::restore` default returns an error | toxi-db | hand written `Model` impls. Implement `restore` yourself if the model needs it. The derive overrides it, so most people see nothing |
| `filter_in(col, [])` emits `1 = 0` | toxi-db | an empty list matches no rows on every database |
| `Pagination::from_page` clamps `per_page` to 1000 and errors on overflow | toxi-db | a request for more than 1000 per page now gets 1000 |
| the `Model` derive emits `?` placeholders | toxi-macros | nobody, unless you read the generated SQL. It is what makes the derive work on MySQL |
| `toxi migrate` runs the project's ORM tool | toxi-cli | a project with `diesel`, `diesel-async`, `sea-orm` or `refinery` in its `Cargo.toml`, or `sqlx` without toxi-db, now has `toxi migrate run`, `revert`, `status` and `toxi generate migration` go to that tool instead of the built-in runner. `[migrations] tool = "toxi-db"` keeps the built-in runner |
| API keys are header only | toxi-auth | anyone passing a key in the query string. `allow_query_param()` restores it |
| sessions are stored keyed by hash | toxi-auth | existing sessions stop resolving. `RedisSessionStore::with_legacy_lookup` migrates them |
| a TOTP code cannot be reused within its step | toxi-auth | anyone who submitted the same code twice on purpose |
| `max_connections` is the whole process, across every worker | toxi-core | every worker draws on one semaphore, so this is the figure that caps the server. Unset, it comes from the descriptor limit and reaches 16,384 |
| `Config::get` falls back to the environment | toxi-config | a plain name the config structure does not carry now resolves against the environment, so `get("GITHUB_CLIENT_ID")` returns what the host exported instead of `None`. The structure is still consulted first |
| a `toxi.toml` value may name an environment variable | toxi-config | `$NAME`, `${NAME}` and `${NAME:-default}` are resolved when the file is read. A name with no value and no default stops the load and says which key wanted it. Write a literal dollar followed by a name as `$$` |
| a traceparent is minted when the caller sent none | toxi-core | anything reading `traceparent` downstream now always sees one. `ClientBuilder::no_trace_propagation` turns it off |
| the metrics registry stops at 1024 keys | toxi-utils | high cardinality dashboards. The rest count under `<other>` |
| the rate limiter sweeps its shards | toxi-middleware | nobody, the counts are the same |
| `with_cors` applies on HTTP/1.1 | toxi-core | CORS headers are sent on HTTP/1.1 as well as HTTP/2 |
| a 5xx body carries the status and nothing else | toxi-core | anyone reading the message out of a 500. The body is `{"error":"Internal Server Error"}` and the detail goes to the log. `TOXI_ENV=development` keeps the detail in the body. A 4xx still says what was wrong |
| a 500 reads the same over HTTP/1.1 and HTTP/2 | toxi-core | anyone relying on an HTML error page over HTTP/2. Both paths answer with the JSON body |
| shutdown waits for in-flight requests | toxi-core | a deploy that expects the process to exit a few seconds after SIGTERM. It exits when the last request finishes, or at `shutdown_timeout`, which defaults to 30 seconds |
| every listener binds with SO_REUSEPORT | toxi-core | a bind no longer fails when a stale process still holds the port; it is logged instead. `reuse_port(false)` restores the exclusive bind |
| `max_connections` on `DbPool` is the total | toxi-db | a pool configured for 10 opens 10 connections in total, split between the generic pool and the concrete one. Raise the figure if you need more |
| static files carry validators and serve ranges | toxi-template | a `Range` request gets 206 and the slice, and a conditional request gets 304 with no body |
| `toxi new` without `--type` fails without a terminal | toxi-cli | scripts and CI. The error names the flag and lists the values |
| a response body is streamed, not collected first | toxi-core | bodies already in hand go out in one write with a content-length. A body still being produced is framed as chunks and reaches the client as it is produced |
| a described request body serializes as `requestBody` | toxi-openapi | anyone parsing this crate's output by the old `request_body` key. `requestBody` is the name OpenAPI readers such as Swagger UI expect |
| `static_handler` returns something `Clone` | toxi-template | additive. It can be registered on a route, since `Handler` requires `Clone` |
| `with_body_limit` is enforced | toxi-core | oversized requests get 413 instead of being read in full |
| HTTP/2 windows are 256 KiB per stream, 1 MiB per connection | toxi-core | on all three h2 paths. Windows are flow-control credit, not buffers, so idle memory is unchanged. It matters only for peers pushing data into stalled streams |
| a TLS listener advertises the ALPN it actually serves | toxi-core | clients negotiate h2 on an `Http2` listener. `Http1` gets `http/1.1`, `Http2` gets `h2`, `Auto` gets both |
| `adaptive_window` is on for cleartext `Auto` and off for cleartext `Http2` | toxi-core | it stays off over TLS |
| the TLS listener survives `accept()` errors | toxi-core | an accept error, such as running out of file descriptors, is logged and the listener keeps serving |
| `SecureServer` has the same hardening as `Server` | toxi-core | a TLS listener has a 10 MB body limit, a 75 second request head timeout, a 32 KiB read buffer cap and h2 windows |
| `sanitize_html` and `strip_tags` run on ammonia | toxi-security | anyone rendering user submitted HTML. Output changes for both, see the section above |
| `AesKey::from_bytes` refuses an all zero key | toxi-security | anyone whose key came from an unset environment variable, which is the only way to get one. `SecurityError::WeakKey` |
| `random_range` panics on an empty range | toxi-security | callers passing `min == max` or inverted bounds. Use `try_random_range` to get an error instead |
| `try_random_range(n, n)` is `Err` | toxi-security | the same callers. `n..n` is empty |
| `secure_token` panics below 16 bytes | toxi-security | anyone asking for a token too short to be unguessable. The argument is nearly always a literal, so it fails on the first call |
| `InvalidRange`'s message reads `5..5 is empty` | toxi-security | anyone matching on the error text |
| SMTP runs on rustls, not OpenSSL | toxi-mail | no OpenSSL needed to build; a server offering only ciphers rustls refuses will now fail the handshake |
| `Result<T>` is `Result<T, E = Error>` | toxi-core | nobody writing `Result<Response>`. It stops the prelude's alias shadowing `std::result::Result` for third-party derive macros in the same module |
| handlers may return `Response`, or `Result<Response, E>` for any `E: Into<Error>` | toxi-core | existing handlers keep compiling, except the inference case in the table above |
| toxi-testing no longer depends on toxi-db | toxi-testing | nobody. A test build no longer compiles sqlx |
| HTTP/3 works | toxi-core | behind the `http3` feature, which is not in `default` or `full`. Streams are served concurrently, request bodies and response trailers are carried, and the listener advertises `h3` |
| CORS matches the request's `Origin` | toxi-core | a listed origin is sent back with `Vary: Origin` and any other origin gets no CORS headers, so several origins can be listed. With `credentials()` the origin is never `*`, and `allow_origin` with a real origin drops the `*` that `permissive()` starts with |
| `RequestIdLayer` and `SecurityHeadersLayer` answer errors from below | toxi-middleware | rejections and 5xx responses now carry the request id and security headers. A layer above them sees a response, not an `Err` |
| `AuthLayer` answers a missing or bad token with a 401 response | toxi-auth | instead of an `Err`. The 401 carries `WWW-Authenticate: Bearer`, and CORS preflights pass without a token |
| `SessionLayer` turns an error from below into a response | toxi-auth | the session cookie is refreshed on error responses too |
| `publish` refuses an event for another channel | toxi-realtime | `PubSub::publish` and `Channel::publish` return `ChannelMismatch` when `event.channel` is not the channel published to. Nothing is sent and no channel is created |
| `send_to_user` reaches every live connection | toxi-realtime | dead connections are pruned along the way, and `UserNotConnected` means none was left |
| plugins run in registration order | toxi-plugin | hooks and `list_plugins` follow the order plugins were registered in. `on_load` runs once per plugin, enabling twice runs `on_enable` once, and a `Transform` result chains into the next plugin |

## Requests that are refused

All HTTP/1.1, all 400, all in toxi-core.

- An absolute-form target whose authority disagrees with `Host`
- `Transfer-Encoding` split across lines where `chunked` is not last overall
- A chunk size with a leading `+` or surrounding whitespace
- A chunk extension longer than the line budget
- `TRACE` carrying a body
- `CONNECT`
- `*` as a target for any method but `OPTIONS`
- Missing or repeated `Host`
- Trailers past 8 KiB

A handler's own `Content-Length` is dropped and recomputed from the body,
except on HEAD.

## Versions

All twenty crates are at 4.0.0, and the facade depends on all of them with
the range "4". One number for the whole family.

toxi-mail moved lettre from native-tls to rustls, so the crate no longer needs
OpenSSL to build; its API is unchanged. toxi-cache has a bounded
`MemoryCache`, and toxi-security has the largest set of behaviour changes of
any crate. Both are listed above.

toxi-openapi 4.0.0 builds against toxi-core 4. Upgrade the two together.
