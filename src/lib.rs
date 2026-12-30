//! # Toxi
//!
//! A web framework for Rust: routing, an ORM, authentication, templates,
//! WebSockets, background jobs, caching, storage, email and OpenAPI, in one
//! crate. Each part is behind a feature flag and is also available as its
//! own crate.
//!
//! ## Quick start
//!
//! ```toml
//! [dependencies]
//! toxi = "4"
//! tokio = { version = "1", features = ["full"] }
//! serde = { version = "1", features = ["derive"] }
//! ```
//!
//! ```rust,no_run
//! use toxi::prelude::*;
//!
//! async fn hello(_req: Request) -> Result<Response> {
//!     Ok(Response::text("Hello, Toxi!"))
//! }
//!
//! #[tokio::main]
//! async fn main() -> Result<()> {
//!     let mut app = Application::new(Config::load().unwrap());
//!     app.router_mut().get("/", hello);
//!     app.run().await
//! }
//! ```
//!
//! ## Feature flags
//!
//! | Feature     | Crate               | Adds                                  |
//! |-------------|---------------------|---------------------------------------|
//! | `database`  | `toxi-db`           | ORM and migrations, plus database-backed roles, permissions and API keys. Default |
//! | `auth`      | `toxi-auth`         | JWT, sessions, 2FA, password hashing. Default |
//! | `templates` | `toxi-template`     | Server-side templates. Default        |
//! | `utils`     | `toxi-utils`        | String, date and validation helpers. Default |
//! | `queue`     | `toxi-queue`        | Background jobs, in memory            |
//! | `queue-postgres` | `toxi-queue`   | `PostgresBackend` for the queue       |
//! | `queue-redis` | `toxi-queue`      | `RedisBackend` for the queue          |
//! | `cache`     | `toxi-cache`        | In-memory cache                       |
//! | `cache-redis` | `toxi-cache`      | `RedisCache`                          |
//! | `realtime`  | `toxi-realtime`     | WebSocket rooms and SSE               |
//! | `mail`      | `toxi-mail`         | Email over SMTP                       |
//! | `storage`   | `toxi-storage`      | Local file storage                    |
//! | `security`  | `toxi-security`     | Encryption, hashing and signing       |
//! | `security-sanitize` | `toxi-security` | `sanitize_html` and `strip_tags` |
//! | `graphql`   | `toxi-graphql`      | GraphQL                               |
//! | `plugin`    | `toxi-plugin`       | Plugins                               |
//! | `openapi`   | `toxi-openapi`      | OpenAPI 3.1 from your routes, docs page |
//! | `auth-oauth2` | `toxi-auth`       | OAuth2 client and provider            |
//! | `auth-redis`  | `toxi-auth`       | Redis session store                   |
//! | `storage-s3`  | `toxi-storage`    | S3 storage                            |
//! | `tower-http-full` | `tower-http`  | All tower-http layers                 |
//! | `sqlx-full`   | `toxi-db`         | sqlx `query!`, `query_as!`, `migrate!` |
//! | `multipart` | `toxi-core`         | File uploads                          |
//! | `ws`        | `toxi-core`         | WebSocket messages                    |
//! | `client`    | `toxi-core`         | Outbound HTTP client                  |
//! | `grpc`      | `toxi-core`         | gRPC server and client. Not in `full` |
//! | `lambda`    | `toxi-core`         | AWS Lambda runtime. Not in `full`     |
//! | `http3`     | `toxi-core`         | HTTP/3. Not in `full`                 |
//! | `webtransport` | `toxi-core`      | WebTransport over HTTP/3. Not in `full` |
//! | `acme`      | `toxi-core`         | Automatic HTTPS. Not in `full`        |
//! | `full`      |                     | Everything except `grpc`, `lambda`, `http3`, `webtransport` and `acme` |
//!
//! ## Use your own data layer
//!
//! The router, extractors and error type do not depend on `toxi-db`, so
//! any data layer works.
//!
//! ```toml
//! # HTTP, routing and extractors. No ORM, no auth, no templates.
//! toxi = { version = "4", default-features = false }
//!
//! # Auth without the ORM: JWT, sessions, password hashing.
//! toxi = { version = "4", default-features = false, features = ["auth"] }
//!
//! # Or use the core crate directly.
//! toxi-core = "4"
//! ```
//!
//! Handlers choose their own error type:
//!
//! ```rust,no_run
//! use toxi::prelude::*;
//!
//! # #[derive(Debug)]
//! # struct MyError;
//! # impl std::fmt::Display for MyError {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
//! #         f.write_str("no widget")
//! #     }
//! # }
//! # impl From<MyError> for Error {
//! #     fn from(err: MyError) -> Self { Error::NotFound(err.to_string()) }
//! # }
//! # #[derive(Clone)]
//! # struct MyPool;
//! # mod some_orm {
//! #     pub async fn all<P>(_pool: &P) -> std::io::Result<Vec<String>> {
//! #         Ok(Vec::new())
//! #     }
//! # }
//! // cannot fail
//! async fn health() -> Response {
//!     Response::json_val(json!({"status": "ok"}))
//! }
//!
//! // your error, your status, via `impl From<MyError> for toxi::Error`
//! async fn show() -> std::result::Result<Response, MyError> {
//!     Err(MyError)
//! }
//!
//! // anything at all, and `?` just works on it
//! async fn list(State(pool): State<MyPool>) -> AnyResult<Response> {
//!     let rows = some_orm::all(&pool).await?;
//!     Ok(Response::json(rows))
//! }
//! ```
//!
//! `AnyResult` answers 500. Use `Error::with_status(StatusCode::CONFLICT, err)`
//! to choose the status for any error.
//!
//! ## Learn more
//!
//! The guides in the repository's `docs/guides/` cover getting started, the
//! database, authentication, templates, realtime, background jobs and the
//! CLI.
//!
//! - [Repository](https://github.com/toxi-rs/toxi)
//! - [API documentation](https://docs.rs/toxi)

// ── Core re-exports ──────────────────────────────────────────────────

/// Re-export all items from [`toxi_core`].
pub use toxi_core::*;

/// Re-export the `extract` module from [`toxi_core`].
pub use toxi_core::extract;

/// [`toxi_core`] itself, for the corners the flattened re-exports above do
/// not name. `toxi::core::server::GracefulShutdown`, say, or
/// `toxi::core::types::BodyError`.
pub use toxi_core as core;

/// Re-export [`toxi_middleware`] as `middleware`.
pub use toxi_middleware as middleware;

/// Re-export [`toxi_config`] as `config`.
pub use toxi_config as config;

/// Re-export [`ToxiRequest`] and [`ToxiResponse`].
pub use toxi_core::types::{ToxiRequest, ToxiResponse};

// ── Macro re-exports ─────────────────────────────────────────────────

/// Re-export `json_response!`: create a JSON response from inline JSON:
///
/// ```rust,no_run
/// use toxi::json_response;
/// use toxi::prelude::*;
///
/// async fn health() -> Result<Response> {
///     Ok(json_response!({ "status": "ok" }))
/// }
/// ```
pub use toxi_core::json_response;

/// JSON without adding serde_json to your own Cargo.toml: the `json!` macro
/// and the `json` module (`Value`, `parse`, `to_string`, ...).
pub use toxi_core::json;

// ── Optional crate re-exports (behind feature flags) ─────────────────

#[cfg(feature = "database")]
/// Re-export [`toxi_db`] as `db`: ORM with relationships, migrations,
/// soft deletes, and eager loading.
pub use toxi_db as db;

#[cfg(feature = "auth")]
/// Re-export [`toxi_auth`] as `auth`: JWT, OAuth2, RBAC, 2FA, and API keys.
pub use toxi_auth as auth;

#[cfg(feature = "queue")]
/// Re-export [`toxi_queue`] as `queue`: background job orchestration
/// with Postgres and Redis backends.
pub use toxi_queue as queue;

#[cfg(feature = "cache")]
/// Re-export [`toxi_cache`] as `cache`: in-memory caching, and Redis with
/// `cache-redis`.
pub use toxi_cache as cache;

#[cfg(feature = "realtime")]
/// Re-export [`toxi_realtime`] as `realtime`: WebSocket, SSE, and
/// event broadcasting.
pub use toxi_realtime as realtime;

#[cfg(feature = "templates")]
/// Re-export [`toxi_template`] as `template`: server-side rendering.
pub use toxi_template as template;

#[cfg(feature = "mail")]
/// Re-export [`toxi_mail`] as `mail`: SMTP email delivery.
pub use toxi_mail as mail;

#[cfg(feature = "storage")]
/// Re-export [`toxi_storage`] as `storage`: local and S3 file storage.
pub use toxi_storage as storage;

#[cfg(feature = "security")]
/// Re-export [`toxi_security`] as `security`: cryptographic primitives.
pub use toxi_security as security;

#[cfg(feature = "utils")]
/// Re-export [`toxi_utils`] as `utils`: string, date, and validation helpers.
pub use toxi_utils as utils;

/// OpenAPI 3.1 written from your routes and handler types, with a docs
/// page: [`toxi_openapi`], plus the `#[api]` attribute.
///
/// ```rust
/// use toxi::openapi::{api, OpenApiExt};
/// use toxi::prelude::*;
///
/// /// Say hello
/// #[api(tag = "greetings")]
/// async fn hello() -> Json<String> {
///     Json("hello".into())
/// }
///
/// let mut router = Router::new();
/// router.get("/hello", hello);
/// router.openapi("/openapi.json").title("Greeter").docs_ui("/docs");
/// ```
#[cfg(feature = "openapi")]
pub mod openapi {
    pub use toxi_macros::api;
    pub use toxi_openapi::*;
}

#[cfg(feature = "multipart")]
/// `multipart/form-data` uploads, streamed field by field.
pub use toxi_core::multipart;

/// The outbound HTTP client, behind the `client` feature.
///
/// `toxi::client::Client` is a pooled, keep-alive client carrying the same
/// `Body` the server does, so a handler can pass a body straight through.
#[cfg(feature = "client")]
pub use toxi_core::client;

// ── Prelude ──────────────────────────────────────────────────────────

/// Convenience re-exports for ergonomic imports.
///
/// ```rust
/// # #[allow(unused_imports)]
/// use toxi::prelude::*;
/// ```
pub mod prelude {
    // Core
    /// Core framework types: `Application`, `Router`, `Server`, `Handler`,
    /// `Error`, `Result`, `Request`, `Response`, extractors, and more.
    pub use toxi_core::{
        Application, Router, Server, Handler, IntoHandler, handler_fn,
        Error, Result, AnyError, AnyResult,
        Request, Response,
        StatusCode, mpsc, BodyExt,
        ListenAddr, Params, ParamValue,
        CorsConfig, HttpVersion,
        extract::{Json, Path, Query, State, FromRequest, Form, Cookies, RawBody, WebSocketUpgrade, PathParams},
    };

    /// The body type, and the pieces for producing one as it goes.
    pub use toxi_core::types::{Body, BodyClosed, BodyError, BodySender};

    /// `http::Response<Body>`: what a `Router` and the layers over it answer
    /// as a `tower::Service`.
    pub use toxi_core::service::HttpResponse;

    // Middleware
    /// Middleware types: `ServiceBuilder`, `LoggerLayer`, `CorsLayer`,
    /// `CacheLayer`, `MetricsLayer`.
    pub use toxi_middleware::{
        ServiceBuilder, LoggerLayer, CorsLayer,
        CacheLayer, CacheMiddleware, CacheConfig, CacheLayerBuilder,
        MetricsLayer, RequestId, RequestIdLayer,
    };

    #[cfg(feature = "tower-http-full")]
    /// tower-http's `CompressionLayer`, behind `tower-http-full`.
    pub use toxi_middleware::CompressionLayer;

    #[cfg(feature = "multipart")]
    /// The `Multipart` extractor and its field type, behind `multipart`.
    pub use toxi_core::multipart::{Field, Multipart};

    #[cfg(feature = "client")]
    /// The outbound HTTP client, behind `client`. A service that answers one
    /// call by making another needs both halves in scope.
    pub use toxi_core::client::{Client, ClientError, ClientResponse};

    // Config
    /// Application configuration loaded from `toxi.toml` or environment variables.
    pub use toxi_config::Config;
    /// A JSON document. `json!` below builds one; `toxi::json` has parse/to_string.
    pub use toxi_core::json::Value;

    // Response helpers
    /// Response helper functions: `json!({...})`, `text("...")`, `html("...")`,
    /// `ok()`, `no_content()`.
    pub use toxi_core::response::helpers::{json, text, html, ok, no_content};

    // Database
    #[cfg(feature = "database")]
    /// Database types: `Database`, `Model`, `Migration`, `DbPool`, `DbTransaction`,
    /// `OrmError`, `Pagination`, `SortDirection`.
    pub use toxi_db::{Database, Model, Migration, DbPool, DbTransaction, Result as DbResult, OrmError, Pagination, SortDirection};

    #[cfg(feature = "database")]
    /// Commonly used `sqlx` types re-exported for convenience so you don't
    /// need to depend on `sqlx` directly.
    pub use toxi_db::sqlx::{
        query, query_as, query_scalar,
        FromRow, Row,
        Encode, Decode, Type,
        AnyPool, Any,
        postgres::{PgPool, PgRow},
        mysql::{MySqlPool, MySqlRow},
        sqlite::{SqlitePool, SqliteRow},
        Column,
        Acquire, Executor,
    };

    // Auth
    #[cfg(feature = "auth")]
    /// Auth types: `Permission`, `Role`.
    pub use toxi_auth::{Permission, Role};

    // Queue
    #[cfg(feature = "queue")]
    /// Queue types: `Queue`, `Job`.
    pub use toxi_queue::{Queue, Job};
    #[cfg(feature = "queue-postgres")]
    /// `PostgresBackend`, with `queue-postgres`.
    pub use toxi_queue::PostgresBackend;

    // Cache
    #[cfg(feature = "cache")]
    /// Cache trait and backends.
    pub use toxi_cache::Cache;

    // Realtime
    #[cfg(feature = "realtime")]
    /// WebSocket manager for real-time connections.
    pub use toxi_realtime::WebSocketManager;

    // GraphQL
    #[cfg(feature = "graphql")]
    /// GraphQL handler and schema types.
    pub use toxi_graphql::{GraphQLHandler, GraphQLSchema};

    // OpenAPI
    #[cfg(feature = "openapi")]
    /// OpenAPI: `router.openapi(...)` and the `JsonSchema` derive. The rest,
    /// `#[api]` included, is at `toxi::openapi`.
    pub use toxi_openapi::{JsonSchema, OpenApiBuilder, OpenApiExt, OpenApiSpec, ToSchema};

    #[cfg(feature = "plugin")]
    /// Plugin manager, trait, and info types.
    pub use toxi_plugin::{PluginManager, Plugin, PluginInfo};

    // Serde
    /// `Serialize` and `Deserialize` derive macros.
    pub use serde::{Serialize, Deserialize};

    /// `json!` for inline JSON. Re-exported, so nothing has to be added to
    /// your own Cargo.toml to use it.
    pub use serde_json::json;

    /// Build a CORS layer from configuration.
    pub use crate::config_helper::cors_layer_from_config;
}

/// Configuration helper utilities.
pub mod config_helper;

/// Re-export of [`cors_layer_from_config`].
pub use config_helper::cors_layer_from_config;

/// The README and the guides are compiled by `cargo test --doc`, so an
/// example that stops compiling fails the build rather than the reader.
///
/// A page is gated on the features its examples need, so `cargo test`
/// checks what the default feature set can reach and
/// `cargo test --features full` checks the rest.
#[cfg(doctest)]
mod prose {
    #[cfg(feature = "database")]
    #[doc = include_str!("../README.md")]
    pub struct Readme;

    #[doc = include_str!("../docs/guides/getting-started.md")]
    pub struct GettingStarted;

    #[doc = include_str!("../docs/README.md")]
    pub struct DocsIndex;

    #[doc = include_str!("../docs/architecture/overview.md")]
    pub struct ArchitectureOverview;

    #[cfg(feature = "database")]
    #[doc = include_str!("../docs/guides/database.md")]
    pub struct Database;

    #[cfg(all(feature = "auth-oauth2", feature = "auth-redis", feature = "database"))]
    #[doc = include_str!("../docs/guides/authentication.md")]
    pub struct Authentication;

    #[cfg(all(feature = "auth", feature = "database"))]
    #[doc = include_str!("../docs/guides/authorization.md")]
    pub struct Authorization;

    #[cfg(all(feature = "auth", feature = "database"))]
    #[doc = include_str!("../docs/guides/api-keys.md")]
    pub struct ApiKeys;

    #[cfg(all(feature = "queue-postgres", feature = "queue-redis", feature = "database"))]
    #[doc = include_str!("../docs/guides/background-jobs.md")]
    pub struct BackgroundJobs;

    #[cfg(all(feature = "database", feature = "auth"))]
    #[doc = include_str!("../docs/guides/bring-your-own.md")]
    pub struct BringYourOwn;

    #[doc = include_str!("../docs/guides/cli.md")]
    pub struct Cli;

    #[cfg(all(feature = "database", feature = "templates", feature = "multipart"))]
    #[doc = include_str!("../docs/guides/fullstack.md")]
    pub struct Fullstack;

    #[cfg(feature = "realtime")]
    #[doc = include_str!("../docs/guides/realtime.md")]
    pub struct Realtime;

    #[cfg(feature = "openapi")]
    #[doc = include_str!("../docs/guides/openapi.md")]
    pub struct OpenApi;

    #[cfg(feature = "templates")]
    #[doc = include_str!("../docs/guides/static-files.md")]
    pub struct StaticFiles;

    #[cfg(feature = "templates")]
    #[doc = include_str!("../docs/guides/templating.md")]
    pub struct Templating;
}
