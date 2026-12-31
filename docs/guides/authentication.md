# Authentication

Check who a caller is: password hashing, JWTs, cookie sessions, OAuth2
and two-factor codes, plus the layers that put the user on the request.

Deciding what that user may do is [Authorization](authorization.md), and
machine callers are [API keys](api-keys.md).

## Install

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

The default features cover this page except for two opt-in parts:

```toml
# the OAuth2 client and provider
toxi = { version = "4", features = ["auth-oauth2"] }

# the Redis session store
toxi = { version = "4", features = ["auth-redis"] }
```

Auth also works without the database: `default-features = false` with
`features = ["auth"]` gives JWT, sessions, password hashing and TOTP.

Everything lives under `toxi::auth`. `Role` and `Permission` are in the
prelude.

These are building blocks, not a finished login system: you write the
routes, the user table and the login page, and call these from them.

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

`hash_password` returns a string starting with `$argon2id$` that includes
the salt and settings. Store it in one text column; `VARCHAR(255)` is
enough.

`verify_password` returns `Ok(false)` for a wrong password. An `Err` means
the stored string is not a valid hash.

`PasswordHasher::hash` and `PasswordHasher::verify` do the same thing.

### Unknown users

If a login returns early for an unknown email, an attacker can tell from
the response time which emails have accounts. `verify_password_or_dummy`
takes the same time whether or not there is a stored hash:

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

Return the same message in both cases, such as "invalid email or
password".

### Hashing blocks

Hashing is slow on purpose and blocks the thread. Under load, run it with
`spawn_blocking`:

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

Password rules and login attempt limits are up to you. Put a rate limiter
in front of the login route.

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

Build one at startup and share it.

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
secret)` do the same in one call. They suit tests and scripts.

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

The signature must match, the algorithm must be HS256, and `exp` must be
in the future (with 60 seconds of leeway). Issuer, audience and `nbf` are
not checked. Failures return `AuthError::JwtError`, whose inner error
kind tells an expired token from a bad signature.

The same secret signs and verifies, so keep it private. Read it from the
environment and stop at startup if it is missing. `toxi.toml` has
`[security] jwt_secret` and `[security] jwt_expiry` for your code to read.

A token stays valid until it expires and cannot be revoked. Keep
lifetimes short, and use sessions when you need to end a login from the
server.

## Protecting routes

Middleware is a layer, and you can put it in two places.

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

`AuthLayer` reads `Authorization: Bearer <token>`, verifies it, and puts
`Claims` into the request extensions (plus an `i64` when `sub` is a
number). A missing or invalid token gets 401. It does not read cookies or
query strings.

Every request through it needs a token, including browser `OPTIONS`
preflights, so it suits a pure API better than an app with a login page.

**On the routes of one router**, with `Router::layer`. It takes a
`tower::Layer` whose service implements `Endpoint`, and wraps every route
on the router. `Router::route_layer` takes the same layer and wraps only
the routes registered after it, for a router with some open routes:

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

**Or in the handler**, which is simplest when public and protected routes
share a router: call a small helper that checks the token. Remember that
a new route is public until you add the call.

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

// a Router and the layers over it answer HttpResponse, http::Response<Body>
impl<A, B> Service<Request> for PrefixSplit<A, B>
where
    A: Service<Request, Response = HttpResponse, Error = Error> + Clone + Send + 'static,
    A::Future: Send + 'static,
    B: Service<Request, Response = HttpResponse, Error = Error> + Clone + Send + 'static,
    B::Future: Send + 'static,
{
    type Response = HttpResponse;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<HttpResponse>> + Send>>;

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

End the prefix with `/`, since `/api` would also match `/apiary`. You can
branch on `req.method()` the same way to let `OPTIONS` preflights through.

CORS is set on the server with `Server::with_cors`.

## What lands on the request

The auth layers put plain values into the request extensions, and
handlers read them back by type.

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

Extensions hold one value per type, and the request id middleware also
inserts a `String`, so read the session through `Arc<Session>` rather
than `String`.

The role guards in [Authorization](authorization.md) read the `i64`, so
they need numeric user ids.

## A login handler

Look up the account, check the password, and issue a token:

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

Convert `AuthError` to `toxi::Error` by hand, as above, or with a `From`
impl on your own error type.

## Sessions

A session keeps state on the server and gives the browser a random id in
a cookie. Use sessions instead of JWTs when you need to end a login on
demand.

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

`Session::id` is a random UUID and `user_id` is a `String`, so numeric and
UUID user ids both work. `renew(ttl)` extends your copy; save it with
`manager.update(session)`. Stores only keep a hash of the session id.
Create the `Arc<dyn SessionStore>` yourself so the layer and your
handlers can share it.

Expired sessions are refused. `store.cleanup_expired()` removes old ones
and returns how many; the in-memory store also cleans up on its own.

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

Needs `features = ["auth-redis"]`. Sessions expire in Redis on their own.
The constructor does not connect, so connection errors show up on the
first call.

Upgrading from Toxi 3.x? `RedisSessionStore::with_legacy_lookup(url,
prefix)` also accepts sessions created by 3.x. Switch back to `new` once
those sessions have expired.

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
sets each option; `with_defaults` is Secure, HttpOnly and one hour. The
cookie is named `toxi_session`. When it finds a live session, the layer
puts `Arc<Session>` and the user id on the request and refreshes the
cookie.

The layer does not create or delete sessions. Your login and logout
handlers do that and set the cookie:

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

- Create a new `Session` at login; do not reuse one from before sign-in.
- The stored `expires_at` does not move on its own. Call `renew` and
  `update` for a sliding session.
- The layer replaces any other `Set-Cookie` header on the response, so
  set your cookies in one place.
- Keep state changes off GET routes and add CSRF protection for cookie
  logins.

## OAuth2

Needs `features = ["auth-oauth2"]`. Let the user sign in with another
provider, then issue your own token or session.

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

`ProviderConfig::google()`, `github()` and `microsoft()` come ready; build
an `OAuth2Config` by hand for other providers. `exchange_code_with_state`
checks that the returned state matches the one you stored, which protects
against forged callbacks. `refresh_token` exchanges a refresh token for
new tokens.

## Two-factor codes

TOTP, the six digit kind from an authenticator app.

```rust,no_run
use toxi::auth::security::two_factor;

let secret = two_factor::generate_secret();
```

Give the secret to the user's authenticator app during setup. Store it
encrypted with a `TotpCipher` (AES-256-GCM under a 32 byte key you keep).

Codes are six digits with a 30 second step, and one step either side is
accepted. Keep the server clock accurate.

Check codes with a `TotpGuard`. It limits attempts per user and refuses a
code that was already used:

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
`with_limit(max_attempts, window_secs)` sets your own. Counts are kept
per process.

`two_factor::verify_code(secret, code)` checks a code with no attempt
limit or reuse check. Use the guard for logins.

`two_factor::enable(db, user_id, secret, cipher)`, `disable(db, user_id)`
and `get_secret(db, user_id, cipher)` read and write `two_factor_secret`
and `two_factor_enabled` on your `users` table (needs `database`). Make
`two_factor_secret` a `VARCHAR(96)`.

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
on `users`. Reset tokens are stored in a `password_reset_tokens` table
with `user_id`, `token`, `expires_at` and `created_at`, and last an hour.
Only a hash of each token is stored, so the string `create_token` returns
is the only copy: send it in the email. Call `consume_token` as soon as
the password changes, and run `cleanup_expired` regularly.

Create these columns and tables in your own migrations.

## Tables

| Feature | Schema |
|---|---|
| Email verification, 2FA | `verification_token`, `email_verified`, `two_factor_secret`, `two_factor_enabled` on `users` |
| Password reset | `password_reset_tokens` |
| Roles and permissions | `roles`, `permissions`, `role_permissions`, `user_roles`, see [Authorization](authorization.md) |
| API keys | `api_keys`, see [API keys](api-keys.md) |

Ids and timestamps are `i64`; timestamps are Unix seconds.

## Next

- [Authorization](authorization.md) for roles and permissions
- [API keys](api-keys.md) for machine callers
- [Database](database.md) for the ORM and migrations
- [Fullstack](fullstack.md) wires a login into a rendered app
