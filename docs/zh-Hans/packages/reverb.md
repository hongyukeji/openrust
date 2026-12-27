# Reverb

Redis 统计回复缺失、无效或超时时，接口返回 HTTP 503。带 `info` 的发布请求在统计失败前可能已经投递事件，请勿直接重发。

签名接口 `POST /apps/{app}/users/{user}/terminate_connections` 会断开指定应用中该用户的 Presence 连接和通过 `pusher:signin` 登录的连接，包括未订阅频道的连接。其他应用不受影响。

退订或断开连接时，Redis 仅在订阅标识仍匹配时移除在线成员，避免迟到的清理请求误删新订阅。

Redis 续租会核对订阅标识。同一连接重新订阅同一频道后，旧续租请求的延迟结果不会断开新订阅。

Redis Presence 订阅仅在收到最新订阅请求的首次确认后生效。过期或重复确认不会重放成员快照。

同一连接用新的有效签名重新订阅 Presence 频道时，会替换成员资料。刷新同一用户的资料不会重复通知加入。

`Frame.data` 已改为 `serde_json::Value`。客户端事件直接传递对象、数组和 null。REST 发布及协议消息的字符串数据可用 `as_str()` 读取。共享 Redis 的 Reverb 节点须同步升级。

WebSocket 订阅频道名含前缀最多 164 个字符。超长时，服务在鉴权前返回 `pusher:subscription_error`，类型为 `InvalidChannelName`，状态为 `4300`。

未知应用 Key 现在会完成 WebSocket 升级，不再返回 HTTP 404。Reverb 在关闭连接前发送 `pusher:error` 消息：未知应用为 `4001`，来源不允许为 `4009`，连接数超限为 `4004`。

正常关停时，Reverb 停止接收该连接的新出站帧，尝试按顺序发送已排队的帧后再关闭连接。写入失败或超时会终止发送。

多个连接同时写入时，服务按可用 CPU 并行度调度发送批次。套接字等待写入时会让出发送许可。

Reverb 按顺序写入已就绪的消息帧，每批最多 64 帧，不等待凑满。每批写入超时为 10 秒。

`reverb:start --debug` 记录连接、订阅、退订及消息元数据。诊断队列最多容纳 1,024 条记录，满时跳过新日志，不等待终端写入。

至少配置一个应用。不同应用的 ID 和 Key 分别保持唯一，ID、Key 和 Secret 均不能为空或纯空白。启动错误会指出配置问题，不回显凭据。

Unix 上独立运行的 `reverb:start` 会尝试将打开文件数的软上限提高到硬上限，macOS 上提高的目标最多为 10,240。已有上限不会降低。托管服务沿用宿主进程设置。

请通过应用可执行文件运行 `reverb:start`。捕获输出的 Artisan 调用会返回退出码 1，不启动服务。

## 安装

在应用 `Cargo.toml` 的 `[features].default` 列表中加入 `reverb`，保留已有功能。该功能注册 Reverb Provider、`reverb` 广播驱动和 Artisan 命令。源码命令使用 `./artisan`。

包自身提供默认服务端配置，启用 feature 不会生成 `config/reverb.rs`。需要应用覆盖时运行 `./artisan vendor:publish --tag=reverb-config`，在 `config/mod.rs` 的模块声明和配置映射中分别加入 `mod reverb;` 与 `("reverb".to_owned(), reverb::load(env)?),`，然后重新构建。显式执行 `install:init --extensions=reverb` 会发布并登记此配置；重复初始化保留已有定制，除非传入 `--force`。

使用 `REVERB_APP_ID`、`REVERB_APP_KEY` 和 `REVERB_APP_SECRET` 设置监听端与发布端共用的凭据。客户端使用公开密钥和 WebSocket 地址，密钥保留在服务端。

## 运行服务

设置 `REVERB_ENABLED=true` 使用默认的内嵌模式。启动应用时会绑定 HTTP 和 Reverb 两个监听器。`REVERB_SERVER_HOST`、`REVERB_SERVER_PORT` 和 `REVERB_SERVER_PATH` 配置 Reverb 监听器。`REVERB_HOST`、`REVERB_PORT` 和 `REVERB_SCHEME` 配置广播驱动的发布目标。本地监听器未配置 TLS时，使用 `REVERB_SCHEME=http`。

内嵌模式和 `reverb:start` 都可直接提供 HTTPS 和 WSS。用 `REVERB_SERVER_TLS_CERT` 指定 PEM 证书链，用 `REVERB_SERVER_TLS_KEY` 指定私钥文件。证书和私钥在同一文件时可省略后者。相对路径以应用根目录为起点。直接向该监听器发布时设 `REVERB_SCHEME=https`。未配置证书时监听器使用 HTTP 和 WS。

用 `REVERB_APP_ALLOWED_ORIGINS` 配置逗号分隔的主机名模式，例如 `example.com,*.example.com`。默认值为 `*`。`REVERB_APP_MAX_CHANNELS_PER_CONNECTION` 默认允许每个连接订阅 1000 个不同频道。超额新订阅返回 `pusher:subscription_error`（4300），退订释放名额。

设置 `REVERB_APP_RATE_LIMITING_ENABLED=true` 限制每个连接收到的文本和二进制 JSON 帧。`REVERB_APP_RATE_LIMIT_MAX_ATTEMPTS` 和 `REVERB_APP_RATE_LIMIT_DECAY_SECONDS` 默认均为 60。超限返回错误 4301，设置 `REVERB_APP_RATE_LIMIT_TERMINATE=true` 还会断开连接。

连接静默 `REVERB_APP_PING_INTERVAL` 秒后，服务端发送心跳。再过一个间隔仍无回应时，服务端发送错误 4201 并关闭连接。使用 WebSocket 控制帧的客户端会收到控制帧 Ping。`REVERB_APP_ACTIVITY_TIMEOUT` 在握手时告知客户端。

需要独立进程时，设置 `REVERB_MODE=standalone` 并通过 Artisan 启动：

```sh
./artisan reverb:start --host=127.0.0.1 --port=8080
./artisan reverb:restart
```

`reverb:start --hostname=edge.example.com` 在绑定地址旁显示客户端访问的主机名，默认读取 `REVERB_HOST`。实际绑定仍由 `--host` 和 `--port` 决定。使用 `--debug` 在终端显示连接、协议事件和发布诊断。

重启命令向应用缓存写入信号。同一台主机上可使用 `CACHE_STORE=file` 共享信号。独立进程收到信号后关闭监听器和连接，可由进程管理器重新启动。内嵌进程随应用关停和重启。

## 广播与扩展 {#broadcasting-and-scaling}

设置 `BROADCAST_CONNECTION=reverb`，按[广播文档](../digging-deeper/broadcasting.md)启用私有和在线频道授权。Pusher 协议客户端连接配置前缀下的 `/app/{key}`。生产环境可在应用的 `allowed_origins` 设置受信任的主机名，由反向代理终止 TLS。

将配置的 Reverb 前缀转发到 Reverb 监听器，保留请求路径、查询串和 WebSocket 升级。频道授权和用户认证路由转发到应用 HTTP 监听器。广播驱动经 TLS 代理发布时，设置 `REVERB_SCHEME=https`。

`reverb` 和 `pusher` 连接通过 HTTPS 发布时，默认校验证书及主机名。使用私有 CA 时，在 `config/broadcasting.rs` 对应连接的 `client_options.verify` 中设置 PEM CA 证书包的绝对路径：

```rust
serde_json::json!({
    "client_options": { "verify": "/etc/openrust/reverb-ca.pem" }
})
```

该证书包替换此连接的默认信任根，服务端证书链和主机名仍须匹配。证书包不可读、无效或为空时，解析连接立即失败。省略 `verify` 或设为 `true` 使用平台信任；`false` 关闭证书校验，仅适合隔离的本地调试。此配置尚未提供其他 Guzzle 客户端选项。

单实例没有配置 Redis 地址时可直接处理本机广播。部署多个实例时，各节点使用同一个 `REDIS_URL`，或设置 `REDIS_HOST` 与相关连接参数，Reverb 会自动启用跨节点转发。显式设置 `REVERB_SCALING_ENABLED` 可以覆盖自动选择。同一应用的节点共用应用凭据和扩展频道，使用相同版本的 OpenRust Reverb。多个应用共用扩展频道时须使用不同的应用 ID。

`REDIS_TIMEOUT` 以秒为单位设置 Redis 连接及命令超时。在线成员操作最多等待两秒，集群统计最多等待十秒收集节点回复。设置更短的 `REDIS_TIMEOUT` 时，这两类操作也受该值限制。

订阅在线频道时，客户端收到全局成员列表和人数。同一用户建立多条连接仍只计一人，其他订阅者只会看到该用户的首次加入和最后一次离开。Redis 可用时，节点正常退出会移除其连接。节点异常退出后，仍有订阅者的节点大约每 2 秒检查一次，清理 10 秒租期已到期的连接。新订阅返回成员列表前也会清理过期连接。

Redis Pub/Sub 跨节点投递签名的 HTTP 发布和已授权的客户端事件。客户端事件只发给同一应用、同一频道的其他订阅连接，排除发送者的连接。节点失去 Redis 订阅时会关闭本节点的在线频道连接，由客户端在恢复后重连并重新订阅。事件尽力投递，断线期间错过的事件不会补发。

节点与 Redis 断开时，向该节点发起的签名用户事件发布返回 HTTP `503`。健康节点仍可向自己的订阅者投递。它的成功响应只确认 Redis 已受理，连接在隔离节点上的用户可能错过该事件。

## Pusher HTTP API 与缓存频道 {#pusher-http-api}

向 `POST /apps/{id}/events` 或 `POST /apps/{id}/batch_events` 发送签名请求。批量请求的 `batch` 数组按顺序投递，每项包含事件名、频道、JSON 编码的 `data`，以及可选的 `socket_id` 和 `info`。服务端先校验整个批次，再投递事件。两个接口都可返回请求的频道统计。

请求体不是 JSON 对象时返回 HTTP 400。字段校验失败时返回 HTTP 422，JSON 对象以字段名为键、错误消息数组为值。例如 `batch.1.data` 表示第二条事件的 `data`。校验失败时整批都不会发布。

使用签名 GET 请求查询 `/apps/{id}/connections`、`/apps/{id}/channels`、`/apps/{id}/channels/{channel}` 或 `/apps/{id}/channels/{channel}/users`。频道列表可用 `filter_by_prefix` 筛选，使用 `info` 选择 `subscription_count`、`user_count` 或 `cache` 等字段。启用 Redis 扩展后，监听器等待所有收到统计请求的节点回复，并对在线频道用户 ID 去重。缺少回复时返回 HTTP 503。如果发布请求携带 `info`，统计超时时事件可能已经送达，重试发布可能重复投递。

`/apps/{id}/connections` 只统计至少有一个有效订阅的连接，同一连接只计一次。未订阅的连接仍占用连接名额。查询频道成员时，频道不存在返回 HTTP 404，非在线频道返回 HTTP 400，响应体均为 `{}`。

签名 REST 请求的 `auth_timestamp` 与服务器时间相差不得超过 600 秒。发送签名的 `POST /apps/{id}/users/{user}/terminate_connections`，关闭当前应用中以该用户身份登录的连接，以及以该成员身份订阅在线频道的连接。已登录的连接即使没有订阅也会断开。启用 Redis 扩展时，返回 `{}` 表示终止指令已发布，各节点随后关闭符合条件的连接。

带有 `cache-`、`private-cache-` 或 `presence-cache-` 前缀的频道，在订阅成功后重放最近一次事件。缓存为空时发送 `pusher:cache_miss`。频道授权仍然适用。遵循 Reverb 的缓存生命周期，各监听器在有本机订阅者时保留缓存，最后一位本机订阅者离开后清除。

## 浏览器客户端 {#echo-client}

安装 `pusher-js`。将 `wsPath` 设为服务端前缀，根路径用 `""`。生产环境请启用 TLS。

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

私有和在线频道需要会话、CSRF 元标签和频道守卫。客户端重连后会重新订阅。

## Pusher Channels {#pusher-channels}

`reverb` Cargo 特性也注册 `pusher` 广播驱动。设置 `BROADCAST_CONNECTION=pusher`、`PUSHER_APP_ID`、`PUSHER_APP_KEY`、`PUSHER_APP_SECRET` 和 `PUSHER_APP_CLUSTER`。默认发布端点为 `https://api-{cluster}.pusher.com:443`。连接兼容 Pusher 的测试端点时，可覆盖 `PUSHER_HOST`、`PUSHER_PORT` 和 `PUSHER_SCHEME`。

使用托管 Pusher Channels 时，传入公开密钥与集群，移除本地主机和端口设置。
