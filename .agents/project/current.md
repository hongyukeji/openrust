# 当前交接

2027-01-02 三语数据库测试全章 54 个 Rust 片段有消费者证据，新增三库执行 39 项，覆盖托管库恢复、事务和多连接隔离。三语替身九个片段与既有实测摘要一致，五个测试子章节的正文示例均已验。 [数据库测试与替身](audits/laravel-rust-navigation.md#lr06-database-testing-and-mocking)

2027-01-02 LR-03 绑定多对多关系以当前隔离候选复验 SQLite、MySQL、PostgreSQL、真实 TCP HTTP 和独立 Artisan。借用键、类型化中间表、写入范围和错误路径已有本机证据。 [多对多关系验收](audits/02-04/README.md#rel-v01-lr03-bound-many-to-many)

2027-01-02 LR-03 类型化 SQL 与模板通过既有三库及五库指南消费者核销本机范围。中立表达式、原始参数、标量派生和事务诊断均已有实测。 [本机证据](audits/02-02/README.md#rel-v01-lr03-local-sql-contracts)

2027-01-02 类型化邮件器工厂在 Windows x64 通过首次发送、并发失败、panic 与取消后重试、组合共享、清除重建及独立 Worker。Resend 与 SES v2 只连接本机回环服务。[邮件器工厂](audits/06-06/README.md#rel-v01-registrar-mail-factory)

2027-01-02 HTTP 测试全章 57 个三语 Rust 片段通过。实际应用内核另验会话和身份、签名重定向、Blade 视图及 Inertia 局部重载。 [HTTP 测试示例](audits/laravel-rust-navigation.md#lr06-http-testing-guide-examples)

2027-01-02 容器、进程和限流的 114 个三语 Rust 片段已与既有 Windows 或 Docker Linux 的实际消费者回执逐段对账。 [三章证据](audits/laravel-rust-navigation.md#lr06-container-process-and-limiter-coverage)

2027-01-02 三语前端 33 个 Inertia 示例均在 Windows x64 通过应用内核或广播消费者，三语站点双前缀六项通过。Reverb、SSR 和原生 CSRF 复用已有专项回执。 [三语前端证据](audits/laravel-rust-navigation.md#lr06-inertia-guide-examples)

2027-01-02 三语 Vite 的 15 个 Rust 和六个 Blade 片段在实际服务和模板引擎通过，三语站点双前缀六项通过。 [三语 Vite 证据](audits/laravel-rust-navigation.md#lr06-vite-guide-examples)

2027-01-02 三语安装与部署 57 段命令及配置已与冻结候选逐段对账。Windows 独立程序补验重载、优化缓存、HTTP 与正常关停，Compose 配置和双前缀站点均通过。 [安装与部署](audits/laravel-rust-navigation.md#lr06-installation-deployment-examples)

2027-01-02 三语本地化 57 个 Rust 片段及 Blade、JSON 进入 60 项实际消费者测试并通过。修正路由注册返回类型，SQLite 验证数据库加载与刷新，三库及 Worker 沿用专项证据。 [本地化示例](audits/laravel-rust-navigation.md#lr06-localization-guide-examples)

2027-01-02 三语升级定位命令和两个失败夹具通过。恢复标量查询迁移说明并以 SQLite 验证，在目录结构中明确调度的启动登记与实际执行时点。 [升级与启动契约](audits/laravel-rust-navigation.md#lr06-upgrade-structure-contracts)

2027-01-02 三语 Redis 和控制台测试全章已有实际消费者。Redis 单机及三节点集群通过具名连接、TTL、同槽事务和订阅。Artisan 验证脚本化提示、退出码、quiet 和参数失败。 [章节实测](audits/laravel-rust-navigation.md#lr06-redis-and-console-testing-examples)

2027-01-02 扩展迁移通过 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。检查包路径选择应用覆盖、重复执行、逐批回滚、重名启动失败与测试库重建次数。[三库迁移](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-migrations)

2027-01-02 三语测试入门的 18 个 Rust 片段和正文命令通过隔离消费者。Windows x64 实测 Artisan 并行发现、独立令牌、失败退出及生成测试的 Cargo 发现和执行。 [测试入门验收](audits/laravel-rust-navigation.md#lr06-testing-getting-started-examples)

2027-01-02 HTTP 测试客户端、异常与响应 24 个目标通过 183 项。新回归覆盖同时发送的请求副本、两次 303 后的报告顺序、最终渲染错误和静默错误隔离。[响应验收](audits/00-02/lr-02-http-testing.md#rel-v01-response-redirect-report)

2027-01-02 修复扩展命令文件和频道声明丢失、应用无法移除扩展中间件两处问题。Windows 实测双扩展、提前建内核、路由缓存和纯命令启动。构造回调仍同步运行，执行时看不到稍后注册的成员。[装配实测](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-http)

2027-01-02 三语 Eloquent 工厂全章 462 个 Rust 片段和三库 51 项实际消费者通过。实测具名 Artisan 播种，修正类型化批量返回签名及多态别名登记说明。 [工厂全章验收](audits/laravel-rust-navigation.md#lr06-eloquent-factories-guide-examples)

2027-01-02 三语 Eloquent 关系全章 324 个 Rust 示例通过 SQLite、MySQL、PostgreSQL 的 81 项实际消费者。构建守卫回收后重建框架库，三语浏览器复验通过。 [关系全章验收](audits/laravel-rust-navigation.md#lr06-eloquent-relationships-guide-examples)

2027-01-02 Rust 视图函数、调试事件流和 Chrome 跨进程重启通过。第一次重启取消，第二次刷新一次，Ctrl+Break 结束现有流。[浏览器验收](audits/00-02/lr-02-http-testing.md#rel-v01-vite-reload)

2027-01-02 Windows x64 的真实 multipart 上传、流式暂存、具名磁盘写回和公开挂载已通过。macOS 与托管存储仍待目标环境。[上传落盘](audits/00-02/lr-02-routing.md#rel-v01-multipart-windows)

2027-01-02 三语 Eloquent 入门全部 144 个 Rust 示例及三库 54 项消费者通过，覆盖声明、查询、模型写入、事件和数据库 Worker。修正联结更新与作用域的三语示例。 [章节验收](audits/laravel-rust-navigation.md#lr06-eloquent-getting-started-guide-examples)

2027-01-02 LR-01 扩展仅发现命令时，实际 HTTP 可读取静态清单，未提前加载延迟服务。Artisan 首次启动失败后，清单仍只含静态定义，恢复后才能看到动态命令。 [启动隔离](audits/00-02/lr-01-macos-skeleton.md#rel-v01-command-http-discovery)

2027-01-02 LR-04 已验证类型化和匿名广播任务的显示名与退避，以及独立 Reverb Worker 的 400、408、409、429 和 503 分支。 [广播任务](audits/06-04/README.md#rel-v01-reverb-queued-delivery)

2027-01-02 LR-01 已验证定义副本、程序名和跨应用嵌套恢复，手写命令和结构体宏传递退出码，另编译并运行两种生成命令。 [命令定义](audits/00-02/lr-01-macos-skeleton.md#rel-v01-console-definition-scopes)

2027-01-02 Eloquent 延迟聚合按主键和聚合结果写回已有模型，修复声明式必填字段导致的水合失败。三语集合全章 42 个 Rust 片段及三库十二项消费者通过。 [聚合回归](audits/05-02/README.md#rel-v01-deferred-aggregate-attributes) · [三语集合](audits/laravel-rust-navigation.md#lr06-eloquent-collection-guide-examples)

2027-01-01 LR-01 周期任务分组和启动检查通过，迁移、填充、生成密钥在生产模式下接受前后置 -n 和具名调用，按约定取消。 [周期任务与非交互参数](audits/00-02/lr-01-macos-skeleton.md#rel-v01-ticks-global-options)

2027-01-01 LR-01 已验应用与扩展命令发现顺序、同名冲突、无效 Clap 定义和失败缓存。 [命令发现](audits/00-02/lr-01-macos-skeleton.md#rel-v01-command-discovery-failure)

2027-01-01 LR-06 查询构建器三语全章 141 个 Rust 片段、五库共 85 项消费者通过。修正跨模式子查询、更新子查询和 PostgreSQL 联结的示例签名，三语站点双前缀通过。 [查询指南实测](audits/laravel-rust-navigation.md#lr06-query-builder-write-examples)

2027-01-01 LR-04 Slack Bot 六种临时错误释放任务，永久拒绝与显式一次尝试进入失败表。Webhook 的 403、429 及跳转分支已回归。 [Worker 实测](audits/06-06/README.md#rel-v01-slack-worker-retries)

2027-01-01 LR-04 已通过 Artisan 缓存、非法凭据、调试脱敏及回环 Bot、Webhook 超时验证。 [Slack 配置](audits/06-06/README.md#rel-v01-slack-config-timeouts)

2027-01-01 G04 后台响应测试拆分启动和请求阶段，默认 Windows 测试线程栈下三库各通过 5 项。保留生产信号、报价账单及实机核对。 [网关复验](audits/ai/gateway.md#rel-v01-windows-background-stack)

2027-01-01 LR-04 修正 Windows 绝对延迟测试的时间精度，首次 Redis 入队和链式后继均按毫秒向上取整。 [Redis 延迟](audits/06-04/lr-04-queue-dispatch.md#rel-v01-redis-absolute-precision)

2027-01-01 LR-03 搜索配置已验证按选中引擎报错、亚秒最长等待和重复导入合并，Worker 写入最终版本。 [搜索配置](audits/02-04/README.md#rel-v01-search-subsecond-imports)

2027-01-01 LR-01 已通过 Provider 启动和两个应用的 HTTP 请求核对 Registrar 事件顺序、重复发现与隔离。 [事件注册](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-typed-event-order)

2027-01-01 LR-04 Slack 安装回调经 HTTP 内核验证，缺失和错误 state 都没有出站请求，正确回调消费 state。实际工作区安装待授权。 [安装回调](audits/06-06/README.md#rel-v01-slack-installation-callback)

2027-01-01 LR-04 三库验证捕获即时监听器错误后继续提交。失败和回滚事件都未送达，普通监听器运行前广播已完成。 [事件提交](audits/06-04/README.md#rel-v01-event-failed-dispatch)

2027-01-01 LR-03 修复 PostgreSQL 临时表错误查询 MySQL 设置的问题，创建、目录、改名和清理使用当前会话的临时模式。同名永久表保护通过。LR-06 三语迁移指南全章 195 个 Rust 片段、116 项实际消费者已有证据，更新 PostgreSQL 临时模式与 SQLite ULID 说明。 [Schema 会话](audits/02-05/README.md#rel-v01-postgres-temporary-schema) · [三语迁移 Schema](audits/laravel-rust-navigation.md#lr06-migration-schema-guide-examples)

2027-01-01 三库 Artisan 复验应用多组迁移、扩展注册和路径筛选。分页公开入口的 16 项测试在 SQLite、MySQL、PostgreSQL 和 MariaDB 全部通过。 [多组迁移](audits/00-02/lr-01-macos-skeleton.md#provider-migration-classification) · [分页复验](audits/05-06/README.md#rel-v01-pagination-public-contracts)

2027-01-01 LR-04 工作流默认配置复验 37 项，含签名恢复、Artisan 运维、替身、存储故障与独立 Worker 接管。 [工作流复验](audits/06-04/lr-04-workflows.md#rel-v01-jan-workflow-consumers)

2027-01-01 LR-04 实测三库重试期限、Redis 并发重试与失败保留、MySQL 和 Redis Worker 上下文恢复。 [重试记录](audits/06-04/lr-04-queue-dispatch.md#rel-v01-jan-worker-retries)

2027-01-01 LR-04 模型事件已在三库核对无监听器时的替身、嵌套回滚、空更新、静默写入和删除，以及独立 Worker 的缺行与损坏载荷处理。 [模型事件](audits/06-04/lr-04-workflows.md#rel-v01-model-fake-commits)

2027-01-01 LR-04 通过独立 Artisan 进程验证新旧运行器入口共用 Redis 分钟锁，任务组的空环境、不匹配和继承均已实测。 [选举记录](audits/06-05/README.md#rel-v01-redis-runner-compatibility)

2027-01-01 LR-04 已核对调度过滤、取锁失败、监听器异常与退出码 7 的事件顺序。直接调用 `schedule:finish` 验证交接键和完成次数。 [调度记录](audits/06-05/README.md#rel-v01-typed-schedule-events)

2027-01-01 LR-04 两种 Artisan 通知模板均经独立消费者编译，本机 SMTP 收到六封通知。空邮箱未入队或投递，覆盖模板的自定义主题已送达。 [通知记录](audits/06-06/README.md#rel-v01-generated-notification-smtp)

2027-01-01 LR-04 通过 Artisan 生成、编译和实际投递三种分段邮件，本机 SMTP 核对全部主题和收件人。 [生成及投递](audits/06-06/README.md#rel-v01-generated-mail-smtp)

2027-01-01 LR-03 补验搜索同步从一天窗口缩短至一秒，验证手动替换、队列表写入失败后的恢复和迟到任务防重。 [搜索同步账本](audits/02-04/README.md#rel-v01-search-debounce-retention)

2027-01-01 LR-04 验证事件声明 at_dispatch 时立即判断，数据库队列仍可等待提交。SQLite、MySQL 和 PostgreSQL 复验回滚、保存点、普通监听器、异常钩子与独立 Worker。 [事件账本](audits/06-04/lr-04-workflows.md#rel-v01-queued-dispatch-commit)

2027-01-01 LR-02 三库验证请求守卫和登录会话并存时的表单授权、密码校验、身份限流及旧 Cookie 失效。 [请求身份](audits/00-02/lr-02-authentication.md#rel-v01-native-guard-password)

2027-01-01 LR-02 三库通过声明式和手写唯一性排除，真实 HTTP 验证请求守卫优先、同型自定义认证列、异型同编号、数字与文本 ID、复合 ID 拒绝和访客行为。 [身份排除](audits/00-02/lr-02-authentication.md#rel-v01-guard-unique-exclusion)

2027-01-01 LR-02 Windows x64 的原生 JSON、请求输入、密码字节限制和敏感字段脱敏共 50 项通过。 [输入验收](audits/00-02/lr-02-validation.md#rel-v01-windows-buffered-json)

2027-01-01 LR-04 调度命令和别名经 Artisan 验证，缩写会被拒绝，5 秒和 10 秒任务的防重叠锁分开。 [调度回归](audits/06-05/README.md#rel-v01-scheduler-command-names)

2027-01-01 LR-03 模型工厂验证启动预热、缓存命中时注入默认种子、显式种子优先及唯一值历史。Faker 补验直接与可选百分比、UUID 文件名、应用时钟和重放。 [工厂账本](audits/02-04/README.md#rel-v01-factory-cached-seed)

2027-01-01 LR-03 在 PostgreSQL／pgvector 和 MariaDB 验证混合排名窗口、隐藏记录筛选、回表次数、空页及自定义分页。SQLite 复验拒绝路径。 [搜索账本](audits/02-04/README.md#rel-v01-search-hybrid-windows)

2027-01-01 LR-04 通过五条 HTTP 路由验证同步邮件预览、手写与派生邮件、原分段邮件及传输隔离。类型化替身已验嵌套、错配、事务、延迟和附件。 [邮件账本](audits/06-06/README.md#rel-v01-typed-mail-preview-fake)

2027-01-01 LR-02 通过 Artisan 和 HTTP 验证启动前 swap 与 TestApp::instance 的先后顺序、具体类型和 trait 独立替换，以及移除替身后的失败恢复。 [服务替换](audits/00-02/lr-02-http-testing.md#rel-v01-testing-instance-order)

2027-01-01 LR-06 补验三语迁移指南的注册、快照及运行契约。三个数据库共十项，通过真实 Artisan 的预演、待执行退出码、回滚保护、生产禁令及 PostgreSQL 并发索引。 [三语迁移账本](audits/laravel-rust-navigation.md#lr06-migration-registration-and-execution)

2027-01-01 LR-03 三库各通过事务分页与类型化失败两项，验证未提交记录、回滚、实际驱动缺列错误及绑定隐藏。手动事务和队列事件证据已核销。LR-06 三语扩展资源示例通过 GET、HEAD、应用覆盖和缺失路径。 [事务与诊断](audits/02-04/README.md#rel-v01-transaction-pagination-and-typed-diagnostics) · [扩展资源](audits/laravel-rust-navigation.md#lr06-compiled-package-assets)

2027-01-01 LR-06 核对数据库入门全部 72 个三语 Rust 片段，三库及实际 Artisan 共 53 项通过。修正独立 SQLite 设置和 PostgreSQL 游标类型。三语模型序列化、门面补验 21 个 Rust 片段，修正模型路由的主键与返回类型。 [数据库入门证据](audits/laravel-rust-navigation.md#lr06-database-guide-examples) · [序列化与门面](audits/laravel-rust-navigation.md#lr06-model-serialization-and-facades)

2027-01-01 LR-03 核销具名连接消费者。复用当前框架四项作用域回归、三库九项播种，以及已有并行测试槽、Fortify 具名迁移和 Passport HTTP 实测。 [具名连接证据](audits/02-04/README.md#rel-v01-named-connection-consumers)

2027-01-01 LR-03 修复活动事务中替换同名连接后使用新驱动编译 SQL 的问题。三库共十二项验证配置副本、Artisan 迁移、并发替换、原事务读写、按需连接及关停。SQLite 另通过真实 HTTP、终端关停和快照回放三项。数据库入门三语连接管理同步更新。 [连接与迁移账本](audits/02-04/README.md#rel-v01-cross-driver-connection-replacement) · [进程关停](audits/02-04/README.md#rel-v01-database-runtime-shutdown) · [三语验收](audits/laravel-rust-navigation.md#lr06-database-connection-lifecycle)

2027-01-01 LR-06 播种章节三语全部 18 个 Rust 片段逐项核对，三库各通过三项 Artisan 验收。覆盖具名连接、默认及具名类、编译期发现、工厂序列、失败回滚及模型事件恢复。 [三语播种账本](audits/laravel-rust-navigation.md#lr06-seeding-guide-examples)

2027-01-01 LR-01 补验 Windows Ctrl+C、Ctrl+Break、脚本信号及关停句柄。两组 19 项通过，Unix SIGTERM 复用 macOS 记录。 [控制台实测](audits/00-02/lr-01-macos-skeleton.md#windows-artisan-os-signals)

2027-01-01 LR-01-E 在 Windows x64、Rust 1.99.0 的默认应用通过 55 项启动回归。完整预设及正式制品随目标组合冻结后复验。 [启动账本](audits/00-02/lr-01-macos-skeleton.md#rel-v01-startup-callbacks-windows)

2027-01-01 LR-03 三库通过 purge 与管理器关闭共六项。Purge 保留活动事务及 sticky 路由，新池和旧池可独立使用及关闭。Shutdown 在等待之前停止借用，取消后仍关闭，归还已退役和按需连接后可重复等待。 [连接生命周期](audits/02-04/README.md#rel-v01-connection-purge-and-shutdown)

2027-01-01 LR-06 三语控制器章节补验 12 个 Rust 示例，按摘要复用 48 个 Rust 及九条 Artisan 命令证据。修正基础控制器路由注册签名，实测容器分发、单动作和浅层嵌套，SQLite 复验父子作用域。三语站点双前缀通过。 [三语控制器账本](audits/laravel-rust-navigation.md#lr06-controller-guide-examples)

2027-01-01 LR-03 向量绑定四库定向通过。PostgreSQL／pgvector 复验 OID、NULL、缓存、游标及搜索路径，MariaDB 复验写读和非有限分量，MySQL 与 SQLite 验证参数拒绝。 [四库向量账本](audits/02-04/README.md#rel-v01-native-vector-bindings)

2027-01-01 LR-03 日期时间边界在 SQLite、PostgreSQL、MySQL、MariaDB 通过十一项。核对闰日偏移跨日、微秒、零日期、非法与空值，确认 PostgreSQL 拒绝已移除的 SQLx 模式、SQLite 旧配置仍走原生适配器。 [四库日期时间账本](audits/02-04/README.md#rel-v01-native-temporal-boundaries)

2027-01-01 LR-03 模块级事务在 SQLite、MySQL、PostgreSQL 分别复现写锁、1205 超时和序列化冲突。三库均验证默认及具名连接、仅重试一次和提交回调时机。补验开启失败的预算、保存点和提交后错误，以及异驱动错误隔离。 [真实并发重试](audits/02-04/README.md#rel-v01-module-transaction-retries)

2027-01-01 三库补验 LR-03 无效 JSON 键六项。失败写入保持零行，原事务可继续写入及提交。Eloquent 整数列表、字符串主键及批量查找拒绝非法绑定，查询诊断保持脱敏。 [三库失败路径](audits/02-04/README.md#rel-v01-invalid-json-keys)

2027-01-01 LR-06 补验三语 URL 章节 24 个 Rust 与三个 Blade 示例，复用此前九个 Rust 示例。本章 33 个 Rust 与三个 Blade 示例均通过。实际 HTTP 覆盖模型与处理器链接、签名、请求默认值和嵌入资产。 [三语 URL 示例](audits/laravel-rust-navigation.md#lr06-url-guide-examples)

2027-01-01 LR-03 在隔离三库通过模块级联合查询和 JSON 参数诊断共六项。覆盖联合去重、模型作用域、空输入延迟报错，以及四类序列化失败的调试脱敏、原始来源和事务可继续使用。 [三库联合与 JSON](audits/02-04/README.md#rel-v01-union-and-json-parameters)

2027-01-01 在 SQLite 3.54.1、MySQL 8.4.13、PostgreSQL 18.7 通过九项 LR-03／LR-05 验收。覆盖借用保存点、动态排序与非法方向 HTTP 400，以及 Socialite 借用列表的绑定、读回和空列表。真实供应商登录继续按外部条件验收。 [三库查询账本](audits/02-04/README.md#rel-v01-provider-lists-and-savepoints)

2027-01-01 从 `c358c2613` 接续 LR-06。三语验证章节补验剩余 195 个 Rust 示例，复用此前 51 个，本章 246 个均有证据。修复类型化 ULID 漏验溢出，并以真实 TCP 的 JSON 和表单复验。表单请求注册示例同步修正。三语 Blade 错误展示及语言 JSON 另通过六项 Web 消费者实测。 [三语规则目录](audits/laravel-rust-navigation.md#lr06-validation-rule-catalog) · [框架回归](audits/00-02/lr-02-validation.md#typed-ulid-submitted-text)

2027-01-01 用真实 HTTP 补验 Registrar 会话工厂与 MemoryStore。覆盖错误和 panic 后恢复、跨请求与并发复用、加密、登录及退出身份、并发旧写入、超时回收和实例隔离。 [会话工厂消费者](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-session-store)

2027-01-01 数组和隔离 Redis 8.12.0 的渐进限流各五项通过。实际 HTTP 验证 32 个并发请求的共享额度、多周期退款、有效期恢复和比较交换失败后的恢复。 [限流专项账本](audits/06-04/lr-04-cache-native.md#continuous-throttle)

2027-01-01 用独立 Artisan Worker、SQLite 和回环 Resend 完成邮件与通知邮件重试十一组。永久拒绝、暂时失败、投递键及通知的单次尝试覆盖均有实际队列和失败表证据。 [邮件重试分类](audits/06-06/README.md#rel-v01-mail-worker-retry)

2027-01-01 用 `6cc46be7d` 重建 39 库 Rustdoc，Windows x64 最低工具链导出、三语站点、双前缀浏览器、源码搜索及每前缀 7,338 条锚点通过。沿用 `968058847` 的归档、许可和取件证据，正式地址与独立版本来源继续单列。 [文档验收](audits/laravel-rust-navigation.md#rel-v01-6cc46be7d-docs)

2027-01-01 实测三语分页全部 45 个示例、服务提供者和生命周期及限流各六项。修正分页导航的公开返回类型，SQLite、HTTP、Blade 与事件触发消费者通过。 [分页和 Provider](audits/laravel-rust-navigation.md#lr06-pagination-and-providers) · [生命周期和限流](audits/laravel-rust-navigation.md#lr06-lifecycle-rate-limiting)

2027-01-01 修复认证 `AxumParts` 提取后丢失真实请求作用域的问题。Windows x64 的真实 HTTP 核对邮箱签名、身份隔离、并发密码重置与新登录，三语指南同步更新。 [认证消费者](audits/00-02/lr-02-authentication.md#rel-v01-axum-authentication)

2026-12-31 修复嵌套在集合中的有序列表丢失稀疏表单下标，保留去重成员的解码值和原映射键。实际 HTTP 及九个 Cargo 目标通过。 [稀疏表单回归](audits/00-02/lr-02-validation.md#rel-v01-sparse-set-members)

2026-12-31 补验嵌套 JSON、类型化跨字段比较、金额确认、时长与 ULID、映射键碰撞和稀疏 IndexSet，按实际 HTTP 和既有 TCP 证据关闭八项。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)

2026-12-31 修复 Windows 文件维护模式并发替换时的暂时拒绝访问。原生回归、12 对独立 Artisan 更新及完整格式和严格 Clippy 通过，交付制品按新源码重新冻结。 [维护状态验收](audits/00-02/lr-01-macos-skeleton.md#rel-v01-windows-maintenance-file)

2026-12-31 三语配置全部 36 项通过，在双站点前缀复验配置与 URL 的修订内容。连续斜杠、临时签名、查询参数及模型链接四项待办已按真实 TCP 和 Artisan 证据关闭。 [配置及站点](audits/laravel-rust-navigation.md#lr06-configuration-and-handler-urls) · [路由消费者](audits/00-02/lr-02-routing.md#rel-v01-handler-links)

2026-12-31 三语视图全部 18 项通过，修复 Provider 启动共享数据在首个请求丢失的问题，验证请求和应用隔离。三语修订已与冻结 Rustdoc 集成，含框架修复的发布候选需重新冻结。 [视图消费者与回归](audits/laravel-rust-navigation.md#lr06-view-examples)

2026-12-31 跨请求写后读取通过五项真实 HTTP 和 SQLite 主副本验收，另验证数据库会话清理不会改变业务读库选择。生产数据库的 TLS 和主备仍由 P0-03 跟踪。 [本机证据](audits/00-02/lr-02-http-testing.md#rel-v01-session-read-after-write)

2026-12-31 补验动态代理、可信主机字面规则及提前响应的安全头，六项实际 HTTP 通过，复用全局栈位置与类型替换的定向结果。 [本机证据](audits/00-02/lr-02-http-testing.md#rel-v01-host-proxy-security-headers)

2026-12-31 实际 TCP 验证路由缓存前后的重定向模板，静态双斜杠、可选段、通配符及绝对地址均通过。 [缓存前后证据](audits/00-02/lr-02-routing.md#rel-v01-redirect-templates-cache)

2026-12-31 三语事件全部 18 个 Rust 示例通过。用冻结程序生成事件与四种监听器，并在显式清单中实际编译及通过 Artisan 列出。 [事件与生成清单](audits/laravel-rust-navigation.md#lr06-event-examples)

2026-12-31 三语日志 36 项在冻结候选 Windows x64 通过，覆盖应用日志、文件格式器、真实回环 UDP 及容器注册。Unix Datagram 和 Pail 沿用专项证据。 [三语日志消费者](audits/laravel-rust-navigation.md#lr06-logging-examples)

2026-12-31 三语缓存 60 项、验证 51 项、LR-02 的 17 个 Cargo 目标共 110 项实测通过。首次回归触及磁盘保护，守卫释放约 40.3 GB 后在原工作流完成。四模块现有 520 项独立功能通过的账本复算一致，E07 按原分工。 [验证与缓存消费者](audits/laravel-rust-navigation.md#lr06-cache-and-validation) · [外部条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)

2026-12-31 三语 HTTP 请求和路由共执行 145 项，包括补充主机契约及 SQLite 路由模型。修复三语请求章节的主机说明误入 Rust 代码块及 HEAD 示例使用不可传播的返回类型。站点双前缀已通过。 [请求和路由示例](audits/laravel-rust-navigation.md#lr06-requests-and-routing)

2026-12-31 三语中间件和异常处理的 87 个 Rust 示例通过实际 HTTP 内核、应用报告和会话消费者。三语异常替身示例改为检查原始错误来源并断言 HTTP 500，站点双前缀通过。 [中间件与异常示例](audits/laravel-rust-navigation.md#lr06-middleware-and-errors)

2026-12-31 三语响应剩余 75 项、会话和 CSRF 21 项在冻结候选 HTTP 内核通过。补明自定义缓存配置的会话仓库要求，并通过联合 Rustdoc 的三语站点构建及双前缀浏览器回归。 [本机示例与站点证据](audits/laravel-rust-navigation.md#lr06-response-and-session-followup)

2026-12-30 三语 Unix 进程示例在 Docker Desktop 的 Linux x86_64 实测 12 项，Windows 延迟回调和 Artisan 交互提示另验六项。修订后的九份指南与 `968058847` 的 39 库 Rustdoc 联合构建，在双前缀通过三语浏览器和源码搜索。本轮直接执行 386 项，涉及 16 个文档页面。 [进程生命周期与站点集成](audits/laravel-rust-navigation.md#lr06-process-lifecycle-and-rustdoc)

2026-12-30 从三语响应章节提取 48 个正文示例，在 `968058847` 实测实际 HTTP 处理器、Blade、失败状态、HEAD、流式 JSON 及 SSE 结束行为。 [HTTP 响应示例](audits/laravel-rust-navigation.md#lr06-http-response-examples)

2026-12-30 用 `968058847` 的实际应用骨架运行 45 项三语应用测试示例。SQLite 自动迁移、事务播种、HTTP 与测试宏通过。Faker 示例已同步改用实例的 `reseed`，并复验相同种子的序列与三语站点。 [应用测试示例](audits/laravel-rust-navigation.md#lr06-application-test-examples)

2026-12-30 HTTP 客户端三语正文的 27 项示例在冻结 `968058847` 上通过。回环实测 Digest、HTTP 重试和事件、分块流、自签名 HTTPS 的验证边界及 WebSocket 帧。正式 `wss://` 目标继续按部署条件验收。 [HTTP 客户端示例](audits/laravel-rust-navigation.md#lr06-http-client-examples)

2026-12-30 同一冻结框架补验容器全部三语示例 87 项，以及 Context、Prelude、Artisan、限流、URL 与进程 51 项。Unix Shell、TTY 和信号正文在 Windows 完成类型检查，原生运行范围继续单列。 [容器与入口示例](audits/laravel-rust-navigation.md#lr06-container-and-entry-examples)

2026-12-30 从三语正文抽取字符串、辅助函数、并发和测试替身示例，在 `968058847` 默认框架上执行 108 项，另通过两项时区与会话抽样顺序探针。修正文档中的借用临时对象、显式时区及会话清理抽样顺序。三语构建和双前缀浏览器验收通过。 [示例与故障证据](audits/laravel-rust-navigation.md#lr06-utilities-examples)

2026-12-30 从 `968058847` 的干净源码在 Windows x64 完成安装预检、完整首装、故障恢复和原位重装。44 项默认 feature、根锁文件和生成清单与冻结发布投影相符，应用定制保持，关闭默认 feature 的锁定检查通过。 [首装和重装](audits/00-03/init-full.md#rel-v01-968058847-windows-install-reinstall)

2026-12-30 用 `968058847` 的 Windows 轻量程序在两库实际持锁时验证建库超时。MySQL 和 PostgreSQL 均在约两秒返回错误，释放锁后数据库服务器完成原建库请求，重跑迁移通过。 [建库超时与恢复](audits/rel-v01-msrv.md#rel-v01-968058847-database-creation-deadline)

2026-12-30 在 `968058847` 补验两库 TLS 与快照五项、Windows 轻量程序的两库主备提升与原会话恢复、Linux 轻量镜像的 MySQL 原生 Unix 套接字，以及 MariaDB 11.8.10 的事务重试和迁移重跑。另有三库连接池 11 项通过。 [数据库消费者](audits/rel-v01-msrv.md#rel-v01-968058847-database-consumers)

2026-12-30 Docker Desktop 的 Linux x86_64 轻量镜像 `fa485da85` → `968058847` → `fa485da85` 实测通过。PostgreSQL 三条迁移、业务记录和挂载文件保留，升级和切回各接续一个停机期间入队的任务。实机、SCM、正式文档和分发权限继续分项跟踪。 [Linux 轻量回滚](audits/rel-v01-distribution.md#rel-v01-968058847-linux-postgres-rollback) · [外部条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)

2026-12-30 用 `968058847` 的 Windows x64 与 Linux x86_64 完整制品补验 42 次启动拒绝，覆盖用户设备 Provider、框架会话、广播、邮件和哈希。错误安全退出且未写缓存，修正后实际 Artisan 成功生成缓存并读出路由。 [完整制品启动证据](audits/00-02/lr-01-macos-skeleton.md#rel-v01-968058847-full-startup-classification)

2026-12-30 用 `968058847` 的原生 Windows x64 完整 ZIP，在隔离 MySQL 和 Redis 上补验两副本会话、双账号隔离、改密失效、头像异步清理、动态口令及单次恢复码。实际数据库与 Redis Worker 均消费对应作业。 [双副本实测](audits/00-03/init-full.md#rel-v01-968058847-windows-full-accounts)

2026-12-30 用 `968058847` 构建三语文档，接入已归档的独立 `fa485da85` 站点作为本机 `0.x`。Chrome 在双前缀逐语实测版本来回切换、路径保留、两版 API 搜索、源码链接及 404。正式版本来源、域名、TLS 和部署权限继续单独跟踪。 [独立版本演练](audits/laravel-rust-navigation.md#rel-v01-968058847-independent-versions)

2026-12-30 用 `fa485da85` 与 `968058847` 的原生 Windows x64 轻量制品补验 SQLite 升级、回滚及备份恢复。三条迁移、隔离账号和部署配置保持一致，每步通过实际 HTTP、Artisan 和 Ctrl+C。 [Windows SQLite 回滚](audits/rel-v01-distribution.md#rel-v01-968058847-windows-sqlite-rollback)

2026-12-28 完成 `968058847` 的 REL-V01 本机集中验收。候选包含本轮数据库查询调用位置、MySQL BLOB 默认值、Telescope 媒体类型、Pulse 明细表及独立验收应用端口修复。已核对源码、两份锁文件、八组依赖图、完整安装投影、测试目标发现、品牌和命名。Windows x64、Rust 1.99.0 通过工作区与独立清单的格式和全目标严格 Clippy。E07 沿用现有分工。 [候选门禁](audits/rel-v01-msrv.md#rel-v01-968058847-workspace) · [实机及发布条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)

`968058847` 的 Linux x86_64 两套 Release 镜像已通过本机验收。轻量通过 SQLite、PostgreSQL 与 MySQL，完整通过 94 条迁移、Redis Worker、Reverb、真实 HTTP、Artisan、SIGTERM 和容器重建恢复。两个许可包、106 个 Debian 二进制包的版权及 241 个对应源码文件已复核。 [轻量制品](audits/08-04/docker.md#rel-v01-968058847-linux-default) · [完整制品](audits/08-04/docker.md#rel-v01-968058847-linux-full) · [Reverb 故障复验](audits/08-02/README.md#rel-v01-968058847-reverb)

同候选的完整镜像从 `fa485da85` 升级后切回，实际验证 94 条迁移、原有 MySQL 数据、挂载存储及停机期间 Redis 作业恢复。 [升级与回滚](audits/rel-v01-distribution.md#rel-v01-968058847-rollback)

同候选在 Windows Docker Desktop WSL2 后端复验同一容器异常退出与自动拉起、PostgreSQL 待处理作业恢复、SIGTERM 排空及显式关停恢复。AMD64 和 ARM64 的 Buildx 静态构建检查无警告。 [WSL2 托管](audits/rel-v01-windows-hosting.md#rel-v01-968058847-wsl2-hosting)

`968058847` 的原生 Windows x64 两套 ZIP 通过登录会话任务定时启动、自动拉起、实际 Worker 恢复和退出。轻量通过三库和 ConPTY，完整通过 MySQL 94 条迁移与 Redis 作业。两套制品的 PE、摘要和随附许可均已核对。 [轻量制品](audits/extension-release-licenses.md#rel-v01-968058847-windows-default-zip) · [完整制品](audits/extension-release-licenses.md#rel-v01-968058847-windows-full-zip) · [原生托管](audits/rel-v01-windows-hosting.md#rel-v01-968058847-windows-full-hosting)

同候选的两个完整构建与 Rustdoc 导出触及 32 GB 停线。守卫持锁回收约 36.18 GB，可用空间恢复至约 81.12 GB。已复核冻结归档和两个轻量制品的摘要，后续构建顺序恢复。 [停线与制品核对](audits/rel-v01-msrv.md#rel-v01-968058847-workspace)

同候选的 Windows 和 Linux 轻量制品补验 36 条启动错误路径。实际服务、路由表与配置缓存拒绝六类无效配置，修正后同一安装恢复配置缓存与路由读取。 [启动错误传播](audits/00-02/lr-01-macos-skeleton.md#rel-v01-968058847-startup-classification)

原生 Windows x64 的 `install:full` 用 `968058847` 独立程序复验只读计划和四条实际拒绝路径，8,129 个隔离源码文件的摘要一致。完整首装及原位重装复用先前本机实测。 [当前预检](audits/00-03/init-full.md#rel-v01-968058847-windows-install-plan) · [首装与重装](audits/00-03/init-full.md#rel-v01-8e97c-windows-install)

同候选的 39 库 Rustdoc 与三语站点通过双前缀浏览器检查，每个前缀核对 7,338 条章节锚点。两个归档与匹配许可已通过本机收件。 [文档与浏览器](audits/laravel-rust-navigation.md#rel-v01-968058847-docs) · [文档取件](audits/rel-v01-distribution.md#rel-v01-968058847-doc-downloads)

同候选六组制品及匹配许可通过回环下载，核对 14 项摘要、八份不同 MPL 源码和 241 个 Debian 对应源码文件，并以 `dpkg-source` 解包五个软件包复核版本。错配许可拒绝和缺失地址 404 通过。 [六组制品本机收件](audits/rel-v01-distribution.md#rel-v01-968058847-all-downloads)

同候选的 Linux 制品使用两个独立容器复验 SQLite、MySQL、PostgreSQL 和 Redis Worker 的作业领取竞争，四种后端各只执行一次，队列均正常清空。 [四后端 Worker 竞争](audits/08-04/docker.md#rel-v01-968058847-worker-contention)

2026-12-28 已冻结包含 Reverb 修复的 `fa485da85`。核对 Git 归档的 8,129 个常规文件、根与验收锁文件，以及完整预设的 69 项安装投影。归档摘要为 `74d71c2c22026c75a4496bb1890046e0fd55adef2e54fa707059fbfa7b4fff2a`。首轮并行构建触及 32 GB 停线，守卫持锁释放约 36.43 GB，保留候选和独立制品，恢复时顺序执行。原始目录为 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/`。

同一新候选的两套 Linux x86_64 Release 已通过本机部署、关停和恢复。轻量通过三库，完整通过 94 条迁移、Redis Worker、实际 HTTP 和修复后的 Reverb。两套许可随附、Debian 对应源码清单、格式与测试目标发现已经核对。完整镜像从 `16b3311bd` 升级并切回，保留数据库、文件及队列中的业务数据。 [Linux 与 Compose](audits/08-04/docker.md#rel-v01-fa485da85-linux) · [升级与回滚](audits/rel-v01-distribution.md#rel-v01-fa485da85-rollback) · [冻结源码与格式](audits/rel-v01-msrv.md#rel-v01-fa485da85-workspace)

`fa485da85` 的 39 库 Rustdoc 与三语站点通过双前缀浏览器检查，两个归档和匹配许可也通过收件校验。原生 Windows x64 两套 ZIP 已通过任务计划托管、Worker 恢复及许可检查。轻量通过三库和 ConPTY，完整通过 94 条迁移、MySQL 与 Redis。 [文档站点](audits/laravel-rust-navigation.md#rel-v01-fa485da85-docs) · [文档取件](audits/rel-v01-distribution.md#rel-v01-fa485da85-doc-downloads) · [两套 Windows ZIP](audits/rel-v01-windows-hosting.md#rel-v01-fa485da85-windows-full-hosting)

同候选的两个实际 Linux Reverb 进程通过 Redis 旧订阅确认、旧退订和旧续租结果晚到的隔离复验。新订阅保持有效，当前租约过期后只关闭对应连接。实际制品在 WSL2 通过标准错误阻塞、用户频道诊断脱敏及慢 WebSocket 写超时，同时保持其他连接服务。 [Redis 竞争验收](audits/08-02/README.md#rel-v01-fa485da85-presence-races) · [写入隔离](audits/08-02/README.md#rel-v01-fa485da85-backpressure)

Windows 上的 Docker Desktop WSL2 使用同一轻量镜像验证异常自动重启、SIGTERM 等待 PostgreSQL 作业完成、Compose 显式停止及恢复。Buildx 对 AMD64 和 ARM64 的静态构建检查无警告。 [WSL2 托管和 Buildx](audits/rel-v01-windows-hosting.md#rel-v01-fa485da85-wsl2-hosting)

同候选六组制品在本机下载入口核对匹配许可、14 项摘要、八份不同的 MPL 对应源码和 241 个 Debian 源码文件，错配拒绝与缺失 404 通过。三项上游提交未更新，归属仍由发布责任人确认。 [本机收件与发布条件](audits/rel-v01-distribution.md#rel-v01-fa485da85-all-downloads)

候选 `fa485da85` 在 Windows x64、Rust 1.99.0 通过工作区与独立验收清单的格式、测试目标发现及全目标严格 Clippy。Reverb 慢诊断定向单元测试通过。 [候选门禁](audits/rel-v01-msrv.md#rel-v01-fa485da85-workspace) · [Reverb 慢诊断](audits/08-02/README.md#rel-v01-fa485da85-backpressure)

LR-04 邮件附件通过实际 HTTPS 的证书信任和主机名拒绝、含凭据 URL 拒绝、上传、应用根相对路径和独立 Worker。实际 SMTP 验证故障切换后的完整 MIME，Worker 重试保留投递键及显式 Message-ID。新增范围只涉及测试。托管 Resend 下载续按供应商条件验收。 [附件回归](audits/06-06/README.md#mail-attachment-https-and-relative-path)

LR-01／03 搜索、工作流及队列启动的 23 项定向回归通过。搜索实测三库，新增消费者核对缓存读回、同名驱动的应用隔离及初始化后的替换拒绝。 [搜索与启动消费者](audits/02-04/README.md#search-runtime-cached-consumers)

LR-03 修复连接和事务的四个查询别名丢失应用调用位置。SQLite、MySQL、PostgreSQL 验证查询通知、驱动失败、两级事务钩子及保存点，Telescope 实际 HTTP 核对持久化来源。涉及生产源码，后续冻结候选须包含本批。 [事务诊断回归](audits/02-04/README.md#transaction-control-query-diagnostics)

LR-03 修复 MySQL BLOB 字段默认值的 Schema 表达式。SQLite、MySQL、PostgreSQL、MariaDB 实测建表、加列和逐字节读回，前三库复验 SQL 字面量往返及输入拒绝。三语迁移章节记录 MySQL 8.0.13 的版本边界。 [字面量与 Schema 回归](audits/02-04/README.md#schema-blob-default)

LR-03 的 `Db` 门面异步转发已保留应用调用点。三库验证在命名连接作用域外创建查询、作用域内逆序执行和驱动错误，Telescope 实际 HTTP 复验持久化查询来源。 [门面查询来源](audits/02-04/README.md#db-facade-query-callers)

Telescope 修复含非 ASCII 引号参数的 `text/plain` 响应误分类。SQLite、MySQL、PostgreSQL 通过实际入站 HTTP、回环出站及仓储读取，复验大小上限和 HTML 对照。 [媒体类型回归](audits/telescope/README.md#plain-response-media-type)

Pulse 的慢操作、异常和缓存明细表统一展示前 100 行。真实 SQLite 应用和 Windows Chrome 通过 100／101 行、截断提示及原有看板流程。 [明细表浏览器回归](audits/pulse/README.md#dashboard-table-row-limit)

独立示例的 HTTP 验收夹具已启用 Artisan 的回环端口重试。Linux x86_64 同时启动两个真实 Pulse 示例，分别通过授权请求。Pulse 独立目标三项顺序及并行实测通过。 [并行示例端口](audits/testing-rust.md#example-host-ports)

2026-12-28 Reverb Redis 连接管理器显式采用 `REDIS_TIMEOUT`。Linux 开发 Release 经真实 Redis 验证延迟确认、超时清理和同连接重试，同时覆盖签名发布错误、精确时效边界、跨节点统计和用户终止。后续冻结的候选制品需包含这次源码修复。 [Redis 客户端超时](audits/08-02/README.md#redis-configured-timeout)

2026-12-28 候选 `16b3311bd` 的原生 Windows x64 轻量与完整 Release ZIP 均通过登录会话自动拉起、关停恢复和实际 Worker。轻量通过三库和 ConPTY，完整通过 94 条 MySQL 迁移及独立 Redis 队列，两套随附许可均经归档内容与摘要核对。 [Windows 轻量制品](audits/extension-release-licenses.md#rel-v01-16b3311bd-windows-default-zip) · [Windows 完整制品](audits/extension-release-licenses.md#rel-v01-16b3311bd-windows-full-zip)

2026-12-28 候选 `16b3311bd` 的 Linux 完整 Release 通过 Reverb 三进程、Redis 多节点、签名发布、统计超时与恢复、缓存重放和用户终止。三语文档补充了统计超时后事件可能已经送达，以及未订阅连接也会按登录身份终止的行为。更新后的正文随下一次文档站快照集成。独立与托管入口均提前拒绝非法启动配置，独立监听实测文件上限提升和 Artisan 重启退出。 [Redis 多节点](audits/08-02/README.md#rel-v01-16b3311bd-reverb-redis) · [启动与退出](audits/08-02/README.md#rel-v01-16b3311bd-reverb-start)

2026-12-28 候选 `16b3311bd` 的 Linux x86_64 轻量与完整 Release 均通过 Docker Desktop 复验。轻量通过 SQLite 独立容器与 PostgreSQL、MySQL 的 Compose。完整通过 94 条迁移、Redis Worker、HTTP、Artisan、SIGTERM 和容器重建。两套重新导出的 OCI 证明均指向候选归档，运行层和设置与初次导出一致。 [本机 Linux 镜像与部署](audits/08-04/docker.md#rel-v01-16b3311bd-linux)

同一 Linux 候选通过 Reverb 独立与嵌入模式的直接 HTTPS／WSS、慢握手、无效证书配置、关停、包发现和资源发布。轻量预设保持 Reverb 关闭。托管磁盘配置缓存也在两套候选镜像复验通过。 [直接 TLS](audits/06-04/README.md#reverb-direct-tls-linux) · [托管磁盘](audits/06-04/lr-04-storage.md#managed-disk-local-s3)

同一候选的两套 Windows ZIP、两套 Linux OCI、Rustdoc 和三语站点已完成本机收件演练。实测下载六组制品及许可，核对 14 个外层摘要、八份不同 MPL 源码和 241 个 Debian 源码文件。 [收件证据](audits/rel-v01-distribution.md#rel-v01-16b3311bd-all-downloads)

2026-12-28 候选 `16b3311bd` 在 Windows x64 复验默认应用、Artisan、数据库 Worker 与实际 HTTP，14 个 Cargo 目标报告 318 项通过。Telescope 夹具按应用隔离诊断表，排序夹具按数据库方言核对绑定符，随后 SQLite 的 Provider 95 项、MySQL 7 项和 PostgreSQL 16 项通过。同一候选的两项独立 Blade 消费者通过，其中原生块使用守卫工具链和骨架一致的 MSVC 线程栈。 [三库与应用回归](audits/rel-v01-msrv.md#rel-v01-16b3311bd-windows-consumers) · [Blade 测试入口](audits/testing-rust.md#windows-rust-naming-encoding)

同一 Windows 候选通过三语 Artisan 的 255 个示例、29 次实际生成和发布命令，以及生成的验证代码与假磁盘的独立 HTTP 消费者。 [三语教程与生成器](audits/testing-rust.md#windows-artisan-tutorials) · [假磁盘](audits/06-04/lr-04-storage.md#fake-disk-http-consumer)

同一 Windows 候选通过 Reverb 包的 27 项回归。Rust 与 Nginx TLS 代理各通过 11 项，真实浏览器核对 Echo／Pusher 的 HTTPS、WSS、频道、Artisan 投递及重连。 [Reverb 协议与代理](audits/08-02/README.md#rel-v01-16b3311bd-reverb-windows)

同一候选的托管磁盘通过 Windows x64 的本机 S3 消费者，覆盖实际对象读写、未签名读取拒绝、签名上传和下载。留存的两套 Linux 镜像通过托管磁盘配置、缓存和轻量预设隔离检查。 [托管磁盘](audits/06-04/lr-04-storage.md#managed-disk-local-s3)

2026-12-28 冻结候选 `16b3311bd` 通过 Windows x64 Rust 1.99.0 的 879 目标格式及全工作区严格 Clippy。39 库 Rustdoc、双前缀三语站点、两份许可随附和本机取件均通过。依赖清单和完整安装构建输入已复核，实际应用回归继续按候选执行。 [工作区门禁](audits/rel-v01-msrv.md#rel-v01-16b3311bd-workspace) · [文档验收](audits/laravel-rust-navigation.md#rel-v01-16b3311bd-docs) · [文档取件](audits/rel-v01-distribution.md#rel-v01-16b3311bd-doc-downloads)

2026-12-28 PostgreSQL 预备语句缓存借用 SQL 并复用命中的类型键。实际 PostgreSQL 18.7 通过 9 个消费者，包含 16／17 个参数、缓存淘汰和失效后的查询恢复。 [开发回归](audits/laravel-rust-v030-delta.md#postgres-statement-lookup)

2026-12-28 CORS 在后续中间件和处理器运行前检查来源。Windows x64 的真实 TCP 覆盖规范化请求头后的允许来源、预检、错误及响应头合并。 [开发回归](audits/00-02/lr-02-http-testing.md#cors-incoming-origin)

2026-12-28 对照固定版上游差异核对历史发行、升级说明、CI 客户端和骨架框架依赖。复用本地路径依赖、三语升级和隔离数据库的既有证据。 [固定版差异账本](audits/laravel-rust-v030-delta.md#框架发布差异)

2026-12-28 Telescope 慢查询阈值采用固定上游比较规则。SQLite、MySQL 和 PostgreSQL 经实际 HTTP 查询核对启动配置、慢查询标记和标签。 [开发回归](audits/telescope/README.md#telescope-query-slow-threshold)

2026-12-28 Pulse 数据库存储批大小接受表示正整数的数字文本。SQLite、MySQL 和 PostgreSQL 经同一 HTTP 请求验证实际分批写入、无效配置拒绝及保留期。 [开发回归](audits/pulse/README.md#pulse-database-chunk-values)

2026-12-28 LR-06 对照固定 v0.3.0 索引核对全部 68 章的顺序、222 个三语目标及 113 条消费者证据链接。章节映射已复核，剩余示例与最终站点验收按原矩阵执行。 [完整三语导航账本](audits/laravel-rust-navigation.md)

2026-12-28 Telescope 按有效主机名排除诊断域名的请求。SQLite、MySQL 和 PostgreSQL 经实际内核核对端口、大小写及可信代理，并验证诊断和处理器事件记录。 [域名消费者](audits/telescope/README.md#request-domain-policy)

2026-12-28 Telescope 请求采集按解码后的应用路径匹配。SQLite、MySQL 和 PostgreSQL 经真实 HTTP 核对根路径、编码、尾斜杠与允许清单优先级，并分别核对请求条目与处理器事件。 [路径过滤回归](audits/telescope/README.md#request-path-policy)

2026-12-28 LR-06 补入开发环境、目录、日志、追踪、扩展、限流、WebSocket、授权、加密、哈希及字符串等十二章的实际消费者。核对三语 36 个目标和 20 条证据链接，最终制品和未核示例继续按专项追踪。 [三语导航账本](audits/laravel-rust-navigation.md)

2026-12-28 LR-06 核对 Context、视图、模板、Head、广播、并发任务、文件存储和进程八章。三语 24 个目标及 19 条消费者证据链接通过复核。 [三语导航账本](audits/laravel-rust-navigation.md)

2026-12-28 Pulse 的两条迁移使用所属应用的采集开关，测试环境可跳过不受支持的具名连接。SQLite、MySQL、PostgreSQL 和 MariaDB 实测 Artisan 跳过、拒绝、账本及受支持配置恢复。 [迁移消费者](audits/pulse/README.md#pulse-migration-switch)

2026-12-28 Windows 代码页 936 的 Rust 命名检查已修复，42 个工作区成员和未登记测试的拒绝路径通过。Blade 算术夹具使用独立二进制，Windows 实测 HTTP、Artisan 启动脚本和关停通过。Linux Artisan 终端目标发现七项，脚本参数和生成器 PTY 两项通过。 [开发记录](audits/testing-rust.md#windows-rust-naming-encoding)

2026-12-28 LR-06 从固定 Laravel Rust v0.3.0 核对路由、处理器、会话、Cookie、CSRF 和异常六章。三语目标及 12 条消费者证据链接通过复核，处理器的直接第三方提取签名继续跟踪。 [三语导航账本](audits/laravel-rust-navigation.md)

2026-12-28 Pulse 数据库存储在下一次写入和清理时读取当前批大小与保留期。SQLite、MySQL 和 PostgreSQL 实测 HTTP、Artisan、批分割、零配置拒绝和清理回落。 [三库消费者](audits/pulse/README.md#pulse-database-runtime-settings)

2026-12-27 Windows x64 代码页 936 下修复工作区版本探针读取 UTF-8 清单的问题。42 个成员的默认版本、框架升级与独立应用版本均通过，LF／CRLF 清单及锁文件逐字节恢复。 [版本工具验收](audits/workspace-versions/README.md#windows-tooling-manifest-encoding)

2026-12-27 LR-06 核对固定 Laravel Rust v0.3.0 的数据库与模型八章，登记新通过的四库 Schema 会话诊断和真实 Meilisearch 模型搜索，以及已验证的模型、关系、工厂和迁移入口。其余章节示例继续按专项核对。 [三语导航账本](audits/laravel-rust-navigation.md)

2026-12-27 修复 Schema 会话执行失败时丢失 SQL 诊断的问题。SQLite、MySQL、PostgreSQL 和 SQL Server 实测确认保留原始驱动错误、调用位置和读写类型，隐藏绑定值，失败后仍可在原会话查询。SQL Server TLS 上的七项连接、事务及 Schema 回归通过。 [四库日志与验收](audits/02-04/README.md#schema-session-query-errors)

2026-12-27 Windows x64 和 Docker Desktop 的 Meilisearch 1.15.2 均通过 Hugging Face 真模型验收。Artisan 写入两条 384 维向量，真实 HTTP 返回首个相关模型，索引删除后返回 404。Meilisearch 五项回归通过，三个外部驱动的 Cargo 测试目标已声明 `search` 依赖。 [模型搜索消费者](audits/02-04/README.md#meilisearch-hugging-face-consumer)

2026-12-27 核对已通过的 Windows HTTP 回归日志，待办中的构造、连接、状态与解码四个具体用例均有实际结果。扩展联验按各专项接续。 [已验消费者](audits/06-04/README.md#native-http-error-consumer-evidence)

2026-12-27 冻结候选的 Redis 单开组合在实际 Redis 8.12.0 上通过四项定向回归，覆盖具名连接、快捷命令、TTL、脚本缓存、管道、事务失败、独占阻塞连接及订阅重连。 [Redis 实际消费者](audits/02-04/README.md#redis-native-consumer-recovery)

2026-12-27 冻结候选 `5af36abe7` 的 Windows x64 完整 Release ZIP 通过 MySQL 94 条迁移、Redis Worker、HTTP、自动拉起及正常关停。与同候选其余发布制品和文档共六组完成收件验收，复核 14 个摘要、八份不同 MPL 源码及 241 个 Debian 源码文件。 [完整 Windows 制品](audits/extension-release-licenses.md#rel-v01-5af36abe7-windows-full-zip) · [六组收件验收](audits/rel-v01-distribution.md#rel-v01-5af36abe7-full-platform-download)

2026-12-27 冻结候选 `5af36abe7` 在独立 SQL Server 2022 实例通过 IPv6 TLS。Windows x64 复验三种配置、认证拒绝和三条迁移，Linux x86_64 通过真实 Go 版 `sqlcmd` 的 Artisan 输入输出和错误 CA 拒绝。 [实际 SQL Server 验收](audits/rel-v01-msrv.md#rel-v01-5af36abe7-sqlsrv-tls)

2026-12-27 冻结候选 `5af36abe7` 的默认 Blade 和完整预设 Inertia 各通过 50 份交付清单、生产构建及实际前端入口复验。修复了交付依赖负例在干净隔离源码中假定已有临时目录的问题。 [生成项目交付依赖](audits/dependency-decoupling.md#rel-v01-5af36abe7-delivery-dependencies)

2026-12-27 冻结候选 `5af36abe7` 的完整 Linux OCI 加入本机收件演练。五组制品及匹配许可、八份不同 MPL 源码、75 个 Debian 源版本及 241 个文件均通过。 [完整 Linux 收件验收](audits/rel-v01-distribution.md#rel-v01-5af36abe7-linux-full-download)

2026-12-27 LR-06 从固定 Laravel Rust v0.3.0 核对缓存、事件、队列、调度、Redis 和通讯共九章，补入实际 HTTP、Artisan、Worker 与协议夹具的既有证据。余下示例和正式供应商按逐章账本跟踪。 [三语导航账本](audits/laravel-rust-navigation.md)

2026-12-27 固定 Pulse 用真实 Chrome 验证 Livewire 更新的原页面归因、忽略规则及认证用户计数。实际面板通过授权、六小时周期、慢请求用量切换和自动轮询。 [上游与原生消费者证据](audits/pulse/README.md#livewire-browser-request-oracle)

2026-12-27 冻结候选 `5af36abe7` 的 Linux x86_64 完整 Release 复用 69 项已验安装产出，从 44 个默认 feature 构建并通过实际 Compose。MySQL 的 94 条迁移含三条新增 Webhook 迁移，Redis Worker、HTTP、关停和重建恢复通过，匹配许可附八份 MPL 源码。 [完整镜像](audits/08-04/docker.md#rel-v01-5af36abe7-linux-full) · [许可证明](audits/rel-v01-distribution.md#rel-v01-5af36abe7-linux-full-license)

2026-12-27 冻结候选 `5af36abe7` 的 Windows 轻量 ZIP 与 Docker Desktop WSL2 后端均复验了自动拉起、实际 Worker 接续和正常关停。 [两类托管证据](audits/rel-v01-windows-hosting.md#rel-v01-5af36abe7-default-hosting)

2026-12-27 冻结候选 `5af36abe7` 的 Windows x64 通过 3 项同步启动用例和 4 项认证邮件用例。实测捕获 `Rc` 的回调、跨线程启动、Artisan，以及 SQLite、MySQL、SMTP 的密码重置和邮箱验证。 [启动与认证邮件记录](audits/rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth)

2026-12-27 冻结候选 `5af36abe7` 的 Windows x64 启动、配置缓存、类型化 HTTP 验证、认证、服务替换和签名重定向通过 19 个 Cargo 目标的 108 项实测。 [验证范围与命令](audits/rel-v01-msrv.md#rel-v01-5af36abe7-http)

2026-12-27 冻结候选 `5af36abe7` 的 Windows x64 数据库 TLS 与快照入口通过全部五项框架用例。原生 MySQL 和 PostgreSQL 客户端实测身份拒绝、双向 TLS、Artisan 建库和快照恢复。 [两库验收](audits/rel-v01-msrv.md#rel-v01-5af36abe7-database-tls)

2026-12-27 冻结候选 `5af36abe7` 的 Windows、Linux 轻量制品与两份文档归档已通过本机收件演练。匹配的许可包、四份不同 MPL 源码、75 个 Debian 源版本及 241 个文件均重新核对。 [许可与收件记录](audits/rel-v01-distribution.md#rel-v01-5af36abe7-download)

2026-12-27 冻结候选 `5af36abe7` 的 Linux x86_64 轻量 Release 镜像通过 SQLite 独立容器、PostgreSQL 与 MySQL Compose。代理关停和恢复已验，PostgreSQL 的在途任务在 SIGTERM 后完成。 [镜像与部署证据](audits/08-04/docker.md#rel-v01-5af36abe7-linux-default)

2026-12-27 冻结候选 `5af36abe7` 的 Windows x64 轻量 Release 和独立 ZIP 通过三库迁移、HTTP、Artisan、独立 Worker、关停恢复和 Windows ConPTY 安装向导。 [制品与复跑证据](audits/extension-release-licenses.md#rel-v01-5af36abe7-windows-default-zip)

2026-12-27 冻结候选 `5af36abe7` 的 39 库 Rustdoc、三语站点双前缀和两份归档已验。两份制品及匹配许可包经本机 HTTP 下载逐一核对。 [三语站点](audits/laravel-rust-navigation.md#rel-v01-5af36abe7-docs) · [收件验收](audits/rel-v01-distribution.md#rel-v01-5af36abe7-doc-licenses)

2026-12-27 REL-V01 冻结候选 `5af36abe7` 的 Windows x64 全仓格式和严格 Clippy 已通过。三份隔离源码与 Git 归档逐文件一致，八组锁定依赖与此前候选一致。 [候选门禁](audits/rel-v01-msrv.md#rel-v01-5af36abe7-windows)

2026-12-27 Tinker 兼容引擎保留应用依赖锁并定位 Windows 动态标准库。冻结候选 `5af36abe7` 的 Windows x64 标准 Release 通过公开应用模型、全部四项真实引擎验收、普通 `PATH` 和 ConPTY。 [Tinker 验收记录](plans/tinker-native-repl.md#windows-standard-release-lockfile)

2026-12-27 SQLite 的原生操作由打开连接的模块执行。Windows 实测 Tinker 跨求值输入写入、提交和回读，框架八个 Cargo 目标在隔离三库中报告 145 项通过。 [SQLite 消费者验收](audits/02-04/README.md#sqlite-native-connection-owner)

2026-12-27 Telescope 入站与出站 HTTP 观察器接受程序化布尔 `size_limit`。三库实测零上限、默认上限及超过默认上限的允许值。 [响应上限验收](audits/telescope/README.md#boolean-response-size-limits)

2026-12-27 固定候选 `c0f3ffe41` 的 Linux x86_64 轻量 Release 镜像已通过 SQLite 独立容器、MySQL 和 PostgreSQL 的 Compose 部署，核对迁移、HTTP、Artisan、Worker、SIGTERM 与代理恢复。匹配的许可包复核四份 MPL 对应源码和当前镜像 106 份 Debian 版权。 [部署验收](audits/08-04/docker.md#rel-v01-c0f3ffe41-linux-default) · [镜像许可](audits/rel-v01-distribution.md#rel-v01-c0f3ffe41-linux-licenses)

2026-12-27 固定候选 `c0f3ffe41` 的 Windows x64 轻量 Release 已从独立 ZIP 通过 SQLite、MySQL、PostgreSQL、Artisan、Worker、HTTP 和 ConPTY 验收。轻量 ZIP 和两份文档 ZIP 连同许可包均通过本机收件验收，复核四份 MPL 对应源码与八组锁定依赖集合。 [制品验收](audits/extension-release-licenses.md#rel-v01-c0f3ffe41-windows-default-zip) · [收件验收](audits/rel-v01-distribution.md#rel-v01-c0f3ffe41-windows-licenses)

2026-12-27 集中验收固定 `c0f3ffe41`。Windows x64 全仓格式与严格 Clippy、真实 HTTP、Artisan、SQLite 迁移和 Worker 重启已通过。39 库 Rustdoc 与三语站点双前缀通过浏览器验收，两份文档制品及匹配的许可包通过本机收件测试。 [应用候选](audits/rel-v01-msrv.md#rel-v01-c0f3ffe41-windows) · [文档候选](audits/laravel-rust-navigation.md#rel-v01-c0f3ffe41-docs) · [许可下载](audits/rel-v01-distribution.md#rel-v01-c0f3ffe41-doc-licenses)

2026-12-27 P0-11 Rustdoc 导出器按 TOML 的 UTF-8 读取根清单。Windows 代码页 936、Python UTF-8 模式关闭的实际导出回归通过。 [清单编码验收](audits/laravel-rust-navigation.md#rustdoc-cargo-manifest-utf8)

2026-12-27 REL-V01 全特性 Rustdoc 暴露的 SES v2 编译问题已修复。实际 AWS SDK 回环确认配置默认值以及单封邮件覆盖租户、列表和主题。 [SES v2 邮件头](audits/06-06/README.md#ses-v2-materialized-email-headers)

2026-12-27 Pulse 在启动注册、请求和服务器心跳采样时共用记录器开关规则。三库实测实际 HTTP、动态停用和仓储，SQLite 另验 Artisan 心跳恢复。 [记录器开关](audits/pulse/README.md#individual-recorder-switch-values)

2026-12-27 LR-03 声明式多态预加载在链式调用中保留目标枚举。三库验证关系合并和子关系，独立编译实测枚举外目标拒绝。 [多态预加载目标类型](audits/02-04/README.md#chained-morph-target-types)

2026-12-27 Pulse 的缓冲上限接受数字文本。三库实测同一 HTTP 请求重新配置、触发实际写入以及无效输入的恢复。 [缓冲上限](audits/pulse/README.md#numeric-ingest-buffer)

2026-12-27 Telescope 的 Provider、Watcher 与面板统一采集开关判定。三库实测九组设置，核对实际采集、停用状态与独立注册。 [采集开关](audits/telescope/README.md#recording-switch-values)

2026-12-27 Telescope 的新诊断记录按请求脱敏名单遮盖 URL、重定向及相关头中的查询值。三库实测请求、重定向和存储。 [诊断 URL 脱敏](audits/telescope/README.md#request-uri-query-redaction)

2026-12-27 Pulse 慢查询的长度上限接受数字文本。三库实测完整 SQL 的忽略匹配、截断及零值保留原文。 [慢查询长度上限](audits/pulse/README.md#numeric-query-length)

2026-12-27 Pulse 的直接阈值、匹配规则和默认值使用同一数字文本转换。三库实测慢请求采集、首条空匹配回退和仓储计数。 [慢操作阈值](audits/pulse/README.md#numeric-thresholds)

2026-12-27 Pulse 记录器和指标面板使用相同的采样率读取规则。三库实测数字文本、科学计数法及实际采集。 [采样率配置](audits/pulse/README.md#numeric-sampling-rates)

2026-12-27 Pulse 用同一设置控制手动采集和默认 Recorder 登记。三库实测应用配置的禁用值、正常采集及已存指标读回。 [采集开关](audits/pulse/README.md#provider-recording-enabled)

2026-12-27 Windows 驱动扩展的验收宿主采用 MSVC 夹具入口栈设置。内容审核凭据撤回的 HTTP、Artisan 和 Worker 三库复验通过，审核和驱动测试目标通过严格 Clippy。 [测试夹具](audits/testing-rust.md#windows-driver-fixtures)

2026-12-27 Webhook 逐类型账本的 54 条旧测试引用已对应至现行 Rust 消费者，核对了 Cargo 发现结果及原有契约状态。 [原生证据索引](audits/webhooks/README.md#rust-contract-evidence)

2026-12-27 Webhook 出站新增签名消息 ID 和端点维度的投递查询。三库实测租户隔离、精确匹配、重放关联及快照清理后定位。 [出站查询](audits/webhooks/outbound-diagnostics.md#delivery-lookup)

2026-12-27 Webhook 批量重放命令及应用服务逐项授权并返回对应结果。三库实测部分失败、两种退出状态和独立 Worker，原投递历史继续保留。 [批量重放](audits/webhooks/outbound-replay.md#batch-replay)

2026-12-27 Webhook 已取消和已到期投递可经独立运维授权建立重放代次。三库实测 Artisan、Worker、授权撤回、端点许可和原尝试历史。 [终态投递恢复](audits/webhooks/outbound-replay.md#restore-terminal-delivery)

2026-12-27 Webhook 出站支持经应用授权复制消息，使用新的消息 ID 和当前订阅。三库实测并发幂等、范围隔离、审计、原文保留及 Artisan／Worker。 [复制为新消息](audits/webhooks/outbound-replay.md#copy-publication)

2026-12-27 Webhook 接收补派对重放授权、队列探测和入列确认采用共享等待预算。三库和 Redis 实测第三条意图留给下一轮，已入列任务仍由 Worker 处理。 [接收补派等待预算](audits/webhooks/dispatch-recovery.md#dispatch-recovery-batch-budget)

2026-12-27 应用启动在 `booted` 后校验默认密码哈希驱动。HTTP 验证自定义驱动首次使用时初始化，真实 Artisan 拒绝未知驱动并保留配置缓存状态。 [哈希驱动启动](audits/00-02/lr-01-macos-skeleton.md#hashing-default-driver-startup)

2026-12-27 Rust 验收夹具的父子进程采用中性标识。全仓品牌检查、三语正文及受影响的 10 个测试目标严格 Clippy 通过。 [夹具命名复核](audits/brand-review-2026-12-16.md#rust-fixture-branding)

2026-12-27 会话管理器拒绝将数组解释为配置对象。HTTP 内核和 Artisan 验证启动拒绝，SQLite、MySQL 与 PostgreSQL 回归正常会话。 [会话配置形状](audits/00-02/lr-01-macos-skeleton.md#session-config-object)

2026-12-27 应用启动与工作流存储惰性解析共用配置段读取。HTTP 和 Artisan Worker 回归验证拒绝数组配置。 [工作流配置形状](audits/06-04/lr-04-workflows.md#workflow-config-object)

2026-12-27 工作流在 `booted` 完成后校验服务注册器提供的存储配置。HTTP 和 Artisan 读取修正后的配置及进程内参数，Worker 拒绝无效最终配置。 [工作流启动](audits/06-04/lr-04-workflows.md#registrar-final-workflow-config)

2026-12-27 Pulse 原生指标端点拒绝已选卡片的结构化查询选项。SQLite 完整 Provider 和 MySQL、PostgreSQL 定向 HTTP 回归通过。 [指标参数类型](audits/pulse/README.md#pulse-query-option-types)

2026-12-27 失败任务存储在应用启动与提供器解析时共用配置校验。HTTP、Artisan Worker 和 `queue:failed` 实测拒绝类型错误，三库回归正常失败任务存储。 [失败任务配置](audits/06-04/lr-04-queue-dispatch.md#failed-job-storage-settings)

2026-12-27 队列启动按应用实际选定的驱动校验表名。同名自定义数据库驱动经 HTTP 读取自己的 `table` 设置，三库复验内置队列。 [驱动表名校验](audits/06-04/lr-04-queue-dispatch.md#queue-driver-table-validation)

2026-12-27 队列配置在 `booted` 完成后校验。HTTP 和 Artisan Worker 均可使用启动回调修正的配置，无效的最终设置仍按队列启动错误报告。 [最终队列配置](audits/06-04/lr-04-queue-dispatch.md#queue-final-startup-settings)

2026-12-27 显式关闭 Schema 会话后，Telescope 记录清理 SQL 的实际应用调用行。SQLite 和 MySQL 实测临时表清理与连接归还，PostgreSQL 复验现有 Schema 查询。 [Schema 会话清理](audits/telescope/README.md#schema-session-close-callers)

2026-12-27 安装器识别混合大小写的 Redis 会话并核对实际连接。停用命令拒绝移除程序化配置仍在使用的 Redis。Artisan 安装与配置缓存回归通过。 [安装与停用命令](audits/00-02/lr-01-macos-skeleton.md#session-driver-case-installation)

2026-12-27 会话驱动名统一忽略 ASCII 大小写。实际 Artisan、SQLite／MySQL／PostgreSQL HTTP、Redis 及后台设备列表和注销已回归。 [驱动名解析](audits/00-02/lr-01-macos-skeleton.md#session-driver-name-case)

2026-12-27 内置 Redis 会话在缺少 `redis` feature 时报告启动错误，应用注册的自定义会话和缓存驱动仍可用。已通过两种构建的 Artisan 测试及真实 Redis HTTP。 [Redis 会话启动](audits/00-02/lr-01-macos-skeleton.md#redis-session-driver-startup)

2026-12-27 内置数据库会话在应用启动时校验 `SESSION_TABLE`，Artisan 拒绝无效表名并保留配置缓存状态。三库回归通过，SQLite 和 PostgreSQL 实测限定表名的读写与清理。 [会话表名](audits/00-02/lr-01-macos-skeleton.md#database-session-table-startup)

2026-12-27 广播在 `booted` 结束后校验默认连接和队列设置。HTTP 实测同名连接更换驱动及延后注册，Artisan Worker 实测无效配置退出 1。 [广播启动校验](audits/00-02/lr-01-macos-skeleton.md#broadcast-final-startup-configuration)

2026-12-27 邮件在 `booted` 结束后校验最终配置。原生 Artisan Worker 拒绝无效配置，HTTP 验证启动期间注册的自定义传输可直接投递。 [邮件启动校验](audits/00-02/lr-01-macos-skeleton.md#mail-final-startup-configuration)

2026-12-27 调度的 `skip_app` 和 `skip` 在全部 `when_app` 与 `when` 条件之后执行。实际 Artisan 验证任务与任务组的准入错误、短路和后续任务继续执行。 [同步跳过条件](audits/06-05/README.md#synchronous-skip-order)

2026-12-27 调度同时启用重叠锁和分钟选举时，先检查旧任务持锁情况。同一分钟释放后，后续运行器可以接手。文件、Redis 和三库由独立 Artisan 进程实测。 [调度选举](audits/06-05/README.md#overlap-before-runner-election)

2026-12-27 原生 HTTP 客户端可直接从 `&UploadedFile` 构造附件。附件在出站请求和重试完成前持有上传暂存文件。 [上传文件转发](audits/06-04/README.md#forward-received-upload)

2026-12-27 Pulse 在请求终止时读取同一请求实例的备用身份，延后工作可通过 `remember_user` 归因。已有认证身份保持优先。 [请求终止用户归因](audits/pulse/README.md#termination-remembered-user)

2026-12-27 Telescope 可记录集合批次下一层普通与多态关联查询的应用位置。三库 HTTP 核对调用行、批次缓存及未知别名拒绝。 [集合批次嵌套查询](audits/telescope/README.md#nested-related-batch-callers)

2026-12-27 中断的事务会拒绝登记父级提交和回滚回调，普通提交回调共用同一检查。 [事务回调回归](audits/02-04/README.md#interrupted-transaction-callbacks)

2026-12-27 `DeliveredMessage` 的供应商回执头在读取延迟附件并重建 MIME 后仍可读取。Resend 回环复验回执、Message-ID 和附件顺序。 [MIME 回执回归](audits/06-06/README.md#deferred-mime-provider-receipt)

2026-12-27 MIME 邮件头使用应用时钟的 UTC 日期。真实 HTTP 验证预览与发送，回环附件下载验证重建 MIME 后日期一致。 [邮件日期回归](audits/06-06/README.md#mime-application-clock)

2026-12-27 可恢复的部分解码按类型化映射键关联成功成员。真实 HTTP 核对 JSON、表单和查询的条件校验、原始 IPv6 写法及等价键冲突。 [部分解码的映射键](audits/00-02/lr-02-validation.md#recovered-typed-map-keys)

2026-12-27 原生进程句柄只返回真实系统 PID，替身断言报告应用调用位置。Windows 子进程、旧式替身和异步启动回调均通过回归。 [进程 PID 与断言位置](audits/06-04/lr-04-workflows.md#native-process-fake-contracts)

2026-12-27 原生 HTTP 客户端保留传输构建和附件媒体类型的底层错误。真实回环与 Fake 复验错误缓存、合法上传及模拟命中时延迟构建传输。 [原生 HTTP 构造错误](audits/06-04/README.md#native-http-builder-causes)

2026-12-27 服务提供者登记同名迁移时，应用启动返回 `StartupError::Migrations`。实际 Artisan `migrate --force` 退出 1，诊断包含提供者和重复迁移名。 [迁移错误分类](audits/00-02/lr-01-macos-skeleton.md#provider-migration-classification)

2026-12-27 Pulse 慢查询和异常的位置开关按 PHP 真值处理运行时设置。SQLite、MySQL 和 PostgreSQL 经实际 HTTP 内核与仓储复验显式关闭、保留指标及启用时的源码位置。 [Pulse 位置开关](audits/pulse/README.md#recorder-location-values)

2026-12-27 应用对 `booted` 后的 `cache` 配置段执行对象校验。真实 TCP 探活返回 503，Artisan Worker 退出 1，回调仍可修复无效的初始配置。 [缓存启动校验](audits/00-02/lr-01-macos-skeleton.md#cache-configuration-object)

2026-12-27 Webhook 发送端收到重复 `Retry-After` 时采用配置退避。回环 HTTP、Artisan 和三库持久投递回归通过，复验单个等待秒数、HTTP 日期和重试截止。 [重复响应头](audits/webhooks/first-delivery.md#duplicate-retry-after)

2026-12-27 类型化校验在可恢复的部分解码中保留未受影响字段的 Serde 默认值，供比较条件读取。真实 HTTP 覆盖 JSON、稀疏表单和查询，并复验正文 `required_if` 的提交存在性及占位值隔离。 [部分解码的条件默认值](audits/00-02/lr-02-validation.md#recovered-conditional-defaults)

2026-12-27 类型化校验在标准 `Vec` 部分解码时按提交位置检查成功成员。真实 HTTP 核对 JSON、稀疏表单和自定义重排集合。 [有序列表部分解码](audits/00-02/lr-02-validation.md#ordered-list-partial-decoding)

2026-12-27 原生 HTTP 的流式拒绝保留状态与最多 8 KiB 的正文。真实 TCP 验证读到总截止时间仍保留已有字节，模拟录制与返回错误使用相同的诊断。 [流式拒绝响应](audits/06-04/README.md#native-stream-rejection-diagnostic)

2026-12-27 原生 HTTP 客户端关闭单次和总超时后，`Retry-After` 仍受退避时间约束。直接回环同时修复空写入请求的 411，并复验 GET、DELETE 的标头。 [重试预算](audits/06-04/README.md#native-retry-after-without-attempt-timeout) · [空正文长度](audits/06-04/README.md#native-empty-write-content-length)

2026-12-27 完整路径 PCRE 约束可读取含编码斜杠的解码路径，捕获仍遵守原请求路径段边界。真实 TCP 与 Artisan 路由缓存复验反向引用、环视、相邻与可选参数。 [编码路径上下文](audits/00-02/lr-02-routing.md#contextual-route-encoded-path)

2026-12-27 原生路由接入 Axum 部件与扩展快照、嵌套前缀、派生状态与可变正文。真实 TCP 验证路径捕获、快照独立和正文大小边界。 [Axum 部件快照与状态](audits/00-02/lr-02-routing.md#direct-axum-state-snapshot)

2026-12-27 Axum GET 表单仅读取查询串。原生路由支持 `RawQuery` 和 `RawForm`，已核对编码、重复键、POST 正文和原有拒绝响应。 [GET 表单抽取](audits/00-02/lr-02-routing.md#direct-axum-form-query)

2026-12-27 原生路由可直接接收 Axum `Request` 与 `Body`。真实 TCP 验证上传过程中读取首帧、实际路由参数、中间件已缓存正文与 413。 [原生传输正文抽取](audits/00-02/lr-02-routing.md#direct-axum-transport-stream)

2026-12-27 原生处理器可直接用 `Bytes` 和 `String` 读取有界正文。真实 TCP 验证二进制边界、文本空白、无效 UTF-8 的 400 及超限的 413。 [原始正文抽取](audits/00-02/lr-02-routing.md#direct-axum-raw-body)

2026-12-27 原生处理器可直接接收必需或可选的 Axum `MatchedPath`。真实 TCP 核对外层匹配、普通回退转发及缺失匹配时的 Axum 响应。 [直接匹配路径抽取](audits/00-02/lr-02-routing.md#direct-axum-matched-path)

2026-12-27 本机 HTTP 实测空 POST、PUT、PATCH 默认发送 `Content-Length: 0`，回归覆盖省略正文、空原始正文、空表单及 GET 和 DELETE 的标头。 [空正文回归](audits/06-04/README.md#native-empty-write-content-length)

2026-12-27 原生处理器直接接收 HTTP 方法、当前 URI、版本、请求头和 Axum 连接信息。实际 TCP 核对嵌套挂载，TestApp 验证模拟对端及缺失连接信息的拒绝。 [传输信息抽取](audits/00-02/lr-02-routing.md#direct-axum-transport-parts)

2026-12-27 HTTP 客户端启用测试模拟时，原始文件和 multipart 的录制及获准访问网络的重试共用同一份文件内容。 [文件重放回归](audits/06-04/README.md#native-recorded-upload-replay)

2026-12-27 Axum 路径抽取保留外层路由的 `MatchedPath`。实际 TCP 核对外层匹配、OpenRust 当前路由和百分号编码参数。 [外层路由标识](audits/00-02/lr-02-routing.md#axum-outer-matched-path)

2026-12-27 原生路由处理器可直接接收 Axum `OriginalUri`、必需扩展和可选扩展。实际 TCP 验证嵌套挂载下的原始 URI 和扩展，应用客户端复验缺失扩展。 [请求元数据抽取](audits/00-02/lr-02-routing.md#direct-axum-metadata)

2026-12-27 Artisan 启动失败时报告生命周期回调的原始原因和可取得的源码位置。实际 TCP 探活和普通请求继续返回通用的 503 与 500。 [控制台启动诊断](audits/00-02/lr-01-macos-skeleton.md#artisan-startup-diagnostics)

2026-12-27 `Sleep::until` 使用当前应用时钟计算绝对期限。并发 HTTP 回归核对两个独立应用的剩余时长、过期回零和相对等待。 [绝对等待回归](audits/07-01/README.md#absolute-sleep-clock)

2026-12-27 Telescope 记录通配多态类型发现的应用调用位置。三库通过实际 HTTP 和诊断仓储核对 11 条 SQL，覆盖筛选、预加载和未知别名。 [多态类型发现回归](audits/telescope/README.md#morph-discovery-callers)

2026-12-27 PostgreSQL 具名多态路径的缺失筛选已修复。原生关系回归验证空类型、悬空引用、软删除和空发现结果，三库 HTTP 同时通过嵌套路径。 [缺失筛选回归](audits/02-04/README.md#postgres-named-morph-absence)

2026-12-27 Pulse 在每次缓冲检查和批次入库时读取当前配置。三库通过实际 HTTP 验证同一请求内切换上限、清理赔率、配置回落和错误报告。 [动态入库配置](audits/pulse/README.md#dynamic-ingest-config)

2026-12-27 Horizon 原生面板已显示分组负载及成员，修复数字队列名排序和最大等待时间并列规则。Windows x64 的真实 Redis、Artisan 与 Chromium 桌面和移动回归通过。 [Horizon 负载与排序](audits/horizon/README.md#workload-dashboard)

2026-12-27 Telescope 记录生成主键、子查询插入、批量增减和各驱动支持的写入操作的应用调用位置。三库 HTTP 及诊断仓储核对实际数据与不支持的写入路径。 [直接写入回归](audits/telescope/README.md#direct-query-write-callers)

2026-12-27 Telescope 记录复合查询条件、原有回调及更新或插入分支的应用调用位置。三库通过实际 HTTP 和诊断仓储核对十条 SQL 与最终写入数据。 [复合查询回归](audits/telescope/README.md#compound-query-callers)

2026-12-27 Telescope 已能记录集合关联浏览、重读与显式预加载的应用调用位置。三库从 HTTP 和诊断仓储核对八条 SQL，以及已加载复用、越界和未知别名。 [集合关联回归](audits/telescope/README.md#collection-navigation-callers)

2026-12-27 Eloquent 单值读取在创建 Future 时登记 SQL 调用位置。三库 HTTP 及诊断仓储核对六条查询，覆盖空列和两种记录数错误。 [单值读取回归](audits/telescope/README.md#model-value-callers)

2026-12-27 Pennant 将跨作用域的批量特性名称排序去重。实际 HTTP 和 Blade 回归核对单次读取、两个作用域的独立值及缺值停用。 [外部特性批量读取](audits/pennant/README.md#external-feature-batch)

2026-12-27 Horizon 长等待告警支持小数阈值和数值文本，保留整数零的停用语义。隔离 Redis 实测默认监听器、通知内容及去重回归。 [等待阈值回归](audits/horizon/README.md#numeric-wait-thresholds)

2026-12-27 Pulse 组合队列记录器分别报告采样错误。三库验证真实入队、健康指标入库，以及 Artisan Worker 消费和清空队列。 [组合队列回归](audits/pulse/README.md#combined-queue-recorder-errors)

2026-12-27 Pulse 组合请求记录器隔离配置错误。三库实测已认证 HTTP 请求成功，单次错误被报告，另一记录器继续入库。 [组合请求记录器回归](audits/pulse/README.md#combined-request-recorder-errors)

2026-12-27 Telescope 将模型工厂延迟写入归到 `lazy` 回调的创建位置。三库实测单条和批量、父模型、重复调用及丢弃未等待操作。 [延迟写入回归](audits/telescope/README.md#factory-lazy-callers)

2026-12-27 模型工厂的父模型、最终状态及静默创建入口保留 SQL 调用位置。三库 HTTP 回归核对父模型身份、最终属性和八个应用调用点。 [父模型与状态回归](audits/telescope/README.md#factory-state-callers)

2026-12-27 模型工厂 `create_one`、`create_many` 和对应静默入口记录 SQL 调用位置。三库通过实际 HTTP 数据写入、属性覆盖和批次数量延迟消耗回归。 [工厂创建回归](audits/telescope/README.md#factory-create-callers)

2026-12-27 模型工厂直接插入记录默认与显式连接、带父模型的单条和批量调用。三库核对真实 HTTP 写入、空批次和八条 SQL 的应用来源。 [工厂插入回归](audits/telescope/README.md#factory-insert-callers)

2026-12-27 数据库版本与会话计数记录调用点。三库通过 HTTP 文件和行号回归，MySQL 与 PostgreSQL 另通过 Artisan 计数及告警去重。 [连接诊断回归](audits/telescope/README.md#connection-diagnostic-callers)

2026-12-27 Telescope 邮件诊断将无地址的字段写为空数组。三库验证按值接口与借用式门面的无 ID 回执、应用邮件头及诊断 MIME。 [邮件诊断回归](audits/telescope/README.md#mail-addresses-and-receipts)

2026-12-27 Telescope 的 `TELESCOPE_RESPONSE_SIZE_LIMIT` 支持有限非负小数。三库回归覆盖实际启动、HTTP 完整正文与诊断仓储的字符边界。 [响应上限回归](audits/telescope/README.md#request-response-limit-environment)

2026-12-27 Pulse 按固定 Livewire 语义归因数字和布尔页面路径，跳过结构路径。三库通过真实 HTTP、用户计数及慢请求仓储回归。[Livewire 路径类型回归](audits/pulse/README.md#livewire-memo-path-values)

2026-12-27 LR-01 启动回调及立即注册的 Provider 发生 panic 时返回对应启动错误，原因保留源码位置。实际 TCP 复验启动失败响应和诊断隔离。[启动钩子诊断回归](audits/00-02/lr-01-macos-skeleton.md#startup-hook-panic-diagnostics)

2026-12-27 LR-01 显式启动等待被取消后，后续 HTTP 请求接续同一次启动。实际 TCP 健康请求返回 200，启动钩子只执行一次，释放应用时挂起资源也会释放。[启动接续回归](audits/00-02/lr-01-macos-skeleton.md#explicit-boot-cancellation)

2026-12-27 LR-01／LR-04 在 `booted` 后核对缓存驱动、故障转移链和默认存储。实际 HTTP 通过晚注册存储读写，MySQL 和 Redis 夹具验证独立 Artisan 的配置错误、隔离锁和迁移结果。[缓存启动回归](audits/06-04/lr-04-cache-native.md#default-cache-startup-check)

2026-12-27 WH-05 出站恢复按当前可领取时间选择有界批次。三库通过暂停项冷却后让另一条投递入队、独立 Worker 发送、到期收尾及暂停解除后继续投递。[恢复排序回归](audits/webhooks/outbound-backlog.md#paused-endpoint-recovery-order)

2026-12-27 LR-01 搜索启动检查已拒绝非对象配置，避免错误格式静默采用默认驱动。应用启动、HTTP 搜索和队列回归通过。 [搜索配置对象回归](audits/00-02/lr-01-macos-skeleton.md#search-configuration-object)

2026-12-27 Telescope 记录普通和多态集合关联批次的应用调用行。三库核对首次加载的 SQL 数量、文件与行号，以及复用已加载结果。 [集合批次来源回归](audits/telescope/README.md#collection-relationship-batch-callers)

2026-12-27 Pulse 修复非空对象或数组形式的 Livewire 快照误计为更新路由请求。三库实测无效输入跳过采集，空快照和有效页面快照沿用对应归因。 [Livewire 快照类型回归](audits/pulse/README.md#livewire-snapshot-input-shape)

2026-12-26 LR-01 搜索和工作流启动校验改在 `booted` 后读取最终配置。HTTP、Artisan 及 Worker 启动回归通过，覆盖回调修正配置和引入无效设置。 [启动校验回归](audits/00-02/lr-01-macos-skeleton.md#search-workflow-booted-settings)

2026-12-26 LR-04 HTTP 构建器在仍有尝试次数时才评估重试条件。真实 503 回归核对两种构建器的请求次数、条件调用和最后响应。 [重试条件回归](audits/06-04/README.md#http-retry-condition-budget)

2026-12-26 LR-03 回调式按键分块在查询回调后验证单一来源。三库在执行 SQL 前拒绝回调加入的直接联合，包装成子查询后可正常续页。 [联合分块回归](audits/02-04/README.md#keyset-callback-union)

2026-12-26 LR-03 偏移分块采用查询回调后的排序、偏移量及总行数限制。SQLite、MySQL 和 PostgreSQL 验证普通查询、模型懒加载及事务回滚后读取失效。 [偏移分块回归](audits/02-04/README.md#offset-chunk-callback-window)

2026-12-26 LR-03 Eloquent 编号和简易分页在查询回调后选择排序。三库验证链式和 `PageOptions` 入口按降序读取第二页，编号分页返回正确总数。 [模型偏移分页回归](audits/02-04/README.md#model-offset-order-fallback)

2026-12-26 LR-03 Eloquent 游标在查询回调后选择主键兜底排序。SQLite、MySQL 和 PostgreSQL 验证回调声明降序、链式入口与显式游标参数接续。 [模型游标回归](audits/02-04/README.md#model-cursor-order-fallback)

2026-12-26 LR-03 按键分块在联结的输出别名重复时，按限定键的位置续页。三库验证读取完整、事务内记录可见及回滚后分块失效。 [按键分块回归](audits/02-04/README.md#qualified-chunk-key-position)

2026-12-26 LR-03 底层与 Eloquent 的 `to_sql()` 统一返回 `Sql`。三库验证 SQL、绑定顺序、事务内预览和回调复用。已有字符串调用改读 `Sql::text()`，三语升级指南已同步。 [SQL 预览迁移](audits/02-04/README.md#native-sql-preview)

2026-12-26 LR-03 编号分页按查询回调后的分组统计总数。SQLite、MySQL 和 PostgreSQL 均通过分组总数与第三页记录的回归。 [编号分页回归](audits/02-04/README.md#numbered-page-callback-groups)

2026-12-26 LR-03 游标分页采用查询回调后的排序，避免续页重复。SQLite、MySQL 和 PostgreSQL 验证双向翻页、事务可见性及回滚后分页失效。 [游标分页回归](audits/02-04/README.md#cursor-callback-order)

2026-12-26 LR-03 存在性检查已在查询回调后清理无关排序。SQLite、MySQL 和 PostgreSQL 验证 `DISTINCT`、分组限额、事务内复用与模型作用域。 [存在性回归](audits/02-04/README.md#exists-query-callback-order)

2026-12-26 LR-03 三库验证类型化聚合的分页别名、小数解码和事务回滚后的失效路径。MySQL、PostgreSQL 另验证精确小数转整数、越界及字符列拒绝路径。 [数值聚合回归](audits/02-04/README.md#typed-paged-numeric-aggregates)

2026-12-26 LR-03 类型化聚合已保留内层行锁。MySQL 与 PostgreSQL 双事务验证分页、`SKIP LOCKED`、`NOWAIT`，三库拒绝联合结果加锁。 [类型化聚合行锁](audits/02-04/README.md#typed-aggregate-row-locks)

2026-12-26 LR-03 联合查询的分页 `count()` 已复用聚合列解析。SQLite、MySQL 和 PostgreSQL 验证联结重名、后续分支列、分页及事务回滚。 [联合查询分页计数](audits/02-04/README.md#union-count-projection)

2026-12-26 LR-03 更正分组聚合的公开契约。`count()` 保留分组、`having` 和分页，`min`、`max`、`sum` 与 `avg` 拒绝显式分组，逐组读取使用聚合投影。 [分组聚合回归](audits/02-04/README.md#typed-grouped-aggregates)

2026-12-26 LR-03 类型化 `upsert` 已修复冲突更新的 JSON 路径编译。SQLite、MySQL 及 PostgreSQL 验证父子路径顺序、借用列运算和回滚后拒绝延迟删除。 [JSON 与借用写入回归](audits/02-04/README.md#ordered-upsert-json-writes)

2026-12-26 LR-03 的类型化插入 ID 已验证 SQLite／PostgreSQL 的具名列、MySQL 的生成 ID 及事务回滚。Chat 的建房和发消息响应返回与数据库一致的字符串 ID。 [插入 ID 与聊天回归](audits/02-04/README.md#typed-insert-id-chat-http)

2026-12-26 LR-03 修复类型化批次把限定列名写入 INSERT 列清单，以及借用批次拒绝同形乱序行。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 已验证自定义 `IntoRows`、旧 `Record` 调用推断及模型时间戳。 [批次写入回归](audits/02-04/README.md#custom-insert-rows)

2026-12-26 LR-03 的 `insert_using` 已通过三库的来源绑定、目标列和事务回滚，以及 Eloquent 作用域实测。MySQL 另验证跨库 SQL 在目标连接执行。 [INSERT SELECT 回归](audits/02-04/README.md#insert-using-binding-transaction)

2026-12-26 LR-03 已对齐带别名查询的 `truncate()`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 同时验证带前缀的插入、冲突更新、聚合、清空目标定位及过滤保护。 [别名写入回归](audits/02-04/README.md#aliased-prefixed-write-target)

2026-12-26 已修复 SQLite `truncate()` 过早重置序列导致删除触发器失败。实际 SQLite 覆盖同名临时表、主库、附加库及外层事务回滚。 [清空表回归](audits/02-04/README.md#sqlite-truncate-delete-triggers)

2026-12-26 LR-03 的类型化 `update_or_insert` 已通过 SQLite 读写分离。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 同时覆盖空赋值、多行匹配、列默认值及事务回滚。 [条件插入回归](audits/02-04/README.md#update-or-insert-writer)

2026-12-26 原生 HTTP `body_file` 默认按已打开文件的大小发送 `Content-Length`。回环服务复现旧实现的 411，修复后非空文件、空文件和 multipart 均通过实际 503 重试。 [文件上传回归](audits/06-04/README.md#native-file-content-length)

2026-12-26 LR-04 已固定混合附件顺序及无收件人预览契约。回环 Resend、独立 SQLite Artisan Worker 和自定义故障切换传输通过，覆盖同名附件、延迟读取、密送信封和多 Reply-To。 [邮件附件与 MIME](audits/06-06/README.md#mail-mixed-attachment-order)

2026-12-26 本地临时签名链接的 `mount` 和 `serve` 路径共用磁盘归属校验。Windows x64 的 24 项 URL 与存储回归通过，覆盖并发解析、旧句柄、延迟等待及真实 HTTP PUT／GET。 [磁盘归属验收](audits/03-01/README.md#storage-signed-disk-owner)

2026-12-26 Pennant 修复失效特性值时保留并发写入的有效值。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 已通过单项、批量和条件写回竞争用例。 [Pennant 冲突值修复](audits/02-04/README.md#pennant-concurrent-value-repair)

2026-12-26 Pulse 的 `SlowRequests` 和 `UserRequests` 已补齐会话登出归因。正常登出记入原用户，后续访客请求按自身身份采集。 [登出归因](audits/pulse/README.md#logout-request-attribution)

2026-12-26 类型化 Faker 国家代码已对齐固定 Laravel Rust 的 249 个代码。具名 `countryCode` 保留 247 个 Provider 样本，实际 HTTP 和 SQLite 模型工厂通过。 [国家代码回归](audits/02-04/README.md#faker-native-country-codes)

2026-12-26 Faker 首次设种直接发布已初始化的随机源。并存应用的模型工厂验证默认种子、显式优先级、重放和 `fake()` 实例隔离。 [应用工厂设种](audits/02-04/README.md#faker-application-seed)

2026-12-26 类型化 Faker 的电话号码已对齐固定版 Rust 的 555 保留号段，地区展示号码改用 `provider_phone_number()`。框架和根应用的 123 项 Faker 回归通过。 [原生虚构电话号码](audits/02-04/README.md#faker-native-phone-fixtures)

2026-12-26 类型化 Faker 的邮箱、URL 和 IP 现用保留的示例域名与文档网段。地区模板沿用 Provider 方法和具名 formatter。Windows x64 的 124 项回归通过，包含 SQLite 工厂、真实 HTTP、Passport 工厂及根应用播种。 [Faker 原生网络样本](audits/02-04/README.md#faker-native-internet-fixtures)

2026-12-26 已声明的调度任务在应用启动时校验配置和依赖，Artisan 在命令登记完成后解析动态目标。Windows x64 的 35 项调度回归通过。 [调度启动校验](audits/00-02/lr-01-macos-skeleton.md#schedule-startup-validation)

2026-12-26 应用创建与启动中的播种器冲突已统一返回 `StartupError::Seeders`。Windows x64 的 7 项回归通过，覆盖默认项冲突、同名类冲突、Artisan 播种、回滚和 HTTP 事务。 [播种器启动错误](audits/00-02/lr-01-macos-skeleton.md#seeders-startup-error)

2026-12-26 启用短信扩展的应用已通过 `StartupError::Sms` 分类无效默认配置、驱动与队列设置。Windows x64 的 15 项包回归通过，默认关闭和显式启用均已核对。 [短信启动错误](audits/00-02/lr-01-macos-skeleton.md#sms-startup-error)

2026-12-26 路由 `#[debug_handler]` 已能定位前置参数、末尾参数和具体返回类型。Windows x64 的 27 项回归及两条 Rustdoc 编译失败用例通过，覆盖实际 HTTP、Axum 和混合 FormRequest。 [路由诊断](audits/00-02/lr-02-routing.md#debug-handler-check-spans)

2026-12-26 Pulse 显式注册的出站与异常 Recorder 已通过应用服务捕获实际记录。Windows x64 的 Provider 36 项、Worker 3 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各通过一项共享客户端及异常归属专项。[独立服务采集器](audits/pulse/README.md#independent-service-recorders)

2026-12-26 类型化多对多关系的 `sync` 和 `toggle` 已在 Telescope 记录应用调用行。Windows x64 的 Watchers 24 项通过，隔离 MySQL 8.4.13 与 PostgreSQL 18.7 各通过一项实际 HTTP 和仓储回归。[类型化中间表](audits/telescope/README.md#typed-join-write-callers)

2026-12-26 Horizon 已公开 `PruneTerminatingProcesses`。Windows x64 的 14 项默认回归和隔离 Redis 8.12.0 的两项实际监督器场景通过，覆盖独立回收、宽限期、自动缩放及排空。[回收监听器](audits/horizon/README.md#independent-termination-pruning)

2026-12-26 邮件异步预览已能显示 `Message::embed` 声明的相对路径与 URL 图片。Windows x64 邮件与通知回归 37 项通过，实际 HTTP 覆盖可读图片、坏引用、重复 ID 和纯文本。[异步预览](audits/06-06/README.md#deferred-inline-preview)

2026-12-26 邮件对象和 Resend 已保留纯文本直发及托管模板的附件 Content-ID。Windows x64 邮件与通知回归 36 项通过，新增场景经过回环 HTTP 和独立 SQLite Artisan Worker。[Resend 附件](audits/06-06/README.md#resend-content-id)

2026-12-26 Windows 异常诊断测试已按平台路径组件核对实际调用文件。`native_error`、`http_panic_boundary` 和 `http_observation` 共 28 项通过。[异常诊断路径](audits/00-02/lr-02-http-testing.md#windows-error-source-paths)

2026-12-26 HTTP 开始和完成事件已保留显式延后的快照，无消费者的正常请求省去一次请求元数据复制。Windows x64 的 HTTP 观测、事件和 API 前缀回归通过。[HTTP 生命周期快照](audits/00-02/lr-02-http-testing.md#deferred-http-lifecycle)

2026-12-26 HTTP 内核已在请求处理取消时释放该次跨度，同一 `Request` 随后可以分别在关闭和启用订阅器时运行。Windows x64 的 19 项开发回归通过，应用独立观测器验证取消及完成。[HTTP 取消与跨度](audits/00-02/lr-02-http-testing.md#cancelled-http-request-span)

2026-12-26 Pulse 已对齐请求终止时的采样和筛选。Windows x64 的 SQLite Provider 35 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各通过具名更新入口的采样回归。[终止采样](audits/pulse/README.md#request-termination-sampling)

2026-12-26 原生 Windows 的 `--final-checks` 已按 Cargo 目标和 edition 分批检查格式，解决命令行长度错误 206。Windows x64 通过 878 个目标的格式检查和独立双包守卫验收。[格式检查与退出码](audits/build-artifacts.md#windows-workspace-format)

2026-12-26 Telescope 已补齐空参数时读取请求中间件改写后的缓冲正文，并在重试中保留非空原始参数。Windows x64 的 Provider 39 项和框架 HTTP 客户端 43 项通过，隔离 MySQL 8.4.13 与 PostgreSQL 18.7 各通过出站入库回归。[空参数与重试](audits/telescope/README.md#client-request-original-parameters)

2026-12-26 Horizon 已公开 `MarshalFailedEvent`，默认 Provider 和独立分发器通过同一个监听器消费 Redis 失败确认。Windows x64 默认 13 项、隔离 Redis 8.12.0 专项 25 项通过。[失败确认转发](audits/horizon/README.md#independent-failure-marshalling)

2026-12-26 Horizon 已公开释放、完成及指标监听器。真实 Redis 验证两种写入顺序、重复计数保护、迟到释放与 Worker 兜底结算。Windows x64 默认 12 项和 Redis 8.12.0 专项 25 项通过。[结算监听器](audits/horizon/README.md#independent-settlement-listeners)

2026-12-26 Horizon 已补齐保留、迁移及计时监听器，并修复旧 Redis 保留事件使当前尝试回退的问题。Windows x64 默认 12 项与隔离 Redis 8.12.0 专项 24 项通过。[保留监听器与重放顺序](audits/horizon/README.md#independent-reservation-listeners)

2026-12-26 四模块进度脚本显式以 UTF-8 读取账本。Windows x64 的系统编码模式和 Python UTF-8 模式输出一致，Admin、Blog、Forum、CMS 共 520 条记录与现有计划和证据吻合。[四模块汇总](todo.md#module-progress)

2026-12-26 原生路由已支持通用 Axum 抽取器读取实际路径捕获，涵盖请求部件、正文、路由中间件和直接 `RawPathParams`。Windows x64 的 35 项开发回归通过，实际 TCP 核对通配参数解码和 400 拒绝。[通用路径抽取](audits/00-02/lr-02-routing.md#generic-axum-path)

2026-12-26 Horizon 已公开入队待处理详情和监控标签的独立监听器。Windows x64 默认 11 项和隔离 Redis 8.12.0 运行时 22 项通过。[入队监听器](audits/horizon/README.md#independent-enqueue-listeners)

2026-12-26 Horizon 已公开可独立注册的失败状态及标签监听器。Windows x64 默认 11 项与隔离 Redis 8.12.0 公共事件 4 项通过。[失败监听器](audits/horizon/README.md#independent-failure-listeners)

2026-12-26 原生处理器可直接使用 Axum `Path<T>` 与 `Option<Path<T>>`。HTTP 验证域名和路径同名、编码路径、可选值、默认值及错误状态，Windows x64 的 24 项定向回归通过。[直接路径抽取](audits/00-02/lr-02-routing.md#direct-axum-path)

2026-12-26 LR-02 的全局及路由 Tower 并行下游已通过本地开发回归。全局层在匹配路由前隔离分支，同一请求共享会话锁并在写回或取消后归还。Windows x64 默认 69 项及 SQLite、MySQL、PostgreSQL 三次定向回归通过。[全局会话分支](audits/00-02/lr-02-routing.md#tower-parallel-global-sessions)

2026-12-26 已启动会话的路由也支持 Tower 并行下游。分支写入和撤销随选中响应生效，慢分支注销后取消仍可用原 Cookie 续读快分支。Windows x64 默认回归 58 项，以及 MySQL、PostgreSQL 的定向会话回归通过。[会话分支记录](audits/00-02/lr-02-routing.md#tower-parallel-route-sessions)

2026-12-26 已匹配且尚未启动会话的路由支持 Tower 并行下游，选中响应携带该分支的请求状态、Cookie 和页面 Head。Windows x64 定向 26 项通过。[并行调用记录](audits/00-02/lr-02-routing.md#tower-parallel-route-calls)

2026-12-26 远程邮件附件超限已接入 Worker 当次终止分类。Windows x64 的独立 Artisan Worker 验证 25 MiB 边界、声明长度和分块超限及 503 重试，邮件与通知套件 35 项通过。[附件超限](audits/06-06/README.md#remote-attachment-size-limit)

2026-12-26 Pulse 的 `pulse:check` 已能采集 Windows 配置中的带盘符和空格的目录。原生 Windows x64 的 Provider 34 项开发回归通过。[磁盘采样](audits/pulse/README.md#windows-volume-sampling)

2026-12-26 Telescope 已补齐显式路由关联绑定和三种一对一关系身份查询的 SQL 来源。Windows x64、Rust 1.99.0 的默认 Watchers 回归及 MySQL、PostgreSQL 定向关系回归通过。[关系查询来源](audits/telescope/README.md#relationship-binding-and-identity-callers)

2026-12-26 出站 Webhook 已支持对具名端点的新凭据授权重放。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的端点及直接 URL 各三组通过。当前实测覆盖已确认的本地开发缺口。E07 按独立专项推进，用户现场、目标实机、托管服务及集中发布继续按待办顺序跟踪。[端点凭据轮换](audits/webhooks/outbound-replay.md#managed-endpoint-credential-rotation) · [项目待办](todo.md)

2026-12-26 Webhook 接收端支持应用单独授权重放业务终态失败。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的签名 HTTP、Artisan 和 Worker 回归通过，SQLite 的独立 Redis 补派也通过。仍按原发布矩阵跟踪跨主机与正式部署。[终态失败重放](audits/webhooks/manual-replay.md#terminal-processing-replay)

2026-12-26 Webhook 接收端已接入按范围和期限保留凭据修订，并可在申请、补派和 Worker 消费时要求精确修订。Windows x64、Rust 1.99.0 的四项 Provider 开发回归和三语文档内容检查通过。[接收凭据开发记录](audits/webhooks/manual-replay.md#retained-credential-revisions)

2026-12-26 SQL Server 原生池已修复 IPv6 字面地址装配。Windows x64、Rust 1.99.0 的实际套接字回归覆盖三种配置入口及断连传播。实例登录与 TLS 留在集中验收。[SQL Server IPv6 开发记录](audits/02-04/README.md#sqlsrv-ipv6)

2026-12-26 以主线 `2262a2599` 接续。全局中间件已接入按类型前后插入及一对多替换，Windows x64、Rust 1.99.0 的 11 项 HTTP 开发回归和三语文档内容检查通过。最终候选集中验收继续按项目待办跟踪。[全局中间件开发记录](audits/00-02/lr-02-http-testing.md#global-middleware-placement)

2026-12-25 当前顺序为先完成待开发项，再集中验收。以 `4f307f7a6` 接续 Artisan SQL Server 客户端、Tinker 应用会话及启动前服务替换，三项实现已通过开发回归。数据库管理器关闭已在主线实现，其他驱动和关闭组合继续归验收。PCRE2 仍等上游接口，真实服务和发布环境继续按原待办跟踪。[SQL Server 客户端](audits/00-03/README.md#sqlsrv-client) · [Tinker 接续](plans/tinker-native-repl.md#正式交付与验收) · [应用服务替换](audits/00-02/lr-02-http-testing.md#应用服务替换候选)

2026-12-25 REL-V01／P0-12 完成收件人下载演练。六组制品与许可匹配，四套应用可从本机入口取得 8 份不同的 MPL 对应源码并校验摘要。两套 Linux 镜像的 106 个二进制包映射到 75 个精确 Debian 源版本，241 个源码文件从模拟入口全部下载并验 SHA-256。三项上游归属及正式渠道的许可证与源码取件继续挂账。[下载与 Debian 源码证据](audits/rel-v01-distribution.md#rel-v01-p0-12-download) · [正式分发条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)

2026-12-25 REL-V01／P0-12 本机许可随附验收通过。补齐 `simd_helpers 0.1.0` 的维护者原文及嵌入的 `rav1d` 许可，为六份制品分别制作随附包，实测四套应用的 MPL 源码离线取件并复算制品和随附包摘要。三项双许可依赖的归属、正式渠道的取件及许可入口、实机和正式分发批准继续挂账。[本机随附与摘要](audits/rel-v01-distribution.md#rel-v01-p0-12-attachments) · [正式分发条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)

2026-12-24 REL-V01／P0-12 已通过六份候选制品及摘要复核、Windows SQLite 和 Compose PostgreSQL 的升级与恢复演练，并完成四套 Cargo 图、Debian 运行包和文档依赖的本机许可核查。[候选与校验和](audits/rel-v01-distribution.md#rel-v01-p0-12-artifacts) · [升级与回滚](audits/rel-v01-distribution.md#rel-v01-p0-12-rollback) · [许可与证据包](audits/rel-v01-distribution.md#rel-v01-p0-12-licenses)

2026-12-24 REL-V01／P0-10 已验 Windows x64 登录会话托管和 Docker Desktop WSL2 后端。两套既有 ZIP 均经任务计划定时启动，在异常退出后由监视进程自动拉起，两次控制台关停退出 0，并在再启动后消费待处理任务。Compose 通过自动拉起、PostgreSQL 在途任务排空及显式停止恢复。系统级 SCM、ARM64、无工具链环境及其他目标后端继续按权限和实机条件接续。[本机托管](audits/rel-v01-windows-hosting.md#rel-v01-p0-10-windows-task-host) · [Docker 后端](audits/rel-v01-windows-hosting.md#rel-v01-p0-10-windows-docker) · [外部条件](audits/rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external)

2026-12-24 REL-V01／P0-09 已在 Docker Desktop 实测 `206398544` 的两套 Linux x86_64 Release 镜像。轻量预设通过 SQLite 独立容器和 PostgreSQL、MySQL 的 Compose 部署，涵盖 PostgreSQL 在途任务排空。完整预设通过 MySQL 91 项迁移、Artisan、Redis 独立与常驻 Worker、Fortify 实际 HTTP、SIGTERM 后重启及重建恢复。两套均核对许可。原生 Linux、生产 TLS 及外部权限继续在发布矩阵跟踪。Windows 制品及 P0-11 沿用已验记录。[默认镜像与 Compose](audits/08-04/docker.md#rel-v01-p0-09-linux-default) · [完整镜像与 Compose](audits/08-04/docker.md#rel-v01-p0-09-linux-full)

2026-12-23 P0-11 已从 `b83324441` 导出 Windows x64 的 39 库 Rustdoc 快照，三语站点在 `/` 和 `/docs/` 都通过 Rustdoc 导航、源码页、搜索及实际浏览器复验。已验 Windows x64 应用制品沿用 R7-10.01 证据。正式 `0.x` 来源、目标托管地址及部署权限在发布矩阵单独跟踪。[Rustdoc 与三语站点验收](audits/laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

2026-12-23 REL-V01／R7-10.01 固定候选 `8e97ccf10`。Windows x64 完整首装、隔离 MySQL／Redis 双副本、恢复与原位重装通过。完整预设 ZIP 已通过 91 项迁移、Redis Worker、HTTP、目录搬迁和许可复验。轻量预设 ZIP 已通过三库迁移及重跑、数据库 Worker 重启、实际 HTTP、关停、ConPTY 安装取消和许可核对。候选格式及全工作区严格 Clippy 通过。目标主机与外部条件在发布矩阵单独跟踪。[完整安装与重装](audits/00-03/init-full.md#rel-v01-8e97c-windows-install) · [完整预设 ZIP](audits/extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [轻量预设 ZIP](audits/extension-release-licenses.md#rel-v01-8e97c-windows-default-zip) · [候选静态检查](audits/rel-v01-msrv.md#rel-v01-8e97c-windows)

2026-12-23 R7 从 `e605d8f19` 复验 Admin、Blog、Forum 双端及 CMS 公开聚合，Windows 的 SQLite、MySQL、PostgreSQL 共通过六项，CMS 含真实 Chromium 和组合启停。四模块独立子项已复算 520/520。R7-10.03 本机联验通过，最终候选和用户现场继续按原门槛验收。[Windows 四模块实测](audits/admin-r7-pages.md#r7-windows-module-consumers) · [后台五项扩展生命周期](audits/testing-rust.md#testing-rust-admin-extension-lifecycle)

2026-12-23 CM-00 从 `9bf0769e6` 三库验证 Hive 提示与真实查单互相抢先写回。正常轮询只被提前一次，真实限流后保留供应商退避。补写前同账号重号和清理标记会拒绝关联，跨账号同号保留原任务归属。[Hive 查单竞争验收](audits/content-moderation/README.md#2026-12-23-hive-lookup-write-race)

2026-12-23 CM-00 从 `e605d8f19` 补齐签名视频回调二次延期、真实查单写回、取消、任务消失、清理、同账号重号和转绑的三库回归。回执两次延期后由独立 Worker 正常关联，归属竞争按可见状态分别结算。[签名回调验收](audits/content-moderation/README.md#2026-12-23-signed-deferral-race)

2026-12-22 CM-00 从 `f7d71925d` 新增 Hive 提示写入失败三库验收。独立 Worker 记录脱敏失败，数据库恢复后重复消费保留原失败，新提示成功关联并保留供应商退避。[Hive 失败恢复验收](audits/content-moderation/README.md#2026-12-22-hive-write-failure)

2026-12-22 CM-00 从 `2e7394246` 实测查单中替换任务后的终态回滚、旧回调隔离、取消及退避。SQLite、MySQL、PostgreSQL 共通过 63 个场景，覆盖 Hive 提示的默认处理、重号、清理标记、到期及版本冲突，以及签名回调自动唤醒和 Redis 补派。提前回调夹具在送审落库后立即唤醒，保留真实 10 秒延期和干扰记录。[内容审核验收](audits/content-moderation/README.md#2026-12-22-terminal-replacement-local)

2026-12-22 WH-00 从 `8f03ef874` 验证业务快照与版本门禁同事务提交及回滚，三库通过。接收端补跑真实提示任务，三库通过重复、超时、恢复及清理。跨主机与托管后端条件单独追踪。[Webhook 验收](audits/webhooks/receiver.md#2026-12-22-business-snapshot-ordering)

2026-12-22 P0-04／LR-04 补验定时唤醒已写入数据库队列但发送端收到错误的恢复路径。SQLite、MySQL 和 PostgreSQL 均通过 Artisan 补派及独立 Worker 消费，重复通知保留同一终态及日志。跨主机与外部队列仍按发布组合验收。[工作流验收](audits/06-04/lr-04-workflows.md#workflow-wakeup-acknowledgement)

2026-12-22 P0-11 在 `0445beef8` 复验三语普通站点。Windows Chrome 双前缀通过 12 组桌面与移动检查，每个前缀各通过 7,332 条导航锚点检查。正式候选继续验独立 Rustdoc 快照与托管地址。[文档导航账本](audits/laravel-rust-navigation.md#2026-12-22-main-docs)

2026-12-22 [第 95 批扩展生命周期](audits/testing-rust.md#testing-rust-batch-95)完成最后一个 Python 测试入口的迁移，原清单累计 142/142。Rust 1.99.0 在原生 Windows 通过本工作线的 43 项安装往返，实际 Artisan 核对 48 项。Admin、CMS、Blog 和 Forum 的专用验收及 `admin,admin-api,cms,blog,forum` 五项生命周期复跑由[对应工作线](todo.md#testing-rust-remaining)接续。候选和现场日志按[恢复记录](audits/testing-rust.md#testing-rust-resume)取用。

2026-12-21 四模块已建立[独立子项与复算入口](todo.md#module-progress)。按[三模块操作清单](todo.md#module-items)接续，运行 `python3 -B scripts/audit/module_progress.py` 核对编号、依赖与勾选，CMS 按[原 50 项](todo.md#cms)。R1、R2、R3 的独立功能已验，R3 共 77 项。R4 已验[博客预览、分类和访客阅读](audits/admin.md#blog-bulk-category)，[公开检索、撤稿、私有附件与通知](audits/admin.md#blog-search)已验，[博客修订分页](audits/admin.md#blog-history-pages)通过，[标签维护与合并](audits/admin.md#blog-tags)通过。更新后先执行 `./artisan module:migrate Blog --force`，核对角色的 `blog.tag.merge` 和关联权限。[自动保存与冲突恢复](audits/admin.md#blog-autosave)通过，跨副本恢复需共享应用缓存。[读者收藏与点赞](audits/admin.md#blog-reactions)通过，需要同一模块迁移创建 blog_reactions。[博客评论树与审核](audits/admin.md#blog-comments)通过，同一迁移命令安装 blog_comments。[举报和处置](audits/admin.md#blog-reports)通过，模块迁移增加 blog_comment_reports。[博客订阅与站内信](audits/admin.md#blog-inbox)通过，复用互动记录及共享通知表。[永久链接与订阅源](audits/admin.md#blog-permalinks)通过，配置 APP_URL，旧短名和译文按需配置。[单篇备份与迁入](audits/admin.md#blog-archives)通过，更新后执行 `./artisan module:migrate Blog --force`。Blog 独立功能 57/57，[论坛层级、锁版与主题页](audits/admin.md#forum-directory)通过，更新后执行 `./artisan module:migrate Forum --force`。[B09 举报和结案](audits/admin.md#forum-reports)通过，[置顶、精华、搜索](audits/admin.md#forum-highlights)通过。[主题合并、旧链接和计数](audits/admin.md#forum-merge)通过。[回复历史](audits/admin.md#forum-edits)通过。[附件与迁版鉴权](audits/admin.md#forum-files)通过。[人工审核](audits/admin.md#forum-review)通过。更新后先执行 `./artisan module:migrate Forum --force`。[发帖保护](audits/admin.md#forum-posting)通过。[版主异步复核](audits/admin.md#forum-review-queue)通过。[文本审核建议和人工决定冲突](audits/admin.md#forum-screening)通过。[版块处分与申诉](audits/admin.md#forum-appeals)通过。[B06 按版主筛选](audits/admin.md#forum-board-filter)通过。[提及、关注、收藏和未读通知](audits/admin.md#forum-inbox)通过。[私信、屏蔽与断线补偿](audits/admin.md#forum-direct)通过。[论坛运行与恢复](audits/admin.md#forum-recovery)通过。[R4 安装、组合与重装](audits/admin.md#module-r4)通过。[R5 工作台、概览、网站与品牌](audits/admin.md#workbench-r5)15 项通过，[登录、维护与参数](audits/admin.md#security-r5)七项通过。[本地与私有桶、邮件和短信试发](audits/admin.md#channels-r5)六项通过，[字典与媒体](audits/admin.md#media-dictionaries)九项通过。[定向公告](audits/admin.md#targeted-announcements)三项通过。[消息模板](audits/admin.md#message-templates)四项通过。[消息派发与投递记录](audits/admin.md#message-delivery)五项通过。[后台导出与任务中心](audits/admin.md#queued-exports)三项通过。[登录日志与操作审计](audits/admin.md#session-audit)六项通过。[安全事件](audits/admin.md#risk-review)两项通过，[异常日志与处理标记](audits/admin.md#exception-groups)两项通过。R5 独立操作 84/84，R6 独立功能 97/97。[Fortify 与通行密钥](audits/admin.md#fortify-cycle)与[第三方登录](audits/admin.md#socialite-cycle)已验。[OIDC 接管](audits/admin.md#oidc-cycle)、[个人令牌管理](audits/admin.md#sanctum-cycle)及[Passport 客户端](audits/admin.md#passport-clients)通过。[DynamoDB、S3、Image 和 AVIF](audits/admin.md#storage-cache)通过。[站点设置与个人试用](audits/admin.md#personal-switches)通过。[应用译文和翻译预览](audits/admin.md#translation-management)通过。[短信及 SES 两代邮件器](audits/admin.md#mail-adapters)通过。[实时广播和聊天](audits/admin.md#realtime-chat)通过。[SQS、Horizon 与 Redis](audits/admin.md#queue-drivers)通过。[搜索索引和操作审计](audits/admin.md#search-audit)通过。[日志、指标与异常](audits/admin.md#runtime-diagnostics)通过。[OpenTelemetry 和 New Relic](audits/admin.md#telemetry-status)通过。[论坛后台文本审核](audits/admin.md#forum-screening-current)通过。[AI 模型、网关和 Bedrock](audits/admin.md#ai-operations)通过。[Webhook 接收、投递和端点](audits/admin.md#webhook-operations)通过。[支付和订阅账单](audits/admin.md#billing-operations)通过。[网络与命令诊断](audits/admin.md#network-probes)通过。[视图与前端资源共存](audits/admin.md#rendering-modes)通过，接续 R7 最终联验。[跨版本契约比对](audits/admin.md#contract-diff)与[独立编辑页联调](audits/admin.md#independent-editor)通过。44 个扩展的具体功能与启停重装继续逐项验收。[设置契约、授权和客户端](audits/admin.md#settings-contract)通过。[扩展清单与运行时开关](audits/admin.md#extension-switches)通过。[路由、文档与调试](audits/admin.md#developer-tools)通过。[结构浏览与生成器联动](audits/admin.md#schema-generator)通过。[生成器复制、下载与生产隔离](audits/admin.md#generator-delivery)已复核。[服务健康与授权监控](audits/admin.md#service-health)通过。[缓存范围与系统诊断](audits/admin.md#cache-scopes)通过。[调度历史与互斥执行](audits/admin.md#schedule-locks)通过。[队列目标、失败任务及批次筛选](audits/admin.md#queue-destinations)通过。[批次翻页、成功数和导入记录](audits/admin.md#batch-progress)通过。[队列心跳与批量操作审计](audits/admin.md#worker-polls)通过。[成员会话筛选与强退](audits/admin.md#member-revocation)通过，接续运维和开发工具。S14 团队派发已与个人待办联验。每次交付同步计划、账本、勾选与汇总。[R7 安装与制品](audits/admin.md#r7-macos)及[原 13 项用户故事](audits/admin.md#r7-workflows)已复验。[56 个页面目录书签](audits/admin.md#r7-page-catalog)已通过双视口测试。[六组本机空站流程](audits/admin.md#r7-site-workflows)已复验。[Blog、Forum 三库和浏览器](audits/admin.md#r7-candidate-recheck)已在合入 Blade 更新后复验。[R7 macOS 66 页逐项账本](audits/admin-r7-pages.md)跟踪同一候选的页面操作、权限和异常。本机证据供最终候选复验复用。原生 Linux x64 和实机按 REL-V01，Windows 待最终候选，用户现场仍待验。

2026-12-22 CMS-00 的[公开来源聚合](audits/cms.md#public-sources)已验。[CMS-EXT 外部消费者](audits/cms.md#extension-consumers)已验。[CMS-SAFE 隔离恢复和并发](audits/cms.md#site-recovery)已验。[CMS-PERF 三库性能及任务恢复](audits/cms.md#performance-baseline)和[预览与广告位联验](audits/cms.md#preview-placements)已验，最终发布联验继续按待办执行。

2026-12-20 [CMS 专项](plans/cms.md)已正式开工，[前置调研](audits/cms.md#research)已核对。按[十四类、五十项独立待办](todo.md#cms)实施，[装配和栏目](audits/cms.md#sections)已验，CMS-02.01～03、[模型和字段](audits/cms.md#models) CMS-01.01～02、[草稿](audits/cms.md#drafts) CMS-11.01、[模型校验](audits/cms.md#rules) CMS-01.04 和[内容关联](audits/cms.md#links) CMS-01.03、[版本恢复](audits/cms.md#restore) CMS-11.04、[审核和公开修订](audits/cms.md#review) CMS-11.02、[定时发布与双副本争用](audits/cms.md#schedule) CMS-11.03、[新闻、栏目版式、单页与模板](audits/cms.md#site) CMS-02.04、03.01、04.01、04.03、09.01、09.03 功能通过。[联系方式](audits/cms.md#contact) CMS-04.02、[招聘开放与截止](audits/cms.md#jobs) CMS-03.04、[审核后下载](audits/cms.md#downloads) CMS-03.05、[规格、图库和案例](audits/cms.md#catalog) CMS-03.02～03、[页头页脚与多级导航](audits/cms.md#navigation) CMS-06.01～03 通过，[自定义字段、钩子和事件](audits/cms.md#field-types) CMS-14.01、03～05 通过，[搜索展示和改址](audits/cms.md#seo) CMS-10.01～04 通过，[主题切换](audits/cms.md#themes) CMS-09.02 通过，[独立语言版本和前后端分离](audits/cms.md#languages) CMS-12.01～02、13.01～02 通过，[可复用区块和自定义类型](audits/cms.md#blocks) CMS-05.01、14.02 通过，[区块排序和单页预览](audits/cms.md#page-preview) CMS-05.02、05.03 通过，[广告位和定时投放](audits/cms.md#placements) CMS-07.01～04 通过，[表单和收件](audits/cms.md#forms) CMS-08.01～04 通过，已验 50/50 个独立子项。启动新版网页前先执行 `./artisan module:migrate Cms --force`。跨模块聚合、性能和备份恢复见本文件最新 CMS 交接。完整版本继续做正式发布联验。[性能与恢复](plans/cms.md#quality)另验，通用能力用博客和论坛，Shop 仅保留第三方接入回归。

2026-12-21 Admin 按[模块化计划](plans/admin.md)分批交付。[R1 骨架与首装工程复核](audits/admin.md#r1-start)通过，[入口资产和翻译](audits/admin.md#entry-boot)复验通过，[跨模块资源冲突](audits/admin.md#module-keys)已验，[跨模块通知和依赖拒绝](audits/admin.md#resource-changed)已验，R1 独立子项均有证据。R3 已验[个人待办隔离与团队派发](audits/admin.md#team-assignments)、[内置登录图形验证、语音和刷新](audits/admin.md#image-code)、[页面目录同步与独立菜单编排](audits/admin.md#menu-pages)、[成员详情与登录标识变更](audits/admin.md#member-detail)、[资源表格密度、偏好和本人操作来源](audits/admin.md#table-preferences)、[菜单拖动、命名路由与安全外链](audits/admin.md#menu-links)、[组织展开、任职联动与范围预览](audits/admin.md#assignment-linkage)、[组织任职与撤权保护](audits/admin.md#role-ownership)、[本人资料、宿主验证与改密](audits/admin.md#profile-verification)、[个人待办、重试与账号隔离](audits/admin.md#personal-tasks)、[登录环境提醒与成员授权](audits/admin.md#login-change)、[宿主登录和找回密码入口](audits/admin.md#host-recovery)、[读取故障、验证码与设备](audits/admin.md#read-recovery)、[登录与撤权恢复](audits/admin.md#signin-recovery)。R2 已验[插槽顺序与显式替换](audits/admin.md#resource-hooks)、[单条动作跨页授权](audits/admin.md#action-destination)、[授权菜单暗色全页](audits/admin.md#dark-pages)、[快速创建与主题覆盖](audits/admin.md#quick-create)、[资源事务与失败任务恢复](audits/admin.md#transaction-jobs)、[字段权限、查询和定制保护](audits/admin.md#fields-and-customization)、[公开接口开关与双进程限流](audits/admin.md#public-throttle)、[宿主字段和页面组件](audits/admin.md#host-controls)、[工作区导航和加载进度](audits/admin.md#workspace-progress)、[编辑预览和字典刷新](audits/admin.md#editor-refresh)、[多态子表和独立客户端](audits/admin.md#typed-morph)、[键盘与触屏详情、排序与跨页选择](audits/admin.md#record-grid)、[博客后台导入和重复投递](audits/admin.md#sheet-worker)、[错误清单下载和撤权](audits/admin.md#sheet-report)、[独立客户端批次操作与取消保护](audits/admin.md#typed-jobs)、[博客批量审核和重试](audits/admin.md#review-retry)、[资源链接和撤权](audits/admin.md#resource-links)、[生成客户端登录与退出](audits/admin.md#typed-session)和[私有文件](audits/admin.md#typed-media)，已验[生成器外键只读](audits/admin.md#foreign-columns)，继续补内置接口，见[独立客户端多级菜单](audits/admin.md#typed-navigation)、[角色授权](audits/admin.md#typed-roles)、[错误与批量退回](audits/admin.md#typed-errors)、[跨子域会话](audits/admin.md#admin-spa)、[生成边界](audits/admin.md#generator-boundaries)、[成员目录](audits/admin.md#member-client)、[分组](audits/admin.md#group-client)、[批量删除](audits/admin.md#bulk-delete)、[令牌授权交集](audits/admin.md#resource-token)、[组织和字典客户端](audits/admin.md#typed-dictionaries)、[博客令牌与双端](audits/admin.md#blog-token)、[资源 CSV](audits/admin.md#resource-csv)和[收件箱与审计](audits/admin.md#typed-inbox)。[主子表、关联和界面验收索引](plans/admin-contract.md)记录各项结果。最近通过[送审、退回和重提](audits/admin.md#blog-submission)、[发布、换版和撤稿](audits/admin.md#blog-publication)、[分类标签快照](audits/admin.md#blog-labels)、[预约及改期](audits/admin.md#blog-schedule)、[访客 API](audits/admin.md#blog-visitor)、[审核站内信](audits/admin.md#blog-notices)、[版块与版主](audits/admin.md#forum-moderation)和[并发楼层及引用](audits/admin.md#forum-replies)。R2 独立功能已验 92/92，双客户端阶段联验通过。依[待办](todo.md#管理后台与应用分支计划)推进团队权限、完整博客和论坛流程。用户现场验收仍未通过，其他工作线的暂停安排不变。

2026-12-19 WH-00 已在 `cf5c8990d` 基础上修复批量清理验收程序的事务错误类型，补齐人工重放与自动补派确认迟到的竞争回归。Windows x64 三库均通过[事务回滚](audits/webhooks/retention.md#mass-prunable)，数据库和 Redis 队列共通过[六组恢复验收](audits/webhooks/manual-replay.md#2026-12-19-自动补派确认迟到与人工重放)。上批队列修复 `762151ba3` 已推送至 origin/main。本批提交推送后按用户要求暂停持续开发，收到明确恢复指令后再接续。跨主机、托管服务和最终候选制品仍待验。

2026-12-19 P0-04／LR-04 修复 Worker 退避、主动释放和限流等待未检查绝对重试期限的问题。Windows x64 三库已验双期限、异常次数、独立 Worker 与链和批次失败回调。工作流回归 `1394ed757` 已推送 origin/main。下一项按 WH-00 核对接收端手动重放与自动补派的并发竞争，保留跨主机、外部队列和最终制品验收。[重试验收](audits/06-04/lr-04-queue-dispatch.md#2026-12-19-绝对重试期限与失败结算)

2026-12-19 P0-04／LR-04 三库已验工作流存储故障阻断租约释放、到期后独立 Worker 接管及后续投递被拒绝后的恢复扫描。原通知重试修复 `ded38ed2e` 已推送 origin/main。继续按待办核对队列重试期限和异常预算下的失败记录、回调、链与批次结果。跨主机、托管服务与最终制品仍待验。[工作流验收](audits/06-04/lr-04-workflows.md#租约释放失败与新排期丢失投递)

2026-12-19 P0-04／LR-04 已修复工作流存储故障后原定时通知被误判为过期的问题。Windows x64 三库通过等待表中断、独立 Worker 重试、重复唤醒、改期、取消及进程中断接管回归。队列监听器修复 `8fb853087` 已推送 origin/main。下一步核对存储故障期间无法释放租约和后续唤醒派发失败的恢复行为。跨主机与最终制品另验。[工作流验收](audits/06-04/lr-04-workflows.md#定时推进在领取后发生存储故障)

2026-12-19 P0-04／LR-04 修复数据库及 Redis 写入后监听器报错导致派发误判失败的问题。Windows x64 已验三库自定义驱动部分写入、故障转移与回滚，Horizon、Beanstalkd 和 SQS 回环回归通过。上一批 `c32cbbdca` 已推送 origin/main。继续核对持久化工作流重放、重复唤醒和租约竞争，跨主机、托管 SQS 与最终制品另验。[验收记录](audits/06-04/lr-04-queue-bulk.md#默认批量写入与入队事件)

2026-12-19 P0-04／LR-04 已修复事务提交前后单条与批量派发的上下文串用。Windows x64 已验三库、Redis、独立 Worker、混合派发、保存点及 SQS 回环部分拒绝。硬超时回归 `052ccfccd` 已推送 origin/main。继续核对自定义驱动默认批量写入与事件，跨主机、托管 SQS 和最终制品另验。[批量派发](audits/06-04/lr-04-queue-bulk.md)

2026-12-19 P0-04／LR-04 Windows x64 SQLite、MySQL、PostgreSQL、Redis 的类型化任务硬超时与重启已验，失败回调保留实际时限，隔离进程回收后无重复消费。SQS 协议回归 `9d4147594` 已推送 origin/main。剩余跨主机、其他平台和最终制品按 P0-04、REL-V01 接续。[硬超时验收](audits/06-04/lr-04-queue-dispatch.md#类型化任务硬超时与重启)

2026-12-19 P0-04／LR-04 已验 SQS 单独启用时的类型化派发，FIFO 和标准队列分组、去重与延迟拒绝通过本机协议检查。三库普通超时验收 `5d17baaa5` 已推送。继续隔离进程硬超时，AWS 托管服务另验。[SQS 请求](audits/06-04/lr-04-queue-dispatch.md#sqs-类型化派发)

2026-12-19 P0-04／LR-04 普通超时在 SQLite、MySQL、PostgreSQL 均已验重试、终态回调和嵌套批次恢复。独立 Worker 退出后等待原租约到期，父批次保留 150 毫秒时限。硬超时与 SQS 去重仍待验。启动校验 `bb6c3f8be`、调度与 S3 夹具 `e57650ad6` 已推送 origin/main。[超时验收](audits/06-04/lr-04-queue-dispatch.md#类型化超时与嵌套批次恢复)

2026-12-19 P0-04／LR-04 队列启动校验。公开 `queue::validate` 使用类型化配置，应用缺省保留隐式 sync。最终回调注册的驱动可用，错误连接、表名与重名会阻止启动。Windows x64 已验 HTTP、Artisan、独立 Worker 及 SQLite 限定表名。默认事务修复 `6e2afef4a` 已在 origin/main。剩余超时回调、独立扩展及候选制品按[派发账本](audits/06-04/lr-04-queue-dispatch.md#队列启动配置与重复注册)接续。

2026-12-19 LR-03／LR-04 默认事务已修复下述 E0277。`db::transaction` 和 `db::transaction_with_attempts` 使用 `openrust::Result<T>`，连接及手动事务仍使用 DatabaseResult。Windows x64 最低工具链已验独立消费者、三库任务派发、重试边界和隔离 Redis 缓存组合。前批调度修复 `b81deef77` 已推送。完整发布矩阵仍待验。[数据库账本](audits/02-04/README.md#2026-12-19-默认事务的应用错误)

2026-12-19 P0-04／LR-04 已修复借用任务在首次轮询时误用新默认连接或其他应用的问题。基线 `6d5531c21`，Windows x64 通过 SQLite、MySQL、PostgreSQL 保存点与独立 Worker 复验，调度器两轮和跨应用测试通过。LR-03 尚需处理 `db::transaction` 内 `dispatch().await?` 的 E0277。[派发与事务记录](audits/06-04/lr-04-queue-dispatch.md#借用任务的派发时机与事务边界)

2026-12-19 P0-04／LR-04 队列深度在 Windows x64 四后端复验通过。应用内 `queue::manager()` 直接返回 `Inject<QueueManager>`，需处理解析错误或取得 Arc 时使用 `queue::QueueFacade::manager()`。Cloud 与 failover 转发 SQS 时保留估算标记。托管服务与最终制品待验。[队列统计账本](audits/06-04/lr-04-queue-sizes.md)

2026-12-19 LR-02／LR-04 复验工作流恢复链接，内存与三库均通过真实 HTTP 来源校验及拒绝后恢复。[路由账本](audits/00-02/lr-02-routing.md#工作流恢复链接)。前一批验收变量调整 `37c2c853e` 已推送。

2026-12-19 工作流租约修复 `e4e67dbb3` 已推送至 `origin/main`。Windows x64 已验证启动、搜索跨进程测试与 Webhook 拓扑开关，历史验收命令请仅使用 `TEST_WEBHOOK_TOPOLOGY_*`，多余前缀会报错。见[验收变量记录](audits/branding-windows-database.md#启动搜索与-webhook-验收变量)。

2026-12-19 已恢复首发冲刺。P0-04／LR-04 在 `86f9d8640` 上复现并修复内存工作流清理后复用编号时接受旧租约的问题。Windows x64 以 Rust 1.99.0 通过三库独立 Worker 强制终止及并发接管，跨主机和最终制品仍待验。[工作流账本](audits/06-04/lr-04-workflows.md#清理后复用运行编号的租约隔离)

2026-12-19：MySQL、PostgreSQL 配合 Redis 实例已通过单节点网络分区、手动提升副本、缓存与队列中断及迟到消息隔离。分机脚本已通过同机独立进程；仍需两台获授权物理机与可销毁的托管私有测试桶，按[分机及托管存储复验](audits/webhooks/topology.md#分机及托管存储复验)接续。

P0-05／LR-02 的当前批次已完成。原生 Windows x64 定向复验覆盖守卫与限流顺序、失效会话、回跳及文件响应。协作者的新提交已同步至 `e90b8a383`。按用户要求暂停首发开发，恢复后从 [发布阻塞清单](todo.md#发布阻塞清单) 接续。见[认证账本](audits/00-02/lr-02-authentication.md#windows-认证页面与测试请求身份复验)。

P0-05／LR-02 已在原生 Windows x64 用 Rust 1.99.0 复验认证页面发现及测试请求身份，共 10 项通过。主线在复验后同步至 `29f4ba936`，新增守卫与限流顺序、失效会话及回跳边界变更待对应回归。见[认证账本](audits/00-02/lr-02-authentication.md#windows-认证页面与测试请求身份复验)。

Windows x64 与 WSL2 x86_64 的独立归档冒烟已补验损坏配置缓存的诊断、删除重建与路由恢复。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-09／P0-10 已在 Windows x64 ZIP 和 WSL2 x86_64 tar.gz 验证维护模式、健康探针及常驻 HTTP 恢复，相关断言已加入独立归档冒烟。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-03／P0-09 的 `cc91033ef` Linux x86_64 默认镜像已在隔离 MySQL 与 PostgreSQL 上验证断连后的常驻 HTTP 进程恢复。见[镜像验收账本](audits/08-04/docker.md)。

LR-02 已在 Windows x64 补验隔离 MySQL 8.4.13 的类型化会话，覆盖导航、Cookie 与 Facade 共享状态。见[HTTP 复验账本](audits/00-02/lr-02-http-testing.md)。

`7884f7491` 已在 Windows x64 通过默认 Blade 与 Inertia 客户端及 SSR 交付复验，独立 Axum 补验 7 项通过。见[依赖账本](audits/dependency-decoupling.md)与[HTTP 复验账本](audits/00-02/lr-02-http-testing.md)。

LR-02 在 Windows x64 使用 Rust 1.99.0 与 `inertia` feature 通过 22 项 Inertia HTTP 测试和 2 项独立 Axum 中间件测试。见[HTTP 复验账本](audits/00-02/lr-02-http-testing.md)。

LR-02 在 Windows x64 使用 Rust 1.99.0 和 `28fd6441a` 的测试源码通过 15 项中间件、请求标识、校验和会话回归。见[HTTP 复验账本](audits/00-02/lr-02-http-testing.md)。

LR-02 在 Windows x64 使用 Rust 1.99.0 通过 26 项正文限额、路由与签名 URL 回归。multipart 暂存测试直接读取请求结束前写入的字节。见[路由验收账本](audits/00-02/lr-02-routing.md)。

P0-07 的 Windows x64 完整安装已复验五种预检失败，所有受检文件均与基线一致。见[完整安装账本](audits/00-03/init-full.md)。

P0-06／P0-07 的 Windows x64 默认程序已复验 43 个官方扩展的初始状态与完整安装预览。预览涵盖全部官方扩展，启动入口、路由、Cargo 清单及锁文件与 Git 归档一致。见[完整安装账本](audits/00-03/init-full.md)。

P0-10 的 `803ba3d61` Windows x64 默认独立 ZIP 在中文及空格路径下通过解包、搬迁与完整运行冒烟。见[独立归档账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-09 的 `cc91033ef` Linux x86_64 默认镜像通过 Docker Compose 五服务验收，包括 Nginx 检出应用停止、恢复代理请求和保留 PostgreSQL 迁移记录。见[镜像验收账本](audits/08-04/docker.md)。

P0-09 的 `cc91033ef` Linux x86_64 默认镜像已使用独立 PostgreSQL 18 复验容器默认入口、公开 Host 健康检查与 Docker 重启。见[镜像验收账本](audits/08-04/docker.md)。

P0-09／P0-12 已打包 `cc91033ef` Linux x86_64 Bookworm 默认独立归档，通过归档校验、glibc ABI 核对及 Debian 和 WSL2 解包冒烟。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-01／P0-09 已在 Docker Desktop 使用 `cc91033ef`、Rust 1.99.0 和锁定依赖构建 Linux x86_64 默认 Release 镜像，SQLite、MySQL 与 PostgreSQL 的独立运行冒烟均通过。见[镜像验收账本](audits/08-04/docker.md)。

P0-03 已使用 Linux x86_64 独立归档和隔离 MariaDB 11.8.10 验证 Schema 导出、擦除后恢复、账本保留及数据库 Worker。见[镜像验收账本](audits/08-04/docker.md)。

P0-07 已从 Windows x64 旧制品建库，在 MySQL 和 MariaDB 验证三语队列指南的已有批次表扩容及失败任务索引。既有数据和账本记录保留，数据库 Worker 通过。见[工作流验收账本](audits/06-04/lr-04-workflows.md#队列批次写入清理与迁移2026-12-17)。

LR-04 的队列批次迁移与持久化已在 Windows x64 使用 `e91fb9f81`、Rust 1.99.0 和锁定依赖复验。SQLite、MySQL 和 PostgreSQL 的真实 Artisan 账本各通过 1 项，覆盖批次增量写入与三种批量清理边界。见[工作流验收账本](audits/06-04/lr-04-workflows.md)。

P0-02 在 Windows x64 使用 `7e1cb266f`、Rust 1.99.0 和锁定依赖通过 23 项配置缓存、启动回调与延迟 Provider 回归。完整预设和最终候选仍待复验。见[骨架验收账本](audits/00-02/lr-01-macos-skeleton.md)。

P0-11 从 `0c66fb9cc` 重建三语站点。两个部署前缀均通过版本菜单、Artisan 退出码说明及全导航锚点检查。见[文档导航账本](audits/laravel-rust-navigation.md)。

LR-01 的 Artisan 退出码说明已用 Windows x64 与 WSL2 x86_64 独立制品复验。帮助、未知命令和参数解析错误分别返回 0、1 和 2。见[骨架验收账本](audits/00-02/lr-01-macos-skeleton.md)。

P0-03 的 Linux x86_64 默认镜像已补验 MySQL 双向 TLS，覆盖强制客户端证书、服务端主机名及 CA 拒绝，以及正确配置下的迁移重跑、Worker 和实际 HTTP。见[镜像验收账本](audits/08-04/docker.md)。

P0-03 的 Linux x86_64 默认镜像已通过 PostgreSQL 双向 TLS，覆盖客户端证书缺失、主机名与 CA 拒绝，以及正确配置下的迁移重跑、数据库 Worker 和实际 HTTP。见[镜像验收账本](audits/08-04/docker.md)。

P0-03 的 Linux x86_64 默认镜像已通过 MySQL 强制 TCP TLS、主机名与 CA 拒绝、迁移重跑、Worker 及实际 HTTP。见[镜像验收账本](audits/08-04/docker.md)。

P0-03 已在 Docker Desktop 使用 Linux x86_64 默认制品连接隔离 MySQL 和 PostgreSQL 的 IPv6 字面地址，两库均通过迁移重跑、Worker 和实际 HTTP。见[镜像验收账本](audits/08-04/docker.md)。

默认轻量组合的 SQLite 队列与文件缓存已在 Windows x64 和 WSL2 x86_64 的 Rust 1.99.0 独立归档通过真实 Worker 暂停、重启、恢复与缓存落盘检查。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-07 已在 Windows x64 默认独立制品上补验待执行队列表迁移、幂等重跑、数据库 Worker 和 SQLite 备份恢复。恢复后旧程序通过 HTTP 及优雅关停。含新迁移源码的版本差异、完整预设和最终候选继续按发布矩阵验收。见[完整安装账本](audits/00-03/init-full.md)。

P0-07 的 Windows x64 默认独立程序已通过 `05a6858e4` 至 `803ba3d61` 的同 Schema 升级与回退。隔离数据库用户、迁移记录和 `.env` 均与基线一致，三轮 HTTP 与优雅关停通过。见[完整安装账本](audits/00-03/init-full.md)。

P0-02 已在 `d1bce39b3` 的 Linux ARM64 默认镜像上补验两类配置失败，覆盖容器主进程和 Artisan。Docker Desktop 模拟环境共通过五次独立容器调用，原生环境和最终候选仍待验。见[镜像账本](audits/08-04/docker.md)。

P0-02 的独立归档冒烟新增配置错误回归。Windows x64 与 WSL2 x86_64 均确认无效语言标签和未定义队列连接会使服务及 Artisan 入口退出 1，并给出对应诊断。修正配置后同一安装继续通过迁移、Worker 和 HTTP 验收。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-10／P0-12 的 `803ba3d61` Windows x64 默认测试 ZIP 已通过归档清单、三份许可和实际解包运行复验。许可脚本修复了 Windows GBK 环境下的文本解码失败。见[独立归档账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-01／P0-10 在 Windows x64 使用 Rust 1.99.0 通过 `803ba3d61` 锁定 Release、独立程序冒烟及安装向导真实 ConPTY 验收。继续最终候选、Windows 服务管理器、无工具链主机和 ARM64。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-07 已从 `d74cfa885` 的干净源码完成 Linux x86_64 Docker 复验。首装、迁移互斥、双副本共享会话、Redis Worker 故障恢复、调度去重、安装重跑及关闭默认 feature 后的编译均通过。最终候选按发布矩阵复验。见[完整安装账本](audits/00-03/init-full.md)。

P0-10／P0-12 的 `05a6858e4` Windows x64 默认 ZIP 已完成归档清单、许可和实际解包复验。见[独立归档账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-10 的 Windows x64 默认独立程序已从 `05a6858e4` 重新构建。Rust 1.99.0 锁定 Release 与实际程序冒烟均通过，继续最终制品和原生平台矩阵。[最低工具链账本](audits/rel-v01-msrv.md)

Windows x64 在 `05a6858e4` 的主线工作区通过稳定版分批格式检查。P1-02 的历史占位命令已完成去留裁决，并以 `c4e8a82c3` 原生独立程序补验 PowerShell 的 `artisan.bat` 补全候选。见[最低工具链账本](audits/rel-v01-msrv.md)和[命令验收](audits/00-03/README.md#历史占位命令裁决)。

P0-11 已用两个不同的主线构建验证三语文档版本拼装及浏览器切换。继续核对正式版快照来源、最终候选、托管地址和剩余章节契约。[文档导航账本](audits/laravel-rust-navigation.md)

P0-09／P0-10 的独立制品冒烟已纳入目录搬迁与静态资源内容断言。在 Windows x64 ZIP 和 WSL2 x86_64 tar.gz 上实测通过，原生 Linux、独立无工具链 Windows 主机和最终候选继续按 REL-V01 复验。见[独立归档账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-10／P0-12 的 Windows x64 默认 ZIP 已在 `c4e8a82c3` 快照上通过解包运行与随附许可检查。继续完整预设、独立无工具链主机、Windows 服务管理器和 ARM64 验收。见[独立归档账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-06 自定义存储及短信夹具恢复后，通过配置缓存前后的四次真实 HTTP 和 Artisan 调用。主线采用 `40bc839d1` 的短信配置修复。P0-09 默认 ARM64 镜像交叉构建后，在 Docker Desktop 模拟环境通过 SQLite 冒烟。原生平台和最终候选仍按 REL-V01 复验。见[驱动扩展账本](audits/driver-extensions/README.md)及[Docker 账本](audits/08-04/docker.md)。

P0-09 的 Nginx 探针已使用公开 Host 检查代理链。隔离 Docker Desktop 容器通过健康检查和 `/up`，应用停止后 Nginx 检出上游失效。见 [Docker 验收账本](audits/08-04/docker.md)。

P0-11 在 `db25d219e` 的隔离源码上复验三语文档构建和 Chrome 双前缀导航。12 组桌面和移动检查通过，每个前缀通过 6,705 个导航锚点检查。独立发布快照和最终托管地址待验。见 [文档导航账本](audits/laravel-rust-navigation.md)。

P0-09 的默认 amd64 Docker 镜像已在 Docker Desktop 实际构建。健康检查改用 `APP_URL` 的主机名，隔离 PostgreSQL 18 的三种 URL 配置均通过 Docker 健康检查、Artisan、HTTP 和两次关停。原生 Linux、ARM64 运行和最终交付组合待验。见 [Docker 验收账本](audits/08-04/docker.md)。

P0-09 在 WSL2 Ubuntu 24.04 x86_64 使用 Rust 1.99.0 验证 `f06bdb65d` 默认 Release 独立程序。SQLite 迁移重跑、Artisan、数据库 Worker 重启、缓存、HTTP 和优雅关停均通过。原生 Linux 主机及最终交付组合继续验收。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-09 的 Docker 基础镜像拉取已恢复。Windows x64 Docker Desktop 对 `446939875` 的 Linux amd64／arm64 Buildx 静态检查无警告。继续实际应用镜像和原生 Linux 运行验收。见 [Docker 验收账本](audits/08-04/docker.md)。

WSL2 的停线清理曾因扫描中的子目录消失而中止。构建守卫已补齐此路径，回归确认仍会清理编译产物并保留 Cargo 锁。Windows x64 通过 19 项，WSL2 通过 26 项，其余按平台跳过。

P0-10 的 Windows x64 历史默认 ZIP 通过 SQLite、Artisan、Worker 重启及 HTTP。真实控制台复验覆盖无缓存启动、生成配置和路由缓存后重启、两次 Ctrl+C 关停及缓存清除。最终归档与服务管理器仍待复验。见[独立归档账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-11 的独立文档快照发布已加入入口和资源目录预检，三语构建及 Chrome 双前缀 12 组回归通过。继续实际发布快照与托管地址验收。见[文档导航账本](audits/laravel-rust-navigation.md)。

P0-12 在 Windows x64 复验框架和路由宏的 Cargo 源码归档清单，来源与 MIT 许可通过。最终平台制品另按实际归档验收。见[制品许可账本](audits/extension-release-licenses.md)。

P0-06 的品牌保留清单已与前端依赖替换同步。全仓品牌检查、隔离 Inertia 前端安装、Chrome 预验证、生产构建及 SSR 回归均通过。打包后复查 49 份交付清单及浏览器和 SSR 产物。见[依赖脱钩账本](audits/dependency-decoupling.md)。

发布构建守卫已识别文档站 `main` 与 `0.x` 的版本标记，并纳入项目内的停线清理。保留原标记支持，标记无效及缺少站点文件的目录继续保留。经守卫执行 `scripts/build_guard_test.py`，Windows x64 通过 18 项，WSL2 通过 25 项，其余按平台跳过。

P0-06 在 Windows x64 以 Rust 1.99.0 复验根应用的可选扩展依赖边界，55 组依赖树、5 组反向树及默认误启用的失败路径通过。实际运行、包发现和发布资源继续按组合验收。见[可选扩展依赖记录](audits/00-02/lr-01-macos-skeleton.md#windows-x64-可选扩展依赖边界)。

P0-12 在 Windows x64 通过 Rust 1.99.0 工作区版本入口复验，覆盖 38 个成员的默认版本、框架单点升级及应用独立版本，并通过 90 项实际消费者回归。Webhook 双包源码许可复查通过。见[版本验收](audits/workspace-versions/README.md#首发版本入口复验)与[许可账本](audits/webhooks/artifact-licenses.md)。

P0-07 的 Windows x64 完整预设在 `3c90b3fed` 复用同一快照的 Cargo 中间产物，默认应用重编和预检通过。完整安装重编仍触及 32 GB 停线，构建守卫清理后 D 盘约有 39.78 GB。完整首装、迁移与重跑待具备更多空间后复验。见[安装账本](audits/00-03/init-full.md)。

P0-07 在 Windows x64 使用 Rust 1.99.0 通过 `a1e70f939` 的干净源码默认应用复验，覆盖 SQLite、Artisan、Worker 重启和 HTTP。继续最终候选与安装器完整预设矩阵。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-10 已以 Rust 1.99.0 构建 `b29e4c2e6` 的 Windows x64 默认独立 Release，更新冒烟夹具的默认主机名后通过 SQLite、Artisan、Worker 和 HTTP 实测。继续最终候选、SCM 和 ARM64 矩阵。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-10 在 Windows x64 Docker Desktop 复验隔离 Compose，MySQL、PostgreSQL 和 Redis 原生客户端均通过。Buildx 仍需恢复构建器访问 Docker Hub 令牌与镜像端点。见[Docker 验收账本](audits/08-04/docker.md)。

P0-11 在 Windows x64 通过本地三语站点构建及 Chrome 桌面、移动复验，覆盖 `/` 与 `/docs/`。按最终托管地址、独立版本快照和固定上游入口的实际契约继续验收。见[三语导航账本](audits/laravel-rust-navigation.md#2026-12-17-三语发布文档复验)。

P0-08 在 Windows x64 用稳定版 Rust 1.100.0 通过默认功能的锁定工作区严格 Clippy，覆盖全部目标。Windows 调度后台进程两项回归连续三次通过。待固定最终候选及实际功能组合复验。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-07 已在 WSL2 从 `882f85b8f` 干净快照连续通过完整预设首装、故障恢复与重跑，以及生成应用关闭默认功能的编译检查。继续最终候选与原生平台矩阵。见[安装账本](audits/00-03/init-full.md)。

P0-07 已在 WSL2 通过已生成完整预设的 `install:full` 重跑，迁移无新增，配置、清单、锁文件与路由一致，重跑后原会话可访问资料页。继续最新干净快照的连续首装和故障恢复。见[安装账本](audits/00-03/init-full.md)。

P0-07 在 WSL2 完成中断快照的完整预设链接、资源发布与重编。隔离 MySQL 迁移及重跑、双副本共享登录、Redis Worker 与翻译入口通过。继续最新干净快照的一次性完整安装及安装命令重跑。见[安装账本](audits/00-03/init-full.md)。

P0-07 的安装器已生成完整预设应用，生成后的源码在 WSL2 使用 Rust 1.99.0、锁定依赖与 `standalone` 通过编译检查。继续实际链接、迁移、双副本和重跑。见[安装账本](audits/00-03/init-full.md)。

P0-01／P0-06 已在 WSL2 用 Rust 1.99.0 和锁定依赖通过干净主线的 43 项完整预设加 `standalone` 编译检查。继续安装器生成后的应用构建、迁移和重跑。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-07 的 WSL2 完整安装已进入正式重编，原夹具超时且专用构建镜像占满。已修复夹具的安装时限、进程树退出及超时日志，在 Windows x64 与 WSL2 验证。恢复条件为具有足够容量的项目内构建目录，随后从干净快照重跑。见[安装账本](audits/00-03/init-full.md)。

P0-01／P0-06 在 WSL2 使用 Rust 1.99.0 通过 Linux x86_64 默认与完整预设加 `standalone` 的锁定依赖预检，分别解析 461 与 817 个去重节点。完整预设重编和 Linux 原生制品继续验收。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-07 在 WSL2、Rust 1.99.0 下通过干净源码的广播单开、SQLite 安装与重跑。安装器重编应用、生成密钥并执行 3 个迁移，重跑保持配置和清单一致。完整预设的重编与重跑继续验收。见[安装账本](audits/00-03/init-full.md)。

P0-07 在 WSL2、Rust 1.99.0 下通过 31 项安装与停用回归。停用保护夹具使用框架原生 SQLite，保留真实 Artisan 检查。见[安装账本](audits/00-03/init-full.md)。

P0-07 在 WSL2 使用 Rust 1.99.0、隔离 MySQL 8.4.13 及 Redis 8 通过干净快照的 `install:full` 预检及失败隔离。继续完整安装重编译、重跑及最终候选。见[安装账本](audits/00-03/init-full.md)。

P0-01 的 AI `conversations` 与 `tools` 在 WSL2 使用 Rust 1.99.0 与锁定依赖通过 39 项，最低工具链专项已记账。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-03 已在 WSL2 以 Rust 1.99.0 补验 SQLite 连接配置快照及 MySQL、PostgreSQL 的写库版本。读端不可用时，两个网络驱动均从显式写端读取版本。三库共 5 项通过。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-03 已补验 MySQL 8.4.13 GTID 主从提升和 PostgreSQL 18.7 流复制主备提升。同一 HTTP 进程通过原写端地址及原 Cookie 更新新主库中的同一会话，Artisan 迁移状态、回滚和重跑均通过。继续连接配置快照、写库版本与最终候选验收。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-03 已补验 PostgreSQL 18.7 原生连接的空闲断连、活动事务失败、数据回滚及后续会话恢复。WSL2、Rust 1.99.0、隔离 Docker 两轮通过。继续验证真实主从切换。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-03 在 WSL2 以 Rust 1.99.0 复验 SQLite 连接关闭、重连、清除及管理器关闭，以及隔离 MySQL 的服务端断连与活动事务期间重连，共 4 项通过。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-02 在 WSL2 以 Rust 1.99.0 复验主线默认组合，共 26 项通过。覆盖延迟 Provider、同步回调、配置缓存、Artisan 环境及退出码和真实 HTTP。继续完整预设与最终候选矩阵。见[骨架账本](audits/00-02/lr-01-macos-skeleton.md#2026-12-17--延迟-provider-启动配置)。

LR-02 请求守卫与测试身份已在 WSL2、Rust 1.99.0 复验。原生守卫 3 项通过，测试身份在默认数组会话、MySQL 和 PostgreSQL 各 4 项通过。三库模型主键排除与 HTTP 授权、类型化应用配置、派生用户、广播、会话响应消费者均已复验。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫与测试身份复验)。

P0-12 的 Windows x64 完整预设独立归档已核对 11 个随附许可和声明文件，并从解包目录通过 MySQL、Redis 和双副本冒烟。P0-10 的 Windows 服务管理器验收需具备服务注册权限的管理员会话。见[扩展发行许可账本](audits/extension-release-licenses.md#windows-x64-完整预设锁定依赖)。

P0-10 的 Windows x64 完整预设独立 Release 已通过 MySQL、Redis 与双副本冒烟。已在三语部署指南补充完整预设的启动密钥和通行密钥来源要求。继续 Windows 服务管理器、无工具链主机、ARM64 与最终快照。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-10 的 Buildx 两架构 Dockerfile 检查停在 Docker Hub 匿名令牌连接超时。本机 IPv4 定向请求也超时。待构建器恢复基础镜像访问后复跑，Windows 完整预设制品构建继续推进。见[Docker 账本](audits/08-04/docker.md)。

P0-12 补验 Windows x64 默认独立部署归档。解包后核对许可、标准库版权报告与二进制原件，从空工作目录直接实跑密钥生成、SQLite 迁移、健康检查与欢迎页。见[扩展发行许可账本](audits/extension-release-licenses.md#windows-x64-默认独立部署归档)。

P0-10 的 Windows x64 Docker Desktop 后端预检通过。隔离 Compose 实测三种后端健康、原生客户端查询和资源清理。默认独立制品的 PE 导入表已核实 Visual C++ 运行库依赖。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-10 的默认 Windows x64 独立制品已补验两个真实控制台的 Ctrl+C 关停和原目录重启，两次退出码为 0。完整预设 Release 首次构建触及 32 GB 停线，守卫完成清理并以较低并发重试。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-10 已在原生 Windows x64 用 Rust 1.99.0 构建默认应用的 `standalone` Release，并从空工作目录通过 SQLite 独立部署、HTTP、Artisan 与 Worker 重启冒烟。继续完整预设、服务管理器、无工具链主机与 ARM64。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-04 的 SQLite、MySQL、PostgreSQL 与 Redis 已在 WSL2 实测独立 Worker 竞争、SIGTERM 关停与重启接续。按任务 UUID 验证各执行一次，最终队列与预留计数均为零。继续原生平台和最终制品验证。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-04 的 Redis 8 独立 Worker 已补验 WSL2 领取时 SIGTERM，SQLite、MySQL、PostgreSQL、Redis 均有定向证据。继续多节点竞争、关停后重启恢复和最终制品。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-04 的 PostgreSQL 18.7 已补验 WSL2 独立 Worker 领取时 SIGTERM。默认应用在同一平台通过 SQLite、Artisan、数据库 Worker、数据库缓存与真实 HTTP 冒烟。见[最低工具链账本](audits/rel-v01-msrv.md)。

WSL2 Rust 1.99.0 通过 MySQL Unix 套接字受管库的创建、HTTP、Artisan 和自动清理。刷新保护测试已同步至同步构造时的错误契约。P0-04 的 SQLite 与 MySQL 独立 Worker 已通过 SIGTERM 领取验收，继续 PostgreSQL、Redis、多节点及最终制品。见[最低工具链账本](audits/rel-v01-msrv.md)。

P0-03 的默认应用已在 WSL2 以 Rust 1.99.0 编译并通过 Unix 套接字运行 Artisan，实测空库拒绝、授权建库、迁移重跑和快照恢复。三语迁移和查询文档已同步原生驱动行为，站点构建和 Edge 浏览器验收通过。见[最低工具链账本](audits/rel-v01-msrv.md)。

2026-12-17，从 `main` 的 `6006f322b` 接续。三语文档构建和版本快照测试通过，Edge 在根路径及 `/docs/` 的三语桌面和移动验收通过。P0-03 使用 WSL2 Rust 1.99.0 实跑 MySQL 8.4 原生 Unix 套接字、TCP 明文回退及 TLS 拒绝两项。继续 Artisan 建库、迁移、快照与原生平台验收。见[最低工具链账本](audits/rel-v01-msrv.md)。

2026-12-17，Docker Compose 容器直接使用服务名 `app`、`nginx`、`postgres`、`mysql`、`redis`，移除 `APP_NAME` 前缀。见 [Docker 指南](guides/docker.md)。

Windows x64 在 `927d63f36` 从空库连续通过完整安装、双副本会话、故障恢复、幂等重跑和关闭默认功能编译。已安装应用和干净快照都通过原生 ConPTY 交互安装与 SQLite 迁移，最终制品按发布矩阵继续。见[安装账本](audits/00-03/init-full.md)。

2026-12-17，依赖脱钩已接续至 `main`，详见[专项验收](audits/dependency-decoupling.md)。纯 npm 本地包不属于 Cargo 工作区，分发骨架须保留这些目录和 `resources/js/.npmrc`。

Windows x64 从干净快照复现并修复 Redis 预检锁定正在运行的 `main.exe`。Rust 1.99.0 锁定构建和完整安装预检通过。见[安装账本](audits/00-03/init-full.md#2026-12-17--windows-x64-完整安装验收)。

延迟 Provider 的启动配置已按登记顺序加入配置阶段，Windows x64 定向 21 项通过。已推送快照 `a6b83d8ef` 的配置缓存与启动回调 5 项通过。剩余完整预设和最终平台矩阵按 REL-V01 复验。见[骨架账本](audits/00-02/lr-01-macos-skeleton.md)。

Windows x64 已修复默认应用的 Rust 1.99.0 全目标编译阻塞，本地化实跑 4 项通过。P0-00 已列出默认与完整安装的候选验收组合。P0-01 继续复验最新整合源码和完整预设，P0-02 继续核对延迟 Provider。见[最低工具链账本](audits/rel-v01-msrv.md)和[候选验收矩阵](todo.md#rel-v01-candidate-matrix)。

安装命令统一使用 `install:init` 和 `install:full`，不保留旧名。详见[安装账本](audits/00-03/init-full.md)。

EXT-01 至 EXT-10 已完成 macOS 验收，核心管理命令与 43 个官方可选扩展的安装、停用、重编、重装证据见[安装账本](audits/00-03/init-full.md#ext-01-至-ext-10-验收结果)。Linux 生产和 Windows 发布验收继续按 REL-V01。

LR-01 的三个启动回调现于同步构造时运行，可捕获 Rc，应用可交给另一线程启动。常规 Provider 在同步钩子提供最终启动配置，Artisan 及子进程在构造前选定环境。延迟 Provider 的配置时点继续核对。SMS 已拆为独立可选扩展并推送 `8d5c09d40`，SQLite 队列及文件缓存组合通过独立 Worker 验收。相关证据见[骨架账本](audits/00-02/lr-01-macos-skeleton.md)和[短信账本](audits/06-06/sms-refactor.md)。

LR-03：已从交付树移除废弃 SQLx MySQL 和 PostgreSQL 源码，钱包仍使用 SQLx SQLite。三库类型化查询已复验。继续 Unix 套接字和 Worker 领取期间关停实测。

Windows x64 空库 init:full 至幂等重跑连续通过，含数据库 Worker 物理清理头像及 HTTP 404。新增动态口令跨副本挑战独立通过，待最终快照平台验收。

37913a646 后已修复完整安装注册失败；Windows 干净安装至双副本及故障恢复分段通过，详见 audits/rel-v01-msrv.md。下一步在最终快照从头连跑，另验头像及双因素实际读写。

Windows init:full 的 Fortify 与应用类型布局编译阻塞已修复，隔离目录 target/tmp/ifdad/app 中断后重跑两次通过，专用容器已回收。继续使用干净源码和新库跑 tests/acceptance/tests/install_full.rs 全流程。

init:full 在完整预设重编译时触及停线，已持锁清理并回收专用容器。守卫等待退出后再次核对进程，持续占用仍拒绝清理。下轮先重建默认 main，再从新隔离目录和空库重跑；ifde8/app 已被安装器修改。

init:full 预检已验，新增 --preflight-only。完整安装需使用干净快照和独立 MySQL、Redis，去掉该开关，核对重编译、登录、队列及多副本恢复。专用预检容器已回收。

Windows Rust 1.99 默认源码全新构建及跨目录运行已验。release_app_smoke.py 已隔离 APP_BASE_PATH；后续区分安装器、init:full 与默认 SQLite 源码启动，继续 Unix Worker 关停。

Windows 独立包 MySQL 迁移栈溢出已修复，强制 TLS 迁移回滚及双宿主 verify.py 通过。握手取消和超时后套接字回收与池名额复用已验。继续安装器全新应用与 Unix Worker 关停。

LR-03：PostgreSQL 多写端双向 TLS 验收已包含拒连对照，独立包及 Unix 领取期间关停待验。

LR-03：Windows 原生 MySQL、PostgreSQL 双向 TLS 建库与快照通过。修正 PostgreSQL 建库测试重复关闭缓存，增加服务端实证。继续独立包、Unix 关停及多端点验证。

LR-03：27eff64c1 已推送，Windows 最低工具链补验 SQLite、Redis Worker 和三主节点 Redis 限流通过，专用容器和网络已回收。Unix 领取期间关停仍需原生验证。

LR-03：框架已移除 SQLx 开发依赖，Worker 重试时仍报告原生断连，MySQL 强制 TLS 子进程回归通过。独立包夹具同步原生补丁，待验；继续 Redis 与类型化 TLS。

LR-03：托管测试库和自动刷新改用独立原生管理连接，TestApp::close 等待已构建的连接池关闭，测试回调在进入事务前装箱。三库 40 项通过，继续核对 Worker 断连上报及开发依赖。

LR-03：测试槽位已改为独立原生管理会话，MySQL、PostgreSQL 共 11 项通过。余下 database_testing、testing_refresh_database 及 queue_worker 的 SQLx 测试调用。

LR-03：框架默认生产依赖树无 SQLx，三库 25 项通过。后续迁移 database_testing、testing_refresh_database、测试槽位和 queue_worker 的 SQLx 测试消费者，核对其他包与工作区补丁。

LR-03：移除旧物理租约、SQLx 事务游标和类型化查询执行分支，修复零行更新和删除的 sticky 路由。Windows 三库定向 25 项通过；后续查 DriverRow、value、错误转换及依赖。

LR-03：MySQL 和 PostgreSQL 普通 SQLx 池已删除，Rust 1.99 实测 14 项通过。继续移除 PhysicalConnection 旧变体、Lease、查询和事务中的 SQLx 分支，见 audits/rel-v01-msrv.md。

LR-03：Schema 快照及跨库查询移除 SQLx 端点转换，修复 Windows 嵌入快照显示路径，Rust 1.99 定向 3 项通过。下一步迁移普通连接池与相关类型化查询消费者。

LR-03：迁移自动建库移除 SQLx 维护连接推导。Rust 1.99 Windows 两库实测等 5 项通过，见 audits/rel-v01-msrv.md。继续处理顶层旧池和 Schema 消费者。

read/write/direct 候选覆盖已禁止切换至 SQLx，MySQL 实库故障切换与事务通过，见 [账本](audits/rel-v01-msrv.md)。顶层结构化驱动选择仍待处理。

服务端 URL 禁用 SQLx 切换，原生 PostgreSQL 事务游标在行边界提前释放可继续查询。实库 6 项见 [账本](audits/rel-v01-msrv.md)，结构化连接配置另行迁移。

骨架已移除 MySQL 驱动环境开关，三库 Artisan 迁移账本通过，见 [最低工具链账本](audits/rel-v01-msrv.md)。下一步处理框架具名连接及 URL 的 SQLx 入口。

两库测试槽位夹具已移除过时的 SQLx 开关，11 项全量通过，见 [账本](audits/rel-v01-msrv.md)。普通 TCP 应用配置与独立观察端仍待迁移。

MySQL 建库不再回退 SQLx，套接字连接仅允许原生驱动和明确关闭 TLS；TCP 强制 TLS 与 Windows 套接字拒绝已验，见 [账本](audits/rel-v01-msrv.md)。待 Unix 实测及普通 TCP SQLx 清理。

MySQL 受管测试库的管理、恢复、应用连接已改用 mysql_async，实库 8 项见 [账本](audits/rel-v01-msrv.md)。继续普通应用 SQLx 路径及跨平台验收。

PostgreSQL 自动测试库的 SQLx 池已删除，启动及重连走原生身份校验，3 项实测见 [账本](audits/rel-v01-msrv.md)。非受管直连与 MySQL 仍需清理。

Windows 终端建库提示顺序已修正，MySQL 强制 TLS 的骨架迁移和 PostgreSQL、MySQL Artisan 内核建库通过，见 [账本](audits/rel-v01-msrv.md)。下一步继续服务端 SQLx 清理。

Artisan migrate 已改用异步确认，PostgreSQL 18 实测脚本确认、拒绝、-n 和强制建库，见 [账本](audits/rel-v01-msrv.md)。保留真实终端和其他驱动验证。

建库回归：修正旧 Pool::Postgres 解构，缺库识别改走框架原生连接；独占 PostgreSQL 18 验证拒绝及确认建库，详见 [账本](audits/rel-v01-msrv.md)。显式非池化 SQLx 直连仍有端点检查，随驱动迁移。

LR-03：已移除 PostgreSQL 模拟预备语句，池化连接要求原生驱动。Windows x64 Rust 1.99.0 实库回归 23 项通过，见 [最低工具链账本](audits/rel-v01-msrv.md)。继续迁移非池化 PostgreSQL、MySQL 的 SQLx 消费者。

587444702 已推送。原生 PostgreSQL 事务池默认无名语句已在 PgBouncer 单后端实测，详见 [最低工具链](audits/rel-v01-msrv.md)。显式 SQLx 和模拟路径仍待迁移。

8c1ab194a 已推送。Windows x64 Rust 1.99 的 SQLite、PostgreSQL、MySQL、Redis 四轮 Worker 在途任务关停与超时恢复通过，见 [实测](audits/rel-v01-msrv.md)。继续 SQLx 服务端池迁移及跨平台复验。

2395e2d33 已推送。Windows x64 Rust 1.99 空 feature 独立源码安装到 HTTP 启动通过，同一二进制另验暂停 Worker 跨进程重启和数据库缓存清理。见 [实测](audits/rel-v01-msrv.md)，继续在途任务恢复及服务端驱动清理。

LR-03：dd3629a18 已推送。Artisan 初始化已改用应用配置和框架写连接，三库预检 23 项通过；继续独立安装及连接池迁移，见 [实测](audits/rel-v01-msrv.md)。

LR-03：76d9373f7 已推送。框架已撤下 sqlite-bundled，Artisan 本地 SQLite 检查使用框架连接工厂；12 项框架、22 项无默认扩展应用测试通过。继续检查其余初始化驱动与全新安装，见 [验收记录](audits/rel-v01-msrv.md)。

LR-03：aac197d07 已推送。SQLite 类型化查询和行解码已移除 SQLx SQLite 类型，三库 37 项通过。后续处理 Artisan 初始化数据库检查与 sqlite-bundled 依赖，见 [实测](audits/rel-v01-msrv.md)。

LR-03：2d96e4655 已推送。SQLite 已统一原生池，Windows x64 Rust 1.99 回归 24 + 22 项通过。下一批清理 typed_query、value 与 server_error 的 SQLx SQLite 残留，见 [验收记录](audits/rel-v01-msrv.md)。

LR-03：已推送 279d5b273。框架可信 SQL 类型已迁移，三库初始化、模板、原样表达式和错误上下文两轮各 10 项通过，详见 [最低工具链账本](audits/rel-v01-msrv.md)。仍需移除内部 SQLx 池，跟踪 SQLite 初始化偶发失败。

LR-03：非 Unix 套接字配置已提前拒绝，[Windows 双库 TCP 切换](audits/rel-v01-msrv.md)通过；WSL 缺少 Cargo，保留 Unix 加密套接字回退。

LR-03：PostgreSQL 自动建库已统一使用 tokio-postgres，[双向 TLS 与 Artisan 建库](audits/rel-v01-msrv.md)连续两轮通过。跟踪首轮快照库连接失败，继续清理 SQLx 业务池和 Unix 套接字分支。

LR-03：MySQL TCP 建库已统一使用 mysql_async；[双向 TLS 和 Artisan 快照](audits/rel-v01-msrv.md)三项通过。继续核对 PostgreSQL 维护库与 MySQL 套接字路径。

LR-03：Windows Rust 1.99 的 MySQL、MariaDB [TLS 和快照隔离复测](audits/rel-v01-msrv.md)通过。下一步继续清理 SQLx 内部执行。

LR-03：Driver.source 已改为标准装箱错误，I/O 单独分类，框架、Pulse、Telescope [16 项通过](audits/rel-v01-msrv.md)。仍需清理 SQLx 内部执行与配置，补验 TLS。

LR-03：Encode、Decode 已由框架直接暴露，[三库和 HTTP、Artisan 回归](audits/rel-v01-msrv.md) 14 项通过。其余 Driver.source 仍是 SQLx，下一步迁移服务端错误匹配与 I/O。

LR-03：已修复原生 Query 默认重放，事务重试及回滚回调改读统一诊断。[三库回归](audits/rel-v01-msrv.md)通过。后续继续移除 SQLx 专属错误匹配与公开类型。

LR-03：迁移器缺库判断、约束分类已统一使用 ServerError，[最低版本回归](audits/rel-v01-msrv.md)通过；继续迁移事务和扩展中的驱动错误匹配。

LR-03：三库约束冲突可通过 db 自由函数或 DatabaseError 方法判断，[Rust 1.99 定向实测](audits/rel-v01-msrv.md)通过。仍需迁移公开错误中的 SQLx 来源。

LR-03：TypedConnection 和 Connection::typed 已移除，[三库定向回归](audits/rel-v01-msrv.md)连续两次通过。继续清理 SQLx 内部执行与错误类型依赖。

LR-03：连接、事务和 query! 统一使用 Query，[三库、宏与游标实测](audits/rel-v01-msrv.md)。TypedQuery 已内收，继续迁移 TypedConnection 和 SQLx 租约。

LR-03：事务已统一使用 Transaction::query，[三库、HTTP 与 Artisan 复验](audits/rel-v01-msrv.md)通过。连接侧 TypedConnection::query 及 SQLx 租约仍在。

LR-03：[PgTextArray 三库验收](audits/rel-v01-msrv.md)通过，read_tags 示例已切到 Connection。后续继续迁移 SQLx 特殊参数及类型化连接。

LR-03：TypedQuery 单行、多行、RETURNING、each、cursor 均使用框架 Row，scalar 已复用 QueryDecode，[三库及游标观测验收](audits/rel-v01-msrv.md)通过。下批继续处理 SQLx 参数绑定及类型化连接。

LR-03：TypedQuery 写入统一返回 QueryResult，[三库及 PostgreSQL 结果集回归](audits/rel-v01-msrv.md)通过。继续迁移驱动行与绑定接口。

LR-03：移除 TypedResultSet，统一由 Query 返回 ResultSet，[SQLite 与 MySQL 回归](audits/rel-v01-msrv.md)通过。继续迁移剩余 TypedQuery 入口。

LR-03：MySQL 双向 TLS 和 Artisan 客户端快照已实测，[复跑入口](audits/rel-v01-msrv.md)。继续处理 SQLx 类型化接口及 Unix 套接字。

LR-03：MySQL 原生池及测试库不再保存 SQLx 连接配置；端点参数与凭据分离。[5 项验收](audits/rel-v01-msrv.md)通过。继续处理 SQLx 类型化入口。

LR-03：PostgreSQL、MySQL 原生查询与 SQLx 类型化连接的拒绝端点统一为 DatabaseError::ConnectionRefused，[IPv4 端点回归](audits/rel-v01-msrv.md)通过。

LR-03：PostgreSQL 双向 TLS 下 Artisan 导出、清库、SQL 与自定义归档恢复已通过，[复跑命令](audits/rel-v01-msrv.md)。继续处理 SQLx 残留。

LR-03：PostgreSQL 18 强制双向 TLS 和拒绝明文后重连已实测，[复跑入口](audits/rel-v01-msrv.md)。仍需收口 SQLx 及真实 Artisan 快照恢复。

LR-03：PostgreSQL 原生 TLS 与 Schema 改用框架 SslMode，类型化 allow 不再变为 prefer；[实测四种策略](audits/rel-v01-msrv.md)。继续清理旧 SQLx 分支。

LR-03：原生 SQLite 工厂已直接构造 rusqlite 打开参数并移除 SQLx 参数导出补丁，Debug 不再附加查询文本。[18 项回归通过](audits/rel-v01-msrv.md)。继续处理服务端驱动配置及显式 SQLx 入口。

LR-03：连接池关闭与超时切换为 DatabaseError::Pool，三库和旧适配器回归见 [最低工具链记录](audits/rel-v01-msrv.md)。后续继续移除 SQLx 连接配置及类型化接口。

LR-03：MySQL 明确关闭 TLS 的 Unix 套接字接入原生驱动。Windows 选择逻辑与 MariaDB TCP 验收通过，[Unix 真实套接字待验](audits/rel-v01-msrv.md)。

5426bb6e2 默认应用干净源码构建与 .env.example 初始化分段通过，见 [REL-V01 记录](audits/rel-v01-msrv.md)。最终快照使用 --fresh 复跑；接续 SQLx 三库依赖清理。

接续 47dfd2b9d：MySQL、PostgreSQL 和 Redis Worker 进程验收已通过，复跑入口见 [REL-V01 记录](audits/rel-v01-msrv.md)。继续处理 SQLx 残留与独立安装。

Windows x64 Rust 1.99 锁定依赖的 SQLite Worker 进程验收通过，修正 Windows 测试栈、信号继承及过期断言，生产实现未变。见 [REL-V01 记录](audits/rel-v01-msrv.md)。继续隔离 MySQL、Redis 验收及原生驱动收口。

Windows x64 默认功能实际链接及 scripts/release_app_smoke.py 通过。接续验证测试目标、真实任务执行与关停恢复，见 [最低版本账本](audits/rel-v01-msrv.md)。

首发 P0：macOS arm64 已通过 Rust 1.99.0 默认应用、工作区和框架无默认功能的锁定检查，Rust 1.100.0 全工作区严格 Clippy 通过。接手时按[首发编译账本](audits/rel-v01-msrv.md)补 Linux 及发布阶段的 Windows 验收。

P0：Windows x64 Rust 1.99.0 默认功能 check --locked 已通过，接续 rel-p0-1990 构建目录验证测试目标和实际链接，见 [最低版本账本](audits/rel-v01-msrv.md)。

首发 P0：最低 Rust 跟随 Laravel Rust v0.3.0，当前 1.99。先解除编译阻塞，详见 [首发编译账本](audits/rel-v01-msrv.md)。旧版本实测仅作历史对照。

LR-02：按值和借用请求的完整及选字段预验证已通过真实 TCP 对照，详见[验收记录](audits/rel-v01-msrv.md)。

LR-02：ValidRequest<T> 按值持有请求，原独占借用入口迁至 BorrowedValidRequest。模型绑定和请求修改用例已通过编译检查，仍需完成整组运行验收。

LR-02：改密写入后查无用户走完整登出，新增停用和重新启用回归，尚未编译验收。

LR-02：Session::of 支持在请求借用期间经 Context::scope 进入子任务，归还时撤销。子任务、旧上下文和再次借用用例未运行。

LR-02：补 SessionInternals 上下文取会话和延迟清理入口，原守卫不变。请求借用限制、跨设备隔离和失败路径待验，尚未编译。

LR-02：修正损坏闪存列表可能误删普通会话字段的问题，新增跨请求 Cookie 回归，尚未编译验收。

LR-02：重定向闪存现由 StartSession 消费最终响应扩展，已补保留和替换响应两条路径，未编译验收。

LR-02：StartSession 与 TestRequest 共用 session::SessionSeed；已增加请求扩展和普通请求头对照用例，待集中验收。

LR-02：已补 session::PreventRequestForgery 链式配置，保留应用三参数入口。router_groups 新增分组来源及例外路径用例，未编译验收。

LR-05：Redis 统计回复不完整时返回 503，不再返回部分汇总。未编译验收。

LR-05：Reverb 用户断开覆盖未订阅频道的登录连接，未编译验收。

LR-05：Redis Presence 退订、断线及订阅失败清理均核对订阅标识，未编译验收。

LR-05：Presence 续租与断开均核对订阅标识，旧续租结果不影响新订阅。未编译验收。

LR-05：Redis Presence 订阅按请求标识确认，忽略迟到和重复确认，未编译验收。

LR-05：Presence 重新订阅更新签名成员，本地和 Redis 同步处理身份切换，未编译验收。

LR-05：Reverb 客户端消息保留 JSON 类型，REST 保留字符串，Redis 节点需同步升级。未编译验收。

LR-05：Reverb 订阅在鉴权前校验频道名称长度，164 字符边界未编译验收。

LR-05：未知应用 Key 由 HTTP 404 改为升级后发送 4001；三种握手拒绝均发送关闭帧，未编译验收。

LR-05：Reverb 服务关闭前排空出站队列，客户端关闭仅刷新回复，写入失败停止发送，未编译验收。

LR-05：Reverb 批量写入按实例调度，首次挂起时归还发送许可，未编译验收。

LR-05：Reverb 复用心跳计时器，取消固定读优先级并批量写入出站帧，未编译验收。

LR-05：Reverb WebSocket 与 REST 共用有界诊断队列，补充订阅及退订记录，未编译验收。

LR-05：Reverb 区分缺失应用、空白凭据、重复 ID 和 Key，诊断不回显凭据，未编译验收。

LR-05：Reverb 独立启动调整 Unix 文件软上限，主机名校验移至服务准备开头，未编译验收。

LR-05：reverb:start 标记长运行，捕获输出时提前拒绝启动，未编译验收。

LR-04：租约竞争重排及通知唤醒前检查终态，定时重排核对排期，未编译验收。

LR-04：工作流推进解码失败停止重试，推进和唤醒调度错误保留原始原因，未编译验收。

LR-04：Deleted 模型事件误用类型化队列时增加专用编译诊断，未编译验收。

LR-04：注册式监听器默认跳过缺失模型，可显式要求失败。已迁移两份生成模板、Horizon 和三语示例，未编译验收。

LR-04：Created 已支持注册式队列监听，恢复 InvalidPayload 停止重试，未编译验收。

LR-04：模型列表和字节主键解码失败已标记字段及不可重试分类，未编译验收。

LR-04：同步及 Worker 共用 MissingModels 分类，模型宏登记子进程恢复所需静态名称。未编译验收。

LR-04：RunsJobs 必需模型缺失失败保留 MissingModels 及键，原 QueueError 断言已迁移，未编译。

LR-04：队列尝试替换结果后在锁外析构旧错误，已补回归用例，未编译验收。

LR-04：任务链断言与列表统一显示 batch，按类型读取跳过批次，未编译验收。

LR-04：模拟队列断言按名称报告实际任务链，避免复制无关载荷，未编译验收。

LR-04：模拟批次、隔离回调和数据库批次共用 Batch::new，模拟器计数不再缩窄。未编译验收。

LR-04：批次公开 JSON 对齐下划线字段，不输出内部选项。已调整应用和 Telescope 断言，未编译验收。

LR-04：批次快照和事件计数改用 u64，进度计算使用 u128 中间值，持久化列范围未变。未编译验收。

LR-04：RunsJobs 单次任务不再解析投递驱动，已补离线测试，未编译验收。

LR-02：测试上传保留 UTF-8 字段名，已调整 307 与重复附件用例，未编译验收。

LR-02：TestResponse 未解析到守卫时读取 Web 会话身份，已选守卫不回退。未编译验收。

LR-02：TestResponse 类型化验证断言按表单读取并统一合并 JSON，未编译验收。

LR-02：自定义引擎与 MiniJinja 共用默认及具名表单错误分层，邮件不注入请求会话，未编译验收。

LR-02：MiniJinja 缺失表单与字段返回空映射与空列表，未编译验收。

LR-02：请求闪存、视图和重定向共用敏感字段过滤，已补 HTTP 用例，未运行。

LR-02：类型化会话与 MiniJinja 的旧输入按点路径读取，保留视图到会话的回退。未编译验收。

LR-02：Redirect 和 View 接受 with_input(&Request)，手工映射迁至 View::with_input_map。未编译验收。

LR-02：类型化验证失败自动重定向仅暂存当前表单，旧验证器保留错误袋合并。未编译验收。

LR-02：类型化 Redirect 只合并本次响应的表单错误。typed_form_errors 连续请求用例待运行。

LR-02：域名模板仅允许完整标签，匹配先校验标签数量。routing_params 注册与 HTTP 用例未运行。

LR-02：域名捕获值转小写，处理器链接的域名参数使用普通转换，空标签与缺参分别报错。未编译验收。

LR-02：路由注册拒绝冒号和星号开头的段；绑定字段与参数名分开校验。已补注册用例，未运行。

LR-02：路径双花括号转义已接入匹配、链接生成与重定向来源参数识别。handler_urls 已补 HTTP 往返，未运行。

LR-02：处理器链接按域名、路径顺序拒绝无效参数，已补普通与签名链接用例，未编译验收。

LR-02：永久、临时签名链接在查找处理器与转换参数前检查保留键。未编译验收。

LR-02：RouteParam 已延迟到处理器路由确定后取值，普通链接、签名链接与 MiniJinja 共享解析逻辑。未编译验收。

LR-02：补充 RouteParam 字段选择契约、模型宏和引用转发，未编译验收。普通自定义参数仍需延迟到路由匹配占位符时解析。

LR-02：已按编码后的名称、等号和密文计算 Cookie 会话预算，区分调试、测试和生产行为。环境分支用例尚未执行。

LR-02：cookie 会话改为单一加密 Cookie，跨应用 HTTP 用例和三语说明同步。未编译验收；浏览器大小预算和生产超限处理待对齐。

LR-02：EncryptedStore 保留不可解密记录的已有写入模式，读取错误继续传播。新增文件会话 HTTP 用例，未运行。

LR-02：StartSession 在下游执行前记录页面地址与路由名，响应后复查预验证标记并更新上一页。未实测。

LR-02：会话自动回收移至保存成功后，失败记录警告，手动清理保持原错误语义。未编译验收。

LR-02：新增 session::csrf_token 和 csrf_field，请求上下文同步会话令牌，Blade 和 MiniJinja 复用字段生成逻辑。尚未编译验收。

LR-02：类型化 Session 同步轮换 ID 和令牌，保存时异步删除原 ID。底层异步 Store 入口不变。未实测。

LR-02：类型化 Session 常规读写直接返回，错误处理使用 try_*；广播授权消费者保留错误传播。未编译验收。

LR-02：按值 #[middleware] 新增 Session 参数，转发时归还存储，响应后重新借出。尚未编译与实测。

LR-02：按值中间件新增 RequestId、Inertia 和 Option<Inertia> 的 Axum 部件提取；Session 仍需处理独占请求借用与共享会话句柄。未编译验收。

2026-12-15：用户要求全部在途代码提交推送，后续每批完成后及时提交推送。master 的代码快照 b6dc64bc0、三语文档 46d45744d 已推送 origin/master。git diff --cached --check 通过，按用户安排推迟编译与行为验收，以下历史未提交状态以此为准。

LR-02：公开 http::Middleware/Next 按值实现，宏与 make:middleware 共用同一契约。借用入口已迁移到 BorrowedNext。未编译、未验收。

LR-02：#[middleware] 新增按值 Request 签名和 Axum parts 提取，借用签名保留。尚未编译或验收。

LR-02：修复 Web/API 组复用丢失默认栈及嵌套引用的问题，普通路由延迟解析，独立路由按调用时配置展开。未验收。

LR-02：独立 Axum 路由接入 MiddlewareGroup 和原生 Around 层，尚未编译验收。

LR-02：修正 AssertableJson 空路径 first、each 的父层访问记录和未覆盖项目路径，新增嵌套数组和对象 HTTP 用例，未运行。

LR-02：TestResponse 的 JSON 子集、精确和相似比较定位首处差异，片段搜索共用比较逻辑但不生成失败文本。未编译验收。

LR-02：Web 身份迁至 _auth.web.id，类型化会话保存时按会话状态写归属索引；Fortify 设备、旧会话清理和 TestResponse 同步迁移。未编译验收。

LR-02：认证验证和两个限流入口统一按请求守卫优先解析，数字限流键改用用户类型与 JSON ID；修复包装用户的主键列解析。尚未编译验收。

LR-02：模型派生将自定义列名传给认证派生，表单 LOGIN_FIELD 与查询列分离。model::Users 要求认证 ID 和模型主键类型一致。原生重置邮箱字段不再通过动态用户契约获取。未编译验收。

LR-02：model::Users<M> 实现原生 UserProvider、接入 Registry，保留动态 Eloquent 模型注册和连接配置。邮箱验证使用写库快照与带原邮箱及原验证状态的条件更新；尚未编译验收。

LR-02：AuthConfig 支持显式页面登记与 finish；应用路由装配后安装 Registry，原生提供器可按用户类型查询 Definition。动态 Eloquent 提供器尚无类型化定义，未编译验收。

LR-02：公开 auth::Pages 和 check_routes，应用路由装配汇总认证页面冲突和缺少参数，标明处理器及位置。未编译验收。

LR-02：会话身份消失停止回退，失效 web 会话销毁并轮换 CSRF 令牌，记住登录续签核对原用户、令牌、指纹与更新后令牌。尚未编译验收。

LR-02：常规会话、记住登录和 Sanctum 指纹使用应用加密器解析的当前及历史密钥；密码更新与重置清理覆盖轮换前签发的会话。已移除缺密钥时的固定回退值，需查验既有应用夹具是否配置有效密钥。未编译验收。

LR-02：已补 auth::signed、auth::unauthenticated，密码重置共用轮换密钥校验。会话指纹仍需核对旧密钥和凭据版本组合。未编译验收。

LR-02：Auth::of 对声明类型化会话的应用检查用户类型、会话与请求身份；原生提供器成功解析后按请求复用。已更新 testing_request_identity 服务绑定和三语认证文档，未编译验收。

LR-02：Passwords 和 EmailVerification 去除额外动态用户约束，邮箱中间件按包装内原生类型核对派生登记；AuthIdentifier 新增数组和对象，原生会话恢复同时比较类型化 ID。尚未编译或运行消费者验收。

LR-02：会话适配层已接入原生用户包装，支持注册、凭据验证、登录、注销、密码更新与测试身份注入。派生用户直接使用动态实现，手写双契约的 ResetUser 显式选择动态实现。仍需核对密码重置、邮箱验证的双契约要求及非标量标识；未编译验收。

LR-02：原生用户提供器与 Provider<U> 已改用框架 Result，旧用户契约限制移至会话适配层。三处消费者及三语认证说明已迁移，未编译验收。

LR-02：认证提供器的主键列接入 user_id 与唯一性排除，同类型请求身份复用该列，尚未验收。

LR-02：RequestGuard::user 改用共享请求与框架 Result，现有原生守卫及三语示例已迁移，未编译。

LR-02：HTTP 内核初始化 AuthCache，Auth::of 校验请求部件归属并共享作用域句柄。尚未编译。

LR-02：公开 RequestUser::insert，原生用户可注入 Auth<U> 读取身份。会话写入仍使用旧契约，尚未验收。

LR-02：类型化 Auth<U>::id 改为模型原生标识，旧通用标识迁移到 identifier。三语说明与消费者已更新，尚未编译。

CM-00：送审、查单、回调、取消和清理按读取时的原始配置快照复核。取消期间替换账号场景待验。

CM-00：查单前与写回时核对供应商任务号，迟到诊断加锁复核任务和配置快照。三库并发待验。

WH-00：领取摘要改为连接、队列、记录 ID、尝试次数的结构化摘要，载荷不变。三库 Worker 待验。

LR-02：TestRequest::from 保留调用时的 Host，显式绝对来源不改写。请求消费者待集中验证。

LR-01：forget_channel 已按实际成员关系递归清理引用栈，保留独立缓存与外部句柄；待集中验收。

LR-01：命令追踪接入 Context 快照，with_ticks 自动标为常驻；schedule_clock 断言待验。

LR-01：Artisan 直接输出与缓冲刷新接入断管退出码 141；保留命令本身的失败，子进程用例待验。

LR-01：Artisan 和程序内命令调用改为逐层累加 verbose，Input 读取总开关，原生 matches 保留本层计数；未验收。

LR-01：Unix 监听器共享订阅计数，已迁移 Artisan、应用运行器、Worker、Horizon 和启用框架的独立工具；未验收。

LR-01：trap 支持信号集合及 FnMut，返回 io::Result；Unix number 改为直接取值，已迁移 RunningProcess::signal，待集中验证。

LR-01：接入 trap_shutdown、Shutdown 和 shutdown，prelude:signal 增加共享关停句柄，待验。

LR-01：Console 进度句柄、异步批处理和进度组已接入，新增 prelude:progress 消费者，未验收。

LR-01：Console::table 按数组长度检查列数，动态入口迁到 table_dynamic。Rust 1.95 守卫下解析 comfy-table 7.2.2，未编译验收。

LR-01：Console::line 原样输出，new_line 无参，ensure_written 取出首个写入错误；两条输出流独立停写，待集中验收。

LR-01：Console::markup、escape_markup 和标记输出错误检查接入，保留 Laravel 与 Tailwind 许可证。待集中验收。

LR-01：Console 状态消息统一写标准错误，原标准输出样式调用迁移到 *_with，新增 step、success、note，待集中验收。

LR-01：Artisan 参数解析失败改为退出码 2，静默与详细选项互斥，帮助识别组合短选项。待集中验收。

LR-01：Console 接入终端识别和分级诊断输出，类型化提示保留显式注入流。待集中验收。

LR-01：类型化提示返回 PromptError，AI 命令转换至 ConsoleError，Cancelled 按来源链映射 130。尚未编译验收。

LR-01：非交互参数优先于测试脚本，类型化提示、菜单与旧式 Question 共用应答选择规则；待集中验证。

LR-01：Console 文本、确认与密码提示构建器已接入，原可选输入迁至 ask_optional，AI 生成与模型选择已同步。未编译验收。

LR-01：Console 类型化菜单及测试脚本已接入，旧 JSON 入口迁至 choice_json；AI 连接选择迁移，待集中验证。

LR-01：TestCommandResult 补 exit_code，与 Artisan 共享进程退出码映射，assert_exit_code 改用 u8，原始 status 不变；未运行。

LR-04：Redis 自定义连接器移至注册表锁外执行，同一管理器按名称和集群标志协调初始化，待并发验收。

LR-04：Redis 类型化定义独立解析，拒绝空白 URL；骨架与 Facade 保留字段限制不变。待集中验收。

LR-04：Redis 调试事件覆盖命令和管道，内部重试共用一次记录；与追踪共用错误码过滤，待集中验收。

LR-04：单机 Redis 共享传输接入空闲探活、按连接实例失效与单命令选择性重试，集群和专用连接保持独立；尚未编译验收。

LR-04：RedisManager 接入类型化配置与按名解析，缓存、队列、Horizon 和初始化命令迁移到底层入口，待集中验收。

LR-04：出站 Response 补 bytes/text 快照，header 改返 Option<&str>，原始头值迁至 header_value；已迁移相关消费者，待集中编译和验收。

LR-04：原生 HTTP InvalidRequest 保留首个构造错误，区分未匹配拦截与模拟序列耗尽。待验。

LR-04：HTTP 连接错误携带脱敏地址与超时标识，旧 RequestBuilder 仍保留 Timeout；扩展匹配已迁移，待集中验证。

LR-04：HTTP 状态错误已迁为 Error::Status，缓冲正文摘要遵守脱敏设置，错误格式化不读取文件或流。待集中验收。

LR-04：Response::json 解码错误已迁移为 Error::Decode，原生请求可按脱敏选项隐藏正文摘要和地址路径。待集中验证。

LR-04：原生 HTTP 模拟器录制与事件共用脱敏规则，放行的网络流只录制响应元数据。未验收。

LR-04：原生 client::fake 已接入应用 Factory，支持嵌套恢复、序列、附件及严格模式。中间件原 Request 迁为 TransportRequest。待集中验收。

LR-04：HTTP Client 已接入容器、请求前及响应后钩子、客户端共享连接池与请求级独立配置。尚未运行。

LR-04：原生 HTTP 文件和 multipart 使用项目内 reqwest 可重读正文；请求级 configure_transport 延迟至真实发送，重试复用。待集中验收。

LR-04：原生 client::get/post 等及 PendingRequest 可等待构造器已接入现有工厂。原显式类型迁为 RequestBuilder。待编译和本机 HTTP 实测。

LR-04：HTTP Response::url 返回最终地址，事件和录制只使用对应请求快照中的地址。重定向及脱敏用例待运行。

LR-04：HTTP 流式响应接入 chunks、events、into_response，改为逐块空闲超时，保留累计正文上限。待集中验收。

LR-04：HTTP 客户端总时限、指数退避、429/503 Retry-After 和模拟请求预算已接入发送循环，待集中验收。

LR-04：HTTP 客户端请求及响应新增 ensure_successful，投递错误链区分永久拒绝与临时故障，Slack 接入 Rejection。未运行验收。

LR-04：队列公开 Placement，邮件、短信、通知共用投递参数，短信模拟器改在事务提交后计算延迟。待集中验收。

LR-04：Worker 跳过已取消批次成员改报 Deleted，主动释放的 Artisan 状态改为 released。已更新三语迁移说明，待验。

LR-04：类型化任务解码错误直接失败，必需模型缺失保留链失败回调。未验收。

LR-04：队列模拟器、Beanstalkd、限流和防重叠中间件按应用时钟换算绝对延迟，数据库与 Redis 租约时钟不变。待集中验收。

LR-04：派发和 Worker 重试窗口统一使用应用时钟，回拨时按真实截止时间计算。三语 queues 和边界用例已补，未运行。

LR-04：RunsJobs 单次尝试记录释放或返回错误前的链与批次追加，生产 Worker 仍只在成功或主动删除后提交。三语 queues 和 typed_queue_job 已补，未运行。

LR-02：下载断言按首个扩展参数解码，区分缺头、解析失败和名称不符。test_response_metadata 与三语 http-tests 已补，尚未运行。

LR-03：model::Unique 和无参 unique() 已实现，原 Result 调用迁至 unique_with_reset。工厂、Seeder 及三语文档同步，未验。

LR-03：Faker::seed 设置当前应用模型工厂随机序列，实例方法改为 reseed，保留 seed_factory 错误入口；三语文档及调用已迁移，未编译。

LR-03：Faker 默认唯一文本连续重复后按格式编号，显式重试上限不编号；三语 factories 和 seeding 已补，未验。

LR-03：Faker 默认文本接口已接入，参数化和向量入口显式命名，动态格式保留旧行为。三语 factories 和 seeding 用例已迁移，未验。

LR-03：Eloquent 的扩展 upsert_values 接入 IntoRows、IntoUpdates、模型唯一 ID 及时间戳。属性映射及关系继续使用 upsert；三语 getting-started、eloquent_scopes 已更新，待验。

LR-03：查询构建器 upsert 支持自定义 IntoRows 批次，NoteBatch 事务用例及三语 queries 已更新，待集中验收。

LR-03：插入 SQL 去除目标表别名，upsert 更新表达式重映射别名；派生表聚合复用 Column::map_identifiers。已补事务用例，未运行。truncate 别名限制仍有差异。

LR-03：insert_using 接收来源查询，upsert 借用目标构建器，旧可变来源调用迁往 insert_using_mut。事务消费者、三语 queries 已更新，尚未运行。

LR-03：update_or_insert 接入 Values、写库查重和全匹配更新；旧布尔入口迁至 _untyped。事务用例、三语查询文档已更新，尚未运行。

LR-03：类型化 insert_get_id 已接入聊天建房与消息存储，保留字符串 ID；原 Record 测试已迁移，三语 queries 已更新，未验。

LR-03：IntoRows 与借用式 insert/insert_or_ignore 已接入单行及批量 Values，沿用 Record 布尔结果。三语 queries 与事务用例已更新，尚未编译验收。

LR-03：查询构建器借用写入、Values 更新及双参数列运算已实现。保留 Record 路径和附加列更新；三语 queries 与事务用例已更新，待集中验收。

LR-03：Eloquent 借用式聚合接入作用域和模型去重，旧 Value 方法迁至 _untyped，count_rows 共用模型投影。eloquent_scopes 与三语 queries 已更新，未编译实测。

LR-03：联合查询聚合按分支位置映射限定列和排序，沿用子查询连接与回调，待集中验收。

LR-03：Query Builder 借用式 min/max/sum/avg 已接入事务快照和派生查询，旧 Value 消费者迁至 _untyped；三语 queries 已同步，未编译验收。

LR-03：事务构建器类型化读取、分块与分页保留事务视图，已补未提交数据、跨页读取与关闭后延迟读取断言，未编译或实测。

LR-03：查询构建器与 Eloquent 的存在性检查改为借用，新增事务内复用断言，未编译或实测。

LR-03：手动事务 scope 与 after_commit 适配异步闭包，迁移执行器接入，旧装箱消费者已迁移。尚未编译或实测。

LR-03：Connection::transaction 已改为单参数 async 闭包；双参数迁至 transaction_boxed，SQLite 快照和活动日志批量写入使用新接口。尚未编译、实测。

LR-03：事务重试按连接驱动判定，旧式回调入口也涵盖开启阶段；补 SQLite 消费者，未编译或运行。

LR-03：新增 db::Literal 与 Connection::escape，Schema 二进制默认值复用方言渲染。三库往返断言已补，尚未编译或运行。

LR-03：连接配置快照、底层驱动名、写库版本查询和单连接关闭/重连已实现，未编译或实测。

LR-03：连接及事务游标的驱动失败补原始查询诊断，事务流逐次累计取行耗时。已补消费者断言，未编译或实测。

LR-03：QueryInfo.driver 已切换为 db::Driver，普通连接与事务的驱动执行错误附带查询信息，补 SQL Server 失败消费者，尚未运行。

LR-03：已接入管理器和连接两级查询监听、事务开始前回调及显式事务控制语句通知，迁移原事件及异步消费者；三库消费者已补断言，未编译或验收。

LR-03：Application::start 与 Artisan run_terminal 退出时关闭已构建的数据库管理器，共用后台退出时限。尚未编译或实测。

LR-03：管理器支持直接传入连接名，新增 default_connection_name 和 Connection::name，已迁移 Fortify、Passport 等调用。尚未编译或运行。

LR-03：purge 已改为保留旧池、事务身份和读写路由。新增 SQLite 事务内重新解析及新旧池隔离断言，未运行。

LR-03：DatabaseManager::configuration(name) 已返回独立配置副本，运行时注册项保留类型化配置，迁移器改用内部 repository 入口。未编译、未实测。

LR-03：DatabaseManager::shutdown 已接入连接池生命周期，SQLite 新旧连接及取消等待用例未运行。三库及 SQL Server 关闭行为待实测。

LR-03：DatabaseManager 新增运行时注册、替换和移除。替换保留事务身份，移除后重建隔离。SQLite 旧句柄与活动事务用例尚未运行，shutdown 仍开放。

LR-03：db::manager、DatabaseManager 的 connection_names、default_connection 和 connect 已接入。按需连接不注册名称。SQLite 隔离用例未编译或运行。

LR-03：Faker 和 UniqueFaker 的 boolean 支持直接传入 u8，兼容 Option<i64>。已更新三语示例与播种用例，尚未编译。

LR-03：Faker::uuid 改为 v4；文件名及 UuidExtension 保留 uuid3。新增使用应用时钟的 ulid 及唯一、具名入口。未编译或验收。

LR-03：Faker::seed_factory 设置应用工厂种子。已缓存的生成器在再次解析时也能补入默认测试种子，保留显式种子。SQLite 重放用例未运行。

LR-03：UniqueFaker 新增 number、alphanumeric 和 postal_code，沿用 unique(reset) 与 DatabaseResult。跨类型重叠范围和历史重置尚未实测。

LR-03：模型工厂 Faker 新增范围采样、切片选项、字母数字串和邮编入口。已补 HTTP 断言与种子重放用例，未编译。

LR-03：表与模型查询新增 skip_locked/no_wait，保留共享锁强度，拒绝联合结果行锁。队列既有按版本选取锁语句的路径不变。尚未编译、实测。

LR-03：表查询和模型查询的 to_sql_with_bindings 返回 db::Sql，多对多约束比较已接入。原 to_sql 返回字符串，签名差异保留待裁决。未编译。

LR-03：db::Direction 已接入查询表达式与模型列，非法排序方向通过 abort_with 返回 400。SQLite HTTP 用例未运行。

LR-03：db::table、union、union_all 和查询表达式导出已接入现有表与模型构建器，保留 Db 门面的立即报错方式。尚未编译。

LR-03：db 模块的连接、异步闭包事务、重试和提交回调入口已接入既有会话。连接与事务共享 Driver，保留 SqlServer。未编译、未实测。

LR-03：新增 db::begin、Connection::begin、Transaction::begin/level/rollback 和借用父事务的 NestedTransaction。保留原有分层 API。三库保存点用例尚未运行。

LR-03：补入原生精确小数到整数的无损读取、Enum 文本列检查与 Newtype 解码转发。三语已改，尚未编译或实测。

LR-03：Value::json、Json<T>、集合与派生类型共享编码入口，参数 Debug 隐藏错误原文，类型化绑定保留序列化错误来源。Eloquent 主键转换不再把失败参数转为 0 或占位字符串。未编译，待验。

LR-03：新增 db::Value::json，显式 JSON 参数支持延迟报告序列化错误，补三库事务断言，未编译。

LR-03：PostgreSQL 原生和 SQLx 共用二进制日期时间范围检查，已补错误列与合法列同读断言，未编译。

LR-03：原生 MySQL 时间文本对齐 SQLx，保留负时长和跨天小时数，全零日期映射为空值。已补时长查询断言，未编译。

LR-03：SQLite 两种驱动的 Jiff 解码已接入 Unix 秒、儒略日和偏移文本解析，补查询断言，未编译。

LR-03：SQLite 类型化 SQL 在原生与 SQLx 绑定前统一时间文本，已补跨日偏移和毫秒截断断言。未编译，待验。

LR-03：PostgreSQL 类型化 SQL 向量共享二进制编码，原生连接按当前搜索路径描述 vector 类型。已补 pg_typeof 断言，尚未编译。

LR-03：类型化 SQL 原生 MariaDB 与 SQLx 共用小端向量编码，SQLite 和普通 MySQL 拒绝向量参数。未编译，待验。

LR-04：自定义磁盘可覆盖 Filesystem::list_entries 按需分页。原生 Disk 和适配器 trait 对象共用驱动枚举，默认实现复用旧批量接口。未编译，待验。

LR-04：本地临时上传与下载交由命名路由一次编码原始路径，已补 HTTP 上传落盘文件名断言。未编译，待验。

LR-04：存储完整流读取核对元数据长度，备用盘回填前拒绝短流或超长流，HTTP 分段短流保留 UnexpectedEof。未编译，待验。

LR-02：原生 File、Download 和存储文件响应已共用固定版文件名编码。旧工厂保持原行为。已补生成下载响应头断言，未编译。

CM-00：视频签名回调与查单版本冲突时仅对原审核立即重试一次确认排期，二次冲突重新核对归属和终态。未编译，待验。

CM-00 / WH-00：WebhookHint::expires_at 提供收件库截止时间，Hive 首次和重试更新均在 SQL 中核对。未编译，待验。

WH-00：查单提示登记核对所有返回分支均复查有效期，收尾匹配原任务和领取凭据，失去资格后忽略迟到结果。未编译，待验。

LR-04：恢复投递在查找与加锁之间换主时返回 NotFound，核对令牌原文防止排序规则误匹配，内存等待拒绝编号 0。未编译，待验。

LR-04：新增 workflow::Manager 同步取默认存储句柄，Artisan 已接入，具名异步接口共用 DriverCell。未编译，待验。

LR-04：数据库工作流运行表新增 lease_nanos，领取、续租、释放及恢复扫描保留秒内精度，内存租期溢出返回错误。未编译，待验。

LR-04：工作流 Drivers::register 与启动共用校验，StoreManager 同步读取工厂及运行时参数，首次解析后拒绝替换。未编译未验。

LR-04：workflow 顶层导出 DatabaseStore、routes、now 和 encode_context，应用启动、PendingStart 与测试工具已接入。未编译未验。

LR-04：workflow:recover 和 workflow:retry 对到期任务传递原排期，保留通知与失效租约的即时恢复。未编译未验。

LR-04：运行和步骤表新增 wake_nanos，定时领取及恢复扫描按完整唤醒时间比较。已有开发库两表需补列。未编译未验。

LR-04：定时推进领取租约时核对唤醒时间，内存与数据库原子拒绝失效排期。自定义 Store 默认预读，需覆盖 claim_for 才有原子性。未编译未验。

LR-04：工作流定时推进提前交付时先核对唤醒时间，不领取租约；已补延迟启动数据库 Worker 场景，未编译未验。

LR-04：AdvanceJob 已接入工作流自行记录失败后的队列收尾，普通、隔离与同步执行接入 settled_failure。未编译未验。

LR-04：普通及隔离 Worker 已接入 TooManyAttempts 的等待时长，期限不足时保留限流错误，未编译未验。

LR-04：自动退避重试改为 Retrying，主动释放仍为 Released；Artisan JSON 新增 retrying，重试告警与最终失败上报分开。待编译与验收。

LR-04：硬超时隔离任务已接入防抖复核，Worker、Artisan 与 New Relic 区分 Debounced、MissingModels。尚未编译或实测。

LR-04：显式删除任务的执行结果已接入普通 Worker、隔离执行、同步队列、Artisan 和 New Relic，尚未编译或实测。

LR-04：硬超时隔离进程传递队列记录 ID，失败回调与子进程对比断言已补，尚未执行。

WH-00：已接入 JobContext::job_id 和 webhook_hints.claim_key，运行中提示按队列记录和尝试次数限定写入。已有开发库需补列，未编译未验。

WH-00：未验证提示通过登记检查后、调用 handle_registered 前按写库时间复查有效期和运行状态。未编译未验。

LR-02：自定义验证规则新增 InputValue::get、at、array、object，Container 分支保留文件与数字原文，迁移说明见三语验证章节。未编译未验。

LR-02：派生宏保留映射键类型，集合别名逐项诊断标量值，大映射从首次失败键继续。未编译未验。

LR-02：键解码失败时记录映射游标，错误路径保留提交键；后续诊断按键类型检查其他条目。未编译未验。

LR-02：表单和 JSON 在解码整数映射键时检查规范十进制，补充布尔键别名冲突和时间键投影。未编译未验。

LR-02：声明式候选规则按时间、网络地址、标识符和浮点类型比较，包装 JSON 保留标量语义，未编译未验。

LR-02：稀疏表单列表从首次解码失败键继续诊断，保留原始下标，待验见验证账本。

LR-02：Redirect::with_errors 写入会话前解析隐式表单名，正文错误原样返回，待验见验证账本。

WH-00：webhook-client:inspect --lookup-hint 已接入脱敏提示查询，与恢复及清理共用数据库时间门槛，待验见接收账本。

WH-00：webhook-client:recover --lookup-hints 支持失联提示终态收尾，不重放；待三库验收。

CM-00：Hive 提示写入遇查单版本推进时，复核原任务并限补写一次，待三库 Worker 验证。

LR-02 Webhook：接收快照与解析共享原始 Bytes，附件回放移交存储缓冲区。待验见 webhooks/receiver。

LR-02/05：Reverb 频道和用户授权共用连接 ID 校验，保留请求体错误，频道授权提前续存闪存数据。待验见 06-04。

LR-04/05：Reverb 发布改用 Message 与分批 Event，逐批取时签名，仅接受 2xx。待验见 06-04。

LR-04/05：广播类型化连接、discard 和 Reverb 请求超时、频道授权接入，保留 options 配置，待验见 06-04。

LR-01/04：Inertia 实时属性可消费派生 Broadcast 事件与原生 Channel，旧 ShouldBroadcast 路径保留，见 06-04。

LR-04：原生 run 不再建立输出块队列，wait/stop 移交结果缓冲区，工厂接口保留重复读取，待验见 06-04 工作流账本。

LR-04：原生进程正常退出后限时读取剩余输出，保留 Unix 后台子进程，待验见 06-04 工作流账本。

LR-04：调度命令精确解析及分钟内频率锁隔离已实现，待验见 06-05。新旧锁键不同，需停旧运行器并排空任务再切换。

LR-04：schedule::events 四类事件接入 schedule:run 与后台 schedule:finish，保留 console::events。实现待验，见 06-05。

LR-04：调度任务与组新增 on_one_runner 和可迭代环境参数，保留 on_one_server，待验见 06-05。

LR-03：数据库混合搜索按融合排名取键、计数和分页加载，未编译验收，见 02-04。

LR-05：Socialite Provider 补齐查询列表双重借用转换。未编译验收，见 02-04。

LR-05：Pennant 类型化首次解析补齐冲突记录解码和失效值修复告警，旧门面保持严格解码。未编译验收，见 02-04。

LR-05：Reverb 连接统计改按有效订阅去重，补充频道成员查询错误响应。未编译验收，见 06-04。

LR-05：Reverb 发布接口补充非对象请求的 400 和字段级 422 响应。尚未编译验收，见 06-04。

LR-05：Reverb 签名 REST 接入 600 秒时间窗和按在线成员断开连接的接口，支持 Redis 分发。未编译验收，见 06-04。

LR-05：Reverb 二进制 JSON 帧、握手重发和控制帧心跳已接入。未编译验收，见 06-04。

LR-05：Reverb 新增来源环境变量、连接级频道上限和消息限流。未编译验收，见 06-04。

LR-05：Reverb 嵌入式和 reverb:start 接入直接 TLS。尚未编译或实测，见 06-04。

LR-04：广播队列任务名统一为 broadcast.deliver.v1，补上显示名、退避和 Reverb 明确拒绝处理。未编译验收，见 06-04。

LR-04：类型化事件派发在即时监听器全部成功后登记提交回调，补充调用位置。未编译验收，见 06-04。

LR-04：读穿盘回填接入应用异常报告，暂存目录限定为基础目录下的 target/tmp，补充大小预检。未编译验收，见 03-01。

LR-04：本地挂载链接核对应用磁盘实例，Disk 临时链接调用时固定过期时间。未编译验收，见 03-01。

LR-04：新增独立 StorageManager 构造和读穿盘内复制、移动分支。未编译验收，见 03-01。

LR-04：通知各渠道按通知类型显示队列任务；原生邮件及短信提前固定投递目标，实际派发保留在事务提交后。未编译验收。

LR-04：原生 mail::fake() 接入即时、后台、队列与通知邮件；保留门面 Mail::fake()。未编译验收，见 06-06。

LR-04：Mailable 派生宏、手写 build 和原分段邮件共用构建入口。发送、排队、预览和断言读取构建结果，未编译验收。

LR-04：make:notification 纯文本和 Markdown 模板共用邮件构建方法，兼容类型化通知和原有门面。骨架 User 实现 ReceivesMail。尚未编译和验收。

LR-04：notification::fake 接入应用级嵌套记录、按接收人断言、队列路由检查及事务提交后记录。ToMail 返回对象须为 'static。未编译或验收。

LR-04：类型化短信与 #[notification] 已接入，复用原生短信准备、加密队列与提交后派发。通知替身待接续，未编译验收。

LR-04：类型化通知接入 Mail、ToMail 和 ReceivesMail，批量准备邮件并复用提交后入队。短信、通知宏与替身待接续，未编译和验收。

LR-04：notification::to 已接入类型化 Slack 与自定义渠道，支持批量准备、即时发送和加密排队。邮件、短信、通知宏与替身待接续，未编译验收。

LR-04：新增 slack::Route 和 notification 类型化渠道契约，Slack 即时发送接入原有 Bot/Webhook。渠道宏与加密投递任务已实现，类型化通知派发入口待接续，尚未编译及验收。

LR-04：Slack 类型化消息、按钮、菜单、Markdown 宏与回调动作编码已接入，旧通知渠道通过 SlackMessage::try_from 转换。尚未编译和验收。

LR-04：新增 Slack 交互回调、动作注册宏、加密队列及回复接口。尚未编译或完成实际 HTTP 和 Worker 验收。

LR-04：新增 openrust::slack 安装链接、授权码交换、Installation 与 Webhook；待编译、HTTP 和工作区验收。

LR-04：Slack 类型化配置接入骨架 services，Bot 和 Webhook 共用超时。待编译及实际 HTTP 验收。

LR-04：Slack 通知接入投递重试和永久拒绝分类；应用优先读取 SLACK_BOT_TOKEN。尚未编译、验收。

LR-04：邮件与 mail 通知任务接入默认三次尝试、10/60 秒退避及不可重试错误标记。尚未编译或运行 Worker。

LR-04：混合附件的读取和 Resend 发送按 Message 声明顺序处理，MIME 仍按正文关联分组。尚未编译和验收。

LR-04：mail::Attachment 统一各来源，attach、embed 和 Email::attachments 共用；mail::mailables::Attachment 保留原有门面契约。未编译及验收。

LR-04：无收件人预览可通过 Email::to_mime 导出，复用 lettre 邮件头与正文编码，不创建投递信封。待编译和验收。

LR-04：Resend URL 附件改传 path，其他需要字节的传输按需读取；新增 Email::to_mime 和默认 Message-ID。未编译和验收。

LR-04：即时、后台、队列共用附件读取限额；新增 from_upload、延迟来源构建和预览读取。URL 仅接受无凭据 HTTPS，未编译和验收。

LR-04：邮件及通知邮件改为入队前渲染，用 Crypt 加密邮件快照，Worker 解密并解析附件源。新格式不读取明文旧任务，尚未编译和验收。

LR-04：新增同步 mail::render 和 Email 的 HTTP 响应，支持无收件人预览；实际发送仍要求收件人。未编译、未验收。

LR-04：SentMessage 已支持仅凭供应商 ID 构造或使用默认回执；完整邮件由 DeliveredMessage 保存。门面、事件、通知及自定义传输已迁移，尚未编译及验收。

LR-04：Email 读取接口与投递 ID、Resend 幂等键、供应商回执 ID 已接入；自定义传输测试已迁移，未执行。

LR-04：邮件键值标签、TransportOption、Resend 模板及主题已接入，待编译和投递验收。

LR-04：Message::view 已接入独立邮件上下文与自动纯文本生成。未运行编译或消费者验收。

LR-04：mail::Message 构造器已接入 Mailable，传输对象迁至 Email。视图正文及自动纯文本生成尚未完成，未运行验收。

LR-04：send_background 已接入模板、语言作用域、事务提交回调和应用关停跟踪，尚未编译或实测。

LR-04：按值 PendingSend / PendingQueue 已接入发送及提交后派发，原门面保留借用式调用。未运行编译或验收。

LR-04：邮件与通知批量地址、认证用户转换及 mail::to / mail::mailer 已接入，发送仍为本地借用 Mailable 签名，待集中验收。

LR-04：Mail 整体注册、发件人名称回退、mail_logo 和 Address 国际化域名已接入，待集中验收。

LR-04：具名邮件器已接入类型化配置和共享驱动初始化，Resend 超时与 SES v2 接入现有传输。尚未编译及验收。

LR-01/04：DriverCell 现以独立任务创建实例，同轮等待者共享结果，工厂结束后释放本轮入口；未执行编译及并发验收。

LR-01/04：容器等待图已接入队列、缓存、搜索和工作流的异步工厂，跨任务循环及取消重试待集中验收。

LR-04：队列连接定义已改为借用类型化配置，进程参数和缓存 JSON 分开读取。尚未运行编译或消费者验收。

LR-04：工作流自定义存储已分离进程参数与 JSON，修改了配置及 HTTP 消费用例，均未运行。

LR-03：完整 Search 配置已接入 Registrar，HTTP 与队列配置来源分开覆盖，待集中验收。

LR-03：搜索工厂已分离类型化 settings 和 json_settings，配置加载及内置客户端已迁移；实际查询、配置缓存及独立 Worker 尚待集中验收。

LR-03/04：搜索同步与通用队列已改用类型化任务 ID 判断替代关系，缓存内容损坏时不跳过任务。未运行 Worker 验收。

LR-03 搜索同步已调整 Worker 去重记录保留期，待长窗口实测。见[搜索账本](audits/02-04/README.md#lr-03-搜索同步去重保留期)。

LR-04 类型化 flexible 已为 memory、array、数据库和单机 Redis 接入双键原子刷新，其他驱动保留回调前后复查，待验三库并发写入、过期和回滚。见[缓存账本](audits/06-04/lr-04-cache-native.md)。

LR-04 字符串驱动已区分无效 JSON 与后端故障，单键和批量读取待验。见[缓存账本](audits/06-04/lr-04-cache-native.md)。

LR-04 故障转移仓储已固定创建时解析成功的成员实例，待验运行期替换和主存储锁归属。见[缓存账本](audits/06-04/lr-04-cache-native.md)。

LR-04 缓存工厂新增 StoreDefinition::config()，注册表和配置文件路径均待实测。见[缓存账本](audits/06-04/lr-04-cache-native.md)。

LR-04 具名仓储 memo 改为操作时解析作用域，类型化锁支持同一所有者克隆，未编译验收。见[缓存账本](audits/06-04/lr-04-cache-native.md)。

LR-02 / LR-04 连续限流已调整日历周期、剩余额度和并发退避，待集中验收。见[缓存账本](audits/06-04/lr-04-cache-native.md)。

LR-02 CacheHeaders 已接入时区时间运算和条件请求快照，普通及 Inertia 路径待集中验收。见[路由账本](audits/00-02/lr-02-routing.md)。

LR-02 已迁移 TrimStrings::except 构造器、配置和三语示例，待集中验收输入转换。见[路由账本](audits/00-02/lr-02-routing.md)。

LR-02 请求主机与可信代理端口校验已调整，待 HTTP 验收。见[路由账本](audits/00-02/lr-02-routing.md)。

密码重置与普通改密共用旧会话指纹匹配逻辑，待核对并发新登录与多守卫场景。

LR-02 已接入 Passwords<U>、重置邮件、一次性令牌及守卫、邮箱验证和密码重置的 AxumParts 入口。重置提供器沿用 web 配置，涵盖骨架 Eloquent 与类型化会话提供器，未编译验收。见[认证账本](audits/00-02/lr-02-authentication.md)。

LR-02 已接入 auth::user_id 与唯一性验证，待核对请求和会话守卫及三库消费者。见[认证账本](audits/00-02/lr-02-authentication.md)。

LR-02 类型化邮箱验证已接入 auth::id_string 和严格绝对签名校验，待邮件和 HTTP 回归。见[认证账本](audits/00-02/lr-02-authentication.md)。

工作流恢复参数已按固定上游改为表单编码，保留原目标查询串，待验证特殊字符往返。见[路由账本](audits/00-02/lr-02-routing.md)。

工作流默认及自定义恢复链接已接入原生绝对签名，保留令牌与恢复值的签名覆盖，待验证全局忽略配置冲突、固定值、JSON 正文、过期和重复参数。见[路由账本](audits/00-02/lr-02-routing.md)。

LR-02 TestResponse 处理器重定向已复用严格签名校验，待实际 HTTP 回归。见[测试响应账本](audits/00-02/lr-02-http-testing.md)。

Webhook 提示任务已接入队列终态失败回调，待验证超时和终态保护。见[接收账本](audits/webhooks/receiver.md)。

Hive 提示处理结果已按实际关联区分完成和忽略，待运行 --expire-after-enqueue 及原有提示场景。见[审核账本](audits/content-moderation/README.md)。

内容审核视频查单已补查单期间新增回调和 Hive 提示的调度处理及本地退避保护，待三库分别运行 --during-query 和 --local-backoff。见[审核账本](audits/content-moderation/README.md)。

Webhook 默认控制器及验签、手动接收夹具共用 WebhookRequest::from_request 和 Error::into_http_error，已补拒绝用例，待集中验收。见[接收账本](audits/webhooks/receiver.md)。

LR-02 已接入原始 JSON 值和对象的嵌套验证，未编译、未验收。见[开发记录](audits/00-02/lr-02-validation.md)。

LR-02 已接入 same / different 的金额和集合比较，未编译、未验收。见[开发记录](audits/00-02/lr-02-validation.md)。

LR-02 类型化 confirmed 与 distinct 已接入金额及嵌套集合比较，尚未编译、验收。见[开发记录](audits/00-02/lr-02-validation.md)。

LR-02 集合 contains / doesnt_contain 已接入类型化成员比较，待集中验收。见[开发记录](audits/00-02/lr-02-validation.md)。

LR-02 已接入 Decimal 条件与候选值的数值比较，待统一运行 HTTP 验收。见[开发记录](audits/00-02/lr-02-validation.md)。

LR-02 已补嵌套时间值投影和标识符、IP、时长及非零整数条件比较，未编译、未验收。见[开发记录](audits/00-02/lr-02-validation.md)。

LR-02 已扩展嵌套映射键、规范键与提交键关联、NonZero 整数值投影。未编译、未验收。

LR-02 稀疏表单列表内的集合投影已接入原始下标，新增 HTTP 用例，未编译、未验收。

LR-02 集合成员查找已接入嵌套文本转换，未编译、未验收。

LR-02 重定向模板已统一处理站内路径开头的多个斜杠，补充 wildcard_routes 消费者用例。未编译、未验收。

LR-02 通配符处理器链接已保留空段与尾斜杠，未编译、未验收。

LR-02 处理器临时签名已改用 Moment，填充路径后追加 expires。已补同名可选占位符 HTTP 用例，未编译、未验收。

LR-02 处理器链接与路由表共用查询编码，签名和普通链接的 handler_urls 用例已更新。未编译、未验收。

LR-02 已修改 RouteParam 通用引用转发及模型宏，手写 UrlRoutable 使用 url::model(&value)。handler_urls 消费者已迁移，未编译、未验收。

签名视频回调已补并发更新未命中后的任务归属复查，三库及 Worker 未验。

审核回调和 Hive 提示共用的提前查单更新已追加任务号、重号和清理标记条件。三库未验。

内容审核 Hive 提示 Worker 已增加同账号重号、清理标记及审核归属复核，待 HTTP 和独立 Worker 验收。

Webhook 手动接收与控制器已统一 URL 和方法长度检查，待验证提示分支和拒绝观测。未编译。

LR-04 自定义缓存工厂应用错误已接入 Error 和 HttpError 转换，未编译、未验收。

LR-04 自定义缓存工厂已分离初始化任务和首次操作的等待生命周期，未编译、未验收。

LR-04 故障转移已接入 10 秒冷却、首请求重试和首存储锁约束。未编译、未验收。

LR-04 类型化 Cache 已支持进程内 DriverSettings，Registrar::cache().add_store 和 CacheManager::define_store 接入惰性工厂及依赖校验。JSON 参数改用 json_settings。未编译、未验收。

LR-04 已接入数据库缓存配置构造器及非 SQLite 的 PostgreSQL/MySQL 系列锁事务隔离。未编译、未验收。

LR-04 类型化缓存已接入跨句柄记忆失效与 flexible 写回，未编译、未验收。

LR-04 新增 MemoryStore、memory 配置和 CacheManager::store(&str) 类型化入口，旧 Option<&str> 入口保留。故障转移、维护模式和唯一任务改用 driver。未编译、未验收。

更新于 2026-12-10。接手先读 [AGENTS.md](../../AGENTS.md)、[项目指引](README.md)、[开发规范](conventions.md)与[项目待办](todo.md)，核对 Git 和当前测试进程。应用、框架和三语文档以[固定 Laravel Rust 基线](plans/laravel-rebuild-baseline.md)为主，Laravel PHP 补充 Rust 上游未定义的行为。主线按[对齐方案](plans/laravel-rust-alignment.md)推进，macOS 用于当前开发验收，Linux 64 位用于生产验收，Windows 原生复验安排在发布阶段。

## 主线接手点

构建守卫入口已迁至 `./scripts/check` 与 `.\scripts\check.bat`。普通 Cargo 测试与重编应用的独立套件分别执行，见[测试迁移实测和未验范围](audits/testing-rust.md)。

LR-02 新增 Request::authenticated 及请求守卫身份消费者，含 ignore_user() 的标识和主键列选择，尚未编译和验收。 [开发记录](audits/00-02/lr-02-authentication.md#请求守卫与无类型身份)

LR-04 已接入字符串 Store、ErasedStore、DiscardStore、计数器、批量、比较交换及锁适配，键和锁名共用存储前缀。CacheManager 新增运行期注册、名称枚举和默认仓储查询。旧 Value 工厂使用 extend_value。未编译、未验收。 [开发记录](audits/06-04/lr-04-cache-native.md)

LR-01／04 可选 opentelemetry 已补客户端 DNS、TLS、连接拒绝、延迟 JSON 解码及 Resend、Telnyx 失败摘要；未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 已接入可选 opentelemetry 提供器、OTLP HTTP 自动导出、框架事件字段筛选、HTTP 及队列追踪传播、SQL 脱敏和数据库、HTTP、Redis、缓存、队列、命令及调度失败摘要；未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 日志文件和标准流按输出独立排队，默认通道切换与缓存清除触发过滤规则刷新；未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／02 Registrar::routing 和 middleware 已接入，HTTP 内核改在应用启动后读取最终中间件。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／03 增加 db::Migrations 与 Registrar::migrations，Builder 和扩展共用迁移组重名检查。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 Registrar::events 接入应用分发器，with_events 前移至 Provider 注册后、boot 前。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 Registrar::cache 已接入异步工厂、命名配置、读写和锁操作。新增 tags_async 并用于 cache:clear，支持预设重试间隔。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／02 已公开 MemoryStore，memory 和 array 共用底层记录及应用时钟，保留各自的注销筛选方式。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／02 Registrar::sessions 已接入异步工厂、SessionStore 和请求身份。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 Registrar::mail 已接入异步传输工厂、命名配置及首次发送初始化。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 手写 Clap 命令和结构体宏共用 console::Command，动态派发接口改为 ArtisanCommand。已迁移仓内导入与模板，未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 命令定义程序名已按派发作用域和容器区分，结构体宏接入 CommandResult。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 console::commands() 已接入应用作用域、缓存及自定义 Artisan，未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 with_commands 已改为注册阶段双参数回调，旧单参数 Artisan 注册迁到 with_artisan_commands。骨架和仓内调用已迁移，未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 Commands::add 与结构体命令宏已接入，保留动态 Command 接口；双参数 with_commands 迁移待处理。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 增加 Registrar::commands 和 Commands::discover，应用启动与 Artisan 共用静态声明。动态回调仍在 Artisan 初始化时检查，类型化注册待补。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 Artisan 已调整命令发现顺序、同 crate 重名诊断和缓存前 Clap 定义检查，路由宏与框架须一起构建。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 公开 Ticks::validate，Artisan 注册时递归检查保留参数，迁移、填充和密钥生成继承全局 -n。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／02／04 启动检查短信默认配置、队列与 bcrypt 轮数，骨架优先读取 SMS_SENDER。未编译、未验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 广播启动校验和普通、类型化事件的入队默认值已接入，未编译和验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 邮件启动校验、邮件入队默认值与 Pennant 多组迁移识别已开发，未编译和验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／02／04 缓存故障转移和会话驱动已接入启动校验，新增 memory 会话驱动名，未编译和验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／04 搜索与工作流驱动校验移至 booted 回调后，已接入 Search、Workflow 和 Queue 启动错误，未编译和验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01 显式环境及数据库刷新预检、队列驱动启动错误分类已开发，未编译和验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-01／03 应用迁移多组注册和 try_create 重名检查已开发，异步 boot 仍独立，尚未编译和验收。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)

LR-02／WH-01 Webhook 控制器已调整原始方法和请求头、URL 超限处理，未编译和验收。 [开发记录](audits/webhooks/receiver.md)

LR-02／CM-03P 阿里云回调已接入严格 UTF-8 表单解析和唯一 Content-Type 校验，尚未编译和验收。 [开发记录](audits/content-moderation/README.md#aliyun-video-callback)

LR-03 搜索同步队列已接入实际连接解析、提交后替身记录和防抖派发失败恢复，尚未编译和验收。 [开发记录](audits/06-04/lr-04-workflows.md)

LR-03／04 搜索自动同步已接入模型类型化事件，普通保存及计数器写入补齐更新快照，未编译和验收。 [开发记录](audits/06-04/lr-04-workflows.md)

LR-03／04 声明式模型创建、更新、删除共用事务派发入口，已接入类型化替身、显式事务提交回调及创建、更新队列恢复，尚未编译和验收。 [开发记录](audits/06-04/lr-04-workflows.md)

LR-04 队列监听器已接入事件级 at_dispatch，事务中 should_queue 调用时机变化待验收。 [开发记录](audits/06-04/lr-04-workflows.md)

LR-04 显式存储挂载已按应用路由优先、最长前缀及严格过期时间调整，未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 ManagedCloudDisk 已接入托管桶和临时盘，旧配置缓存需重建，尚未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 storage::fake、FakeDisk 断言与共享磁盘替换已开发，未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 读穿盘已接入具名盘、临时盘与 HTTP 范围读取，自定义驱动已接入流元数据与非 Seek 分段读取，尚未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 默认存储挂载与绝对签名已接入，旧链接需重发，尚未编译验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 具名本地盘显式挂载与操作签名已接入，未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 Filesystems 配置与托管桶合并已写入骨架，尚未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 storage::manager、build 和本地盘、S3 类型化配置已接入，未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 storage 默认盘、具名盘、限量读取、JSON、路径错误、本地增量列举、S3 分页目录操作、文件流、元数据、跨盘复制移动、上传、签名 URL、HTTP 文件响应和原生范围读取已接入，未编译和验收。 [开发记录](audits/06-04/lr-04-storage.md)

LR-04 数据库缓存和锁的 expiration 已改用 BIGINT Unix 毫秒，读写、续租及清理同步调整，未验收。旧秒级进程不得混用同一组表。

LR-04 类型化缓存读写、remember、原子计数器、flexible 后台刷新、锁、cache:prune 和数据库自动清理已接入。锁回调取消时等待根事务提交和提交后回调结束，未编译和验收。 [开发记录](audits/06-04/lr-04-cache-native.md)

LR-04 Queue 总入口、SQS 和 Cloud 类型化配置已写入工作区，尚未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 新增数据库、Redis、批次和失败任务类型化配置，骨架接入失败任务专用连接和表名，尚未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 队列异步工厂已接入 Registrar::queue，完整应用在启动回调后检查未注册驱动。Worker、队列和 Horizon 清空命令已使用 connection_async，未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 自定义队列驱动支持类型化设置和大小写无关的驱动名，未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 类型化任务共用 after_commit，调度器接入 dispatch_borrowed，未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 队列服务启动时检查默认连接、表名和任务及回调重名，尚未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 补充 PendingDispatch::deduplication_id 和 queue::JobTimedOut，批次回调及嵌套续跑记录已保存超时时限，未编译和验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)

LR-04 queue::bulk 已接入独立任务派发与驱动分组，尚未编译和验收。 [开发记录](audits/06-04/lr-04-queue-bulk.md)

LR-04 队列状态计数及过期租约分类已写入工作区，未编译和验收。 [开发记录](audits/06-04/lr-04-queue-sizes.md)

LR-03 Redis 类型化连接、命令、事务、订阅和脚本缓存已写入工作区。模块级 ttl 返回枚举，Facade 仍返回整数，未编译和验收。 [开发记录](audits/02-04/README.md#lr-03-redis-命名连接)

LR-03 类型化搜索配置已接入应用加载和队列派发，补充亚秒等待时间和导入批次去重，尚未编译和验收。 [开发记录](audits/02-04/README.md#lr-03-类型化搜索配置)

LR-02／LR-03 新增 PreventStaleDatabaseReads，尚未编译和验收。 [开发记录](audits/00-02/lr-02-http-testing.md#跨请求写后读取)

LR-02 新增 try_trust_proxies 和 InvalidProxy，非可信来源转发头在请求入口移除，尚未编译和验收。 [开发记录](audits/00-02/lr-02-http-testing.md#动态可信代理)

LR-02 新增 TrustHosts 字面名单与全局栈编辑，尚未编译和验收。 [开发记录](audits/00-02/lr-02-http-testing.md#可信主机名单)

LR-02 新增默认安全响应头，尚未编译和验收。 [开发记录](audits/00-02/lr-02-http-testing.md#默认安全响应头)

LR-02 新增 rate_limit 和多周期 Throttle，已接入带有效期的缓存 CAS，尚未编译和验收。 [开发记录](audits/00-02/lr-02-http-testing.md#逐次恢复限流)

LR-02 视图资源函数、调试事件流和热开发脚本已接入，尚未编译和验收。 [开发记录](audits/00-02/lr-02-http-testing.md#开发服务重启通知)

LR-02 具名表单错误已接入请求元数据、直接视图及重定向，尚未编译和验收。 [开发记录](audits/00-02/lr-02-validation.md#集合键规则与确认诊断)

LR-02 已验嵌套密码确认的旧输入脱敏。JSON 诊断和集合键规则已修改，未验收。按用户最新顺序优先开发缺失及未完成功能，最后集中测试与验收。 [开发记录](audits/00-02/lr-02-validation.md#集合键规则与确认诊断)

2026-12-14，声明式用户显式改密的时间戳、模型事件和并发校验已通过三库。接续自定义钩子、版本竞争与邮箱验证写入。 [改密复验](audits/00-02/lr-02-authentication.md#显式改密的条件模型更新)

2026-12-14，令牌轮换不触发模型更新事件，普通保存正对照通过三库。接续处理密码和邮箱验证写入。 [事件隔离](audits/00-02/lr-02-authentication.md#令牌写入事件隔离)

2026-12-14，记住登录令牌格式、退出轮换、旧 Cookie 拒绝已通过三库 HTTP。接续核对模型提供器写入钩子与事件。 [认证复验](audits/00-02/lr-02-authentication.md#记住登录令牌轮换)

2026-12-14，测试响应诊断对循环或过长异常链标记截断，四套回归 83 项通过。 [验收记录](audits/00-02/lr-02-http-testing.md#异常来源链截断)

2026-12-14，通用响应断言与 JSON 解码失败共用 HTTP 状态、重定向目标及 2000 字节正文摘要。四套回归 82 项通过。 [响应失败摘要](audits/00-02/lr-02-http-testing.md#响应失败摘要)

2026-12-14，普通响应的失败诊断已包含具名会话验证错误，响应断言和元数据 51 项通过。 [具名表单诊断](audits/00-02/lr-02-http-testing.md#具名表单失败诊断)

2026-12-14，三家回调两轮并发通过，腾讯云及阿里云进度通知首次补派断连后均恢复。独立数据库队列的补派阶段计数与脱敏通过三库复验，原始非注入失败未复现，复现时记录阶段。 [三库复验](audits/laravel-rust-v030-delta.md#补派诊断三库复验)

2026-12-14，内容审核回调夹具改用 `command_args`，三家供应商共 12 组本地回调验收通过。阿里云 Redis 在默认 Linux 主线程栈通过，调度两套回归在默认测试线程栈通过。接续排查阿里云首次补派重试。 [调度复验](audits/laravel-rust-v030-delta.md#默认测试线程调度复验)

2026-12-14，`assert_redirect_to_route` 对齐上游的处理器泛型签名，具名路由断言迁到 `assert_redirect_to_named_route`。实际 HTTP、Artisan 与三语验收通过。 [路由断言验收](audits/00-02/lr-02-http-testing.md#处理器与具名路由断言的公开签名)

2026-12-14，`TestResponse` 的 Cookie 和下载断言对齐 `&str` 签名，`status` 和 `headers` 支持常量函数。实际 HTTP 和三语迁移说明已验收。 [响应断言签名验收](audits/00-02/lr-02-http-testing.md#cookie-和下载断言的公开签名)

2026-12-14，`TestResponse::view_data(&str)` 对齐上游签名，读取完整原生视图数据的调用迁到 `view_snapshot`。实际 Blade 响应与三语示例验收通过。 [视图数据签名验收](audits/00-02/lr-02-http-testing.md#testresponse-视图数据签名)

2026-12-14，测试应用可通过 `MakesHttpRequests` 直接使用 `app.get(...).await`，应用实例的命名服务解析迁到 `make_named`。实际 HTTP、Artisan、扩展和三语文档已验收。 [GET 测试请求验收](audits/00-02/lr-02-http-testing.md#应用实例的-get-测试请求)

2026-12-14，`testing::AssertableJson` 对齐原生具名回调，显式标注 PHP 风格断言的调用改用 `PhpAssertableJson`。实际 HTTP、三语示例编译与浏览器验收通过。 [JSON 断言类型验收](audits/00-02/lr-02-http-testing.md#原生-json-断言的公开类型)

2026-12-14，Prelude 日期的相对格式化和原生时长转换的取值边界已通过 HTTP、Artisan 回归和三语文档验收。 [日期与时长验收](audits/07-01/README.md#日期与时长的取值边界)

2026-12-14，`route!` 和 `redirect!` 现在接受已组装的路由参数集合，真实 HTTP、Artisan 和三语文档已验收。 [路由参数集合验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的路由参数集合)

2026-12-14，Prelude 的 `Authenticated<U>` 和 `Valid<T>` 已接入 Axum 的部件和正文提取接口，通过独立 Axum、OpenRust 原生守卫和三语验收。 [Axum 请求提取验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的-axum-请求提取)

2026-12-14，`http::redirect!`、类型化重定向的响应头与片段编码已通过真实 HTTP、Artisan 和三语验收。 [处理器重定向验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的处理器重定向)

2026-12-14，`http::Query` 和 Prelude 的类型化查询导入、默认值回退及禁用字段拒绝已通过真实 HTTP、Artisan 和三语验收。 [类型化查询验收](audits/00-02/lr-01-macos-skeleton.md#prelude-的类型化查询)

2026-12-14，`Application::encrypter()` 支持启动前访问，已复验配置缓存、测试密钥、Provider 与 Artisan 环境选择。 [启动前访问验收](audits/00-02/lr-01-macos-skeleton.md#启动前访问应用加密器)

2026-12-14，Artisan 测试命令接受交互应答和测试信号。显式结果类型改为 `TestCommandResult`，三语升级指南已同步。 [Artisan 交互测试](audits/00-02/lr-01-macos-skeleton.md#artisan-交互测试)

2026-12-14，测试 Prelude 提供 `Application` 数据库断言和具名写连接选择，复用现有测试事务。Artisan 交互提示与信号继续核对。 [数据库断言验收](audits/00-02/lr-01-macos-skeleton.md#测试-prelude-的数据库断言)

2026-12-14，测试 Prelude 导入 `MakesConsoleRequests`，支持从应用调用实际 Artisan，捕获退出状态和输出。后续核对交互测试入口与数据库测试 trait。 [测试 Prelude 的 Artisan 调用](audits/00-02/lr-01-macos-skeleton.md#测试-prelude-的-artisan-调用)

2026-12-14，`Application::encrypter()` 返回可区分密钥配置与服务解析失败的 `KeyError`，三语升级指南说明 Rust 调用迁移和 Base64 规则。下一步核对启动前访问与实际配置选择。 [加密密钥配置错误](audits/00-02/lr-01-macos-skeleton.md#加密密钥配置错误)

2026-12-14，MiniJinja 环境缓存和延迟 Provider 的视图配置优先级已通过两种 feature 组合、HTTP、Artisan 与三语验收。应用的同名配置继续优先，延迟 Provider 可追加配置。 [缓存与 Provider 验收](audits/00-02/lr-02-routing.md#minijinja-环境缓存与延迟-provider-优先级)

2026-12-13，MiniJinja 的日期、相对时间、JavaScript 和属性包已通过 HTTP、两种 feature 组合与三语验收。继续核对环境缓存和延迟 Provider 优先级。 [格式化助手验收](audits/00-02/lr-02-routing.md#minijinja-日期javascript-与属性包)

2026-12-13，内置 MiniJinja 已通过会话、表单错误、旧输入、页面资源、具名块和邮件转义的实际消费者验收。后续核对日期、JavaScript、属性助手、环境缓存及延迟 Provider 优先级。 [MiniJinja 模板助手验收](audits/00-02/lr-02-routing.md#内置-minijinja-的模板上下文与助手)

2026-12-13，自定义引擎的 Template 分层数据、只读会话、旧输入、邮件格式和调试诊断已通过 HTTP、邮件及三语验收。接续核对延迟 Provider 优先级和自带 MiniJinja 的模板助手。 [模板引擎上下文验收](audits/00-02/lr-02-routing.md#自定义模板引擎的渲染上下文)

2026-12-13，自定义视图引擎和 `embed!` 命名空间已通过两种 MiniJinja feature 组合、真实 HTTP 及三语验收。继续核对 Template 的分层数据、会话、邮件与诊断，以及延迟 Provider 优先级。 [视图引擎与嵌入验收](audits/00-02/lr-02-routing.md#自定义视图引擎与嵌入命名空间)

2026-12-13，`with_views` 与 `Registrar::views()` 的共享数据、目录和 MiniJinja 配置已通过两种 feature 组合的 HTTP 内核与三语验收。自定义引擎、嵌入命名空间和延迟 Provider 优先级继续核对。 [视图配置验收](audits/00-02/lr-02-routing.md#应用与套件的视图配置)

2026-12-13，自建 Axum 在应用启动失败时，已配置探活的 GET／HEAD 返回 503。真实 TCP 及三语文档复验通过。 [Axum 探活验收](audits/00-02/lr-01-macos-skeleton.md#axum-探活的启动失败响应)

2026-12-13，`Application::encrypter()` 已通过真实 TCP、Artisan、密钥配置失败及三语验收。固定上游的启动前访问和错误类型差异仍开放。 [应用加密器验收](audits/00-02/lr-01-macos-skeleton.md#应用加密器)

2026-12-13，`Application::into_router()` 已通过自建 Axum 真实 TCP、并发启动、失败响应和三语验收。接续核对剩余的应用部件公开入口。 [Axum 承载验收](audits/00-02/lr-01-macos-skeleton.md#通过-axum-承载应用)

2026-12-13，修复骨架静态检查对内置 Inertia 的误报，默认和启用 Inertia 的组合已通过 WSL2 复验。 [Inertia 骨架静态检查](audits/00-02/lr-01-macos-skeleton.md#inertia-骨架静态检查)

2026-12-13，Builder 的 `with_providers_config` 已接入骨架并通过 HTTP、Artisan、延迟加载与三语验收。 [Builder 注册验收](audits/06-04/lr-04-workflows.md#builder-闭包注册-provider)

2026-12-13，`Application::providers().names()` 已通过包发现、延迟 Provider、HTTP、Artisan 和三语复验。接续核对 Builder 闭包注册入口和其余应用部件。 [Provider 清单验收](audits/06-04/lr-04-workflows.md#应用-provider-清单)

2026-12-13，`Application::scope` 的惰性启动、异步闭包、处理器路由链接和配置失败门禁已验，独立 Artisan、SQLite Worker、Docker Redis 调度及三语文档复验通过。接续核对应用部件公开入口。 [应用作用域验收](audits/06-04/lr-04-workflows.md#application-作用域的惰性启动)

2026-12-13，调度失败退出码、独立常驻子进程和统一应用关停已通过实际 Artisan、Docker Redis、Telescope 和三语验收。继续核对 LR-04 运行生命周期及 REL-V01 平台组合。 [调度命令验收](audits/laravel-rust-v030-delta.md#调度退出状态与每分钟进程)

2026-12-13，调度并发和 `blocking()` 已通过独立骨架的 Artisan、Docker Redis 多进程调度、Telescope 和三语验收。接续核对调度失败退出码、常驻调度的每分钟子进程和最终平台组合。 [调度运行验收](audits/laravel-rust-v030-delta.md#调度并发与阻塞任务)

2026-12-13，类型化调度条件已通过真实 Artisan、Docker Redis 调度回归、Telescope 和三语文档验收。调度登记入口的本地改造已验收，接续核对调度运行机制和最终平台组合。 [类型化调度条件验收](audits/laravel-rust-v030-delta.md#类型化调度过滤条件)

2026-12-13，调度命令、字面参数、外部程序与显式 Shell 已通过独立 Artisan 和三语验收。接续核对类型化调度过滤条件。 [调度命令验收](audits/laravel-rust-v030-delta.md#调度命令与字面参数)

2026-12-13，类型化 `Schedule::job` 已通过 SQLite、Docker PostgreSQL、MySQL 和 Redis 的真实 Artisan 调度与独立 Worker 验收。原有手工载荷入口迁移至 `job_payload`。接续核对调度命令和过滤条件。 [类型化队列调度验收](audits/laravel-rust-v030-delta.md#类型化调度队列任务)

2026-12-13，类型化调度前置及完成钩子已通过实际 Artisan、任务输出文件、Docker Redis 和 Telescope 验收。接续核对类型化队列任务、调度命令及过滤条件。 [类型化钩子验收](audits/laravel-rust-v030-delta.md#类型化调度钩子)

2026-12-13，`Schedule::call` 的类型化异步回调和 `call_with_output` 的应用及输出回调已通过独立 Artisan、Docker Redis、Telescope 和三语验收。接续核对类型化调度钩子、队列任务和命令入口。 [类型化回调验收](audits/laravel-rust-v030-delta.md#类型化调度回调)

2026-12-13，`Registrar::discover` 已通过应用 HTTP 和 Artisan 验证服务、监听器、声明式命令与调度任务的聚合发现，独立骨架的 Artisan 命令及三语文档已验收。接续核对类型化调度回调。 [聚合发现验收](audits/laravel-rust-v030-delta.md#聚合-registrar-发现)

2026-12-13，调度 Provider、自动发现和 Builder 已通过独立 Artisan 的登记顺序、配置读取和注册失败回归。单参数且返回结果的 Builder 回调改用 `with_schedule_fallible`。接续核对聚合发现和类型化回调。 [调度登记验收](audits/laravel-rust-v030-delta.md#provider-与-builder-调度登记)

2026-12-13，`#[schedule::tasks]` 已接入应用骨架发现。实际 Artisan 列出并运行文档示例和读取最终配置的调度回调，三语文档通过。接续核对调度 Registrar 和 Builder 的配置入口。 [调度声明验收](audits/laravel-rust-v030-delta.md#声明式任务调度)

2026-12-13，Inertia 欢迎页已对齐响应式卡片、版本和本地化入口。根应用 43 项回归通过，真实 HTTP 与浏览器覆盖四种语言布局和生产 SSR 回退。 [欢迎页验收](audits/laravel-rust-v030-delta.md#inertia-欢迎页)

2026-12-13，重复序列字段的解码诊断已复用接受过的占位文本。真实 HTTP 在原重读预算内报告 250 个缺失 UUID 的原始下标，完整请求输入回归通过。 [解码验收](audits/laravel-rust-v030-delta.md#重复序列字段的占位文本)

2026-12-13，根应用二进制已用 12 个真实 TCP 请求复核六种方法的 Web 和 API 缺页行为，API 缺页保持 JSON 且未设置会话 Cookie。 [骨架后备验收](audits/laravel-rust-v030-delta.md#后备路由和-api-错误)

2026-12-13，出站 TLS 默认优先混合密钥交换。实际 HTTPS 验证混合组和经典回退，PostgreSQL、MySQL、Redis 和 gRPC 定向验收通过。 [出站 TLS 验收](audits/laravel-rust-v030-delta.md#出站-tls-密钥交换)

2026-12-13，默认生产主机和 Laravel Cloud 转发主机策略已通过真实 TCP、骨架与中间件回归。三语升级指南已记录 `APP_URL` 及健康探针的配置影响。 [默认主机验收](audits/laravel-rust-v030-delta.md#laravel-cloud-默认主机策略)

2026-12-13，普通 `OPTIONS` 的 `Allow` 格式已核对固定上游修正，现有真实 TCP 断言覆盖相同行为。接续核对 Laravel Cloud 的默认主机策略和显式配置的作用边界。 [CORS 验收](audits/laravel-rust-v030-delta.md#cors-预检响应)

2026-12-13，后台 `schedule:run` 与 `schedule:finish` 已通过实际子进程和本地 OTLP 验收，Windows 启动器也已实测传递追踪上下文。接续核对发布后剩余的 HTTP 中间件差异。 [后台调度子进程跨度](audits/laravel-rust-v030-delta.md#后台调度子进程跨度)

2026-12-13，长驻 Artisan 命令已按固定上游省略整程跨度，实际 SQLite Worker 继续导出单项作业、嵌套命令和隔离任务跨度。 [长驻 Artisan 命令跨度](audits/laravel-rust-v030-delta.md#长驻-artisan-命令跨度)

2026-12-13，Redis Cluster 的真实 ASK 和 MOVED、队列阻塞等待的收尾、普通与模式订阅已通过 Redis 8.12.0 的原生订阅器验收。接续核对长驻命令和后台子进程的跨度。 [Redis 集群重定向与阻塞消费者](audits/laravel-rust-v030-delta.md#redis-集群重定向与阻塞消费者)

2026-12-13，出站 HTTP 网络流的跨度延续到正文结束。实际 HTTP 转发与本地 OTLP 验证读完、截断和下游断开都只结束一次客户端跨度。接续核对 Redis 长操作、长驻命令及后台子进程。 [出站 HTTP 流式正文跨度](audits/laravel-rust-v030-delta.md#出站-http-流式正文跨度)

2026-12-13，服务端 HTTP 请求跨度已延续到正文完成。真实 TCP 和本地 OTLP 验证正常读完、正文失败与客户端断开均只结束一次请求跨度。继续核对出站流式响应、长驻命令和 Redis 长操作的跨度。 [HTTP 响应正文跨度](audits/laravel-rust-v030-delta.md#http-响应正文跨度)

2026-12-13，实际日志文件和本地收集器收到的 New Relic OTLP 请求均省略 Sentry 的两个跨度字段。SQLite 的真实 HTTP、Artisan 和 Worker 回归通过。接续核对长生命周期跨度。 [日志与 OTLP 输出](audits/laravel-rust-v030-delta.md#日志与-otlp-输出)

2026-12-13，邮件预览、组装、SMTP 和短信发送的跨度命名已通过 DEBUG 订阅器消费者。Mailpit 和 Docker MySQL、Redis 的实际 Artisan Worker 验收通过。继续核对日志与 OpenTelemetry 导出过滤。 [邮件与短信跨度](audits/laravel-rust-v030-delta.md#邮件与短信跨度)

2026-12-13，Redis 原生命令和管道跨度已通过 Docker Redis 的成功、失败与 HTTP 原生命令回归。数据库查询跨度已通过 SQLite、PostgreSQL 和 MySQL。继续核对通知跨度与导出行为。 [Redis 命令跨度](audits/laravel-rust-v030-delta.md#redis-命令跨度) · [数据库查询跨度](audits/laravel-rust-v030-delta.md#数据库查询跨度)

2026-12-13，缓存仓储的跨度命名、命中、后端报错及字段省略已通过文件、内存和 Redis 验收。继续核对数据库、Redis 原生命令、通知与导出行为。 [缓存仓储跨度](audits/laravel-rust-v030-delta.md#缓存仓储跨度)

2026-12-13，出站 HTTP 跨度已通过实际 TCP 的重试、重定向和断连验收。Artisan 与调度已通过真实命令及 Redis 回归，队列已通过三库及 Redis Worker，HTTP 路由模板、周期任务和工作流已定向验收。继续核对缓存、数据库、Redis、通知与导出行为。 [出站 HTTP 跨度](audits/laravel-rust-v030-delta.md#出站-http-跨度) · [Artisan 与调度任务跨度](audits/laravel-rust-v030-delta.md#artisan-与调度任务跨度) · [队列任务跨度](audits/laravel-rust-v030-delta.md#队列任务跨度) · [HTTP 请求跨度](audits/laravel-rust-v030-delta.md#http-请求跨度) · [周期任务和工作流跨度](audits/laravel-rust-v030-delta.md#周期任务和工作流跨度)

2026-12-13，普通与类型化中间表的循环多对多关系已通过 Rust 1.95 编译回归和三库加载验收。 [循环多对多验收](audits/laravel-rust-v030-delta.md#循环多对多关系)

2026-12-13，声明式单条、集合及必填和可选多态所属字段的循环模型类型推导已修复。Rust 1.95、三库、实际 HTTP 和 Artisan 定向验收通过。 [多态循环验收](audits/laravel-rust-v030-delta.md#循环多态所属字段)

2026-12-13，应用骨架 Git 规则已对齐文本检出、文件会话、本地环境和编辑器目录。Windows 实际检出及三语贡献指南浏览器检查通过。 [骨架 Git 验收](audits/laravel-rust-v030-delta.md#骨架检出与本地文件忽略)

2026-12-13，严格 Clippy 报出的四项数据库框架诊断已修复。迁移单元测试及 SQLite、PostgreSQL、MySQL 定向消费者通过。全工作区检查仍有 AI 测试递归深度错误。 [驱动与迁移验收](audits/laravel-rust-v030-delta.md#数据库驱动与迁移检查)

2026-12-13，三项模型注册回归源于测试模型和真实应用模型使用同一类名。区分测试别名后，正式应用入口、缓存装配、冲突拒绝和三库定向验收通过。 [类注册验收](audits/laravel-rust-v030-delta.md#应用认证模型的类注册)

2026-12-13，Eloquent 令牌守卫按配置读取令牌列并隐藏序列化属性，SQLite 和 Docker MySQL 的实际 HTTP 已通过。 [令牌守卫验收](audits/laravel-rust-v030-delta.md#eloquent-令牌守卫读取存储列)

2026-12-13，根应用 `User.id` 已对齐为 `u64`，三库定向用例及 Inertia、Sanctum、Fortify 组合通过。主分支基点可复现五项认证回归，接续核对模型注册和 HTTP 认证。 [用户主键与基线回归](audits/laravel-rust-v030-delta.md#应用骨架用户主键)

2026-12-13，SQLx 连接池已接入双时钟，取用时直接剔除过期会话。真实连接回收、活动事务和挂起模拟已验收，实际主机挂起与唤醒仍待独立验证。 [SQLx 连接池验收](audits/laravel-rust-v030-delta.md#sqlx-连接池的挂起时间计算)

2026-12-13，原生 PostgreSQL、MySQL、MariaDB 和文件型 SQLite 共用连接池双时钟。挂起与回拨模拟、真实连接回收及事务回归已通过。 [原生连接池验收](audits/laravel-rust-v030-delta.md#原生连接池的挂起时间计算)

2026-12-13，驱动专用 SQLx 绑定完成定向验收。PostgreSQL 直连和 PgBouncer 事务池通过区间、范围、数组与带类型空值，三语指南修正显式事务入口。 [绑定验收](audits/laravel-rust-v030-delta.md#驱动专用的-sqlx-绑定)

2026-12-13，托管查询的前置失败已附带构造位置。SQLite 两种驱动及真实 TCP HTTP 验证位置与原始错误。 [错误定位验收](audits/laravel-rust-v030-delta.md#托管查询的非驱动错误定位)

2026-12-13，MySQL 和 MariaDB 原生事务游标在返回一行后可提前丢弃。下一命令清理剩余结果并继续使用原连接。实测覆盖多结果集、服务端错误和实际断线。 [事务游标释放验收](audits/laravel-rust-v030-delta.md#原生-mysql-和-mariadb-的事务游标释放)

2026-12-13，普通游标在首次成功响应时派发一次事件。SQLite 两种驱动与 Docker PostgreSQL、MySQL、MariaDB 已通过流式和监听器回归。 [普通游标验收](audits/laravel-rust-v030-delta.md#普通游标的首响应事件)

2026-12-13，连接、事务、游标与 Schema 会话的普通 SQL 已在成功事件提供 `QueryInfo`。SQLite 两种驱动和 Docker PostgreSQL、MySQL、MariaDB 验证了调用位置、连接池等待与应用处理游标的耗时分离、命名绑定值隐藏及事务归属。 [普通 SQL 执行信息验收](audits/laravel-rust-v030-delta.md#普通-sql-的执行信息)

2026-12-13，管理器、连接和门面的查询前回调已接入 `QueryInfo`。SQLite 两种驱动验证回调顺序、连接池占用期间拒绝执行、绑定遮盖及游标首次轮询。旧四参数回调迁移到 `before_executing_with_transaction`。 [查询前回调验收](audits/laravel-rust-v030-delta.md#查询执行前的结构化信息)

2026-12-13，托管查询事件和驱动错误已提供 `QueryInfo`，可读取构造位置、查询读写用途、隐式事务状态和执行耗时。四种数据库的失败路径和 SQLite 应用监听器通过验收。 [执行信息验收](audits/laravel-rust-v030-delta.md#托管查询的执行信息)

2026-12-13，MariaDB 模型创查的快照冲突已通过原生和 SQLx 验收。返回 `1020` 后旧事务失效，并按调用方的剩余次数重试外层事务。四种数据库的模型回归通过。 [快照冲突验收](audits/laravel-rust-v030-delta.md#mariadb-模型创查的快照冲突)

2026-12-13，托管查询的驱动错误已提供结构化诊断。四种数据库的原生和 SQLx 定向验收及 SQLite 真实 HTTP 均通过。 [驱动错误验收](audits/laravel-rust-v030-delta.md#托管查询执行失败的诊断)

2026-12-13，托管 `insert_returning_id` 已统一 SQLite 和 PostgreSQL 的单列整数 `RETURNING` 语义，四种数据库的原生与 SQLx 事务均已通过。 [返回插入 ID 验收](audits/laravel-rust-v030-delta.md#托管查询返回插入-id)

2026-12-13，托管查询日志已统一参数类型和显式可见值，SQLite、PostgreSQL、MySQL 和 MariaDB 的原生及 SQLx 路径均通过事务验收。查询执行错误的诊断继续核对。 [查询日志验收](audits/laravel-rust-v030-delta.md#托管查询日志的参数诊断)

2026-12-13，托管查询已支持 `usize` 并统一无符号参数范围。SQLite、PostgreSQL、MySQL 和 MariaDB 的原生及 SQLx 路径均已实测。 [无符号参数验收](audits/laravel-rust-v030-delta.md#托管查询的无符号整数参数)

2026-12-13，托管查询和 SQL 模板已接入框架原生日期时间参数。SQLite、Docker PostgreSQL、MySQL 和 MariaDB 的原生与 SQLx 写入和读回均已验收。 [时间参数验收](audits/laravel-rust-v030-delta.md#框架日期时间参数)

2026-12-13，安装器在路由装配前检查网页用户套件和通行密钥预设的空 API 前缀。进程环境与显式环境文件均已通过 Artisan 回归。 [安装器验收](audits/laravel-rust-v030-delta.md#安装器的-api-前缀预检)

2026-12-13，根骨架及安装器已使用 `DATABASE_URL`，同时接入类型化默认连接设置。SQLite、Docker PostgreSQL、MySQL 和 MariaDB 已通过独立 Artisan 迁移、无效连接预检和真实 HTTP 数据库会话。安装器仍有一项空 API 前缀的报错顺序回归。 [骨架数据库验收](audits/laravel-rust-v030-delta.md#骨架数据库连接环境)

2026-12-13，类型化数据库配置已支持托管环境的 URL 凭据编码，并通过三种 Docker 数据库的原生和 SQLx HTTP 认证回归。根应用骨架接入与实际云平台发布验收继续跟踪。 [托管数据库 URL 验收](audits/laravel-rust-v030-delta.md#托管数据库-url-凭据)

2026-12-13，MySQL 和 MariaDB 的查询构造器与模型保存已对齐生成主键表示，原生与 SQLx 的完整模型回归均已通过。下一段核对托管数据库 URL、应用骨架入口和驱动专用绑定。 [生成主键验收](audits/laravel-rust-v030-delta.md#mysql-与-mariadb-的生成主键)

2026-12-13，Eloquent 日期转换已按连接精度截断小数秒，SQLite HTTP 验证了未绑定连接的模型、批量插入及脏值比较，Docker MySQL 和 MariaDB 定向覆盖原生及 SQLx 驱动。MySQL 原生完整模型回归另有生成主键表示差异，待核对模型公开契约。 [日期转换验收](audits/laravel-rust-v030-delta.md#eloquent-日期转换的连接精度)

2026-12-13，连接时间精度已通过 SQLite 和 Docker PostgreSQL、MySQL、MariaDB 的原生及 SQLx 验收。已验证框架查询截断、Schema 列精度优先级及 Eloquent 自动时间戳。继续处理特定驱动的泛型绑定、普通日期 cast、云服务 URL 和应用骨架入口。 [连接时间精度验收](audits/laravel-rust-v030-delta.md#数据库连接时间精度)

2026-12-13，类型化读写端点及其环境变量已通过 SQLite HTTP／Artisan 和 Docker PostgreSQL、MySQL、MariaDB 验收。已实测候选连接切换、读库不可用时返回错误，以及 PostgreSQL 快照的写库凭据。继续实现连接时间精度、云服务 URL 规范化及骨架接入。 [读写端点验收](audits/laravel-rust-v030-delta.md#类型化数据库读写端点)

2026-12-13，类型化 `Database` 配置段已通过真实 HTTP 和 Artisan 验收，环境变量可覆盖默认连接的 URL、连接池上限和写后读策略。继续对齐读写端点、时间精度及相关环境变量。 [数据库配置段验收](audits/laravel-rust-v030-delta.md#类型化数据库配置段)

2026-12-13，类型化连接的亚秒级连接池时长与可信 SQL 初始化已通过 SQLite、Docker PostgreSQL、MySQL 和 MariaDB 的原生及 SQLx 验收。MySQL 和 MariaDB 的原生连接按配置顺序执行初始化。继续处理统一配置段、读写端点和时间精度。 [连接池配置验收](audits/laravel-rust-v030-delta.md#类型化连接池时长与会话初始化)

2026-12-13，MySQL 和 MariaDB 类型化连接已通过 Docker 中的双向 TLS、字符集、预备语句缓存、Artisan 建库和快照恢复验收。两个引擎也已验证关闭 TLS 时的回退、拒绝和显式 Unix 套接字。继续核对统一连接配置及其实际消费者。 [MySQL 和 MariaDB 配置验收](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-类型化连接选项)

2026-12-13，Docker PostgreSQL 18.7 已实测原生和 SQLx 的双向 TLS、启动参数、拒绝路径及显式 Unix 套接字。Artisan 通过客户端证书导出和恢复 SQL 快照、恢复自定义归档，并在缺少客户端证书时拒绝导出。下一批核对 MySQL 和 MariaDB 的类型化选项。 [PostgreSQL 配置验收](audits/laravel-rust-v030-delta.md#postgresql-类型化连接选项)

2026-12-13，SQLite 可通过 `ConnectionConfig::sqlite(SqliteOptions)` 配置应用连接。WSL2 已实测文件创建、只读限制、连接参数和默认及兼容驱动的真实 HTTP 与 Artisan。继续处理 PostgreSQL、MySQL、MariaDB 类型化选项及通用连接配置。 [类型化配置验收](audits/laravel-rust-v030-delta.md#sqlite-类型化连接选项)

2026-12-13，数据库门面以 `Db::default_connection()` 和 `Db::connection(Some(name))` 返回统一连接。旧类型化门面与 `database::sqlx` 重导出已移除，显式 SQLx 兼容调用从独立依赖导入。三库已复验托管入口、兼容租约和 JSON 绑定错误。继续核对仍暴露驱动类型的连接选项和错误。 [门面验收](audits/laravel-rust-v030-delta.md#统一数据库连接门面)

2026-12-13，MySQL 和 MariaDB 的 TCP 连接默认使用 `mysql_async`。默认连接、SQLx 显式选择、Artisan 缺库创建和 MySQL 托管测试库已通过实际验收。原生查询的二进制绑定和 DECIMAL 返回值已通过回归。后续继续核对统一数据库公开入口及 REL-V01。 [默认驱动验收](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-默认原生驱动)

2026-12-13，MySQL 和 MariaDB 的原生 TCP 连接支持 `verify_ca`。已通过可信与不可信 CA、主机名验证、查询事务和实际 Artisan 建库验收。继续核对 Unix 套接字的 TLS 契约及默认驱动。 [证书验收](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-原生证书验证)

2026-12-13，MySQL `TestApp` 管理 URL 可显式启用原生驱动，已验收实际 Artisan 与进程终止后的安全回收。继续核对 TLS 兼容选项和默认驱动。 [管理 URL 验收](audits/laravel-rust-v030-delta.md#mysql-testapp-管理-url)

2026-12-13，托管 MySQL 测试库的管理路径支持原生创建、认领和回收。原生与 SQLx 各通过五项实际测试槽回归。继续核对直接管理 URL、TLS 兼容选项和默认驱动。 [管理连接验收](audits/laravel-rust-v030-delta.md#mysql-托管测试库管理连接)

2026-12-13，托管 MySQL 测试库的原生应用连接通过真实 HTTP、并发隔离、所有权变化、进程终止与回收验收。继续核对测试库管理连接、TLS 兼容选项和默认驱动。 [原生测试槽验收](audits/laravel-rust-v030-delta.md#mysql-原生测试槽连接)

2026-12-13，MySQL 和 MariaDB 的 TCP 原生池已通过框架查询、保存点、游标、驱动混用和实际 Artisan 定向验收。连接需显式启用。继续处理托管测试库、TLS 兼容选项和默认驱动切换。 [原生连接池验收](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-原生连接池)

2026-12-13，MySQL 和 MariaDB 的 Artisan 缺库创建已接入原生维护连接。强制 TLS、建库授权、拒绝及迁移账本已在两种数据库实测。连接池、一般查询和事务继续推进。 [缺库创建验收](audits/laravel-rust-v030-delta.md#mysql-和-mariadb-缺库创建)

2026-12-12，SQLite 默认使用原生驱动，实际 HTTP、Artisan、数据库迁移和显式 SQLx 兼容入口通过验收。原生查询与诊断 SQL 对混合占位符使用同一位置参数规则。继续 MySQL／MariaDB 原生驱动和数据库公开接口迁移。 [默认驱动验收](audits/laravel-rust-v030-delta.md#sqlite-默认原生驱动)

2026-12-12，原生 SQLite 提前释放游标或放弃事务后可继续使用内存数据库。原生与 SQLx 各通过 15 项连接池、测试槽和数据库刷新回归。 [取消与回收验收](audits/laravel-rust-v030-delta.md#sqlite-游标取消与事务回收)

2026-12-12，SQLite 原生和 SQLx 均通过测试槽回收、进程终止回滚、HTTP／Artisan 播种和连接池生命周期验收。默认驱动切换继续推进。 [测试槽和连接池验收](audits/laravel-rust-v030-delta.md#sqlite-测试槽与连接池生命周期)

2026-12-12，SQLite 原生连接已接入生产配置并通过真实 HTTP、独立 Artisan、并发任务账本和 Schema 快照验收。 [原生连接验收](audits/laravel-rust-v030-delta.md#sqlite-原生连接)

2026-12-12，SQLite 的两条 Rust 封装已在同一个底层库上通过共享数据库文件及实际 Artisan 回归。WAL 初始化的并发重连修复通过 20 次定向验证。 [SQLite 验收](audits/laravel-rust-v030-delta.md#sqlite-共用底层库及-wal-初始化)

2026-12-12，PostgreSQL 已默认使用原生驱动。真实 HTTP、Artisan 与 PgBouncer 验证跨批游标、交错读写及事务池无名语句。SQLx 专用调用可使用显式配置的具名连接。数据库公开接口迁移和其他驱动继续推进。 [默认驱动验收](audits/laravel-rust-v030-delta.md#postgresql-默认原生驱动)

2026-12-12，PostgreSQL 原生与 SQLx 连接均已通过 Artisan 建库、快照导出、账本恢复及业务行排除验收，原生直连端点和归档恢复也已实测。 [迁移建库和快照验收](audits/laravel-rust-v030-delta.md#postgresql-原生迁移建库和快照)

2026-12-12，PostgreSQL 测试库的创建、身份核验、槽位咨询锁和回收已切换到原生管理连接，通过真实 PostgreSQL 验收。 [测试库管理验收](audits/laravel-rust-v030-delta.md#postgresql-原生测试库管理)

2026-12-12，原生 PostgreSQL 固定测试事务通过 HTTP、普通和类型化游标、测试库所有权及槽位回收验收。 [固定测试事务验收](audits/laravel-rust-v030-delta.md#postgresql-原生固定测试事务)

2026-12-12，PostgreSQL 预备语句配置优先级通过真实数据库、Artisan、PgBouncer 事务池和三语文档验收。 [配置验收](audits/laravel-rust-v030-delta.md#postgresql-预备语句配置优先级)

2026-12-12，Sightengine 本地回调在当前框架源码上完成三库复验。验签、凭据轮换、独立 Worker、提前通知和原任务查单通过。真实供应商回调继续归 CM-04。 [内容审核回调复验](audits/laravel-rust-v030-delta.md#内容审核回调消费者复验)

2026-12-12，软删除模型批量清理已恢复，逐实例和批量入口通过三库 Artisan 验收。完整 Webhook 路由套件已通过三库验收。 [模型批量清理验收](audits/laravel-rust-v030-delta.md#软删除模型批量清理) · [完整路由验收](audits/laravel-rust-v030-delta.md#webhook-路由和附件验收夹具)

2026-12-12，Webhook 客户端九份迁移已使用 `&mut Transaction`。三库 Artisan、独立迁移入口、资源发布重编、接收 HTTP 和 Worker 及三语文档均通过。 [客户端事务迁移验收](audits/laravel-rust-v030-delta.md#webhook-客户端的-transaction-迁移)

2026-12-12，PostgreSQL 原生预备语句缓存可按连接显式启用。真实 PostgreSQL、独立 Artisan、三库回归及三语文档验收通过。 [原生缓存验收](audits/laravel-rust-v030-delta.md#postgresql-原生预备语句缓存)

2026-12-12，PostgreSQL 预备语句释放后的恢复已通过真实数据库验证。事务外在原连接重新预备，事务内保留 `26000`，显式回滚后恢复查询。 [预备语句验收](audits/laravel-rust-v030-delta.md#postgresql-预备语句释放后的恢复)

2026-12-12，Webhook 服务端及内容审核共 17 份迁移使用 `Transaction`，通过三库 Artisan、回滚保护、资源发布重编、Webhook HTTP 和 Worker、feature 组合与三语文档验收。 [扩展事务迁移验收](audits/laravel-rust-v030-delta.md#webhook-服务端和内容审核的-transaction-迁移)

2026-12-12，Artisan 迁移与通知表生成器已改用 `&mut Transaction`。旧自定义模板编译通过，独立 SQLite 应用实测发布模板、重编、预演、执行及通知表回滚。 [迁移生成验收](audits/laravel-rust-v030-delta.md#生成-transaction-迁移)

2026-12-12，根用户迁移已使用 `&mut Transaction`，通过三库 Artisan、SQLite／PostgreSQL 账本故障回滚及三语文档验收。下一批接续生成器与扩展迁移入口。 [事务迁移验收](audits/laravel-rust-v030-delta.md#迁移的-transaction-回调)

2026-12-12，`&Connection` 非事务迁移入口已通过三库 Artisan 的预演、失败重试与回滚，PostgreSQL 并发索引与 SQLite 读写分离已实测。接续事务迁移的 `Transaction` 回调、骨架和扩展入口。 [迁移验收](audits/laravel-rust-v030-delta.md#迁移的-connection-入口)

2026-12-12，各检出使用独立的 Cargo 构建目录。验收守卫统一中间与最终产物路径，已通过 Windows Cargo 1.100.0、WSL2 Cargo 1.95.0 及三语安装文档验证。 [构建目录验收](audits/laravel-rust-v030-delta.md#分检出的-cargo-构建目录)

2026-12-12，三语升级指南已按 Laravel Rust v0.3.0 放在安装章节之后。应用骨架提供源码升级技能，文档定位通过 Windows 与 WSL2，源码 Artisan 列表与三语站点通过定向验收。 [升级指南验收](audits/laravel-rust-v030-delta.md#三语升级指南和骨架技能)

2026-12-12，PostgreSQL 迁移新增列后，事务外的缓存查询在首次调用中自动重新预备。已通过双连接、固定测试事务、三库回归及三语文档验收。 [缓存查询验收](audits/laravel-rust-v030-delta.md#postgresql-迁移后的缓存查询)

2026-12-11，直接子关系、连接表存在投影及按单键和多键的独立聚合加载已通过三库查询、HTTP、独立 Artisan 和三语文档验收。 [关系聚合验收](audits/laravel-rust-v030-delta.md#连接表存在投影和独立加载)

2026-12-11，CORS 来源匹配、带凭据的暴露头，以及空正文 `200` 预检与允许头规则通过框架、应用骨架的真实 TCP 和三语文档验收。 [CORS 验收](audits/laravel-rust-v030-delta.md#cors-预检响应)

2026-12-11，Streamed 和 SSE 共用通道并继承响应的 tracing span。已通过异步让出后的响应读取、TCP 断开、关停和三语文档验收。 [流式通道验收](audits/laravel-rust-v030-delta.md#流式通道及追踪上下文)

2026-12-11，Inertia 本地 DevTools 通过回环 HTTP、三语文档和官方 Chrome 扩展面板验收。面板展示首访及局部刷新属性和具名路由，导出保留父批次和访问 ID。 [DevTools 验收](audits/laravel-rust-v030-delta.md#inertia-本地-devtools)

2026-12-11，PostgreSQL 上下文字符串及类型化参数共用查询，CIDR、精确 NUMERIC、UUID、INET 和二进制整数通过直连和 PgBouncer 事务池验收。 [参数绑定验收](audits/laravel-rust-v030-delta.md#postgresql-混合格式参数)

2026-12-11，原生字符串的缩写单复数与重复空格换行已通过应用 HTTP、19 项字符串回归和三语文档验收。 [原生字符串验收](audits/laravel-rust-v030-delta.md#原生字符串的缩写与换行)

2026-12-11，派生 `Queueable` 的模型从来源连接恢复，三库独立 Artisan Worker 已验证同号主键、列表缺失和事件监听器。类型化队列回归与三语文档通过。 [队列模型验收](audits/laravel-rust-v030-delta.md#队列模型的来源连接)

2026-12-11，PostgreSQL 混合文本搜索的全文分支通过实际执行计划核实使用 GIN 索引，实际 HTTP 验证筛选、去重、排序和分页。三库搜索回归与三语文档通过。 [混合文本搜索验收](audits/laravel-rust-v030-delta.md#postgresql-混合文本搜索)

2026-12-11，`search:import` 以主键升序推进游标，模型自定义排序下在 SQLite、PostgreSQL 和 MySQL 均导入全部符合条件的记录。Artisan、Worker 回归和三语文档已验收。 [搜索导入验收](audits/laravel-rust-v030-delta.md#搜索导入的主键分页)

2026-12-11，JSON 数字键列表与解码期间的排序复用已完成 WSL2 定向验收。29 项测试覆盖原始错误键、精确数字、密码脱敏和自定义 Serde。三语文档通过构建和 6 个页面检查。端到端性能测量继续跟踪。 [JSON 数字键列表验收](audits/laravel-rust-v030-delta.md#json-数字键列表与排序复用)

2026-12-11，类型化表单、查询和 multipart 支持不连续的数字列表键，按数值排序并使用原始键报告异常。21 项请求回归和三语文档验收通过。下一批处理 JSON 数字键列表和请求内排序复用。 [数字键列表验收](audits/laravel-rust-v030-delta.md#表单和查询中的数字键列表)

2026-12-11，类型化 JSON 密码追踪已复用父路径，19 项请求与验证回归通过。数字键对象作为列表和端到端性能测量继续跟踪。 [类型化请求解码验收](audits/laravel-rust-v030-delta.md#类型化请求的密码路径复用)

2026-12-11，依赖错误位置已通过 Windows 原生路径测试和实际应用 HTTP 诊断回归。 [依赖错误位置验收](audits/laravel-rust-v030-delta.md#依赖错误位置)

2026-12-11，SES v2 发件人显示名已通过实际 AWS SDK、独立 Artisan 和回环服务验收。AWS 托管投递随发布复验。 [SES v2 发件人验收](audits/laravel-rust-v030-delta.md#ses-v2-发件人显示名)

2026-12-11，URL 校验拒绝域名空标签并接受单个末尾根点，已通过实际 HTTP、经典规则和字符串助手验收。 [URL 域名验收](audits/laravel-rust-v030-delta.md#url-域名空标签)

2026-12-11，三语安装指南的本地 PostgreSQL 18 流程已用 Docker Compose、实际应用的 Artisan 迁移和 HTTP 健康检查验收。 [本地 PostgreSQL 安装验收](audits/laravel-rust-v030-delta.md#本地-postgresql-安装)

2026-12-11，Eloquent 的 Meilisearch 空值和非空值筛选已在真实 1.15.2 服务通过模型 HTTP 回归，Artisan、Worker 和三语文档随同验证。 [Meilisearch 空值筛选验收](audits/laravel-rust-v030-delta.md#meilisearch-空值筛选)

2026-12-11，Cookie 依赖已升级至 0.18.3，真实 HTTP、CSRF 和测试客户端共 15 项定向回归通过。 [Cookie 依赖验收](audits/laravel-rust-v030-delta.md#cookie-依赖更新)

2026-12-11，声明式模型按名读取默认列，在线添加列后的模型读取及显式投影已通过 SQLite、PostgreSQL 和 MySQL，并经实际 HTTP 与独立 Artisan 复验。 [声明式模型投影验收](audits/laravel-rust-v030-delta.md#声明式模型的默认投影)

2026-12-11，Faker 的 `between`、`past` 和 `future` 已通过真实 HTTP 验收，覆盖带小数秒的应用时钟和亚秒区间。SQLite 与 MySQL 模型工厂回归通过。 [Faker 时间区间验收](audits/laravel-rust-v030-delta.md#faker-时间区间)

2026-12-11，Eloquent 多选一关系的分组选行通过 SQLite、PostgreSQL 和 MySQL 定向验收，覆盖直接、多态、穿透以及 PostgreSQL 原生 UUID 的实际模型读取。 [关系分组选行验收](audits/laravel-rust-v030-delta.md#关系分组选行)

2026-12-11，带锁聚合的查询构建器已通过 SQLite、PostgreSQL 和 MySQL 验收。独立事务确认 PostgreSQL 与 MySQL 的排他和共享行锁。 [聚合行锁验收](audits/laravel-rust-v030-delta.md#聚合查询的行锁)

2026-12-11，PostgreSQL 新建的 ULID、外键及多态列通过类型目录与索引执行计划验收，MySQL、SQLite 和三语文档定向回归通过。 [ULID 列验收](audits/laravel-rust-v030-delta.md#postgresql-ulid-列与索引)

2026-12-11，骨架 `npm run dev` 已接入 HTTP、Worker 和 Vite。WSL2 实测 Rust 迁移和 SQL Schema 变更触发 HTTP 与 Worker 重启，Artisan 默认 Vite 命令已验证优先选择独立脚本。 [开发进程验收](audits/laravel-rust-v030-delta.md#开发进程与迁移监听)

2026-12-11，Beanstalkd 1.13 和故障转移连接已通过独立 Artisan Worker 关停竞态，自定义驱动已通过应用 Worker 就绪与挂起的分支验收。下一项追踪表中仍待核对的上游差异。 [Beanstalkd、故障转移和自定义驱动验收](audits/laravel-rust-v030-delta.md#worker-关停时的-beanstalkd故障转移和自定义领取)

2026-12-11，SQS 和 Cloud Agent 的关停交接已用实际 AWS SDK、Unix Socket 和独立 Artisan Worker 在本地验收，完整 Cloud 套件及 SQLite、Redis 关停复验通过。接续自定义、Beanstalkd 及组合驱动。真实 AWS 与托管 Agent 归发布复验。 [SQS 和 Cloud Agent 验收](audits/laravel-rust-v030-delta.md#worker-关停时的-sqs-与-cloud-agent-领取)

2026-12-11，Redis Worker 关停时的已领取任务交接与阻塞通知恢复通过实际 Artisan 和 Docker Redis 验收。Redis、SQLite 综合回归及三库的关停复验通过。接续 SQS、Cloud Agent 及其他驱动。 [Redis Worker 验收](audits/laravel-rust-v030-delta.md#worker-关停时的-redis-领取)

2026-12-11，已通过独立 SQLite、PostgreSQL 和 MySQL Artisan Worker 验证关停时完成已开始的数据库领取并执行任务。其他队列驱动的对应时序继续核对。 [Worker 关停验收](audits/laravel-rust-v030-delta.md#worker-关停时的数据库领取)

2026-12-11，出站 HTTP URL 脱敏已通过事件、Fake 请求记录和 Slack 通知的回环网络验收。 [URL 脱敏验收](audits/laravel-rust-v030-delta.md#出站-http-url-脱敏)

2026-12-11，HTTP 访问日志的耗时格式已通过 TCP 和 Artisan 验收。URL 校验的查询方括号已通过经典规则、声明式输入、字符串助手及真实 JSON 和表单请求验收。 [耗时验收](audits/laravel-rust-v030-delta.md#耗时单位舍入) [URL 校验验收](audits/laravel-rust-v030-delta.md#url-校验的查询方括号)

2026-12-11，内建 HTML 调试错误页已用真实 HTTP 验证请求级 CSP nonce 的继承、属性转义和隔离。HTTP 访问日志已通过 TCP 和应用日志渠道验收，覆盖完整文件、范围及分块响应、无正文、客户端提前断开和服务端正文失败。维护预渲染补验覆盖启动失败、内核接管时只写一条记录，以及维护绕过路径脱敏。 [CSP 验收](audits/laravel-rust-v030-delta.md#内建错误页-csp-nonce) [访问日志验收](audits/laravel-rust-v030-delta.md#响应传输访问日志)

已固定 Laravel Rust v0.3.0 及发布后修复追踪点。CSRF 403、默认后备路由、API JSON 404／405、正文读取超时、会话 ID 轮换、同源回跳和密码重置邮箱查找已通过 WSL2 定向验收。Webhook 回调绝对地址已通过实际接收、持久化和 Artisan Worker 复验。按 HTTP 方法匹配路径已通过 WSL2 定向验收。JSON 输入中间件已通过 WSL2 定向验收。可信代理通配配置已通过 WSL2 定向验收。HTTP 连接空闲超时已通过 WSL2 定向验收。根应用模块级迁移声明已通过三库 Artisan 及增量编译验收。Webhook 服务端和内容审核的模块级迁移已通过三库 Artisan、源码发布及重新编译覆盖验收。数据库默认读写路由和模型创查已通过 WSL2 定向验收，提交 `41ba0be05` 已推送至 `origin/master`。分页链接和模型别名游标已通过三库定向验收，提交 `1f4ec6630` 已推送至 `origin/master`。统一 `Query`、`QueryResult` 和 `ResultSet` 已通过三库定向验收，提交 `248cd6bfb` 已推送至 `origin/master`。统一数据库行已通过三库定向验收，提交 `00e65f572` 已推送至 `origin/master`。SQLite 连接配置已通过 WSL2 定向验收，提交 `6de0d8fb1` 已推送至 `origin/master`。PostgreSQL 迁移清理已通过真实 Artisan 定向验收，提交 `f8fe37aea` 已推送至 `origin/master`。SQLite 定点小数读取已通过三库定向验收，提交 `8a95d48ba` 已推送至 `origin/master`。PostgreSQL 原生枚举已通过实际查询、独立 Artisan 及三库回归，托管 SQL 的普通字符串和原生域待驱动迁移复核。PostgreSQL 无名预备语句已通过真实 PgBouncer、TLS、查询构建器和独立 Artisan 验收。数据库队列的复合索引与 PostgreSQL 单语句领取已通过三库 HTTP、迁移及独立 Artisan 验收。接续原生连接契约和驱动迁移。MiniJinja 路由链接的历史证据见 LR-02，新版处理器索引已验，引擎公开配置继续核对。 [逐提交账本](audits/laravel-rust-v030-delta.md) · [密码重置邮箱查找](audits/laravel-rust-v030-delta.md#密码重置邮箱查找)

Windows／WSL 的本地验收可复用 Docker PostgreSQL 18、MySQL 8.4 和 Redis 8，分别经回环端口 15432、13306、16379 暴露。已从容器执行两条 `SELECT 1` 和 Redis `PING`，并从 WSL 连接三个端口。实例使用临时文件系统。该证据对应本地验收环境。

2026-12-11，类型化链内批次的路由继承、独立覆盖及 `QueueFake` 嵌套视图已通过三库 Artisan Worker 验收。`workflow:cancel` 的筛选数量上限、取消后的在途步骤及工作流提前唤醒也已通过三库 Artisan 及 Worker 验收。Redis 延迟取整与取消领取恢复已通过 Docker Redis 8 验收。SQS 多段延迟已通过普通 Worker、Unix Socket Agent 和 ElasticMQ 本地验收。MiniJinja 模板路由处理器索引已通过启用和关闭 feature 的实际 HTTP 与 Artisan 验收。JSON 键预算已通过真实 HTTP 验收。验证路径缓冲区复用及路径字节上限已通过真实 HTTP 和路径边界验收。验证错误字段数与 UTF-8 字节上限已通过 HTTP 和类型化解码验收。声明式序列诊断已通过真实 HTTP 的读取次数与错误路径验收。Serde 重读预算及两类调用需求已通过真实 HTTP 验收。JSON 序列跳读与访问器回退已通过真实 HTTP 验收。字符串转换沿用 JSON 键预算的路由策略，已通过真实 HTTP 验收。multipart 流式边界已通过实际分块上传和预读验收。原生日期格式的小数秒尾零已通过 HTTP 与独立验证器验收。验证 DTO 与数据库 JSON 派生组合已通过真实 HTTP、SQLite 写读及三库绑定回归。重复键下的精确 JSON 数值已通过实际 HTTP 验收。原始 JSON 数字公开类型已通过 JSON 提取器和缓冲请求验收。类型化数据库 JSON 精确数字绑定及读回已通过三库和 PostgreSQL Artisan 验收。MiniJinja 视图数据中的整数、小数和路由参数已通过启用与关闭 feature 的 HTTP 验收。请求输入树的精确 JSON 数值已通过真实 HTTP、请求更新和序列化验收。自定义规则的精确数字已通过真实 HTTP、字段别名和提交快照验收。声明式 DTO 的 InputNumber 已通过解析、类型化验证和错误聚合验收。自定义 Serde 解码的精确数字已通过 HTTP 预验证和恢复诊断。百分号编码路径匹配和重定向片段已通过实际 HTTP、CORS 和 CSRF 验收。服务端接收连接的 TCP_NODELAY 已通过实际套接字、维护预渲染和关停验收。请求正文的分块缓冲已通过所有者释放、multipart 预读重放和真实 TCP 上传验收。数据库连接遭拒时的快速失败及满池等待已通过 Docker 数据库和真实 TCP 验收。声明式模型更新失败后的实例状态已通过三库实际 HTTP 定向验收。多对多关系游标分页已修复，类型化 Eloquent 和分页两套回归通过。SQLite 重建含 SQL 注释的表定义已通过 Schema Builder 和 27 项 SQLite 回归。限制行范围的查询拒绝 truncate 已通过三库实测。Decimal 的普通十进制输出与零值小数位已通过真实 HTTP 和三库验收。PostgreSQL 类型化 NULL 和 Decimal 已通过参数类型及缓存复用实测。固定测试事务的查询与游标已通过失效计划恢复验收。PostgreSQL 多义绑定与 MariaDB 空向量已通过定向验收。PostgreSQL UUID 和 INET 字符串已通过 SQLx 与原生连接查询及事务游标验收。模拟预备模式的自动编码继续核对。字符串列类型已通过 PostgreSQL SQLx、无缓存原生连接和派生字段验收。 MySQL 和 MariaDB 的 JSON 路径空值已通过投影及筛选验收。 数据库空闲连接探活、获取期限及故障恢复已通过 MySQL、MariaDB 和 PostgreSQL 实测。 空闲回收和最大寿命已通过数据库回归，握手后的会话初始化超时已通过 PostgreSQL、MySQL 和 MariaDB 实测。物理挂起留待平台复核。 流式响应和 SSE 的通道取消已通过真实 HTTP 断开、正文丢弃、通道饱和、服务关停和强制截止验收。 [流式响应验收](audits/laravel-rust-v030-delta.md#流式响应通道取消) [初始化期限验收](audits/laravel-rust-v030-delta.md#会话初始化期限) [连接池寿命验收](audits/laravel-rust-v030-delta.md#连接池寿命设置) [连接池验收](audits/laravel-rust-v030-delta.md#空闲连接探活和获取超时) [JSON 路径空值验收](audits/laravel-rust-v030-delta.md#mysql-与-mariadb-的-json-路径空值) [字符串列验收](audits/laravel-rust-v030-delta.md#postgresql-字符串列解码) [UUID 和 INET 验收](audits/laravel-rust-v030-delta.md#postgresql-uuid-和-inet-字符串绑定) [批次验收](audits/laravel-rust-v030-delta.md#类型化链内批次路由) · [取消筛选验收](audits/laravel-rust-v030-delta.md#工作流批量取消的筛选上限) · [在途步骤验收](audits/laravel-rust-v030-delta.md#工作流取消后的在途步骤) · [提前唤醒验收](audits/laravel-rust-v030-delta.md#工作流提前唤醒重新入队) · [Redis 验收](audits/laravel-rust-v030-delta.md#redis-延迟取整) · [SQS 验收](audits/laravel-rust-v030-delta.md#sqs-多段延迟) · [JSON 键预算验收](audits/laravel-rust-v030-delta.md#json-键预算) · [验证路径验收](audits/laravel-rust-v030-delta.md#验证路径遍历) · [错误报告验收](audits/laravel-rust-v030-delta.md#验证错误报告上限) · [序列诊断验收](audits/laravel-rust-v030-delta.md#声明式序列诊断) · [重读预算验收](audits/laravel-rust-v030-delta.md#类型化解码重读预算) · [Serde 序列验收](audits/laravel-rust-v030-delta.md#serde-序列跳读与回退) · [转换路径验收](audits/laravel-rust-v030-delta.md#json-转换路径和路由预算) · [multipart 验收](audits/laravel-rust-v030-delta.md#multipart-流式边界) · [小数秒格式验收](audits/laravel-rust-v030-delta.md#小数秒格式验证) · [DTO JSON 验收](audits/laravel-rust-v030-delta.md#验证-dto-与数据库-json-派生) · [重复键验收](audits/laravel-rust-v030-delta.md#重复键下的精确-json-数值) · [原始数字验收](audits/laravel-rust-v030-delta.md#原始-json-数字输入) · [数据库 JSON 数值验收](audits/laravel-rust-v030-delta.md#类型化数据库-json-数值) · [MiniJinja 数值验收](audits/laravel-rust-v030-delta.md#minijinja-视图数据数值) · [请求输入树验收](audits/laravel-rust-v030-delta.md#请求输入树的-json-数值) · [自定义规则数值验收](audits/laravel-rust-v030-delta.md#自定义规则的精确数字) · [声明式 DTO 数字验收](audits/laravel-rust-v030-delta.md#声明式-dto-的精确数字) · [自定义 Serde 数字验收](audits/laravel-rust-v030-delta.md#自定义-serde-解码的精确数字) · [路径和片段编码验收](audits/laravel-rust-v030-delta.md#路径和片段的百分号编码) · [TCP_NODELAY 验收](audits/laravel-rust-v030-delta.md#http-接收连接的-tcp_nodelay) · [请求正文分块缓冲验收](audits/laravel-rust-v030-delta.md#请求正文分块缓冲) · [数据库连接拒绝验收](audits/laravel-rust-v030-delta.md#数据库连接遭拒时的快速失败) · [模型更新失败验收](audits/laravel-rust-v030-delta.md#声明式模型更新失败后的实例状态) · [多对多关系游标分页验收](audits/laravel-rust-v030-delta.md#多对多关系游标分页) · [SQLite 表重建验收](audits/laravel-rust-v030-delta.md#sqlite-重建含-sql-注释的表) · [truncate 验收](audits/laravel-rust-v030-delta.md#限制行范围的查询拒绝-truncate) · [Decimal 验收](audits/laravel-rust-v030-delta.md#decimal-的十进制文本与零值小数位) · [PostgreSQL 参数类型验收](audits/laravel-rust-v030-delta.md#postgresql-类型化参数与语句缓存) · [PostgreSQL 失效计划验收](audits/laravel-rust-v030-delta.md#postgresql-固定测试事务的失效计划)

已盘点模块级迁移声明、SQLx 公开接口、Schema 及扩展 Provider 的消费者。迁移原生连接及替换驱动仍待执行。 [数据库接口迁移影响](audits/laravel-rust-v030-delta.md#数据库接口迁移影响)

可选广播安装器的 `example-channel`、Channels 私有和在线频道无参、Params、Inject、Section、Request、Json、Session、Authenticated、Auth、Query、Bound、EmailVerification、Inertia、自定义请求部件与正文抽取、16 参数组合及 Result 返回已通过真实 HTTP、Artisan 与 Reverb 消费者验收，via 连接选择、频道类型隔离、注册模式校验及 Channels 直接注册自定义 HTTP 授权路由、默认类型化 POST 与 CSRF、授权响应缓存控制已通过回归。 [骨架验收](audits/00-02/lr-01-macos-skeleton.md)

Inertia 中间件的只读 Request、原生 Html 根视图及可信正文和头部已通过 HTTP 消费者和三语验收。默认 Web/API 中间件组的 append/prepend/remove/replace 和配置期 contains/names 已通过真实请求。 [根视图验收](audits/00-02/lr-02-http-testing.md#inertia-根-blade-请求作用域)

应用骨架已接入锁定的 React/Vite 入口与 Web Inertia 中间件。设置 `INERTIA_HOME=true` 并启用 `inertia` 可切换首页，缺省首页为 Blade。浏览器三语渲染、Web 404 与实际协议 JSON 已验，首页和错误页共享应用名称及会话状态。WSL2 已实测开发 SSR、CSS 热更新及生产 SSR 进程停止后的回退。平台交付继续核对。

### LR-01 骨架、容器与启动

P0、P1、P2 的 macOS 定向验收可复用。组合复验发现 Prelude 改动影响用户套件安装，修复 `adb706d4a` 后已重跑完整 `init:full` 首装与幂等流程。嵌入式 Schema 已完成三库 macOS Artisan 与 HTTP 验收，当前源码复验通过。后续继续按所属批次核对显式 Artisan 与上游直接命令、Tokio／dotenv 时序、现有作用域签名、跨子系统 Registrar 与编译期发现、完整 Prelude、频道范例和 Inertia。最终组合与关停排空进入 REL-V01。 [启动与组合验收](audits/00-02/lr-01-health-routing.md#组合复验与用户套件安装修复) · [容器验收](audits/00-02/lr-01-macos-container.md) · [默认骨架验收](audits/00-02/lr-01-macos-skeleton.md) · [嵌入 Schema 验收](audits/02-06/README.md#编译嵌入数据库-schema)

LR-01 Prelude 新增原生视图 data 宏及批量绑定，已通过 HTTP 和三语验收。ModelList、Job 导入已通过 SQLite 与同步任务消费者验收，任意 Serialize 的整组视图数据、data 宏混合输入及渲染期失败通过 HTTP，双参数视图函数已迁移并通过框架消费者验收。DatabaseRules 导入和类型化构造器已通过 HTTP 验收。Unique::ignore 单参数及数据库规则公开类型已通过 HTTP 验收。数据库验证 filter 接收 IntoCondition，已通过 HTTP。 [Prelude 验收](audits/00-02/lr-01-macos-skeleton.md#lr-01-prelude-原生视图数据) [验证验收](audits/00-02/lr-02-validation.md#类型化模型列的数据库规则)

### LR-02 HTTP、认证、验证与测试

应用路由表的 `RouteInfo` 提供活动方法数组、原始 URI 模板、处理器描述及按执行顺序排列的路由中间件类型。WSL2 上的默认和 Inertia／Sanctum 组合均已通过实际 TCP 与 Artisan 路由缓存复验。 [路由表验收](audits/00-02/lr-02-routing.md#应用表的中间件执行顺序)

`RouteTable::destination` 接受显式来源并返回来源和路径，域名模板生成小写主机名并继承协议和显式端口。域名链接的实际 TCP 回访、错误分类和三语浏览器验收已通过。 [路由目标验收](audits/00-02/lr-02-routing.md#按处理器解析路由表目标)

普通 HTML 视图可通过 `minijinja` feature 使用处理器路径后缀生成路由链接。公开引擎、默认装配、其余模板助手和最终平台组合继续核对。 [模板路由验收](audits/00-02/lr-02-routing.md#minijinja-处理器链接)

`Request::expects_json()` 识别实际匹配的 API 路由文件，并按 `X-Inertia` 和 Accept 处理 AJAX 回退。默认和 Inertia／Sanctum 组合已通过真实 TCP 与 API 异常验收，三语浏览器、认证页面发现和 Inertia 表单回归通过。 [JSON 协商验收](audits/00-02/lr-02-routing.md#路由文件归属与-json-协商)

`Params<T>`、`CurrentRoute` 和 `Request::route_as` 按域名、路径顺序保留同名参数。真实 TCP 已验证原生元组读取及既有路径值查找。 [同名参数验收](audits/00-02/lr-02-routing.md#域名与路径的同名参数)

HTTP 请求作用域统一采集正常和异常入口的元数据。请求门面、可信代理、任务取消和流式中间件复验通过。 [请求作用域验收](audits/00-02/lr-02-routing.md#http-请求作用域元数据)

`Request::current_route()` 提供借用的实际匹配，支持克隆快照和直接视图及重定向目标描述。 [当前路由验收](audits/00-02/lr-02-routing.md#当前路由的借用和目标描述)

成功加载的正文输入在原生往返后可复用，重复加载按当前限额核对。 [重复加载验收](audits/00-02/lr-02-routing.md#重复加载请求输入)

已读取正文保存普通字节或 multipart 的分类，原生 HTTP 往返沿用读取状态。 [正文验收](audits/00-02/lr-02-routing.md#已读取正文的类型)

请求实例已接入无参数的绝对验签，原生 HTTP 中间件提供路由级忽略项及类型化 403。原本显式选择签名模式的请求方法迁到 `try_has_valid_signature`。 [请求验签](audits/00-02/lr-02-routing.md#原生请求签名验证)

请求实例的 `cookie(name)` 按字面名称读取字符串，Web 路由可读取解密值。需要应用 Cookie 集合时使用 `cookie_input`。 [Cookie 验收](audits/00-02/lr-02-routing.md#原生请求-cookie)

请求实例的 `host()` 保留有效主机拼写并去掉端口。应用规范化及可失败读取使用 `get_host()`。 [主机验收](audits/00-02/lr-02-routing.md#原生请求主机)

请求实例的 `ip()` 返回 `IpAddr`，对端缺失时回退到 `0.0.0.0`。需要保留地址缺失的调用使用 `get_client_ip()`。 [客户端 IP 验收](audits/00-02/lr-02-routing.md#原生客户端-ip)

请求实例的 `header` 和 `bearer_token` 已按固定版提供原生读取。需保留 UTF-8 和编码错误处理的契约已接到 `try_header` 和 `try_bearer_token`。 [请求头验收](audits/00-02/lr-02-routing.md#原生请求头可信来源与预取)

原生 `Request::json<T>()` 已接入缓冲正文解码、FromInput、DTO 声明转换和密码字段登记。已实现 `Password` 的 72 字节限制、容器确认字段脱敏与自定义 Serde 字段的实际键登记。旧实例动态读取迁到 `json_field`。继续核对 Serde 独立中间值及平台验收。 [JSON 验收](audits/00-02/lr-02-validation.md#已缓冲正文的原生-json-读取)

原生 `uri`、`url` 和 `full_url` 使用原始请求目标，应用路由、规范化 URL 和 Webhook 来源使用对应入口。可信代理、嵌套 TCP 和签名消费者已复验。 [请求 URI 验收](audits/00-02/lr-02-routing.md#原始请求-uri-与完整-url)

原生请求路径保留 Axum 挂载前缀、斜杠和编码。旧应用路径调用迁至 `trimmed_path`，真实 TCP、门面和 Blade 消费者已复验。 [路径验收](audits/00-02/lr-02-routing.md#原生请求路径与应用路径)

路由级重定向已对齐默认 302、永久 301 和目标模板的注册期检查。实际 Artisan 路由缓存及重启后的 HTTP 消费者已验。 [重定向路由验收](audits/00-02/lr-02-routing.md#注册路由级重定向)

TestResponse 的 Cookie 删除断言使用响应接收时间，Cookie 回传使用当前测试时钟。已通过实际 HTTP、SQLite 会话认证及三语文档验收。 [Cookie 断言验收](audits/00-02/lr-02-http-testing.md#cookie-删除断言与回传时间)

TestResponse 的 `assert_view_has` 和 `assert_view_missing` 已使用视图自身的 JSON 快照，并通过 Blade 消费者和三语示例验收。 [视图断言验收](audits/00-02/lr-02-http-testing.md#视图字段相等与缺失的公开契约)

TestResponse 的会话值和闪存输入按原生 JSON 契约严格比较，显式空值与缺失可区分。兼容 PHP 的宽松断言使用 `*_php`。已通过真实 HTTP、固定 PHP 夹具和三语文档验收。 [断言验收](audits/00-02/lr-02-http-testing.md#会话值和旧输入的严格断言)

数据库、数组、文件和 Redis 会话已接入条件保存。WSL2 通过三个数据库的存储契约，以及加密数组、文件和 Redis 的真实 HTTP 验收。 [会话条件写入验收](audits/00-02/lr-02-http-testing.md#并发失效后的会话保存)

原生 multipart 表单按数据块写入临时文件并保留请求限额内的完整原文。上传 Builder、磁盘和门面共享存储行为。已通过真实 HTTP 和独立驱动验收路径规范化、直接入口错误传播、显式写入选项与 `throw` 策略。本机 SeaweedFS 4.53 已实测 S3 大文件读回和磁盘路径隔离。托管对象存储及最终平台组合归 REL-V01。 [multipart 分块验收](audits/00-02/lr-02-routing.md#multipart-分块解析与原始正文) · [上传暂存验收](audits/00-02/lr-02-routing.md#multipart-上传暂存) · [暂存读取与写入验收](audits/00-02/lr-02-routing.md#multipart-暂存文件读取与存储) · [上传存储 Builder 验收](audits/00-02/lr-02-routing.md#上传存储-builder) · [磁盘上传验收](audits/00-02/lr-02-routing.md#磁盘上传入口)

Axum 嵌套挂载时，Webhook 验签收到带挂载前缀的原始路径和查询串，并保留 HTTP 内核确定的来源。已通过真实 TCP 验收。 [原始请求目标验收](audits/00-02/lr-02-routing.md#axum-挂载前的原始请求目标)

缓冲及流式请求读取保留传输包装器的正文超限错误，并经已注册的 Webhook 接收路由复验。 [正文超限验收](audits/00-02/lr-02-routing.md#传输包装器正文超限)

声明式模型的直接参数提取、主键、`route_key`、单路由字段与嵌套关系绑定已通过 SQLite、MySQL 和 PostgreSQL 的实际 HTTP 验收。模型值和引用生成的普通及签名链接可按目标字段绑定回原记录，重定向与无效字段失败路径也已验收。 [声明式路由绑定验收](audits/00-02/lr-02-routing.md#声明式模型嵌套路由绑定) · [模型 URL 验收](audits/00-02/lr-02-routing.md#声明式模型生成-url)

控制器资源级模型作用域已通过三库 HTTP 和 SQLite／MySQL 的 Artisan 缓存启动验收。`resource!` 的模块动作发现、显式动作与直接处理器资源注册已通过 HTTP、Artisan 和三语示例。路由和资源的中间件元组、组、按类型排除、逐动作限额及 Tower `layer` 已通过 HTTP。全局 Tower 注册、文件范围和流式断连已实测。应用全局、Web 和 API 组的移除与替换已通过 HTTP 和 Artisan。Tower 顺序重试与取消已实现，并行下游调用的会话和请求作用域仍待对齐。 [资源作用域验收](audits/00-02/lr-02-routing.md#资源级模型绑定作用域) · [资源处理器验收](audits/00-02/lr-02-routing.md#资源处理器注册) · [中间件组合验收](audits/00-02/lr-02-routing.md#资源与路由的中间件组合) · [Tower 层验收](audits/00-02/lr-02-routing.md#tower-全局注册与响应兼容) · [应用与路由组编辑验收](audits/00-02/lr-02-routing.md#应用和路由组中间件编辑) · [Tower 重试与取消](audits/00-02/lr-02-routing.md#tower-下游重试与取消)

直接等待 `TestRequest` 失败时显示请求构造位置，克隆保留原位置。循环重定向报告末次响应状态。WSL2 基础、Inertia 导航回归及三语站点通过。 [测试请求诊断验收](audits/00-02/lr-02-http-testing.md#测试请求的失败位置)

响应断言失败时按顺序显示捕获的异常报告及其来源，并带上已渲染的错误和验证消息。基础、Inertia、MySQL／Redis Artisan Worker 及三语验收通过。 [报告诊断验收](audits/00-02/lr-02-http-testing.md#响应断言的报告与渲染诊断)

测试响应的 JSON、Head 等失败诊断已纳入原始流错误。原生测试请求保留部分正文的行为已复验，WSL2 基础、Inertia 组合及三语站点通过。 [响应流诊断验收](audits/00-02/lr-02-http-testing.md#响应流失败诊断)

`TestResponse::assert_authenticated_as` 已按固定 Rust 基线比较原生 `auth_id()` 的 JSON 值。旧认证 trait 对象通过 `assert_authenticated_as_legacy` 调用。基础、MySQL、PostgreSQL、Inertia／Sanctum 和三语站点已在 WSL2 验收流程中通过。 [原生登录断言验收](audits/00-02/lr-02-http-testing.md#原生会话登录标识断言)

`TestRequest::acting_as` 与 `Authenticate::via` 已接受仅实现原生 `Authenticatable` 的用户。实际 HTTP 验证类型隔离和会话守卫回归，WSL2 的 MySQL、PostgreSQL、Inertia／Sanctum 组合及三语站点均通过。 [原生测试身份验收](audits/00-02/lr-02-http-testing.md#原生测试身份的类型约束)

`TestResponse::json()` 已按固定 Rust 基线返回完整 JSON 值，原类型化错误返回通过 `try_json` 提供。基础、Inertia、三语文档及根应用和扩展的测试目标编译检查已通过。 [JSON 读取验收](audits/00-02/lr-02-http-testing.md#读取完整-json-响应)

TestResponse 的 JSON 结构断言已按固定 Rust 基线验收，覆盖对象键、数组与对象通配、精确规则、缺失与额外字段路径。PHP 结构比较继续使用 `*_with_data`。WSL2 基础框架、Inertia、真实 MySQL／Redis Worker 及三语文档已通过。 [JSON 结构验收](audits/00-02/lr-02-http-testing.md#json-结构断言)

TestResponse 的 JSON 字段值与类型化谓词已按固定 Rust 基线验证，覆盖缺失、显式 null、字段类型和条件失败。基础、Inertia 错误响应和三语文档均通过 WSL2 验收。 [JSON 字段验收](audits/00-02/lr-02-http-testing.md#json-字段值与类型化谓词)

TestResponse 的 JSON 片段与路径缺失断言已按固定 Rust 基线验证。片段在同一 JSON 节点内比较，显式 null 算作路径存在。基础框架、Inertia 导航和三语文档均通过 WSL2 验收。 [JSON 片段验收](audits/00-02/lr-02-http-testing.md#json-片段与路径缺失)

TestResponse 的严格 JSON 子集、完整比较、相似比较与根计数已按固定上游入口验证。基础、Inertia 与 Chat 消费者和三语文档已通过 WSL2 验收。 [JSON 比较验收](audits/00-02/lr-02-http-testing.md#严格-json-比较与根计数)

TestResponse 的正文、HTML 和顺序断言已对齐固定上游，仓内 HTTP 消费者已迁移。基础框架和启用 Inertia 的根应用及五个扩展组合在 WSL2 通过，三语站点已复验。 [正文断言验收](audits/00-02/lr-02-http-testing.md#正文原文html-转义与顺序断言)

TestResponse 的 `assert_no_content()` 已对齐固定 Rust 的 204 与零字节正文契约。内核响应、直接捕获的非法正文和预验证成功标记已通过 WSL2 检查，三语文档已复验。 [空正文验收](audits/00-02/lr-02-http-testing.md#204-空正文断言)

TestResponse 的响应头精确值、单文本子串、可读值缺失和字段存在性已按固定 Rust 契约实现。覆盖重复值、空值、不可读字节以及预验证状态和标记，三语开发者文档已复验。 [响应头验收](audits/00-02/lr-02-http-testing.md#响应头精确值与存在性)

TestResponse 的 `assert_redirect_to_signed_route(handler, parameters)` 已通过真实请求回归。旧三参数调用迁移至 `assert_redirect_to_named_signed_route`。目录相对跳转、查询参数顺序与重复键、签名过期，以及 HTTP／Artisan 链路均已在 WSL2 Linux x86_64 验证，三语文档已复验。 [签名重定向验收](audits/00-02/lr-02-http-testing.md#处理器签名重定向契约)

TestResponse 的 `assert_redirect()` 采用固定上游的 3xx 与可读取 Location 契约。带目标的旧调用已迁移至 `assert_redirect_to(target)`。回访断言使用请求 Referer，单参数验证断言读取默认表单和 JSON，旧的显式错误位置与消息匹配通过 `assert_invalid_at` 和 `assert_valid_at` 调用。WSL2 实际 HTTP 消费者及三语站点通过。 [无参数重定向验收](audits/00-02/lr-02-http-testing.md#无参数重定向断言) [回访及验证验收](audits/00-02/lr-02-http-testing.md#重定向回访与验证字段)

启动前服务替换候选已更新到 `3a18631b1`，在 WSL2／Rust 1.95.0 下通过 10 项消费者与容器回归，并验证 `TestApp::instance` 的启动顺序。候选三语站点通过浏览器检查，macOS 本机复验后合入。原生应用时钟已由 `661ecc440` 合入，后续复验留在平台待办。 [服务替换验收](audits/00-02/lr-02-http-testing.md#应用服务替换候选) · [应用时钟验收](audits/07-01/README.md#应用原生时间位移)

会话时钟和过期边界的候选已更新到 `f4711446f`，保留主线的条件保存。WSL2 验证三库 HTTP 读取和 Artisan 清理使用相同截止值，数组、文件及会话并发回归共通过 24 项。macOS 本机复验后合入。 [三库验收与补丁](audits/00-02/lr-02-http-testing.md#三库消费者复验) · [并发保存验收](audits/00-02/lr-02-http-testing.md#并发失效后的会话保存)

| 工作项 | 接手点与证据 |
| --- | --- |
| 路由与处理器 | 路由累加、链式分组、类型化参数、处理器 URL 与签名、逐段优先级、手动模型绑定已有消费者证据。按值 Request 的有界输入、流式交付和 Web 会话归还已验收。内容协商、请求头修改、可信来源、预取、Bearer、请求级加密器、上传文件元数据、上传文件数量和普通表单字段上限、处理器超时及显式及默认正文和上传字节上限、上传临时路径、原生方法覆写和查询 URL 已通过请求消费者验收。原生 Created、NoContent、状态组合及传输转换已验收。响应闪存和 Inertia 协议重定向的会话回传已验收。View 状态、响应头和渲染失败已验收。ResponseOutput 的响应头构造及错误处理已验收。Redirect::back 与 intended 已通过浏览器会话和认证入口验收。生成内容下载及分块失败报告已验收。本地 File、条件请求、范围响应与临时文件清理已通过 HTTP 验收。JsonStream 的根数组、具名数组及失败回传已验收。Html 与可信视图片段已验收。Streamed 通道及 ClientGone 已验收。EventStream 事件帧、保活及服务关停已验收。File 的 Clone、Debug 及独立响应配置已验收。View 借用渲染与克隆、流式正文请求作用域、SSE 视图事件、自定义 IntoResponse、单参数 Response::new、文件及视图响应组合、通用响应元组、响应 Cookie 构造与回传、原生文本和字节及 Axum 响应适配、借用请求处理器的自定义响应已验收。继续核对裸组和旧入口、重复定义、跨方法选择、编码斜杠、第三方直接抽取签名、模型属性宏和隐式关联绑定。类型化函数中间件、无效 UTF-8 的默认 404 和显式 400、编码斜杠与独立参数约束组合已通过实际验收。无效 UTF-8 路径的跨方法分派、OPTIONS 和路由缓存已实测。原生 url::to 和 encode_segment 已通过 HTTP 和 Artisan。直接 Axum Query、Form 和 Json 参数已实测。按需输入正规化和自定义 transform_input 已在实际 HTTP 和三语教程验收，继续核对原始路径参数。包资源嵌入、注册及 URL / Blade 消费者已验收。嵌入视图和包装配按所属批次继续核对。旧 RouteMatched、完整 resolver 与注册期绑定议题按固定 Rust 重新裁决。 [路由账本](audits/00-02/lr-02-routing.md) |
| 认证与授权 | 类型化守卫、凭据更新、自定义提供器、邮箱验证和验证邮件已覆盖实际请求。类型化策略属性与 before 已通过 HTTP 和三语教程。继续核对借用型输入及原生模型装配。原生模型提供器与持久化钩子和 LR-03 合验，类型化 MailFake 载荷归 LR-04。 [认证账本](audits/00-02/lr-02-authentication.md) |
| 验证 | 类型化请求、`Rules`、multipart、精确 Decimal、密码规则、三库数据规则和模型填充已有实测。程序化条件的原始值比较和已有同名行为已验收。已解码标量的 f32／日期与时间条件比较已验收。已验收 Serde 字段解码的多项错误收集及 Precognition 选定字段的类型化解码。原生自定义字段规则可读取实际 HTTP 请求，正文和类型化查询均已验收。查询 400 已实测同一响应合并解码与声明规则错误。类型化 JSON 422 已实测同一响应报告多个解码字段。类型化查询的密码字段、别名及确认字段已通过诊断和旧输入验收。独立 Axum 查询规则已验收借用原始请求部件及成功、失败、取消后的归还。带前导下划线的 Rust 字段已验收嵌套规则引用和查询默认值。严格查询拒绝未知空值的行为已实测。类型化查询、正文、仅解码和验证入口已用实际请求验收未知字段的 prohibited 文案和同次多个错误。未知枚举名称和缺少必填字段已使用相应验证译文，并通过三语教程。同一可回退参数的主名称与别名冲突时按字段使用默认值，已通过真实 HTTP。Serde 输入和输出分开声明的命名及相应错误路径已验收。规则输入已验收数组、对象、实际上传引用、提交别名、相邻字段标签和转换前的提交值。类型化 Valid 和 Request::parse 已验收超出浮点范围的 JSON Decimal，含按值 Request。剩余重点是子类型别名、不完整序列与不可恢复输入的独立字段投影、策略注册、剩余规则、Decimal 的数据库写入。通用 Json 和 json_as 的原始 Decimal 数字保留已验收。已验收有序列表、无序集合、键值映射和结构体的类型化条件比较，包含解码默认值。模型生成列与高级写入随 LR-03 核对。 [验证账本](audits/00-02/lr-02-validation.md) |
| HTTP 测试与异常响应 | 测试请求、响应断言、根测试工厂、私有 SQLite 自动迁移与回滚、测试事务播种已有证据。根 Error／Result、基础 HTTP 异常转换、abort! 宏、应用错误的类型化状态配置、显式 report、测试类型捕获、文件限流顺序和 Fake 收尾已验收。HTTP 处理器、中间件和异常渲染回调的 panic 已通过实测。with_errors 的常规和延迟 Provider 异常登记已验收。原生调试 JSON 和浏览器诊断页已通过，含生产脱敏和视图位置。错误页选择、模板失败回退、原始响应状态和头，以及自定义渲染器和最终响应回调的失败视图已验收。异常附件打开失败、旧正文头清理和原异常断言已验收。编译期 Seeder、`seed_once`、三库自动刷新及槽位故障恢复、Head 游标和 Inertia 的已验范围见各自账本。Head 套件 Registrar 和资源路由已提交 `740da3e21`，九个三语 Artisan 示例通过。 [HTTP 测试账本](audits/00-02/lr-02-http-testing.md) |

**Inertia。** 固定协议源码通过本地 openrust-inertia 和 openrust-inertia-macros 保留 Rust 1.95。应用使用原 openrust::inertia 入口。已验收根 Blade、Inertia JSON、局部重载、Vite 版本、会话闪存及 `TestResponse::assert_inertia`。Head 键控标签、首屏和局部重载已验收。协议 Head 断言、自动测试重载和 SSR 网关及回退已验收。表单验证错误包与版本重载的会话回传已验收。异常页面与请求句柄已验收。根 Blade、直接页面和常用属性修饰已实测。三种原生分页器的滚动协议已验收。实时属性已通过 Reverb 实际事件和局部重载验收。导航标志、跨站跳转和过期回跳已验收。广播推送属性已通过真实 Worker 与官方 Inertia 客户端验收。Inertia Rust 页面契约、Vite 版本、页面参与通用响应组合与页面断言消费者已验收。延迟属性恢复原生应用错误的状态、响应头和来源已实测。LR-02 跨方法选择、重叠域名和显式 HEAD 已验收。默认后备方法已验收。编码斜杠、处理器 URL 往返与路由缓存已验。原生自定义请求部件和正文抽取器已验。请求 ID、响应头和日志关联已实测。类型化 Session 与同一 Cookie、闪存、数据库轮换已验收。Axum 的部件与有界正文适配已实测。裸路由组、显式配置和中间件继承已实测。同域同方法的重复模板在应用启动前拒绝，HTTP 和 Artisan 已验。尾部可选段展开、同路径方法合并及健康检查优先级已实测。不同参数名的同形模板已验收，类型化解码失败时的动态密码旧输入保护已实测，Request 调试和诊断事件字段遮蔽已实测，声明式转换字段的类型化确认已实测，泛型输入与查询转换已通过真实 HTTP，动态确认规则复用字段类型与转换已实测，未转换的类型字段确认值已实测，Head 的游标分页规范地址与前后链接已通过实际 HTTP。编译期 Seeder 已通过三种数据库的实际 Artisan 和 HTTP 验收，SQLite 的 seed_once、测试调用图和 MySQL 保存点已验收。编译期播种进度、迁移前查名和按最终配置发现已通过三库实际 Artisan 与 HTTP。SQLite 文件、MySQL、PostgreSQL 应用测试的独立库分配、回收与默认隔离已验收。编译嵌入 Schema 已通过三库实际 Artisan 和 HTTP。测试库在 Provider 启动完成后刷新，扩展迁移与基线播种已通过三库请求。文件型 SQLite 的槽位复用、迁移和快照指纹、强杀恢复已验收。PostgreSQL 持久槽位、并发及故障恢复已通过实际数据库验收。MySQL 持久槽位、隐式提交后的重建及故障恢复已通过实际数据库验收；其余测试契约继续逐项核对。客户端权限组合和发布验收见专项。 [验收记录](audits/00-02/lr-02-http-testing.md#inertia-页面协议与响应断言)

**回归边界。** WSL2 Linux x86_64／Rust 1.95.0 已通过全仓全部目标的严格 Clippy，另通过请求构造、认证、语言协商及短信 Worker 的 33 项定向测试。最终固定快照仍需按交付组合复验。 [严格 Clippy 复验](audits/08-04/docker.md#rel-v01-严格-clippy-框架复验) · [容器与 Worker 基线](audits/00-02/lr-01-macos-container.md) · [HTTP 测试账本](audits/00-02/lr-02-http-testing.md)

LR-03 至 LR-06 按[待办优先级](todo.md#laravel-rust-对齐开发与接续)接手。三语导航已按固定 Rust 章节重排，逐章契约、可运行示例和站点验收继续随实现推进。

LR-03 绑定多对多直接读取和中间表写入已通过 WSL2 三库、实际 TCP HTTP、独立 Artisan 及三语示例，覆盖普通及正反向多态关系、声明筛选、空更新和批量回滚。 [绑定多对多验收](audits/02-04/README.md#lr-03-绑定多对多查询与中间表写入)

LR-03 绑定多对多查询的 `sole`、`find`、`find_or_fail`、`find_many`、`first_or_fail`、类型化 `value`、分页、流式游标和借用基础键已通过 WSL2 三库、HTTP、独立 Artisan 及三语示例。`query()` 使用无参数 `count()`，显式列计数使用 `count_column`。普通中间表表达式、声明式 `SyncChanges<K>`、查询回调写入范围及 UUID、ULID 关联键已通过同类验收，包含范围外链接保留、键类型解码失败和写入冲突回滚。绑定 `pluck`、链式 `pluck_typed` 与游标分页已通过同类验收，包括可空中间表列、前后翻页及排序临时列隐藏。声明式 `Newtype` 主键输入已通过同类验收，支持借用切片并保留同步结果类型。声明式枚举可直接用于多对多写入、关联查找和中间表查找，三库及实际入口已验证编码失败时保留已有链接。模型直接查找与声明列等值已通过三库、HTTP、独立 Artisan 及三语示例，包括借用枚举键、组合条件和失败时阻止写入。声明列比较与模型批量主键已通过三库、HTTP、独立 Artisan 和三语指南。声明列聚合投影和模型单列子查询已通过同类验收。模型 UNION 与声明列的类型化单列读取已通过同类验收。分组表达式、组合 HAVING 和声明式模型分组计数已通过定向消费者验收。 [多对多查询终结方法](audits/02-04/README.md#lr-03-绑定多对多查询终结方法与借用键) · [表达式写入](audits/02-04/README.md#lr-03-普通中间表表达式写入) · [类型化同步键](audits/02-04/README.md#lr-03-多对多同步的类型化关联键) · [回调写入范围](audits/02-04/README.md#lr-03-多对多查询回调的写入范围) · [UUID 与 ULID](audits/02-04/README.md#lr-03-多对多-uuid-与-ulid-关联键) · [绑定主键查找](audits/02-04/README.md#lr-03-绑定多对多主键查找) · [单列读取与游标分页](audits/02-04/README.md#lr-03-多对多单列读取与游标分页) · [Newtype 关联键](audits/02-04/README.md#lr-03-声明式-newtype-关联键) · [枚举关联键](audits/02-04/README.md#lr-03-声明式枚举关联键) · [模型枚举主键的直接查询](audits/02-04/README.md#lr-03-模型枚举主键的直接查询) · [声明列比较与批量主键](audits/02-04/README.md#lr-03-声明列比较与批量模型主键) · [声明列聚合与模型单列子查询](audits/02-04/README.md#lr-03-声明列聚合与模型单列子查询) · [模型 UNION 与类型化单列读取](audits/02-04/README.md#lr-03-模型-union-与类型化单列读取) · [分组表达式与组合 HAVING](audits/02-04/README.md#lr-03-分组表达式与组合-having)

LR-03 查询构建器的条件子句、写库选择和结构化聚合投影已在 WSL2 通过三库、TCP、独立 Artisan 和三语示例，聚合投影另通过 Eloquent 作用域消费者。底层借用式 `count()` 与联结通配投影去重计数已通过三库、HTTP 和独立 Artisan。结构化联结、派生来源和列间比较已通过三库、HTTP 与独立 Artisan。异构元组投影已通过三库、HTTP 和独立 Artisan。具名标量子查询与排序、查询在值位置的 `expr` 已通过三库、Pulse、HTTP 和独立 Artisan。底层列表与子查询的成员条件已通过三库、Telescope、HTTP 和独立 Artisan。可组合的存在和分组条件已通过三库及 Webhook 重放审计。文本模式匹配与声明式文本列已通过三库、HTTP 和独立 Artisan。日期和时间表达式与 UTC 时钟条件已通过同组入口。公开向量距离表达式已通过 PostgreSQL 加 pgvector 和 MariaDB 的原生运行与 HTTP。全文检索和相关度排序已通过 PostgreSQL、MySQL、MariaDB 原生查询和 HTTP。查询构建器的 upsert 传入行表达式已通过 SQLite、PostgreSQL、MySQL 和 MariaDB 的原生写入与 HTTP。列表排序、排序重置和带别名的模型投影已通过 SQLite、PostgreSQL 和 MySQL。表和模型构建器转换为原生查询、类型化偏移和按键分块流均已通过 SQLite、PostgreSQL、MySQL 和 MariaDB。分块流的正常与失败路径通过三库真实 HTTP，联结中的通配和原始投影通过驱动预备确定列位置。`find`、`sole` 和 `cursor` 提供直接类型化读取，模型游标捕获连接并恢复有效作用域。四库定向回归、三库 HTTP 和 SQLite、PostgreSQL 的 Artisan 验证通过。借用式 `get` 和 `first` 已通过四库定向回归、实际 HTTP、独立 Artisan 和三语示例。借用式 `value`、`pluck` 已通过四库定向回归、实际 HTTP、独立 Artisan 和三语示例。Eloquent 的借用式 `get`、`first`、`find` 与 `sole` 已通过三库实际 HTTP、SQLite／PostgreSQL 独立 Artisan 和三语示例。`get` 返回模型列表，需要模型集合时使用 `get_collection`。声明式主键约束及借用式 `find_many` 已通过独立编译正反例、三库定向回归、实际 HTTP／Artisan 和三语示例。声明式模型静态读取已通过独立消费者、实际 HTTP／Artisan 和三语示例。声明式 `destroy` 已通过实际 HTTP／Artisan 和三库删除事件回归。声明式 `first_or_create`、`update_or_create` 及结果类型已通过三库、独立 HTTP／Artisan 和三语示例。PostgreSQL 与 MySQL 的保存点回归确认冲突后仍能回读、写入并提交。声明式 `fresh` 和 `refresh` 已通过独立消费者、三库、读写分离、实际 HTTP／Artisan 及三语示例，覆盖缺失记录、绑定错误和关系加载失败。声明式 `update_values`、实例关系加载及 `without_relations` 已通过三库、实际 HTTP／Artisan 和三语示例验证，覆盖直接写入与显式 trait 的回滚路径。声明式实例 `is` 和 `is_not` 已通过独立消费者、三库和实际 HTTP／Artisan。声明式 `Replica`、`replicate` 和类型化 UUID／ULID 主键生成已通过三库、HTTP／Artisan 和独立消费者。声明式 `delete`、`delete_quietly`、删除钩子和 `destroy` 的实际影响行数已通过三库、HTTP／Artisan 及独立消费者。声明式创建钩子和 `Draft` 已通过三库及实际 HTTP／Artisan，覆盖类型化条件、工厂表达式、静默事件及关联回滚。直接工厂和计数工厂的创建钩子、失败回滚及重试已通过三库和 HTTP／Artisan。工厂构建器签名与直接插入的关联语义继续核对。声明式实例更新钩子及 `Changes` 已通过三库、HTTP 和独立 Artisan，覆盖钩子撤销、显式时间戳、算术写入及错误保留实例值。类型化 `Updated<M>` 和 Worker 列名快照已通过三库、真实 HTTP 和独立 `queue:work` 验收。实例更新已按调用前快照写入本次变更，保留已有未保存字段，并以更新前的当前主键定位记录。三库、真实 HTTP、Artisan 和独立 Worker 验证通过。 工厂批量插入返回实际行数，复用已有父记录并在写入前拒绝需创建的关联、缺列及创建后回调。三库、真实 HTTP 和独立 Artisan 已验。 单条工厂创建已返回模型的类型化构建器，三库、HTTP、独立 Artisan、手写模型和 Passport 工厂消费者已验。计数工厂已返回可静默的 `CreateMany`，三库、HTTP 和独立 Artisan 已验。工厂 `create()`、`create!`、计数创建和计数插入已在构造时求值，三库、HTTP、独立 Artisan 和三语示例已验。所属工厂保持延迟生成。异步 `after_creating` 与同步 `after_creating_mut` 已通过三库、HTTP、独立 Artisan、手写模型和三语示例，覆盖关联快照、逐行等待与失败回滚。具名 `#[factory]` 的类型化定义、状态、批次与作为所属模型的输入已验。具名工厂的 `for_`、`has` 已通过三库、真实 HTTP、独立 Artisan 和三语示例验证，覆盖共享所属记录、普通及多态子关系、中间表、独立连接和失败回滚。Artisan 具名工厂模板已通过发布、自定义、生成源码编译及 SQLite 消费者验收。声明式模型支持可隐藏的密码哈希和记住登录令牌，覆盖明文哈希、现成哈希、批量失败回滚与隐藏字段更新。Fortify 安装器已支持声明式 `User` 的隐藏列与重复安装，安装后的固定骨架模型通过 SQLite 和 JSON 验证。具名工厂已支持 Faker 原始错误及无残留回滚，同一应用的工厂定义和状态复用密码哈希，独立 Artisan Seeder 已验证选库和失败。默认骨架已采用声明式 `User`、具名 `UserFactory` 和函数式 Seeder，实际 Artisan、邮件、密码重置、邮箱验证与 Fortify 注册及无密码账户均已通过定向验收。macOS 本机复验随 LR-03 组合执行。 [查询构建器验收](audits/02-04/README.md#lr-03-查询作用域与读写路由) · [聚合投影验收](audits/02-04/README.md#lr-03-聚合投影) · [底层查询行计数](audits/02-04/README.md#lr-03-底层查询行计数) · [结构化联结验收](audits/02-04/README.md#lr-03-结构化联结) · [异构元组投影验收](audits/02-04/README.md#lr-03-异构元组投影) · [具名标量子查询验收](audits/02-04/README.md#lr-03-具名标量子查询) · [查询值表达式验收](audits/02-04/README.md#lr-03-查询值表达式) · [查询成员条件验收](audits/02-04/README.md#lr-03-查询成员条件) · [可组合查询条件验收](audits/02-04/README.md#lr-03-可组合查询条件) · [文本模式匹配验收](audits/02-04/README.md#lr-03-文本模式匹配) · [日期和时间表达式验收](audits/02-04/README.md#lr-03-日期和时间表达式) · [向量距离表达式验收](audits/02-04/README.md#lr-03-向量距离表达式) · [全文检索表达式验收](audits/02-04/README.md#lr-03-全文检索表达式) · [Upsert 传入行验收](audits/02-04/README.md#lr-03-upsert-传入行表达式) · [列表排序与排序重置](audits/02-04/README.md#lr-03-列表排序与排序重置) · [构建器原生查询转换](audits/02-04/README.md#lr-03-构建器原生查询转换) · [类型化分块流](audits/02-04/README.md#lr-03-查询构建器类型化分块流) · [分块流驱动列描述](audits/02-04/README.md#lr-03-分块流驱动列描述) · [类型化查找与游标](audits/02-04/README.md#lr-03-类型化查找与游标) · [类型化批量与首行读取](audits/02-04/README.md#lr-03-类型化批量与首行读取) · [类型化取列](audits/02-04/README.md#lr-03-类型化取列) · [借用式模型读取](audits/02-04/README.md#lr-03-借用式模型读取) · [模型主键与借用式批量查找](audits/02-04/README.md#lr-03-模型主键与借用式批量查找) · [声明式模型静态读取](audits/02-04/README.md#lr-03-声明式模型静态读取) · [声明式模型按主键批量删除](audits/02-04/README.md#lr-03-声明式模型按主键批量删除) · [声明式模型查找、更新与创建](audits/02-04/README.md#lr-03-声明式模型查找更新与创建) · [声明式模型实例回读](audits/02-04/README.md#lr-03-声明式模型实例回读) · [声明式模型直接更新和关系加载](audits/02-04/README.md#lr-03-声明式模型直接更新和关系加载) · [声明式模型实例身份比较](audits/02-04/README.md#lr-03-声明式模型实例身份比较) · [声明式模型复制](audits/02-04/README.md#lr-03-声明式模型复制) · [声明式模型实例删除](audits/02-04/README.md#lr-03-声明式模型实例删除) · [声明式模型创建钩子](audits/02-04/README.md#lr-03-声明式模型创建钩子) · [工厂创建钩子和事务](audits/02-04/README.md#lr-03-工厂创建钩子和事务) · [工厂直接批量插入](audits/02-04/README.md#lr-03-工厂直接批量插入) · [工厂单条创建构建器](audits/02-04/README.md#lr-03-工厂单条创建构建器) · [计数工厂创建构建器](audits/02-04/README.md#lr-03-计数工厂创建构建器) · [工厂构造求值时机](audits/02-04/README.md#lr-03-工厂构造求值时机) · [工厂异步创建后回调](audits/02-04/README.md#lr-03-工厂异步创建后回调) · [类型化工厂定义与状态](audits/02-04/README.md#lr-03-类型化工厂定义与状态) · [具名工厂关系写入](audits/02-04/README.md#lr-03-具名工厂的关系写入) · [Artisan 具名工厂生成](audits/02-04/README.md#lr-03-artisan-具名工厂生成) · [声明式凭据列](audits/02-04/README.md#lr-03-声明式凭据列) · [声明式模型的 Fortify 安装接入](audits/02-04/README.md#lr-03-声明式模型的-fortify-安装接入) · [工厂定义错误与应用级密码哈希](audits/02-04/README.md#lr-03-工厂定义错误与应用级密码哈希) · [默认用户模型、工厂与 Seeder](audits/02-04/README.md#lr-03-默认用户模型工厂与-seeder) · [声明式模型更新钩子](audits/02-04/README.md#lr-03-声明式模型更新钩子) · [声明式模型类型化更新事件](audits/02-04/README.md#lr-03-声明式模型类型化更新事件) · [声明式实例更新的写入范围](audits/02-04/README.md#lr-03-声明式实例更新的写入范围)

LR-03 的 `Db::using_connection` 和框架任务继承已在 WSL2 用 SQLite、PostgreSQL 和 MySQL 验收，实际 HTTP、Eloquent、Artisan 和流式响应也通过。公开 `Context` 和其余任务生命周期归 LR-04。SQLite 独立 Worker 的模型恢复已通过。Worker 的 SQLite Artisan 综合用例在并行构建期间复测时于 `JobPopped` 重试阶段返回 `LostReservation`，在构建和数据库回归结束后以同一可执行文件单独复跑通过。单线程 Rust 测试工具会在 `queue:failed --json` 输出前加测试名前缀。LR-04 修正 `queue:failed --json` 夹具对单线程测试运行器前缀的解析后，完整 SQLite 独立 Worker 套件在 Rust 1.95.0／WSL2 上连续两次通过，包含重启、领取事件拒绝后的两秒重领及条件释放。 [默认连接验收](audits/02-01/README.md#lr-03-作用域内的默认连接)

LR-03 的随机排序、具名投影、标量子查询投影和排序已在 WSL2 通过三库、HTTP、Artisan、Eloquent 作用域及三语验收。派生表、联结、常用子查询条件和 UNION 的延迟编译也已通过三库及实际消费者。查询执行时的默认和具名连接、显式事务边界及 Eloquent 查询替换已通过定向验收。接续模型默认查询、具名关系过滤、变形计数和写入中的内部表达式，安排 macOS 复验。 [投影与排序验收](audits/02-04/README.md#lr-03-投影与排序的方言编译) · [组合子查询验收](audits/02-04/README.md#lr-03-组合子查询的语句编译) · [执行时选库验收](audits/02-04/README.md#lr-03-查询执行时解析连接)

LR-03 同连接普通查询加入事务已通过三库回归和实际 HTTP、独立 Artisan。手动保存点、跨应用提交回调、取消等待，以及 SQLite 和 MySQL 测试事务回归已实测。PostgreSQL 服务端游标已通过两种预备模式、跨批写入、保存点失效和实际 HTTP／Artisan。SQLite 和 MySQL 已实测首行后弃读及首个响应前取消。原生 SQLx 写池与事务访问已通过三库实测，另经 PostgreSQL TCP HTTP 与独立 Artisan。框架类型化 SQL 查询及 macOS 本机验收继续推进。 [事务作用域验收](audits/02-02/README.md#lr-03-事务作用域与普通查询) · [事务游标验收](audits/02-02/README.md#lr-03-postgresql-事务游标) · [原生 SQLx 验收](audits/02-02/README.md#lr-03-原生-sqlx-访问)

LR-03 模型默认查询的执行连接已在 WSL2 通过三库、TCP HTTP、独立 Artisan、Eloquent 作用域、关系和 Sanctum 实测，三语教程通过站点构建与浏览器验收。类型化预加载 `with` 和模型、集合 `load` 已通过三库、真实 HTTP、独立 Artisan 和三语文档。实例和集合 `load_missing` 已通过三库、实际 HTTP 和独立 Artisan，覆盖部分缓存、逐层补载、重复调用零查询及失败保护。类型化关系 `query` 已通过三库、HTTP、Artisan、三语文档，覆盖声明合并、每父分页、连接和事务。类型化关系存在条件已通过三库、实际 HTTP、独立 Artisan 和三语文档。指定多态目标的筛选、缺失与身份匹配已通过三库、HTTP、Artisan 和三语文档。按多态目标类型预加载及补载已通过三库、HTTP、Artisan 和三语文档，覆盖选库、事务与缓存失败保护。类型化关系计数条件、投影表达式和排序已通过三库、HTTP、Artisan 和三语文档，两参数显式排序迁至 `order_by_column`。类型化 `with_count`、`with_exists` 及模型和集合延迟加载已通过三库、HTTP、Artisan 和三语文档。`ModelList` 的关系、计数和存在加载已在原生切片及 `Vec` 验收。类型化关联列的总和、平均值与最值及延迟加载已通过三库、实际 HTTP、独立 Artisan 和三语文档。类型化中间表声明、预加载和关联写入已通过三库、实际 HTTP、独立 Artisan 和三语文档。`#[model]` 的列水合、单条和多条关系字段、中间表字段及聚合读回已通过实际消费者。声明式模型的 SQL 单条、列表、游标、事务和原连接保存已通过三库验收。SQLite 和 PostgreSQL 的类型化写入返回亦已实测。声明式模型单行创建和实例更新的字段构建器已通过三库、HTTP 和独立 Artisan。声明式查询的类型化批量赋值、数据库增减和按查询主键写入已通过三库、HTTP 和独立 Artisan。`update!` 的实例、查询及已绑定普通关系入口和类型化实例增减已通过三库、HTTP 和独立 Artisan。`row!`、类型化 `insert` 和 `upsert` 已通过三库、HTTP 和独立 Artisan，覆盖字段默认值和分组回滚。同模型 `create!` 数组、类型化输入和 `CreateMany` 已通过三库、HTTP 和独立 Artisan，覆盖回读与模型事件失败时回滚。`create!` 的查询与绑定 `HasMany`／`HasOne` 目标及声明式查询的 `create_many` 已通过三库、HTTP 和独立 Artisan。声明式多对多创建、类型化中间表默认值和显式列值已通过三库、HTTP 和独立 Artisan，关联模型与中间表写入均在同一事务内。声明式所属模型嵌套创建和已有所属模型复用已通过三库、HTTP 和独立 Artisan，覆盖多层外键绑定、具名连接与写入失败回滚。声明式 `has_one`／`has_many` 嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖反向所属关系回填和整批回滚。声明式多对多嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖普通关系的顺序与回填、类型化中间表默认值、具名连接和关联写入失败时整批回滚。声明式多态枚举、类型列和按别名与主键查找已通过三库、HTTP 和独立 Artisan，覆盖未知别名拒绝、共享主键类型和自定义数据库别名。声明式 `morph_to` 字段、单条查询、批量预加载及关系筛选已通过三库、HTTP 和独立 Artisan，覆盖列映射、可空关系及必填目标缺失。声明式 `morph_one`／`morph_many` 查询、选行、通过关系写入及嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖类型与外键绑定、反向缓存和事务回滚。声明式 `morph_to` 已有所属模型赋值、子模型创建时嵌套创建所属模型、实例与查询更新已通过三库、HTTP 和独立 Artisan，覆盖成对列写入、可选关系清空、缓存、具名连接和事务回滚。声明式 `belongs_to` 和 `morph_to` 的所属模型工厂输入已通过三库、HTTP 和独立 Artisan，覆盖工厂状态和回调、同连接复用、延迟生成、具名连接和工厂链回滚。声明式工厂作为 `create!` 的创建目标已通过三库、HTTP 和独立 Artisan，覆盖工厂状态顺序、显式关系覆盖、声明别名、字段设置器、具名连接及工厂回调回滚。工厂创建构建器的 `.recycle()` 已通过三库、HTTP 和独立 Artisan，覆盖嵌套所属模型、批量子工厂、具名连接筛选与跨创建隔离。单条和批量 `r#for` 已支持声明式所属关系方法，三库、HTTP 和独立 Artisan 已验收生成与复用所属模型、共享缓存、显式覆盖和跨连接拒绝。单条和批量工厂及创建构建器已支持普通和多态子关系的类型化 `has`，三库、HTTP 和独立 Artisan 已验收子记录数量、正反向关系回填、回收复用和事务回滚。工厂及创建构建器的普通多对多 `has` 已通过三库、HTTP 和独立 Artisan，覆盖生成、已有模型、位置赋值、类型化中间表和冲突回滚。声明式多态中间表及工厂 `has` 已通过三库、HTTP 和独立 Artisan，覆盖正反向关系、类型与主键展开、类型化写入、同步隔离及序列化往返。多对多关系的 `query()` 和 `joined()` 已通过三库、HTTP 和独立 Artisan，覆盖中间表条件更新、按类型隔离、读取、分页和游标。`HasMany`／`MorphMany` 的链式筛选、排序、更新、删除和通过查询创建已通过三库、HTTP 和独立 Artisan。绑定子关系的 `count()`、`HasOne`／`MorphOne` 链式查询与类型化单列读取、单选关系的定向写入已通过三库和实际入口。`BelongsTo` 的链式读写、`sole()`、统计及类型化取值已通过三库和实际入口。声明式 `HasManyThrough`／`HasOneThrough` 的两跳约束、链式查询、预加载、聚合、排名和拒绝创建已通过三库及实际入口。关系声明筛选的创建默认值已通过三库及实际入口，覆盖等值优先、批量和工厂创建以及中间表写入隔离。声明式 HasMany 和 MorphMany 已通过模型方法直用查询构建器及三库、HTTP、Artisan 验收。声明式 HasOne 和 MorphOne 的直接查询、三种选行声明与单条更新已通过三库和实际入口。声明式穿越关系的直接查询与跨表声明筛选选行已通过三库、HTTP 和独立 Artisan。继续核对多态关系宏、序列化往返、关系字段赋值、实例更新表达式和静默更新钩子、其余直接类型化创建方法和异步别名。 [模型选库验收](audits/02-04/README.md#lr-03-模型默认查询的执行连接) · [类型化关系预加载验收](audits/02-04/README.md#lr-03-类型化关系预加载) · [类型化关系补载验收](audits/02-04/README.md#lr-03-类型化关系补载) · [类型化关系查询约束验收](audits/02-04/README.md#lr-03-类型化关系查询约束) · [类型化关系存在条件验收](audits/02-04/README.md#lr-03-类型化关系存在条件) · [反向多态方法条件验收](audits/02-04/README.md#lr-03-反向多态方法条件) · [按多态目标预加载验收](audits/02-04/README.md#lr-03-按多态目标预加载) · [类型化关系计数验收](audits/02-04/README.md#lr-03-类型化关系计数和排序) · [类型化关系计数与存在加载验收](audits/02-04/README.md#lr-03-类型化关系计数和存在加载) · [模型切片验收](audits/02-04/README.md#lr-03-模型切片关系加载) · [类型化关系列聚合验收](audits/02-04/README.md#lr-03-类型化关系列聚合) · [类型化中间表验收](audits/02-04/README.md#lr-03-类型化多对多中间表) · [声明式模型验收](audits/02-04/README.md#lr-03-声明式模型和关系字段) · [声明式模型 SQL 验收](audits/02-04/README.md#lr-03-声明式模型的-sql-行读取) · [声明式模型写入验收](audits/02-04/README.md#lr-03-声明式模型的创建与更新) · [声明式模型批量更新验收](audits/02-04/README.md#lr-03-声明式模型的批量更新) · [声明式更新宏验收](audits/02-04/README.md#lr-03-声明式更新宏和实例算术) · [声明式批量写入验收](audits/02-04/README.md#lr-03-声明式模型行与批量写入) · [声明式批量创建验收](audits/02-04/README.md#lr-03-声明式模型的批量创建) · [声明式关系创建验收](audits/02-04/README.md#lr-03-声明式查询与普通关系创建) · [声明式多对多创建验收](audits/02-04/README.md#lr-03-声明式多对多创建与关联) · [声明式所属模型嵌套创建验收](audits/02-04/README.md#lr-03-声明式所属模型嵌套创建) · [声明式子关系嵌套创建验收](audits/02-04/README.md#lr-03-声明式子关系嵌套创建) · [声明式多对多嵌套创建验收](audits/02-04/README.md#lr-03-声明式多对多嵌套创建) · [声明式多态枚举与类型列验收](audits/02-04/README.md#lr-03-声明式多态枚举与类型列) · [声明式多态所属关系查询验收](audits/02-04/README.md#lr-03-声明式多态所属关系查询) · [声明式多态子关系验收](audits/02-04/README.md#lr-03-声明式多态子关系与嵌套创建) · [声明式多态所属关系写入验收](audits/02-04/README.md#lr-03-声明式多态所属关系写入) · [声明式所属模型工厂验收](audits/02-04/README.md#lr-03-声明式所属模型工厂输入) · [声明式工厂目标验收](audits/02-04/README.md#lr-03-声明式工厂创建目标) · [工厂创建构建器复用验收](audits/02-04/README.md#lr-03-工厂创建构建器复用模型) · [类型化工厂所属方法验收](audits/02-04/README.md#lr-03-工厂接受声明式所属关系方法) · [类型化工厂子关系验收](audits/02-04/README.md#lr-03-工厂接受声明式子关系方法) · [多对多工厂验收](audits/02-04/README.md#lr-03-工厂通过多对多关系方法挂接模型) · [声明式多态中间表验收](audits/02-04/README.md#lr-03-声明式多态中间表关系) · [多对多链式查询验收](audits/02-04/README.md#lr-03-多对多链式查询与中间表结果) · [绑定子关系查询验收](audits/02-04/README.md#lr-03-绑定子关系的链式查询与创建) · [绑定关系终结方法验收](audits/02-04/README.md#lr-03-绑定关系计数类型化取值和单选写入) · [绑定所属查询验收](audits/02-04/README.md#lr-03-绑定所属关系查询) · [声明式穿越关系验收](audits/02-04/README.md#lr-03-声明式穿越关系) · [声明筛选创建验收](audits/02-04/README.md#lr-03-关系声明筛选的创建默认值) · [多值子关系查询验收](audits/02-04/README.md#lr-03-声明式多值子关系查询) · [单值子关系查询验收](audits/02-04/README.md#lr-03-声明式单值子关系查询和选行) · [绑定穿越关系查询验收](audits/02-04/README.md#lr-03-绑定穿越关系查询与选行)

LR-03 模型 JSON 列的路径、键存在、包含、长度、排序与投影经过 SQLite、MySQL、PostgreSQL、真实 HTTP、独立 Artisan 和三语验收。模型实例和查询的 `update_values` 已经三库、SQLite TCP HTTP、PostgreSQL 独立 Artisan 和三语教程验收，覆盖仅设偏移量、更新后关系刷新及失败回滚。 [模型 JSON 验收](audits/02-02/README.md#lr-03-模型-json-条件与投影) · [模型值更新验收](audits/02-02/README.md#lr-03-模型值与-json-路径更新)

LR-03 类型化模型列加密已通过三库、SQLite TCP HTTP、PostgreSQL 独立 Artisan 和三语验收，含 CBC／GCM 密钥轮换、当前密钥下同值无写入及无效密文的列错误。Socialite 凭据沿可选扩展核对。 [类型化加密验收](audits/02-02/README.md#lr-03-类型化模型列加密)

LR-03 `TypedConnection::query` 与 `Transaction::query::<DB>` 已在 WSL2 通过 SQLite 读写路由与事务、PostgreSQL 数组与游标、MySQL 二进制与多结果集，另经实际 TCP HTTP、独立 Artisan 和三语教程。SQL 模板、默认／显式选库、行映射与精确值已通过定向三库、PostgreSQL TCP HTTP／Artisan 及三语文档。备用游标首个响应已通过三库定向验收，SQLite 已验证提前弃读后监听完成。`raw!` 的绑定和构建器表达式已通过三库及三语教程，PostgreSQL 另验收两种预备模式、TCP HTTP 和独立 Artisan。中立 UUID、ULID 和 IP 参数及解码已通过三库、PostgreSQL 独立 Artisan 与三语教程。`database::Json` 的 SQL 参数和列值见专项验收。JSON 请求条件投影已通过实际 HTTP 正文和查询参数验收。`Enum`／`Newtype` SQL 参数和列解码已通过三库及独立 Artisan。继续核对类型化模型 JSON 列、加密字段与模型类型运算。 [枚举与新类型绑定](audits/02-02/README.md#lr-03-枚举与新类型的-sql-绑定) · [JSON 请求条件投影](audits/02-02/README.md#lr-03-json-请求条件投影) · [类型化 SQL 验收](audits/02-02/README.md#lr-03-框架类型化-sql-查询) · [模板与行映射验收](audits/02-02/README.md#lr-03-sql-模板与行映射) · [游标观测验收](audits/02-02/README.md#lr-03-类型化游标首个响应观测) · [原始表达式验收](audits/02-02/README.md#lr-03-查询构建器原始表达式) · [中立标识符验收](audits/02-02/README.md#lr-03-中立标识符和-ip-地址) · [中立 JSON 验收](audits/02-02/README.md#lr-03-中立-json-sql-参数和列值)

LR-03 分页结果的命名、页码提取、消费式链接及资源响应已通过三库真实 HTTP、Inertia 和 Scout 验收。Query Builder、Eloquent、已绑定的多对多及数据库模型搜索接入 `Paginate<P>`，动态行和事务调用使用 `*_rows`。`CursorPaginator` 的上下页游标和链接采用文本返回。三种结果的 `Clone` 和常量访问器已通过独立消费者及三库 HTTP。游标填充、各驱动的类型标签及精确绑定、预读行空排序键和 Inertia 原始游标文本已验。链式分页的限定列名、通配投影定位、别名、分组游标及模型 `Option` 排序列的查询前拒绝已通过三库。搜索分页链接保留查询串，简易分页通过查询日志验证只读取匹配行。接续核对搜索的类型化筛选与排序、扩展回调和其余关系分页入口。 [链式选页验收](audits/02-04/README.md#lr-03-链式选页与类型化查询) · [游标请求验收](audits/02-04/README.md#lr-03-游标请求文本) · [原生排序键验收](audits/02-04/README.md#lr-03-原生游标排序键) · [限定列与分组验收](audits/02-04/README.md#lr-03-限定列名与分组游标) · [可空排序列验收](audits/02-04/README.md#lr-03-可空模型排序列) · [搜索分页验收](audits/02-04/README.md#lr-03-数据库搜索分页)

LR-05 Pennant 并发首次解析已通过数组、SQLite、MySQL 和 PostgreSQL 验收。ScopeKey、HasFeatures、flag 和类型化读写已通过三库及 HTTP。类型化替身、上下文缓存和批量加载已通过三库及 HTTP。按名查询、作用域 all 和批量修改已通过三库及 HTTP。公开存储驱动、外部特性和启动失败已通过 HTTP 与三库套件。类型化路由守卫已通过实际 HTTP 与独立编译验证。`ShareFeatures` 的跨作用域单批读取与 Blade 消费已通过实际 HTTP 验证。`feature:purge` 已通过实际 Artisan 和 HTTP 的存储一致性验收。类型化配置读取和注入、重复声明诊断已通过实际 HTTP、数据库与独立应用启动验收。 Prelude、可选作用域和按名写入的 HTTP 422 已通过实际 HTTP。应用建表宏、历史包迁移回滚和测试默认内存已通过实际 Artisan 与 HTTP。 特性依赖注入的具名诊断、HTTP 状态和响应头、失败重试与存储复用已验。 [Pennant 注入失败验收](audits/02-04/README.md#lr-05-pennant-注入失败与重试) [Pennant 应用迁移验收](audits/02-04/README.md#lr-05-pennant-应用建表与测试默认存储) [Pennant 公开入口验收](audits/02-04/README.md#lr-05-pennant-公开读取与按名错误) [Pennant 配置与启动验收](audits/02-04/README.md#lr-05-pennant-类型化配置与重复声明) [Pennant Artisan 清理验收](audits/02-04/README.md#lr-05-pennant-artisan-类型化清理) [Pennant 请求共享验收](audits/02-04/README.md#lr-05-pennant-请求共享与-blade-消费) [Pennant 路由守卫验收](audits/02-04/README.md#lr-05-pennant-类型化路由守卫) [Pennant 公开存储验收](audits/02-04/README.md#lr-05-pennant-公开存储注册与外部特性) [Pennant 按名与批量修改验收](audits/02-04/README.md#lr-05-pennant-按名查找和批量修改) [Pennant 替身与批量加载验收](audits/02-04/README.md#lr-05-pennant-替身上下文缓存和批量加载) [Pennant 类型化验收](audits/02-04/README.md#lr-05-pennant-类型化声明和作用域) [Pennant 并发验收](audits/02-04/README.md#lr-05-pennant-并发首次解析)

LR-03 数据库搜索的借用式 `get`、`first`、`keys`、直接读取限制和数据库 `raw` 错误已验收。`get` 返回模型列表，使用模型集合工厂的调用方改用 `get_collection`。模型搜索字段标记、类型化筛选、排序和条件链已通过独立消费者与三库执行。双参数排序迁为 `order_by_column`。`Searchable::indexed` 的搜索范围、类型化关系预加载及数据库引擎选项的错误行为已通过独立消费者、三库与实际 HTTP。声明式索引、配置、自定义文档和启动冲突检查已验收。自定义驱动的提交后同步和读取已通过三库实际消费者，覆盖有序回读、关系预加载、分页请求、移除失效命中与无需 SQL 的 `keys` 和 `raw`。搜索队列已通过 Artisan Worker 验收。Artisan 索引命令已通过三库验收。Meilisearch 文本搜索及字段权重已通过实际服务验收。Typesense 文本查询及集合管理已通过实际服务验收。Turbopuffer 文本搜索已通过本地 HTTP 契约验收，托管服务待密钥。应用嵌入和 Meilisearch 语义及混合搜索已通过真实服务验收。数据库向量存储、语义及混合排名已通过 PostgreSQL 和 MariaDB 验收。Typesense 应用向量及原生嵌入已通过真实服务验收。Turbopuffer 应用向量与原生嵌入已通过本地 HTTP 契约验收，托管服务待密钥。Meilisearch 命名嵌入器已通过真实服务验收，受管理的嵌入器已通过本地 HTTP 契约验收。独立自定义向量引擎已通过三库 HTTP 及写入验收。Scout 模型和原始分页、回调及 HTTP 响应已通过三库，模型选择引擎已通过 HTTP、Artisan 与 Worker 验收，Scout 数据库文本驱动复用框架 SQL 并通过三库及实际消费者验收。Scout 数据库向量已在 PostgreSQL 与 MariaDB 验收，PostgreSQL trigram 和 MySQL 全文选项已实测。Scout Meilisearch 文本搜索已通过真实服务验收，含索引设置、HTTP 分页、软删除和 Worker。Meilisearch 语义与混合搜索、批量索引设置已通过真实服务验收。Meilisearch 普通、分页和流式模型命中元数据已实测，Scout Typesense 文本、语义、混合查询、节点切换和分组已通过真实服务验收，Scout Turbopuffer 文本搜索已通过本地 HTTP 契约验收，Scout Turbopuffer 向量、混合搜索、距离元数据和重试已通过本地 HTTP 契约验收。Scout Algolia 文本搜索已通过本地 HTTP 契约验收。Algolia 主机回退、读写超时和限流重试已通过本地双端点验收。Turbopuffer 与 Algolia 托管服务待授权密钥。 [Scout Algolia 主机回退验收](audits/02-04/README.md#lr-05-scout-algolia-主机回退与超时) [Scout Algolia 验收](audits/02-04/README.md#lr-05-scout-algolia-文本搜索) [Scout Turbopuffer 向量验收](audits/02-04/README.md#lr-05-scout-turbopuffer-向量混合查询与重试) [Scout Turbopuffer 验收](audits/02-04/README.md#lr-05-scout-turbopuffer-文本搜索) [Scout Typesense 节点与分组验收](audits/02-04/README.md#lr-05-scout-typesense-节点与分组) [Scout Typesense 向量验收](audits/02-04/README.md#lr-05-scout-typesense-向量与混合搜索) [Scout Typesense 验收](audits/02-04/README.md#lr-05-scout-typesense-文本搜索) [Scout 命中元数据验收](audits/02-04/README.md#lr-05-scout-模型命中元数据) [Scout 语义搜索验收](audits/02-04/README.md#lr-05-scout-meilisearch-语义搜索与批量索引设置) [Scout Meilisearch 验收](audits/02-04/README.md#lr-05-scout-meilisearch-文本搜索) [Scout 索引管理验收](audits/02-04/README.md#lr-05-scout-索引管理命令) [Scout 全文与 trigram 验收](audits/02-04/README.md#lr-05-scout-全文选项和-trigram) · [Scout 数据库向量验收](audits/02-04/README.md#lr-05-scout-数据库向量引擎) · [Scout 数据库文本验收](audits/02-04/README.md#lr-05-scout-数据库文本引擎) [Scout 模型引擎选择验收](audits/02-04/README.md#lr-05-scout-模型引擎选择) · [Scout 原始分页验收](audits/02-04/README.md#lr-05-scout-原始分页) [搜索结果读取验收](audits/02-04/README.md#lr-03-数据库搜索结果读取) · [模型搜索字段规则验收](audits/02-04/README.md#lr-03-模型搜索字段规则) · [搜索范围及关系验收](audits/02-04/README.md#lr-03-数据库搜索范围与关系预加载) · [搜索索引与文档验收](audits/02-04/README.md#lr-03-声明式搜索索引与文档) · [搜索同步验收](audits/02-04/README.md#lr-03-模型写入与手动索引同步) · [自定义引擎读取验收](audits/02-04/README.md#lr-03-自定义搜索引擎读取) · [搜索队列验收](audits/02-04/README.md#lr-03-搜索索引队列同步) · [Artisan 索引命令验收](audits/02-04/README.md#lr-03-artisan-搜索索引命令) · [Meilisearch 验收](audits/02-04/README.md#lr-03-meilisearch-文本搜索) · [Typesense 验收](audits/02-04/README.md#lr-03-typesense-文本搜索) · [Turbopuffer 验收](audits/02-04/README.md#lr-03-turbopuffer-文本搜索) · [应用向量验收](audits/02-04/README.md#lr-03-应用向量与-meilisearch-语义搜索) · [数据库向量验收](audits/02-04/README.md#lr-03-数据库向量存储与排名) · [Typesense 向量验收](audits/02-04/README.md#lr-03-typesense-向量与原生嵌入) · [Turbopuffer 向量验收](audits/02-04/README.md#lr-03-turbopuffer-向量与原生嵌入) · [Meilisearch 原生嵌入验收](audits/02-04/README.md#lr-03-meilisearch-原生嵌入) · [自定义向量引擎验收](audits/02-04/README.md#lr-03-自定义向量引擎)

LR-04 Workflows 已核对固定上游的声明、运行、存储、恢复与测试入口。三语队列教程登记现有支持范围。应用迁移宏及五表创建、回滚已通过三库实际 Artisan 与三语文档验收。具名存储配置已通过 HTTP、Artisan 和启动失败验收，内存 Store 的租约、token 和日志已初步通过 HTTP 与公开契约验收，具名解析和自定义工厂的 HTTP 消费者已通过，数据库 Store 的创建、读取、领取、日志、续租、释放、等待及恢复值已通过三库，数据库 Store 完整 trait 与默认驱动、查询和终态操作已通过三库，公开运行快照、等待查询、取消事件和类型化 token 已通过 HTTP 消费者验收，Artisan 的 list/show/cancel/prune 已通过内存 Store 实际命令验收，运行状态机初步通过 HTTP 消费者的步骤重放、等待恢复及终态事件验收，公开启动、类型化恢复及 SQLite Artisan Worker 已通过实际消费者验收，失败重试与丢失唤醒恢复已通过 SQLite Artisan Worker 验收，事务内启动与恢复的提交和回滚已通过 SQLite HTTP 与 Artisan Worker 验收，声明宏与类型化依赖注入已通过 HTTP 与 SQLite Artisan Worker 验收，启动上下文持久化及恢复隔离已通过 SQLite HTTP 与 Artisan Worker 验收，具名休眠、等待超时和 Inbox 提前投递顺序已通过 HTTP 与 Artisan 恢复命令验收，Scheduler 逾期恢复及 SQLite 真实延迟队列已通过实际 Artisan Worker 验收，SQLite、MySQL 和 PostgreSQL 的独立 Worker 正常退出与重新启动已通过实际跨进程验收，三库异常退出、真实租约过期和并发 Worker 恢复已通过实际验收，默认签名恢复路由已通过 HTTP 消费者验收，自定义响应及有效期已通过 HTTP 消费者验收，启动测试替身及事务、应用隔离已通过 HTTP 消费者验收，应用级工作流测试入口及替换、睡眠、重试、恢复和终态断言已通过实际消费者验收，Queueable 工作流模型恢复、启动替身与模型边界已通过三库实际消费者验收，Queueable 派生编译诊断已通过实际编译消费者验收，自定义恢复路由参数与类型化抽取通过 HTTP 消费者验收，默认注册名称与失败钩子注入已通过 HTTP 消费者验收，确定性约束及显式重试时间已通过应用测试运行器验收，唯一启动、自动 token 和终态清除已通过内存 Store 实际消费者与 Artisan 验收，对应数据库路径已通过 SQLite、MySQL 和 PostgreSQL 实际消费者验收，原生 Job 类型化运行入口已通过 HTTP 消费者与既有队列回归，Job 属性宏和同步派发已通过实际 HTTP 消费者和三语文档验收，持久化任务、事务及失败钩子已通过三库独立 Worker 验收，动态任务中间件已通过实际消费者和三语验收，函数中间件属性宏已通过编译诊断、实际消费者及三语验收，任务去抖最新 ID 已通过独立 Worker 与三语验收，最大等待、回滚、入队拒绝及同步派发已通过三库独立 Worker 消费者验收，文件缓存读写故障及被替代的重试任务已通过三库独立 Worker 消费者验收，中间件释放任务时保留最大等待窗口已通过三库实际消费者与三语验收，类型化任务链的单任务、元组、迭代器及链式去抖已通过三库 Artisan Worker 和三语验收，类型化 Attempt 动态链编辑、释放与编码失败已通过三库实际 Artisan Worker 和三语验收，类型化链终态回调及模型恢复已通过三库独立 Worker 与三语验收，类型化批次基础派发、事务与三类终态回调已通过三库 Artisan Worker 与三语验收，批次内类型化任务链的正常推进、独立队列与非法延迟已通过三库 Artisan Worker 和三语验收，类型化批次成员表、取消和允许失败的终态结算已通过三库实际 Artisan Worker 和三语验收，失败成员重试、恢复链步骤及成员表清理已通过三库 Artisan Worker 和三语验收，Attempt 动态新增批次成员及释放时取消已通过三库 Artisan Worker 和三语验收，链首与中间批次、空批次续链已通过三库 Artisan Worker 和三语验收，链内批次失败、允许失败和手动取消已通过三库 Artisan Worker 和三语验收，嵌套批次正常结算与父批次进度已通过三库 Artisan Worker 和三语验收，嵌套子批次失败后父批次结算与原始错误消息已通过三库 Artisan Worker 和三语验收，嵌套手动取消、父批次终态及回调已通过三库 Artisan Worker 验收，独立批次成员四进程并发结算和单次完成回调已通过三库 Worker 验收，动态链成员登记、前序 Worker 异常退出恢复、已结算成员重复交付、跨数据库与 Redis 子批次派发确认中断及成功、失败和取消子批次终态回调与续步恢复均已通过三库实际消费者验收。QueueFake 任务派发、选择性替换、模型快照、事务边界、批次查询与取消、任务链及回调断言、跨应用隔离与 Artisan 消费者均已实测，RunsJobs、TestJob、TestJobResult 和 TestCallback 的基础执行、批次副作用、模型恢复及缺失策略、错误类型、中间件及上下文隔离均已通过实际消费者验收，继续剩余队列公开契约与 LR-04 其他服务。类型化事件队列监听器及 Queueable 模型恢复、同步监听器注入、HTTP 与事务时机、同步监听器属性宏及显式 crate 发现、队列函数及 impl 属性宏的独立 Worker 处理，以及监听器延迟、去抖、注入、中间件和失败钩子均已实测，默认 app 发现和 with_events Builder 回调顺序已通过实际 HTTP 与事件清单回归，事件属性及派生宏编译诊断、后台派发事务边界与关闭超时均已通过专项消费者验收，真实 HTTP／Artisan 进程的后台等待及日志上下文已实测，后台监听器错误及 panic 原始诊断已通过异常处理消费者验收，正常 HTTP 服务共享关闭时限已通过实际进程验收，维护预渲染入口也已通过真实共享关闭期限验收，类型化广播派生、频道模板及即时／队列派发已实测，PendingBroadcast 选项、默认队列及 HTTP Socket ID 已实测，启停 Inertia feature 的实时属性广播已实测，类型化 EventFake 的事务、后台派发、类型选择、嵌套恢复和广播拦截已通过实际三库及 SQLite／Redis 完整回归，EventFake 的 HTTP／Artisan 跨应用隔离、非顺序释放、断言诊断和谓词重入已通过实际消费者验收，类型化 BroadcastFake 的广播元数据、真实监听器、事务提交与回滚、无投递、连接异常及嵌套恢复已实测，具名频道公开发送入口、事务提交与回滚、真实 HTTP Socket ID 和 Artisan Worker 投递已通过实际消费者验收，BroadcastFake 已通过独立应用、并发 HTTP、非顺序释放和 Inertia feature 组合验收，广播连接在派发时校验与固定，模型频道占位使用自定义路由键、私有字段及广播声明诊断已通过实际消费者和宏测试，类型化广播条件、载荷错误、驱动错误与本地监听器执行顺序已通过实际消费者回归，Task 的进程内有界并发、组合宏、非阻塞等待与 HTTP 504 超时已通过实际消费者，Task::background 的 HTTP 消费者、错误报告、关停等待与 503 拒绝已通过，后台事件的实际 HTTP／Artisan 进程回归通过，Ticks 注册、依赖注入、具名执行及无效间隔和缺失服务的启动拒绝已通过，HTTP 周期任务、Host、互斥周期及关停最终执行已通过真实进程，后台事件 HTTP／Artisan 回归通过，终端 Worker 与启用 with_ticks 的命令周期执行、Host 和关停最终执行已通过真实独立进程，进程原生 Process builder、应用路径与字面参数、结果成功判断已通过真实消费者，原生 ProcessFake 的应用隔离、嵌套恢复、命令引号、序列及超时失败已通过进程消费者和三语文档验收，原生 RunningProcess 的单次异步输出流、PID 保留、Unix 信号及 Artisan 实际 HTTP／CLI 回归已通过，原生 ProcessResult、ProcessFailed 与 ProcessTimedOut 已通过进程及应用错误转换消费者验收，原生 Process、Invocation 和进程替身的 Debug 公开契约及环境值和输入隐去已通过消费者验收，原生安静模式、流式输出、空闲超时及启动失败上下文已通过消费者验收，原生输出流及回调的 UTF-8 跨块字符和最终残留字节已通过真实进程消费者验收，原生进程错误调用位置已通过消费者验收，原生进程日志及运行任务上下文已通过消费者验收，原生进程替身已通过独立 HTTP 应用并发隔离验收，后台后代进程不会延迟正常返回，异步 booted 启动钩子、应用进程及失败门禁已通过消费者验收，继续剩余平台与进程契约。 [Workflows 账本](audits/06-04/lr-04-workflows.md)

LR-04 原生 Context 的公开与隐藏字段、类型化读取和捕获作用域已在 WSL2 通过 HTTP、日志与任务消费者及三语验收。原生 `once`、`once_for` 通过 HTTP、应用作用域、并发取消和 panic 重试以及任务回归，属性宏及捕获变量编译负例已通过。Application::scope 独立生命周期及 HTTP 捕获作用域往返、数据库默认连接和 RunsJobs 回归已通过，独立 Artisan／SQLite Worker 与跨应用专项已通过，应用部件按其实际公开入口及最终平台组合继续验收。 [原生 Context 验收](audits/06-04/lr-04-workflows.md#原生-context-数据与作用域)

LR-04 原生字符串 trait 的 44 个方法、五个生成函数及 Prelude 已通过 WSL2 HTTP、既有字符串回归和三语验收，macOS 与最终组合待复验。 [字符串验收](audits/07-01/README.md#lr-04-rust-原生字符串)

LR-04 原生 Decimal 两个类型与公开方法、转换和运算已逐项核对，补齐 f32 反序列化并通过 HTTP、数值规则及三语回归。 [Decimal 验收](audits/07-01/README.md#lr-04-原生-decimal)

LR-04 原生短信直接发送、E.164 和具名 profile 已通过 HTTP、供应商协议回归及三语验收，原生队列已通过事务及独立 SQLite Worker 验收，应用级 Fake、已校验消息和队列断言通过事务及跨应用回归，Telnyx 驱动及稳定消息 ID 已通过回环 HTTP 协议验收，Telnyx 独立 Worker 重投递及幂等状态实测通过，发送方默认值优先级和应用上下文外调用已通过专项测试，真实供应商与最终平台继续验收。 [短信验收](audits/06-06/README.md#lr-04-原生短信直接发送)

LR-04 原生 Lottery 已通过实际 HTTP 应用级抽样、会话清理顺序及三语文档验收，固定 feature flag 消费者已通过 SQLite、MySQL 和 PostgreSQL，macOS 本机复验待执行。 [抽样验收](audits/07-01/README.md#lr-04-应用级概率抽样)

LR-04 原生 UTC 时钟、Jiff 导出、Dates 日期辅助 trait、ExactDuration、Moment 和应用原生时间位移已通过实际 HTTP 与既有时间位移测试。队列派发、任务链、任务释放、任务超时与退避参数、邮件及通知原生时间参数通过三库与 Worker 验收，Blade 日期辅助入口通过实际 HTTP 渲染，缓存 TTL、锁原生时间参数和应用时钟控制过期已通过文件与三库实测，Redis 服务端过期和原生时间命令通过真实 HTTP 验收。HTTP 超时及类型化 CacheHeaders 原生时间参数通过实际 TCP 和 Inertia 页面验收，Process 原生超时及停止宽限通过实际子进程和进程池验收，调度互斥租期通过 Redis 与 Artisan 验收，UTC 时间窗口、分钟、小时、星期和日历频率通过实际 Artisan、调度组及三语文档验收，SSE 原生保活及应用日历通过流式 HTTP 响应验收，文件系统临时链接原生时间通过实际本地 HTTP 和 SeaweedFS 4.53 S3 上传下载验收。相对重试期限和释放前期限预判已通过三库与 Worker 初验，Redis、Beanstalkd 与 ElasticMQ SQS 重投递已复验，显式重试已通过三库，批量派发已通过三库、Redis、Beanstalkd 与 ElasticMQ SQS，托管 AWS 待专项复验，继续核对其余时间参数及外部缓存驱动专项。 [时钟验收](audits/07-01/README.md#lr-04-原生-utc-时钟)

LR-05 Fortify API 预设的根路径已通过真实 HTTP 和完整用户套件回归。资料、密码和双因素管理重合的账户路由由 API 处理，仍支持单独配置的 Fortify 地址和邮件落地。 [用户套件账本](audits/user-auth-starter/README.md#lr-05-api-预设的根路径与-fortify-装配)

LR-05 Socialite 已在实际 TCP HTTP 上通过 Inertia 授权跳转、普通浏览器跳转及 OAuth1／OAuth2 回调的回归。三语站点已验。接续固定 Laravel Rust 的 `auth::social` 原生入口、类型化配置和驱动，Microsoft 与真实供应商验收仍待完成。 [Socialite 验收](audits/02-04/README.md#lr-05-socialite-的-inertia-授权跳转)

Socialite 的类型化配置、供应商名称和原生 OAuth2 已通过 HTTP、Artisan 与三语验收。Google／Microsoft OIDC 及 `Tokens::id_token()` 已通过实际应用路由、供应商 HTTP 替身和签名夹具验收。`social::fake()` 已通过 HTTP 验证应用隔离和释放恢复。OAuth2 回调返回的令牌已通过 SQLite、MySQL、PostgreSQL 的密文写入、类型化读回及损坏数据验收。真实供应商登录待测试账号。 [令牌加密持久化验收](audits/02-04/README.md#lr-05-socialite-令牌加密持久化) · [原生测试替身验收](audits/02-04/README.md#lr-05-socialite-原生测试替身) · [原生 OIDC 验收](audits/02-04/README.md#lr-05-原生-google-与-microsoft-oidc) · [原生授权验收](audits/02-04/README.md#lr-05-socialite-原生-oauth2-授权与回调) · [配置验收](audits/02-04/README.md#lr-05-socialite-类型化-oauth-客户端配置) · [供应商名称验收](audits/02-04/README.md#lr-05-socialite-的类型化供应商名称)

LR-06 已核对固定 67 章的三语实际目标，并修复繁中配置章节的本地化链接。现有浏览器脚本已覆盖正文指向其他导航章节的片段。逐章 API 和真实示例仍按所属批次验收。 [三语导航账本](audits/laravel-rust-navigation.md)

LR-03 Faker 原生日期区间已通过实际 HTTP、SQLite 工厂持久化和三语文档验收。 [工厂验收](audits/02-04/README.md#lr-03-faker-原生日期区间)

## 专项与外部条件

Sightengine、腾讯云和阿里云签名回调已在 WSL2 通过 SQLite、PostgreSQL 和 MySQL 配独立 Redis 的 9 组联合验收。覆盖断连接收、延期、补派、Worker 关联及原任务确认，三家默认同库队列的 SQLite 回归和三语浏览器检查也通过。实际供应商回调继续按 CM-04 验收。 [独立队列验收](audits/content-moderation/README.md#signed-callback-redis-recovery)

| 专项 | 接续条件 |
| --- | --- |
| Webhook 与内容审核 | 内容审核回调依赖 Webhook 的可靠接收与待关联恢复。回调关联按应用、租户、供应商和账号隔离。腾讯云与阿里云补验 MySQL、PostgreSQL 数据库队列以及 SQLite 配独立 Redis 的断连恢复，共六组实际 HTTP、Artisan 和 Worker。公开 HTTPS 真实回调与跨主机共享后端继续跟踪。 [回调复验](audits/content-moderation/README.md#腾讯云和阿里云回调的数据库与队列复验) · [Webhook 账本](audits/webhooks/README.md) · [内容审核账本](audits/content-moderation/README.md) |
| AI SDK 与模型网关 | S15 已通过 Windows 应用 Debug 和 Release 后台广播验收，G22 本地兼容路径已核对。G04 本地后台流续读与结算已有三库证据。继续核对生产上游的过期信号、报价、账单与共享资源归属。 [E07 交接](todo.md#e07-ai-handoff) · [专项待办](audits/ai/todo.md) |
| Tinker | 冻结候选 `5af36abe7` 的 Windows x64 标准 Release 通过公开应用模型、真实 Evcxr、命令允许清单、SQLite 跨输入事务和 ConPTY。目标平台及分发条件继续随发布范围核对。 [候选验收](plans/tinker-native-repl.md#windows-standard-release-lockfile) |
| Pulse、Telescope、Horizon | Pulse 的 Recorder／Livewire、Telescope 的 Watcher／异步来源及 Horizon 的目标 Redis、故障转移和服务管理器继续按账本。 [观测交接](todo.md#observability-handoff) · [扩展账本](audits/extension-parity.md) |
| PCRE2、语言审校与真实供应商 | PCRE2 等上游具备等价规则后再替换补丁。运行时 18 语已有技术验收，母语编辑审校待审。真实支付、登录、投递、云服务、机器翻译与 New Relic 需授权凭据及目标环境。 [PCRE2 待办](todo.md#laravel-对齐后续边界) · [18 语验收](audits/03-07/localization-18-locales-2026-11-23.md) · [真实服务待办](todo.md#external-acceptance) |

## 发布与操作约定

- REL-V01 等固定提交、锁文件、最低支持工具链、feature 和部署依赖后执行。原生 Linux x86_64 需可用的隔离主机和 Docker 权限。最终 Windows 矩阵仍需验证标准制品、服务管理器自动拉起和无编译工具链的安装环境。其他正式目标所需的域名、证书、账号及分发批准见[发布条件](todo.md#平台与发布条件)和[组合制品接续](todo.md#webhook-recovery-handoff)。
- Compose 结构、默认及历史九扩展的 `x86_64-unknown-linux-gnu` 依赖图已在 `a9641d861` 预检。WSL2 随后用项目内 Rust 1.95.0 工具链编译并执行 LR-02 定向消费者。当前 Docker 套接字和目标原生主机权限仍缺。 [REL-V01 预检](audits/08-04/docker.md#rel-v01-preflight)
- 临时快照、日志与独占 Cargo 缓存使用项目内 `target/tmp/`，按构建守卫和 32 GB 停线规则执行。旧证据的临时路径可能已回收，按账本核对固定提交及可重跑入口。 [构建产物管理](conventions.md#构建产物管理)
- 每批登记实际平台、源码和上游 SHA、feature、执行结果及剩余边界，更新所属账本及待办。验收后仅提交本批，保留协作者改动。推送、发布和部署需当次授权。 [Git 操作](conventions.md#git-操作)

## 历史验收入口

- [逐批交接历史](audits/handoff-history-2026-12-03.md)保留 LR-01、LR-02 已提交子批、Artisan／Controllers／URL／Validation 教程、旧平台与组合制品验收，以及上次交接中的实际证据和历史限制。
- [已完成待办](audits/completed-todo.md)与[已完成计划](plans/archive/README.md)按事项提供专项入口。原交接的[已完成范围索引](audits/handoff-history-2026-12-03.md#已完成范围的接续入口)包含模型字段、Blade、支付、本地化和其他历史验收。
