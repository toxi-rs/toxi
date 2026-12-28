# Static files

Serve CSS, scripts, images and fonts from a folder. This comes with the
`templates` feature, which is on by default.

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
```

## Serve a folder

```rust,no_run
use toxi::prelude::*;
use toxi::template::static_handler;

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().get("/api/health", || async {
        Response::json_val(json!({ "status": "ok" }))
    });
    app.router_mut().get("/*path", static_handler("public"));
    app.run().await
}
```

A request for `/css/app.css` serves `public/css/app.css`, and a request
for a folder serves its `index.html`. Other routes such as `/api/health`
still win over the catch-all, whatever order you register them in.

`toxi::template::serve_static` is a ready-made handler for the `public`
folder, the same as `static_handler("public")`.

A relative folder is resolved against the working directory, so run the
server from the project root or pass an absolute path.

## Serve under a prefix

Configure a `StaticFiles` and wrap it with `handler_for`. The second
argument to `StaticFiles::new` is the URL prefix to remove before looking up
the file:

```rust,no_run
use toxi::prelude::*;
use toxi::template::static_files::{handler_for, StaticFiles};

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().get(
        "/assets/*path",
        handler_for(
            StaticFiles::new("dist/assets", Some("/assets".to_string()))
                .with_cache_control("public, max-age=31536000, immutable"),
        ),
    );
    app.run().await
}
```

Here `/assets/app.js` serves `dist/assets/app.js`.

## Caching headers

Every response has `ETag`, `Last-Modified` and `Cache-Control`. Browsers
that already have the current file get `304 Not Modified`.

The default `Cache-Control` is `public, max-age=0, must-revalidate`:
browsers keep the file but check it is current each time. For files with a
content hash in the name, use a long `max-age` as in the example above.

## Byte ranges

`Range` requests are supported, so browsers can seek in video and audio
files and resume downloads.

## Memory cache

Files up to 1 MiB are kept in memory, up to 64 MiB in total. Changes on
disk are picked up on the next request. Change the limits like this:

```rust,no_run
use toxi::template::StaticFiles;

let files = StaticFiles::new("public", None)
    .with_max_cached_file_size(2 * 1024 * 1024)
    .with_cache_budget(128 * 1024 * 1024);
```

## Precompressed files

If your build writes `app.js.br` or `app.js.gz` next to `app.js`, turn on
`with_precompressed()` to send them to browsers that accept them.

## Content types

The content type comes from the file extension. Common web types are
covered, including fonts, images, video, audio and `.wasm`
(`application/wasm`). Unknown extensions are sent as
`application/octet-stream`.

## Folder layout

Mirror your URLs in the folder:

```text
public/
  css/style.css      ->  /css/style.css
  js/app.js          ->  /js/app.js
  img/logo.svg       ->  /img/logo.svg
  index.html         ->  /
```

```html
<link rel="stylesheet" href="/css/style.css">
<script src="/js/app.js" defer></script>
<img src="/img/logo.svg" alt="Logo">
```

## Next

- [Templating](templating.md) for the pages that link to these assets.
- [Full-stack app](fullstack.md) for both in one application.
