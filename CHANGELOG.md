# Changelog: `toxi`

Per-crate history extracted from the monolith changelog
([meshackbahati/toxi](https://github.com/meshackbahati/toxi/blob/main/CHANGELOG.md)),
which remains the full documentation hub.

## 3.2.2 - 2026-12-17

### Changed

- Crate description. It claimed performance the public benchmarks do not
  support, or an ORM where the point is the SQL you write yourself.

## 3.2.0 - 2026-12-17

- The crate builds. `default = ["full"]` included `http3`, which did not compile, so `cargo add toxi` followed by `cargo build` failed. `http3` is out of `full`, which is what the comment beside it already said.
- A test suite, which this crate did not have.
- `json!` and the `json` module are re-exported, so an application does not need `serde_json` of its own.

## 3.2.0

- **toxi** (`3.2.0`): `http3` feature (`toxi-core/http3`). QUIC/HTTP3 server support is no longer pulled into every build. `full` still includes it.

## 3.2.0

- **toxi** (`3.2.0`): `toxi-core` is now depended on with `default-features = false`. Minimal feature sets no longer compile quinn, h3 and aws-lc-sys. If you used `Server::listen_h3` without `full` or `http3`, add the feature.
