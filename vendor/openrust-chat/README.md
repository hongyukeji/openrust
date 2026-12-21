# Reverb 聊天室

应用通过 Cargo 的 `chat` 特性启用聊天室，再由包发现装配 `ChatServiceProvider`。运行 `cargo run --features chat -- artisan migrate` 后，以 `cargo run --features chat` 启动应用。需要长期使用时，将 `chat` 加入应用 Cargo 默认特性。

应用可使用既有 Web 会话登录。没有登录界面时，可先安装用户入门套件。实时通信使用 Reverb，需配置应用凭据和发布地址，并设置 `REVERB_ENABLED=true`。登录后访问 `/chat`。平台命令同样需要启用 `chat` 特性。

登录用户可以创建和搜索公共房间、群聊、私信及查阅历史。平台使用 `artisan chat:send <用户ID> "<消息>"` 发送定向消息。群聊和私信均先写入数据库，WebSocket 消息用于提醒客户端刷新。断线重连后客户端查询数据库历史。多节点共用数据库、会话、Reverb 凭据和 Redis。

使用 `artisan chat:send-all "系统今晚 23:00 维护"` 发布全员公告。每条公告写入数据库一次，所有登录用户都可以从「平台公告」查看历史。在线用户通过私有 WebSocket 频道收到刷新提醒，离线用户下次登录也能查阅。

| 入口 | 用途 |
| --- | --- |
| `GET /chat` | 聊天室页面 |
| `GET /chat/directory?q=...` | 搜索用户和房间 |
| `POST /chat/rooms` | 用 JSON 字段 `name` 创建房间 |
| `GET /chat/messages/{kind}/{id}?before=...` | 分页读取 `room`、`direct` 或 `platform` 消息 |
| `GET /chat/messages/announcement/all?before=...` | 登录后分页查阅全员公告 |
| `POST /chat/messages/{kind}/{id}` | 用 JSON 字段 `body` 发送群聊或私信。私信可带 `request_id` 防止重试重复发送，浏览器自动提供 |
| `POST /chat/blocks/{id}` | 以布尔字段 `blocked` 屏蔽或解除私信。已屏蔽时双方仍可查询历史 |
| `POST /chat/broadcasting/auth` | 为已登录用户签发对应聊天私有频道的订阅授权 |

写入及频道授权请求使用会话和 CSRF 令牌。页面嵌入的客户端来自 [pusher-js v8.6.0](https://github.com/pusher/pusher-js/tree/v8.6.0)，许可证随客户端保存在包资源中。

聊天室界面、实时状态、请求提示和 Artisan 命令使用应用当前语言，随包提供 18 种译文。应用可通过 `lang/vendor/chat/<locale>/messages.json` 和 `console.json` 覆盖对应文案。消息正文、房间名和用户名按原文显示。
