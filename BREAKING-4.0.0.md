# Breaking and behaviour changes for 4.0.0

Everything here is on main and unreleased. Anything a user could notice goes in
this list, including behaviour changes that still compile.

4.0.0 is a major release and it breaks on purpose. There are two sets of
changes: the security and correctness cycle, and the dependency cut that moved
optional weight behind features. 3.x keeps working. Nothing here is backported.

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

The cut takes real weight out of a default build: fewer crates to compile, less
peak memory and a smaller target directory. The figures measured during the work
are not reproducible from this tree, so they are not quoted here.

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
# 3.x and early 4.0.0: `auth` implied `database` on the facade, and
# toxi-auth depended on toxi-db unconditionally.
toxi = { version = "4", features = ["auth"] }   # compiled toxi-db too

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
| `extract::Body<T>` is `extract::RawBody<T>` | toxi-core, toxi | `Body` at the crate root and in the prelude is the response body type every signature already used. Naming the extractor gave "missing generics for struct `Body`" pointing at the wrong one |
| `Job::name` is `fn name() -> &'static str` | toxi-queue | a registry maps a stored name back to a type before it has an instance to ask. An `impl Job` that overrides it drops the `&self` |
| `QueueBackend::fail` returns `Failure` | toxi-queue | the backend decides between another attempt and the dead letter queue, so it is the only thing that can say which gauge moved. An external backend has to report `Requeued`, `DeadLettered` or `Unknown` |
| `reclaim` is a required method on `QueueBackend` | toxi-queue | a default returning `Ok(0)` is the silent job loss the method exists to remove, so a backend outside the crate has to say what it does |
| `RequireRole::new`, `RequirePermission::new` and `ApiKeyMiddleware::new` take `impl RoleStore` / `impl ApiKeyStore` | toxi-auth | so they work over any ORM. `Arc<dyn Database>`, `DbPool` and `Arc<DbPool>` still compile unchanged. A type of your own that implements `Database` needs `RoleStore` or `ApiKeyStore` too, or wrap it in `Arc<dyn Database>` |
| `RequireRole::check` and `RequirePermission::check` return `Granted` | toxi-auth | `#[must_use]` on a `ToxiResult<bool>` is lost the moment `?` unwraps it, so `guard.check(&req).await?;` compiled and discarded the answer. Use `require()` to refuse, or `check()?.granted()` to inspect |
| the request id in `http::Extensions` is `RequestId`, not `String` | toxi-middleware | extensions are keyed by type, so a bare `String` collided with every other `String` any layer put there |
| `GraphQLHandler` is generic over the root types | toxi-graphql | it was concretely typed on the crate's own roots and context, so an application's own schema was a type error. The context comes from `Q::Context`; `with_context` covers a context with no `Default` |
| `ResolverExtension` and `ResolverRegistry` are generic over the context | toxi-graphql | they were pinned to the crate's `Context` |
| `PluginLoader::load_from_file` and `load_from_directory` are `unsafe` and not `async` | toxi-plugin | they run native code out of a shared library, and nothing in them was ever asynchronous. `PluginManager::load_plugins_from_directory` likewise |
| `PluginConfig::auto_reload` is gone | toxi-plugin | nothing read it, so a host that set it got no reloading and no warning |
| `PluginManager::load_plugins_from_directory` returns `LoadReport`, `PluginLoader::load_from_directory` returns `DirectoryLoad` | toxi-plugin | they returned a count and a `Vec<LoadedPlugin>`, and one bad library stopped the whole directory. The new types carry what loaded and a `LoadFailure` (path and error) per library that did not. See below |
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
| `WebSocketConnection::new` returns `(Self, Subscription)` | toxi-realtime | it returned `(Self, broadcast::Receiver<Message>)`. See below |
| `WebSocketError` has a new `Closed` variant | toxi-realtime | only an exhaustive `match`. Add an arm or a `_` |
| `render_ignition_error` is gone | toxi-core | the HTML error page it rendered is no longer served, on any path |
| `Router::with_cors` is gone | toxi-core | it set a field nothing read, so CORS was configured and no headers appeared. Move the call to `Server::with_cors` or `SecureServer::with_cors`, which also reach error responses |
| `impl_handler_for_fn!` is no longer exported | toxi-core, toxi | it could never be used from another crate: the impl it writes has an uncovered type parameter in the self position, so the orphan rule refuses it (E0210). Past twelve extractors, bundle some into one `FromRequest` type |
| `two_factor::generate_provisioning_uri` returns `Result<String>` | toxi-auth | a secret that is not the one `generate_secret` issues cannot produce a working URI, so it is an error rather than a string nobody can use |
| the relation methods return `OrmResult` | toxi-macros | `#[has_many]` and `#[has_one]` generated code that did not compile at all, so nothing can have been relying on the old signature. The eager halves moved too, so both halves of a relation share one error type |

Fix for `QueryBuilder`:

```rust
// 3.x
let sql = qb.select(&["id", "name"]).where_eq("id", "1").build();

// 4.0.0
let sql = qb.select(&["id", "name"]).where_eq("id", "1").build()?;
```

A rejected identifier is now an error rather than a clause that quietly
disappears from the statement.

Fix for a closure handler:

```rust
// 3.x
router.get("/", || async { Ok(Response::text("hi")) });

// 4.0.0
router.get("/", || async { Response::text("hi") });
```

A handler that cannot fail no longer has to pretend it can.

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

There is deliberately no default. A backend that cannot hand an abandoned job
back is a backend where `kill -9` costs a job, silently, and `Ok(0)` would let
it look fine. If yours genuinely cannot do it, write the `Ok(0)` yourself so
the decision is in your code.

`Worker` now sweeps on a 15 minute window by default and will call this. If
your jobs run longer than that, raise it with `Worker::reclaim_after`, or turn
the sweep off with `Worker::no_reclaim`, otherwise a job that is still being
worked on gets handed to a second worker as well.

### The WebSocket connection buffer

A connection's buffer is now the application's to size, and a reader that
falls behind is told so in the ordinary result rather than through an error
it can ignore.

```rust
// 3.x
let (conn, mut rx) = WebSocketConnection::new(None);
loop {
    match rx.recv().await {
        Ok(msg) => send(msg).await,
        // A gap in the stream, as an error. Most code logged it or
        // skipped it, and the client never learnt it had missed anything.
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
        // coming. It is the one chance to resynchronise the client.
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
in the same order every run. `Schema` gained `Ref` and `Json` variants so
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
works. Most apps will not write a document by hand any more:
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

Both now run on [`ammonia`](https://docs.rs/ammonia), which parses
with html5ever the way a browser does. The hand written passes they replace
were bypassable by 17 of a 20 payload corpus, and on four of those inputs
they assembled a working payload out of markup that a browser treats as
inert. The changelog in the crate lists what an attacker could do.

```rust
// 3.x, inputs that are inert in a browser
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

The allowlist is the other visible change. 3.x removed six tags by name and
kept everything it did not recognise; 4.0.0 keeps a named list and drops the
rest, so markup that used to survive may not.

```rust
// 3.x kept the tag and the handler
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
// "\" onerror=\"alert(1)\" d=\""   <- a live handler once it lands in an attribute
strip_tags("<script>alert(1)</script>hello");
// "alert(1)hello"

// 4.0.0
// ""
// "hello"
```

## The MemoryCache ceiling

`MemoryCache` is bounded. It was not, and a cache keyed on anything a caller
chooses is an unbounded leak: 200,000 entries went in, 200,000 stayed, 54 MB
of resident memory. It holds 10,000 entries now and evicts to stay there,
which is 9 MB for the same 200,000 inserts.

```rust
// 3.x: everything you put in, you kept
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

Holding the same 200,000 entries costs 70 MB where 3.x cost 54 MB. That is
the eviction order and the expiry deadlines, and it is what buys the ceiling
and a sweep that touches only entries that are due instead of all of them.

## Streaming a response body

Two types were called `Body`. `extract::Body<T>` pulled the request body into a
`String` or a `Vec<u8>`; `types::Body` was the body every request and response
actually carries. The crate root and the prelude exported the extractor, so
writing the obvious thing gave an error about the wrong type:

```
error[E0107]: missing generics for struct `toxi::Body`
   |
   |     let body: Body = Body::empty();
   |               ^^^^ expected 1 generic argument
```

The extractor is now `RawBody<T>` and `Body` is the body type.

```rust
// 3.x and early 4.0.0
async fn webhook(Body(raw): Body<String>) -> Result<Response> { ... }

// 4.0.0
async fn webhook(RawBody(raw): RawBody<String>) -> Result<Response> { ... }
```

The body type is reachable from the prelude, and `toxi::core` is a re-export of
`toxi-core` for anything the facade does not name individually.

A streamed response needed a hand-written `http_body::Body` impl, because the
only constructor that took anything other than bytes was `Body::new`, and the
error type it demanded was `hyper::Error`, which nothing outside hyper can
build. There is now a channel:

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
stream as a failure, which is the difference between a half export the client
can detect and a half export that arrives looking complete.

## Compiles, behaves differently

| what | crate | who notices |
|---|---|---|
| `Model::restore` default returns an error | toxi-db | hand written `Model` impls. The default previously ran SQL that matched nothing and returned `Ok`. The derive overrides it, so most people see nothing |
| `filter_in(col, [])` emits `1 = 0` | toxi-db | previously `IN ()`: a no match on SQLite, a syntax error on PostgreSQL and MySQL |
| `Pagination::from_page` clamps `per_page` to 1000 and errors on overflow | toxi-db | a request for more than 1000 per page now gets 1000 |
| the `Model` derive emits `?` placeholders | toxi-macros | nobody, unless you read the generated SQL. It is what makes the derive work on MySQL |
| `toxi migrate` runs the project's ORM tool | toxi-cli | a project with `diesel`, `diesel-async`, `sea-orm` or `refinery` in its `Cargo.toml`, or `sqlx` without toxi-db, now has `toxi migrate run`, `revert`, `status` and `toxi generate migration` go to that tool instead of the built-in runner. `[migrations] tool = "toxi-db"` keeps the built-in runner |
| API keys are header only | toxi-auth | anyone passing a key in the query string. `allow_query_param()` restores it |
| sessions are stored keyed by hash | toxi-auth | existing sessions stop resolving. `RedisSessionStore::with_legacy_lookup` migrates them |
| a TOTP code cannot be reused within its step | toxi-auth | anyone who submitted the same code twice on purpose |
| `max_connections` is the whole process, across every worker | toxi-core | every worker draws on one semaphore, so this is the figure that caps the server. Unset, it comes from the descriptor limit and reaches 16,384 |
| `Config::get` falls back to the environment | toxi-config | a plain name the config structure does not carry now resolves against the environment, so `get("GITHUB_CLIENT_ID")` returns what the host exported instead of `None`. The structure is still consulted first |
| a `toxi.toml` value may name an environment variable | toxi-config | `$NAME`, `${NAME}` and `${NAME:-default}` are resolved when the file is read. A name with no value and no default stops the load and says which key wanted it, so a file that used to carry a literal dollar followed by a name needs `$$` |
| a traceparent is minted when the caller sent none | toxi-core | anything reading `traceparent` downstream now always sees one. `ClientBuilder::no_trace_propagation` turns it off |
| the metrics registry stops at 1024 keys | toxi-utils | high cardinality dashboards. The rest count under `<other>` |
| the rate limiter sweeps its shards | toxi-middleware | nobody, the counts are the same |
| `with_cors` applies on HTTP/1.1 | toxi-core | CORS headers now appear where they silently did not |
| a 5xx body carries the status and nothing else | toxi-core | anyone reading the message out of a 500. With the database down the body was `{"error":"Internal server error: error communicating with database: No route to host (os error 113)"}`, which told an unauthenticated caller the backend was unreachable, which driver was in use and how the deployment was put together. It is `{"error":"Internal Server Error"}` now, and the detail goes to the log. `TOXI_ENV=development` keeps the detail in the body. A 4xx is unchanged and still says what was wrong |
| a 500 reads the same over HTTP/1.1 and HTTP/2 | toxi-core | anyone who had come to rely on the HTML error page HTTP/2 served. Both paths answer the JSON body now |
| shutdown waits for in-flight requests | toxi-core | a deploy that counted on the process exiting about three seconds after SIGTERM. It now exits when the last request finishes, or at `shutdown_timeout`, which defaults to 30 seconds |
| every listener binds with SO_REUSEPORT | toxi-core | a bind no longer fails when a stale process still holds the port; it is logged instead. `reuse_port(false)` restores the exclusive bind |
| `max_connections` on `DbPool` is the total | toxi-db | a pool configured for 10 opened 20 against the server, the generic pool and the concrete one at 10 each. It opens 10 now, split between them, so an application that was relying on the doubled ceiling has half the connections it had |
| static files carry validators and serve ranges | toxi-template | a client that was given 200 and the whole body for a `Range` request now gets 206 and the slice, and a conditional request gets 304 with no body |
| `toxi new` without `--type` fails without a terminal | toxi-cli | nothing that worked before: it failed with `IO error: not a terminal`. It now names the flag and lists the values |
| a response body is streamed, not collected first | toxi-core | bodies already in hand are unchanged, one write with a content-length. A body still being produced is now framed as chunks and reaches the client as it is produced, where before it arrived only once it had ended, and an endless one never arrived at all |
| a described request body serializes as `requestBody` | toxi-openapi | anyone parsing this crate's output by the old `request_body` key. Every OpenAPI reader wanted the camelCase name, so Swagger UI showed documented POSTs as taking no body |
| `static_handler` returns something `Clone` | toxi-template | additive. It could not be registered on a route at all before, because `Handler` requires `Clone` |
| `with_body_limit` is enforced | toxi-core | oversized requests get 413 instead of being read in full |
| HTTP/2 windows are 256 KiB per stream, 1 MiB per connection | toxi-core | on all three h2 paths now. Measured at no difference to idle memory (PERF-MEASURED.md item 3): windows are flow-control credit, not buffers. It matters only for peers pushing data into stalled streams |
| a TLS listener advertises the ALPN it actually serves | toxi-core | `Http2` listeners advertised none and could not negotiate h2, so clients fell back to HTTP/1.1. `Http1` gets `http/1.1`, `Http2` gets `h2`, `Auto` gets both |
| `adaptive_window` is on for cleartext `Auto` and off for cleartext `Http2` | toxi-core | a deliberate split: upstream h2 deadlocks with it over TLS and it measured slower there, while it measured good on cleartext |
| the TLS listener survives `accept()` errors | toxi-core | a server under fd pressure used to stop serving TLS while looking healthy |
| `SecureServer` takes the hardening `Server` already had | toxi-core | a TLS listener now has a 10 MB body limit, a 75 second request head timeout, a 32 KiB read buffer cap and h2 windows. It had none of them, so it was open to slowloris and unbounded bodies |
| `sanitize_html` and `strip_tags` run on ammonia | toxi-security | anyone rendering user submitted HTML. Output changes for both, see the section above. 3.x was bypassable |
| `AesKey::from_bytes` refuses an all zero key | toxi-security | anyone whose key came from an unset environment variable, which is the only way to get one. `SecurityError::WeakKey` |
| `random_range` panics on an empty range | toxi-security | callers passing `min == max` or inverted bounds. It used to return `min`, so a caller picking jitter or an index got a constant and never knew |
| `try_random_range(n, n)` is `Err` | toxi-security | the same callers. `n..n` is empty and returning `n` was outside the documented range |
| `secure_token` panics below 16 bytes | toxi-security | anyone asking for a token too short to be unguessable. The argument is nearly always a literal, so it fails on the first call |
| `InvalidRange`'s message reads `5..5 is empty` | toxi-security | anyone matching on the error text |
| SMTP runs on rustls, not OpenSSL | toxi-mail | no OpenSSL needed to build; a server offering only ciphers rustls refuses will now fail the handshake |
| `Result<T>` is `Result<T, E = Error>` | toxi-core | nobody writing `Result<Response>`. It stops the prelude's alias shadowing `std::result::Result` for third-party derive macros in the same module |
| handlers may return `Response`, or `Result<Response, E>` for any `E: Into<Error>` | toxi-core | nothing that compiled before, except the inference case in the table above |
| toxi-testing no longer depends on toxi-db | toxi-testing | nobody. It never used it, and it was compiling sqlx into every test build |
| HTTP/3 works | toxi-core | behind the `http3` feature, which is not in `default` or `full`. It previously served streams one at a time, dropped request bodies and response trailers, and advertised no ALPN, so no client could reach it. Correct and fast now, but not feature complete: one UDP socket with no SO_REUSEPORT fan out, no graceful shutdown or GOAWAY, no h3spec coverage, no 0-RTT or datagrams |
| CORS matches the request's `Origin` | toxi-core | a listed origin is sent back with `Vary: Origin` and any other origin gets no CORS headers, so several origins can be listed. With `credentials()` the origin is never `*`, and `allow_origin` with a real origin drops the `*` that `permissive()` starts with |
| `RequestIdLayer` and `SecurityHeadersLayer` answer errors from below | toxi-middleware | rejections and 5xx responses now carry the request id and security headers. A layer above them sees a response, not an `Err` |
| `AuthLayer` answers a missing or bad token with a 401 response | toxi-auth | it returned an `Err`. The 401 carries `WWW-Authenticate: Bearer`, and CORS preflights pass without a token |
| `SessionLayer` turns an error from below into a response | toxi-auth | the session cookie is refreshed on error responses too |
| `publish` refuses an event for another channel | toxi-realtime | `PubSub::publish` and `Channel::publish` return `ChannelMismatch` when `event.channel` is not the channel published to. Nothing is sent and no channel is created |
| `send_to_user` reaches every live connection | toxi-realtime | it stopped at the first dead one. Dead connections are pruned, and `UserNotConnected` means none was left |
| plugins run in registration order | toxi-plugin | hooks and `list_plugins` follow the order plugins were registered in; it was hash order. `on_load` runs once per plugin, enabling twice runs `on_enable` once, and a `Transform` result chains into the next plugin |

## Requests that used to be served and are now refused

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

A handler's own `Content-Length` is also dropped and recomputed, except on
HEAD. A handler that set one that did not match its body was splitting the
response.

## Versions

All twenty crates are at 4.0.0, and the facade depends on all of them with
the range "4". One number for the whole family.

Not all of them changed. toxi-mail moved lettre from native-tls to rustls, so
the crate no longer needs OpenSSL to build, but nothing about its API moved.
toxi-cache gained a bounded `MemoryCache` and toxi-realtime a set of fixes
during the cycle, both listed above.

toxi-security is no longer in that group. It was audited late in the cycle
and the sanitizer turned out to be bypassable, so it has the largest set of
behaviour changes of any crate here. They are listed above.

That is a change of plan from earlier in this cycle, when those four were going
to stay on 3.x on the grounds that a bump would make every user update for
nothing. The cost of the version line not matching turned out to be worse than
the cost of the extra updates.

## Publish order

Nothing in the 4 series is on crates.io yet and every requirement inside the
family is a caret range, so `cargo publish` verifies each crate against what
is already up there. Publish in this order, waiting for each to appear on the
index before starting the next:

1. toxi-config, toxi-utils, toxi-macros, toxi-cache, toxi-mail, toxi-queue,
   toxi-realtime, toxi-security, toxi-storage
2. toxi-core, then toxi-db
3. toxi-auth, toxi-graphql, toxi-middleware, toxi-openapi, toxi-plugin,
   toxi-template, toxi-testing
4. toxi
5. toxi-cli, last, because its tests depend on toxi

toxi-macros has toxi-db as a dev-dependency while toxi-db depends on
toxi-macros. The dev-dependency is path only, so publishing drops it and
toxi-macros can go first with full verification.

toxi-openapi deserves a line of its own: 3.1.1 did not compile against
toxi-core 3.2.x at all. Anyone on both got `error[E0308]` out of
`json_bytes_response`. 4.0.0 is the first version of it that builds against a
current toxi-core.
