//! An API that documents itself.
//!
//! ```sh
//! cargo run --example openapi --features openapi
//! curl http://127.0.0.1:3000/openapi.json
//! # and open http://127.0.0.1:3000/docs
//! ```
//!
//! No schema is written by hand. The paths come from the router, the
//! types from the handlers, the words from the doc comments.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use toxi::openapi::{api, schemars, JsonSchema, OpenApiExt};
use toxi::prelude::*;

#[derive(Clone, Default)]
struct Store(Arc<Mutex<Vec<Todo>>>);

/// Something to do.
#[derive(Clone, Serialize, JsonSchema)]
struct Todo {
    id: u64,
    title: String,
    done: bool,
}

#[derive(Deserialize, JsonSchema)]
struct NewTodo {
    /// What needs doing.
    title: String,
}

#[derive(Deserialize, JsonSchema)]
struct Filter {
    /// Only finished ones, or only open ones.
    done: Option<bool>,
}

/// List todos
#[api(tag = "todos")]
async fn list(State(store): State<Store>, Query(filter): Query<Filter>) -> Json<Vec<Todo>> {
    let all = store.0.lock().unwrap().clone();
    Json(all.into_iter().filter(|t| filter.done.is_none_or(|d| t.done == d)).collect())
}

/// Add a todo
///
/// Needs a token, any token, in `Authorization: Bearer`.
#[api(tag = "todos", security = "bearer", response(401, "no token"))]
async fn create(State(store): State<Store>, Json(new): Json<NewTodo>) -> Result<Json<Todo>> {
    let mut all = store.0.lock().unwrap();
    let todo = Todo { id: all.len() as u64 + 1, title: new.title, done: false };
    all.push(todo.clone());
    Ok(Json(todo))
}

/// Mark one done
#[api(tag = "todos", response(404, "no such todo"))]
async fn finish(State(store): State<Store>, Path(id): Path<u64>) -> Result<Json<Todo>> {
    let mut all = store.0.lock().unwrap();
    let todo = all
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or_else(|| Error::NotFound(format!("todo {id}")))?;
    todo.done = true;
    Ok(Json(todo.clone()))
}

// no #[api]: still listed, with what the router knows
async fn health() -> Response {
    Response::text("ok")
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut router = Router::new();
    router.with_state(Store::default());
    router.get("/todos", list);
    router.post("/todos", create);
    router.post("/todos/:id/done", finish);
    router.get("/health", health);

    router
        .openapi("/openapi.json")
        .title("Todos")
        .version("1.0.0")
        .bearer_auth()
        .docs_ui("/docs");

    println!("docs at http://127.0.0.1:3000/docs");
    Server::new(router).listen("127.0.0.1:3000").await
}
