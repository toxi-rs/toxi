# Background jobs

`toxi-queue` lets a request hand slow work to something that runs later:
sending mail, resizing an image, building a report. A job is a struct
that serializes itself and knows how to run. A queue stores it. A worker
loop takes it back out and runs it.

## Install

The queue is not in the default feature set, so ask for it:

```toml
[dependencies]
toxi = { version = "4", features = ["queue"] }
tokio = { version = "1", features = ["full"] }
async-trait = "0.1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
chrono = "0.4"
```

`features = ["full"]` includes it too. `toxi::queue` is the whole crate,
and `toxi::prelude::*` brings in `Queue`, `Job` and `PostgresBackend`.
`JobWrapper` lives in the `job` module, so import it from
`toxi::queue::job::JobWrapper`.

You can also depend on the crate on its own with `toxi-queue = "4"`. All
three backends are always compiled.

## The parts

| Piece | Type | Role |
|---|---|---|
| A job | your struct, implementing `Job` | The work, plus retries and priority |
| A wrapper | `JobWrapper` | The job as JSON with its id, status, attempts and schedule |
| A backend | `MemoryBackend`, `PostgresBackend`, `RedisBackend` | Where waiting jobs are stored |
| A queue | `Queue` | What you call: enqueue, dequeue, complete, dead letters, stats |
| A worker | `Worker`, or a loop of your own | Takes jobs back out |
| Stats | `QueueStats`, `StatsTracker` | In-process counters |

The flow is `Queue::enqueue(JobWrapper)`, then something calls
`Queue::dequeue()`, runs the job, and finishes with `complete`, `retry`
or `move_to_dead_letter`.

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
| `perform` | required | The work. `JobResult` is `Result<(), QueueError>` |
| `name()` | `std::any::type_name::<Self>()` | Identifies the job type. No `&self`: a worker needs it before it has an instance |
| `max_retries` | 3 | Copied into the wrapper on creation |
| `priority` | 0 | Higher runs first |
| `backoff(attempt)` | 60 s * 2^attempt | Read it from your own loop |

Always override `name`. The default is the full Rust type path, such as
`my_app::jobs::SendWelcomeEmail`, which changes the day you move or
rename the struct, and jobs already stored under the old name stop
matching the dispatch. A short fixed string keeps them matching.

The trait requires `Serialize` and `Deserialize`, so the struct's fields
are the payload. Keep it small: store ids, not whole records.

`QueueError` has four variants: `SerializationError`, which `?` converts
for you, `JobFailed(String)` for your own failures, `QueueFull`, and
`BackendError(String)` for storage trouble.

## Enqueueing

`JobWrapper::new(&job)` serializes the job and fills in the bookkeeping.
`Queue::enqueue` stores it and returns the id.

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

| `JobWrapper` field | Type | Set by `new` |
|---|---|---|
| `id` | `String` | A fresh UUID v4 |
| `name` | `String` | `job.name()` |
| `payload` | `serde_json::Value` | The job as JSON |
| `status` | `JobStatus` | `Pending` |
| `attempts` | `u32` | 0 |
| `max_retries` | `u32` | `job.max_retries()` |
| `created_at` | `i64` | Unix seconds |
| `scheduled_at` | `Option<i64>` | `None` |
| `priority` | `i32` | `job.priority()` |
| `cron_schedule` | `Option<String>` | `None` |
| `last_run_at` | `Option<i64>` | `None` |
| `error` | `Option<String>` | `None` |

`JobStatus` is `Pending`, `Running`, `Completed`, `Failed`, `Retrying`
or `DeadLetter`. Backends set `Pending` on enqueue, `Running` on dequeue
and `DeadLetter` on the way to the dead letter queue. The rest are yours
to use.

### Delays

`with_delay` sets `scheduled_at` to now plus the delay, in whole
seconds. The memory and PostgreSQL backends hold the job back until it
is due.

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

### Priority

A higher `priority()` is dequeued first and equal priorities keep their
enqueue order. That holds on the memory backend and on PostgreSQL, which
orders by `priority DESC, created_at ASC`.

### Cron schedules

`with_cron` checks the expression, records it and computes the first
`scheduled_at` from it.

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

The `cron` crate parses the expression and it starts with a seconds
field:

```text
┌───────────── second (0-59)
│ ┌───────────── minute (0-59)
│ │ ┌───────────── hour (0-23)
│ │ │ ┌───────────── day of month (1-31)
│ │ │ │ ┌───────────── month (1-12)
│ │ │ │ │ ┌───────────── day of week (0-6)
│ │ │ │ │ │
* * * * * *
```

| Expression | When |
|---|---|
| `0 0 9 * * *` | Every day at 09:00 |
| `0 */15 * * * *` | Every fifteen minutes |
| `0 0 0 * * 0` | Sundays at midnight |
| `0 0 12 1 * *` | The first of the month at noon |

Times are UTC. An expression that does not parse leaves `scheduled_at`
as `None`, which makes the job due at once.

A cron job runs when its due time arrives. `JobWrapper::reschedule()`
computes the next run, sets the status back to `Pending`, resets
`attempts` and records `last_run_at`. Call it after the job succeeds and
enqueue the wrapper again; the loop below does exactly that.

## Backends

| | `MemoryBackend` | `PostgresBackend` | `RedisBackend` |
|---|---|---|---|
| Survives a restart | No | Yes | Yes, if Redis persists |
| Shared between instances | No | Yes | Yes |
| Priority order | Yes | Yes | First in, first out |
| Delayed and scheduled jobs | Yes | Yes | Dequeued as soon as asked for |
| Dead letter store | In memory | Table `<name>_dlq` | List `<key>_dlq` |
| Good for | Tests and development | Production with a Postgres already there | Plain FIFO queues |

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

`Queue::new` takes an `Arc<dyn QueueBackend>`, and `Queue` is
`Send + Sync`, so wrap it in an `Arc` and share it.

`MemoryBackend` keeps two heaps behind a mutex: ready jobs ordered by
priority with FIFO ties, and scheduled jobs ordered by due time.
Enqueue and dequeue are both O(log n), and a delayed job becomes visible
on the first `dequeue` after its time passes.

`PostgresBackend::new` runs `CREATE TABLE IF NOT EXISTS` for the queue
table and its `_dlq` companion, so there is no migration to write.
Dequeue is one atomic
`UPDATE ... WHERE id = (SELECT ... FOR UPDATE SKIP LOCKED LIMIT 1) RETURNING payload`,
so several workers and several app instances can pull from it at once
without colliding. The table name goes into the SQL text, so pass a
fixed identifier from your own code and never one from a request.

`RedisBackend` is a list: `LPUSH` to enqueue and `RPOP` to dequeue.

Your own backend is an `async_trait` impl:

```rust,no_run
use std::time::Duration;

use async_trait::async_trait;
use toxi::queue::{job::JobWrapper, Failure, QueueBackend, Result};

struct NullBackend;

#[async_trait]
impl QueueBackend for NullBackend {
    async fn enqueue(&self, job: JobWrapper) -> Result<()> {
        Ok(())
    }
    async fn dequeue(&self) -> Result<Option<JobWrapper>> {
        Ok(None)
    }
    async fn complete(&self, job_id: &str) -> Result<()> {
        Ok(())
    }
    async fn fail(&self, job_id: &str, error: String) -> Result<Failure> {
        Ok(Failure::Unknown)
    }
    async fn retry(&self, job: JobWrapper) -> Result<()> {
        Ok(())
    }
    async fn move_to_dead_letter(&self, job: JobWrapper) -> Result<()> {
        Ok(())
    }
    async fn list_dead_letter(&self) -> Result<Vec<JobWrapper>> {
        Ok(Vec::new())
    }
    async fn retry_from_dead_letter(&self, job_id: &str) -> Result<()> {
        Ok(())
    }
    async fn reclaim(&self, older_than: Duration) -> Result<u64> {
        Ok(0)
    }
    async fn clear(&self) -> Result<()> {
        Ok(())
    }
}
```

## Running jobs

A stored job is JSON and a name. Getting from the name back to a typed
job is a `match` you write, because only your crate knows which names
map to which structs. That match plus a poll loop is the worker.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
use std::sync::Arc;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use toxi::queue::{job::JobWrapper, Job, JobResult, JobStatus, Queue, QueueError};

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

/// One arm per job type. Add a line here when you add a job.
async fn dispatch(wrapper: &JobWrapper) -> JobResult {
    match wrapper.name.as_str() {
        "send_welcome_email" => {
            let job: SendWelcomeEmail = serde_json::from_value(wrapper.payload.clone())?;
            job.perform().await
        }
        "charge_card" => {
            let job: ChargeCard = serde_json::from_value(wrapper.payload.clone())?;
            job.perform().await
        }
        other => Err(QueueError::JobFailed(format!("unknown job type `{other}`"))),
    }
}

async fn run_worker(queue: Arc<Queue>, poll: Duration) {
    loop {
        let mut wrapper = match queue.dequeue().await {
            Ok(Some(w)) => w,
            Ok(None) => {
                tokio::time::sleep(poll).await;
                continue;
            }
            Err(e) => {
                log::warn!("dequeue failed: {e}");
                tokio::time::sleep(poll).await;
                continue;
            }
        };

        match dispatch(&wrapper).await {
            Ok(()) => {
                queue.complete(&wrapper.id).await.ok();
                if wrapper.cron_schedule.is_some() {
                    wrapper.reschedule();
                    queue.enqueue(wrapper).await.ok();
                }
            }
            Err(e) => {
                wrapper.error = Some(e.to_string());
                wrapper.status = JobStatus::Failed;
                if wrapper.should_retry() {
                    let wait = wrapper.calculate_backoff();
                    wrapper.scheduled_at =
                        Some(chrono::Utc::now().timestamp() + wait.as_secs() as i64);
                    queue.retry(wrapper).await.ok();
                } else {
                    queue.move_to_dead_letter(wrapper).await.ok();
                }
            }
        }
    }
}

let queue = Arc::new(Queue::memory());
for _ in 0..4 {
    tokio::spawn(run_worker(queue.clone(), Duration::from_secs(1)));
}
# Ok(())
# }
```

Spawn the loops from `main` before the server starts, so they share its
process. With the memory backend they have to: the queue lives in the
same process as the code that enqueues.

### How the retry arm behaves

On the memory backend `dequeue` raises `attempts` and sets the status to
`Running`. `should_retry()` is true when the status is `Failed` and
`attempts < max_retries`, so `max_retries() == 3` means at most three
runs in total, not one plus three.

`calculate_backoff()` is 60 s * 2^attempts, so 120 s after the first
failed run and 240 s after the second. Setting `scheduled_at` before
`queue.retry(wrapper)` is what makes the backend hold the job until
then. To use a job's own `Job::backoff(attempt)` instead, call it on the
deserialized job inside the match arm.

`attempts` on PostgreSQL lives in the table column, and the wrapper you
get back from `dequeue` is decoded from the stored payload. Redis
dequeues in list order and does not look at `scheduled_at`. On either
one, keep the attempt count inside the job's own payload and decide
there when to stop.

### The built-in Worker

`Worker` is the polling pool itself: it spawns `worker_count` tasks,
each dequeuing in a loop, pausing briefly over the job, and calling
`queue.complete`. It is the quick way to drain a queue in a smoke test.

```rust,no_run
use std::sync::Arc;
use std::time::Duration;
use toxi::queue::{Queue, Worker};

let queue = Arc::new(Queue::memory());

tokio::spawn(async move {
    Worker::new(queue)
        .worker_count(4)
        .poll_interval(Duration::from_secs(1))
        .start()
        .await;
});
```

| Method | Default | Description |
|---|---|---|
| `Worker::new(Arc<Queue>)` | | Build the pool |
| `worker_count(n)` | 4 | Polling tasks |
| `poll_interval(d)` | 1 s | Sleep when the queue is empty |
| `start()` | | Spawn the tasks and wait on them. Never returns. |

For jobs with a `perform` to call, retries, dead letters and cron
rescheduling, run the loop from the previous section.

## Dead letter queue

A job that has used up its retries goes to the dead letter queue, where
it waits for a human.

```rust,no_run
# async fn demo() -> toxi::AnyResult<()> {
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
let wrapper = JobWrapper::new(&ChargeCard { order_id: 42 })?;

// Your worker loop parks a job like this.
queue.move_to_dead_letter(wrapper).await?;

for job in queue.list_dead_letter().await? {
    println!("{} ({}) failed: {:?}", job.id, job.name, job.error);
}

let first = queue.list_dead_letter().await?;
if let Some(job) = first.first() {
    // Back on the queue with attempts at 0 and no error.
    queue.retry_from_dead_letter(&job.id).await?;
}
# Ok(())
# }
```

`move_to_dead_letter` parks the jobs you hand it. An id that is not in
the dead letter store is a no-op.

## Statistics

`get_stats` returns a `QueueStats` snapshot.

| Field | Counts |
|---|---|
| `total_enqueued` | Calls to `enqueue` |
| `total_processed` | Calls to `complete` |
| `total_failed` | Calls to `fail` |
| `total_retried` | Calls to `retry` |
| `pending_count` | Enqueued minus dequeued |
| `running_count` | Dequeued minus completed or failed |
| `dead_letter_count` | Calls to `move_to_dead_letter` |

The counters live in the `Queue` object in memory. They start at zero
with the process, are not shared between processes, and `clear` resets
them. `QueueStats` derives `Serialize`, so a route can hand it straight
back:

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

`StatsTracker` is the type behind the counters, with `increment_*`,
`mark_running`, `get_stats` and `reset`. `Queue::get_stats` is normally
all you need.

## Enqueueing from a handler

Keep the queue in your state and answer as soon as the job is stored.

```rust,no_run
use std::sync::Arc;
use serde::{Deserialize, Serialize};
use toxi::prelude::*;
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

#[derive(Clone)]
struct AppState {
    queue: Arc<Queue>,
}

async fn register(State(state): State<AppState>) -> AnyResult<Response> {
    // ... create the user ...

    let job = JobWrapper::new(&SendWelcomeEmail { to: "ada@example.com".to_string() })?;
    let id = state.queue.enqueue(job).await?;

    Ok(Response::json_val(json!({ "status": "queued", "job": id })))
}

let mut app = Application::new(Config::default());
app.router_mut().with_state(AppState { queue: Arc::new(Queue::memory()) });
app.router_mut().post("/register", register);
```

`AnyResult<Response>` is the easy shape: `?` works on `QueueError` with
no `From` impl anywhere. For a status chosen per case, give the handler
its own error type and write `impl From<MyError> for toxi::Error`.

## A whole app

```rust,no_run
use std::sync::Arc;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use toxi::prelude::*;
use toxi::queue::{job::JobWrapper, Job, JobResult, JobStatus, Queue, QueueError};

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
    fn max_retries(&self) -> u32 {
        3
    }
}

async fn dispatch(wrapper: &JobWrapper) -> JobResult {
    match wrapper.name.as_str() {
        "process_image" => {
            let job: ProcessImage = serde_json::from_value(wrapper.payload.clone())?;
            job.perform().await
        }
        other => Err(QueueError::JobFailed(format!("unknown job type `{other}`"))),
    }
}

async fn run_worker(queue: Arc<Queue>, poll: Duration) {
    loop {
        let mut wrapper = match queue.dequeue().await {
            Ok(Some(w)) => w,
            _ => {
                tokio::time::sleep(poll).await;
                continue;
            }
        };

        match dispatch(&wrapper).await {
            Ok(()) => {
                queue.complete(&wrapper.id).await.ok();
            }
            Err(e) => {
                wrapper.error = Some(e.to_string());
                wrapper.status = JobStatus::Failed;
                if wrapper.should_retry() {
                    queue.retry(wrapper).await.ok();
                } else {
                    queue.move_to_dead_letter(wrapper).await.ok();
                }
            }
        }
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
    state.queue.enqueue(job).await?;
    Ok(Response::json_val(json!({ "status": "processing" })))
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::default();
    let queue = Arc::new(Queue::memory());

    for _ in 0..4 {
        tokio::spawn(run_worker(queue.clone(), Duration::from_secs(1)));
    }

    let mut app = Application::new(config);
    app.router_mut().with_state(AppState { queue });
    app.router_mut().post("/upload", upload);
    app.run().await
}
```

## Configuration

`toxi.toml` has a `[queue]` section, read into `config.queue`:

| Key | Default | Type |
|---|---|---|
| `driver` | `"memory"` | string |
| `redis_url` | empty | string |
| `workers` | number of CPUs | `usize` |

These are data for your own `main` to read: pick the backend from
`config.queue.driver` and pass `config.queue.workers` to the loop
spawner above.

## CLI

```bash
toxi generate job SendWelcomeEmail   # src/jobs/send_welcome_email.rs
toxi generate event UserRegistered   # src/events/user_registered.rs
toxi queue work --workers 4
toxi queue list
toxi queue dlq
toxi queue clear
```

`toxi generate job` writes a serde struct with an async `handle` method
and registers the module in `src/jobs/mod.rs`. Add the `impl Job for
...` block, which is where `name`, `max_retries` and `priority` go.

The four `queue` commands each work on a queue inside the CLI process.
To look at the queue your app is using, give the app an admin route that
calls `get_stats` and `list_dead_letter`, as above.

## Next

- [Database](database.md), for the Postgres pool the Postgres backend
  takes.
- [Real-time](realtime.md), for reacting to something inside one
  process instead of storing a job.
- [CLI](cli.md), for the generators.
