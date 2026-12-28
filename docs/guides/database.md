# Database

`toxi-db` is a thin layer over `sqlx`. It gives you a pool, a `Model`
derive for everyday CRUD, a typed query builder, relation loaders,
savepoint transactions and file based migrations. The SQL you write by
hand stays yours: one portable dialect runs on SQLite, PostgreSQL and
MySQL.

## Install

`database` is one of the default features, so the plain dependency
already has it:

```toml
[dependencies]
toxi = "4"                 # database, auth, templates, utils
tokio = { version = "1", features = ["full"] }
sqlx = { version = "0.8", default-features = false }
serde = { version = "1", features = ["derive"] }
```

Add `sqlx` to your own `Cargo.toml` even though `toxi::db::sqlx`
re-exports the types. A model derives `sqlx::FromRow` alongside `Model`,
and sqlx's derive writes `::sqlx::` paths, which only resolve if the
crate is a direct dependency of yours.

To take the database and leave the rest:

```toml
[dependencies]
toxi = { version = "4", default-features = false, features = ["database"] }
```

`sqlx::query!`, `query_as!` and `migrate!` reached through
`toxi::db::sqlx` are behind `sqlx-full`. Compile time SQL checking is the
heaviest part of sqlx to build, so it is opt in:

```toml
toxi = { version = "4", features = ["sqlx-full"] }
```

`toxi::db` is the whole crate, and `toxi::prelude::*` brings `Database`,
`Model`, `DbPool`, `DbTransaction`, `Migration`, `OrmError`, `Pagination`
and `SortDirection` into scope along with the common sqlx items.

## Connecting

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::DbPool;

let db = DbPool::connect("sqlite://./data.db").await?;
# Ok(())
# }
```

The backend comes from the scheme.

| Backend | Prefixes | Example |
|---|---|---|
| PostgreSQL | `postgres://`, `postgresql://` | `postgres://user:pass@localhost:5432/app` |
| MySQL | `mysql://` | `mysql://user:pass@localhost:3306/app` |
| SQLite | `sqlite://`, `sqlite:` | `sqlite://./data.db`, `sqlite::memory:` |

For a SQLite file URL the pool creates the parent directories and the
file. `sqlite::memory:` forces the pool down to one connection, since
each extra connection would be its own empty database.

`DbPool` is cheap to clone and every clone shares the same pools.
Connect once at start-up and put the handle in your state.

### Pool options

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use std::time::Duration;
use toxi::db::{DbPool, PoolOptions};

let options = PoolOptions {
    max_connections: 20,
    min_connections: 2,
    connect_timeout: Duration::from_secs(10),
    idle_timeout: Some(Duration::from_secs(300)),
    ..PoolOptions::default()
}
.with_retries(5, Duration::from_secs(2));

let db = DbPool::connect_with_options("sqlite::memory:", options).await?;
# Ok(())
# }
```

| Field | Default | Meaning |
|---|---|---|
| `max_connections` | 10 | Most connections open at once |
| `min_connections` | 0 | Connections kept open |
| `connect_timeout` | 30 s | Also the acquire timeout for a free connection |
| `idle_timeout` | 600 s | `None` turns it off |
| `connect_retries` | 0 | Extra attempts after a failed first connect |
| `connect_retry_delay` | 1 s | Pause between attempts |

Retries are worth setting when the app starts before the database
container does.

### Reading the URL

The CLI takes `DATABASE_URL` first and falls back to `[database] url` in
`toxi.toml`. Your own start-up code does the same by hand:

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::DbPool;
use toxi::prelude::Config;

let config = Config::default();
let url = std::env::var("DATABASE_URL")
    .ok()
    .filter(|u| !u.is_empty())
    .unwrap_or_else(|| config.database.url.clone());
let db = DbPool::connect(&url).await?;
# Ok(())
# }
```

## Models

A model is a struct that maps to one table. It derives `Model` and
`sqlx::FromRow`, because `Model` requires `FromRow<AnyRow>`.

```rust,no_run
use toxi::db::{sqlx, Model};

#[derive(Debug, Clone, Model, sqlx::FromRow)]
#[model(table = "users")]
pub struct User {
    pub id: i64,
    #[validate(length(min = 3, max = 50))]
    pub name: String,
    #[validate(email)]
    pub email: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}
```

The derive requires named fields and an `id` field. Keep `id` an `i64`
or a `String`, and keep `created_at`, `updated_at` and `deleted_at` as
`i64` or `Option<i64>`: the generated code binds through sqlx's `Any`
driver, which carries booleans, integers, floats, strings and bytes.

Without `table` the name is the lower-cased struct name plus an `s`, so
`User` becomes `users` and `Category` becomes `categorys`. Set `table`
when the plural is irregular. `table_name = "..."` is the same key under
another spelling; use one of the two, not both.

The derive also writes a `columns` module next to the struct, one
upper-case constant per field, and the module name is fixed. Keep one
derived model per module.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool, Model};

mod user {
    use toxi::db::{sqlx, Model};

    #[derive(Debug, Model, sqlx::FromRow)]
    #[model(table = "users")]
    pub struct User {
        pub id: i64,
        pub email: String,
    }
}

let db = DbPool::connect("sqlite::memory:").await?;
let found = user::User::query()
    .filter_eq(user::columns::EMAIL, "ada@example.com")
    .fetch_one(&db)
    .await?;
# Ok(())
# }
```

### Validation attributes

| Rule | Field type | Fails when |
|---|---|---|
| `email` | `String` | Not `name@host.tld` shaped |
| `url` | `String` | Not an `http`/`https` URL |
| `length(min = N, max = M)` | `String` | Byte length outside the range |
| `range(min = N, max = M)` | numeric | Value as `i64` outside the range |
| `regex = "pattern"` | `String` | No match |
| `custom = "method"` | any | Your method returns `Err(String)` |
| `unique(table = "t", column = "c")` | any bindable | Another row holds the value |

`table` and `column` in `unique` default to the model's table and the
field name. A rule name the derive does not know is ignored, so check
the spelling. `save` runs the rules and turns a failure into
`sqlx::Error::Protocol`; `save_checked` reports it as
`OrmError::Validation`.

A custom rule is an async method on the struct:

```rust,no_run
use toxi::db::{sqlx, Database, Model};

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    #[validate(custom = "not_reserved")]
    name: String,
}

impl User {
    async fn not_reserved(&self, _db: &impl Database) -> Result<(), String> {
        if self.name == "admin" {
            return Err("name is reserved".to_string());
        }
        Ok(())
    }
}
```

### CRUD

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool, Model};

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    name: String,
    email: String,
    created_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
}

let db = DbPool::connect("sqlite::memory:").await?;

let mut user = User {
    id: 0,
    name: "Ada".to_string(),
    email: "ada@example.com".to_string(),
    created_at: 0,
    updated_at: 0,
    deleted_at: None,
};
user.create(&db).await?;

let one: Option<User> = User::find(&db, 1_i64).await?;
let must: User = User::find_or_fail(&db, 1_i64).await?;
let some: Vec<User> = User::find_many(&db, &[1_i64, 2, 3]).await?;
let all: Vec<User> = User::all(&db).await?;

user.name = "Ada Lovelace".to_string();
user.update(&db).await?;

user.delete(&db).await?;        // soft, this model has deleted_at
user.restore(&db).await?;
user.force_delete(&db).await?;  // always a DELETE
# Ok(())
# }
```

| Method | Receiver | Returns |
|---|---|---|
| `find(db, id)` | none | `Result<Option<Self>>` |
| `find_or_fail(db, id)` | none | `OrmResult<Self>`, `OrmError::NotFound` if missing |
| `find_many(db, &[ids])` | none | `Result<Vec<Self>>`, empty slice returns empty |
| `all(db)` | none | `Result<Vec<Self>>` |
| `all_paginated(db, pagination)` | none | `OrmResult<Vec<Self>>` |
| `query()` | none | `ModelQuery<Self>` |
| `create(db)` | `&mut self` | `Result<()>` |
| `update(db)` | `&mut self` | `Result<()>` |
| `delete(db)` | `&self` | `Result<()>` |
| `force_delete(db)` | `&self` | `Result<()>` |
| `restore(db)` | `&mut self` | `Result<()>` |
| `save(db)` | `&mut self` | `Result<()>`, validate then insert or update |
| `save_checked(db)` | `&mut self` | `OrmResult<()>`, validation errors are typed |
| `insert_many(db, &mut [m])` | none | `Result<()>` |
| `update_many(db, &mut [m])` | none | `Result<()>` |

All of them take `&impl Database`, so a `DbPool` and a `DbTransaction`
both work.

Worth knowing:

- `create` inserts every column except `id` and reads nothing back, so
  the struct keeps whatever `id` it had. Query the row again by a unique
  column to learn the generated id.
- `save` picks insert or update from `is_persisted()`, which is
  `id > 0` for an `i64` id and a non-empty string for a `String` id.
- `find`, `all` and `find_many` leave soft-deleted rows out.
- The generated statements use `?` placeholders. They are translated for
  the backend when they run, which is what makes one derive work on all
  three databases.

### Timestamps and soft deletes

A `created_at` field is set on insert and an `updated_at` field on both
insert and update, from `chrono::Utc::now().timestamp()` for `i64`
columns. Declare those columns `INTEGER` in SQLite.

A `deleted_at: Option<i64>` field turns soft deletes on. `delete` then
writes the timestamp instead of removing the row, `restore` clears it
and also sets the field back to `None` on your struct, and every
`ModelQuery` adds `deleted_at IS NULL` unless you ask for
`with_deleted()`.

`Model::restore` is generated by the derive. A hand-written `Model`
impl writes its own, because the trait cannot reach your `id` field; the
default body returns an error saying so.

### Hooks

`before_save`, `before_create`, `after_create`, `after_save`,
`before_update`, `after_update`, `before_delete` and `after_delete` all
hang off the `Model` trait and default to doing nothing. `create` calls
`before_save`, `before_create`, the insert, `after_create`, `after_save`,
and `update` follows the same order. `delete` calls the delete pair, soft
deletes included; `force_delete` calls neither.

The derive writes the whole `impl Model for T` block, so hooks belong to
a hand-written impl. For per-model checks next to a derive, use a
`custom` validation rule.

## Queries

`Model::query()` returns a `ModelQuery<M>`. Builder methods consume and
return `self`, and nothing runs until a `fetch_*` call.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool, Model, Pagination, SortDirection};

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    status: String,
    age: i64,
    email: String,
}

let db = DbPool::connect("sqlite::memory:").await?;

let users = User::query()
    .filter_eq("status", "active")
    .filter_gte("age", 18)
    .filter_like("email", "%@example.com")
    .order_by("id", SortDirection::Desc)
    .paginate(Pagination::from_page(1, 20)?)
    .fetch_all(&db)
    .await?;
# Ok(())
# }
```

| Method | SQL |
|---|---|
| `filter_eq(col, v)` | `col = ?` |
| `filter_not_eq(col, v)` | `col != ?` |
| `filter_gt`, `filter_gte`, `filter_lt`, `filter_lte` | `>`, `>=`, `<`, `<=` |
| `filter_like(col, "pat%")` | `col LIKE ?` |
| `filter_in(col, vec![..])` | `col IN (?, ?, ..)` |
| `filter_is_null(col)`, `filter_is_not_null(col)` | `IS NULL`, `IS NOT NULL` |
| `select(&["a", "b"])` | Restrict the columns, default `*` |
| `order_by(col, SortDirection::Asc)` | One `ORDER BY` term per call |
| `limit(n)`, `offset(n)`, `paginate(p)` | Written into the SQL as numbers |
| `with_deleted()` | Include soft-deleted rows |

Values are anything that converts into `QueryValue`: `i64`, `i32`,
`&str`, `String`, `bool`, `f64`, `uuid::Uuid` (as its text form),
`chrono::DateTime<Utc>` (as Unix seconds) and `serde_json::Value` (as
its JSON text).

Column names go through an identifier check: letters, digits and
underscore, non-empty. A rejected name does not panic. The query
remembers it and the `fetch_*` call returns
`OrmError::InvalidIdentifier`.

`filter_in` with an empty list emits `1 = 0`, so the query matches
nothing on every backend.

### Fetching

| Method | Returns |
|---|---|
| `fetch_all(&db)` | `OrmResult<Vec<M>>` |
| `fetch_one(&db)` | `OrmResult<Option<M>>`, adds `LIMIT 1` |
| `count(&db)` | `OrmResult<i64>`, ignores order and limits |
| `fetch_paginated(&db)` | `OrmResult<(Vec<M>, i64)>`, the page and the total |

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool, Model, Pagination};

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    status: String,
}

let db = DbPool::connect("sqlite::memory:").await?;

let (users, total) = User::query()
    .filter_eq("status", "active")
    .paginate(Pagination::from_page(1, 20)?)
    .fetch_paginated(&db)
    .await?;
let total_pages = (total as f64 / 20.0).ceil() as usize;
# Ok(())
# }
```

`fetch_paginated` runs two statements: the count ignores ordering and
paging, and both respect your filters and soft deletes.

### Pagination

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::Pagination;

let a = Pagination::new(20, 40)?;      // limit 20, offset 40
let b = Pagination::from_page(3, 20)?; // page 3 of 20, so offset 40
# Ok(())
# }
```

Pages count from 1. `new` rejects a `limit` of 0, and `from_page`
rejects a `page` or `per_page` of 0. `from_page` clamps `per_page` to
`Pagination::MAX_PER_PAGE`, which is 1000, so a request for 5000 rows a
page gets 1000. A page number large enough to overflow the offset is an
`OrmError::InvalidPagination` rather than a wrapped number.

### OR groups

`or` takes a closure that builds the members of one OR group. The group
is ANDed with everything else.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool, Filter, FilterGroup, Model, QueryValue};

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "users")]
struct User {
    id: i64,
    name: String,
    email: String,
    role: String,
    status: String,
}

let db = DbPool::connect("sqlite::memory:").await?;

// WHERE status = ? AND (name LIKE ? OR email LIKE ?)
let matches = User::query()
    .filter_eq("status", "active")
    .or(|q| q.filter_like("name", "%John%").filter_like("email", "%@example.com"))
    .fetch_all(&db)
    .await?;

// The same group, built up front.
let group = FilterGroup::or(vec![
    Filter::Eq { column: "role".to_string(), value: QueryValue::from("admin") },
    Filter::Eq { column: "role".to_string(), value: QueryValue::from("editor") },
]);
let staff = User::query().where_group(group).fetch_all(&db).await?;
# Ok(())
# }
```

Inside the closure only the filter methods count; ordering and limits
set there are dropped. `where_group` checks the columns of the group it
is handed, the same check the filter methods make.

### The string builder

`QueryBuilder` builds a SQL string rather than a bound query. It is for
the cases where you want the text and will run it yourself.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{Database, DbPool, QueryBuilder};

let db = DbPool::connect("sqlite::memory:").await?;

let sql = QueryBuilder::new("users")
    .select(&["id", "email"])
    .where_eq("status", "active")
    .order_by("id", "desc")
    .limit(10)
    .offset(20)
    .build()?;
// SELECT id, email FROM users WHERE status = 'active' ORDER BY id DESC LIMIT 10 OFFSET 20

let rows = db.query(&sql).await?;
# Ok(())
# }
```

`build()` returns `Result<String, OrmError>`. The table, the select
list and the columns given to `where_eq` and `order_by` have to be plain
identifiers; anything else comes back as
`OrmError::InvalidIdentifier`, because an identifier cannot be escaped
and dropping the clause would quietly widen the query. Values are
escaped for the dialect, which `dialect(DatabaseType::MySql)` sets when
the string is going to MySQL. For anything that takes user input, reach
for `ModelQuery`, which binds.

## Relations

`HasMany`, `HasOne` and `BelongsTo` load related rows. All three work
with `i64` ids.

```rust,no_run
use toxi::db::{sqlx, BelongsTo, Database, DbPool, HasMany, Model};

mod author {
    use toxi::db::{sqlx, Model};

    #[derive(Debug, Model, sqlx::FromRow)]
    #[model(table = "users")]
    pub struct User {
        pub id: i64,
        pub name: String,
    }
}
use self::author::User;

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "posts")]
struct Post {
    id: i64,
    user_id: i64,
    title: String,
}

impl Post {
    fn author(&self) -> BelongsTo<Post, User> {
        BelongsTo::new(self.user_id)
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = DbPool::connect("sqlite::memory:").await?;

    let posts: Vec<Post> = HasMany::<User, Post>::new(1, "user_id").get(&db).await?;
    let post = Post { id: 1, user_id: 1, title: "hello".to_string() };
    let writer: Option<User> = post.author().get(&db).await?;
    Ok(())
}
```

| Type | Constructor | `get(&db)` |
|---|---|---|
| `HasMany<Parent, Child>` | `HasMany::new(parent_id, "fk")` | `Result<Vec<Child>>` |
| `HasOne<Parent, Child>` | `HasOne::new(parent_id, "fk")` | `Result<Option<Child>>` |
| `BelongsTo<Child, Parent>` | `BelongsTo::new(fk_value)` | `Result<Option<Parent>>` |

The foreign key name goes through the identifier check, and a rejected
one comes back as `sqlx::Error::Protocol`.

### Eager loading

One `get` per parent is the N+1 problem. `eager_load` fetches the
children of many parents in one `IN (...)` query and keys them by
parent id.

```rust,no_run
use toxi::db::{sqlx, Database, DbPool, HasMany, Model};

mod author {
    use toxi::db::{sqlx, Model};

    #[derive(Debug, Model, sqlx::FromRow)]
    #[model(table = "users")]
    pub struct User {
        pub id: i64,
    }
}
use self::author::User;

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "posts")]
struct Post {
    id: i64,
    user_id: i64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = DbPool::connect("sqlite::memory:").await?;

    let users = User::query().fetch_all(&db).await?;
    let ids: Vec<i64> = users.iter().map(|u| u.id).collect();
    let by_user = HasMany::<User, Post>::eager_load(&db, &ids, "user_id").await?;

    for user in &users {
        let posts = &by_user[&user.id];
        println!("user {} has {} post(s)", user.id, posts.len());
    }
    Ok(())
}
```

Every id in the list gets a key, with an empty `Vec` where there are no
children. An empty id list returns an empty map without touching the
database. A very large list runs into the backend's parameter limit, so
split it into chunks. The loaders run a plain
`SELECT * FROM child WHERE fk = ?`, so filter out soft-deleted children
yourself or go through `Child::query()`, which hides them.

### Relation attributes

`#[has_many]`, `#[has_one]` and `#[belongs_to]` generate the accessors
for you. Each one needs all three keys, and the related type has to be
in scope where the struct is declared.

```rust,no_run
use toxi::db::{sqlx, Database, DbPool, Model};

mod author {
    use toxi::db::{sqlx, Model};

    #[derive(Debug, Model, sqlx::FromRow)]
    #[model(table = "users")]
    pub struct User {
        pub id: i64,
        pub name: String,
    }
}
use self::author::User;

#[derive(Debug, Model, sqlx::FromRow)]
#[model(table = "posts")]
#[belongs_to(model = "User", foreign_key = "user_id", name = "writer")]
struct Post {
    id: i64,
    user_id: i64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = DbPool::connect("sqlite::memory:").await?;
    let posts = Post::query().fetch_all(&db).await?;

    // One parent for one child.
    let writer: Option<User> = posts[0].writer(&db).await?;

    // Every parent in one query, keyed by foreign key value.
    let writers = Post::eager_load_writer(&db, &posts).await?;
    Ok(())
}
```

`#[has_many]` and `#[has_one]` generate `name(&self, db)` and
`eager_load_<name>(db, &parents)` the same way, with `self.id` as the
parent id.

## Transactions

`with_transaction` begins a transaction and runs the closure. `Ok`
commits, `Err` rolls back.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool};

let db = DbPool::connect("sqlite::memory:").await?;
db.execute("CREATE TABLE accounts (id INTEGER PRIMARY KEY, cents INTEGER NOT NULL)")
    .await?;

let (from, to, cents) = (1_i64, 2_i64, 500_i64);

db.with_transaction(|tx| {
    let tx = tx.clone();
    async move {
        tx.execute_sql(
            toxi::db::query("UPDATE accounts SET cents = cents - ? WHERE id = ?")
                .bind(cents)
                .bind(from),
        )
        .await?;
        tx.execute_sql(
            toxi::db::query("UPDATE accounts SET cents = cents + ? WHERE id = ?")
                .bind(cents)
                .bind(to),
        )
        .await?;
        Ok::<_, sqlx::Error>(())
    }
})
.await?;
# Ok(())
# }
```

Keep the `let tx = tx.clone();` line. Without it the future borrows the
closure argument and the compiler asks for a longer lifetime. Clones are
cheap and share the same underlying transaction.

To drive it by hand:

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool};

let db = DbPool::connect("sqlite::memory:").await?;
db.execute("CREATE TABLE audit (msg TEXT NOT NULL)").await?;

let tx = db.begin_transaction().await?;
tx.execute_sql(toxi::db::query("INSERT INTO audit (msg) VALUES (?)").bind("start"))
    .await?;
tx.commit().await?; // or tx.rollback().await?
# Ok(())
# }
```

`commit` and `rollback` take `self`. Drop the handle without either and
sqlx rolls back. After one of them, other clones answer
`sqlx::Error::PoolClosed`.

`DbTransaction` implements `Database`, so a function written against
`&impl Database` runs inside or outside a transaction unchanged. A
transaction holds one pool connection for as long as it is open, which
matters on `sqlite::memory:` where the pool has exactly one: run every
query of that unit of work through `tx`.

### Savepoints

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool};

let db = DbPool::connect("sqlite::memory:").await?;
db.execute("CREATE TABLE t (n TEXT NOT NULL)").await?;

let tx = db.begin_transaction().await?;
tx.execute_sql(toxi::db::query("INSERT INTO t (n) VALUES (?)").bind("one"))
    .await?;

tx.create_savepoint("before_two").await?;
tx.execute_sql(toxi::db::query("INSERT INTO t (n) VALUES (?)").bind("two"))
    .await?;
tx.rollback_to_savepoint("before_two").await?; // "two" is gone, "one" stays
tx.release_savepoint("before_two").await?;

tx.commit().await?;
# Ok(())
# }
```

Savepoint names are ASCII letters, digits and underscore, non-empty;
anything else is a `sqlx::Error::Configuration`.
`rollback_to_savepoint` keeps the savepoint so you can roll back to it
again, and `release_savepoint` drops it.

`tx.begin_transaction()` on a concrete `DbTransaction` makes a savepoint
with a generated name and hands back a `SavepointTransaction`, which has
`commit(self)`, `rollback(&self)` and `name()`. Call one of the two
before it goes out of scope.

MySQL commits DDL immediately, so a rollback will not undo a
`CREATE TABLE`. Schema changes belong in migrations.

## Raw SQL

Every operation goes through the `Database` trait, which `DbPool` and
`DbTransaction` both implement. Write the portable dialect, SQLite
spelling with `?` placeholders, and hand it to `toxi::db::query`. The
statement is rewritten for the backend when it runs, so `?` becomes
`$1`, `$2` on PostgreSQL.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool};
use sqlx::Row;

let db = DbPool::connect("sqlite::memory:").await?;
db.execute("CREATE TABLE posts (id INTEGER PRIMARY KEY, title TEXT NOT NULL, slug TEXT NOT NULL)")
    .await?;

db.execute_sql(
    toxi::db::query("INSERT INTO posts (title, slug) VALUES (?, ?)")
        .bind("Hello")
        .bind("hello"),
)
.await?;

let rows = db
    .fetch_all_sql(toxi::db::query("SELECT id, title FROM posts WHERE slug = ?").bind("hello"))
    .await?;
for row in &rows {
    let id: i64 = row.try_get("id")?;
    let title: String = row.try_get("title")?;
    println!("{id}: {title}");
}

let one = db
    .fetch_one_sql(toxi::db::query("SELECT title FROM posts WHERE id = ?").bind(1_i64))
    .await?;
# Ok(())
# }
```

| Method | Returns | Notes |
|---|---|---|
| `db_type()` | `DatabaseType` | `Postgres`, `MySql` or `Sqlite` |
| `execute(&str)` | `Result<u64>` | Rows affected, no binds |
| `query(&str)`, `query_one(&str)` | rows | No binds |
| `execute_sql(q)` | `Result<u64>` | Bound, translated |
| `fetch_all_sql(q)` | `Result<Vec<AnyRow>>` | Bound, translated |
| `fetch_one_sql(q)` | `Result<Option<AnyRow>>` | Bound, translated; `None`, not an error |
| `ping()` | `Result<()>` | Runs `SELECT 1` |
| `begin_transaction()` | `Result<DbTransaction>` | |
| `inspector()` | `Box<dyn DbInspector>` | Table and column discovery |

The `&str` methods send the string as written, so never build one out of
request data with `format!`. The `_sql` methods bind.

`AnyRow` carries booleans, integers, floats, strings and bytes. There is
no `Any` encoding for dates, UUIDs or JSON, so store those as text or
integers and parse them on the way out. MySQL hands back `TEXT` columns
as bytes, which is worth a helper:

```rust,no_run
use toxi::db::sqlx;
use sqlx::Row;

fn text(row: &sqlx::any::AnyRow, col: &str) -> String {
    row.try_get::<String, _>(col)
        .or_else(|_| {
            row.try_get::<Vec<u8>, _>(col)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
        })
        .unwrap_or_default()
}
```

### Typed rows on PostgreSQL

`DbPool` keeps a concrete pool alongside the generic one, which is how
you reach PostgreSQL-only types such as `JSONB` and arrays. The three
helpers below decode straight into a `FromRow` struct and answer
`sqlx::Error::Configuration` on another backend.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, DbPool};

#[derive(Debug, sqlx::FromRow)]
struct User {
    id: i64,
    email: String,
}

let db = DbPool::connect("sqlite::memory:").await?;

let users: Vec<User> = db
    .fetch_all_as("SELECT id, email FROM users WHERE status = $1", |q| q.bind("active"))
    .await?;
# Ok(())
# }
```

| Method | Returns |
|---|---|
| `fetch_all_as::<T, _>(sql, binder)` | `Result<Vec<T>>` |
| `fetch_optional_as::<T, _>(sql, binder)` | `Result<Option<T>>` |
| `fetch_one_as::<T, _>(sql, binder)` | `Result<T>`, `RowNotFound` when empty |

`postgres_pool()`, `mysql_pool()` and `sqlite_pool()` hand back the
concrete pool itself when you want plain sqlx. Each returns `Some` only
for the matching backend.

### Caching results

`QueryCache` is an in-process cache of bytes with a TTL and
least-recently-used eviction. Nothing calls it for you.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use std::time::Duration;
use toxi::db::QueryCache;

let cache = QueryCache::with_capacity(500); // QueryCache::new() holds 1000

let key = "posts:latest".to_string();
let posts: Vec<String> = match cache.get(&key).await {
    Some(bytes) => serde_json::from_slice(&bytes)?,
    None => {
        let fresh = vec!["hello".to_string()];
        cache
            .insert(key, Duration::from_secs(60), serde_json::to_vec(&fresh)?)
            .await;
        fresh
    }
};
# Ok(())
# }
```

`get`, `insert`, `remove`, `clear`, `invalidate_prefix`, `len` and
`is_empty` are all async. The cache lives in one process, so call
`remove` or `invalidate_prefix` after a write. For a cache shared across
instances, use `toxi-cache`.

## Migrations

Migrations are `.sql` files in `migrations/`, named
`<version>_<name>.sql`. The file name without the extension is the
version, and versions sort as strings, so pick a zero-padded counter or
a timestamp and stay with it.

```bash
toxi migrate create create_posts     # or: toxi generate migration create_posts
toxi migrate run                     # or just: toxi migrate
toxi migrate status
toxi migrate revert
toxi migrate make add_bio --dry-run  # diff the models against the schema
```

Two marker comments split the file:

```sql
-- migrate:up
CREATE TABLE posts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER NULL
);

-- migrate:down
DROP TABLE posts;
```

Everything before `-- migrate:down`, minus the `-- migrate:up` marker,
is the up SQL, and everything after is the down SQL. A file with no
markers is up-only, and reverting one reports that there is no down SQL.

Every command reads `DATABASE_URL` first and `[database] url` in
`toxi.toml` second, and stops rather than guessing SQLite when neither
is set. They read `migrations/` relative to the working directory, so
run them from the project root. `migrate run` records each version after
its SQL succeeds and does not wrap a migration in a transaction: if the
third statement of five fails, the first two stay applied and the
version is not recorded.

The same logic is a library:

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{Database, DbPool, MigrationManager};

let db = DbPool::connect("sqlite::memory:").await?;
let manager = MigrationManager::new("migrations");

let applied: Vec<String> = manager.apply_pending_migrations_checked(&db).await?;
let pending = manager.get_pending_migrations_checked(&db).await?;
let reverted = manager.rollback_migrations_checked(&db, 1).await?;
# Ok(())
# }
```

| Method | Returns |
|---|---|
| `MigrationManager::new(dir)` | A manager. A missing folder counts as empty. |
| `list_migrations_checked()` | `Vec<Migration>` sorted by version |
| `create_migration_checked(name)` | `PathBuf` of a new timestamped file |
| `ensure_migrations_table(&db)` | Creates `_migrations` if missing |
| `get_applied_migrations(&db)` | `Vec<String>` of recorded versions |
| `get_pending_migrations_checked(&db)` | Files not yet recorded |
| `apply_pending_migrations_checked(&db)` | `Vec<String>` of versions applied |
| `apply_migration(&db, version)` | One by version, already applied is a no-op |
| `rollback_migrations_checked(&db, steps)` | Revert the last `steps`, newest first |
| `rollback_migration(&db, version)` | Revert one by version |

The methods without `_checked` return `Box<dyn Error>` or `io::Error`.
The `_checked` ones return `OrmError` for apply and rollback and
`MigrationError` for file and lookup work.

`apply_pending_migrations_checked` splits the up SQL on `;`, so keep
semicolons out of string literals, triggers and procedure bodies, or run
those files through `toxi migrate`, which splits with quotes and
comments in mind.

The first run creates `_migrations` with a `version` column and an
`applied_at` in Unix seconds. `DbInspector::list_tables` and the model
diff skip it.

Migrations that have to serve more than one backend run into a short
list of differences:

- MySQL rejects `CREATE INDEX IF NOT EXISTS`. Use a plain
  `CREATE INDEX`; a migration runs once.
- MySQL wants `TEXT DEFAULT ('')` with the parentheses, which SQLite
  also accepts.
- Declare flag columns `INTEGER`, not `BOOLEAN`, so both read back the
  same way through `Any`.
- `INSERT OR IGNORE` is SQLite. MySQL spells it `INSERT IGNORE`.

## In a handler

Put the pool in your state and clone it in. The `State` extractor takes
anything `Clone + Send + Sync + 'static`, which `DbPool` is.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::db::{sqlx, Database, DbPool, Model};
use toxi::prelude::*;

#[derive(Debug, Model, sqlx::FromRow, serde::Serialize)]
#[model(table = "users")]
struct User {
    id: i64,
    email: String,
}

#[derive(Clone)]
struct AppState {
    db: DbPool,
}

async fn list_users(State(state): State<AppState>) -> AnyResult<Response> {
    let users = User::query().limit(50).fetch_all(&state.db).await?;
    Ok(Response::json(users))
}

async fn show_user(State(state): State<AppState>, Path(id): Path<i64>) -> AnyResult<Response> {
    let user = User::find_or_fail(&state.db, id).await?;
    Ok(Response::json(user))
}

let db = DbPool::connect("sqlite::memory:").await?;
let mut app = Application::new(Config::default());
app.router_mut().with_state(AppState { db });
app.router_mut().get("/users", list_users);
app.router_mut().get("/users/:id", show_user);
# Ok(())
# }
```

`AnyResult<Response>` is the easy shape here: `?` works on `sqlx::Error`
and `OrmError` with no `From` impl anywhere, and the answer is a 500. A
Toxi `Error` sent through it keeps its own status, so
`Err(Error::NotFound(..))?` is still a 404.

For statuses chosen per case, give the handler its own error type and
write one `From` impl:

```rust,no_run
use toxi::db::OrmError;
use toxi::prelude::*;

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("no user {0}")]
    Missing(i64),
    #[error(transparent)]
    Store(#[from] OrmError),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        match err {
            AppError::Missing(_) => Error::NotFound(err.to_string()),
            AppError::Store(e) => Error::internal(e),
        }
    }
}

async fn show_user() -> std::result::Result<Response, AppError> {
    Err(AppError::Missing(1))
}
```

`Result<Response, E>` works for any `E: Into<toxi::Error>`. A handler
that cannot fail returns `Response` on its own, and a closure handler
returns the response rather than a bare `Ok(..)`, which has no return
type to infer from:

```rust,no_run
use toxi::prelude::*;

fn routes(router: &mut Router) {
    router.get("/health", || async { Response::json_val(json!({"status": "ok"})) });
}
```

The database-backed rate limiter comes with the same feature: with
`database` on the facade, `toxi::middleware::RateLimiter::with_db` is
there.

## Errors

| Alias | Error | Used by |
|---|---|---|
| `toxi::db::Result<T>` | `sqlx::Error` | `DbPool`, `Database`, `Model::find`, `all`, `create`, `update`, `delete`, relations |
| `toxi::db::OrmResult<T>` | `OrmError` | `ModelQuery::fetch_*`, `count`, `Pagination`, `find_or_fail`, `all_paginated`, `save_checked` |

| `OrmError` variant | Meaning |
|---|---|
| `Database(sqlx::Error)` | Any sqlx error, converts with `?` |
| `Validation(String)` | A `validate` rule failed inside `save_checked` |
| `NotFound { model, id }` | `find_or_fail` matched no row |
| `InvalidIdentifier { kind, value }` | A table or column name failed the check |
| `InvalidPagination(&'static str)` | A zero limit or page, an empty select list, or an offset that overflows |

Migrations carry their own `MigrationError` with `Io`, `Database` and
`InvalidFilename { filename }`.

## Next

- [Bring your own everything](bring-your-own.md), for sqlx, diesel,
  sea-orm or anything else in place of this.
- [Authentication](authentication.md) and
  [Authorization](authorization.md), which read the same pool.
- [CLI](cli.md), for `toxi migrate`, `toxi seed` and the generators.
