# OpenAPI and API docs

Turn on the `openapi` feature and Toxi writes an OpenAPI 3.1 document from
your routes and handlers, and serves a page to read and try it. You do not
write the schema.

```toml
[dependencies]
toxi = { version = "4", features = ["openapi"] }
schemars = "1"
```

`schemars` gives you `#[derive(JsonSchema)]`. If you would rather not add
it, write `use toxi::openapi::schemars;` in each module that derives it, as
the example below does.

## The whole thing

```rust,no_run
use serde::{Deserialize, Serialize};
use toxi::openapi::{api, schemars, JsonSchema, OpenApiExt};
use toxi::prelude::*;

#[derive(Serialize, JsonSchema)]
struct Book {
    id: u64,
    title: String,
}

#[derive(Deserialize, JsonSchema)]
struct NewBook {
    title: String,
}

#[derive(Deserialize, JsonSchema)]
struct Search {
    /// Part of the title.
    q: Option<String>,
}

/// Search books
#[api(tag = "books")]
async fn search(Query(_s): Query<Search>) -> Json<Vec<Book>> {
    Json(vec![])
}

/// Add a book
///
/// Needs a token.
#[api(tag = "books", security = "bearer", response(201, "added", body = Book))]
async fn add(Json(new): Json<NewBook>) -> Result<Json<Book>> {
    Ok(Json(Book { id: 1, title: new.title }))
}

/// Fetch a book
#[api(tag = "books", response(404, "no such book"))]
async fn show(Path(id): Path<u64>) -> Result<Json<Book>> {
    Ok(Json(Book { id, title: "Dune".into() }))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut router = Router::new();
    router.get("/books", search);
    router.post("/books", add);
    router.get("/books/:id", show);

    router
        .openapi("/openapi.json")
        .title("Library")
        .version("1.0.0")
        .bearer_auth()
        .docs_ui("/docs");

    Server::new(router).listen("127.0.0.1:3000").await
}
```

Open `http://127.0.0.1:3000/docs`. The document itself is at
`/openapi.json`.

## Where each part comes from

- **Paths and methods**: the router. `/books/:id` becomes `/books/{id}`.
- **Path parameters**: their names from the route, their types from
  `Path<T>`.
- **Query parameters**: one per field of `Query<T>`. `Option` fields are
  optional.
- **Request body**: `Json<T>`, `Form<T>` or `RawBody<_>`.
- **Responses**: the return type. `Json<T>` is a `200` with that body;
  `Result<Json<T>>` adds the error body Toxi sends.
- **Summary and description**: the doc comment. The first paragraph is the
  summary.
- **Field descriptions**: doc comments on your struct fields.

Serde attributes are followed, so the document describes the JSON you
really send: `rename`, `rename_all`, `skip`, `flatten`, `default`,
`skip_serializing_if`, and tagged, adjacently tagged and untagged enums.

## Without `#[api]`

`#[api]` is optional. A handler without it is still in the document, with
what the router knows: its path, its path parameters as strings, and
whether it reads JSON or form data. Add `#[api]` to get the real types and
the doc comment.

A type that does not derive `JsonSchema` does not break the build either.
Its body shows as "any JSON". If you want those to be errors, turn on the
`strict` feature of `toxi-openapi`, or write `#[api(strict)]` on one
handler.

## Auth

`.bearer_auth()` and `.api_key_auth()` add the two schemes toxi-auth
checks, a JWT in `Authorization: Bearer` and a key in `X-API-Key`, under
the names `bearer` and `api_key`. Then:

- `#[api(security = "bearer")]` on a handler that needs it, or
- `.security("bearer")` on the chain for every handler, with
  `#[api(public)]` on the ones that do not, like login.

## The docs page

The default page is RapiDoc, served from your binary, so it works with no
internet. Swagger UI and Scalar are there too, loaded from a CDN:

```rust
use toxi::openapi::{OpenApiExt, Ui};
use toxi::prelude::*;

let mut router = Router::new();
router.openapi("/openapi.json").ui(Ui::Scalar).docs_ui("/docs");
```

The page and the document are public. Leave out `docs_ui` in production
if you do not want them reachable, or serve
`OpenApi::new(..).document(&router)` from a handler behind your own auth.

## Things to know

- Call `.openapi(...)` after registering your routes. The document is
  written when that statement ends.
- `#[api]` goes on plain `async fn` handlers, not methods or generic
  functions.
- With the feature off, none of this is compiled.

The [toxi-openapi README](https://github.com/toxi-rs/toxi-openapi) has
every option.
