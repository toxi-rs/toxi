# Changelog: `toxi`

Per-crate history extracted from the monolith changelog
([toxi-rs/toxi](https://github.com/toxi-rs/toxi/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Added

- `toxi::core`, a re-export of `toxi-core` itself. The facade flattens the parts it knows about, and anything it did not name was unreachable: an application depending on `toxi` could not write `toxi_core::` because it does not depend on that crate directly.
- The body type and the streaming pieces in the prelude: `Body`, `BodySender`, `BodyError` and `BodyClosed`. toxi-core 4.0.0 can stream a response body, and none of it could be named through the facade, so the fix was unusable by anyone depending on `toxi`. `examples/sse.rs` is a Server-Sent Events endpoint and a browser client, built from the prelude alone.
- `client` feature, passing `toxi-core/client` through: `toxi::client::Client` is a pooled outbound HTTP client with a deadline on every call, the same `Body` as the server so a gateway passes a body through without a copy, and `RetryPolicy` and `CircuitBreaker` when you ask for them. `Client`, `ClientError` and `ClientResponse` are in the prelude when the feature is on, and it is in `full`.
- The feature table in the crate docs and the README listed neither `multipart`, `ws`, `client` nor `grpc`, which are all reachable through the facade. All four are in it now.

- The `toxi::impl_handler_for_fn!` re-export is gone. The macro it pointed at could not be used from another crate at all: the impl it writes has an uncovered type parameter in the self position, so the orphan rule refuses it (E0210). Past twelve extractors, bundle some of them into one type implementing `FromRequest` and take that.
- `multipart` feature, passing `toxi-core/multipart` through: `toxi::multipart::Multipart` is an extractor for `multipart/form-data` that reads a body field by field and streams a file to disk without holding it. `Multipart` and `Field` are in the prelude when the feature is on.
- `full` now includes `multipart` and `ws`.

- `ws` feature, passing `toxi-core/ws` through: `WebSocketUpgrade::on_upgrade_socket` hands a handler a socket that batches a pipelined client's frames behind `recv` and `send`.
- `RequestId` and `RequestIdLayer` in the prelude. Propagating a request id across a hop is the first thing a service behind another service needs, and reaching for `toxi_middleware` to do it is a hint the facade is incomplete.
- `lambda` feature, passing `toxi-core/lambda` through: `toxi::serverless::serve` runs a `Router` as an AWS Lambda custom runtime, and `toxi::serverless::serve_events` runs a closure against the triggers that carry no HTTP.
- `openapi` feature. `toxi-openapi` was an optional dependency that no feature enabled and nothing re-exported, so a crate we publish could not be reached through the facade at all. `toxi::openapi` now, with `OpenApiSpec`, `OpenApiBuilder` and `ToSchema` in the prelude, and it is in `full`.

### Changed

- **Breaking:** the `Body<T>` request-body extractor in the prelude is `RawBody<T>`. `Body` in the prelude is the response body type, which is what the name means everywhere else in the framework. The two shared a name, and naming the body type in a handler gave "missing generics for struct `toxi::Body`" pointing at the extractor.
- **Breaking:** `default` is `database`, `auth`, `templates`, `utils`. `queue`, `cache`, `realtime`, `mail`, `storage`, `graphql`, `plugin` and `security` are opt-in. `features = ["full"]` gets the old surface back, plus `openapi`. It does not turn on `http3`, which does not build everywhere.
- **Breaking:** `auth` no longer brings OAuth2 or the Redis session store. Add `auth-oauth2` and `auth-redis`.
- **Breaking:** `auth` no longer implies `database`. With both, which is the default, nothing changes. With `auth` alone you get JWT, sessions, OAuth2 and password hashing, and no ORM is compiled. The parts that read a database, `AuthorizationService`, the role and permission guards, `ApiKey` and the `security` token stores, come with `database`.
- **Breaking:** `storage` is local files only. S3 is `storage-s3`.
- **Breaking:** tower-http is down to `cors`, so `middleware::tower_http::*` and `prelude::CompressionLayer` need `tower-http-full`.
- **Breaking:** `db::sqlx` has no `query!`, `query_as!` or `migrate!`. Use `sqlx-full`.
- Dropped the unused `chrono` dependency, and `tokio` moved to dev-dependencies.
- A default build compiles substantially fewer crates than 3.x, with correspondingly less peak memory, build time and target directory. The figures measured during the work are not reproducible from this tree, so they are not quoted.
- See [BREAKING-4.0.0.md](https://github.com/toxi-rs/toxi/blob/main/BREAKING-4.0.0.md) for the migration, and the sub-crate changelogs for the security fixes behind this release.

## 3.2.2 - 2026-12-17

### Changed

- Crate description. It claimed performance the public benchmarks do not
  support, or an ORM where the point is the SQL you write yourself.

## 3.2.1 - 2026-12-17

- The crate builds. `default = ["full"]` included `http3`, which did not compile, so `cargo add toxi` followed by `cargo build` failed. `http3` is out of `full`, which is what the comment beside it already said.
- A test suite, which this crate did not have.
- `json!` and the `json` module are re-exported, so an application does not need `serde_json` of its own.

## 3.2.0 - 2026-09-23

- **toxi** (`3.2.0`): `http3` feature (`toxi-core/http3`). QUIC/HTTP3 server support is no longer pulled into every build. `full` still includes it.
- **toxi** (`3.2.0`): `toxi-core` is now depended on with `default-features = false`. Minimal feature sets no longer compile quinn, h3 and aws-lc-sys. If you used `Server::listen_h3` without `full` or `http3`, add the feature.
