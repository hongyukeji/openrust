# Queues

## Generating job classes {#generating-job-classes}

When a `Queueable` job, event, or workflow carries a model from a named connection other than its default, the payload stores the connection and the primary key. The worker reloads each model from its source connection. Models from the default connection are stored as primary keys. Model lists preserve order and duplicate entries and skip missing rows.

Declare a typed job with `#[openrust::queue::job]` on an inherent implementation of an input deriving `Queueable`. Await `dispatch()` to enqueue and receive a `JobId`, or `dispatch_sync()` to run through the synchronous queue. The async handler can receive `Inject<T>`, `Section<T>` and `&Attempt`. The attribute supports `name`, `queue`, `tries`, `max_errors`, `backoff`, `timeout`, `retry_for` and `fail_when_missing_models`.

Use `debounce_for` to delay dispatches and retain the latest job for each debounce ID. Define `debounce_id(&self)` to distinguish records and `max_wait` to limit the waiting window. An explicit dispatch delay takes precedence. Synchronous jobs bypass debounce. The waiting window resets when the handler starts, so middleware that releases the job before entering the handler preserves the window.

If enqueueing returns an error, the producer attempts to restore the previous job UUID and wait window while it still owns the debounce record. The cache and queue do not share a transaction. A connection can fail after a write succeeds, so handlers should deduplicate by business key.

`max_wait` uses the application clock starting at the first dispatch and supports subsecond durations such as `500.milliseconds()`. The first dispatch at or after the deadline skips the debounce delay. An older job starting its handler or failing to dispatch cannot clear a newer job's record. Custom cache drivers must support `compare_and_swap` with a zero TTL for conditional deletion. Producers and Workers in separate processes must share a cache.

The worker skips a debounced job only when the cache identifies a different job by a valid UUID. By default, a cache read error logs a warning and lets a regular job run. Search synchronization propagates cache service errors for the queue to retry.

If a default Redis replica might return stale IDs, migrate the database cache tables and set both `QUEUE_DEBOUNCE_STORE=database` and `QUEUE_DEBOUNCE_FAIL_CLOSED=true` on all producers and workers. The named store holds both the debounce UUID and wait window. The built-in database store reads from the writer. Leaving the store unset selects the default cache. Drain existing jobs before switching: keys are not migrated, and expiration or flushing the selected store still removes records.

Set `QUEUE_DEBOUNCE_FAIL_CLOSED=true` on all workers if the queue may recover before the cache and ownership must be known. Regular and isolated workers treat missing, invalid or unreadable debounce IDs as exceptions without entering the handler or advancing the chain. Retries consume attempts. If the key expired or was lost permanently, reconcile the latest job against business records before retrying failed jobs. This option cannot detect a stale but valid UUID returned by a replica.

Strict producers mark a dispatch as pending until the queue accepts it. Other producers and workers for that key wait briefly and report an error after about two seconds without confirmation. Upgrade all workers before producers. After a crash, pause dispatches for the key and reconcile the latest job against authoritative business records and the queue. Call `openrust::queue::recover_debounce_owner(&job, id).await?` to restore a missing ID or confirm the same pending job. An already matching ID also returns `true`. On `false`, recheck ownership rather than overwriting another job. Recovery neither dispatches jobs nor recreates a lost wait window.

At startup the queue provider checks the default connection, database queue and batch table names, and the failed-job table when using `database-uuids`. Use `table` or `schema.table`. Job names must be unique among jobs, and callback names among callbacks. Resolve conflicts with `#[queue::job(name = "reports.export")]` or `#[queue::callback(name = "reports.finished")]`.

To check a typed configuration before startup, pass `&openrust::config::queue::Queue` to `openrust::queue::validate`. The default must appear in `connections`, even for `sync`. An application with no queue configuration still uses `sync`. Use `booted` to update queue settings or register a custom driver. After the hooks run, the application checks the final settings and driver registrations without opening connections. If a custom driver is registered as `database`, its factory receives the configured `table` value. Invalid settings stop HTTP, Artisan and Worker startup.

Typed job dispatch resolves the connection and queue before registering an after-commit callback. An unknown connection fails at dispatch time. Inside a transaction, you receive a job ID immediately. The worker and queue fake only see the job after the outermost transaction commits. Rolling back to a savepoint discards jobs registered after that savepoint. `queue::dispatch_sync` runs immediately, and writes on the same database connection participate in the transaction.

On each run the scheduler borrows the registered job, encodes its input and selects the destination. The job does not need to implement `Clone`. Changing the default connection affects the next run. A pending dispatch keeps the application and destination selected for that run.

Use `queue::bulk((first, second)).on_connection("database").on_queue("emails").await?` to dispatch independent jobs and get their IDs in input order. Without `on_queue`, each job keeps its own queue. A bulk dispatch accepts a single job, a tuple or an iterator of jobs, but not a batch. It creates no batch record. Dispatch waits for transaction commit and is skipped on rollback. A failure can leave earlier jobs queued, even within the same group. Check which jobs were accepted before retrying.

For database and Redis queues, awaiting a typed job dispatch or `queue::bulk` inside a transaction captures the current public and hidden log context. Changes made later in the transaction do not reach those jobs. Hidden fields travel with the job, so keep credentials out of them.

Use `queue::chain((first, second)).then(more).await?` to dispatch a typed chain. Each job may be supplied individually, in a tuple, or as an iterator of jobs of the same type. The chain supports `on_connection`, `on_queue` and `delay` for the initial job. A debounced successor registers its waiting window when the previous job succeeds. A superseded job stops its chain.

In application tests, hold `let fake = queue::fake();` while dispatching typed jobs. Use `assert_pushed::<Job>()`, `assert_pushed_where::<Job>(...)`, `assert_pushed_times::<Job>(count)` and `assert_chained::<(First, Second)>()` to check the recorded jobs and their routing. The fake preserves model snapshots from dispatch time, records transaction-bound dispatches after commit, and restores the previous fake or real queue when dropped. Use `only::<Job>()` and `except::<Job>()` to select which job types it records.

Import `openrust::testing::RunsJobs` to run a single job attempt with `app.job(job).attempt(2).await`. Assert its result with `assert_succeeded`, `assert_released_after`, `assert_deleted` or `assert_failed`. Use `in_batch()` to inspect batch additions and cancellation, and `chain()` to inspect chain edits. The test restores models and runs middleware, without dispatching the resulting jobs or invoking the failure hook. Use `app.callback(callback).then().await?`, `catch(error)` or `finally()` to run a callback against a test batch with configurable job counts and cancellation state.

When a required model is missing and `fail_when_missing_models` is enabled, use `assert_failed_with::<queue::MissingModels>()` instead of checking for `QueueError`. Downcast `error()` to inspect `model()` and `keys()`. Otherwise, use `assert_deleted()`.

Typed job restoration now reports `QueueError::MissingModels` with the model name and keys. Keep handling `MissingModel(String)` for legacy jobs and unregistered models returned by child processes.

A malformed model list or invalid byte key fails decoding before any model query. The error identifies the field and the worker does not retry the payload.

If a handler calls `release`, `delete`, or `fail` more than once and returns `Ok(())`, the last request wins. For example, `fail` followed by `delete` results in deletion.

A batch in a chain appears as `batch` in `names()` and assertion diagnostics. Read it with `batch(index)`; `get::<J>(index)` returns `None` for a batch.

When `assert_chained` fails, the diagnostic lists recorded chains for the expected first job, using job names without payload data.

With `queue::fake()`, `find_batch(id)` counts every job in a chain. After `cancel_batch(id)`, fetch the batch again to read the cancellation time. Previously returned snapshots do not change.

Batch counters and `processed_jobs()` now use `u64` instead of `u32`. Isolated callbacks accept the full range. Persisted counts must still fit the signed 32-bit database columns.

Batch JSON uses snake_case: read `total_jobs`, `pending_jobs`, `failed_jobs`, `processed_jobs`, `created_at`, `cancelled_at` and `finished_at`. An unnamed batch has `name: null`. Internal `options` are omitted. `progress()` returns a `u8` percentage.

`app.job()` uses the default connection name without resolving its delivery driver. The attempt uses the job's declared queue or `default`, regardless of the connection's queue setting.

`chain()` and `added_to_batch()` show what the attempt requested, even if it released itself or returned an error. These assertions do not prove dispatch. The worker does not commit those additions on release or failure.

Within a handler, call `Attempt::prepend_to_chain` or `Attempt::append_to_chain` with a single typed job, tuple or iterable. Prepending preserves the order of the supplied jobs. Added steps join the chain only when the attempt succeeds or explicitly deletes itself. Encoding failures permanently fail the attempt.

For typed batches, the worker records member completion before acknowledging the reservation, including added chain members and the successor before dispatching it. When the worker exits after this transaction commits, a later reservation acknowledges the already settled member or resumes successor dispatch without running the completed handler again.

Register terminal failure callbacks with `queue::chain(first).catch(callback).await?`. Use `#[openrust::queue::callback]` on an input deriving `Queueable` with an async `catch(self, error: &openrust::Error)` method, or on an async function that takes owned captured arguments and the error reference. The worker restores model fields from the database when the callback runs. Missing models skip the callback by default.

Create a typed batch with `queue::batch([first, second]).name("Import").then(callback).await?`. Awaiting returns a `BatchId`. Use `queue::find_batch(id).await?` to read its persisted progress. A batch supports typed `then`, `catch` and `finally` callbacks. Dispatch inside a database transaction waits until commit.

`QueueFake` records batches independently of its job-type selection. Use `assert_batched`, `assert_batch_count`, and `assert_nothing_batched` to inspect them. `PushedBatch` exposes the jobs, chained steps, routing, and callbacks. `JobList::batch` inspects a nested batch and `Pushed::chain_catch` exposes the chain failure callbacks. `CallbackList::get::<C>(index)` decodes a recorded callback using its dispatch-time model snapshot. While the fake is active, `queue::find_batch` and `queue::cancel_batch` operate on its recorded batches.

A typed batch may contain independent jobs and chains. Use `queue::batch((first, queue::chain((second, third))))` to run the first job independently while the other two run in sequence. A chain inside a batch has no initial delay.

A batch can also be a step in a chain. Use `queue::chain(first).then(queue::batch([second, third])).then(last)`. The chain continues after the batch completes. A chain that starts with a batch returns `ChainDispatched::Batch(id)` and rejects an initial delay.

A batch nested as a step of a chain within a parent batch counts as one member of the parent. Its member remains pending until the nested batch finishes.

The terminal member records pending callbacks and the next batch continuation in its settlement transaction. A later reservation resumes the remaining callbacks and continuation. Each callback is acknowledged after it returns, so a callback interrupted before acknowledgement may run again. Make any external side effects idempotent.

If the nested batch is cancelled by a failed member, the parent batch settles that child step as failed after the nested members finish, preserving the error message for the parent failure callback.

A failed member cancels its batch and stops the outer chain unless the batch allows failures. The outer chain failure callback receives the original job error. A manually cancelled batch stops the remaining chain when its members settle.

From a running job, use `Attempt::batch_id` to read its batch ID and `Attempt::add_to_batch` to add typed jobs or chains on successful completion. Additions from a released attempt are discarded. `Attempt::cancel_batch` requests cancellation when the attempt ends, including a released attempt.

Define a synchronous `middleware(&self)` method to select middleware from the restored job data. Return a `Middleware`, a tuple, an optional middleware, or a `MiddlewareGroup`. The first middleware wraps subsequent middleware and the handler through `Next::run().await`. Use `#[openrust::queue::middleware]` on an async function returning `openrust::Result<()>`. Services, configuration sections and `&Attempt` go before `Next`; owned constructor parameters go after it.

Artisan creates job modules under `app/jobs`. A queued job carries serializable data and registers a handler for the worker. A `--sync` job executes directly when its `dispatch` future is awaited. Use `--test` for a matching feature test and `--force` to overwrite existing files.

```sh
./artisan make:job SendReport --test
./artisan make:job LocalReport --sync
```

Declare the generated modules in the application. Call `register_jobs` from a service provider's `boot` method. The example runs the local report before dispatching the queued report.

```rust
use crate::app::jobs::{local_report::LocalReport, send_report::SendReport};
use openrust::queue::{DispatchResult, QueueResult};

fn register_jobs() -> QueueResult<()> {
    SendReport::register()
}

async fn dispatch_reports() -> QueueResult<DispatchResult> {
    LocalReport.dispatch().await?;
    SendReport.dispatch().await
}
```

Generate a batchable job with `--batched`. If you also pass `--sync`, Artisan selects the batchable queue template.

```sh
./artisan make:job BatchReport --batched --test
```

Declare the module and call `BatchReport::register()` in your provider’s `boot` method. The generated handler skips cancelled batches and receives the optional batch ID in `handle`.

```rust
use crate::app::jobs::batch_report::BatchReport;
use openrust::{bus::Batch, queue::QueueResult, support::facades::Bus};

async fn dispatch_batch() -> QueueResult<Batch> {
    Bus::batch([BatchReport.payload()?, BatchReport.payload()?])
        .name("monthly reports")
        .on_queue("reports")
        .dispatch()
        .await
}
```

## Creating and dispatching jobs

Register a stable job name with `QueueManager::register` or `Queue::register` during application boot. A `JobHandler` reads the JSON data from `Payload` and receives the connection, queue and attempt in `JobContext`. Use `Queue::dispatch` to send the payload to a configured connection.

```rust
use openrust::{
    queue::{DispatchOptions, DispatchResult, Payload, QueueResult},
    support::facades::Queue,
};

async fn dispatch_email(user_id: u64, connection: &str) -> QueueResult<DispatchResult> {
    let payload = Payload::new("emails.send", serde_json::json!({ "user_id": user_id }))?;
    let options = DispatchOptions {
        connection: Some(connection.into()),
        ..Default::default()
    };
    Queue::dispatch(payload, options, None).await
}
```

Import `openrust::time::ToSpan` and call `DispatchOptions::default().delay(5.minutes())` for a relative queue delay. The same method accepts a `Timestamp` or `ZonedDateTime` for an absolute deadline. Database queues store the relative delay using their database clock and preserve the absolute timestamp.

### Queued model relationships {#queued-model-relationships}

Use `ModelIdentifier::capture` for one model or `ModelCollectionIdentifier::capture` for a collection. Declare the model type in the job’s Serde fields and store the identifiers in `Payload`. The JSON stores typed keys, the database connection name and loaded relation paths. Call `restore` inside the registered handler. The model query uses the write connection, bypasses global scopes, and then loads missing named relations. Declare those paths with `Model::named_relations`. Previous relationship filters are not preserved.

`without_relations` omits captured paths. Model defaults still apply. A missing single model returns `DatabaseError::ModelNotFound`. A collection skips missing rows and preserves payload order and duplicate keys. The handler decides how to handle a missing single model.

The model type comes from the compiled handler’s Rust type. This keeps the existing JSON job format and avoids resolving a class name from the payload.

```rust
use openrust::{
    database::eloquent::{Collection, Model, ModelCollectionIdentifier},
    queue::{Payload, QueueError, QueueResult},
};

pub fn report_payload<M: Model>(models: &Collection<M>) -> QueueResult<Payload> {
    let ids = ModelCollectionIdentifier::capture(models).map_err(execution)?;
    Payload::new("reports.generate", ids)
}

pub async fn restore_report_models<M: Model>(
    payload: &Payload,
) -> QueueResult<Collection<M>> {
    let ids: ModelCollectionIdentifier<M> = serde_json::from_value(payload.data().clone())
        .map_err(|_| QueueError::InvalidPayload)?;
    ids.restore().await.map_err(execution)
}

fn execution(source: openrust::database::DatabaseError) -> QueueError {
    QueueError::execution(source)
}
```

Use `QueueError::execution(error)` for job failures and `QueueError::backend(error)` for backend failures. Both preserve the original source object without requiring it to implement Clone or serialization. Cloning a QueueError shares that source; directly constructed source fields take `Arc<dyn Error + Send + Sync>`. The queue payload format is unchanged.

#### Missing models {#ignoring-missing-models}

Call `ModelIdentifier::restore_for_job().await?` when the model is required by a queued job. A missing model normally fails the job immediately. Call `Payload::delete_when_missing_models()` when dispatching to acknowledge it quietly instead. The worker releases a unique lock in either case. Quiet acknowledgement records success for the affected batch member and stops that member’s chain. Other database errors keep their normal handling.

```rust
use openrust::{
    database::eloquent::{Model, ModelIdentifier},
    queue::{Payload, QueueError, QueueResult},
};

pub fn make_job<M: Model>(id: ModelIdentifier<M>) -> QueueResult<Payload> {
    Ok(Payload::new("reports.generate", id)?.delete_when_missing_models())
}

pub async fn restore_job_model<M: Model>(payload: &Payload) -> QueueResult<M> {
    let id: ModelIdentifier<M> = serde_json::from_value(payload.data().clone())
        .map_err(|_| QueueError::InvalidPayload)?;
    id.restore_for_job().await
}
```

#### Custom pivot models {#queued-custom-pivots}

Declare the allowed relationship definitions in the custom model’s `Model::queueable_pivots` method. Return `relation.queueable_pivot()` for each relationship that hydrates this model, using the same table, keys and timestamp settings. Capture and restore it using the regular model identifier APIs. The payload uses the primary key when present. Otherwise, it stores both endpoint keys and, for polymorphic pivots, the type discriminator. The worker matches the definition against the compiled model before querying. The restored pivot retains its table and relationship keys for writes.

A pivot collection must come from a single relationship definition. Its restoration returns matching database rows, with repeated identifiers and missing rows omitted. Captured relation paths are not replayed for pivot collections.

```rust
use openrust::database::eloquent::{Model, QueueablePivot, relations::BelongsToMany};

pub fn queueable_membership<U: Model, R: Model>() -> QueueablePivot {
    BelongsToMany::<U, R>::new("role_user", "user_id", "role_id", "id", "id")
        .queueable_pivot()
}
```

## Bus dispatch {#bus-dispatch}

Use `Bus::dispatch(payload, options, transaction)` or `dispatch_to_queue` for a registered queue job. `dispatch_sync` selects the sync queue and keeps its middleware and events. `dispatch_now` calls the registered handler in the current process through the application’s `pipe_through` pipeline. `bulk` accepts payload and options pairs, returns results in order, and stops on the first error. Use `Bus::map` to register handlers and `has_command_handler` or `get_command_handler` to look them up.

Await `Bus::dispatch_after_response(payload, options)` within an HTTP request to register sync execution during termination. Use `without_dispatching_after_responses` during application setup to execute inline instead. Durable workers resolve compiled handlers from the registered name and decode the JSON payload.

## Unique jobs {#unique-jobs}

Use `#[queue::job(unique)]` to suppress duplicate jobs of the same type, or `#[queue::job(unique_for = 1.hours())]` to limit how long the lock lasts. Define `fn unique_id(&self) -> u32` to distinguish records. The method can return any type implementing `Display`. Choose one uniqueness option and omit `debounce_for`. `dispatch_sync()` bypasses uniqueness. Each `queue::fake()` tracks duplicates independently.

Low-level handlers can return a policy from `JobHandler::unique_job(&self, payload: &Payload) -> Option<UniqueJob>`. `id` identifies a job within its registered name. Set `via` to a shared cache store such as `redis` when producers and workers run in separate processes. `for_seconds` sets an optional lock lease. A competing dispatch returns `DispatchResult::Duplicate`.

The default policy keeps the lock through retries and releases it on completion or terminal failure. Set `until_processing: true` to release it immediately before the handler runs. Unique dispatch within an active transaction acquires the lock after commit and rejects an explicit `after_commit: false`. Batch jobs use their batch delivery rules.

## Connections and reservations

The skeleton uses `QUEUE_CONNECTION=database` by default. Run `./artisan migrate` to create `jobs`. `sync` executes immediately and returns the handler's result. `database` and `redis` enqueue jobs. A connection can override its default queue and `retry_after`. Use `Delay::For` for a duration or `Delay::Until` for an absolute time.

Redis rounds positive delays and reservation deadlines up to the next millisecond when needed. A zero delay makes a job available immediately.

The default `jobs` table has a `(queue, id)` index for ordered reservation. On PostgreSQL, each worker skips jobs locked by other workers and reserves the earliest available unlocked job in one statement.

A stored connection exposes `pop`, `delete` and `release` through the queue and job contracts. An expired reservation can be claimed again. Its previous handle cannot confirm or release the new reservation. Redis `block_for` is measured in seconds. `null` returns immediately, and `0` waits for a job.

Set `DB_QUEUE_FAILED_CONNECTION` and `DB_QUEUE_FAILED_TABLE` to store failed jobs separately. The defaults are the application database and `failed_jobs`. For a shorter Redis wait, serialize `openrust::config::queue::RedisQueue::new().block_for(std::time::Duration::from_millis(250))` as a `ConnectionConfig::Redis` connection. Integer `block_for` values still represent seconds.

### Registering a custom driver {#custom-queue-drivers}

For asynchronous setup, register a factory in `with_services` using `app.queue().extend("reports", |container, definition| async move { ... })`. Return a concrete implementation of `openrust::contracts::queue::Queue`. The application checks driver registration after the boot hooks. The first queue operation initializes the connection in an isolated scope. Concurrent operations share a successful initialization. If the factory fails, the next operation can try again.

Use `Queue::connection_async(Some("reports")).await?` before checking `clearable()` or calling `into_any()` on an asynchronous driver. It waits for initialization and returns the actual driver. `Queue::connection` can return a lazy handle without connecting.

Build a connection with `ConnectionConfig::custom("reports").queue("exports").settings(options)`. Add it to `openrust::config::queue::Queue` and call `services.queue().configure(config)` before resolving connections in each application and Worker. Register a factory with `Queue::extend_typed` or `services.queue().extend`. Use `definition.name()` for the connection name, `definition.config()` for the typed configuration and `definition.settings::<ReportOptions>()?` to borrow the original object. For configuration caching use `json_settings(options)?` and `definition.json_settings::<ReportOptions>()?`. The raw JSON is available via `definition.raw_config()`. Driver names ignore ASCII case; connection names are case-sensitive.

In a service provider, register a connector with `Queue::extend("custom", connector)?`, then set a named connection's `driver` to `custom` in `config/queue.rs`. The connector receives the application container, the connection name and the full connection configuration. Return an `Arc<dyn openrust::contracts::queue::Queue>` whose connection name and default queue match the configuration.

Connections are cached per application. Concurrent first resolution may construct more than one candidate, so factories must tolerate retries. Custom queue drivers support dispatch and reservation. Batches use the built-in database, Redis, Beanstalkd, or SQS drivers.

For consecutive jobs on the same connection and queue, `queue::bulk` emits `JobQueueing` for each job before handing the group to the driver. The default `bulk` calls `push` in order and stops at the first error. An intent event alone does not prove that a job was stored.

The database and Redis drivers emit `JobQueued` after a successful write, with the transport ID. A failing listener at this point is logged and does not trigger a retry or failover. A database write in an open transaction can still roll back.

## Additional queue connections {#additional-queue-connections}

The `null` connection discards jobs. The `deferred` connection executes after a successful HTTP response or Artisan command in the same process. The `background` connection uses that lifecycle to invoke a separate Artisan process. These connections hold no durable reservations and do not wait for a dispatch delay. The originating process returns after launch. The background process can finish after the originating process exits. Deferred and background dispatch require an active HTTP or Artisan lifecycle and accept unique jobs. A skipped lifecycle or failed launch releases the lock. A detached worker releases its lock after the handler finishes. Set a finite `for_seconds` to recover the lock if the process dies before cleanup. A successful worker attempt can also schedule lifecycle jobs. Deploy compatible handler names and JSON fields across producers and workers. PHP serialized objects and closures are a separate wire format.

The `deferred` and `background` connections capture public and hidden Context when their lifecycle callback runs. Updates made after dispatch are included. Dispatch after commit first waits for the transaction to commit. A rollback or an unsuccessful lifecycle skips Context capture and execution. Persistent connections take their Context snapshot at dispatch.

On Windows, a background job receives its payload through stdin. A caller capturing the originating process’s stdout or stderr can read EOF after it exits while the background job continues.

Configure `failover.connections` in priority order. Publication tries the next connection on error and emits `QueueFailedOver` when a connection begins failing. The failover connection reads and reserves from its first connection. Run separate workers for durable fallback connections. An ambiguous storage error after a successful write can lead to duplicate execution. Keep handlers idempotent.

### Beanstalkd {#beanstalkd}

Set `QUEUE_CONNECTION=beanstalkd` and configure `BEANSTALKD_QUEUE_HOST`, `BEANSTALKD_QUEUE_PORT` (default 11300), `BEANSTALKD_QUEUE` and `BEANSTALKD_QUEUE_RETRY_AFTER`. Run `./artisan queue:work beanstalkd --queue=default`. A queue maps to a tube. The server manages delayed jobs and reservation expiry. Keep the worker timeout below the reservation lifetime. Use the connection’s `block_for` setting to allow blocking reservations.

Reservation settlement uses the TCP session that owns the job. Chain handoff publishes the successor and acknowledges the current job in two operations. A crash between those operations can duplicate a successor. The Beanstalkd driver in the reference version also leaves `queue:clear` unavailable.

Across queue connections, the source worker dispatches the successor directly using its connection, queue, and delay settings, then acknowledges the current job. Publication and source acknowledgment can fail independently. Keep job handlers idempotent.

### Amazon SQS {#amazon-sqs}

Use `openrust::config::queue::Queue::from_env(env)?` to build typed settings. Add a named connection with `queue.add_connection("exports", SqsQueue::new().queue("exports"))` before calling `queue.into_value()?`. `AWS_ENDPOINT_URL_SQS` takes precedence over `SQS_ENDPOINT`. For hosted queues, the current `MANAGED_CLOUD_QUEUES_CONFIG` supplies the queue list, endpoint and credentials. Cached settings do not replace those fields.

Set `QUEUE_CONNECTION=sqs`, `SQS_PREFIX`, `SQS_QUEUE` and `AWS_DEFAULT_REGION`. You may provide a complete queue URL. `SQS_SUFFIX` applies to names and precedes the `.fifo` extension. Use the AWS credential chain or configure the access key, secret and optional session token. `SQS_ENDPOINT` selects a custom service endpoint. Run `./artisan queue:work sqs` after provisioning the queue.

For FIFO, use `Payload::on_group` and `with_deduplication_id` to set stable keys. An empty deduplication ID uses the queue’s content-based setting. Per-message delay applies to standard queues. SQS visibility controls redelivery. Keep the worker timeout below the configured visibility period.

For a typed job, use `queue::dispatch(job).on_group("orders").deduplication_id("order-42").await?`. The deduplication ID applies only to SQS FIFO queues.

SQS standard queues round message timers up to whole seconds. For a delay longer than 15 minutes, the worker republishes the message in intervals of up to 900 seconds and keeps the original due time. FIFO queues reject positive per-message delays.

Register a named callback with `QueueManager::register_deduplicator` and select it on a payload using `with_deduplicator`. SQS FIFO passes the serialized job and resolved queue URL to the callback. Return a stable ID, or return `None` to select content-based deduplication. Register the callback under the same name in every process that can enqueue the job, including workers that publish a chain successor.

Set `SQS_OVERFLOW_ENABLED=true` to store serialized payloads of 1 MiB or more in a cache and send a pointer through SQS. Select the same shared cache on producers and workers with `SQS_OVERFLOW_STORE`. Set `SQS_OVERFLOW_ALWAYS=true` to use pointers for smaller jobs too. Releasing a job keeps its payload. A successful acknowledgement removes it by default. Set `SQS_OVERFLOW_DELETE_AFTER_PROCESSING=false` to retain it.

`SQS_OVERFLOW_TTL_SECONDS` is optional. Set it long enough to cover delivery delays, retries and redrive. Expiration can reclaim unused payloads after ambiguous sends or FIFO deduplication. `SQS_OVERFLOW_FLUSH_ON_CLEAR=true` clears the entire selected cache after purging a queue. Use that setting only with a cache dedicated to that queue, such as a dedicated Redis database.

## Dispatching with database transactions

Pass the active transaction as the last argument of `Queue::dispatch`. A connection with `after_commit` enabled dispatches only after the outer commit. Set `DispatchOptions.after_commit` to override the connection setting. Rolling back discards deferred dispatch. With immediate dispatch, a database queue on the same connection writes within the transaction, and a sync handler can access it via `JobContext::transaction`.

Use `after_commit()` and `before_commit()` on `DispatchOptions` or a `Payload` to select when a job is dispatched. Explicit dispatch options take precedence over the payload. For a chain, pass the transaction to `PendingChain::dispatch_in_transaction`. The head job can override the chain setting.

### Transactional outbox {#transactional-outbox}

For an audited replay of a `stage_once` message, migrate `outbox::ReplayTable` alongside `outbox::ReceiptTable`. After checking downstream state, call `outbox.replay_once(key, data, request_id, actor, reason).await?` outside business transactions. It checks the original route and content, commits the audit row and relay job together, and keeps the original message UUID. Reuse the same globally unique request ID and audit fields after an uncertain result. `Staged::Existing` adds no job. A new request ID requests another delivery; the consumer inbox still suppresses duplicate effects. Actor and reason are stored as plain text.

To retry ambiguous commits, register the `openrust::queue::outbox::ReceiptTable` migration on the source database. Call `route.stage_once(&mut tx, "tenant:1:order:43:created", &data).await?` before business writes. Perform those writes only for `Staged::New(id)` and commit both together. Roll back on failure. `Staged::Existing(id)` returns the original ID. Keys are global within the receipt table. Include the tenant, resource and event identity in at most 1024 bytes. Reusing a key with a different route or JSON value returns `QueueError::OutboxKeyConflict`.

After a lost commit response, `route.receipt(key, &data).await?` checks the writer on a separate session. A receipt confirms the source commit, not downstream processing. If absent, the original transaction might still be running. Retry `stage_once` with the same key. Retain receipts throughout the retry window. `route.backlog().await?` reports pending, delayed and reserved counts and the oldest pending timestamp for the entire relay queue.

To survive a process exit between commit and dispatch, use the database queue as an outbox. Register the same route at startup in the producer and relay: `let route = openrust::queue::outbox::Outbox::register(&openrust::queue::QueueFacade::manager()?, "database", "relay", "redis", "orders", "order.created")?;`. Call `let id = route.stage(&mut tx, data).await?;` in the business transaction, persist the ID alongside the business key and roll back on error. The source queue must use the same database connection and a `jobs` table. It writes inside the transaction even with `after_commit` enabled. If commit is uncertain, check the business key on the writer before staging again. Each call creates a new ID.

Run `./artisan queue:work database --queue=relay` to forward messages and `./artisan queue:work redis --queue=orders` to run the registered `order.created` handler. The relay allows 12 attempts. Use `queue:failed` and `queue:retry` for failures. Drain old jobs before changing routes. Redelivery preserves the downstream UUID and may produce duplicates. Register the `openrust::queue::outbox::InboxTable` migration on the consumer. Call `openrust::queue::outbox::claim(&mut tx, "orders", payload).await?` in the same transaction as the business write and write only if it returns `true`. Consumer names allow lowercase ASCII letters, digits and `._:-` up to 128 bytes. Keep receipts throughout the replay window. External effects still require their own idempotency keys.

## Running the queue worker

Use `./artisan queue:work database --stop-when-empty` to process pending jobs and exit. `--once` attempts one job. Use `--tries`, `--backoff` and `--timeout` to configure the worker. A job can override these values in `JobOptions`. Use `retry_for(20.minutes())` to replace the attempt-count limit with a retry window measured from dispatch. A release or retry scheduled beyond that window fails the job. Import `openrust::time::ToSpan` to configure a native time span with `JobOptions::default().timeout(3.seconds()).backoff([5.minutes(), 10.minutes()])`. On SIGTERM, the worker stops taking new jobs and finishes the current attempt.

With a frozen application clock, `queue::fake()` records the time left until an absolute dispatch deadline. Past deadlines produce zero delay. Relative delays keep their original duration.

Dispatch and worker retry checks use the application clock. `retry_for` measures time from dispatch, while `JobOptions::retry_until` sets an absolute deadline. If you set both, the earlier deadline applies. When backoff, an explicit release, or a rate limiter would delay the next attempt until or beyond that deadline, the worker fails the job immediately. For a failed attempt, the failure handler receives the original error.

### Queue workers and deployment {#queue-workers-and-deployment}

Run the restart command during deployment. A worker finishes its current job and exits successfully. A process supervisor can then start the updated worker. The command and workers need to share the application’s cache store. Use a database, Redis, or shared file cache. An array cache is local to each process.

```sh
./artisan queue:restart
```

#### Listening with a fresh worker process {#listening-with-a-fresh-worker-process}

Use `queue:listen` when each attempt should boot a fresh application. The listener starts a new `queue:work --once` child for each poll and forwards its output.

```sh
./artisan queue:listen database --queue=default --timeout=60
```

Use `--sleep` for empty polls and `--rest` between children. `--timeout` limits a child process. Set it to zero for no process deadline. On shutdown, the listener requests that its current child stop and reaps it before returning.

#### Selecting jobs for a named worker {#selecting-jobs-for-a-named-worker}

Register a reservation callback from an application service provider. The callback receives the worker’s pop operation and the comma-separated queue selection. Set `--name` on `queue:work` or `queue:listen` to select it.

```rust
use std::sync::Arc;
use openrust::{queue::QueueResult, support::facades::Queue};

fn register_priority_worker() -> QueueResult<()> {
    Queue::pop_using("priority", Some(Arc::new(|pop, _queues| {
        Box::pin(async move { pop.pop_now(Some("critical")).await })
    })))
}
```

```sh
./artisan queue:work database --name=priority --once
```

Returning `None` marks the poll as empty. The callback controls queue selection, including whether to check paused queues. Call `Queue::pop_using("priority", None)` to restore the default strategy for that name.

#### Workers during maintenance {#workers-during-maintenance}

A worker waits without reserving jobs while the application is in maintenance mode. `queue:listen` applies the same check in each child. Use `--force` to process jobs during maintenance.

```sh
./artisan queue:work database --once --force
```

### Worker status and exit reasons {#worker-status-and-exit-reasons}

A worker writes job progress and pause or resume notices while it runs. Use `--json` to emit one JSON record per line. Normal output is suppressed by `--quiet` or `--silent`.

```sh
./artisan queue:work --json --stop-when-empty
```

A graceful stop writes a `stopped` record with the reason, exit code, and number of processed jobs. The supported reasons are `empty`, `empty_for`, `max_jobs`, `max_time`, `memory`, `timed_out`, `lost_connection`, `interrupted`, and `restart_signal`. A one-shot worker outputs job records and skips the stop summary. Applications can listen for `WorkerStopping` to observe the graceful stop.

Timestamps use `queue.output_timezone` if configured, then `app.timezone` or UTC. Memory usage is currently reported as `null`.

#### Worker lifecycle events {#worker-lifecycle-events}

A daemon dispatches `WorkerStarting` when it starts, `Looping` before each polling iteration, and `WorkerIdle` when a poll finds no available job. It dispatches `WorkerStopping` when it exits gracefully. These events carry the connection, queue selection, and worker options.

A synchronous `Looping` listener can return `Some(ListenerResponse::Value(Box::new(false)))` to skip the current poll. The worker waits before trying again and continues to honor its stopping limits. A skipped poll does not dispatch `WorkerIdle`. The dispatcher uses the first listener response, so use `None` to allow later listeners to decide.

With an empty queue, this daemon dispatches the startup, loop, idle, and stopping events. `--once` skips these daemon events.

```sh
./artisan queue:work --json --stop-when-empty
```

#### Registering worker callbacks {#registering-worker-callbacks}

Register queue callbacks in an application service provider. `Queue::before`, `after`, `exception_occurred`, and `failing` listen to processing, processed, exception, and terminal failure events. `starting`, `looping`, and `stopping` listen to daemon lifecycle events.

```rust
use openrust::{queue::QueueResult, support::facades::Queue};

fn register_queue_callbacks() -> QueueResult<()> {
    Queue::failing(|event| {
        Box::pin(async move {
            eprintln!("{} failed: {}", event.job.id, event.exception);
            Ok(None)
        })
    })
}
```

Callbacks receive the typed event and use the application event dispatcher. A `looping` callback may return `Some(ListenerResponse::Value(Box::new(false)))` to skip polling that iteration. Return `Ok(None)` to let subsequent callbacks run. Use `Queue::when_job_runs_longer_than` with a `Duration` to observe attempts that exceeded the threshold. The callback receives the job snapshot and elapsed time.

#### Synchronous job events {#synchronous-job-events}

The `sync` driver emits `JobProcessing`, `JobProcessed`, and `JobAttempted` within the dispatch call. The duration in the last two events is the measured handler time in milliseconds. The event snapshot uses the `sync` queue label and an empty driver job ID. Use the payload UUID to identify the job.

```rust
use openrust::{queue::QueueResult, support::facades::Queue};

fn register_sync_observer() -> QueueResult<()> {
    Queue::after(|event| {
        Box::pin(async move {
            if event.job.queue == "sync" {
                eprintln!("{}: {} ms", event.job.payload.uuid(), event.duration);
            }
            Ok(None)
        })
    })
}
```

On failure, the driver emits `JobExceptionOccurred`, runs the failure callback, and emits `JobFailed` and `JobAttempted` in that order. If a processing listener rejects the attempt, the handler is skipped and `JobAttempted` has no duration. The attempt event retains the original error even when the failure callback returns its own error.

#### Job reservation events {#job-reservation-events}

Listen for `JobPopping` to observe a worker poll. It includes the connection and requested queues. `JobPopped` fires after a successful reservation and before the worker runs the job. The event carries a read-only snapshot with the driver job ID, queue, attempt number, and payload.

A `JobPopping` listener error stops the command before it reserves a job. A `JobPopped` listener error is reported through the application exception handler. The worker leaves the reservation intact and the driver can retry the job after `retry_after` expires.

With an empty queue, this command dispatches `JobPopping` and exits. `JobPopped` requires an available job.

```sh
./artisan queue:work --json --once
```

#### Job attempt events {#job-attempt-events}

Listen for `JobProcessing` before the job runs and `JobProcessed` after it returns successfully. If the job explicitly releases itself, `JobReleased` follows `JobProcessed`. A failed attempt emits `JobExceptionOccurred`, followed by `JobReleasedAfterException` if the worker schedules a retry. A permanent failure emits `JobFailed` after recording the failure and removing the reservation.

`JobAttempted` follows the other events for the attempt. It exposes `successful()`, an optional exception message, and the elapsed milliseconds if execution began. Events carry a read-only job snapshot. A `JobProcessing` listener error follows the normal retry policy. The worker reports errors from the other listeners through the application's exception handler and preserves the queue operation's result.

When the worker schedules a retry, it logs the error without reporting it again to the exception handler. It still reports database and Redis disconnects, even if a custom detector lets the worker continue.

`JobTimedOut` includes the configured timeout. OpenRust cancels the async job future and applies the worker retry policy, including `fail_on_timeout`.

When a timeout ends a job permanently, its typed `failed` callback and the direct chain’s `catch` callback can use `error.downcast_ref::<queue::JobTimedOut>()` and call `after()` to read the effective time limit. This error is distinct from the `queue::events::JobTimedOut` event.

Typed batch and nested chain `catch` callbacks also receive `queue::JobTimedOut` when the failure was a timeout. Pending callback and continuation records preserve the time limit so another worker can recover the error after a restart.

With a job waiting on the default queue, run one attempt and print its status.

```sh
./artisan queue:work --json --once --tries=2
```

#### Resting between jobs and stopping after inactivity {#worker-rest-and-idle-timeout}

Use `--rest` to wait between job attempts. Use `--stop-when-empty-for` to stop after the queue is empty and the worker has gone the specified number of seconds without processing a job. The idle timer starts when the worker starts and resets when it finishes each job.

```sh
./artisan queue:work --json --rest=1 --stop-when-empty-for=2
```

This worker reports `empty_for` when the idle limit is met. A value of zero disables the idle limit. `--stop-when-empty` still exits as soon as no job is available. With an idle limit, a Redis blocking reservation waits at most for the remaining idle window.

#### Limiting worker memory {#worker-memory-limit}

`queue:work` defaults to a 128 MiB limit. The daemon checks the process's resident memory after a work or polling cycle. At or above the limit it exits with code `12` and reason `memory`. The current job finishes and pending jobs stay in the queue. In JSON output, `memory` reports MiB when the platform provides a reading.

Use a positive `QUEUE_WORKER_MEMORY_LIMIT` in MiB as the baseline for percentage limits. A limit of zero or a negative value disables the memory check. One-shot workers skip the limit check.

```sh
./artisan queue:work --json --memory=128 --stop-when-empty
QUEUE_WORKER_MEMORY_LIMIT=256 ./artisan queue:work --json --memory=50% --stop-when-empty
```

#### Recovering from lost connections {#worker-lost-connection}

If a daemon loses a database or Redis connection while reserving or processing a job, it reports the error and stops with reason `lost_connection` and exit code `0`. A process supervisor can start a fresh worker. A reservation that could not be acknowledged remains subject to the driver's retry window.

Set `QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false` to keep the worker running after a recognized disconnect. A failed reservation is polled again after a one-second delay. Job failures still follow the configured retry and failure policy. An application can replace detection by binding the `openrust::contracts::database::LostConnectionDetector` contract in its service provider.

```sh
QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false ./artisan queue:work --json --stop-when-empty
```

#### Maximum job exceptions {#max-exceptions}

Set `JobOptions::max_exceptions` to fail a job after a fixed number of unhandled exceptions or timeouts, independently of its attempt limit. Voluntary releases and middleware releases that handle the error do not consume this budget.

```rust
use openrust::queue::JobOptions;

let options = JobOptions {
    max_tries: Some(0),
    max_exceptions: Some(3),
    ..JobOptions::default()
};
```

The worker counts exceptions by job UUID in the application's default cache. The counter expires one day after the first exception. Use a shared cache for independent workers to see the same count. Omit the option to use the usual attempt and timeout rules.

##### Counting worker crashes {#counting-worker-crashes}

Enable `count_crashes_as_exceptions` on a job with `max_exceptions` to include unfinished attempts in the same budget. The worker records a marker in the shared cache. When the driver redelivers the job after its reservation expires, a remaining marker counts as one exception. If that reaches the limit, the worker records failure before invoking the handler again.

```rust
use openrust::queue::JobOptions;

let options = JobOptions {
    max_tries: Some(0),
    max_exceptions: Some(3),
    count_crashes_as_exceptions: true,
    ..JobOptions::default()
};
```

Successful execution, an ordinary exception, a voluntary release, and a handled timeout clear their markers. Markers expire after one day. Independent workers must use the same cache store and namespace.

On Windows, a force-terminated Worker leaves the marker for the next Worker. After the reservation expires, that Worker counts the unfinished attempt under the same job UUID. For a SQLite queue with the file cache, keep the database and cache directory shared by the Worker processes.

On Windows ARM64, crash recovery has also been verified with a MySQL queue and file cache, and with a Redis queue and Redis cache.

#### Stopping retries by exception {#stopping-retries-by-exception}

Register a rule in the application's `with_exceptions` callback when a queued job should fail immediately for a specific error. `dont_retry` matches the error type or one of its sources. `dont_retry_when` evaluates a predicate against the exception.

```rust
use std::{io, num::ParseIntError};
use openrust::foundation::configuration::Exceptions;

fn configure_exceptions(exceptions: &mut Exceptions) {
    exceptions
        .dont_retry::<ParseIntError>()
        .dont_retry_when(|exception| {
            exception.downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == io::ErrorKind::InvalidData)
        });
}
```

A matching error enters the usual failed-job flow and is still eligible for reporting. An unmatched error follows the ordinary retry rules. For isolated execution, the policy runs where the original typed error is available and the parent Worker settles the reservation.

#### Job expirations and timeouts {#job-expirations-and-timeouts}

`queue:work --timeout` defaults to 60 seconds. A job can override it. Set the timeout below the queue connection's `retry_after` so another worker can pick up the reservation after the timed-out worker has stopped.

When the asynchronous attempt times out, the daemon cancels the attempt, dispatches `JobTimedOut`, and exits with code `1` and reason `timed_out`. If the attempt limit is reached or `fail_on_timeout` is enabled, it records the failure. Otherwise the driver can reserve the job again after its current lease expires.

Set `QUEUE_WORKER_TIMED_OUT_EXIT_CODE` to choose an exit code from 0 through 255. Set `QUEUE_WORKER_KILL_ON_TIMEOUT=false` to keep the daemon running and use the regular retry policy. One-shot workers already exit after one attempt and continue to use that policy. Tokio timeouts require the job future to yield during execution.

```sh
QUEUE_WORKER_TIMED_OUT_EXIT_CODE=124 ./artisan queue:work --json --timeout=60 --stop-when-empty
```

##### Hard deadlines for blocking jobs {#hard-job-timeouts}

The Rust worker keeps large attempt, chain, and batch futures on the heap before entering their execution scopes. This bounds the polling state carried through the Worker stack, including Windows Debug builds. Job callbacks and failure settlement keep their existing order.

Set `JobOptions::hard_timeout` for a job that can block an executor thread. Artisan isolates the job in a Unix process group or a Windows Job Object. The worker retains the reservation and applies the effective job timeout to the executor, including its startup. At the deadline it terminates the process tree and waits for the executor before dispatching `JobTimedOut` and settling failure or retry.

`JobContext::job_id()` returns the driver’s record ID for a reserved job. The isolated handler and its failure callback receive the same ID for that attempt. Synchronous handlers without a reservation receive `None`. Use `Attempt::id()` for the ID assigned at dispatch.

When a job calls `attempt.delete()` and returns successfully, the worker reports `WorkResult::Deleted` and Artisan prints `deleted` in the JSON `status` field. The chain and batch still advance as on success. Add a `Deleted` branch to exhaustive matches on `WorkResult`.

A superseded job returns `WorkResult::Debounced` (`debounced` in Artisan JSON), including in an isolated process. A missing model returns `WorkResult::MissingModels` (`missing_models`) only when the job permits discarding it. Neither result advances the chain. Jobs configured with `fail_when_missing_models` still fail.

The Worker does not retry a typed job whose payload cannot be decoded. Temporary query failures while restoring models still follow the retry policy. When a required model is missing, the chain's failure callbacks run even though the job cannot be restored for its own `failed` hook.

After an exception, a worker that schedules another attempt using backoff returns `WorkResult::Retrying`. It logs a warning instead of reporting that attempt as a terminal failure. Artisan JSON keeps `status: "released_after_exception"` and adds `retrying: true`. An explicit release returns `WorkResult::Released` with `retrying: false`.

Mail, SMS and notifications share `openrust::queue::Placement`. Call `placement.resolve(app.container(), connection, queue)` to resolve the connection and queue independently. Explicit values override sender defaults, which override queue configuration. Resolution does not consume the delay.

Use `queue::delivery::settle(attempt, result)` in a delivery job to fail immediately on permanent HTTP rejections and return temporary errors for retry. `delivery::refused` accepts `openrust::Error`; use `delivery::refused_source` for standard Rust errors.

For `queue:work --json`, change filters for explicit releases from `status: "success"` to `status: "released"`. The `result` remains `released`. A pending member skipped because its batch was cancelled reports `deleted`.

When a job returns `rate_limit::TooManyAttempts` and retries are allowed, the worker releases it for `retry_after()` instead of applying the job’s backoff. This does not consume the exception budget. If the wait reaches the retry deadline or the job explicitly requests failure, the original rate-limit error goes to the failure handler.

When a workflow has already recorded its run as failed, the worker shows a failed advance and removes the job without retrying, adding a `failed_jobs` entry or invoking the job’s failure hook. The chain stops and the batch counts a failure. Errors that prevent the workflow from recording its result still follow the queue’s failure policy.

If the queue delivers a scheduled workflow advance early, the worker checks the stored wake time before acquiring a lease. A matching timer is scheduled again without running a step. Early deliveries for ended runs or replaced timers are discarded.

For a scheduled advance, the built-in stores check the wake time while acquiring the lease. A stale timer returns `Claim::Superseded` without changing the run. Both workflow tables (runs and steps) need an integer `wake_nanos` column alongside `wake_at` to distinguish deadlines within a second. Set it to zero for existing whole-second timestamps. Custom stores should override `Store::claim_for` to make the check and the claim atomic; the default checks before calling `claim`.

The runs table also needs an integer `lease_nanos` column with a default of `0`. Workers use it with `leased_until` to check the exact lease deadline during acquisition and recovery, independently of the workflow clock.

Custom stores must issue a fresh token on every successful claim. You can use `openrust::workflow::store::Lease::generate()`. If you prune a run and reuse its ID, a worker holding the old token must still be unable to record steps, renew the lease or finish the new run.

Use `workflow::DatabaseStore` for the database-backed store. Application startup already calls `workflow::routes` to register signed resume URLs. Only call it for a router you build independently, and propagate registration errors with `?`.

Register custom workflow store factories with `registrar.workflow().extend(...)` before any store is resolved. Driver names are case-insensitive. The last registration for a driver wins, including overrides of `memory` or `database`. Startup validates the configuration without creating stores. Once resolution starts, registrations cannot replace the configuration or factories.

Use `workflow::Manager::of(&container).store()?` to obtain a default store handle synchronously. The first asynchronous operation initializes the driver. Within one application, the handle and `StoreManager::store(Some(name)).await?` share the driver for that name. Failed initialization can be retried.

Match resume tokens exactly. If ownership changes between lookup and locking, the database store returns `Resumed::NotFound` instead of forwarding the value to the new run. Use a distinct token per run for delayed callbacks: a new delivery started after token reuse targets the current owner. Avoid tokens that differ only in case or trailing spaces when your database collation ignores those differences.

Workflow names, attribute names and values match exactly, including case and trailing spaces. Conflicting values for the same attribute are rejected. The database and memory stores recheck filters under lock before cancellation. Use `openrust::workflow::cancel(id).matching(filter).await?` with an `openrust::workflow::store::Filter` to cancel one run conditionally. This ignores `limit`. Custom stores default to a read followed by cancellation. Override `Store::cancel_matching` to perform both operations under one lock or transaction.

Input restoration and execution share the same lease deadline. After a pause the worker checks overdue renewals before polling the operation. A renewal error or timeout stops the advance and follows the queue error path. Schedule `workflow:recover` for expired leases. Stopping a future cannot undo an external effect.

`workflow:recover` carries the scanned deadline for overdue pending and waiting runs. `workflow:retry` carries the time recorded for that retry. A worker skips the queued advance if its deadline has since changed. A received notification or expired lease can still wake a run immediately without waiting for a future timer.

If a scheduled advance hits a storage error while recording a step or registering a wait, a successful lease release preserves the original deadline. The queue can then retry the same job and replay completed steps from the journal. Make external writes idempotent in case a step ran but its result was never saved.

If the store is still unavailable when the worker tries to release the lease, another worker must wait for the lease to expire. If a run saves a new deadline but its wake-up cannot be queued, retrying the old job does not replace the missing wake-up. Schedule `workflow:recover` to requeue the run when it is due. Use `./artisan workflow:recover --dry-run --json` to preview eligible runs without sending jobs.

Run `./artisan workflow:recover --dry-run --limit=100 --json` to inspect `preview_ids`. Remove `--dry-run` to dispatch. `--limit` caps the number scanned (1 to 10000); the default scans all runs. Pass a non-null `next_cursor` from the dispatch result to `--after=<ID>` on the next invocation. A failed dispatch does not block later runs. The command exits with code 1 and lists failures in `failed_ids`. After repairing a connection, scan from the beginning to pick up failures and newly due runs before the cursor.

Before retrying a busy lease or waking a run after notification, the worker skips runs it finds already ended. It also skips a timer retry if the deadline changed. The store still checks the deadline when claiming the lease.

An invalid workflow advance payload fails before the worker claims a lease and is not retried. Errors while advancing or scheduling the next wake-up retain their original cause inside the worker.

External programs started through `Process` inherit the isolation boundary. A Unix program can escape by creating a new session or process group. Windows assigns the executor to its Job Object before the job starts and waits for all member processes to exit. Hard execution requires a built-in persistent queue reservation. The behavior was verified on Windows 11 with SQLite and on macOS and arm64 Linux with SQLite, MySQL, and Redis.

```rust
use std::time::Duration;
use openrust::queue::JobOptions;

let options = JobOptions {
    timeout: Some(Duration::from_secs(10)),
    hard_timeout: true,
    ..JobOptions::default()
};
```

```sh
./artisan queue:work --json --timeout=60 --tries=2 --stop-when-empty
```

### Reacting to worker signals {#reacting-to-worker-signals}

On Unix, send `SIGUSR2` to pause new polls in a single daemon and `SIGCONT` to resume them. The worker finishes a job it has already reserved. These signals emit `WorkerPausing` and `WorkerResuming` and leave shared queue pause settings untouched. Target the compiled worker process by PID.

```sh
kill -s USR2 "$WORKER_PID"
kill -s CONT "$WORKER_PID"
kill -s TERM "$WORKER_PID"
```

On Unix, `SIGTERM`, `SIGQUIT`, and `SIGINT` request a graceful stop. On Windows, Ctrl+C requests the same stop. The daemon emits `WorkerInterrupted` before `WorkerStopping` and lets its current job finish. The signal number, connection, queues, and worker options are available to listeners. A blocking driver reservation that has already begun can return before a pause takes effect.

The database driver lets an in-progress claim finish during a graceful stop. If the claim returns a job, the worker processes that job before exiting.

The Redis driver also finishes an in-progress claim. If shutdown arrives during a blocking wait, the worker finishes reading that short poll and restores any notification it consumed before taking a job.

The SQS and Cloud drivers cancel an outstanding receive while waiting for a message. Once the SQS SDK returns a message or the Cloud Agent sends successful response headers, the worker finishes reading the delivery and handles the job before exiting. If the delivery is an early scheduled message, the worker completes its requeue and acknowledges the original receipt.

Beanstalkd workers can stop while waiting for a reservation. After receiving the `RESERVED` line, the worker keeps the connection open to read, process, and settle the job. A failover connection uses its primary driver's receive behavior. For a custom driver, the worker accepts a reservation that is ready when it checks for shutdown and drops a reservation that is still pending.

#### Notifying a running job {#notifying-a-running-job}

Implement `Interruptible` and return the implementation from `JobHandler::interruptible` to receive the worker's shutdown signal. The hook runs in the current job's application and logging context. Keep it brief so the current job can finish. After a successful hook call, the worker dispatches `JobInterrupted` with the signal and a read-only job snapshot.

On timeout, OpenRust cancels the async attempt and calls the hook with the `SIGALRM` signal number before applying the job's timeout failure or retry policy. A hook error goes through the application exception handler and the worker continues its original shutdown or timeout handling.

```rust
use openrust::{
    contracts::queue::{Interruptible, JobHandler},
    queue::{JobContext, Payload, QueueFuture, QueueResult},
};

struct ProcessPodcast;

impl Interruptible for ProcessPodcast {
    fn interrupted(&self, signal: i32) -> QueueResult<()> {
        println!("ProcessPodcast received signal {signal}");
        Ok(())
    }
}

impl JobHandler for ProcessPodcast {
    fn interruptible(&self) -> Option<&dyn Interruptible> {
        Some(self)
    }

    fn handle<'a>(
        &'a self,
        _context: &'a mut JobContext<'_>,
        _payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async { Ok(()) })
    }
}
```

### Pausing and resuming queue workers {#pausing-and-resuming-queue-workers}

Pause a queue by its connection and name. A bare queue name uses the default connection. A worker finishes its current job and skips the paused queue while continuing to serve any other eligible queues.

```sh
./artisan queue:pause database:default
./artisan queue:continue database:default
```

Pause or resume every queue with `--all`. Resuming all queues preserves individual pauses. `queue:continue` is an alias for `queue:resume`.

```sh
./artisan queue:pause --all
./artisan queue:resume --all
```

Workers check the shared cache between jobs and while idle. The `--sleep` option controls the idle polling interval. To disable restart and pause polling for an application, call `Queue::without_interruption_polling()?` in a service provider’s `boot` method. Redis workers with `block_for` check again after the blocking pop returns. Use a finite block duration if idle workers need to pick up control signals promptly.

#### Pausing a queue from application code {#pausing-queues-in-code}

Call the Queue facade inside an application scope. Pass a duration with `Ttl::Seconds` or an absolute deadline with `Ttl::Until`. A worker can consume the queue again after the deadline or after an explicit `Queue::resume`.

```rust
use openrust::{cache::Ttl, queue::QueueResult, support::facades::Queue};

async fn pause_default_queue() -> QueueResult<()> {
    let connection = Queue::connection(None)?;
    let name = connection.get_connection_name();
    Queue::pause_for(&name, "default", Ttl::Seconds(3)).await?;
    assert!(Queue::is_paused(&name, "default").await?);
    assert_eq!(Queue::get_paused_queues(&name, &["low", "default"]).await?, ["default"]);
    Ok(())
}
```

`QueuePaused`, `QueueResumed`, `QueuesPaused`, and `QueuesResumed` describe changes made through the application or Artisan. `WorkerQueuePaused` and `WorkerQueueResumed` describe the state a running worker observes. For example, a timed pause emits `WorkerQueueResumed` when a worker next checks after expiry.

## Coordinating background jobs {#workflow-orchestration}

For database archival, add `openrust::workflow::WorkflowArchiveTable` as a separate migration. On a `DatabaseStore`, `store.archive_before(cutoff, 200).await?` moves at most 200 completed or cancelled runs finished strictly before `cutoff`. The batch limit is 1–10000. Each run is committed separately after verifying the snapshot in `workflow_archives`; an existing ID stops the batch without overwriting it. Retained inputs, context, attributes and step data require the same access controls as the active tables. Read the public snapshot with `store.archived(id).await?`. Failed runs remain retryable. `workflow:prune` deletes directly, so exclude the archival window from pruning.

For sequential work, return `run.compensate_on_failure(forward, undo).await` from `handle` after optional version selection. Pass two async blocks. When a named step exhausts its retries and propagates `StepFailed`, the run records the decision before executing `undo` as one retryable step. Use `run.completed_step::<u64>("charge")?` to retrieve a recorded receipt and skip a refund when it is absent. Use an idempotency key for external effects. After compensation the run reports the original failure. Manual retries resume compensation without running the forward block again. Cancellation, lost leases and arbitrary errors outside steps do not trigger compensation.

Preview a batch with `./artisan workflow:retry <id> <id> --dry-run --json`. Each distinct ID is checked once without deleting failed steps or dispatching. Remove `--dry-run` to retry. `accepted_ids` lists eligible runs in preview and successfully scheduled retries in execution. `pending_ids` lists runs reset to pending whose dispatch failed. Repair their routes and run `workflow:recover`. Any pending or rejected ID or invalid input yields exit code 1.

When upgrading a workflow, make `let version = run.definition_version(1, 2).await?;` the first operation in `handle` and branch on its result. The arguments are the minimum supported and current versions. An empty journal pins version 2 on first execution. An existing unversioned journal selects version 1. The step journal preserves this choice across deployments. Unsupported versions, missing confirmation or replacement of the reserved `__openrust_definition_version_v1` step fail the run. Upgrade all workers before enabling a new version and retain old branches until their runs finish. Input deserialization precedes version selection, so continue accepting existing inputs.

Default resume links and custom `Resume<T>` handlers both verify the absolute URL signature. Duplicate `signature` or `expires` parameters, invalid signatures, and expired links return 403 without consuming the wait token.

Resume handlers verify `workflow_token` and `workflow_value` even when listed in `app.signed_url_ignore`. You can still append other configured tracking parameters after signing.

Both default and custom resume links verify the origin. Host names are case-insensitive, and you can omit port `80` for HTTP. Changing the host or switching to a non-default port returns `403` and leaves the original link available to resume the waiting workflow.

Resume links preserve the target query string and append form-encoded resume parameters. A space becomes `+` and a literal plus becomes `%2B`. Do not re-encode the URL after signing.

Use [job chaining](#job-chaining) for a sequence such as preparing, generating and publishing a report. A worker dispatches the next job after the current job succeeds. Use [job batching](#job-batching) for jobs that can run independently and share progress and completion callbacks. For a job that should become eligible at a later time, set its queue delay or use the [scheduler](scheduling.md).

The `openrust::workflow::tables!()` macro defines an application migration for the five durable workflow tables. The workflow runtime can replay named step outputs and typed waits. Registered workflows can start with `Workflow::start()` and progress through the queue worker. Declare a workflow using `#[openrust::workflow::workflow]` on an inherent `impl` of an input struct deriving `openrust::queue::Queueable`. Workflow model fields, optional model fields, and vectors of models store primary keys and restore fresh rows before each advance. Missing required or optional-present models fail the run, while missing vector members are omitted. Workflow fakes retain the input models as they were at startup. The async `handle(self, run: &Run)` method may receive `Inject<T>` services and `Section<T>` configuration in any order. The `name` and `queue` options are optional. Omitting the name uses the type path, and omitting the queue uses the connection default. An optional asynchronous `failed(self, error: &openrust::Error)` method runs when the workflow permanently fails and can receive `Inject<T>` and `Section<T>` dependencies. Use `workflow::resume_url(token, value)?` for a signed link with a fixed value, or `workflow::webhook_url(token)?` to receive a JSON body. The default route returns 202 when a run receives a value and 404 when no run owns the token. HEAD requests do not resume a run. Use `ResumeUrl::respond(handler, parameters)` to direct the signed link to an application handler whose last argument is `Resume<T>`. Use `expires` to set the expiration. Queue chains and batches track job execution. If your application waits for an external event between jobs, persist the business state and correlation ID. When the event is confirmed, check the stored state before dispatching the next job, and make repeat deliveries safe.

The typed configuration `openrust::config::workflow::Workflow` defines named store settings. `WORKFLOW_STORE` selects the default store, and `DB_WORKFLOW_CONNECTION` specifies the database connection. The built-in configuration names are `database` and `memory`. The application validates named store settings after its `booted` callbacks run, including settings supplied through `services.workflow().configure(...)`. The `workflow` configuration section must be an object. Use `./artisan config:show workflow` to inspect the configuration. The `openrust::workflow::store::MemoryStore` implements the public `Store` contract for application-local use. Resolve the default store with `openrust::workflow::store().await?` or a named store with `StoreManager::store(Some(name))`. Register custom drivers through `services.workflow().extend(...)`. The `database` Store persists runs, step records, waits and resume values in the application workflow tables. The runtime includes `Run::step`, `Run::sleep`, `Run::sleep_until`, `Run::wait_for` and `Run::inbox_for`. Use `workflow::resume(token, value).await?` to deliver a typed value and dispatch a wake-up when needed.

Use `StoreConfig::custom("audit").settings(options)` for process-local options. Add the store to `Workflow` and register it with `services.workflow().configure(workflow)` before resolving any stores. The factory borrows `definition.settings::<Options>()?`. Each Worker must register its own objects. For cached configuration use `json_settings(options)?` and `definition.json_settings::<Options>()?` instead.

Use `openrust::workflow::find(id).await?` to read the run and its recorded steps, or `openrust::workflow::waiting_for(token).await?` to find a waiting run. The returned `RunInfo` can be serialized as JSON. Use `openrust::workflow::cancel(id).reason("declined").await?` to cancel an active run with an optional reason. A successful cancellation returns `true` and dispatches the `RunCancelled` event. Repeated cancellation returns `false`.

The `openrust::workflow::Token<T>` type identifies an expected value type by name and serializes as the name string. It can also be passed to `waiting_for`. Inspect and manage persisted runs using `./artisan workflow:list --status=waiting --json`, `./artisan workflow:show <id> --json`, `./artisan workflow:cancel <id> --reason="declined"` or `./artisan workflow:prune --hours=24`. The list and cancel commands accept `--name`, repeated `--attribute=NAME=VALUE` filters and `--limit`. Filtered cancellation selects the newest unfinished runs up to `--limit` and requires confirmation or `--force`.

A cancellation lets steps already running finish. The workflow stays cancelled and does not resume after those steps.

If a queued wake-up arrives before its deadline, the worker schedules it again for the same deadline.

Use `./artisan workflow:retry <id>` to resume a failed run whose data is still available. Schedule `workflow:recover` to enqueue wake-ups for overdue runs, including runs whose original queue delivery was lost. Repeated recovery commands may enqueue multiple wake-ups. Lease acquisition and the recorded journal protect the run from duplicate execution of completed steps.

When starting or resuming a workflow within a database transaction, the operation takes effect when the transaction commits. Rolling back discards the operation. A unique start returns `Started::Pending(id)` while awaiting commit, and a resume returns `Resumed::Pending`.

Within an application test context, use `workflow::fake()` to record workflow starts without persisting runs or dispatching jobs. Keep the returned `WorkflowFake` alive while sending requests. Use `started::<W>()`, `assert_started::<W>()`, `assert_started_times::<W>(count)`, `assert_started_where::<W>(predicate)`, or `assert_nothing_started()` to inspect the recorded inputs. Starts within transactions are recorded after commit, and rolling back discards them. Each application has its own fake. Dropping a nested fake restores the previous fake, and dropping the last fake restores actual workflow starts.

Import `openrust::testing::RunsWorkflows` and await `app.workflow(input)` to save and advance a workflow directly in the test process. Use `with_step(name, output)` to replace an external operation and `claim(token)` to allow early delivery. The returned `TestRun` exposes `id()` and `info()`, and advances when you call `advance().await` or `resume(token, value).await`. Move the application clock before advancing sleeps or retries. Assert the run and its steps with `assert_completed_with`, `assert_failed_with`, `assert_sleeping`, `assert_waiting_for`, `assert_retrying`, `assert_step_ran`, `assert_step_not_ran`, and `assert_step_tries`.

Each advance restores the public and hidden logging context saved when the run started. Values from the request that resumes a run remain in that request's context.

Named sleeps retain their original deadline during replay. A timed wait returns `None` when its deadline passes without a value. `Run::inbox_for` reads values in delivery order, including values delivered before the first read when the token was claimed at startup. Register `schedule.command("workflow:recover").every_minute()` in the application's schedule to recover overdue runs.

## Job chaining {#job-chaining}

Pass registered job payloads to `Bus::chain`. Call `dispatch().await` on the builder to dispatch the first job. On the database and Redis drivers, the worker acknowledges each successful job and enqueues the next one in a single storage operation. A retry or release pauses the chain at the current job. A permanent failure stops it. The sync driver runs the chain inline.

```rust
use openrust::{
    bus::PendingChain,
    queue::Payload,
    support::facades::Bus,
};

fn report_chain(prepare: Payload, generate: Payload, publish: Payload) -> PendingChain {
    Bus::chain([prepare, generate, publish]).on_queue("reports")
}
```

Use `on_connection` and `on_queue` to select the destination for the chain. `delay` applies to the first job. Use `prepend` and `append` on the builder to change the sequence before dispatch.

Register a failure callback by name in your provider’s `boot` method with `Bus::register_chain_callback`. Attach it with `catch("reports.failed")`. The worker resolves the callback in its application and passes the failed payload and queue error. Make job side effects idempotent because the worker can execute a job again after losing its reservation. Chain callbacks have no separate retry record.

### Chain connection and queue {#chain-connection-queue}

Set chain defaults with `PendingChain::on_connection` and `on_queue`. Use the corresponding methods on a job payload to override its own destination. The next job still uses the chain defaults unless it has an override. Both the chain builder and a job payload accept native time values in `delay`, such as `5.minutes()` from `openrust::time::ToSpan` or an absolute `Timestamp`. A relative payload delay starts when its predecessor succeeds. On the first job, its own delay takes precedence over the chain builder’s delay.

`all_on_connection` and `all_on_queue` also set the chain defaults. Use `without_delay()` on the chain to set its first-job delay to zero, or on a job payload to set that job's delay to zero.

```rust
use openrust::queue::{Delay, Payload};

fn route_job(job: Payload, connection: &str, queue: &str, delay: Delay) -> Payload {
    job.on_connection(connection).on_queue(queue).delay(delay)
}
```

The worker dispatches the next job using the connection, queue, and delay stored in its payload. Database and Redis drivers can atomically advance a chain on the same connection. Across connections, dispatch and acknowledgment are separate operations, so a crash can cause another delivery.

A successor assigned to `sync` runs in the source worker process as the preceding job finishes. Sync ignores the job’s delay. A handler failure stops the chain and invokes its failure callbacks.

### Adding jobs to the chain {#adding-jobs-to-the-chain}

Inside a job handler, use `JobContext::prepend_to_chain` to run a job immediately after the current job. Use `append_to_chain` to place it after the existing chain. Edits take effect when the handler succeeds. A failed or released attempt discards its edits.

```rust
use openrust::queue::{JobContext, Payload, QueueResult};

fn edit_chain(context: &mut JobContext<'_>, before: Payload, after: Payload) -> QueueResult<()> {
    context.prepend_to_chain(before)?;
    context.append_to_chain(after)
}
```

Each call accepts a job payload or a pending batch. An inserted batch follows the [batches within chains](#batches-within-chains) rules. In a chain already running inside a batch, insert job payloads to extend that batch. The new jobs share the batch ID, and the worker records their count and successor with the current job’s completion. Run `./artisan migrate` before using runtime edits in batched chains.

### Conditional chain dispatch {#conditional-chain-dispatch}

Use `dispatch_if` to dispatch a chain when the condition is true, or `dispatch_unless` when it is false. Both accept a boolean or a closure returning a boolean. The closure runs once when the dispatch future is awaited.

```rust
use openrust::{
    bus::PendingChain,
    queue::{DispatchResult, QueueResult},
};

async fn dispatch_chain_if(
    chain: PendingChain,
    enabled: bool,
) -> QueueResult<Option<DispatchResult>> {
    chain.dispatch_if(enabled).await
}
```

The methods return `None` when the chain is skipped and `Some(DispatchResult)` when dispatched. A skipped chain never resolves its queue connection or runs a job.

## Job batching {#job-batching}

Queue storage follows the framework layout. `jobs` holds pending database jobs, `failed_jobs` holds failures, `job_batches` holds batch counters and callback options, and `job_batch_jobs` records the status of typed batch members. Existing installations should drain pending publications and forwarding jobs with the previous worker before upgrading. This change leaves old tables and data intact; remove them only after confirming they are unused and backed up.

### Choosing queue tables

The default `openrust::queue::tables!()` migration creates all four tables. For a new application that only needs a database queue and failure records, move `0001_01_01_000002_create_jobs_table.rs` out of the migrations directory before the first migration and generate separate migrations. Skip the first command if Redis transports your jobs. Omit a table only when your application, workers and maintenance commands can all run without it.

```bash
./artisan make:queue-table
./artisan make:queue-failed-table
```

To start batching later, run `./artisan make:queue-batches-table` to generate one migration for both batch tables. Rebuild the application after generating migrations and run `./artisan migrate`. Keep any previously applied combined migration and its ledger entry. Changing the queue driver does not create or drop tables.

New `failed_jobs` tables index `failed_at` for pruning. If an existing table has no index starting with this column, you can run `CREATE INDEX failed_jobs_failed_at_index ON failed_jobs (failed_at)` in an upgrade migration.

### Upgrading MySQL batch tables

New batch tables store failed IDs and options as `LONGTEXT`. For an existing MySQL or MariaDB installation, back up the database and inspect the actual table name, column attributes and comments using `SHOW CREATE TABLE job_batches` on the batch connection. If the columns still use `TEXT`, widen them in a separate upgrade migration. This example uses the default table name and nullability. Preserve your existing character sets, collations, defaults and comments when adapting it.

```sql
ALTER TABLE job_batches
    MODIFY failed_job_ids LONGTEXT NOT NULL,
    MODIFY options LONGTEXT NULL;
```

Check the batch count and JSON values after the upgrade. You can keep the wider columns when rolling back application code. Before narrowing either column, use `OCTET_LENGTH` to verify that no value exceeds 65,535 bytes. SQLite and PostgreSQL need no column type change.

### Dispatching batches

Run `./artisan migrate` to create the `job_batches` table. Register the job handler during application boot, then dispatch the jobs together with `Bus::batch`.

For batches of manually constructed payloads, use `Bus::batch(jobs).track_members().dispatch().await?` after migrating `job_batch_jobs`. Give each job a distinct UUID. When the queue redelivers a settled member of the same batch, the worker skips the handler and leaves the pending count unchanged. Keep application writes idempotent to cover interruptions between committing those writes and settling the job.

```rust
use openrust::{
    bus::Batch,
    queue::{Payload, QueueResult},
    support::facades::Bus,
};

async fn dispatch_reports() -> QueueResult<Batch> {
    Bus::batch([
        Payload::new("reports.generate", "summary")?,
        Payload::new("reports.generate", "detail")?,
    ])
    .name("monthly reports")
    .on_queue("batch")
    .dispatch()
    .await
}
```

Run `./artisan queue:work database --queue=batch --stop-when-empty` to process the batch. Read its current state with `Bus::find_batch(&id)` and cancel it explicitly with `Bus::cancel_batch(&id)`. By default, a terminal job failure cancels the batch. Add `allow_failures()` to let the batch continue without cancellation, and attach `SkipIfBatchCancelled` to skip a job after cancellation. A failed job stays pending until it succeeds on retry.

A database queue and its batch repository must use the same SQL connection. Their batch and queue writes commit together. To publish a batch to Redis, select `on_connection("redis")` before `dispatch()`.

### Chains within batches {#chains-and-batches}

Use `add_chain` on a pending batch to add an ordered sequence of jobs. It represents a nested array in `Bus::batch`. All members share the batch ID, connection, and queue. The batch counts every member, and initially enqueues only the first job of each chain. Multiple workers can process different chains in parallel.

```rust
use openrust::{bus::PendingBatch, queue::Payload, support::facades::Bus};

fn batched_chains(
    left: impl IntoIterator<Item = Payload>,
    right: impl IntoIterator<Item = Payload>,
) -> PendingBatch {
    Bus::batch([]).add_chain(left).add_chain(right)
}
```

Call `dispatch().await` on the builder. To append a sequence after dispatch, call `Batch::add_chain(...).await`. A permanent failure stops the affected chain. Its unrun members remain pending, even when the batch allows failures. Retrying the failed job can resume that chain.

### Batches within chains {#batches-within-chains}

Use `append_batch` or `prepend_batch` to add a pending batch to a chain. The worker dispatches the batch when it reaches that step. The batch inherits the chain connection and queue unless it configures its own. Both stages support Redis and database queues on the batch repository connection.

In a typed `queue::chain`, a `queue::batch` inherits the chain's explicit `on_connection` and `on_queue` settings independently. A batch override applies only to that batch. When the chain leaves a setting unspecified, the normal connection or job queue defaults apply. `QueueFake` exposes the inherited settings for the leading batch and for batches inspected inside recorded chains, including nested chains.

```rust
use openrust::{
    bus::{PendingBatch, PendingChain},
    queue::{Payload, QueueResult},
    support::facades::Bus,
};

fn release_chain(first: Payload, batch: PendingBatch, last: Payload) -> QueueResult<PendingChain> {
    Ok(Bus::chain([first]).append_batch(batch)?.append(last))
}
```

The outer chain resumes after the batch reaches its final callback phase. If the batch allows failures, it can still reach that phase and continue. If the batch is cancelled, the chain stops. When a failure cancels the batch, the outer chain’s `catch` callbacks receive the failed batch job and its error.

The continuation is serialized in `job_batches.options`, alongside the batch callbacks. The final callback phase dispatches it directly. Callback failures are reported to the application log; they are not stored in a separate publication queue.

### Adding jobs to batches {#adding-jobs-to-batches}

Call `Batch::add` from a handler or another application entry point. It uses the batch’s queue and connection options and returns the updated batch if it still exists. Appending jobs increases the total and pending counts and clears the completion timestamp. A cancelled batch retains its cancellation state. Each appended job receives a new queue UUID.

```rust
use openrust::{
    bus::Batch,
    queue::{Payload, QueueResult},
    support::facades::Bus,
};

async fn append_report(id: &str, report: &str) -> QueueResult<Option<Batch>> {
    let Some(batch) = Bus::find_batch(id).await? else {
        return Ok(None);
    };
    batch.add([Payload::new("reports.generate", report)?]).await
}
```

Additions use the same dispatch path as the initial jobs. A dispatch error rolls back the batch counters. An external broker may already have accepted some jobs before an error, so handlers must tolerate partial publication and redelivery.

### Publishing batches to Redis {#redis-batches}

Use `.on_connection("redis")` for Redis batches. Batch state and callback options remain in `job_batches`; jobs are pushed directly to Redis. A dispatch error is returned to the caller and rolls back the SQL batch transaction. Redis writes and SQL commits are independent. A worker can receive a job before SQL commits, and a partial publication or later commit failure may leave jobs without a batch record. Design handlers for these boundaries.

### Publishing batches to a separate database {#cross-database-batches}

Set `queue.batching.database` to the batch state connection and choose a database queue through `on_connection`. The destination needs the `jobs` table; workers use the shared `job_batches` repository. If these use the same SQL connection, batch changes and queued jobs share a transaction. Separate connections commit independently and can publish partially. Consume the destination with `queue:work <connection>`.

### Publishing batches to Beanstalkd or SQS {#external-batches}

Select the broker with `Bus::batch(jobs).on_connection("beanstalkd")` or `.on_connection("sqs")`. Configure the same SQL batch repository in publishers and workers. Jobs are sent while the batch transaction is open. SQS uses `SendMessageBatch`, with up to 10 messages and 1 MiB of message bodies per request.

An SQS partial failure stops further chunks and returns an error. Beanstalkd returns a send error directly. The SQL transaction rolls back, while jobs already accepted by the broker remain there. There is no publication outbox or recovery command.

For FIFO batches, the default deduplication ID is derived from the serialized job. Explicit deduplication settings still apply. SQS deduplication is limited to its service window and does not provide SQL transaction atomicity.

Typed batches record each member status in `job_batch_jobs` and update the counters under a row lock in `job_batches`. Cancellation skips pending members and their remaining chain steps. Business handlers may run again after a crash. Use application idempotency keys for business side effects.

When a failed member is retried through `queue:retry-batch` and succeeds, its previously skipped chain members become pending again. `queue:prune-batches` removes the batch and its persisted member records together.

### Batch callbacks {#batch-callbacks}

Register each callback by a stable name during provider boot in both the application and worker. The batch stores these names so a separate worker can resolve them. The callback receives a batch snapshot and, where applicable, the terminal failure message.

```rust
use openrust::{
    bus::Batch,
    log::Log,
    queue::{Payload, QueueError, QueueFuture, QueueResult},
    support::facades::Bus,
};

fn report_complete<'a>(batch: &'a Batch, _: Option<&'a str>) -> QueueFuture<'a, QueueResult<()>> {
    Box::pin(async move {
        let context = serde_json::Map::from_iter([("batch_id".into(), batch.id.clone().into())]);
        Log::info("Reports batch completed", &context)
            .map_err(|source| QueueError::execution(source))
    })
}

fn register_batch_callbacks() -> QueueResult<()> {
    Bus::register_batch_callback("reports.completed", report_complete)
}

async fn dispatch_with_callbacks() -> QueueResult<Batch> {
    Bus::batch([Payload::new("reports.generate", "documentation")?])
        .name("report export")
        .on_queue("reports")
        .then("reports.completed")
        .dispatch()
        .await
}
```

Use `before` for the initial snapshot before enqueueing, `progress` for terminal progress, `then` when the pending count reaches zero, `catch` for the first terminal failure, and `finally` after all jobs reach a terminal outcome. `on_failure` allows failures and registers a callback for each terminal failure. A callback error is logged and the worker continues. Worker callbacks run after their SQL transition commits. A process crash between commit and invocation can lose that invocation.

### Batch events {#batch-events}

Register listeners for `BatchDispatched`, `BatchStarted`, `BatchFinished`, and `BatchCanceled` from `openrust::bus::events`. Each carries a batch snapshot. Cancellation caused by a job failure also carries the failure message. Call the registration function in your provider’s `boot` method.

```rust
use std::sync::Arc;
use openrust::{
    bus::events::BatchFinished,
    contracts::events::{Event as Payload, Listener},
    events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
    log::Log,
    support::facades::Event,
};

struct ReportBatchFinished;

impl Listener for ReportBatchFinished {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Payload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<BatchFinished>() {
                let context = serde_json::Map::from_iter([
                    ("batch_id".into(), event.batch.id.clone().into()),
                ]);
                let _ = Log::info("Batch finished", &context);
            }
            Ok(None)
        })
    }
}

fn register_batch_events() -> EventResult<()> {
    Event::listen(BatchFinished::NAME, Arc::new(ReportBatchFinished), Delivery::Sync)
}
```

Events are dispatched after state commits. `BatchStarted` runs when the first job reaches a terminal state, and `BatchFinished` when pending jobs reach zero. Different workers may run listeners concurrently. Redelivery can repeat callbacks and effects.

### Retrying failed batch jobs {#batch-failures}

Pass a batch ID or several IDs to requeue the failures still available in failed-job storage. Jobs return to their original connection and queue. On the same SQL connection, requeueing and removal of the failed record commit together. The Worker clears a job’s pending failure ID after it succeeds. Jobs configured to skip cancelled batches still honour cancellation.

```sh
./artisan queue:retry-batch "$BATCH_ID"
```

With a shared cache store, add `--isolated` to skip a concurrent invocation with the same batch ID list. Use `--isolated=12` to return exit code 12 if the lock is held.

### Pruning batches {#pruning-batches}

Run the command periodically to delete batches that finished more than 24 hours ago. Pass `--hours` to change the finished retention period. To also prune unfinished or cancelled batches, supply `--unfinished` or `--cancelled` with their retention in hours. Both optional rules measure age from batch creation. The command reports the number deleted by each rule. Delivery records for deleted batches are removed with the batch.

```sh
./artisan queue:prune-batches
./artisan queue:prune-batches --hours=48 --unfinished=72 --cancelled=36
```

## Job middleware {#job-middleware}

Return middleware from `JobHandler::middleware`. Call `JobNext::run` to continue, or call `JobContext::release` to schedule another attempt. Pass a native time span such as `5.minutes()` (import `openrust::time::ToSpan`) or an existing `Duration`.

Generate a middleware under `app/jobs/middleware`. Its handler forwards the payload and context to the next step.

```sh
./artisan make:job-middleware GuardReport --test
```

Declare the middleware module and add this method to the generated job's `impl JobHandler` to apply it.

```rust
impl JobHandler for ProcessReport {
    fn middleware(&self) -> Vec<std::sync::Arc<dyn openrust::queue::middleware::JobMiddleware>> {
        vec![std::sync::Arc::new(crate::app::jobs::middleware::guard_report::GuardReport)]
    }
}
```

### Rate limiting {#rate-limiting}

Register a named job limiter in a service provider, and return `RateLimited` from the job handler's middleware list. A policy receives the queued payload and can return a `Limit`, several limits, or `Limit::none()`. A missing policy or an unlimited result allows the job to run.

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Limit},
    queue::middleware::RateLimited,
    support::facades::RateLimiter,
};

fn register_job_budget() -> CacheResult<()> {
    RateLimiter::for_job("job-budget", |job| {
        Limit::per_minute(1).by(job.data().as_str().unwrap_or_default())
    })
}

fn job_rate_limit() -> RateLimited {
    RateLimited::new("job-budget")
}
```

A denied job is released after the remaining window plus three seconds. Use `release_after` to override the delay or `dont_release` to skip the handler and acknowledge the job. Released jobs still consume an attempt. `RateLimitedWithRedis::new("job-budget").connection("default")` applies the limits atomically on a named Redis connection.

### Preventing job overlaps {#preventing-job-overlaps}

Use `WithoutOverlapping` to serialize jobs that modify the same resource. By default, only jobs with the same registered name and key compete for the lock. Use `shared()` to let different jobs compete for the same key, and `with_prefix` to separate lock namespaces.

```rust
use std::time::Duration;
use openrust::queue::middleware::WithoutOverlapping;

fn account_lock(account_id: u64) -> WithoutOverlapping {
    WithoutOverlapping::new(account_id.to_string())
        .with_prefix("account-update:")
        .shared()
        .release_after(Duration::from_secs(15))
        .expire_after(Duration::from_secs(120))
}
```

On contention, the job is released immediately by default. Use `release_after` with a duration or an absolute time to defer it, or `dont_release` to acknowledge it without executing the handler. The cache driver provides the default lock lease. Set `expire_after` so another worker can acquire the lock if the original worker stops before releasing it.

### Throttling exceptions {#throttling-exceptions}

Use `ThrottlesExceptions` when jobs depend on a service that can fail repeatedly. Matching exceptions consume the configured failure budget. A successful attempt clears it. Once the budget is exhausted, the worker skips the handler and releases the job until the window expires. The cache variant adds three seconds to this delay.

```rust
use openrust::queue::middleware::ThrottlesExceptions;

fn job_exception_throttle() -> ThrottlesExceptions {
    ThrottlesExceptions::new(10, 300)
        .by("billing-service")
        .backoff(1)
        .report()
}
```

Use `by` to share a budget across job types and `by_job` for a budget per job UUID. `backoff` sets the delay in minutes before the threshold is reached. `backoff_when` calculates it from the error. Use `when` to select errors and `report_when` to report them through the application's exception handler. `delete_when` acknowledges the job, while `fail_when` records a terminal failure. Deletion takes priority if both predicates match.

Use `ThrottlesExceptionsWithRedis::new(10, 300).connection("default")` for a named Redis connection. The second argument to `when` and `report_when` is an `ExceptionThrottleLimiter` with the cache service or the Redis window's remaining budget and expiration timestamp.

### Failing jobs on exceptions {#fail-on-exception}

Register `FailOnException::for_exception::<FatalError>()` in `JobHandler::middleware` to fail on a typed error in the cause chain. Use `FailOnException::new(|error, payload| …)` to select failures by error and job data. A match triggers terminal failure and the failure callback on the current attempt. Unmatched errors follow the ordinary retry policy.

### Releasing jobs {#releasing-jobs}

Return `Release::when` or `Release::unless` from the handler's middleware list to defer a job without invoking the handler. Pass a `Duration` for the delay. Use `Duration::ZERO` to make the job available immediately. A released reservation consumes an attempt.

```rust
use std::time::Duration;
use openrust::queue::middleware::Release;

fn defer_when_unavailable(available: bool) -> Release {
    Release::unless(available, Duration::from_secs(30))
}
```

### Skipping jobs {#skipping-jobs}

Use `Skip::when` or `Skip::unless` to acknowledge a job without calling its handler. Both middleware types accept a boolean or a closure returning a boolean. The condition is evaluated once when the middleware is constructed.

```rust
use openrust::queue::middleware::Skip;

fn skip_when_cancelled(cancelled: bool) -> Skip {
    Skip::when(|| cancelled)
}
```

## Failed jobs

Run `./artisan migrate` to create `failed_jobs`. Use `./artisan queue:failed --json` to list failures, `./artisan queue:retry <uuid>` to requeue a failed job on its original connection and queue, or `queue:forget` and `queue:flush` to remove failure records. A timeout drops the pending Rust future. Job code should stop any work it starts outside that future.

Set `queue.failed.driver` to `database-uuids` to store failed jobs in the database. Use `null` to discard failure records. A database connection name in `queue.failed.database` must be a string. Omitting it or using `null` selects the default connection. The application checks these settings at startup, and the built-in failed-job provider checks them again when it resolves the store.

### Cleaning up after failed jobs {#cleaning-up-after-failed-jobs}

Implement `JobHandler::failed` to clean up when a job fails permanently. The worker passes the original payload, queue metadata, and terminal error after acknowledging the reservation and processing batch and chain failure handling. A retryable attempt leaves the callback pending until terminal failure. A synchronous job calls it before returning its error.

```rust
use openrust::contracts::queue::JobHandler;
use openrust::queue::{JobContext, Payload, QueueError, QueueFuture, QueueResult};

struct ProcessUpload;

impl JobHandler for ProcessUpload {
    fn handle<'a>(
        &'a self,
        _context: &'a mut JobContext<'_>,
        _payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async { Err(QueueError::InvalidPayload) })
    }

    fn failed<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
        error: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            eprintln!("{} on {}: {error}", payload.uuid(), context.queue());
            Ok(())
        })
    }
}
```

Worker callbacks run in a fresh application scope with the dispatched logging context restored. The worker reports callback errors and still emits the failed-job event. For synchronous jobs, a callback error is returned to the caller. For cleanup that must survive process crashes, persist the cleanup intent and make the operation idempotent.

For a job generated with `make:job`, put the cleanup in the job’s `failed` method. Its handler deserializes the original payload before calling that method.

### Retrying failed jobs {#retrying-failed-jobs}

With `database-uuids`, concurrent retries to Redis, Beanstalkd or SQS claim the unchanged failure in a database transaction before publishing. A rejected push rolls back the claim. If the broker accepted the message but the acknowledgement or database commit was lost, check the original job UUID before retrying. The broker and database do not share a transaction. Queue filters match case exactly.

Run `queue:failed` for the failure IDs. Pass one or more IDs to `queue:retry`, or select all failures for a named queue. Use `all` to retry across queues. Repeat `--range` for inclusive ranges on providers that expose numeric IDs. The default database provider exposes UUIDs.

```sh
./artisan queue:retry --queue=emails
./artisan queue:retry all
```

Each job is put back on its original connection and queue with a fresh attempt count. A missing ID is reported and the remaining IDs are processed. The application dispatches `JobRetryRequested` with the original failure before attempting to requeue it.

#### Refreshing a retry deadline {#refreshing-a-retry-deadline}

Override `retry_until` on a queued job generated by `make:job` to calculate an absolute deadline. OpenRust evaluates it when the generated job creates its payload and again when Artisan explicitly retries a failure.

```rust
use std::time::{Duration, SystemTime};
use openrust::queue::QueueResult;

struct ProcessUpload;

impl ProcessUpload {
    fn retry_until(&self, _previous: Option<SystemTime>) -> QueueResult<Option<SystemTime>> {
        Ok(SystemTime::now().checked_add(Duration::from_secs(300)))
    }
}
```

The previous deadline is available during a manual retry. Return it to keep the deadline, or return `None` to clear it. Automatic worker retries use the deadline stored with the job. Custom `JobHandler` implementations receive the original job payload when Artisan refreshes the deadline. If the callback returns an error, the command stops and keeps the failure record.

#### Retrying a group of stored failures {#retrying-a-group-of-stored-failures}

A custom failed-job provider may override `find_for_retry` to resolve a command ID to a stream. Return `None` for an unknown ID or an empty stream for a known group with no remaining failures.

```rust
use openrust::queue::{QueueResult, failed::{FailedJob, FailedJobRetryStream}};

fn retry_entries<'a>(
    rows: impl Iterator<Item = QueueResult<(String, FailedJob)>> + Send + 'a,
) -> FailedJobRetryStream<'a> {
    Box::pin(futures_util::stream::iter(rows))
}
```

Yield the storage key alongside each record. Artisan uses that key to report progress and remove the stored failure. It publishes one entry before requesting the next. If reading or publishing an entry fails, the command stops before requesting any later entries.

### Pruning failed jobs {#pruning-failed-jobs}

Run `queue:prune-failed` to delete failure records older than 24 hours. Use `--hours` to set a different retention period.

```sh
./artisan queue:prune-failed --hours=48
```

The command reports how many records it deleted. The database failed-job provider prunes in batches. Records at the cutoff or newer stay in the failed-job table. The command requires a failed-job provider that supports pruning.

## Clearing jobs from queues {#clearing-jobs-from-queues}

Use `queue:clear` to remove ready, delayed, and reserved jobs from the selected database or Redis queues. Omit the connection or `--queue` to use the configured defaults. Separate multiple queue names with commas.

```sh
./artisan queue:clear database --queue=emails,reports
```

The command reports the number of removed jobs. An already running handler can continue, but its reservation has been removed. Failed-job records and batch records are managed separately.

In production, approve the interactive prompt or pass `--force` for an intentional non-interactive run. An application may prohibit the command from a service provider with `ClearCommand::prohibit(true)`. Prohibition takes precedence over `--force`.

## Monitoring your queues {#monitoring-your-queues}

Each `pop_using` call runs in its own container and facade scope, including empty polls. Scoped services and hidden log context are not shared with the surrounding command or the next poll. Keep any intentional scheduling state in the callback itself.

By default, workers check queues in priority order. Use `./artisan queue:work --queue=high,default,low --round-robin` to start each scan after the last successful reservation, skipping empty or paused queues. Each worker keeps its own position until it exits. This balances reservation opportunities, not execution time. Custom `pop_using` callbacks control their own order.

Run `queue:monitor` with a comma-separated list of queue names or `connection:queue` targets. A queue without a connection uses the application's default connection. `--max` defaults to 1000. At or above this count, the command marks the queue `ALERT` and dispatches `QueueBusy`; otherwise it reports `OK`.

```sh
./artisan queue:monitor database:emails,reports --max=100 --json
```

The command reports total, pending, delayed, and reserved jobs, and the oldest pending job's Unix timestamp in JSON. The text view shows its age. Redis jobs written before creation timestamps were added can return `null` for `oldest_pending`.

`queue::manager().connection_names()` lists configured connections in sorted order. `sizes` returns `None` if the driver cannot break down counts. Database and Redis queues count due jobs and expired reservations as pending. Redis reads the head of the ready list for `oldest_pending`. Until a worker moves due jobs to that list, the timestamp may be `None` even when `pending` is positive.

`sizes` and `queue:monitor --json` report `approximate: true` for SQS estimates, including reads through Cloud or a failover connection whose primary is SQS.

```rust
use openrust::queue;

let manager = queue::manager();
if let Some(sizes) = manager.sizes(manager.default_connection(), "emails").await? {
    println!("{}/{}", sizes.pending, sizes.total());
}
```

## Queued listeners

Use `ListenerRegistry::listen_queued::<YourEvent>` with a stable listener ID and a serializable event. The worker resolves the registered listener from its application. The listener's `after_commit` option can defer enqueueing until the transaction commits.

## Managed queues

The `Cloud` facade reads the application environment snapshot. `hosted()` uses the same `MANAGED_CLOUD` boolean parsing as startup. Values such as `1`, `true`, `on`, and `yes` enable managed mode. An unset or empty value disables it. `uses_managed_queues()` checks `queue.connections.cloud.driver`, independently of the default queue connection. `queue()` returns the actual managed SQS connection, and `is_managed_queue("priority")` checks its configured queue names strictly.

Cloud macros execute synchronously. Their owned argument and return values only require `Any`; thread-local values such as `Rc<Cell<_>>` stay on the calling thread. Registered callbacks must still be `Send + Sync` because the application shares the registry across workers.

In a hosted application, `MANAGED_CLOUD_QUEUES_CONFIG` can contain the JSON configuration below. The nested `connection` belongs to the existing SQS driver; `queues` lists managed queue names. Credentials are read by each application process and are not included in job payloads.

```json
{
  "driver": "cloud",
  "queues": ["default", "priority"],
  "connection": {
    "region": "us-east-1",
    "queue": "default",
    "prefix": "https://sqs.us-east-1.amazonaws.com/123456789012",
    "after_commit": false
  },
  "agent": {"enabled": true, "socket": "/run/cloud-agent.sock"}
}
```

```rust
use openrust::support::facades::Cloud;

let managed = Cloud::uses_managed_queues()?;
let priority = Cloud::is_managed_queue("priority")?;
let queue = Cloud::queue()?;
let name = queue.get_connection_name();
let normalized = queue.normalize_queue(Some("priority"))?;
```

```sh
./artisan queue:work cloud --queue=priority
```

Agent polling is enabled only for a matching single queue inside `queue:work`; ordinary callers and multi-queue workers use SQS. The agent receives `processed` or `released` results and owns SQS settlement. Result HTTP 4xx errors remain request errors; connection failures and HTTP 5xx are lost-agent errors. Unix agent transport is supported on Unix systems; other systems can use SQS directly. Shared credential caching and correlated exception reporting are not yet available; real hosted delivery requires separate acceptance.

Managed queue events are newline-delimited JSON sent to `MANAGED_CLOUD_LOG_SOCKET` (default `unix:///tmp/cloud-init.sock`). `tcp://host:port` is also supported. Events include `queued`, `started`, `processed`, `released` and `failed`; completion includes `duration_ms` and UTC microsecond timestamps. Transport errors return false and do not interrupt queue operations. A cancelled partial write closes that socket so the next event starts a clean connection.

`queue:work` daemon polling and stopping finish the current event; a retryable timeout emits `released` and exits 124 without acknowledging the SQS reservation. `--once` does not dispatch daemon stopping events. `Cloud::queue()?.processing_job_details()?` returns the current queue, attempts and start time inside a managed Worker, or `None` when no job is active. Concurrent workers keep separate processing state even when they share an application.

### Managed failed jobs {#managed-failed-jobs}

A terminal failure on the `cloud` connection emits a `failed_job` event with its UUID v7, payload, attempts and processing time. Other connections retain their configured failed-job storage. Hosted records are not duplicated into the ordinary failed-job table. The native error preview preserves up to 1001 Unicode characters; correlated exception IDs are not yet provided.

Retry a hosted download URL using the normal command:

```sh
./artisan queue:retry 'https://cloud.example.test/signed-failed-jobs'
./artisan queue:work cloud --queue=default
```

The download uses the application key ring and configured cipher. The `Cloud-Payload-Version` and `Cloud-Encryption-Cipher` headers contain the protocol version and cipher name, never the key. Version 1 pages use `data` and `links.self` / `links.next`; legacy single-record payloads remain supported. Pages are fetched lazily, only yielded records can be confirmed, and loaded confirmations are isolated to the current application execution. HTTP 403 stops immediately; other request errors use up to ten attempts with exponential delays starting at 500 ms.

The public native `foundation::cloud::FailedJobProvider::find` and the storage interface's `find_for_retry` return the formal retry stream, including composite page/record keys. The interface's single-record `find` rejects hosted URLs instead of truncating a page. Payloads contain native queued jobs; this does not execute serialized jobs from another language. Local protocol acceptance does not certify a hosted vendor deployment.

Ordinary failed records support filtered clearing and optional counts/pruning:

```sh
./artisan queue:flush --queue=emails --hours=24
./artisan queue:flush --queue=emails --hours=0.5
```

Retention hours can be fractional or negative. Literal `--hours=0` disables the age filter; `--hours=0.0` applies a cutoff at the current time. An explicitly empty queue still filters the empty queue name. Third-party storage implements `flush_queue` / `flush_before` to support filtered or absolute-cutoff clearing; unsupported combinations fail explicitly rather than deleting all records.

```rust
use openrust::queue::console::FlushFailedCommand;

// Set during your application's service-provider boot.
FlushFailedCommand::prohibit(true)?;
```

The prohibition is application-local, returns success with a warning, and is checked before resolving storage or applying retention values.
