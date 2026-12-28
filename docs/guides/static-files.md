# Static Files

`toxi-template` ships a static file server for CSS, scripts, images and fonts.
It comes with the `templates` feature, which is on by default:

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
```

There are two ways in:

| Entry point | What it does |
|-------------|--------------|
| `serve_static` | serves a folder named `public` next to the working directory |
| `StaticFiles::new(root, prefix)` | any folder, with prefix stripping and cache tuning |

## serve_static

```rust,no_run
use toxi::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().get("/api/health", || async {
        Response::json_val(json!({ "status": "ok" }))
    });

    // Last: routes match in order, and a catch-all shadows anything after it.
    app.router_mut().get("/*", toxi::template::serve_static);
    app.run().await
}
```

A request for `/css/app.css` is read from `public/css/app.css`. Register the
catch-all after every other route.

## StaticFiles

```rust,no_run
use toxi::prelude::*;
use toxi::template::StaticFiles;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    let files = Arc::new(
        StaticFiles::new("public", Some("/assets".to_string()))
            .with_max_cached_file_size(512 * 1024)
            .with_cache_budget(16 * 1024 * 1024),
    );

    let mut app = Application::new(Config::default());
    app.router_mut().get("/assets/*", move |req: Request| {
        let files = files.clone();
        async move { files.serve(req).await }
    });
    app.run().await
}
```

`root` is the folder on disk and `url_prefix` is stripped from the request path
before the lookup, so with `Some("/assets")` a request for `/assets/app.css`
reads `public/app.css`. A path that does not start with the prefix is used as
it came in. `serve` is async and returns `Result<ToxiResponse>`.

`StaticFiles` is `Clone` and clones share one cache, so the same server can
sit behind several routes:

```rust,no_run
use toxi::prelude::*;
use toxi::template::StaticFiles;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    let files = Arc::new(StaticFiles::new("public", None));

    let mut app = Application::new(Config::default());
    for path in ["/css/*", "/js/*", "/img/*"] {
        let files = files.clone();
        app.router_mut().get(path, move |req: Request| {
            let files = files.clone();
            async move { files.serve(req).await }
        });
    }
    app.run().await
}
```

## How a request resolves

1. The URI path, without the query string, loses the prefix if one is set, then
   its leading slashes.
2. A path containing `..` is refused with `Error::BadRequest("Invalid path")`.
3. What is left is joined to the root. If that names a directory, its
   `index.html` is used.
4. The file is read. A missing file answers `404` with `Content-Type:
   text/plain` and the body `404 Not Found`. Any other I/O failure returns
   `Error::InternalServerError`.

A success carries status 200, `Content-Type`, `Content-Length` and
`Server: Toxi/<version>`.

The path is used as the browser sent it, with no percent-decoding, so a file
called `my file.png` is reached as `/my file.png` rather than `/my%20file.png`.
Keep public file names to letters, digits, dashes and dots.

A `get` route also answers `HEAD` for the same path. Register the handler on
another method if you want one there too.

## Content types

The type comes from the file extension, upper or lower case:

| Extension | Content-Type |
|-----------|--------------|
| `html`, `htm` | `text/html` |
| `css` | `text/css` |
| `js`, `mjs` | `application/javascript` |
| `json`, `map` | `application/json` |
| `wasm` | `application/wasm` |
| `png` | `image/png` |
| `jpg`, `jpeg` | `image/jpeg` |
| `gif` | `image/gif` |
| `svg` | `image/svg+xml` |
| `ico` | `image/x-icon` |
| `webp` | `image/webp` |
| `avif` | `image/avif` |
| `woff` | `font/woff` |
| `woff2` | `font/woff2` |
| `ttf` | `font/ttf` |
| `otf` | `font/otf` |
| `eot` | `application/vnd.ms-fontobject` |
| `mp4` | `video/mp4` |
| `webm` | `video/webm` |
| `mp3` | `audio/mpeg` |
| `wav` | `audio/wav` |
| `txt`, `toml`, `ps1` | `text/plain` |
| `md` | `text/markdown` |
| `csv` | `text/csv` |
| `xml` | `text/xml` |
| `yaml`, `yml` | `application/yaml` |
| `sh` | `text/x-shellscript` |
| anything else | `application/octet-stream` |

`application/wasm` is the one to check when a WebAssembly frontend fails to
start: `WebAssembly.instantiateStreaming` refuses any other type.

## The cache

Files of 1 MiB or less are kept in memory after the first read, up to 64 MiB in
total. Each request stats the file and compares its length and modification
time against the cached copy: a match serves the cached bytes, anything else
reads from disk and refreshes the entry, so an edit shows up without a restart.
Larger files are read per request, which keeps one video from pushing out the
working set.

When the total is over budget the coldest entry goes first, so a folder larger
than the budget still serves every file, just with fewer hits.

Two methods move the limits, and both return the builder:

```rust,no_run
use toxi::template::StaticFiles;

// Cache files up to 2 MiB, and hold 128 MiB of them.
let files = StaticFiles::new("public", None)
    .with_max_cached_file_size(2 * 1024 * 1024)
    .with_cache_budget(128 * 1024 * 1024);
```

`with_max_cached_file_size` empties the cache, since entries already in it may
be over the new cap. `with_cache_budget` evicts down to the new total. A small
budget costs throughput and nothing else: an uncached file is read from disk.

`serve_static` builds a `StaticFiles` per call, so hold one of your own when
you serve many small assets and want the hits.

## Layout

A folder that mirrors the URLs keeps the configuration to one line:

```text
public/
  css/style.css      ->  /css/style.css
  js/app.js          ->  /js/app.js
  img/logo.svg       ->  /img/logo.svg
  index.html         ->  /
```

Link to them from a layout template the usual way:

```html
<link rel="stylesheet" href="/css/style.css">
<script src="/js/app.js" defer></script>
<img src="/img/logo.svg" alt="Logo">
```

A relative root such as `"public"` is resolved against the process working
directory, so run the server from the project root or pass an absolute path.

## Next

- [Templating](templating.md) for the pages that link to these assets.
- [Fullstack](fullstack.md) for both in one application.
