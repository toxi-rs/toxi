//! SeaORM on SQLite or Postgres: the connection decides.

use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, Database, DatabaseConnection, DbErr, EntityTrait,
    QueryFilter, QueryOrder, Schema, Set, TransactionTrait,
};
use toxi::auth::{RoleStore, StoreResult};
use toxi::prelude::*;

use super::common::{check_password, hash, Admin, Auth, Login, User};

pub mod widget {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "widgets")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        #[sea_orm(unique)]
        pub name: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod user {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "users")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        #[sea_orm(unique)]
        pub email: String,
        pub password_hash: String,
        pub role: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Deserialize)]
pub struct NewWidget {
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("no such widget")]
    NotFound,
    #[error(transparent)]
    Db(#[from] DbErr),
}

impl From<AppError> for Error {
    fn from(err: AppError) -> Self {
        match &err {
            AppError::NotFound => Error::NotFound(err.to_string()),
            AppError::Db(e) if matches!(e.sql_err(), Some(sea_orm::SqlErr::UniqueConstraintViolation(_))) => {
                Error::with_status(StatusCode::CONFLICT, err)
            }
            _ => Error::internal(err),
        }
    }
}

/// The connection for a request. SeaORM pools inside it, so this is a clone.
pub struct Db(DatabaseConnection);

impl FromRequest for Db {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(conn) = State::<DatabaseConnection>::from_request(req).await?;
        Ok(Db(conn))
    }
}

pub struct Roles(pub DatabaseConnection);

#[async_trait::async_trait]
impl RoleStore for Roles {
    async fn has_role(&self, user_id: i64, role: &str) -> StoreResult<bool> {
        let found = user::Entity::find_by_id(user_id)
            .filter(user::Column::Role.eq(role))
            .one(&self.0)
            .await?;
        Ok(found.is_some())
    }
    async fn has_permission(&self, user_id: i64, _permission: &str) -> StoreResult<bool> {
        self.has_role(user_id, "admin").await
    }
}

async fn list(Db(db): Db) -> Result<Response, AppError> {
    let rows = widget::Entity::find().order_by_asc(widget::Column::Id).all(&db).await?;
    Ok(Response::json(rows))
}

async fn show(Db(db): Db, Path(id): Path<i64>) -> Result<Response, AppError> {
    let w = widget::Entity::find_by_id(id).one(&db).await?.ok_or(AppError::NotFound)?;
    Ok(Response::json(w))
}

async fn create(_: User, Db(db): Db, Json(new): Json<NewWidget>) -> Result<Response, AppError> {
    let w = widget::ActiveModel { name: Set(new.name), ..Default::default() }.insert(&db).await?;
    Ok(Response::json(w).with_status(StatusCode::CREATED))
}

async fn create_many(_: User, Db(db): Db, Json(batch): Json<Vec<NewWidget>>) -> Result<Response, AppError> {
    let tx = db.begin().await?;
    let mut rows = Vec::new();
    for new in batch {
        rows.push(widget::ActiveModel { name: Set(new.name), ..Default::default() }.insert(&tx).await?);
    }
    tx.commit().await?;
    Ok(Response::json(rows).with_status(StatusCode::CREATED))
}

async fn remove(_: Admin, Db(db): Db, Path(id): Path<i64>) -> Result<Response, AppError> {
    let done = widget::Entity::delete_by_id(id).exec(&db).await?;
    if done.rows_affected == 0 {
        return Err(AppError::NotFound);
    }
    Ok(Response::no_content())
}

async fn login(Db(db): Db, State(auth): State<Auth>, Json(form): Json<Login>) -> Result<Response> {
    let found = user::Entity::find()
        .filter(user::Column::Email.eq(&form.email))
        .one(&db)
        .await
        .map_err(AppError::from)?;
    check_password(&form.password, found.as_ref().map(|u| u.password_hash.as_str()))?;
    let id = found.map(|u| u.id).unwrap_or_default();
    Ok(Response::json_val(json!({ "token": auth.token_for(id)? })))
}

pub fn router(db: DatabaseConnection, auth: Auth) -> Router {
    let mut r = Router::new();
    r.with_state(db);
    r.with_state(auth);
    r.post("/login", login);
    r.get("/widgets", list);
    r.post("/widgets", create);
    r.post("/widgets/batch", create_many);
    r.get("/widgets/:id", show);
    r.delete("/widgets/:id", remove);
    r
}

/// Connect, create the tables from the entities and add two users.
/// A real app runs its migration crate instead.
pub async fn setup(url: &str) -> std::result::Result<(DatabaseConnection, Auth), DbErr> {
    let db = Database::connect(url).await?;
    let backend = db.get_database_backend();
    let schema = Schema::new(backend);
    db.execute_unprepared("DROP TABLE IF EXISTS widgets").await?;
    db.execute_unprepared("DROP TABLE IF EXISTS users").await?;
    db.execute(backend.build(&schema.create_table_from_entity(widget::Entity))).await?;
    db.execute(backend.build(&schema.create_table_from_entity(user::Entity))).await?;
    for (email, role) in [("admin@example.com", "admin"), ("bob@example.com", "member")] {
        user::ActiveModel {
            email: Set(email.into()),
            password_hash: Set(hash("hunter22")),
            role: Set(role.into()),
            ..Default::default()
        }
        .insert(&db)
        .await?;
    }
    let auth = Auth::new("test-secret", Roles(db.clone()));
    Ok((db, auth))
}
