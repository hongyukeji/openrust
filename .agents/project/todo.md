# 项目待办

> **优先完成阻碍当前版本发布的未完成任务。** 接手时先对照[平台与发布条件](#平台与发布条件)和[当前交接](current.md)，按依赖顺序处理发布阻塞项及其前置任务，再处理不影响本次发布的改进。若受环境、凭据或授权限制，记录阻塞原因和恢复条件，继续处理其他可推进的发布阻塞项。实测通过并补齐验收记录后再勾选完成。

- [x] LR-01 安装命令统一到 `install:init` 和 `install:full`。复用安装引擎，验收命令列表、帮助、旧名拒绝、交互选择、预检、干净安装、单机、双副本与重跑。见[安装账本](audits/00-03/init-full.md)。

## P0 LR-01 骨架和可选能力

以下各项共用[骨架验收](audits/00-02/lr-01-macos-skeleton.md)与[完整安装验收](audits/00-03/init-full.md)。独立于 Windows 发布验收。

- [x] LR-01-A Inertia。依赖 E。默认 Rust 普通依赖树已排除 Inertia，默认和开启模式分别通过 135、138 项，实测 Blade、API、X-Inertia、Artisan。npm 清单、锁文件、Vite、入口和 SSR 已分离，独立构建和 SSR 实际渲染通过。自定义中间件及安装重跑已验。
- [ ] LR-01-B 按需编译。依赖 D 的开关约定。分别核对 S3、SES、SESv2、DynamoDB、SQS 和共享 AWS SDK，Redis，gRPC/Tonic，Image、AVIF/ravif/rav1e，Search 核心契约和 Scout 可选实现。55 组普通依赖树已通过，见骨架验收。逐驱动查反向依赖和传递启用，验关闭无连接、独立开启、组合与完整构建。
- [x] LR-01-B1 Fortify → AVIF。依赖 B。登录不需要转换驱动，Sanctum 头像处理需要基础图片。单开、头像和显式 AVIF 的普通依赖树已通过。Fortify 139 项通过，完整安装已验登录和跨副本头像读写、清理。
- [x] LR-01-B2 AI → AVIF。依赖 B。将格式和尺寸读取与像素处理分离，AI、网关单开与显式图片及 AVIF 的普通依赖树已通过。另已拆分 Bedrock。文本和图片协议夹具 33 项、Bedrock 49 项已通过。
- [ ] LR-01-B3 全部扩展捆绑审计。依赖 B1/B2。逐项核对包清单、默认及反向依赖树、实际调用方、完整安装与重跑，证据归入骨架验收。
- [ ] LR-01-C SMS。依赖 B 的无 Redis 基础路径。已按 sms 特性隔离 SmsManager 和实现，数据库队列配文件缓存、无 Redis 的 Worker 回归已通过。已验应用不读取关闭的短信配置及已受理重放。实现仍在框架内按特性编译。独立包需覆盖直接发送、类型化通知、队列放置与 Worker 注册，保留同一投递 ID 和现有的队列及缓存驱动选择。通用通知渠道当前不提供 SMS 入队前的 CAS 与重放保护，不能直接替换发送路径。
- [ ] LR-01-D 扩展规范与安装。五项对齐标准和扩展约定见[规范](conventions.md)。依赖 A/B/C 完成后核对全部官方清单，应用不写条件编译。43 项预设完成预检、自备 MySQL/Redis 安装、重编译、单机、双副本及幂等重跑，不依赖 Compose 或第三方凭据。安装后关闭默认功能发现 gRPC、Fortify、Reverb 引用，修复生成器后，干净安装、重跑和关闭全部默认功能的逆向编译均已通过。同步三语、账本和交接。
- [ ] LR-01-E 骨架回归。早期 source_root 语法和 HttpBootstrap 导入已通过应用构建。已验官方消费者、默认频道、静态挂载、真实入口与工作区默认严格 Clippy。安装器复验、格式、全功能严格检查通过。上游同步配置、非 Send 捕获与异步 Provider 引导仍有差异，须让非 Send 回调在应用跨线程运行前完成，并保留异步 Provider 的最终配置、Artisan 环境选择及失败传播。以捕获 Rc 的外部消费者、Provider 配置覆盖和 HTTP／Artisan 启动测试验收，见账本。
- [ ] LR-01-F 交付。骨架、路由自动装配及按需编译已推送至 `897e882a7`。剩余工作依赖 B–E 的未完成子项及其验收，核对主分支后分批交付。

## 其他在办事项

P0 install:full：此前 Windows x64 以旧入口 init:full 验证空库安装、双副本会话、头像读写及异步清理、双因素恢复码、故障恢复、迁移互斥、调度去重及幂等重跑连续通过。动态口令挑战独立通过，待最终发布快照复验。

P0 独立宿主：Windows 默认栈 MySQL 8.4 强制 TLS 迁移及回滚、握手中途取消和超时、默认关闭、显式启用、包发现、发布与 SQLite 已验。默认源码全新构建、初始化、Worker 重启及 HTTP 已验；安装器及 install:full 另验。

P0 数据库：框架及 Worker 测试已移除 SQLx，MySQL、Redis 断连、Redis 集群限流、Windows MySQL 与 PostgreSQL 类型化双向 TLS 建库及快照、PostgreSQL 混合拒连写端已验。补验 Unix 领取期间关停。可选 EVM 工具仍使用 SQLx SQLite，保留对应补丁。

LR-03 当前：框架 SQLx 租约及类型化查询已迁移，旧服务端驱动副本已移除。以下早期迁移记录中的 SQLx 池和驱动替换待办已由[最低工具链实测](audits/rel-v01-msrv.md)覆盖；继续 Unix 套接字、真实主从切换与最终平台复验。

LR-03：原生 MySQL 与 PostgreSQL 槽位复用、故障恢复已验。普通应用配置 DB_MYSQL_NATIVE_DRIVER 已移除，显式 SQLx TCP 连接仍待清理。

P0 / LR-03：MySQL 建库及套接字 SQLx 回退已移除。待 Unix 实测原生套接字、无效 TLS 组合及 TCP TLS 回归，继续清理显式 SQLx TCP 连接。

P0 / LR-03：MySQL 受管测试库原生连接、进程中断恢复已验；待完成普通应用 SQLx 清理和 Unix 套接字回归。

P0 / LR-03：PostgreSQL 受管测试库仅用原生连接，已验拒绝旧配置、重连与失败回收。继续清理非受管 SQLx 连接和 MySQL 测试库路径。

P0 / LR-03：原生 PostgreSQL 和 MySQL 缺库确认通过 Artisan 内核实测，Windows 终端按键已覆盖 MySQL 拒绝与确认建库。

P0 / LR-03：PostgreSQL 客户端模拟已删除，池化端点已验证原生参数绑定；继续清理非池化 SQLx 连接、事务及测试辅助接口，保留原生驱动行为回归。见 [实测](audits/rel-v01-msrv.md)。

LR-03：原生事务池的显式驱动选择与默认值已统一；继续处理 PostgreSQL 模拟和显式 SQLx 池、MySQL 套接字及连接池迁移。

P0 Worker：Windows x64 四后端进程恢复已验；保留 Unix 专属分支、多节点、最终平台 Release 复验，见 [最低工具链](audits/rel-v01-msrv.md)。

P0：默认空 feature 的 Windows x64 源码安装、迁移与启动已验，见 [最低工具链](audits/rel-v01-msrv.md)。保留 install:full、Worker 在途任务恢复、最终平台 Release 和交付制品验收。

P0 LR-03：三库 Artisan 初始化写端点已验。继续全新应用安装到启动、install:full、服务端驱动 SQLx 池迁移。

P0 LR-03：框架 SQLite 初始化和依赖迁移已验，继续 MySQL/PostgreSQL 初始化检查、连接池和独立安装实测。可选钱包扩展的 SQLx SQLite 依赖另行处理。

P0 LR-03：SQLite 类型化查询、行解码和服务器错误转换已迁移。继续处理 foundation/console/init_command.rs 连接检查、测试及 Cargo 的 SQLx SQLite 依赖。

P0 LR-03：已移除 SQLite SQLx 连接池及切换配置；继续移除 SQLx SQLite 类型、解码、错误转换和依赖，另验 MySQL、PostgreSQL 连接池迁移。

P0 LR-03：查询与初始化公开可信 SQL 类型已脱离 SQLx，继续迁移内部执行与连接池，保留 Unix 加密套接字验收项。见 [实测](audits/rel-v01-msrv.md)。

LR-03：Windows 套接字配置边界已验。Unix 仍需补齐 mysql_async 套接字 TLS 与真实握手验收后再移除回退。

LR-03：PostgreSQL 兼容池维护建库已迁移；跟踪 Windows 快照库 migrate:install 偶发连接失败、Unix 套接字与 SQLx 业务池。

LR-03：MySQL、PostgreSQL Windows 双向 TLS 和快照复测已完成。Unix 套接字、PostgreSQL 兼容池建库及真实主从切换仍待处理。

LR-03：MySQL 与 MariaDB 单向 TLS 身份校验和 MariaDB 1020 快照冲突已补验；双向 TLS、真实主从切换仍待验。

LR-03：Driver.source 的 SQLx 公开类型和扩展匹配已迁移，继续处理原生驱动替换及 TLS 失败路径。

LR-03：编码与解码错误已拆出，继续迁移框架、Pulse 和 Telescope 的 Driver.source 消费者。

LR-03：原生 Query 显式断连重试已验；真实主从切换和 MariaDB 快照冲突仍需独立验证。

LR-03：as_server_error 已接入三库，仍需移除 Driver.source 的 SQLx 类型，补验 MySQL 缺库自动创建与断连恢复。

LR-03：唯一、外键和 CHECK 判断已覆盖三库双驱动，移除 SQLx 后保留原生驱动失败路径回归。

LR-03：原始事务租约、池出口及 TypedConnection 已删除，统一使用 Connection。SQLx 内部执行、错误类型及配置分支仍待迁移。

LR-03：已撤下 TypedQuery 和 TypedQueryBackend 导出，普通参数统一为 QueryParameter。仍需迁移 SQLx 租约、内部驱动状态和依赖。

LR-03：Transaction::typed_query 已移除，事务消费者已迁移；继续处理连接侧 SQLx 参数与原始租约。

LR-03：普通连接和事务已支持 PostgreSQL 文本数组绑定，常规列表保留 JSON 语义。其他驱动专用绑定及 SQLx 入口仍待清理。

LR-03：select、select_one、RETURNING、each、cursor 已统一为框架行，scalar 已统一为 QueryDecode。SQLx 参数绑定与类型化连接仍待迁移。

LR-03：多结果集和写入已统一使用 ResultSet、QueryResult，含 PostgreSQL 双驱动在内的三库回归已通过。

LR-03：MySQL 原生端点已脱离 SQLx 配置，[双向 TLS 与 Schema 客户端导出恢复](audits/rel-v01-msrv.md)通过，Unix 套接字待验。

LR-03：原生连接拒绝错误已脱离 SQLx 包装，IPv4 实测通过，Unix 套接字与 IPv6 待验。

LR-03：Windows x64 PostgreSQL 双向 TLS 下的 [Artisan 快照恢复](audits/rel-v01-msrv.md)通过，最终交付制品待复跑。

LR-03：PostgreSQL 原生 TLS 配置脱离 SQLx，[四种策略、拒绝明文后重连和双向认证已验](audits/rel-v01-msrv.md)。

LR-03：SQLite 原生配置已脱离 SQLx 参数导出，[实测记录](audits/rel-v01-msrv.md)。显式旧驱动和类型化接口仍待清理。

LR-03：原生连接池超时和关闭错误已解除对 SQLx 的依赖，[三库回归](audits/rel-v01-msrv.md)通过；并发换代和建库超时仍待测。

P0 LR-03：继续 SQLx 清理；Unix 复测 MySQL 原生套接字，含测试和迁移建库，[条件及命令](audits/rel-v01-msrv.md)。

P0 默认应用：Windows x64 Rust 1.99 干净源码、默认空 feature、SQLite 初始化及 HTTP 分段验证通过，[最终快照待整体验收](audits/rel-v01-msrv.md)。

P0 Worker：Windows x64 Rust 1.99 SQLite、MySQL、PostgreSQL、Redis 硬超时、重试与关停进程验收已通过，见 [最低工具链记录](audits/rel-v01-msrv.md)。最终交付快照仍待验。

- [ ] 首发 P0：在 [macOS 检查与定向回归](audits/rel-v01-msrv.md) 基础上，补 Rust 1.99.0 的 Linux 64 位、发布阶段 Windows 及候选 feature 组合验收，再固定 REL-V01 候选组合。

- [x] 首发 P0：解决 Artisan 分发链 Send 推导、图片存储布局超限，Windows x64 Rust 1.99.0 默认功能 check --locked 通过。
- [x] 首发 P0：Windows x64 最低工具链默认应用实际链接、Artisan、SQLite、HTTP、空队列运行验收。
- [ ] 首发 P0：Windows x64 最低工具链测试目标、真实任务执行、关停与恢复。

- [ ] 首发 P0：先完成 Rust 1.99.0 锁定编译与回归，逐项解除 [编译阻塞](audits/rel-v01-msrv.md)，再固定 REL-V01 候选组合。

- [ ] LR-02：运行 typed_request_validation 和 implicit_route_model；复验 ValidRequest 按值提取、Axum 拒绝、预验证及会话归还。

- [ ] LR-02：三库运行 native_user_provider，复验改密后用户消失、重新启用与会话失效。

- [ ] LR-02：复验 Context::scope 会话子任务、请求取消、旧上下文撤销及再次借用隔离。

- [ ] LR-02：运行 context_session_remains_writable_after_scheduling_cleanup；核对独立任务上下文、不同请求、其他用户、多设备和保存失败不清理。

- [ ] LR-02：运行 router_groups 的 flash_key_lists_are_validated_before_expiring_session_data，核对两轮保存与恢复。

- [ ] LR-02：运行 router_groups 的 only_the_final_redirect_flashes_data，复验 Inertia、表单错误袋和跨请求过期。

- [ ] LR-02：运行 router_groups 的 session_seed_is_read_only_from_request_extensions 及 TestRequest 会话回归。

- [ ] LR-02：运行 router_groups 的 forgery_builder_limits_same_site_and_exceptions_to_its_group，核对来源、例外累加及 Cookie 行为。

- [ ] LR-05：运行 incomplete_metrics_are_not_returned_as_cluster_totals，验证 Redis 多节点缺失回复、超时和带 info 发布后的状态。

- [ ] LR-05：运行 termination_includes_signed_in_sockets_without_subscriptions，验证本地和 Redis 双节点多连接断开及应用隔离。

- [ ] LR-05：验证 Redis 迟到退订不删除新订阅、断线清理及订阅失败后的成员计数。

- [ ] LR-05：验证 Redis 续租期间同连接重新订阅、旧结果晚到和当前租约过期断开。

- [ ] LR-05：运行 only_latest_presence_join_can_acknowledge_once，验证 Redis 双节点重订阅乱序及重复确认。

- [ ] LR-05：验证 presence_resubscription_replaces_the_signed_member、Redis 多节点身份切换及客户端事件 user_id。

- [ ] LR-05：验证 Reverb transport、channels、缓存重放和 Redis 双节点转发中客户端 JSON 类型与 REST 字符串。

- [ ] LR-05：运行 subscription_length_is_checked_before_authorization，验证超长拒绝后同连接仍可订阅。

- [ ] LR-05：运行 denies_invalid_origins_and_enforces_connection_limit，核对 4001、4009、4004 消息及关闭顺序。

- [ ] LR-05：运行 websocket_preserves_order_across_signed_batches，验证停服后的消息顺序、关闭帧及慢连接超时。

- [ ] LR-05：验证 cancelled_writer_releases_active_count、slow_writer_yields_its_turn 及多连接 WebSocket 消息顺序。

- [ ] LR-05：运行 websocket_preserves_order_across_signed_batches，实测连续入站、慢连接超时和心跳刷新。

- [ ] LR-05：运行 debug_log_skips_formatting_when_unavailable，验证慢终端下 WebSocket、REST 投递与用户频道脱敏。

- [ ] LR-05：运行 invalid_apps_report_the_problem_without_credentials，验证独立及托管模式启动配置错误。

- [ ] LR-05：验证 Linux 和 macOS 独立 Reverb 进程文件上限、托管模式及无效主机名提前失败。

- [ ] LR-05：验证 Reverb commands 捕获退出码、应用二进制独立启动与关停。

- [ ] LR-04：运行 wakeups_respect_rescheduling_and_cancellation，验证 Worker 租约竞争及通知期间取消和改期后的队列计数。

- [ ] LR-04：运行 malformed_advance_is_not_retried，验证 Worker 损坏载荷失败表、重试次数与调度错误链。

- [ ] LR-04：最低工具链执行 Deleted 的 compile_fail 文档测试并核对队列监听器诊断提示。

- [ ] LR-04：验证队列监听器生成代码、Horizon runtime、queue_worker 默认 missing_models 与显式 failed 两条路径。

- [ ] LR-04：运行 declared_model_updates_dispatch_through_http_and_independent_worker，并验证监听器损坏载荷不重试。

- [ ] LR-04：执行 malformed_model_keys_identify_the_field_before_querying 和 Worker 损坏模型载荷不重试回归。

- [ ] LR-04：验证 Worker 子进程返回已注册模型名、主键和 failed_jobs 诊断，回归旧式 MissingModel。

- [ ] LR-04：执行 typed_queue_job 的 RequiredPerson 缺行、默认删除及 Worker 失败回归。

- [ ] LR-04：运行 replaced_error_is_dropped_after_unlocking_attempt、typed_queue_job，并用 Worker 验证先失败再删除。

- [ ] LR-04：运行 typed_queue_job，核对嵌套批次名称、按类型读取及失败诊断。

- [ ] LR-04：运行 typed_queue_job，核对嵌套模拟、错误链诊断和载荷隔离。

- [ ] LR-04：运行 typed_queue_job，核对模拟批次链内总数、取消前后快照和批次选项。

- [ ] LR-04：运行 job_batches、migrations 和 Telescope provider，核对批次 JSON、进度与时间戳。

- [ ] LR-04：运行 typed_queue_job 的最大计数回调，复核三库批次写入上限、完成和重试事件。

- [ ] LR-04：运行 typed_queue_job，核对无投递驱动的隔离尝试、显式队列和真实 Worker 路由。

- [ ] LR-02：运行 testing_request_attachments，核对中文字段、重复附件、控制字符及 307 正文保留。

- [ ] LR-02：运行 auth_assertions 和 test_response_auth，验证无守卫元数据、显式守卫隔离与无会话失败。

- [ ] LR-02：运行 test_response_assertions 验证异常表单隔离、JSON 同名字段优先和无会话错误。

- [ ] LR-02：运行 package_assets 默认与 minijinja 组合，核对请求错误覆盖顺序、自定义引擎和邮件隔离。

- [ ] LR-02：运行 minijinja 下的 package_assets，核对无会话、缺失字段、错误计数、遍历和转义。

- [ ] LR-02：运行 native_errors_registration、session_http 和 validation_password_input，核对请求闪存的默认与自定义排除。

- [ ] LR-02：运行 package_assets，核对 Session::old 与模板的嵌套路径、扁平同名键和数组下标。

- [ ] LR-02：运行 typed_form_errors、package_assets、validation_password_input，补视图请求快照的敏感字段与未加载正文验收。

- [ ] LR-02：运行 typed_form_errors 和 validation_web，核对连续提交时类型化与传统验证器的错误袋隔离边界。

- [ ] LR-02：运行 typed_form_errors 验证同响应多表单和连续重定向的错误隔离。

- [ ] LR-02：运行 handler_urls、routing_params 验证域名标签、混合大小写、字段投影隔离、非法模板及自定义正则跨标签 404。

- [ ] LR-02：运行 routing_literal_patterns 覆盖非法段注册原子性，实测长字段的模型绑定与链接生成。

- [ ] LR-02：运行 handler_urls 验证首错短路与转义花括号往返，补缓存及重定向验收；核定带前缀可选段与现有扩展的兼容边界。

- [ ] LR-02：验证签名链接保留键优先于缺失处理器与自定义字段错误。

- [ ] LR-02：验证自定义 RouteParam 延迟取值、字段错误、可选引用、签名链接及 MiniJinja 处理器链接。

- [ ] LR-02：实测 Cookie 4096 字节边界、调试及测试失败、生产报告与响应保留、跨应用、轮换、过期、篡改和加密排除。

- [ ] LR-02：实测加密记录损坏、无效 UTF-8、记录缺失、并发删除与读失败。

- [ ] LR-02：验证下游改写 URI、方法后上一页保留查询参数，AJAX、预取、预验证不覆盖，同源回退仍有效。

- [ ] LR-02：验证会话自动回收顺序、读写分离、失败保留响应、预验证跳过及手动清理失败退出。

- [ ] LR-02：验证 CSRF 辅助函数连续轮换、无会话和应用隔离，核对 Blade/MiniJinja 转义与 autocomplete。

- [ ] LR-02：实测连续轮换、旧 ID 删除失败、保存失败时 Cookie、旧 ID 重放及会话失效后缓存清理。

- [ ] LR-02：验证 Session 直接读写与 try_* 失败路径、广播授权、闪存去重；继续核对会话轮换与失效时序。

- [ ] LR-02：验证按值 Session 提取、嵌套读写、取消和短路，验证请求标识复用及缺省、框架和独立 InertiaLayer 必选与可选提取。

- [ ] LR-02：验收 make:middleware 生成物、手写按值实现与宏向辅助函数传递 Next、混合借用栈、会话及请求取消。

- [ ] LR-02：实测按值中间件的同名类型、元组配置、Axum 拒绝响应、流式正文、嵌套会话归还与旧借用签名。

- [ ] LR-02：覆盖 Web/API 组复用到 Route、RouteGroup 与 Axum 时的默认栈、嵌套名称、循环拒绝和无关组隔离。

- [ ] LR-02：验证独立 Axum 中间件组、Around 层、未命中与短路、请求重放、正文限制、超时及未解析别名。

- [ ] LR-02：集中运行 test_response_json_matches，覆盖空路径 first、each、对象空键和带点键名及未检查项的完整路径。

- [ ] LR-02：通过 HTTP 响应覆盖 JSON 嵌套缺字段、额外字段、数组长度、相似比较重复项和片段搜索的失败路径。

- [ ] LR-02：验证 Web 身份嵌套路径、登录注销后的数据库归属、acting_as 隔离、Fortify 设备识别、具名守卫并存及 TestResponse 会话断言。

- [ ] LR-02：集中验证不同用户类型同 ID 限流隔离、同类型请求与会话共用计数、包装用户唯一性排除、访客拒绝和提供器失败。

- [ ] LR-02：用带列别名的模型验证登录、表单错误、邮箱重置与验证、会话恢复和令牌写入，验证主键类型不一致的编译失败。

- [ ] LR-02：验收模型提供器 Registry 定义、独立 finish 与真实应用发现、重复标记、类型不匹配、模型更新钩子、并发改邮箱、只更新令牌及连接配置。

- [ ] LR-02：通过真实应用启动核对认证页面多处冲突、缺失 GET 及参数、扩展解析 Pages 与重置和验证链接。

- [ ] LR-02：验收失效会话与其他账号 Cookie 并存、无效 Cookie 删除、同请求签发或删除后改密、改密时令牌已轮换、具名守卫隔离。

- [ ] LR-02：集中验收签名格式、常规会话与 Sanctum 密钥轮换、记住登录、无效密钥、凭据版本撤销、跨密钥旧会话清理、重置令牌及访客跳转与普通 401 隔离。

- [ ] LR-02：验证 Auth::of 匹配会话、无状态请求守卫与缺会话错误；用非单例原生提供器覆盖请求内复用、失败重试和跨请求隔离。

- [ ] LR-02：集中验证纯原生用户的会话恢复、记住登录、测试身份、查无用户、旧密码写入冲突与 HTTP 错误传递；覆盖包装用户未验证邮箱拦截、重置令牌单次消费、复合 ID 和错误用户拒绝。

- [ ] LR-02：验证 testing_request_identity 与 validation_database_exclusion 的模型主键、自定义提供器和不同类型请求身份。

- [ ] LR-02：核对 RequestGuard 共享请求跨 await 和统一错误映射，运行 native_request_guard、native_user_provider 与 testing_request_identity。

- [ ] LR-02：验证 Auth::of 请求隔离、路由与 Axum 提取、Request 门面借用与替换。

- [ ] LR-02：集中验证 native_request_guard 中原生用户注入、替换、脱敏与请求隔离。

- [ ] LR-02：集中验证 typed_auth_configuration、derived_authenticatable、native_request_guard、authorization、broadcasting 和 test_response_auth 的类型化与通用标识读取。

- [ ] CM-00：验证配置替换后的取消确认、远端租约、送审与查单写回和清理回滚。

- [ ] CM-00：三库验证查单中途替换任务后的事务回滚、迟到查单和签名回调诊断隔离。

- [ ] WH-00：三库按实际 jobs 记录复算领取摘要，验证同载荷重复投递、跨队列及迟到失败隔离。

- [ ] LR-02：验证 testing_request_builder 的来源设置顺序、跨协议地址及重定向回退。

- [ ] LR-01：集中验证日志嵌套栈路径切换、独立通道与保留句柄、tracing 过滤刷新。

- [ ] LR-01：集中验证 command_span 上下文恢复、嵌套命令隔离和常驻命令不建跨度。

- [ ] LR-01：集中运行 console_artisan_signals 的断管消费者，核对退出码、独立 stderr 和主动处理。

- [ ] LR-01：验证嵌套子命令多层 -v、跨层 -q 冲突、命令输入修改与分隔符后的参数。

- [ ] LR-01/04：在 Unix 子进程验证并发订阅、取消、最后订阅结束后的默认行为，以及 Worker 和 Horizon 关停。

- [ ] LR-01：验收 trap 数组与切片、重复编号、不可捕获信号、嵌套作用域和进程发信号。

- [ ] LR-01：集中验证脚本信号、关停句柄、Unix SIGTERM 与 Windows Ctrl+C。

- [ ] LR-01：集中验证 prelude:progress、终端动画、静默、取消及异步失败传播。

- [ ] LR-01：验证固定列表格、多行中文、终端换行、静默模式、错误列数编译失败及旧动态表格消费者。

- [ ] LR-01：验证普通行与标记行、单次错误交付、断管后的独立 stderr 和旧 line_with 消费者。

- [ ] LR-01：验收 Artisan 标记嵌套、转义、控制字符、静默输出、终端颜色降级和断管错误传播。

- [ ] LR-01：验证 Console 状态消息分流、多行标记、NO_COLOR、静默模式及旧样式调用。

- [ ] LR-01：验证参数错误退出码、命令结束事件、静默帮助和跨命令位置选项冲突，核对存量断言。

- [ ] LR-01：验证 Console 捕获、终端和重定向输入，检查 -v 至 -vvv 诊断流及跨命令位置的参数累加。

- [ ] LR-01：验证 PromptError 各分支、真实终端取消、密码校验脱敏及 Artisan 退出码。

- [ ] LR-01：验证 -q、-qn、--no-interaction 的问题记录、默认值和脚本剩余应答。

- [ ] LR-01：验证文本、密码、确认的默认值、隐藏输入、必填与自定义校验，覆盖终端、非交互和命令测试脚本。

- [ ] LR-01：验证类型化单选、多选、筛选、非交互默认值、验证失败、AI 连接选择与旧 JSON 入口。

- [ ] LR-01：验证 Artisan 命令发现、退出码边界、标准流诊断与网关命令断言。

- [ ] LR-04：验证 Redis 自定义连接器嵌套解析、跨线程循环、失败后重试和替换配置时旧结果隔离。

- [ ] LR-04：验证 Redis 类型化连接名与骨架保留字段隔离、空白 URL 和集群节点错误按名称返回。

- [ ] LR-04：验证 Redis 命令、管道、重试和错误码日志的条数及脱敏，复测 OpenTelemetry 开关。

- [ ] LR-04：验证单机 Redis 空闲探活、READONLY 换主、断线读恢复、超时及写入回执丢失不重放，覆盖管道和事务。

- [ ] LR-04：回归 RedisManager 类型化解析、连接替换、清除与移除，覆盖缓存、队列、Horizon 和集群消费者。

- [ ] LR-04：验证 HTTP 客户端缓冲、流、文件、Fake 快照和原始头值，回归邮件、AI、网关、Scout、Telescope、OIDC 和 Socialite。

- [ ] LR-04：验证 native_invalid_requests_preserve_first_cause_and_classify_stray_requests 及旧构造器错误分支。

- [ ] LR-04：运行 native_connection_errors_keep_only_the_safe_address_and_timeout_flag，核对流式中断、Webhook 与搜索重试。

- [ ] LR-04：运行 native_status_error_limits_the_preview_and_preserves_the_response，验证状态错误迁移及受影响扩展。

- [ ] LR-04：运行 native_decode_errors_keep_status_and_source_without_exposing_secrets，核对翻译扩展和观测错误分类。

- [ ] LR-04：验证模拟回调接收完整请求、录制副本脱敏及放行的真实流可独立消费。

- [ ] LR-04：验证 native_fake_restores_outer_sequence_and_records_uploads、显式放行、跨应用隔离和扩展中间件类型迁移。

- [ ] LR-04：验证 Client 应用替换、钩子次数、克隆连接复用、请求配置隔离及供应商禁止重定向。

- [ ] LR-04：实测 native_upload_replays_files_and_reuses_the_configured_transport，补完全模拟请求和重定向策略覆盖。

- [ ] LR-04：继续核对原生 HTTP 文件重放、multipart 和传输配置；验收 PendingRequest 与 RequestBuilder 的扩展消费路径。

- [ ] LR-04：验证 HTTP 最终地址在重定向、模拟、错误和事件脱敏路径中的行为。

- [ ] LR-04：实测流式 HTTP 客户端的 SSE 分块、断流、空闲超时及累计字节限制。

- [ ] LR-04：验证 HTTP 总时限、Retry-After 日期和秒数、指数退避及模拟与真实网络行为。

- [ ] LR-04：验证未跟随的重定向、HTTP 拒绝分类及 Slack Worker 重试，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：验证 Placement 路由优先级及邮件、短信、通知提交和回滚行为，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：核对 queue:work 文本和 JSON 的主动释放、异常重试和取消批次跳过状态，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：验证损坏载荷不重试、临时查询错误可重试、必需模型缺失时链回调仅执行一次（同步、普通及隔离 Worker）。

- [ ] LR-04：验证冻结时钟下的队列延迟、限流与锁冲突释放，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：实测冻结时钟下的派发、Worker 重试、限流和回拨，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：核验 RunsJobs 记录与 Worker 实际派发隔离，覆盖释放、失败和成功，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-02：实测下载重复参数回退、失败诊断和 PHP 断言隔离，见 [HTTP 测试账本](audits/00-02/lr-02-http-testing.md)。

- [ ] LR-03：实测 model::Unique 的跨入口共享历史、重置、耗尽和用户工厂生成，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 Faker::seed 的应用隔离、实例 reseed 与默认种子优先级，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 Faker 唯一文本编号、共享历史和有限重试，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 Faker 默认文本、唯一值、种子重放和命名格式，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：三库实测声明式 Model::upsert 异形行默认值、跨段回滚，模型查询 upsert_values 时间戳优先级、唯一 ID 和原 upsert 关系转发，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证自定义 IntoRows 的插入、冲突更新、空批次和旧 Record 调用推断，核对模型时间戳，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验收带别名及前缀的插入、冲突更新和聚合表达式；核定 truncate 的别名限制，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：三库实测 insert_using 来源绑定及目标列限制、事务内复用 upsert、跨库与模型查询，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 update_or_insert 在读写分离、空赋值、多行匹配与事务中的行为，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测插入主键、事务回滚、三库命名列及聊天 HTTP 写入，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测三库 IntoRows 插入、冲突忽略、列重排及旧 Record 消费者，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测借用写入、列运算、JSON 路径顺序与事务回滚后延迟删除拒绝，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 Eloquent 类型化聚合及模型去重计数、空集、作用域、MySQL 重名列，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测联合查询聚合跨分支别名、联结重名、排序与分页，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测类型化聚合、分页别名、事务与三库数值解码，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测事务内分块、分页、类型化读取会话与失效边界，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证存在性检查后复用查询、排序参数保留、事务可见性及模型作用域，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测手动事务异步作用域、回滚丢弃、关闭后拒绝登记及迁移、队列与事件消费者，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 Connection::transaction、transaction_boxed、SQLite schema:dump 和活动日志消费者，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验收开启事务并发失败、异驱动错误隔离、保存点重试边界和提交后错误，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 SQL 字面量的三库往返、输入拒绝与 Schema 二进制默认值，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测连接 close、disconnect、管理器 shutdown 的边界及配置快照和写库版本，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证普通游标首次响应前后失败、事务中途失败和 PostgreSQL 跨批取行错误定位，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验收类型化诊断、执行失败与绑定隐藏，包括 SQL Server 的连接和事务。见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证事务控制语句的 QueryInfo 通知、两级查询监听、事务前置钩子和事件消费者，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测终端命令、HTTP 与伴随服务退出顺序、无数据库解析及借出连接超时，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测具名连接作用域、播种、并行测试库和 Fortify、Passport 消费者，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 purge 对在途事务、旧句柄、读写路由及连接池释放的影响，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测连接配置副本、各驱动设置往返与迁移器读取，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测数据库管理器关闭、取消等待、旧连接归还及驱动组合，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测连接注册表并发替换、跨驱动事务、角色缓存和测试库隔离，继续实现 shutdown，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：继续处理运行时连接配置替换、移除和 shutdown，验证按需连接隔离与旧句柄，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 boolean 直接百分比、可选参数和共享唯一值历史，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 UUID 版本、文件名、应用时间及种子重放，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证模型工厂显式设种、缓存命中时默认种子与去重历史，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证唯一整数跨类型去重、范围耗尽、定长编码与重置，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 Faker 数值范围、种子重放和 HTTP 消费，继续核对唯一值生成，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测多方言非阻塞锁、双事务竞争及联合结果拒绝加锁，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：核定 to_sql 返回类型迁移，实测 SQL 预览、绑定顺序及多对多约束匹配，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测动态排序、模型可空列及非法方向 HTTP 400，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测模块级联合查询去重、模型作用域、空输入延迟报错，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测模块级异步事务、方言、具名连接、并发重试与提交回调，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：三库实测借用保存点、父层回滚和丢弃后继续查询，补验默认连接、回调和开始钩子拒绝路径，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测精确小数聚合转整数、派生类型解码与拒绝路径，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证显式、包装、集合和派生 JSON 参数的 Debug 脱敏及类型化查询错误来源，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 JSON 编码失败时模型整数列表、字符串主键与调试输出，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测显式 JSON 参数、无效键写入失败及事务后续可用性，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 PostgreSQL 双驱动无限日期、时间戳、24 点、合法微秒及 NULL，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 MySQL 和 MariaDB 全零日期、午夜、负时长、跨天时长及微秒，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 SQLite 双驱动 Jiff 负秒、儒略日、偏移跨日及无效日期，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 SQLite 原生与 SQLx 时间戳跨日、精度截断和类型化读回，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：验证 PostgreSQL 原生与 SQLx 向量 OID、NULL、缓存开关、游标及搜索路径切换，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-03：实测 MariaDB 原生及 SQLx 向量绑定、空值、非有限分量与 SQLite、MySQL 拒绝路径，见 [查询账本](audits/02-04/README.md)。

- [ ] LR-04：独立自定义驱动验证枚举分页、取消、错误传播、递归与默认回退，见 [存储账本](audits/06-04/lr-04-storage.md)。

- [ ] LR-04：验证签名上传下载保留字面量 %2F、百分号、井号及平台支持的问号，覆盖 mount 和 serve，见 [存储账本](audits/06-04/lr-04-storage.md)。

- [ ] LR-04：实测自定义盘长短流、回填失败、跨盘移动保留源文件及 HTTP Range 短流，见 [存储账本](audits/06-04/lr-04-storage.md)。

- [ ] LR-02：实测原生下载、文件和存储响应的 ASCII 与 UTF-8 文件名、控制字符及显式头覆盖，见 [HTTP 账本](audits/00-02/lr-02-http-testing.md)。

- [ ] CM-00：三库真实 Worker 核对签名回调确认与查单写回竞争、二次延期、取消及重号，见 [内容审核账本](audits/content-moderation/README.md)。

- [ ] CM-00 / WH-00：三库验证 Hive 登记后到写入前过期、重试刚好到期及有效提示提前查单，见 [内容审核账本](audits/content-moderation/README.md)。

- [ ] WH-00：三库 Worker 验证未登记和核对异常期间过期、任务替换及迟到失败，见 [接收账本](audits/webhooks/receiver.md)。

- [ ] LR-04：实测恢复令牌换主竞争、排序规则冲突及等待编号 0，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测 Manager 独立构造、Artisan 与 HTTP 共享存储、并发首次解析及失败重试，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测工作流同秒租约竞争、续租与恢复、零租期和溢出，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测工作流驱动缺失、混合大小写覆盖、并发解析与运行时参数隔离，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测工作流顶层数据库存储、签名恢复路由、冻结时钟及公开与隐藏上下文恢复，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：核对恢复扫描后改期、重试任务晚到、通知与过期租约即时恢复，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测三库同秒改期相差 1 纳秒的领取与恢复边界、步骤重放及表结构，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：三库及内存实测旧定时任务晚到、改期竞争与新排期领取，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测延迟启动和睡眠的提前投递、改期、取消及到期后推进，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测工作流已记录失败时的 Worker 输出、失败表、报告次数、链与批次及存储异常重试，见 [工作流账本](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测 TooManyAttempts 的普通及隔离释放时间、异常次数、retry_for 期限和显式失败回调，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：核对异常重试告警、最终失败报告次数、主动释放及 Artisan JSON 和 New Relic 分类，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：核对普通及隔离 Worker 跳过被替代任务、模型缺失的两种策略、链后继与观测状态，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：实测显式删除的 Worker 结果、Artisan JSON、New Relic、任务链、批次与延迟回调，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] LR-04：实测隔离进程及失败回调的队列记录 ID 一致性和同步任务空值，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。

- [ ] WH-00：三库核对重复投递失败、失去租约的旧尝试、持有者超时和恢复收尾，见 [接收账本](audits/webhooks/receiver.md)。

- [ ] WH-00：三库实测提示在登记核对期间过期、终态并发保护和正常查单，见 [接收账本](audits/webhooks/receiver.md)。

- [ ] LR-02：实测 InputValue::get、at、array、object 字面键、嵌套上传、精确数字及提交快照，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] LR-02：实测直接声明与别名集合中非法键和越界值并存、可空成员、大映射尾部错误及自定义键回退，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] LR-02：实测 JSON 与表单多个非法映射键、嵌套路径、选择性验证和诊断预算，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] LR-02：通过真实请求核对整数映射键、布尔别名冲突、时间键投影及错误路径，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] LR-02：实测候选规则跨时区等值、浮点溢出、包装 JSON 与枚举回退，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] LR-02：实测乱序稀疏列表的嵌套错误路径与诊断预算，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] LR-02：HTTP 验证多错误袋顺序、显式表单免读正文、408/413 无部分闪存，见 [验证账本](audits/00-02/lr-02-validation.md)。

- [ ] WH-00：三库验证提示查询脱敏、范围隔离、宽限与收尾前后状态，见 [接收账本](audits/webhooks/receiver.md)。

- [ ] WH-00：验证过期提示恢复命令的范围、宽限、幂等及并发清理，见 [接收账本](audits/webhooks/receiver.md)。

- [ ] CM-00：验证 Hive 提示与查单写回并发、重号和过期拒绝、失败退避不变，见 [内容审核账本](audits/content-moderation/README.md)。

- [ ] Webhook：实测快照克隆、原始字节验签、multipart 附件回放、408/413 和内容审核回调，见 [接收账本](audits/webhooks/receiver.md)。

- [ ] LR-02/05：HTTP 验证广播授权 200 字节连接 ID 边界、400/403/408、回调顺序及会话闪存，见 [06-04](audits/06-04/README.md)。

- [ ] LR-04/05：实测 Reverb 100/101 频道、分批签名、重定向拒绝与队列重试，见 [06-04](audits/06-04/README.md)。

- [ ] LR-04/05：验收类型化广播配置、Reverb 端点与超时、代理路径、私有及在线频道授权签名，见 [06-04](audits/06-04/README.md)。

- [ ] LR-01/04：实测 Inertia 派生事件频道、别名、失败传播及 Reverb 局部刷新，见 [06-04](audits/06-04/README.md)。

- [ ] LR-04：验收进程 run/start 大输出、quietly 回调、超时部分结果和工厂重复读取，见 [06-04](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测原生进程退出后继承管道、后台任务存活、取消与超时清理、输出回调和流，见 [06-04](audits/06-04/lr-04-workflows.md)。

- [ ] LR-04：实测调度完整命令及别名、缩写拒绝、自定义 schedule: 命令与不同秒级频率锁隔离，见 [06-05](audits/06-05/README.md)。

- [ ] LR-04：实测调度类型化事件顺序、锁异常、监听器失败隔离和后台完成路径，见 [06-05](audits/06-05/README.md)。

- [ ] LR-04：通过 Artisan 核对任务组环境继承、双运行器选举与旧入口共锁，见 [06-05](audits/06-05/README.md)。

- [ ] LR-03：实测混合搜索排名窗口、SQL 次数、空页和自定义分页参数，见 [02-04](audits/02-04/README.md)。

- [ ] LR-05：验证 Socialite 提供商借用列表的三库 IN 查询及空列表，见 [02-04](audits/02-04/README.md)。

- [ ] LR-05：验收 Pennant 并发首次解析时损坏 JSON、类型变更、有效值优先及旧门面错误，见 [02-04](audits/02-04/README.md)。

- [ ] LR-05：验证未订阅连接、多频道去重、最后退订、Redis 确认时机和成员查询错误体，见 [06-04](audits/06-04/README.md)。

- [ ] LR-05：实测 Reverb 发布接口 400、422、批量错误索引和失败时零投递，见 [06-04](audits/06-04/README.md)。

- [ ] LR-05：实测签名时效边界、成员多连接断开、跨应用隔离和 Redis 两节点清理，见 [06-04](audits/06-04/README.md)。

- [ ] LR-05：实测 Reverb 二进制与文本混合限流、握手重发、控制帧心跳及 4201 断开清理，见 [06-04](audits/06-04/README.md)。

- [ ] LR-05：验收 Reverb 来源匹配、重复订阅与退订、Redis 在线频道、限流窗口和终止选项，见 [06-04](audits/06-04/README.md)。

- [ ] LR-05：验收 Reverb 直接 TLS 两种启动模式、独立与合并 PEM、错误密钥、慢握手、HTTPS 发布与 WSS 订阅、配置发布和默认关闭组合，见 [06-04](audits/06-04/README.md)。

- [ ] LR-04：验证广播任务注册、匿名和类型化任务显示名、重试退避及 Reverb 拒绝响应，见 [06-04](audits/06-04/README.md)。

- [ ] LR-04：验收事件监听器失败后捕获并提交、广播顺序、嵌套事务回滚及队列监听器，见 [06-04](audits/06-04/README.md)。

- [ ] LR-04：验证读穿盘回填失败报告、暂存清理、范围请求及元数据和流大小限制，见 [03-01](audits/03-01/README.md)。

- [ ] LR-04：验收跨应用同名挂载、旧磁盘句柄、并发解析、延迟等待及实际签名上传下载，见 [03-01](audits/03-01/README.md)。

- [ ] LR-04：集中验收独立存储管理器、读穿盘复制与移动的目标保护和故障路径，见 [03-01](audits/03-01/README.md)。

LR-04：验证通知队列任务显示名、事务内目标与加密错误、短信退避和 Worker 失败记录，见 06-06。

LR-04：集中验收类型化邮件记录、嵌套守卫、事务提交与回滚、队列配置错误和延迟附件，见 06-06。

集中列出已发现的未完成事项及条件性后续；已完成范围和验收边界见[当前交接](current.md)及对应主题记录。本页不是全框架审计已经结束的声明，接手时仍须按最新源码和逐项账本核对。

已完成事项及详细验收入口见[待办归档](audits/completed-todo.md)，原计划见[开发计划归档](plans/archive/README.md)。

2026-12-02 起，接续任务优先按 Laravel Rust 核对应用骨架、框架接口和可观察行为，并以 Laravel PHP 补充 Rust 上游未覆盖或未定义的部分。历史验收以各批次记录当时的来源为准。 [上游参考](conventions.md#上游参考)

## Laravel Rust 对齐开发与接续

- [ ] LR-04：通过真实 HTTP 路由验收 mail::render 的语言、HTML、纯文本、空正文、无收件人、无效字段和不触发传输；回归发送拒绝缺失收件人。
- [ ] LR-04：验证手写 Mailable 仅 build、单次构建、派生宏主题与视图、地址集合、附件、HTTP 预览、断言及原分段生成模板。
- [ ] LR-04：实际运行 make:notification 两种模板，编译生成代码，覆盖 User 邮箱为空、即时发送、入队、旧门面及已发布模板覆盖。
- [ ] LR-04：实测类型化通知替身嵌套、跨应用隔离、独立通知宏、邮件短信与 Slack 多接收人、重复渠道、整批地址校验、无效队列、延迟和回滚。
- [ ] LR-04：接续类型化通知派发入口，验收独立渠道宏、加密队列、Slack 路由转换、凭据脱敏、工作区令牌覆盖和缺失路由跳过。
- [ ] LR-04：验收 Slack 类型化按钮、菜单、Markdown 转义、签名和时间窗口、非法表单、动作解码、依赖注入、加密队列与交互回复。
- [ ] LR-04：验证 Slack OAuth 安装链接编码、回调 state、表单、令牌脱敏、拒绝与缺字段；实际安装需授权工作区。
- [ ] LR-04：验证 Slack 配置加载、调试脱敏、无效配置及 Bot/Webhook 超时。
- [ ] LR-04：通过 Worker 验证 Slack Bot 和 Webhook 的临时错误、永久拒绝、脱敏、令牌优先级及显式重试覆盖。
- [ ] LR-04：真实 Worker 验证邮件和通知邮件的永久拒绝、408/409/429、5xx、附件超限、失败记录及通知重试配置覆盖。
- [ ] LR-04：交错声明 URL、内嵌图和同名文件，核对预览、解密、Worker、自定义传输、Resend 数组和 MIME 分组内顺序。
- [ ] LR-04：验证统一附件入口、预览、解密、重复内容 ID、路径内嵌、Resend URL 内嵌、自定义传输的混合附件顺序及旧门面。
- [ ] LR-04：验证无收件人预览 MIME 的头、附件、空正文及发送拒绝；回归密送和多 Reply-To。
- [ ] LR-04：核对 Resend 附件 path 与 content 互斥、切换 SMTP 后的完整 MIME、重试 Message-ID、显式 ID 和自定义传输。
- [ ] LR-04：迁移附件 HTTP 夹具，验证 HTTPS、凭据、重定向、上传、相对路径、混合来源及 25 MiB 边界；核对 Resend 远端下载。
- [ ] LR-04：验证邮件与通知邮件真实入队、密文篡改、密钥轮换、事务回滚、模板变化、附件读取和重试 ID。
- [ ] LR-04：验收 SentMessage 与 DeliveredMessage 的返回契约、邮件头、无 ID 回执及 Telescope 观测。

- [ ] LR-04：验证 Email 国际化地址匹配、Worker 重试幂等键稳定、独立投递 ID 隔离及供应商回执读取。

- [ ] LR-04：验收标签、传输选项排队回放、Resend 模板冲突和故障切换、SES 标签、Message::view 请求隔离、纯文本生成、显式覆盖、Email 传输迁移及附件。

- [ ] LR-04：后台邮件验收覆盖模板失败、无收件人、事务回滚、替身、异步附件错误及关停等待。

- [ ] LR-04：验收邮件按值发送、未等待、事件取消、排队提交与回滚、批量收件人、认证用户、显式邮件器优先级、Worker 回放及密送隔离。

- [ ] LR-04：验证 Mail 整体配置、默认发件人、Jinja mail_logo、队列路由及 MIME/API 国际化地址一致性。

- [ ] LR-04：验证邮件工厂借用参数、JSON 配置、内置驱动替换、Resend 超时、SES v2、并发失败与 Worker 初始化，见 [邮件器迁移](audits/06-06/README.md#lr-04-类型化邮件器工厂)。

- [ ] LR-01/04：验证驱动工厂与异步服务的直接及并发循环、同轮成功与失败共享、重试、全部等待者取消及运行时终止后的恢复。

- [ ] LR-04：验证同驱动多连接的参数隔离、内置连接替换、类型错误、缓存重载和独立 Worker 重建，见 [类型化队列连接迁移](audits/06-04/lr-04-queue-dispatch.md#类型化队列连接迁移)。

- [ ] LR-04：验收工作流自定义存储的进程参数、JSON 缓存、独立 Worker 及具名实例隔离，见 [存储参数迁移](audits/06-04/lr-04-workflows.md#自定义存储参数迁移)。

- [ ] LR-03：完整 Search 注册覆盖、初始化后拒绝替换、驱动工厂的原类型借用、类型错误、应用隔离与 JSON 配置缓存迁移待实际消费者验证，见 [迁移记录](audits/02-04/README.md#lr-03-搜索驱动参数迁移)。

- [ ] LR-03/04：集中验收通用任务及搜索同步在无效 UUID、等价 UUID 表示、有效替代、缓存故障与派发回滚时的 Worker 行为。

v0.3.0 差异优先。CSRF 403、默认后备路由、API JSON 404／405、正文读取超时、会话 ID 轮换、同源回跳和密码重置邮箱查找已通过 WSL2 定向验收，最终平台纳入 REL-V01。按 HTTP 方法匹配路径已通过 WSL2 定向验收。JSON 输入中间件已通过 WSL2 定向验收。可信代理通配配置已通过 WSL2 定向验收。HTTP 连接空闲超时已通过 WSL2 定向验收。根应用模块级迁移声明已通过三库 Artisan 及增量编译验收。Webhook 服务端和内容审核的模块级迁移已通过三库 Artisan、源码发布及重新编译覆盖验收。数据库默认读写路由和模型创查已通过 WSL2 定向验收，提交 `41ba0be05` 已推送至 `origin/master`。分页链接和模型别名游标已通过三库定向验收，提交 `1f4ec6630` 已推送至 `origin/master`。统一 `Query`、`QueryResult` 和 `ResultSet` 已通过三库定向验收，提交 `248cd6bfb` 已推送至 `origin/master`。统一数据库行已通过三库定向验收，提交 `00e65f572` 已推送至 `origin/master`。SQLite 连接配置已通过 WSL2 定向验收，提交 `6de0d8fb1` 已推送至 `origin/master`。PostgreSQL 迁移清理已通过真实 Artisan 定向验收，提交 `f8fe37aea` 已推送至 `origin/master`。SQLite 定点小数读取已通过三库定向验收，提交 `8a95d48ba` 已推送至 `origin/master`。PostgreSQL 原生枚举已通过实际查询、独立 Artisan 及三库回归，托管 SQL 的普通字符串和原生域待驱动迁移复核。PostgreSQL 无名预备语句已通过真实 PgBouncer、TLS、查询构建器和独立 Artisan 验收。数据库队列的复合索引与 PostgreSQL 单语句领取已通过三库 HTTP、迁移及独立 Artisan 验收。接续原生连接契约和驱动迁移。数据库已登记公开接口和消费者，继续推进统一执行类型及驱动，并复核 Webhook 验收夹具的模型批量清理独立连接约束，随后核对队列、工作流和模板。LR-06 补入 Upgrading。 [逐提交账本](audits/laravel-rust-v030-delta.md) · [数据库接口迁移影响](audits/laravel-rust-v030-delta.md#数据库接口迁移影响)

本轮按[对齐开发方案](plans/laravel-rust-alignment.md)实施。macOS 用于当前开发及本机验收，Linux 64 位用于生产验收，Windows 原生实测放到发布阶段。各批登记实际 SHA、承接范围和平台，已有专项沿各自范围推进。

主线按 LR-01 至 LR-06 排序。各批依赖以受影响的公开契约或实际消费者为单位，依赖已稳定的工作可以并行。专项优先处理会阻塞其他功能的接缝，其余继续沿各自账本推进。每项关闭时登记 OpenRust 与固定上游 SHA、公开入口、差异裁决、实测命令、平台、feature、结果和剩余条件。按[验收清单](conventions.md#验收清单)运行适用检查并单独本地提交。

### 1. LR-01 骨架、容器与运行入口

应用骨架检出及本地文件忽略已通过 Windows Git 实测和三语贡献指南验收。 [骨架 Git 验收](audits/laravel-rust-v030-delta.md#骨架检出与本地文件忽略)

根应用用户的 Rust 主键已对齐为 `u64`。三库通过实际读取和邮件验证持久化验收，默认与可选功能组合通过应用回归。 [用户主键验收](audits/laravel-rust-v030-delta.md#应用骨架用户主键)

应用迁移的 `&Connection` 入口及根用户迁移的 `&mut Transaction` 回调均通过三库 Artisan，事务迁移生成器已通过实际编译和 SQLite Artisan。Webhook 服务端与内容审核事务迁移已通过三库、资源发布和重编。 [连接迁移验收](audits/laravel-rust-v030-delta.md#迁移的-connection-入口) · [事务迁移验收](audits/laravel-rust-v030-delta.md#迁移的-transaction-回调) · [迁移生成验收](audits/laravel-rust-v030-delta.md#生成-transaction-迁移) · [扩展迁移验收](audits/laravel-rust-v030-delta.md#webhook-服务端和内容审核的-transaction-迁移)

Webhook 客户端九份事务迁移已通过三库、独立迁移入口、资源发布重编及接收 HTTP／Worker 验收。 [客户端迁移验收](audits/laravel-rust-v030-delta.md#webhook-客户端的-transaction-迁移)

Webhook 完整路由套件已在三库复验，每库覆盖 148 个真实 HTTP 请求和 89 个独立 Artisan Worker。 [完整路由验收](audits/laravel-rust-v030-delta.md#webhook-路由和附件验收夹具)

各检出的 Cargo 构建目录及守卫的中间产物锁、最终产物锁已通过 Windows 和 WSL2 实测。 [构建目录验收](audits/laravel-rust-v030-delta.md#分检出的-cargo-构建目录)

三语安装指南已覆盖本地 PostgreSQL 的配置、启动和迁移，Docker Compose 与实际应用已在 WSL2 验收。 [本地 PostgreSQL 安装验收](audits/laravel-rust-v030-delta.md#本地-postgresql-安装)

P0、P1、P2 的定向验收已归档。[LR-01 验收入口](audits/completed-todo.md#lr-01-macos-骨架容器与运行入口)

`npm run dev` 的 HTTP、Worker、Vite 三进程启动及迁移和 Schema 变更重启已通过 WSL2。Artisan 已按应用脚本独立启动 Vite。原生 macOS 与 Windows 纳入平台验收。 [开发进程验收](audits/laravel-rust-v030-delta.md#开发进程与迁移监听)

可选频道安装器的 `example-channel`、Channels 私有和在线频道无参、Params、Inject、Section、Request、Json、Session、Authenticated、Auth、Query、Bound、EmailVerification、Inertia、自定义请求部件与正文抽取、16 参数组合及 Result 返回已通过 HTTP、Artisan、Reverb 和三语验收，via 连接选择、频道类型隔离、注册模式校验及 Channels 直接注册自定义 HTTP 授权路由、默认类型化 POST 与 CSRF、授权响应缓存控制已通过 HTTP 和注册回归，其他请求抽取及最终组合继续核对。

嵌入式 Schema 的编译、装配和加载契约已通过三库独立产物及最新源码复验，最终组合归入 REL-V01。 [嵌入 Schema 验收](audits/02-06/README.md#编译嵌入数据库-schema)

Inertia 中间件公开签名和原生 Html 根视图、默认 Web/API 中间件组 append/prepend/remove/replace 及配置期 contains/names 已通过 HTTP，已实测 React/Vite 骨架、Inertia 首页选择、Blade 默认路径、Web 404 错误页及共享应用名称和会话状态。WSL2 已实测开发 SSR、CSS 热更新、生产 SSR 和渲染进程失联回退。原生 macOS 与发布组合继续核对。 [根视图验收](audits/00-02/lr-02-http-testing.md#inertia-根-blade-请求作用域)

Inertia 欢迎卡片、版本、本地化文档和部署入口已通过真实 HTTP、四种语言的浏览器布局、SSR 回退和三语文档检查。 [欢迎页验收](audits/laravel-rust-v030-delta.md#inertia-欢迎页)

LR-01 的 Registrar 聚合发现已通过 HTTP、Artisan 和三语验收。显式 Artisan 与现有 `Application::scope(Future)` 继续可用，其他 Registrar 访问器随对应领域核对。后续主线按计划推进，Linux 64 位生产验收与 Windows 发布验收归 REL-V01。 [聚合发现验收](audits/laravel-rust-v030-delta.md#聚合-registrar-发现)

LR-01 的 `Application::scope` 已支持惰性启动和异步闭包，现有 Future 调用继续可用。并发首次启动、处理器路由链接、Registrar 服务和失败门禁通过实际应用与三语验收。 [应用作用域验收](audits/06-04/lr-04-workflows.md#application-作用域的惰性启动)

LR-01 的 `Application::into_router()` 已通过自建 Axum 监听器、并发启动、启动失败响应、默认骨架及三语验收。已配置的探活在启动失败时返回 503，经真实 TCP 验收。最终平台组合归 REL-V01。 [Axum 承载验收](audits/00-02/lr-01-macos-skeleton.md#通过-axum-承载应用)

- [x] **应用加密器**。`Application::encrypter()` 的启动前访问、错误类型、配置缓存、测试密钥及 Provider 行为已通过定向验收。最终平台组合归 REL-V01。 [启动前访问验收](audits/00-02/lr-01-macos-skeleton.md#启动前访问应用加密器) · [加密密钥配置错误](audits/00-02/lr-01-macos-skeleton.md#加密密钥配置错误)

LR-01 的 `Application::providers().names()` 和 Builder 闭包注册已通过包发现、延迟 Provider、HTTP、Artisan 和三语验收。闭包入口采用 `with_providers_config`。Inertia 条件编译冲突已通过默认和启用组合的定向复验，最终平台组合待验。 [Provider 清单验收](audits/06-04/lr-04-workflows.md#应用-provider-清单) · [Builder 注册验收](audits/06-04/lr-04-workflows.md#builder-闭包注册-provider) · [Inertia 骨架静态检查](audits/00-02/lr-01-macos-skeleton.md#inertia-骨架静态检查)

测试 Prelude 的 `MakesConsoleRequests` 支持实际 Artisan 调用、交互提示与信号脚本，`InteractsWithDatabase` 提供应用级数据库断言。 [Artisan 交互测试](audits/00-02/lr-01-macos-skeleton.md#artisan-交互测试) · [数据库断言验收](audits/00-02/lr-01-macos-skeleton.md#测试-prelude-的数据库断言)

- [ ] **Prelude**。原生 `data!`、`View::with_data` 已通过 HTTP 及三语验收，ModelList 和 Job 导入专项通过 SQLite 与同步任务验收。任意 Serialize 的整组视图数据、data 宏混合输入及渲染期错误通过 HTTP，固定上游双参数视图函数已迁移并通过框架消费者。DatabaseRules 导入及构造器迁移已通过 HTTP，其他剩余契约继续核对。Unique::ignore 单参数及数据库规则公开类型已通过 HTTP 验收。数据库验证 filter 接收 IntoCondition，已通过 HTTP。 [Prelude 验收](audits/00-02/lr-01-macos-skeleton.md#lr-01-prelude-原生视图数据) [验证验收](audits/00-02/lr-02-validation.md#类型化模型列的数据库规则)

### 2. LR-02 HTTP、认证、验证与测试

- [ ] Throttle 与连续限流：验证应用时钟、长周期额度、并发冲突、多周期回退、访客与用户分桶及响应头。[缓存账本](audits/06-04/lr-04-cache-native.md)

- [ ] CacheHeaders：验证日历跨度、负时长、条件请求快照、普通及 Inertia 响应 304。[路由账本](audits/00-02/lr-02-routing.md)

- [ ] 输入转换：验证 TrimStrings::except、追加例外、Unicode 空白与 NUL、默认密码字段和按需解析。[路由账本](audits/00-02/lr-02-routing.md)

- [ ] 请求来源：验证 IPv6、主机字符、端口边界和可信代理处理。[路由账本](audits/00-02/lr-02-routing.md)

- [ ] 认证请求提取：验证守卫、邮箱验证、密码重置的 AxumParts 入口及请求隔离。[认证账本](audits/00-02/lr-02-authentication.md)
- [ ] 类型化密码重置：分别验证骨架 Eloquent 和自定义提供器下 Passwords<U> 路由注入、并发单次消费、回读哈希、旧指纹回收、新登录与多守卫保留和 ResetPasswordEmail 实际投递。[认证账本](audits/00-02/lr-02-authentication.md)

- [ ] auth::user_id：待验证混合守卫、动态主键列、访客和三库唯一性排除。[认证账本](audits/00-02/lr-02-authentication.md)

- [ ] 类型化邮箱验证：待验证 auth::id_string 的序列化、重复签名拒绝且无写入、签名链接及刷新后身份一致性。[认证账本](audits/00-02/lr-02-authentication.md)

- [ ] 工作流恢复链接：待 HTTP 验证默认和自定义入口、表单编码、原点规范化、全局忽略配置冲突、重复参数及失败后令牌可用性。[路由账本](audits/00-02/lr-02-routing.md)

- [ ] 处理器签名重定向：待验证签名重复、到期时钟及相对地址。[测试响应账本](audits/00-02/lr-02-http-testing.md)

- [ ] Webhook 提示任务：待验证 Worker 终态失败、超时及重复失败回调的状态保护。[接收账本](audits/webhooks/receiver.md)

- [ ] Hive 提示结果：待三库验证排队后过期、重复关联、默认处理器和失败状态。[接收账本](audits/webhooks/receiver.md)

- [ ] 内容审核查单与通知并发：待三库 Worker 验证 --during-query 提前一次调度及重复通知隔离、有无 Retry-After 两种退避和取消。[审核账本](audits/content-moderation/README.md)

- [ ] Webhook 共享请求快照：待比对默认与自定义 HTTP 入口的原文、请求目标、414／431 无副作用和读取失败路径。[接收账本](audits/webhooks/receiver.md)

- [ ] 嵌套原始 JSON：待验证对象与数组顺序、成员类型及混合字段比较。[开发记录](audits/00-02/lr-02-validation.md)

- [ ] 跨字段比较：待验证金额与数字、普通文本、集合顺序及嵌套别名。[开发记录](audits/00-02/lr-02-validation.md)

- [ ] 类型化 confirmed 和 distinct：待验证金额精度与嵌套集合顺序、密码隐藏。[开发记录](audits/00-02/lr-02-validation.md)

- [ ] 集合成员比较：待验证严格字符串、原始 JSON、等值金额和自定义类型回退。[开发记录](audits/00-02/lr-02-validation.md)

- [ ] Decimal 条件与候选值比较：待验证 JSON 和表单输入及普通字符串对照。[开发记录](audits/00-02/lr-02-validation.md)

- [ ] 嵌套时间值和类型化条件比较：实现已写入，待集中验证 HTTP 正反路径。见[开发记录](audits/00-02/lr-02-validation.md)。

- [ ] 验证嵌套映射的 UUID、ULID、IP 等键的规范化、碰撞和原始错误路径，以及 NonZero 整数列表和映射值。 [开发记录](audits/00-02/lr-02-validation.md)

- [ ] 验证外层 Vec 和内层 IndexSet 的稀疏下标、重复成员投影与错误位置。 [开发记录](audits/00-02/lr-02-validation.md)

- [ ] 验证集合嵌套数组及映射的大小写转换、去重成员查找、原始映射键和稀疏表单错误下标。 [开发记录](audits/00-02/lr-02-validation.md)

- [ ] 路由缓存前后验证重定向模板中的静态双斜杠、省略可选段、通配符和完整绝对地址。 [开发记录](audits/00-02/lr-02-routing.md)

- [ ] 处理器通配符 URL 覆盖连续斜杠、尾斜杠、普通和签名链接及按名路由回归。 [开发记录](audits/00-02/lr-02-routing.md)

- [ ] 实测临时签名链接的 Moment、同名 expires 占位符、重复过期参数和到期拒绝。 [开发记录](audits/00-02/lr-02-routing.md)

- [ ] 验证处理器查询参数的空值、重复键、空格及加号编码，实际请求覆盖签名校验与篡改拒绝。 [开发记录](audits/00-02/lr-02-routing.md)

- [ ] 验证处理器 URL 的自定义标量多层引用、可选参数、声明式模型引用和手写模型字段选择，覆盖签名链接及重定向。 [开发记录](audits/00-02/lr-02-routing.md)

- [ ] 跨请求写后读取已接入默认数据库连接与会话，待集中验收。 [开发记录](audits/00-02/lr-02-http-testing.md#跨请求写后读取)

- [ ] 动态可信代理名单和非可信转发头清理已修改，待集中验收。 [开发记录](audits/00-02/lr-02-http-testing.md#动态可信代理)

- [ ] 可信主机字面名单与全局栈编辑已接入，待集中验收。 [开发记录](audits/00-02/lr-02-http-testing.md#可信主机名单)

- [ ] 全局 SecurityHeaders 及提前响应处理已修改，待集中验收。 [开发记录](audits/00-02/lr-02-http-testing.md#默认安全响应头)

- [ ] 逐次恢复限流与多周期 Throttle 已接入缓存 CAS，待集中验收并发重试、有效期和额度归还。 [开发记录](audits/00-02/lr-02-http-testing.md#逐次恢复限流)

- [ ] 请求身份已接入表单授权、当前密码、数字限流和数据库唯一性排除，待集中验收。 [开发记录](audits/00-02/lr-02-authentication.md#请求守卫与无类型身份)

- [ ] Rust 视图资源函数和开发重启通知已修改，待集中验收。 [开发记录](audits/00-02/lr-02-http-testing.md#开发服务重启通知)

- [ ] 开发优先：集合键规则、确认密码诊断、视图和重定向表单错误入口已修改，最后集中验收。 [开发记录](audits/00-02/lr-02-validation.md#集合键规则与确认诊断)

- [x] **Sanctum 单条撤销**。三库真实 HTTP、令牌清理及调度钩子回归通过。 [验收记录](audits/00-02/lr-02-authentication.md#sanctum-单条撤销)
- [x] **模型认证写入**。令牌轮换、显式改密、凭据竞争、自定义改密与验证钩子、邮箱验证的条件模型更新通过三库。生成应用默认 HTTP、安装、安装后消费者及回滚分批通过。 [验收记录](audits/00-02/lr-02-authentication.md#安装后模型消费者)

- [x] **异常来源链截断**。测试响应附带循环来源时仍报告原始断言失败。 [验收记录](audits/00-02/lr-02-http-testing.md#异常来源链截断)

- [x] **响应失败摘要**。状态、重定向、HTML 正文截取及多字节边界通过 HTTP 回归。 [验收记录](audits/00-02/lr-02-http-testing.md#响应失败摘要)

- [x] **具名表单失败诊断**。非重定向响应的非默认错误包和旧输入隔离已通过应用 HTTP 测试。 [验收记录](audits/00-02/lr-02-http-testing.md#具名表单失败诊断)

- [x] **测试响应的处理器路由断言签名**。处理器泛型调用、具名路由、签名与错误路径均已通过 HTTP、Artisan 和三语验收。 [路由断言验收](audits/00-02/lr-02-http-testing.md#处理器与具名路由断言的公开签名)

- [x] **测试响应的 Cookie 和下载断言签名**。原生断言接收 `&str`，可选参数调用已迁移至显式方法。状态和响应头可用于常量函数。实际 HTTP 与三语示例通过。 [响应断言签名验收](audits/00-02/lr-02-http-testing.md#cookie-和下载断言的公开签名)

- [x] **测试响应的视图数据签名**。`TestResponse::view_data(&str)` 与 `view_snapshot` 已通过实际 Blade、HTTP 与三语文档验收。 [视图数据签名验收](audits/00-02/lr-02-http-testing.md#testresponse-视图数据签名)

- [x] **应用实例的 GET 测试请求**。`Application` 可直接使用 `MakesHttpRequests::get` 的方法语法，服务键解析迁移到 `make_named`。实际 HTTP、Artisan、扩展及三语示例通过。 [GET 测试请求验收](audits/00-02/lr-02-http-testing.md#应用实例的-get-测试请求)

- [x] **原生 JSON 断言的公开类型**。`testing::AssertableJson` 的具名回调、对象字面键、嵌套范围及旧 PHP 风格断言的迁移已通过 HTTP 和三语文档验收。 [JSON 断言类型验收](audits/00-02/lr-02-http-testing.md#原生-json-断言的公开类型)

- [x] **处理器宏的参数集合**。`url::route!`、Prelude、单个参数集合及对应重定向已通过 HTTP、Artisan 和三语文档验收。 [路由参数集合验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的路由参数集合)

- [x] **Axum 认证与结构化输入提取**。`Authenticated<U>` 与 `Valid<T>` 已通过独立 Axum、OpenRust 原生守卫和三语复验。 [Axum 请求提取验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的-axum-请求提取)

- [x] **类型化查询导入与默认值回退**。`http::Query`、Prelude 及严格查询的条件编译字段已通过真实 HTTP 和三语文档复验。 [类型化查询验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的类型化查询)

- [x] **类型化重定向宏、响应头与片段**。`http::redirect!`、Prelude、类型化响应头和多段片段已通过实际 HTTP 和三语复验。 [处理器重定向验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的处理器重定向)

- [x] **应用与套件的视图配置**。`with_views` 与 `Registrar::views()` 的共享数据、文件目录和 MiniJinja 配置已通过 HTTP 内核及三语验收。自定义引擎注册、嵌入命名空间和 MiniJinja 引用已通过真实 HTTP。Template 的多层数据、只读会话、旧输入、邮件格式和诊断已验收。内置 MiniJinja 已验收会话、表单、页面资源、具名块和邮件转义。日期、JavaScript 与属性助手已通过 HTTP 及三语验收。环境缓存及延迟 Provider 优先级已通过两种 feature 组合和三语验收。 [视图配置验收](audits/00-02/lr-02-routing.md#应用与套件的视图配置) · [视图引擎与嵌入验收](audits/00-02/lr-02-routing.md#自定义视图引擎与嵌入命名空间) · [模板引擎上下文验收](audits/00-02/lr-02-routing.md#自定义模板引擎的渲染上下文) · [MiniJinja 模板助手验收](audits/00-02/lr-02-routing.md#内置-minijinja-的模板上下文与助手) · [缓存与 Provider 验收](audits/00-02/lr-02-routing.md#minijinja-环境缓存与延迟-provider-优先级)

- [x] **认证基线回归**。SQLite 与 MySQL 的实际 HTTP 令牌认证通过。独立测试模型的类名冲突已修正，正式应用、缓存、冲突拒绝及三库自定义模型认证通过。 [令牌验收](audits/laravel-rust-v030-delta.md#eloquent-令牌守卫读取存储列) · [类注册验收](audits/laravel-rust-v030-delta.md#应用认证模型的类注册)

- [x] **流式响应通道取消**。Streamed 和 SSE 的客户端断开、未读取正文丢弃及发送端关闭信号已实测。 [验收记录](audits/laravel-rust-v030-delta.md#流式响应通道取消)
- [x] **流式响应通道组合验收**。实际 HTTP 服务验证正常关停和强制截止，两种通道填满后丢弃正文均释放生产者。 [验收记录](audits/laravel-rust-v030-delta.md#流式响应通道取消)
- [x] **流式通道及追踪上下文**。Streamed 和 SSE 共用通道，响应消费者验证生产者在异步让出后继承 tracing span。 [验收记录](audits/laravel-rust-v030-delta.md#流式通道及追踪上下文)
- [x] **Inertia 本地 DevTools**。本地启用、回环校验、发现标记和读取接口已通过 TCP 和三语文档验收。官方 Chrome 扩展面板已实测属性、具名路由、访问关联和导出脱敏。 [验收记录](audits/laravel-rust-v030-delta.md#inertia-本地-devtools)
- [x] **内建错误页 CSP nonce**。调试页内联样式的请求 nonce 继承、属性转义、请求隔离和 JSON 协商已通过真实 HTTP 验收。 [验收记录](audits/laravel-rust-v030-delta.md#内建错误页-csp-nonce)
- [x] **响应传输访问日志**。文件、范围和分块正文、客户端提前断开、服务端正文失败及启动时维护预渲染均已通过 TCP 和应用日志渠道验收。 [验收记录](audits/laravel-rust-v030-delta.md#响应传输访问日志)
- [x] **访问日志耗时单位舍入**。HTTP 消息、Artisan 消费者及毫秒和秒的单位进位已验收。 [验收记录](audits/laravel-rust-v030-delta.md#耗时单位舍入)
- [x] **URL 校验的查询方括号**。经典和声明式规则通过 JSON 和表单 HTTP 验收，已覆盖路径、片段、IPv6 主机和百分号编码边界。 [验收记录](audits/laravel-rust-v030-delta.md#url-校验的查询方括号)
- [x] **出站 HTTP URL 脱敏**。真实重定向、连接失败、Fake 匹配及 Slack 通知的回环投递已验收。 [验收记录](audits/laravel-rust-v030-delta.md#出站-http-url-脱敏)

- [x] **JSON 键预算**。真实 TCP 验证路由限额、超限 413 及显式关闭限额。 [验收记录](audits/laravel-rust-v030-delta.md#json-键预算)
- [x] **JSON 字符串转换的路径和预算**。真实 TCP 验证提高或关闭路由预算后仍能转换长父键内的数组元素。 [验收记录](audits/laravel-rust-v030-delta.md#json-转换路径和路由预算)
- [x] **multipart 流式边界**。已验收分块上传、方法覆盖预读、CSRF、超时和请求限额。 [验收记录](audits/laravel-rust-v030-delta.md#multipart-流式边界)
- [x] **小数秒格式验证**。已通过 DTO 的真实 HTTP 路径及独立验证器验收。 [验收记录](audits/laravel-rust-v030-delta.md#小数秒格式验证)
- [x] **验证 DTO 与数据库 JSON 派生**。已验收嵌套字段验证、SQLite 持久化、三库 JSON 绑定及 PostgreSQL 独立 Artisan。 [验收记录](audits/laravel-rust-v030-delta.md#验证-dto-与数据库-json-派生)
- [x] **重复键下的精确 JSON 数值**。真实 HTTP 验证被覆盖的宽数字及子树按最终键值解码。 [验收记录](audits/laravel-rust-v030-delta.md#重复键下的精确-json-数值)
- [x] **原始 JSON 数字输入**。真实 HTTP 验证 `InputNumber` 通过 JSON 提取器和缓冲请求保留数字原文。 [验收记录](audits/laravel-rust-v030-delta.md#原始-json-数字输入)
- [x] **类型化数据库 JSON 数值**。SQLite、Docker MySQL 和 PostgreSQL 验证精确 JSON 绑定与类型化读回，独立 PostgreSQL Artisan 覆盖原生连接及编码失败。 [验收记录](audits/laravel-rust-v030-delta.md#类型化数据库-json-数值)
- [x] **MiniJinja 视图数据数值**。真实 HTTP 验证模板数值运算、最大无符号整数构造路由以及关闭 feature 后返回原文。 [验收记录](audits/laravel-rust-v030-delta.md#minijinja-视图数据数值)
- [x] **请求输入树的 JSON 数值**。真实 HTTP 验证 `RequestValue::Number` 的精确读取、更新和序列化。 [验收记录](audits/laravel-rust-v030-delta.md#请求输入树的-json-数值)
- [x] **自定义规则输入树**。真实 HTTP 验证类型化与普通规则读取精确数字、字段别名、嵌套字段和提交快照，上传规则回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#自定义规则的精确数字)
- [x] **声明式 DTO 的 `InputNumber` 字段**。真实 HTTP 验证 `Request::parse`、`Valid<T>`、混合 Decimal 字段、规则投影及聚合错误。 [验收记录](audits/laravel-rust-v030-delta.md#声明式-dto-的精确数字)
- [x] **精确数字的自定义 Serde 字段诊断**。真实 HTTP 验证 `deserialize_with` 在正常解码、预验证和恢复诊断中保留数字原文。 [验收记录](audits/laravel-rust-v030-delta.md#自定义-serde-解码的精确数字)
- [x] **路径和片段的百分号编码**。真实 HTTP 验证路径通配匹配、两种重定向入口及 CORS 和 CSRF 路径配置。 [验收记录](audits/laravel-rust-v030-delta.md#路径和片段的百分号编码)
- [x] **CORS 预检契约**。单条来源名单、带凭据暴露头、预检状态、允许头和缓存区分通过框架与骨架 TCP 及三语验收。发布后普通 `OPTIONS` 的 `Allow` 格式复用同一真实 TCP 验收。 [验收记录](audits/laravel-rust-v030-delta.md#cors-预检响应)
- [x] **骨架缺页默认响应**。根应用二进制实测六种方法的 API 和 Web 缺页，API 默认 JSON 404 且未设置会话 Cookie。 [验收记录](audits/laravel-rust-v030-delta.md#后备路由和-api-错误)
- [x] **应用默认主机与 Laravel Cloud 转发策略**。真实 TCP 验收生产域名、Cloud 默认行为及显式配置优先级。托管环境实机归 REL-V01。 [验收记录](audits/laravel-rust-v030-delta.md#laravel-cloud-默认主机策略)
- [x] **出站 TLS 密钥交换**。实际 HTTPS 协商混合组及经典回退，PostgreSQL、MySQL、Redis 和 gRPC 定向验收通过。托管 AWS、SQL Server 和最终制品归发布复验。 [验收记录](audits/laravel-rust-v030-delta.md#出站-tls-密钥交换)
- [x] **HTTP 接收连接的 TCP_NODELAY**。普通服务和维护预渲染实测套接字设置、HTTP 响应及关停回归。 [验收记录](audits/laravel-rust-v030-delta.md#http-接收连接的-tcp_nodelay)
- [x] **请求正文分块缓冲**。HTTP 内核验证底层缓冲区释放、预读上限及文件重放，真实 TCP 上传回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#请求正文分块缓冲)
- [x] **数据库连接遭拒时的快速失败**。PostgreSQL 和 MySQL 实测快速报错与满池等待，SQLite 和 PostgreSQL 的 HTTP、Artisan 回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#数据库连接遭拒时的快速失败)
- [x] **声明式模型更新失败后的实例状态**。三库 HTTP 定向验收覆盖写入失败、同实例重试及写入后监听器错误。 [验收记录](audits/laravel-rust-v030-delta.md#声明式模型更新失败后的实例状态)
- [x] **多对多关系游标分页**。链式游标可显式续页，三库类型化 Eloquent、HTTP、Artisan 和分页回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#多对多关系游标分页)
- [x] **SQLite 重建含 SQL 注释的表**。实际 Schema Builder 验证改列、加列、原数据及主键约束，27 项 SQLite 回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-重建含-sql-注释的表)
- [x] **限制行范围的查询拒绝 truncate**。三库实测拒绝限定查询、保留数据，以及整表清空和序列重置。 [验收记录](audits/laravel-rust-v030-delta.md#限制行范围的查询拒绝-truncate)
- [x] **软删除模型批量清理**。三库 Artisan 验证永久删除、预演、受限批次、进度事件和直接调用。 [验收记录](audits/laravel-rust-v030-delta.md#软删除模型批量清理)
- [x] **Decimal 的十进制文本与零值小数位**。真实 HTTP 和三库验证普通文本、尾随零与带小数位的零。 [验收记录](audits/laravel-rust-v030-delta.md#decimal-的十进制文本与零值小数位)
- [x] **PostgreSQL 类型化 NULL 和 Decimal 参数**。实测原生和 SQLx 模板的参数类型、事务内外行为与缓存。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-类型化参数与语句缓存)
- [x] **PostgreSQL 固定测试事务的失效计划**。Docker PostgreSQL 实测 `ALTER TABLE` 后保留 `0A000`，普通和类型化查询及游标恢复。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-固定测试事务的失效计划)
- [x] **PostgreSQL 迁移后的缓存查询**。两个独立连接实测新增列后原连接首次查询恢复，并复验固定测试事务保留 `0A000`。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-迁移后的缓存查询)
- [x] **PostgreSQL 预备语句释放后的恢复**。真实 PostgreSQL 验证同一连接在 `DEALLOCATE ALL` 后重新预备，事务内保留 `26000`。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-预备语句释放后的恢复)
- [x] **PostgreSQL 原生预备语句缓存**。显式启用后，通过参数类型区分、容量淘汰、失效恢复及 Artisan 消费验收。默认驱动切换纳入整体驱动迁移。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-原生预备语句缓存)
- [x] **PostgreSQL 原生固定测试事务**。启用原生驱动后验证逐语句保存点、游标恢复、真实 HTTP、槽位复用及所有权核对。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-原生固定测试事务)
- [x] **PostgreSQL 原生测试库管理**。真实 PostgreSQL 验证建库、回收、所有权变化、咨询锁竞争和进程终止后的槽位复用。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-原生测试库管理)
- [x] **PostgreSQL 原生迁移建库和快照**。真实 PostgreSQL Artisan 验证建库授权、快照导出、账本恢复、直连端点及归档恢复。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-原生迁移建库和快照)
- [x] **PostgreSQL 默认原生驱动**。真实 HTTP、Artisan 和 PgBouncer 验证跨批游标、事务池和显式 SQLx 连接。复验并行测试数据库及唯一约束消费者。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-默认原生驱动)
- [x] **SQLite 共用底层库及 WAL 初始化**。在实际数据库文件验证两条 Rust 封装互读，重连、真实 HTTP 及 Artisan 迁移回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-共用底层库及-wal-初始化)
- [x] **SQLite 原生连接入口**。显式启用后通过实际 HTTP、Artisan、并发任务账本及快照验收。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-原生连接)
- [x] **SQLite 原生测试槽和连接池生命周期**。两种驱动各通过槽位回收、进程终止回滚、HTTP／Artisan 播种和连接池寿命验收。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-测试槽与连接池生命周期)
- [x] **SQLite 游标取消与事务回收**。两种驱动均验证提前释放游标和放弃事务后保留已提交的内存数据库数据，并回滚未提交写入。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-游标取消与事务回收)
- [x] **SQLite 默认原生驱动**。实际 HTTP、Artisan、迁移账本及类型化 SQLx 兼容入口通过验收，三语升级指南已验证。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-默认原生驱动)
- [x] **MySQL 和 MariaDB 缺库创建**。实际 Artisan 验证 TLS、确认、权限拒绝、迁移账本及已有库保留。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-缺库创建)
- [x] **迁移检查与数据库驱动回归**。库内编译及双驱动 PostgreSQL 迁移目标检查恢复，SQLite、PostgreSQL、MySQL 定向消费者通过。 [验收记录](audits/laravel-rust-v030-delta.md#数据库驱动与迁移检查)
- [ ] **最低工具链严格 Clippy**。Rust 1.95 工作区检查在 AI 的 `conversations` 与 `tools` 测试出现编译递归深度错误，待 AI 专项复现并收口。 [失败记录](audits/laravel-rust-v030-delta.md#数据库驱动与迁移检查)
- [x] **MySQL 和 MariaDB 原生连接池的显式启用**。两种数据库真实验证查询、事务、取消重连、混合驱动和 Artisan。默认驱动、托管测试库与其余 TLS 选项继续验收。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-原生连接池)
- [x] **MySQL 原生测试槽连接**。真实 HTTP 和测试槽覆盖所有权、并发、事务回滚与回收。测试数据库的管理连接另行迁移。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-原生测试槽连接)
- [x] **MySQL 托管测试库管理连接**。原生与 SQLx 实测创建、重新认领、并发保护和回收。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-托管测试库管理连接)
- [x] **MySQL TestApp 管理 URL**。原生与 SQLx 实测独立测试库、Artisan、跨进程回收和拒绝路径。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-testapp-管理-url)
- [x] **MySQL 和 MariaDB 原生证书验证**。TCP `verify_ca` 已通过可信和不可信 CA、主机名验证、原生事务和 Artisan 建库验收。Unix 套接字沿用 SQLx，默认驱动切换仍需验收。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-原生证书验证)
- [x] **MySQL 和 MariaDB 默认原生驱动**。TCP 默认驱动及显式 SQLx 路径已通过查询、TLS、真实 Artisan 和 MySQL 托管测试库回归。统一接口与发布组合继续验收。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-默认原生驱动)
- [x] **统一数据库连接门面**。已移除 `database::sqlx` 重导出和旧类型化门面，三库实测托管执行、显式 SQLx 兼容调用及 JSON 绑定失败。连接选项和错误继续核对。 [验收记录](audits/laravel-rust-v030-delta.md#统一数据库连接门面)
- [x] **SQLite 类型化连接选项**。已验收应用配置、文件创建和只读拒绝、连接参数、HTTP、Artisan 和测试槽。通用连接配置与服务端驱动的类型化选项分批继续。 [验收记录](audits/laravel-rust-v030-delta.md#sqlite-类型化连接选项)
- [x] **PostgreSQL 类型化连接选项**。已实测两种驱动的 TCP 双向 TLS、启动参数、拒绝路径和显式 Unix 套接字，以及使用客户端证书的 Artisan 快照导出和恢复。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-类型化连接选项)
- [x] **MySQL 和 MariaDB 类型化连接选项**。已实测原生及 SQLx 的双向 TLS、字符集、预备语句缓存、Artisan 建库和快照恢复，以及关闭 TLS 后的回退、拒绝和显式 Unix 套接字。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-类型化连接选项)
- [x] **类型化连接池时长与会话初始化**。已实测亚秒级连接获取时限、连接替换、初始化顺序和实际 HTTP 与 Artisan。 [验收记录](audits/laravel-rust-v030-delta.md#类型化连接池时长与会话初始化)
- [x] **类型化数据库配置段**。实测 `Database` 配置段、具名连接、`DATABASE_URL`、`DB_MAX_CONNECTIONS` 和 `DB_STICKY`。 [验收记录](audits/laravel-rust-v030-delta.md#类型化数据库配置段)
- [x] **类型化数据库读写端点**。已验收 `Endpoint`、`Host`、`DB_READ_HOSTS` 和 `DB_WRITE_URL`，覆盖真实读写、连接失败及 PostgreSQL 快照。 [验收记录](audits/laravel-rust-v030-delta.md#类型化数据库读写端点)
- [x] **数据库连接时间精度**。已实测 `DB_TIME_PRECISION`、框架查询时间参数截断、Schema 列精度及 Eloquent 自动时间戳。 [验收记录](audits/laravel-rust-v030-delta.md#数据库连接时间精度)
- [x] **Eloquent 日期转换的连接精度**。已实测模型保存、批量插入和脏值比较。 [验收记录](audits/laravel-rust-v030-delta.md#eloquent-日期转换的连接精度)
- [x] **MySQL 与 MariaDB 的生成主键**。原生及 SQLx 均验证了连接和事务中的生成主键、超出 `i64` 的主键、显式主键保留和完整模型回归。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-与-mariadb-的生成主键)
- [x] **托管数据库 URL 凭据**。类型化数据库配置已通过 Docker PostgreSQL、MySQL、MariaDB HTTP 认证及三语文档验收。实际托管环境归 REL-V01。 [验收记录](audits/laravel-rust-v030-delta.md#托管数据库-url-凭据)
- [x] **骨架数据库连接环境**。已验收默认连接覆盖、安装器连接预检、独立 Artisan 迁移及实际 HTTP。 [验收记录](audits/laravel-rust-v030-delta.md#骨架数据库连接环境)
- [x] **安装器的空 API 前缀预检**。已通过独立 Artisan 验证进程环境、选定环境文件、网页预设和 API 通行密钥预设，以及失败后的源文件保护。 [验收记录](audits/laravel-rust-v030-delta.md#安装器的-api-前缀预检)
- [x] **框架日期时间参数**。已实测原生与 SQLx 的查询模板绑定、类型化 NULL、UTC 转换和小数秒精度。 [验收记录](audits/laravel-rust-v030-delta.md#框架日期时间参数)
- [x] **托管查询的无符号整数参数**。已实测 `usize`、类型化 NULL、跨驱动范围和失败后事务继续执行。 [验收记录](audits/laravel-rust-v030-delta.md#托管查询的无符号整数参数)
- [x] **托管查询日志的参数诊断**。四种数据库均已验收驱动编码前的原始 Rust 类型、显式可见值和默认隐藏值。 [验收记录](audits/laravel-rust-v030-delta.md#托管查询日志的参数诊断)
- [x] **托管查询返回插入 ID**。已实测 SQLite 和 PostgreSQL 的单列整数 `RETURNING`，以及 MySQL 和 MariaDB 的自增 ID。 [验收记录](audits/laravel-rust-v030-delta.md#托管查询返回插入-id)
- [x] **托管查询的驱动错误诊断**。四种数据库均已实测连接名、SQL、参数类型、显式可见值和原始驱动错误。 [验收记录](audits/laravel-rust-v030-delta.md#托管查询执行失败的诊断)
- [x] **托管查询的执行信息**。成功事件及驱动错误已提供构造位置、事务加入状态和排除连接池等待的执行时间。 [验收记录](audits/laravel-rust-v030-delta.md#托管查询的执行信息)
- [x] **查询前回调的执行信息**。管理器和连接回调已实测托管查询、普通 SQL、事务、游标和拒绝。 [验收记录](audits/laravel-rust-v030-delta.md#查询执行前的结构化信息)
- [x] **普通 SQL 的成功事件**。连接、事务、普通游标和 Schema 会话已实测结构化执行信息。 [验收记录](audits/laravel-rust-v030-delta.md#普通-sql-的执行信息)
- [x] **普通游标的首响应事件**。四种数据库已实测首响应、空结果、连接池监听器及失败处理。 [验收记录](audits/laravel-rust-v030-delta.md#普通游标的首响应事件)
- [x] **托管查询的非驱动错误定位**。拒绝执行、连接获取及查询校验实测携带原始错误和构造位置，已通过 HTTP 消费者验收。 [验收记录](audits/laravel-rust-v030-delta.md#托管查询的非驱动错误定位)
- [x] **原生 MySQL 和 MariaDB 事务游标释放**。已实测提前丢弃后沿用原事务、多结果集清理、服务端错误和连接中断。 [验收记录](audits/laravel-rust-v030-delta.md#原生-mysql-和-mariadb-的事务游标释放)
- [x] **MariaDB 模型创查并发回读**。原生和 SQLx 已实测快照冲突 `1020`、整笔事务回滚、按尝试次数恢复及完整创查回归。 [验收记录](audits/laravel-rust-v030-delta.md#mariadb-模型创查的快照冲突)
- [x] **驱动专用绑定**。已核对中立参数与 SQLx 泛型绑定，实测 PostgreSQL 专用类型及事务池、MySQL 和 MariaDB 的二进制参数、SQLite 的读写路由和事务。 [验收记录](audits/laravel-rust-v030-delta.md#驱动专用的-sqlx-绑定)
- [x] **PostgreSQL 预备语句配置优先级**。真实 PostgreSQL 核对 URL 配置、具名缓存、原生无名执行和模拟语句，PgBouncer 回归通过。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-预备语句配置优先级)
- [x] **PostgreSQL 多义绑定和 MariaDB 空向量**。PostgreSQL 实测枚举、citext、CHAR、JSON、JSONB 和向量。MariaDB 实测具体值与 NULL 共用预备语句。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-多义绑定和-mariadb-空向量)
- [x] **PostgreSQL 查询模板的 UUID 和 INET 字符串绑定**。普通 SQLx 与无缓存原生连接已通过实际查询、事务游标、NULL 和无效地址验收。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-uuid-和-inet-字符串绑定)
- [x] **PostgreSQL 字符串列解码**。普通 SQLx 和无缓存原生连接已通过标量、行、可空及派生字段验收。三语升级指南记录列类型迁移。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-字符串列解码)
- [x] **MySQL 与 MariaDB 的 JSON 路径空值**。已通过模型投影、空值及成员筛选，并核对 PostgreSQL Artisan、SQLite HTTP 和三语文档。 [验收记录](audits/laravel-rust-v030-delta.md#mysql-与-mariadb-的-json-路径空值)
- [x] **数据库空闲连接探活与获取期限**。MySQL、MariaDB、SQLx 与原生 PostgreSQL 已通过实际连接故障注入。 [验收记录](audits/laravel-rust-v030-delta.md#空闲连接探活和获取超时)
- [x] **数据库连接空闲过期与最大寿命**。实际数据库验证连接回收和活动事务，原生 PostgreSQL 双时钟模拟通过。 [验收记录](audits/laravel-rust-v030-delta.md#连接池寿命设置)
- [x] **数据库会话初始化期限**。真实数据库确认初始化已开始，并在获取期限内返回超时。 [验收记录](audits/laravel-rust-v030-delta.md#会话初始化期限)
- [x] **原生连接池的挂起时间计算**。原生 PostgreSQL、MySQL、MariaDB 和文件型 SQLite 共用双时钟，已验收挂起模拟、校时回拨和真实数据库连接回收。 [验收记录](audits/laravel-rust-v030-delta.md#原生连接池的挂起时间计算)
- [x] **SQLx 连接池的挂起时间计算**。已验收双时钟、到期时的异步和非阻塞取用、后台回收和活动事务。 [验收记录](audits/laravel-rust-v030-delta.md#sqlx-连接池的挂起时间计算)
- [ ] **数据库物理挂起**。在独立主机验证原生和 SQLx 连接池的实际挂起与唤醒。 [验收记录](audits/laravel-rust-v030-delta.md#sqlx-连接池的挂起时间计算)
- [x] **PostgreSQL 模拟预备模式的上下文参数**。UUID、INET、CIDR、精确 NUMERIC 与二进制整数混用通过直连、无缓存原生连接及 PgBouncer 事务池验收。 [验收记录](audits/laravel-rust-v030-delta.md#postgresql-混合格式参数)
- [x] **验证路径遍历**。通配规则展开、`for_each` 和上传投影已通过路径边界和真实 HTTP 验收。 [验收记录](audits/laravel-rust-v030-delta.md#验证路径遍历)
- [x] **验证错误报告上限**。真实 TCP 验证字段数、UTF-8 字节、首条错误保留和后置排除。 [验收记录](audits/laravel-rust-v030-delta.md#验证错误报告上限)
- [x] **声明式序列诊断**。已通过真实 HTTP 验证成功前缀不再被诊断重复解码，错误继续使用提交下标。 [验收记录](audits/laravel-rust-v030-delta.md#声明式序列诊断)
- [x] **类型化解码重读预算**。仅错误报告、恢复值、重读调用次数和已满报告的提前退出已定向验收。 [验收记录](audits/laravel-rust-v030-delta.md#类型化解码重读预算)
- [x] **重复序列字段的占位文本**。真实 HTTP 验证 250 个缺失 UUID 的原始下标及合法请求回传。 [验收记录](audits/laravel-rust-v030-delta.md#重复序列字段的占位文本)
- [x] **通用 JSON 解码序列跳读**。实际 HTTP 验证已读前缀的解码次数、原始下标和固定长度访问器的完整序列回退。 [验收记录](audits/laravel-rust-v030-delta.md#serde-序列跳读与回退)

- [x] **声明式模型直接提取及嵌套关系绑定**。实际 HTTP 验证主键、`route_key`、单路由字段覆盖、嵌套关系作用域及查询复用，SQLite、MySQL、PostgreSQL 和三语站点已验。 [声明式绑定验收](audits/00-02/lr-02-routing.md#声明式模型嵌套路由绑定)
- [x] **声明式模型生成 URL**。拥有值和引用通过真实 HTTP 验证默认键、显式字段、列别名、分段编码、签名及重定向，覆盖三库和三语站点。 [模型 URL 验收](audits/00-02/lr-02-routing.md#声明式模型生成-url)

- [x] **测试请求的失败位置**。实际 HTTP 回归验证克隆前的构造行、重定向上限和末次状态。基础、Inertia 与三语验收通过。 [诊断验收](audits/00-02/lr-02-http-testing.md#测试请求的失败位置)

- [x] **响应断言的报告诊断**。实际 HTTP 验证多条报告及来源、验证消息和已渲染的 404。基础、Inertia、MySQL／Redis Artisan Worker 及三语验收通过。 [报告诊断验收](audits/00-02/lr-02-http-testing.md#响应断言的报告与渲染诊断)

- [x] **响应流失败诊断**。共用响应诊断带上原始流错误，JSON 与 Head 实际 HTTP 验收及基础、Inertia、三语检查通过。 [响应流验收](audits/00-02/lr-02-http-testing.md#响应流失败诊断)

- [x] **原生会话登录断言**。对齐 `assert_authenticated_as` 的原生标识符签名和严格 JSON 比较，完成基础、两种独立数据库、Inertia／Sanctum 与三语验收。 [登录断言验收](audits/00-02/lr-02-http-testing.md#原生会话登录标识断言)

- [x] **原生测试身份**。对齐 `acting_as` 和请求守卫的用户约束，验收类型化处理器、会话隔离、MySQL、PostgreSQL、Inertia／Sanctum 组合及三语文档。 [身份验收](audits/00-02/lr-02-http-testing.md#原生测试身份的类型约束)

- [x] **JSON 正文读取**。对齐完整 JSON 值和无效正文诊断，迁移类型化错误返回。基础、Inertia 与三语验收通过，根应用和扩展的测试目标已通过编译检查。 [JSON 读取验收](audits/00-02/lr-02-http-testing.md#读取完整-json-响应)

- [x] **JSON 结构断言**。对齐可序列化的结构规则，基础框架、Inertia、实际 MySQL／Redis Worker 和三语验收通过。 [JSON 结构验收](audits/00-02/lr-02-http-testing.md#json-结构断言)

- [x] **JSON 字段值与谓词**。对齐固定签名、点路径与类型化条件，完成基础、Inertia 和三语验收。 [JSON 字段验收](audits/00-02/lr-02-http-testing.md#json-字段值与类型化谓词)

- [x] **JSON 片段与路径缺失**。完成同节点的严格片段查找及路径缺失检查，PHP 夹具与三语文档同步迁移，基础和 Inertia 消费者已验。 [JSON 片段验收](audits/00-02/lr-02-http-testing.md#json-片段与路径缺失)

- [x] **严格 JSON 比较与根计数**。完成固定签名、PHP 补充入口迁移、基础与 Inertia／Chat 消费者及三语验收。 [JSON 比较验收](audits/00-02/lr-02-http-testing.md#严格-json-比较与根计数)

- [x] **正文与顺序断言**。对齐原文或转义匹配、精确 HTML 与顺序消费，迁移根应用和扩展测试。完成 WSL2 基础、Inertia 组合与三语验收，macOS 与最终组合进入平台验收。 [正文断言验收](audits/00-02/lr-02-http-testing.md#正文原文html-转义与顺序断言)

- [x] **204 空正文与状态断言**。对齐无参数入口并复核具名和状态范围断言。完成 WSL2 HTTP、直接响应捕获及三语验收，macOS 与最终组合进入平台验收。 [空正文验收](audits/00-02/lr-02-http-testing.md#204-空正文断言)

- [x] **响应头断言**。精确值和子串使用首个可读值，存在性检查覆盖不可读和空值。完成 WSL2 Linux HTTP 及三语验收，macOS 与最终组合进入平台验收。 [响应头验收](audits/00-02/lr-02-http-testing.md#响应头精确值与存在性)

- [x] **处理器签名重定向断言**。对齐上游两参数入口，迁移三参数具名调用，完成 WSL2 Linux 实际 HTTP、Artisan 和三语文档验收。macOS 与最终组合进入平台验收。 [签名重定向验收](audits/00-02/lr-02-http-testing.md#处理器签名重定向契约)

- [x] **无参数重定向断言**。固定 3xx 与可读取 Location 契约，迁移目标断言。完成 WSL2 Linux HTTP 与三语验收，macOS 与最终组合进入平台验收。 [无参数重定向验收](audits/00-02/lr-02-http-testing.md#无参数重定向断言)

- [x] **回访、重定向子串及验证字段断言**。原请求来源、字面字段、默认与具名表单、可解码 JSON 和旧显式入口完成 WSL2 Linux HTTP 与三语验收。macOS 与最终组合进入平台验收。 [回访及验证验收](audits/00-02/lr-02-http-testing.md#重定向回访与验证字段)

- [ ] **已缓冲正文的原生 JSON 读取**。已接入 `Request::json<T>()` 及 `FromInput` 的 DTO 声明转换和密码字段登记。已实现 `Password` 的字节限制、容器确认字段脱敏和自定义 Serde 字段的实际键登记。旧实例动态读取迁到 `json_field`。声明式 Password 及显式标记的 String 经 Serde 独立中间值已验，接续平台验收。 [JSON 验收](audits/00-02/lr-02-validation.md#已缓冲正文的原生-json-读取)

- [ ] **依赖与范围**。先用 LR-01 已验的路由装配、内核和服务解析。核对路由处理器及参数绑定、URL 与重定向、中间件、请求／响应、Cookie、Session、CSRF、认证与授权、Validation、`TestResponse`；旧验证及断言余项按固定 Rust 源码和测试重新裁决。
- **验收标准**。以应用 HTTP 和公开测试消费者覆盖成功、验证失败、未登录与无权、会话隔离，以及 JSON、Cookie、路由重定向及其参数断言。共享 Session／Cookie 或路由装配有改动时，回归认证入门套件与既有控制器。
- [ ] **路由组公开契约**。链式前缀、域名、中间件、按类型排除及组级模型绑定已通过。裸组、显式配置、作用域错误传播和 Head 分组消费者已复验，同域同方法的重复模板、尾部可选段展开冲突及分方法调度已实测，不同参数名的同形模板在应用启动与缓存读取前拒绝，显式约束、不同域和原生路径扩展已复验。[路由验收](audits/00-02/lr-02-routing.md#链式路由组)
- [ ] **资源路由与中间件公开契约**。控制器资源的组级覆盖、独立字段设置及逐动作作用域已通过 HTTP 和路由缓存验收。`resource!`、直接处理器注册、`Resource` 和 `ResourceRoutes` 通过 HTTP、Artisan 和三语示例。路由与资源中间件的元组、组、排除、逐动作正文限制和 Tower `layer` 已通过实际 HTTP。全局 Tower 注册及文件、流式响应已验证。配置级 `remove`／`replace` 已通过 HTTP 和 Artisan，Tower 顺序重试与取消已实现，并行下游调用的会话和请求作用域仍待对齐。 [资源作用域验收](audits/00-02/lr-02-routing.md#资源级模型绑定作用域) · [资源处理器验收](audits/00-02/lr-02-routing.md#资源处理器注册) · [中间件组合验收](audits/00-02/lr-02-routing.md#资源与路由的中间件组合) · [Tower 层验收](audits/00-02/lr-02-routing.md#tower-全局注册与响应兼容) · [应用与路由组编辑验收](audits/00-02/lr-02-routing.md#应用和路由组中间件编辑) · [Tower 重试与取消](audits/00-02/lr-02-routing.md#tower-下游重试与取消)
- [ ] **类型化路由处理器**。单个 `Params<T>`、请求具名解析和请求部件抽取通过。CurrentRoute、HandlerId 和应用路由表消费者也通过。按处理器生成普通 URL、签名链接与重定向已通过。跨段通配符和链接回访已通过。参数、服务和类型化配置组合已通过。 路由处理器诊断已通过真实处理器和五种编译拒绝验证。手动 `RouteModel`、`Bound<T>` 与按需查找已通过，声明式模型及嵌套关系绑定已通过三库实际 HTTP 验收。同一方法的逐段特异性、域名与后备优先级已通过真实 HTTP 和路由缓存。跨方法路径选择、显式 HEAD 与重叠域名已通过 TCP 及路由缓存验收。默认后备方法和 Web CSRF 继承已验。普通参数的编码斜杠与原生 URL 回访已实测。原生自定义请求部件和正文抽取器已通过，含 Precognition。请求 ID 的类型化参数、响应头和日志关联已通过。已验收 Request 的原生传输转换、显式加载、缓存正文和类型化扩展，以及 JSON、表单与上传文件的往返。内容协商已对齐多 Accept 请求头、稳定质量排序及 q=0 排除，经 Request 门面、三语教程、默认探活和异常响应验收。已验收请求头缓存失效、可信来源、原始路径模式、预取及 Bearer 读取。已验收请求级加密器的处理器、异常、门面、旧密钥和多应用隔离。已验收上传文件的客户端元数据、签名类型和字节读取。已验收上传文件数量上限及应用配置。显式正文和上传字节上限已验收。已验收 2 MiB 普通正文、16 MiB 上传与签名存储的默认额度，以及扩展保留额度。已验收上传临时路径、克隆所有权和清理。流式 multipart 写入与原生存储 Builder 继续核对。原生方法覆写、全局中间件时序和显式兼容策略已验收。请求查询 URL 的原生有序键值对和旧门面消费者已验收。Created、NoContent、状态元组和原生响应转换已验收。Response::with 的真实会话回传与 Inertia 响应替换已验收。View 的状态码、响应头、异常及视图断言已验收。Response 和 Created 的字符串响应头、传输及自定义异常渲染已验收。Redirect::back、intended 和数字状态及回传已验收。Download 生成内容、分块及传输失败已验收；File 的应用根相对路径、内联与附件、条件请求和范围已验收；delete_after_send 已通过真实 HTTP 的完整发送、空文件、条件保留和客户端断开验收。JsonStream 及共享流式错误报告已验收。Html 直接响应、可信视图片段与普通数据转义已验收。Streamed 通道、生产者错误和客户端断开已验收。EventStream 的帧、ID、保活、结束与监听关停已验收。File 的 Clone 和 Debug 已通过公开消费者复验。View 的直接 HTML 渲染及流式正文的请求作用域、SSE 视图事件、自定义 IntoResponse、单参数 Response::new、文件及视图响应组合、通用响应元组、响应 Cookie 构造与回传、原生文本和字节及 Axum 响应适配、Inertia 页面响应组合、借用请求处理器的自定义响应已通过消费者验收。普通表单字段数量上限已通过 HTTP、Artisan 和原生请求转交验收。处理器默认 30 秒、路由／组／全局覆盖、超时报告和流式响应已实测。类型化 Session 已复验同一 Store、Cookie、闪存与会话轮换。Axum 部件与正文适配器已实测。类型化函数中间件沿用请求管线，配置参数、抽取和按类型排除均已验收。按值 Request 已通过真实 HTTP、流式正文、Web 会话及三语教程。直接 Axum Query、Form 和 Json 已通过 HTTP 和三语消费者。全局输入延迟正规化及自定义转换已验收。其他直接抽取签名和 Axum 私有路径参数继续核对。编码斜杠与独立参数约束组合已验，依赖完整路径上下文的 PCRE 约束保持原匹配机制，其编码分隔符组合另行核对。无效 UTF-8 的默认 404 和显式 400 模式已实测。无效路径参数的同方法 404、无显式约束模板的跨方法 405 和自动 OPTIONS 已通过 HTTP 及缓存验收。已验收原生 URL 路径连接、分段编码、包资源嵌入和带版本 URL，包模板与 Registrar 随对应批次接续。[路由参数](audits/00-02/lr-02-routing.md#类型化路由参数)
- [ ] **类型化认证**。`Authenticated<U>` 与 `Request::user_as` 已在守卫、Web 会话和 Sanctum 真实消费者通过验收。登录页与首页标记、浏览器回访和显式地址优先已验收。邮箱验证和重置密码页面已通过邮件链接和 TCP 回访。`Auth<U>` 的身份读取、凭据验证、登录与登出已实测。类型化策略与当前密码检查已通过实际请求。策略属性、before 提前决定和访客分派已验收，编译期拒绝不合法签名。`with_auth` 声明会话守卫及编译期模型已通过三库和真实配置缓存验收。认证页面的显式 crate 发现经独立包、HTTP 和实际 Artisan 验收。类型化密码更新、凭据失效、主库读取和并发条件写入已通过三库与真实 HTTP。数据库和内存旧会话主动回收已通过三库、加密会话、混合守卫及清理失败验收。类型化密码哈希与记住登录令牌已通过三库、实际 HTTP 和编译负例。类型化用户身份与 Authenticatable 派生已通过真实守卫和三语 HTTP。类型化自定义用户提供器已通过三库、实际配置缓存和 HTTP。继续核对借用型输入组合和原生模型装配。[认证验收](audits/00-02/lr-02-authentication.md) 原生邮箱验证派生、类型化路由保护、签名、队列邮件和自定义提供器写入均已验收。HTTP 启动已校验验证页面配置，独立 Artisan 仍可执行。验证邮件独立视图已通过实际投递与覆盖验收。原生模型提供器依赖 LR-03 类型化模型和持久化钩子，待联合验收；类型化 MailFake 载荷读取归 LR-04 邮件契约跟踪。类型化请求守卫、每请求按类型的身份缓存和三库跨账号写入防护已验收。
- [ ] **类型化验证**。独立 `Validate`、`Json<T>`、`Valid<T>`、借用版 `ValidRequest<'_, T>`、类型化请求门面、基础输入宏、Serde 输入名称与别名、命名表单与 `InvalidInput`、具体输入字段大小写转换、基础 `Query<T>`、三态字段、嵌套输入、集合及原始计数规则、声明式消息、多项解码错误、枚举及类型化 ID 通过验收。类型化 JSON 422 在请求、门面和 Axum 适配器均已验收多字段解码错误。策略注解支持显式绑定和按需路由模型，已通过实际 HTTP 验收。请求规则可以读取按需模型。已验收 `Rules` 的同字段追加、混合规则元组、显示名、可空、可省略、独立验证及请求流式钩子。`Rules` 的嵌套对象、逐项规则、映射、可空项、项目标签和运行期别名已验收。`Rules::invalid/item_invalid` 的形状错误文案已验收。固定版解码失败时的动态密码路径识别已复核保留。声明规则区分类型诊断与隐式必填，已通过实际 HTTP。请求 Debug 及诊断载荷的密码遮蔽已实测，嵌套列表父子别名和同项自定义解码失败时的声明式密码遮蔽已通过 JSON HTTP 验收，无数据枚举缺失与列表项无效时动态密码别名保护已验，带数据枚举不属固定 Enum 派生契约，整数键 BTreeMap 嵌套 DTO 密码保护已验，UUID 键 HashMap、非零整数键 IndexMap 的嵌套输入和旧输入保护已验，UUID 键大小写碰撞已通过 JSON 和表单，整数键碰撞的严格查询和可选回退已通过真实 GET，整数 BTreeSet 逐项错误已验原始下标，HashSet 和 IndexSet 字符串转换及重复项定位已验，BTreeSet 内结构体别名和重复项已验，IndexSet 自定义相等保留成员查询已验，双层 IndexSet 的成员查找和稀疏表单错误路径已验。声明式转换的确认值经过 HTTP 验收，泛型输入与查询转换已验收，动态确认规则对转换字段已验收，未转换字段的声明和动态确认已通过表单和 JSON 复验，集合子字段别名与转换组合确认已验，动态显式通配确认字段已验，列表内 IndexSet 确认顺序已通过真实 JSON，未派生 Serialize 的嵌套 DTO 自定义解码与确认已验，嵌套密码确认值与主字段异名时的旧输入脱敏已验。明确命名表的 `exists/unique` 声明、Rust 字段名推断和查询过滤已在三库实测。类型化模型列、命名连接、字段兼容及程序化表规则已在三库验收。忽略用户及路由模型已通过三库 HTTP、访客、空值和 404 验收。请求相关过滤已通过绑定模型主键、条件组合、列表和三库 HTTP 验收。数据库规则构造器消息和类型错误已在三库验收。原生异步自定义规则及旧契约已通过实际 HTTP 和三库验收；字面错误、字段与相邻标签、泛型和逐项自定义规则表达式已通过真实请求验收。自定义字段规则读取正文验证所属请求已通过三库相关 HTTP 及独立失败验收。类型化查询的抽取器、请求实例和 Facade 已通过实际请求上下文验收。查询密码、别名和确认字段已通过真实诊断及会话旧输入验收。独立 Axum 抽取器已通过真实 HTTP 规则读取请求部件、后置正文读取和取消恢复。带前导下划线的字段已通过嵌套类型化引用、别名和查询默认值验收。严格查询拒绝未知空值、已知名称和别名继续按声明回退，已通过 HTTP。类型化查询、正文、仅解码及 Valid 的未知字段错误文案和同次汇总已验收。未知枚举名称与缺少必填字段的分类文案已通过 HTTP 和三语教程。回退时同步移除主名称与别名，反向提交顺序、重复名称与类型错误组合均已验收。查询解码失败时的独立字段规则、可选回退和 400 合并错误已在 TCP 和三语教程验收。Serde 分属性声明时的输入和输出命名及验证路径已验收。URL 编码保留 PHP 顶层点号／空格正规化，固定 Rust 的字面键、重复参数和括号行为在 HTTP 解析范围继续对账。规则输入的数组、对象、根字段、真实上传项、跨层提交别名及相邻字段标签已经验收；已验收类型转换前的字段值、原始键和上传项读取。Serde 定制字段解码的多错误、别名和无效文案已验收。Precognition 选定字段的类型化解码已通过真实 JSON／表单请求和三语教程。固定版动态钩子与脱敏语义已验收，解码不完整时的兄弟字段投影与别名、转换同请求已实测。保留不可恢复输入及含失败项的序列原值，完整逐项投影继续核对。策略注册及完整规则继续核对。类型化请求填充、创建和现有记录更新已在三库验收；模型生成列、通用更新宏和高级写入跟随模型契约继续对账。已复验声明式字符规则、前后缀、位数、嵌套字段关系和拒绝候选。类型化声明的数字、布尔、枚举、UUID 和原始标量文本候选已验收。程序化候选继续使用既有严格 JSON 契约，固定版差异单列。 数值规则已通过，JSON 浮点相邻值已复验。精确 Decimal 类型、独立运算、表单、JSON 字符串和有限范围内的类型化 JSON 数字原文已验收。超出浮点范围的 JSON Decimal 已通过 Valid、借用与按值 Request::parse、别名与嵌套结构的实测。通用 Json、直接 json_as 与原生 Axum 入口已通过精确 Decimal 数字、数值拒绝和输入变更验收。继续核对数据库写入。 日期、时间戳、三种 IP 地址、UUID 和 ULID 字段的隐式格式已通过 HTTP 及三语消费者验收。 URL、UUID、地址及 Rust 正则声明已验收。邮箱默认声明对齐固定 Rust，RFC 和扩展模式继续兼容。旧 builder 的名字差异继续对账。 基本字段存在、接受、同对象 Rust 字段引用和条件声明已验收。程序化条件已验收原始 JSON／表单的类型化字段比较，原同名回调及字符串构造器保持。已解码标量的 f32、日期和时间已通过实际 HTTP，有序列表、无序集合和映射的条件比较已验收。结构体及集合内结构体的条件比较经 JSON／表单验收，已覆盖自定义解码；缺失字段的非空解码默认值已通过结构体、显式正文和查询条件 HTTP 验收；i64、u64 条件比较及越界别名错误已通过 JSON 和表单，浮点字段溢出 422、嵌套列表多错误恢复和非法 JSON 400 已通过真实 HTTP。类型化密码策略、字段覆盖和当前密码声明已实测。密码类型、72 字节上限和声明字段的 HTTP 旧输入保护已验收。程序化密码规则的早停、别名和集合旧输入保护已验收。真实 multipart 的单个、可选、别名及列表文件已通过类型化解码与 HTTP 存储验收。原生文件规则已通过内容签名、集合、文件名及每个文件大小的真实 HTTP 验收。已构造文件的独立验证已通过无请求和真实 multipart 解析后验证。[验证验收](audits/00-02/lr-02-validation.md)
- [ ] **HTTP 测试应用与异常响应**。默认 `TestApp` 语言、根 Error／Result 和基础 HTTP 异常转换已验收。已验收 abort! 宏及实际 HTTP 消费者。已验收应用错误的类型化状态配置。Inertia 延迟属性的应用错误装箱恢复已验收。根 report 已通过实际 HTTP 与 Artisan。根 Error 的精确 Fake 匹配、配置状态后的报告捕获、文件限流顺序和同步报告的 Fake 收尾已验收。HTTP 处理器、全局与路由组中间件、异常渲染及响应回调的 panic 边界已验收。with_errors 与常规 Provider 的原生报告、渲染、响应回调及旧输入过滤已通过。延迟 Provider 的错误优先级在真实首次服务解析前后均已验收。原生异常调试 JSON、HTML 诊断页和生产脱敏已验收。应用精确／状态族错误页及失败回退的原始状态和头已验收。自定义 renderer 的成功视图及失败视图回退已验收，原异常断言与响应头仍保留。最终 respond 回调的视图失败回退已验收。异常附件的默认回退、旧正文头清理及原始异常断言已验收。恢复后继续核对固定版 Testing 的服务替换、应用级测试时钟及其真实消费者。已修复显式 JSON 策略被 API 默认覆盖的问题，默认 API、显式 HTML 与会话跳转已通过。TestResponse 的 `header`、`text`、`cookie`、响应头及 Cookie 存在、点路径计数与重定向目标已验收。会话值读取、类型谓词、命名表单和错误文案断言已验收。处理异常和报告的类型断言已验收。视图自身绑定、类型谓词和实际片段断言已验收。JSON 分层断言已验收。会话测试的认证身份和数值状态码断言已验收。正文流失败、部分正文及旧错误回退均已验收。视图自身 JSON 读取消费者已验收。处理器重定向和签名断言已验收。字符串 Cookie 和附件断言已通过明文、加密、失效 Cookie 及 Unicode 文件名验收。应用级测试请求的方法、请求头、来源、IP、JSON／表单／原始正文与流失败已验收。Cookie 回传与同源重定向已验收，会话预设、模拟身份和克隆后的并发会话已通过数组、MySQL 和 PostgreSQL 驱动。测试请求克隆与调试输出已验收；multipart 附件、严格序列化 JSON 子集／完整／相似匹配及视图自身绑定比较已验收。测试属性宏的独立单元、显式与默认工厂已验收；已验收测试工厂环境与构建器覆盖。根骨架默认工厂已验收，自动迁移每应用的 SQLite 内存库并在测试后回滚。测试 Faker 的按名默认种子及显式覆盖已验收。已验收测试事务内的构建器播种和按需播种。普通 HTML Head 断言、应用配置和路由级 Blade 渲染已验收。Head 套件 Registrar 与资源路由已验收。Inertia 首屏、JSON、版本切换、局部重载、会话闪存与页面断言已验收。Head 游标分页已通过实际 HTTP。编译期 Seeder 的注册、命令事务、单次命令去重和失败回滚已通过 SQLite／MySQL／PostgreSQL 实测。SQLite 的 seed_once、测试调用图和 MySQL 保存点已验收。编译期播种进度、迁移前查名和按最终配置发现已通过三库实际 Artisan 与 HTTP。SQLite 文件、MySQL、PostgreSQL 应用测试的独立库分配、回收与默认隔离已验收。编译嵌入 Schema 已通过三库实际 Artisan 和 HTTP。测试库在 Provider 启动完成后刷新，扩展迁移与基线播种已通过三库请求。文件型 SQLite 的槽位复用、迁移和快照指纹、强杀恢复已验收。PostgreSQL 持久槽位、并发及故障恢复已通过实际数据库验收。MySQL 持久槽位、隐式提交后的重建及故障恢复已通过实际数据库验收；其余测试契约继续逐项核对。已验收 Inertia 稳定 Head 标签与局部重载、协议 Head 断言和自动测试重载。已验收 SSR 网关、配置和回退。原生表单错误包和版本重载的会话回传已验。异常页面与请求句柄已验收。根 Blade 请求作用域、直接页面与常用属性修饰已实测。三种原生分页器的滚动协议已验收。实时属性已通过 Reverb 广播与局部重载验收。历史标志、跨站跳转、过期回跳及闪存失败已实测。广播推送属性已通过真实 Worker 和官方浏览器客户端验收。Inertia Rust 页面契约，包括资源版本、合并、一次性属性及分组重载已验收。客户端组合与发布条件见[公开入口账本](audits/00-02/lr-02-inertia-contracts.md)。[HTTP 测试](audits/00-02/lr-02-http-testing.md)

- [x] **会话值和旧输入严格断言**。原生比较支持 Serde，区分显式空值和缺失，PHP 比较使用 `*_php`。真实 Web 路由、PHP 固定夹具及三语文档已验。 [断言验收](audits/00-02/lr-02-http-testing.md#会话值和旧输入的严格断言)
- [x] **视图值严格断言**。`assert_view_has` 和 `assert_view_missing` 使用当前视图自身的 JSON 快照，PHP 快照和模型身份入口已各自通过实际 Blade 路由与三语示例验收。 [视图断言验收](audits/00-02/lr-02-http-testing.md#视图字段相等与缺失的公开契约)
- [x] **Cookie 删除与回传时间**。`assert_cookie_expired` 以响应到达时间判断，回传按当前测试时钟过滤。到期边界、删除回传、SQLite 会话认证及三语文档已验。 [Cookie 断言验收](audits/00-02/lr-02-http-testing.md#cookie-删除断言与回传时间)
- [x] **路由级重定向注册**。默认 302、永久 301、显式状态和目标模板预检通过实际 HTTP、Artisan 路由缓存与三语文档验收。 [重定向路由验收](audits/00-02/lr-02-routing.md#注册路由级重定向)
- [x] **原生请求路径及模式匹配**。挂载前路径、斜杠和原始编码已通过实际 HTTP 验收，门面和 Blade 已复验。 [路径验收](audits/00-02/lr-02-routing.md#原生请求路径与应用路径)
- [x] **原始请求 URI 和完整 URL**。挂载路径、可信来源、原始查询字节、应用查询规范化及 Webhook 验签已通过受影响消费者。 [请求 URI 验收](audits/00-02/lr-02-routing.md#原始请求-uri-与完整-url)

- [ ] **当前路由引用与直接目标描述**。WSL2 已通过真实 HTTP、命名分发、Artisan 路由缓存及三语文档验收。继续 macOS 本机和 REL-V01。 [当前路由验收](audits/00-02/lr-02-routing.md#当前路由的借用和目标描述)
- [ ] **应用路由表公开字段**。WSL2 已通过默认及 Inertia／Sanctum 的 HTTP、Artisan、认证页面发现和三语文档验收。中间件执行顺序及门面视图目标在默认和 Inertia／Sanctum 组合均已通过实际 TCP 和路由缓存复验。继续 macOS 本机和 REL-V01。 [路由表验收](audits/00-02/lr-02-routing.md#应用路由表的公开字段)

- [ ] **路由表处理器目标**。`RouteTable::destination` 已通过真实 TCP、既有 Artisan 与 URL 回归及三语浏览器验收。已补验域名模板生成小写主机名和显式端口回访。MiniJinja 普通 HTML 视图已接入 `route()`，处理器索引已通过启用和关闭 feature 的 HTTP 验收，继续核对引擎默认装配、公开配置、其余模板助手和固定路由表模块的其他导出。macOS 本机与 REL-V01 平台验收仍开放。 [路由目标验收](audits/00-02/lr-02-routing.md#按处理器解析路由表目标) · [模板路由验收](audits/00-02/lr-02-routing.md#minijinja-处理器链接)

- [ ] **路由文件归属和 JSON 协商**。默认和 Inertia／Sanctum 组合已通过 API、Web 和无组路由的实际 TCP 验收，覆盖 AJAX、Inertia 请求头、错误响应、认证页面发现和 Inertia 表单验证。继续 macOS 本机和 REL-V01。 [JSON 协商验收](audits/00-02/lr-02-routing.md#路由文件归属与-json-协商)

- [ ] **域名与路径的同名参数**。原生元组读取、旧路径值查找、错误响应、命名分发、Artisan 及三语浏览器已通过 WSL2 和文档验收。继续 macOS 本机和 REL-V01。 [同名参数验收](audits/00-02/lr-02-routing.md#域名与路径的同名参数)

- [ ] **请求头与 Bearer 实例签名**。已接入原生 ASCII 读取和显式 UTF-8 读取，平台发布验收继续归 REL-V01。 [请求头验收](audits/00-02/lr-02-routing.md#原生请求头可信来源与预取)

- [ ] **客户端 IP 实例签名**。已接入原生 `IpAddr`、缺失回退和映射地址规范化，平台发布验收归 REL-V01。 [客户端 IP 验收](audits/00-02/lr-02-routing.md#原生客户端-ip)

- [ ] **请求主机实例签名**。已接入保留拼写的无端口主机及缺失回退，应用规范化继续用 `get_host()`。平台发布验收归 REL-V01。 [主机验收](audits/00-02/lr-02-routing.md#原生请求主机)

- [ ] **请求 Cookie 实例签名**。已接入字面名称读取、Web 解密值和应用 Cookie 集合入口。WSL2 真实 HTTP、MySQL Passport 和三语文档已验。macOS 本机及 REL-V01 平台组合继续复验。 [Cookie 验收](audits/00-02/lr-02-routing.md#原生请求-cookie)
- [ ] **原生绝对链接验签**。请求实例、类型化中间件及查询忽略规则已通过 WSL2 真实 HTTP、Artisan 和三语验收，邮件验证和工作流消费者已复验。继续 macOS 本机和 REL-V01。 [请求验签](audits/00-02/lr-02-routing.md#原生请求签名验证)
- [ ] **启动前服务替换**。已按 `3a18631b1` 更新隔离候选。WSL2 通过具体类型及 trait、Provider、HTTP、Artisan、跨应用、失败路径和 `TestApp::instance` 启动顺序回归。macOS 本机复验后合入。 [候选及验证命令](audits/00-02/lr-02-http-testing.md#应用服务替换候选)
- [ ] **应用时钟与 UTC 日历位移**。原生应用 API 已由 `661ecc440` 合入主线，并通过 WSL2 的 HTTP、Artisan、模型和三语验收。继续 macOS 本机与 REL-V01 复验。会话清理边界和缓存 TTL 按各自事项跟踪。 [组合验收](audits/00-02/lr-02-http-testing.md#应用时钟与-utc-日历位移候选) · [主线验收](audits/07-01/README.md#应用原生时间位移)
- [ ] **会话读取与清理的过期边界**。隔离候选已按 `f4711446f` 更新，WSL2 通过三库、数组和文件的 HTTP／Artisan 时钟回归及主线会话条件保存回归。macOS 本机复验后合入。 [三库验收与补丁](audits/00-02/lr-02-http-testing.md#三库消费者复验)
- [ ] **并发失效后的会话保存**。数据库、数组、文件和 Redis 已接入条件更新，加密包装转交写入模式。WSL2 已通过三个数据库的存储契约、加密数组／文件／Redis 的真实 HTTP 及三语文档验收。继续 macOS 本机及 REL-V01 平台组合验收。 [会话条件写入验收](audits/00-02/lr-02-http-testing.md#并发失效后的会话保存)

- [x] **传输包装器正文超限**。缓冲和流式路由保留 413 与普通读取失败的 400 分类，覆盖实际 Webhook 注册路由及三语文档。 [正文超限验收](audits/00-02/lr-02-routing.md#传输包装器正文超限)
- [ ] **已读取正文的类型**。原生 `content()` 和传输往返已通过 WSL2 真实 HTTP、Webhook 注册路由及三语文档验收。继续 macOS 本机与 REL-V01 复验。 [正文验收](audits/00-02/lr-02-routing.md#已读取正文的类型)
- [ ] **原生请求输入重复加载**。解析结果复用、原生往返及接收限额重查已通过 WSL2 实际 HTTP、Webhook 和三语文档验收。继续 macOS 本机和 REL-V01。 [重复加载验收](audits/00-02/lr-02-routing.md#重复加载请求输入)

- [x] **Axum 挂载前的回调目标**。Webhook 验签保留原始路径、查询编码和重复参数，经实际 TCP 与三语文档验证。 [原始请求目标验收](audits/00-02/lr-02-routing.md#axum-挂载前的原始请求目标)

- [ ] **multipart 流式上传**。分块限额、暂存读写、完整原文、`PendingStore::disk`、磁盘及门面签名、路径规范化和错误策略已通过 WSL2 实际 HTTP 和独立驱动验收，三语示例通过。本机 SeaweedFS S3 已验证分段对象写入和磁盘路径隔离。macOS 本机、Windows 原生和托管对象存储走最终平台验收。 [multipart 分块验收](audits/00-02/lr-02-routing.md#multipart-分块解析与原始正文) · [上传暂存验收](audits/00-02/lr-02-routing.md#multipart-上传暂存) · [暂存读取与写入验收](audits/00-02/lr-02-routing.md#multipart-暂存文件读取与存储) · [上传存储 Builder 验收](audits/00-02/lr-02-routing.md#上传存储-builder) · [磁盘上传验收](audits/00-02/lr-02-routing.md#磁盘上传入口)

URL 域名空标签已通过真实 HTTP、经典规则及字符串助手回归。 [URL 域名验收](audits/laravel-rust-v030-delta.md#url-域名空标签)

类型化 JSON 密码路径复用，以及 JSON、表单、查询和 multipart 数字键列表的排序、原始键诊断和读取已通过实际 HTTP。精确数字、密码路径和诊断重读已组合验收。端到端性能测量继续跟踪。 [类型化请求解码验收](audits/laravel-rust-v030-delta.md#json-数字键列表与排序复用)

### 3. LR-03 数据库、模型、Redis 与搜索

- [ ] 搜索同步：验证长窗口任务替换、配置缩短和派发失败后恢复原去重记录。[搜索账本](audits/02-04/README.md#lr-03-搜索同步去重保留期)

- [ ] Redis 模块级 ttl 已迁移到枚举，集中验收三种返回值、快捷命令、脚本缓存、类型化连接、事务、阻塞传输与订阅重连。 [开发记录](audits/02-04/README.md#lr-03-redis-命名连接)

- [ ] 类型化搜索配置已接入骨架，待集中验收配置缓存、亚秒派发、最长等待、重复导入和事务回滚。 [开发记录](audits/02-04/README.md#lr-03-类型化搜索配置)

普通与类型化中间表的循环多对多关系已通过 Rust 1.95 编译回归、三库预加载及实际 HTTP 和 Artisan 验收。 [循环多对多验收](audits/laravel-rust-v030-delta.md#循环多对多关系)

声明式单条、集合以及必填和可选多态所属字段已通过 Rust 1.95 的循环图回归及三库消费者验收。 [循环关系验收](audits/laravel-rust-v030-delta.md#循环模型关系的-send-和-sync) · [多态循环验收](audits/laravel-rust-v030-delta.md#循环多态所属字段)

直接子关系、连接表存在投影及 `load_exists`、`load_min`、`load_max` 的相关子查询已通过三库、HTTP、独立 Artisan 和三语文档验收。 [关系聚合验收](audits/laravel-rust-v030-delta.md#连接表存在投影和独立加载)

PostgreSQL 混合文本与全文搜索已验证 GIN 执行计划及真实 HTTP 的模型筛选、去重与分页，SQLite 和 MySQL 搜索回归通过。 [混合文本搜索验收](audits/laravel-rust-v030-delta.md#postgresql-混合文本搜索)

搜索批量导入覆盖自定义模型排序，SQLite、PostgreSQL 和 MySQL 均通过跨三批记录的实际 Artisan 验收。 [搜索导入验收](audits/laravel-rust-v030-delta.md#搜索导入的主键分页)

Meilisearch 空值筛选及与其他筛选组合已通过实际模型 HTTP 和独立索引验收。 [Meilisearch 空值筛选验收](audits/laravel-rust-v030-delta.md#meilisearch-空值筛选)

声明式模型的默认列投影和在线添加列后的读取已通过三库、HTTP 与 Artisan。 [声明式模型投影验收](audits/laravel-rust-v030-delta.md#声明式模型的默认投影)

Faker 的原生时间区间修复已通过真实 HTTP、SQLite 与 MySQL 工厂回归。 [Faker 时间区间验收](audits/laravel-rust-v030-delta.md#faker-时间区间)

Eloquent 多选一关系的分组极值和 PostgreSQL 原生 UUID 已通过三库定向验收。可选数据库环境及最终发布组合继续复验。 [关系分组选行验收](audits/laravel-rust-v030-delta.md#关系分组选行)

带锁聚合的行数、标量聚合及分组行为已通过三库验收，PostgreSQL 与 MySQL 行锁由第二个事务复验。最终发布组合随 REL-V01 复验。 [聚合行锁验收](audits/laravel-rust-v030-delta.md#聚合查询的行锁)

PostgreSQL ULID 列定义、绑定查询的主键与唯一索引计划，以及 MySQL 和 SQLite 相关回归已通过本地验收。最终发布组合随 REL-V01 复验。 [ULID 列验收](audits/laravel-rust-v030-delta.md#postgresql-ulid-列与索引)

- [ ] **分页公开契约**。分页结果命名、`Clone` 与常量访问器、首页页码输入、消费式链接及现有资源消费者已验收。已实现 `Paginate<P>`、`FromRow` 查询分页、`IntoCursor` 及文本游标结果和链接，迁移动态行及事务调用。游标输入填充、额外和缺失键、原生类型标签、精确绑定、预读行空排序键及 Inertia 原始文本已验。链式分页的限定列名、通配投影、别名、分组边界及模型 `Option` 排序列的查询前拒绝已通过三库。数据库搜索的链式选页、链接和总数语义已验收，扩展回调及其余关系分页入口继续核对。 [链式选页验收](audits/02-04/README.md#lr-03-链式选页与类型化查询) · [游标请求验收](audits/02-04/README.md#lr-03-游标请求文本) · [原生排序键验收](audits/02-04/README.md#lr-03-原生游标排序键) · [限定列与分组验收](audits/02-04/README.md#lr-03-限定列名与分组游标) · [可空排序列验收](audits/02-04/README.md#lr-03-可空模型排序列) · [搜索分页验收](audits/02-04/README.md#lr-03-数据库搜索分页)
- [ ] **依赖与范围**。依赖 LR-01 的配置、迁移与驱动装配。先核对 Query Builder、Schema、事务、迁移与种子，再核对模型关系、工厂、类型转换、分页、Redis 和搜索。保留应用模型、Repository、Service 的职责；数据库搜索与 Scout 的接口接缝交 LR-05 合验。
- [ ] **数据库模型搜索契约**。链式分页、模型与主键读取、首条结果、直接读取限制及数据库 `raw` 错误已验收。文本匹配、字段权限、类型化筛选排序、搜索范围、关系预加载及引擎选项已通过三库。`#[model(searchable)]` 的索引注册、自定义搜索文档、权重声明和数据库查询已通过实际 HTTP、独立编译及应用启动。自定义驱动的提交后写入、手动同步、暂停同步、错误恢复与读取已通过三库及实际 HTTP。数据库队列的提交后派发、重复任务合并及 Worker 重试已通过 Artisan 验收。Artisan 索引命令已通过三库、自定义引擎和 Worker 验收。Meilisearch 文本搜索、索引设置和字段权重已通过真实服务验收。Typesense 文本搜索、集合管理和跨请求分页已通过真实服务验收。Turbopuffer 文本搜索通过本地 HTTP 契约验收，托管服务待密钥。应用嵌入以及 Meilisearch 语义和混合搜索已通过实际验收。数据库向量存储与排名已通过 PostgreSQL 和 MariaDB 验收。Typesense 应用向量及原生嵌入已通过真实服务验收。Turbopuffer 应用向量与原生嵌入已通过本地 HTTP 契约验收，托管服务待密钥。Meilisearch 命名嵌入器已通过真实服务验收，受管理设置已通过本地 HTTP 契约验收，OpenAI 和 Hugging Face 直连待验证。独立自定义向量引擎已通过三库 HTTP 及写入验收。Scout 模型分页回调已通过三库，其余扩展公开契约见 LR-05。 [搜索结果读取验收](audits/02-04/README.md#lr-03-数据库搜索结果读取) · [模型搜索字段规则验收](audits/02-04/README.md#lr-03-模型搜索字段规则) · [搜索范围及关系验收](audits/02-04/README.md#lr-03-数据库搜索范围与关系预加载) · [搜索索引与文档验收](audits/02-04/README.md#lr-03-声明式搜索索引与文档) · [搜索同步验收](audits/02-04/README.md#lr-03-模型写入与手动索引同步) · [自定义引擎读取验收](audits/02-04/README.md#lr-03-自定义搜索引擎读取) · [搜索队列验收](audits/02-04/README.md#lr-03-搜索索引队列同步) · [Artisan 索引命令验收](audits/02-04/README.md#lr-03-artisan-搜索索引命令) · [Meilisearch 验收](audits/02-04/README.md#lr-03-meilisearch-文本搜索) · [Typesense 验收](audits/02-04/README.md#lr-03-typesense-文本搜索) · [Turbopuffer 验收](audits/02-04/README.md#lr-03-turbopuffer-文本搜索) · [应用向量验收](audits/02-04/README.md#lr-03-应用向量与-meilisearch-语义搜索) · [数据库向量验收](audits/02-04/README.md#lr-03-数据库向量存储与排名) · [Typesense 向量验收](audits/02-04/README.md#lr-03-typesense-向量与原生嵌入) · [Turbopuffer 向量验收](audits/02-04/README.md#lr-03-turbopuffer-向量与原生嵌入) · [Meilisearch 原生嵌入验收](audits/02-04/README.md#lr-03-meilisearch-原生嵌入) · [自定义向量引擎验收](audits/02-04/README.md#lr-03-自定义向量引擎)
- [ ] **Query Builder 公开契约**。查询作用域、条件子句、显式写库路由、结构化聚合投影、随机排序、标量子查询及派生表、联结、谓词和 UNION 的语句编译已在 WSL2 通过三库、HTTP、Artisan 和三语示例验收。执行时的连接解析已覆盖构建和执行分处不同作用域、Eloquent 查询替换及显式事务。底层借用式 `count()` 与联结通配投影去重计数已通过三库、HTTP 和独立 Artisan。结构化联结、派生来源和列间比较已通过三库、HTTP 与独立 Artisan。异构元组投影已通过三库、HTTP 和独立 Artisan。具名标量子查询与排序、查询在值位置的 `expr` 已通过三库、Pulse、HTTP 和独立 Artisan。底层列表与子查询的成员条件已通过三库、Telescope、HTTP 和独立 Artisan。可组合的存在和分组条件已通过三库及 Webhook 重放审计。文本模式匹配与声明式文本列已通过三库、HTTP 和独立 Artisan。日期和时间表达式与 UTC 时钟条件已通过同组入口。公开向量距离表达式已通过 PostgreSQL 加 pgvector 和 MariaDB 的原生运行与 HTTP。全文检索和相关度排序已通过 PostgreSQL、MySQL、MariaDB 原生查询和 HTTP。查询构建器的 upsert 传入行表达式已通过 SQLite、PostgreSQL、MySQL 和 MariaDB 的原生写入与 HTTP。列表排序、排序重置和带别名的模型投影已通过 SQLite、PostgreSQL 和 MySQL。表和模型构建器转换为原生查询、类型化偏移和按键分块流均已通过 SQLite、PostgreSQL、MySQL 和 MariaDB。分块流的正常与失败路径通过三库真实 HTTP，联结中的通配和原始投影通过驱动预备确定列位置。`find`、`sole` 和 `cursor` 提供直接类型化读取，模型游标捕获连接并恢复有效作用域。四库定向回归、三库 HTTP 和 SQLite、PostgreSQL 的 Artisan 验证通过。借用式 `get` 和 `first` 已通过四库定向回归、实际 HTTP、独立 Artisan 和三语示例。借用式 `value`、`pluck` 已通过四库定向回归、实际 HTTP、独立 Artisan 和三语示例。Eloquent 的借用式 `get`、`first`、`find` 与 `sole` 已通过三库实际 HTTP、SQLite／PostgreSQL 独立 Artisan 和三语示例。`get` 返回模型列表，需要模型集合时使用 `get_collection`。声明式主键约束及借用式 `find_many` 已通过独立编译正反例、三库定向回归、实际 HTTP／Artisan 和三语示例。声明式模型静态读取已通过独立消费者、实际 HTTP／Artisan 和三语示例。声明式 `destroy` 已通过实际 HTTP／Artisan 和三库删除事件回归。声明式 `first_or_create`、`update_or_create` 及结果类型已通过三库、独立 HTTP／Artisan 和三语示例。PostgreSQL 与 MySQL 的保存点回归确认冲突后仍能回读、写入并提交。声明式 `fresh` 和 `refresh` 已通过独立消费者、三库、读写分离、实际 HTTP／Artisan 及三语示例，覆盖缺失记录、绑定错误和关系加载失败。声明式 `update_values`、实例关系加载及 `without_relations` 已通过三库、实际 HTTP／Artisan 和三语示例验证，覆盖直接写入与显式 trait 的回滚路径。声明式实例 `is` 和 `is_not` 已通过独立消费者、三库和实际 HTTP／Artisan。声明式 `Replica`、`replicate` 和类型化 UUID／ULID 主键生成已通过三库、HTTP／Artisan 和独立消费者。声明式 `delete`、`delete_quietly`、删除钩子和 `destroy` 的实际影响行数已通过三库、HTTP／Artisan 及独立消费者。声明式创建钩子和 `Draft` 已通过三库及实际 HTTP／Artisan，覆盖类型化条件、工厂表达式、静默事件及关联回滚。直接工厂和计数工厂的创建钩子、失败回滚及重试已通过三库和 HTTP／Artisan。工厂构建器签名与直接插入的关联语义继续核对。声明式实例更新钩子及 `Changes` 已通过三库、HTTP 和独立 Artisan，覆盖钩子撤销、显式时间戳、算术写入及错误保留实例值。类型化 `Updated<M>` 和 Worker 列名快照已通过三库、真实 HTTP 和独立 `queue:work` 验收。实例更新已按调用前快照写入本次变更，保留已有未保存字段，并以更新前的当前主键定位记录。三库、真实 HTTP、Artisan 和独立 Worker 验证通过。 工厂批量插入返回实际行数，复用已有父记录并在写入前拒绝需创建的关联、缺列及创建后回调。三库、真实 HTTP 和独立 Artisan 已验。 单条工厂创建已返回模型的类型化构建器，三库、HTTP、独立 Artisan、手写模型和 Passport 工厂消费者已验。计数工厂已返回可静默的 `CreateMany`，三库、HTTP 和独立 Artisan 已验。工厂 `create()`、`create!`、计数创建和计数插入已在构造时求值，三库、HTTP、独立 Artisan 和三语示例已验。所属工厂保持延迟生成。异步 `after_creating` 与同步 `after_creating_mut` 已通过三库、HTTP、独立 Artisan、手写模型和三语示例，覆盖关联快照、逐行等待与失败回滚。具名 `#[factory]` 的类型化定义、状态、批次与作为所属模型的输入已验。具名工厂的 `for_`、`has` 已通过三库、真实 HTTP、独立 Artisan 和三语示例验证，覆盖共享所属记录、普通及多态子关系、中间表、独立连接和失败回滚。Artisan 具名工厂模板已通过发布、自定义、生成源码编译及 SQLite 消费者验收。声明式模型支持可隐藏的密码哈希和记住登录令牌，覆盖明文哈希、现成哈希、批量失败回滚与隐藏字段更新。Fortify 安装器已支持声明式 `User` 的隐藏列与重复安装，安装后的固定骨架模型通过 SQLite 和 JSON 验证。具名工厂已支持 Faker 原始错误及无残留回滚，同一应用的工厂定义和状态复用密码哈希，独立 Artisan Seeder 已验证选库和失败。默认骨架已采用声明式 `User`、具名 `UserFactory` 和函数式 Seeder，实际 Artisan、邮件、密码重置、邮箱验证与 Fortify 注册及无密码账户均已通过定向验收。其他子查询形态、具名关系、写入内部表达式与 macOS 复验继续跟踪。 [查询构建器验收](audits/02-04/README.md#lr-03-查询作用域与读写路由) · [聚合投影验收](audits/02-04/README.md#lr-03-聚合投影) · [底层查询行计数](audits/02-04/README.md#lr-03-底层查询行计数) · [结构化联结验收](audits/02-04/README.md#lr-03-结构化联结) · [异构元组投影验收](audits/02-04/README.md#lr-03-异构元组投影) · [具名标量子查询验收](audits/02-04/README.md#lr-03-具名标量子查询) · [查询值表达式验收](audits/02-04/README.md#lr-03-查询值表达式) · [查询成员条件验收](audits/02-04/README.md#lr-03-查询成员条件) · [可组合查询条件验收](audits/02-04/README.md#lr-03-可组合查询条件) · [文本模式匹配验收](audits/02-04/README.md#lr-03-文本模式匹配) · [日期和时间表达式验收](audits/02-04/README.md#lr-03-日期和时间表达式) · [向量距离表达式验收](audits/02-04/README.md#lr-03-向量距离表达式) · [全文检索表达式验收](audits/02-04/README.md#lr-03-全文检索表达式) · [Upsert 传入行验收](audits/02-04/README.md#lr-03-upsert-传入行表达式) · [列表排序与排序重置](audits/02-04/README.md#lr-03-列表排序与排序重置) · [构建器原生查询转换](audits/02-04/README.md#lr-03-构建器原生查询转换) · [类型化分块流](audits/02-04/README.md#lr-03-查询构建器类型化分块流) · [分块流驱动列描述](audits/02-04/README.md#lr-03-分块流驱动列描述) · [类型化查找与游标](audits/02-04/README.md#lr-03-类型化查找与游标) · [类型化批量与首行读取](audits/02-04/README.md#lr-03-类型化批量与首行读取) · [类型化取列](audits/02-04/README.md#lr-03-类型化取列) · [借用式模型读取](audits/02-04/README.md#lr-03-借用式模型读取) · [模型主键与借用式批量查找](audits/02-04/README.md#lr-03-模型主键与借用式批量查找) · [声明式模型静态读取](audits/02-04/README.md#lr-03-声明式模型静态读取) · [声明式模型按主键批量删除](audits/02-04/README.md#lr-03-声明式模型按主键批量删除) · [声明式模型查找、更新与创建](audits/02-04/README.md#lr-03-声明式模型查找更新与创建) · [声明式模型实例回读](audits/02-04/README.md#lr-03-声明式模型实例回读) · [声明式模型直接更新和关系加载](audits/02-04/README.md#lr-03-声明式模型直接更新和关系加载) · [声明式模型实例身份比较](audits/02-04/README.md#lr-03-声明式模型实例身份比较) · [声明式模型复制](audits/02-04/README.md#lr-03-声明式模型复制) · [声明式模型实例删除](audits/02-04/README.md#lr-03-声明式模型实例删除) · [声明式模型创建钩子](audits/02-04/README.md#lr-03-声明式模型创建钩子) · [工厂创建钩子和事务](audits/02-04/README.md#lr-03-工厂创建钩子和事务) · [工厂直接批量插入](audits/02-04/README.md#lr-03-工厂直接批量插入) · [工厂单条创建构建器](audits/02-04/README.md#lr-03-工厂单条创建构建器) · [计数工厂创建构建器](audits/02-04/README.md#lr-03-计数工厂创建构建器) · [工厂构造求值时机](audits/02-04/README.md#lr-03-工厂构造求值时机) · [工厂异步创建后回调](audits/02-04/README.md#lr-03-工厂异步创建后回调) · [类型化工厂定义与状态](audits/02-04/README.md#lr-03-类型化工厂定义与状态) · [具名工厂关系写入](audits/02-04/README.md#lr-03-具名工厂的关系写入) · [Artisan 具名工厂生成](audits/02-04/README.md#lr-03-artisan-具名工厂生成) · [声明式凭据列](audits/02-04/README.md#lr-03-声明式凭据列) · [声明式模型的 Fortify 安装接入](audits/02-04/README.md#lr-03-声明式模型的-fortify-安装接入) · [工厂定义错误与应用级密码哈希](audits/02-04/README.md#lr-03-工厂定义错误与应用级密码哈希) · [默认用户模型、工厂与 Seeder](audits/02-04/README.md#lr-03-默认用户模型工厂与-seeder) · [声明式模型更新钩子](audits/02-04/README.md#lr-03-声明式模型更新钩子) · [声明式模型类型化更新事件](audits/02-04/README.md#lr-03-声明式模型类型化更新事件) · [声明式实例更新的写入范围](audits/02-04/README.md#lr-03-声明式实例更新的写入范围) · [投影与排序验收](audits/02-04/README.md#lr-03-投影与排序的方言编译) · [组合子查询验收](audits/02-04/README.md#lr-03-组合子查询的语句编译) · [执行时选库验收](audits/02-04/README.md#lr-03-查询执行时解析连接)
- [ ] **连接与事务**。门面的任务级默认连接与框架任务继承已通过 WSL2 三库、HTTP、Artisan 及流式回归。执行时的默认和具名连接已通过三库。普通查询加入事务、保存点回滚、提交回调、任务与分支限制已通过定向实测。PostgreSQL 服务端游标的快照、保存点和流式回退已通过定向实库回归，跨批读写另通过 TCP HTTP 和独立 Artisan。SQLite 和 MySQL 已实测处理首行后弃读及首个响应前取消。原生 SQLx 的写池借用、事务守卫及测试隔离已通过三库，PostgreSQL 另经实际 HTTP 和 Artisan。继续实现框架类型化 SQL 查询并完成 macOS 本机复验。 [默认连接验收](audits/02-01/README.md#lr-03-作用域内的默认连接) · [执行时选库验收](audits/02-04/README.md#lr-03-查询执行时解析连接) · [事务作用域验收](audits/02-02/README.md#lr-03-事务作用域与普通查询) · [事务游标验收](audits/02-02/README.md#lr-03-postgresql-事务游标) · [原生 SQLx 验收](audits/02-02/README.md#lr-03-原生-sqlx-访问)
- [ ] **类型化 SQL 与模板**。直接类型化查询已验收 SQLite 读写和事务、PostgreSQL 数组、事务游标与 HTTP／Artisan、MySQL 二进制和多结果集及三语文档。SQL 模板的显式与默认选库、绑定和行映射已通过三库、PostgreSQL HTTP／Artisan、编译负例及三语验收。类型化备用游标已验收首个成功响应和弃读时的异步监听。`raw!` 已验收表达式绑定和实际消费者。UUID、ULID 和 IP 已通过三库、PostgreSQL 独立 Artisan 和三语文档。应用 JSON 派生和集合的 SQL 参数与列值见专项验收。JSON 请求条件投影已通过实际 HTTP 正文和查询参数验收。`Enum`／`Newtype` SQL 模板绑定和解码已通过三库及独立 Artisan。继续核对无列上下文的中立表达式、其他构建器表达式及 macOS 本机。 [枚举与新类型绑定](audits/02-02/README.md#lr-03-枚举与新类型的-sql-绑定) · [类型化 SQL 验收](audits/02-02/README.md#lr-03-框架类型化-sql-查询) · [模板与行映射验收](audits/02-02/README.md#lr-03-sql-模板与行映射) · [游标观测验收](audits/02-02/README.md#lr-03-类型化游标首个响应观测) · [原始表达式验收](audits/02-02/README.md#lr-03-查询构建器原始表达式) · [中立标识符验收](audits/02-02/README.md#lr-03-中立标识符和-ip-地址) · [中立 JSON 验收](audits/02-02/README.md#lr-03-中立-json-sql-参数和列值) · [JSON 请求条件投影](audits/02-02/README.md#lr-03-json-请求条件投影)
- [ ] **模型查询和关系**。默认查询执行时选库、具名及显式选库、具名关系过滤、事务和已加载模型保存已通过 WSL2 三库实测。HTTP、Artisan、关系与 Sanctum 消费者和三语教程也已通过。模型 JSON 字段条件、投影、排序，以及类型化加密和密钥轮换已通过三库、实际 HTTP、独立 Artisan 与三语文档。有序模型值和 JSON 路径更新已通过三库、实际 HTTP、独立 Artisan 与三语教程，含限定主键、关系刷新和失败回滚。类型化关系方法、嵌套合并、元组预加载及模型和集合的 `load` 已通过三库、HTTP、Artisan、Telescope 和三语文档。模型和集合的类型化 `load_missing` 已验收逐层补载、筛选缓存和空结果保留。类型化查询约束已验收声明合并、每父分页、关联连接和事务。类型化关系存在条件已验收嵌套、组合筛选、连接和事务。指定多态目标的存在、缺失与身份匹配已通过三库和实际入口。按多态目标的查询模板与子关系补载已通过三库与实际入口。类型化关系计数比较、投影表达式与排序已通过三库与实际入口。类型化 `with_count`、`with_exists`、`load_count` 和 `load_exists` 已通过三库与实际入口。`ModelList` 的切片与 `Vec` 关系加载和主键读取已通过实测。类型化关联列的数值及有序聚合已通过三库和实际消费者。类型化中间表声明、加载、聚合和关联写入已通过三库与实际消费者。`#[model]` 列水合、普通关系字段、类型化中间表和聚合读回已通过三库。声明式模型 SQL 行解码、原连接保存、游标、事务及驱动支持的类型化写入返回已验收。声明式模型单行创建和实例更新的字段构建器已通过三库、HTTP 和独立 Artisan。声明式查询的类型化批量赋值、数据库增减和按查询主键写入已通过三库、HTTP 和独立 Artisan。`update!` 的实例、查询及已绑定普通关系入口和类型化实例增减已通过三库、HTTP 和独立 Artisan。`row!`、类型化 `insert` 和 `upsert` 已通过三库、HTTP 和独立 Artisan，覆盖字段默认值和分组回滚。同模型 `create!` 数组、类型化输入和 `CreateMany` 已通过三库、HTTP 和独立 Artisan，覆盖回读与模型事件失败时回滚。`create!` 的查询与绑定 `HasMany`／`HasOne` 目标及声明式查询的 `create_many` 已通过三库、HTTP 和独立 Artisan。声明式多对多创建、类型化中间表默认值和显式列值已通过三库、HTTP 和独立 Artisan，关联模型与中间表写入均在同一事务内。声明式所属模型嵌套创建和已有所属模型复用已通过三库、HTTP 和独立 Artisan，覆盖多层外键绑定、具名连接与写入失败回滚。声明式 `has_one`／`has_many` 嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖反向所属关系回填和整批回滚。声明式多对多嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖普通关系的顺序与回填、类型化中间表默认值、具名连接和关联写入失败时整批回滚。声明式多态枚举、类型列和按别名与主键查找已通过三库、HTTP 和独立 Artisan，覆盖未知别名拒绝、共享主键类型和自定义数据库别名。声明式 `morph_to` 字段、单条查询、批量预加载及关系筛选已通过三库、HTTP 和独立 Artisan，覆盖列映射、可空关系及必填目标缺失。声明式 `morph_one`／`morph_many` 查询、选行、通过关系写入及嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖类型与外键绑定、反向缓存和事务回滚。声明式 `morph_to` 已有所属模型赋值、子模型创建时嵌套创建所属模型、实例与查询更新已通过三库、HTTP 和独立 Artisan，覆盖成对列写入、可选关系清空、缓存、具名连接和事务回滚。声明式 `belongs_to` 和 `morph_to` 的所属模型工厂输入已通过三库、HTTP 和独立 Artisan，覆盖工厂状态和回调、同连接复用、延迟生成、具名连接和工厂链回滚。声明式工厂作为 `create!` 的创建目标已通过三库、HTTP 和独立 Artisan，覆盖工厂状态顺序、显式关系覆盖、声明别名、字段设置器、具名连接及工厂回调回滚。工厂创建构建器的 `.recycle()` 已通过三库、HTTP 和独立 Artisan，覆盖嵌套所属模型、批量子工厂、具名连接筛选与跨创建隔离。单条和批量 `r#for` 已支持声明式所属关系方法，三库、HTTP 和独立 Artisan 已验收生成与复用所属模型、共享缓存、显式覆盖和跨连接拒绝。单条和批量工厂及创建构建器已支持普通和多态子关系的类型化 `has`，三库、HTTP 和独立 Artisan 已验收子记录数量、正反向关系回填、回收复用和事务回滚。工厂及创建构建器的普通多对多 `has` 已通过三库、HTTP 和独立 Artisan，覆盖生成、已有模型、位置赋值、类型化中间表和冲突回滚。声明式多态中间表及工厂 `has` 已通过三库、HTTP 和独立 Artisan，覆盖正反向关系、类型与主键展开、类型化写入、同步隔离及序列化往返。多对多关系的 `query()` 和 `joined()` 已通过三库、HTTP 和独立 Artisan，覆盖中间表条件更新、按类型隔离、读取、分页和游标。`HasMany`／`MorphMany` 的链式筛选、排序、更新、删除和通过查询创建已通过三库、HTTP 和独立 Artisan。绑定子关系的 `count()`、`HasOne`／`MorphOne` 链式查询与类型化单列读取、单选关系的定向写入已通过三库和实际入口。`BelongsTo` 的链式读写、`sole()`、统计及类型化取值已通过三库和实际入口。声明式 `HasManyThrough`／`HasOneThrough` 的两跳约束、链式查询、预加载、聚合、排名和拒绝创建已通过三库及实际入口。关系声明筛选的创建默认值已通过三库及实际入口，覆盖等值优先、批量和工厂创建以及中间表写入隔离。声明式 HasMany 和 MorphMany 已通过模型方法直用查询构建器及三库、HTTP、Artisan 验收。声明式 HasOne 和 MorphOne 的直接查询、三种选行声明与单条更新已通过三库和实际入口。声明式穿越关系的直接查询与跨表声明筛选选行已通过三库、HTTP 和独立 Artisan。继续核对多态关系宏、序列化往返、关系字段赋值、实例更新表达式和静默更新钩子、其余直接类型化创建方法、异步别名、Socialite 凭据的类型化接入和 macOS 本机。 [模型选库验收](audits/02-04/README.md#lr-03-模型默认查询的执行连接) · [模型 JSON 验收](audits/02-02/README.md#lr-03-模型-json-条件与投影) · [类型化加密验收](audits/02-02/README.md#lr-03-类型化模型列加密) · [模型值更新验收](audits/02-02/README.md#lr-03-模型值与-json-路径更新) · [类型化关系预加载验收](audits/02-04/README.md#lr-03-类型化关系预加载) · [类型化关系补载验收](audits/02-04/README.md#lr-03-类型化关系补载) · [类型化关系查询约束验收](audits/02-04/README.md#lr-03-类型化关系查询约束) · [类型化关系存在条件验收](audits/02-04/README.md#lr-03-类型化关系存在条件) · [反向多态方法条件验收](audits/02-04/README.md#lr-03-反向多态方法条件) · [按多态目标预加载验收](audits/02-04/README.md#lr-03-按多态目标预加载) · [类型化关系计数验收](audits/02-04/README.md#lr-03-类型化关系计数和排序) · [类型化关系计数与存在加载验收](audits/02-04/README.md#lr-03-类型化关系计数和存在加载) · [模型切片验收](audits/02-04/README.md#lr-03-模型切片关系加载) · [类型化关系列聚合验收](audits/02-04/README.md#lr-03-类型化关系列聚合) · [类型化中间表验收](audits/02-04/README.md#lr-03-类型化多对多中间表) · [声明式模型验收](audits/02-04/README.md#lr-03-声明式模型和关系字段) · [声明式模型 SQL 验收](audits/02-04/README.md#lr-03-声明式模型的-sql-行读取) · [声明式模型写入验收](audits/02-04/README.md#lr-03-声明式模型的创建与更新) · [声明式模型批量更新验收](audits/02-04/README.md#lr-03-声明式模型的批量更新) · [声明式更新宏验收](audits/02-04/README.md#lr-03-声明式更新宏和实例算术) · [声明式批量写入验收](audits/02-04/README.md#lr-03-声明式模型行与批量写入) · [声明式批量创建验收](audits/02-04/README.md#lr-03-声明式模型的批量创建) · [声明式关系创建验收](audits/02-04/README.md#lr-03-声明式查询与普通关系创建) · [声明式多对多创建验收](audits/02-04/README.md#lr-03-声明式多对多创建与关联) · [声明式所属模型嵌套创建验收](audits/02-04/README.md#lr-03-声明式所属模型嵌套创建) · [声明式子关系嵌套创建验收](audits/02-04/README.md#lr-03-声明式子关系嵌套创建) · [声明式多对多嵌套创建验收](audits/02-04/README.md#lr-03-声明式多对多嵌套创建) · [声明式多态枚举与类型列验收](audits/02-04/README.md#lr-03-声明式多态枚举与类型列) · [声明式多态所属关系查询验收](audits/02-04/README.md#lr-03-声明式多态所属关系查询) · [声明式多态子关系验收](audits/02-04/README.md#lr-03-声明式多态子关系与嵌套创建) · [声明式多态所属关系写入验收](audits/02-04/README.md#lr-03-声明式多态所属关系写入) · [声明式所属模型工厂验收](audits/02-04/README.md#lr-03-声明式所属模型工厂输入) · [声明式工厂目标验收](audits/02-04/README.md#lr-03-声明式工厂创建目标) · [工厂创建构建器复用验收](audits/02-04/README.md#lr-03-工厂创建构建器复用模型) · [类型化工厂所属方法验收](audits/02-04/README.md#lr-03-工厂接受声明式所属关系方法) · [类型化工厂子关系验收](audits/02-04/README.md#lr-03-工厂接受声明式子关系方法) · [多对多工厂验收](audits/02-04/README.md#lr-03-工厂通过多对多关系方法挂接模型) · [声明式多态中间表验收](audits/02-04/README.md#lr-03-声明式多态中间表关系) · [多对多链式查询验收](audits/02-04/README.md#lr-03-多对多链式查询与中间表结果) · [绑定子关系查询验收](audits/02-04/README.md#lr-03-绑定子关系的链式查询与创建) · [绑定关系终结方法验收](audits/02-04/README.md#lr-03-绑定关系计数类型化取值和单选写入) · [绑定所属查询验收](audits/02-04/README.md#lr-03-绑定所属关系查询) · [声明式穿越关系验收](audits/02-04/README.md#lr-03-声明式穿越关系) · [声明筛选创建验收](audits/02-04/README.md#lr-03-关系声明筛选的创建默认值) · [多值子关系查询验收](audits/02-04/README.md#lr-03-声明式多值子关系查询) · [单值子关系查询验收](audits/02-04/README.md#lr-03-声明式单值子关系查询和选行) · [绑定穿越关系查询验收](audits/02-04/README.md#lr-03-绑定穿越关系查询与选行)
- **验收标准**。公开消费者验证 SQL 与参数、迁移及回滚、事务和锁、模型读写及关联加载、分页边界、索引更新和搜索结果。共享数据库变更覆盖 SQLite、PostgreSQL 18、MySQL 8.4，Redis 路径使用独占 Redis 8；驱动专属行为按对应方言验收。

- [ ] **绑定多对多关系**。直接 `sole`、`find`、`find_or_fail`、`find_many`、`first_or_fail`、类型化 `value`、分页、流式游标、借用基础键、普通中间表表达式、类型化同步键、查询回调写入范围和 UUID、ULID 键已通过 WSL2 三库、实际 HTTP、独立 Artisan 和三语示例。绑定 `pluck`、链式 `pluck_typed` 和游标分页已通过同类验收。声明式 `Newtype` 主键输入已通过同类验收。绑定多对多的声明式枚举主键已通过同类验收。模型直接查找与声明列等值已通过同类验收。模型批量枚举主键和声明列比较已通过同类验收。声明列聚合投影和模型单列子查询已通过同类验收。模型 UNION 与声明列的类型化单列读取已通过同类验收。分组表达式、组合 HAVING 和声明式模型分组计数已通过定向消费者验收。 [中间表写入验收](audits/02-04/README.md#lr-03-绑定多对多查询与中间表写入) · [查询终结方法验收](audits/02-04/README.md#lr-03-绑定多对多查询终结方法与借用键) · [表达式写入验收](audits/02-04/README.md#lr-03-普通中间表表达式写入) · [类型化同步键验收](audits/02-04/README.md#lr-03-多对多同步的类型化关联键) · [回调写入范围](audits/02-04/README.md#lr-03-多对多查询回调的写入范围) · [UUID 与 ULID](audits/02-04/README.md#lr-03-多对多-uuid-与-ulid-关联键) · [绑定主键查找](audits/02-04/README.md#lr-03-绑定多对多主键查找) · [单列读取与游标分页](audits/02-04/README.md#lr-03-多对多单列读取与游标分页) · [Newtype 关联键](audits/02-04/README.md#lr-03-声明式-newtype-关联键) · [枚举关联键](audits/02-04/README.md#lr-03-声明式枚举关联键) · [模型枚举主键的直接查询](audits/02-04/README.md#lr-03-模型枚举主键的直接查询) · [声明列比较与批量主键](audits/02-04/README.md#lr-03-声明列比较与批量模型主键) · [声明列聚合与模型单列子查询](audits/02-04/README.md#lr-03-声明列聚合与模型单列子查询) · [模型 UNION 与类型化单列读取](audits/02-04/README.md#lr-03-模型-union-与类型化单列读取) · [分组表达式与组合 HAVING](audits/02-04/README.md#lr-03-分组表达式与组合-having)

- [x] **Faker 原生日期区间**。六个日期入口已通过实际 HTTP、SQLite 工厂持久化与三语文档验收。 [工厂验收](audits/02-04/README.md#lr-03-faker-原生日期区间)

### 4. LR-04 核心服务与运行生命周期

- [ ] 类型化 flexible：验证 memory、独立字符串驱动、array、三库和单机 Redis 原子刷新、memo 双键失效、并发改写、删除、过期、重建、事务回滚和回调失败。[缓存账本](audits/06-04/lr-04-cache-native.md)

- [ ] 字符串缓存：验证无效 JSON 不切换后端，覆盖批量读取、pull 和 remember 重建。[缓存账本](audits/06-04/lr-04-cache-native.md)

- [ ] 故障转移：验证成员运行期替换前后的读写、锁归属、重建链及循环保护。[缓存账本](audits/06-04/lr-04-cache-native.md)

- [ ] 类型化缓存：验证具名 memo 句柄跨作用域隔离、写入失效和锁克隆的所有权、续租与释放。[缓存账本](audits/06-04/lr-04-cache-native.md)

- [ ] 待实测客户端 DNS／TLS 与延迟解码、邮件短信拒绝和故障转移、三库 SQL 脱敏和错误码、HTTP 父链路、健康检查、客户端重试、缓存、Redis、命令与调度、同步队列、普通及隔离 Worker 重试、字段过滤、默认关闭、显式提供器、OTLP 自动导出、配置缓存、与 New Relic 组合和失败退出。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)
- [ ] 待实测 HTTP／Artisan／Worker 默认通道切换、缓存重配、堆叠输出独立 span 过滤、分输出后台写入与退出排空、队列满和写入失败、log 门面、自定义层、宿主已有订阅器。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] Registrar 路由和中间件待实测多扩展顺序、HTTP 内核提前创建、API 前缀与健康路径覆盖、资源、冲突、route:list 和路由缓存。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] db::Migrations 与 Registrar::migrations 待三库实测扩展追加、重名失败、Artisan 状态与回滚、包覆盖规则及测试库构建标识。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] Registrar::events 和 with_events 待实测 Provider 启动事件、显式监听和自动发现顺序、重复发现、队列监听器和跨应用隔离。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] LR-04 使用实际 API 验证自定义缓存工厂的 503 和 Retry-After: 30、普通后端错误的 500 及重试成功路径。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] LR-04 实测首次读写或加锁超时后工厂只创建一次、并发等待、失败后重试、循环依赖和应用释放。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] LR-04 验证故障链并发恢复、冷却和事件去重、值错误透传、最后成员失败及锁操作不切换。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] LR-04 验证 StoreDefinition::config() 替换内置驱动、非序列化 DriverSettings、类型不匹配、配置缓存拒写、JSON 往返、环境覆盖、Redis 锁连接、跨来源故障转移和自定义工厂。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] LR-04 三库验证数据库缓存配置、亚秒清理间隔、禁用清理、事务内锁可见性、回滚后锁和值的差异及 SQLite 单写者行为。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] LR-04 验证类型化普通写、批量、计数、清空和 flexible 刷新使同一作用域的 memo 命中与未命中失效，覆盖跨请求复用与并发读写。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] LR-04 实测 memory 的冻结时钟、过期扫描、清空保锁、克隆共享和计数器，覆盖 CacheManager::store 新旧入口、空名称、维护模式、队列唯一锁及故障转移。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] Registrar::cache 待实测字符串 Store、ErasedStore、运行期替换与旧句柄、名称枚举、共用后端的键与锁前缀隔离、旧 extend_value、批量、比较交换、discard、add_to_integer、首次标签访问、记忆缓存、cache:clear --tags、预设锁重试间隔、首次并发操作、工厂重试、循环依赖、故障转移和锁恢复。 [开发记录](audits/06-04/lr-04-cache-native.md)

- [ ] Registrar::sessions 与 MemoryStore 待实测 HTTP 跨请求复用、身份更新、加密、并发注销、工厂重试、时间推进和独立实例隔离。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] Registrar::mail 待实测首次发送、并发初始化、错误和 panic 后重试、组合与直接发送共享、清除缓存、Worker 和替身隔离。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] console::commands 待实测程序名、嵌套与跨应用隔离、定义副本和 CommandResult 非零退出码及错误传播；覆盖手写 Command、结构体宏注入和动态 ArtisanCommand 生成模板。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 实测双参数 with_commands 的配置读取和覆盖顺序、with_artisan_commands 生成清单、Commands::add 与结构体宏、扩展仅发现命令、HTTP 启动拒绝冲突、延迟服务与 ArtisanStarting 隔离。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] Artisan 待实测同 crate 重名、重复发现、跨 crate 覆盖、显式替换、无效 Clap 定义及注册失败后的缓存行为。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 周期任务及 Artisan 待实测分组检查、跨组冲突、缺失依赖、嵌套参数别名、迁移／填充／密钥生成 -n 前后置和程序化调用。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 短信及哈希待实测 SMS_SENDER 优先级、默认发送方、自定义驱动、队列 Worker、bcrypt 边界与执行预算。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 广播待实测默认连接、未注册驱动、普通与类型化事件分别覆盖连接和队列、立即广播及 Worker 投递。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 邮件及 Pennant 待实测组合邮件器、自定义传输、队列优先级与 Worker、功能表跨组覆盖和存储错误。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 缓存和会话驱动启动校验已开发，待实测故障转移链、大小写匹配、应用自定义工厂和 memory 跨请求会话。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 搜索、队列和工作流驱动已接入启动错误分类，待验收自定义 Provider 延后注册、错误配置、Artisan 与 Worker 启动。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] try_create 已预检显式环境和数据库刷新，boot 已区分队列驱动错误。待验收配置复用、环境切换和刷新保护，继续核对其他启动错误。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 应用构建已接入多组迁移和重名检查，待验收三库 Artisan、路径筛选及扩展迁移覆盖，继续对齐启动错误分类。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

- [ ] 签名视频回调验证首次缺失与更新后消失、清理、重号、归属变化、正常竞争及迟到诊断的 Worker 结果。 [开发记录](audits/content-moderation/README.md)
- [ ] 审核回调与 Hive 提示三库实测复核后写入前的任务号变更、同账号重号、跨账号同号、清理标记生效和到期。 [开发记录](audits/content-moderation/README.md)
- [ ] Hive 查单提示覆盖入队后新增重号、清理标记、正常提前查单和重复消费，验证审核状态与查单时间。 [开发记录](audits/content-moderation/README.md)
- [ ] Webhook 原始方法与请求目标预算已开发，待实测控制器和手动处理器的方法覆盖、431／414／413／400、拒绝观测及拒绝后无验签、无提示、无收件和无派发。 [开发记录](audits/webhooks/receiver.md)

- [ ] 阿里云点播回调严格表单解码已开发，待集中验收重复 Content-Type、无效转义、无效 UTF-8 与合法加号编码。 [开发记录](audits/content-moderation/README.md#aliyun-video-callback)

- [ ] 搜索队列同步已接入实际连接及替身拦截，待验收同步连接、回滚、长窗口派发失败恢复与 Worker 去重。 [开发记录](audits/06-04/lr-04-workflows.md)

- [ ] 搜索自动同步已接入类型化事件，待验收普通保存、计数器、静默范围、回滚、软删除恢复与独立 Worker。 [开发记录](audits/06-04/lr-04-workflows.md)

- [ ] 模型生命周期事件、队列恢复、类型化替身与显式事务派发已开发，待集中验收无监听器记录、嵌套事务、空更新、删除和 Worker 缺行恢复。 [开发记录](audits/06-04/lr-04-workflows.md)

- [ ] 类型化队列监听器已对齐事件级 at_dispatch，待集中验收事务提交、回滚和独立 Worker。 [开发记录](audits/06-04/lr-04-workflows.md)

- [ ] storage 默认盘和具名盘已接入限量读取、JSON、路径、本地增量列举、S3 目录、文件流、元数据、跨盘传输、上传、签名 URL、HTTP 文件响应、原生范围读取、manager、build 和配置总入口，默认及显式挂载、读穿盘和自定义流元数据已接入，FakeDisk 与 ManagedCloudDisk 已开发，已接入应用路由优先、最长挂载前缀和严格到期秒校验，待集中验收。 [开发记录](audits/06-04/lr-04-storage.md)

- [ ] 类型化缓存读写、计数器、flexible、锁及取消时等待事务提交、cache:prune、数据库自动清理及毫秒过期已接入，待集中验收。 [开发记录](audits/06-04/lr-04-cache-native.md)

- [ ] Queue 总入口、数据库、Redis、批次、失败任务、SQS 与 Cloud 设置已开发，待集中验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

- [ ] 队列自定义连接设置、异步工厂、启动检查、清空与类型投影已接入，待验收独立扩展与 Horizon。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

- [ ] 队列提交后派发和调度器借用任务入口已开发，待集中验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

- [ ] 队列启动配置和重复注册校验已开发，待集中验收 HTTP、Artisan 和 Worker。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

- [ ] SQS 去重入口与类型化超时错误已开发，待集中验收批次回调、嵌套传播和重启恢复。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

- [ ] 独立任务批量派发已接入，待集中验收。 [开发记录](audits/06-04/lr-04-queue-bulk.md)

- [ ] 队列状态计数及过期租约分类已开发，待集中验收。 [开发记录](audits/06-04/lr-04-queue-sizes.md)

队列模型的来源连接已通过 SQLite、PostgreSQL、MySQL 独立 Artisan Worker 验收。 [队列模型验收](audits/laravel-rust-v030-delta.md#队列模型的来源连接)

- [ ] **上游追踪跨度命名**。邮件与短信、Redis 原生命令及管道、数据库查询、缓存仓储、HTTP 客户端与服务端、队列、周期任务、工作流、Artisan、调度及日志和 OTLP 输出字段已定向验收。服务端和出站流式正文已通过独立 OTLP 消费者。Redis 集群重定向、队列阻塞等待和订阅边界已通过 Redis 8.12.0 定向验收。长驻命令和后台调度子进程的跨度边界已通过实际 Artisan 与本地 OTLP 验收。托管监控服务与最终制品归发布复验。 [后台调度子进程跨度](audits/laravel-rust-v030-delta.md#后台调度子进程跨度) · [长驻 Artisan 命令跨度](audits/laravel-rust-v030-delta.md#长驻-artisan-命令跨度) · [Redis 集群重定向与阻塞消费者](audits/laravel-rust-v030-delta.md#redis-集群重定向与阻塞消费者) · [出站 HTTP 流式正文跨度](audits/laravel-rust-v030-delta.md#出站-http-流式正文跨度) · [HTTP 响应正文跨度](audits/laravel-rust-v030-delta.md#http-响应正文跨度) · [日志与 OTLP 输出](audits/laravel-rust-v030-delta.md#日志与-otlp-输出) · [邮件与短信跨度](audits/laravel-rust-v030-delta.md#邮件与短信跨度) · [Redis 命令跨度](audits/laravel-rust-v030-delta.md#redis-命令跨度) · [数据库查询跨度](audits/laravel-rust-v030-delta.md#数据库查询跨度) · [缓存仓储跨度](audits/laravel-rust-v030-delta.md#缓存仓储跨度) · [出站 HTTP 跨度](audits/laravel-rust-v030-delta.md#出站-http-跨度) · [Artisan 与调度任务跨度](audits/laravel-rust-v030-delta.md#artisan-与调度任务跨度) · [队列任务跨度](audits/laravel-rust-v030-delta.md#队列任务跨度) · [HTTP 请求跨度](audits/laravel-rust-v030-delta.md#http-请求跨度) · [周期任务和工作流跨度](audits/laravel-rust-v030-delta.md#周期任务和工作流跨度)

- [ ] **Worker 关停时的领取交接**。SQLite、PostgreSQL、MySQL、Redis、SQS、Cloud Agent、Beanstalkd、故障转移和自定义驱动已通过本地 Worker 验收。跨平台、真实 AWS 和托管 Agent 归最终发布验收。 [数据库验收](audits/laravel-rust-v030-delta.md#worker-关停时的数据库领取) [Redis 验收](audits/laravel-rust-v030-delta.md#worker-关停时的-redis-领取) [SQS 和 Cloud Agent 验收](audits/laravel-rust-v030-delta.md#worker-关停时的-sqs-与-cloud-agent-领取) [扩展驱动验收](audits/laravel-rust-v030-delta.md#worker-关停时的-beanstalkd故障转移和自定义领取)

- [x] **类型化链内批次路由**。显式连接与队列继承、覆盖隔离及 `QueueFake` 嵌套视图已通过 SQLite 和 Docker MySQL／PostgreSQL 联用 Redis 的 Artisan Worker 验收。 [验收记录](audits/laravel-rust-v030-delta.md#类型化链内批次路由)
- [x] **工作流批量取消筛选上限**。三库实际 Artisan 验证 `--limit` 仅计入符合筛选条件的未结束运行。 [验收记录](audits/laravel-rust-v030-delta.md#工作流批量取消的筛选上限)
- [x] **工作流取消后的在途步骤**。三库 Worker 在取消跨越续期周期时完成两个在途步骤，并停止后续推进。 [验收记录](audits/laravel-rust-v030-delta.md#工作流取消后的在途步骤)
- [x] **工作流提前唤醒重新入队**。三库 Worker 实测提前收到原定唤醒任务后按原定时间重新派发，并在到期后完成运行。 [验收记录](audits/laravel-rust-v030-delta.md#工作流提前唤醒重新入队)
- [x] **Redis 延迟取整和取消领取恢复**。Docker Redis 8 验证实际分值、HTTP 派发、链式后继及 Artisan Worker 到达运行时限后的任务恢复。 [验收记录](audits/laravel-rust-v030-delta.md#redis-延迟取整)
- [x] **SQS 多段延迟**。实际 SDK HTTP 请求、普通 Worker、Unix Socket Agent 和 ElasticMQ 定向回归已验。真实 AWS 与托管平台复验归 REL-V01。 [验收记录](audits/laravel-rust-v030-delta.md#sqs-多段延迟)

- [ ] **依赖与范围**。依赖 LR-01 的配置、容器和进程入口。涉及事务、共享状态或持久化任务时使用 LR-03 对应契约。按调用链核对缓存、存储、事件、队列、调度、广播、通知、邮件、Slack、短信、HTTP 客户端、进程、哈希／加密、日期／字符串／Lottery、错误／日志／Tracing 和渲染。先确定 Context、Task、Workflow、Inertia、Head 的本地对应和缺口。
- **验收标准**。从应用、独立 Worker 和 Scheduler 验证提交后派发、重试、失败恢复、作用域隔离及正常关停。共享缓存按 Redis、database、file 覆盖；视图及前端入口验证真实渲染响应和所支持的协议；持久任务覆盖暂停、恢复和重复执行。

- [x] **调度登记入口**。属性宏、Registrar 调度、聚合发现、带最终配置的 Builder、类型化回调、钩子、队列任务、调度命令和类型化过滤条件均已通过 WSL2 定向验收。 [调度登记验收](audits/laravel-rust-v030-delta.md#provider-与-builder-调度登记) [聚合发现验收](audits/laravel-rust-v030-delta.md#聚合-registrar-发现) [类型化回调验收](audits/laravel-rust-v030-delta.md#类型化调度回调) [类型化钩子验收](audits/laravel-rust-v030-delta.md#类型化调度钩子) [类型化队列调度验收](audits/laravel-rust-v030-delta.md#类型化调度队列任务) [调度命令验收](audits/laravel-rust-v030-delta.md#调度命令与字面参数) [调度过滤条件验收](audits/laravel-rust-v030-delta.md#类型化调度过滤条件)

- [x] **调度运行机制**。到期任务默认并发、`blocking()`、调度组继承、子分钟任务重复边界、失败退出码、每分钟独立子进程及统一应用关停已通过实际 Artisan、Docker Redis、Telescope 和三语验收。最终平台组合归 REL-V01。 [调度运行验收](audits/laravel-rust-v030-delta.md#调度并发与阻塞任务) · [调度命令验收](audits/laravel-rust-v030-delta.md#调度退出状态与每分钟进程)

- [x] **SQLite Worker 回归（WSL2）**。完整 Worker 用例修复 `queue:failed --json` 测试运行器前缀解析后连续两次通过，覆盖 `queue:restart`、`JobPopped` 拒绝后的重试及条件释放的重新领取。 [运行记录](audits/02-01/README.md#lr-03-作用域内的默认连接)
- [ ] **Context**。原生类型化数据、公开及隐藏字段和捕获作用域通过实际 HTTP、日志和任务消费者及三语验收。`once` 和 `once_for` 通过 HTTP、应用作用域、并发等待、错误缓存及取消和 panic 重试。属性宏和捕获变量编译负例已通过。Application::scope 独立生命周期、HTTP 作用域切换、数据库默认连接和 RunsJobs 回归已通过。跨应用、独立 Artisan／SQLite Worker 已实测。应用部件的实际公开入口、最终平台组合和 macOS 复验仍待完成。 [原生 Context 验收](audits/06-04/lr-04-workflows.md#原生-context-数据与作用域)
- [ ] **Strings**。原生 `Str` 的 44 个方法、五个生成函数与 Prelude 已通过 HTTP、既有字符串回归及三语验收，macOS 和最终组合待复验。 [字符串验收](audits/07-01/README.md#lr-04-rust-原生字符串)

原生缩写单复数和缩进换行已通过应用 HTTP、Doctrine 多语言回归和三语文档检查。 [缩写与换行验收](audits/laravel-rust-v030-delta.md#原生字符串的缩写与换行)
- [ ] **Decimal**。原生公开类型、方法、转换与运算已核对，Serde f32 入口及格式校验通过 HTTP、数值规则与三语回归，macOS 与最终组合待复验。 [Decimal 验收](audits/07-01/README.md#lr-04-原生-decimal)
- [ ] **SMS**。原生直接发送、E.164 和具名 profile 通过 HTTP、供应商协议回归及三语验收。原生队列的事务、加密及独立 SQLite Worker 已通过。已校验 Sms 类型及应用级 Fake 已通过事务与跨应用回归。Telnyx 与稳定消息 ID 通过回环 HTTP 协议验收。原生 Telnyx 独立 Worker 重投递及幂等状态已实测。发送方默认值和应用上下文外行为通过专项回归，真实供应商账号与最终平台仍待验收。 [短信验收](audits/06-06/README.md#lr-04-原生短信直接发送)
- [ ] **Lottery**。固定原生布尔入口和应用级测试控制已通过 HTTP、会话清理及三语检查，固定 feature flag 消费者已通过三库。macOS 本机复验待执行。 [抽样验收](audits/07-01/README.md#lr-04-应用级概率抽样)
- [ ] **Time**。原生 UTC 时钟、Jiff 类型导出、Prelude 的 `ToSpan`、`Dates`、`ExactDuration`、`Moment` 和应用原生时间位移已通过 HTTP 和既有测试时钟回归。队列派发、任务链、任务释放、任务超时与退避参数、邮件及通知原生时间参数通过三库与 Worker 验收，Blade 日期辅助入口通过实际 HTTP 渲染，缓存 TTL、锁参数及应用时钟控制过期通过文件与三库验收，Redis 服务端过期和原生时间命令已验收。HTTP 超时及类型化 CacheHeaders 原生时间参数通过实际 TCP 和 Inertia 页面验收，Process 原生超时及停止宽限通过实际子进程和进程池验收，调度互斥租期通过 Redis 与 Artisan 验收，UTC 时间窗口、分钟、小时、星期和日历频率通过实际 Artisan、调度组及三语文档验收，SSE 原生保活及应用日历通过流式 HTTP 响应验收，文件系统临时链接原生时间通过实际本地 HTTP 和 SeaweedFS 4.53 S3 上传下载验收。相对重试期限和释放前期限预判已通过三库与 Worker 初验，Redis、Beanstalkd 与 ElasticMQ SQS 重投递已复验，显式重试已通过三库，批量派发已通过三库、Redis、Beanstalkd 与 ElasticMQ SQS，托管 AWS 待专项复验，继续核对其余时间参数及外部缓存驱动专项。 [时钟验收](audits/07-01/README.md#lr-04-原生-utc-时钟) 普通日期上下限、时区差值失败和原生时长越界已通过 HTTP 及三语验收。 [取值边界验收](audits/07-01/README.md#日期与时长的取值边界)
- [ ] **持久化 Workflow**。按固定上游核对声明和启动、三库 Store、步骤重放、类型化等待和签名恢复、Artisan 运维及测试替身。沿用 Queue 和 Scheduler，实测独立 Worker 重启、重复唤醒、租约竞争和终态门禁。五表应用迁移宏已通过三库实际 Artisan 与三语文档验收，具名存储配置已通过 HTTP 与 Artisan 验收，内存 Store 已初步验收，具名解析及自定义工厂已通过 HTTP 验收，数据库 Store 创建、读取、领取、日志、续租、释放、等待及恢复值已实测通过三库，数据库 Store 完整 trait 与默认驱动、查询及终态操作已通过三库，公开运行快照、等待查询、取消事件和类型化 token 已通过 HTTP 消费者验收，Artisan 的 list/show/cancel/prune 已通过实际命令验收，运行状态机已初步通过 HTTP 步骤重放、等待恢复和终态事件验收，公开启动、类型化恢复与 SQLite Artisan Worker 已通过实际消费者验收，失败重试及丢失唤醒恢复已通过 SQLite Artisan Worker 验收，事务内启动与恢复的提交和回滚已通过 SQLite HTTP 与 Artisan Worker 验收，声明宏与类型化依赖注入已通过 HTTP 与 SQLite Artisan Worker 验收，启动上下文持久化及恢复隔离已通过 SQLite HTTP 与 Artisan Worker 验收，具名休眠、等待超时和 Inbox 顺序已通过 HTTP 与 Artisan 恢复命令验收，Scheduler 逾期恢复及 SQLite 真实延迟队列已通过实际 Artisan Worker 验收，SQLite、MySQL 与 PostgreSQL 独立 Worker 正常退出与重新启动已通过跨进程验收，三库异常退出、真实租约过期和并发故障恢复已通过实际验收，默认签名恢复路由已通过 HTTP 消费者验收，自定义响应及有效期已通过 HTTP 消费者验收，启动测试替身及事务、应用隔离已通过 HTTP 消费者验收，应用级工作流测试入口及替换、睡眠、重试、恢复和终态断言已通过实际消费者验收，Queueable 工作流模型恢复、启动替身与模型边界已通过三库实际消费者验收，Queueable 派生编译诊断已通过实际编译消费者验收，自定义恢复路由参数与类型化抽取通过 HTTP 消费者验收，默认注册名称与失败钩子注入已通过 HTTP 消费者验收，确定性约束及显式重试时间已通过应用测试运行器验收，唯一启动、自动 token 和终态清除已通过内存 Store 实际消费者与 Artisan 验收，对应数据库路径已通过 SQLite、MySQL 和 PostgreSQL 实际消费者验收，原生 Job 类型化运行入口已通过 HTTP 消费者与既有队列回归，Job 属性宏和同步派发已通过实际 HTTP 消费者和三语文档验收，持久化任务、事务及失败钩子已通过三库独立 Worker 验收，动态任务中间件已通过实际消费者和三语验收，函数中间件属性宏已通过编译诊断、实际消费者及三语验收，任务去抖最新 ID 已通过独立 Worker 与三语验收，最大等待、回滚、入队拒绝及同步派发已通过三库独立 Worker 消费者验收，文件缓存读写故障及被替代的重试任务已通过三库独立 Worker 消费者验收，中间件释放任务时保留最大等待窗口已通过三库实际消费者与三语验收，类型化任务链的单任务、元组、迭代器及链式去抖已通过三库 Artisan Worker 和三语验收，类型化 Attempt 动态链编辑、释放与编码失败已通过三库实际 Artisan Worker 和三语验收，类型化链终态回调及模型恢复已通过三库独立 Worker 与三语验收，类型化批次基础派发、事务与三类终态回调已通过三库 Artisan Worker 与三语验收，批次内类型化任务链的正常推进、独立队列与非法延迟已通过三库 Artisan Worker 和三语验收，类型化批次成员表、取消和允许失败的终态结算已通过三库实际 Artisan Worker 和三语验收，失败成员重试、恢复链步骤及成员表清理已通过三库 Artisan Worker 和三语验收，Attempt 动态新增批次成员及释放时取消已通过三库 Artisan Worker 和三语验收，链首与中间批次、空批次续链已通过三库 Artisan Worker 和三语验收，链内批次失败、允许失败和手动取消已通过三库 Artisan Worker 和三语验收，嵌套批次正常结算与父批次进度已通过三库 Artisan Worker 和三语验收，嵌套子批次失败后父批次结算与原始错误消息已通过三库 Artisan Worker 和三语验收，嵌套手动取消、父批次终态及回调已通过三库 Artisan Worker 验收，独立批次成员四进程并发结算和单次完成回调已通过三库 Worker 验收，动态链成员登记、前序 Worker 异常退出恢复、已结算成员重复交付、跨数据库与 Redis 子批次派发确认中断及成功、失败和取消子批次终态回调与续步恢复均已通过三库实际消费者验收。QueueFake 任务派发、选择性替换、模型快照、事务边界、批次查询与取消、任务链及回调断言、跨应用隔离与 Artisan 消费者均已实测，RunsJobs、TestJob、TestJobResult 和 TestCallback 的基础执行、批次副作用、模型恢复及缺失策略、错误类型、中间件及上下文隔离均已通过实际消费者验收，继续剩余队列公开契约与 LR-04 其他服务。类型化事件队列监听器及 Queueable 模型恢复、同步监听器注入、HTTP 与事务时机、同步监听器属性宏及显式 crate 发现、队列函数及 impl 属性宏的独立 Worker 处理，以及监听器延迟、去抖、注入、中间件和失败钩子均已实测，默认 app 发现和 with_events Builder 回调顺序已通过实际 HTTP 与事件清单回归，事件属性及派生宏编译诊断、后台派发事务边界与关闭超时均已通过专项消费者验收，真实 HTTP／Artisan 进程的后台等待及日志上下文已实测，后台监听器错误及 panic 原始诊断已通过异常处理消费者验收，正常 HTTP 服务共享关闭时限已通过实际进程验收，维护预渲染入口也已通过真实共享关闭期限验收，类型化广播派生、频道模板及即时／队列派发已实测，PendingBroadcast 选项、默认队列及 HTTP Socket ID 已实测，启停 Inertia feature 的实时属性广播已实测，类型化 EventFake 的事务、后台派发、类型选择、嵌套恢复和广播拦截已通过实际三库及 SQLite／Redis 完整回归，EventFake 的 HTTP／Artisan 跨应用隔离、非顺序释放、断言诊断和谓词重入已通过实际消费者验收，类型化 BroadcastFake 的广播元数据、真实监听器、事务提交与回滚、无投递、连接异常及嵌套恢复已实测，具名频道公开发送入口、事务提交与回滚、真实 HTTP Socket ID 和 Artisan Worker 投递已通过实际消费者验收，BroadcastFake 已通过独立应用、并发 HTTP、非顺序释放和 Inertia feature 组合验收，广播连接在派发时校验与固定，模型频道占位使用自定义路由键、私有字段及广播声明诊断已通过实际消费者和宏测试，类型化广播条件、载荷错误、驱动错误与本地监听器执行顺序已通过实际消费者回归，Task 的进程内有界并发、组合宏、非阻塞等待与 HTTP 504 超时已通过实际消费者，Task::background 的 HTTP 消费者、错误报告、关停等待与 503 拒绝已通过，后台事件的实际 HTTP／Artisan 进程回归通过，Ticks 注册、依赖注入、具名执行及无效间隔和缺失服务的启动拒绝已通过，HTTP 周期任务、Host、互斥周期及关停最终执行已通过真实进程，后台事件 HTTP／Artisan 回归通过，终端 Worker 与启用 with_ticks 的命令周期执行、Host 和关停最终执行已通过真实独立进程，进程原生 Process builder、应用路径与字面参数、结果成功判断已通过真实消费者，原生 ProcessFake 的应用隔离、嵌套恢复、命令引号、序列及超时失败已通过进程消费者和三语文档验收，原生 RunningProcess 的单次异步输出流、PID 保留、Unix 信号及 Artisan 实际 HTTP／CLI 回归已通过，原生 ProcessResult、ProcessFailed 与 ProcessTimedOut 已通过进程及应用错误转换消费者验收，原生 Process、Invocation 和进程替身的 Debug 公开契约及环境值和输入隐去已通过消费者验收，原生安静模式、流式输出、空闲超时及启动失败上下文已通过消费者验收，原生输出流及回调的 UTF-8 跨块字符和最终残留字节已通过真实进程消费者验收，原生进程错误调用位置已通过消费者验收，原生进程日志及运行任务上下文已通过消费者验收，原生进程替身已通过独立 HTTP 应用并发隔离验收，后台后代进程不会延迟正常返回，异步 booted 启动钩子、应用进程及失败门禁已通过消费者验收，继续剩余平台与进程契约。 [LR-04 Workflows](audits/06-04/lr-04-workflows.md)

SES v2 发件人显示名已通过实际 AWS SDK 和独立 Artisan 的回环协议验收。托管投递仍需发布环境的授权凭据与已验证发件身份。 [SES v2 发件人验收](audits/laravel-rust-v030-delta.md#ses-v2-发件人显示名)

依赖错误位置已通过 Windows 路径测试和应用 HTTP 验收。Windows 端到端组合纳入 REL-V01。 [依赖错误位置验收](audits/laravel-rust-v030-delta.md#依赖错误位置)

### 5. LR-05 可选扩展

- [ ] **依赖与范围**。依赖 LR-01 的包发现与资源发布。分别用 LR-02 的身份和 HTTP、LR-03 的模型和搜索、LR-04 的上下文和广播／队列契约支撑相应包。第一轮处理 Reverb、Scout、Pennant、Socialite，其余扩展按[专项优先级](#专项开发优先级)及各自账本收口。
- [x] **Fortify API 预设空前缀装配**。已通过空及多级前缀的真实 HTTP 消费者、完整用户套件回归、安装器和三语文档验收。 [用户套件账本](audits/user-auth-starter/README.md#lr-05-api-预设的根路径与-fortify-装配)
- [ ] **Scout**。模型分页计数、原始结果回调和模型查询回调已通过三库。正式应用已验证关闭、单独启用及与 Inertia 组合启用下的 Artisan 和包发现。原始结果分页、具名页码及 HTTP JSON 已通过三库。模型选择自定义引擎已通过三库和实际消费者。Scout 数据库文本驱动已通过三库、HTTP 和 Artisan。Scout 数据库向量已通过 PostgreSQL 与 MariaDB。PostgreSQL trigram 和 MySQL 全文选项已实测。`scout:index` 和 `scout:delete-index` 已通过 Artisan 和自定义引擎验收。Meilisearch 的文本检索、索引设置和软删除过滤已通过真实服务验收。语义与混合搜索和批量索引设置已通过真实服务验收。普通、分页和流式模型结果的 Meilisearch 命中元数据已实测，Typesense 文本、向量、混合搜索、节点切换和分组已实测，Turbopuffer 文本搜索已通过本地 HTTP 契约验收，向量、混合搜索、距离元数据和重试已通过本地 HTTP 契约验收。Algolia 文本搜索已通过本地 HTTP 契约验收，客户端回退、读写超时和 429 重试已通过本地双端点验收。 [Scout Algolia 主机回退验收](audits/02-04/README.md#lr-05-scout-algolia-主机回退与超时)Turbopuffer 与 Algolia 托管服务待授权密钥。 [Scout Algolia 验收](audits/02-04/README.md#lr-05-scout-algolia-文本搜索) [Scout Turbopuffer 向量验收](audits/02-04/README.md#lr-05-scout-turbopuffer-向量混合查询与重试) [Scout Turbopuffer 验收](audits/02-04/README.md#lr-05-scout-turbopuffer-文本搜索) [Scout Typesense 节点与分组验收](audits/02-04/README.md#lr-05-scout-typesense-节点与分组) [Scout Typesense 向量验收](audits/02-04/README.md#lr-05-scout-typesense-向量与混合搜索) [Scout Typesense 验收](audits/02-04/README.md#lr-05-scout-typesense-文本搜索) [Scout 命中元数据验收](audits/02-04/README.md#lr-05-scout-模型命中元数据) [Scout 语义搜索验收](audits/02-04/README.md#lr-05-scout-meilisearch-语义搜索与批量索引设置) [Scout Meilisearch 验收](audits/02-04/README.md#lr-05-scout-meilisearch-文本搜索) [Scout 索引管理验收](audits/02-04/README.md#lr-05-scout-索引管理命令) [Scout 全文与 trigram 验收](audits/02-04/README.md#lr-05-scout-全文选项和-trigram) · [Scout 数据库向量验收](audits/02-04/README.md#lr-05-scout-数据库向量引擎) · [Scout 数据库文本验收](audits/02-04/README.md#lr-05-scout-数据库文本引擎) [Scout 模型引擎选择验收](audits/02-04/README.md#lr-05-scout-模型引擎选择) · [Scout 模型分页验收](audits/02-04/README.md#lr-03-和-lr-05-scout-模型分页) · [Scout 原始分页验收](audits/02-04/README.md#lr-05-scout-原始分页)
- [ ] **Pennant 类型化特性**。数组和三库并发首次解析已实测，PostgreSQL 外层事务在冲突后可继续提交。已接入 ScopeKey、HasFeatures、flag、借用作用域及游客默认值。类型化替身、上下文缓存和批量加载已通过三库及 HTTP。按名查询、作用域 all 和批量修改已通过三库及 HTTP。公开存储驱动、外部特性和启动失败已通过 HTTP 与三库套件。类型化路由守卫已通过实际 HTTP 与独立编译验证。`ShareFeatures` 的跨作用域单批读取与 Blade 消费已通过实际 HTTP 验证。`feature:purge` 已通过实际 Artisan 和 HTTP 的存储一致性验收。类型化配置读取和注入、重复声明诊断已通过实际 HTTP、数据库与独立应用启动验收。 Prelude、可选作用域和按名写入的 HTTP 422 已通过实际 HTTP。应用建表宏、历史包迁移回滚和测试默认内存已通过实际 Artisan 与 HTTP。 特性依赖注入的具名诊断、HTTP 状态和响应头、失败重试与存储复用已验。 [Pennant 注入失败验收](audits/02-04/README.md#lr-05-pennant-注入失败与重试) [Pennant 应用迁移验收](audits/02-04/README.md#lr-05-pennant-应用建表与测试默认存储) [Pennant 公开入口验收](audits/02-04/README.md#lr-05-pennant-公开读取与按名错误) [Pennant 配置与启动验收](audits/02-04/README.md#lr-05-pennant-类型化配置与重复声明) [Pennant Artisan 清理验收](audits/02-04/README.md#lr-05-pennant-artisan-类型化清理) [Pennant 请求共享验收](audits/02-04/README.md#lr-05-pennant-请求共享与-blade-消费) [Pennant 路由守卫验收](audits/02-04/README.md#lr-05-pennant-类型化路由守卫) [Pennant 公开存储验收](audits/02-04/README.md#lr-05-pennant-公开存储注册与外部特性) [Pennant 按名与批量修改验收](audits/02-04/README.md#lr-05-pennant-按名查找和批量修改) [Pennant 替身与批量加载验收](audits/02-04/README.md#lr-05-pennant-替身上下文缓存和批量加载) [Pennant 类型化验收](audits/02-04/README.md#lr-05-pennant-类型化声明和作用域) [Pennant 并发验收](audits/02-04/README.md#lr-05-pennant-并发首次解析)
- [ ] **Socialite**。普通与 Inertia 跳转、类型化配置及 OAuth2 核心流程已通过实际应用入口验收。原生 Google／Microsoft OIDC 与 `Tokens::id_token` 已通过 HTTP 路由和签名回调。原生测试替身已验收跳转、回调、取消、应用隔离和释放恢复。加密令牌通过实际 OAuth2 回调写入及三库读回验收。真实供应商登录待测试账号。 [令牌加密持久化验收](audits/02-04/README.md#lr-05-socialite-令牌加密持久化) · [原生测试替身验收](audits/02-04/README.md#lr-05-socialite-原生测试替身) · [原生 OIDC 验收](audits/02-04/README.md#lr-05-原生-google-与-microsoft-oidc) · [原生授权验收](audits/02-04/README.md#lr-05-socialite-原生-oauth2-授权与回调) · [跳转验收](audits/02-04/README.md#lr-05-socialite-的-inertia-授权跳转) · [配置验收](audits/02-04/README.md#lr-05-socialite-类型化-oauth-客户端配置) · [供应商名称验收](audits/02-04/README.md#lr-05-socialite-的类型化供应商名称)
- **验收标准**。逐包核对公开类型、配置和消费者，验证 feature 关闭、单独和相关组合启用，检查资源发布、配置缓存及迁移。从 HTTP、Artisan、Worker 或协议客户端运行适用路径，覆盖鉴权失败、状态隔离、错误传播和恢复；保留外部服务未验项。

### 6. LR-06 三语文档与交付准备

- [ ] **依赖与范围**。随 LR-01 至 LR-05 逐项记录实际行为，对照 v0.3.0 的 68 个入口核对等价性和缺口。最终交付组合依赖适用批次闭合。
- [x] **三语 Upgrading 和源码升级技能**。三语导航、Windows 和 WSL2 文档定位，以及源码 Artisan 路由命令通过定向验收。 [验收记录](audits/laravel-rust-v030-delta.md#三语升级指南和骨架技能)
- **验收标准**。简中、繁中和英文的章节、命令、配置与支持边界一致。运行相关教程与生成模板，完成三语内容、链接、站点构建和浏览器检查；固定提交、锁文件、目标和 feature 后进入 [REL-V01](#平台与发布条件)。
- **链接验收进度**。历史 67 章的三语目标和 v0.3.0 新增的 Upgrading 入口均已核对。浏览器 scope 检查在两个站点前缀中核对正文指向导航章节的片段。逐章契约与示例继续使用各批消费者证据。 [三语导航账本](audits/laravel-rust-navigation.md)

## 待认领的缺口

以下项目尚未在项目账本确认承接记录。接手前核对[当前交接](current.md)与专项负责人，认领后登记承接范围及外部条件。

| 待认领范围 | 接手入口 |
| --- | --- |
| LR-01 之后的对齐工作 | [LR-01 至 LR-06](#laravel-rust-对齐开发与接续)。LR-01 P0 至 P2 的当前平台验收已记录。LR-02 及以后以实际交接、账本和工作区为准。 |
| 最终快照、发布回归与目标平台 | [REL-V01、Windows 矩阵与分发](#平台与发布条件)，结合已验制品确认剩余真机路径。 |
| 剩余真实供应商及正式部署条件 | [真实服务验收](#external-acceptance)与[供应商专用能力](#供应商专用能力)，按授权身份、目标环境及协议逐项复验。 |

业务容量、跨主机性能压测、数据库与 Redis 集群扩容性能及 Laravel／Loco 性能对比按用户决定暂缓。现有功能回归和故障恢复验收按各自条目执行。

## 专项开发优先级

同一优先级内按实际依赖安排，各专项沿用既有编号与验收清单。需要真实账号、跨主机环境或发布制品的项目可先完成本地可控路径。

| 优先级 | 专项与依赖 | 验收标准 |
| --- | --- | --- |
| 最高 · 共享接缝 | **WH-00 Webhook**。先收口可供内容审核使用的可靠接收，再推进剩余发送与运维。依赖 HTTP／签名、数据库、队列、锁和 Storage。 | 按 WH-V01 至 WH-V27 关闭适用项。HTTP、Artisan、独立 Worker 与 Scheduler 验证签名、隔离、去重、重试、重放、共享附件及失联恢复；同一实现通过单机和真实跨主机共享后端功能验收。[Webhook 计划](plans/webhooks.md) |
| 高 · 联合验收 | **CM-00 内容审核**。外部驱动与提交／查单可继续核对；回调联调依赖 WH-00 的可靠接收和待关联恢复。 | 按 CM-V01 至 CM-V19 核对阿里云、腾讯云、Sightengine、Hive 的支持矩阵和独立驱动。验证文本／图片／视频、伪造或提前回调、跨进程恢复、父子终态与发布门禁。记录真实账号上的模态、回调及结果证据。[内容审核计划](plans/content-moderation.md) |
| 高 · 可并行 | **E07 AI SDK 与模型网关**。先接续 G04／G22，复用已验的持久响应、资源归属、计量和结算；再按 SDK、网关及账务清单处理其余协议与供应商能力。 | HTTP／SSE 和实际消费者覆盖后台流式创建、按游标续读、断流、重启、重复终帧和费用快照；按实际影响对三库验收归属、持久状态与结算，并逐家登记真实权限和账单证据。[AI 专项待办](audits/ai/todo.md) |
| 常规 · 可并行 | **Tinker**。正式应用适配依赖 LR-01 的容器与 Console 入口。Windows x64 标准 Release 在发布阶段验证。 | 通过正式应用入口使用服务和已注册命令，覆盖表达式只求值一次、退出码、命令允许清单、模型事务及终端行为。[Tinker 验收范围](plans/tinker-native-repl.md#正式交付与验收) |
| 常规 · 可并行 | **Pulse、Telescope、Horizon**。依赖相应数据库／Redis 和 LR-04 的日志、事件、任务与关停契约。 | 按账本实测 Pulse Recorder／面板、Telescope Watcher／查询和 Horizon 真实 Redis 的 Worker、选主、恢复与排空。目标 Redis、服务管理器与最终制品随发布验收。[观测扩展账本](audits/extension-parity.md) |
| 条件性 · 上游或发布 | **PCRE2 与 New Relic**。PCRE2 等固定上游提供等价接口；New Relic 实机需要授权租户及目标制品。 | 替换 PCRE2 补丁前复验受影响的选项、许可及三语支持矩阵。New Relic 核对真实摄取、NRQL、APM、错误及日志页面。[PCRE2 待办](#laravel-对齐后续边界) · [供应商验收](#供应商专用能力) |

## Laravel 对齐后续边界

- [ ] **Artisan 剩余 16 项占位命令去留评估。** 已验收应用摘要、数据库与单表检查、会话清理、中间件生成共 5 项。剩余 3 项按需评估，另有 13 项已有替代入口。决策前保留命令及别名，按开发者确认的范围验收列表、帮助、退出码和扩展组合。[专项计划与逐项建议](plans/artisan-planned-commands.md) · [验收账本](audits/00-03/README.md)

原 PHP 优先的候选账本已归档，保留已有证据和用户确认的专项要求。旧 Validation／PCRE、TestResponse、Query／ORM 和日期余项按所属契约归入上方各批。先按 Rust 源码与测试重新裁决，Rust 未定义的部分再核对适用的 PHP 契约。
- [ ] **Tinker 正式应用适配入口及 Windows x64 标准 Release**。Artisan 核心 43 节、Controllers 30 节保留已有证据。Tinker 从 `41925919f` 后的最新源码接续，普通表达式单次求值、命令允许清单、应用闭包命令和 SQLite 模型事务已有 Windows 实测。余项见[接续计划](plans/tinker-native-repl.md#正式交付与验收)与[当前交接](current.md)。

- [ ] **PCRE2 补丁上游跟进**。截至 2026-11-28，crates.io 最新仍为 0.2.11。固定上游源码还缺本地补丁提供的 anchored、caseless_restrict、dollar_endonly、duplicate_names、never_backslash_c、no_auto_capture 和 ungreedy。待上游提供等价接口后移除补丁，复验全部受影响选项及三语支持矩阵。分发时复核 MIT／Unlicense 选择和 notice。[固定上游 RegexBuilder](https://github.com/BurntSushi/rust-pcre2/blob/9f269262a71d88605c67bd3fcc8633970aa6ad81/src/bytes.rs)

## Webhook独立扩展（持续实施中／完整收发未闭合）

- [ ] **WH-00 Webhook接收／发送独立扩展与成熟完整能力（实施中）**：接续[Webhook开发计划](plans/webhooks.md)。用户要求独立实现Spatie Webhook能力并完整补齐计划；以固定Spatie Client／Server全部公开类型／配置为对照，分别规划openrust-webhook-client接收与openrust-webhook-server发送。WC-01至WC-13、WS-01至WS-12及其他公开入口均须逐项裁决／验收，含原始载荷／附件、多配置路由、自定义验证器／Signer／Profile／Response／Job／Backoff、同步／异步／条件派发、TLS／mTLS／代理、事件、可靠持久化／去重／重试／重放、端点／订阅、限流／清理／可观察性。按WH-00至WH-07实施，WH-V01至WH-V27验收；Svix等外部后端／FIFO／独立UI另列WH-08条件性后续，不冒充原生已完成。内容审核复用接收包而非再建inbox，Pay／Cashier事务与公开契约保留。七项Webhook审计欠缺已按WD-01至WD-07补齐决定：信任分类／Deferred、当前端点许可、统一领取令牌、有界原子扇出、人工重放代次／预算及首次发送安全门禁，详见计划第13节。用户另明确客户端与服务端均须同一套实现支持单机和集群，计划第14节已明确共享数据库／Queue／锁／限流／Storage、双拓扑与故障／扩缩容验收，集群不是WH-08后续项；完整收发与双拓扑验收仍未完成。用户现已启用持续目标并授权实现；两包配置、签名、退避、扩展契约、四种启用组合及HTTP／Artisan／三库Worker基础已验，详见[实施记录](audits/webhooks/README.md)及[逐类型清单](audits/webhooks/contracts.json)。手动Processor、按范围隔离的原文接收记录与独立Worker读取已验，见[接收记录批次](audits/webhooks/receiver.md)；[公开路由与具名工厂](audits/webhooks/routes.md)已通过三库HTTP／Artisan／Worker及缓存门禁；[解析载荷和数据库附件读取](audits/webhooks/payload.md)已接入；[原生初始化](audits/webhooks/installation.md)及[迁移发布](audits/webhooks/migration-publication.md)已接入；[已安装应用双协议收发](audits/webhooks/installation.md#installed-roundtrip)通过原生 HTTP、Artisan 和独立 Worker；附件跨主机共享磁盘及远端驱动／[原生处理 Job](audits/webhooks/jobs.md)剩余生命周期门禁与跨后端恢复。已接入[同库原子入队](audits/webhooks/atomic-enqueue.md)和[接收 Worker 租约](audits/webhooks/processing-lease.md)，并经三库并发进程与崩溃重领验收。已接入[已验签事件去重](audits/webhooks/verified-event-deduplication.md)。[同库持久 Deferred](audits/webhooks/deferred-processing.md)已接入。[逐次领取审计和旧 Worker 写回隔离](audits/webhooks/processing-attempts.md)已验，已接入[关联就绪主动唤醒](audits/webhooks/deferred-wakeup.md)。已接入[无稳定 ID 的摘要窗口去重](audits/webhooks/body-deduplication.md)和[接收记录保留期清理](audits/webhooks/retention.md)和[通用模型清理入口](audits/webhooks/retention.md#model-prune)均已接入，另补[逐实例清理钩子和失败报告](audits/webhooks/retention.md#prunable)与[批量清理及 PostgreSQL 分区边界](audits/webhooks/retention.md#mass-prunable)。已接入[无签名查单提示](audits/webhooks/unverified-hints.md)，Hive 领域消费者及[有界提示清理](audits/webhooks/unverified-hints.md#lookup-retention)已验，多主机仍待验收。已接入[验签判定审计与清理](audits/webhooks/verification-evidence.md)。已接入[私有 Storage 附件引用](audits/webhooks/attachment-storage.md)及[过期对象清理与暂存补偿](audits/webhooks/attachment-cleanup.md)。[接收提交后的持久派发恢复](audits/webhooks/dispatch-recovery.md)已接入。[入列后丢失任务的有界补派](audits/webhooks/processing-recovery.md)已接入。[跨队列后端的持久业务延期](audits/webhooks/durable-deferred-recovery.md)已接入。[耗尽诊断与受控接收重放](audits/webhooks/manual-replay.md)已接入。[发送 Builder 快照与 HTTP 固定目的地](audits/webhooks/send-builder.md)已接入。[发送持久领取与首次安全投递](audits/webhooks/first-delivery.md)已接入；[Builder 派发和发送事件](audits/webhooks/dispatch-events.md)已接入；[出站定时恢复](audits/webhooks/outbound-recovery.md)已接入；[具名发送 Job 扩展](audits/webhooks/custom-job.md)已接入；[错误契约与持久序列化](audits/webhooks/errors.md)已核对，并补发送 Job 未注册时的拒绝门禁；[出站人工重放](audits/webhooks/outbound-replay.md)已接入；[端点当前版本许可](audits/webhooks/endpoints.md)已接入；[出站共享限额](audits/webhooks/delivery-limits.md)已接入；[订阅有界扇出](audits/webhooks/subscription-fanout.md)已接入；[出站 TLS 与客户端身份](audits/webhooks/outbound-tls.md)已接入；[具名 SOCKS5 出站代理](audits/webhooks/outbound-proxy.md)已接入；[出站诊断](audits/webhooks/outbound-diagnostics.md)已接入；[出站快照与尝试留存](audits/webhooks/outbound-retention.md)已接入；[共享发布正文回收](audits/webhooks/publication-retention.md)已接入；[出站业务保留](audits/webhooks/retention-hold.md)已接入；[幂等键与持久 ID](audits/webhooks/idempotency-identity.md)已分离；[幂等键到期释放](audits/webhooks/idempotency-expiry.md)已接入；[投递与发布历史回收](audits/webhooks/history-retention.md)已接入；[重放审计保留期](audits/webhooks/replay-retention.md)已接入；[固定地址 HTTP CONNECT](audits/webhooks/http-connect.md)已接入；[HTTPS CONNECT 独立信任](audits/webhooks/https-connect.md)已接入；[出站代理映射、排除列表与 IPv6](audits/webhooks/proxy-map.md)已验三库，外部代理及固定代理的明文 HTTP 目标仍开放；[出站事件的传输统计和失败类别](audits/webhooks/transport-events.md)已验三库，进程崩溃补记和外部拓扑单列；[可信旧版附件恢复](audits/webhooks/legacy-attachments.md)验证独立列优先和载荷回退，在线 JSON 保持原语义；[单次投递传输诊断](audits/webhooks/transport-diagnostics.md)补持久查询、迟到写回隔离与前版 Worker 接续；[接收 Worker 显式终态](audits/webhooks/processing-terminal-control.md)覆盖原生失败控制、成功保持与重复领取；[接收 Job 原生终态回调](audits/webhooks/processing-failed-hook.md)验证终态时机、当前重放许可和记录身份；[接收摘要和处理尝试分页](audits/webhooks/receipt-diagnostics.md)通过 HTTP、Artisan 和 Worker 三库验收；[已验签接收额度](audits/webhooks/verified-rate-limit.md)已验证数据库和 Redis 双节点共享、隔离、429 及缓存故障；[原生处理限流与并发锁](audits/webhooks/processing-middleware.md)已验证跨 Worker 释放和重领；[出站在途上限](audits/webhooks/delivery-concurrency.md)已在三库验证范围／端点竞争、预算回滚及崩溃恢复；[接收模型更新时间](audits/webhooks/receipt-update-time.md)补旧行、异常和 Worker 时间边界；[接收结果观察](audits/webhooks/receipt-observation.md)提供无敏感值的分类与耗时；[接收补派积压预览](audits/webhooks/dispatch-backlog.md)可按范围只读查询；[出站恢复积压](audits/webhooks/outbound-backlog.md)覆盖补派和收尾候选；[受信 HTTP 收件端固定 CONNECT](audits/webhooks/connect-http-origin.md)通过三库、代理 TLS 和 IPv6 验收；[自定义发送 Job 设置](audits/webhooks/job-options.md)可读取投递快照；[接收配置五类工厂名](audits/webhooks/config-factory-names.md)已有类型化读取及实际装配验收；原生安装装配已验；[五个目标的依赖许可及 ARM64 Release 镜像核对](audits/webhooks/artifact-licenses.md)已完成，其他发布制品另验；[单机与双节点拓扑](audits/webhooks/topology.md)已验五个本地组合；[共享后端断连](audits/webhooks/backend-interruption.md)已在双节点覆盖 PostgreSQL、MySQL 和 Redis；[共享 S3 附件](audits/webhooks/shared-object-storage.md)已通过同主机双节点验收；[双节点调度与授权故障](audits/webhooks/cluster-ownership.md)已验 Scheduler 退出、旧领取回归及端点和凭据失效；[两个实际版本滚动升级](audits/webhooks/rolling-upgrade.md)已在同主机补验；继续核对真实跨主机、托管对象存储、其余集群故障门禁和代理映射；不擅自部署／付费调用，每批实测HTTP／Artisan／Worker、三语及验收记录、本地提交，不推送。

## 内容安全与内容审核（实施中）

- [ ] **恢复调度稳定性**。默认栈与进度通知断连补派通过，独立数据库队列的授权、路由解码和队列派发失败诊断已通过三库复验。非注入失败未复现，后续若复现按阶段定位。 [三库复验](audits/laravel-rust-v030-delta.md#补派诊断三库复验)

- [x] **Sightengine 回调在当前框架上的复验**。三库通过验签、凭据轮换、Worker、提前回调关联和自动唤醒。 [本地复验](audits/laravel-rust-v030-delta.md#内容审核回调消费者复验)

- [x] **腾讯云和阿里云的本地回调恢复矩阵**。两家均通过 MySQL、PostgreSQL 的提前回调和自动唤醒，也通过 SQLite 配独立 Redis 的断连补派。 [六组回调复验](audits/content-moderation/README.md#腾讯云和阿里云回调的数据库与队列复验)
- [ ] **CM-00 文本／图片／视频内容审核（四家已确认，实施中）**：接续[内容安全开发计划](plans/content-moderation.md)。[工程核对和外部驱动验收](audits/content-moderation/README.md)已记录。[四家协议复验](audits/content-moderation/four-provider-recheck.md)覆盖12条文本／图片／点播路径并记录真实项目条件。用户已确认国内阿里云＋腾讯云、海外Sightengine＋Hive全部接入，并再次明确外部自定义驱动是必交付能力：独立crate实现公开契约，经Provider注册与具名配置走同一调用通道，无需修改框架枚举；验收包含部分能力、公开结果构造及异步任务跨进程恢复。其余采用计划建议：独立可选包、Manager／Provider／外部自定义驱动、强类型异步契约，复用HTTP Client／Storage／Queue，分离审核与发布，未完成／失败保持待审，Review交人工。按CM-00落实工程细节，再按CM-01至CM-05分批实施，CM-V01至CM-V19按共享／逐家能力分项验收；不能将Hive降为备选、只做文本就关闭全媒体范围或以共享Manager测试代替四家消费者。七项审计欠缺已按D-01至D-07补齐决策：配置／凭据版本绑定、可靠回调接收与提前通知补偿、父子任务终态、四家必需能力闭合、凭据引用与输出保护、有限限流／查询预算及批次顺序，详见计划第8节；用户随后要求独立Webhook扩展，接收基础按WH计划复用，CM-03依赖可靠接收接缝，联合消费者不设循环前置。持续目标已开始实施。外部驱动底座和阿里云／腾讯云文本及图片的本地协议验收已记录，Sightengine 与 Hive 的文本和视觉图片已通过本地协议验收。Hive 独立 OCR 已补验，阿里云、腾讯云及 Sightengine 点播已完成本地协议验收。四家驱动共用的[凭据挂载与修订](audits/content-moderation/README.md#credential-revisions)已通过缓存、HTTP、Artisan 和独立 Worker；[固定配置修订查单](audits/content-moderation/README.md#profile-revisions)已补验。[父审核与点播检查同库落单](audits/content-moderation/README.md#review-storage)已通过三库 HTTP、Artisan 和独立 Worker；[点播领取、送审与失联补偿](audits/content-moderation/README.md#submission-lease)已通过三库。[查单租约、持续预算和必检覆盖](audits/content-moderation/README.md#query-budget)已实测；[Scheduler 定时补派](audits/content-moderation/README.md#review-recovery)已通过数据库／Redis 队列；[Sightengine 账户回调验签与通用接收](audits/content-moderation/README.md#sightengine-callback-signature)以及[提前回调延期、关联和原任务查单](audits/content-moderation/README.md#sightengine-callback-association)已通过三库。[Hive V2 点播提交](audits/content-moderation/README.md#hive-video-submission)及[显式 V1 查单](audits/content-moderation/README.md#hive-video-summary)已通过三库本地协议验收，[点播 OCR 与语音](audits/content-moderation/README.md#hive-video-modalities)也已补验；[腾讯云 VM 点播回调](audits/content-moderation/README.md#tencent-video-callback)和[阿里云增强版点播回调](audits/content-moderation/README.md#aliyun-video-callback)已通过三库。[Hive 无签名查单提示](audits/content-moderation/README.md#hive-lookup-hint)已通过三库。[复合审核多项必检](audits/content-moderation/README.md#review-groups)已通过三库。[单项点播取消](audits/content-moderation/README.md#review-cancellation)已补验。[复合审核原子取消](audits/content-moderation/README.md#group-cancellation)已通过三库。[人工裁决与内容修订发布门禁](audits/content-moderation/README.md#review-decision)已通过三库。[查单 Retry-After](audits/content-moderation/README.md#query-retry-after)已通过三库。[共享账户速率](audits/content-moderation/README.md#account-rates)已通过三库。[账户在途租约](audits/content-moderation/README.md#account-in-flight)已通过三库。[Sightengine 短视频语音](audits/content-moderation/README.md#sightengine-short-speech)已通过三库。[迟到结果诊断](audits/content-moderation/README.md#late-video-notices)已通过三库。[Sightengine 长视频可信分段覆盖](audits/content-moderation/README.md#sightengine-speech-segments)已通过三库。[内容修订撤回门禁](audits/content-moderation/README.md#revision-withdrawal)已通过三库。[已撤回审核清理及回调关联](audits/content-moderation/README.md#withdrawn-review-purge)已通过三库。Hive 正式账号及公开回调、真实模态覆盖、其它回调及四家真实供应商验收继续推进。缺真实账号或合同的范围单列。机器翻译DRV-03、Lang Loader DRV-06与本计划独立；病毒扫描、PII、哈希、自托管、直播等不作为首版默认依赖。

- [x] **签名回调的本地装配与复验**。三家独立 Redis 队列通过 SQLite、PostgreSQL 和 MySQL 的签名接收、断连、延期唤醒、恢复 Artisan、Worker 关联与原任务确认。SQLite 的默认同库队列亦已复验。真实供应商回调继续按 CM-04 验收。 [三库联合验收](audits/content-moderation/README.md#signed-callback-redis-recovery)
- [x] **回调关联隔离**。按原审核的应用、租户、供应商和账号查找，其他账号的同号任务不影响关联。同账号重复记录保持歧义处理。三库、签名 Worker 和 Hive 查单提示通过定向验收。 [账号及任务隔离验收](audits/content-moderation/README.md#callback-account-isolation)
- [x] **提前回调自动唤醒**。已知供应商任务落库后按关联摘要定位已有接收记录。Sightengine 通过三库和独立 Redis 补派，阿里云和腾讯云通过 SQLite 签名回调验收。 [自动唤醒验收](audits/content-moderation/README.md#automatic-callback-wakeup)

<a id="e07-ai-handoff"></a>

## E07 AI SDK 与模型网关接续

- E07 未闭合条目移交独立对话。Windows 交接基线为 `e96e767b7`，共享工作区当时无未提交的 AI 改动，也未发现本批在途构建或后台夹具进程。以[专项待办](audits/ai/todo.md)为准，S13 和 S14 已闭合。S15 的 Windows 后台广播夹具使用 16 MiB 线程栈通过，默认栈开发夹具的两个子进程启动后未出站或写入完成标记，正式入口与 Release 待复验。夹具和日志位于 `target/tmp/ai-f03-1d24ab7ba/`，文件名以 `s15-background` 或 `s15_background` 开头。
- **当前停点。** Responses 压缩、持久响应、输入条目分页与后台 JSON 的提交、查询、取消及终态结算已完成本地三库验收。后台批次的 HTTP、Artisan、计量和预算证据见[网关账本](audits/ai/gateway.md#responses-后台执行与终态结算)。E07 保持未完成。
- [ ] **接续 G04。** 核对后台流式创建和 `GET /v1/responses/{response_id}?stream=true&starting_after=…` 续读。沿用归属标识及原尝试，验收断流、重启、重复终帧和原费用快照。处理无人查询或上游过期后的证据恢复，逐项裁决完成时间窗费率和其他上游资源引用。以[网关逐项待办](audits/ai/todo.md)的 G04／G22 为准。
- [ ] **接续 E07 其余任务。** 从[逐项清单](audits/ai/todo.md)认领余项，按[原计划](plans/laravel-ai-sdk.md)的固定基线、批次顺序和关闭条件推进。核对 [SDK 契约账本](audits/ai/README.md)及[网关契约账本](audits/ai/gateway.md)。实机矩阵需相应生产上游权限、地区、模型或正式账单。

## 供应商专用能力

- [ ] **LOG-S01 发布实机验收**，使用授权租户核对 New Relic 摄取、NRQL、APM 与错误和日志页面；[Windows ARM64](plans/log-supplier-integrations.md#windows-arm64-otlp) 已通过原生 OTLP 协议验收；Windows x86_64 发布制品及托管 SQS 身份按发布环境复核。[验收边界](plans/log-supplier-integrations.md#合成业务数据与实际-otlp-模拟验收)

## 条件性后续与已知限制（不是新增功能缺陷）

以下是最近几轮已发现、此前仅留在专项记录的限制索引。当前原任务已验收的范围保持；这些条件项不授权自动扩展任务、启用原型或发布产品。

- **路由编译原型后续评估（仅在继续推进或评估生产接入时）**：原型优化本轮目标已通过，正式Router未替换；[同基线三版记录](audits/route-registration-allocations/compiled-prototype/refinement/README.md)仍保留退化：万条overlap靠后静态优先命中22.08→77.5ns、万条static首次编译573.79→851.88µs、128条static完整注册相对基线增加13.02%。后续若推进，先定位这些代价，再补真实业务命中权重、分散前缀、多种前缀长度／根动态密集、多方法／域名、并发、旧路由缓存冷热、跨平台与长期RSS测量；保持注册／重复覆盖、方法／Allow、约束、默认值、绑定、Unicode／解码、隔离及缓存格式。不得把旧固定负载的零预热分配当成整个HTTP零分配，或直接据此更换生产Router。
- **crates.io等注册表发布（仅在另行确定发布方式后）**：[统一版本管理](audits/workspace-versions/README.md)已完成，21包继承、业务版本独立、三语自动片段及叶子包归一化／独立构建已验；不是待重做的版本同步任务。当前publish=false是保留策略，现有path依赖没有全部声明注册表版本约束，也未验证20个官方包逐包独立发布。若以后选择注册表分发，另行核对依赖版本来源／发布顺序、归档包含文件与许可、工作区元数据归一化及独立消费者，再按当次授权处理；不能仅打开publish或搬出成员目录就称可发布，不要重复手填散落版本号。

<a id="external-acceptance"></a>

## 真实服务验收（等待条件，不纳入本轮本地收尾）

2026-11-21 用户确认真实服务验收目前无法执行，待条件具备后继续。以下项目均未验收；本地协议模拟、测试容器或浏览器虚拟设备不能替代实际目标结果。每项使用授权的隔离账号和测试数据，记录运行版本、失败恢复及资源收尾。

- [ ] **支付与订阅**：提供微信支付、支付宝、Stripe、Paddle 的授权测试商户、回调地址和适用客户端；验证下单、支付／SCA、订阅变更、退款、签名与重复／乱序通知、最终账单和资金结果。涉及真实资金的操作单独取得授权。
- [ ] **身份登录与生产 SSO**：提供已登记回调的 OAuth／OIDC、微信／QQ／小程序测试应用和受控账号；验证真实授权、撤销、账户归属、会话及受支持的退出边界。Passkeys 使用实际设备／平台验证器，不以虚拟认证器代替真机。
- [ ] **邮件、短信与通知**：提供已验证的发件域名、SMTP／供应商凭据及受控邮箱、号码或 Slack 工作区；逐驱动验证实际投递、回执、TLS、拒绝与重试，确认最终收件人收到。
- [ ] **AWS 与对象存储**：提供隔离的 S3 bucket、SQS 标准／FIFO 队列、DynamoDB 表及实际 IAM／STS／KMS 权限；验证真实签名、角色授权、对象操作、队列顺序／去重／重试及持久化行为。
- [ ] **托管广播与商业服务**：提供 Pusher 应用／集群及实际商业 embedding 等已承诺驱动的测试端点；验证 HTTPS／WSS 发布订阅、鉴权、重连、错误传播和供应商实际响应。
- [ ] **文本机器翻译发布验收**：使用授权测试账号和端点逐家验证 DeepL、腾讯云、阿里云、百度、Azure、Google Cloud 的实际译文、账号／地区／模型权限、源语种识别、额度／计费和超时。LibreTranslate 已验 1.9.6 en→es 本机模型，部署所用模型、远端认证和 TLS 仍随实际环境复核。见[真实环境验收](audits/localization-and-text-translation/README.md#真实环境验收)。
- [ ] **正式 HTTPS 与文档地址**：提供授权测试域名、受信任证书、反向代理及最终托管地址；核对部署版本、转发、HTTP／Artisan／Worker、正常关停、三语与 API 链接。生产部署、推送、版本发布仍需用户单独授权。

执行范围和历史本地结果见[发布验收账本](audits/core-closure-ledger.md#v010-acceptance)。明确不支持的能力不列作待真实服务验收，按开发者文档的支持边界处理。

## 平台与发布条件

最终验收依赖 LR-06 固定的源码、`Cargo.lock`、目标平台和实际 feature，以及纳入交付的专项证据。先在 Linux 64 位目标上使用最低支持工具链构建 Release，按实际组合验收安装与升级、HTTP、Artisan、Worker、数据库／缓存、关停与恢复。Windows 原生矩阵在发布阶段执行。真实服务按交付范围提供授权目标后复验，分发须另行批准。

[REL-V01 预检](audits/08-04/docker.md#rel-v01-preflight)已核对 Compose 三种后端配置以及 Linux x86_64 默认与历史九扩展的锁定依赖图。最终部署组合仍待冻结，原生 Linux 主机及其 Docker 权限为运行验收恢复条件。

- [ ] **REL-V01 最终交付快照与项目生产回归（待选定交付组合后验收）**：先锁定具体提交、依赖、目标平台和实际业务依赖，再对该组合执行相关全量回归及业务端到端验收。[2026-11-23全量记录](audits/project-validation-2026-11-23.md)对应固定提交的21包403目标，不能外推为随后所有修改或当前未提交工作区都通过。按项目实际数据库／缓存／Worker组合验证HTTP与独立Artisan、迁移与缓存、服务重启／正常关停及失败恢复，记录实测版本和未验边界。容量压测按[暂缓范围](#待认领的缺口)处理。与真实供应商／Windows／最终分发批准配合，不把模拟阶段闭合、功能测试数量或开发版本号当成生产发行结论，也不要求为不使用的可选能力重复造实现。
- [ ] **最终 Windows 矩阵**。Windows 11 ARM64 的 Parallels 共享文件系统曾在生成 Rust archive 时返回 `os error 87`。使用镜像放在项目临时目录的原生 NTFS 验收盘及 ARM64 Clang、CMake 后，Rust 1.94.0 已完成三个观测扩展的定向构建与运行验收。最终交付快照仍需核对 Windows ARM64 和 x64、真实终端、服务启动与关停、实际 Docker Desktop／Compose／Buildx 后端。 [扩展平台记录](audits/extension-parity.md)
- [ ] **最终分发批准**：确定发布版本与目标硬件、复核实际交付物的依赖许可和升级说明，完成用户验收后，再按明确授权改版本、打 tag、推送、创建 Release 或部署。当前 `0.0.0` 仍为开发版本，本地验收不代表已发布。

<a id="webhook-recovery-handoff"></a>

## 顺序 2–10 交接（Webhook 恢复事件与组合制品验收）

已通过的恢复事件、跨后端复验和候选制品见[历史验收](audits/completed-todo.md#webhook-恢复事件与候选制品验收)。

- [ ] **实机与外部条件**。最终 Windows 组合仍需在选定快照上复验，并补齐 x64 服务管理器自动拉起及无编译工具链的安装环境。原生 Linux x86_64 需已核实的隔离主机登录及非交互 Docker 权限。macOS Developer ID 与公证、生产 TLS、托管 SQS 和真实审核／翻译／短信／支付／订阅／New Relic 环境按[顺序 2–10 验收账本](audits/extension-goal-gates.md)分项推进。先确认测试身份、范围、回调和费用授权，再核验真实服务。协议模拟和虚机证据按各自范围保留。

<a id="observability-handoff"></a>

## 2026-11-26 观测扩展对齐暂停交接

- [ ] **Pulse、Telescope、Horizon 剩余开发与发布验收**。Pulse 的 Recorder 与完整 Livewire 生命周期、Telescope Watcher 的异步来源链及剩余响应契约按专项账本推进。Horizon 待目标 Redis 拓扑、故障转移端点、服务管理器（含 Windows SCM）、物理 x86_64 和最终交付矩阵验收。见[专项账本](audits/extension-parity.md)及[过往平台验收](audits/completed-todo.md#观测扩展已完成验收)。

<a id="artisan-controllers-handoff"></a>

## 固定教程逐章对齐交接（2026-11-26，Artisan REPL 与 Controllers）

已交付的核心和控制器章节见[教程验收入口](audits/completed-todo.md#artisan-核心与控制器教程验收)。正式 Tinker 应用入口与 Windows Release 仍见[开发待办](#laravel-对齐后续边界)。
