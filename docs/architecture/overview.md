# Architecture

How a request gets from a socket to a handler and back, and which crate
owns each step.

## The crates

Twenty crates on one version number. `toxi`, the facade, depends on all
of them and re-exports the ones your features turn on.

```text
toxi-config  ──> toxi-core ──> toxi-middleware ──> toxi
                     │              │                ^
                     ├──> toxi-template               │
                     ├──> toxi-openapi ───────────────┤
                     ├──> toxi-testing                │
                     ├──> toxi-plugin ────────────────┤
                     ├──> toxi-auth ──┐               │
                     └──> toxi-graphql┤               │
                                      v               │
                       toxi-macros <──> toxi-db ──────┤
                                                      │
toxi-queue  toxi-cache  toxi-realtime  toxi-mail ─────┤
toxi-storage  toxi-security  toxi-utils ──────────────┘
```

`toxi-db` does not depend on `toxi-core`, and `toxi-core` does not know
`toxi-db` exists. The ORM, the queue, the cache, realtime, mail, storage,
security and utils all stand alone, which is what makes
`default-features = false` a working build rather than a crippled one.

`toxi-cli` is the `toxi` binary. It depends on core, config, db, auth,
middleware and queue so that `migrate`, `seed` and `queue` can talk to
the same types your app uses.

## Serving a connection

`toxi-core` handles HTTP/1.1 itself. An accepted socket goes to Toxi's
own codec, behind the `h1` feature and on by default. The codec reads the
head, frames the request and writes the answer, reusing one read buffer
and one write buffer for the life of the connection rather than one pair
per request.

Two kinds of connection go to hyper instead, with the bytes already read
handed along so hyper sees the request from its first byte:

- HTTP/2, recognised by the connection preface before the request is
  framed.
- Anything carrying `Upgrade`, WebSockets included, because hyper owns
  the upgrade machinery the extractors are written against.

HTTP/3 is behind the `http3` feature and runs its own QUIC listener.

Building with `default-features = false` on `toxi-core` turns the codec
off and gives every connection to hyper. That is the build you want if
you stream very large request bodies, since the codec buffers them.

### Framing is refused, not guessed

Request smuggling lives in disagreements between two parsers, so the
codec rejects anything ambiguous with a 400 rather than picking a
reading: `Content-Length` together with `Transfer-Encoding`, two
`Content-Length` headers that disagree, a `Transfer-Encoding` whose last
coding is not `chunked`, a chunk size with a leading `+` or surrounding
whitespace, an absolute-form target whose authority disagrees with
`Host`, a missing or repeated `Host`, `TRACE` with a body, `CONNECT`, and
`*` as a target for any method but `OPTIONS`.

`Content-Length` is read as digits only. Rust's integer parser accepts a
leading `+`, and a proxy that rejects `+6` while the server reads `6` is
exactly the disagreement an attacker is looking for.

A handler's own `Content-Length` is dropped and recomputed, except on
HEAD. A handler that set one that did not match its body was splitting
the response.

## BodyAdapter

`BodyAdapter<S>` sits between a hyper connection and your service. It is
a tower service from `hyper::Request<Incoming>` to
`hyper::Response<Body>`, and for each request it:

1. Logs a WebSocket upgrade if the `Upgrade` header says so. Nothing is
   intercepted; your route handles the upgrade through the
   `WebSocketUpgrade` extractor.
2. Wraps the body so the service receives a `ToxiRequest`.
3. Calls the service.
4. Turns `Ok(response)` into a hyper response, and `Err(error)` into an
   error response.
5. Adds CORS headers to either, if a `CorsConfig` was set.

The service's error never reaches hyper. Every `Err` becomes an ordinary
response and the connection stays open, so a handler returning
`Err(Error::NotFound(..))` produces a 404 and the client can ask again.

`Server` and `SecureServer` are thin wrappers over an accept loop and
`BodyAdapter`. For a different loop, a Unix socket or your own TLS
acceptor, you can serve connections with hyper and `BodyAdapter`
yourself.

## Bodies

`Body` is an enum, not a trait object.

```rust,no_run
use toxi::types::Body;

let nothing = Body::empty();
let bytes = Body::from("hello".to_string());
```

`Empty`, `Full`, `Incoming` and `Boxed`. The common cases are no body,
bytes already in hand, or hyper's own stream, so they are variants and
cost no allocation. `Boxed` is there for everything else, including a
streaming response you build yourself. `BoxBody` is an alias for `Body`.

## Routing

`Router` holds a prefix tree of routes, a list of router-level
middleware, optional shared state and an optional CORS config, each
behind an `Arc`. Cloning a router per request is an atomic increment
rather than a copy of the route table.

Matching is by specificity, not registration order: a literal segment
beats a parameter, so `/users/new` wins over `/users/:id` whichever went
in first. `HEAD` falls back to the `GET` handler. A path that exists
under another method answers 405 rather than 404, and an unhandled
`OPTIONS` answers 204 so that CORS preflight works.

Each `:param` is captured as the exact text in the URL. `ParamValue`
wraps a `&str` and derefs to one, and `Path<T>` deserializes that text
into the type the handler asked for.

State lives in an `http::Extensions` on the router, one value per type.
`with_state` inserts, `State<T>` extracts. It is immutable once built, so
a request pays no lock to read it.

## Handlers

A handler is an async function whose parameters are extractors, up to
twelve of them, run left to right. `Json<T>`, `Form<T>` and `Body<T>`
each consume the request body, so a handler uses at most one.

What a handler returns is generic. All four of these are handlers:

```rust,no_run
use toxi::prelude::*;

#[derive(Debug, thiserror::Error)]
#[error("nope")]
struct MyError;

impl From<MyError> for Error {
    fn from(e: MyError) -> Self {
        Error::Conflict(e.to_string())
    }
}

async fn a() -> Response {
    Response::ok()
}

async fn b() -> Result<Response> {
    Ok(Response::ok())
}

async fn c() -> std::result::Result<Response, MyError> {
    Err(MyError)
}

async fn d() -> AnyResult<Response> {
    let _ = std::fs::read_to_string("Cargo.toml")?;
    Ok(Response::ok())
}

fn routes(router: &mut Router) {
    router.get("/a", a);
    router.get("/b", b);
    router.get("/c", c);
    router.get("/d", d);
}
```

`Result<Response, E>` works for any `E: Into<Error>`, so one `From` impl
is all a domain error type needs and it chooses its own status.
`AnyResult<Response>` needs nothing and answers 500, except that a Toxi
`Error` passed through it keeps its own status.

Because the output is generic, a closure handler needs a return type it
can infer. Return the response rather than a bare `Ok(..)`.

Twelve is the limit. A handler that wants more than that is usually
better off grouping the extras into one `State<T>` struct or a custom
extractor.

## Middleware

Two layers of it, at different depths.

`Router::layer` wraps each endpoint. The layer's service has to implement
`Endpoint`, which means it speaks `ToxiRequest` and `ToxiResponse`. This
is where per-route concerns go.

A `ServiceBuilder` around the whole router wraps the router itself.
`toxi-middleware`'s layers fit here: `LoggerLayer`, `MetricsLayer`,
`CacheLayer` and the rest, all of them tower services over `ToxiRequest`.

```rust,no_run
use toxi::prelude::*;

fn build(router: Router) -> impl toxi::middleware::tower::Service<toxi::ToxiRequest> {
    ServiceBuilder::new()
        .layer(LoggerLayer)
        .layer(MetricsLayer)
        .service(router)
}
```

tower-http's layers work over `http::Request` and `http::Response`
rather than Toxi's own, so they go outside `BodyAdapter` rather than
inside. Most of them are behind the `tower-http-full` feature. CORS is
the common case and has a shorter route: `Server::with_cors(CorsConfig)`.

## Errors

`Error` carries a status with each variant: `BadRequest` 400,
`Unauthorized` 401, `Forbidden` 403, `NotFound` 404, `MethodNotAllowed`
405, `Conflict` 409, `Validation` 422, `RateLimited` 429,
`InternalServerError` 500, `ServiceUnavailable` 503.

`Error::with_status(status, err)` picks a status for a foreign error and
keeps the original in the source chain.

The default rendering is JSON: the error's status, `Content-Type:
application/json` and `{"error":"<message>"}`. A 4xx says what was
wrong. A 5xx says only the status, `{"error":"Internal Server Error"}`,
and the detail goes to the log. With `TOXI_ENV=development` a 5xx body
keeps the detail, which helps on your own machine and nowhere else.

Every error response carries `Server: Toxi/<version>`.

`Result<T>` is `Result<T, E = Error>`, which keeps the prelude's alias
from shadowing `std::result::Result` for third-party derive macros in the
same module.

## The server

`Server::new(service)` takes anything that is a tower service from
`ToxiRequest` to `ToxiResponse`, which a `Router` is.

| Setting | Default |
|---|---|
| `bind` / `listen` | none, required |
| `with_body_limit` | 10 MB, enforced with a 413 |
| `with_body_idle_timeout` | 30 s |
| `workers` | one per core |
| `max_connections` | unlimited, per worker when set |
| `with_http_version` | HTTP/1.1 |
| `with_cors` | off |

HTTP/2 windows are 256 KiB per stream and 1 MiB per connection on all
three h2 paths. A TLS listener advertises the ALPN it actually serves:
`http/1.1` for `Http1`, `h2` for `Http2`, both for `Auto`.
`adaptive_window` is on for cleartext `Auto` and off for cleartext
`Http2`, which is a deliberate split: upstream h2 measured slower with it
over TLS, and good on cleartext.

`SecureServer` takes the same hardening: body limit, request head
timeout, read buffer cap and h2 windows.

`listen` returns on Ctrl-C or SIGTERM. It stops accepting, waits for
in-flight requests, then returns `Ok(())`.

## Where to go next

- [Getting started](../guides/getting-started.md)
- [Breaking changes in 4.0.0](../../BREAKING-4.0.0.md)
- [rust-toxi.dev](https://rust-toxi.dev/docs/toxi) for the per-crate
  reference
