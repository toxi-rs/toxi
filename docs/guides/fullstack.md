# Fullstack

A server-rendered app, end to end: configuration, shared state, a model, routes,
templates, static files, a form post and the server that runs it. The example
is a notes app on SQLite, and every piece below belongs in one `src/main.rs`.

## The project

```bash
cargo new notes
cd notes
mkdir -p templates public/css
```

```toml
# Cargo.toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

`toxi = "4"` brings `database`, `auth`, `templates` and `utils`. That is what
this app uses. `features = ["full"]` adds the rest: queues, cache, realtime,
mail, storage, GraphQL, plugins, OpenAPI, every tower-http layer and the sqlx
macros.

```toml
# toxi.toml
[server]
host = "127.0.0.1"
port = 3000

[database]
url = "sqlite://./notes.db"
```

`Config::load()` reads this file and copies each table key into the process
environment unless one is already set, so `[database] url` is also available as
`DATABASE_URL`. A deployment overrides any of it with real environment
variables.

## The model

`#[derive(Model)]` needs `sqlx::FromRow` alongside it and an `id` field. The
table name comes from `#[model(table = "...")]`, and without it the name is the
struct name lowercased with an `s` on the end.

```rust,no_run
use toxi::prelude::*;
use toxi::db::sqlx;

#[derive(Model, sqlx::FromRow, Serialize)]
#[model(table = "notes")]
struct Note {
    id: i64,
    body: String,
    created_at: i64,
}
```

`created_at` is filled in on `create`, as a Unix timestamp for `i64` or a
`DateTime<Utc>` for the chrono type. An `updated_at` field is kept current on
every write, and an `Option` `deleted_at` turns `delete` into a soft delete.

`Serialize` is there so the whole row can go into a template context.

## State

Everything handlers share goes in one struct. It is cloned per request, so hold
cheap handles: `DbPool` and `TemplateContext` are both `Clone` and share their
insides.

```rust,no_run
use toxi::prelude::*;
use toxi::template::TemplateContext;

#[derive(Clone)]
struct AppState {
    db: DbPool,
    templates: TemplateContext,
}
```

`app.router_mut().with_state(state)` registers it, and handlers pull it out
with the `State` extractor.

## Reading

`Model::query()` builds a typed query. `fetch_all` runs it.

```rust,no_run
use toxi::prelude::*;
use toxi::db::sqlx;
use toxi::template::{Context, TemplateContext};

#[derive(Model, sqlx::FromRow, Serialize)]
#[model(table = "notes")]
struct Note {
    id: i64,
    body: String,
    created_at: i64,
}

#[derive(Clone)]
struct AppState {
    db: DbPool,
    templates: TemplateContext,
}

async fn index(State(state): State<AppState>) -> Result<Response> {
    let notes = Note::query()
        .order_by("created_at", SortDirection::Desc)
        .limit(50)
        .fetch_all(&state.db)
        .await
        .map_err(Error::internal)?;

    let mut ctx = Context::new();
    ctx.set("notes", &notes);
    ctx.set("count", notes.len());

    let html = state
        .templates
        .render("notes.html", &ctx)
        .map_err(Error::internal)?;

    Ok(Response::html(html))
}
```

`Error::internal(e)` turns any error into a 500 and keeps the source in the
chain. A handler can also declare its own error type, `Result<Response, MyError>`
for any `MyError: Into<toxi::Error>`, or `AnyResult<Response>` to let `?` take
anything at all.

## Writing: a form post

`Form<T>` reads an `application/x-www-form-urlencoded` body, which is what an
HTML form sends. Answer it with a 303 so the browser follows with a GET and a
reload does not post again.

```rust,no_run
use toxi::prelude::*;
use toxi::db::sqlx;
use toxi::HeaderValue;

#[derive(Model, sqlx::FromRow)]
#[model(table = "notes")]
struct Note {
    id: i64,
    body: String,
    created_at: i64,
}

#[derive(Deserialize)]
struct NewNote {
    body: String,
}

#[derive(Clone)]
struct AppState {
    db: DbPool,
}

fn redirect(location: &'static str) -> Response {
    let mut res = Response::ok();
    *res.status_mut() = StatusCode::SEE_OTHER;
    res.headers_mut().insert("location", HeaderValue::from_static(location));
    res
}

async fn create(State(state): State<AppState>, Form(form): Form<NewNote>) -> Result<Response> {
    let body = form.body.trim();
    if body.is_empty() || body.len() > 500 {
        return Err(Error::BadRequest("a note is 1 to 500 characters".to_string()));
    }

    let mut note = Note { id: 0, body: body.to_string(), created_at: 0 };
    note.create(&state.db).await.map_err(Error::internal)?;

    Ok(redirect("/"))
}
```

`id` and `created_at` are placeholders: the database assigns the id and the
derive stamps the timestamp.

Extractors run left to right, and at most one of them may read the body, so
`State` and `Cookies` come before `Form` or `Json`.

## Templates

A layout with the regions pages fill in:

```html
<!-- templates/base.html -->
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{% block title %}Notes{% endblock %}</title>
  <link rel="stylesheet" href="/css/style.css">
</head>
<body>
  <main>{% block content %}{% endblock %}</main>
</body>
</html>
```

```html
<!-- templates/notes.html -->
{% extends "base.html" %}
{% block title %}Your notes{% endblock %}
{% block content %}
<h1>Your notes ({{ count }})</h1>

<form method="post" action="/notes">
  <input name="body" maxlength="500" placeholder="Write a note" required>
  <button>Add</button>
</form>

{% if notes %}
<ul>
  {% for note in notes %}
  <li>{{ note.body }} <small>{{ note.created_at }}</small></li>
  {% endfor %}
</ul>
{% else %}
<p>Nothing here yet.</p>
{% endif %}
{% endblock %}
```

Values are HTML-escaped, so a note containing markup shows as text. The full
language is in [Templating](templating.md).

## Static files

```css
/* public/css/style.css */
body { font-family: system-ui, sans-serif; background: #f6f6f4; color: #1c1c1c; }
main { max-width: 32rem; margin: 3rem auto; padding: 0 1rem; }
li { padding: 0.5rem 0; border-bottom: 1px solid #ddd; }
```

`toxi::template::serve_static` serves the `public` folder, so `/css/style.css`
comes from `public/css/style.css`. It goes on a catch-all route, registered
last, because routes match in order. More in [Static files](static-files.md).

## Wiring it up

```rust,no_run
use toxi::prelude::*;
use toxi::db::sqlx;
use toxi::template::{Context, TemplateContext};
use toxi::HeaderValue;

#[derive(Model, sqlx::FromRow, Serialize)]
#[model(table = "notes")]
struct Note {
    id: i64,
    body: String,
    created_at: i64,
}

#[derive(Deserialize)]
struct NewNote {
    body: String,
}

#[derive(Clone)]
struct AppState {
    db: DbPool,
    templates: TemplateContext,
}

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL
)";

fn redirect(location: &'static str) -> Response {
    let mut res = Response::ok();
    *res.status_mut() = StatusCode::SEE_OTHER;
    res.headers_mut().insert("location", HeaderValue::from_static(location));
    res
}

async fn index(State(state): State<AppState>) -> Result<Response> {
    let notes = Note::query()
        .order_by("created_at", SortDirection::Desc)
        .limit(50)
        .fetch_all(&state.db)
        .await
        .map_err(Error::internal)?;

    let mut ctx = Context::new();
    ctx.set("count", notes.len());
    ctx.set("notes", &notes);

    let html = state
        .templates
        .render("notes.html", &ctx)
        .map_err(Error::internal)?;

    Ok(Response::html(html))
}

async fn create(State(state): State<AppState>, Form(form): Form<NewNote>) -> Result<Response> {
    let body = form.body.trim();
    if body.is_empty() || body.len() > 500 {
        return Err(Error::BadRequest("a note is 1 to 500 characters".to_string()));
    }

    let mut note = Note { id: 0, body: body.to_string(), created_at: 0 };
    note.create(&state.db).await.map_err(Error::internal)?;

    Ok(redirect("/"))
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::load().map_err(|e| Error::InternalServerError(e.to_string()))?;

    let db = DbPool::connect(&config.database.url).await.map_err(Error::internal)?;
    db.execute(SCHEMA).await.map_err(Error::internal)?;

    let state = AppState {
        db,
        templates: TemplateContext::new("templates"),
    };

    let mut app = Application::new(config);
    app.router_mut().with_state(state);

    app.router_mut().get("/", index);
    app.router_mut().post("/notes", create);
    app.router_mut().get("/api/health", || async {
        Response::json_val(json!({ "status": "ok" }))
    });

    // Last: a catch-all shadows every route after it.
    app.router_mut().get("/*", toxi::template::serve_static);

    app.run().await
}
```

`Application::run` reads the host and port from the config and serves. A
closure handler returns the response itself: with no declared return type, a
bare `Ok(..)` leaves the error type unknown.

`CREATE TABLE IF NOT EXISTS` at startup keeps the example in one file. A real
project uses migration files and `toxi migrate`, covered in
[CLI](cli.md) and [Database](database.md).

## Middleware

Layers that wrap the whole router go through a `ServiceBuilder`, and the result
is what `Server` runs. CORS is configured on the server rather than as a layer:

```rust,no_run
use toxi::prelude::*;
use toxi::middleware::CompressLayer;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::load().map_err(|e| Error::InternalServerError(e.to_string()))?;
    let addr: std::net::SocketAddr = format!("{}:{}", config.server.host, config.server.port)
        .parse()
        .map_err(|e| Error::InternalServerError(format!("bad address: {e}")))?;

    let mut app = Application::new(config);
    app.router_mut().get("/", || async { Response::text("hello") });

    let service = ServiceBuilder::new()
        .layer(LoggerLayer)
        .layer(CompressLayer::new())
        .service(app.into_router());

    Server::new(service)
        .with_cors(CorsConfig::permissive())
        .listen(addr)
        .await
}
```

`Server::with_cors` puts the headers on every response, error responses and
preflight included. Build the config with the `CorsConfig` builders rather
than `permissive()` when you want specific origins, since the permissive
default already holds `*`:

```rust,no_run
use toxi::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let cors = CorsConfig::restrictive()
        .allow_origin("https://example.com")
        .allow_header("Content-Type")
        .credentials();

    let mut router = Router::new();
    router.get("/api/health", || async { Response::text("ok") });

    Server::new(router).with_cors(cors).listen("127.0.0.1:3000").await
}
```

Per-route work, an API key check or a request tag, is a `tower::Layer` whose
service implements `Endpoint`. `Router::layer` applies it to every route
registered after it:

```rust,no_run
use toxi::prelude::*;
use toxi::middleware::tower::Layer;
use toxi::router::Endpoint;
use std::future::Future;
use std::pin::Pin;

struct RequireKey<S>(S);

impl<S: Endpoint> Endpoint for RequireKey<S> {
    fn call(&self, req: Request) -> Pin<Box<dyn Future<Output = Result<Response>> + Send>> {
        if req.headers().contains_key("x-api-key") {
            self.0.call(req)
        } else {
            Box::pin(async { Err(Error::Unauthorized("missing api key".to_string())) })
        }
    }
}

struct RequireKeyLayer;

impl<S> Layer<S> for RequireKeyLayer {
    type Service = RequireKey<S>;
    fn layer(&self, inner: S) -> Self::Service {
        RequireKey(inner)
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut public = Router::new();
    public.get("/", || async { Response::text("open") });

    let mut guarded = Router::new().layer(RequireKeyLayer);
    guarded.get("/admin", || async { Response::text("secret") });

    let addr: std::net::SocketAddr = "127.0.0.1:3000".parse().unwrap();
    Server::new(guarded).listen(addr).await
}
```

Routes registered before the `layer` call do not carry it, so apply layers
first and register routes after.

## Running it

```bash
cargo run
```

```text
notes listening on http://127.0.0.1:3000
```

Open `http://127.0.0.1:3000`, add a note, reload. Then the JSON route:

```bash
curl localhost:3000/api/health
# {"status":"ok"}
```

## File uploads

`multipart/form-data` needs the `multipart` feature, which is in `full`.

```toml
toxi = { version = "4", features = ["database", "auth", "templates", "multipart"] }
```

`Multipart` is an extractor. Fields arrive one at a time and a field's
bytes arrive in chunks, so nothing holds the whole upload in memory
unless the handler asks for it.

```rust,no_run
use toxi::multipart::Multipart;
use toxi::prelude::*;

async fn upload(mut form: Multipart) -> Result<Response> {
    let mut caption = String::new();
    let mut saved = Vec::new();

    while let Some(field) = form.next_field().await? {
        match field.name() {
            // A small text field. `text` collects it, so it is bounded.
            Some("caption") => caption = field.text().await?,
            // Anything with a filename goes straight to disk.
            _ if field.file_name().is_some() => {
                let path = field.save_in("uploads").await?;
                saved.push(path.display().to_string());
            }
            _ => {}
        }
    }

    Ok(Response::json_val(json!({ "caption": caption, "files": saved })))
}

fn routes(router: &mut Router) {
    router.post("/upload", upload);
}
```

The matching form posts to it directly:

```html
<form method="post" action="/upload" enctype="multipart/form-data">
  <input type="text" name="caption">
  <input type="file" name="photo">
  <button type="submit">Upload</button>
</form>
```

`save_in` does not trust the name the client sent. It writes under
`Field::safe_file_name`, which has no directory component, then checks
the result is still inside the directory you named. `Field::file_name` is
the raw client string, so treat it as display text and nothing else.

Three bounds apply. `Server::with_body_limit` governs the whole request
and is counted as the body streams, so it holds even for an upload that
declares no length. On top of that, `Limits` bounds the number of fields
(1000), the size of a collected text field (1 MiB) and the size of a file
(32 MiB). Pass your own with `Multipart::from_body_with`:

```rust,no_run
use toxi::multipart::{Limits, Multipart};
use toxi::prelude::*;

async fn upload(mut req: Request) -> Result<Response> {
    let limits = Limits {
        max_fields: 8,
        max_field_size: 16 * 1024,
        max_file_size: 4 * 1024 * 1024,
    };
    let mut form = Multipart::from_body_with(&mut req, limits)?;

    let mut count = 0;
    while let Some(field) = form.next_field().await? {
        let _ = field.bytes().await?;
        count += 1;
    }

    Ok(Response::json_val(json!({ "fields": count })))
}
```

`Field::chunk` is the way past the per-field bound, handing you the bytes
as they arrive so you can forward them somewhere else.

## Before it goes public

- Sign-in and sessions: [Authentication](authentication.md), with roles and
  permissions in [Authorization](authorization.md).
- Machine callers: [API keys](api-keys.md).
- Slow work off the request path: [Background jobs](background-jobs.md).
- Live updates: [Realtime](realtime.md).
- Migration files instead of startup DDL: [CLI](cli.md).
- Your own data layer in place of the ORM: [Bring your own](bring-your-own.md).
