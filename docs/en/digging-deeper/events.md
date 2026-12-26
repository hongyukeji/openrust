# Events

Packages can use `registrar.events().listen(listener)` or discover only listeners with `registrar.events().discover(env!("CARGO_CRATE_NAME"))`. Full crate discovery shares the same per-application discovery record. The `with_events` callback runs before providers boot, so its listeners can observe events dispatched from `boot`.

With the `inertia` feature, implement `broadcast_props()` on a manual `broadcast::Broadcast` implementation to include live Inertia props. Return a JSON object keyed by prop name, such as `account.status`. Immediate and queued broadcasts carry the same prop envelope.

Use `broadcast::event(value).to_others().await?` to exclude the originating socket. The current request's `X-Socket-ID` must contain two digit sequences separated by a dot. Outside a request, use `.except_socket("123.456")`. Set the broadcaster with `.via(...)` and the delivery job's queue connection and name with `.on_connection(...)` and `.on_queue(...)`. Otherwise the job uses `broadcasting.queue_connection` and `broadcasting.queue` when configured.

Send a named message directly to a channel with `broadcast::public`, `broadcast::private` or `broadcast::presence`. The payload must serialize to a JSON object. `send` queues delivery after the active transaction commits, while `send_now` publishes immediately. Both accept the same socket and connection options. These messages have no local event identity and can be inspected with `BroadcastFake::broadcast_named`.

```rust
broadcast::private("exports.42")
    .send("export.progress", serde_json::json!({"percent": 75}))
    .to_others()
    .await?;
```

Use `#[derive(event::Event)]` and `#[event(broadcast(private = "orders.{id}", name = "order.updated"))]` to declare typed broadcasts. Channel placeholders may reference private fields, and model fields format as their configured route key. For example, `private = "orders.{order}"` uses the `Order` model's route key. The payload includes public fields, supports `#[event(rename = "order_id")]`, and omits `#[event(skip)]` fields. Add `immediately` to send through the broadcaster without a delivery job. For dynamic channels, use `#[event(broadcast)]` and implement `openrust::broadcast::Broadcast::broadcast_on`. Typed broadcasts wait for an active transaction to commit. Returning false from `broadcast_when()` or returning no channels skips delivery while local listeners still run. An invalid payload or failed immediate delivery stops dispatch before listeners run. A later listener failure leaves the successful delivery intact.

Call `event::dispatch_background(event)?` or the derived `.dispatch_background()?` method to start an in-process event task. It inherits the caller's application scope and tracing span. All listeners, including those marked `at_dispatch`, wait for the active transaction to commit. A rollback discards the event. Application shutdown rejects new background dispatches. On the HTTP server, in-flight requests and admitted background work share `server.shutdown_timeout` seconds (20 by default) from the shutdown signal. At the deadline, unfinished work is cancelled.

Register additional typed listeners with `Application::configure_at(base_path).with_events(|events, config| { ... })`. The callback receives the application dispatcher and final configuration. Provider listeners register first, followed by the discovered `app` listeners and then the builder callbacks in declaration order. Existing compiled `DiscoverEvents` manifests use `with_event_manifest`.

The typed `openrust::event` API accepts events with `Queueable` fields for queued listeners. Implement `QueuedListener`, register the listener with `Dispatcher::listen_queued::<L>()` during application boot, and dispatch with `event::dispatch(event).await?`. The listener runs through the queue worker, restores models from storage, and evaluates `should_queue` after the active transaction commits. In tests, use `queue::fake()` to inspect `Queued<L>` or `RunsJobs::job(Queued::<L>::new(event))` to execute one attempt.

For registry-based listeners, use `ListenerRegistry::listen_queued::<Created<M>>()` with `Created::<M>::event_name()` or the corresponding `Updated<M>` API. Both default to dispatch after commit. The worker reloads the model without its previous relationships. An invalid payload reported during event restoration is not retried.

`Deleted<M>` cannot be queued because the worker cannot reload a deleted row. Use a non-queued listener to capture the values you need and dispatch a separate job with those values.

If a model is missing when the worker restores the event, it deletes the job without running the listener. Set `fail_when_missing_models: true` in `QueuedListenerOptions` to record a failure instead. Existing struct literals must specify the new field or use `..Default::default()`.

Register asynchronous typed listener functions receiving `Event<T>` and optional injected services or configuration sections through `event::Dispatcher::current()?.listen(handler)`. These listeners run after the active transaction commits. Use `listen_at_dispatch(handler)` to execute inside the transaction. Outside a transaction, listeners execute in registration order.

For a regular typed event inside a transaction, all immediate listeners must succeed before dispatch schedules the broadcast and remaining listeners. Even if the caller catches a listener error and commits, the failed dispatch leaves no pending broadcast or ordinary typed listeners. After commit, broadcasting precedes the remaining listeners.

Declare a typed event with `#[derive(openrust::event::Event)]` and dispatch its value with `.dispatch().await?`. Use `#[event(at_dispatch)]` on the event type for synchronous listeners to execute at dispatch time. Declare asynchronous listener functions with `#[event::listener]` or `#[event::listener(at_dispatch)]`. The application event service discovers listeners in the `app` crate on boot. For other crates, call `event::Dispatcher::discover("crate_name")` on the application dispatcher. Each crate is discovered once per application.

Declare a queued listener as an async function or an inherent `impl` using `#[event::listener(queued, queue = "people", tries = 2)]`. The event type must implement `Queueable`. A queued function receives `Event<T>`, optional injected services or configuration sections, and an optional `&Attempt`. The `impl` form declares `async fn handle` and may customize `should_queue`, `failed`, `middleware`, and `debounce_id` (with `debounce_for`). Use `connection` and `delay` to select dispatch settings. The macro registers the corresponding queue worker handler independently of event discovery.

Listen for `openrust::model::{Created, Updated, Deleted}` with a concrete model type, such as `Event<Created<User>>`. Queued listeners for `Created` and `Updated` reload the row by key. Queued updates retain changed column names, not their values. Handle `Deleted` synchronously and pass any required values to a separate job. Wrap a future in `model::without_events(future).await` to suppress model events in the current task while keeping write hooks active.

Keep the `event::fake()` guard alive through commit. A matching model event is recorded even if no listener is registered. Inside a transaction the fake records it only after the outermost commit; a rollback discards the pending record.

For `event::dispatch`, `#[event(at_dispatch)]` on the event runs queued listeners’ `should_queue` checks immediately, even inside a transaction. The queue connection can still defer enqueueing until commit. Without this marker, the check waits for commit and is skipped on rollback. `dispatch_background` always waits for commit.

## Generating Events and Listeners {#generating-events-and-listeners}

Generate event and listener modules with Artisan. Add `--event` to type the handler, `--queued` to dispatch through a queue, and `--test` to generate a matching feature test for a listener. Existing files are preserved unless you pass `--force`.

```sh
./artisan make:event OrderPlaced
./artisan make:listener LogOrder
./artisan make:listener RecordOrder --event=OrderPlaced --test
./artisan make:listener QueueOrder --queued
./artisan make:listener NotifyOrder --event=OrderPlaced --queued
```

Pass a PascalCase event name such as `OrderPlaced`, an application-qualified name such as `App/Events/OrderPlaced`, or a Rust path such as `crate::app::events::order_placed::OrderPlaced` to `--event`.

Declare the generated files in your Rust module tree and pass `openrust::foundation::events::DiscoverEvents::new(&[register_orders])` to `with_event_manifest` in your application builder. The queued listener without `--event` takes the event type at registration. Generated events derive Serde serialization for use in the queue.

```rust
use crate::app::{
    events::order_placed::OrderPlaced,
    listeners::{log_order, notify_order, queue_order, record_order},
};
use openrust::events::{EventResult, ListenerRegistry};

fn register_orders(registry: &mut ListenerRegistry) -> EventResult<()> {
    log_order::register(registry, OrderPlaced::NAME)?;
    record_order::register(registry, OrderPlaced::NAME)?;
    queue_order::register::<OrderPlaced>(registry, OrderPlaced::NAME)?;
    notify_order::register(registry, OrderPlaced::NAME)
}
```

## Registering listeners and subscribers

Declare event registration functions in your application and pass them to `with_event_manifest(DiscoverEvents::new(&[register_orders]))`. The application loads this compiled manifest during boot. Implement `Subscriber` and call `Event::subscribe` to register related listeners together. Use `./artisan event:list --event=orders --json` to inspect the resulting registrations.

Register a listener type with `registry.listen_class::<OrderListener>("orders.created", Delivery::Sync)?` in the manifest, or use `Event::listen_class` in the application scope. Bind the type with an application container factory, such as `bind_async` for asynchronous dependencies. The dispatcher resolves it when the event reaches that listener, using the owning application's container. A missing binding fails the dispatch. With `Delivery::AfterCommit`, dispatch resolves the instance immediately and a successful commit invokes it.

For dynamic discovery, implement `ShouldBeDiscovered` and attach the listener registration with `with_listener`. Pass the resulting manifest to `with_event_manifest(discover_events())`. During boot, the policy reads the current application and decides whether to include that listener. Returning an error aborts the manifest registration. Manual registration through `Event::listen` is independent of discovery.

```rust
use std::sync::Arc;

use openrust::{
    contracts::events::{Event, Listener, ShouldBeDiscovered},
    events::{
        Delivery, EventContext, EventError, EventFuture, EventResult,
        ListenerRegistry, ListenerResponse, NamedEvent,
    },
    foundation::{Application, events::DiscoverEvents},
};

struct OrderListener;

impl ShouldBeDiscovered for OrderListener {
    fn should_be_discovered(app: &Application) -> EventResult<bool> {
        app.environment(Some("production".into()))
            .map(bool::from)
            .map_err(EventError::Unavailable)
    }
}

impl Listener for OrderListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event.downcast_ref::<NamedEvent<u64>>()
                .ok_or(EventError::InvalidPayload)?;
            Ok(Some(ListenerResponse::Value(Box::new(*event.payload()))))
        })
    }
}

fn register_orders(registry: &mut ListenerRegistry) -> EventResult<()> {
    registry.listen("orders.created", Arc::new(OrderListener), Delivery::Sync)
}

fn discover_events() -> DiscoverEvents {
    DiscoverEvents::new(&[]).with_listener::<OrderListener>(register_orders)
}
```

### Event discovery in production {#event-discovery-in-production}

Event caching is an optional deployment optimization. On startup, the application uses cached decisions for conditional listeners when the cache matches the compiled manifest. With a missing, malformed, or mismatched cache, it evaluates the conditions again without writing a file. Manual listeners and unconditional registrations run as usual.

Run `./artisan event:cache` in the deployment environment to write the discovery decisions to `storage/framework/cache/events.json`. Set `APP_EVENTS_CACHE` to an absolute path or a path relative to the application root. Export it in the service environment when using cached configuration. After boot, `get_cached_events_path()` returns the resolved path. Refresh the cache after deploying a new build or changing discovery conditions. Run `./artisan event:clear` to delete the file and use live conditions on the next startup.

For model lifecycle handlers, register an [Eloquent observer](../eloquent/getting-started.md#observers) during provider boot.

## Dispatching events

Call `Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?` or dispatch a type that implements `contracts::events::Event`. Exact registrations run in registration order, followed by matching wildcard groups. `ListenerResponse::Stop` stops propagation. `Event::until` returns the first listener response.

Typed events may declare shared contract names through `Event::interfaces()`. Register a listener under a contract name with `Event::listen`. For example, an order event can return `&["orders.lifecycle"]` to share a listener with other order events. These exact contract listeners run after the event’s exact and wildcard listeners, in the declared contract order. Each handler receives the original payload. Wildcard matching uses the dispatched event name.

## Dispatching after a database transaction

Pass the active transaction to `Event::dispatch_in_transaction`. Use `Delivery::AfterCommit` for a single listener, or implement `ShouldDispatchAfterCommit` and call `Event::dispatch_after_commit` to defer the entire event. A successful savepoint keeps its callbacks for the outer commit. Rolling back discards callbacks from the affected scope. Without an active transaction the listener runs immediately. A callback error after commit is reported as `DatabaseError::AfterCommit`.

See [observers and database transactions](../eloquent/getting-started.md#observers-and-database-transactions) for model-specific callbacks.

## Deferring events {#deferring-events}

Use `Event::defer(None, async { … })` to collect events and deliver them in order when the callback returns `Ok`. Pass `Some(&["orders.created"])` to defer selected event names. Returning an error discards pending events. The scope belongs to the current async task and application. For dispatch with an explicitly supplied database transaction, use the transaction APIs above.

When you call the HTTP kernel within a deferred scope, you can select `RequestReceived::NAME` and `RequestHandled::NAME` from `openrust::foundation::http::events`. The kernel captures those events at request entry and response preparation, respectively. Listeners registered before the callback returns can receive the deferred events.

## Testing {#testing}

For typed events, install `event::fake()` inside the application scope and retain the returned `EventFake` while exercising the consumer. By default it records all typed events. Chain `only::<E>()` and `except::<E>()` to select and exclude types. Use `dispatched::<E>()` for a snapshot of typed payloads and `assert_dispatched`, `assert_dispatched_where`, `assert_dispatched_times`, `assert_not_dispatched`, `assert_not_dispatched_where`, or `assert_nothing_dispatched` to check the recorded dispatches. The fake suppresses listeners, queue jobs and typed broadcasts. Dispatches in a transaction are recorded after commit, unless the event declares `#[event(at_dispatch)]` for synchronous dispatch. Background dispatches are recorded after admission and, within a transaction, after commit. Rollback discards deferred events. Dropping the fake restores the previous application-level fake.

HTTP requests, Artisan commands and application scopes share the same active typed event fake. Separate application instances have independent recordings.

Use `broadcast::fake()` to record typed broadcasts while allowing event listeners to run. `BroadcastFake::broadcasted::<E>()` and `broadcast_named` return snapshots containing the wire name, channels, JSON payload, excluded socket, connection and whether delivery would use the queue. Use the `assert_broadcasted`, `assert_broadcasted_where`, `assert_broadcasted_times`, `assert_not_broadcasted` and `assert_nothing_broadcasted` methods to check the records. The event fake also suppresses the broadcast itself when installed for that event type.

Concurrent requests share the active broadcast fake of their application. Dropping a nested fake restores an enclosing live fake, and separate applications maintain independent records. Broadcasts with Inertia live properties include the same `__inertia` payload in the fake as in actual delivery.

`TestApp::fake_events` records selected dispatches in the fixture. Inside an active application scope you can also use `Event::fake`. Use an empty slice to select every event. Pass exact event names to limit the fake, or call `except` to let selected events reach their listeners.

```rust
use openrust::{
    contracts::events::Dispatcher as _,
    events::{Dispatcher, EventContext, NamedEvent},
    testing::TestApp,
};
use std::sync::Arc;

#[tokio::test]
async fn records_order_events() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| builder)?;
    let fake = app.fake_events(&["orders.created"]).await?;
    let dispatcher = app.app().make::<Dispatcher>().await?;
    dispatcher.dispatch(
        Arc::new(NamedEvent::new("orders.created", 42_u64)),
        &mut EventContext::new(),
    ).await?;

    fake.assert_dispatched_times("orders.created", 1)
        .assert_not_dispatched("orders.cancelled");
    Ok(())
}
```

Faked events skip listeners, queueing and broadcasting. Events deferred until commit are recorded only after that commit. Rollback discards them. `dispatched` exposes recorded payloads for typed inspection. The fake lasts for the fixture or until another fake is installed.

An all-events fake also records database transaction lifecycle events, such as `TransactionBeginning` and `TransactionRolledBack`. To check that rollback discarded a deferred application event, select that event when installing the fake or use `assert_not_dispatched` with its name.

### Scoped event fakes {#scoped-event-fakes}

In an application scope, `Event::fake_for` runs an async callback with a temporary fake and returns the callback's result. An empty list selects every event. `Event::fake_except_for` instead allows the listed events to reach their listeners and fakes the rest. Use `Event::fake_except` for the same selection across the application until another fake is installed.

```rust
use openrust::{events::NamedEvent, support::facades::Event};

let order_id = Event::fake_for(
    async {
        Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?;
        Ok(42_u64)
    },
    &["orders.created"],
).await?;
assert_eq!(order_id, 42);
```

The scope follows the callback's future for its dispatcher. A nested scope restores the outer fake when it ends, including on error or cancellation. Concurrent requests and independently spawned tasks use their own scope or the application-wide fake.

### Matching event payloads {#matching-event-payloads}

In an application scope, `Event::fake_when` selects events by exact name or by a predicate that receives the event. `Event::fake_for_when` uses the same selector inside an async callback. An empty name list leaves selection to the predicate. `except` and `except_when` let matching events reach their ordinary listeners even when selected by the fake.

```rust
use openrust::{contracts::events::Event as Payload, events::NamedEvent, support::facades::Event};

let is_priority = |event: &dyn Payload| {
    event.name() == "orders.created"
        && event.downcast_ref::<NamedEvent<u64>>()
            .is_some_and(|order| *order.payload() >= 42)
};
let fake = Event::fake_when(&[], is_priority)?;
Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?;
Event::dispatch(NamedEvent::new("orders.created", 17_u64)).await?;

fake.assert_dispatched_once("orders.created")
    .assert_dispatched_where("orders.created", is_priority)
    .assert_not_dispatched_where("orders.created", |event| !is_priority(event));
```

Use `dispatched_where` to read matching payloads in dispatch order. The `Where` methods take a predicate while the name-only methods retain their existing signatures.

## Pushed events

`Dispatcher::push(Arc<dyn Event>)` stores an event; `flush(name, context)` dispatches its `_pushed` listeners. Repeated flushes dispatch again until `forget_pushed` clears registrations. This differs from `defer` and after-commit dispatch. Stored events are isolated by request/queue scope; clearing a scope does not delete another request’s shared listeners.
