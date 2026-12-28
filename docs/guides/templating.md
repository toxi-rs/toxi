# Templating

Server-side HTML rendering with `toxi-template`. Keep `.html` files in a
directory, put data in a `Context`, render a file by name.

## Installation

The `templates` feature is on by default and re-exports the crate as
`toxi::template`:

```toml
[dependencies]
toxi = "4"
tokio = { version = "1", features = ["full"] }
```

Spelled out, or alongside a trimmed feature list:

```toml
toxi = { version = "4", default-features = false, features = ["templates"] }
```

## Quick start

`TemplateContext` is a handle to a template directory. It compiles every
template on the first render and keeps them. Cloning is cheap, so it lives in
the router state and every handler shares it.

```rust,no_run
use toxi::prelude::*;
use toxi::template::{Context, TemplateContext};

#[derive(Clone)]
struct AppState {
    templates: TemplateContext,
}

async fn home(State(state): State<AppState>) -> Result<Response> {
    let mut ctx = Context::new();
    ctx.set("title", "Home");
    ctx.set("message", "Welcome");

    let html = state
        .templates
        .render("index.html", &ctx)
        .map_err(Error::internal)?;

    Ok(Response::html(html))
}

#[tokio::main]
async fn main() -> Result<()> {
    let state = AppState {
        templates: TemplateContext::new("templates"),
    };

    let mut app = Application::new(Config::default());
    app.router_mut().with_state(state);
    app.router_mut().get("/", home);
    app.run().await
}
```

`render` returns `Result<String, TemplateError>`, so wrap the string with
`Response::html` yourself.

## Where templates come from

`TemplateContext::new("templates")` stores the path and touches no files. The
first `render` walks the directory, loading every `.html` and `.htm` file it
finds, including subdirectories. Each template is named by its path relative to
the root, so `templates/blog/index.html` is `"blog/index.html"`. Those are the
names you pass to `render`, `{% extends %}` and `{% include %}`.

A relative path is resolved against the process working directory, not the
executable, so run the server from the project root or pass an absolute path.

Templates are compiled once. To pick up edits on a running server, call
`reload`:

```rust,no_run
use toxi::prelude::*;
use toxi::template::TemplateContext;

async fn reload_templates(State(templates): State<TemplateContext>) -> Result<Response> {
    let count = templates.reload().map_err(Error::internal)?;
    Ok(Response::text(format!("{count} templates loaded")))
}
```

`reload` builds a fresh engine and swaps it in. Renders already running finish
against the old one. If the rebuild fails, the old engine stays.

## The context

`Context` is a map from names to JSON values. `set` takes anything that
implements `Serialize`:

```rust,no_run
use toxi::prelude::*;
use toxi::template::Context;

#[derive(Serialize)]
struct Post {
    title: String,
    slug: String,
}

let posts = vec![Post { title: "Hello".into(), slug: "hello".into() }];

let mut ctx = Context::new();
ctx.set("title", "Blog");       // string
ctx.set("count", posts.len());  // number
ctx.set("published", true);     // bool
ctx.set("posts", &posts);       // list of structs
ctx.set("user", json!({ "name": "Ada" }));
```

Setting a key twice replaces it. `get("user.name")` reads back through dots and
returns `Option<&Value>`. `Context::from_json(value)` builds a context from a
JSON object, one variable per top-level key.

Build a fresh `Context` per request. `set` serializes with `serde_json`, and a
value whose type does not serialize to JSON, such as a map with non-string
keys, is left out.

## Syntax

| Construct | Spelling |
|-----------|----------|
| Value | `{{ name }}`, `{{ user.name }}` |
| Value with filters | `{{ name \| trim \| upper }}` |
| Condition | `{% if c %}` `{% elif c %}` `{% else %}` `{% endif %}` |
| Loop | `{% for item in list %}` ... `{% endfor %}` |
| Layout | `{% extends "base.html" %}` |
| Region | `{% block name %}` ... `{% endblock %}` |
| Partial | `{% include "partials/nav.html" %}`, `{% include some_var %}` |

Anything else is text and is copied through as written.

```html
<!doctype html>
<html>
<head><title>{{ title }}</title></head>
<body>
  <h1>{{ message }}</h1>

  {% if user %}
    <p>Hello, {{ user.name }}</p>
  {% else %}
    <p>Please sign in</p>
  {% endif %}

  <ul>
  {% for item in items %}
    <li>{{ item.name }}</li>
  {% endfor %}
  </ul>
</body>
</html>
```

A variable name is letters, digits, underscores and dots. Dots walk into nested
objects. Spaces inside a tag are optional: `{{title}}`, `{% if on %}` and
`{%if on%}` all parse.

How values print:

| JSON value | Output |
|------------|--------|
| string | the string |
| number | the number as JSON writes it |
| bool | `true` or `false` |
| null | empty |
| array, object | its compact JSON text |

Printing a name that is not in the context fails the render with
`VariableNotFound`, so `set` every variable a template prints, using an empty
string or `null` when there is nothing to show. Conditions are the exception:
a missing name is false in `{% if %}` and null in a comparison, which makes
`if` the safe way to handle an optional value.

### Conditions

| Form | Meaning |
|------|---------|
| `name` | truthy test |
| `not c` | negation |
| `a and b`, `a or b` | logical operators, lowercase, spaces around them |
| `a == b`, `a != b` | equality |
| `a > b`, `a < b`, `a >= b`, `a <= b` | ordering |

Either side of a comparison can be a variable, a quoted string, a number,
`true`, `false`, `null` or `none`.

```html
{% if user.admin or user.role == "editor" %}<a href="/edit">Edit</a>{% endif %}
{% if not user.verified %}<p>Please verify your email.</p>{% endif %}
{% if count >= 10 and status != "closed" %}<p>Busy</p>{% endif %}
```

`==` compares JSON values exactly, so the number `5` does not equal the string
`"5"`. Ordering compares two numbers numerically and two strings
alphabetically. Every number is truthy, zero included, so write
`{% if count > 0 %}` rather than `{% if count %}`.

There are no parentheses, and the condition is split in a fixed order: `not`
first, then the first ` and `, then the first ` or `. That makes
`a or b and c` read as `(a or b) and c`. Keep one operator per condition.

### Loops

```html
<ul>
{% for post in posts %}
  <li><a href="/posts/{{ post.slug }}">{{ post.title }}</a></li>
{% endfor %}
</ul>
```

The collection has to be a JSON array. The loop variable lives inside the loop
and hides a context variable of the same name while it runs. Conditions,
includes and further loops nest inside a loop body.

For an empty list, test before the loop:

```html
{% if posts %}
  {% for post in posts %}<h2>{{ post.title }}</h2>{% endfor %}
{% else %}
  <p>No posts yet.</p>
{% endif %}
```

### Writing tags exactly

The parser reads left to right and recognises the shapes above. When it reaches
a `{{` or `{%` that matches none of them, it stops, and the rest of that
template or tag body is not rendered. Watch for these:

- `{% extends 'base.html' %}`: the name goes in double quotes.
- `{{ x | }}`, `{{ "text" }}`, `{{ a + b }}`, `{{ posts.0 }}`: a value tag holds
  one name and its filters.
- `{% endblock name %}`: the closing tags take no argument.
- An `{% if %}`, `{% for %}` or `{% block %}` with no closing tag.
- `{# a comment #}`: there are no comment tags, and the text prints.

When a page comes out shorter than you wrote it, look at the first unusual tag
just before the output stops.

## Filters

A filter changes a value before it prints. Filters run left to right, and each
one gets the text the previous one produced:

```html
{{ post.title | trim | title }}
{{ summary | trim | truncate | capitalize }}
```

Filters work on text. The value is turned into a string first, the same way it
would print, so `{{ flag | upper }}` on `true` gives `TRUE` and
`{{ items | length }}` counts the characters of the list's JSON text.

| Filter | Result |
|--------|--------|
| `uppercase`, `upper` | all characters upper case |
| `lowercase`, `lower` | all characters lower case |
| `capitalize` | first character upper case, the rest unchanged |
| `title` | first character of each word upper case, words joined by single spaces |
| `trim` | leading and trailing whitespace removed |
| `length` | number of characters, as text |
| `reverse` | characters in reverse order |
| `truncate` | over 100 characters, the first 97 followed by `...` |
| `slugify` | lower case, letters and digits kept, the rest hyphens, `Hello  World!` to `hello-world` |
| `default` | `N/A` when the text is empty or only whitespace |
| `safe`, `raw` | marker: skips HTML escaping, leaves the text alone |

A filter name the engine does not know fails the render with `FilterNotFound`.
Filters take the value and nothing else, so prepare anything that needs an
argument, a date format or a cut-off, in Rust or in a filter of your own.

### Escaping

Every `{{ ... }}` is HTML-escaped after its filters run: `&`, `<`, `>`, `"`
and `'` become entities. That covers element text and quoted attribute values.
The escaping is the same everywhere and knows nothing about context, so keep
untrusted values out of `<script>`, `style` attributes and URLs.

Text outside `{{ }}` is left alone.

When the value is HTML your own code produced, add `safe` or `raw`:

```html
<div class="post-body">{{ post.html | safe }}</div>
```

Position in the chain does not matter: one of them anywhere turns escaping off
for that tag. Keep them off anything a user typed.

### Your own filters

A filter is an `fn(&str) -> String`. Register it on a `TemplateEngine`, which
is the engine `TemplateContext` wraps, and share the engine behind an `Arc`:

```rust,no_run
use toxi::prelude::*;
use toxi::template::{Context, TemplateEngine};
use std::sync::Arc;

fn initials(s: &str) -> String {
    s.split_whitespace()
        .filter_map(|w| w.chars().next())
        .collect::<String>()
        .to_uppercase()
}

#[derive(Clone)]
struct AppState {
    templates: Arc<TemplateEngine>,
}

async fn profile(State(state): State<AppState>) -> Result<Response> {
    let mut ctx = Context::new();
    ctx.set("name", "ada lovelace");
    ctx.set("greeting", "hello");

    let html = state
        .templates
        .render("profile.html", &ctx)
        .map_err(Error::internal)?;

    Ok(Response::html(html))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut engine = TemplateEngine::new();
    engine.register_filter("initials", initials);
    engine.register_filter("shout", |s: &str| s.to_uppercase() + "!!!");
    engine.load_dir("templates").map_err(Error::internal)?;

    let mut app = Application::new(Config::default());
    app.router_mut().with_state(AppState { templates: Arc::new(engine) });
    app.router_mut().get("/profile", profile);
    app.run().await
}
```

`{{ name | initials }}` and `{{ greeting | shout }}` now work. Registering a
name that already exists replaces it, built-ins included. The output of a
custom filter is escaped like any other, unless the tag also carries `safe`.

`TemplateEngine::render_response` skips a step when the whole handler is one
render:

```rust,no_run
use toxi::prelude::*;
use toxi::template::{Context, TemplateEngine};
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    templates: Arc<TemplateEngine>,
}

async fn about(State(state): State<AppState>) -> Result<Response> {
    let ctx = Context::new();
    state.templates.render_response("about.html", &ctx).map_err(Error::internal)
}
```

## Layouts

A base template marks regions with `block`, each with a default body:

```html
<!doctype html>
<html>
<head>
  <title>{% block title %}My site{% endblock %}</title>
  <link rel="stylesheet" href="/css/style.css">
</head>
<body>
  <nav>...</nav>
  <main>{% block content %}{% endblock %}</main>
  <footer>{% block footer %}Default footer{% endblock %}</footer>
</body>
</html>
```

A page names its parent and overrides the blocks it cares about:

```html
{% extends "base.html" %}

{% block title %}Home{% endblock %}

{% block content %}
  <h1>Welcome, {{ user.name }}</h1>
{% endblock %}
```

The result is the base page with the title and content replaced and the default
footer kept. Blocks read the same context as the rest of the page.

`{% extends "name" %}` takes a name in double quotes, relative to the template
root, and has to be the first thing in the file with only whitespace before it.
Only blocks at the top level of the page count as overrides, and in a page that
extends another, text outside a block is not rendered. A page can extend a
section layout that extends the base; when a block is defined at more than one
level, the one nearest the page wins. Blocks nest inside blocks.

## Partials

```html
{% include "partials/nav.html" %}
{% include sidebar_template %}
```

A quoted name renders that template on the spot. A bare name is looked up in
the context first, so a variable holding `"partials/nav.html"` picks the
template at request time.

A partial sees the same context as the template that includes it, loop variable
and all:

```html
<ul>
{% for post in posts %}
  {% include "partials/post_row.html" %}
{% endfor %}
</ul>
```

```html
<li><a href="/posts/{{ post.slug }}">{{ post.title }}</a></li>
```

A partial takes no part in block overriding, so `block` regions belong in
layouts. Includes can include other includes, and a template that includes
itself recurses until the stack runs out.

## Templates without a directory

`TemplateEngine::add_template` registers a template from a string, which suits
tests and templates embedded with `include_str!`:

```rust,no_run
use toxi::template::{Context, TemplateEngine};

let mut engine = TemplateEngine::new();
engine.add_template("base.html", "<h1>{% block t %}Default{% endblock %}</h1>").unwrap();
engine
    .add_template(
        "page.html",
        r#"{% extends "base.html" %}{% block t %}{{ title }}{% endblock %}"#,
    )
    .unwrap();

let mut ctx = Context::new();
ctx.set("title", "Hello");
assert_eq!(engine.render("page.html", &ctx).unwrap(), "<h1>Hello</h1>");
```

A single `Template` renders on its own, with the built-in filters and no engine
behind it, so it handles everything except `extends` and `include`:

```rust,no_run
use toxi::prelude::*;
use toxi::template::{Context, Template};

let tmpl = Template::new("Hello {{ user.name }}!").unwrap();
let mut ctx = Context::new();
ctx.set("user", json!({ "name": "Alice" }));
assert_eq!(tmpl.render(&ctx).unwrap(), "Hello Alice!");
```

## Errors

Every call returns `toxi_template::Result<T>`, an alias for
`Result<T, TemplateError>`:

| Variant | When |
|---------|------|
| `RenderError` | template, parent or include not found, directory not loadable, `extends` or `include` with no engine |
| `VariableNotFound` | `{{ name }}` or `{% for x in name %}` with a name that is not in the context |
| `FilterNotFound` | a filter name that is not registered |
| `ParseError` | raised while compiling a template source |

The message names templates and variables, so log it and answer with something
generic:

```rust,no_run
use toxi::prelude::*;
use toxi::template::{Context, TemplateContext};

fn page(templates: &TemplateContext, name: &str, ctx: &Context) -> Result<Response> {
    match templates.render(name, ctx) {
        Ok(html) => Ok(Response::html(html)),
        Err(e) => {
            eprintln!("render {name}: {e}");
            Err(Error::InternalServerError("something went wrong".to_string()))
        }
    }
}
```

`Error::internal(e)` is the short form when the message is safe to keep.

## Testing a template

Assert on the whole output of the templates that matter, so a tag typo shows up
in the test run rather than in the browser:

```rust,no_run
use toxi::prelude::*;
use toxi::template::{Context, TemplateEngine};

let mut engine = TemplateEngine::new();
engine
    .add_template(
        "blog/index.html",
        "<ul>{% for post in posts %}<li>{{ post.title }}</li>{% endfor %}</ul>",
    )
    .unwrap();

let mut ctx = Context::new();
ctx.set("posts", json!([{ "title": "A" }, { "title": "B" }]));

let html = engine.render("blog/index.html", &ctx).unwrap();
assert_eq!(html, "<ul><li>A</li><li>B</li></ul>");
```

`load_dir` in a test reads the real template directory, which catches a page
that no longer renders after an edit.

## Next

- [Static files](static-files.md) for the CSS, scripts and images these pages
  link to.
- [Fullstack](fullstack.md) for templates alongside a database, forms and
  middleware.
