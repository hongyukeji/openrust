# 项目待办

集中列出已发现的未完成事项及条件性后续；已完成范围和验收边界见[当前交接](current.md)及对应主题记录。本页不是全框架审计已经结束的声明，接手时仍须按最新源码和逐项账本核对。

2026-12-02 起，接续任务优先按 Laravel Rust 核对应用骨架、框架接口和可观察行为，并以 Laravel PHP 补充 Rust 上游未覆盖或未定义的部分。历史验收以各批次记录当时的来源为准。 [上游参考](conventions.md#上游参考)

## Laravel Rust 对齐开发与接续

本轮按[对齐开发方案](plans/laravel-rust-alignment.md)实施。macOS 用于当前开发及本机验收，Linux 64 位用于生产验收，Windows 原生实测放到发布阶段。各批登记实际 SHA、承接范围和平台，已有专项沿各自范围推进。

主线按 LR-01 至 LR-06 排序。各批依赖以受影响的公开契约或实际消费者为单位，依赖已稳定的工作可以并行。专项优先处理会阻塞其他功能的接缝，其余继续沿各自账本推进。每项关闭时登记 OpenRust 与固定上游 SHA、公开入口、差异裁决、实测命令、平台、feature、结果和剩余条件。按[验收清单](conventions.md#验收清单)运行适用检查并单独本地提交。

### 1. LR-01 骨架、容器与运行入口

- [x] **P0 macOS 初始化与进程入口**。以干净源码和隔离 MySQL／Redis 验证 `init:full` 首装、幂等重跑、单机和双副本、任务与迁移恢复；源码和独立制品已通过 HTTP 探活、Artisan 帮助及路由命令、错误退出和关停。直接传命令、运行时与 dotenv 时序的差异留在账本接续裁决。[P0 验收记录](audits/00-02/lr-01-health-routing.md#p0-macos-初装与实际进程入口)
- [x] **P1 容器公开契约**。公开解析、类型化注册、配置段、生命周期、覆盖顺序和错误传播通过独立集成消费者，已验证 HTTP、Artisan、普通 SQLite Worker 与硬隔离 Worker。惰性启动、取消等待、服务和套件发现均有实际证据。[P1 验收与差异](audits/00-02/lr-01-macos-container.md)
- [x] **P2 默认骨架与实际消费者**。macOS 干净骨架和独立套件宿主通过 HTTP、Artisan、默认关闭及显式启用、资源发布、缓存前后配置和路由、SQLite 迁移与回滚、探活及关停。应用和测试 Prelude 接入三语。完整上游 Prelude 尚涉及 HTTP／模型／视图等后续入口，Inertia、频道范例及编译嵌入 Schema 差异见 [P2 验收](audits/00-02/lr-01-macos-skeleton.md)。

LR-01 保留显式 Artisan 和现有 `Application::scope(Future)`，跨子系统 Registrar 访问器与聚合发现随对应领域继续核对。后续主线按计划进入 LR-02，Linux 64 位生产验收与 Windows 发布验收归 REL-V01。

### 2. LR-02 HTTP、认证、验证与测试

- [ ] **依赖与范围**。先用 LR-01 已验的路由装配、内核和服务解析。核对路由处理器及参数绑定、URL 与重定向、中间件、请求／响应、Cookie、Session、CSRF、认证与授权、Validation、`TestResponse`；旧验证及断言余项按固定 Rust 源码和测试重新裁决。
- **验收标准**。以应用 HTTP 和公开测试消费者覆盖成功、验证失败、未登录与无权、会话隔离，以及 JSON、Cookie、路由重定向及其参数断言。共享 Session／Cookie 或路由装配有改动时，回归认证入门套件与既有控制器。
- [x] 路由文件累加及无组入口。核对 `Routing::web`、`api`、`routes` 的声明顺序、默认组、自定义 API 前缀与错误传播。[路由验收](audits/00-02/lr-02-routing.md)
- [ ] **路由组公开契约**。链式前缀、域名、中间件、按类型排除及组级模型绑定已通过。继续复验裸组、Head 元数据与兼容入口。[路由验收](audits/00-02/lr-02-routing.md#链式路由组)
- [ ] **类型化路由处理器**。单个 `Params<T>`、请求具名解析和请求部件抽取通过。CurrentRoute、HandlerId 和应用路由表消费者也通过。按处理器生成普通 URL、签名链接与重定向已通过。跨段通配符和链接回访已通过。参数、服务和类型化配置组合已通过。 路由处理器诊断已通过真实处理器和五种编译拒绝验证。手动 `RouteModel`、`Bound<T>` 与按需查找已通过，模型属性宏和隐式关联绑定继续核对。同一方法的逐段特异性、域名与后备优先级已通过真实 HTTP 和路由缓存。继续核对跨方法选择、正文及自定义抽取器、普通参数的编码斜杠。[路由参数](audits/00-02/lr-02-routing.md#类型化路由参数)
- [ ] **类型化认证**。`Authenticated<U>` 与 `Request::user_as` 已在守卫、Web 会话和 Sanctum 真实消费者通过验收。登录页与首页标记、浏览器回访和显式地址优先已验收。邮箱验证和重置密码页面已通过邮件链接和 TCP 回访。`Auth<U>` 的身份读取、凭据验证、登录与登出已实测。类型化策略与当前密码检查已通过实际请求。`with_auth` 声明会话守卫及编译期模型已通过三库和真实配置缓存验收。认证页面的显式 crate 发现经独立包、HTTP 和实际 Artisan 验收。类型化密码更新、凭据失效、主库读取和并发条件写入已通过三库与真实 HTTP。数据库和内存旧会话主动回收已通过三库、加密会话、混合守卫及清理失败验收。类型化密码哈希与记住登录令牌已通过三库、实际 HTTP 和编译负例。类型化用户身份与 Authenticatable 派生已通过真实守卫和三语 HTTP。类型化自定义用户提供器已通过三库、实际配置缓存和 HTTP。继续核对借用型输入组合和原生模型装配。[认证验收](audits/00-02/lr-02-authentication.md) 原生邮箱验证派生、类型化路由保护、签名、队列邮件和自定义提供器写入均已验收。HTTP 启动已校验验证页面配置，独立 Artisan 仍可执行。验证邮件独立视图已通过实际投递与覆盖验收。原生模型提供器依赖 LR-03 类型化模型和持久化钩子，待联合验收；类型化 MailFake 载荷读取归 LR-04 邮件契约跟踪。类型化请求守卫、每请求按类型的身份缓存和三库跨账号写入防护已验收。
- [ ] **类型化验证**。独立 `Validate`、`Json<T>`、`Valid<T>`、借用版 `ValidRequest<'_, T>`、类型化请求门面、基础输入宏、Serde 输入名称与别名、命名表单与 `InvalidInput`、具体输入字段大小写转换、基础 `Query<T>`、三态字段、嵌套输入、集合及原始计数规则、声明式消息、多项解码错误、枚举及类型化 ID 通过验收。策略注解支持显式绑定和按需路由模型，已通过实际 HTTP 验收。请求规则可以读取按需模型。已验收 `Rules` 的同字段追加、混合规则元组、显示名、可空、可省略、独立验证及请求流式钩子。`Rules` 的嵌套对象、逐项规则、映射、可空项、项目标签和运行期别名已验收。`Rules::invalid/item_invalid` 的形状错误文案已验收。继续核对子类型别名及动态钩子与类型解码错误的顺序。明确命名表的 `exists/unique` 声明、Rust 字段名推断和查询过滤已在三库实测。类型化模型列、命名连接、字段兼容及程序化表规则已在三库验收。忽略用户及路由模型已通过三库 HTTP、访客、空值和 404 验收。请求相关过滤已通过绑定模型主键、条件组合、列表和三库 HTTP 验收。数据库规则构造器消息和类型错误已在三库验收。原生异步自定义规则及旧契约已通过实际 HTTP 和三库验收；字面错误、字段与相邻标签、泛型和逐项自定义规则表达式已通过真实请求验收。完整输入视图继续对账。策略注册、定制解码及完整规则仍待核对。类型化请求填充、创建和现有记录更新已在三库验收；模型生成列、通用更新宏和高级写入跟随模型契约继续对账。已复验声明式字符规则、前后缀、位数、嵌套字段关系和拒绝候选。类型化声明的数字、布尔、枚举、UUID 和原始标量文本候选已验收。程序化候选继续使用既有严格 JSON 契约，固定版差异单列。 数值规则已通过，JSON 浮点相邻值已复验。精确 Decimal 类型、独立运算、表单、JSON 字符串和有限范围内的类型化 JSON 数字原文已验收。继续核对超范围 JSON、其他直接解码入口和数据库写入。 日期、时间戳、三种 IP 地址、UUID 和 ULID 字段的隐式格式已通过 HTTP 及三语消费者验收。 URL、UUID、地址及 Rust 正则声明已验收。邮箱默认声明对齐固定 Rust，RFC 和扩展模式继续兼容。旧 builder 的名字差异继续对账。 基本字段存在、接受、同对象 Rust 字段引用和条件声明已验收。继续核对程序化条件 builder 与已有同名入口的契约。类型化密码策略、字段覆盖和当前密码声明已实测。密码类型、72 字节上限和声明字段的 HTTP 旧输入保护已验收。程序化密码规则的早停、别名和集合旧输入保护已验收。真实 multipart 的单个、可选、别名及列表文件已通过类型化解码与 HTTP 存储验收。原生文件规则已通过内容签名、集合、文件名及每个文件大小的真实 HTTP 验收。已构造文件的独立验证已通过无请求和真实 multipart 解析后验证。[验证验收](audits/00-02/lr-02-validation.md)
- [ ] **HTTP 测试应用与异常响应**。默认 `TestApp` 语言已验收。已修复显式 JSON 策略被 API 默认覆盖的问题，默认 API、显式 HTML 与会话跳转已通过。TestResponse 的 `header`、`text`、`cookie`、响应头及 Cookie 存在、点路径计数与重定向目标已验收。会话值读取、类型谓词、命名表单和错误文案断言已验收。处理异常和报告的类型断言已验收。视图自身绑定、类型谓词和实际片段断言已验收。JSON 分层断言已验收。会话测试的认证身份和数值状态码断言已验收。正文流失败、部分正文及旧错误回退均已验收。视图自身 JSON 读取消费者已验收。处理器重定向和签名断言已验收。字符串 Cookie 和附件断言已通过明文、加密、失效 Cookie 及 Unicode 文件名验收。应用级测试请求的方法、请求头、来源、IP、JSON／表单／原始正文与流失败已验收。Cookie 回传与同源重定向已验收，会话预设、模拟身份和克隆后的并发会话已通过数组、MySQL 和 PostgreSQL 驱动。测试请求克隆与调试输出已验收；multipart 附件、严格序列化 JSON 子集／完整／相似匹配及视图自身绑定比较已验收。测试属性宏的独立单元、显式与默认工厂已验收；已验收测试工厂环境与构建器覆盖。根骨架默认工厂已验收，自动迁移每应用的 SQLite 内存库并在测试后回滚。测试 Faker 的按名默认种子及显式覆盖已验收。已验收测试事务内的构建器播种和按需播种。普通 HTML Head 断言、应用配置和路由级 Blade 渲染已验收。继续核对服务器数据库自动刷新、编译期 Seeder、seed_once、调用图去重及 Head 套件、资源路由、游标和 Inertia 入口。[HTTP 测试](audits/00-02/lr-02-http-testing.md)

### 3. LR-03 数据库、模型、Redis 与搜索

- [ ] **依赖与范围**。依赖 LR-01 的配置、迁移与驱动装配。先核对 Query Builder、Schema、事务、迁移与种子，再核对模型关系、工厂、类型转换、分页、Redis 和搜索。保留应用模型、Repository、Service 的职责；数据库搜索与 Scout 的接口接缝交 LR-05 合验。
- **验收标准**。公开消费者验证 SQL 与参数、迁移及回滚、事务和锁、模型读写及关联加载、分页边界、索引更新和搜索结果。共享数据库变更覆盖 SQLite、PostgreSQL 18、MySQL 8.4，Redis 路径使用独占 Redis 8；驱动专属行为按对应方言验收。

### 4. LR-04 核心服务与运行生命周期

- [ ] **依赖与范围**。依赖 LR-01 的配置、容器和进程入口。涉及事务、共享状态或持久化任务时使用 LR-03 对应契约。按调用链核对缓存、存储、事件、队列、调度、广播、通知、邮件、Slack、短信、HTTP 客户端、进程、哈希／加密、日期／字符串／Lottery、错误／日志／Tracing 和渲染。先确定 Context、Task、Workflow、Inertia、Head 的本地对应和缺口。
- **验收标准**。从应用、独立 Worker 和 Scheduler 验证提交后派发、重试、失败恢复、作用域隔离及正常关停。共享缓存按 Redis、database、file 覆盖；视图及前端入口验证真实渲染响应和所支持的协议；持久任务覆盖暂停、恢复和重复执行。

### 5. LR-05 可选扩展

- [ ] **依赖与范围**。依赖 LR-01 的包发现与资源发布。分别用 LR-02 的身份和 HTTP、LR-03 的模型和搜索、LR-04 的上下文和广播／队列契约支撑相应包。第一轮处理 Reverb、Scout、Pennant、Socialite，其余扩展按[专项优先级](#专项开发优先级)及各自账本收口。
- **验收标准**。逐包核对公开类型、配置和消费者，验证 feature 关闭、单独和相关组合启用，检查资源发布、配置缓存及迁移。从 HTTP、Artisan、Worker 或协议客户端运行适用路径，覆盖鉴权失败、状态隔离、错误传播和恢复；保留外部服务未验项。

### 6. LR-06 三语文档与交付准备

- [ ] **依赖与范围**。三语导航已按固定 Rust 章节重排。随 LR-01 至 LR-05 逐项记录实际行为，对照固定 Rust 的 67 个入口标注同等、部分对应、Rust 适配或缺口；沿用现有页面路径和项目扩展文档。最终交付组合依赖适用批次闭合。
- **验收标准**。简中、繁中和英文的章节、命令、配置与支持边界一致。运行相关教程与生成模板，完成三语内容、链接、站点构建和浏览器检查；固定提交、锁文件、目标和 feature 后进入 [REL-V01](#平台与发布条件)。

LR-01 已在 Windows x64 核对健康路径冲突、路由配置闭包、探活中间件顺序及独立进程的启动与基本关停。standalone Artisan、TCP GET／HEAD、错误配置退出和 Windows 关停实测通过。继续核对应用装配、公开容器和包发现，发布组合及运行中任务排空留在 REL-V01。[路由契约与消费者验收](audits/00-02/lr-01-health-routing.md)

LR-01 的配置驱动命令注册已接入 Artisan，按上游顺序支持应用命令覆盖同名套件命令。[命令注册验收](audits/00-02/lr-01-command-registration.md)

LR-01 的应用服务注册顺序和同类型覆盖已通过 HTTP、Artisan 与构建器生命周期回归。继续核对编译期发现及套件装配。[应用服务注册验收](audits/00-02/lr-01-container-registration.md)

LR-01 的套件发现与资源发布已通过启用和关闭的独立宿主验收。应用服务的编译期发现、实际扩展组合和发布矩阵继续按对应批次推进。[套件发现验收](audits/00-02/lr-01-package-discovery.md)

LR-01 已支持 Form Request 混合注入、派生配置段、内建配置段替换及缓存往返、工厂容器借用和 HTTP 错误状态派生。[服务工厂发现验收](audits/00-02/lr-01-service-discovery.md)

LR-01 根应用独立制品已通过配置缓存、初始化预检、启动边界及三库迁移复验。macOS 完整 `init:full` 已随 P0 通过，最终发布组合按 REL-V01 复验。[根应用独立制品复验](audits/00-02/lr-01-health-routing.md#根应用独立制品回归)

历史平台验收可按固定源码、依赖与制品追溯。Windows 原生构建守卫曾在 `4140038ae8402813d2e28b069480fbf51a7cc57e` 上通过 PostgreSQL／MySQL 生命周期、失败码、CTRL+BREAK 和并行实例隔离检查。Webhook、Telescope 与组合制品的目标验收见[顺序 2–10 交接](#webhook-recovery-handoff)及[观测扩展交接](#observability-handoff)。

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

## 用户认证入门套件

- [x] **API-A01 完整用户套件（本地契约已闭合）**：A01-01至05实现及本地可控验收完成，证据／清理与外部发布条件见[最终记录](audits/user-auth-starter/README.md#a01-final-closure)。真实供应商、实体设备及完整部署矩阵单列；不推送／发布。

## 语言标识统一迁移

- [x] **BCP 47 本仓迁移与旧数据升级范围已核对**。本地配置已更新。框架尚未发布，用户确认没有需要迁移的旧数据，旧数据脚本已在 `4c99c8341` 移除。全新安装的数据库翻译回归见[本地化验收记录](audits/03-07/locale-bcp47-2026-11-22.md)。实际使用旧语言标识的独立应用可参考[升级说明](../../docs/zh-Hans/digging-deeper/localization.md#bcp47-upgrade)。最终交付组合验收见 REL-V01。

## Laravel 对齐后续边界

原 PHP 优先的候选账本已归档，保留已有证据和用户确认的专项要求。旧 Validation／PCRE、TestResponse、Query／ORM 和日期余项按所属契约归入上方各批。先按 Rust 源码与测试重新裁决，Rust 未定义的部分再核对适用的 PHP 契约。
- [ ] **Tinker 正式应用适配入口及 Windows x64 标准 Release**。Artisan 核心 43 节、Controllers 30 节保留已有证据。Tinker 从 `41925919f` 后的最新源码接续，普通表达式单次求值、命令允许清单、应用闭包命令和 SQLite 模型事务已有 Windows 实测。余项见[接续计划](plans/tinker-native-repl.md#正式交付与验收)与[当前交接](current.md)。

- [x] **Reverb 用户登录协议**：`userRoutes`／`authenticateUser` 与 `pusher:signin`、套接字身份、定向投递及重连已通过真实 HTTP、Artisan、Echo、HTTPS 和两节点 Redis 验收。托管 Pusher 实例另按发布范围核对。[验收记录](audits/08-02/README.md#user-sign-in)
- [x] **Fortify 偶发 Session 失败复现**：旧 HTTP 测试夹具在共享 MySQL schema 删建固定会话表，复现了缺表 `1146 / 42S02` 和 HTTP 500。改用每个应用独占的 schema，三个相关测试组及跨进程回归均通过。[复现与验收](audits/laravel-code-audit-2026-11-21.md#fortify-session-夹具隔离)
- [ ] **PCRE2 补丁上游跟进**。截至 2026-11-28，crates.io 最新仍为 0.2.11。固定上游源码还缺本地补丁提供的 anchored、caseless_restrict、dollar_endonly、duplicate_names、never_backslash_c、no_auto_capture 和 ungreedy。待上游提供等价接口后移除补丁，复验全部受影响选项及三语支持矩阵。分发时复核 MIT／Unlicense 选择和 notice。[固定上游 RegexBuilder](https://github.com/BurntSushi/rust-pcre2/blob/9f269262a71d88605c67bd3fcc8633970aa6ad81/src/bytes.rs)

## 自定义驱动与文本翻译能力（2026-11-25）

本节来自用户对“支付／短信／翻译能否像 Laravel 文件存储一样扩展驱动”的复核，属于代码与公开契约补齐，不是等待供应商账号的验收事项。初次只读审计登记后，以下各项按最新实现和验收更新。接手时先复查最新源码及固定上游，按项目原生命名和既有模块职责设计；“可配置多个名称”不等于“可注册外部实现”。用户随后明确：本节“翻译”指把输入文本翻译为指定语言的机器翻译能力，要求像短信／存储一样支持服务商配置与自定义驱动；不是Lang语言词条查询或Loader来源替换。此前误记的Loader问题移至DRV-06独立跟踪，不替代此需求。

本轮从顺序2开始持续开发，当前实现、回归、真实消费者与未验边界见[驱动扩展验收](audits/driver-extensions/README.md)；本节初始只读结论由各项最新记录补充。

- [x] **DRV-01 文件系统自定义驱动（2026-11-25 定向验收闭合，真实供应商发布边界保留）**
  - **已完成：** [FilesystemManager](../../vendor/openrust-framework/src/filesystem/filesystem_manager.rs)和Storage已提供extend／build_from_config；[FilesystemAdapter](../../vendor/openrust-framework/src/filesystem/filesystem_adapter.rs)通过custom承载外部Cloud／Filesystem实现，不要求下游修改内部枚举。具名并发缓存、失败重试、工厂替换与应用隔离、路径保护和流式取消均通过实际消费者；详见[验收](audits/driver-extensions/README.md)。
  - **处理范围：** 对照固定Laravel FilesystemManager的自定义工厂和适配层职责，补外部后端可承载的适配接缝及注册／解析入口。保留Storage、Factory、FilesystemAdapter的既有公开返回类型和行为；不能只加extend注册表，最终仍要求调用方修改内部枚举。保持local／S3的路径保护、权限、流式操作、错误策略和临时URL行为。
  - **验收：** 从独立消费crate实现测试后端，在应用Provider注册，经真实Storage具名磁盘入口完成读写、删除及错误传播；覆盖未知驱动、配置错误、同驱动多配置、实例复用、替换后缓存失效、应用隔离及配置缓存前后。云／临时URL等可选能力不支持时明确返回错误，不伪装成功。

- [x] **DRV-02 Pay 自定义支付驱动（本地交付完成）**
  - **已完成：** `PayManager::extend`、`PayDriver` 和 `DriverNotification` 接入原 `Pay`／`Gateway` 入口；独立消费者、微信与支付宝协议、三库真实 HTTP／Artisan、事务及缓存通过。见[支付验收](audits/pay/README.md#custom-drivers)。真实商户与资金验收仍在下文发布边界。
  - **处理范围：** 提供可由外部crate实现的支付契约与应用实例内工厂注册，打通Pay::driver到Gateway的实际消费者；核对[公共输入／结果与VerifiedNotification](../../vendor/openrust-pay/src/types.rs)对外部实现的可构造性和信任边界，不通过直接开放全部私有验签字段绕过既有校验。保留内置微信／支付宝、订单／金额／场景、密钥快照、错误及回调语义；不顺带承诺新币种、服务商或新支付产品。
  - **验收：** 外部测试驱动经Provider注册，使用原Pay入口执行支付、查询、关闭、退款及回调，明确不支持操作；内置协议正反例继续通过。保持DatabaseNotifications的去重、行锁、业务回调及完成标记在同一事务边界；涉及共享存储的改动按项目三库规则实测。未知驱动、工厂失败重试、具名隔离、替换／旧句柄、配置缓存、HTTP与独立Artisan均需覆盖。

- [x] **DRV-03 文本机器翻译与七个内置驱动（本地交付完成）**。命名、分批迁移及验收见[本地化与文本翻译拆分计划](plans/archive/localization-and-text-translation.md)。
  - **已完成：** [TR-01、TR-02A／B／C](audits/localization-and-text-translation/README.md#tr-01-文本翻译底座)均已交付。独立包、外部驱动契约、七个驱动的协议验收和三语文档齐备。LibreTranslate 另通过本地真实模型翻译。
  - **需求与现状：** 接收原文与目标语言，返回翻译后的文本；源语言显式指定或按服务商能力自动识别。现有[localization 模块](../../vendor/openrust-framework/src/localization/mod.rs)负责语言资源查询、替换及复数选择，[Loader](../../vendor/openrust-framework/src/contracts/localization/loader.rs)负责词条来源。文本翻译通过独立包的 Translate 门面调用。
  - **处理范围：** 按拆分计划交付 DeepL、LibreTranslate、Azure、Google Cloud、腾讯云、阿里云及百度翻译开放平台，分批适配和逐家验收。提供异步文本翻译契约、具名服务商配置、默认驱动解析、外部crate可实现的驱动与应用Provider工厂注册；明确原文／译文、源／目标语言及供应商错误语义。支持同驱动多份配置、应用隔离和可预测的实例复用／配置刷新，复用现有HTTP Client、配置与容器机制；不预先引入复杂翻译平台，也不把网络翻译隐式接入Lang／__／Blade词条查询。
  - **验收：** 独立消费crate实现自定义驱动，经正式公开入口把文本翻译为指定语言；实测HTTP、独立Artisan和Worker装配及配置缓存前后。覆盖未知驱动、配置错误、空文本、Unicode、语言标签与不支持语言、服务商超时／限流／错误响应、工厂失败重试、同驱动具名隔离、替换／旧句柄和多应用隔离。对未实现的自动识别／批量等可选能力明确边界；模拟服务商验收记录协议与装配覆盖，真实供应商凭据就绪后另验实际译文和错误，不把模拟成功当成真实翻译效果。同步三语用法及验收记录，不改既有Lang公开契约。

- [x] **DRV-04 Cashier 具名账户 HTTP 扩展**：对照固定 Stripe／Paddle 上游后核定现有 HTTP Factory 为扩展入口，支持账户中间件与测试传输；Stripe／Paddle 的计费语义继续由现有契约处理。实际 HTTP、Artisan、账户隔离和客户端缓存回归通过。[范围与验收](audits/pay/cashier.md#account-http)

- [x] **DRV-05 短信既有扩展消费者与三语示例补齐（2026-11-25 三语、HTTP／Artisan及三库双队列闭合）**
  - **已有能力：** [SmsDriver／SmsManager::extend](../../vendor/openrust-framework/src/notifications/sms/sms_manager.rs)及[自定义驱动测试](../../vendor/openrust-framework/tests/sms_manager.rs)已存在，覆盖实例复用、显式配置刷新、失败重试、工厂替换及应用隔离。此项不是新增短信驱动引擎，也不以Sms门面没有同名extend就判为无法扩展。
  - **处理与验收：** 在[三语短信指南](../../docs/zh-Hans/digging-deeper/sms.md#custom-sms-providers)补外部SmsDriver实现、Provider解析Manager注册工厂、具名配置及Sms::driver调用的完整可编译示例，并实测HTTP与独立Artisan／队列Worker的装配。替换工厂／修改配置后，沿用forget_drivers与旧SmsSender保留快照的既有规则；常驻进程须获得自己的注册，不序列化闭包或依赖父进程内存。

- [x] **DRV-06 语言资源默认 Loader 可替换性**。L10N-01／L10N-02 已交付。按应用 Provider 注册 `lang.loader` 并配置 `lang.resources`，普通 Lang 查询使用启动时发布的来源。显式刷新保留运行时覆盖，支持失败回退。数据库包已迁名，三库 HTTP／Artisan／Worker 与配置缓存通过。见[拆分验收](audits/localization-and-text-translation/README.md#l10n-02-默认-loader-与数据库词条)。

**共同交付标准：** 每项保持既有公开契约和应用隔离；注册、解析、执行和错误路径必须由实际公开消费者验证。优先复用现有契约／Manager／Provider，不新增全局注册表，不把SDK、存储适配与业务流程重新混入模型。支持范围及Rust适配写入相关三语正文和逐项验收记录，通过相应格式／严格Clippy与相关回归后逐批本地提交、清理本批临时产物，不推送。DRV-01至DRV-03可按文件归属独立推进，复用统一的生命周期验收要求；DRV-04先核定边界，DRV-05复用现有实现，DRV-06单独处理语言资源装配。真实供应商资金、凭据、投递与正式环境验证继续归下节，不能用模拟驱动通过消除这些未验边界。

## Webhook独立扩展（持续实施中／完整收发未闭合）

- [ ] **WH-00 Webhook接收／发送独立扩展与成熟完整能力（实施中）**：接续[Webhook开发计划](plans/webhooks.md)。用户要求独立实现Spatie Webhook能力并完整补齐计划；以固定Spatie Client／Server全部公开类型／配置为对照，分别规划openrust-webhook-client接收与openrust-webhook-server发送。WC-01至WC-13、WS-01至WS-12及其他公开入口均须逐项裁决／验收，含原始载荷／附件、多配置路由、自定义验证器／Signer／Profile／Response／Job／Backoff、同步／异步／条件派发、TLS／mTLS／代理、事件、可靠持久化／去重／重试／重放、端点／订阅、限流／清理／可观察性。按WH-00至WH-07实施，WH-V01至WH-V27验收；Svix等外部后端／FIFO／独立UI另列WH-08条件性后续，不冒充原生已完成。内容审核复用接收包而非再建inbox，Pay／Cashier事务与公开契约保留。七项Webhook审计欠缺已按WD-01至WD-07补齐决定：信任分类／Deferred、当前端点许可、统一领取令牌、有界原子扇出、人工重放代次／预算及首次发送安全门禁，详见计划第13节。用户另明确客户端与服务端均须同一套实现支持单机和集群，计划第14节已明确共享数据库／Queue／锁／限流／Storage、双拓扑与故障／扩缩容验收，集群不是WH-08后续项；完整收发与双拓扑验收仍未完成。用户现已启用持续目标并授权实现；两包配置、签名、退避、扩展契约、四种启用组合及HTTP／Artisan／三库Worker基础已验，详见[实施记录](audits/webhooks/README.md)及[逐类型清单](audits/webhooks/contracts.json)。手动Processor、按范围隔离的原文接收记录与独立Worker读取已验，见[接收记录批次](audits/webhooks/receiver.md)；[公开路由与具名工厂](audits/webhooks/routes.md)已通过三库HTTP／Artisan／Worker及缓存门禁；[解析载荷和数据库附件读取](audits/webhooks/payload.md)已接入；[原生初始化](audits/webhooks/installation.md)及[迁移发布](audits/webhooks/migration-publication.md)已接入；[已安装应用双协议收发](audits/webhooks/installation.md#installed-roundtrip)通过原生 HTTP、Artisan 和独立 Worker；附件跨主机共享磁盘及远端驱动／[原生处理 Job](audits/webhooks/jobs.md)剩余生命周期门禁与跨后端恢复。已接入[同库原子入队](audits/webhooks/atomic-enqueue.md)和[接收 Worker 租约](audits/webhooks/processing-lease.md)，并经三库并发进程与崩溃重领验收。已接入[已验签事件去重](audits/webhooks/verified-event-deduplication.md)。[同库持久 Deferred](audits/webhooks/deferred-processing.md)已接入。[逐次领取审计和旧 Worker 写回隔离](audits/webhooks/processing-attempts.md)已验，已接入[关联就绪主动唤醒](audits/webhooks/deferred-wakeup.md)。已接入[无稳定 ID 的摘要窗口去重](audits/webhooks/body-deduplication.md)和[接收记录保留期清理](audits/webhooks/retention.md)和[通用模型清理入口](audits/webhooks/retention.md#model-prune)均已接入，另补[逐实例清理钩子和失败报告](audits/webhooks/retention.md#prunable)与[批量清理及 PostgreSQL 分区边界](audits/webhooks/retention.md#mass-prunable)。已接入[无签名查单提示](audits/webhooks/unverified-hints.md)，Hive 领域消费者及[有界提示清理](audits/webhooks/unverified-hints.md#lookup-retention)已验，多主机仍待验收。已接入[验签判定审计与清理](audits/webhooks/verification-evidence.md)。已接入[私有 Storage 附件引用](audits/webhooks/attachment-storage.md)及[过期对象清理与暂存补偿](audits/webhooks/attachment-cleanup.md)。[接收提交后的持久派发恢复](audits/webhooks/dispatch-recovery.md)已接入。[入列后丢失任务的有界补派](audits/webhooks/processing-recovery.md)已接入。[跨队列后端的持久业务延期](audits/webhooks/durable-deferred-recovery.md)已接入。[耗尽诊断与受控接收重放](audits/webhooks/manual-replay.md)已接入。[发送 Builder 快照与 HTTP 固定目的地](audits/webhooks/send-builder.md)已接入。[发送持久领取与首次安全投递](audits/webhooks/first-delivery.md)已接入；[Builder 派发和发送事件](audits/webhooks/dispatch-events.md)已接入；[出站定时恢复](audits/webhooks/outbound-recovery.md)已接入；[具名发送 Job 扩展](audits/webhooks/custom-job.md)已接入；[错误契约与持久序列化](audits/webhooks/errors.md)已核对，并补发送 Job 未注册时的拒绝门禁；[出站人工重放](audits/webhooks/outbound-replay.md)已接入；[端点当前版本许可](audits/webhooks/endpoints.md)已接入；[出站共享限额](audits/webhooks/delivery-limits.md)已接入；[订阅有界扇出](audits/webhooks/subscription-fanout.md)已接入；[出站 TLS 与客户端身份](audits/webhooks/outbound-tls.md)已接入；[具名 SOCKS5 出站代理](audits/webhooks/outbound-proxy.md)已接入；[出站诊断](audits/webhooks/outbound-diagnostics.md)已接入；[出站快照与尝试留存](audits/webhooks/outbound-retention.md)已接入；[共享发布正文回收](audits/webhooks/publication-retention.md)已接入；[出站业务保留](audits/webhooks/retention-hold.md)已接入；[幂等键与持久 ID](audits/webhooks/idempotency-identity.md)已分离；[幂等键到期释放](audits/webhooks/idempotency-expiry.md)已接入；[投递与发布历史回收](audits/webhooks/history-retention.md)已接入；[重放审计保留期](audits/webhooks/replay-retention.md)已接入；[固定地址 HTTP CONNECT](audits/webhooks/http-connect.md)已接入；[HTTPS CONNECT 独立信任](audits/webhooks/https-connect.md)已接入；[出站代理映射、排除列表与 IPv6](audits/webhooks/proxy-map.md)已验三库，外部代理及固定代理的明文 HTTP 目标仍开放；[出站事件的传输统计和失败类别](audits/webhooks/transport-events.md)已验三库，进程崩溃补记和外部拓扑单列；[可信旧版附件恢复](audits/webhooks/legacy-attachments.md)验证独立列优先和载荷回退，在线 JSON 保持原语义；[单次投递传输诊断](audits/webhooks/transport-diagnostics.md)补持久查询、迟到写回隔离与前版 Worker 接续；[接收 Worker 显式终态](audits/webhooks/processing-terminal-control.md)覆盖原生失败控制、成功保持与重复领取；[接收 Job 原生终态回调](audits/webhooks/processing-failed-hook.md)验证终态时机、当前重放许可和记录身份；[接收摘要和处理尝试分页](audits/webhooks/receipt-diagnostics.md)通过 HTTP、Artisan 和 Worker 三库验收；[已验签接收额度](audits/webhooks/verified-rate-limit.md)已验证数据库和 Redis 双节点共享、隔离、429 及缓存故障；[原生处理限流与并发锁](audits/webhooks/processing-middleware.md)已验证跨 Worker 释放和重领；[出站在途上限](audits/webhooks/delivery-concurrency.md)已在三库验证范围／端点竞争、预算回滚及崩溃恢复；[接收模型更新时间](audits/webhooks/receipt-update-time.md)补旧行、异常和 Worker 时间边界；[接收结果观察](audits/webhooks/receipt-observation.md)提供无敏感值的分类与耗时；[接收补派积压预览](audits/webhooks/dispatch-backlog.md)可按范围只读查询；[出站恢复积压](audits/webhooks/outbound-backlog.md)覆盖补派和收尾候选；[受信 HTTP 收件端固定 CONNECT](audits/webhooks/connect-http-origin.md)通过三库、代理 TLS 和 IPv6 验收；[自定义发送 Job 设置](audits/webhooks/job-options.md)可读取投递快照；[接收配置五类工厂名](audits/webhooks/config-factory-names.md)已有类型化读取及实际装配验收；原生安装装配已验；[五个目标的依赖许可及 ARM64 Release 镜像核对](audits/webhooks/artifact-licenses.md)已完成，其他发布制品另验；[单机与双节点拓扑](audits/webhooks/topology.md)已验五个本地组合；[共享后端断连](audits/webhooks/backend-interruption.md)已在双节点覆盖 PostgreSQL、MySQL 和 Redis；[共享 S3 附件](audits/webhooks/shared-object-storage.md)已通过同主机双节点验收；[双节点调度与授权故障](audits/webhooks/cluster-ownership.md)已验 Scheduler 退出、旧领取回归及端点和凭据失效；[两个实际版本滚动升级](audits/webhooks/rolling-upgrade.md)已在同主机补验；继续核对真实跨主机、托管对象存储、其余集群故障门禁和代理映射；不擅自部署／付费调用，每批实测HTTP／Artisan／Worker、三语及验收记录、本地提交，不推送。

## 内容安全与内容审核（实施中）

- [ ] **CM-00 文本／图片／视频内容审核（四家已确认，实施中）**：接续[内容安全开发计划](plans/content-moderation.md)。[工程核对和外部驱动验收](audits/content-moderation/README.md)已记录。[四家协议复验](audits/content-moderation/four-provider-recheck.md)覆盖12条文本／图片／点播路径并记录真实项目条件。用户已确认国内阿里云＋腾讯云、海外Sightengine＋Hive全部接入，并再次明确外部自定义驱动是必交付能力：独立crate实现公开契约，经Provider注册与具名配置走同一调用通道，无需修改框架枚举；验收包含部分能力、公开结果构造及异步任务跨进程恢复。其余采用计划建议：独立可选包、Manager／Provider／外部自定义驱动、强类型异步契约，复用HTTP Client／Storage／Queue，分离审核与发布，未完成／失败保持待审，Review交人工。按CM-00落实工程细节，再按CM-01至CM-05分批实施，CM-V01至CM-V19按共享／逐家能力分项验收；不能将Hive降为备选、只做文本就关闭全媒体范围或以共享Manager测试代替四家消费者。七项审计欠缺已按D-01至D-07补齐决策：配置／凭据版本绑定、可靠回调接收与提前通知补偿、父子任务终态、四家必需能力闭合、凭据引用与输出保护、有限限流／查询预算及批次顺序，详见计划第8节；用户随后要求独立Webhook扩展，接收基础按WH计划复用，CM-03依赖可靠接收接缝，联合消费者不设循环前置。持续目标已开始实施。外部驱动底座和阿里云／腾讯云文本及图片的本地协议验收已记录，Sightengine 与 Hive 的文本和视觉图片已通过本地协议验收。Hive 独立 OCR 已补验，阿里云、腾讯云及 Sightengine 点播已完成本地协议验收。四家驱动共用的[凭据挂载与修订](audits/content-moderation/README.md#credential-revisions)已通过缓存、HTTP、Artisan 和独立 Worker；[固定配置修订查单](audits/content-moderation/README.md#profile-revisions)已补验。[父审核与点播检查同库落单](audits/content-moderation/README.md#review-storage)已通过三库 HTTP、Artisan 和独立 Worker；[点播领取、送审与失联补偿](audits/content-moderation/README.md#submission-lease)已通过三库。[查单租约、持续预算和必检覆盖](audits/content-moderation/README.md#query-budget)已实测；[Scheduler 定时补派](audits/content-moderation/README.md#review-recovery)已通过数据库／Redis 队列；[Sightengine 账户回调验签与通用接收](audits/content-moderation/README.md#sightengine-callback-signature)以及[提前回调延期、关联和原任务查单](audits/content-moderation/README.md#sightengine-callback-association)已通过三库。[Hive V2 点播提交](audits/content-moderation/README.md#hive-video-submission)及[显式 V1 查单](audits/content-moderation/README.md#hive-video-summary)已通过三库本地协议验收，[点播 OCR 与语音](audits/content-moderation/README.md#hive-video-modalities)也已补验；[腾讯云 VM 点播回调](audits/content-moderation/README.md#tencent-video-callback)和[阿里云增强版点播回调](audits/content-moderation/README.md#aliyun-video-callback)已通过三库。[Hive 无签名查单提示](audits/content-moderation/README.md#hive-lookup-hint)已通过三库。[复合审核多项必检](audits/content-moderation/README.md#review-groups)已通过三库。[单项点播取消](audits/content-moderation/README.md#review-cancellation)已补验。[复合审核原子取消](audits/content-moderation/README.md#group-cancellation)已通过三库。[人工裁决与内容修订发布门禁](audits/content-moderation/README.md#review-decision)已通过三库。[查单 Retry-After](audits/content-moderation/README.md#query-retry-after)已通过三库。[共享账户速率](audits/content-moderation/README.md#account-rates)已通过三库。[账户在途租约](audits/content-moderation/README.md#account-in-flight)已通过三库。[Sightengine 短视频语音](audits/content-moderation/README.md#sightengine-short-speech)已通过三库。[迟到结果诊断](audits/content-moderation/README.md#late-video-notices)已通过三库。[Sightengine 长视频可信分段覆盖](audits/content-moderation/README.md#sightengine-speech-segments)已通过三库。[内容修订撤回门禁](audits/content-moderation/README.md#revision-withdrawal)已通过三库。[已撤回审核清理及回调关联](audits/content-moderation/README.md#withdrawn-review-purge)已通过三库。Hive 正式账号及公开回调、真实模态覆盖、其它回调及四家真实供应商验收继续推进。缺真实账号或合同的范围单列。机器翻译DRV-03、Lang Loader DRV-06与本计划独立；病毒扫描、PII、哈希、自托管、直播等不作为首版默认依赖。

<a id="e07-ai-handoff"></a>

## E07 AI SDK 与模型网关接续

- E07 未闭合条目移交独立对话。Windows 交接基线为 `e96e767b7`，共享工作区当时无未提交的 AI 改动，也未发现本批在途构建或后台夹具进程。以[专项待办](audits/ai/todo.md)为准，S13 和 S14 已闭合。S15 的 Windows 后台广播夹具使用 16 MiB 线程栈通过，默认栈开发夹具的两个子进程启动后未出站或写入完成标记，正式入口与 Release 待复验。夹具和日志位于 `target/tmp/ai-f03-1d24ab7ba/`，文件名以 `s15-background` 或 `s15_background` 开头。
- **当前停点。** Responses 压缩、持久响应、输入条目分页与后台 JSON 的提交、查询、取消及终态结算已完成本地三库验收。后台批次的 HTTP、Artisan、计量和预算证据见[网关账本](audits/ai/gateway.md#responses-后台执行与终态结算)。E07 保持未完成。
- [ ] **接续 G04。** 核对后台流式创建和 `GET /v1/responses/{response_id}?stream=true&starting_after=…` 续读。沿用归属标识及原尝试，验收断流、重启、重复终帧和原费用快照。处理无人查询或上游过期后的证据恢复，逐项裁决完成时间窗费率和其他上游资源引用。以[网关逐项待办](audits/ai/todo.md)的 G04／G22 为准。
- [ ] **接续 E07 其余任务。** 从[逐项清单](audits/ai/todo.md)认领余项，按[原计划](plans/laravel-ai-sdk.md)的固定基线、批次顺序和关闭条件推进。核对 [SDK 契约账本](audits/ai/README.md)及[网关契约账本](audits/ai/gateway.md)。实机矩阵需相应生产上游权限、地区、模型或正式账单。

## 供应商专用能力

- [x] **LOG-S01 New Relic APM 独立扩展及协议模拟验收**，按用户确认的范围闭合。[逐项验收记录](plans/log-supplier-integrations.md#合成业务数据与实际-otlp-模拟验收)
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

- [ ] **REL-V01 最终交付快照与项目生产回归（待选定交付组合后验收）**：先锁定具体提交、依赖、目标平台和实际业务依赖，再对该组合执行相关全量回归及业务端到端验收。[2026-11-23全量记录](audits/project-validation-2026-11-23.md)对应固定提交的21包403目标，不能外推为随后所有修改或当前未提交工作区都通过。按项目实际数据库／缓存／Worker组合验证HTTP与独立Artisan、迁移与缓存、服务重启／正常关停及失败恢复，记录实测版本和未验边界。容量压测按[暂缓范围](#待认领的缺口)处理。与真实供应商／Windows／最终分发批准配合，不把模拟阶段闭合、功能测试数量或开发版本号当成生产发行结论，也不要求为不使用的可选能力重复造实现。
- [ ] **最终 Windows 矩阵**。Windows 11 ARM64 的 Parallels 共享文件系统曾在生成 Rust archive 时返回 `os error 87`。使用镜像放在项目临时目录的原生 NTFS 验收盘及 ARM64 Clang、CMake 后，Rust 1.94.0 已完成三个观测扩展的定向构建与运行验收。最终交付快照仍需核对 Windows ARM64 和 x64、真实终端、服务启动与关停、实际 Docker Desktop／Compose／Buildx 后端。 [扩展平台记录](audits/extension-parity.md)
- [ ] **最终分发批准**：确定发布版本与目标硬件、复核实际交付物的依赖许可和升级说明，完成用户验收后，再按明确授权改版本、打 tag、推送、创建 Release 或部署。当前 `0.0.0` 仍为开发版本，本地验收不代表已发布。

<a id="webhook-recovery-handoff"></a>

## 顺序 2–10 交接（Webhook 恢复事件与组合制品验收）

- [x] **Webhook 恢复事件实现与 SQLite 验收**。本地提交 `cb8151df1` 已包含 `WebhookCallUnknownEvent`、验收夹具、三语文档和[执行记录](audits/webhooks/dispatch-events.md#恢复尝试的-unknown-事件)。真实 HTTP、Artisan、独立 Worker、SQLite Scheduler 都通过，确认监听器能读取已提交状态，双 Scheduler 只通知一次。扩展包 11 个测试、夹具和扩展包的严格 Clippy、格式检查及三语站点构建均通过。
- [x] **Webhook 恢复事件跨后端复验**。2026-11-27 在 Windows x64、Rust 1.95.0 上固定 `cb8151df1cd48a3197ead72f415287363dea24b9`，仅在隔离清单登记夹具示例，以 `cargo +1.95.0 build --locked --features webhook-client,webhook-server --example webhook-unknown-fixture` 构建。隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过 database、Redis 8.12.0 两种队列的双 Scheduler 与恢复事件验收。两库也通过无 `FIXTURE_SEND_SCHEDULE` 的 HTTP／Worker 回归，Windows 运行使用 `PYTHONUTF8=1` 解码进程输出。修复 Redis 夹具首轮 PING 早于端口就绪时退出的问题。日志位于 `target/tmp/webhook-recovery-win/`。
- [x] **较新 Linux 生产 Dockerfile 验收**。冻结源码 `6a7874a3cb04a5319a9fdfa98d28a82d328a3f26` 的九扩展 ARM64 镜像已出包。在 Windows x64 Docker 的 ARM64 仿真中通过 11 份许可比对、九扩展发现、58 项 SQLite 迁移及幂等重跑、缓存前后 HTTP、签名 Reverb、独立 Worker、SIGTERM 和本地 OTLP。[发行验收记录](audits/extension-release-licenses.md#较新-linux-arm64-镜像完整复验)
- [x] **Windows x64 候选制品与 Docker Desktop**。原生九扩展 ZIP 已验收 SQLite、PostgreSQL、MySQL、独立 Artisan 与 Worker、Ctrl+C 关停、Reverb、本地 OTLP 和升级恢复。Windows Docker Desktop 已用冻结 Linux ARM64 镜像验收 Compose 的首次迁移、缓存后 HTTP、MySQL 重启及关停。[Windows 实测记录](audits/extension-goal-gates.md#windows-x64-docker-desktop-compose-复验)
- [ ] **实机与外部条件**。最终 Windows 组合仍需在选定快照上复验，并补齐 x64 服务管理器自动拉起及无编译工具链的安装环境。原生 Linux x86_64 需已核实的隔离主机登录及非交互 Docker 权限。macOS Developer ID 与公证、生产 TLS、托管 SQS 和真实审核／翻译／短信／支付／订阅／New Relic 环境按[顺序 2–10 验收账本](audits/extension-goal-gates.md)分项推进。先确认测试身份、范围、回调和费用授权，再核验真实服务。协议模拟和虚机证据按各自范围保留。
- **已提交及交接状态**。版权打包 `6db5a9be0`，Windows ZIP 实测 `146f7e907`，两种 Linux 冻结候选复验 `fae3a31e1`，macOS 冷构建 `6a7874a3c`，环境就绪复查 `f02caf1b6`，较新 Linux 停点 `fb9ced397`。本工作流的构建与验收均已退出。未推送。日志和构建产物留给汇总工作流，顺序 2–10 未闭合。

<a id="observability-handoff"></a>

## 2026-11-26 观测扩展对齐暂停交接

- **已本地提交。** Telescope 的 Artisan 仓储恢复 `5a51f8358`、历史排除键 `796f6b595`、调度用户和诊断载荷 `3097087b1`。Pulse 的卡片筛选链接 `071ea533b` 经固定 Livewire 3.8.12／4.4.10 和原生桌面／移动验收。Horizon 的集群实现 `12c1459b0`、Linux 自动选主证据 `352a6be6b`／`2cbc59c43`、Linux Supervisor 排空 `3227965d2` 已提交。三扩展同批默认回归 159 项通过。系统用户调度已有 macOS 真正切换到 `nobody`、Redis 锁释放、三库字段验证和 Windows 11 ARM64 上 AMD64 测试程序的三项证据。详细见[对齐账本](audits/extension-parity.md)。
- **调度作业诊断已完成跨库复验。** `5f0b2a769` 修复默认描述及 `command`，沿用作业展示名、显式标题和原调度互斥键。原批次 SQLite 实际 Artisan、`telescope:show --json`、92 项回归和严格 Clippy 已通过。2026-11-27 在 Windows x64、Rust 1.95.0 和 Docker Desktop 4.100.1 上，以固定快照 `5f0b2a76978b1a9d864bb3a4c77f0ec020f917c5` 和隔离夹具执行 `cargo +1.95.0 test --locked -p openrust-telescope --test provider scheduled_jobs_report_callback_and_display_description -- --exact`。使用 `TELESCOPE_TEST_DRIVER=pgsql` 和 `mysql`，PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，两批容器均已回收。日志位于 `target/tmp/telescope-win/{pgsql,mysql}.log`。
- **Linux 与发布验收。** Windows x64 Docker 的 Linux AMD64 Debian 已用 Rust 1.95.0、sudo 及 Redis 8.12.0 通过调度用户矩阵。前台与后台命令均以 nobody 执行，核对文件所有者、环境文件、后台钩子及 Redis 互斥释放，SQLite Telescope 验证真实前台命令的 user 和 output。原停止的容器按全名查询无残留。[调度验收记录](audits/telescope/README.md#linux-后台调度用户与-redis-锁)。Horizon 目标 Release、实际 Redis 端点、物理 x86_64 及部署矩阵继续按 REL-V01 验收。Pulse 和 Telescope 剩余契约按各自账本推进。
- **Horizon Windows 集群验收。** Windows x64 开发构建在 Redis 8.12.0 上通过五种拓扑的双向 TLS，以及框架客户端的槽迁移、客户端证书轮换和服务端证书与 CA 信任迁移。固定提交 `fdf736df2` 的 Horizon Release 验收程序在明文三主三副本上通过独立队列与共槽队列两种自动选主场景，原 Master 均保留租约并继续处理任务。最终交付组合、目标 Redis 端点和 SCM 仍待验收。[Horizon Windows 验收](audits/horizon/README.md#windows-x64-原生进程复验)
- **Windows Provider 复验。** Telescope 在固定快照 `ddf6b905c` 上修正视图路径的测试断言后，原生 Windows x64 通过默认 Provider 38 项及独占 Redis 8.12.0 的命令观察。另在 PostgreSQL 18.7 和 MySQL 8.4.13 验证出站 HTTP、请求与身份快照、视图观察、Worker 与批任务、暂停恢复、清理和控制台查询。各项范围和日志见 [Telescope Windows 验收](audits/telescope/README.md#windows-视图路径回归)。
- **Pulse Worker Windows 复验。** 固定快照 `ddf6b905c` 以 Windows x64 和 Rust 1.95.0 验证 SQLite、PostgreSQL 18.7、MySQL 8.4.13。三库分别搭配数据库队列和独占 Redis 8.12.0 队列，六组共十二项通过。见 [Pulse Worker 验收](audits/pulse/README.md#windows-worker-队列复验)。

<a id="artisan-controllers-handoff"></a>

## 固定教程逐章对齐交接（2026-11-26，Artisan REPL 与 Controllers）

Artisan 核心 43 节、Controllers 30 节的历史验收分别见[命令逐节账本](audits/artisan-tutorial/section-map.json)和[控制器逐节账本](audits/controllers-tutorial/section-map.json)。旧隔离快照、原生终端、引擎和应用接线证据留在[Tinker 专项](plans/tinker-native-repl.md)及[当前交接](current.md)。后续开发从已提交实现及上方 Tinker 待办接续。

## Vendor 目录统一

- [x] 27 个自有包按 `package.name` 迁入 `vendor/<Cargo 包名>/`，核对 3,493 个文件和 786 个锁定依赖，迁移前后成员与解析关系一致。更新构建和发布脚本、测试、项目指引及三语文档。Rust 1.95 全工作区、全目标和全 feature 编译检查、格式和命名检查、许可核对及三语站点通过。macOS ARM64 独立 Release 在其他工作目录实测四组 `vendor:publish`、迁移路径与 SQLite 账本名称、`route:list`、`/up` 和网关鉴权。独立包示例采用工作区的本地补丁，实测启用、禁用、发现、缓存、HTTP、Artisan 及 SQLite。保留固定提交与历史验收快照引用。
