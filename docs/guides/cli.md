# The toxi CLI

Install it with the script, or with Cargo. The command is called `toxi`.

```bash
curl -fsSL https://rust-toxi.dev/cli.sh | sh
# or
cargo install toxi-cli
```

`TOXI_VERSION=4.0.0` pins a version for the script, and `TOXI_INSTALL_DIR`
picks where it puts the binary.

## Create a project

```bash
toxi new myapp                      # asks which type
toxi new myapp --type api           # REST API with models and migrations
toxi new myapp --type fullstack     # API plus templates and public/
toxi new myapp --type microservice  # health checks, graceful shutdown, Dockerfile, Kubernetes
toxi new myapp --type serverless    # AWS Lambda function that also runs locally
toxi new myapp --type bare          # one main.rs, no ORM
```

An `api` or `fullstack` project includes `toxi.toml`, `migrations/`,
`seeds/` and folders under `src/` for controllers, models, routes,
middleware, services, validators, jobs, policies and events.

## Generate code

```bash
toxi generate model User
toxi generate model User email:string age:integer
toxi generate route users
toxi generate controller UserController
toxi generate middleware AuthMiddleware
toxi generate service Billing
toxi generate validator CreateUser
toxi generate job SendDigest
toxi generate policy Post
toxi generate event UserSignedUp
toxi generate migration create_users_table
toxi generate seeder users_seed
```

## Migrations

```bash
toxi migrate create create_users_table
toxi migrate              # run pending migrations
toxi migrate status
toxi migrate revert       # undo the last one
```

A migration file has an up and a down section:

```sql
-- migrate:up
CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    email TEXT NOT NULL
);

-- migrate:down
DROP TABLE users;
```

## Seeds

```bash
toxi seed create users_seed
toxi seed
```

## Background jobs

```bash
toxi queue work --workers 4
toxi queue list
toxi queue dlq      # failed jobs
toxi queue clear
```

These use the queue configured under `[queue]` in `toxi.toml`.

## Development server

```bash
toxi dev
toxi dev --port 8080
toxi dev --host 0.0.0.0 --env development
toxi dev --watch src --watch templates
toxi dev --ignore dist
toxi dev --no-hot-reload
```

`toxi dev` rebuilds and restarts when files change. It passes the host,
port and environment to your app as `SERVER_HOST`, `SERVER_PORT` and
`TOXI_ENV`.

## Build and serve

```bash
toxi build --release
toxi build --target x86_64-unknown-linux-musl
toxi build --features "database,queue"

toxi serve --addr 0.0.0.0:8080
toxi serve --env production
```

## Check your setup

```bash
toxi doctor
toxi --help
toxi --version
```
