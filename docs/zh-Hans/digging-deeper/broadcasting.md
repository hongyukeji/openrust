# 广播

用 `BROADCAST_QUEUE_CONNECTION` 和 `BROADCAST_QUEUE` 指定广播入队的默认连接和队列。普通事件和类型化事件均可分别覆盖这两个值。立即广播不经过队列。应用在 `booted` 回调结束后校验默认广播连接和队列设置。显式提供的 `broadcasting` 配置段及其中的 `connections` 映射必须为对象。配置无效时返回 `StartupError::Broadcast`。

原生广播队列任务名为 `broadcast.deliver.v1`。Worker 显示事件类型，匿名广播则显示广播名称。最多尝试三次，两次重试分别等待 1 秒和 5 秒。Reverb 返回 HTTP 4xx 时停止重试，408、409 和 429 除外。

Reverb 每批最多发布到 100 个频道，逐批签名。只有 HTTP 2xx 表示成功。遇到重定向或其他错误时停止发送后续批次。队列重试从第一批重新开始，消费者应能处理重复投递。

## 广播连接

通过 `BROADCAST_CONNECTION` 选择 `config/broadcasting.rs` 中的连接。默认 `null` 连接丢弃投递。`log` 驱动将频道名、事件名、载荷和来源套接字写入应用日志。

使用类型化配置时，通过 `serde_json::to_value` 序列化 `openrust::config::broadcasting::Broadcasting::from_env(env)`。默认连接 `discard` 与骨架的 `null` 一样丢弃投递。用 `add_connection` 注册 `Reverb::new(app_id, key, secret).endpoint(origin)`。端点只接受 HTTP 或 HTTPS 源地址；超时默认 10 秒，必须为正值。代理带路径时使用 `options`，不要同时设置 `endpoint`。

Provider 或 `booted` 回调可以解析 `BroadcastManager`，在首次解析连接前用 `extend` 注册驱动名和构造函数。管理器将所选连接的配置传给该构造函数。驱动实现 `Broadcaster`，负责投递事件并生成授权响应。

## 频道授权

通过 `Routing::channels` 注册类型化私有频道处理器。框架在 Web 中间件组注册 POST `/broadcasting/auth`，启用请求伪造防护和作用域模型绑定。授权响应使用 `Cache-Control: no-store, private`。现有使用 `Broadcast::channel` 与 `with_broadcasting` 的应用保留 GET 和 POST 授权路由。

Reverb 在调用授权回调前检查 `socket_id`。它由两组非空 ASCII 数字和中间的一个点组成，总长不超过 200 字节。连接 ID 格式错误或私有、在线频道名称为空时返回 400。公开频道和 `private-encrypted-` 频道不允许在此授权，返回 403。请求体读取失败时保留原始 HTTP 状态码。

类型化注册函数接收 `&mut Channels`，可注册 `channels.private("default-channel", || async { true })` 或接收 `Params<T>` 的异步处理器。仍使用默认认证守卫。

需要自定义授权地址时，创建 `Channels` 并注册处理器，直接传给 `router.post("/channels/auth", channels).scope_bindings()`。将路由放在适用的中间件组中，其频道注册表仅作用于该路由的授权请求。

频道处理器还可接收 `Inject<T>`，从当前应用容器解析服务，并可与 `Params<T>` 组合使用。

使用 `Section<T>` 在频道处理器中读取类型化配置段，可与 `Params<T>` 和 `Inject<T>` 组合。

通过 HTTP 授权时，处理器还可接收 `Request` 读取标头以及通过 `route`、`route_as` 读取频道参数，或接收 `Json<T>` 解码订阅请求正文。正文抽取器须放在其他参数之后。

使用 `Session` 读写当前会话，使用 `Authenticated<U>` 获取已认证的用户模型，使用 `Auth<U>` 执行类型化认证操作。实现 `FromRequestParts` 的自定义抽取器可读取请求元数据，`Query<T>` 可读取类型化查询输入。

频道处理器还可接收 `EmailVerification<U>` 执行类型化邮箱验证操作。启用 Inertia feature 及对应中间件后，可接收 `Inertia`。

频道参数指向记录时，可使用路由模型通过 `Bound<T>` 或 `request.model::<T>("room").await` 加载记录。二者共享当前授权的模型查找结果。自定义 `FromRequest` 抽取器也可放在末尾读取正文，参数总数与 HTTP 路由处理器一样最多为 16 个。

私有频道处理器可返回 `bool` 或 `openrust::Result<bool>`。返回 `false` 会拒绝订阅，应用错误保留 HTTP 状态及异常处理。

`Channels::presence` 接收返回 `Option<Member>` 或 `openrust::Result<Option<Member>>` 的异步处理器。使用 `Member::new(id, info)` 创建成员，标识使用当前认证身份，信息仅包含需要向其他订阅者公开的内容。返回 `None` 拒绝订阅。

在频道注册函数中调用 `channels.via("reverb")` 选择订阅授权使用的广播连接。未设置时使用配置中的默认广播连接。

私有频道和在线频道可独立注册同名模式。驱动使用 `authorize_request_for_kind` 选择对应的授权规则。

类型化频道模式由非空的点分隔段组成，参数占据完整的一段，例如 `orders.{id}`。无效段、重复参数名或同一频道类型的重复模式会导致注册失败。

`orders.{id}` 等规则接收已认证用户和命名参数。允许私有订阅时返回 `ChannelAuthorization::Allowed`，公开在线成员资料时返回 `ChannelAuthorization::Presence(data)`。用 `channel_with_options` 指定守卫的查找顺序。运行 `artisan channel:list` 查看注册的规则。

对于 `orders.{order}`，使用 `channel_with_bindings` 和 `ChannelBindings::default().model::<Order>("order")` 声明模型参数。实现 `ChannelHandler::join_bound`，通过 `models.get::<Order>("order")` 读取模型。查询使用模型的路由键，支持 slug 等自定义键。隐式模型缺失时返回 HTTP 403。同名的 `Router::bind` 或 `Router::model` 显式绑定优先，查找不到时返回 HTTP 404。各频道模型分别解析。

重叠规则按注册顺序执行，使用首个匹配规则指定的守卫。返回 `ChannelAuthorization::Abstain` 继续尝试下一条规则，返回 `Denied` 则立即拒绝。

## 定义广播事件

实现 `ShouldBroadcast`，在 Provider 中调用 `Dispatcher::register_broadcast::<E>()` 注册编译后的类型。常规事件分发随后将投递送入队列。实现 `ShouldBroadcastNow` 的事件使用 `register_broadcast_now::<E>()` 注册，分发时同步投递。

`broadcast_on` 选择公共、私有或在线频道。`broadcast_as` 和 `broadcast_with` 自定义名称和载荷。默认使用事件名和 `broadcast_data` 显式返回的字段。`broadcast_when` 返回 false 时跳过投递。队列保存序列化后的投递数据。

实现 `ShouldDispatchAfterCommit` 并通过 `Dispatcher::mark_after_commit::<E>()` 标记事件后，活跃事务中的事件将延迟到提交后分发。队列广播也遵循 `broadcast_after_commit` 和队列连接的 `after_commit`。使用 `EventContext::to_others(&request)` 将请求的 `X-Socket-ID` 传给驱动，供驱动排除来源连接。

## 发送匿名广播 {#anonymous-broadcasting}

使用 `Broadcast::on("news")`、`Broadcast::private("orders.42")` 或 `Broadcast::presence("rooms.42")` 创建匿名广播。`Broadcast::on` 也接受频道列表。通过 `r#as` 设置发送名称，通过 `with` 设置 JSON 载荷，通过 `via` 选择广播连接。默认发送名称是 `AnonymousEvent`。

等待 `send()` 执行常规队列投递，或等待 `send_now()` 同步发送。请求包含 `X-Socket-ID` 时，`to_others(&request)` 排除来源套接字。默认受众包含来源套接字。

## 唯一队列广播 {#unique-broadcasts}

实现 `contracts::broadcasting::ShouldBeUnique` 后，用 `Dispatcher::register_unique_broadcast::<E>()` 注册。唯一性由事件的 Rust 类型和 `unique_id()` 共同确定。用 `unique_for()` 设定锁租期秒数，用 `unique_via()` 选择具名缓存存储。默认 ID 为空，锁无到期时间并使用默认缓存存储。

锁已被持有时，队列派发 `UniqueJobSkipped`。重试期间继续持锁，任务成功或永久失败后释放。同步广播无需唯一锁。显式 Rust 事务中的唯一队列投递在提交时获取锁，事务回滚会丢弃待投递任务。事务活跃期间，唯一投递若显式指定 `broadcast_after_commit() == Some(false)`，会返回配置错误。

内置连接为 `null` 和 `log`。启用 [Reverb 扩展包](../packages/reverb.md) 后可使用兼容 Pusher 的传输。

## 用户认证路由

`Broadcast::user_routes(group, connection)` 注册 GET、POST `/broadcasting/user-auth`，使用 web 中间件组并豁免 CSRF。默认路由组或连接传入 `None`。

用 `Broadcast::resolve_authenticated_user_using` 注册读取当前请求的回调。已认证用户返回包含非空字符串 `id` 的 JSON 对象，访客返回无用户。用户认证和频道授权分别处理，具名连接使用各自的签名凭据。

在 pusher-js 中将 `userAuthentication.endpoint` 设为 `/broadcasting/user-auth`，然后调用 `pusher.signin()`。通过 Echo 使用时，从 `echo.connector.pusher` 获取客户端。Reverb 按当前套接字 ID 和原始 JSON 字符串验签，客户端重连后会重新登录。使用 `pusher.user.bind(event, callback)` 接收定向事件，服务端可通过签名 HTTP 请求向 `#server-to-user-<id>` 投递。每个套接字只能订阅自己已认证用户的频道，同一流程也支持 Redis 扩展。
