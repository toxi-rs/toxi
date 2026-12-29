//! The auth half every bring-your-own example shares. Nothing here knows
//! which ORM is underneath: it reads roles through a `RoleStore`.

// Shared by several test and example crates, each using part of it.
#![allow(dead_code)]

use std::sync::Arc;

use toxi::auth::{JwtManager, RequireRole, RoleStore};
use toxi::prelude::*;

/// What the auth extractors need, kept in router state.
#[derive(Clone)]
pub struct Auth {
    pub jwt: Arc<JwtManager>,
    pub roles: Arc<dyn RoleStore>,
}

impl Auth {
    pub fn new(secret: &str, roles: impl RoleStore + 'static) -> Self {
        Self { jwt: Arc::new(JwtManager::new(secret.to_string())), roles: Arc::new(roles) }
    }

    pub fn token_for(&self, user_id: i64) -> Result<String> {
        let claims = toxi::auth::Claims::new(user_id.to_string(), 3600);
        self.jwt.generate_token(&claims).map_err(|e| Error::Unauthorized(e.to_string()))
    }
}

/// A signed-in user, from a bearer token.
pub struct User(pub i64);

impl FromRequest for User {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let State(auth) = State::<Auth>::from_request(req).await?;
        let token = req
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(|| Error::Unauthorized("sign in first".into()))?;
        let claims = auth.jwt.verify(token).map_err(|_| Error::Unauthorized("bad token".into()))?;
        let id: i64 = claims.sub.parse().map_err(|_| Error::Unauthorized("bad token".into()))?;
        // where the guards look for it
        req.extensions_mut().insert(id);
        Ok(User(id))
    }
}

/// A signed-in user holding the admin role, checked through the ORM.
pub struct Admin(pub i64);

impl FromRequest for Admin {
    async fn from_request(req: &mut Request) -> Result<Self> {
        let User(id) = User::from_request(req).await?;
        let State(auth) = State::<Auth>::from_request(req).await?;
        RequireRole::new("admin", auth.roles.clone()).require(req).await?;
        Ok(Admin(id))
    }
}

#[derive(Deserialize)]
pub struct Login {
    pub email: String,
    pub password: String,
}

/// Check a password against the hash the ORM read, the same time either way.
pub fn check_password(password: &str, hash: Option<&str>) -> Result<()> {
    match toxi::auth::verify_password_or_dummy(password, hash) {
        Ok(true) if hash.is_some() => Ok(()),
        _ => Err(Error::Unauthorized("wrong email or password".into())),
    }
}

pub fn hash(password: &str) -> String {
    toxi::auth::hash_password(password).expect("hash")
}
