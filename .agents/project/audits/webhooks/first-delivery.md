# Webhook 发送持久领取与首次投递

## 固定契约与实现

Spatie Server 固定提交 `6da6be3a721190bcdedcdef32d31d5980b77eb0e` 的 `CallWebhookJob` 以 2xx 为成功，未收到响应或命中可重试状态才继续，允许全量抖动 `0..=backoff`，可用 Retry-After 延长等待。OpenRust 复用指数退避和具名策略；本批把尝试编号、绝对期限和上限放在数据库。Retry-After 支持秒数与 HTTP 日期，日期直接以绝对时刻参与调度。队列只用于唤醒一次尝试，原生 Worker 设置单次预算。启用最终失败抛出时，当前 Job 将失败交给原生 Worker。同步 API 返回投递进度。事件载荷、上游全部异常及访问器仍按后续批次核对。[固定 Job 源码](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/CallWebhookJob.php)

采用同库事务写业务操作与投递意图。原生 Queue 收到提交后的 ID，提交与通知之间中断时，限定范围和数量的 Artisan 扫描从数据库恢复。扫描、同步与 Worker 共同使用基于数据库时钟的条件更新领取租约。领取与尝试开始记录同事务，写回校验租约及令牌，实际连接在事务外。接管时旧尝试标记结果未知，端点应按稳定消息 ID 去重。HTTP 请求到达后的进程崩溃使本地结果无法确认，重试可能再次到达端点。[AWS Transactional Outbox](https://docs.aws.amazon.com/prescriptive-guidance/latest/cloud-design-patterns/transactional-outbox.html)

持久化版本化请求、稳定消息 ID、原始正文及签名引用。相同范围与幂等键、相同快照返回旧 ID，快照改变时返回冲突。业务事务回滚随之移除发送意图。快照拒绝内联密钥和敏感请求头，队列数据仅含投递 ID。应用策略在每次尝试重新校验当前端点许可与凭据引用；默认策略要求 HTTPS，按次解析并验证全部地址。HTTP Client 固定连接、保留 Host 和 SNI、保持证书校验并禁止代理和重定向。保存有限状态与 HTTP 状态码，响应读取限制 64 KiB。超时与传输中断记为未知，重试受同一个截止时间与尝试上限约束。DB 和 Queue 驱动错误转换为脱敏包错误。

具名 Job 按数据库驱动、连接名、数据库名和范围隔离，避免选择不同连接时误用已注册的 Worker。生产布局中的 Worker 必须使用一致的逻辑连接、范围和授权策略。迁移与包发现一起启用，已有投递记录时拒绝回滚投递表。

## 已执行验收

Rust 1.94.0，使用 `4f19d7c29` 独立源码和已验收 Webhook 实现至 `289e12714`，再叠加本批文件。隔离锁图与根工作树分别更新，只接入已有锁定依赖。三语六组代码示例、Webhook Server 八个测试和 workspace/all-targets + 两特性严格 Clippy 通过。

`tests/webhooks_send_acceptance.py` 使用独立接收进程和二进制应用，在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 分别执行迁移、配置及路由缓存、真实 HTTP 登记、Artisan 发送和独立 Worker。验证原始二进制与独立 HMAC、固定连接及 Host、禁用重定向、事务回滚、并发幂等与快照冲突、跨范围和连接隔离、2xx／302／503、允许列表、Retry-After 秒数与日期、超时、预算耗尽、许可撤销、进程退出后重领与旧令牌拒绝写回。等待时间以数据库中保存的到期时刻验证，再在隔离数据库提前触发扫描或租约到期，以确定性覆盖竞争。日志位于 `target/tmp/webhooks-first-delivery/`。

现有接收回归的数据库队列计数曾在改动前基线与本批夹具上同样失败。诊断发现前置用例留下两个 `webhook-receipts` 任务，被恢复用例的全表计数混入。回归改为核对该用例实际使用的 `webhook-recovery` 队列，并在结束时检查其他队列的计数没有变化。修复后 SQLite 公开路由与控制器套件通过，记录 136 个 HTTP 请求及 83 次独立 Worker。原始正文、两种签名协议、包发布与配置缓存回归也通过。

WH-04／WH-05 保持开放。[Builder 派发和发送事件](dispatch-events.md)在后续批次已接入。任务定制、自动调度和入列丢失恢复、撤销前后时序、重放、端点／订阅、限流、日志保留、代理／mTLS／自定义 CA 和单机／集群部署门禁仍须分别验收。首次投递用应用授权的回环 HTTP 对端，TLS 边界来自上一批固定连接测试。MariaDB／SQL Server 尚未运行本批发送夹具。本批没有远程供应商或生产 TLS 结果。

Windows x64、Rust 1.95.0 补验 WS-07 的响应头判定。发送端在可重试响应且启用该设置时采用 Retry-After。缺失、非法或超出范围的值回到常规退避，排除的状态码也不因响应头进入重试。测试覆盖秒数、HTTP 日期、禁用设置及非法值。发送包 12 项测试通过，本次为包级复验。日志为 target/tmp/moderation-win-02f9871d9/webhook-retry-after-windows.log。

Windows x64、Rust 1.95.0 补验持久投递结算中的重试时间。测试覆盖退避和 Retry-After 取较晚时刻、过期日期提示、缺少退避、极大退避以及恰好到达截止时不安排重试。固定上游也在最后一次尝试跳过释放重试；原生持久结算继续检查尝试余额。发送包 13 项通过。此批验证包级时间判定，日志为 target/tmp/moderation-win-02f9871d9/webhook-retry-deadline-windows.log。

Windows x64、Rust 1.95.0 的真实 HTTP／Artisan 投递验收补齐非法 Retry-After。接收端首轮返回 503 和无法解析的合并值 15, 30，持久化的下次可投递时间与该次结束时间相同，符合夹具零秒退避。第二次实际发送成功，数据库记录两次尝试。SQLite、独立 PostgreSQL 18.7 和 MySQL 8.4.13 的完整发送夹具均通过。日志位于 target/tmp/moderation-win-02f9871d9/webhook-retry-http-*.log。

Windows x64、Rust 1.95.0 补验实际投递的重试截止边界。隔离接收端返回 503 且建议等待 86400 秒，投递截止时间设置为约两分钟后。发送命令在首次尝试后结算失败，数据库只保留一次 503 结果，再次调用命令返回不可领取，接收端记录也只有一次请求。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的发送夹具均通过。日志位于 target/tmp/moderation-win-02f9871d9/webhook-deadline-http-*.log。

## 重复 Retry-After 响应头 {#duplicate-retry-after}

2026-12-27 从 `09dce6cd0` 接续。固定 Spatie 读取 Laravel HTTP 响应合并后的字段值，再按秒数或 HTTP 日期解析。`Retry-After` 的语法只容许单个值。真实 SQLite 投递的基线收到两行 `Retry-After: 15` 和 `Retry-After: 30`，保存了第一行的 15 秒。发送端现在仅解析单个字段行。重复行使用已配置的退避。单行 HTTP 日期保留其合法逗号，单行非法合并值仍回退。 [固定 Spatie 重试策略](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/CallWebhookJob.php#L204-L260) · [固定 Laravel 响应取值](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Client/Response.php#L162-L171) · [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html#section-10.2.3)

Windows x64、Rust 1.99.0 经构建守卫设置 `TEST_WEBHOOK_SEND=core`，运行 `cargo +1.99.0 test --locked --offline --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol send:: -- --skip send::admin:: --test-threads=1 --nocapture`。SQLite、隔离的 MySQL 8.4.13 和 PostgreSQL 18.7 各通过一项。应用接收真实回环 503，Artisan 发送后以数据库时刻核对零秒退避，第二次发送成功并保留两次尝试。同步复验单行秒数、日期、非法合并值、状态筛选、截止和 Worker 领取。日志为 `target/tmp/artisan-db-sqlsrv/webhook-duplicate-retry-after-baseline.log` 与 `target/tmp/artisan-db-sqlsrv/webhook-duplicate-retry-after-rebuilt.log`。

`cargo +1.99.0 test --locked --offline -p openrust-webhook-server --lib` 四项通过。发送包的库与测试、`webhook_protocol` 测试目标通过严格 Clippy。修改文件格式、三语正文和差异检查通过。
