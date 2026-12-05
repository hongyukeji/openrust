# 当前交接

更新于 2026-12-05。接手先读 [AGENTS.md](../../AGENTS.md)、[项目指引](README.md)、[开发规范](conventions.md)与[项目待办](todo.md)，核对 Git 和当前测试进程。应用、框架和三语文档以[固定 Laravel Rust 基线](plans/laravel-rebuild-baseline.md)为主，Laravel PHP 补充 Rust 上游未定义的行为。主线按[对齐方案](plans/laravel-rust-alignment.md)推进，macOS 用于当前开发验收，Linux 64 位用于生产验收，Windows 原生复验安排在发布阶段。

## 主线接手点

### LR-01 骨架、容器与启动

P0、P1、P2 的 macOS 定向验收可复用。组合复验发现 Prelude 改动影响用户套件安装，修复 `adb706d4a` 后已重跑完整 `init:full` 首装与幂等流程。后续继续按所属批次核对显式 Artisan 与上游直接命令、Tokio／dotenv 时序、现有作用域签名、跨子系统 Registrar 与编译期发现、完整 Prelude、频道范例、嵌入式 Schema 和 Inertia。最终组合与关停排空进入 REL-V01。 [启动与组合验收](audits/00-02/lr-01-health-routing.md#组合复验与用户套件安装修复) · [容器验收](audits/00-02/lr-01-macos-container.md) · [默认骨架验收](audits/00-02/lr-01-macos-skeleton.md)

### LR-02 HTTP、认证、验证与测试

启动前服务替换、应用时钟及会话过期三个候选已在 WSL2 Linux x86_64／Rust 1.95.0 通过三库组合运行验收，20 项通过。覆盖 Provider、HTTP 和 Artisan、独立应用时钟、UTC 日历位移、已有 `Wormhole`、同一签名链接及 Cookie 的截止秒。三语教程的独立与合并版本均通过构建和浏览器检查。接通 macOS 后由 LR-02 本机复验和合入；缓存到期时钟接入 LR-04。 [时钟与组合验收](audits/00-02/lr-02-http-testing.md#应用时钟与-utc-日历位移候选)

会话时钟和过期边界的隔离候选已在 WSL2 Linux x86_64／Rust 1.95.0 通过 SQLite、MySQL、PostgreSQL 的 HTTP 和 Artisan 回归，并通过数组隔离和文件清理。接通 macOS 后由 LR-02 维护者复验并合入。并发失效后的会话保存按单独的固定上游契约接续。 [三库验收与补丁](audits/00-02/lr-02-http-testing.md#三库消费者复验) · [并发保存差异](audits/00-02/lr-02-http-testing.md#并发失效后的会话保存)

| 工作项 | 接手点与证据 |
| --- | --- |
| 路由与处理器 | 路由累加、链式分组、类型化参数、处理器 URL 与签名、逐段优先级、手动模型绑定已有消费者证据。按值 Request 的有界输入、流式交付和 Web 会话归还已验收。内容协商、请求头修改、可信来源、预取、Bearer、请求级加密器、上传文件元数据、上传文件数量和普通表单字段上限、处理器超时及显式及默认正文和上传字节上限、上传临时路径、原生方法覆写和查询 URL 已通过请求消费者验收。原生 Created、NoContent、状态组合及传输转换已验收。响应闪存和 Inertia 协议重定向的会话回传已验收。View 状态、响应头和渲染失败已验收。ResponseOutput 的响应头构造及错误处理已验收。Redirect::back 与 intended 已通过浏览器会话和认证入口验收。生成内容下载及分块失败报告已验收。本地 File、条件请求、范围响应与临时文件清理已通过 HTTP 验收。JsonStream 的根数组、具名数组及失败回传已验收。Html 与可信视图片段已验收。Streamed 通道及 ClientGone 已验收。EventStream 事件帧、保活及服务关停已验收。File 的 Clone、Debug 及独立响应配置已验收。View 借用渲染与克隆、流式正文请求作用域、SSE 视图事件、自定义 IntoResponse、单参数 Response::new、文件及视图响应组合、通用响应元组、响应 Cookie 构造与回传、原生文本和字节及 Axum 响应适配、借用请求处理器的自定义响应已验收。继续核对裸组和旧入口、重复定义、跨方法选择、编码斜杠、第三方直接抽取签名、模型属性宏和隐式关联绑定。类型化函数中间件、无效 UTF-8 的默认 404 和显式 400、编码斜杠与独立参数约束组合已通过实际验收。无效 UTF-8 路径的跨方法分派、OPTIONS 和路由缓存已实测。原生 url::to 和 encode_segment 已通过 HTTP 和 Artisan。直接 Axum Query、Form 和 Json 参数已实测。按需输入正规化和自定义 transform_input 已在实际 HTTP 和三语教程验收，继续核对原始路径参数。包资源嵌入、注册及 URL / Blade 消费者已验收。嵌入视图和包装配按所属批次继续核对。旧 RouteMatched、完整 resolver 与注册期绑定议题按固定 Rust 重新裁决。 [路由账本](audits/00-02/lr-02-routing.md) |
| 认证与授权 | 类型化守卫、凭据更新、自定义提供器、邮箱验证和验证邮件已覆盖实际请求。类型化策略属性与 before 已通过 HTTP 和三语教程。继续核对借用型输入及原生模型装配。原生模型提供器与持久化钩子和 LR-03 合验，类型化 MailFake 载荷归 LR-04。 [认证账本](audits/00-02/lr-02-authentication.md) |
| 验证 | 类型化请求、`Rules`、multipart、精确 Decimal、密码规则、三库数据规则和模型填充已有实测。程序化条件的原始值比较和已有同名行为已验收。已解码标量的 f32／日期与时间条件比较已验收。已验收 Serde 字段解码的多项错误收集及 Precognition 选定字段的类型化解码。原生自定义字段规则可读取实际 HTTP 请求，正文和类型化查询均已验收。查询 400 已实测同一响应合并解码与声明规则错误。类型化 JSON 422 已实测同一响应报告多个解码字段。类型化查询的密码字段、别名及确认字段已通过诊断和旧输入验收。独立 Axum 查询规则已验收借用原始请求部件及成功、失败、取消后的归还。带前导下划线的 Rust 字段已验收嵌套规则引用和查询默认值。严格查询拒绝未知空值的行为已实测。类型化查询、正文、仅解码和验证入口已用实际请求验收未知字段的 prohibited 文案和同次多个错误。未知枚举名称和缺少必填字段已使用相应验证译文，并通过三语教程。同一可回退参数的主名称与别名冲突时按字段使用默认值，已通过真实 HTTP。Serde 输入和输出分开声明的命名及相应错误路径已验收。规则输入已验收数组、对象、实际上传引用、提交别名、相邻字段标签和转换前的提交值。类型化 Valid 和 Request::parse 已验收超出浮点范围的 JSON Decimal，含按值 Request。剩余重点是子类型别名、不完整序列与不可恢复输入的独立字段投影、策略注册、剩余规则、Decimal 的数据库写入。通用 Json 和 json_as 的原始 Decimal 数字保留已验收。已验收有序列表、无序集合、键值映射和结构体的类型化条件比较，包含解码默认值。模型生成列与高级写入随 LR-03 核对。 [验证账本](audits/00-02/lr-02-validation.md) |
| HTTP 测试与异常响应 | 测试请求、响应断言、根测试工厂、私有 SQLite 自动迁移与回滚、测试事务播种已有证据。根 Error／Result、基础 HTTP 异常转换、abort! 宏、应用错误的类型化状态配置、显式 report、测试类型捕获、文件限流顺序和 Fake 收尾已验收。HTTP 处理器、中间件和异常渲染回调的 panic 已通过实测。with_errors 的常规和延迟 Provider 异常登记已验收。原生调试 JSON 和浏览器诊断页已通过，含生产脱敏和视图位置。错误页选择、模板失败回退、原始响应状态和头，以及自定义渲染器和最终响应回调的失败视图已验收。异常附件打开失败、旧正文头清理和原异常断言已验收。编译期 Seeder、`seed_once`、三库自动刷新及槽位故障恢复、Head 游标和 Inertia 的已验范围见各自账本。Head 套件 Registrar 和资源路由已提交 `740da3e21`，九个三语 Artisan 示例通过。 [HTTP 测试账本](audits/00-02/lr-02-http-testing.md) |

**Inertia。** 固定协议源码通过本地 openrust-inertia 和 openrust-inertia-macros 保留 Rust 1.95。应用使用原 openrust::inertia 入口。已验收根 Blade、Inertia JSON、局部重载、Vite 版本、会话闪存及 `TestResponse::assert_inertia`。Head 键控标签、首屏和局部重载已验收。协议 Head 断言、自动测试重载和 SSR 网关及回退已验收。表单验证错误包与版本重载的会话回传已验收。异常页面与请求句柄已验收。根 Blade、直接页面和常用属性修饰已实测。三种原生分页器的滚动协议已验收。实时属性已通过 Reverb 实际事件和局部重载验收。导航标志、跨站跳转和过期回跳已验收。广播推送属性已通过真实 Worker 与官方 Inertia 客户端验收。Inertia Rust 页面契约、Vite 版本、页面参与通用响应组合与页面断言消费者已验收。延迟属性恢复原生应用错误的状态、响应头和来源已实测。LR-02 跨方法选择、重叠域名和显式 HEAD 已验收。默认后备方法已验收。编码斜杠、处理器 URL 往返与路由缓存已验。原生自定义请求部件和正文抽取器已验。请求 ID、响应头和日志关联已实测。类型化 Session 与同一 Cookie、闪存、数据库轮换已验收。Axum 的部件与有界正文适配已实测。裸路由组、显式配置和中间件继承已实测。同域同方法的重复模板在应用启动前拒绝，HTTP 和 Artisan 已验。尾部可选段展开、同路径方法合并及健康检查优先级已实测。不同参数名的同形模板已验收，类型化解码失败时的动态密码旧输入保护已实测，Request 调试和诊断事件字段遮蔽已实测，声明式转换字段的类型化确认已实测，泛型输入与查询转换已通过真实 HTTP，动态确认规则复用字段类型与转换已实测，未转换的类型字段确认值已实测，Head 的游标分页规范地址与前后链接已通过实际 HTTP。编译期 Seeder 已通过三种数据库的实际 Artisan 和 HTTP 验收，SQLite 的 seed_once、测试调用图和 MySQL 保存点已验收。编译期播种进度、迁移前查名和按最终配置发现已通过三库实际 Artisan 与 HTTP。SQLite 文件、MySQL、PostgreSQL 应用测试的独立库分配、回收与默认隔离已验收。编译嵌入 Schema 已通过三库实际 Artisan 和 HTTP。测试库在 Provider 启动完成后刷新，扩展迁移与基线播种已通过三库请求。文件型 SQLite 的槽位复用、迁移和快照指纹、强杀恢复已验收。PostgreSQL 持久槽位、并发及故障恢复已通过实际数据库验收。MySQL 持久槽位、隐式提交后的重建及故障恢复已通过实际数据库验收；其余测试契约继续逐项核对。客户端权限组合和发布验收见专项。 [验收记录](audits/00-02/lr-02-http-testing.md#inertia-页面协议与响应断言)

**回归边界。** LR-01／LR-02 的部分基线曾复现全仓格式、严格 Clippy、语言与启动夹具，以及 Worker 错误文本断言失败。定向检查按账本的真实范围复用，最终固定快照重新运行适用门禁。 [容器与 Worker 基线](audits/00-02/lr-01-macos-container.md) · [HTTP 测试账本](audits/00-02/lr-02-http-testing.md)

LR-03 至 LR-06 按[待办优先级](todo.md#laravel-rust-对齐开发与接续)接手。三语导航已按固定 Rust 章节重排，逐章契约、可运行示例和站点验收继续随实现推进。

LR-03 查询构建器的条件子句、写库选择和结构化聚合投影已在 WSL2 通过三库、TCP、独立 Artisan 和三语示例，聚合投影另通过 Eloquent 作用域消费者。macOS 本机复验随 LR-03 组合执行。 [查询构建器验收](audits/02-04/README.md#lr-03-查询作用域与读写路由) · [聚合投影验收](audits/02-04/README.md#lr-03-聚合投影)

LR-03 的 `Db::using_connection` 和框架任务继承已在 WSL2 用 SQLite、PostgreSQL 和 MySQL 验收，实际 HTTP、Eloquent、Artisan 和流式响应也通过。公开 `Context`、其余任务生命周期和 WSL2 的完整 Worker 失败归 LR-04。 [默认连接验收](audits/02-01/README.md#lr-03-作用域内的默认连接)

LR-03 的随机排序、具名投影、标量子查询投影和排序已在 WSL2 通过三库、HTTP、Artisan、Eloquent 作用域及三语验收。派生表、联结、常用子查询条件和 UNION 的延迟编译也已通过三库及实际消费者。查询执行时的默认和具名连接、显式事务边界及 Eloquent 查询替换已通过定向验收。接续模型默认查询、具名关系过滤、变形计数和写入中的内部表达式，安排 macOS 复验。 [投影与排序验收](audits/02-04/README.md#lr-03-投影与排序的方言编译) · [组合子查询验收](audits/02-04/README.md#lr-03-组合子查询的语句编译) · [执行时选库验收](audits/02-04/README.md#lr-03-查询执行时解析连接)

LR-03 同连接普通查询加入事务已通过三库回归和实际 HTTP、独立 Artisan。手动保存点、跨应用提交回调、取消等待，以及 SQLite 和 MySQL 测试事务回归已实测。PostgreSQL 服务端游标已通过两种预备模式、跨批写入、保存点失效和实际 HTTP／Artisan。SQLite 和 MySQL 已实测首行后弃读及首个响应前取消。原生 SQLx 写池与事务访问已通过三库实测，另经 PostgreSQL TCP HTTP 与独立 Artisan。框架类型化 SQL 查询及 macOS 本机验收继续推进。 [事务作用域验收](audits/02-02/README.md#lr-03-事务作用域与普通查询) · [事务游标验收](audits/02-02/README.md#lr-03-postgresql-事务游标) · [原生 SQLx 验收](audits/02-02/README.md#lr-03-原生-sqlx-访问)

LR-03 模型默认查询的执行连接已在 WSL2 通过三库、TCP HTTP、独立 Artisan、Eloquent 作用域、关系和 Sanctum 实测，三语教程通过站点构建与浏览器验收。类型化预加载 `with` 和模型、集合 `load` 已通过三库、真实 HTTP、独立 Artisan 和三语文档。实例和集合 `load_missing` 已通过三库、实际 HTTP 和独立 Artisan，覆盖部分缓存、逐层补载、重复调用零查询及失败保护。类型化关系 `query` 已通过三库、HTTP、Artisan、三语文档，覆盖声明合并、每父分页、连接和事务。类型化关系存在条件已通过三库、实际 HTTP、独立 Artisan 和三语文档。指定多态目标的筛选、缺失与身份匹配已通过三库、HTTP、Artisan 和三语文档。按多态目标类型预加载及补载已通过三库、HTTP、Artisan 和三语文档，覆盖选库、事务与缓存失败保护。类型化关系计数条件、投影表达式和排序已通过三库、HTTP、Artisan 和三语文档，两参数显式排序迁至 `order_by_column`。类型化 `with_count`、`with_exists` 及模型和集合延迟加载已通过三库、HTTP、Artisan 和三语文档。`ModelList` 的关系、计数和存在加载已在原生切片及 `Vec` 验收。类型化关联列的总和、平均值与最值及延迟加载已通过三库、实际 HTTP、独立 Artisan 和三语文档。类型化中间表声明、预加载和关联写入已通过三库、实际 HTTP、独立 Artisan 和三语文档。`#[model]` 的列水合、单条和多条关系字段、中间表字段及聚合读回已通过实际消费者。声明式模型的 SQL 单条、列表、游标、事务和原连接保存已通过三库验收。SQLite 和 PostgreSQL 的类型化写入返回亦已实测。声明式模型单行创建和实例更新的字段构建器已通过三库、HTTP 和独立 Artisan。声明式查询的类型化批量赋值、数据库增减和按查询主键写入已通过三库、HTTP 和独立 Artisan。`update!` 的实例、查询及已绑定普通关系入口和类型化实例增减已通过三库、HTTP 和独立 Artisan。`row!`、类型化 `insert` 和 `upsert` 已通过三库、HTTP 和独立 Artisan，覆盖字段默认值和分组回滚。同模型 `create!` 数组、类型化输入和 `CreateMany` 已通过三库、HTTP 和独立 Artisan，覆盖回读与模型事件失败时回滚。`create!` 的查询与绑定 `HasMany`／`HasOne` 目标及声明式查询的 `create_many` 已通过三库、HTTP 和独立 Artisan。声明式多对多创建、类型化中间表默认值和显式列值已通过三库、HTTP 和独立 Artisan，关联模型与中间表写入均在同一事务内。声明式所属模型嵌套创建和已有所属模型复用已通过三库、HTTP 和独立 Artisan，覆盖多层外键绑定、具名连接与写入失败回滚。声明式 `has_one`／`has_many` 嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖反向所属关系回填和整批回滚。声明式多对多嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖普通关系的顺序与回填、类型化中间表默认值、具名连接和关联写入失败时整批回滚。声明式多态枚举、类型列和按别名与主键查找已通过三库、HTTP 和独立 Artisan，覆盖未知别名拒绝、共享主键类型和自定义数据库别名。声明式 `morph_to` 字段、单条查询、批量预加载及关系筛选已通过三库、HTTP 和独立 Artisan，覆盖列映射、可空关系及必填目标缺失。声明式 `morph_one`／`morph_many` 查询、选行、通过关系写入及嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖类型与外键绑定、反向缓存和事务回滚。声明式 `morph_to` 已有所属模型赋值、子模型创建时嵌套创建所属模型、实例与查询更新已通过三库、HTTP 和独立 Artisan，覆盖成对列写入、可选关系清空、缓存、具名连接和事务回滚。声明式 `belongs_to` 和 `morph_to` 的所属模型工厂输入已通过三库、HTTP 和独立 Artisan，覆盖工厂状态和回调、同连接复用、延迟生成、具名连接和工厂链回滚。继续核对多态关系宏、序列化往返、关系字段赋值、实例更新表达式和静默更新钩子、链式关系查询写入、其余直接类型化创建方法、工厂作为 `create!` 的写入目标、声明式关系的批量工厂入口、中间表多态字段与输入展开和异步别名。 [模型选库验收](audits/02-04/README.md#lr-03-模型默认查询的执行连接) · [类型化关系预加载验收](audits/02-04/README.md#lr-03-类型化关系预加载) · [类型化关系补载验收](audits/02-04/README.md#lr-03-类型化关系补载) · [类型化关系查询约束验收](audits/02-04/README.md#lr-03-类型化关系查询约束) · [类型化关系存在条件验收](audits/02-04/README.md#lr-03-类型化关系存在条件) · [反向多态方法条件验收](audits/02-04/README.md#lr-03-反向多态方法条件) · [按多态目标预加载验收](audits/02-04/README.md#lr-03-按多态目标预加载) · [类型化关系计数验收](audits/02-04/README.md#lr-03-类型化关系计数和排序) · [类型化关系计数与存在加载验收](audits/02-04/README.md#lr-03-类型化关系计数和存在加载) · [模型切片验收](audits/02-04/README.md#lr-03-模型切片关系加载) · [类型化关系列聚合验收](audits/02-04/README.md#lr-03-类型化关系列聚合) · [类型化中间表验收](audits/02-04/README.md#lr-03-类型化多对多中间表) · [声明式模型验收](audits/02-04/README.md#lr-03-声明式模型和关系字段) · [声明式模型 SQL 验收](audits/02-04/README.md#lr-03-声明式模型的-sql-行读取) · [声明式模型写入验收](audits/02-04/README.md#lr-03-声明式模型的创建与更新) · [声明式模型批量更新验收](audits/02-04/README.md#lr-03-声明式模型的批量更新) · [声明式更新宏验收](audits/02-04/README.md#lr-03-声明式更新宏和实例算术) · [声明式批量写入验收](audits/02-04/README.md#lr-03-声明式模型行与批量写入) · [声明式批量创建验收](audits/02-04/README.md#lr-03-声明式模型的批量创建) · [声明式关系创建验收](audits/02-04/README.md#lr-03-声明式查询与普通关系创建) · [声明式多对多创建验收](audits/02-04/README.md#lr-03-声明式多对多创建与关联) · [声明式所属模型嵌套创建验收](audits/02-04/README.md#lr-03-声明式所属模型嵌套创建) · [声明式子关系嵌套创建验收](audits/02-04/README.md#lr-03-声明式子关系嵌套创建) · [声明式多对多嵌套创建验收](audits/02-04/README.md#lr-03-声明式多对多嵌套创建) · [声明式多态枚举与类型列验收](audits/02-04/README.md#lr-03-声明式多态枚举与类型列) · [声明式多态所属关系查询验收](audits/02-04/README.md#lr-03-声明式多态所属关系查询) · [声明式多态子关系验收](audits/02-04/README.md#lr-03-声明式多态子关系与嵌套创建) · [声明式多态所属关系写入验收](audits/02-04/README.md#lr-03-声明式多态所属关系写入) · [声明式所属模型工厂验收](audits/02-04/README.md#lr-03-声明式所属模型工厂输入)

LR-03 模型 JSON 列的路径、键存在、包含、长度、排序与投影经过 SQLite、MySQL、PostgreSQL、真实 HTTP、独立 Artisan 和三语验收。模型实例和查询的 `update_values` 已经三库、SQLite TCP HTTP、PostgreSQL 独立 Artisan 和三语教程验收，覆盖仅设偏移量、更新后关系刷新及失败回滚。 [模型 JSON 验收](audits/02-02/README.md#lr-03-模型-json-条件与投影) · [模型值更新验收](audits/02-02/README.md#lr-03-模型值与-json-路径更新)

LR-03 类型化模型列加密已通过三库、SQLite TCP HTTP、PostgreSQL 独立 Artisan 和三语验收，含 CBC／GCM 密钥轮换、当前密钥下同值无写入及无效密文的列错误。Socialite 凭据沿可选扩展核对。 [类型化加密验收](audits/02-02/README.md#lr-03-类型化模型列加密)

LR-03 `TypedConnection::query` 与 `Transaction::query::<DB>` 已在 WSL2 通过 SQLite 读写路由与事务、PostgreSQL 数组与游标、MySQL 二进制与多结果集，另经实际 TCP HTTP、独立 Artisan 和三语教程。SQL 模板、默认／显式选库、行映射与精确值已通过定向三库、PostgreSQL TCP HTTP／Artisan 及三语文档。备用游标首个响应已通过三库定向验收，SQLite 已验证提前弃读后监听完成。`raw!` 的绑定和构建器表达式已通过三库及三语教程，PostgreSQL 另验收两种预备模式、TCP HTTP 和独立 Artisan。中立 UUID、ULID 和 IP 参数及解码已通过三库、PostgreSQL 独立 Artisan 与三语教程。`database::Json` 的 SQL 参数和列值见专项验收。JSON 请求条件投影已通过实际 HTTP 正文和查询参数验收。`Enum`／`Newtype` SQL 参数和列解码已通过三库及独立 Artisan。继续核对类型化模型 JSON 列、加密字段与模型类型运算。 [枚举与新类型绑定](audits/02-02/README.md#lr-03-枚举与新类型的-sql-绑定) · [JSON 请求条件投影](audits/02-02/README.md#lr-03-json-请求条件投影) · [类型化 SQL 验收](audits/02-02/README.md#lr-03-框架类型化-sql-查询) · [模板与行映射验收](audits/02-02/README.md#lr-03-sql-模板与行映射) · [游标观测验收](audits/02-02/README.md#lr-03-类型化游标首个响应观测) · [原始表达式验收](audits/02-02/README.md#lr-03-查询构建器原始表达式) · [中立标识符验收](audits/02-02/README.md#lr-03-中立标识符和-ip-地址) · [中立 JSON 验收](audits/02-02/README.md#lr-03-中立-json-sql-参数和列值)

LR-04 Workflows 已核对固定上游的声明、运行、存储、恢复与测试入口。三语队列教程登记现有支持范围。实现从具名 Store、迁移和运行账本接续，随后接独立 Worker 和 Scheduler 推进。 [Workflows 账本](audits/06-04/lr-04-workflows.md)

LR-06 已核对固定 67 章的三语实际目标，并修复繁中配置章节的本地化链接。现有浏览器脚本已覆盖正文指向其他导航章节的片段。逐章 API 和真实示例仍按所属批次验收。 [三语导航账本](audits/laravel-rust-navigation.md)

## 专项与外部条件

Sightengine、腾讯云和阿里云签名回调已在 WSL2 通过 SQLite、PostgreSQL 和 MySQL 配独立 Redis 的 9 组联合验收。覆盖断连接收、延期、补派、Worker 关联及原任务确认，三家默认同库队列的 SQLite 回归和三语浏览器检查也通过。实际供应商回调继续按 CM-04 验收。 [独立队列验收](audits/content-moderation/README.md#signed-callback-redis-recovery)

| 专项 | 接续条件 |
| --- | --- |
| Webhook 与内容审核 | 内容审核回调联调依赖 Webhook 的可靠接收与待关联恢复。Webhook 同时跟进真实跨主机共享后端的功能验收，内容审核继续核对四家文本／图片／视频能力、真实回调与任务查单。账号、公开回调或跨主机环境缺失时继续可控开发，实际限制分别写入账本。 [Webhook 账本](audits/webhooks/README.md) · [内容审核账本](audits/content-moderation/README.md) |
| AI SDK 与模型网关 | 从 G04／G22 的后台流式创建、续读、重启与终态结算接续。S15 默认栈的后台广播子进程此前未写入完成标记，16 MiB 线程栈的定向夹具已通过，正式入口及 Release 仍待复验。其余协议与账务按专项清单。 [E07 交接](todo.md#e07-ai-handoff) · [专项待办](audits/ai/todo.md) |
| Tinker | 以 `41925919f` 及之后的已提交实现接手正式应用适配。实际 Evcxr、ConPTY、命令允许清单、应用闭包和 SQLite 事务已有历史证据，正式应用适配仍需实现与验收，Windows x64 标准 Release 留到发布阶段复验。 [接续计划](plans/tinker-native-repl.md#正式交付与验收) |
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
