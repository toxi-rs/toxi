# Security Policy

## Supported versions

| Version | Supported |
| ------- | --------- |
| 4.x     | yes       |
| 3.x     | no        |

Security fixes land in the latest 4.x release. Upgrade from 3.x with
[BREAKING-4.0.0.md](BREAKING-4.0.0.md).

## Reporting a vulnerability

Please do not open a public issue.

Report it privately through GitHub: open the **Security** tab of this
repository and choose **Report a vulnerability**. If the problem is in one
crate, you can report it on that crate's repository under
[toxi-rs](https://github.com/toxi-rs) instead.

Include what you can:

- what is affected (crate, version, feature flags)
- steps or a small program that reproduces it
- the impact you expect

We reply within a few days, agree on a fix and a disclosure date with you,
and publish a GitHub security advisory when the fix is released. Reporters
are credited unless they ask not to be.

## Using Toxi safely

- Run with `TOXI_ENV` unset or set to `production` in production. Then a 5xx
  body is `{"error":"Internal Server Error"}` and the detail goes to the log.
- Keep secrets such as `JWT_SECRET` and database URLs in the environment,
  not in `toxi.toml` or the repository. `toxi.toml` can reference them as
  `${NAME}`.
- Put `SecurityHeadersLayer`, `CsrfLayer` and a rate limit in front of
  routes that need them. See
  [the layer reference](https://github.com/toxi-rs/toxi-middleware/blob/main/docs/layers.md).
- Hash passwords with toxi-auth (Argon2), never with a plain hash.
- Run `cargo audit` on your own dependency tree.
