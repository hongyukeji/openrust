# 06-04 Worker、失败任务与队列中间件

## 广播任务元数据与独立 Reverb Worker 拒绝分类 {#rel-v01-reverb-queued-delivery}

对照[固定版广播投递](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/events/src/broadcast.rs#L208)。本仓沿用 `broadcast.deliver.v1`。`broadcasting` 从实际任务和 SQLite 队列载荷核对处理器名、广播类别、主题类型和显示名。类型化任务显示 Rust 类型，匿名任务显示 `export.progress`。两者最多尝试 3 次，退避 1 秒和 5 秒。保留普通事件各自的队列约定。

`queued_delivery` 使用实际 `ReverbServiceProvider`、代理前缀 `/proxy`、本机 HTTP 端点和独立进程，每次执行 `queue:work db --once --tries=1`。400 不再重试，408、409、429 和 503 首次失败均释放预留并延后可用。503 两次手动提前可用时间后在第三次失败转入失败表。`queue:failed --json` 只列出 `event.400` 和 `event.503`。失败诊断不含密钥、签名参数及上游响应详情。回环协议验证未覆盖托管账户或跨主机拓扑。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`console-suite-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。`reverb-worker-all.log` 框架广播 17 项，扩展的 `client_options`、`queued_delivery` 和 `user_auth_contract` 各 1 项通过。另一个忽略入口由父用例显式启动 7 次。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 即时监听失败后继续提交 {#rel-v01-event-failed-dispatch}

对照固定框架的 [hold](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/events/src/event/mod.rs#L494)。`broadcasting::caught_dispatch_errors_never_schedule_broadcasts_or_listeners_at_commit` 先注册普通监听器，再注册即时监听器。外层事务捕获事件 1 的错误并继续派发事件 2，内层事件 3 随保存点回滚。提交前没有广播和普通监听器调用，提交后只有事件 2，且普通监听器看到一条已送达广播。

同目标的条件广播、错误、事件替身、直接投递与 `queue:work` 用例共同核对失败顺序和回滚。另见[三库队列监听器](lr-04-workflows.md#rel-v01-queued-dispatch-commit)，即时判断与实际提交后入队分别验证。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`six-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`six-broadcasting.log` 17 项通过，另以 `six-mysql-broadcasting.log`、`six-postgres-broadcasting.log` 在 MySQL 8.4.13 和 PostgreSQL 18.7 各通过新增用例。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

<a id="native-http-error-consumer-evidence"></a>

## 2026-12-27 原生 HTTP 错误消费者证据

复核 Windows x64、Rust 1.99.0 的 [流式拒绝批次](#native-stream-rejection-diagnostic)和[上传转发批次](#forward-received-upload)实测日志。以下四项均出现在成功的 `http_client` 测试报告中。前一批通过 49 项，后一批通过 52 项；两批入站上传各通过两项，追踪子进程由父用例执行。

- `native_invalid_requests_preserve_first_cause_and_classify_stray_requests` 核对首个构造错误和未匹配的 Fake 请求分类。传输构造与旧请求入口的回环证据见[构造错误账本](#native-http-builder-causes)。
- `native_connection_errors_keep_only_the_safe_address_and_timeout_flag` 核对连接错误的可显示地址和超时状态。已有回环流式拒绝用例核对状态、正文累计限制和录制副本。
- `native_status_error_limits_the_preview_and_preserves_the_response` 核对状态错误的正文预览和 URL 脱敏，调用方继续取得响应及完整正文。
- `native_decode_errors_keep_status_and_source_without_exposing_secrets` 核对原状态、底层解码错误及敏感载荷脱敏。

原始结果为 `target/tmp/artisan-db-sqlsrv/http-stream-rejection-recording-final.log` 和 `http-forwarded-upload-regression.log`。Webhook、搜索、翻译及观测扩展的状态和重试组合按各专项的实际消费者继续核对。

## LR-04 转发已接收的上传文件 {#forward-received-upload}

2026-12-27 从 `5809b5cc4` 接续。固定 Laravel Rust 支持将 `&UploadedFile` 转为出站 `Attachment`，并优先采用实际内容检测结果。OpenRust 的应用消费者在相同转换处无法编译。现在附件持有接收上传的副本，待出站请求和重试完成后才释放受管暂存文件。出站原生路径沿用文件流，测试模拟读取同一文件，已有内存上传共享字节。转发保留原文件名，未知内容类型按文件名推断。 [固定上传转发入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/upload.rs#L473-L498)

新增测试通过应用 HTTP 内核接收 multipart，结束入站请求后用 Fake 核对录制，再以真实 TCP 核对两次出站 multipart，首次为 503、第二次成功。接收方核对检测出的 PNG 类型、原文件字节、未知内容的文件名回退，以及请求完成后暂存文件已释放。文件名回退用例也直接消费 `attach("note", &upload)`。日志 `target/tmp/artisan-db-sqlsrv/http-forwarded-upload-{baseline,targeted,regression}.log`。

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client --test testing_request_attachments`，HTTP 客户端 52 项和入站上传 2 项通过，标为忽略的追踪夹具由父测试实际运行。框架库和两个测试目标的严格 Clippy、范围格式、三语正文及差异检查通过。

## LR-04 原生 HTTP 构造错误来源 {#native-http-builder-causes}

2026-12-27 从 `9311b0720` 接续。固定 Laravel Rust 在传输构建和 multipart 附件媒体类型无效时，用 `InvalidRequest` 保存 `reqwest` 构造错误。基线通过两项回环消费者复现传输错误只剩 `Configuration`、媒体类型错误只剩 `InvalidRequest` 的通用来源。OpenRust 在传输缓存和附件构造时保留底层错误；错误显示继续使用现有诊断边界。 [固定传输构建](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/service.rs#L315-L336) · [固定附件媒体类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/body.rs#L127-L145)

Windows x64、Rust 1.99.0，经守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-framework --test http_client --test testing_request_attachments`。HTTP 客户端 51 项、入站上传 2 项通过，追踪夹具由父测试在独立进程调用。真实回环和 Fake 核对客户端共享错误、单次请求构建错误、模拟命中时延迟创建传输、无效媒体类型不产生网络请求，以及合法附件正常到达。修复版首次编译触及磁盘停线，由守卫回收编译产物后从同一源码重建。日志为 `target/tmp/artisan-db-sqlsrv/native-http-builder-causes-{baseline,rebuilt}.log`。

框架库和两个测试目标严格 Clippy、修改文件格式、三语正文和差异检查通过。

后续进程批次复跑 HTTP 测试时，环境代理使合法上传的回环夹具返回 502。两项新增回环用例显式关闭夹具客户端的代理，保留网络请求和响应断言。51 项 HTTP 测试及严格 Clippy 复验通过。日志为 `target/tmp/artisan-db-sqlsrv/native-process-fake-contracts-and-loopback.log`。

## LR-04 流式拒绝响应的正文诊断 {#native-stream-rejection-diagnostic}

2026-12-27 从 `48da99a2b` 接续。固定 Laravel Rust 在 `ensure_successful().stream()` 遇到非 2xx 状态时最多读取正文开头 8 KiB。基线在真实回环服务已发出 503 和超过 8 KiB 的正文后仍等待完整正文，触发五秒外部观察限时。现在在保留 HTTP 状态的同时读取有限正文，受到单次时间和总截止时间约束，并在响应事件和录制前形成诊断副本。 [固定 Laravel Rust 流式正文诊断](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/sending.rs#L239-L270)

Windows x64、Rust 1.99.0，通过守卫执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client --test testing_request_attachments`。HTTP 客户端 49 项、入站上传 2 项通过，追踪夹具由父测试在独立进程中执行。真实 TCP 核对持续发送的 503 截取 8 KiB，429 到总截止时间仍保留已读字节，2xx 正文交给调用方继续串流。Fake 的纯模拟拒绝及放行网络拒绝均核对返回状态和录制字节。框架库及两个目标严格 Clippy、修改文件格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/http-stream-rejection-baseline.log` 和 `target/tmp/artisan-db-sqlsrv/http-stream-rejection-recording-final.log`。

启用 `opentelemetry` 后运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --features opentelemetry --test http_client native_rejected_stream_keeps_a_bounded_diagnostic_and_its_status -- --exact`，同一消费者通过。日志为 `target/tmp/artisan-db-sqlsrv/http-stream-rejection-opentelemetry.log`。

## LR-04 关闭单次超时后的 Retry-After {#native-retry-after-without-attempt-timeout}

2026-12-27 从 `1477e424f` 接续。固定 Laravel Rust 在没有总截止时间与单次超时时，仍要求服务端的等待提示落在调用方设定的退避时间内。OpenRust 原生客户端以 `Duration::MAX` 向底层表示停用单次超时，旧预算判断误把该值当作可接受的有限等待。实际回环 HTTP 返回 429 和 `Retry-After: 60` 后，基线在五秒的外部观察限时内没有返回已收到的响应。修正后，原生和底层客户端共用同一停用值。总截止时间存在时，继续按总预算判断。 [固定 Laravel Rust 重试预算](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/sending.rs#L93-L108)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client --test testing_request_attachments`。HTTP 客户端 48 项、入站上传 2 项通过，追踪夹具由父测试在独立进程中执行。真实 TCP 核对超出退避时立即保留原 429、零秒提示仍正常重试，以及启用有限单次超时后允许符合预算的一秒提示。框架库及两个目标严格 Clippy、修改文件格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/http-unbounded-retry-after-baseline.log` 和 `target/tmp/artisan-db-sqlsrv/http-unbounded-retry-after-and-empty-final.log`。

## LR-04 空 HTTP 写入正文的默认长度 {#native-empty-write-content-length}

2026-12-27 从 `be69d240a` 接续。固定 Laravel Rust 为 `POST`、`PUT`、`PATCH` 的空缓冲正文默认发送 `Content-Length: 0`。OpenRust 的实际回环传输已经给省略正文的 POST、空原始正文的 PUT、空表单的 PATCH 发出该头。回归让要求固定长度的目标返回实测标头和正文，并核对无正文 GET 和 DELETE 的 `Content-Length` 缺省行为。 [固定 Laravel Rust 空正文构造](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/body.rs#L98-L108)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client`，47 项通过，追踪夹具由父测试在独立进程内运行。框架库与 `http_client` 严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/http-empty-write-length-{baseline,final}.log`。

从 `1477e424f` 接续的直接回环复验在设置 `NO_PROXY=127.0.0.1,localhost` 后收到 411。该请求在发送阶段依赖底层推断空正文长度。现在原生网络入口在请求中间件执行后检查实际方法及正文，为空 POST、PUT、PATCH 补默认长度，沿用调用方显式发送的长度或传输编码。修正后的实际回环三种写入方法均返回 200，GET、DELETE 继续验证头部缺省。日志为 `target/tmp/artisan-db-sqlsrv/http-unbounded-retry-after-final.log` 和 `target/tmp/artisan-db-sqlsrv/http-unbounded-retry-after-and-empty-final.log`。

## LR-04 文件上传的模拟录制与网络重放 {#native-recorded-upload-replay}

2026-12-27 从 `026c698c7` 接续。原生 `body_file` 与 multipart 启用测试模拟时分别读取录制正文与网络正文。回环 HTTP 在第一次接收后改写夹具并返回 503，旧版两种上传的第二次线上正文均与录制结果不同。固定 Laravel Rust 在每次尝试时生成录制快照，并为放行的请求构造网络正文。本仓按一次调用固定录制的文件字节，允许访问网络的每次尝试均复用这份字节。常规文件上传采用串流，重试从同一文件句柄的起点读取。 [固定 Laravel Rust 文件处理](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/body.rs) · [固定 Laravel Rust 发送流程](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/sending.rs)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client`。46 项通过，追踪夹具由父测试在独立进程内运行。两项新增回归逐次核对 503／200 状态、录制内容和真实服务器回显，覆盖原始正文固定长度、multipart 表单字段、附件名及完整正文重放。`testing_request_attachments` 另通过 2 项，覆盖 TestApp 上传和准备错误。框架库与 `http_client` 严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/http-recorded-upload-{baseline,final,inbound}.log`。

## HTTP 重试条件遵循剩余尝试次数 {#http-retry-condition-budget}

2026-12-26 从 `182e0a46d` 接续。固定 Laravel Rust 先确认错误可重试且仍有尝试次数，再调用重试条件。OpenRust 底层 `RequestBuilder` 配置 `retry_when` 后，即使没有重试次数也会运行回调。现在在调用条件前检查剩余次数，最后一次失败保留实际响应。 [固定 Laravel Rust 重试条件](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/sending.rs#L81-L100)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client`。本机 HTTP 服务持续返回 503，底层构建器分别验证未配置重试、只允许一次尝试及允许两次尝试时的请求次数、条件调用次数和最终响应。原生 `PendingRequest` 在同一服务上验证失败序号从 1 开始。完整目标 44 项通过，一个独立追踪夹具由父测试执行。框架库及 `http_client` 目标严格 Clippy、全仓格式和三语正文检查通过。

## LR-04 原生文件上传长度 {#native-file-content-length}

2026-12-26 从 `fa08c1cee` 接续。固定 Laravel Rust 的原生文件请求以打开的文件长度设置 `Content-Length`。OpenRust 已获取长度，但原生 `body_file` 未把它写进请求。回环消费者收到分块请求后返回 411。现在默认使用文件的已知长度，调用方显式指定传输编码时沿用其编码。重试仍从同一文件句柄的开头重放。[固定文件请求构造](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/client/src/http/client/body.rs#L109-L114)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_client`。定向回归让真实 HTTP 服务逐次校验 `Content-Length` 及正文长度，非空和空文件均在 503 后成功，既有 multipart 重试同步通过。完整目标报告 43 项通过、1 项为独立追踪夹具。框架库和测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式及三语正文检查通过。

## Windows 调度与 S3 开关回归

2026-12-19，Windows x64，`6e2afef4a` 上的队列启动校验快照。最初 `alignment_services` 通过 16 项、失败 2 项。调度测试依赖 Unix 程序 true，Windows 改用系统 cmd.exe 的成功退出命令，仍通过 Artisan schedule:run 检查实际进程、延迟注册和时长事件。S3 关闭时的磁盘解析应返回 UnsupportedOperation，启用时继续运行原复制、移动、对象键编码、ACL 和拒绝复制后不删除的断言。

守卫 `rel-win-flow-86f9`，Rust 1.99.0，隔离快照执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test alignment_services`（与队列目标合跑）以及追加 `--features s3` 的独立复验，两组各 18 项通过。S3 使用本机回环协议服务，未访问托管对象存储。Rust 1.100.0 工作区分批格式、严格 Clippy 通过。见 `qb-def.log`、`qb-s3-retry.log` 和 `qb-clippy-retry.log`。

## 2026-12-18 HTTP 客户端

macOS、Rust 1.100.0，默认 `openrust-framework --test http_client` 共 43 项通过，独立追踪夹具由父测试执行。新增消费者在两个应用各注册一个 `Client` 并并发请求同一模拟 URL，分别获得各自响应和 User-Agent；只有显式放行的应用能连接回环服务。单请求 User-Agent 覆盖后，下一请求仍使用应用默认值。现有钩子、克隆传输复用、请求级传输变更和供应商 307 禁止跳转专项同期通过。

`cargo test --locked -p openrust-framework --features sanctum --test http_client` 通过 40 项，独立追踪夹具由父测试执行。覆盖构造首错、出站拒绝、连接与解码错误脱敏、状态错误保留响应、模拟录制、真实流独立消费、重定向地址与事件脱敏。`2dbac2607` 补测相对路径的 PDF 二进制附件和原始文件，供应商客户端收到 307 后目标端点收到零次请求。真实 503 重试覆盖原始文件与 multipart。

后续单独运行 `streamed_events_enforce_idle_time_and_cumulative_bytes_on_the_wire` 和 `retry_after_beyond_the_deadline_keeps_the_first_network_response`，各通过一项。`068ce2abb` 在回环 HTTP 下累计 11 字节后拒绝下一条事件，22 字节时两条均可读，随后空闲超时。`7477ce104` 对 60 秒与 HTTP 日期两种 Retry-After 均在 2 秒总预算内保留首个 429 和正文。扩展消费者按各自组合另验。

LR-05：按 Redis PUBLISH 接收数收齐统计回复，缺失、超时或解码失败返回 503。新增流提前结束、错误和完整合并用例，未运行。前批 86ffd53de 已推送 master。

LR-05：保留 7837d40d8 reverb/app.rs 的 Presence 断开行为，补充本仓 pusher:signin 登录连接。新增签名 HTTP 与四条 WebSocket 连接的隔离用例，未运行。前批 1a5618017 已推送 master。

LR-05：Presence 清理携带原订阅标识，Lua 在删除前原子核对。only_latest_presence_join_can_acknowledge_once 补重复退订和待确认连接清理断言，未运行。前批 4ce817fc8 已推送 master。

LR-05：续租快照保留连接与订阅标识，Lua 续租及本地断开前分别核对；only_latest_presence_join_can_acknowledge_once 增加新旧续租结果断言，未运行。前批 2e7876ee5 已推送 master。

LR-05：Presence 通过 Lua 回传当前订阅标识，只有匹配的首次确认能启用身份并发送快照。新增过期确认、成员权限和重复确认用例，未运行。前批 afabb6f52 已推送 master。

LR-05：对照 7837d40d8 reverb/channel.rs 的 subscribe，重新提交有效签名替换旧成员；Redis 脚本在生成快照前移除已变更的旧身份。新增资料刷新与换人用例，未运行。前批 acff35385 已推送 master。

LR-05：对照 7837d40d8 reverb/message.rs、app.rs 和 frame.rs，Frame.data 由 String 改为 serde_json::Value。REST 和协议事件仍传字符串，客户端事件直接传 JSON。迁移 channels 与 transport 消费者，Redis 节点须同步升级。未实测。前批 71918ed18 已推送 master。

LR-05：对照 7837d40d8 reverb/app.rs 和 frame.rs，订阅频道名超过 164 字符时鉴权前返回 InvalidChannelName。新增 WebSocket 边界用例，未运行。前批 eed652f68 已推送 master。

LR-05：对照 7837d40d8 reverb/connection.rs 和 frame.rs，未知应用由 HTTP 404 改为升级后 4001，消息和帧限制 1024 字节。transport 补三种拒绝及关闭帧断言，未运行。前批 40a568b97 已推送 master。

LR-05：对照 7837d40d8 reverb/connection.rs 的 Closing 路径，服务关停先关闭接收端再排空出站帧。签名批量发布用例改为停止服务后读取 20 条消息及关闭帧，未运行。前批 802c320e8 已推送 master。

LR-05：按 7837d40d8 的 reverb/mod.rs 和 connection.rs 实现并发写入调度，慢连接释放许可后继续等待原超时。新增等待取消与单许可竞争用例，未运行。前批 163a40934 已推送 master。

LR-05：对照 7837d40d8 reverb/connection.rs，出站每批至多 64 帧并共享 10 秒超时。已补签名发布顺序用例，未运行；并发写入调度仍待核对。前批 bbdb5f06d 已推送 master。

LR-05：对照 7837d40d8 reverb/mod.rs 的 Log，诊断队列容量 1024，满时跳过格式化；WebSocket 与 REST 不再直接写标准错误。新增关闭、满队列及接收端退出用例，未运行。前批 66d6602ec 已推送 master。

LR-05：对照 7837d40d8 reverb/commands.rs，拆分无应用和缺凭据诊断，补充重复 ID、Key 及空白凭据拒绝用例。未运行。前批 0f7b465c9 已推送 master。

LR-05：对照 7837d40d8 reverb/commands.rs，使用 rustix 调高独立启动进程的文件软上限，macOS 目标不超过 10240。补充上限计算用例，未运行。前批 c9eaa5eb7 已推送 master。

LR-05：对照 7837d40d8 crates/reverb/src/reverb/commands.rs，reverb:start 使用长运行定义，捕获输出时在读取配置和绑定端口前返回 1。新增 TestApp 消费者，未运行。前批 62c9944e8 已推送 master。

LR-04 对照 7837d40d8 redis.rs 具名共享与替换语义：本仓 extend 回调移至注册表锁外，按初始化身份发布，检测同管理器内的同步等待环。alignment_services.rs 补嵌套依赖、成环后恢复、回调内替换配置用例，尚未运行。

LR-04 对照 7837d40d8 crates/redis/src/redis/connection.rs:65：单条类型化连接不经骨架名称映射，避免空 URL 静默连接本机。alignment_services.rs 增补独立名称和错误定义用例，未运行。

LR-04 对照 7837d40d8 crates/redis/src/redis/connection.rs 的 log 与 tests/redis.rs 的 commands_are_logged_once_without_their_arguments：在传输重试外记录命令名、连接名、数量和耗时，失败只保留过滤后的错误码。cache_facade.rs 已补单命令和管道日志断言，未运行。

LR-04 对照 7837d40d8 crates/redis/src/redis/connection.rs 的 Server::checked/send 与 should_repeat：共享连接超过 5 秒无回复时探活，超时或断线后按实例移除；单条命令仅 READONLY 或白名单读断线重试一次。tests/redis.rs 的 CLIENT KILL 后只读一次缓存，不由调用方重试。待运行及补故障注入。

LR-04 对照 7837d40d8 crates/redis/src/redis.rs：RedisManager::new 接收类型化配置，按名延迟解析，manager 返回 Inject。原配置仓库和底层连接迁至 from_repository、raw_connection、purge_raw，Facade 保留即时配置检查。tests/redis.rs 增补真实双库连接替换、清除、移除后旧句柄读取，待运行。

LR-04 对照 7837d40d8 crates/client/src/http/client/response.rs：header 返回文本，Scout RetryAfter 改用 header_value，邮件、AI、网关、Telescope 和登录回调按文本读取。bytes/text 共享原始缓冲，文件和流显式收集。http_client.rs 增加游标、非文本头、无效 UTF-8 与流收集用例，未运行。

LR-04 对照 7837d40d8 client/error.rs:236 和 pending.rs:631，原生构造与模拟错误迁为 Error::Invalid(InvalidRequest)，保留首错，is_stray 区分未匹配请求。原 RequestBuilder 的单元变体不变，待集中验收。

LR-04 对照 7837d40d8 client/error.rs:104。Error::Connection 从单元变体迁为携带 ConnectionError 的变体。保留旧构造器的 Timeout 和 ConnectionNotEstablished；原生请求超时走 ConnectionError。涉及 Webhook、Scout、搜索、云代理和观测用例，未验收。

LR-04 对照 7837d40d8 client/error.rs:46、89，HTTP 状态错误由 RequestFailed 迁为 Status，影响 WebSocket、重试、搜索、AI、队列、Scout、云代理和观测分类。保留 response() 访问及 4xx 判定，待集中实测。

LR-04 对照 7837d40d8 client/error.rs:292，Response::json 解码失败迁为 Error::Decode，保留 InvalidJson 用于编码。翻译驱动与观测分类同步迁移，待核对响应状态、错误来源和脱敏边界。

LR-04 对照 7837d40d8 client/sending.rs:194 和 stream.rs::so_far，真实流的录制快照不共享可消费正文。原生 PendingRequest 支持本仓 redact_url 和 redact_payload，回调匹配后再脱敏。native_fake_redacts_recordings_without_consuming_a_live_stream 未运行。

LR-04 对照 7837d40d8 client/fake.rs、request.rs，client::Request 迁为只读发送快照，原可变请求类型迁为 TransportRequest。涉及中间件、网关及 Telescope 测试，待验证嵌套、序列和放行行为。

LR-04 对照 7837d40d8 client/service.rs，Client 由 HttpClientServiceProvider 默认注册；显式客户端仍使用应用 Factory 的模拟响应，客户端配置先于请求配置。native_client_runs_hooks_on_fakes_and_shares_only_client_transports 覆盖回调次数和客户端构建次数，尚未运行。

LR-04 对照 7837d40d8 client/body.rs 和 pending.rs:515，原生 body_file、attach 按应用根目录打开文件并复用本仓可重读正文；configure_transport 在首次真实请求时构建并按请求复用。已补本机 503 后重试用例，未编译运行。

LR-04 对照 7837d40d8 client.rs、client/pending.rs：PendingRequest 改为可复用并可直接等待的原生构造器。原 Factory、Http、Pool 和 Batch 使用的构造器改名 RequestBuilder；AI、内容审核、OIDC、Socialite、翻译、短信、搜索和云端代理显式类型同步迁移，原方法调用保持不变。需验证实际 HTTP、扩展组合与失败路径。

LR-04 对照 7837d40d8 client/response.rs 和 stream.rs 的 url()，Transport 每跳保留实际地址，派发响应事件和录制时按对应请求快照替换，手工构造且尚未派发时为空。http_client 重定向和 redact_url 断言已补，未运行。

LR-04 对照 7837d40d8 client/stream.rs：StreamedResponse 沿用 Response，新增 chunks、events 和 into_response，复用上游 SSE 解析。成功响应正文由整段限时改为逐块空闲限时，旧 into_stream 同步变化。client_events_preserve_fields_across_chunks_and_stop_after_errors 未运行，待真实 HTTP 验证。

LR-04 对照 7837d40d8 client/sending.rs:35、client/retry.rs:70，PendingRequest 支持 total_timeout、Backoff::exponential，429/503 延长等待但不能越过截止时间。retry_budget_counts_fake_retry_after_and_exponential_backoff 覆盖模拟请求的临界值，未运行，真实网络待验。

## LR-02/05 Reverb 授权边界

对照固定上游 `7837d40d8` 的 `crates/http/src/broadcast/channels.rs`。macOS、Rust 1.100.0 默认功能，通过构建守卫运行 `cargo test --locked -p openrust-reverb --test transport --test user_auth_contract`，12 项通过。Reverb 与 Pusher 真实 HTTP 验证 200 字节连接 ID 的私有频道签名，201 字节、非法格式及空私有和在线频道返回 400，公开及加密频道返回 403。非法请求在解析守卫或用户前结束。用户授权另验 198 位首段、签名原文、访客 403、正文超时 408 和跨请求闪存保留。自定义驱动仍负责解析自己的请求。

## LR-04/05 广播消息与发布批次

对照 `7837d40d8` 的 `crates/events/src/broadcast.rs` 与 `broadcast/reverb.rs`。macOS、Rust 1.100.0 默认功能，经构建守卫运行 `cargo test --locked -p openrust-reverb --test publish_batches`，2 项通过。本机 HTTP 接收器验证 100、101 个频道分别发送一批和两批，保留顺序与载荷，省略未指定的 `socket_id`。应用时钟前移两天后逐批核对签名、时间和正文摘要。第二批遇到 307 不跟随跳转且停止发布。

SQLite 内存队列通过 `TestApp::artisan` 运行 `queue:work --once --tries=2 --backoff=0`。201 个频道的第二批遇到 429 或 503 后任务重新入队，第二次执行从第一批重新发送，接收器共收到五次请求。消费者可能重复收到第一批。403 后任务直接结束。此处验证同进程 Artisan，未覆盖跨进程重启。

## LR-04/05 类型化广播连接（待验）

对照 7837d40d8 crates/core/src/config/broadcasting.rs 和 crates/http/src/broadcast/mod.rs。新增 Broadcasting、ConnectionConfig、Reverb、Channel::into_wire_name 和 grant；序列化配置交 BroadcastManager 与 ReverbBroadcaster，默认 discard，骨架 null 与 options 继续支持。未编译，待默认关闭与 Reverb 启用、IPv6、配置缓存、端点错误、超时、代理前缀、HTTP 授权与 WSS 在线频道签名验收。

## LR-01/04 Inertia 实时属性接入原生广播（待验）

对照 7837d40d8 crates/http/src/inertia/mod.rs:596、635。on 由事件推断原生 Error 或旧 HttpError，on_channel 使用派生事件名和原生 Channel；旧 BroadcastName 不再要求 ShouldBroadcast。原先显式指定 on 泛型的调用改为传事件引用推断；双契约类型需标注错误类型。待实际 HTTP、Reverb 与浏览器核对公有、私有、在线频道、运行时别名、空列表、错误传播及局部刷新；未编译验收。

## LR-05 Reverb 订阅统计（待验）

对照 7837d40d8 reverb/src/reverb/{app,api,channel}.rs。连接统计按有效订阅去重，分布式在线频道首次确认才计数，连接配额仍按打开的连接计算。成员列表错误返回空对象，info 字段去除首尾空白。待单节点与 Redis 多节点实测。

## LR-05 Reverb 发布校验（待验）

对照 7837d40d8 reverb/src/reverb/api.rs 的 Refusal 和 Errors。非对象返回 400，单条和批量事件按字段汇总 422，保留本地频道名检查。待实测错误字段索引、空批次、可选字段类型，以及校验失败时本地和 Redis 不投递。

## LR-05 Reverb 签名 REST 成员断开（待验）

对照 7837d40d8 reverb/src/reverb/{api,app,channel}.rs。SignedRequest 要求 auth_timestamp 与服务器时间差不超过 600 秒，Rust 和 Python 消费者改为动态时间戳。terminate_connections 按应用及在线频道成员 ID 取消连接，Redis 模式发布至各节点。待实测签名边界、重复请求、异应用同名成员、两节点断开与退订清理。

## LR-05 Reverb 消息与心跳（待验）

对照 7837d40d8 reverb/src/reverb/{connection,message}.rs。文本与二进制共用 JSON 解析和限流，支持重发握手；收到控制帧后使用控制 Ping。服务端连续两个 ping_interval 静默后发送 4201 并关闭，activity_timeout 保留为客户端握手参数。待实际 WebSocket 消费者、无效消息、签到及在线频道断开清理验收。

## LR-05 Reverb 连接策略（待验）

对照 7837d40d8 core/src/config/reverb.rs 与 reverb/src/reverb/{connection,app,frame}.rs。环境变量接入来源列表、频道配额和可选固定窗口限流。连接分别计数，频道超限返回 4300，文本帧超限返回 4301 并可断开。待实际 WebSocket、Redis 在线频道、重复订阅、退订复用、窗口恢复和多应用隔离验证。

## LR-05 Reverb 直接 TLS {#reverb-direct-tls-linux}

对照 7837d40d8 的 reverb/src/reverb/tls.rs、commands.rs 和 core/src/config/reverb.rs。共用 ReverbRuntime 读取 options.tls.certificate/key，按应用根目录解析。tokio-rustls 直接监听 HTTPS/WSS，握手超时 10 秒并限制并发。

候选 `16b3311bd` 的完整 Linux x86_64 镜像以实际 `artisan reverb:start` 加载独立证书和密钥，以嵌入模式加载合并 PEM。两条启动路径在回环完成签名 HTTPS 发布与真实 WSS 订阅。并发的一个未完成握手约 10 秒关闭，正常 HTTPS 和 WSS 在等待期间仍能工作。两进程收到 SIGTERM 后退出 0。证书不存在和密钥不匹配分别在启动阶段退出 1。未配置证书时，独立入口继续接受普通 HTTP 并拒绝未签名请求。完整镜像的包发现及 `reverb-config` 发布通过，轻量预设的 Artisan 命令表未登记 Reverb。

同一完整镜像的实际独立进程在回环 WebSocket 上验证文本和二进制消息共用限流窗口，超限先返回 4301 再关闭。控制帧往返后，两次 Pong 均刷新心跳，后续静默由服务器发出 4201 并关闭。重发握手得到相同的连接标识。两个实际客户端进入同一在线频道，静默成员超时关闭后，另一个连接收到成员移除事件并继续在线。两个并发订阅端均按序收到两批签名 HTTP 发布的 20 条消息。探针关停退出 0。证据为候选目录的 `reverb-direct-candidate.log`、`reverb-presence-heartbeat-candidate.log` 和 `reverb-multiple-sockets-candidate.log`。真实跨节点拓扑、慢接收连接和正式证书按相应验收项跟踪。 [候选 Linux 制品](../08-04/docker.md#rel-v01-16b3311bd-linux) · [独立代理与浏览器](../08-02/README.md#rel-v01-16b3311bd-reverb-windows)

## LR-04 广播队列任务

对照 7837d40d8 events/src/broadcast.rs:225、348。派发和 Worker 注册共用 broadcast.deliver.v1，未发布阶段不兼容旧任务名。原生类型化和匿名广播分别使用事件类型和广播名称显示，固定已解析的连接与队列，三次尝试，退避 1 秒、5 秒。Reverb 用 queue::delivery::refused_status 区分永久拒绝。[本机独立 Worker、事务与拒绝分类已验](#rel-v01-reverb-queued-delivery)，正式扩展组合另验。

## LR-04 类型化事件提交时序

对照 7837d40d8 events/src/event/mod.rs:490 的 hold 和 core/src/event.rs。按派发上下文暂存普通类型化监听器，即时监听器成功后才安排广播和普通监听器。event::dispatch 捕获调用位置，轮询时要求应用作用域。[三库提交时序与队列监听](#rel-v01-event-failed-dispatch)已验，嵌套派发与嵌套回滚仍分开跟踪。

- 核对固定 Laravel Worker 的尝试次数、退避、超时、停止条件、失败记录、手工重试、队列监听器和 Context。复用 `v0.x` 的尝试隔离、超时取消、失败重试、队列监听器和实际 Worker 验收路径。 [Laravel Worker](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Worker.php) · [Laravel RetryCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Console/RetryCommand.php) · [Laravel Context](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/context.md)
- 实现 `queue:work` 的单次、空队列退出、数量、时间、重试和超时选项。SIGTERM 结束领取等待，并让正在执行的尝试完成。每次尝试使用独立容器与 Facade 作用域，Rust 超时取消当前 Future。可通过 JobMiddleware 继续、短路或释放任务。WithoutOverlapping 复用原子缓存锁。
- 默认迁移创建 `failed_jobs`。支持数据库 UUID 失败存储、禁用失败存储、列表、重试、删除和清理。失败先保存记录再确认预约。手工重试保留原任务 UUID，生成新的派发标记，入队后仅移除原失败记录。跨存储的手工重试保持至少一次语义。
- 类型化队列监听器用编译期登记的稳定 ID 与 JSON 编解码。入队前捕获公开和隐藏 Context，每次尝试恢复并运行 hydrated 回调。dehydrating 回调可修改待序列化副本。PHP 任务对象序列化、Worker 进程级硬终止、queue:restart、失败钩子和其他内置中间件仍有差异。自行派生的任务需由应用管理其取消。
- 隔离基线 `063b0071`。Rust 1.94.0 格式、472 项锁定离线工作区测试、严格 Clippy、`./artisan queue:work --help` 和 `./artisan inspire` 通过。SQLite、真实 MySQL 8.4、Redis 8 均通过 HTTP 派发与独立 Artisan Worker 的重试、超时、失败记录、手工重试、SIGTERM 收尾、监听器事务边界和 Context 隔离。MySQL 独立验收库复验迁移、回滚与 fresh。
- 三语 Context 示例从正文抽取并在上述三种 Worker 路径运行。VitePress 构建、12 项通用浏览器检查及 6 项队列和 Context 专题检查通过。

[跨数据库批次发布与恢复验收](job-batch-cross-database.md)

[异常失败中间件与上游清单](fail-on-exception.md)
