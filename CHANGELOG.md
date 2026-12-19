# Changelog: `toxi`

Per-crate history extracted from the monolith changelog
([meshackbahati/toxi](https://github.com/meshackbahati/toxi/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 4.0.0 - 2026-12-18

### Changed

- **Breaking:** `default` is `database`, `auth`, `templates`, `utils`. `queue`, `cache`, `realtime`, `mail`, `storage`, `graphql`, `plugin` and `security` are opt-in. `features = ["full"]` gets roughly the old surface back.
- **Breaking:** `auth` no longer brings OAuth2 or the Redis session store. Add `auth-oauth2` and `auth-redis`.
- **Breaking:** `storage` is local files only. S3 is `storage-s3`.
- **Breaking:** tower-http is down to `cors`, so `middleware::tower_http::*` and `prelude::CompressionLayer` need `tower-http-full`.
- **Breaking:** `db::sqlx` has no `query!`, `query_as!` or `migrate!`. Use `sqlx-full`.
- Dropped the unused `chrono` dependency, and `tokio` moved to dev-dependencies.
- Cold release build of the arena entry, 4 core laptop: 966s to 657s, peak RAM 1765MB to 839MB, 359 unique crates to 231, target dir 1.5GB to 860MB.
- See [BREAKING-4.0.0.md](https://github.com/toxi-rs/toxi/blob/main/BREAKING-4.0.0.md) for the migration, and the sub-crate changelogs for the security fixes behind this release.

## 3.2.2 - 2026-12-17

### Changed

- Crate description. It claimed performance the public benchmarks do not
  support, or an ORM where the point is the SQL you write yourself.

## 3.2.1 - 2026-12-17

- The crate builds. `default = ["full"]` included `http3`, which did not compile, so `cargo add toxi` followed by `cargo build` failed. `http3` is out of `full`, which is what the comment beside it already said.
- A test suite, which this crate did not have.
- `json!` and the `json` module are re-exported, so an application does not need `serde_json` of its own.

## 3.2.0 - 2026-09-23

- **toxi** (`3.2.0`): `http3` feature (`toxi-core/http3`). QUIC/HTTP3 server support is no longer pulled into every build. `full` still includes it.
- **toxi** (`3.2.0`): `toxi-core` is now depended on with `default-features = false`. Minimal feature sets no longer compile quinn, h3 and aws-lc-sys. If you used `Server::listen_h3` without `full` or `http3`, add the feature.
