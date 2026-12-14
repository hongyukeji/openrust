# LR-04 任务派发与超时错误

内建设置：对照固定框架 core/src/config/queue.rs，新增 DatabaseQueue、RedisQueue、DatabaseBatches、FailedJobs、DatabaseFailedJobs 及 Sync、Discard 连接。Discard 序列化到本地 null 驱动。骨架接入 DB_QUEUE_FAILED_CONNECTION 和 DB_QUEUE_FAILED_TABLE。Redis block_for 支持精确时长，保留整数秒，Beanstalkd 仍只接收整数。待集中验收配置缓存、独立失败库、批次表、Redis 亚秒阻塞及停止信号。

Queue 总入口、SqsQueue、SqsOverflow、AwsCredentials 和 CloudQueue 已开发。沿用 MANAGED_CLOUD_QUEUES_CONFIG 与 MANAGED_CLOUD_LOG_SOCKET；Provider 保留平台原始队列清单、地址和轮换凭据。骨架与类型化入口优先读取 AWS_ENDPOINT_URL_SQS。待集中验收配置缓存、凭据脱敏、SQS 回环、溢出存储和托管 Worker。

自定义连接（开发中）：对照固定框架 core/src/config/queue.rs 与 queue/src/queue/driver.rs。新增 ConnectionConfig::custom、CustomConnection、ConnectionDefinition 和 QueueManager／Facade::extend_typed；自定义驱动按 ASCII 小写注册和解析，旧 extend 仍接收原始 JSON。配置缓存要求 settings 可序列化，工厂按 DeserializeOwned 解码并复用同类型引用；与上游内存类型擦除不同，首次读取按 JSON 结构校验。仍需核对内建配置类型。待集中验收独立 Provider 两个命名连接、大小写、缓存重载、错误类型、脱敏、HTTP 与 Worker。

Registrar::queue 和 Drivers::extend 已接入应用服务注册。保留同步连接解析，按命名连接延迟初始化异步工厂，使用独立容器作用域与 OnceCell，失败或 panic 后可重试。完整应用在 booted 后检查驱动注册，不连接后端。待验收并发首次访问、初始化失败恢复、booted 注册、未知驱动启动失败、独立 Worker 派发及领取。

异步驱动能力：QueueManager 和队列 Facade 增加 connection_async，queue:clear、queue:work 和 horizon:clear 在检查 clearable 或 into_any 前取得实际驱动。同步句柄初始化后委托可选能力及分项统计。待验收冷启动首次清空、禁止清空不触发工厂、无清空能力、初始化错误与重试、实际 Worker 和 Horizon 扩展组合。

固定版 queue.rs 和 queue/dispatch.rs 的 after_commit 与 dispatch_borrowed：合并类型化任务、批量、批次和链首批次的事务回调入口。普通派发在登记回调前解析目标，dispatch_sync 保持立即执行。Schedule::job 记录调用位置，每轮借用任务并立即编码。待集中验收：三库事务提交、回滚与保存点，未知目标报错时机，QueueFake 可见性，独立 Worker 和 schedule:run 多轮执行及错误位置。

启动校验（开发中）：对照固定框架 queue.rs 的 validate、job.rs 的 duplicate_names、callback.rs 的 check_names 和 db/identifier.rs。QueueServiceProvider::boot 在注册处理器前校验默认连接、数据库队列与批次表、数据库失败任务表及类型化任务和回调的各自名称。保留本地隐式 sync，沿用 Repository 读取配置。原本在执行时才显示的无效表名和重复回调会提前阻止启动。待集中验收 HTTP 和 Artisan 正常启动、未配置队列、重复名称、错误默认连接、合法限定表名及无效表名。

对照固定框架 7837d40d8 的 queue/dispatch.rs、sqs.rs 和 job.rs。PendingDispatch 新增 deduplication_id，原 with_deduplication_id 委托新方法，沿用 FIFO 请求构造。普通队列忽略去重 ID。Worker 终态失败时将生效的 timeout 传入类型化 failed 和直接任务链 catch，公开 queue::JobTimedOut::after()。保留原始 QueueError::Timeout 与独立的 events::JobTimedOut。

对照固定版 worker.rs 和 batch.rs，终态超时在成员结算时转换为类型化错误。批次回调和子批次续跑记录通过可选 failure_timeout 持久化实际时限，恢复时重建 JobTimedOut，普通失败仍沿用原错误处理。使用既有 JSON 字段，不新增迁移。

尚未编译和验收。集中验证 SQS FIFO 与标准队列请求、Worker 默认时限和任务覆盖、硬超时与普通超时、重试与最终失败、三库独立 Worker 重启后批次 catch 和嵌套父批次传播、非超时错误和三语文档。
