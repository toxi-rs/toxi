//! Everything streaming needs has to be reachable through `toxi`.
//!
//! The streaming body landed in `toxi-core` before the facade re-exported
//! any of it, so an application depending on `toxi` could not name the type
//! it had to return. These are compile-time assertions as much as tests.

use toxi::prelude::*;

#[tokio::test]
async fn a_streaming_response_can_be_built_from_the_prelude_alone() {
    let (tx, body) = Body::channel();
    tokio::spawn(async move {
        tx.send("data: hello\n\n").await.ok();
        tx.abort(BodyError::new("upstream went away")).await;
    });
    let response = Response::event_stream(body);
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "text/event-stream"
    );
}

#[tokio::test]
async fn a_stream_response_carries_the_content_type_it_was_given() {
    let (tx, body) = Body::channel();
    drop(tx);
    let response = Response::stream("text/csv", body);
    assert_eq!(response.headers().get("content-type").unwrap(), "text/csv");
}

#[test]
fn the_body_type_is_reachable_by_its_full_path_too() {
    // `toxi::core` is the escape hatch for anything the flattened
    // re-exports do not name.
    let _: toxi::core::types::Body = toxi::core::types::Body::empty();
    let _: toxi::Body = toxi::Body::fail(toxi::BodyError::new("nope"));
}

#[test]
fn the_raw_body_extractor_is_still_there_under_its_own_name() {
    fn takes_it(_: RawBody<Vec<u8>>) {}
    let _ = takes_it;
}
