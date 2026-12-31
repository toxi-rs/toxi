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

`socket.recv()` returns `None` when the connection ends. Until the first
`recv`, `socket.send()` writes right away. After that, sends are queued
and written when the next `recv` waits for input. Call `socket.flush()`
to write immediately, and `socket.close()` to send a close frame.

`on_upgrade` gives you the raw upgraded connection instead, for speaking a
protocol other than WebSocket.

## Keeping track of connections

`WebSocketManager` keeps track of open connections and rooms, so code
handling one request can send to sockets opened by others.

`WebSocketConnection::new` returns a connection and a `Subscription`.
Messages sent to the connection (by `send`, `broadcast` or
`send_to_user`) arrive on the subscription, and your socket task writes
them to the client.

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

Always call `remove_connection` when the socket closes. Otherwise the
connection stays registered and keeps receiving broadcasts.

Each connection buffers 100 messages (`DEFAULT_CHANNEL_CAPACITY`; change
it with `WebSocketConnection::with_capacity`). A client that falls further
behind loses the oldest messages, and `Subscription::recv` returns
`Received::Lagged { count }` so you can react, for example by sending a
fresh snapshot. `Subscription::missed()` is the running total.
`next_message()` skips the lag notice when losing messages is fine.

### The manager's methods

| Method | What it does |
|---|---|
| `add_connection(Arc<WebSocketConnection>)` | Register under the connection's `id` |
| `remove_connection(&str)` | Unregister and leave every room |
| `connection_count()` | How many are registered |
| `broadcast(Message)` | Send to every connection |
| `send_to_user(&str, Message)` | Send to every connection with that `user_id` |
| `room_manager()` | `Arc<RoomManager>` |

`broadcast` returns `WebSocketError::PartialSend { failed }` if some
connections were closed. `send_to_user` reaches every live connection
the user has, removes the ones whose subscription is gone (from the
manager and their rooms), and returns `WebSocketError::UserNotConnected`
when no live connection is left.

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

`join_room` creates the room if needed. `broadcast_to_room` takes the
manager as its last argument. A room nobody has joined gives
`WebSocketError::RoomNotFound`, and a room where some connections have
closed gives `WebSocketError::PartialSend { failed }` after the rest got
the message. `broadcast_to_room_report` returns the ids that failed, for
`manager.remove_connection`.

### Messages

`toxi::realtime::Message` is the registry's message type. It is different
from the socket frame type `toxi::ws::Message`. Sending one message to
many connections does not copy the payload.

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

`to_ws_message` converts to the frame type for writing, and
`Message::json` goes out as one text frame of JSON. `from_ws_frame` goes
the other way: every text frame is `Message::Text`, JSON or not, and
`decode_json::<T>()` decodes it.

## Server-Sent Events

SSE sends events one way, from server to browser, over plain HTTP.
`SseEvent` formats an event, and `Response::event_stream` sends a stream
of them.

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

`SseEvent::new(data)` sets the data, `event` names the event type the
browser listens for, `id` sets the event id, and `retry` tells the browser
how long to wait before reconnecting. `SseEvent::json` serializes any
`Serialize` value.

To send events, write them into a `Body::channel` and return
`Response::event_stream`. It sets the SSE headers, including one that
stops nginx from buffering the stream.

```rust,no_run
use toxi::prelude::*;
use toxi::realtime::SseEvent;

async fn events() -> Result<Response> {
    let (tx, body) = Body::channel();

    tokio::spawn(async move {
        for n in 0..5u32 {
            let event = SseEvent::new(format!("tick {n}")).event("tick").id(n.to_string());
            if tx.send(event.to_sse_string()).await.is_err() {
                break; // the client went away
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });

    Ok(Response::event_stream(body))
}
```

The browser side is `EventSource`:

```javascript
const es = new EventSource('/events');
es.addEventListener('tick', (e) => console.log(e.data));
es.onerror = () => es.close();
```

`SseConfig` and `SseStream` hold keep-alive and retry settings if you
drive a stream yourself.

## Pub/sub

`PubSub` is an in-process message bus with named channels. Any part of
your app can publish, and WebSocket or SSE handlers can subscribe.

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

`subscribe` creates the channel if needed. `publish` returns how many
subscribers got the event (`Ok(0)` if none). The event's channel must be
the one you publish to, or `publish` returns
`RealtimeError::ChannelMismatch` and sends nothing. Events are not stored
for later subscribers. A subscriber that falls behind gets
`RealtimeError::Lagged(n)`.

An `Event` carries a type, a channel, a JSON payload and a timestamp.
`Event::message`, `Event::notification` and `Event::update` are the three
shorthands; `Event::new(EventType::Custom(..), channel, data)` covers the
rest, and `to_json` serializes one for the wire.

All of this works within one process. If you run several servers, use
Redis or another broker to pass messages between them.
