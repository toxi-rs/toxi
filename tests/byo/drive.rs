//! One scenario, run against every example: auth, CRUD, error mapping and
//! a transaction that has to roll back.

// Shared by several test and example crates, each using part of it.
#![allow(dead_code)]

use toxi::prelude::*;
use toxi_testing::{test_router, TestRequest, TestResponse};

pub struct Client(toxi_testing::TestServer<Router>);

impl Client {
    pub async fn send(&mut self, req: TestRequest) -> (StatusCode, Value) {
        match self.0.call(req.build_toxi()).await {
            Ok(resp) => {
                let resp = TestResponse::from_toxi_response(resp).await;
                (resp.status(), resp.json().unwrap_or(Value::Null))
            }
            Err(e) => (e.status_code(), Value::Null),
        }
    }

    async fn token(&mut self, email: &str) -> String {
        let (s, body) = self
            .send(TestRequest::post("/login").json(&json!({"email": email, "password": "hunter22"})))
            .await;
        assert_eq!(s, StatusCode::OK, "login {email}");
        format!("Bearer {}", body["token"].as_str().unwrap())
    }

    async fn names(&mut self) -> Vec<String> {
        let (s, body) = self.send(TestRequest::get("/widgets")).await;
        assert_eq!(s, StatusCode::OK);
        body.as_array().unwrap().iter().map(|w| w["name"].as_str().unwrap().to_string()).collect()
    }
}

pub async fn exercise(router: Router) {
    let mut c = Client(test_router(router));

    let (s, _) = c
        .send(TestRequest::post("/login").json(&json!({"email": "bob@example.com", "password": "nope"})))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "wrong password");
    let (s, _) = c
        .send(TestRequest::post("/login").json(&json!({"email": "who@example.com", "password": "hunter22"})))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "unknown user");

    let admin = c.token("admin@example.com").await;
    let bob = c.token("bob@example.com").await;

    let (s, _) = c.send(TestRequest::post("/widgets").json(&json!({"name": "a"}))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "create needs a user");

    let (s, w) = c
        .send(TestRequest::post("/widgets").header("authorization", &bob).json(&json!({"name": "a"})))
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let id = w["id"].as_i64().unwrap();

    let (s, _) = c
        .send(TestRequest::post("/widgets").header("authorization", &bob).json(&json!({"name": "a"})))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "unique violation maps to 409");

    let (s, w) = c.send(TestRequest::get(format!("/widgets/{id}"))).await;
    assert_eq!((s, w["name"].as_str()), (StatusCode::OK, Some("a")));
    let (s, _) = c.send(TestRequest::get("/widgets/999999")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // "a" already exists, so the whole batch goes
    let (s, _) = c
        .send(
            TestRequest::post("/widgets/batch")
                .header("authorization", &bob)
                .json(&json!([{"name": "b"}, {"name": "a"}])),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(c.names().await, ["a"], "the transaction rolled back");

    let (s, rows) = c
        .send(
            TestRequest::post("/widgets/batch")
                .header("authorization", &bob)
                .json(&json!([{"name": "b"}, {"name": "c"}])),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(c.names().await, ["a", "b", "c"]);

    let (s, _) = c.send(TestRequest::delete(format!("/widgets/{id}")).header("authorization", &bob)).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "bob is not an admin");
    let (s, _) = c.send(TestRequest::delete(format!("/widgets/{id}")).header("authorization", &admin)).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = c.send(TestRequest::delete(format!("/widgets/{id}")).header("authorization", &admin)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(c.names().await, ["b", "c"]);
}

/// The Postgres URL for these tests, when one is set.
pub fn postgres_url() -> Option<String> {
    match std::env::var("TOXI_TEST_POSTGRES_URL") {
        Ok(url) if !url.is_empty() => Some(url),
        _ => {
            eprintln!("TOXI_TEST_POSTGRES_URL is not set; skipping the Postgres run");
            None
        }
    }
}

/// A fresh SQLite file per test, so tests do not share rows.
pub fn sqlite_file(name: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("{name}.db"));
    (dir, path.display().to_string())
}
