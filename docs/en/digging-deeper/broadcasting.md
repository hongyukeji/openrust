# Broadcasting

Set `BROADCAST_QUEUE_CONNECTION` and `BROADCAST_QUEUE` for queued broadcasts. Both ordinary and typed events can override either setting independently. Immediate broadcasts bypass the queue. After the `booted` callbacks finish, the application checks the default broadcast connection and its queue settings. A supplied `broadcasting` section and its `connections` map must be objects. Invalid settings cause `StartupError::Broadcast`.

Native queued broadcasts use `broadcast.deliver.v1`. Workers show the event type or, for anonymous broadcasts, the broadcast name. Delivery runs at most three times, with delays of 1 and 5 seconds. Reverb HTTP 4xx responses stop retries except for 408, 409, and 429.

Reverb signs each batch of up to 100 channels separately. Only HTTP 2xx counts as success. A redirect or other error stops the remaining batches. A queue retry starts again with the first batch, so consumers should tolerate duplicate deliveries.

## Broadcast connections

Set `BROADCAST_CONNECTION` to the connection name defined in `config/broadcasting.rs`. The default `null` connection discards deliveries. The `log` driver writes the channel names, event name, payload, and originating socket to the application log.

Serialize `openrust::config::broadcasting::Broadcasting::from_env(env)` with `serde_json::to_value` for typed configuration. Its default `discard` connection drops deliveries like the skeleton’s `null`. Register `Reverb::new(app_id, key, secret).endpoint(origin)` with `add_connection`. Use an HTTP or HTTPS origin and a positive timeout (default: ten seconds). For proxy paths use `options` instead of `endpoint`.

A provider or a `booted` callback can resolve `BroadcastManager` and call `extend` with a driver name and constructor before the connection is first resolved. The manager passes the selected connection's configuration to that constructor. Drivers implement `Broadcaster` to deliver events and produce authorization responses.

## Authorizing channels

Register typed private channel handlers with `Routing::channels`. This registers POST `/broadcasting/auth` in the web middleware group with request forgery protection and scoped model bindings. Authorization responses use `Cache-Control: no-store, private`. Existing applications using `Broadcast::channel` with `with_broadcasting` retain their GET and POST authorization routes.

Reverb checks `socket_id` before invoking the authorization callback. Use two nonempty groups of ASCII digits separated by a dot, up to 200 bytes in total. A malformed socket ID or an empty private or presence channel name returns 400. Public and `private-encrypted-` channels cannot be authorized here (403). Body read errors retain their HTTP status.

A typed registration function takes `&mut Channels` and can register `channels.private("default-channel", || async { true })` or an asynchronous handler that receives `Params<T>`. The default authentication guard still applies.

For a custom authorization URL, create a `Channels` value, register its handlers, and pass it directly to `router.post("/channels/auth", channels).scope_bindings()`. Put the route in the appropriate middleware group. Its channel registry is scoped to that route's authorization request.

Channel handlers may also receive `Inject<T>` to resolve a service from the active application container, including alongside `Params<T>`.

Use `Section<T>` to read a typed configuration section in the same handler. It can be combined with `Params<T>` and `Inject<T>`.

For HTTP authorization, a handler can also take `Request` to read headers and channel parameters through `route` and `route_as`, or `Json<T>` to decode the subscription request body. Place the body extractor last, after the other arguments.

Use `Session` to read and write the current session, `Authenticated<U>` for the authenticated user model, and `Auth<U>` for typed authentication operations. Custom extractors implementing `FromRequestParts` can read the request metadata, and `Query<T>` reads typed query input.

The same handler can receive `EmailVerification<U>` for typed verification operations. With the Inertia feature and its middleware enabled, it can also receive `Inertia`.

For channel parameters that identify records, use `Bound<T>` or `request.model::<T>("room").await` with a route model. Both share the model lookup for the current authorization. Custom `FromRequest` extractors can also consume the body in the final argument position, within the same sixteen-argument limit as HTTP route handlers.

Private channel handlers can return `bool` or `openrust::Result<bool>`. A returned `false` denies the subscription. Application errors retain their HTTP status and error handling.

`Channels::presence` accepts an asynchronous handler returning `Option<Member>` or `openrust::Result<Option<Member>>`. Create the member with `Member::new(id, info)`. Use the authenticated identity as the ID and pass only information intended for other subscribers. Returning `None` denies the subscription.

Call `channels.via("reverb")` in the channel registration function to select the connection used for subscription authorization. Without this setting, the configured default broadcast connection is used.

Private and presence channels can register the same pattern independently. Drivers use `authorize_request_for_kind` to select the corresponding authorization rules.

Typed channel patterns use nonempty dot-separated segments. A parameter occupies an entire segment, such as `orders.{id}`. Invalid segments, duplicate parameter names, or duplicate patterns of the same channel kind fail registration.

Rules such as `orders.{id}` receive the authenticated user and named parameters. Return `ChannelAuthorization::Allowed` for an authorized private subscription or `ChannelAuthorization::Presence(data)` to expose the specified member data. Use `channel_with_options` to select the guard lookup order. Run `artisan channel:list` to inspect the registered patterns.

Use `channel_with_bindings` with `ChannelBindings::default().model::<Order>("order")` for `orders.{order}`. Implement `ChannelHandler::join_bound` and read the model with `models.get::<Order>("order")`. This uses the model’s route key, including a custom key such as a slug. A missing implicit model denies authorization with HTTP 403. Explicit router bindings registered with `Router::bind` or `Router::model` take precedence for the same parameter name. A missing explicit binding returns HTTP 404. Channel models are resolved independently of one another.

Overlapping rules run in registration order using the first matching pattern's guards. Return `ChannelAuthorization::Abstain` to try the next rule, or `Denied` to deny the request immediately.

## Defining broadcast events

Implement `ShouldBroadcast` and register the compiled type with `Dispatcher::register_broadcast::<E>()` in a provider. Normal event dispatch then queues the delivery. For an event implementing `ShouldBroadcastNow`, use `register_broadcast_now::<E>()` to deliver it synchronously.

`broadcast_on` selects public, private, or presence channels. `broadcast_as` and `broadcast_with` customize the name and payload. Defaults are the event's name and the fields explicitly returned from `broadcast_data`. A false `broadcast_when` skips delivery. The queue stores the serialized delivery data.

Mark an event implementing `ShouldDispatchAfterCommit` with `Dispatcher::mark_after_commit::<E>()` to defer its dispatch when a transaction is active. Queued broadcasts also honor `broadcast_after_commit` and the queue connection's `after_commit` setting. Use `EventContext::to_others(&request)` to forward the request's `X-Socket-ID` to the driver for exclusion.

## Sending anonymous broadcasts {#anonymous-broadcasting}

Use `Broadcast::on("news")`, `Broadcast::private("orders.42")`, or `Broadcast::presence("rooms.42")` to build an anonymous broadcast. `Broadcast::on` also accepts a list of channels. Set the wire name with `r#as`, the JSON payload with `with`, and the broadcast connection with `via`. Without a custom name, the wire name is `AnonymousEvent`.

Await `send()` for normal queue delivery or `send_now()` for synchronous delivery. `to_others(&request)` excludes the source socket when the request includes `X-Socket-ID`. Other sends include the source socket in the audience.

## Unique queued broadcasts {#unique-broadcasts}

Implement `contracts::broadcasting::ShouldBeUnique` and register the type with `Dispatcher::register_unique_broadcast::<E>()`. Uniqueness is scoped to the Rust event type and its `unique_id()`. Use `unique_for()` to set a lease in seconds and `unique_via()` to select a named cache store. The defaults are an empty ID, a lock with no expiration, and the default cache store.

The queue emits `UniqueJobSkipped` when a lock already exists. The lock remains held across retries and is released when the worker succeeds or the job fails permanently. Synchronous broadcasts do not take a uniqueness lock. Within an explicit Rust transaction, unique queue deliveries acquire the lock at commit. A rollback drops the pending delivery. An active transaction rejects an explicit `broadcast_after_commit() == Some(false)` on a unique delivery.

The built-in connections are `null` and `log`. Enable the [Reverb package](../packages/reverb.md) for a Pusher-compatible transport.

## User Authentication Routes

`Broadcast::user_routes(group, connection)` registers GET and POST `/broadcasting/user-auth` routes, with the web middleware group and CSRF exemption. Supply `None` for the default group or connection.

Register the request-aware callback with `Broadcast::resolve_authenticated_user_using`. Return a JSON object with a non-empty string `id` for the authenticated user, or no user for a guest. The user authentication route is separate from channel authorization. Named connections sign with their own credentials.

Configure pusher-js `userAuthentication.endpoint` as `/broadcasting/user-auth` and call `pusher.signin()`. With Echo, use the Pusher client at `echo.connector.pusher`. Reverb verifies the signature against the current socket ID and the original JSON string. The client signs in again after reconnecting. Bind targeted events through `pusher.user.bind(event, callback)`; signed server requests can send them to `#server-to-user-<id>`. A socket can subscribe only to its own authenticated user channel. The same flow works with Redis scaling.
