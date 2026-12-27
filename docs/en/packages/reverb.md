# Reverb

Redis metrics return HTTP 503 if an expected reply is missing, invalid or late. A publish request with `info` may already have delivered the event before metrics failed. Do not retry it blindly.

The signed `POST /apps/{app}/users/{user}/terminate_connections` endpoint closes matching presence connections and sockets authenticated through `pusher:signin`, even without a channel subscription. Other applications are unaffected.

Redis removes a presence member on unsubscribe or disconnect only if the subscription ID still matches. Delayed cleanup cannot remove a newer subscription.

Redis lease refreshes use the subscription ID. A delayed refresh result cannot disconnect a newer subscription on the same socket and channel.

Redis presence subscriptions become active only after the first acknowledgment for the latest join request. Late or duplicate acknowledgments do not replay the membership snapshot.

Resubscribing to a presence channel with a new valid signature replaces the connection's member data. Refreshing the same user does not announce another join.

`Frame.data` is now a `serde_json::Value`. Client events deliver objects, arrays and null directly. For REST publications and protocol messages, use `as_str()` to read string data. Upgrade all Redis-connected Reverb nodes together.

WebSocket subscription channel names may contain up to 164 characters, including the prefix. Longer names receive `pusher:subscription_error` with type `InvalidChannelName` and status `4300` before authorization.

An unknown application key now completes the WebSocket upgrade instead of returning HTTP 404. Reverb sends a `pusher:error` message before closing: `4001` for an unknown key, `4009` for a disallowed origin, or `4004` when the connection quota is exhausted.

During graceful shutdown, Reverb stops accepting new frames for the connection and attempts to send queued frames in order before closing. A write failure or timeout ends delivery.

When many connections write at once, the server schedules batches according to available CPU parallelism. A blocked socket releases its turn while it waits.

Reverb writes up to 64 ready frames in order without waiting to fill a batch. Each batch has a 10-second write timeout.

`reverb:start --debug` reports connections, subscriptions, unsubscriptions and message metadata. If the 1,024-entry diagnostic queue fills, new log entries are skipped without delaying delivery.

Configure at least one application. Each ID and Key must be unique across applications. IDs, Keys and Secrets cannot be blank. Startup errors identify the configuration problem without printing credentials.

On Unix, standalone `reverb:start` tries to raise the soft open-file limit to the hard limit, targeting at most 10,240 on macOS. It never lowers an existing limit. Hosted services keep the host process settings.

Run `reverb:start` through the application binary. Captured Artisan calls return exit code 1 without starting the server.

## Installation

Add `reverb` to the application’s `[features].default` list in `Cargo.toml`, preserving existing features. The feature registers the Reverb service provider, the `reverb` broadcast driver, and the Artisan commands. Use `./artisan` to run source commands.

The package supplies its own default server configuration; enabling the feature does not create `config/reverb.rs`. For application overrides, run `./artisan vendor:publish --tag=reverb-config`, add `mod reverb;` and `("reverb".to_owned(), reverb::load(env)?),` to the declarations and configuration map in `config/mod.rs`, then rebuild. Explicit `install:init --extensions=reverb` publishes and registers this configuration. Repeated initialization preserves existing configuration unless `--force` is supplied.

Set `REVERB_APP_ID`, `REVERB_APP_KEY`, and `REVERB_APP_SECRET` to the credentials shared by the listener and publisher. Give clients the public key and WebSocket address. Keep the secret on the server.

## Running the server

Set `REVERB_ENABLED=true` for the default embedded mode. Starting the application binds both the HTTP and Reverb listeners. `REVERB_SERVER_HOST`, `REVERB_SERVER_PORT`, and `REVERB_SERVER_PATH` configure the Reverb listener. Use `REVERB_HOST`, `REVERB_PORT`, and `REVERB_SCHEME` for the destination used by the broadcaster. For a local listener without TLS, use `REVERB_SCHEME=http`.

For direct HTTPS and WSS in embedded mode or `reverb:start`, set `REVERB_SERVER_TLS_CERT` to a PEM certificate chain and `REVERB_SERVER_TLS_KEY` to the private key file. Omit the key setting for a combined PEM file. Relative paths start at the application root. Use `REVERB_SCHEME=https` when publishing directly to this listener. Without a certificate, the listener uses HTTP and WS.

Set `REVERB_APP_ALLOWED_ORIGINS` to comma-separated host patterns such as `example.com,*.example.com`. The default is `*`. `REVERB_APP_MAX_CHANNELS_PER_CONNECTION` defaults to 1000 distinct channels. A new subscription over the limit returns `pusher:subscription_error` (4300). Unsubscribing frees a slot.

Enable `REVERB_APP_RATE_LIMITING_ENABLED=true` to limit incoming text and binary JSON frames per connection. `REVERB_APP_RATE_LIMIT_MAX_ATTEMPTS` and `REVERB_APP_RATE_LIMIT_DECAY_SECONDS` both default to 60. Excess frames return error 4301. Set `REVERB_APP_RATE_LIMIT_TERMINATE=true` to also disconnect.

The server sends a heartbeat after `REVERB_APP_PING_INTERVAL` seconds of silence. If the next interval also passes without a reply, it sends error 4201 and closes the connection. Clients that use WebSocket control frames receive a control ping. `REVERB_APP_ACTIVITY_TIMEOUT` is advertised during the handshake.

For a separate process, set `REVERB_MODE=standalone` and start Reverb through Artisan:

```sh
./artisan reverb:start --host=127.0.0.1 --port=8080
./artisan reverb:restart
```

`reverb:start --hostname=edge.example.com` displays the public hostname alongside the bound address. It defaults to `REVERB_HOST`. The listener still binds to `--host` and `--port`. Use `--debug` for connection, protocol-event, and publication diagnostics in the terminal.

The restart command writes a signal to the application's cache. Use a shared cache store such as `CACHE_STORE=file` on one host. The standalone process closes its listeners and connections on receipt of the signal. A process manager can start it again. The embedded process follows the application's shutdown and restart lifecycle.

## Broadcasting and scaling {#broadcasting-and-scaling}

Set `BROADCAST_CONNECTION=reverb` and follow the [broadcasting guide](../digging-deeper/broadcasting.md) to enable private and presence authorization. Connect a Pusher protocol client to `/app/{key}` with the configured server path prefix. Set the application's `allowed_origins` to trusted host names for production and terminate TLS at the reverse proxy.

Forward the configured Reverb prefix to the Reverb listener, preserving the path, query string, and WebSocket upgrade. Keep the channel and user authorization routes on the application HTTP listener. Set `REVERB_SCHEME=https` when the broadcaster publishes through the TLS proxy.

For outbound HTTPS publishing through the `reverb` or `pusher` connection, certificates and host names are verified by default. For a private CA, set `client_options.verify` in that connection in `config/broadcasting.rs` to an absolute PEM CA bundle path:

```rust
serde_json::json!({
    "client_options": { "verify": "/etc/openrust/reverb-ca.pem" }
})
```

The bundle replaces the default trust roots for that connection; the server certificate chain and host name still have to match. An unreadable, invalid, or empty bundle fails when the connection is resolved. Omit `verify` or use `true` for platform trust. `false` disables certificate verification and should only be used for isolated local debugging. Other Guzzle client options are not exposed through this setting.

A single instance can broadcast locally without a configured Redis address. For multiple instances, give each node the same `REDIS_URL` or set `REDIS_HOST` and its connection settings. Reverb enables cross-node forwarding automatically. An explicit `REVERB_SCALING_ENABLED` value overrides automatic selection. Nodes for one app share the same app credentials and scaling channel and should run the same OpenRust Reverb version. Give different apps distinct IDs on a shared scaling channel.

`REDIS_TIMEOUT` sets the Redis connection and command timeout in seconds. Presence membership operations wait at most two seconds, and cluster statistics wait at most ten seconds for node replies. A shorter `REDIS_TIMEOUT` also applies to those operations.

New presence subscriptions receive the cluster-wide member list and count. A user with multiple sockets counts once, and other subscribers see that user's first join and last leave. Graceful exits remove the sockets when Redis is reachable. After an abrupt exit, a surviving node with subscribers prunes expired sockets using a 10-second lease and a roughly 2-second check. A new subscription also removes expired entries before returning the roster.

Redis Pub/Sub delivers signed HTTP publications and authorized client events across nodes. Client events go to other subscribers in the same app and channel, excluding the sending socket. When a node loses its Redis subscription, it closes its presence sockets so clients reconnect and subscribe again after recovery. Delivery is best effort, with no replay of events missed during an outage.

A node disconnected from Redis returns HTTP `503` for signed user event publishes. A healthy node can still publish to its subscribers. Its success response confirms that Redis accepted the event. Users connected to an isolated node can miss it.

## Pusher HTTP API and cache channels {#pusher-http-api}

Send signed requests to `POST /apps/{id}/events` or `POST /apps/{id}/batch_events`. A batch accepts an ordered `batch` array with an event name, channel, JSON-encoded `data`, and optional `socket_id` and `info` per item. The server validates the whole batch before dispatching it. Both endpoints can return the requested channel statistics.

A request body that is not a JSON object returns HTTP 400. Invalid fields return HTTP 422 with a JSON map of field names to message arrays. For example, `batch.1.data` identifies the second item. If validation fails, no item in the batch is published.

Use signed GET requests to `/apps/{id}/connections`, `/apps/{id}/channels`, `/apps/{id}/channels/{channel}`, or `/apps/{id}/channels/{channel}/users`. Use `filter_by_prefix` to restrict a channel list and `info` to select fields such as `subscription_count`, `user_count`, or `cache`. With Redis scaling, the listener waits for all nodes that received the statistics request and deduplicates presence user IDs. A missing reply returns HTTP 503. If a publish request includes `info`, the event may already have reached subscribers when the statistics request times out. Retrying the publish can deliver the event again.

`/apps/{id}/connections` counts each connection with at least one active subscription once. Open sockets without subscriptions still count toward the connection limit. The channel users endpoint returns `{}` with HTTP 404 for a missing channel or HTTP 400 for a non-presence channel.

Signed REST requests require an `auth_timestamp` within 600 seconds of the server clock. Send a signed `POST /apps/{id}/users/{user}/terminate_connections` to close connections signed in as that user or subscribed as that presence member in this application. Signed-in connections are included even without subscriptions. With Redis scaling, `{}` confirms that the termination instruction was published. Each node then closes its matching connections.

Channels beginning with `cache-`, `private-cache-`, or `presence-cache-` replay the last event after subscription succeeds, or emit `pusher:cache_miss` if there is no cached event. Channel authorization still applies. As in Reverb, each listener holds that cache while the channel has local subscribers and discards it when the last local subscriber leaves.

## Browser client {#echo-client}

Install `pusher-js`. Set `wsPath` to the server prefix, or `""` for the root. Use TLS in production.

```js
import Pusher from "pusher-js"

const client = new Pusher("your-public-app-key", {
  cluster: "local",
  wsHost: window.location.hostname,
  wsPort: 8080,
  wsPath: "/socket",
  forceTLS: false,
  enabledTransports: ["ws"],
  channelAuthorization: {
    endpoint: "/broadcasting/auth",
    transport: "ajax",
    headersProvider: () => ({
      "X-CSRF-TOKEN": document.querySelector('meta[name="csrf-token"]').content,
    }),
  },
})

client.subscribe("news").bind("article.updated", event => console.log(event))
client.subscribe("private-orders.42")
client.subscribe("presence-rooms.42")
```

Private and presence channels require a session, a CSRF meta tag and a channel guard. The client subscribes again after reconnecting.

## Pusher Channels {#pusher-channels}

The `reverb` Cargo feature also registers the `pusher` broadcast driver. Set `BROADCAST_CONNECTION=pusher`, `PUSHER_APP_ID`, `PUSHER_APP_KEY`, `PUSHER_APP_SECRET`, and `PUSHER_APP_CLUSTER`. The default publishing endpoint is `https://api-{cluster}.pusher.com:443`. A Pusher-compatible test endpoint can override `PUSHER_HOST`, `PUSHER_PORT`, and `PUSHER_SCHEME`.

For hosted Pusher Channels, use the public key and cluster without local host and port overrides.
