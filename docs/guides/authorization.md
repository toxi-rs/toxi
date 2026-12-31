# Authorization

Decide what a signed-in user may do: roles and permissions stored in four
tables, guards that refuse a request, and a way to put a guard in front of
a group of routes.

Proving who the user is comes first: see
[Authentication](authentication.md).

## Install

```toml
[dependencies]
toxi = "4"
```

Roles and permissions read a database, so this page needs the `database`
feature, which `toxi = "4"` has. `Role` and `Permission` are in the
prelude; the rest is under `toxi::auth`.

For a small app one `role` column on `users` is often enough. Reach for
the tables below when a role has to mean more than one thing.

## Tables

Create these tables in a migration (SQLite syntax shown):

```sql
CREATE TABLE roles (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE,
    description TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE permissions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE,      -- 'users.create'
    resource    TEXT NOT NULL,             -- 'users'
    action      TEXT NOT NULL,             -- 'create'
    description TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE role_permissions (
    role_id       INTEGER NOT NULL,
    permission_id INTEGER NOT NULL,
    PRIMARY KEY (role_id, permission_id)
);

CREATE TABLE user_roles (
    user_id INTEGER NOT NULL,
    role_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, role_id)
);
```

Keep the primary keys on the link tables; they prevent duplicate rows.
Ids are `i64` and timestamps are `i64` Unix seconds. Seed the rows with a
migration or a seeder; see [Database](database.md).

## Role and Permission

```rust,no_run
use toxi::prelude::*;

// Role:       id, name, description, created_at, updated_at
// Permission: id, name, resource, action, description, created_at, updated_at

async fn demo(db: &DbPool, role: &Role) -> AnyResult<()> {
    let granted: Vec<Permission> = role.permissions(db).await?;
    let may_delete: bool = role.has_permission(db, "posts.delete").await?;

    for p in &granted {
        if p.matches("posts", "delete") {
            println!("{}", p.name);
        }
    }
    Ok(())
}
```

| Method | Returns |
|---|---|
| `Role::permissions(&self, db)` | `toxi::db::Result<Vec<Permission>>` |
| `Role::has_permission(&self, db, name)` | `toxi::db::Result<bool>` |
| `Permission::matches(&self, resource, action)` | `bool`, no query |

`db` is anything implementing `toxi::db::Database`, such as a `DbPool`.

## AuthorizationService

Query a user's roles and permissions directly. Each call runs one query;
nothing is cached.

```rust,no_run
use std::sync::Arc;
use toxi::auth::AuthorizationService;
use toxi::prelude::*;

async fn demo(db: Arc<dyn Database>) -> AnyResult<()> {
    let authz = AuthorizationService::new(db);

    let is_admin: bool = authz.user_has_role(42, "admin").await?;
    let may: bool = authz.user_can(42, "posts.delete").await?;
    let roles: Vec<Role> = authz.user_roles(42).await?;
    let perms: Vec<Permission> = authz.user_permissions(42).await?;

    authz.assign_role(42, 1).await?;
    authz.remove_role(42, 1).await?;
    Ok(())
}
```

| Method | Returns |
|---|---|
| `user_has_role(user_id, role_name)` | `bool` |
| `user_can(user_id, permission_name)` | `bool`, through any of the user's roles |
| `user_roles(user_id)` | `Vec<Role>` |
| `user_permissions(user_id)` | `Vec<Permission>`, distinct |
| `assign_role(user_id, role_id)` | `()`, no-op when already assigned |
| `remove_role(user_id, role_id)` | `()` |

All of them are `toxi::db::Result`. Use these when you hold the user id
yourself, for an admin screen that lists or edits a user's roles.

Guard any code that calls `assign_role` at least as tightly as what the
roles unlock.

## RequireRole and RequirePermission

Guards that read the user id off the request and answer for that user.
Build one with the name to check and an `Arc<dyn Database>`.

```rust,no_run
use std::sync::Arc;
use toxi::auth::{RequirePermission, RequireRole};
use toxi::prelude::*;

async fn delete_post(mut req: Request) -> Result<Response> {
    let State(db): State<Arc<dyn Database>> = State::from_request(&mut req).await?;

    RequirePermission::new("posts.delete", db.clone())
        .require(&req)
        .await?;

    Ok(Response::ok())
}

async fn admin_stats(mut req: Request) -> Result<Response> {
    let State(db): State<Arc<dyn Database>> = State::from_request(&mut req).await?;

    RequireRole::new("admin", db).require(&req).await?;

    Ok(Response::text("stats"))
}
```

`require` returns `Ok(())` when the user has the role or permission and
`Error::Forbidden` when not, so `guard.require(&req).await?;` is the whole
check.

`check` returns the answer instead, as a `Granted` value. The compiler
warns if you ignore it:

```rust,no_run
use std::sync::Arc;
use toxi::auth::{Granted, RequireRole};
use toxi::prelude::*;

async fn dashboard(mut req: Request) -> Result<Response> {
    let State(db): State<Arc<dyn Database>> = State::from_request(&mut req).await?;

    let granted: Granted = RequireRole::new("admin", db).check(&req).await?;
    let body = if granted.granted() { "admin view" } else { "user view" };

    Ok(Response::text(body))
}
```

`granted()` gives the `bool` (or use `.into()`). Use `check` when both
answers lead somewhere, as above, and `require` otherwise.

If there is no user id on the request the guard returns 401, and if the
query fails it returns 500. Either way the request is refused.

### The user id

Both guards read an `i64` out of the request extensions. That value is put
there by `AuthLayer` when the token's `sub` parses as an integer, by
`SessionLayer` when the session's `user_id` does, or by
`ApiKeyMiddleware::authenticate`. One of those has to run first. See
[Authentication](authentication.md) for the full table.

With UUID user ids nothing inserts an `i64`, so call the
`AuthorizationService` methods with the id you hold instead.

## Guarding a group of routes

Put the guard on a router with `Router::layer`, which takes a
`tower::Layer` whose service implements `Endpoint`:

```rust,no_run
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use toxi::auth::RequireRole;
use toxi::middleware::tower::Layer;
use toxi::prelude::*;
use toxi::router::{Endpoint, EndpointService};

struct RoleGate {
    inner: EndpointService,
    guard: Arc<RequireRole>,
}

impl Endpoint for RoleGate {
    fn call(&self, req: Request) -> Pin<Box<dyn Future<Output = Result<Response>> + Send>> {
        let guard = self.guard.clone();
        let inner = self.inner.clone();
        Box::pin(async move {
            guard.require(&req).await?;
            inner.call(req).await
        })
    }
}

struct RoleGateLayer {
    guard: Arc<RequireRole>,
}

impl Layer<EndpointService> for RoleGateLayer {
    type Service = RoleGate;

    fn layer(&self, inner: EndpointService) -> Self::Service {
        RoleGate { inner, guard: self.guard.clone() }
    }
}

fn admin_routes(db: Arc<dyn Database>) -> Router {
    let guard = Arc::new(RequireRole::new("admin", db));
    let mut router = Router::new().layer(RoleGateLayer { guard });

    router.get("/admin/stats", || async { Response::text("stats") });
    router.get("/admin/users", || async { Response::text("users") });

    router
}
```

`layer` wraps every route on the router, whenever it was added, and the
404 and 405 answers too. To gate only some routes, register the open ones
first and use `route_layer`, which wraps only the routes registered after
it. The same shape with a `RequirePermission` gates on a permission
instead.

That router needs whatever sets the user id to have run already, so mount
it behind the auth layer or do the token check inside the gate.

## Roles in the token

`Claims` can carry `roles` and `permissions`, and `claims.has_role("admin")`
reads them without a query:

```rust,no_run
use toxi::auth::Claims;
use toxi::prelude::*;

async fn nav(req: Request) -> Result<Response> {
    let show_admin = req
        .extensions()
        .get::<Claims>()
        .map(|c| c.has_role("admin"))
        .unwrap_or(false);

    Ok(Response::json_val(json!({ "admin_link": show_admin })))
}
```

This needs no query, but it is only as fresh as the token: a user who
loses a role keeps it in their token until the token expires. Use claims
for what the page shows and the database for anything that changes data.

## Per-object checks

The guards answer "may this user delete posts", not "may this user delete
*this* post". Ownership is a query of your own, next to the one that loads
the row:

```rust,no_run
use std::sync::Arc;
use toxi::auth::AuthorizationService;
use toxi::prelude::*;

async fn may_edit(
    authz: &AuthorizationService,
    user_id: i64,
    post_owner: i64,
) -> AnyResult<bool> {
    if authz.user_can(user_id, "posts.update.all").await? {
        return Ok(true);
    }
    Ok(post_owner == user_id && authz.user_can(user_id, "posts.update.own").await?)
}
```

## Notes

- Permission names are compared exactly. Keep them in one list of
  constants so the seed data and the code agree.
- Treat `false` and an error the same way: as no.
- Rate limit expensive routes by user id as well.

## Next

- [API keys](api-keys.md) for machine callers
- [Authentication](authentication.md) for tokens, sessions and 2FA
- [Database](database.md) for migrations and seeders
