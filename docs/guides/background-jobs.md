# Background jobs

`toxi-queue` lets a request hand slow work, such as sending mail, resizing
an image or building a report, to a worker that runs it later. A job is a
struct that can be serialized and knows how to run. A queue stores it, and
a worker takes it out and runs it. Failed jobs are retried with backoff and
moved to a dead letter queue when they run out of attempts.

## Install

The queue is not a default feature, so turn it on. `queue` is the
in-memory backend; `queue-postgres` and `queue-redis` add the persistent
ones, each with its own driver:

```toml
[dependencies]
toxi = { version = "4", features = ["queue-postgres"] }
tokio = { version = "1", features = ["full"] }
async-trait = "0.1"
serde = { version = "1", features = ["derive"] }
```

`features = ["full"]` includes all three. Everything is under `toxi::queue`,
and `toxi::prelude::*` brings in `Queue` and `Job`, plus `PostgresBackend`
with `queue-postgres`.
`JobWrapper` is at `toxi::queue::job::JobWrapper`.

## Defining a job

```rust,no_run
use serde::{Deserialize, Serialize};
use toxi::queue::{Job, JobResult, QueueError};

#[derive(Serialize, Deserialize)]
struct SendWelcomeEmail {
    to: String,
}

#[async_trait::async_trait]
impl Job for SendWelcomeEmail {
    async fn perform(&self) -> JobResult {
        if self.to.is_empty() {
            return Err(QueueError::JobFailed("no recipient".to_string()));
        }
        println!("sending welcome mail to {}", self.to);
        Ok(())
    }

    fn name() -> &'static str {
        "send_welcome_email"
    }

    fn max_retries(&self) -> u32 {
        5
    }

    fn priority(&self) -> i32 {
        10
    }
}
```

| Method | Default | Meaning |
|---|---|---|
| `perform` | required | The work. Return `Err` to fail the job |
| `name()` | the Rust type path | Identifies the job type in the queue |
| `max_retries` | 3 | Total runs allowed, so `1` means no retry |
| `priority` | 0 | Higher runs first |
| `backoff(attempt)` | 60 s * 2^attempt | Wait before the next try |

Always set `name` to a fixed string. The default is the type path, which
changes if you move or rename the struct, and jobs already queued under the
old name would no longer match.

The struct's fields are the payload. Keep it small: store ids, not whole
records.

## Enqueueing

`JobWrapper::new(&job)` serializes the job. `Queue::enqueue` stores it and
returns its id.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use serde::{Deserialize, Serialize};
use toxi::queue::{job::JobWrapper, Job, JobResult, Queue};

#[derive(Serialize, Deserialize)]
struct SendWelcomeEmail {
    to: String,
}

#[async_trait::async_trait]
impl Job for SendWelcomeEmail {
    async fn perform(&self) -> JobResult {
        Ok(())
    }
    fn name() -> &'static str {
        "send_welcome_email"
    }
}

let queue = Queue::memory();

let wrapper = JobWrapper::new(&SendWelcomeEmail { to: "ada@example.com".to_string() })?;
let id: String = queue.enqueue(wrapper).await?;
println!("queued {id}");
# Ok(())
# }
```

### Delays

`with_delay` holds the job back until the delay has passed (in whole
seconds):

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use std::time::Duration;
use serde::{Deserialize, Serialize};
use toxi::queue::{job::JobWrapper, Job, JobResult, Queue};

#[derive(Serialize, Deserialize)]
struct ChargeCard {
    order_id: i64,
}

#[async_trait::async_trait]
impl Job for ChargeCard {
    async fn perform(&self) -> JobResult {
        Ok(())
    }
    fn name() -> &'static str {
        "charge_card"
    }
}

let queue = Queue::memory();
let wrapper = JobWrapper::new(&ChargeCard { order_id: 42 })?.with_delay(Duration::from_secs(300));
queue.enqueue(wrapper).await?;
# Ok(())
# }
```

### Recurring jobs

`with_cron` schedules the job on a cron expression. Each time a worker
completes it, the next run is queued.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use serde::{Deserialize, Serialize};
use toxi::queue::{job::JobWrapper, Job, JobResult, Queue};

#[derive(Serialize, Deserialize)]
struct DailyReport;

#[async_trait::async_trait]
impl Job for DailyReport {
    async fn perform(&self) -> JobResult {
        println!("building the daily report");
        Ok(())
    }
    fn name() -> &'static str {
        "daily_report"
    }
}

let queue = Queue::memory();
let wrapper = JobWrapper::new(&DailyReport)?.with_cron("0 0 9 * * *".to_string())?;
queue.enqueue(wrapper).await?;
# Ok(())
# }
```

The expression has six fields, starting with seconds: second, minute,
hour, day of month, month, day of week. Times are UTC.

| Expression | When |
|---|---|
| `0 0 9 * * *` | Every day at 09:00 |
| `0 */15 * * * *` | Every fifteen minutes |
| `0 0 0 * * 0` | Sundays at midnight |
| `0 0 12 1 * *` | The first of the month at noon |

An invalid expression returns `QueueError::InvalidCron`. If a run fails
for good and lands in the dead letter queue, the series stops.

## Running jobs

A `Worker` takes jobs off the queue and runs them. Register every job type
it should run:

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use std::sync::Arc;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use toxi::queue::{Job, JobResult, Queue, Worker};

#[derive(Serialize, Deserialize)]
struct SendWelcomeEmail {
    to: String,
}

#[async_trait::async_trait]
impl Job for SendWelcomeEmail {
    async fn perform(&self) -> JobResult {
        println!("sending welcome mail to {}", self.to);
        Ok(())
    }
    fn name() -> &'static str {
        "send_welcome_email"
    }
}

let queue = Arc::new(Queue::memory());

let handle = Worker::new(queue.clone())
    .register::<SendWelcomeEmail>()
    .worker_count(4)
    .poll_interval(Duration::from_secs(1))
    .spawn();

// On shutdown, let running jobs finish:
handle.shutdown().await;
# Ok(())
# }
```

| Method | Default | Meaning |
|---|---|---|
| `register::<J>()` | | Add a job type |
| `registry(r)` | | Use a `JobRegistry` shared between workers |
| `worker_count(n)` | 4 | Jobs run at once |
| `poll_interval(d)` | 1 s | Wait after finding the queue empty |
| `reclaim_after(d)` | on | Requeue jobs left running by a worker that died |
| `spawn()` | | Run in the background and return a `WorkerHandle` |
| `start()` | | Run until the process ends |

The worker retries failed jobs using each job's `backoff`, moves them to
the dead letter queue after `max_retries` runs, and queues the next run of
cron jobs. A job whose name is not registered fails with a message naming
it. A job that panics counts as a failure and does not stop the worker.

Set `reclaim_after` longer than your slowest job, or a job still running
may be handed to a second worker.

## Backends

| Backend | Survives a restart | Shared between instances | Good for |
|---|---|---|---|
| `MemoryBackend` | No | No | Tests and development |
| `PostgresBackend` (`queue-postgres`) | Yes | Yes | Production, if you have Postgres |
| `RedisBackend` (`queue-redis`) | Yes, if Redis persists | Yes | Production, if you have Redis |

All three support priorities, delays, retries and dead letters, and never
hand one job to two workers.

```rust,no_run
use std::sync::Arc;
use toxi::db::sqlx::PgPool;
use toxi::queue::{MemoryBackend, PostgresBackend, Queue, RedisBackend};

async fn build_queues(pool: PgPool) -> Result<(), Box<dyn std::error::Error>> {
    // In memory, the short way and the long way.
    let dev = Queue::memory();
    let same = Queue::new(Arc::new(MemoryBackend::new()));

    // PostgreSQL: a sqlx pool and a table name.
    let pg = Queue::new(Arc::new(PostgresBackend::new(pool, "jobs").await?));

    // Redis: a URL and a key.
    let redis = Queue::new(Arc::new(RedisBackend::new("redis://127.0.0.1/", "jobs")?));

    Ok(())
}
```

`PostgresBackend::new` creates its tables if they are missing, so there is
no migration to write. Use a fixed table name from your code, never user
input.

With the memory backend, the worker must run in the same process as the
code that enqueues. With Postgres or Redis, workers can run anywhere.

To write your own backend, implement `QueueBackend`; see the
`toxi-queue` docs.

## Dead letter queue

A job that fails its last attempt moves to the dead letter queue with its
error. Look at it and requeue jobs once the cause is fixed:

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use toxi::queue::Queue;

let queue = Queue::memory();

for job in queue.list_dead_letter().await? {
    println!("{} ({}) failed: {:?}", job.id, job.name, job.error);
    // Back on the queue with attempts at 0 and no error.
    queue.retry_from_dead_letter(&job.id).await?;
}
# Ok(())
# }
```

## Statistics

`get_stats` returns a `QueueStats`, which can be returned as JSON:

| Field | Counts |
|---|---|
| `total_enqueued` | jobs enqueued |
| `total_processed` | jobs completed |
| `total_failed` | failed runs |
| `total_retried` | retries |
| `total_reclaimed` | jobs requeued after a worker died |
| `pending_count` | jobs waiting |
| `running_count` | jobs running |
| `dead_letter_count` | jobs dead lettered |

The counters are kept in memory per process and start at zero.
`count_pending()` and `count_running()` ask the backend instead, so they
cover every process using a shared queue.

```rust,no_run
use std::sync::Arc;
use toxi::prelude::*;
use toxi::queue::Queue;

#[derive(Clone)]
struct AppState {
    queue: Arc<Queue>,
}

async fn queue_stats(State(state): State<AppState>) -> AnyResult<Response> {
    Ok(Response::json(state.queue.get_stats().await))
}

async fn dead_letters(State(state): State<AppState>) -> AnyResult<Response> {
    Ok(Response::json(state.queue.list_dead_letter().await?))
}
```

## A whole app

Enqueue from a handler, answer right away, and run a worker in the same
process:

```rust,no_run
use std::sync::Arc;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use toxi::prelude::*;
use toxi::queue::{job::JobWrapper, Job, JobResult, Queue, Worker};

#[derive(Serialize, Deserialize)]
struct ProcessImage {
    image_url: String,
    user_id: i64,
}

#[async_trait::async_trait]
impl Job for ProcessImage {
    async fn perform(&self) -> JobResult {
        println!("processing {} for user {}", self.image_url, self.user_id);
        Ok(())
    }
    fn name() -> &'static str {
        "process_image"
    }
}

#[derive(Clone)]
struct AppState {
    queue: Arc<Queue>,
}

async fn upload(State(state): State<AppState>) -> AnyResult<Response> {
    let job = JobWrapper::new(&ProcessImage {
        image_url: "https://example.com/cat.png".to_string(),
        user_id: 1,
    })?;
    let id = state.queue.enqueue(job).await?;
    Ok(Response::json_val(json!({ "status": "processing", "job": id })))
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::default();
    let queue = Arc::new(Queue::memory());

    let _worker = Worker::new(queue.clone())
        .register::<ProcessImage>()
        .poll_interval(Duration::from_secs(1))
        .spawn();

    let mut app = Application::new(config);
    app.router_mut().with_state(AppState { queue });
    app.router_mut().post("/upload", upload);
    app.run().await
}
```

`AnyResult<Response>` lets you use `?` on `QueueError` directly. For your
own status codes, give the handler its own error type with
`impl From<MyError> for toxi::Error`.

## Configuration

`toxi.toml` has a `[queue]` section, read into `config.queue`:

| Key | Default |
|---|---|
| `driver` | `"memory"` (or `"redis"`, `"postgres"`) |
| `redis_url` | empty |
| `workers` | number of CPUs |

Your `main` reads these to pick a backend and a worker count. The CLI uses
them too.

## CLI

```bash
toxi generate job SendWelcomeEmail   # src/jobs/send_welcome_email.rs
toxi queue work --workers 4
toxi queue list
toxi queue dlq
toxi queue clear
```

The `queue` commands open the queue configured in `[queue]` (Redis, or
Postgres using `[database] url`), with the queue named `jobs`. A memory
queue lives inside one process, so with `driver = "memory"` they report
that no shared queue is configured.

## Next

- [Database](database.md) for the Postgres pool.
- [Real-time](realtime.md) for reacting to events inside one process.
- [CLI](cli.md) for the generators.
