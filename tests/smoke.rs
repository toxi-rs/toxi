//! Does the crate people actually depend on work?
//!
//! There were no tests here at all, which is how a `default = ["full"]` that
//! did not compile got as far as being considered for release. These are
//! deliberately shallow - they exist so that a broken feature set fails here
//! instead of in somebody's `cargo add toxi`.

use toxi::prelude::*;

async fn body_of(router: &Router, uri: &str) -> (u16, String) {
    use toxi::prelude::BodyExt;

    let req = http::Request::builder()
        .method("GET")
        .uri(uri)
        .body(toxi_core::types::BoxBody::default())
        .expect("request");

    let res = router.handle(req).await.expect("handled");
    let status = res.status().as_u16();
    let bytes = res.0.into_body().collect().await.expect("body").to_bytes();
    (status, String::from_utf8(bytes.to_vec()).expect("utf8"))
}

#[tokio::test]
async fn the_prelude_is_enough_to_serve_a_request() {
    async fn hello() -> Result<Response> {
        Ok(Response::html("<h1>hi</h1>"))
    }

    let mut router = Router::new();
    router.get("/", hello);

    let (status, body) = body_of(&router, "/").await;
    assert_eq!(status, 200);
    assert_eq!(body, "<h1>hi</h1>");
}

#[tokio::test]
async fn json_needs_nothing_but_toxi() {
    async fn payload() -> Result<Response> {
        Ok(Response::json(toxi::json!({ "ok": true, "n": 3 })))
    }

    let mut router = Router::new();
    router.get("/j", payload);

    let (status, body) = body_of(&router, "/j").await;
    assert_eq!(status, 200);
    assert!(body.contains("\"ok\":true"), "{body}");
    assert!(body.contains("\"n\":3"), "{body}");
}

#[tokio::test]
async fn a_path_parameter_arrives_as_written() {
    async fn version(req: Request) -> Result<Response> {
        let v = req
            .extensions()
            .get::<PathParams>()
            .and_then(|p| p.0.get("version"))
            .map(|v| v.to_string())
            .unwrap_or_default();
        Ok(Response::text(v))
    }

    let mut router = Router::new();
    router.get("/docs/:version", version);

    // the numeric-looking one is the case that used to come back empty
    assert_eq!(body_of(&router, "/docs/3.2").await.1, "3.2");
    assert_eq!(body_of(&router, "/docs/next").await.1, "next");
}

#[tokio::test]
async fn a_missing_route_is_a_404_not_a_panic() {
    let router = Router::new();
    let req = http::Request::builder()
        .uri("/nothing")
        .body(toxi_core::types::BoxBody::default())
        .expect("request");
    assert!(matches!(router.handle(req).await, Err(Error::NotFound(_))));
}

#[test]
fn an_address_can_be_written_several_ways() {
    use toxi::prelude::ListenAddr;

    let expected: std::net::SocketAddr = "127.0.0.1:8080".parse().unwrap();
    assert_eq!(8080u16.listen_addr().unwrap(), expected);
    assert_eq!("127.0.0.1:8080".listen_addr().unwrap(), expected);
    assert_eq!(([127, 0, 0, 1], 8080).listen_addr().unwrap(), expected);
}

#[test]
fn config_reads_without_a_file() {
    // No toxi.toml in the test working directory, so this exercises the
    // defaults path rather than a parse.
    let config = Config::default();
    assert_eq!(config.server.port, 3000);
    // nothing said is production: the deployment that sets no environment
    // must not get the development behaviour
    assert!(config.is_production());
}
