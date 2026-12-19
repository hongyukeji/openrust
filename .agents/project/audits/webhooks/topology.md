# Webhook 单机与双节点验收

## 2026-12-19 三哨兵多数确认与少数派拒写

`tests/redis_sentinel_acceptance.py` 同机 Docker 分别启动单哨兵和三哨兵两组实例。三哨兵互相发现后向配置首位哨兵发送 `SIGSTOP`，余下两个仍能确认主节点；检查点复制后关闭旧主，两个哨兵完成选举。原进程两种配置的连接读回检查点，新主逻辑库 4 写入成功。再停止第二个哨兵，等待一秒发现缓存过期，原句柄写入报错，直连新主确认目标键不存在。验证范围为同一容器内五个进程，不覆盖跨物理机分区、托管控制面或未过期的旧连接写入。

## 2026-12-19 Redis Sentinel 自动发现

框架启用 `redis` 构建 `--test redis_sentinel`，由 `tests/redis_sentinel_acceptance.py <binary>` 调用独立测试。Docker 单容器三个 Redis 8 进程（主、副本、单哨兵，仲裁数 1），应用静态端口设为不可用的 1。类型化和配置仓储两种连接在逻辑库 4 建立检查点，确认复制后关停主节点，哨兵自动提升副本。原进程原句柄读回检查点并向新主写入，直接查询新主确认库 4 有记录、库 0 没有。此项是连接层验收，未覆盖多哨兵多数派、跨主机分区、TLS 或托管服务。

## 2026-12-19 网络分区、Redis 副本提升与分机交接

macOS arm64、Docker Desktop、Redis 8.12.2。开启 `webhook-client,webhook-server,redis,s3` 构建 `webhooks_app`。使用 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 隔离包装 `tests/webhooks_topology_acceptance.py <binary>`，将 `TEST_WEBHOOK_TOPOLOGY_{REDIS,OUTAGE,FAILOVER,S3,SCALING}` 五项分别设为 `1`。MySQL 8.4.13 与 PostgreSQL 18.7 两组均通过：

- 仅节点 0 失去写库连接时拒绝请求，节点 1 接收相同正文。节点 0 恢复后重投仍为同一接收记录。两节点共享的 Redis 同时承担缓存与队列，失联时选举拒绝、业务状态保留，不回退到数据库队列。
- 验证副本已复制检查点后断开复制网络，旧主确认入列，副本队列为空。切断应用 Redis 连接，提前测试库的补派时间，确认探测失败后预算仍为 2。手动提升副本并切换 TCP 入口，两进程竞争补派一条，预算剩 1。重放旧主残留消息后处理尝试仍为 1，派发跟踪行清空。一般断连场景另按真实冷却时间等待。未模拟 Sentinel 自动选举或云厂商控制面。
- SeaweedFS 私有附件读写、匿名拒绝、篡改、断连、崩溃补偿与删除、2→3→1 节点均通过。全部位于同一物理机。

### 分机及托管存储复验

两端部署同一修订的验收制品，使用独占空库、独占 Redis 和启用对象 ACL 的私有短期测试桶。两端通过环境提供相同的 `APP_KEY`、`DB_CONNECTION`（`mysql` 或 `pgsql`）、`DB_URL`、`REDIS_URL`、`AWS_ENDPOINT`（HTTPS 根地址）、`AWS_DEFAULT_REGION`、`AWS_BUCKET`、`AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY`，需要时设 `AWS_SESSION_TOKEN`。默认路径式寻址，虚拟主机式设 `AWS_USE_PATH_STYLE_ENDPOINT=false`。仅在可销毁环境设置 `TEST_WEBHOOK_DISPOSABLE=1`。脚本会迁移数据库、写入测试对象并消费固定队列，完成后销毁专用资源。不要在两个阶段之间复制节点目录。

两台主机使用同一新 UUID，通过各自构建守卫依次执行 `python3 -B tests/webhooks_peer_acceptance.py <binary> produce <UUID>`、`python3 -B tests/webhooks_peer_acceptance.py <binary> takeover <UUID>`。前者接收附件并在另一条收件提交后退出；后者从队列接管，校验原始字节、附件内容、匿名读取 403、Redis 派发及剩余积压。已在本机独立临时目录和进程、PostgreSQL／Redis／SeaweedFS 上通过。缺少授权的另一物理机及托管测试桶，尚未完成分机和托管实测。

## 2026-12-19 租约持有者精确匹配

SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别通过 `webhooks_send_acceptance.py` 与 `webhooks_routes_acceptance.py`。在真实网络请求和接收 Worker 处理中只改变数据库持有者 UUID 的大小写，旧进程不能结算，租约到期后重新领取成功。接收首次尝试为 `expired`，发送首次尝试为 `unknown`，第二次分别为 `completed` 和 `succeeded`。同时对派发意图、附件清理和尝试记录使用精确令牌条件；未单独注入附件清理令牌变体。

## 2026-12-18 失联、扩缩容与积压预演

补齐 PostgreSQL／database、MySQL／Redis 两组，两种数据库与两种队列的四个同机多进程组合均通过。MySQL／Redis 组另开 `TEST_WEBHOOK_TOPOLOGY_S3=1`，以固定摘要的 SeaweedFS 容器验证私有对象跨节点读取、失联与篡改拒绝、崩溃补偿和到期删除。两组另用独立新库运行 `receiver`、`send`、`worker`、`verified_rate`、`routes` 脚本，均通过。每库双入口 28 个真实 HTTP 和 6 个独立 Worker，公开路由组各 148 个 HTTP 和 89 个独立 Worker，覆盖去重、旧令牌、处理进程终止、恢复派发、入列后丢失、受控重放和附件回收。

macOS arm64、Rust 1.100.0。`webhooks_app` 启用 `webhook-client,webhook-server,redis,s3`。`tests/webhooks_topology_acceptance.py` 通过 SQLite 单节点、MySQL 8.4.13／database 和 PostgreSQL 18.7／Redis 8.12.2。后两组开启 `TEST_WEBHOOK_TOPOLOGY_{OUTAGE,OWNERSHIP,SCALING}=1`，后一组另开 `TEST_WEBHOOK_TOPOLOGY_REDIS=1`。两节点断开写库时拒绝新收件与登记，已有投递不消耗尝试；恢复后原 HTTP 进程继续处理。Redis 断开时持久收件保留、调度选举拒绝且不转投数据库。复验旧领取隔离、端点和凭据撤销、Scheduler 退出、共享附件与 2→3→1 进程交接。均在同一物理主机，未替代跨主机和托管存储验收。

SQLite 另跑 `tests/webhooks_{acceptance,receiver_acceptance,worker_acceptance,routes_acceptance,send_acceptance,verified_rate_acceptance}.py`。原文验签、重复事件竞争、入库后派发失败、延迟关联、强杀接管、受控重放、发送重试预算及双进程共享配额通过。默认与手动入口在配置缓存前后均拒绝 414／431／413，收件与任务数不变；超限预检用 `Expect: 100-continue` 避免客户端断管。未传完正文的请求均返回 408。

独立应用 `main` 仅启用 `webhook-client,webhook-server`，`tests/webhooks_backlog_acceptance.py --receive` 在三库通过。改用已声明的数据库队列和不存在的任务表模拟离线，补齐收件样本 `updated_at`。逐次比对快照，预演不派发、不改库，实际恢复仍拒绝缺少投递策略的应用。

## 2026-12-17 发送与多节点故障复验

经构建守卫运行 `cargo test --locked -p openrust --features webhook-client,webhook-server,s3 --test webhooks_app --no-run`，Redis 组合另加 `redis` 特性。以生成的可执行文件为参数运行 `tests/webhooks_send_acceptance.py`，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 均通过签名、原文、回滚、重复领取、重试、撤销、超时、崩溃恢复、事件与自定义 Job。

`tests/webhooks_topology_acceptance.py` 通过 SQLite 单节点默认组合。MySQL 和 PostgreSQL 分别用 database 和 Redis 8.12.2 队列，设置 `TEST_WEBHOOK_TOPOLOGY_S3=1`、`TEST_WEBHOOK_TOPOLOGY_OUTAGE=1`、`TEST_WEBHOOK_TOPOLOGY_OWNERSHIP=1` 和 `TEST_WEBHOOK_TOPOLOGY_SCALING=1`，Redis 组合另设 `TEST_WEBHOOK_TOPOLOGY_REDIS=1`。四组均通过 SeaweedFS 私有附件、故障恢复、凭据失效、旧领取隔离及 2→3→1 节点交接。Redis 断连时未回退至数据库队列，恢复后各领取一次。节点均位于同一 macOS 主机，跨主机与托管服务仍待验证。

历史命令使用的 `OPENRUST_TEST_WEBHOOK_TOPOLOGY_` 前缀现与 `TEST_WEBHOOK_TOPOLOGY_` 兼容。PostgreSQL 和 Redis 组合用历史前缀启用 S3、OWNERSHIP 和 SCALING，三项均实际执行。两个前缀下的 S3 值冲突时脚本启动失败，符合预期。

同一 Rust 验收制品同时启用接收和发送包。双节点使用独立应用目录、配置缓存、路由缓存和 HTTP 进程。测试负载均衡逐请求轮询，HTTP、Artisan Worker 和 Scheduler 都通过真实入口。两个应用节点运行在同一台 macOS ARM64 主机，数据库和 Redis 使用隔离 Docker 容器。附件通过两节点共同可访问的私有目录读取。

| 权威数据库 | 队列 | 调度缓存 | HTTP 节点 | 结果 |
| --- | --- | --- | ---: | --- |
| SQLite | database | database | 1 | 通过 |
| PostgreSQL 18.7 | database | database | 2 | 通过 |
| MySQL 8.4.13 | database | database | 2 | 通过 |
| PostgreSQL 18.7 | Redis 8.10.3 | Redis | 2 | 通过 |
| MySQL 8.4.13 | Redis 8.10.3 | Redis | 2 | 通过 |

- 五个组合均执行 Artisan 迁移及配置、路由缓存，实测缓存前后的 HTTP。双节点中由节点 0 写入私有附件、节点 1 的 Worker 读取；两节点并发收到同一个已验签事件时，保存一个接收记录并只入队一次。
- 接收节点在持久提交后、派发前实际退出。另一节点仍能确认重试请求，两个回收命令竞争后只入队一次，独立 Worker 核对原始正文。另对 database 队列的接收 Worker 注入领取后退出，超过实际租约后另一 Worker 读取原文并完成新代次，尝试历史保留过期及完成状态。
- 两个 `schedule:run` 进程使用 `on_one_server()` 竞争同一 UTC 分钟的共享缓存选举，首次恢复只执行一次。共享队列消费后，每个投递只有一次已记录尝试，HTTP 收件端验证正文和 HMAC。并发发送跨节点共用作用域额度，第三笔在消耗尝试前等待，其它作用域仍可独立发送。
- Redis 组合以 Redis 承载持久派发和出站队列，并以 Redis 缓存选举。需要与接收记录同库事务的附件和事件仍走 database 队列。固定 Laravel 的单服务器调度和队列连接继续由框架承担，领域状态、领取和限额保存在共享主写库。旧版 `6d1a81924` 无可复用的同类验收。 [固定 Laravel 调度](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/scheduling.md) · [固定 Laravel 队列](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queues.md)

`tests/webhooks_topology_acceptance.py` 接收实际编译的 `webhooks_app` 路径。SQLite 用 `TEST_SMS_SQLITE=1`，PostgreSQL 和 MySQL 使用各自隔离验收包装器。额外设 `TEST_WEBHOOK_TOPOLOGY_REDIS=1` 验证 Redis。验收制品通过 `cargo fmt --all -- --check` 及两包 feature 下的 `cargo clippy --test webhooks_app -- -D warnings`。数据库、Redis 和临时应用目录已清理。

## 拓扑中的同步派发 {#synchronous-dispatch}

沿用固定 Spatie 源码中同步条件派发当场执行的行为，复用 OpenRust 已有 Builder、投递记录、统一领取和验签收件端。在缓存前由节点 0 派发，缓存后由节点 0 派发，再将相同幂等键和快照交给负载均衡后的下一节点重试。SQLite 的重试由同一节点处理。测试核对 HTTP 返回前已有一次 `succeeded` 尝试及 204 的远端状态、出站队列计数未增加，再次调用返回同一个投递 ID，收件端仅看到一次含正确签名的原始正文。 [固定 Spatie `WebhookCall`](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/WebhookCall.php)

基线 `699ad83cd`，Rust 1.94.0，macOS ARM64。上表五种本地组合均通过，包括 SQLite 单节点、PostgreSQL 18.7／MySQL 8.4.13 双节点，以及后两者分别搭配 Redis 8.10.3。每组执行三次同步 HTTP 调用并验证两笔真实发送，既有迁移、独立 Artisan／Worker、缓存、异步发送及故障恢复同次复跑。冻结源码通过全工作区格式检查，以及启用收发包后应用和两包所有目标的严格 Clippy。本批仅调整验收和文档。

## 单机 file 缓存 {#local-file-cache}

使用同一个 Rust 1.94.0 制品，分别在内嵌 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 启动一个 HTTP 节点，以 database 队列和同一应用目录下的 file 缓存运行。当前验收脚本使用 `TEST_WEBHOOK_TOPOLOGY_FILE_CACHE=1` 选择该场景。每库由两个独立 `schedule:run` 进程在同一分钟竞争，只有一个进程执行恢复扫描并推送唯一任务。独立 Worker 完成发送，真实收件端验签。各库同时复跑缓存前后同步、接收记录、HTTP／Worker 退出恢复及共享投递额度。file 缓存覆盖依据为当前应用的本地文件目录与同一主机的进程，跨主机配置见上表。

## 同制品扩缩容 {#replica-scaling}

开启 `OPENRUST_TEST_WEBHOOK_TOPOLOGY_SCALING=1`。先在两节点登记同一个签名事件和一笔异步投递，通过独立 Artisan 将投递入列。第三个节点用同一个二进制、独立应用目录和独立配置／路由缓存接入负载均衡。三个节点并发收到同一原文和签名时仍只有一个接收记录和一个接收任务。将前两个节点移出负载均衡并停止进程后，保留节点继续处理重复请求，并由其独立 Worker 处理原先的两项任务。测试核对原接收 ID、原文、原投递 ID、单次成功尝试、收件端 HMAC 和清空的两侧队列。

在 `699ad83cd` 冻结 Rust 源码上实测 PostgreSQL 18.7、MySQL 8.4.13 各搭配 database 及 Redis 8.10.3，四组均通过。MySQL＋Redis 首轮在磁盘停线时由守卫中断，持锁清理后用同一源码及 Rust 1.94.0 重新构建并单独通过。Rust 源码沿用前述格式与严格 Clippy 结果，本批另核对 Python 语法和改动差异。

此验收覆盖 WH-V25、WH-V26 和 WH-V27 的上述路径。WH-V26 已补[同主机双节点共享 S3 附件](shared-object-storage.md)，真实跨主机、托管对象存储、生产入口和目标操作系统仍待验。WH-V27 已补[共享主写库和 Redis 断连与恢复](backend-interruption.md)及[Scheduler 退出、旧 Worker 回归、端点撤销与凭据缺失](cluster-ownership.md)。[同主机两版本滚动升级](rolling-upgrade.md)已覆盖选定的增量迁移。[Worker 时钟偏差](#clock-skew)已在共享 PostgreSQL／MySQL 的双容器拓扑复验。真实跨主机与生产升级仍待验收。完整 Webhook 门禁保持开放。

<a id="separate-vm-guests"></a>

## Linux 与 Windows 双虚机

复用 [ARM64 原生验收](native-platforms.md) 的 Rust 1.94.0 验收应用。Linux HTTP 接收进程运行在 Docker Desktop 的 Linux 虚机，Windows HTTP 生产进程及两个独立 Worker 运行在 Parallels Windows 11 ARM64 虚机。两端使用各自的应用目录。接收地址和 PostgreSQL 18.7 只发布到宿主的 Parallels 私有接口，Linux 端通过容器网络访问数据库，Windows 端通过私有接口访问同一个数据库队列。

在 Windows 执行 Artisan 迁移、配置缓存和路由缓存。实际 HTTP 写入出站记录，Artisan 入队，Windows 出站 Worker 将签名 JSON 发送到 Linux 的 `retention-digest` 接收配置。Linux 验签后同库原子入队，Windows 接收 Worker 执行领取和完成，在独立目录输出逐字节相同的正文。Artisan 查询确认出站成功。PostgreSQL 保留一条已处理记录和一条完成的领取尝试，双方队列和失败账本为空。

前两次使用普通接收配置和通用原子配置，均完成跨虚机投递及读取。两个配置的测试 Job 不写租约完成字段，最终用同时启用原子入队和领取的配置验证持久终态。日志保存在 `target/tmp/webhook-guest-topology/`，本批应用目录、数据库、容器和网络已清理。双虚机共享同一物理宿主，物理跨机、托管服务、生产 TLS 入口和真实节点时钟仍按发布部署复验。

## Worker 时钟偏差 {#clock-skew}

两个独立 Linux ARM64 应用容器使用相同的 Rust 1.94.0 Webhook 验收制品。该制品来自 `ed8b63c7`，其后至本批记录提交的两包 Rust 实现和 Linux 验收入口无变动。每个容器各自生成配置与路由缓存并重启。独立数据库容器分别运行 PostgreSQL 18.7 和 MySQL 8.4.13，提供主写数据库、database 队列和 database 缓存。通过 Debian Bookworm ARM64 的 libfaketime `0.9.10-2.1` 只偏移两个 Worker 的实时时钟，保留其单调时钟。独立 Rust 探针测得两个 Worker 各比数据库慢、快 300 秒。数据库和宿主机系统时间均保持原样。 [libfaketime 源码](https://github.com/wolfcw/libfaketime)

| 验收 | 两个数据库的结果 |
| --- | --- |
| 接收 | 真实签名 HTTP 写入收件记录并入队。慢节点的 Artisan Worker 已领取业务租约时，快节点获取重复任务后未进入业务处理。将测试记录的数据库租约标记为已过期后，快节点读取原始正文并完成第二代次。慢节点延迟返回错误后，数据库仍保留第一代次过期、第二代次完成及无异常的终态。 |
| 发送 | 真实 HTTP 登记投递，由 `webhook-server:send --queue` 入队。慢节点在发送许可前暂停，快节点在有效租约内未发送。将测试投递标记为租约到期后，快节点成功投递，旧 Worker 返回后没有追加请求或改写终态。真实 HTTP 收件端只收到一份原文并验证 HMAC，`Timestamp` 与数据库时间相差小于 15 秒。尝试一标为 `unknown`，尝试二标为 `succeeded`。 |

两次执行 Artisan 迁移、配置及路由缓存和原生 `queue:work --once`。测试为两个队列分别复制两条任务以模拟重复投递，并通过 SQL 将指定记录的 `processing_until` 或 `lease_until` 置零，确保旧 Worker 仍存活时可以确定地触发过期接手。发送测试启用了共享额度和发送许可。该测试覆盖有效租约、过期接手及旧持有者写回，实际等待租约到期的单独进程退出场景见上文。未模拟物理主机的 NTP 调整与生产入口，也未在 SQLite、其他队列或停用发送许可的组合执行时钟偏移复验。本批容器、临时数据库卷、网络与探针已清理，证据日志留在 `target/tmp/webhook-clock-skew/`。

## SQS 标准与 FIFO 复验 {#sqs-queue}

复用两包既有的 Webhook 路由、数据库派发意图、投递 Builder 与原生 SQS 队列。固定 Laravel 的 `SqsJob` 将完整队列 URL 保存到 Job 上，并用收据句柄删除消息或调整可见性。首次接收 Worker 执行暴露了夹具只接受逻辑队列名的断言。夹具现明确核对 SQS 的完整 URL，并可为两个包分别配置 FIFO 队列名称。框架与两包的运行时代码均沿用原实现。 [固定 Laravel SqsJob](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Jobs/SqsJob.php)

同一份补过夹具的 `ed8b63c7` 冻结源码使用 Rust 1.94.0 构建 Linux ARM64 制品。每组启动两个处理节点，各自有配置、路由缓存，并通过真实 Artisan 迁移共享数据库。隔离的 ElasticMQ 1.6.15 使用 ARM64 镜像 `sha256:ed1504d2c43eb5dda2613c5a9c06b4632ea637470f0000fe32493bb271511bb4`、12 秒的队列可见性超时以及合成凭据。 [ElasticMQ v1.6.15](https://github.com/softwaremill/elasticmq/releases/tag/v1.6.15) · [SQS 可见性超时](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/sqs-visibility-timeout.html)

| 共享主写库 | 队列 | 接收重复请求及 Worker 退出恢复 | 出站 HTTP |
| --- | --- | --- | --- |
| PostgreSQL 18.7 | Standard | 通过 | 通过 |
| PostgreSQL 18.7 | FIFO | 通过 | 通过 |
| MySQL 8.4.13 | Standard | 通过 | 通过 |
| MySQL 8.4.13 | FIFO | 通过 | 通过 |

- 两节点分别接收同一个签名正文，保存一笔接收记录和一笔派发意图。另一节点的 `webhook-client:recover` 把意图派发至目标 SQS 队列。首个 `queue:work sqs --once` 取得业务租约后以 79 退出，队列显示消息不可见。等待其可见性期限自然到期后，另一节点重新领取并读取原始正文。数据库保留第一代次过期和第二代次完成，队列清零。
- 节点 1 通过 HTTP 登记，再通过 `webhook-server:send --queue` 提交，节点 0 的独立 `queue:work sqs --once` 投递。收件端仅收到一次请求，HMAC 与原文一致。投递历史保存一次成功，SQS 队列清零，应用的 database 队列表始终无任务。
- 此轮 FIFO 覆盖真实 Job 路由及重投递。FIFO 分组排序及去重窗口的专项结果见[原生队列验收](../06-03/sqs.md)。托管 AWS 的 IAM、STS、KMS、真实配额与跨物理节点发布组合仍需隔离 AWS 环境。四组本机容器、网络和临时数据库卷已清理，原始日志见 `target/tmp/webhook-sqs-topology/`。

工作区格式检查通过。冻结源码的 Webhook 验收入口使用 Linux ARM64 Clippy 0.1.94、`-D warnings` 和仅元数据输出完成严格检查。三语接收指南补充 SQS 可见性超时设置，内容检查及根路径和 `/docs/` 的六项真实浏览器检查通过。

## Nginx HTTPS 回调入口 {#nginx-https-ingress}

使用前一批 `e6e512b3e` 的 Linux ARM64 验收制品。它由 `ed8b63c7` 的冻结源码叠加 SQS 验收夹具构建，使用 Rust 1.94.0，两包运行时代码与本批仓库版本一致。两个独立应用容器共用 PostgreSQL 18.7、database 队列和缓存，各自通过 Artisan 生成配置及路由缓存后重启。Nginx 1.30.7 官方 ARM64 镜像固定为 `sha256:caf4e1e032a20f9c3c5e28fc7f25ffd768ad8677b4975c54193075997b3a97e3`。仅在宿主回环发布 HTTPS 端口，私有测试 CA 签发两个同名证书。回调客户端保留 SNI 和证书校验，Nginx 在同一隔离网络中通过 HTTP 转发至应用。 [Nginx HTTP Proxy Module](https://nginx.org/en/docs/http/ngx_http_proxy_module.html) · [固定 Spatie 默认验签](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/SignatureValidator/DefaultSignatureValidator.php)

- **接收与切换。** 未信任测试 CA 时 curl 拒绝握手。已信任 CA 时，篡改正文和超出五分钟时间窗的签名均被默认控制器拒绝，返回该入口既有的 HTTP 500，库内无接收记录。节点 0 确认有效的 Standard Webhooks 请求后，重新加载 Nginx，将证书序列号从 01 切到 02，并切换至节点 1，停止节点 0。同一个签名请求重发仍返回 200，只有原接收 ID 和一条任务。独立 Artisan Worker 读回含原有空白、CRLF 和中文的 UTF-8 正文。单独用默认 HMAC 验证器接收带 NUL 与非 UTF-8 字节的正文，Worker 按字节读回。
- **双包往返。** 通过 HTTPS 登记两条出站投递，命令 `webhook-server:send --queue` 派发，独立 `queue:work` 执行。未配置测试 CA 的一次尝试无法到达接收应用，发送记录保留 `unknown`。授权目标和测试 CA 均配置时，经 Nginx 的 HTTPS 回调真实到达接收包，返回 200，发送状态为 `succeeded`，接收 Worker 按字节处理原始载荷并写入完成时间。

本轮测试为同主机双容器和手动切换，覆盖证书轮换及 HTTPS 回调，使用私有 CA 与固定目标。物理节点、正式 CA、DNS、目标入口与后端链路 TLS 按发布环境验收。临时证书、容器、网络和应用目录已回收。数据库运行在 tmpfs，Docker 数据卷清单保持一致。原始日志见 `target/tmp/webhook-nginx-tls/acceptance.log`。三语指南的内容检查及根路径、`/docs/` 下的六项浏览器检查通过，本批使用 VitePress 开发服务验证文案，未重建静态站点。


## Windows x64 同主机拓扑复验

使用 f5935e555e7c3a2e151ccecc2638ad4e6511d1fd 归档及 618e142f8 的 Windows 私有存储修改构建的双特性夹具，运行 Windows x64 原生应用进程。SQLite 的数据库队列及文件调度锁通过，两个 Artisan 进程仅执行一次扫描和入队。PostgreSQL 18.7 和 MySQL 8.4.13 各以数据库与 Redis 8.12.0 通过双节点及同制品 2→3→1 扩缩容。Redis 两组另实测主写库及 Redis 失联和恢复，核对连接恢复后原进程继续工作及任务各领取一次。日志位于 target/tmp/webhook-recovery-win/topology-win-*.log。

Windows 的 curl 无法打开仍持有删除句柄的临时正文，回环 HTTP 复现返回码 26。夹具改为在临时目录写入并关闭正文后再交给 curl，回环复验收到原始二进制字节及 SigV4 Authorization 头。后续已使用官方 Windows 原生 SeaweedFS 4.53 完成四组共享对象复验。物理跨主机仍待隔离主机验收。 [Windows 共享对象复验](shared-object-storage.md#windows-x64-原生-seaweedfs-复验)

### Windows x64 固定源码数据库队列复验

固定 `21d3ada5516467d7a8d4e538ef7f0fd630b93ae6`，使用 Windows x64 MSVC 和 Rust 1.95.0 编译双特性 `webhooks_app` 夹具，再运行同一快照的 `webhooks_topology_acceptance.py`。SQLite 单节点与 PostgreSQL 18.7、MySQL 8.4.13 的同主机双节点均通过缓存前后 HTTP、独立 Artisan／Worker、HTTP 与 Worker 退出后恢复、共享附件、调度选举、同步／异步投递及共享限额。SQLite 另通过两个实际 Artisan 调度进程的文件锁竞争，只扫描并入队一次。首轮启动缺少隔离快照内的 `target/tmp`，建立目录后复验通过。日志为 `target/tmp/webhook-recovery-win/topology-21d3ada55-*.log`。Redis 队列及物理跨主机由对应的专项验收跟踪。

同一固定源码与 Windows x64 制品在 PostgreSQL 18.7 和 MySQL 8.4.13 上均通过 Redis 8.12.0 队列及缓存验收。主写库失联时拒绝新接收和登记，恢复后原 HTTP 进程继续工作。Redis 失联期间保留持久收件，调度选举拒绝运行且队列无数据库回退，恢复后任务各领取一次。两组均验证同主机 2→3→1 扩缩容、投递身份和独立 Worker 交接。日志为 `target/tmp/webhook-recovery-win/topology-21d3ada55-{postgres,mysql}-redis.log`。物理跨主机仍按 WH-V27 跟踪。

拓扑验收入口会在隔离快照内自动创建 `target/tmp`。使用从 `21d3ada55` 提取的测试目录和同一版本的 Windows x64 制品，在启动前不存在 `target` 的快照中复验。SQLite 的 HTTP、独立 Artisan／Worker、退出恢复和双调度器文件锁均通过。日志为 `target/tmp/webhook-recovery-win/topology-fresh-tests-sqlite.log`。

以现存滚动升级制品 `2a6a06277` 运行当前 SQLite／file 缓存拓扑脚本，两次均在私有磁盘附件入口收到 HTTP 500，未执行到调度锁检查。Git 祖先核对表明该制品早于 Windows 私有附件修复 `618e142f8`，上文通过的拓扑制品 `21d3ada55` 包含该修复。日志分别见 `topology-canonical-env-file-cache-win-sqlite.log` 和 `topology-file-cache-diagnostic-win-sqlite.log`。本次结果归属旧制品。最终快照复跑应使用含 Windows 私有附件修复的制品。

使用 Rust 1.95.0 MSVC 直接编译当前框架的 `windows_permissions.rs`，并复用现有 Windows 依赖产物。Windows x64 实测继承 ACL 的文件未被识别为私有，按生产函数写入私有 ACL 后，关闭并重开附件仍能验证权限和原始二进制正文。首轮直连链接缺少 `windows.0.52.0.lib` 的搜索路径，加入锁定依赖的原生库目录后通过。脚本和日志见 `target/tmp/webhook-recovery-win/windows-acl-replay.rs` 与 `windows-acl-replay.log`。本轮覆盖本地文件权限函数，最终制品的 HTTP 和 Worker 拓扑仍待复跑。

Windows x64 以 Rust 1.95.0 MSVC 直接编译当前两个 Webhook 包与 `webhooks_app` 验收夹具，链接已有框架和第三方依赖，为两个包生成验收清单。使用现有拓扑脚本复跑 SQLite 数据库队列和 file 缓存。通过实际 HTTP 私有附件、独立 Worker、崩溃恢复和同步／异步投递。两个本机 Artisan 调度进程竞争文件锁，只扫描和入队一次。验收夹具 SHA-256 为 `b0286927e3a1fe019bfdf65202e8a1e192674e020c400261565ea77fdc738b72`。构建脚本和结果见 `target/tmp/webhook-recovery-win/` 下的 `build-topology-direct.ps1`、`topology-direct-build.log` 和 `topology-direct-file-cache-win-sqlite.log`。最终 Release 及跨主机组合仍按发布门禁验收。
