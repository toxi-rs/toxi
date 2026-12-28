//! # Toxi Web Framework
//!
//! **Toxi** is a modular, batteries-included web framework for Rust.
//! Built on `hyper` and `tokio`, it provides a complete stack for building
//! production HTTP services: routing, ORM, authentication, real-time
//! communication, background jobs, caching, storage, templates, email,
//! and OpenAPI generation.
//!
//! ## Quick Start
//!
//! ```toml
//! [dependencies]
//! toxi = { version = "4", features = ["full"] }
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
//! ## Feature Flags
//!
//! Enable only what you need via Cargo features:
//!
//! | Feature     | Crate               | Description                           |
//! |-------------|---------------------|---------------------------------------|
//! | `database`  | `toxi-db`           | ORM with relationships & migrations, and auth's RBAC and API keys |
//! | `auth`      | `toxi-auth`         | JWT, sessions, OAuth2, 2FA, hashing   |
//! | `queue`     | `toxi-queue`        | Background job orchestration          |
//! | `cache`     | `toxi-cache`        | In-memory and Redis caching           |
//! | `realtime`  | `toxi-realtime`     | WebSocket and SSE                     |
//! | `templates` | `toxi-template`     | Server-side rendering                 |
//! | `mail`      | `toxi-mail`         | SMTP email delivery                   |
//! | `storage`   | `toxi-storage`      | Local file storage                    |
//! | `security`  | `toxi-security`     | Crypto primitives                     |
//! | `utils`     | `toxi-utils`        | String, date, validation helpers      |
//! | `graphql`   | `toxi-graphql`      | GraphQL integration                   |
//! | `plugin`    | `toxi-plugin`       | Plugin lifecycle hooks                |
//! | `openapi`   | `toxi-openapi`      | OpenAPI spec generation               |
//! | `auth-oauth2` | `toxi-auth`       | OAuth2 client and provider (HTTP client) |
//! | `auth-redis`  | `toxi-auth`       | Redis session store                   |
//! | `storage-s3`  | `toxi-storage`    | S3 backend (AWS SDK)                  |
//! | `tower-http-full` | `tower-http`  | All tower-http layers                 |
//! | `sqlx-full`   | `toxi-db`         | sqlx::query!, query_as!, migrate!     |
//! | `multipart` | `toxi-core`         | `multipart/form-data` uploads         |
//! | `ws`        | `toxi-core`         | WebSocket frames                      |
//! | `client`    | `toxi-core`         | Outbound HTTP, pooled, with deadlines |
//! | `grpc`      | `toxi-core`         | Unary gRPC, both halves. Not in `full` |
//! | `full`      | all of the above    | Everything in this table except `grpc` |
//!
//! `default` is `database`, `auth`, `templates` and `utils`.
//!
//! `full` does not turn on `http3`, which does not build everywhere.
//!
//! ## Bring your own everything
//!
//! Batteries included means batteries removable. Nothing in the request
//! path, the extractors, the router or the error type knows what
//! `toxi-db` is, so any data layer works, named here or not.
//!
//! ```toml
//! # HTTP, routing and extractors. No ORM, no auth, no templates.
//! toxi = { version = "4", default-features = false }
//!
//! # Auth without the ORM: JWT, sessions, OAuth2, password hashing.
//! toxi = { version = "4", default-features = false, features = ["auth"] }
//!
//! # Or skip the facade and take the one crate.
//! toxi-core = "4"
//! ```
//!
//! Handlers decide their own error type:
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
//! `AnyResult` answers 500. To pick the status for an error Toxi has no
//! variant for, use `Error::with_status(StatusCode::CONFLICT, err)`, which
//! keeps the source error in the chain.
//!
//! ## Modular by Design
//!
//! Each crate in the Toxi ecosystem can be used independently:
//!
//! ```toml
//! # Minimal: just routing and HTTP
//! [dependencies]
//! toxi-core = "4"
//!
//! # Add database when needed
//! [dependencies]
//! toxi-core = "4"
//! toxi-db = "4"
//! ```
//!
//! ## Key Concepts
//!
//! - **Extractors**: Typed data pulled from requests (`Json<T>`, `Path<T>`, `State<T>`, etc.)
//! - **Handlers**: Async functions whose parameters are extractors
//! - **Middleware**: Tower-compatible layers (CORS, logging, compression, rate limiting)
//! - **HTTP/2**: First-class support via ALPN or `Server::with_http_version`
//!
//! ## Learn More
//!
//! - [GitHub](https://github.com/meshackbahati/toxi)
//! - [API Documentation](https://docs.rs/toxi)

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
/// Re-export [`toxi_cache`] as `cache`: in-memory and Redis caching.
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

#[cfg(feature = "openapi")]
pub use toxi_openapi as openapi;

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
    /// Queue types: `Queue`, `Job`, `PostgresBackend`.
    pub use toxi_queue::{Queue, Job, PostgresBackend};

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

    // Plugin
    #[cfg(feature = "openapi")]
    /// OpenAPI spec building. The rest of the crate is at `toxi::openapi`.
    pub use toxi_openapi::{OpenApiSpec, OpenApiBuilder, ToSchema};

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

    #[cfg(feature = "queue")]
    #[doc = include_str!("../docs/guides/background-jobs.md")]
    pub struct BackgroundJobs;

    #[cfg(feature = "database")]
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

    #[cfg(feature = "templates")]
    #[doc = include_str!("../docs/guides/static-files.md")]
    pub struct StaticFiles;

    #[cfg(feature = "templates")]
    #[doc = include_str!("../docs/guides/templating.md")]
    pub struct Templating;
}
