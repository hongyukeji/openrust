# Webhook 出站人工重放

## 显式选择投递的批量重放 {#batch-replay}

2026-12-27 从 `2d3d545be` 接续 WH-06。原生 `DeliveryService::replay_batch` 和 `webhook-server:replay-batch` 接收 1 至 100 个互不重复的投递 ID，先校验整份输入，再沿现有单项重放或恢复策略逐项授权和登记。各项事务独立，保留成功登记，按输入顺序返回有界结果。Artisan 对部分失败输出完整报告并退出 1。

Windows x64、Rust 1.99.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的三个 `send::replay_batch` 用例通过真实 HTTP、Artisan 和独立 Worker。实测重复和无效 ID、超量和互斥选项拒绝、逐项混合结果、成功来源的额外权限、过期恢复的独立权限、两种退出状态、原尝试与稳定签名消息 ID。SQLite 单项重放、取消和过期恢复回归通过。验收目标和启用两个 Webhook 特性、Redis 及 S3 的实际应用夹具均通过严格 Clippy。现场日志在 `target/tmp/artisan-db-sqlsrv/webhook-replay-batch-matrix.log`。

## 已取消和已到期投递的恢复 {#restore-terminal-delivery}

2026-12-27 从 `d99aef855` 接续 WD-06／WH-V23。应用可用 `DeliveryService::restore` 或 `webhook-server:replay --restore` 申请新代次。恢复调用策略的独立入口 `authorize_restoration`，默认拒绝，Worker 每次发送前再按原投递状态核对。恢复继续使用原消息 ID 和正文，受现有代次、尝试、期限、限额、当前端点和凭据许可约束。原投递及尝试历史继续保留。

Windows x64、Rust 1.99.0 经构建守卫运行 `webhook_protocol` 的三个 `send::endpoints::restore_*`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 通过 Artisan、Worker 与回环 HTTP，实测待处理、范围、普通权限、未获独立授权、活动代次以及端点地址变动、暂停和删除的拒绝。实际恢复同一目的地的已取消投递，并核对获准的新凭据、原签名消息身份和原尝试。过期投递经 Artisan 恢复扫描收尾，登记后的授权撤回阻止实际传输，重新授权的下一代次独立成功。SQLite 原端点和失败／成功重放路径回归通过，验收目标与启用两个 Webhook 特性、Redis、S3 的应用夹具通过严格 Clippy。现场日志在 `target/tmp/artisan-db-sqlsrv/webhook-restore-closed-delivery-retry.log`。

## 通过应用授权复制为新消息 {#copy-publication}

2026-12-27 从 `ed21038d4` 接续 WD-06／WH-V23。固定 Spatie Server 在自动重试中沿用消息 ID，Svix 文档将人工重试独立处理。OpenRust 另提供 `DeliveryStore::copy_publication`，授权策略取得可信范围、操作者、原因和事件类型／版本。调用通过后，以同一范围发布的幂等键约束登记新消息，并在现有扇出事务中记录原消息、操作者和原因。Worker 使用同样的目标许可与正常发布预算。复制保留原正文的字节且使用自己的消息 ID，按新发布当次的订阅发送。普通发布收据与诊断形状沿用原契约，应用经独立授权用 `inspect_publication_copy` 读取复制审计。[固定 Spatie Server](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/README.md#delivery-ids) · [Svix 重试参考](https://docs.svix.com/retries#manual-retries)

Windows x64、Rust 1.99.0，经构建守卫运行 `webhook_protocol` 的三个 `send::fanout::copy_publication_*`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 实测两路并发登记得到同一收据，普通发布键、不同来源、原因和预算冲突均无写入。实际 HTTP 验证只读身份和跨范围拒绝，Artisan 恢复和 Worker 按更新后的订阅发送并留存原投递历史。还验证了三库升级前发布、迁移重跑、已有审计的回滚保护、正文清理后拒绝再次复制及独立副本仍能发送。SQLite 既有扇出和人工重放回归通过，验收目标和启用两个 Webhook 特性、Redis、S3 的实际应用夹具通过严格 Clippy。修改文件格式、三语正文和品牌检查通过。现场日志在 `target/tmp/artisan-db-sqlsrv/webhook-copy-publication-final.log`。

## 具名端点凭据轮换 {#managed-endpoint-credential-rotation}

2026-12-26 从 `7d649b2e2` 接续 WD-03／WD-06。此前应用策略批准了新凭据后，具名端点仍校验原投递的绑定修订，导致同一端点完成轮换后无法重放。新代次只采用同一范围、同一端点、同一签名目的地的较新启用修订，并核对当前凭据与批准的替换引用一致。登记事务锁定并重验当前许可，Worker 继续按新快照核对。原投递及尝试保留原记录。[Webhook 方案](../../plans/webhooks.md)

Windows x64、Rust 1.99.0 经守卫对 `TEST_WEBHOOK_SEND=endpoints` 和 `TEST_WEBHOOK_SEND=replay` 分别运行 `cargo test --locked --offline --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol send:: -- --skip send::admin:: --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 共六项通过。真实 HTTP 接收端核对同一目的地使用新凭据、原尝试和消息保留，并覆盖凭据未登记、目的地改动、暂停、删除及直接 URL 重放。三语文档内容检查及改动文件格式通过。正式跨主机、托管服务和发布制品仍按原矩阵验收。

## 决策与边界

原投递的自动重试继续使用同一投递 ID 和尝试预算。人工重放经应用授权后，原子写入独立投递和审计行，并从原快照保留消息 ID、正文和目标。重放按原投递及代次分配稳定 ID，唯一约束阻止两个并发请求登记同一代次。已有活动重放时拒绝继续登记；重放投递本身不能用作新的原始投递。原投递的状态和尝试历史保持可查。此模型借鉴 Svix 分开处理人工和自动重试的做法，代次、预算及权限规则遵循本项目 WD-06。[Svix 重试参考](https://docs.svix.com/retries#manual-retries)

新增 `DeliveryService::replay`、`ReplayPolicy` 和 `webhook-server:replay`。请求权限按实际操作者、范围、端点、操作原因与来源状态核对，生产应用须提供自己的可信身份绑定。`--actor` 是传给应用策略的操作标识。成功项要求显式选择并由策略额外批准。请求与实际尝试都复核操作者授权、当前端点许可和凭据；策略区分申请和尝试阶段，可在申请阶段调用应用限流。包强制单个原投递最多十代、每代最多十次、最长一天，策略可进一步收紧。[范围登记限额和共享发送额度](delivery-limits.md)已在后续批次接入。

策略可登记替换签名凭据的引用。审计表保存原凭据与重放凭据的引用、操作者、原因、代次、来源状态及登记时间。密钥保留在应用的凭据解析中。重放通过现有 Scheduler、Queue／Worker 或显式同步投递路径重新签名和发送。凭据撤销或已登记的批准范围变化会阻止实际传输。接收方仍可按稳定消息 ID 去重。原始正文失效时拒绝登记，重放审计存在时拒绝回滚相应迁移。

## 验收范围

Windows x64 使用同一 SQLite 拓扑验收制品，启用 `FIXTURE_SEND_REPLAY=1` 复跑通过。覆盖人工重放授权、并发代次、凭据轮换、独立重试预算和原尝试历史。日志见 `target/tmp/webhook-recovery-win/send-win-replay-sqlite.log`。 [制品记录](topology.md#windows-x64-固定源码数据库队列复验)

Rust 1.94.0 隔离源码叠加 `eef630f3d` 的 Webhook 实现及本批文件。使用 SQLite、PostgreSQL 18.7、MySQL 8.4.13 的隔离数据库、实际 HTTP、Artisan、恢复扫描和独立 Worker。覆盖跨范围、无策略、操作者与申请限流拒绝、并发代次、活动冲突、保持原历史、实际 HMAC 凭据轮换、发送前撤销和批准的凭据引用变更、独立尝试与截止时间、成功项高权限、正文失效以及迁移保护。出站定时恢复和具名 Job 回归通过，SQLite 接收回归包含 136 个真实 HTTP 请求和 83 次独立 Worker。八个包测试、三语六组编译示例、全仓格式与双特性 workspace/all-targets 严格 Clippy 通过。记录在 `target/tmp/webhooks-outbound-replay/`。

本批覆盖已终结失败及显式获准的成功项。[端点当前许可](endpoints.md)、[重放审计保留期](replay-retention.md)、[复制为新消息](#copy-publication)、[已取消和已到期投递的恢复](#restore-terminal-delivery)与[批量重放](#batch-replay)已在后续批次接入。多主机部署验收仍开放。WH-04／WH-05 仍在推进。
