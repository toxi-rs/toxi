//! Server-Sent Events, and an export that can fail halfway.
//!
//! ```sh
//! cargo run --example sse
//! curl -N http://127.0.0.1:3000/events
//! curl -N http://127.0.0.1:3000/export.csv
//! ```
//!
//! `-N` matters: without it curl buffers, and every streaming endpoint
//! looks like a slow one.

use std::time::Duration;

use toxi::prelude::*;

/// A clock, one event a second, until the client leaves.
async fn events() -> Result<Response> {
    let (tx, body) = Body::channel();

    tokio::spawn(async move {
        let mut tick = 0u64;
        loop {
            tick += 1;
            let event = format!("id: {tick}\nevent: tick\ndata: {{\"tick\":{tick}}}\n\n");
            // An error here is the client having gone away. Nothing else
            // tells you that, and a producer that does not check it keeps
            // working for a reader that stopped reading.
            if tx.send(event).await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });

    Ok(Response::event_stream(body))
}

/// An export that streams rows and then hits a problem.
///
/// The rows already sent stay sent. What the client does not get is the
/// terminator, so it can tell this apart from a short export that finished.
async fn export() -> Result<Response> {
    let (tx, body) = Body::channel();

    tokio::spawn(async move {
        if tx.send("id,name\n").await.is_err() {
            return;
        }
        for id in 1..=3 {
            if tx.send(format!("{id},row {id}\n")).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        tx.abort(BodyError::new("the database connection dropped"))
            .await;
    });

    Ok(Response::stream("text/csv", body))
}

async fn index() -> Result<Response> {
    Ok(Response::html(
        r#"<!doctype html>
<meta charset="utf-8">
<title>toxi sse</title>
<pre id="log"></pre>
<script>
  const log = document.getElementById("log");
  const source = new EventSource("/events");
  source.addEventListener("tick", e => {
    log.textContent += e.data + "\n";
  });
  source.onerror = () => { log.textContent += "stream ended\n"; };
</script>
"#,
    ))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut router = Router::new();
    router.get("/", index);
    router.get("/events", events);
    router.get("/export.csv", export);

    Server::new(router).listen("127.0.0.1:3000").await
}
