# 项目待办

集中列出已发现的未完成事项及条件性后续；已完成范围和验收边界见[当前交接](current.md)及对应主题记录。本页不是全框架审计已经结束的声明，接手时仍须按最新源码和逐项账本核对。

已完成事项及详细验收入口见[待办归档](audits/completed-todo.md)，原计划见[开发计划归档](plans/archive/README.md)。

2026-12-02 起，接续任务优先按 Laravel Rust 核对应用骨架、框架接口和可观察行为，并以 Laravel PHP 补充 Rust 上游未覆盖或未定义的部分。历史验收以各批次记录当时的来源为准。 [上游参考](conventions.md#上游参考)

## Laravel Rust 对齐开发与接续

本轮按[对齐开发方案](plans/laravel-rust-alignment.md)实施。macOS 用于当前开发及本机验收，Linux 64 位用于生产验收，Windows 原生实测放到发布阶段。各批登记实际 SHA、承接范围和平台，已有专项沿各自范围推进。

主线按 LR-01 至 LR-06 排序。各批依赖以受影响的公开契约或实际消费者为单位，依赖已稳定的工作可以并行。专项优先处理会阻塞其他功能的接缝，其余继续沿各自账本推进。每项关闭时登记 OpenRust 与固定上游 SHA、公开入口、差异裁决、实测命令、平台、feature、结果和剩余条件。按[验收清单](conventions.md#验收清单)运行适用检查并单独本地提交。

### 1. LR-01 骨架、容器与运行入口

P0、P1、P2 的定向验收已归档。[LR-01 验收入口](audits/completed-todo.md#lr-01-macos-骨架容器与运行入口)

LR-01 保留显式 Artisan 和现有 `Application::scope(Future)`，跨子系统 Registrar 访问器与聚合发现随对应领域继续核对。后续主线按计划进入 LR-02，Linux 64 位生产验收与 Windows 发布验收归 REL-V01。

### 2. LR-02 HTTP、认证、验证与测试

- [ ] **依赖与范围**。先用 LR-01 已验的路由装配、内核和服务解析。核对路由处理器及参数绑定、URL 与重定向、中间件、请求／响应、Cookie、Session、CSRF、认证与授权、Validation、`TestResponse`；旧验证及断言余项按固定 Rust 源码和测试重新裁决。
- **验收标准**。以应用 HTTP 和公开测试消费者覆盖成功、验证失败、未登录与无权、会话隔离，以及 JSON、Cookie、路由重定向及其参数断言。共享 Session／Cookie 或路由装配有改动时，回归认证入门套件与既有控制器。
- [ ] **路由组公开契约**。链式前缀、域名、中间件、按类型排除及组级模型绑定已通过。裸组、显式配置、作用域错误传播和 Head 分组消费者已复验，同域同方法的重复模板、尾部可选段展开冲突及分方法调度已实测，不同参数名的同形模板在应用启动与缓存读取前拒绝，显式约束、不同域和原生路径扩展已复验。[路由验收](audits/00-02/lr-02-routing.md#链式路由组)
- [ ] **类型化路由处理器**。单个 `Params<T>`、请求具名解析和请求部件抽取通过。CurrentRoute、HandlerId 和应用路由表消费者也通过。按处理器生成普通 URL、签名链接与重定向已通过。跨段通配符和链接回访已通过。参数、服务和类型化配置组合已通过。 路由处理器诊断已通过真实处理器和五种编译拒绝验证。手动 `RouteModel`、`Bound<T>` 与按需查找已通过，模型属性宏和隐式关联绑定继续核对。同一方法的逐段特异性、域名与后备优先级已通过真实 HTTP 和路由缓存。跨方法路径选择、显式 HEAD 与重叠域名已通过 TCP 及路由缓存验收。默认后备方法和 Web CSRF 继承已验。普通参数的编码斜杠与原生 URL 回访已实测。原生自定义请求部件和正文抽取器已通过，含 Precognition。请求 ID 的类型化参数、响应头和日志关联已通过。已验收 Request 的原生传输转换、显式加载、缓存正文和类型化扩展，以及 JSON、表单与上传文件的往返。内容协商已对齐多 Accept 请求头、稳定质量排序及 q=0 排除，经 Request 门面、三语教程、默认探活和异常响应验收。已验收请求头缓存失效、可信来源、原始路径模式、预取及 Bearer 读取。已验收请求级加密器的处理器、异常、门面、旧密钥和多应用隔离。已验收上传文件的客户端元数据、签名类型和字节读取。已验收上传文件数量上限及应用配置。显式正文和上传字节上限已验收。已验收 2 MiB 普通正文、16 MiB 上传与签名存储的默认额度，以及扩展保留额度。已验收上传临时路径、克隆所有权和清理。流式 multipart 写入与原生存储 Builder 继续核对。原生方法覆写、全局中间件时序和显式兼容策略已验收。请求查询 URL 的原生有序键值对和旧门面消费者已验收。Created、NoContent、状态元组和原生响应转换已验收。Response::with 的真实会话回传与 Inertia 响应替换已验收。View 的状态码、响应头、异常及视图断言已验收。Response 和 Created 的字符串响应头、传输及自定义异常渲染已验收。Redirect::back、intended 和数字状态及回传已验收。Download 生成内容、分块及传输失败已验收；File 的应用根相对路径、内联与附件、条件请求和范围已验收；delete_after_send 已通过真实 HTTP 的完整发送、空文件、条件保留和客户端断开验收。JsonStream 及共享流式错误报告已验收。Html 直接响应、可信视图片段与普通数据转义已验收。Streamed 通道、生产者错误和客户端断开已验收。EventStream 的帧、ID、保活、结束与监听关停已验收。File 的 Clone 和 Debug 已通过公开消费者复验。View 的直接 HTML 渲染及流式正文的请求作用域、SSE 视图事件、自定义 IntoResponse、单参数 Response::new、文件及视图响应组合、通用响应元组、响应 Cookie 构造与回传、原生文本和字节及 Axum 响应适配、Inertia 页面响应组合、借用请求处理器的自定义响应已通过消费者验收。普通表单字段数量上限已通过 HTTP、Artisan 和原生请求转交验收。处理器默认 30 秒、路由／组／全局覆盖、超时报告和流式响应已实测。类型化 Session 已复验同一 Store、Cookie、闪存与会话轮换。Axum 部件与正文适配器已实测。类型化函数中间件沿用请求管线，配置参数、抽取和按类型排除均已验收。按值 Request 已通过真实 HTTP、流式正文、Web 会话及三语教程。直接 Axum Query、Form 和 Json 已通过 HTTP 和三语消费者。全局输入延迟正规化及自定义转换已验收。其他直接抽取签名和 Axum 私有路径参数继续核对。编码斜杠与独立参数约束组合已验，依赖完整路径上下文的 PCRE 约束保持原匹配机制，其编码分隔符组合另行核对。无效 UTF-8 的默认 404 和显式 400 模式已实测。无效路径参数的同方法 404、无显式约束模板的跨方法 405 和自动 OPTIONS 已通过 HTTP 及缓存验收。已验收原生 URL 路径连接、分段编码、包资源嵌入和带版本 URL，包模板与 Registrar 随对应批次接续。[路由参数](audits/00-02/lr-02-routing.md#类型化路由参数)
- [ ] **类型化认证**。`Authenticated<U>` 与 `Request::user_as` 已在守卫、Web 会话和 Sanctum 真实消费者通过验收。登录页与首页标记、浏览器回访和显式地址优先已验收。邮箱验证和重置密码页面已通过邮件链接和 TCP 回访。`Auth<U>` 的身份读取、凭据验证、登录与登出已实测。类型化策略与当前密码检查已通过实际请求。策略属性、before 提前决定和访客分派已验收，编译期拒绝不合法签名。`with_auth` 声明会话守卫及编译期模型已通过三库和真实配置缓存验收。认证页面的显式 crate 发现经独立包、HTTP 和实际 Artisan 验收。类型化密码更新、凭据失效、主库读取和并发条件写入已通过三库与真实 HTTP。数据库和内存旧会话主动回收已通过三库、加密会话、混合守卫及清理失败验收。类型化密码哈希与记住登录令牌已通过三库、实际 HTTP 和编译负例。类型化用户身份与 Authenticatable 派生已通过真实守卫和三语 HTTP。类型化自定义用户提供器已通过三库、实际配置缓存和 HTTP。继续核对借用型输入组合和原生模型装配。[认证验收](audits/00-02/lr-02-authentication.md) 原生邮箱验证派生、类型化路由保护、签名、队列邮件和自定义提供器写入均已验收。HTTP 启动已校验验证页面配置，独立 Artisan 仍可执行。验证邮件独立视图已通过实际投递与覆盖验收。原生模型提供器依赖 LR-03 类型化模型和持久化钩子，待联合验收；类型化 MailFake 载荷读取归 LR-04 邮件契约跟踪。类型化请求守卫、每请求按类型的身份缓存和三库跨账号写入防护已验收。
- [ ] **类型化验证**。独立 `Validate`、`Json<T>`、`Valid<T>`、借用版 `ValidRequest<'_, T>`、类型化请求门面、基础输入宏、Serde 输入名称与别名、命名表单与 `InvalidInput`、具体输入字段大小写转换、基础 `Query<T>`、三态字段、嵌套输入、集合及原始计数规则、声明式消息、多项解码错误、枚举及类型化 ID 通过验收。类型化 JSON 422 在请求、门面和 Axum 适配器均已验收多字段解码错误。策略注解支持显式绑定和按需路由模型，已通过实际 HTTP 验收。请求规则可以读取按需模型。已验收 `Rules` 的同字段追加、混合规则元组、显示名、可空、可省略、独立验证及请求流式钩子。`Rules` 的嵌套对象、逐项规则、映射、可空项、项目标签和运行期别名已验收。`Rules::invalid/item_invalid` 的形状错误文案已验收。固定版解码失败时的动态密码路径识别已复核保留。声明规则区分类型诊断与隐式必填，已通过实际 HTTP。请求 Debug 及诊断载荷的密码遮蔽已实测，继续核对子类型别名、无法重建的 Serde 形状。声明式转换的确认值经过 HTTP 验收，泛型输入与查询转换已验收，动态确认规则对转换字段已验收，未转换字段的声明和动态确认已通过表单和 JSON 复验，继续核对组合确认、嵌套无序集合和复杂自定义 Serde 输入。明确命名表的 `exists/unique` 声明、Rust 字段名推断和查询过滤已在三库实测。类型化模型列、命名连接、字段兼容及程序化表规则已在三库验收。忽略用户及路由模型已通过三库 HTTP、访客、空值和 404 验收。请求相关过滤已通过绑定模型主键、条件组合、列表和三库 HTTP 验收。数据库规则构造器消息和类型错误已在三库验收。原生异步自定义规则及旧契约已通过实际 HTTP 和三库验收；字面错误、字段与相邻标签、泛型和逐项自定义规则表达式已通过真实请求验收。自定义字段规则读取正文验证所属请求已通过三库相关 HTTP 及独立失败验收。类型化查询的抽取器、请求实例和 Facade 已通过实际请求上下文验收。查询密码、别名和确认字段已通过真实诊断及会话旧输入验收。独立 Axum 抽取器已通过真实 HTTP 规则读取请求部件、后置正文读取和取消恢复。带前导下划线的字段已通过嵌套类型化引用、别名和查询默认值验收。严格查询拒绝未知空值、已知名称和别名继续按声明回退，已通过 HTTP。类型化查询、正文、仅解码及 Valid 的未知字段错误文案和同次汇总已验收。未知枚举名称与缺少必填字段的分类文案已通过 HTTP 和三语教程。回退时同步移除主名称与别名，反向提交顺序、重复名称与类型错误组合均已验收。查询解码失败时的独立字段规则、可选回退和 400 合并错误已在 TCP 和三语教程验收。Serde 分属性声明时的输入和输出命名及验证路径已验收。URL 编码保留 PHP 顶层点号／空格正规化，固定 Rust 的字面键、重复参数和括号行为在 HTTP 解析范围继续对账。规则输入的数组、对象、根字段、真实上传项、跨层提交别名及相邻字段标签已经验收；已验收类型转换前的字段值、原始键和上传项读取。Serde 定制字段解码的多错误、别名和无效文案已验收。Precognition 选定字段的类型化解码已通过真实 JSON／表单请求和三语教程。固定版动态钩子与脱敏语义已验收，解码不完整时的兄弟字段投影与别名、转换同请求已实测。保留不可恢复输入及含失败项的序列原值，完整逐项投影继续核对。策略注册及完整规则继续核对。类型化请求填充、创建和现有记录更新已在三库验收；模型生成列、通用更新宏和高级写入跟随模型契约继续对账。已复验声明式字符规则、前后缀、位数、嵌套字段关系和拒绝候选。类型化声明的数字、布尔、枚举、UUID 和原始标量文本候选已验收。程序化候选继续使用既有严格 JSON 契约，固定版差异单列。 数值规则已通过，JSON 浮点相邻值已复验。精确 Decimal 类型、独立运算、表单、JSON 字符串和有限范围内的类型化 JSON 数字原文已验收。超出浮点范围的 JSON Decimal 已通过 Valid、借用与按值 Request::parse、别名与嵌套结构的实测。通用 Json、直接 json_as 与原生 Axum 入口已通过精确 Decimal 数字、数值拒绝和输入变更验收。继续核对数据库写入。 日期、时间戳、三种 IP 地址、UUID 和 ULID 字段的隐式格式已通过 HTTP 及三语消费者验收。 URL、UUID、地址及 Rust 正则声明已验收。邮箱默认声明对齐固定 Rust，RFC 和扩展模式继续兼容。旧 builder 的名字差异继续对账。 基本字段存在、接受、同对象 Rust 字段引用和条件声明已验收。程序化条件已验收原始 JSON／表单的类型化字段比较，原同名回调及字符串构造器保持。已解码标量的 f32、日期和时间已通过实际 HTTP，有序列表、无序集合和映射的条件比较已验收。结构体及集合内结构体的条件比较经 JSON／表单验收，已覆盖自定义解码；缺失字段的非空解码默认值已通过结构体、显式正文和查询条件 HTTP 验收；超范围数值继续核对。类型化密码策略、字段覆盖和当前密码声明已实测。密码类型、72 字节上限和声明字段的 HTTP 旧输入保护已验收。程序化密码规则的早停、别名和集合旧输入保护已验收。真实 multipart 的单个、可选、别名及列表文件已通过类型化解码与 HTTP 存储验收。原生文件规则已通过内容签名、集合、文件名及每个文件大小的真实 HTTP 验收。已构造文件的独立验证已通过无请求和真实 multipart 解析后验证。[验证验收](audits/00-02/lr-02-validation.md)
- [ ] **HTTP 测试应用与异常响应**。默认 `TestApp` 语言、根 Error／Result 和基础 HTTP 异常转换已验收。已验收 abort! 宏及实际 HTTP 消费者。已验收应用错误的类型化状态配置。Inertia 延迟属性的应用错误装箱恢复已验收。根 report 已通过实际 HTTP 与 Artisan。根 Error 的精确 Fake 匹配、配置状态后的报告捕获、文件限流顺序和同步报告的 Fake 收尾已验收。HTTP 处理器、全局与路由组中间件、异常渲染及响应回调的 panic 边界已验收。with_errors 与常规 Provider 的原生报告、渲染、响应回调及旧输入过滤已通过。延迟 Provider 的错误优先级在真实首次服务解析前后均已验收。原生异常调试 JSON、HTML 诊断页和生产脱敏已验收。应用精确／状态族错误页及失败回退的原始状态和头已验收。自定义 renderer 的成功视图及失败视图回退已验收，原异常断言与响应头仍保留。最终 respond 回调的视图失败回退已验收。异常附件的默认回退、旧正文头清理及原始异常断言已验收。恢复后继续核对固定版 Testing 的服务替换、应用级测试时钟及其真实消费者。已修复显式 JSON 策略被 API 默认覆盖的问题，默认 API、显式 HTML 与会话跳转已通过。TestResponse 的 `header`、`text`、`cookie`、响应头及 Cookie 存在、点路径计数与重定向目标已验收。会话值读取、类型谓词、命名表单和错误文案断言已验收。处理异常和报告的类型断言已验收。视图自身绑定、类型谓词和实际片段断言已验收。JSON 分层断言已验收。会话测试的认证身份和数值状态码断言已验收。正文流失败、部分正文及旧错误回退均已验收。视图自身 JSON 读取消费者已验收。处理器重定向和签名断言已验收。字符串 Cookie 和附件断言已通过明文、加密、失效 Cookie 及 Unicode 文件名验收。应用级测试请求的方法、请求头、来源、IP、JSON／表单／原始正文与流失败已验收。Cookie 回传与同源重定向已验收，会话预设、模拟身份和克隆后的并发会话已通过数组、MySQL 和 PostgreSQL 驱动。测试请求克隆与调试输出已验收；multipart 附件、严格序列化 JSON 子集／完整／相似匹配及视图自身绑定比较已验收。测试属性宏的独立单元、显式与默认工厂已验收；已验收测试工厂环境与构建器覆盖。根骨架默认工厂已验收，自动迁移每应用的 SQLite 内存库并在测试后回滚。测试 Faker 的按名默认种子及显式覆盖已验收。已验收测试事务内的构建器播种和按需播种。普通 HTML Head 断言、应用配置和路由级 Blade 渲染已验收。Head 套件 Registrar 与资源路由已验收。Inertia 首屏、JSON、版本切换、局部重载、会话闪存与页面断言已验收。Head 游标分页已通过实际 HTTP。编译期 Seeder 的注册、命令事务、单次命令去重和失败回滚已通过 SQLite／MySQL／PostgreSQL 实测。SQLite 的 seed_once、测试调用图和 MySQL 保存点已验收。编译期播种进度、迁移前查名和按最终配置发现已通过三库实际 Artisan 与 HTTP。SQLite 文件、MySQL、PostgreSQL 应用测试的独立库分配、回收与默认隔离已验收。编译嵌入 Schema 已通过三库实际 Artisan 和 HTTP。测试库在 Provider 启动完成后刷新，扩展迁移与基线播种已通过三库请求。文件型 SQLite 的槽位复用、迁移和快照指纹、强杀恢复已验收。PostgreSQL 持久槽位、并发及故障恢复已通过实际数据库验收。MySQL 持久槽位、隐式提交后的重建及故障恢复已通过实际数据库验收；其余测试契约继续逐项核对。已验收 Inertia 稳定 Head 标签与局部重载、协议 Head 断言和自动测试重载。已验收 SSR 网关、配置和回退。原生表单错误包和版本重载的会话回传已验。异常页面与请求句柄已验收。根 Blade 请求作用域、直接页面与常用属性修饰已实测。三种原生分页器的滚动协议已验收。实时属性已通过 Reverb 广播与局部重载验收。历史标志、跨站跳转、过期回跳及闪存失败已实测。广播推送属性已通过真实 Worker 和官方浏览器客户端验收。Inertia Rust 页面契约，包括资源版本、合并、一次性属性及分组重载已验收。客户端组合与发布条件见[公开入口账本](audits/00-02/lr-02-inertia-contracts.md)。[HTTP 测试](audits/00-02/lr-02-http-testing.md)

- [ ] **启动前服务替换**。隔离候选通过 WSL2 的具体类型及 trait 消费者，覆盖 Provider、HTTP、Artisan、跨应用及失败路径。接续 macOS 开发验收，保留 `TestApp::instance` 的调用顺序并合入。 [候选及验证命令](audits/00-02/lr-02-http-testing.md#应用服务替换候选)
- [ ] **应用时钟与 UTC 日历位移**。WSL2 的三库组合已验证 UTC 日历、既有 `Wormhole`、独立应用时钟、签名链接和 Cookie 过期。接续 macOS 本机验收和正式合入。缓存 TTL 归 LR-04。 [候选与组合验收](audits/00-02/lr-02-http-testing.md#应用时钟与-utc-日历位移候选)
- [ ] **会话读取与清理的过期边界**。隔离候选在 WSL2 通过三库、数组和文件的 HTTP／Artisan 时钟回归。接续 macOS 开发验收及三库消费者，随后合入。 [三库预验收与补丁](audits/00-02/lr-02-http-testing.md#三库消费者复验)
- [ ] **并发失效后的会话保存**。核对固定版已有会话的条件写入。从同一 Cookie 发出两个受控顺序的 HTTP 请求，验证先进入的请求在退出完成后返回时，旧 ID 仍无会话记录。分别核对数据库、数组、文件、Redis 和加密包装，保留自定义处理器的公开调用方式。 [固定契约与本地调用链](audits/00-02/lr-02-http-testing.md#并发失效后的会话保存)

### 3. LR-03 数据库、模型、Redis 与搜索

- [ ] **依赖与范围**。依赖 LR-01 的配置、迁移与驱动装配。先核对 Query Builder、Schema、事务、迁移与种子，再核对模型关系、工厂、类型转换、分页、Redis 和搜索。保留应用模型、Repository、Service 的职责；数据库搜索与 Scout 的接口接缝交 LR-05 合验。
- [ ] **Query Builder 公开契约**。查询作用域、条件子句、显式写库路由、结构化聚合投影、随机排序、标量子查询及派生表、联结、谓词和 UNION 的语句编译已在 WSL2 通过三库、HTTP、Artisan 和三语示例验收。执行时的连接解析已覆盖构建和执行分处不同作用域、Eloquent 查询替换及显式事务。继续核对其他子查询形态、具名关系及写入内部表达式，并在 macOS 复验。 [查询构建器验收](audits/02-04/README.md#lr-03-查询作用域与读写路由) · [聚合投影验收](audits/02-04/README.md#lr-03-聚合投影) · [投影与排序验收](audits/02-04/README.md#lr-03-投影与排序的方言编译) · [组合子查询验收](audits/02-04/README.md#lr-03-组合子查询的语句编译) · [执行时选库验收](audits/02-04/README.md#lr-03-查询执行时解析连接)
- [ ] **连接与事务**。门面的任务级默认连接与框架任务继承已通过 WSL2 三库、HTTP、Artisan 及流式回归。执行时的默认和具名连接已通过三库。普通查询加入事务、保存点回滚、提交回调、任务与分支限制已通过定向实测。PostgreSQL 服务端游标的快照、保存点和流式回退已通过定向实库回归，跨批读写另通过 TCP HTTP 和独立 Artisan。SQLite 和 MySQL 已实测处理首行后弃读及首个响应前取消。原生 SQLx 的写池借用、事务守卫及测试隔离已通过三库，PostgreSQL 另经实际 HTTP 和 Artisan。继续实现框架类型化 SQL 查询并完成 macOS 本机复验。 [默认连接验收](audits/02-01/README.md#lr-03-作用域内的默认连接) · [执行时选库验收](audits/02-04/README.md#lr-03-查询执行时解析连接) · [事务作用域验收](audits/02-02/README.md#lr-03-事务作用域与普通查询) · [事务游标验收](audits/02-02/README.md#lr-03-postgresql-事务游标) · [原生 SQLx 验收](audits/02-02/README.md#lr-03-原生-sqlx-访问)
- [ ] **类型化 SQL 与模板**。直接类型化查询已验收 SQLite 读写和事务、PostgreSQL 数组、事务游标与 HTTP／Artisan、MySQL 二进制和多结果集及三语文档。SQL 模板的显式与默认选库、绑定和行映射已通过三库、PostgreSQL HTTP／Artisan、编译负例及三语验收。类型化备用游标已验收首个成功响应和弃读时的异步监听。`raw!` 已验收表达式绑定和实际消费者。UUID、ULID 和 IP 已通过三库、PostgreSQL 独立 Artisan 和三语文档。应用 JSON 派生和集合的 SQL 参数与列值见专项验收。JSON 请求条件投影已通过实际 HTTP 正文和查询参数验收。`Enum`／`Newtype` SQL 模板绑定和解码已通过三库及独立 Artisan。继续核对无列上下文的中立表达式、其他构建器表达式及 macOS 本机。 [枚举与新类型绑定](audits/02-02/README.md#lr-03-枚举与新类型的-sql-绑定) · [类型化 SQL 验收](audits/02-02/README.md#lr-03-框架类型化-sql-查询) · [模板与行映射验收](audits/02-02/README.md#lr-03-sql-模板与行映射) · [游标观测验收](audits/02-02/README.md#lr-03-类型化游标首个响应观测) · [原始表达式验收](audits/02-02/README.md#lr-03-查询构建器原始表达式) · [中立标识符验收](audits/02-02/README.md#lr-03-中立标识符和-ip-地址) · [中立 JSON 验收](audits/02-02/README.md#lr-03-中立-json-sql-参数和列值) · [JSON 请求条件投影](audits/02-02/README.md#lr-03-json-请求条件投影)
- [ ] **模型查询和关系**。默认查询执行时选库、具名及显式选库、具名关系过滤、事务和已加载模型保存已通过 WSL2 三库实测。HTTP、Artisan、关系与 Sanctum 消费者和三语教程也已通过。模型 JSON 字段条件、投影、排序，以及类型化加密和密钥轮换已通过三库、实际 HTTP、独立 Artisan 与三语文档。有序模型值和 JSON 路径更新已通过三库、实际 HTTP、独立 Artisan 与三语教程，含限定主键、关系刷新和失败回滚。类型化关系方法、嵌套合并、元组预加载及模型和集合的 `load` 已通过三库、HTTP、Artisan、Telescope 和三语文档。模型和集合的类型化 `load_missing` 已验收逐层补载、筛选缓存和空结果保留。类型化查询约束已验收声明合并、每父分页、关联连接和事务。类型化关系存在条件已验收嵌套、组合筛选、连接和事务。指定多态目标的存在、缺失与身份匹配已通过三库和实际入口。按多态目标的查询模板与子关系补载已通过三库与实际入口。类型化关系计数比较、投影表达式与排序已通过三库与实际入口。类型化 `with_count`、`with_exists`、`load_count` 和 `load_exists` 已通过三库与实际入口。`ModelList` 的切片与 `Vec` 关系加载和主键读取已通过实测。类型化关联列的数值及有序聚合已通过三库和实际消费者。类型化中间表声明、加载、聚合和关联写入已通过三库与实际消费者。`#[model]` 列水合、普通关系字段、类型化中间表和聚合读回已通过三库。声明式模型 SQL 行解码、原连接保存、游标、事务及驱动支持的类型化写入返回已验收。声明式模型单行创建和实例更新的字段构建器已通过三库、HTTP 和独立 Artisan。声明式查询的类型化批量赋值、数据库增减和按查询主键写入已通过三库、HTTP 和独立 Artisan。`update!` 的实例、查询及已绑定普通关系入口和类型化实例增减已通过三库、HTTP 和独立 Artisan。`row!`、类型化 `insert` 和 `upsert` 已通过三库、HTTP 和独立 Artisan，覆盖字段默认值和分组回滚。同模型 `create!` 数组、类型化输入和 `CreateMany` 已通过三库、HTTP 和独立 Artisan，覆盖回读与模型事件失败时回滚。`create!` 的查询与绑定 `HasMany`／`HasOne` 目标及声明式查询的 `create_many` 已通过三库、HTTP 和独立 Artisan。声明式多对多创建、类型化中间表默认值和显式列值已通过三库、HTTP 和独立 Artisan，关联模型与中间表写入均在同一事务内。声明式所属模型嵌套创建和已有所属模型复用已通过三库、HTTP 和独立 Artisan，覆盖多层外键绑定、具名连接与写入失败回滚。声明式 `has_one`／`has_many` 嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖反向所属关系回填和整批回滚。声明式多对多嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖普通关系的顺序与回填、类型化中间表默认值、具名连接和关联写入失败时整批回滚。声明式多态枚举、类型列和按别名与主键查找已通过三库、HTTP 和独立 Artisan，覆盖未知别名拒绝、共享主键类型和自定义数据库别名。声明式 `morph_to` 字段、单条查询、批量预加载及关系筛选已通过三库、HTTP 和独立 Artisan，覆盖列映射、可空关系及必填目标缺失。声明式 `morph_one`／`morph_many` 查询、选行、通过关系写入及嵌套创建已通过三库、HTTP 和独立 Artisan，覆盖类型与外键绑定、反向缓存和事务回滚。声明式 `morph_to` 已有所属模型赋值、子模型创建时嵌套创建所属模型、实例与查询更新已通过三库、HTTP 和独立 Artisan，覆盖成对列写入、可选关系清空、缓存、具名连接和事务回滚。声明式 `belongs_to` 和 `morph_to` 的所属模型工厂输入已通过三库、HTTP 和独立 Artisan，覆盖工厂状态和回调、同连接复用、延迟生成、具名连接和工厂链回滚。声明式工厂作为 `create!` 的创建目标已通过三库、HTTP 和独立 Artisan，覆盖工厂状态顺序、显式关系覆盖、声明别名、字段设置器、具名连接及工厂回调回滚。工厂创建构建器的 `.recycle()` 已通过三库、HTTP 和独立 Artisan，覆盖嵌套所属模型、批量子工厂、具名连接筛选与跨创建隔离。单条和批量 `r#for` 已支持声明式所属关系方法，三库、HTTP 和独立 Artisan 已验收生成与复用所属模型、共享缓存、显式覆盖和跨连接拒绝。单条和批量工厂及创建构建器已支持普通和多态子关系的类型化 `has`，三库、HTTP 和独立 Artisan 已验收子记录数量、正反向关系回填、回收复用和事务回滚。工厂及创建构建器的普通多对多 `has` 已通过三库、HTTP 和独立 Artisan，覆盖生成、已有模型、位置赋值、类型化中间表和冲突回滚。声明式多态中间表及工厂 `has` 已通过三库、HTTP 和独立 Artisan，覆盖正反向关系、类型与主键展开、类型化写入、同步隔离及序列化往返。多对多关系的 `query()` 和 `joined()` 已通过三库、HTTP 和独立 Artisan，覆盖中间表条件更新、按类型隔离、读取、分页和游标。`HasMany`／`MorphMany` 的链式筛选、排序、更新、删除和通过查询创建已通过三库、HTTP 和独立 Artisan。继续核对多态关系宏、序列化往返、关系字段赋值、实例更新表达式和静默更新钩子、其余关系类型的链式读写及多值子关系的直接终结方法、其余直接类型化创建方法、异步别名、Socialite 凭据的类型化接入和 macOS 本机。 [模型选库验收](audits/02-04/README.md#lr-03-模型默认查询的执行连接) · [模型 JSON 验收](audits/02-02/README.md#lr-03-模型-json-条件与投影) · [类型化加密验收](audits/02-02/README.md#lr-03-类型化模型列加密) · [模型值更新验收](audits/02-02/README.md#lr-03-模型值与-json-路径更新) · [类型化关系预加载验收](audits/02-04/README.md#lr-03-类型化关系预加载) · [类型化关系补载验收](audits/02-04/README.md#lr-03-类型化关系补载) · [类型化关系查询约束验收](audits/02-04/README.md#lr-03-类型化关系查询约束) · [类型化关系存在条件验收](audits/02-04/README.md#lr-03-类型化关系存在条件) · [反向多态方法条件验收](audits/02-04/README.md#lr-03-反向多态方法条件) · [按多态目标预加载验收](audits/02-04/README.md#lr-03-按多态目标预加载) · [类型化关系计数验收](audits/02-04/README.md#lr-03-类型化关系计数和排序) · [类型化关系计数与存在加载验收](audits/02-04/README.md#lr-03-类型化关系计数和存在加载) · [模型切片验收](audits/02-04/README.md#lr-03-模型切片关系加载) · [类型化关系列聚合验收](audits/02-04/README.md#lr-03-类型化关系列聚合) · [类型化中间表验收](audits/02-04/README.md#lr-03-类型化多对多中间表) · [声明式模型验收](audits/02-04/README.md#lr-03-声明式模型和关系字段) · [声明式模型 SQL 验收](audits/02-04/README.md#lr-03-声明式模型的-sql-行读取) · [声明式模型写入验收](audits/02-04/README.md#lr-03-声明式模型的创建与更新) · [声明式模型批量更新验收](audits/02-04/README.md#lr-03-声明式模型的批量更新) · [声明式更新宏验收](audits/02-04/README.md#lr-03-声明式更新宏和实例算术) · [声明式批量写入验收](audits/02-04/README.md#lr-03-声明式模型行与批量写入) · [声明式批量创建验收](audits/02-04/README.md#lr-03-声明式模型的批量创建) · [声明式关系创建验收](audits/02-04/README.md#lr-03-声明式查询与普通关系创建) · [声明式多对多创建验收](audits/02-04/README.md#lr-03-声明式多对多创建与关联) · [声明式所属模型嵌套创建验收](audits/02-04/README.md#lr-03-声明式所属模型嵌套创建) · [声明式子关系嵌套创建验收](audits/02-04/README.md#lr-03-声明式子关系嵌套创建) · [声明式多对多嵌套创建验收](audits/02-04/README.md#lr-03-声明式多对多嵌套创建) · [声明式多态枚举与类型列验收](audits/02-04/README.md#lr-03-声明式多态枚举与类型列) · [声明式多态所属关系查询验收](audits/02-04/README.md#lr-03-声明式多态所属关系查询) · [声明式多态子关系验收](audits/02-04/README.md#lr-03-声明式多态子关系与嵌套创建) · [声明式多态所属关系写入验收](audits/02-04/README.md#lr-03-声明式多态所属关系写入) · [声明式所属模型工厂验收](audits/02-04/README.md#lr-03-声明式所属模型工厂输入) · [声明式工厂目标验收](audits/02-04/README.md#lr-03-声明式工厂创建目标) · [工厂创建构建器复用验收](audits/02-04/README.md#lr-03-工厂创建构建器复用模型) · [类型化工厂所属方法验收](audits/02-04/README.md#lr-03-工厂接受声明式所属关系方法) · [类型化工厂子关系验收](audits/02-04/README.md#lr-03-工厂接受声明式子关系方法) · [多对多工厂验收](audits/02-04/README.md#lr-03-工厂通过多对多关系方法挂接模型) · [声明式多态中间表验收](audits/02-04/README.md#lr-03-声明式多态中间表关系) · [多对多链式查询验收](audits/02-04/README.md#lr-03-多对多链式查询与中间表结果) · [绑定子关系查询验收](audits/02-04/README.md#lr-03-绑定子关系的链式查询与创建)
- **验收标准**。公开消费者验证 SQL 与参数、迁移及回滚、事务和锁、模型读写及关联加载、分页边界、索引更新和搜索结果。共享数据库变更覆盖 SQLite、PostgreSQL 18、MySQL 8.4，Redis 路径使用独占 Redis 8；驱动专属行为按对应方言验收。

### 4. LR-04 核心服务与运行生命周期

- [ ] **依赖与范围**。依赖 LR-01 的配置、容器和进程入口。涉及事务、共享状态或持久化任务时使用 LR-03 对应契约。按调用链核对缓存、存储、事件、队列、调度、广播、通知、邮件、Slack、短信、HTTP 客户端、进程、哈希／加密、日期／字符串／Lottery、错误／日志／Tracing 和渲染。先确定 Context、Task、Workflow、Inertia、Head 的本地对应和缺口。
- **验收标准**。从应用、独立 Worker 和 Scheduler 验证提交后派发、重试、失败恢复、作用域隔离及正常关停。共享缓存按 Redis、database、file 覆盖；视图及前端入口验证真实渲染响应和所支持的协议；持久任务覆盖暂停、恢复和重复执行。

- [ ] **SQLite Worker 回归**。WSL2 的完整 Worker 用例在当前实现和 LR-03 改动前的框架基线均有失败，复核 `queue:restart`、`JobPopped` 拒绝后的重试及条件释放的重新领取。 [运行记录](audits/02-01/README.md#lr-03-作用域内的默认连接)
- [ ] **持久化 Workflow**。按固定上游核对声明和启动、三库 Store、步骤重放、类型化等待和签名恢复、Artisan 运维及测试替身。沿用 Queue 和 Scheduler，实测独立 Worker 重启、重复唤醒、租约竞争和终态门禁。三语正文已登记当前支持范围。 [LR-04 Workflows](audits/06-04/lr-04-workflows.md)

### 5. LR-05 可选扩展

- [ ] **依赖与范围**。依赖 LR-01 的包发现与资源发布。分别用 LR-02 的身份和 HTTP、LR-03 的模型和搜索、LR-04 的上下文和广播／队列契约支撑相应包。第一轮处理 Reverb、Scout、Pennant、Socialite，其余扩展按[专项优先级](#专项开发优先级)及各自账本收口。
- **验收标准**。逐包核对公开类型、配置和消费者，验证 feature 关闭、单独和相关组合启用，检查资源发布、配置缓存及迁移。从 HTTP、Artisan、Worker 或协议客户端运行适用路径，覆盖鉴权失败、状态隔离、错误传播和恢复；保留外部服务未验项。

### 6. LR-06 三语文档与交付准备

- [ ] **依赖与范围**。三语导航已按固定 Rust 章节重排。随 LR-01 至 LR-05 逐项记录实际行为，对照固定 Rust 的 67 个入口标注同等、部分对应、Rust 适配或缺口；沿用现有页面路径和项目扩展文档。最终交付组合依赖适用批次闭合。
- **验收标准**。简中、繁中和英文的章节、命令、配置与支持边界一致。运行相关教程与生成模板，完成三语内容、链接、站点构建和浏览器检查；固定提交、锁文件、目标和 feature 后进入 [REL-V01](#平台与发布条件)。
- **链接验收进度**。67 个固定章节的三语目标已核对。浏览器 scope 检查在两个站点前缀中核对正文指向导航章节的片段。逐章契约与示例继续使用各批消费者证据。 [三语导航账本](audits/laravel-rust-navigation.md)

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

- [ ] **CM-00 文本／图片／视频内容审核（四家已确认，实施中）**：接续[内容安全开发计划](plans/content-moderation.md)。[工程核对和外部驱动验收](audits/content-moderation/README.md)已记录。[四家协议复验](audits/content-moderation/four-provider-recheck.md)覆盖12条文本／图片／点播路径并记录真实项目条件。用户已确认国内阿里云＋腾讯云、海外Sightengine＋Hive全部接入，并再次明确外部自定义驱动是必交付能力：独立crate实现公开契约，经Provider注册与具名配置走同一调用通道，无需修改框架枚举；验收包含部分能力、公开结果构造及异步任务跨进程恢复。其余采用计划建议：独立可选包、Manager／Provider／外部自定义驱动、强类型异步契约，复用HTTP Client／Storage／Queue，分离审核与发布，未完成／失败保持待审，Review交人工。按CM-00落实工程细节，再按CM-01至CM-05分批实施，CM-V01至CM-V19按共享／逐家能力分项验收；不能将Hive降为备选、只做文本就关闭全媒体范围或以共享Manager测试代替四家消费者。七项审计欠缺已按D-01至D-07补齐决策：配置／凭据版本绑定、可靠回调接收与提前通知补偿、父子任务终态、四家必需能力闭合、凭据引用与输出保护、有限限流／查询预算及批次顺序，详见计划第8节；用户随后要求独立Webhook扩展，接收基础按WH计划复用，CM-03依赖可靠接收接缝，联合消费者不设循环前置。持续目标已开始实施。外部驱动底座和阿里云／腾讯云文本及图片的本地协议验收已记录，Sightengine 与 Hive 的文本和视觉图片已通过本地协议验收。Hive 独立 OCR 已补验，阿里云、腾讯云及 Sightengine 点播已完成本地协议验收。四家驱动共用的[凭据挂载与修订](audits/content-moderation/README.md#credential-revisions)已通过缓存、HTTP、Artisan 和独立 Worker；[固定配置修订查单](audits/content-moderation/README.md#profile-revisions)已补验。[父审核与点播检查同库落单](audits/content-moderation/README.md#review-storage)已通过三库 HTTP、Artisan 和独立 Worker；[点播领取、送审与失联补偿](audits/content-moderation/README.md#submission-lease)已通过三库。[查单租约、持续预算和必检覆盖](audits/content-moderation/README.md#query-budget)已实测；[Scheduler 定时补派](audits/content-moderation/README.md#review-recovery)已通过数据库／Redis 队列；[Sightengine 账户回调验签与通用接收](audits/content-moderation/README.md#sightengine-callback-signature)以及[提前回调延期、关联和原任务查单](audits/content-moderation/README.md#sightengine-callback-association)已通过三库。[Hive V2 点播提交](audits/content-moderation/README.md#hive-video-submission)及[显式 V1 查单](audits/content-moderation/README.md#hive-video-summary)已通过三库本地协议验收，[点播 OCR 与语音](audits/content-moderation/README.md#hive-video-modalities)也已补验；[腾讯云 VM 点播回调](audits/content-moderation/README.md#tencent-video-callback)和[阿里云增强版点播回调](audits/content-moderation/README.md#aliyun-video-callback)已通过三库。[Hive 无签名查单提示](audits/content-moderation/README.md#hive-lookup-hint)已通过三库。[复合审核多项必检](audits/content-moderation/README.md#review-groups)已通过三库。[单项点播取消](audits/content-moderation/README.md#review-cancellation)已补验。[复合审核原子取消](audits/content-moderation/README.md#group-cancellation)已通过三库。[人工裁决与内容修订发布门禁](audits/content-moderation/README.md#review-decision)已通过三库。[查单 Retry-After](audits/content-moderation/README.md#query-retry-after)已通过三库。[共享账户速率](audits/content-moderation/README.md#account-rates)已通过三库。[账户在途租约](audits/content-moderation/README.md#account-in-flight)已通过三库。[Sightengine 短视频语音](audits/content-moderation/README.md#sightengine-short-speech)已通过三库。[迟到结果诊断](audits/content-moderation/README.md#late-video-notices)已通过三库。[Sightengine 长视频可信分段覆盖](audits/content-moderation/README.md#sightengine-speech-segments)已通过三库。[内容修订撤回门禁](audits/content-moderation/README.md#revision-withdrawal)已通过三库。[已撤回审核清理及回调关联](audits/content-moderation/README.md#withdrawn-review-purge)已通过三库。Hive 正式账号及公开回调、真实模态覆盖、其它回调及四家真实供应商验收继续推进。缺真实账号或合同的范围单列。机器翻译DRV-03、Lang Loader DRV-06与本计划独立；病毒扫描、PII、哈希、自托管、直播等不作为首版默认依赖。

- [x] **签名回调的本地装配与复验**。三家独立 Redis 队列通过 SQLite、PostgreSQL 和 MySQL 的签名接收、断连、延期唤醒、恢复 Artisan、Worker 关联与原任务确认。SQLite 的默认同库队列亦已复验。真实供应商回调继续按 CM-04 验收。 [三库联合验收](audits/content-moderation/README.md#signed-callback-redis-recovery)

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
