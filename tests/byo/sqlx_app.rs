//! Plain sqlx, through `AnyPool`, so the same code runs on SQLite and
//! Postgres. `$1` placeholders work on both.

use sqlx::any::{AnyPoolOptions, AnyRow};
use sqlx::pool::PoolConnection;
use sqlx::{Any, AnyPool, Row};
use toxi::auth::{RoleStore, StoreResult};
use toxi::prelude::*;

use super::common::{check_password, hash, Admin, Auth, Login, User};

#[derive(Serialize, sqlx::FromRow)]
pub struct Widget {
    pub id: i64,
    pub name: String,
}

#[derive(Deserialize)]
pub struct NewWidget {
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        match &err {
            AppError::Db(sqlx::Error::RowNotFound) => Error::NotFound("no such widget".into()),
            AppError::Db(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                Error::with_status(StatusCode::CONFLICT, err)
            }
            _ => Error::internal(err),
        }
    }
}

/// A connection for one request.
pub struct Conn(PoolConnection<Any>);

impl FromRequest for Conn {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(pool) = State::<AnyPool>::from_request(req).await?;
        Ok(Conn(pool.acquire().await.map_err(AppError::from)?))
    }
}

/// toxi-auth's guards, reading roles with sqlx.
pub struct Roles(pub AnyPool);

#[async_trait::async_trait]
impl RoleStore for Roles {
    async fn has_role(&self, user_id: i64, role: &str) -> StoreResult<bool> {
        let row: Option<AnyRow> = sqlx::query("SELECT 1 FROM users WHERE id = $1 AND role = $2")
            .bind(user_id)
            .bind(role)
            .fetch_optional(&self.0)
            .await?;
        Ok(row.is_some())
    }
    async fn has_permission(&self, user_id: i64, _permission: &str) -> StoreResult<bool> {
        self.has_role(user_id, "admin").await
    }
}

async fn list(mut conn: Conn) -> Result<Response, AppError> {
    let rows: Vec<Widget> = sqlx::query_as("SELECT id, name FROM widgets ORDER BY id")
        .fetch_all(&mut *conn.0)
        .await?;
    Ok(Response::json(rows))
}

async fn show(mut conn: Conn, Path(id): Path<i64>) -> Result<Response, AppError> {
    let w: Widget = sqlx::query_as("SELECT id, name FROM widgets WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *conn.0)
        .await?;
    Ok(Response::json(w))
}

async fn create(_: User, mut conn: Conn, Json(new): Json<NewWidget>) -> Result<Response, AppError> {
    let w: Widget = sqlx::query_as("INSERT INTO widgets (name) VALUES ($1) RETURNING id, name")
        .bind(new.name)
        .fetch_one(&mut *conn.0)
        .await?;
    Ok(Response::json(w).with_status(StatusCode::CREATED))
}

async fn create_many(_: User, State(pool): State<AnyPool>, Json(batch): Json<Vec<NewWidget>>) -> Result<Response, AppError> {
    let mut tx = pool.begin().await?;
    let mut rows = Vec::new();
    for new in batch {
        let w: Widget = sqlx::query_as("INSERT INTO widgets (name) VALUES ($1) RETURNING id, name")
            .bind(new.name)
            .fetch_one(&mut *tx)
            .await?;
        rows.push(w);
    }
    tx.commit().await?;
    Ok(Response::json(rows).with_status(StatusCode::CREATED))
}

async fn remove(_: Admin, mut conn: Conn, Path(id): Path<i64>) -> Result<Response, AppError> {
    let done = sqlx::query("DELETE FROM widgets WHERE id = $1").bind(id).execute(&mut *conn.0).await?;
    if done.rows_affected() == 0 {
        return Err(sqlx::Error::RowNotFound.into());
    }
    Ok(Response::no_content())
}

async fn login(State(pool): State<AnyPool>, State(auth): State<Auth>, Json(form): Json<Login>) -> Result<Response> {
    let row: Option<AnyRow> = sqlx::query("SELECT id, password_hash FROM users WHERE email = $1")
        .bind(&form.email)
        .fetch_optional(&pool)
        .await
        .map_err(AppError::from)?;
    let found = row.map(|r| (r.get::<i64, _>("id"), r.get::<String, _>("password_hash")));
    check_password(&form.password, found.as_ref().map(|(_, h)| h.as_str()))?;
    let id = found.map(|(id, _)| id).unwrap_or_default();
    Ok(Response::json_val(json!({ "token": auth.token_for(id)? })))
}

pub fn router(pool: AnyPool, auth: Auth) -> Router {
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
pub async fn setup(url: &str) -> std::result::Result<(AnyPool, Auth), sqlx::Error> {
    sqlx::any::install_default_drivers();
    let pool = AnyPoolOptions::new().max_connections(4).connect(url).await?;
    let pk = if url.starts_with("postgres") { "BIGSERIAL PRIMARY KEY" } else { "INTEGER PRIMARY KEY AUTOINCREMENT" };
    for ddl in [
        "DROP TABLE IF EXISTS widgets".to_string(),
        "DROP TABLE IF EXISTS users".to_string(),
        format!("CREATE TABLE widgets (id {pk}, name TEXT NOT NULL UNIQUE)"),
        format!("CREATE TABLE users (id {pk}, email TEXT NOT NULL UNIQUE, password_hash TEXT NOT NULL, role TEXT NOT NULL)"),
    ] {
        sqlx::query(&ddl).execute(&pool).await?;
    }
    for (email, role) in [("admin@example.com", "admin"), ("bob@example.com", "member")] {
        sqlx::query("INSERT INTO users (email, password_hash, role) VALUES ($1, $2, $3)")
            .bind(email)
            .bind(hash("hunter22"))
            .bind(role)
            .execute(&pool)
            .await?;
    }
    let auth = Auth::new("test-secret", Roles(pool.clone()));
    Ok((pool, auth))
}
