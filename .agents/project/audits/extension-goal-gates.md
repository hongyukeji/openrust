# 持续开发顺序 2–10 的验收状态

顺序 1 由另一工作流维护。本表记录顺序 2–10 已合入的实现及实测范围，外部验收仍以各模块计划为准。

| 顺序 | 本地实现及证据 | 发布条件 |
| --- | --- | --- |
| 2 自定义存储与短信 | `4d45b5609` 提供存储驱动扩展及独立短信消费者，覆盖三语文档与三库／双队列。[待办记录](../todo.md) | 正式环境用计划选定的存储和短信测试身份复测 |
| 3 Webhook | 两个可选包的安装、HTTP 收发、队列／恢复、重放、工厂扩展与运维入口已有 [逐类型验收](webhooks/contracts.json)。[单机与双节点](webhooks/topology.md) 复跑五种本地拓扑，[Worker 时钟偏差](webhooks/topology.md#clock-skew)覆盖共享 PostgreSQL／MySQL，[SQS Standard／FIFO](webhooks/topology.md#sqs-queue)已通过本机 ElasticMQ 实测，[Nginx HTTPS 回调](webhooks/topology.md#nginx-https-ingress)已覆盖证书轮换及节点切换，[目标平台](webhooks/artifact-licenses.md) 核对五组许可依赖图及 ARM64 原生和 amd64 仿真运行镜像，补齐静态 PCRE2、SLJIT 和 AWS-LC 原文 | 真实跨主机、目标队列／对象存储、外部代理和公开 TLS 回调。物理 x86_64 及其他静态依赖和发布渠道保留制品复核 |
| 4 机器翻译 | `07b4ed8d3` 提供七个内置驱动及自定义驱动。[拆分与验收](localization-and-text-translation/README.md)，[LibreTranslate](localization-and-text-translation/README.md#libretranslate-https)已通过隔离 HTTPS、运行时密钥及共享 PostgreSQL Worker 实测 | 真实地区、模型、配额及供应商测试身份 |
| 5 Pay 自定义驱动 | `ea3a39c04` 提供应用级注册。[签名回调](pay/README.md#signed-cluster)已实测三库的 HTTP 和独立 Worker，以及 PostgreSQL／MySQL 双节点回滚与提交后去重 | 隔离商户测试账号、回调及所需验权。真实资金操作需另有授权 |
| 6 Lang Loader | `07b4ed8d3` 提供容器注册、自定义资源、显式刷新及配置缓存。[拆分与验收](localization-and-text-translation/README.md) | 无独立供应商条件 |
| 7 四家内容审核 | `954609cca` 复验十二条供应商协议，点播、关联与复合审核覆盖三库。四家图片和点播通过[私有素材 HTTPS 下载与分段读取](content-moderation/four-provider-recheck.md#four-provider-private-media-https)，签名回调与 Hive 查单提示通过[本机 HTTPS 入口](content-moderation/four-provider-recheck.md#provider-callback-https)。[Sightengine 音轨门禁](content-moderation/README.md#sightengine-audio-track-coverage)已验证未知或多轨无法自动放行 | 四家测试项目、已启用的模型及权限、经批准的语料和预算、供应商可访问的 HTTPS 回调。实际长媒体、多音轨、字幕及效果需以业务样本验证 |
| 8 Reverb 登录 | `01948881c` 验证 Echo、用户登录、定向发送、重连及同主机双节点 Redis。[本地 Nginx HTTPS/WSS](08-02/README.md#nginx-tls-acceptance)及[单节点 Redis 分区](08-02/README.md#redis-user-partition)通过，隔离节点发布返回 503，恢复后继续定向投递 | 发布时在选定反向代理、正式证书和物理节点验证 |
| 9 Cashier | `50988715c` 提供 Stripe／Paddle 具名账户的 HTTP Factory。[含点号的账户](pay/cashier.md#literal-account-name)已验证完整键优先及独立 Redis Worker | 相应测试商户和回调环境 |
| 10 New Relic | `29666971b` 按已确认范围通过 OTLP 模拟及应用生命周期。[验收](../plans/log-supplier-integrations.md#合成业务数据与实际-otlp-模拟验收)，并通过[Windows ARM64 原生 OTLP](../plans/log-supplier-integrations.md#windows-arm64-otlp)和[四区域隔离 HTTPS](../plans/log-supplier-integrations.md#regional-https-otlp)，修正日本区域摄取域名 | 隔离 New Relic 租户、摄取凭据及 NRQL 读权限。实际托管队列和平台按发布环境核对 |

[ARM64 Linux 与 Windows 原生验收](webhooks/native-platforms.md)已验证 Webhook 的 HTTP、Artisan 和 Worker。Linux 运行在本机 Docker。Windows 在虚机用默认 Cargo 测试构建复验，测试入口配置独立的 16 MiB 运行线程。[两个独立虚机](webhooks/topology.md#separate-vm-guests)已通过私有网络投递、共享 PostgreSQL 队列及持久处理终态验收，并实测[共享私有 S3 附件](webhooks/shared-object-storage.md#separate-vm-guests)及[对象 ACL、桶策略和禁用 ACL 的边界](webhooks/shared-object-storage.md#bucket-policy)。物理跨机需已授权的隔离主机及共享服务地址。当前进程未配置内容审核专用凭据目录，也未配置 New Relic 的试验租户、摄取及查询凭据。

扩展组合已核对五个锁定目标的许可依赖图。Linux ARM64 原生容器、AMD64 仿真容器、Windows ARM64／x64 独立 ZIP 和 macOS ARM64 归档各自的 10 个许可文件均逐字节一致，九个包的发现、58 项迁移、缓存前后 HTTP、Reverb 投递和独立 SQLite Worker 启动通过。AMD64 Linux、Windows ARM64／x64 和 macOS ARM64 制品的 New Relic Provider 另通过隔离 OTLP 的 HTTP 指标及 Artisan Span 实测。Windows 两种 ZIP 另验证缓存前后 HTTP 进程响应 Ctrl+C 并以状态 0 退出。Windows x64 在 ARM64 虚机兼容层运行。已通过原始 PE／PDB 核对两种 Windows 制品的原生归档代码与数据，补齐两种架构的 BLAKE3 许可。Linux ARM64、Linux AMD64 与 macOS ARM64 已用实际候选制品的链接映射复核 Cargo 原生归档代码。原生 Linux x86_64 组合部署、原生 Windows x64、Windows Docker Desktop、无 MSVC 工具链的 Windows 安装、macOS Developer ID 签名与公证、完整原生依赖溯源及发布渠道仍需核验。[扩展组合依赖与发行声明](extension-release-licenses.md)
五个候选制品的 [工具链溯源](extension-release-licenses.md#五个候选制品的工具链溯源)已确认 Rust 标准库与编译器内建归档均有保留贡献，并追到 Linux 与 Windows 的启动及运行库来源。Docker 打包和三语独立部署示例已接入 [Rust 标准库版权报告](extension-release-licenses.md#标准库版权报告随附验证)。默认镜像、两份 Windows 九扩展 ZIP、[Linux ARM64／AMD64 九扩展冻结候选](extension-release-licenses.md#两种-linux-九扩展候选的打包复验)以及 [macOS ARM64 九扩展新构建](extension-release-licenses.md#macos-arm64-九扩展冷构建与归档复验)已通过打包及运行复验。继续核对较新源码的 Linux 冷构建及目标渠道最终归档。

## 实机与测试账号就绪复查

### Windows x64 Docker Desktop Compose 复验

Windows 11 x64 使用 Docker Desktop 4.100.1、Engine 29.9.3 的 WSL2 Linux 后端、Compose 5.7.1 和 Buildx 0.38.1。Compose 加载 `6a7874a3cb04a5319a9fdfa98d28a82d328a3f26` 的 Linux ARM64 九扩展镜像，镜像索引为 `sha256:f3dbe3635c8436a8249848873a6062a75c64cb86d306dcdc6b74d9ce9b698b34`。应用在 ARM64 仿真中运行。仓库 Compose、Nginx 配置与公共目录在本批核对的 `c7b087931` 上内容一致。隔离覆盖仅改容器名、端口绑定及应用平台，Windows 目录绑定沿用仓库配置。

PostgreSQL 18.7、MySQL 8.4.13、Redis 8.12.0 和 Nginx 1.30.8 就绪。应用发现九个扩展，在 PostgreSQL 执行 58 项迁移并确认重跑无待迁移项。配置和路由缓存前后，直连和经 Nginx 的 `/up`、`/`、`/api` 共 12 次请求均返回 200。独立数据库 Worker 执行一次并成功退出，Compose 停止应用后容器状态码为 0。本批容器和网络已清理。首轮脚本遗漏 `artisan` 子命令，修正后整轮通过。证据见 `target/tmp/compose-windows-candidate/compose-run.log`。最终交付快照的镜像构建、原生 Windows 制品及生产拓扑仍按 REL-V01 验收。

同一九扩展镜像另用独立的 Windows 目录绑定运行 MySQL 8.4.13、Redis 8.12.0 缓存和数据库队列。首次执行 58 项迁移，重跑无待迁移项。独立 Artisan Worker 成功退出，MySQL 计数为 58 项迁移、0 项待处理任务和 0 项失败任务。缓存前后及仅重启 MySQL 后，直连和经 Nginx 的 `/up`、`/`、`/api` 共 18 次请求均返回 200。重启后 Artisan 再次确认无待迁移项，应用正常退出，隔离容器和网络已清理。脚本及日志见 `target/tmp/compose-windows-mysql/verify.ps1` 和 `target/tmp/compose-windows-mysql/compose-run.log`。

同一 `6a7874a3c` Linux ARM64 九扩展镜像在 Windows x64 Docker Desktop 上补验仅重启 Redis 8.12.0。使用 MySQL 8.4.13 数据库队列与 Redis 缓存。Artisan 写入队列暂停标记后重启 Redis，按容器启动时间确认应用进程继续运行。暂停标记从 Redis 持久卷恢复，独立 Artisan 恢复队列并删除该标记。配置与路由缓存前后及 Redis 重启后，直连和经 Nginx 的 18 次 HTTP 请求均返回 200。MySQL 保留 58 项迁移，待处理和失败任务均为 0，应用关停状态为 0，隔离容器和网络均已回收。首轮 Windows PowerShell 的 HTTP 夹具报空引用，改用 PowerShell 7 后通过。脚本及日志在 `target/tmp/compose-windows-redis-restart/`。最终交付快照及实际部署的后端仍按 REL-V01 验收。

同一 `6a7874a3c` Linux ARM64 候选镜像在 Windows x64 Docker Desktop 上通过应用容器换址验收。旧应用正常关停，新容器使用不同的内网 IPv4 地址。保持 Nginx 进程运行，重新创建应用后约 7 秒经代理访问 `/up` 恢复为 200。随后直连和经 Nginx 访问 `/up`、`/`、`/api` 均为 200，MySQL 无待执行迁移，新应用以状态 0 关停。首轮代理已恢复，后续一次性 Artisan 容器争用了夹具指定的静态地址。改为在运行中的应用容器执行迁移检查后，整轮通过。脚本与日志位于 `target/tmp/compose-windows-backend-recreate/`。最终交付快照仍按 REL-V01 复验。

同一 `6a7874a3c` Linux ARM64 九扩展候选在 Windows x64 Docker Desktop 上补验仅重启 PostgreSQL 18.7。运行组合为 PostgreSQL 数据库队列及 Redis 缓存。按容器启动时间确认应用与 Nginx 均持续运行，只有 PostgreSQL 重新启动。重启后，探针写入的已提交记录仍可读，迁移、待办任务和失败任务分别为 58、0 和 0。配置与路由缓存前后及 PostgreSQL 重启后，直连和经 Nginx 的 `/up`、`/`、`/api` 共 18 次请求均返回 200。独立 Artisan 确认无待执行迁移，Worker 单次执行成功，应用关停状态为 0。隔离容器和网络均已回收。脚本与日志见 `target/tmp/compose-windows-postgres-restart/`。最终交付快照与实际部署仍需按 REL-V01 验收。

同一 `6a7874a3c` Linux ARM64 候选在 Windows x64 Docker Desktop 上通过 PostgreSQL 18.7 非正常退出恢复。夹具以 `pg_stat_activity` 确认写入事务仍未提交后，仅向隔离的 PostgreSQL 容器发送 SIGKILL，观察到退出码 137，再用 Compose 拉起数据库。PostgreSQL 日志确认自动重放 WAL。已提交记录保留，未提交记录未写入，58 项迁移无需重跑，待办及失败任务均为零。应用与 Nginx 在数据库中止及恢复期间保持原启动时间。配置与路由缓存前后及数据库恢复后的 18 次直连和代理请求均返回 200。独立 Artisan Worker 单次运行成功，应用以状态 0 关停。隔离容器和网络均已回收。脚本及日志见 `target/tmp/compose-windows-postgres-crash/`。

同一 `6a7874a3c` Linux ARM64 候选在 Windows x64 Docker Desktop 上补验 Redis 8.12.0 异常退出。使用空 MySQL 8.4.13 数据库、数据库队列和 Redis 缓存。Artisan 写入队列暂停标记，`WAITAOF` 确认本机 AOF 已同步，Redis 收到 SIGKILL 后退出码为 137。Compose 拉起 Redis 后，日志确认重放 AOF，原暂停标记仍在，独立 Artisan 恢复队列并删除标记。旧候选的内嵌 Worker 遇到缓存断连后退出 1，Compose 自动拉起同一应用容器的新进程，Nginx 进程持续运行。首轮夹具要求应用进程保持运行，复验记录实际退出和拉起行为。配置及路由缓存前后、故障恢复后的直连和代理 HTTP 共 18 次返回 200。MySQL 初次迁移 58 项，恢复后重复迁移无待执行项，应用关停退出 0，隔离容器和网络均已清理。脚本及日志见 `target/tmp/compose-windows-redis-crash-verify/`。含 Worker 断连策略修复 `895e60019` 的最终制品仍需在这一拓扑复验。

复用 `6a7874a3c` 候选验证 HTTP 与队列 Worker 分进程的 Compose 拓扑。应用设置 `APP_DISABLED_RUNNERS=queue`，由独立 Artisan 执行数据库 Worker。Redis 8.12.0 收到 SIGKILL 并以状态 137 退出，在重新启动 Redis 前，直连和经 Nginx 访问 `/up`、`/`、`/api` 的六次检查均返回 200。应用与 Nginx 进程启动时间均保持原值。AOF 重放恢复队列暂停标记，独立 Artisan 恢复队列并删除标记，随后 Worker 单次执行成功。配置与路由缓存前后、故障期间及恢复后共 24 次 HTTP 检查通过。MySQL 8.4.13 初次迁移 58 项，恢复后无待执行迁移，应用以状态 0 关停。隔离容器和网络已回收。脚本及日志见 `target/tmp/compose-windows-redis-crash-separate-worker/`。最终候选的内嵌 Worker 断连复验继续按上一条记录推进。

#### 内嵌 Worker 断连重试

在 Windows x64 Docker Desktop 上，以仓库生产 Dockerfile 和 Rust 1.95.0 从冻结提交 `ae9daeff400c03f5e070daf1f78c873d0055efd0` 锁定构建 Linux ARM64 九扩展 Release。镜像索引为 `sha256:b731b77ee3ccb89a936102f5adc5d341c428e1e6257c8478a3422a4c60200eb5`。在 ARM64 仿真容器中以 `QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false`、MySQL 8.4.13 数据库队列与 Redis 8.12.0 缓存验证内嵌 Worker。Redis 强制退出 137 后，确认 Worker 报告新的存储错误，Redis 离线期间的六次 HTTP 请求均返回 200。应用和 Nginx 进程启动时间保持原值。

Redis 重新启动后，AOF 重放恢复队列暂停标记，独立 Artisan 恢复队列并删除该标记。随后 `moderation:recover` 派发一条真实数据库任务，原内嵌 Worker 将审核推进到 `Expired`、版本 `2`，待处理和失败队列均为空。旧镜像上的无故障对照也通过同一任务探针。本批 24 次 HTTP 请求均返回 200，MySQL 的 58 项迁移重复执行无待办，应用以状态 0 关停，隔离容器和网络均已回收。构建、无故障对照和运行证据见 `target/tmp/compose-fixed-worker-release/`。本批覆盖禁用断连退出的配置，最终交付快照及其余平台仍按 REL-V01 验收。

#### 内嵌 Worker 默认断连退出

同一 `ae9daeff4` Linux ARM64 镜像沿用默认断连退出策略，在 Windows x64 Docker Desktop 上复验 Redis 8.12.0 异常退出。内嵌 Worker 报告 `Lost connection` 后停止。应用容器保持 `running`，重启计数为零，Nginx 继续运行。Redis 恢复后，AOF 重放保留队列暂停标记，独立 Artisan 恢复队列。此时直连和经 Nginx 的六次 HTTP 请求均返回 200，但 `moderation:recover` 派发的单条任务在 8 秒观测窗口内持续待处理。显式重启应用后，新 Worker 将审核推进到 `Expired`、版本 `2`，待处理和失败队列均为空。全轮 24 次 HTTP 检查通过，应用以状态 0 关停，隔离容器和网络已回收。证据见 `target/tmp/compose-fixed-worker-release/default-policy/`。默认策略下的内嵌 Worker 自动恢复仍待处理，健康路由当前只能证明 HTTP 进程可用。

#### 内嵌 Worker 默认断连恢复修复

内嵌 `queue:work` 因断连停止时向应用运行器返回状态 1，进程管理器据此接手。独立 Artisan 继续按固定 Laravel 契约以状态 0 报告 `lost_connection`。从 `ae9daeff400c03f5e070daf1f78c873d0055efd0` 叠加本批 `work_command.rs`（Git blob `66710f6a430587a77dde37b0cf7bd52796585071`），用生产 Dockerfile、Rust 1.95.0 和锁定依赖构建 Linux ARM64 九扩展 Release。镜像索引为 `sha256:8833e1ee67e59cd5c488fe059e651bafabfc779e37e0ec780f4b74859ff0350f`。

Windows x64 Docker Desktop 在两个隔离 Compose 项目上运行同一 ARM64 仿真镜像，使用 MySQL 8.4.13 数据库队列和 Redis 8.12.0 缓存。默认策略下 Redis 强制退出 137，同批独立 Artisan Worker 以状态 0 报告 `lost_connection`。应用运行器报告嵌入命令以状态 1 退出，Docker 重启策略自动拉起原容器，重启计数为 1。AOF 恢复暂停标记，独立 Artisan 恢复队列，替代 Worker 实际完成一条内容审核恢复任务。禁用断连退出时，应用进程持续运行，原 Worker 在 Redis 恢复后完成同一用例。两批待处理和失败队列均为空，分别通过 18 次和 24 次 HTTP 检查，并以状态 0 关停。构建和运行证据见 `target/tmp/compose-managed-worker-restart/`。最终制品与 Windows 服务管理器仍按 REL-V01 验收。

同一 ARM64 镜像在独立 PostgreSQL 18.7 数据库队列上复验默认断连策略。Redis 8.12.0 异常退出后，独立 Artisan Worker 以状态 0 报告 `lost_connection`，Docker 自动重启应用一次，Nginx 持续运行。Redis 重放 AOF 恢复暂停标记，独立 Artisan 恢复队列，替代内嵌 Worker 将实际派发的一条审核恢复任务推进到 `Expired`、版本 `2`。待处理和失败队列均为空，58 项迁移重跑无待办，18 次 HTTP 检查均返回 200，应用正常退出。隔离容器和网络已回收，证据见 `target/tmp/compose-managed-worker-restart/postgres/`。

#### WSL2 用户级 systemd 的 Worker 自动恢复

用 Windows x64 Docker Desktop 从冻结提交 `d0608dddde243b624bb94bd012807b57fefe88bd` 构建 Linux AMD64 九扩展 Release。构建使用项目生产 Dockerfile、Rust 1.95.0 和锁定依赖。镜像索引为 `sha256:e27ee41348853fca62adb71817913c62d473bd6f0b40b111b36be9db9d61aa4a`，11 份许可及版权文件与源码或工具链原件 SHA-256 一致。取出镜像中的 ELF，在 Ubuntu 24.04 WSL2 中由用户级 systemd 255 以 `Restart=on-failure` 启动，使用独立 SQLite 数据库队列和 Redis 8.12.0 缓存。Redis 被强制终止后，日志记录 `Lost connection` 及应用退出状态 1。systemd 自动拉起新 PID，替代 Worker 处理一条实际审核恢复任务，审核变为 `Expired`、版本 `2`，待处理与失败队列均为空。SQLite 完整性检查通过，配置和路由缓存下三个 HTTP 入口均返回 200，显式停止后服务无活动 PID。

夹具复验采用固定回环端口，解决 Docker 随机端口在重启后被重新分配的问题。补齐从镜像取出 ELF 后所需的应用资源，并对 WSL 挂载盘上的 SQLite 并发读取短暂错误执行限时重试。最终结果及 systemd 日志见 `target/tmp/worker-release-linux-amd64/systemd-final-retry.log` 和 `systemd-7wX0P4XR/journal.log`，构建及许可日志在同批目录。原生 Linux 主机的系统级服务及 Windows 服务管理器仍按 REL-V01 验收。

#### Linux ARM64 至 AMD64 的 SQLite 队列接续

在 Windows x64 Docker Desktop 上，用仿真运行的 `6a7874a3c` Linux ARM64 九扩展镜像迁移空 SQLite 库。通过独立 Artisan 派发一条内容审核恢复任务后，将同一数据卷交给 `d0608dddd` Linux AMD64 九扩展镜像。新镜像确认无待执行迁移，逐条比较 58 项迁移的 ID、名称和批次均一致。新 Worker 启动前，同一任务的 ID、队列、载荷、尝试次数和预留状态均与交接前一致。独立 Worker 首次运行将审核推进到 `Expired`、版本 `2`，第二次运行后状态及版本保持一致，待处理和失败队列均为空，SQLite 完整性检查通过。旧镜像及新镜像缓存前后共 9 次 HTTP 检查返回 200，三个应用进程均响应 SIGTERM 并以状态 0 退出。脚本、SQLite 快照及日志见 `target/tmp/worker-release-linux-amd64/sqlite-upgrade/`。

同一 `d0608dddd` AMD64 候选在禁用容器网络的独立 Artisan 中读取旧 `6a7874a3c` ARM64 候选的 SQLite Webhook 诊断夹具。两份镜像的接收失败摘要、处理尝试页和出站尝试传输诊断逐字节一致，核对异常存在标志和 1234 微秒传输耗时。AMD64 的收发查询在其他范围均返回 `null`。首轮夹具误将范围外查询视为命令失败，按现有 JSON 契约修正断言后通过。夹具库哈希与原件一致。证据见 `target/tmp/worker-release-linux-amd64/webhook-diagnostics/`。

### Windows x64 原生九扩展候选制品

在 Windows 11 x64 实机上，用 Rust 1.95.0 MSVC、锁定依赖和固定提交 `d50065ec27cb935e6a7d981d9acab063c0258da2` 完成九扩展独立 Release 构建。ZIP 完整性、AMD64 PE 标头、可执行文件及 11 份许可文件的哈希核对均通过。PE 导入包含 `VCRUNTIME140.dll` 和 UCRT 系统接口。

解包后发现九个扩展，在 SQLite 执行 58 项迁移，重跑无待迁移项。配置和路由缓存前后的六次 HTTP 请求均返回 200，两个 HTTP 进程收到 Ctrl+C 后均以状态 0 退出。独立 Artisan 数据库 Worker 成功退出，待处理与失败任务均为 0。同一制品在缓存配置下通过 Reverb 签名发布和 WebSocket 接收。首次构建触及 32 GB 停线，持锁清理项目编译产物后重试通过。构建、运行及 PE 导入日志位于 `target/tmp/native-win-d50065ec2/`。

ZIP SHA-256 为 `4835cdc7ecdfed144a4e25b2e7a812a9e268ac717a094f1c7f10e31fc471d500`，EXE SHA-256 为 `035da768b72e529a26623786d779296e17e4ee3bdff7ddaf185f61ce1f409781`。最终交付快照、无 MSVC 工具链的安装环境及 Windows 服务管理器仍待验收。

同一 Windows x64 候选制品用独占回环 OTLP Collector 复验。独立 `artisan inspire` 和缓存配置下的 HTTP 运行共输出 4 次 protobuf 请求，解码得到 6 个 Span 和 3 条指标记录。核对了服务名、`GET /api` 状态 200、按路由统计的 Delta 请求耗时及 `artisan.command.duration`。首轮夹具沿用了旧指标名，重复执行时还复用了上轮的 Collector 地址。更正指标名并为每轮使用独立配置缓存后通过。证据见 `target/tmp/native-win-d50065ec2/verify-otlp.log`。真实 New Relic 租户摄取、NRQL 和页面仍待验收。

#### 从 Linux ARM64 候选迁移已有 SQLite 数据

以 `6a7874a3c` 的 Linux ARM64 九扩展验收数据库为起点，用 `d50065ec2` 的 Windows x64 ZIP 解包运行两轮。完整的 58 项迁移账本直接通过幂等检查。第二轮先用旧制品回滚一项内容审核音轨迁移，再用 Windows 制品补齐，恢复到相同的 58 项迁移，重跑无待迁移项。两轮均通过 SQLite 完整性检查，并核对用户行、应用密钥及存储样本。首轮验收脚本清理时仍持有 SQLite 连接，修正连接关闭后两轮通过。脚本和日志见 `target/tmp/native-win-d50065ec2/upgrade/`。正式交付快照及实际生产数据库的升级仍按 REL-V01 验收。

#### Windows 独立部署的工作目录与应用根目录

从 `d50065ec2` 的 ZIP 解包，程序目录、独立应用根目录和调用方工作目录均使用带中文和空格的路径。由包含无效配置的独立工作目录启动，分别验证默认以 EXE 目录为根和通过绝对 `APP_BASE_PATH` 指定根目录。两个场景都读取对应根目录的 `.env`、在该目录下的 SQLite 完成 58 项迁移并确认重跑幂等，生成配置和路由缓存后，`/up`、`/`、`/api` 均返回 200，Ctrl+C 关停状态均为 0。调用方目录仅保留原夹具文件。证据见 `target/tmp/native-win-d50065ec2/root-path/`。当前会话没有管理员令牌，Windows 服务管理器及无 MSVC 工具链的安装环境仍待验收。

#### Windows x64 制品连接 PostgreSQL 与 MySQL

从 `d50065ec2` 的 Windows x64 ZIP 解包，在实机以 `DB_URL` 连接两个独占回环夹具。PostgreSQL 18.7 与 MySQL 8.4.13 分别执行 58 项迁移，重跑无待迁移项。两库的独立 Artisan Worker 均成功退出。直接查询确认每库待处理与失败任务均为 0。配置和路由缓存后，两个场景的 `/up`、`/`、`/api` 均返回 200，Ctrl+C 关停状态均为 0。两个验收容器均已清理。脚本见 `target/tmp/native-win-d50065ec2/verify-server-db.py`，日志为同目录的 `verify-pg.log` 和 `verify-mysql.log`。实际部署数据库以及持久任务的升级恢复仍按 REL-V01 验收。

#### Windows 候选制品恢复跨版本持久任务

Linux ARM64 旧候选 `6a7874a3c` 用真实 `moderation:recover` 在 SQLite 写入一条内容审核恢复任务。夹具设置过期的队列领取时间，并将尝试次数置为 1，模拟旧 Worker 在提交确认前退出。Windows x64 候选 `d50065ec2` 的独立 Worker 接手后按任务的一次尝试上限新增一条失败记录，保留原任务 UUID。将领域派发租约置为过期后，Windows Artisan 重新派发一条不同 UUID 的任务。独立 Worker 将审核从 `Running` 推进到 `Expired`，送审状态为 `Unknown`，版本从 1 增至 2。第二次启动 Worker 后队列为空、版本为 2、失败记录仍为一条。夹具修正了超出任务自身尝试预算的预期，并使用符合实际读取契约的审核 ID 后通过。日志见 `target/tmp/native-win-d50065ec2/queue-upgrade/verify.log`。实际生产队列及发布组合仍按 REL-V01 验收。

同一组制品另外用 SQLite 数据库缓存及队列验证 Windows Worker 的运维命令。独立 Artisan 暂停指定队列后，Worker 报告 `paused`，待办任务保留且领取次数为 0。恢复队列后，同一个 Worker 完成唯一任务，审核版本从 1 推进到 2，队列与失败表均为空。独立 `queue:restart` 使该 Worker 以状态 0 退出，结构化原因是 `restart_signal`，处理计数为 1。首轮夹具预期使用了简写原因，按正式输出修正后复验通过。证据见 `target/tmp/native-win-d50065ec2/worker-control/`。

Windows x64 候选 `d50065ec2` 使用独占 Redis 8.12.0 作为队列和缓存后端，应用记录保存在隔离 SQLite。暂停后，直接查询 Redis 确认待领取任务原样保留，尝试次数为 0，预留集合为空。恢复后，同一个 Worker 完成任务，审核版本升至 2，待领取和预留集合均为空，SQLite 失败表无记录。独立 `queue:restart` 使 Worker 以状态 0 退出，报告 `restart_signal` 及处理计数 1。首轮夹具按数据库队列格式读取 Redis 记录，改为解析 Redis 封装中的任务载荷后复验通过。Redis 容器已回收。证据见 `target/tmp/native-win-d50065ec2/worker-redis/verify.log`。

同一候选制品用独占 Redis 8.12.0 验证 Worker 在领取后异常退出。以 SQLite 独占事务暂缓业务写入，确认 Redis 预留集合内的任务 ID 和尝试次数后，强制结束独立 Windows Worker。退出后原任务仍在预留集合，审核状态与版本保持 Running 和 1。Redis 领取租约实际到期后，新 Worker 按任务的一次尝试上限记入一条失败记录，保留原任务 UUID。夹具将领域派发租约设为已到期，再由 Artisan 重派任务，审核推进到 Expired、版本 2。额外启动一次 Worker 后，待办与预留集合均为空，失败记录仍为一条。首轮夹具使用秒值比较 Redis 毫秒分数，修正后复验通过。证据见 `target/tmp/native-win-d50065ec2/worker-redis-crash/`。

同一 Windows x64 候选用独占 Redis 8.12.0 验证连接中断。队列暂停后，Redis 服务端关闭了原 Worker 的客户端连接。恢复队列时，原 Worker 报告队列存储操作失败并以非零状态退出。Redis 待领任务内容保持原样、预留集合为空，SQLite 审核保持 Running、版本 1。启动替代 Worker 后，审核只推进一次至 Expired、版本 2，待领与预留集合及失败表均为空。随后 `queue:restart` 使替代 Worker 以状态 0 退出，处理计数为 1。首轮验证揭示原进程退出，复验覆盖由替代进程接手续跑的行为。实际服务管理器自动拉起仍待验证。证据见 `target/tmp/native-win-d50065ec2/worker-redis-reconnect/`。

框架修复了 Worker 轮询缓存中的重启信号时绕过断连策略的问题。以 `d50065ec2` 加本批框架改动构建 Windows x64 Release，在两个独占 Redis 8.12.0 实例上分别验收两种策略。启用断连退出时，原 Worker 以状态 0 报告 `lost_connection`，处理计数为 0，替代进程接手。禁用断连退出时，同一个 Worker 在 Redis 恢复连接后继续处理。两种策略均只推进一次审核，待领与预留集合及失败表均为空，完成任务的进程响应 `queue:restart` 正常退出。旧制品在禁用断连退出的同一用例中仍提前退出。日志见 `target/tmp/native-win-d50065ec2/worker-redis-restart-check/`。

[现行 worker_disconnect 入口](../../../tests/acceptance/tests/queue.rs) 可用独占 Redis 夹具重跑两种断连策略。Windows x64 下，原候选制品复现了重启轮询的存储错误退出，带修复的 Release 在两种配置下均通过，分别报告 `lost_connection` 和 `restart_signal`。验收输出见 `target/tmp/native-win-d50065ec2/worker-redis-restart-check/committed-fixture.log`。

Windows x64 候选 `d50065ec2` 使用隔离 ElasticMQ 1.6.15 的标准和 FIFO 队列复验内容审核持久任务恢复。独立 Artisan 派发后，在 SQLite 暂缓业务写入，待消息变为不可见时结束 Worker。8 秒可见性期限到期后，替代 Worker 领取消息并按任务的一次尝试上限记录失败。领域派发租约到期后，Artisan 重派，审核只推进一次至 Expired、版本 2。两种队列均清空，SQLite 待处理表为空、失败表各一条。首轮夹具使用了容器内部返回的队列地址，按宿主回环映射修正后复验通过。脚本和日志位于 `target/tmp/native-win-d50065ec2/worker-sqs/`。托管 SQS 和最终交付组合待目标环境复验。

同一 Windows x64 制品另在 ElasticMQ 1.6.15 的标准和 FIFO 队列上按失败任务 UUID 执行 `queue:retry`。两种队列均重新收到一条消息，重试成功后 SQLite 失败记录被移除。替代 Worker 使审核只推进一次至 Expired、版本 2，再启动一次 Worker 后仍无待领、不可见或失败任务。脚本与日志见同目录的 `verify-retry.py` 和 `verify-retry.log`。

#### Windows 候选制品的运行时模块

在 Windows x64 实机将候选制品及其 Artisan 子进程的 PATH 限为 System32，确认 `cl.exe`、`link.exe`、`cargo.exe` 和 `rustc.exe` 均不可由该路径解析。默认 EXE 根目录与显式 `APP_BASE_PATH` 两个场景各通过 58 项 SQLite 迁移及幂等复跑、缓存后的三次 HTTP 请求和 Ctrl+C 关停。直接枚举启动后的进程模块，两个场景均从 Windows 系统目录加载 25 个模块，其中包括 `VCRUNTIME140.dll`。证据见 `target/tmp/native-win-d50065ec2/root-path/verify-runtime-path.log`。本机安装了 MSVC，无工具链的干净 Windows 环境仍待复验。

按 ZIP 内的 `main.exe` 复核运行库前置条件。二进制 SHA-256 与解包验收制品一致。PE 机器类型为 AMD64，栈保留 16 MiB，导入表含 `VCRUNTIME140.dll` 及 UCRT API 集。ZIP 未携带这些运行库或 VC Redistributable 安装器。`IsWow64Process2` 确认验收主机的原生机器类型为 AMD64，系统目录的 AMD64 `VCRUNTIME140.dll` 文件版本为 `14.52.37029.0`。首次读取宿主架构时未声明 Win32 函数参数类型，补齐后通过。证据见 `target/tmp/native-win-d50065ec2/root-path/runtime-imports.log`。当前会话仍无管理员令牌，服务管理器自动拉起与干净 Windows 安装仍待实测。

同一九扩展 Windows x64 ZIP 候选 `d50065ec2`（SHA-256 `4835cdc7ecdfed144a4e25b2e7a812a9e268ac717a094f1c7f10e31fc471d500`）在原生 Windows x64 复验 HTTP 进程的 Ctrl+Break 关停。按 EXE 目录和显式 `APP_BASE_PATH` 分别解包运行，两种布局各完成 58 项 SQLite 迁移及幂等复跑。启用配置和路由缓存后，`/up`、`/` 和 `/api` 均返回 200。对每个 HTTP 进程在其独立控制台投递真实 `CTRL_BREAK_EVENT`，进程均以状态 0 退出。脚本及日志见 `target/tmp/native-win-d50065ec2/ctrl-break/`。最终交付快照继续按 REL-V01 复验。

### Windows x64 九扩展 SQL Server 验收

Windows x64 九扩展修复制品 `abdf59370` 在独占 SQL Server 2022 CU28 TLS 数据库补验数据库队列消费。为已过截止时间的审核植入一条提交租约已过期的检查，`moderation:recover` 派发一条任务。领取前核对任务对应审核 ID、尝试次数为 0、尚无预留时间。独立 `queue:work database --once` 完成 `moderation.video.recover`，审核从 `Running` 版本 1 进入 `Expired` 版本 2，待办和失败任务均为 0。再次启动独立 Worker 后状态、版本及两表计数保持一致。该夹具验证审核恢复任务的数据库派发与消费，真实供应商交互及最终交付组合仍按各自账本验收。日志见 `target/tmp/native-win-abdf59370-sqlsrv/worker-sqlsrv/`。

同一候选在独占 SQL Server TLS 数据库通过已领取任务的进程崩溃恢复。夹具用审核行锁阻塞 Windows Worker，确认数据库记录了一次尝试且 Worker 正在等待该锁后，强制结束进程。释放行锁后，原任务仍处于预留状态，审核为 `Running` 版本 1。20 秒队列租约到期前，替代 Worker 未领取任务。租约自然到期后，替代 Worker 按任务的一次尝试上限将同一 UUID 记入失败表。内容审核自身的派发租约到期前补派数为 0，自然到期后补派数为 1，新任务使用不同 UUID。独立 Worker 处理后审核进入 `Expired` 版本 2，复跑后待办为 0，失败表仅保留原记录。首轮夹具写错派发租约所属表，复验改用数据库时钟观察租约自然到期。复跑脚本和日志见 `target/tmp/native-win-abdf59370-sqlsrv/worker-sqlsrv-crash/`。

Windows x64 九扩展修复制品 `abdf59370` 在独占 SQL Server 2022 CU28 TLS 数据库通过远端租约迁移回滚复验。使用 `migrate --step` 逐项建立 58 项迁移记录，再按批次单独回滚远端租约迁移。未过期租约触发预期的在途租约错误，租约和迁移记录保持原样。将夹具租约的到期时间置于过去后，回滚只移除租约表和对应迁移记录，其余 57 条记录的 ID、名称和批次逐条核对一致。再次迁移恢复到 58 项，租约表已重建且为空，重跑无待迁移项。首两轮夹具读取无输出的 SQL 写入日志时中止，改用可读取空文本的接口后整轮通过。日志见 `target/tmp/native-win-abdf59370-sqlsrv/rollback-lease/`。

在同一对 Windows x64 九扩展候选上补验含业务记录的 SQL Server 2022 CU28 原地升级。旧制品停在第 52 项迁移后，向隔离库写入一条截止时间仍在将来的 `Running` 审核及一条带远端任务 ID 的 `Submitted` 检查。修复制品返回预期的在途任务提示，51 条迁移记录与审核数据逐项一致，远端租约表仍未创建。夹具将审核置为 `Cancelled` 并记录供应商已确认取消，随后修复制品执行剩余 7 项迁移。复核原有迁移 ID、名称和批次以及审核 ID、内容 ID、状态、版本、检查 ID 和远端任务 ID，均与重试前一致。重跑无待迁移项，独立 Worker 和三个 HTTP 入口通过，Ctrl+C 退出码为 0。首轮夹具的中文输出编码与日志检查不一致，统一使用 UTF-8 后整轮通过。日志见 `target/tmp/native-win-abdf59370-sqlsrv/upgrade-active/`。正式部署组合及真实供应商取消流程继续按各自账本验收。

同一 Windows x64 九扩展修复制品 `abdf59370` 在 SQL Server 2022 CU28 上通过原地升级复验。旧候选 `d50065ec2` 在独占 TLS 数据库留下 51 项迁移记录，远端租约表尚未创建。修复制品在同一个数据库只执行剩余 7 项，迁移总数达到 58，原有记录的 ID、迁移名及批次逐条相同。重跑无待迁移项，配置缓存、路由缓存和独立数据库 Worker 通过，三个 HTTP 入口返回 200，Ctrl+C 退出码为 0。验收使用夹具生成的迁移状态，应用业务数据升级继续按 REL-V01 复验。日志见 `target/tmp/native-win-abdf59370-sqlsrv/upgrade/`。

Windows 11 x64 用 Rust 1.95.0 MSVC 从固定提交 `abdf59370c850246eeb259c99d2bcf137777c255` 锁定构建九扩展 Release 并重新打包。首轮触及 32 GB 停线，构建守卫清理后以相同配置重建通过。ZIP 完整性、AMD64 PE 标头及 11 份许可文件哈希核对通过。解包制品经 TLS 连接独占 SQL Server 2022 CU28（16.0.4325.4），发现九个扩展并完成 58 项迁移，重跑无待迁移项。配置和路由缓存通过，独立数据库 Worker 成功退出。直接查询确认待处理、失败和内容审核远端租约均为零。`/up`、`/` 和 `/api` 均返回 200，Ctrl+C 关停状态为 0。ZIP SHA-256 为 `149712e183e81056702c085d570c4e7f81020b12026c08f34f549843a57851b4`，EXE SHA-256 为 `b3358285393d1bd2c645629ac8f27bec97de52b027c6635df965e3d536457574`。独占容器已回收。日志见 `target/tmp/native-win-abdf59370-sqlsrv/`，最终交付组合继续按 REL-V01 复验。

Windows x64 九扩展候选 `d50065ec2` 的 ZIP 在 SQL Server 2022 CU28（16.0.4325.4）上两次停在内容审核远端租约迁移，迁移表均保留 51 条记录。该迁移调用的 `exists()` 生成了 SQL Server 不支持的布尔投影。框架按固定 Laravel 的 SQL Server 方言改为限一行的存在查询。修复后，在同一版本的独占 TLS 数据库上，启用 `content-moderation` 的 Windows 开发构建完成 23 项迁移，租约表已创建，重复运行无待迁移项。事务内联表存在性及无匹配行的专项也通过。九扩展 Release 的组合复验使用本节记录的修复制品 `abdf59370`。初次失败和开发构建修复日志见 `target/tmp/native-win-d50065ec2/verify-sqlsrv*.log` 及 `target/tmp/eloquent-raw/sqlsrv-exists-*.log`。[固定 Laravel SQL Server 方言](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SqlServerGrammar.php#L409)

- 先前检查的 Windows 11 ARM64 虚机可执行 WSL 命令，当时未发现 Docker CLI、Docker Desktop 可执行文件或其服务。后续 Windows x64 实机的原生候选与 Docker Desktop 验收见本节上文。最终 Windows ARM64 Docker 环境单独复验。
- macOS 本机钥匙串查询没有可用的 Developer ID Application 身份。已复验的是链接器 ad-hoc 签名。Developer ID 签名、公证和渠道分发需要对应身份及授权。
- 对当前进程环境和项目 `.env` 核对指定设置是否非空，日志仅保留存在性。未发现 New Relic 摄取许可证、内容审核凭据目录、Stripe／Paddle 所核对的 API 和回调设置，以及显式 AWS 凭据、Profile 或 Web Identity 设置。真实队列、商户、审核供应商和 New Relic 租户继续按各模块计划验收。
- 历史 Ubuntu 验收记录仍可定位到原生 x86_64 的源码和运行证据，当前没有同该隔离验收主机对应的已核实登录入口。待核对主机、登录用户与非交互 Docker 权限后复验较新扩展组合。
