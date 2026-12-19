# 4.0.0 release blockers

Nothing ships to crates.io while anything here is open. Each item says how it
was verified, so none of it rests on someone's reading of the code.

## Open, needs a decision

### 1. `verify_password_or_dummy` has no callers
`toxi-auth/src/hasher.rs:69` is correct and constant time, but `grep` across
every crate finds it only in its own tests and the re-export at `lib.rs:42`.
The crate ships no sign-in function, so there is no path it protects. The two
sign-in paths in the repo, the blog and taskboard example apps, still return
early on an unknown address, so the timing oracle is live there.

Decide: migrate the example apps and say the helper is available, or ship a
sign-in function in the crate that uses it. Do not claim the vulnerability is
fixed until one of those is true.

### 2. `#[must_use]` on `RoleGuard::check` does not fire
`toxi-auth/src/authorization.rs:28` and `:87`. The attribute is on a function
returning `ToxiResult<bool>`, so it marks the `Result`. The pattern the
changelog quotes, `guard.check(&req).await?;`, consumes that `Result` with `?`
and yields a bare `bool`, which carries no lint. So the exact mistake the
attribute was added to catch still compiles silently.

Fix needs an API change: return a `#[must_use]` newtype so `?` yields
something that still warns. That is a break, which 4.0.0 can take, but it is a
deliberate decision and the API is about to freeze. `require()` already
refuses correctly and remains the recommended call.

### 3. Publish order has a cycle
`toxi-macros` dev-depends on `toxi-db = "4"`; `toxi-db` depends on
`toxi-macros`. Cargo allows it in a workspace, but publishing resolves
dev-dependencies, so neither can go first. Publish `toxi-macros` with
`--no-verify`, then `toxi-db`, then re-run the macros tests against the
published versions.

### 4. Changelog headers point at the wrong repo
All 16 link to `github.com/meshackbahati/toxi` while every manifest says
`github.com/toxi-rs/<crate>`.

## Open, verification gaps

### 5. h2spec has never been run
`crates/battletest/h2spec.sh` is written and ready. Needs a run against our
HTTP/2 listener, and the failing cases recorded. Not fixed, recorded.

### 6. Three mutations unverified
`verify-broken.py short-write h2-preface-last unbounded-trailers`.
`h2-preface-last` matters most because the code it targets just changed.

### 7. HTTP/3 is correct and fast, not feature complete
One quinn `Endpoint` means a single UDP socket with no SO_REUSEPORT fan out,
unlike the TCP paths. No graceful shutdown or GOAWAY. No h3spec coverage. No
0-RTT, no datagrams, quinn transport parameters at defaults. Shippable, but
the release notes must say this.

### 8. A build-time claim with no artefact
966s to 657s appears in the notes with nothing in the tree reproducing it.
Either reproduce it or drop it.

## Closed, with the evidence

| item | evidence |
|---|---|
| ALPN per listener, not only `Auto` | `tls.rs:227`, 4 TLS battle tests pass |
| h2 preface split across packets answered 400 | `h1/io.rs` full 24 byte compare, 18 header tests |
| TLS path had no body limit | `tls.rs` `with_body_limit`, default 10 MB |
| TLS path had no slowloris timeout | `header_read_timeout(75s)` on both TLS h1 paths |
| TLS path had no read buffer cap | `max_buf_size(32 * 1024)` |
| TLS h2 ran an unconfigured builder | windows, timer and keepalive now set |
| `listen_http` died on EMFILE | logs, backs off 100ms, continues |
| TLS ran one accept loop against cleartext's per core | `SecureServer::with_workers`, SO_REUSEPORT |
| TLS never set `TCP_NODELAY` | set on both TLS paths |
| MySQL escaping depended on `dialect()` call order | escaping deferred to `build()`; test verified failing against the old code first |
| `QueryBuilder::select(&[])` emitted `SELECT  FROM t` | `build()` refuses it |
| `get_table_schema` sent PostgreSQL syntax to MySQL | MySQL gets its own `information_schema` query |
| em and en dashes in shipped text | zero across all 21 crates, templates included |

Suites green at the time of writing: toxi-core 104 unit and 94 battletest,
toxi-db 59.
