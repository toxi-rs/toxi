//! diesel-async on Postgres, pooled with deadpool. Same API as the sync
//! example, no blocking pool needed.

use diesel::prelude::*;
use diesel_async::pooled_connection::deadpool::{Object, Pool, PoolError};
use diesel_async::pooled_connection::AsyncDieselConnectionManager;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection};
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

pub type DbPool = Pool<AsyncPgConnection>;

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
    Pool(#[from] PoolError),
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

/// One pooled connection for the request.
pub struct Conn(Object<AsyncPgConnection>);

impl FromRequest for Conn {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(pool) = State::<DbPool>::from_request(req).await?;
        Ok(Conn(pool.get().await.map_err(AppError::from)?))
    }
}

pub struct Roles(pub DbPool);

#[async_trait::async_trait]
impl RoleStore for Roles {
    async fn has_role(&self, user_id: i64, role: &str) -> StoreResult<bool> {
        let mut c = self.0.get().await?;
        let n: i64 = users::table
            .filter(users::id.eq(user_id).and(users::role.eq(role)))
            .count()
            .get_result(&mut c)
            .await?;
        Ok(n > 0)
    }
    async fn has_permission(&self, user_id: i64, _permission: &str) -> StoreResult<bool> {
        self.has_role(user_id, "admin").await
    }
}

async fn list(mut conn: Conn) -> Result<Response, AppError> {
    let rows = widgets::table
        .order(widgets::id)
        .select(Widget::as_select())
        .load(&mut conn.0)
        .await?;
    Ok(Response::json(rows))
}

async fn show(mut conn: Conn, Path(id): Path<i64>) -> Result<Response, AppError> {
    let w = widgets::table.find(id).select(Widget::as_select()).first(&mut conn.0).await?;
    Ok(Response::json(w))
}

async fn create(_: User, mut conn: Conn, Json(new): Json<NewWidget>) -> Result<Response, AppError> {
    let w = diesel::insert_into(widgets::table)
        .values(&new)
        .returning(Widget::as_returning())
        .get_result(&mut conn.0)
        .await?;
    Ok(Response::json(w).with_status(StatusCode::CREATED))
}

async fn create_many(_: User, mut conn: Conn, Json(batch): Json<Vec<NewWidget>>) -> Result<Response, AppError> {
    let rows = conn
        .0
        .transaction::<_, diesel::result::Error, _>(async |c| {
            let mut out = Vec::new();
            for new in &batch {
                out.push(
                    diesel::insert_into(widgets::table)
                        .values(new)
                        .returning(Widget::as_returning())
                        .get_result(c)
                        .await?,
                );
            }
            Ok(out)
        })
        .await?;
    Ok(Response::json(rows).with_status(StatusCode::CREATED))
}

async fn remove(_: Admin, mut conn: Conn, Path(id): Path<i64>) -> Result<Response, AppError> {
    let n = diesel::delete(widgets::table.find(id)).execute(&mut conn.0).await?;
    if n == 0 {
        return Err(diesel::result::Error::NotFound.into());
    }
    Ok(Response::no_content())
}

async fn login(mut conn: Conn, State(auth): State<Auth>, Json(form): Json<Login>) -> Result<Response> {
    let found: Option<(i64, String)> = users::table
        .filter(users::email.eq(&form.email))
        .select((users::id, users::password_hash))
        .first(&mut conn.0)
        .await
        .optional()
        .map_err(AppError::from)?;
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
    let manager = AsyncDieselConnectionManager::<AsyncPgConnection>::new(url);
    let pool = Pool::builder(manager)
        .max_size(4)
        .build()
        .map_err(|e| AppError::Db(diesel::result::Error::QueryBuilderError(e.into())))?;
    let mut c = pool.get().await?;
    c.batch_execute(
        "DROP TABLE IF EXISTS widgets; DROP TABLE IF EXISTS users;
         CREATE TABLE widgets (id BIGSERIAL PRIMARY KEY, name TEXT NOT NULL UNIQUE);
         CREATE TABLE users (id BIGSERIAL PRIMARY KEY, email TEXT NOT NULL UNIQUE,
                             password_hash TEXT NOT NULL, role TEXT NOT NULL);",
    )
    .await?;
    for (email, role) in [("admin@example.com", "admin"), ("bob@example.com", "member")] {
        diesel::insert_into(users::table)
            .values((users::email.eq(email), users::password_hash.eq(hash("hunter22")), users::role.eq(role)))
            .execute(&mut c)
            .await?;
    }
    drop(c);
    let auth = Auth::new("test-secret", Roles(pool.clone()));
    Ok((pool, auth))
}
