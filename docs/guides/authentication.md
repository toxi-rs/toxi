# Authentication

Proving who a caller is. Password hashing, JWTs, cookie sessions, OAuth2
and TOTP codes, with the wiring that puts a user on the request.

Deciding what that user may do is [Authorization](authorization.md), and
machine callers are [API keys](api-keys.md).

## Install

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

`toxi = "4"` is `database`, `auth`, `templates` and `utils`, so the
default build has all of this page. Two parts are opt in:

```toml
# the OAuth2 client and provider
toxi = { version = "4", features = ["auth-oauth2"] }

# the Redis session store
toxi = { version = "4", features = ["auth-redis"] }
```

Auth also works without the ORM. `default-features = false` with
`features = ["auth"]` gives JWT, sessions, OAuth2, Argon2 hashing and the
TOTP maths, and compiles no database crate.

Everything lives under `toxi::auth`. `Role` and `Permission` are in the
prelude.

This is a set of parts, not a finished login system. There are no routes,
no user table and no login page. You write the handlers and call these
from them.

## Passwords

Argon2id, with a fresh random salt per password.

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use toxi::auth::{hash_password, verify_password};

let hash = hash_password("correct horse battery staple")
    .map_err(|e| e.to_string())?;
let ok = verify_password("correct horse battery staple", &hash)
    .map_err(|e| e.to_string())?;
assert!(ok);
# Ok(())
# }
```

`hash_password` returns a PHC string starting with `$argon2id$`. It
carries the algorithm, parameters, salt and hash, so one text column
holds it. `VARCHAR(255)` is enough.

`verify_password` answers `Ok(false)` for a wrong password. An `Err` means
the stored string is not a valid hash, which is a data problem rather than
a failed login.

`PasswordHasher::hash` and `PasswordHasher::verify` are the same two
functions as associated functions. Use whichever reads better.

### Keep both answers the same length

A sign-in that returns early for an unknown address answers in
microseconds where a real account takes tens of milliseconds, and that
difference reads out your user list. `verify_password_or_dummy` hashes
against a fixed dummy when there is no stored hash, so both paths cost the
same:

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use toxi::auth::verify_password_or_dummy;

// `stored` is None when no account matched the address.
let stored: Option<String> = None;
let ok = verify_password_or_dummy("hunter2", stored.as_deref())
    .map_err(|e| e.to_string())?;
assert!(!ok);
# Ok(())
# }
```

Return one message for both cases, "invalid email or password", and the
two branches become indistinguishable.

### Hashing blocks

Both functions are synchronous and deliberately slow, so calling them
straight from a handler holds a runtime worker for the whole computation.
Under load, move them off:

```rust,no_run
use toxi::auth::hash_password;
use toxi::prelude::*;

async fn register(password: String) -> Result<Response> {
    let hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?
        .map_err(|e| Error::InternalServerError(e.to_string()))?;
    Ok(Response::text(hash))
}
```

Length, complexity and breach checks are yours, and so is a limit on login
attempts. Put a rate limiter in front of the login route.

## JWT

A signed token that says "this request belongs to user X until time T".
Verifying needs no database read.

### Claims

| Field | Type | Meaning |
|---|---|---|
| `sub` | `String` | Subject, normally the user id |
| `exp` | `usize` | Expiry, Unix seconds |
| `iat` | `usize` | Issued at, Unix seconds |
| `nbf` | `usize` | Not before, Unix seconds |
| `roles` | `Option<Vec<String>>` | Left out of the token when `None` |
| `permissions` | `Option<Vec<String>>` | Left out when `None` |

```rust,no_run
use toxi::auth::Claims;

let claims = Claims::new("42".to_string(), 3600)
    .with_roles(vec!["admin".to_string()])
    .with_permissions(vec!["posts.write".to_string()]);

assert!(claims.has_role("admin"));
assert!(!claims.has_permission("posts.delete"));
```

`Claims::new(user_id, expiry_secs)` sets `iat` and `nbf` to now and `exp`
to now plus `expiry_secs`. `has_role` and `has_permission` compare exact
strings and answer `false` when the list is `None`.

### JwtManager

Build one at start-up and share it. It derives its keys once, so a shared
manager does no key setup per request.

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use std::sync::Arc;
use toxi::auth::{Claims, JwtManager};

let jwt = Arc::new(JwtManager::new("a-long-random-secret".to_string()));

let token = jwt
    .generate_token(&Claims::new("42".to_string(), 86_400))
    .map_err(|e| e.to_string())?;
let claims: Claims = jwt.verify(&token).map_err(|e| e.to_string())?;
assert_eq!(claims.sub, "42");
# Ok(())
# }
```

| Method | Signature |
|---|---|
| `JwtManager::new` | `(secret: String) -> JwtManager` |
| `generate_token` | `<T: Serialize>(&self, claims: &T) -> Result<String>` |
| `verify` | `(&self, token: &str) -> Result<Claims>` |

`generate_token` signs any `Serialize` value with HS256. `verify` always
decodes into `Claims`, so a custom payload needs at least `sub`, `exp`,
`iat` and `nbf`.

`create_token(user_id, secret, expiry_secs)` and `verify_token(token,
secret)` do the same in one call, building a manager each time. Good for
tests and scripts.

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use toxi::auth::{create_token, verify_token};

let token = create_token("42".to_string(), "secret", 3600)
    .map_err(|e| e.to_string())?;
let claims = verify_token(&token, "secret").map_err(|e| e.to_string())?;
# Ok(())
# }
```

### What verification checks

The signature must match and the algorithm must be HS256. `exp` is
required and must be in the future, with 60 seconds of leeway. There is no
issuer or audience check, and `nbf` is not read. Every failure comes back
as `AuthError::JwtError`, whose inner `jsonwebtoken` error kind tells
expiry apart from a bad signature.

HS256 signs and verifies with one secret, so anything that can check a
token can also mint one. Read the secret from the environment and fail at
start-up when it is missing. `toxi.toml` has `[security] jwt_secret` and
`[security] jwt_expiry`, both read by your code rather than by the crate.

Nothing keeps a list of issued tokens, so a token is good until it
expires. Keep lifetimes short, and use sessions when a login has to be
cancellable from the server.

## Protecting routes

There is no per-route middleware argument. Middleware is a layer, and it
goes on in one of two places.

**Around the whole router**, for anything implementing `tower::Service`
over Toxi's request and response types. `AuthLayer` is one of those:

```rust,no_run
use toxi::auth::middleware::AuthLayer;
use toxi::prelude::*;

async fn me(req: Request) -> Result<Response> {
    let claims = req
        .extensions()
        .get::<toxi::auth::Claims>()
        .ok_or_else(|| Error::Unauthorized("not signed in".to_string()))?;
    Ok(Response::json_val(json!({ "user": claims.sub })))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut router = Router::new();
    router.get("/me", me);

    let service = ServiceBuilder::new()
        .layer(AuthLayer::new("secret".to_string()))
        .service(router);

    let addr: std::net::SocketAddr = "127.0.0.1:3000".parse().unwrap();
    Server::new(service)
        .with_cors(CorsConfig::permissive())
        .listen(addr)
        .await
}
```

`AuthLayer` reads `Authorization: Bearer <token>`, verifies it, and on
success inserts `Claims` into the request extensions, plus an `i64` when
`sub` parses as one. A missing header is a 401 with "Missing authorization
header"; a bad, expired or wrongly signed token is a 401 with "Invalid
token". It reads nothing else: not a cookie, not a query string.

Every request through that service needs a token, including the `OPTIONS`
preflight a browser sends without credentials. That makes it a fit for a
pure API and a poor fit for an app with a login page.

**On the routes of one router**, with `Router::layer`. That takes a
`tower::Layer` whose service implements `Endpoint`, Toxi's own one-method
handler trait, and it applies to routes registered after it:

```rust,no_run
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use toxi::auth::JwtManager;
use toxi::middleware::tower::Layer;
use toxi::prelude::*;
use toxi::router::{Endpoint, EndpointService};

struct RequireToken {
    inner: EndpointService,
    jwt: Arc<JwtManager>,
}

impl Endpoint for RequireToken {
    fn call(&self, mut req: Request) -> Pin<Box<dyn Future<Output = Result<Response>> + Send>> {
        let jwt = self.jwt.clone();
        let inner = self.inner.clone();
        Box::pin(async move {
            let token = req
                .headers()
                .get("authorization")
                .and_then(|h| h.to_str().ok())
                .and_then(|h| h.strip_prefix("Bearer "))
                .ok_or_else(|| Error::Unauthorized("no bearer token".to_string()))?
                .to_string();

            let claims = jwt
                .verify(&token)
                .map_err(|_| Error::Unauthorized("invalid token".to_string()))?;
            req.extensions_mut().insert(claims);

            inner.call(req).await
        })
    }
}

struct RequireTokenLayer {
    jwt: Arc<JwtManager>,
}

impl Layer<EndpointService> for RequireTokenLayer {
    type Service = RequireToken;

    fn layer(&self, inner: EndpointService) -> Self::Service {
        RequireToken { inner, jwt: self.jwt.clone() }
    }
}

fn routes(jwt: Arc<JwtManager>) -> Router {
    let mut router = Router::new().layer(RequireTokenLayer { jwt });
    router.get("/me", || async { Response::text("me") });
    router
}
```

**Or in the handler**, which is the simplest thing when public and
protected routes share a router. A small helper reads the token from
wherever you accept it and the handler decides what to do without one. The
cost is that a new route is public until you add the call.

### Public and protected side by side

To get the layer's behaviour for some paths only, build two routers and
pick between them with a small service of your own:

```rust,no_run
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use toxi::auth::middleware::AuthLayer;
use toxi::middleware::tower::Service;
use toxi::prelude::*;

#[derive(Clone)]
struct PrefixSplit<A, B> {
    prefix: &'static str,
    open: A,
    guarded: B,
}

impl<A, B> Service<Request> for PrefixSplit<A, B>
where
    A: Service<Request, Response = Response, Error = Error> + Clone + Send + 'static,
    A::Future: Send + 'static,
    B: Service<Request, Response = Response, Error = Error> + Clone + Send + 'static,
    B::Future: Send + 'static,
{
    type Response = Response;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<Response>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<std::result::Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request) -> Self::Future {
        if req.uri().path().starts_with(self.prefix) {
            let mut svc = self.guarded.clone();
            Box::pin(async move { svc.call(req).await })
        } else {
            let mut svc = self.open.clone();
            Box::pin(async move { svc.call(req).await })
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut public = Router::new();
    public.post("/auth/login", || async { Response::text("login") });

    let mut api = Router::new();
    api.get("/api/me", || async { Response::text("me") });

    let guarded = ServiceBuilder::new()
        .layer(AuthLayer::new("secret".to_string()))
        .service(api);

    let service = PrefixSplit { prefix: "/api/", open: public, guarded };
    let addr: std::net::SocketAddr = "127.0.0.1:3000".parse().unwrap();
    Server::new(service).listen(addr).await
}
```

End the prefix with `/`. A prefix of `/api` also catches `/apiary`. The
same shape can branch on `req.method()`, which is how you let `OPTIONS`
preflights through to an unguarded router.

CORS is a server setting rather than a layer: `Server::with_cors` takes a
`CorsConfig` and puts the headers on every response, preflight included.

## What lands on the request

None of these pass a typed user around. They put plain values into the
request extensions, and handlers read them back by type.

| Set by | Value |
|---|---|
| `AuthLayer` | `Claims`, plus `i64` when `claims.sub` parses as an integer |
| `SessionLayer` | `Arc<Session>`, `String` (the session's `user_id`), plus `i64` when it parses |
| `ApiKeyMiddleware::authenticate` | `i64`, the key owner's user id |

```rust,no_run
use std::sync::Arc;
use toxi::auth::{Claims, Session};
use toxi::prelude::*;

async fn whoami(req: Request) -> Result<Response> {
    if let Some(claims) = req.extensions().get::<Claims>() {
        return Ok(Response::text(claims.sub.clone()));
    }
    if let Some(session) = req.extensions().get::<Arc<Session>>() {
        return Ok(Response::text(session.user_id.clone()));
    }
    Err(Error::Unauthorized("sign in first".to_string()))
}
```

A request holds one value per type. `SessionLayer` and the request id
middleware both insert a `String`, so whichever runs later wins. Read the
session through `Arc<Session>` instead.

The role guards in [Authorization](authorization.md) read the `i64`, which
means they need numeric user ids. With UUID user ids, `Claims` still
arrives and the `i64` does not.

## A login handler

Putting the pieces together: look the account up, verify in constant time,
mint a token.

```rust,no_run
use std::sync::Arc;
use toxi::auth::{verify_password_or_dummy, Claims, JwtManager};
use toxi::prelude::*;

#[derive(Clone)]
struct AppState {
    db: DbPool,
    jwt: Arc<JwtManager>,
}

#[derive(Deserialize)]
struct Credentials {
    email: String,
    password: String,
}

async fn login(mut req: Request) -> Result<Response> {
    let State(state): State<AppState> = State::from_request(&mut req).await?;
    let Json(body): Json<Credentials> = Json::from_request(&mut req).await?;

    let row = state
        .db
        .fetch_one_sql(
            toxi::db::query("SELECT id, password_hash FROM users WHERE email = ?")
                .bind(&body.email),
        )
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?;

    let stored: Option<String> = row.as_ref().and_then(|r| r.try_get("password_hash").ok());

    let ok = verify_password_or_dummy(&body.password, stored.as_deref())
        .map_err(|e| Error::InternalServerError(e.to_string()))?;
    if !ok {
        return Err(Error::Unauthorized("invalid email or password".to_string()));
    }

    let id: i64 = row
        .as_ref()
        .and_then(|r| r.try_get("id").ok())
        .ok_or_else(|| Error::Unauthorized("invalid email or password".to_string()))?;

    let token = state
        .jwt
        .generate_token(&Claims::new(id.to_string(), 86_400))
        .map_err(|e| Error::InternalServerError(e.to_string()))?;

    Ok(Response::json_val(json!({ "token": token })))
}
```

`AuthError` maps to `toxi::Error` by hand, as above, or through a `From`
impl on an error type of your own. See
[Getting started](getting-started.md) for the three shapes a handler may
return.

## Sessions

A session keeps the state on the server and gives the browser a random id
in a cookie. Pick it over a JWT when a login has to end on demand.

| Type | Role |
|---|---|
| `Session` | `id`, `user_id`, `created_at`, `expires_at` and a `data` map of JSON values |
| `SessionStore` | The trait: `create`, `get`, `update`, `delete`, `cleanup_expired` |
| `InMemorySessionStore` | A map in your process |
| `RedisSessionStore` | JSON in Redis under a key prefix, with a TTL |
| `SessionManager` | A wrapper over `Arc<dyn SessionStore>` |
| `SessionLayer` | The layer that loads the session from the cookie |

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use std::sync::Arc;
use toxi::auth::{InMemorySessionStore, Session, SessionLayer, SessionManager, SessionStore};
use toxi::prelude::*;

let store: Arc<dyn SessionStore> = Arc::new(InMemorySessionStore::new());
let manager = SessionManager::new(store.clone());   // for handlers
let layer = SessionLayer::with_defaults(store);     // for the server

let mut session = Session::new("42".to_string(), 3600);
session.set_data("theme".to_string(), json!("dark"));

let id = manager.create(session).await.map_err(|e| e.to_string())?;
let loaded: Option<Arc<Session>> = manager.get(&id).await.map_err(|e| e.to_string())?;
manager.delete(&id).await.map_err(|e| e.to_string())?;
# Ok(())
# }
```

`Session::id` is a random UUID v4 and `user_id` is a `String`, so UUID and
numeric ids both fit. `renew(ttl)` moves `expires_at` on your copy, so
save it with `manager.update(session)` afterwards. Stores key sessions by
the SHA-256 of the id, so a dump of the store yields nothing replayable.
`SessionManager` keeps its store private: build the `Arc<dyn SessionStore>`
yourself when the layer and your handlers both need it.

An expired session is refused and dropped on read.
`store.cleanup_expired()` sweeps the rest and answers how many went; the
in-memory store also sweeps itself once it is holding enough entries.

### Redis

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use std::sync::Arc;
use toxi::auth::{RedisSessionStore, SessionStore};

let store: Arc<dyn SessionStore> =
    Arc::new(RedisSessionStore::new("redis://127.0.0.1/", "myapp:session")
        .map_err(|e| e.to_string())?);
# Ok(())
# }
```

Needs `features = ["auth-redis"]`. Keys carry the hash and the session as
JSON, with a Redis expiry matching the session's. The constructor only
parses the URL, so a connection problem shows up on the first call. Redis
expires the keys itself, so `cleanup_expired` there is a no-op.

`RedisSessionStore::with_legacy_lookup(url, prefix)` also reads sessions
written by Toxi 3.x under the raw id, rewriting each under its hash as it
goes. It is for the window after an upgrade: while it is on, the old keys
are still usable credentials, so switch back to `new` once the pre-upgrade
sessions have expired.

### The layer

```rust,no_run
use std::sync::Arc;
use toxi::auth::{InMemorySessionStore, SessionLayer, SessionStore};
use toxi::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let store: Arc<dyn SessionStore> = Arc::new(InMemorySessionStore::new());

    let mut router = Router::new();
    router.get("/", || async { Response::text("hi") });

    let service = ServiceBuilder::new()
        .layer(SessionLayer::with_defaults(store))
        .service(router);

    let addr: std::net::SocketAddr = "127.0.0.1:3000".parse().unwrap();
    Server::new(service).listen(addr).await
}
```

`SessionLayer::new(store, cookie_secure, cookie_http_only, ttl_secs)`
spells the settings out; `with_defaults` is secure, HttpOnly and an hour.
The cookie is named `toxi_session`. On each request the layer looks it up,
and when a live session comes back it puts `Arc<Session>` and the user id
on the request and re-sends the cookie with a fresh `Max-Age`.

The layer never creates or deletes sessions. Your handlers do, and the
login response sets the first cookie itself:

```rust,no_run
use std::sync::Arc;
use toxi::auth::{Session, SessionManager};
use toxi::prelude::*;

async fn login(mut req: Request) -> Result<Response> {
    let State(sessions): State<Arc<SessionManager>> = State::from_request(&mut req).await?;

    // ... verify the password first, then:
    let id = sessions
        .create(Session::new("42".to_string(), 3600))
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?;

    let cookie = format!(
        "toxi_session={id}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=3600"
    );
    let mut res = Response::json_val(json!({ "ok": true }));
    res.headers_mut().insert(
        "set-cookie",
        cookie.parse().map_err(|_| Error::InternalServerError("bad cookie".to_string()))?,
    );
    Ok(res)
}

async fn logout(mut req: Request) -> Result<Response> {
    let State(sessions): State<Arc<SessionManager>> = State::from_request(&mut req).await?;
    if let Some(session) = req.extensions().get::<Arc<Session>>() {
        sessions
            .delete(&session.id)
            .await
            .map_err(|e| Error::InternalServerError(e.to_string()))?;
    }
    let mut res = Response::ok();
    res.headers_mut().insert(
        "set-cookie",
        "toxi_session=; Path=/; Max-Age=0"
            .parse()
            .map_err(|_| Error::InternalServerError("bad cookie".to_string()))?,
    );
    Ok(res)
}
```

Make a new `Session` at login rather than reusing an id from before the
user signed in. The cookie's `Max-Age` slides on every request while the
stored `expires_at` stays put, so call `renew` and `update` when you want
a sliding session. The layer sets `Set-Cookie` with `insert`, which
replaces any other cookie on the response, so set your cookies in one
place. `SameSite=Lax` leaves top-level GET navigations alone, so keep
state changes off GET routes and add a CSRF check for cookie logins.

## OAuth2

Behind `features = ["auth-oauth2"]`. Sign the user in somewhere else, then
mint your own token or session.

```rust,no_run
# async fn demo() -> std::result::Result<(), Box<dyn std::error::Error>> {
use toxi::auth::oauth2::{generate_pkce, OAuth2Client, OAuth2Config, ProviderConfig};

let config: OAuth2Config = ProviderConfig::github().to_config(
    "client-id".to_string(),
    "client-secret".to_string(),
    "https://example.com/auth/callback".to_string(),
);
let client = OAuth2Client::new(config);

// at the start of the flow: keep `state` and `verifier` in the session
let (verifier, challenge) = generate_pkce();
let url = client
    .authorization_url("random-state", Some(&challenge))
    .map_err(|e| e.to_string())?;

// in the callback
let tokens = client
    .exchange_code_with_state("code-from-query", "state-from-query", "random-state", Some(&verifier))
    .await
    .map_err(|e| e.to_string())?;
let profile = client
    .get_userinfo(&tokens.access_token)
    .await
    .map_err(|e| e.to_string())?;
# Ok(())
# }
```

`ProviderConfig::google()`, `github()` and `microsoft()` carry the three
endpoints and default scopes; `OAuth2Config` takes them by hand for
anyone else. `exchange_code_with_state` compares the returned state with
the one you stored, in constant time, and refuses a mismatch, which is the
check that stops a forged callback. `refresh_token` trades a refresh token for a new set.

## Two-factor codes

TOTP, the six digit kind from an authenticator app.

```rust,no_run
use toxi::auth::security::two_factor;

let secret = two_factor::generate_secret();
```

`generate_secret` returns 20 random bytes, Base64 encoded. Hand it to the
user's authenticator app during setup, and store it through a
`TotpCipher`, which seals it with AES-256-GCM under a 32 byte key your
application holds. A TOTP secret cannot be hashed, because verifying a
code means generating it.

Codes are SHA-1, six digits, a 30 second step, with one step of tolerance
either side, checked against the server clock. A server whose time has
drifted rejects valid codes.

Verify with a `TotpGuard`. The
guard caps attempts per user per window and consumes the step a code
belongs to, so a code cannot be used twice:

```rust,no_run
use std::sync::Arc;
use toxi::auth::security::two_factor::{self, CodeCheck, TotpGuard};
use toxi::auth::security::TotpCipher;
use toxi::prelude::*;

#[derive(Clone)]
struct AppState {
    db: DbPool,
    totp: Arc<TotpGuard>,
    cipher: Arc<TotpCipher>,
}

#[derive(Deserialize)]
struct CodeBody {
    user_id: i64,
    code: String,
}

async fn second_factor(mut req: Request) -> Result<Response> {
    let State(state): State<AppState> = State::from_request(&mut req).await?;
    let Json(body): Json<CodeBody> = Json::from_request(&mut req).await?;

    let secret = two_factor::get_secret(&state.db, body.user_id, &state.cipher)
        .await
        .map_err(|e| Error::InternalServerError(e.to_string()))?
        .ok_or_else(|| Error::BadRequest("two-factor is not enabled".to_string()))?;

    match state.totp.check(body.user_id, &secret, &body.code) {
        CodeCheck::Accepted => Ok(Response::json_val(json!({ "ok": true }))),
        CodeCheck::RateLimited => Err(Error::RateLimited("too many attempts".to_string())),
        CodeCheck::Replayed | CodeCheck::Rejected => {
            Err(Error::Unauthorized("invalid code".to_string()))
        }
    }
}
```

`TotpGuard::new()` allows five attempts per user per minute;
`with_limit(max_attempts, window_secs)` sets your own. Its state is per
process, so several processes each keep their own count.

`two_factor::verify_code(secret, code)` is the bare check, with no replay
protection and no throttling. Use the guard for anything a user logs in
with.

`two_factor::enable(db, user_id, secret, cipher)`, `disable(db, user_id)`
and `get_secret(db, user_id, cipher)` read and write `two_factor_secret`
and `two_factor_enabled` on your `users` table. They need the `database`
feature. The column holds the sealed secret, 76 characters for one from
`generate_secret`, so give it a `VARCHAR(96)`.

## Email verification and password reset

Two small token stores, also behind `database`.

```rust,no_run
use toxi::auth::security::{email_verification, password_reset};
use toxi::prelude::*;

async fn flows(db: &DbPool) -> AnyResult<Response> {
    // email: write a token, mail the link, verify on click
    let token = email_verification::create_token(db, 42).await?;
    let verified: bool = email_verification::verify_email(db, &token).await?;
    let done: bool = email_verification::is_verified(db, 42).await?;

    // reset: issue, look up the owner, then spend it
    let reset = password_reset::create_token(db, 42).await?;
    if let Some(user_id) = password_reset::verify_token(db, &reset).await? {
        // set the new hash for `user_id` here
        password_reset::consume_token(db, &reset).await?;
    }
    password_reset::cleanup_expired(db).await?;

    Ok(Response::ok())
}
```

Email verification uses `verification_token` and `email_verified` columns
on `users`. Reset tokens live in a `password_reset_tokens` table with
`user_id`, `token`, `expires_at` and `created_at`, and last an hour. Both
columns hold the SHA-256 of the token and both lookups match on that
digest, so the string `create_token` returns is the only usable copy: mail
it, because it cannot be read back out. Spend a token with `consume_token`
as soon as the password changes, and run `cleanup_expired` on a timer.

Write the migrations for these columns and tables yourself. The crate runs
the queries, it does not create the schema.

## Tables

| Feature | Schema |
|---|---|
| Email verification, 2FA | `verification_token`, `email_verified`, `two_factor_secret`, `two_factor_enabled` on `users` |
| Password reset | `password_reset_tokens` |
| Roles and permissions | `roles`, `permissions`, `role_permissions`, `user_roles`, see [Authorization](authorization.md) |
| API keys | `api_keys`, see [API keys](api-keys.md) |

Ids and timestamps are `i64`, timestamps in Unix seconds. Queries use `?`
placeholders through `toxi::db::query`, which [Database](database.md)
translates per backend.

## Next

- [Authorization](authorization.md) for roles and permissions
- [API keys](api-keys.md) for machine callers
- [Database](database.md) for the ORM and migrations
- [Fullstack](fullstack.md) wires a login into a rendered app
