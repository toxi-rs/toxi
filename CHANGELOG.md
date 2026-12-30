# Changelog: `toxi`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi](https://github.com/toxi-rs/toxi/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

Toxi 4.0.0 is faster, does more in one binary (HTTP/1.1, HTTP/2, HTTP/3, gRPC, WebSocket, server-sent events, WebTransport, automatic HTTPS, OpenAPI from your handlers, your own ORM with `toxi migrate`, serverless) and builds smaller by default, with every optional part behind a feature.

### Added

- `byo_diesel`, `byo_diesel_async`, `byo_seaorm` and `byo_sqlx` examples: a small CRUD API on each data layer with an extractor that hands out a connection, error mapping, a transaction and toxi-auth on top, run as integration tests on SQLite and Postgres.
- The bring-your-own guide's Diesel, diesel-async and SeaORM examples are compiled, and it covers sign-in and migrations on each ORM.
- `serverless` and `idle-exit` features, passed through to `toxi-core`.
- `toxi::core`, a re-export of `toxi-core` itself.
- Unix domain sockets: `Server::listen("unix:/path")` serves on a socket file, on unix, with the same limits and shutdown as TCP.
- `Body`, `BodySender`, `BodyError` and `BodyClosed` in the prelude, for streaming responses. `examples/sse.rs` shows a Server-Sent Events endpoint.
- `client` feature: `toxi::client::Client`, a pooled HTTP client with timeouts, retries and a circuit breaker. `Client`, `ClientError` and `ClientResponse` are in the prelude when it is on.
- `multipart` feature: the `toxi::multipart::Multipart` extractor for file uploads. `Multipart` and `Field` are in the prelude when it is on.
- `ws` feature: `WebSocketUpgrade::on_upgrade_socket`.
- `grpc` feature: gRPC server and client.
- `lambda` feature: `toxi::serverless::serve` and `serve_events` for AWS Lambda.
- `openapi` feature: an OpenAPI 3.1 document written from your routes and handler types. `router.openapi("/openapi.json").docs_ui("/docs")` serves it with a docs page, `#[api]` (at `toxi::openapi::api`) adds doc comments, tags, responses and security. `OpenApiExt`, `JsonSchema`, `OpenApiSpec`, `OpenApiBuilder` and `ToSchema` are in the prelude. `examples/openapi.rs` and `docs/guides/openapi.md` show it. With the feature off nothing of it is compiled.
- Handlers can return `Json<T>` and `Result<Json<T>>`.
- `RequestId` and `RequestIdLayer` in the prelude.
- `full` includes `multipart`, `ws`, `client` and `openapi`.
- `http3`, `tls-ring` and `tls-aws-lc` features, passed through to toxi-core. `tls-ring` and `tls-aws-lc` pick the TLS crypto provider.
- `webtransport` and `acme` features, passed through to toxi-core: WebTransport sessions on the HTTP/3 server, and `SecureServer::auto_tls` for certificates from Let's Encrypt with renewal. Neither is in `full`.
- `AnyError` and `AnyResult` in the prelude: a handler can return `Result<Response, E>` for any `E: Into<Error>`, `AnyResult<Response>` for any error at all, or a plain `Response`.

### Changed

- **Breaking:** `cache` is the in-memory cache and `cache-redis` adds `RedisCache`. `queue` is the in-memory queue, `queue-postgres` and `queue-redis` add those backends, and `prelude::PostgresBackend` needs `queue-postgres`. `graphql` no longer brings toxi-db or sqlx; with `database` on, its context can carry the database. `full` turns all of them on. See `BREAKING-4.0.0.md`.
- tower-http layers wrap a `Router` directly, through `Router::layer` or a `ServiceBuilder`, and `Server::new` takes the result.
- The direct tower-http dependency is gone; `CorsLayer` and `Any` come through toxi-middleware.
- **Breaking:** the request body extractor in the prelude is `RawBody<T>`. `Body` is the body type.
- **Breaking:** `default` is `database`, `auth`, `templates` and `utils`. `queue`, `cache`, `realtime`, `mail`, `storage`, `graphql`, `plugin` and `security` are opt-in. `features = ["full"]` turns them all on.
- **Breaking:** `sanitize_html` and `strip_tags` need `security-sanitize`. `security` alone is encryption, hashing, HMAC, tokens and `escape_html`, without ammonia's HTML parser. `full` includes `security-sanitize`.
- **Breaking:** OAuth2 needs `auth-oauth2` and the Redis session store needs `auth-redis`.
- **Breaking:** `auth` no longer turns on `database`. With `auth` alone you get JWT, sessions, OAuth2 and password hashing without the ORM. The database-backed parts (`AuthorizationService`, role and permission guards, `ApiKey`, the token stores) need `database`.
- **Breaking:** `storage` is local files only. S3 is `storage-s3`.
- **Breaking:** `middleware::tower_http::*` and `prelude::CompressionLayer` need `tower-http-full`.
- **Breaking:** `db::sqlx` has no `query!`, `query_as!` or `migrate!` without `sqlx-full`.
- **Breaking:** `RateLimiter::with_db` comes with `database` (on by default).
- **Breaking:** `toxi::impl_handler_for_fn!` is removed. To take more than twelve extractors, group some into one type that implements `FromRequest`.
- **Breaking:** the breaking changes of the member crates reach you through the facade. The ones most upgrades hit: add `?` after `QueryBuilder::build()`; a closure handler returning a bare `Ok(..)` needs a return type or can return the `Response`; `Router::with_cors` is now `Server::with_cors`; `WebSocketConnection::new` returns a `Subscription`; `RequireRole::check` and `RequirePermission::check` return `Granted`; the request id extension is `RequestId`, not `String`. Each crate's changelog lists the rest with what to change.
- With no `TOXI_ENV` set, an app runs as production: 5xx bodies carry only the status and the debug error page is not shown. Set `TOXI_ENV=development` on development machines.
- A default build compiles fewer crates than 3.x.
- The minimum supported Rust version is now 1.89. The `storage-s3` feature, and therefore `full`, needs Rust 1.94.1 because the AWS SDK requires it.
- See [BREAKING-4.0.0.md](https://github.com/toxi-rs/toxi/blob/main/BREAKING-4.0.0.md) for the migration guide.

### Security

Fixed in the member crates and picked up by upgrading:

- `sanitize_html` and `strip_tags` (toxi-security) run on ammonia. The 3.x sanitizer could be bypassed and could assemble a working payload from inert markup.
- `QueryBuilder` (toxi-db) no longer interpolates identifiers and escapes values for the chosen dialect, closing an SQL injection that depended on call order.
- 5xx responses and gRPC errors (toxi-core) no longer send internal error text, such as database connection details, to callers.
- `RequestId` (toxi-middleware) validates the incoming header instead of copying caller input into logs.
- CSRF protection (toxi-middleware) accepts correct tokens, and allowing frames no longer drops other security headers.
- toxi-auth hashes reset and verification tokens, encrypts TOTP secrets, and compares OAuth2 state in constant time.
- `NamespacedCache::flush` (toxi-cache) clears only its namespace instead of the whole store.

## 3.2.2 - 2026-12-17

### Changed

- Crate description, so it says what the crate is rather than how it
  compares.

## 3.2.1 - 2026-12-17

- The crate builds. `default = ["full"]` included `http3`, which did not compile, so `cargo add toxi` followed by `cargo build` failed. `http3` is out of `full`, which is what the comment beside it already said.
- A test suite, which this crate did not have.
- `json!` and the `json` module are re-exported, so an application does not need `serde_json` of its own.

## 3.2.0 - 2026-09-23

- **toxi** (`3.2.0`): `http3` feature (`toxi-core/http3`). QUIC/HTTP3 server support is no longer pulled into every build. `full` still includes it.
- **toxi** (`3.2.0`): `toxi-core` is now depended on with `default-features = false`. Minimal feature sets no longer compile quinn, h3 and aws-lc-sys. If you used `Server::listen_h3` without `full` or `http3`, add the feature.
