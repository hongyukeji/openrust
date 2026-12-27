# Webhook Client (Extension)

## Support status {#support-status}

The optional `openrust-webhook-client` package supplies named configuration, typed implementation factories, explicit callback routing, `WebhookController`, a manual `WebhookProcessor` and scoped database receipt storage. Applications provide the job dispatcher. The database receiver supports opt-in deduplication by verified event ID. Optional recovery scanning and private Storage disk references are available. A saved receipt and successful dispatch do not prove business completion. No public callback route is installed automatically.

## Enable and configure {#configuration}

Run `./artisan install:init --extensions=webhook-client --no-interaction` to enable this package and apply its migrations. Select `--extensions=webhook-client,webhook-server` to install both packages together. Add other application extensions to the same list as needed. For an application initialized with the standard `all` profile, run the Webhook command afterward.

Add `webhook-client` to the root application’s `[features].default` list, preserving existing features; package discovery registers `WebhookClientServiceProvider`. Other applications may depend on the crate and register that provider directly. Registration and boot do not query a database or contact a supplier.

The default profile is `default`, using the `Signature` header and a credential reference to `WEBHOOK_CLIENT_SECRET`. Supply that secret in the process environment or protected application `.env`. The package configuration stores the environment variable name, not the resolved secret. To customize, publish the template, add `mod webhook_client;` and `("webhook-client".to_owned(), webhook_client::load(env)?),` in `config/mod.rs`, then rebuild. Publication preserves existing customization unless `--force` is explicit.

```sh
./artisan vendor:publish --tag=webhook-client-config
```

To maintain the migrations in your application, run `./artisan vendor:publish --tag=webhook-client-migrations` and rebuild. The application's module-level migration declaration discovers the published source. The published migration functions receive a `&mut Transaction`. Keep the published filenames so the migration ledger and execution order stay the same. Already applied migrations keep their recorded state. A normal repeat publication preserves local edits.

When an application uses both packages, register the receive dispatcher and business Job in a provider shared by HTTP and Artisan. A receive Worker can read the persisted receipt and handle it with the application’s queue configuration. Choose a receive queue distinct from the outbound delivery queue so independent Workers can process the two stages.

## Available entry points {#available-entry-points}

### Validate untouched bytes {#signatures}

Apply the configured body limit while reading the HTTP stream, before creating `WebhookRequest`. Preserve the original body bytes and header values. The default validator uses HMAC-SHA256 and requires the exact lowercase hexadecimal signature. It does not sign the URL or timestamp and supplies no replay window. Duplicate signature headers are rejected.

When a reverse proxy terminates HTTPS, forward the request body and signature headers unchanged. Keep the proxy’s request size limit at least as large as the largest payload your application accepts.

The default body limit is 1 MiB; `with_max_body_bytes` accepts up to 16 MiB. A snapshot permits at most 128 header values and 64 KiB of combined header names and values. Configuration sources permit at most 128 profiles; names and revision labels are limited to 128 bytes and individual secrets to 8192 bytes. The HTTP transport may enforce lower limits.

Custom validators that sign the request target should attach the original `Request::uri()` with `WebhookRequest::with_uri`; query encoding is preserved.

```rust
use openrust::{foundation::Application, http::{HeaderMap, Method}};
use openrust_webhook_client::{
    DefaultSignatureValidator, Error, SignatureValidator,
    WebhookConfigRepository, WebhookRequest,
};

pub async fn verify_signature(
    app: &Application,
    headers: HeaderMap,
    original_body: Vec<u8>,
) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    let configs = app.make::<WebhookConfigRepository>().await?;
    let config = configs.get_config("default")?
        .ok_or(Error::InvalidConfig("name"))?;
    let request = WebhookRequest::new(Method::POST, headers, original_body)?;
    Ok(DefaultSignatureValidator.is_valid(&request, &config)?)
}

pub async fn receive(
    request: &WebhookRequest,
    config: &openrust_webhook_client::WebhookConfig,
    connection: openrust::database::Connection,
    scope: &str,
    job: std::sync::Arc<dyn openrust_webhook_client::WebhookJobDispatcher>,
    events: std::sync::Arc<dyn openrust::contracts::events::Dispatcher>,
) -> openrust_webhook_client::Result<openrust::http::Response> {
    use openrust_webhook_client::{DatabaseWebhookStore, WebhookProcessor, WebhookRuntime};
    let store = std::sync::Arc::new(DatabaseWebhookStore::new(connection, scope)?);
    let runtime = WebhookRuntime::new(store, job, events);
    WebhookProcessor::new(request, config, &runtime).process().await
}

pub fn register_routes() -> Result<(), openrust::routing::RoutingError> {
    use openrust::support::facades::Route;
    use openrust_webhook_client::{WebhookRouteOptions, WebhookRoutes};
    Route::webhooks("/callbacks/payments", WebhookRouteOptions::new().name("payments"))
}

pub fn register_dispatcher(
    container: &openrust::container::Container,
    dispatcher: std::sync::Arc<dyn openrust_webhook_client::WebhookJobDispatcher>,
) -> openrust_webhook_client::Result<()> {
    openrust_webhook_client::WebhookRuntime::register_job_dispatcher(
        container, "payments", move |_, _| Ok(dispatcher.clone()),
    )
}

pub async fn process_named(
    app: std::sync::Arc<Application>,
    config: std::sync::Arc<openrust_webhook_client::WebhookConfig>,
    request: &WebhookRequest,
) -> openrust_webhook_client::Result<openrust::http::Response> {
    use openrust_webhook_client::{WebhookProcessor, WebhookRuntime};
    let owner = app.clone();
    app.call(openrust::container::Callback::new(&[], move |_| async move {
        let runtime = WebhookRuntime::from_application(owner, config.clone()).await;
        Ok(match runtime {
            Ok(runtime) => WebhookProcessor::new(request, &config, &runtime).process().await,
            Err(error) => Err(error),
        })
    }), Default::default()).await?
}
```

`StandardSignatureValidator` uses the official `standardwebhooks 1.3.0` library with `webhook-id`, `webhook-timestamp` and `webhook-signature`. Supply a valid base64 or `whsec_` secret. Its five-minute timestamp window and multiple signatures in one header are supported; duplicate protocol headers are rejected. The library requires UTF-8 payloads. To suppress repeated deliveries of the same verified event, enable database event deduplication.

### Register callback routes and implementations {#routes}

Import `WebhookRoutes` to call `Route::webhooks(uri, options)` or `Route::webhooks_with(uri, options, configure)`. `WebhookRouteOptions::default()` uses the `default` configuration and `post`. Its `name` and `methods` builders select a different profile or method list. Registration accepts the exact lowercase values `get`, `query`, `post`, `put`, `patch`, `delete`; `HEAD` follows native GET routing, but `head` is not a registration option. Uppercase options and unsupported methods fail registration. Native OPTIONS negotiation and 405/Allow behavior remain in effect.

The webhook controller captures the original HTTP method before method overrides for signature validation and storage. Routing still uses the effective method. Before reading the body, the controller rejects more than 128 header entries or over 64 KiB of combined header names and values with 431, and full URLs over 8192 bytes with 414. Oversized bodies return 413.

In a custom handler, use `WebhookRequest::from_request(request, &config).await?` to capture the same snapshot as the controller, including the original query string and repeated headers. This only reads the request. Pass the snapshot to `WebhookProcessor` for signature verification, storage, and dispatch.

Cloning a `WebhookRequest` shares its immutable body. Signature checks and input parsing use the same original bytes. The snapshot is still buffered and subject to both the application and receiver size limits.

For handlers returning `HttpError`, use `.map_err(openrust_webhook_client::Error::into_http_error)?` after awaiting the snapshot or processor. This preserves HTTP read errors and maps a verified event conflict to 409. Handle any application-specific responses before applying this conversion.

Both the controller and manual `WebhookProcessor` reject original method names over 32 bytes (400) and URLs over 8192 bytes (414) before signature verification or dispatching unverified hints.

Place routes in the application’s existing API or web route registration. The underlying `Router` also has a `webhooks` extension when `WebhookRouter` is imported; call it within application route registration. Groups retain prefixes, names and middleware. `webhooks_with` allows native constraints, defaults and route middleware customization. The package does not disable CSRF. If a supplier uses a web route, explicitly exclude only that callback path through the application’s request-forgery configuration; unrelated web routes remain protected.

Configuration is selected from the router’s actual matched route name, not a custom Request route resolver or an account supplied in the URL/body. By default the name is `webhook-client-{name}`. `add_unique_token_to_route_name=true` appends a random eight-character suffix; this is naming, not authentication. Matching the fixed source, unique-token mode uses the first dot-separated name before that suffix; use names without dots in that mode.

Register custom implementations in the application Provider using `WebhookRuntime::register_signature_validator`, `register_webhook_profile`, `register_webhook_response`, `register_webhook_store` or `register_job_dispatcher`. Each factory receives the immutable `WebhookConfig` and the application’s `Container` and returns an `Arc` of the appropriate trait. Await `WebhookRuntime::from_application`; construction and processing use that application’s native context and restore the caller’s context afterward. The HTTP controller keeps request-dependent factories and processing inside one request lease; request handles must not escape that lease. Names are case-sensitive ASCII identifiers of at most 128 bytes, using letters, digits, `-`, `_`, `.`, `:`. A missing or wrongly typed binding fails; another application/account is never used as a fallback.

The corresponding profile fields are `signature_validator`, `webhook_profile`, `webhook_response`, `webhook_model`, `process_webhook_job`. Built-ins are validator `default`/`standard`, profile `process-everything`, response `default`, store `database`. The job dispatcher must be registered explicitly. `process_webhook_job` currently selects that dispatcher; native queued processing is available through `QueuedWebhookJob`. A database profile needs its trusted stable `scope` and optional named `connection` (`null` uses the application default). The published template leaves `scope` null and the job name empty so an unconfigured receiver fails instead of acknowledging a delivery. Select `signature_validator`, `webhook_profile`, `webhook_model` and `process_webhook_job` explicitly; missing required fields are rejected. Only `webhook_response` may be omitted or null to select the default.

For example, a profile named `payments` may use `scope="billing/site-a"`, `signing_secret={"env":"PAYMENT_WEBHOOK_SECRET"}`, the built-in default validator/profile/response and database store, and `process_webhook_job="payments"`. Put those fields in the published profile configuration and register the `payments` dispatcher in your Provider. For manual consumers, `WebhookConfig` also provides `with_signature_validator`, `with_webhook_profile`, `with_webhook_response`, `with_webhook_model`, `with_process_webhook_job`, `with_scope` and `with_connection` builders.

Validators, profiles and responses are constructed before processing. Stores are resolved only after validation and profile acceptance; a valid ignored event does not open storage. The job factory is checked for registration up front but constructs the dispatcher after saving and before clearing the old exception. Missing configuration and invalid signatures are ordinary errors: the default controller returns 500, matching the fixed package source, unless your [exception handling](../the-basics/errors.md) maps them differently. Body-limit failures remain 413. Earlier examples that call a validator directly can choose their own response policy.

The controller uses native `Request::body_bytes_with_limit`: raw bytes are retained, including when middleware has already parsed JSON/form input, and cached bytes must still satisfy the endpoint limit. Registered webhook routes use an 8 MiB raw-body limit, or the configured application request-body limit when explicitly set. Each endpoint's lower limit still applies. An earlier middleware read may already have consumed data up to its own limit; the smaller endpoint limit does not retroactively reduce that memory use.

When Axum mounts the application under a prefix, `WebhookRequest::uri()` retains the original callback path and query, including percent encoding and repeated parameters. The scheme and authority follow the framework's trusted-proxy configuration.

## Custom implementations and snapshots {#customization}

A factory can use `signature_validator_name()`, `webhook_profile_name()`, `webhook_response_name()`, `webhook_model_name()`, and `process_webhook_job_name()` to read the configured registrations. Runtime resolution uses the same names. An omitted response selects `default`.

Set `"observe_receipts": true` on a named receiving profile or call `WebhookConfig::with_receipt_observation()` to listen for the native `events::WebhookReceiptObserved` event. It carries only a fixed outcome and the elapsed processing time. The database store distinguishes new receipts, duplicates, and conflicts. Existing custom stores can keep their current methods. The event runs before the processor returns. A listener error leaves the response and committed records intact. Requests rejected during routing or body collection are outside the processor and produce no receipt observation.

Implement `SignatureValidator`, `WebhookProfile`, `RespondsToWebhook`, `WebhookStore` or `WebhookJobDispatcher` in another crate. `ProcessEverythingWebhookProfile` selects every request; `DefaultRespondsTo` produces `{"message":"ok"}`. `WebhookRuntime::new` accepts explicit dependencies. `WebhookRuntime::from_application` resolves the selected names through the current application’s typed factories; it does not evaluate class-name strings or use a global registry.

`WebhookConfigRepository::add_config` replaces a named configuration. Owned `Arc<WebhookConfig>` values retain their original revision and key snapshot. Unknown names return `Ok(None)`, and resolution errors remain errors. The provider binds the repository to the current HTTP, Artisan or Worker lifecycle; runtime additions do not leak into the next lifecycle. `WebhookConfig::new` accepts a runtime-injected secret, keeps it private and redacts Debug; do not serialize that secret into jobs or logs. `with_verification_secrets` adds at most seven previous keys for a total of eight in one profile.

Configuration caching keeps credential references. Each process resolves them from its immutable environment snapshot. After changing credentials, rebuild the configuration cache if enabled and restart long-running processes. Use a distinct environment variable for each retained revision.

Keep an old signed receiving profile in the top-level `retained_configs` list. Each entry uses the same `name`, explicit `scope`, and old `revision`, with `signing_secret` set to an environment reference such as `{"env":"WEBHOOK_BILLING_V1"}`. Set `retained_until` to the exclusive Unix deadline in seconds. `get_config_revision` resolves that exact combination while the profile remains active in the same scope. Live HTTP receipt uses the current `configs` entry and its own `verification_secrets` for any overlap.

### Store and dispatch a receipt {#receipts}

The database store saves parsed input after signature verification and profile acceptance. Use `call.payload(&store).await?` for JSON, form fields and query parameters. Body fields take precedence over query fields. Reads of pre-upgrade records return `None` for parsed input. Use `call.get_attachments(&store).await?` for native, keyed upload groups reconstructed from the saved original bytes. No server upload path is persisted. `store_attachments=false` disables the attachment view. The original multipart body still contains file bytes.

The provider registers the `webhook_calls` migration. Run `./artisan migrate` before using `DatabaseWebhookStore`. Supply a stable application/tenant scope of at most 128 bytes, shared by every node for that same scope. Reads and exception updates are scoped; a digest key prevents database collation from mixing differently cased scopes. This is storage isolation, not caller authorization: derive the scope from trusted application context.

`WebhookProcessor::process` validates, applies the profile, stores the receipt, clears the previous exception, dispatches the job, then creates the response. Invalid signatures dispatch the typed `InvalidWebhookSignatureEvent` before returning an error; that event gives trusted application listeners access to the request and configuration and has no automatic serializable diagnostic properties. Validator errors remain errors. Ignored valid requests only receive the configured response. Failed storage or dispatch does not return a success response. Dispatch errors leave a bounded, generic exception record, without arbitrary third-party error text or stack traces.

`models::WebhookCall` delegates `store_webhook`, `find`, `save_exception` and `clear_exception` to the store. It retains the exact raw body, request target supplied by `with_uri`, method, revision and selected headers, including duplicate and opaque header values. A stored record is not a verification token. `VerifiedWebhook` is created only by the processor after validation and profile acceptance. The database representation uses base64 for raw bytes; it is not encryption. Apply database access and retention controls.

No headers are stored by default. `with_store_headers(&["X-Source"])` selects names case-insensitively; `with_store_headers(&["*"])` explicitly stores all headers, including potentially sensitive values. The config-file equivalent is the string `"*"`, not an array containing `"*"`. Exception JSON is limited to 8192 bytes, request targets to 8192 bytes and stored methods to 32 bytes. Applications must redact manually supplied exception details.

Use `call.created_at()` for receipt creation and `call.updated_at(&store).await?` for its latest persisted change, both expressed in Unix seconds. A custom store can implement `WebhookStore::updated_at` when it tracks update time.

In a JSON request, an `attachments` property remains ordinary payload data.
#### Keep multipart attachments on a private Storage disk {#attachment-disk}

Set `attachment_disk` to a configured private disk name and run `./artisan migrate`. A manually constructed profile can use `with_attachment_disk("local")`. With attachment storage enabled, an accepted multipart request containing files is written as one private object. The receipt stores the disk, length and SHA-256 digest. The object name derives from the trusted scope and receipt ID. Workers verify length and digest when reading the original body and recreating native uploads. All workers must be able to read the same disk under the saved name.

For shared storage, configure `attachment_disk` to use the same S3 disk on every node. Use a private bucket and a backend that supports writing and verifying private object ACLs. SeaweedFS 4.53 with ACLs enabled passed the two-node acceptance tests. A storage outage fails a new attachment receipt before acknowledgment. Retrying after recovery preserves the original bytes.

The built-in S3 path requests a private ACL for each attachment. Use an ACL-enabled bucket for this path and keep its bucket policy and any access points private. A private object ACL can coexist with a bucket policy that allows anonymous reads. Before deployment, verify that the application can read a test object and that an unsigned request cannot. The built-in path rejects S3 buckets with `BucketOwnerEnforced`.

Established inline receipts and requests with `store_attachments: false` continue using database storage. On a confirmed database rollback, the receiver attempts to delete the staged object. A crash before commit or an uncertain storage failure can leave a staging record for cleanup. Receipt pruning removes an expired receipt and records its detached object for cleanup in the same database transaction.

Schedule `./artisan webhook-client:prune --scope=payments --attachment-staging` to delete detached objects and staging objects that have remained for at least one hour. Use `--pretend` to count candidates. A failed deletion leaves its staging record for retry after the lease expires and makes the command exit with an error. Keep the saved disk name mapped to the same private storage on receivers, workers and cleanup processes. Attachment cleanup also runs when receipt retention is disabled.

Stop Webhook writers before rolling back the attachment migration. The rollback refuses to remove live references or staging records.

### Process receipts in a Worker {#processing-jobs}

Implement `jobs::ProcessWebhookJob` to process a saved receipt. Optionally override `failed` to observe a native queue job’s terminal failure. The callback runs after queue settlement and receives a freshly loaded receipt, its store, and the queue error. Use the receipt ID to make external notification idempotent. In an application Provider shared by HTTP and Workers, call `QueuedWebhookJob::register` with the native `QueueManager`, a stable name, a store for the trusted scope and your handler. Register a `QueuedWebhookJob` dispatcher under the name selected by `process_webhook_job`. Use distinct registrations for distinct storage scopes. The Worker checks the receipt ID, scope, profile and revision against the stored record before calling your handler.

Set connection and queue on the dispatcher. The native `JobOptions` controls attempts, backoff and timeout. Assign business policy in your handler. The queued data contains the receipt identifiers. Workers open the saved record without using the receiver’s verification secret. Failed handler attempts save a generic receipt exception, and a subsequent attempt clears the previous diagnostic. Choose a Worker-backed connection. The dispatcher rejects built-in sync, null, deferred and background connections and requires the queue to return an enqueue result.

Override `ProcessWebhookJob::middleware` to return native queue middleware. Use the application’s named `RateLimited` policy for execution quotas and `WithoutOverlapping` with a stable scope key for shared locks. Middleware runs before receipt claim and business processing. When middleware releases a job, the receipt remains eligible for the next queue attempt. Configure a shared cache across Workers and count middleware releases when choosing the native job attempt budget.

### Limit accepted callback traffic {#verified-rate-limit}

Set `verified_requests_per_minute` to a positive integer on a profile with a configured `scope`. A request uses one slot after signature verification and profile acceptance, before receipt storage or queue dispatch. Invalid signatures and ignored requests leave this quota untouched. Verified retries consume slots, including retries of an event already received. Once the quota is exhausted, the receiver sends HTTP 429 with `Retry-After`.

The same scope and profile share a quota across configuration revisions. Point all replicas at the same database or Redis cache and cache prefix. A cache failure rejects the request before storage. For a manually assembled processor use `with_verified_requests_per_minute` on the configuration and `with_verified_rate_limiter` on its runtime. An omitted or null setting disables this quota.

### Commit the receipt with its database queue task {#atomic-database-queue}

Set `atomic_database_queue: true` on a profile, or use `with_atomic_database_queue(true)` for a runtime configuration. Use `DatabaseWebhookStore` and `QueuedWebhookJob` with the same application database connection. The receipt and native queue task commit together before the HTTP acknowledgment. Queue insertion failure rolls both back. Other drivers and distinct connection instances are rejected, even when they refer to the same database. The default remains off. This option closes the pre-enqueue process exit window for that deployment. Use verified event deduplication when the signing protocol supplies an authenticated event ID.

### Recover after committing the receipt {#dispatch-recovery}

Set `recover_dispatch: true` on the profile or use `with_dispatch_recovery(true)` in Rust. Run `./artisan migrate`. This mode commits the verified receipt and a dispatch intent together, then returns the configured HTTP acknowledgment. Leave `atomic_database_queue` off for this profile.

Register a leased handler with `QueuedWebhookJob::register_with_database_recovery` on the receiver, recovery process and Workers. Use the same handler name, receipt database and scope. Set an explicit durable connection and queue on the dispatcher with `on_connection` and `on_queue`. Set a positive job timeout at least two seconds shorter than the Worker lease. Built-in inline and failover connections are rejected. A durable direct connection such as Redis can run separately from the receipt database.

Schedule the bounded command for each receipt scope. Keep the stored queue connection name mapped to the same broker. Use `--database` to select a named receipt connection.

```sh
./artisan webhook-client:recover --scope=billing/site-a --limit=100 --pretend
./artisan webhook-client:recover --scope=billing/site-a --limit=100
```

Each recovery batch uses a shared 30-second budget for queue probes, replay authorization, and enqueueing. Each authorization or enqueue wait uses at most 15 seconds of that budget. When the budget runs out, the next run can claim any still-eligible intents left untouched by the current batch.

When a dispatch fails, the command reports counts for replay authorization, route decoding, and queue dispatch. It omits receipt IDs, route contents, and raw errors. A queue dispatch failure alone does not prove that the broker was offline.

Add `--backlog` to the preview for a JSON report. `ready` is capped by `--limit`. If `has_more` is true, at least that many records are ready. `oldest_ready_at` is the earliest eligible dispatch time in Unix seconds, or null when the scope has no ready record. The application can read the same report through `DatabaseWebhookStore::inspect_dispatch_backlog` without contacting the queue.

Failed dispatches keep their intent and return a failing exit status. A subsequent run may claim the intent after 60 seconds. If the queue accepts a task and the recovery process exits before clearing the intent, the next run may enqueue it again. Workers share the same receipt claim and completion state. Make business side effects idempotent to handle interruptions during processing.

#### Recover an overdue receipt after enqueue {#processing-recovery}

Redis failover may lose a job acknowledged by the old primary. Enable both dispatch and processing recovery to cover this case. Before charging a requeue attempt, the built-in Redis driver probes the target queue with a read. If the probe fails or takes longer than three seconds, the budget is preserved and the receipt becomes eligible again after 60 seconds. The same failed connection and queue are probed only once per scan. A successful probe cannot guarantee a successful write. Once a requeue starts, it consumes an attempt even if the acknowledgement is lost.

For a profile with `recover_dispatch: true`, set `"recover_processing": {"after_seconds": 300, "max_requeues": 2}` or call `with_processing_recovery(300, 2)?`. Run `./artisan migrate`. The delay accepts 60–86,400 seconds and the budget accepts 1–10 requeues. Both are captured at receipt time. Choose a delay that allows for normal queue backlog, retries and backoff.

The same scheduled command requeues an overdue unfinished receipt using its saved queue route. It skips active processing leases and future processing times. Each requeue claim spends one unit of budget, including a claim interrupted before queue confirmation. Budget exhaustion stops automatic requeues and leaves any already queued task eligible to run. Once the receipt is complete or stopped, the next recovery run removes the dispatch tracking row. `--pretend` only previews eligible dispatches. Processing can still repeat after a crash during a side effect, so handlers need business idempotency.

### Claim a receipt across Workers {#processing-lease}

Run `./artisan migrate` and register the handler with `QueuedWebhookJob::register_with_database_lease(&queue, name, store, handler, lease_seconds)`. The store must be an `Arc<DatabaseWebhookStore>`. Deploy the same registration to every Worker serving that queue during a coordinated restart. For example, use a 20-second job timeout, a 30-second lease and a database queue `retry_after` of 60 seconds. The lease accepts 3–86,400 seconds and requires a positive job timeout at least two seconds shorter than the lease. Allow additional time for database work and configure the queue’s reservation or visibility timeout to exceed the lease. A competing job is released through the native queue and can use an attempt from its configured budget.

An active lease permits one Worker to enter the handler. A completed receipt is acknowledged on redelivery without another handler call. A handler can explicitly release its job for another attempt. To stop on a business error, return `PermanentFailure` from `handle_outcome`, or call `context.fail_without_retry()` and return an error. The receipt and its current attempt are marked stopped, and a duplicate queue job is acknowledged without calling the handler again. After process exit, a reserved task can be reclaimed when both the queue reservation and the receipt lease expire. Make external effects idempotent using the receipt ID because a process can exit after an effect has occurred and before marking the receipt complete.

When the database queue exhausts a task's attempts after a forced Worker exit, another Worker records the failed task and calls `ProcessWebhookJob::failed`. The receipt keeps its own lease state. Retrying the failed job by ID with `./artisan queue:retry <id>` creates a fresh delivery that can reclaim the receipt once its lease has expired.

When both `hard_timeout` and `fail_on_timeout` are enabled, a timeout in the isolated executor also fails the queue task. The same receipt lease rules apply when you retry it.

The database records each lease attempt by receipt and generation. A completed, released, deferred, failed or stopped attempt records its outcome with the corresponding receipt change. If another Worker reclaims an expired lease after a crash, the previous attempt is marked expired. Attempt records contain timestamps and status and are retained with the receipt. Only the current lease holder can store the result. A delayed Worker from an earlier generation cannot replace a later completion or its diagnostic state.

In a cluster, use the same primary database for receipt claims on every Worker. Receipt lease deadlines use that database’s clock. Synchronize node clocks for any inbound signature validator that checks a timestamp.

When using SQS, configure the visibility timeout on the queue itself. It should exceed the receipt lease so a replacement Worker can reclaim the receipt when the message becomes visible again.

### Prevent stale snapshots from overwriting newer state {#snapshot-ordering}

For full snapshots with monotonically increasing nonnegative integer versions per resource, register the `openrust_webhook_client::WebhookVersionTable` migration on the business database. In your handler, read the resource ID and version from the verified body. Call `openrust_webhook_client::advance_version(&mut tx, call.scope(), call.name(), &resource, version).await?` inside the business transaction. On `true`, write the snapshot and commit both changes together. Roll back the entire transaction on failure. On `false`, skip the equal or older snapshot and acknowledge the job. Pruning receipts preserves the version records.

This permits gaps, so do not use it for deltas that must be applied in sequence. For external effects, stage an outbox message in the same transaction.

### Deduplicate a verified event {#verified-event-deduplication}

For a profile with `atomic_database_queue: true` or `recover_dispatch: true`, enable `deduplicate_verified_events: true` and run `./artisan migrate`. At runtime, use `with_verified_event_deduplication(true)` together with the corresponding dispatch option. The `standard` validator supplies the signed `webhook-id` and requires it to contain no periods in this mode. A custom validator can supply a stable ID through `SignatureValidator::verified_event_id` after verifying that the signature covers that ID. The default body-only HMAC validator supplies no event ID. The receiver rejects the deduplication mode if its validator cannot supply a valid ID. Configure a distinct scope or profile for each source account.

The database receives the event, stores its deduplication key and enqueues its job in the same transaction. The same ID and request content return the configured acknowledgment without a second receipt or job. Reusing an ID within the same scope and profile with a changed method, raw path/query, body or Content-Type returns HTTP 409. Signing timestamps, signatures and credential revisions may change between retries. A key is retained with its receipt, so retain receipts at least as long as the provider can redeliver. The mode is off by default.

### Deduplicate by request content when no stable ID is available {#body-deduplication}

Set `deduplicate_body_seconds` to 1–3,600 on a profile with `atomic_database_queue: true` or `recover_dispatch: true`, or use `with_body_deduplication(seconds)` with the corresponding dispatch option. Choose either this window or verified event ID deduplication for each profile. The receiver applies the window after signature verification and profile acceptance.

The window starts with the first accepted request, using the database clock. The fingerprint covers the HTTP method, raw path and query, original body and Content-Type. Identical requests within the window share one receipt and task. The next request after expiry can create a new receipt while earlier receipts remain available. Enable this mode only when identical legitimate requests in that window should be treated as retries.

### Defer processing until a record can be matched {#deferred-processing}

For jobs that can receive a notification before the matching business record exists, register the Worker with `QueuedWebhookJob::register_with_database_deferred_processing`. Use a native database queue on the same database connection as the receipt store. Set `DeferredProcessingPolicy { max_deferrals, max_age_seconds }` and keep the same lease, timeout and queue reservation settings described above. The policy accepts 1–1,000 deferrals and a maximum age of 2 seconds to 30 days, measured from the first deferral.

Override `ProcessWebhookJob::handle_outcome` to return `WebhookProcessingOutcome::Deferred { delay_seconds }` when the record is still missing. Use a positive delay that fits within the remaining budget. Return `Completed` after business processing, `RetryableFailure` to apply native retry settings, or `PermanentFailure` to stop. A deferral records the next processing time and enqueues a new job in one transaction. The new job has its own queue attempt budget. The receipt remains pending until a Worker completes it or the deferral budget expires. Do not call `JobContext::release` when returning `Deferred`.

When the application associates the business record, it can call `QueuedWebhookJob::wake_deferred(&store, queue, receipt_id)` to make a pending receipt eligible immediately. Pass the store for the trusted scope and the application’s `Arc<QueueManager>`. The method uses the destination and handler saved with the deferral. It returns `true` when it schedules an early wake-up, or `false` when the receipt is already due, settled, or outside that scope.

With `recover_dispatch: true` and a separate queue backend, use `QueuedWebhookJob::register_with_database_recovery_and_deferred_processing`. The receipt transaction records the deferral and its next dispatch intent. The scheduled `webhook-client:recover` command dispatches it when due. An early wake-up updates that intent even when the broker is offline. The command retains enough state to stop expired deferrals even if the broker loses an acknowledged wake-up task and lost-task requeues are disabled. Reaching a deferral time or waking it early creates a new queue task with its own attempts and leaves the receipt’s deferral and optional lost-task requeue budgets in place.

When a processor returns `Deferred`, it can supply a 32-byte digest through `ProcessWebhookJob::deferred_key`. Once the business record is ready, call `QueuedWebhookJob::wake_deferred_by_key(&store, queue, &key)` with the same digest. It wakes up to 32 matching receipts in the current store scope using their saved destinations. Include the relevant account or tenant in your digest if the store scope is shared.

### Inspect receipt processing {#receipt-diagnostics}

Run `webhook-client:inspect` for one authorized scope. The summary shows the receipt state, profile revision, timestamps, processing and replay generations, and whether a stored exception exists. For leased processing, it distinguishes active and expired leases, deferral, completion, and a stopped receipt. An unleased receipt can remain `received` after its application handler succeeds.

~~~sh
./artisan webhook-client:inspect <receipt-id> --scope=payments
./artisan webhook-client:inspect <receipt-id> --scope=payments --attempts --limit=25
~~~

Use `--attempts` to page by processing generation. Pass the returned `next_after` to `--after` for the next page. The service methods `DatabaseWebhookStore::inspect_receipt` and `inspect_processing_attempts` provide the same information to authorized application code. Outputs omit the receipt body, URLs, headers, and exception details.

### Inspect and replay receipts {#replay-exhausted}

Run `./artisan migrate` and upgrade all Webhook workers before enabling replay. `webhook-client:exhausted` lists receipt identifiers and metadata in a trusted scope, with a limit of 1–500. It selects acknowledged durable dispatches whose automatic requeue budgets and waiting windows have elapsed, and whose receipts have no active lease, scheduled deferral or terminal state.

Register your application’s `ReplayPolicy` in the Provider used by the command, dispatcher and workers. The policy authenticates the operator from trusted application context, validates the receipt’s scope and current profile or credential revision, and grants limits of 1–10 replay generations and a 60–86,400 second lifetime. `--actor` and `--reason` are audited inputs to that policy.

Set `require_replay_revision` to `true` to additionally require a resolvable revision when requesting replay, dispatching it and consuming it. A missing, expired or out-of-scope revision prevents replay. The application's `ReplayPolicy` remains responsible for current authorization during a deployment and for emergency revocation.

```rust
use openrust_webhook_client::replay::{self, ReplayPolicy};

pub fn register_replay_policy(
    container: &openrust::container::Container,
    policy: std::sync::Arc<dyn ReplayPolicy>,
) -> openrust_webhook_client::Result<()> {
    replay::register_policy(container, policy)
}
```

```sh
./artisan webhook-client:exhausted --scope=billing/site-a --limit=20
./artisan webhook-client:replay <receipt-id> --scope=billing/site-a --actor=operator-id --reason="Receipt reviewed"
./artisan webhook-client:recover --scope=billing/site-a
```

A successful request records one new generation and makes its intent available to `webhook-client:recover`. That command and the worker check the application policy again. Earlier queued generations cannot claim the receipt. Replay keeps the original receipt ID, verification history and payload. Audit entries follow the receipt’s retention, and business side effects still require idempotency.

For a terminal business failure recorded by a recovery worker, use `webhook-client:inspect` to review the receipt and `webhook-client:replay` to request another generation. This covers an explicit permanent failure and a business failure confirmed by the native queue after its last retry. Implement `ReplayPolicy::authorize_terminal` to allow this source explicitly. Dispatch and execution consult the same method, and the earlier failed attempt remains in the receipt history.

If the last automatic redelivery is still awaiting confirmation, wait for its dispatch lease to expire and run `webhook-client:exhausted` again. Once replay is accepted, a late confirmation from the previous generation cannot cancel the new dispatch. Old and new messages may coexist in the queue. Use `webhook-client:inspect` to check the receipt’s generation and processing state before taking further action.

### Prune old receipts {#retention}

The package’s `delete_after_days` defaults to 30. Set it to `null` to disable retention cleanup. The application chooses when to run the Artisan command, for example from its scheduler. Use the trusted receipt scope and optionally select a named database connection with `--database`.

```sh
./artisan webhook-client:prune --scope=billing/site-a --pretend
./artisan webhook-client:prune --scope=billing/site-a --limit=100
```

The database store prunes receipts whose creation and terminal timestamps are both outside the retention window. Pending receipts, active leases and receipts without a terminal marker are retained. Receipt deletion also removes the associated event keys and processing attempts. Each command processes up to 500 records. `WebhookCall::prunable` previews candidate IDs through the storage adapter.

To prune the database profiles together, preview with `./artisan model:prune --model=openrust_webhook_client::models::WebhookCall --pretend` and remove `--pretend` to run. The model command reads the scopes and named connections declared on active profiles that use the built-in database store. It prunes in batches of at most 500. Use the package command when targeting a single scope or collecting detached attachment objects.

### Lookup hints from unsigned callbacks {#unverified-hints}

For a supplier that supplies no signature, explicitly set `unverified_hint_receiver` to an implementation registered with `WebhookRuntime::register_unverified_hint_receiver`. The receiver gets an `UnverifiedHint`. The default verifier requires its signature header to be absent for this path. The Standard verifier requires all three protocol headers to be absent. Signed requests follow the normal verification and response path. Custom verifiers with other signature fields can override `SignatureValidator::has_signature`. The built-in receiver uses the profile’s configured `scope`.

Use `QueuedWebhookHint` with a database queue on the same connection as the hint store. Supply a `WebhookHintPolicy` that resolves only tasks already registered for the trusted scope, and a separate `ProcessWebhookHint` that checks the task again before looking it up. Configure a shared cache limiter across application nodes. The built-in adapter charges 1–600 requests per minute per scope and profile as configured. Accepted hints and unrecognized tasks return the same HTTP 202 response. Hint rows contain the local task reference and expire for processing after five minutes. Workers claim each hint once and get a 15-second task timeout.

After checking registration, the worker calls `ProcessWebhookHint::handle_registered`. By default it calls `handle` and returns `HintOutcome::Completed` on success. Return `HintOutcome::Ignored` if the task becomes ineligible before the write. Errors still result in `failed`.

A running hint is bound to the connection, queue, queue record ID and attempt number. The claim digest preserves field boundaries even when names contain colons. A failure callback from a duplicate delivery or a different attempt cannot fail that running hint. For an existing development database, add a nullable `claim_key` string column of length 64 to `webhook_hints` before starting workers.

The worker checks the claim, local task ID and expiry against the write database after `is_registered` returns, including negative results and errors. An expired hint becomes `expired` without calling `handle_registered`. Only the current holder can settle the same task. A stale result cannot overwrite a terminal status or trigger a new queue failure.

`WebhookHint::expires_at()` returns the exclusive deadline in Unix seconds from the inbox database. Check it again in the business update if processing can take time. The queue payload still contains only the hint ID and revision.

Hint jobs fail on timeout. The queue failure hook marks only matching `pending` or `running` hints as `failed`, preserving terminal outcomes. A forced process exit can prevent the hook from running, so keep pruning expired hints.

The lookup handler validates the supplier response in its own domain. The original notice stays an unverified hint. The hint transport carries the receipt ID and revision. The trusted receipt and processing queue continue to handle verified callbacks.

After a worker interruption, preview unfinished hints with `./artisan webhook-client:recover --scope=billing/site-a --lookup-hints --pretend`. Remove `--pretend` to mark expired `pending` hints as `expired` and `running` hints as `failed` 60 seconds after expiry. This does not replay hints or enqueue jobs. Inspect the results before pruning.

Use `./artisan webhook-client:inspect HINT_ID --scope=billing/site-a --lookup-hint` to see the status, expiry, profile and revision without the business task ID. `recoverable` means the hint is eligible for cleanup by the recovery command, not for replay. Missing and out-of-scope IDs return JSON `null`.

Schedule `./artisan webhook-client:prune --scope=billing/site-a --lookup-hints` to remove expired hint records in that scope. Use `--pretend` to count candidates and `--limit` to set the batch size. Running hints retain a 60-second grace period after expiry so a worker can finish. The command leaves verified receipts and the domain tasks in place.

### Retain verification evidence {#verification-audit}

Set `verification_audit: true` on a profile with a trusted `scope` and run `./artisan migrate`. The database connection follows the profile’s `connection`. The audit records the validator and policy names, profile revision, UTC minute, and a classification with a fixed reason. The revision is the configured label for the credential set, so update it when the set changes.

The audit keeps one observation per scope, profile, revision, validator, policy and reason in each minute. It records the trust decision before business processing. A valid signature, an unsigned hint, or a rejection produces a distinct classification. The audit stores only these metadata fields. When audit writes fail, the enabled receiver returns an error rather than continuing to business processing.

```sh
./artisan webhook-client:prune --scope=billing/site-a --verification-audit --pretend
./artisan webhook-client:prune --scope=billing/site-a --verification-audit
```

This cleanup uses the package’s `delete_after_days` setting and applies only to verification evidence.

## Scope {#scope}

Use the existing [HTTP client](../digging-deeper/http-client.md) and [queues](../digging-deeper/queues.md) for application networking and jobs. Recovery covers dispatch of committed receipts. Backends and deployments require their own operational validation.

### Single host and replicas {#deployment}

Point every replica at the same writable PostgreSQL or MySQL database. Use the database queue for atomic receipt and enqueue, or configure durable dispatch recovery when jobs go to Redis. Keep the queue names, application key, and authorized profile revisions consistent across HTTP nodes and Workers. Use private storage accessible to all Workers for persisted attachments. The local acceptance runs used a shared directory and independent node directories on one host. Validate your shared storage and deployment before using replicas across hosts.

A receipt configured for durable dispatch recovery can be acknowledged during a queue outage once its database commit succeeds. Schedule recovery on the selected queue connection. When the receipt database is unreachable, the request fails so the sender can retry.

For a compatible rolling upgrade, keep the handler names, database, queue and scope consistent across both versions. Regenerate the configuration and route caches for each instance before returning it to the load balancer.
