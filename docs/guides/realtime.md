# Real-time

Toxi has three ways to push data to a browser: WebSockets, Server-Sent
Events, and an in-process pub/sub bus that either of them can read from.

WebSocket upgrades live in `toxi-core` and are always available.
`toxi-realtime` adds the connection registry, rooms, SSE and pub/sub.

```toml
[dependencies]
toxi = { version = "4", features = ["realtime", "ws"] }
tokio = { version = "1", features = ["full"] }
```

`realtime` brings in `toxi-realtime`. `ws` turns on frame handling in
`toxi-core`, which is what gives you `WebSocket` and
`WebSocketUpgrade::on_upgrade_socket`.

## A WebSocket endpoint

`WebSocketUpgrade` is an extractor. It succeeds when the request carries
`Upgrade: websocket` and a `Sec-WebSocket-Key`, and fails with a 400
otherwise. `on_upgrade_socket` answers `101 Switching Protocols`
immediately and spawns a task that runs your closure once the client has
finished the handshake.

```rust,no_run
use toxi::prelude::*;
use toxi::ws::Message;

async fn echo(ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade_socket(|mut socket, _extensions| async move {
        while let Some(Ok(msg)) = socket.recv().await {
            match msg {
                Message::Text(_) | Message::Binary(_) => {
                    if socket.send(msg).await.is_err() {
                        break;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut app = Application::new(Config::default());
    app.router_mut().get("/ws", echo);
    app.run().await
}
```

Authenticate before you upgrade. Once the handshake is through there is
no HTTP response left to send, so a rejection has to be a close frame.

`socket.recv()` returns `None` when the connection ends. `socket.send()`
queues a frame and the next `recv` writes it, so a client that pipelines
gets one write per batch instead of one per message. Call
`socket.flush()` if you need a frame out before the next read, and
`socket.close()` to send a close frame.

`on_upgrade` is the lower-level door: it hands you the raw
`hyper::upgrade::Upgraded` and the request extensions, and you bring your
own framing. Use it when you are speaking a protocol other than
WebSocket over the upgrade.

## Keeping track of connections

`WebSocketManager` is a registry. It holds one `WebSocketConnection` per
socket and a `RoomManager`, and it is how one request reaches a socket
opened by another.

A connection is a channel, not a socket. `WebSocketConnection::new`
returns the connection and a `Subscription`. Your writer task drains the
subscription and writes to the real socket; `send`, `broadcast` and
`send_to_user` only put messages into those channels.

```rust,no_run
use std::sync::Arc;
use toxi::prelude::*;
use toxi::realtime::{Message, Received, WebSocketConnection, WebSocketManager};

#[derive(Clone)]
struct AppState {
    ws: Arc<WebSocketManager>,
}

async fn chat(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    let manager = state.ws.clone();

    ws.on_upgrade_socket(move |mut socket, _extensions| async move {
        let (conn, mut sub) = WebSocketConnection::new(Some("user-42".to_string()));
        let conn = Arc::new(conn);
        let id = conn.id.clone();
        manager.add_connection(conn).await;
        manager.room_manager().join_room("general", id.clone()).await.ok();

        loop {
            tokio::select! {
                incoming = socket.recv() => match incoming {
                    Some(Ok(frame)) => {
                        if let toxi::ws::Message::Text(text) = frame {
                            let out = Message::text(text);
                            manager
                                .room_manager()
                                .broadcast_to_room("general", out, &manager)
                                .await
                                .ok();
                        }
                    }
                    _ => break,
                },
                outgoing = sub.recv() => match outgoing {
                    Ok(Received::Message(msg)) => {
                        let Ok(frame) = msg.to_ws_message() else { continue };
                        if socket.send(frame).await.is_err() {
                            break;
                        }
                    }
                    // The client is behind. Resynchronise rather than
                    // carry on as if nothing was dropped.
                    Ok(Received::Lagged { count }) => {
                        eprintln!("{count} messages dropped for {id}");
                    }
                    Err(_) => break,
                },
            }
        }

        manager.remove_connection(&id).await;
    })
}
```

Always call `remove_connection`. The manager holds an `Arc` to every
connection it was given, so an entry that is never removed keeps
`connection_count` climbing and keeps `broadcast` writing into a channel
nobody reads.

Each connection buffers `DEFAULT_CHANNEL_CAPACITY` messages, which is
100, or whatever `WebSocketConnection::with_capacity` was given. The
buffer is bounded on purpose: an unbounded one turns one slow client into
the server's memory problem.

A reader that falls further behind than that loses the oldest messages,
and `Subscription::recv` says so with `Received::Lagged { count }` before
handing over the next message it still has. Lag is a variant rather than
an error because the connection is fine and messages keep arriving. Do
something with it: resend a snapshot, or tell the client to reload.
`Subscription::missed()` is the running total, and `next_message()` is
the shorthand for the cases where losing messages is acceptable.

### The manager's methods

| Method | What it does |
|---|---|
| `add_connection(Arc<WebSocketConnection>)` | Register under the connection's `id` |
| `remove_connection(&str)` | Unregister and leave every room |
| `connection_count()` | How many are registered |
| `broadcast(Message)` | Send to every connection |
| `send_to_user(&str, Message)` | Send to every connection with that `user_id` |
| `room_manager()` | `Arc<RoomManager>` |

`broadcast` snapshots the connection list, releases the lock, then
sends, and returns `WebSocketError::PartialSend { failed }` if some
channels were closed. `send_to_user` returns
`WebSocketError::UserNotConnected` when nothing matches.

`WebSocketManager` is not `Clone`. Put it in an `Arc` and hand that to
the router with `with_state`.

### Rooms

`RoomManager` maps a room name to a set of connection ids.

```rust,no_run
use std::sync::Arc;
use toxi::realtime::{Message, WebSocketManager};

async fn room_demo(manager: Arc<WebSocketManager>, conn_id: String) -> toxi::realtime::websocket::Result<()> {
    let rooms = manager.room_manager();

    rooms.join_room("general", conn_id.clone()).await?;
    rooms.broadcast_to_room("general", Message::text("hello"), &manager).await?;

    let members: Vec<String> = rooms.get_room_members("general").await?;
    let count = rooms.room_member_count("general").await;
    let names: Vec<String> = rooms.list_rooms().await;

    rooms.leave_room("general", &conn_id).await?;
    Ok(())
}
```

`join_room` creates the room if it is not there yet. `broadcast_to_room`
takes the manager as its last argument, because the room only knows
connection ids and the manager is what turns an id into a channel. A
room that nobody has joined gives `WebSocketError::RoomNotFound`.

### Messages

`toxi::realtime::Message` is the registry's message type, and it is not
the same as the frame type `toxi::ws::Message`. Payloads sit behind an
`Arc`, so fanning one out to a thousand connections clones pointers.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::realtime::Message;

let text = Message::text("hello");
let data = Message::json(serde_json::json!({ "room": "general", "body": "hi" }));

let body: Option<&str> = text.as_text();
let frame = text.to_ws_message()?;
# Ok(())
# }
```

`to_ws_message` converts to the frame type for writing; `from_ws_message`
goes the other way and parses text that happens to be JSON into
`Message::Json`.

## Server-Sent Events

SSE is one-way and runs over plain HTTP, so there is no upgrade and no
extra feature flag beyond `realtime`. An `SseEvent` formats itself into
the wire format and you write those strings into a streaming body.

```rust,no_run
use toxi::prelude::*;
use toxi::realtime::SseEvent;

fn format_one() -> std::result::Result<(), serde_json::Error> {
    let tick = SseEvent::new("hello").event("tick").id("1").retry(3000);
    assert_eq!(
        tick.to_sse_string(),
        "id: 1\nevent: tick\nretry: 3000\ndata: hello\n\n"
    );

    let payload = SseEvent::json(&json!({ "n": 1 }))?;
    assert!(payload.to_sse_string().starts_with("data: "));
    Ok(())
}
```

`SseEvent::new(data)` carries the data line, `event` names the event type
the browser listens for, `id` sets `Last-Event-ID`, and `retry` tells the
browser how long to wait before reconnecting. `SseEvent::json` serializes
anything `Serialize` and fails only if serialization does.

There is no SSE response helper, so build the response yourself.
`Response::new` takes any `http::Response<Body>`, and `Body::new` wraps
a streaming body. This needs `bytes`, `http`, `http-body`,
`http-body-util`, `hyper` and `tokio-stream` in your own `Cargo.toml`.

```rust,no_run
use bytes::Bytes;
use http_body::Frame;
use http_body_util::StreamBody;
use tokio_stream::wrappers::ReceiverStream;
use toxi::prelude::*;
use toxi::realtime::SseEvent;
use toxi::types::Body;

async fn events() -> Result<Response> {
    let (tx, rx) = tokio::sync::mpsc::channel::<
        std::result::Result<Frame<Bytes>, hyper::Error>,
    >(16);

    tokio::spawn(async move {
        for n in 0..5u32 {
            let event = SseEvent::new(format!("tick {n}")).event("tick").id(n.to_string());
            let frame = Frame::data(Bytes::from(event.to_sse_string()));
            if tx.send(Ok(frame)).await.is_err() {
                break; // the client went away
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });

    let body = Body::new(StreamBody::new(ReceiverStream::new(rx)));
    let res = http::Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(body)
        .map_err(Error::internal)?;

    Ok(Response::new(res))
}
```

Check how your reverse proxy treats a long-lived response, and turn off
response buffering for the route.

The browser side is `EventSource`:

```javascript
const es = new EventSource('/events');
es.addEventListener('tick', (e) => console.log(e.data));
es.onerror = () => es.close();
```

`SseConfig` and `SseStream` hold the keep-alive interval and retry
defaults for a stream you drive yourself.

## Pub/sub

`PubSub` is an in-process broadcast bus keyed by channel name. It is the
piece that lets the rest of an application publish without knowing
whether anyone is listening over a WebSocket, over SSE, or at all.

```rust,no_run
use toxi::realtime::{Event, PubSub};

async fn demo() -> toxi::realtime::Result<()> {
    let bus = PubSub::new().with_capacity(256);

    let mut sub = bus.subscribe("orders").await;

    bus.publish("orders", Event::message("orders", serde_json::json!({ "id": 7 }))).await?;

    let event = sub.recv().await?;
    assert_eq!(event.channel, "orders");

    let open: Vec<String> = bus.channels().await;
    let listeners: Option<usize> = bus.subscriber_count("orders").await;
    Ok(())
}
```

`subscribe` creates the channel if it does not exist. `publish` returns
the number of subscribers that received the event, which is `Ok(0)` when
there are none: a broadcast channel delivers to whoever is listening at
the time and queues nothing for a later arrival. A subscriber that falls
behind the channel capacity gets `RealtimeError::Lagged(n)`.

An `Event` carries a type, a channel, a JSON payload and a timestamp.
`Event::message`, `Event::notification` and `Event::update` are the three
shorthands; `Event::new(EventType::Custom(..), channel, data)` covers the
rest, and `to_json` serializes one for the wire.

Everything here is one process. A subscriber on server A does not see a
publish on server B, and neither does `send_to_user`. Put Redis or
another broker in front if you run more than one.
