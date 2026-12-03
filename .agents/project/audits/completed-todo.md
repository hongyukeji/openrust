# 已完成待办与验收入口

2026-12-03 从[项目待办](../todo.md)移入已完成事项和已通过的阶段验收。下列记录按原验收范围保留，仍需开发或发布复验的事项见项目待办。

## LR-01 macOS 骨架、容器与运行入口

- [x] **P0 macOS 初始化与进程入口**。以干净源码和隔离 MySQL／Redis 验证 `init:full` 首装、幂等重跑、单机和双副本、任务与迁移恢复；源码和独立制品已通过 HTTP 探活、Artisan 帮助及路由命令、错误退出和关停。直接传命令、运行时与 dotenv 时序的差异留在账本接续裁决。[P0 验收记录](00-02/lr-01-health-routing.md#p0-macos-初装与实际进程入口)
- [x] **P1 容器公开契约**。公开解析、类型化注册、配置段、生命周期、覆盖顺序和错误传播通过独立集成消费者，已验证 HTTP、Artisan、普通 SQLite Worker 与硬隔离 Worker。惰性启动、取消等待、服务和套件发现均有实际证据。[P1 验收与差异](00-02/lr-01-macos-container.md)
- [x] **P2 默认骨架与实际消费者**。macOS 干净骨架和独立套件宿主通过 HTTP、Artisan、默认关闭及显式启用、资源发布、缓存前后配置和路由、SQLite 迁移与回滚、探活及关停。应用和测试 Prelude 接入三语。完整上游 Prelude 尚涉及 HTTP／模型／视图等后续入口，Inertia、频道范例及编译嵌入 Schema 差异见 [P2 验收](00-02/lr-01-macos-skeleton.md)。

## LR-01 早期装配与平台验收

LR-01 已在 Windows x64 核对健康路径冲突、路由配置闭包、探活中间件顺序及独立进程的启动与基本关停。standalone Artisan、TCP GET／HEAD、错误配置退出和 Windows 关停实测通过。继续核对应用装配、公开容器和包发现，发布组合及运行中任务排空留在 REL-V01。[路由契约与消费者验收](00-02/lr-01-health-routing.md)

LR-01 的配置驱动命令注册已接入 Artisan，按上游顺序支持应用命令覆盖同名套件命令。[命令注册验收](00-02/lr-01-command-registration.md)

LR-01 的应用服务注册顺序和同类型覆盖已通过 HTTP、Artisan 与构建器生命周期回归。继续核对编译期发现及套件装配。[应用服务注册验收](00-02/lr-01-container-registration.md)

LR-01 的套件发现与资源发布已通过启用和关闭的独立宿主验收。应用服务的编译期发现、实际扩展组合和发布矩阵继续按对应批次推进。[套件发现验收](00-02/lr-01-package-discovery.md)

LR-01 已支持 Form Request 混合注入、派生配置段、内建配置段替换及缓存往返、工厂容器借用和 HTTP 错误状态派生。[服务工厂发现验收](00-02/lr-01-service-discovery.md)

LR-01 根应用独立制品已通过配置缓存、初始化预检、启动边界及三库迁移复验。macOS 完整 `init:full` 已随 P0 通过，最终发布组合按 REL-V01 复验。[根应用独立制品复验](00-02/lr-01-health-routing.md#根应用独立制品回归)

历史平台验收可按固定源码、依赖与制品追溯。Windows 原生构建守卫曾在 `4140038ae8402813d2e28b069480fbf51a7cc57e` 上通过 PostgreSQL／MySQL 生命周期、失败码、CTRL+BREAK 和并行实例隔离检查。Webhook、Telescope 与组合制品的目标验收见[顺序 2–10 交接](../todo.md#webhook-recovery-handoff)及[观测扩展交接](../todo.md#observability-handoff)。

## LR-02 已完成的路由事项

- [x] 路由文件累加及无组入口。核对 `Routing::web`、`api`、`routes` 的声明顺序、默认组、自定义 API 前缀与错误传播。[路由验收](00-02/lr-02-routing.md)

## 用户认证入门套件

- [x] **API-A01 完整用户套件（本地契约已闭合）**：A01-01至05实现及本地可控验收完成，证据／清理与外部发布条件见[最终记录](user-auth-starter/README.md#a01-final-closure)。真实供应商、实体设备及完整部署矩阵单列；不推送／发布。

## 语言标识统一迁移

- [x] **BCP 47 本仓迁移与旧数据升级范围已核对**。本地配置已更新。框架尚未发布，用户确认没有需要迁移的旧数据，旧数据脚本已在 `4c99c8341` 移除。全新安装的数据库翻译回归见[本地化验收记录](03-07/locale-bcp47-2026-11-22.md)。实际使用旧语言标识的独立应用可参考[升级说明](../../../docs/zh-Hans/digging-deeper/localization.md#bcp47-upgrade)。最终交付组合验收见 REL-V01。

## Reverb 与 Fortify 已完成事项

- [x] **Reverb 用户登录协议**：`userRoutes`／`authenticateUser` 与 `pusher:signin`、套接字身份、定向投递及重连已通过真实 HTTP、Artisan、Echo、HTTPS 和两节点 Redis 验收。托管 Pusher 实例另按发布范围核对。[验收记录](08-02/README.md#user-sign-in)
- [x] **Fortify 偶发 Session 失败复现**：旧 HTTP 测试夹具在共享 MySQL schema 删建固定会话表，复现了缺表 `1146 / 42S02` 和 HTTP 500。改用每个应用独占的 schema，三个相关测试组及跨进程回归均通过。[复现与验收](laravel-code-audit-2026-11-21.md#fortify-session-夹具隔离)

## 自定义驱动与文本翻译能力（2026-11-25）

本节来自用户对“支付／短信／翻译能否像 Laravel 文件存储一样扩展驱动”的复核，属于代码与公开契约补齐，不是等待供应商账号的验收事项。初次只读审计登记后，以下各项按最新实现和验收更新。接手时先复查最新源码及固定上游，按项目原生命名和既有模块职责设计；“可配置多个名称”不等于“可注册外部实现”。用户随后明确：本节“翻译”指把输入文本翻译为指定语言的机器翻译能力，要求像短信／存储一样支持服务商配置与自定义驱动；不是Lang语言词条查询或Loader来源替换。此前误记的Loader问题移至DRV-06独立跟踪，不替代此需求。

本轮从顺序2开始持续开发，当前实现、回归、真实消费者与未验边界见[驱动扩展验收](driver-extensions/README.md)；本节初始只读结论由各项最新记录补充。

- [x] **DRV-01 文件系统自定义驱动（2026-11-25 定向验收闭合，真实供应商发布边界保留）**
  - **已完成：** [FilesystemManager](../../../vendor/openrust-framework/src/filesystem/filesystem_manager.rs)和Storage已提供extend／build_from_config；[FilesystemAdapter](../../../vendor/openrust-framework/src/filesystem/filesystem_adapter.rs)通过custom承载外部Cloud／Filesystem实现，不要求下游修改内部枚举。具名并发缓存、失败重试、工厂替换与应用隔离、路径保护和流式取消均通过实际消费者；详见[验收](driver-extensions/README.md)。
  - **处理范围：** 对照固定Laravel FilesystemManager的自定义工厂和适配层职责，补外部后端可承载的适配接缝及注册／解析入口。保留Storage、Factory、FilesystemAdapter的既有公开返回类型和行为；不能只加extend注册表，最终仍要求调用方修改内部枚举。保持local／S3的路径保护、权限、流式操作、错误策略和临时URL行为。
  - **验收：** 从独立消费crate实现测试后端，在应用Provider注册，经真实Storage具名磁盘入口完成读写、删除及错误传播；覆盖未知驱动、配置错误、同驱动多配置、实例复用、替换后缓存失效、应用隔离及配置缓存前后。云／临时URL等可选能力不支持时明确返回错误，不伪装成功。

- [x] **DRV-02 Pay 自定义支付驱动（本地交付完成）**
  - **已完成：** `PayManager::extend`、`PayDriver` 和 `DriverNotification` 接入原 `Pay`／`Gateway` 入口；独立消费者、微信与支付宝协议、三库真实 HTTP／Artisan、事务及缓存通过。见[支付验收](pay/README.md#custom-drivers)。真实商户与资金验收仍在下文发布边界。
  - **处理范围：** 提供可由外部crate实现的支付契约与应用实例内工厂注册，打通Pay::driver到Gateway的实际消费者；核对[公共输入／结果与VerifiedNotification](../../../vendor/openrust-pay/src/types.rs)对外部实现的可构造性和信任边界，不通过直接开放全部私有验签字段绕过既有校验。保留内置微信／支付宝、订单／金额／场景、密钥快照、错误及回调语义；不顺带承诺新币种、服务商或新支付产品。
  - **验收：** 外部测试驱动经Provider注册，使用原Pay入口执行支付、查询、关闭、退款及回调，明确不支持操作；内置协议正反例继续通过。保持DatabaseNotifications的去重、行锁、业务回调及完成标记在同一事务边界；涉及共享存储的改动按项目三库规则实测。未知驱动、工厂失败重试、具名隔离、替换／旧句柄、配置缓存、HTTP与独立Artisan均需覆盖。

- [x] **DRV-03 文本机器翻译与七个内置驱动（本地交付完成）**。命名、分批迁移及验收见[本地化与文本翻译拆分计划](../plans/archive/localization-and-text-translation.md)。
  - **已完成：** [TR-01、TR-02A／B／C](localization-and-text-translation/README.md#tr-01-文本翻译底座)均已交付。独立包、外部驱动契约、七个驱动的协议验收和三语文档齐备。LibreTranslate 另通过本地真实模型翻译。
  - **需求与现状：** 接收原文与目标语言，返回翻译后的文本；源语言显式指定或按服务商能力自动识别。现有[localization 模块](../../../vendor/openrust-framework/src/localization/mod.rs)负责语言资源查询、替换及复数选择，[Loader](../../../vendor/openrust-framework/src/contracts/localization/loader.rs)负责词条来源。文本翻译通过独立包的 Translate 门面调用。
  - **处理范围：** 按拆分计划交付 DeepL、LibreTranslate、Azure、Google Cloud、腾讯云、阿里云及百度翻译开放平台，分批适配和逐家验收。提供异步文本翻译契约、具名服务商配置、默认驱动解析、外部crate可实现的驱动与应用Provider工厂注册；明确原文／译文、源／目标语言及供应商错误语义。支持同驱动多份配置、应用隔离和可预测的实例复用／配置刷新，复用现有HTTP Client、配置与容器机制；不预先引入复杂翻译平台，也不把网络翻译隐式接入Lang／__／Blade词条查询。
  - **验收：** 独立消费crate实现自定义驱动，经正式公开入口把文本翻译为指定语言；实测HTTP、独立Artisan和Worker装配及配置缓存前后。覆盖未知驱动、配置错误、空文本、Unicode、语言标签与不支持语言、服务商超时／限流／错误响应、工厂失败重试、同驱动具名隔离、替换／旧句柄和多应用隔离。对未实现的自动识别／批量等可选能力明确边界；模拟服务商验收记录协议与装配覆盖，真实供应商凭据就绪后另验实际译文和错误，不把模拟成功当成真实翻译效果。同步三语用法及验收记录，不改既有Lang公开契约。

- [x] **DRV-04 Cashier 具名账户 HTTP 扩展**：对照固定 Stripe／Paddle 上游后核定现有 HTTP Factory 为扩展入口，支持账户中间件与测试传输；Stripe／Paddle 的计费语义继续由现有契约处理。实际 HTTP、Artisan、账户隔离和客户端缓存回归通过。[范围与验收](pay/cashier.md#account-http)

- [x] **DRV-05 短信既有扩展消费者与三语示例补齐（2026-11-25 三语、HTTP／Artisan及三库双队列闭合）**
  - **已有能力：** [SmsDriver／SmsManager::extend](../../../vendor/openrust-framework/src/notifications/sms/sms_manager.rs)及[自定义驱动测试](../../../vendor/openrust-framework/tests/sms_manager.rs)已存在，覆盖实例复用、显式配置刷新、失败重试、工厂替换及应用隔离。此项不是新增短信驱动引擎，也不以Sms门面没有同名extend就判为无法扩展。
  - **处理与验收：** 在[三语短信指南](../../../docs/zh-Hans/digging-deeper/sms.md#custom-sms-providers)补外部SmsDriver实现、Provider解析Manager注册工厂、具名配置及Sms::driver调用的完整可编译示例，并实测HTTP与独立Artisan／队列Worker的装配。替换工厂／修改配置后，沿用forget_drivers与旧SmsSender保留快照的既有规则；常驻进程须获得自己的注册，不序列化闭包或依赖父进程内存。

- [x] **DRV-06 语言资源默认 Loader 可替换性**。L10N-01／L10N-02 已交付。按应用 Provider 注册 `lang.loader` 并配置 `lang.resources`，普通 Lang 查询使用启动时发布的来源。显式刷新保留运行时覆盖，支持失败回退。数据库包已迁名，三库 HTTP／Artisan／Worker 与配置缓存通过。见[拆分验收](localization-and-text-translation/README.md#l10n-02-默认-loader-与数据库词条)。

**共同交付标准：** 每项保持既有公开契约和应用隔离；注册、解析、执行和错误路径必须由实际公开消费者验证。优先复用现有契约／Manager／Provider，不新增全局注册表，不把SDK、存储适配与业务流程重新混入模型。支持范围及Rust适配写入相关三语正文和逐项验收记录，通过相应格式／严格Clippy与相关回归后逐批本地提交、清理本批临时产物，不推送。DRV-01至DRV-03可按文件归属独立推进，复用统一的生命周期验收要求；DRV-04先核定边界，DRV-05复用现有实现，DRV-06单独处理语言资源装配。真实供应商资金、凭据、投递与正式环境验证继续归下节，不能用模拟驱动通过消除这些未验边界。

## New Relic 本地实现与协议验收

- [x] **LOG-S01 New Relic APM 独立扩展及协议模拟验收**，按用户确认的范围闭合。[逐项验收记录](../plans/log-supplier-integrations.md#合成业务数据与实际-otlp-模拟验收)

## Webhook 恢复事件与候选制品验收

- [x] **Webhook 恢复事件实现与 SQLite 验收**。本地提交 `cb8151df1` 已包含 `WebhookCallUnknownEvent`、验收夹具、三语文档和[执行记录](webhooks/dispatch-events.md#恢复尝试的-unknown-事件)。真实 HTTP、Artisan、独立 Worker、SQLite Scheduler 都通过，确认监听器能读取已提交状态，双 Scheduler 只通知一次。扩展包 11 个测试、夹具和扩展包的严格 Clippy、格式检查及三语站点构建均通过。
- [x] **Webhook 恢复事件跨后端复验**。2026-11-27 在 Windows x64、Rust 1.95.0 上固定 `cb8151df1cd48a3197ead72f415287363dea24b9`，仅在隔离清单登记夹具示例，以 `cargo +1.95.0 build --locked --features webhook-client,webhook-server --example webhook-unknown-fixture` 构建。隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过 database、Redis 8.12.0 两种队列的双 Scheduler 与恢复事件验收。两库也通过无 `FIXTURE_SEND_SCHEDULE` 的 HTTP／Worker 回归，Windows 运行使用 `PYTHONUTF8=1` 解码进程输出。修复 Redis 夹具首轮 PING 早于端口就绪时退出的问题。日志位于 `target/tmp/webhook-recovery-win/`。
- [x] **较新 Linux 生产 Dockerfile 验收**。冻结源码 `6a7874a3cb04a5319a9fdfa98d28a82d328a3f26` 的九扩展 ARM64 镜像已出包。在 Windows x64 Docker 的 ARM64 仿真中通过 11 份许可比对、九扩展发现、58 项 SQLite 迁移及幂等重跑、缓存前后 HTTP、签名 Reverb、独立 Worker、SIGTERM 和本地 OTLP。[发行验收记录](extension-release-licenses.md#较新-linux-arm64-镜像完整复验)
- [x] **Windows x64 候选制品与 Docker Desktop**。原生九扩展 ZIP 已验收 SQLite、PostgreSQL、MySQL、独立 Artisan 与 Worker、Ctrl+C 关停、Reverb、本地 OTLP 和升级恢复。Windows Docker Desktop 已用冻结 Linux ARM64 镜像验收 Compose 的首次迁移、缓存后 HTTP、MySQL 重启及关停。[Windows 实测记录](extension-goal-gates.md#windows-x64-docker-desktop-compose-复验)

- **已提交及交接状态**。版权打包 `6db5a9be0`，Windows ZIP 实测 `146f7e907`，两种 Linux 冻结候选复验 `fae3a31e1`，macOS 冷构建 `6a7874a3c`，环境就绪复查 `f02caf1b6`，较新 Linux 停点 `fb9ced397`。本工作流的构建与验收均已退出。未推送。日志和构建产物留给汇总工作流，顺序 2–10 未闭合。

## 观测扩展已完成验收

- **已本地提交。** Telescope 的 Artisan 仓储恢复 `5a51f8358`、历史排除键 `796f6b595`、调度用户和诊断载荷 `3097087b1`。Pulse 的卡片筛选链接 `071ea533b` 经固定 Livewire 3.8.12／4.4.10 和原生桌面／移动验收。Horizon 的集群实现 `12c1459b0`、Linux 自动选主证据 `352a6be6b`／`2cbc59c43`、Linux Supervisor 排空 `3227965d2` 已提交。三扩展同批默认回归 159 项通过。系统用户调度已有 macOS 真正切换到 `nobody`、Redis 锁释放、三库字段验证和 Windows 11 ARM64 上 AMD64 测试程序的三项证据。详细见[对齐账本](extension-parity.md)。
- **调度作业诊断已完成跨库复验。** `5f0b2a769` 修复默认描述及 `command`，沿用作业展示名、显式标题和原调度互斥键。原批次 SQLite 实际 Artisan、`telescope:show --json`、92 项回归和严格 Clippy 已通过。2026-11-27 在 Windows x64、Rust 1.95.0 和 Docker Desktop 4.100.1 上，以固定快照 `5f0b2a76978b1a9d864bb3a4c77f0ec020f917c5` 和隔离夹具执行 `cargo +1.95.0 test --locked -p openrust-telescope --test provider scheduled_jobs_report_callback_and_display_description -- --exact`。使用 `TELESCOPE_TEST_DRIVER=pgsql` 和 `mysql`，PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，两批容器均已回收。日志位于 `target/tmp/telescope-win/{pgsql,mysql}.log`。
- **Linux 与发布验收。** Windows x64 Docker 的 Linux AMD64 Debian 已用 Rust 1.95.0、sudo 及 Redis 8.12.0 通过调度用户矩阵。前台与后台命令均以 nobody 执行，核对文件所有者、环境文件、后台钩子及 Redis 互斥释放，SQLite Telescope 验证真实前台命令的 user 和 output。原停止的容器按全名查询无残留。[调度验收记录](telescope/README.md#linux-后台调度用户与-redis-锁)。Horizon 目标 Release、实际 Redis 端点、物理 x86_64 及部署矩阵继续按 REL-V01 验收。Pulse 和 Telescope 剩余契约按各自账本推进。
- **Horizon Windows 集群验收。** Windows x64 开发构建在 Redis 8.12.0 上通过五种拓扑的双向 TLS，以及框架客户端的槽迁移、客户端证书轮换和服务端证书与 CA 信任迁移。固定提交 `fdf736df2` 的 Horizon Release 验收程序在明文三主三副本上通过独立队列与共槽队列两种自动选主场景，原 Master 均保留租约并继续处理任务。最终交付组合、目标 Redis 端点和 SCM 仍待验收。[Horizon Windows 验收](horizon/README.md#windows-x64-原生进程复验)
- **Windows Provider 复验。** Telescope 在固定快照 `ddf6b905c` 上修正视图路径的测试断言后，原生 Windows x64 通过默认 Provider 38 项及独占 Redis 8.12.0 的命令观察。另在 PostgreSQL 18.7 和 MySQL 8.4.13 验证出站 HTTP、请求与身份快照、视图观察、Worker 与批任务、暂停恢复、清理和控制台查询。各项范围和日志见 [Telescope Windows 验收](telescope/README.md#windows-视图路径回归)。
- **Pulse Worker Windows 复验。** 固定快照 `ddf6b905c` 以 Windows x64 和 Rust 1.95.0 验证 SQLite、PostgreSQL 18.7、MySQL 8.4.13。三库分别搭配数据库队列和独占 Redis 8.12.0 队列，六组共十二项通过。见 [Pulse Worker 验收](pulse/README.md#windows-worker-队列复验)。

## Artisan 核心与控制器教程验收

Artisan 核心 43 节、Controllers 30 节的历史验收分别见[命令逐节账本](artisan-tutorial/section-map.json)和[控制器逐节账本](controllers-tutorial/section-map.json)。旧隔离快照、原生终端、引擎和应用接线证据留在[Tinker 专项](../plans/tinker-native-repl.md)及[当前交接](../current.md)。后续开发从已提交实现及上方 Tinker 待办接续。

## Vendor 目录统一

- [x] 27 个自有包按 `package.name` 迁入 `vendor/<Cargo 包名>/`，核对 3,493 个文件和 786 个锁定依赖，迁移前后成员与解析关系一致。更新构建和发布脚本、测试、项目指引及三语文档。Rust 1.95 全工作区、全目标和全 feature 编译检查、格式和命名检查、许可核对及三语站点通过。macOS ARM64 独立 Release 在其他工作目录实测四组 `vendor:publish`、迁移路径与 SQLite 账本名称、`route:list`、`/up` 和网关鉴权。独立包示例采用工作区的本地补丁，实测启用、禁用、发现、缓存、HTTP、Artisan 及 SQLite。保留固定提交与历史验收快照引用。

迁移提交为 `2614f4ee6`。
