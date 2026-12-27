# Webhook 出站诊断

`DeliveryStore::inspect_delivery` 查询投递状态、已用与最大尝试次数、下次可领时间、截止时间及租约。`inspect_message` 使用 `publish` 回执中的内部消息 ID 查询事件类型、schema 版本、登记时间及首次投递 ID。`inspect_attempts` 按固定投递 ID 及递增尝试序号分页，每页 1 至 100 条，返回下一页游标。查询只取指定字段。尝试依投递表关联的范围约束，跨范围或不存在的投递返回空页。消息和投递详情不存在时返回空值。

`webhook-server:inspect` 将相同契约写成单行 JSON。Artisan 由可信运维操作，支持指定数据库和范围。[单次传输诊断](transport-diagnostics.md)通过独立选项返回有界网络观测。扩展未注册对公网的诊断路由。应用按自身授权规则开放范围后可重用公开服务。输出不含请求或响应正文、URL、密钥、Header、幂等键或完整快照。借鉴 Svix 分开查询消息与尝试、按已授权应用隔离并有界分页的职责。 [Svix 投递诊断说明](https://www.svix.com/webhook-monitoring/)

[消息和端点查询](#delivery-lookup)、[批量重放](outbound-replay.md#batch-replay)、[共享发布正文回收](publication-retention.md)、[出站快照与尝试留存](outbound-retention.md)及[幂等键到期释放](idempotency-expiry.md)已接入。固定地址 [HTTP CONNECT](http-connect.md) 与 [HTTPS CONNECT](https-connect.md) 已有本机证据。外部代理和多主机部署随目标环境验收。

## 签名消息和端点查询 {#delivery-lookup}

2026-12-27 从 `c06a942c5` 接续 WH-06。投递登记事务写入范围内的签名消息 ID 摘要和可选端点 ID。应用可调用 `DeliveryStore::find_deliveries`，Artisan 可用 `webhook-server:review message` 或 `endpoint` 走同一写库的有界分页。查询覆盖迁移后登记的原投递和重放，端点使用跨版本的稳定身份。索引键在快照清理后保留至投递历史删除，输出只包含投递 ID 与游标。

Windows x64、Rust 1.99.0 经构建守卫执行三个 `send::diagnostics::lookup_*`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 HTTP、Artisan 与实际发送通过。覆盖带自定义签名 ID 的直接投递及精确大小写、端点版本更新和删除、原投递与重放、范围隔离、权限拒绝、游标和非法参数、快照清理后定位及迁移回滚保护。SQLite 复验原有诊断、发布复制和批量重放，验收目标与两个 Webhook 特性、Redis 及 S3 组合的应用夹具通过严格 Clippy。改动文件格式和三语正文通过，现场日志在 `target/tmp/artisan-db-sqlsrv/webhook-delivery-lookup-matrix.log`。

## 验收

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过 Artisan 迁移、配置及路由缓存、真实 HTTP、具名连接的 Artisan 单行 JSON 与独立 Worker。覆盖待处理与成功状态、503 后 204 的尝试顺序、下一页及超大游标、非法限额、空订阅及有投递的发布消息、凭据和正文脱敏、应用权限拒绝及 CLI 跨范围隔离。SQLite 原有直接发送及扇出回归通过，接收路由套件的 136 个真实 HTTP 请求与 83 个独立 Worker 通过。Rust 1.94.0 隔离工作区格式检查、发送包九项合约、三语六组示例、受影响目标及应用夹具严格 Clippy 通过。
