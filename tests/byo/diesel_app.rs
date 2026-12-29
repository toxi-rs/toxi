//! Synchronous Diesel on SQLite. Queries run on tokio's blocking pool, the
//! pool is r2d2, and toxi-auth reads roles through the same pool.

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool, PooledConnection};
use toxi::auth::{RoleStore, StoreResult};
use toxi::prelude::*;

use super::common::{check_password, hash, Admin, Auth, Login, User};

diesel::table! {
    widgets (id) {
        id -> BigInt,
        name -> Text,
    }
}

diesel::table! {
    users (id) {
        id -> BigInt,
        email -> Text,
        password_hash -> Text,
        role -> Text,
    }
}

pub type Manager = ConnectionManager<SqliteConnection>;
pub type DbPool = Pool<Manager>;

#[derive(Serialize, Queryable, Selectable)]
#[diesel(table_name = widgets)]
pub struct Widget {
    pub id: i64,
    pub name: String,
}

#[derive(Deserialize, Insertable)]
#[diesel(table_name = widgets)]
pub struct NewWidget {
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Db(#[from] diesel::result::Error),
    #[error(transparent)]
    Pool(#[from] diesel::r2d2::PoolError),
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        use diesel::result::{DatabaseErrorKind, Error as D};
        match err {
            AppError::Db(D::NotFound) => Error::NotFound("no such widget".into()),
            AppError::Db(D::DatabaseError(DatabaseErrorKind::UniqueViolation, _)) => {
                Error::with_status(StatusCode::CONFLICT, err)
            }
            other => Error::internal(other),
        }
    }
}

/// Run diesel code on the blocking pool with a pooled connection.
pub async fn blocking<T, F>(pool: DbPool, f: F) -> std::result::Result<T, AppError>
where
    F: FnOnce(&mut SqliteConnection) -> QueryResult<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        Ok(f(&mut conn)?)
    })
    .await?
}

/// One pooled connection for the request.
pub struct Conn(PooledConnection<Manager>);

impl FromRequest for Conn {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(pool) = State::<DbPool>::from_request(req).await?;
        let conn = tokio::task::spawn_blocking(move || pool.get())
            .await
            .map_err(AppError::from)?
            .map_err(AppError::from)?;
        Ok(Conn(conn))
    }
}

impl Conn {
    async fn run<T, F>(self, f: F) -> std::result::Result<T, AppError>
    where
        F: FnOnce(&mut SqliteConnection) -> QueryResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let mut conn = self.0;
        Ok(tokio::task::spawn_blocking(move || f(&mut conn)).await??)
    }
}

pub struct Roles(pub DbPool);

#[async_trait::async_trait]
impl RoleStore for Roles {
    async fn has_role(&self, user_id: i64, role: &str) -> StoreResult<bool> {
        let role = role.to_string();
        let n: i64 = blocking(self.0.clone(), move |c| {
            users::table
                .filter(users::id.eq(user_id).and(users::role.eq(role)))
                .count()
                .get_result(c)
        })
        .await?;
        Ok(n > 0)
    }
    async fn has_permission(&self, user_id: i64, _permission: &str) -> StoreResult<bool> {
        self.has_role(user_id, "admin").await
    }
}

async fn list(conn: Conn) -> Result<Response, AppError> {
    let rows = conn
        .run(|c| widgets::table.order(widgets::id).select(Widget::as_select()).load(c))
        .await?;
    Ok(Response::json(rows))
}

async fn show(conn: Conn, Path(id): Path<i64>) -> Result<Response, AppError> {
    let w = conn
        .run(move |c| widgets::table.find(id).select(Widget::as_select()).first(c))
        .await?;
    Ok(Response::json(w))
}

async fn create(_: User, conn: Conn, Json(new): Json<NewWidget>) -> Result<Response, AppError> {
    let w = conn
        .run(move |c| {
            diesel::insert_into(widgets::table)
                .values(&new)
                .returning(Widget::as_returning())
                .get_result(c)
        })
        .await?;
    Ok(Response::json(w).with_status(StatusCode::CREATED))
}

async fn create_many(_: User, conn: Conn, Json(batch): Json<Vec<NewWidget>>) -> Result<Response, AppError> {
    let rows = conn
        .run(move |c| {
            c.transaction(|c| {
                let mut out = Vec::new();
                for new in &batch {
                    out.push(
                        diesel::insert_into(widgets::table)
                            .values(new)
                            .returning(Widget::as_returning())
                            .get_result(c)?,
                    );
                }
                Ok(out)
            })
        })
        .await?;
    Ok(Response::json(rows).with_status(StatusCode::CREATED))
}

async fn remove(_: Admin, conn: Conn, Path(id): Path<i64>) -> Result<Response, AppError> {
    let n = conn.run(move |c| diesel::delete(widgets::table.find(id)).execute(c)).await?;
    if n == 0 {
        return Err(diesel::result::Error::NotFound.into());
    }
    Ok(Response::no_content())
}

async fn login(conn: Conn, State(auth): State<Auth>, Json(form): Json<Login>) -> Result<Response> {
    let email = form.email.clone();
    let found: Option<(i64, String)> = conn
        .run(move |c| {
            users::table
                .filter(users::email.eq(email))
                .select((users::id, users::password_hash))
                .first(c)
                .optional()
        })
        .await?;
    check_password(&form.password, found.as_ref().map(|(_, h)| h.as_str()))?;
    let id = found.map(|(id, _)| id).unwrap_or_default();
    Ok(Response::json_val(json!({ "token": auth.token_for(id)? })))
}

pub fn router(pool: DbPool, auth: Auth) -> Router {
    let mut r = Router::new();
    r.with_state(pool);
    r.with_state(auth);
    r.post("/login", login);
    r.get("/widgets", list);
    r.post("/widgets", create);
    r.post("/widgets/batch", create_many);
    r.get("/widgets/:id", show);
    r.delete("/widgets/:id", remove);
    r
}

/// Connect, create the tables and two users. A real app runs migrations.
pub async fn setup(url: &str) -> std::result::Result<(DbPool, Auth), AppError> {
    let url = url.to_string();
    let pool = tokio::task::spawn_blocking(move || Pool::builder().max_size(4).build(Manager::new(url)))
        .await?
        .map_err(|e| AppError::Db(diesel::result::Error::QueryBuilderError(e.into())))?;
    let hashed = hash("hunter22");
    blocking(pool.clone(), move |c| {
        c.batch_execute(
            "DROP TABLE IF EXISTS widgets; DROP TABLE IF EXISTS users;
             CREATE TABLE widgets (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE);
             CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE,
                                 password_hash TEXT NOT NULL, role TEXT NOT NULL);",
        )?;
        for (email, role) in [("admin@example.com", "admin"), ("bob@example.com", "member")] {
            diesel::insert_into(users::table)
                .values((users::email.eq(email), users::password_hash.eq(&hashed), users::role.eq(role)))
                .execute(c)?;
        }
        Ok(())
    })
    .await?;
    let auth = Auth::new("test-secret", Roles(pool.clone()));
    Ok((pool, auth))
}
