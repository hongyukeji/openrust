# 当前交接

更新时间：2026-11-26。已完成专项计划已删除，历史原文由 Git 保存；实际验收与支持限制保留在既有主题记录。归档不代表全框架对齐或正式发布完成。

Git 默认流程已于 2026-11-23 更新：已授权任务完成并通过相关验证后单独本地提交，不推送；当次明确例外优先，详见[项目规范](conventions.md#git-操作)。下文历史授权描述保留为当时状态，不代替最新通用规则。

2026-12-02 起，接续任务优先按 Laravel Rust 核对应用骨架、框架接口和可观察行为，并以 Laravel PHP 补充 Rust 上游未覆盖或未定义的部分。历史验收以各批次记录当时的来源为准。 [上游参考](conventions.md#上游参考)

## 正在推进与等待条件

- LR-01 P0 在 macOS ARM64、Rust 1.95.0 完成隔离 MySQL 8.4／Redis 8 的 `init:full` 安装与重跑，以及源码和独立制品的 HTTP／Artisan 启停、GET／HEAD 探活和退出码验收。组合复验修复 Prelude 导入导致的用户套件安装回归，完整首装和幂等重跑已重验。[P0 验收](audits/00-02/lr-01-health-routing.md#p0-macos-初装与实际进程入口)
- LR-01 P1 的容器、HTTP／Artisan／Worker 作用域、应用惰性解析及类型化 Registrar 已通过定向验收。惰性启动允许取消单个等待者。显式启动、作用域签名和跨子系统发现的差异留档。[P1 验收](audits/00-02/lr-01-macos-container.md)
- LR-01 P2 的 macOS 默认骨架已通过实际 HTTP、Artisan、缓存往返、SQLite 迁移与回滚和可选套件启停。应用与测试 Prelude 已接入三语文档，完整上游 Prelude 涉及的各章节入口继续跟踪。[P2 验收](audits/00-02/lr-01-macos-skeleton.md)
- LR-02 的路由文件支持 Web、API 与无组路由按声明顺序累加，可用显式 `&mut Router` 或原有无参 Facade。默认和 Sanctum 组合均通过 HTTP、Artisan 与三语文档验收。原生签名 Webhook 已在无组入口通过实际 HTTP、Artisan 和独立 SQLite Worker。[路由验收](audits/00-02/lr-02-routing.md)
- LR-02 的 `Router::on` 已验证标准方法集合、GET 自动提供 HEAD、无效列表原子拒绝以及 Artisan 列表。旧扩展方法兼容保留，重复定义仍在核对。[多方法路由](audits/00-02/lr-02-routing.md#多方法路由)
- LR-02 已接通链式路由组的前缀、域名和中间件，保留原有组入口。嵌套继承、域名覆盖、错误恢复、真实 TCP 和 Artisan 路由缓存复验通过。[路由组](audits/00-02/lr-02-routing.md#链式路由组)
- LR-02 路由组和单条路由可以按类型排除中间件。真实 TCP 验证普通 Web 路由仍校验 CSRF，Artisan 对照确认 Session 保留。[中间件排除](audits/00-02/lr-02-routing.md#按类型排除路由中间件)
- LR-02 组级模型绑定已通过实际 TCP、SQLite、MySQL 8.4.13 和 Artisan 路由缓存验收。覆盖组继承、子组与单条路由覆盖、同级隔离及关联错误 404。[组级模型绑定](audits/00-02/lr-02-routing.md#组级模型绑定)
- LR-02 的 `Params<T>` 和 `Request::route_as` 已通过真实 HTTP、Artisan 及门面和绑定回归。覆盖可选段、域名参数顺序、无效值 404 和处理器声明错误 500。[类型化参数](audits/00-02/lr-02-routing.md#类型化路由参数)
- LR-02 增加 `routing::debug_handler`，真实路由、正文提取和五类编译诊断均通过。[处理器诊断](audits/00-02/lr-02-routing.md#路由处理器诊断)
- LR-02 的 `CurrentRoute` 和处理器类型匹配已通过 TCP、名称匹配与 Request Facade 回归。路由中间件可读取匹配后的域名与参数，Artisan 输出兼容。[当前路由](audits/00-02/lr-02-routing.md#当前路由与处理器身份)
- LR-02 的 `Application::routes()` 可以按实际处理器查看已装配路由，覆盖路由替换、后备排序、真实 TCP、Artisan 和 Sanctum。[应用路由表](audits/00-02/lr-02-routing.md#应用路由表)
- LR-02 的 `route!`、`url::route` 和 `route_to` 已通过实际链接回访及 Artisan，域名、可选参数、模型字段与旧 URL 回归通过。[按处理器生成 URL](audits/00-02/lr-02-routing.md#按处理器生成-url)
- LR-02 的处理器签名链接通过真实 HTTP，验证正常访问、来源或查询变化、应用时钟到期和旧签名回归。[签名链接](audits/00-02/lr-02-routing.md#按处理器生成签名链接)
- LR-02 的 `redirect!` 与 `http::Redirect::route` 已通过真实 TCP，覆盖状态、查询、片段、重定向后的会话闪存及异常回退。[按处理器重定向](audits/00-02/lr-02-routing.md#按处理器重定向)
- LR-02 的跨段通配符已通过实际 TCP 与 Artisan 缓存验收，覆盖链接回访、相对 URL 的路径编码、重定向与普通路由优先。[跨段通配符](audits/00-02/lr-02-routing.md#跨段通配符)
- LR-02 同一方法的逐段路由优先级已通过实际 HTTP、Artisan 缓存和后备回归。[路由优先级](audits/00-02/lr-02-routing.md#同一方法的逐段路由优先级)
- LR-02 的 `Params<T>` 可与 `Inject<T>`、`Section<T>` 在同一异步处理器组合，已验真实 TCP、无容器直接分发和服务发现。[抽取组合](audits/00-02/lr-02-routing.md#路由参数与服务抽取组合)
- LR-02 的独立 `Validate` 可在已构造的 Rust 结构体上声明和执行规则。真实 TCP 验证 200／422，Artisan 消费者验证应用注册的扩展规则。类型化请求解码与授权继续核对。[验证验收](audits/00-02/lr-02-validation.md)
- LR-02 接入 `Json<T>` 和 `Request::json_as<T>()`，覆盖对象、数组、标量正文和正文错误的真实 HTTP 消费者。[类型化 JSON 验收](audits/00-02/lr-02-validation.md#类型化-json-正文)
- LR-02 的 `Valid<T>` 已通过实际 Guard、表单／JSON、请求规则、Precognition 和 Artisan 验收。完整字段解码及模型填充继续对照。[请求授权验收](audits/00-02/lr-02-validation.md#请求授权和类型化验证)
- LR-02 的 `ValidRequest<'_, T>` 保留对实际请求的独占借用，动作修改的输入可在响应阶段读回。Request 门面的类型化读取也已通过 TCP 验收。[请求上下文验收](audits/00-02/lr-02-validation.md#已验证输入与原请求同用)
- LR-02 输入声明宏和 `Request::parse` 已接入，规则与字段错误使用 Serde 输入名称。继续处理输入变换、模型填充和完整错误汇总。[输入声明验收](audits/00-02/lr-02-validation.md#输入声明与类型化解析)
- LR-02 的 `invalid!` 和提交表单名已经过真实 Web 会话与 API 验收。规则错误和业务错误使用同一表单实例，旧输入与敏感字段沿用原行为。[命名表单验收](audits/00-02/lr-02-validation.md#业务验证错误与命名表单)
- LR-02 基础输入宏已支持字段大小写转换，实际 SQLite 唯一规则读取转换后的值，Web 回填保留原始值。[输入转换验收](audits/00-02/lr-02-validation.md#输入字段大小写转换)
- LR-02 的 `Query<T>` 已验证只读取 URL 查询字符串，支持可选值回退，可与路由参数和 JSON 正文同用。[查询验收](audits/00-02/lr-02-validation.md#类型化查询参数)
- LR-02 的 `Sometimes<T>` 已用真实 PATCH、独立验证和查询区分缺失、显式 null 与提交值。[三态字段验收](audits/00-02/lr-02-validation.md#三态字段与可空输入)
- LR-02 已接通嵌套对象、列表及映射的子字段验证。真实 JSON 和表单请求验证错误路径、确认值和类型转换。[嵌套输入验收](audits/00-02/lr-02-validation.md#嵌套输入与子字段规则)
- LR-02 的集合声明支持逐项规则、大小和键限制。以真实 HTTP 和 SQLite 验证超限短路、逐项查询和深层子规则。[集合验收](audits/00-02/lr-02-validation.md#集合的逐项规则与数量限制)
- LR-02 已验收列表和映射的成员检查及去重规则，覆盖类型化数值、布尔值、原始 JSON 和表单输入。[成员比较](audits/00-02/lr-02-validation.md#类型化集合成员比较)
- LR-02 的字段标签、逐项标签和规则消息通过实际 HTTP 及三语教程示例。字段错误键和 `validated()` 的有效选择保持兼容。[消息与标签](audits/00-02/lr-02-validation.md#声明式规则消息与字段标签)
- LR-02 的字段与逐项 `invalid` 消息通过类型化请求、显式解析、查询及三语教程验收。集合短路同时过滤子项解码错误。[类型错误提示](audits/00-02/lr-02-validation.md#类型不匹配的消息)
- LR-02 的 `Enum` 与 `Newtype` 已通过输入和路由验收，覆盖别名、类型化 ID 的边界、链接生成和包装的文本转换。[枚举和类型化 ID](audits/00-02/lr-02-validation.md#枚举和类型化-id)
- LR-02 已通过真实 HTTP 验证多个同级字段的解码错误，覆盖显式解析、查询回退和实际提交的 Serde 别名。[多字段解码错误](audits/00-02/lr-02-validation.md#同级字段的多个解码错误)
- LR-02 的集合上限和重复项校验保留原始提交数量，集合下限使用解码数量。嵌套集合、字段转换和原有动态验证已复验。[原始数量](audits/00-02/lr-02-validation.md#去重集合的原始数量)
- LR-02 的嵌套解码可同时报告子对象和集合的多个字段错误，以实际 JSON 和表单验证路径及上限。[嵌套解码错误](audits/00-02/lr-02-validation.md#嵌套对象与集合的多个解码错误)
- LR-02 的 Serde 别名已接通字段规则、错误键、查询回退及上传路径，真实请求和现有消费者回归通过。[别名验收](audits/00-02/lr-02-validation.md#别名提交的规则错误键与上传)
- LR-02 的表单策略注解已在真实 HTTP 验证授权先于输入解码，策略与处理器共享显式绑定的模型，覆盖 403、策略隐藏和缺记录的 404。[表单策略](audits/00-02/lr-02-validation.md#表单的类型化策略授权)
- LR-02 的 `RouteModel`、`Bound<T>` 和 `Request::model` 已通过真实 TCP，并通过三语教程复验同一请求的动态规则与记录查找。模型宏与隐式策略接入仍待核对。[按需模型](audits/00-02/lr-02-routing.md#按需路由模型)
- LR-02 的文本、位数和字段关系规则已接通类型化声明。真实 JSON、表单以及 MySQL 验证回归通过，三语示例已编译运行。[声明式文本规则](audits/00-02/lr-02-validation.md#声明式文本位数与字段关系)
- LR-02 的数值规则支持上下界、闭区间、同对象字段比较、小数位和精确倍数，已通过实际 HTTP、Artisan 与三语示例。JSON 浮点相邻值的往返解码和表单比较已复验。[数值规则](audits/00-02/lr-02-validation.md#类型化数值范围字段比较和小数位)
- LR-02 的 `TestApp` 默认语言修复通过，三语 HTTP 教程可直接运行。显式异常格式优先于 API 默认，匹配、404 与验证跳转均已通过真实 HTTP。[HTTP 测试](audits/00-02/lr-02-http-testing.md)
- LR-02 的日期、时间戳、时区和应用时钟规则已验收。严格格式规则能检查类型化归整前的提交文本，覆盖闰秒、字段别名和数组路径。[日期和时间戳](audits/00-02/lr-02-validation.md#日期时间戳与原提交格式)
- LR-02 的声明式 URL、UUID、地址和正则规则已通过真实 HTTP。非法 Rust 正则在编译期拒绝，旧 PCRE 及动态规则继续通过回归。[格式规则](audits/00-02/lr-02-validation.md#声明式地址标识符与正则格式)
- LR-02 的存在、缺失、禁止和复选框规则已通过类型化 JSON 和表单。验证了必填的零与 false、隐式失败短路及禁止规则后的错误累积。[存在和接受](audits/00-02/lr-02-validation.md#字段存在与接受确认)
- LR-02 的比较规则引用 Rust 字段，编译检查每个路径段并使用 Serde 输入名，已通过带别名和可选嵌套结构的真实 HTTP。[字段引用](audits/00-02/lr-02-validation.md#类型化规则字段引用)
- LR-02 的 23 个条件声明通过 JSON、表单、嵌套对象和列表的真实 HTTP，验证缺失、显式 null、类型化比较、复选框及空值语义。[条件验证](audits/00-02/lr-02-validation.md#声明式条件规则)
- LR-02 的声明式候选按字段类型解释。真实 JSON、表单及三语示例通过，程序化比较保留已有严格 JSON 契约。[候选匹配](audits/00-02/lr-02-validation.md#类型化候选值)
- LR-02 的 `Rules` 支持同字段追加、混合规则元组、显示名、可空和可省略。三语示例及请求的运行期规则钩子已验证。[流式规则](audits/00-02/lr-02-validation.md#基础流式规则和请求钩子)
- LR-02 的 `Rules` 接通嵌套对象、逐项校验、映射、可空项及项目标签。已验收稀疏索引和同级错误路径。[流式集合](audits/00-02/lr-02-validation.md#流式嵌套和集合)
- LR-02 的 `Rules::alias` 已通过主字段优先、别名顺序、嵌套错误键、验证器重置及实际上传。[流式别名](audits/00-02/lr-02-validation.md#流式规则的运行期别名)
- LR-02 的 `Rules::invalid/item_invalid` 支持形状错误提示、项目名称和位置。显式规则的失败文案优先。[形状错误](audits/00-02/lr-02-validation.md#流式形状错误文案)
- LR-02 的 `#[validate(email)]` 对齐固定 Rust 邮箱语法。对跑 9,359 个字符串并复验 RFC、严格、DNS、过滤和反欺骗模式。[邮箱规则](audits/00-02/lr-02-validation.md#类型化邮箱语法)
- LR-02 的声明式数据库规则已在 SQLite、PostgreSQL 18 和 MySQL 8.4 验证显式表、列名推断、过滤和逐项检查。[数据库规则](audits/00-02/lr-02-validation.md#声明式数据库表和列)
- LR-02 的 TestResponse 新入口已验证响应头、文本、Cookie、JSON 路径及跨源重定向。[响应读取](audits/00-02/lr-02-http-testing.md#响应读取与重定向目标)
- LR-02 的会话快照、类型谓词及具名错误文案断言已验收。真实 MySQL 会话也通过浏览器重定向、闪存和隔离回归。[会话断言](audits/00-02/lr-02-http-testing.md#会话与验证错误断言)
- LR-02 的 TestResponse 可以区分内核处理的异常和独立报告，保留错误实例和来源链。[异常断言](audits/00-02/lr-02-http-testing.md#渲染异常与报告断言)
- LR-02 的 TestResponse 可按类型检查视图自身数据，并确认实际输出的单个 Blade 片段。真实渲染与既有共享数据断言已复验。[视图断言](audits/00-02/lr-02-http-testing.md#视图值与片段断言)
- LR-02 的 TestResponse 可逐层核对原生 JSON 数据，覆盖额外键、类型谓词和合法 null 根值。旧可变闭包入口已复验。[JSON 断言](audits/00-02/lr-02-http-testing.md#结构化-json-断言)
- LR-02 的 `Authenticated<U>` 和 `Request::user_as` 已通过实际会话、TCP 守卫和 Sanctum 令牌验收。访客和模型类型错误按实际异常管线处理。[类型化认证](audits/00-02/lr-02-authentication.md#类型化用户提取)
- LR-02 的登录页与首页属性已验收。浏览器 TCP、JSON 401、会话回访、显式地址优先和重复页面拒绝通过。[认证页面](audits/00-02/lr-02-authentication.md#登录页首页与访客回访)
- LR-02 已补齐重置密码和邮箱验证页面标记。实际邮件、TCP 回访、旧命名路由与 Fortify 回归通过，签名验证覆盖 SQLite、MySQL 与 PostgreSQL。[邮件用途的认证页面](audits/00-02/lr-02-authentication.md#邮件用途的认证页面)
- LR-02 的类型化守卫已通过登录、记住登录、凭据验证和登出验收，三语示例以根应用模型执行。替代身份列与类型不符的失败路径已实测。[类型化守卫](audits/00-02/lr-02-authentication.md#类型化守卫的会话入口)
- LR-02 的类型化守卫新增策略检查与当前密码验证。真实 HTTP 覆盖访客／登录、403 文案、404 策略和会话确认状态。[策略与当前密码](audits/00-02/lr-02-authentication.md#类型化守卫的策略与当前密码)
- LR-02 的 `with_auth` 可用 `model::Users<User>` 注册会话守卫。SQLite、MySQL 和 PostgreSQL 的 Web 登录、其他守卫隔离、实际 Artisan 配置缓存与缓存后 HTTP 启动均通过。[守卫配置验收](audits/00-02/lr-02-authentication.md#类型化会话守卫配置)
- LR-02 的 `AuthConfig::discover` 可显式选择包中的认证页面。独立包的浏览器回访、JSON 401、未挂载时 Artisan 拒绝启动和应用隔离均通过。[页面发现验收](audits/00-02/lr-02-authentication.md#显式发现认证页面)
- LR-02 的 `Auth<U>::update_password` 通过三语真实 HTTP、SQLite／MySQL／PostgreSQL 和 Fortify 回归。会话和记住登录失效、数据库及内存主动回收、其他守卫隔离以及实际清理失败均有验收。[密码更新验收](audits/00-02/lr-02-authentication.md#类型化密码更新) · [会话回收](audits/00-02/lr-02-authentication.md#密码更新后的会话主动回收)
- LR-02 的 `PasswordHash`、`RememberToken` 及原生哈希函数已通过三库类型化列、实际 HTTP、编译负例和旧门面回归。[凭据类型验收](audits/00-02/lr-02-authentication.md#原生认证凭据类型)
- LR-02 的 `Authenticatable` Trait 与派生已通过异步处理器、现有守卫、五类编译诊断及三语实际 HTTP。支持原生整数、字符串、UUID 和 ULID 标识。[用户身份派生](audits/00-02/lr-02-authentication.md#用户身份派生)
- LR-02 的类型化自定义用户提供器接入 `with_auth`，三库登录、缓存下会话、记住登录、密码修改及旧写入拒绝均已验收。[用户提供器服务](audits/00-02/lr-02-authentication.md#类型化用户提供器服务)
- LR-02 邮箱验证派生及类型化路由保护已通过实际 HTTP、Artisan 和编译负例。[邮箱验证派生验收](audits/00-02/lr-02-authentication.md#邮箱验证派生与路由保护)
- LR-02 类型化邮箱验证签名、邮件与自定义提供器写入已通过三库和三语实际 HTTP、Artisan 验收。[类型化签名链接](audits/00-02/lr-02-authentication.md#类型化签名链接和邮件验证)
- LR-02 类型化邮箱验证页面组合已通过 HTTP 启动校验、禁用 HTTP 与独立 Artisan 实际迁移验收。[页面启动检查](audits/00-02/lr-02-authentication.md#http-启动的邮箱验证页面检查)
- LR-02 类型化验证邮件的默认视图和应用覆盖已验收，HTML 与纯文本均接收签名地址及有效期。[独立邮件视图](audits/00-02/lr-02-authentication.md#类型化邮箱验证邮件的独立视图)
- LR-02 类型化请求守卫通过三语实际 HTTP 与并发验收。同类型不同账号的路由身份无法更新已有会话的凭据。[类型化请求守卫](audits/00-02/lr-02-authentication.md#路由的类型化请求守卫)
- LR-02 应用级 HTTP 测试请求已支持方法、请求头、来源、IP 与三种正文，三语实际消费者通过。[测试请求构建](audits/00-02/lr-02-http-testing.md#应用级测试请求的构建与分发)
- LR-02 测试 Cookie 回传及同源重定向已通过三语消费者和实际 HTTP，保留过期、删除、跨源与重放语义。[Cookie 与重定向](audits/00-02/lr-02-http-testing.md#测试-cookie-回传与同源重定向)
- LR-02 测试会话预设和模拟身份已通过实际三种会话驱动、三语消费者和 HTTP 复验。[会话与用户](audits/00-02/lr-02-http-testing.md#测试会话预设与模拟用户)
- LR-02 应用级测试请求已接通 multipart 附件、混合表单和 307 重放。三语示例和二进制 HTTP 均已验收。[测试附件](audits/00-02/lr-02-http-testing.md#测试请求的-multipart-附件)
- LR-02 已验收严格序列化 JSON 子集、完整／相似匹配及视图自身绑定比较，保留旧断言契约。[序列化断言](audits/00-02/lr-02-http-testing.md#严格序列化的-json-和视图断言)
- LR-02 测试属性宏、测试工厂的应用作用域及三语 Artisan 测试样例已验收。[测试属性宏](audits/00-02/lr-02-http-testing.md#测试属性宏及应用作用域)
- LR-02 测试环境文件、构建器变量覆盖与应用密钥已通过实际 HTTP、Artisan 和缓存回归。[测试环境](audits/00-02/lr-02-http-testing.md#测试工厂的环境选择与覆盖)
- LR-02 根应用和测试共用装配。默认测试工厂通过内存 SQLite 迁移、应用隔离、三语实际 Artisan，以及源码与独立制品启动验收。[骨架测试工厂](audits/00-02/lr-02-http-testing.md#应用骨架的默认测试工厂)
- LR-02 测试 Faker 的按名复现和显式种子已通过实际 SQLite 写入、HTTP 和三语 Artisan。另复验 MySQL 工厂关系。[测试种子](audits/00-02/lr-02-http-testing.md#按测试名称初始化-faker)
- LR-02 根骨架已支持自动迁移私有 SQLite 内存库及测试事务回滚。实际 HTTP 写入、迁移账本保留、外库保护和三语 Artisan 示例已验收。[数据库刷新](audits/00-02/lr-02-http-testing.md#自动迁移-sqlite-测试数据库)
- LR-02 测试应用的构建器播种与按需播种已通过实际 HTTP、回滚、外库保护及三语 Artisan 示例。固定上游的编译期播种与每副本一次的基线还在跟踪。[测试播种](audits/00-02/lr-02-http-testing.md#测试事务内播种)
- LR-02 测试请求克隆与调试输出已通过真实 HTTP、三种会话存储和三语 Artisan，调试不输出请求数据。[测试请求](audits/00-02/lr-02-http-testing.md#克隆测试请求与调试输出)
- LR-02 普通 HTML 的 Head 响应断言已通过实际 Blade、TCP 欢迎页和三语 Artisan。Head 配置与渲染以及 Inertia 仍跟踪。[Head 断言](audits/00-02/lr-02-http-testing.md#html-head-断言)
- LR-02 Head 配置、分组、路由、处理器和错误层已通过 Blade 实际渲染及缓存前后 TCP 验收，固定上游来源许可保留。套件、资源路由、游标及 Inertia 接线继续跟踪。[Head 渲染](audits/00-02/lr-02-http-testing.md#路由配置与-blade-页面头部)
- LR-02 套件 Head Registrar 及资源、分组和单条路由门面已实测，三语教程和资源路由 TCP 回归通过。[Head 套件与资源路由](audits/00-02/lr-02-http-testing.md#head-套件与资源路由)
- LR-02 的 TestResponse 通过 SQLite 和 MySQL 核对会话登录、退出、命名守卫及标识类型。状态断言支持数值和 `StatusCode`。[认证断言](audits/00-02/lr-02-http-testing.md#会话认证与状态码断言)
- LR-02 的 TestApp 可启用流错误捕获，验证部分正文、未确认错误和大小／时间上限。[失败的响应流](audits/00-02/lr-02-http-testing.md#失败的响应正文流)
- LR-02 的 TestResponse 可借用视图自身 JSON 数据，类型断言覆盖模型、集合及旧快照兼容。[视图数据](audits/00-02/lr-02-http-testing.md#借用视图的-json-数据)
- LR-02 的 TestResponse 通过实际路由核对处理器重定向和签名，覆盖歧义、错误参数和到期。[处理器重定向](audits/00-02/lr-02-http-testing.md#按处理器断言重定向)
- LR-02 的字符串 Cookie 与附件名称断言已通过真实内核，覆盖加密、到期和 Unicode 文件名；保留原有可选值调用。[Cookie 与附件](audits/00-02/lr-02-http-testing.md#cookie-与下载名称断言)
- LR-02 的密码策略可在应用注册并按字段覆盖，当前密码声明通过真实 bcrypt 和命名守卫复验。[密码策略](audits/00-02/lr-02-validation.md#类型化密码策略声明)
- LR-02 的 `hash::Password` 通过脱敏、bcrypt、字节边界和 JSON／表单旧输入验收，保护确认、别名和集合字段。[密码输入](audits/00-02/lr-02-validation.md#密码输入类型字节限制和旧输入)
- LR-02 的程序化密码规则已通过真实 HTTP 的早停、别名及集合旧输入核对。[程序化密码规则](audits/00-02/lr-02-validation.md#程序化密码规则的旧输入)
- LR-02 的 multipart 文件解码已通过单个、可选、别名、列表及实际存储验收，旧标量字段行为已复验。[文件解码](audits/00-02/lr-02-validation.md#类型化-multipart-文件)
- LR-02 的原生文件规则已通过签名、集合、文件名和大小边界验收。原有文件构造器保持兼容。[上传规则](audits/00-02/lr-02-validation.md#原生上传规则)
- LR-02 的独立类型化验证已通过构造文件和实际 multipart 解析后的嵌套文件检查。[文件投影](audits/00-02/lr-02-validation.md#已构造输入的文件验证)
- LR-02 的模型列验证已通过字段类型反例、命名连接和真实三库 HTTP 验收。[模型列](audits/00-02/lr-02-validation.md#类型化模型列的数据库规则)
- LR-02 的唯一性规则已在三库验收当前用户和绑定模型的排除、访客、空值及 404。[行排除](audits/00-02/lr-02-validation.md#唯一性规则排除请求对应的行)
- LR-02 的数据库规则可按请求绑定的模型主键过滤，列表、条件及模型缺失已在三库验收。[路由过滤](audits/00-02/lr-02-validation.md#数据库规则按路由模型过滤)
- LR-02 的数据库规则构造器已通过查找失败的自定义消息、字段类型错误和实际三库 HTTP 验收。[数据库消息](audits/00-02/lr-02-validation.md#数据库构造器的查找消息)
- LR-02 的精确 Decimal 已通过有界解析、运算、表单和 JSON 字符串验证。[十进制](audits/00-02/lr-02-validation.md#精确十进制类型与文本输入)
- LR-02 的类型化 JSON 可保留 Decimal 数字原文，真实 HTTP 验证尾零、输入覆盖与普通浮点兼容。[JSON 十进制](audits/00-02/lr-02-validation.md#类型化-json-的十进制数字原文)
- LR-02 日期、时间戳、IP、UUID 和 ULID 类型可自动检查格式，已验真实 HTTP、Artisan、Sanctum 组合及三语示例。[类型格式](audits/00-02/lr-02-validation.md#日期地址与标识符的类型格式规则)
- LR-02 类型化输入可填充并创建 Eloquent 模型，三库真实 HTTP 验证写入范围、显式覆盖和可空更新。[模型填充](audits/00-02/lr-02-validation.md#类型化请求填充模型)
- LR-02 表单策略可按需查找路由模型，真实 HTTP 验证请求内共享、403、404 和验证顺序。[策略模型](audits/00-02/lr-02-validation.md#策略按需查找路由模型)
- LR-02 的原生自定义规则接入同一验证器，实际 HTTP 及三库检查字段、上传、异步查询与异常传播。[自定义规则](audits/00-02/lr-02-validation.md#类型化自定义规则与异步检查)
- LR-02 自定义规则的嵌套标签与字面错误已实测，保留 HTTP 状态及响应头。[规则消息](audits/00-02/lr-02-validation.md#自定义规则的字段标签与字面错误)
- LR-02 自定义规则的泛型、全限定调用及逐项代码块通过实际 HTTP 和三库回归。[规则表达式](audits/00-02/lr-02-validation.md#自定义规则的-rust-表达式声明)
- LR-02 的公开 `InvalidInput` 可累积字段错误并返回或随重定向闪存，已通过实际 Web、API、序列化和 Artisan 验收。[字段错误验收](audits/00-02/lr-02-validation.md#可累积字段错误与显式重定向)

- LR-01 Windows x64 从 `master` 的 `bd980e1c4ae0c2959503fa99fcdcca0121b6491c` 接续。根骨架通过配置闭包装配 HTTP 和 Artisan 路由。探活 GET 和 HEAD 在路径与来源校验后跳过业务中间件，直接调用启动失败的 HTTP Kernel 得到 503。固定上游的独立进程也在应用引导后绑定 TCP。Rust 1.95.0 standalone 制品通过配置失败退出、TCP 探活和 Windows 关停实测。继续核对应用装配、公开容器和包发现契约。[LR-01 验收](audits/00-02/lr-01-health-routing.md)
- LR-01 的 Artisan 应用装配支持 `with_commands_config`，可读取 Provider 装配后的应用配置并覆盖同名套件命令。应用和套件沿用同一命令表及错误传播入口。[命令注册验收](audits/00-02/lr-01-command-registration.md)
- LR-01 已通过 HTTP 和 Artisan 验证 `ApplicationBuilder::registered` 覆盖 Provider 服务绑定，构建器工厂及作用域回归通过。编译期发现和套件装配继续核对。[应用服务注册验收](audits/00-02/lr-01-container-registration.md)
- LR-01 的套件发现与发布已使用独立 Windows 宿主验证启用和关闭。HTTP、Artisan、清单、资源覆盖和 SQLite 迁移回滚通过。服务工厂的编译期发现仍单独核对。[套件发现验收](audits/00-02/lr-01-package-discovery.md)
- LR-01 的配置段替换已通过独立制品缓存往返，错误状态派生已通过 HTTP 服务工厂和路由处理器验收。[服务工厂发现验收](audits/00-02/lr-01-service-discovery.md)
- LR-01 根应用 `standalone` 配置缓存和初始化共 21 项通过，当前制品的 TCP 探活、错误配置退出和 Windows 关停复验通过。[根应用独立制品复验](audits/00-02/lr-01-health-routing.md#根应用独立制品回归)
- LR-01 根应用 `standalone` Artisan 已通过 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的真实迁移账本验收。[三库迁移验收](audits/00-02/lr-01-health-routing.md#根应用三库迁移)

- Windows x64 Docker Desktop 已使用 `ae9daeff4` 的 Linux ARM64 九扩展 Release 复验内嵌 Worker 断连重试。Redis 异常退出期间 HTTP 持续响应，同一 Worker 在 Redis 恢复后实际处理了一条内容审核恢复任务。[Compose 复验](audits/extension-goal-gates.md#内嵌-worker-断连重试)

- Windows x64 实机已完成 `d50065ec2` 九扩展候选 ZIP 验收，Docker Desktop 已用固定 Linux ARM64 镜像验收 Compose。Redis 断连修复 `895e60019` 和仓库回归 `3904d5b9f` 分别在带修复的独立 Release 上验收。Windows 服务管理器自动拉起、无编译工具链的干净系统及最终交付组合仍待验证。[实机验收账本](audits/extension-goal-gates.md#实机与测试账号就绪复查)

- Windows x64 九扩展修复制品 `abdf59370` 已在独占 SQL Server 2022 CU28 TLS 数据库通过 58 项迁移、原地升级、HTTP、独立 Worker 和已领取任务的崩溃恢复。最终交付快照按 REL-V01 复验。[SQL Server 验收记录](audits/extension-goal-gates.md#windows-x64-九扩展-sql-server-验收)

- 2026-11-27 Windows 接续完成 Controllers 固定教程 30 节。默认嵌套关系推断、中间件与授权属性、单例、多服务注入和生成器的实际验收见[控制器账本](audits/controllers-tutorial/README.md)。

- 可选 `tinker` 已通过 Linux AMD64 Release 的命令发现、真实 Evcxr 启动、跨输入状态和历史保存验收。Linux Release 的默认工作区已通过隔离应用适配层验证容器与 Facade 的单例身份和跨输入 SQLite 事务。Linux 伪终端与 Windows x64 低优化构建的原生 ConPTY 均验证了正式 Artisan 入口在 Ctrl+C 后继续求值。Windows 默认工作区已通过本地补丁、预载、历史、清理和普通表达式单次求值验收，显式工作区已通过模型事务与中断验收。Windows x64 默认工作区随后在 `41925919f` 对应的实现上通过了命令允许清单、应用闭包命令和 SQLite 模型事务验收。证据为 `target/tmp/commit-review-48d8d6dbb/tinker-model-dispatch.log` 及同目录的 `model-dispatch-evidence/`。Windows 标准 Release 和正式应用适配入口仍待验收。[Tinker 接续计划](plans/tinker-native-repl.md) · [开发者使用说明](../../docs/zh-Hans/digging-deeper/artisan.md#tinker)

- Controllers 单动作类型注册、生成器和发布模板已验。真实 Artisan 生成的源码经过编译和 HTTP 验收，见[逐节对账](audits/controllers-tutorial/README.md)。控制器章其余入口保留；可选 Tinker 按接续计划独立验收。

- Controllers 动作选择、嵌套、浅层、命名与补充路由六节已验。真实 Router、HTTP、Artisan 和三语正文通过，见[逐节对账](audits/controllers-tutorial/README.md)，继续单动作控制器。

- Controllers 嵌套模型绑定的空字段列表、逐层约束和字段替换已验。固定源码、SQLite／MySQL HTTP、Artisan 和三语正文通过。命名关系推断继续单列，见[逐节对账](audits/controllers-tutorial/README.md)。

- Controllers HasMiddleware 和内联闭包已验，固定源码、真实 HTTP、Artisan 和三语示例对账通过。见[逐节对账](audits/controllers-tutorial/README.md)，继续嵌套资源绑定与控制器属性。

- Controllers 资源级中间件已验。与固定源码对账 11 条路径，真实 HTTP、Artisan 和三语示例通过。见[逐节对账](audits/controllers-tutorial/README.md)，继续控制器声明式中间件。

- Controllers 普通、API 和软删除资源批量入口已验。固定路由表、Artisan、真实 HTTP、SQLite／MySQL 及三语正文消费者通过。见[逐节对账](audits/controllers-tutorial/README.md)，继续资源动作中间件。

- Controllers 资源模型回退和软删除已验。固定 Router 对照 19 条元数据，SQLite 与 MySQL 8.4.13 通过真实 HTTP、Artisan 及三语正文消费者。见[逐节对账](audits/controllers-tutorial/README.md)，继续批量资源注册。

- Controllers 模型与表单请求生成已验。真实 Artisan 生成的源码经过编译，SQLite 实际 HTTP 覆盖普通和嵌套绑定、404、验证失败 422 和业务脚手架 501。见[控制器逐节对账](audits/controllers-tutorial/README.md)，继续资源模型回退和软删除，不推送。

- Artisan 核心 43 节已验收。用户确认 Tinker 5 节单列可选原生 REPL，当前真实命令仍为 Planned，详见[章节复核](audits/artisan-tutorial/README.md#90-核心章节复核与可选-repl)。继续 Controllers，不推送。

- Artisan 第88簇模板自定义已验，目前 43／48 节通过；五个 REPL 条目等待扩展范围决定。见[验收契约](audits/artisan-tutorial/artisan-stub-controller-contracts.json)。

- Artisan 第87簇命令事件已验，目前 42／48 节通过；继续模板和已登记的 REPL 边界。见[验收契约](audits/artisan-tutorial/artisan-events-lifecycle-contracts.json)。

- Artisan 第86簇启动事件已验，仍为 41／48 节通过；继续命令事件其余边界和模板。见[验收契约](audits/artisan-tutorial/artisan-starting-contracts.json)。

- Artisan 第85簇原生和 Compose 入口已验，目前 41／48 节通过，继续事件和模板。见[验收契约](audits/artisan-tutorial/artisan-entrypoints-contracts.json)。

- Artisan 第84簇开发进程四节已验，目前 39／48 节通过，继续核对生成模板、事件和入口。见[验收契约](audits/artisan-tutorial/artisan-dev-contracts.json)。

- Artisan 第83簇信号处理已验，目前 35／48 节通过，继续核对开发进程、生成模板与事件。见[验收契约](audits/artisan-tutorial/artisan-signals-contracts.json)。

- Artisan 第82簇队列命令已验，目前 34／48 节通过，继续核对信号处理。见[验收契约](audits/artisan-tutorial/artisan-queue-named-contracts.json)。

- Artisan 第81簇程序调用与嵌套输出已验，继续队列命令与信号。见[验收契约](audits/artisan-tutorial/artisan-nested-call-contracts.json)。

- Artisan 第80簇具名数组、布尔与字符串参数已验，继续程序输出和嵌套。见[验收契约](audits/artisan-tutorial/artisan-call-arguments-contracts.json)。

- Artisan 第79簇命令编写、结构及注册已验，继续程序调用参数、输出和嵌套。见[验收契约](audits/artisan-tutorial/artisan-command-type-contracts.json)。

- Artisan 生成命令与编译目录发现已验，继续命令类型的显式注册和容器构造。见[验收契约](audits/artisan-tutorial/artisan-command-discovery-contracts.json)。

- Artisan 命令 I/O、输出、表格与进度条四节已闭合，继续命令生成及注册。见[终审](audits/artisan-tutorial/command-io-final-contracts.json)。

- Artisan 第76簇退出码和手动失败已验，继续命令 I/O 四个锚点终审和命令注册。见[验收契约](audits/artisan-tutorial/artisan-exit-codes-contracts.json)。

- Artisan 第75簇命令组件工厂已验，继续退出语义及命令注册。见[验收契约](audits/artisan-tutorial/command-component-factory-contracts.json)。

- Artisan 第74簇 HTML4 片段恢复已验，继续组件工厂容器覆盖。见[验收契约](audits/artisan-tutorial/terminal-html-recovery-contracts.json)。

- Artisan 第73簇元素动态调用已验，继续 HTML 恢复。见[验收契约](audits/artisan-tutorial/terminal-element-dispatch-contracts.json)。

- Artisan 第72簇自定义文本及样式修饰器已验，继续元素动态转发。见[验收契约](audits/artisan-tutorial/terminal-style-modifiers-contracts.json)。

- Artisan 第71簇显式样式继承、祖先布局及独立宽度查询已验，继续自定义修饰器。见[验收契约](audits/artisan-tutorial/terminal-style-inheritance-contracts.json)。

- Artisan 第70簇元素样式关联、属性和隐式宽度已验，继续显式继承与剩余终端契约。见[验收契约](audits/artisan-tutorial/attached-terminal-style-contracts.json)。

- Artisan 第69簇独立样式属性替换与递归合并已验，继续附着元素关联和剩余终端契约。见[验收契约](audits/artisan-tutorial/terminal-style-properties-contracts.json)。

- Artisan 第68簇独立终端样式与祖先宽度已验，继续样式属性合并及元素关联。见[验收契约](audits/artisan-tutorial/standalone-terminal-styles-contracts.json)。

- Artisan 第67簇独立终端元素与内容替换已验，继续样式属性、关联与通用恢复。见[验收契约](audits/artisan-tutorial/terminal-element-contracts.json)。

- Artisan 第66簇终端样式类型化设置已验，继续独立样式属性与元素入口。见[验收契约](audits/artisan-tutorial/terminal-style-methods-contracts.json)。

- Artisan 第65簇终端样式与颜色仓库、回调与循环失败已验，继续独立终端样式与元素入口。见[验收契约](audits/artisan-tutorial/style-repository-contracts.json)。

- Artisan 第64簇默认助手集合及命令登记覆盖已验，继续终端样式与颜色仓库。见[验收契约](audits/artisan-tutorial/default-helpers-contracts.json)。

- Artisan 第63簇 ProcessHelper 实际进程、回调和诊断已验，继续 Application 与 Command 默认集合接线。见[验收契约](audits/artisan-tutorial/process-helper-contracts.json)。

- Artisan 第62簇文本格式化和调试会话已验，继续 ProcessHelper 与默认集合接线。见[验收契约](audits/artisan-tutorial/formatter-helper-contracts.json)。

- Artisan 第61簇 HelperSet 与助手实例关联已验，覆盖别名、身份、迭代和缺名。继续默认助手及 Application、Command 接线。见[验收契约](audits/artisan-tutorial/helper-set-contracts.json)。

- Artisan 第60簇 Helper 六项静态工具及 QuestionHelper 继承入口已验。183 个三语示例、真实 HTTP 和 Artisan 通过。继续 HelperSet 及命令接线。见[验收契约](audits/artisan-tutorial/helper-tools-contracts.json)。

- 2026-11-26 Artisan第59簇时间Trait/Task四继承助手已验：320时间/11时区来源、3Artisan/26HTTP、180三语消费者与严格门禁。见[契约](audits/artisan-tutorial/time-contracts.json)。58已提交ef70dd71f，退役组守卫另提交ad7731383；复用Calendar修复边界与DST归一化，继续仓库/扩展对象、Factory/Helper，整章开放，不推送。

- 2026-11-26 守卫退役进程组已实修：Darwin真实僵尸组4次EPERM复现，17项回归及6组实际CLI取消通过；仅确认无存活成员才结束收尾，真实权限／检查错误保留。见[修复边界](audits/artisan-tutorial/guard-retired-group-2026-11-26.md)。历史失败不追认为通过；继续时间辅助入口门禁，不推送。

- 2026-11-26 Artisan第58簇code已验：2360来源（8错误）、5Artisan/17HTTP/5PTY、177三语消费者与严格门禁。见[契约](audits/artisan-tutorial/component-code-contracts.json)。57已本地提交be4ed4f70；保留固定代码词法且无PHP运行时，依赖许可完整；继续仓库/扩展对象与Factory/Helper/Time，整章仍开放，不推送。

- 2026-11-26 Artisan第57簇HTML Table桥接已验：648来源（88错误）、5Artisan/17HTTP/5PTY、174三语消费者与严格门禁。见[契约](audits/artisan-tutorial/component-html-table-contracts.json)。56已本地提交1d0556964；临时标题用独立样式防长驻污染，直接Table共享语义不变；继续code/仓库/扩展对象与Factory/Helper/Time，整章开放，不推送。

- 2026-11-26 Artisan第56簇pre已验：1480来源（264错误）、55遗留8来源已实闭、5Artisan/17HTTP/5PTY、171三语消费者与严格门禁。见[契约](audits/artisan-tutorial/component-pre-elements-contracts.json)。55已本地提交b42a2d2da；继续table/code、自定义仓库/扩展对象与Factory/Helper/Time，整章仍开放，不推送。

- 2026-11-26 Artisan第55簇列表/定义/分隔线已验：2992来源（264错误）、5Artisan/17HTTP/5PTY、168三语消费者与严格门禁。见[契约](audits/artisan-tutorial/component-list-elements-contracts.json)。54已本地提交f9d67ea52；继续pre/code/table和自定义仓库/扩展对象，ul/pre的8来源留到pre接通验收，整章仍开放，不推送。

- 2026-11-26 Artisan第54簇默认样式方法分发/有序文本变换已验：840来源（244错误）、5实际Artisan/17HTTP/5PTY、165三语消费者与严格门禁。见[契约](audits/artisan-tutorial/component-style-methods-contracts.json)。53已本地提交afc0c21da；继续专用HTML、样式/颜色仓库和独立扩展类型，再Factory/Helper/Time；整章仍开放，不推送。

- 2026-11-26 Artisan第53簇规范尺寸/分布对齐和嵌套缓存已验：1948来源、5实际Artisan/17HTTP/5PTY、162三语消费者及严格门禁。见[契约](audits/artisan-tutorial/component-sizing-contracts.json)。52已本地提交8edca2636；继续完整样式解析/变换与专用HTML/仓库，87项依赖声明源清单未冒称公开扩展类型已交付，不推送。

- 2026-11-26 Artisan第52簇预设颜色与响应式已有样式已验：237颜色/2288来源场景、4实际Artisan/15固定列宽HTTP、159三语消费者及严格门禁。见[契约](audits/artisan-tutorial/component-palette-contracts.json)。51已本地提交1b8a95265；继续分数宽/分布对齐、其余Styles/专用标签与容器Factory，整章仍开放，不推送。

- 2026-11-26 Artisan第51簇Component render_view链路、四默认模板及已列HTML子集/实例renderer已验：914源场景、实际Artisan5进程/18HTTP/3PTY、156三语消费者和严格门禁。见[契约](audits/artisan-tutorial/component-render-contracts.json)。通用终端布局SDK及Factory容器覆盖仍开放，继续逐项闭合；不推送。

- 2026-11-26 Artisan第50簇Component所属compile与实例钩子已验：四内嵌Blade模板、109源码字节/错误向量、2extract覆盖反例、实际Artisan3进程/17HTTP、153三语消费者及严格门禁。见[契约](audits/artisan-tutorial/component-compile-contracts.json)。数据不能改选模板，资源重建差异已说明；继续renderView默认终端布局与Factory容器覆盖，整章未闭合，不推送。

- 2026-11-26 Artisan第49簇Component所属构造/变换/问答作用域已验：288变换+12finally源场景、实际Send Trait/Artisan2进程、13HTTP、3PTY、150三语消费者及严格门禁。见[契约](audits/artisan-tutorial/component-core-contracts.json)。值级类型保留及具名短借用已实修；继续compile/renderView和Factory容器覆盖，整章未闭合，不推送。

- 2026-11-26 Artisan第48簇自定义组件构造/应用隔离注册已验：固定源4构造生命周期、3实际Artisan、双应用26HTTP、锁重入/取消/重绑与147三语消费者及严格门禁通过。见[契约](audits/artisan-tutorial/factory-registry-contracts.json)。补OutputMessages零复制&String输入；继续抽象Component及Factory容器覆盖，整章未闭合，不推送。

- 2026-11-26 Artisan第47簇14内置Factory动态分发已验：134问答/108显示/26边界源向量、41实际Artisan、18HTTP、10PTY、三语144直接消费者和严格门禁通过。见[契约](audits/artisan-tutorial/factory-dispatch-contracts.json)。动态字符串不改为蛇形；继续自定义注册/容器覆盖、抽象Component与其余SDK，整章未闭合，不推送。

- 2026-11-26 Artisan第46簇类型化Factory/CommandIo原样式绑定已验：134问答/108显示源码向量、1双替换绑定、41实际Artisan、18HTTP、10PTY、三语141直接消费者及严格门禁。见[契约](audits/artisan-tutorial/factory-typed-contracts.json)。继续动态分发/自定义注册/容器覆盖与抽象Component，整章未闭合，不推送。

- 2026-11-26 Artisan第四十五簇五问答组件所属render与Choice非list键策略已验：134源码向量、41实际Artisan、分类快照子类、18HTTP、10真实PTY、三语138例及严格门禁通过。见[问答组件契约](audits/artisan-tutorial/question-components-contracts.json)。14具体组件在所述范围通过，继续抽象Component/Factory/CommandIo与其余SDK，整章未闭合，不推送。

- 2026-11-26 Artisan第四十四簇QuestionHelper核心/原生临时作用域已验：76固定源场景、实际Artisan/HTTP恢复并发、6真实PTY、三语135例及严格门禁通过。见[帮助器契约](audits/artisan-tutorial/question-helper-contracts.json)。继续五组件所属render和Choice非list键策略；HelperSet/完整Component与工厂等仍开放，不以原语代替所属入口，整章未闭合，不推送。

- 2026-11-26 Artisan第四十三簇Task回调/失败收尾/默认耗时已验：387布局与32耗时真实源场景、10实际Artisan进程、18HTTP、三语132例及严格门禁通过。见[任务组件契约](audits/artisan-tutorial/task-contracts.json)。继续QuestionHelper/五问答组件及工厂，Time其余继承方法仍开放，整章未闭合，不推送。

- 2026-11-26 Artisan第四十二簇TaskResult整数枚举已验：真实固定源背值/无效输入、请求枚举9次HTTP与实际Artisan、三语129例和严格门禁通过。见[结果类型契约](audits/artisan-tutorial/task-result-contracts.json)。继续Task渲染/失败收尾/耗时，再接问答与工厂，整章未闭合，不推送。

- 2026-11-26 Artisan第四十一簇Alert/BulletList/TwoColumnDetail已验：555真实源场景、宽度0～200、实际Artisan流/HTTP恢复并发、三语126例与严格门禁通过。见[显示组件契约](audits/artisan-tutorial/display-components-contracts.json)。继续Task/结果枚举/耗时，再接问答及工厂；整章未闭合，不推送。

- 2026-11-26 守卫停止EPERM诊断：原有10项与24组父子/6组真实CLI取消均通过、74锁未复现权限错误；新增系统错误栈且保留停线/锁规则，12项回归与真实CLI143/无残留通过。原EPERM未宣称修复，见[诊断边界](audits/artisan-tutorial/guard-stop-eperm-2026-11-26.md)。继续独立组件，不推送。

- 2026-11-26 Artisan第四十簇Line/Info/Success/Warn/Error已验：393固定源场景、真实Artisan流/HTTP恢复并发、三语123例及严格门禁通过。修复命名格式器标签顺序，新增ExplicitNormal=1并保留Normal=0默认；穷尽match需补分支。见[行组件契约](audits/artisan-tutorial/line-components-contracts.json)。完整基类/其余组件/Factory继续，不推送。

- 2026-11-26 Artisan第三十九簇4种组件文本Mutator已验，并修复默认path.base绑定缺口：52固定源场景、两应用24并发作用域、实际HTTP/Artisan与三语直接示例及严格门禁通过。见[组件变换器记录](audits/artisan-tutorial/component-mutators-contracts.json)。完整Factory/QuestionHelper与整章余项继续；不推送。

- 2026-11-26 Artisan第三十八簇内置输出TreeHelper/TreeStyle及双样式tree/create_tree已验：537实际源场景、72控制台进程、6真实TTY、HTTP恢复/并发及CLI0/1通过；三语117例、346父消费者及严格门禁通过。Source游标next映射原生advance，未加豁免。见[树助手记录](audits/artisan-tutorial/tree-helper-contracts.json)。继续完整组件Factory/通用输出及整章其他锚点，不推送。

- 2026-11-26 Artisan第三十七簇TreeNode已验：固定源八声明、37向量，根/嵌套惰性与Result生产者、共享身份/弱引用/强循环释放、真实HTTP恢复及CLI0/1通过；三语114例、333父消费者和严格门禁通过。见[树节点记录](audits/artisan-tutorial/tree-node-contracts.json)。继续TreeHelper/TreeStyle及tree/create_tree、组件/通用输出，整章未闭合，不推送。

- 2026-11-25 Artisan第三十六簇基础ConsoleStyle／get_error_style已验：240捕获／分区与120真实控制台逐一对照，51公开助手／基础Trait双路／真实流式门闩及stdout／stderr TTY0／130通过；三语111例、318父消费者、HTTP恢复／并发、独立CLI与严格门禁通过。见[最新记录](audits/artisan-tutorial/README.md)。树／组件／通用输出及整章继续，不推送。

- 2026-11-25 Artisan第三十五簇StyleInterface全部18入口已验：96源连续序列经泛型／dyn两路核对，修复连续问答历史；三语108例、308父消费者、真实HTTP／CLI与动态和具体TTY0／130、严格门禁通过。见[最新记录](audits/artisan-tutorial/README.md)。基类错误流样式／树／组件／通用输出及整章继续，不推送。

- 2026-11-25 本地化与文本机器翻译拆分完成六批本地交付。默认 Loader 在 SQLite／MySQL／PostgreSQL 实跑 HTTP／Artisan／Worker，七个文本翻译驱动分别通过隔离协议验收，LibreTranslate 另用真实模型验证 en→es。真实供应商发布条件与独立分支证据见[拆分验收](audits/localization-and-text-translation/README.md)。

- 2026-11-25 Artisan第三十四簇样式表格／水平表格／定义列表已验：432源向量／48预期错误，修复null与空字符串转置差异；三语105例、301父消费者、真实HTTP恢复／并发与CLI0／1、严格门禁通过。见[最新记录](audits/artisan-tutorial/README.md)。完整Trait／树／组件／错误流／通用输出及整章继续，不推送。

- 2026-11-25 Artisan第三十三簇表格单生命周期输出构造与create_table已验：192流／分区和48真实控制台进程逐一对照，修复quiet计数；三语102例、294父消费者、HTTP恢复／并发与实际CLI／终端／严格门禁通过。见[最新记录](audits/artisan-tutorial/README.md)。完整Trait、便利布局、树／组件／通用输出及整章继续，不推送。

- 2026-11-25 Artisan第三十二簇既有样式问答入口已复核：704源向量／80预期错误、三语99例、HTTP恢复／12并发、独立CLI0／1及隐藏TTY0／130／ECHO与完整属性恢复通过，生产实现不重复改写。见[最新记录](audits/artisan-tutorial/README.md)。完整Trait、表格通用构造／便利布局、组件／树／错误流／通用输出继续，不关闭整章，不推送。

- 2026-11-25 Artisan第三十一簇八种状态块／BlockOptions及共用问答错误渲染已验：576块序列＋96问答、214预期失败、三语96例、HTTP恢复／12并发、独立命令进程0／1、严格门禁／12浏览器／33终端通过。旧生成缓存属主持锁修复后完成复验，见[最新记录](audits/artisan-tutorial/README.md)。完整StyleInterface／组件／便捷问答／表格／树／通用输出继续，不关闭整章，不推送。

- 2026-11-25 Artisan第三十簇标题／分节／文本／列表已验：216源序列含48个预期格式失败，三语93例、实际HTTP恢复与12并发隔离、独立Artisan0／1、严格门禁与12浏览器／33终端场景通过；前置嵌套样式簇已本地提交9417d700d。见[本章最新记录](audits/artisan-tutorial/README.md)，其余块／组件／树／通用输出接口继续，不关闭整章，不推送。

- 2026-11-25 Artisan第二十三簇默认整行分隔／异构行通过：420源向量、219父消费者含三语72例、真实HTTP／独立Artisan、严格门禁／12浏览器；见[第二十三簇](audits/artisan-tutorial/README.md)。32GB守卫清理后同源恢复构建完成，实际日志保留；分隔单元格继承选项／合并样式单元格／分区及其他SDK继续，不关闭整章／目标，不推送。

- 2026-11-25 New Relic APM 扩展按用户确认的模拟口径收尾。真实 HTTP、Artisan、Worker、数据库与队列运行合成业务，用本地接收端解码实际 OTLP。正文超时、强杀重启、堆栈、缓冲日志和过载计数已覆盖。真实租户和 Windows 原生环境归[发布实机验收](plans/log-supplier-integrations.md#合成业务数据与实际-otlp-模拟验收)。

- 2026-11-25 Artisan第二十二簇共享命名表格样式通过：34源操作＋2回调、213父消费者含三语69例、真实HTTP24并发跨应用／独立Artisan、严格门禁／12浏览器；见[第二十二簇](audits/artisan-tutorial/README.md)。Table::new以Result传播解析失败，getter拥有快照、借用共享与显式Clone隔离已迁移；复杂单元格／分区及其余SDK继续，不关闭整章／目标，不推送。

- 2026-11-25 Artisan第二十一簇文本行键／批量追加／多表头／方向通过：230源向量含24个操作失败、204父消费者含三语66例、真实HTTP与Artisan溢出恢复、严格门禁／12浏览器；见[第二十一簇](audits/artisan-tutorial/README.md)。add_row以Result保留追加阶段错误，已有调用已迁移；公开分隔符／合并单元格／共享样式及其余SDK仍推进，不关闭整章／目标，不推送。

- 2026-11-25 Artisan第二十簇表格标题／最小最大宽度／可变样式访问通过：204布局＋6实际自定义wrappable源向量，原149矩形回归、198父消费者含三语63例、真实HTTP与独立Artisan、严格门禁和12组浏览器通过；见[第二十簇](audits/artisan-tutorial/README.md)。保留负宽度失败阶段、部分输出与无LF结果规则，继续注册／复杂行及其余SDK，不关闭整章／持续目标，不推送。

- 2026-11-25 Artisan第十九簇Color／AnsiColorMode／Terminal公开入口及所选流替换复核通过：318颜色＋48hex＋23环境源码向量、两个真实PTY（含失败恢复）、191父消费者含三语60例、严格门禁／真实HTTP与Artisan／12浏览器；见[第十九簇](audits/artisan-tutorial/README.md)。尺寸失败可恢复、Unicode trim与继承getter/setter账本已收口，Windows发布矩阵仍待验；继续Table／组件等SDK和章锚点，不关闭整章／持续目标，不推送。

- 2026-11-25 Artisan第十八簇公开格式器／接口／替换／换行已验：192换行＋781转义源码向量、真实stdout/stderr共享与HTTP失败恢复、184父消费者含三语57例、严格门禁及12组浏览器通过，见[第十八簇](audits/artisan-tutorial/README.md)。复用锁内parking_lot并替换原私有管线；继续Color／AnsiColorMode／Terminal等，不关闭整章／持续目标，不推送。

- 2026-11-25 Artisan第十七簇样式／Trait／栈及Reset公开绑定通过：340样式＋40栈源码向量、引用／克隆／错误与重入、真实HTTP／Artisan、173父消费者含三语54例和严格门禁，见[第十七簇](audits/artisan-tutorial/README.md)。复用锁内dyn-clone，无新增解析包；继续公开格式器／替换及其余SDK／章锚点，不关闭整章／持续目标，不推送。

- 2026-11-25 Artisan第十六簇输出配置通过：主／错误流级别与装饰、运行时可见性、清空复用及嵌套取消恢复；18＋12＋12源码向量、163父消费者含三语51例、真实HTTP／Artisan／主程序／浏览器和严格门禁，见[第十六簇](audits/artisan-tutorial/README.md)。继续格式器替换及其余继承SDK与章入口，整章／持续目标未闭合，不推送。

- 2026-11-25 Artisan第十五簇占位符输出安全借用通过：60缓冲＋60真实双流源码向量、具体格式错误／恢复、153父消费者含三语48例、HTTP／Artisan与严格门禁，见[第十五簇](audits/artisan-tutorial/README.md)。继续继承输出配置／格式器、完整辅助SDK和其余章入口，不关闭整章／持续目标，不推送。

- 2026-11-25 Artisan第十四簇异步／可变进度回调通过：数字与只读／可变集合、真实SQLite＋MySQL8.4.13模型save、取消／错误／恢复、HTTP／独立Artisan、146父消费者含三语45例及严格门禁，见[第十四簇](audits/artisan-tutorial/README.md)。继续安全输出适配与其余公开SDK／章锚点，整章未闭合，不推送。

- 2026-11-25 Artisan第十三簇惰性进度迭代通过：48生命周期＋48真实ConsoleOutput双流向量，延迟启动／提前退出／空与未知长度、真实HTTP／Artisan、137父消费者含三语42例及严格门禁通过，见[第十三簇](audits/artisan-tutorial/README.md)。继续异步／可变任务和其余SDK，整章与持续目标未闭合，不推送。

- 2026-11-25 Artisan第十二簇同步进度条通过：数字／有键非Clone模型集合、真实stderr／刷新／时间与应用隔离；修复极大恢复步数溢出和NaN间隔，130个父消费者含三语39例、实际HTTP／Artisan／主程序／浏览器与严格门禁通过。见[第十二簇](audits/artisan-tutorial/README.md)与[入口清单](audits/artisan-tutorial/progress-contracts.json)。惰性／异步／可变回调及其余SDK继续，整章未闭合，不推送。

- 2026-11-25 固定Logging核心29节按用户核定范围闭合：通用Formattable类型与延迟自带格式器、实际HTTP／Artisan／浏览器和三语直接示例补齐；11目标61项、45个文档消费者及严格门禁通过。详见[最终核对](audits/logging-tutorial/README.md)和[逐节清单](audits/logging-tutorial/section-map.json)。用户将New Relic明确单列为[LOG-S01待选型供应商集成](plans/log-supplier-integrations.md)，专用APM未实现，不能算发布待账号。随后进入Artisan Console；URL／Validation、Error Handling及Settings既有闭合不重开。不推送，保护其他对话在途。

- 2026-11-25 Artisan按[48节清单](audits/artisan-tutorial/section-map.json)继续。首簇签名／声明式服务已提交dc8137855，CommandInput已提交35ee055c6；第三簇Isolatable三入口、ID／期限／取消及关联数据库锁整秒修复，六存储矩阵、70项不同父消费者、正式三语12例、HTTP／独立Artisan／浏览器和严格门禁通过，见[第三簇](audits/artisan-tutorial/README.md)。继续缺失输入提示／I/O／生成注册／信号及其他未验项；Tinker仍Planned，整章未闭合。不推送。
- 2026-11-25 Artisan第四簇全局输入／原子修改验收通过：命令别名、verbose布尔／ANSI三态／env可空字符串与固定源码三组整组向量一致；保留原始Clap读取，输入修改失败不污染原状态。72项父消费者、三语15例、实际HTTP／独立Artisan／主程序／12组浏览器及严格门禁通过，见[第四簇](audits/artisan-tutorial/README.md)。继续缺失输入提示与I/O等未验项，整章未闭合，不推送。

- 2026-11-25 Artisan第五簇缺失输入提示通过：正式Trait、问题／占位／异步回调、after钩子、严格验证及隔离组合；68项父消费者，终端夹具ignore另用真实PTY执行六场景，三语18例与三语PTY、主程序和严格门禁通过。详见[第五簇](audits/artisan-tutorial/README.md)。连续Facade调用重建命令实例已登记，立即下一簇修复；整章未闭合，不推送。

- 2026-11-25 Artisan第六簇实例生命周期已修复：Facade连续调用不再重建命令；首次并发只装配一次，失败可重试、嵌套无锁重入、多应用隔离和独立CLI均经实际验证。81项父消费者（含三语21例、调度5项与Runner）、真实HTTP／主程序／三语PTY／浏览器和严格门禁通过；32GB守卫清理后已恢复冷编译完成。见[第六簇](audits/artisan-tutorial/README.md)。Prompt关联项已闭合；其余注册／I/O／事件等继续，整章未闭合，不推送。

- 2026-11-25 Artisan第七簇默认I/O输出已验：CommandIo与八类消息、共享样式、实时／捕获、输入定义和捕获异步闭包适配；34默认PHP＋三色深18向量、门闩真实流式／嵌套顺序／HTTP错误恢复通过。104父消费者、三语24例、初始化／Runner／严格门禁／主程序／浏览器通过，见[第七簇](audits/artisan-tutorial/README.md)。逐消息详细程度、OutputStyle、问答／表格／进度等公开余项保留[类型清单](audits/artisan-tutorial/io-contracts.json)，继续推进，整章未闭合、不推送。

- 2026-11-25 Artisan第八簇已验：真实OutputStyle基础写入／换行计数、消息详细程度、输入／输出替换及单次迭代器；84固定PHP向量、真实HTTP／二进制Quiet与Silent及嵌套恢复通过。磁盘守卫清理后恢复完成123父消费者、三语27例、严格门禁／主程序／浏览器验收，见[第八簇](audits/artisan-tutorial/README.md)。问答／表格／进度／完整组件与继承入口继续逐项闭合，不提前关闭整章、不推送。

- 2026-11-25 Artisan第九簇原生问答通过：Question／ConfirmationQuestion、异步回调／注入流、默认回退／重试／取消与终端恢复，关联quiet／silent缺参提示修正。135项父消费者含三语30例、15真实PTY场景、三语连续问答、实际HTTP／Artisan／浏览器和严格门禁通过，见[第九簇](audits/artisan-tutorial/README.md)。ChoiceQuestion、表格／进度、组件／生成／事件等继续，整章未闭合，不推送。

- 2026-11-25 Artisan第十簇选择题／多选及关联问答契约通过：117选择、24格式器、540模板向量与真实公开入口／HTTP／Artisan／终端匹配；运行错误保留来源并按明确类型终止，普通错误可重试。148项父消费者含三语33例、16选择及15基础PTY、三语实跑／浏览器和严格门禁通过，见[第十簇](audits/artisan-tutorial/README.md)。原生JSON／Display文本快照、UTF-8及VM边界明确，不伪称对象身份或完整SDK。接着表格／进度及其余公开入口，整章未闭合、不推送。

- 2026-11-26：API-A01用户认证入门套件A01-01至05的实现与本地组合验收已闭合，5／5阶段。网页／API、邮件与凭据生命周期、账户中心、可选认证及预检均有实际消费者证据；[最终结果与独立发布条件](audits/user-auth-starter/README.md#a01-final-closure)、[公开入口索引](audits/user-auth-starter/contracts.md)为接续依据。生产账号、实体认证器及完整发布矩阵单列，既存Fortify偶发Session观察项不因此关闭。代码分批本地提交，源码／记录／数据库／依赖保留，闲置编译产物已直接清理；未推送、未发布，其他代理工作保持原样。

- 2026-11-24 固定Error Handling教程18节已逐项闭合：报告助手、异常类型行为／忽略标记、异步命名视图、419重定向与会话闪存、真实错误页对象、八专用回退及发布均经真实HTTP／Artisan验证；三语正文与[18节账本](audits/error-tutorial/section-map.json)同步，证据与原生差异见[最终核对](audits/error-tutorial/README.md)。保留URL14节、Validation179节及Settings既定范围已闭合状态，不扩张为全框架API或发布矩阵完成。本轮只本地提交，未推送。

- 本轮提交收口与全量回归已完成：固定产品组合216eae945，21包403个workspace目标及补充驱动／网络／初始化／独立启动验收通过，14项最终门禁通过；记录见[本轮验收](audits/project-validation-2026-11-23.md)。本轮用户明确授权核范围后推送master；收尾新出现的cache／事件／Worker及Fortify测试在途变更保留，不在上述验收／提交范围。完整跨平台release及外部供应商仍按原待办，不能据此关闭全框架对齐。

- 用户已授权本轮18语内置默认值与正式品牌清理本地提交；依赖已提交7196b3d73、176d0df5d、d462d3681，保留严格null拒绝策略。此条覆盖下方提交前状态；原许可删除暂存、用户环境配置、模型记录及Rust命名计划不纳入，禁止推送。详见[提交核定](audits/branding-2026-11-23.md#本轮本地提交核定)。

- 本轮配置包装与正式文件品牌清理已处理：get_supported_locales统一读取／解析；指定两许可路径删除，必要许可集中为NOTICE；来源摘要／对照说明／复验工具归入内部目录，正式测试文件名去品牌。实际运行／分发仍需保留的116处标识逐项记录，未改旧协议键或SQL别名。隔离严格Clippy、根54项、框架35项（另1项Redis集成ignore不计通过）、真实HTTP／CLI及72组浏览器已过。见[清理审计](audits/branding-2026-11-23.md)。不暂存提交推送，保留并行欢迎页:name需求及已有索引。

- 用户追加的默认译文布局已实现：框架内置18语并编入产物，应用lang保留三语欢迎页且按键优先覆盖；APP_SUPPORTED_LOCALES默认"*"，读取与解析分离。语言目录中的许可与来源JSON已移出，许可保留在stubs和发行声明，固定来源并入既有验收JSON。实际HTTP／CLI／浏览器、配置与覆盖回归通过，最终镜像与严格检查状态见[18语记录末节](audits/03-07/localization-18-locales-2026-11-23.md#框架默认值与应用覆盖)。本任务不提交或推送，不包含其他协作者的提交授权。

- 应用级[语言路径与发布接线](audits/language-paths/README.md)已完成本批验收：Application／Contract／App／lang_path 和 path.lang 共用路径，Loader、lang:publish 与包翻译发布跟随装配配置；本地映射支持项目内外绝对目标，原遍历及符号链接保护保留。18语集合交集的3项路径消费者、5项发布回归、框架严格Clippy、三语站点及12项浏览器检查通过，Windows／Linux实机矩阵未纳入。用户追加授权仅本批本地提交，不推送；共享文件按语言路径分块提交，18语资源改动保留在工作区，证据在 target/tmp/language-paths-20261123。

- 18语资源扩展已补齐应用资源、标准发布模板、邮件通知、真实Worker语言传递、欢迎页及三语文档，技术回归与当前源码Linux ARM64 release镜像的18语HTTP／编译发布器验收均已通过；母语编辑审校单列待审。见[18语验收](audits/03-07/localization-18-locales-2026-11-23.md)。本任务未暂存、未提交，保留并行语言路径及模型字段修改。

- RustRover Artisan 依赖警告已复现并修复根因：rav1e 常量／生命周期、SQLite 日期弃用 API、AVIF 遗留 cfg_attr；Rust 1.94 隔离定向31项测试和严格Clippy通过，RustRover默认1.99.1真实生成无警告且退出0。见[依赖警告验收](audits/dependency-warnings-2026-11-23.md)。用户随后授权将本批本地提交，未授权推送；其他协作改动保留。
- 全框架对齐仍未完成，接续[Laravel Rust 对齐方案](plans/laravel-rust-alignment.md)与[待办](todo.md)。逐类型、公开入口、装配与官方示例分别裁决，旧 PHP 审计按对应提交追溯。
- 最近对齐提交 `1f36d7a9f` 补充路由入口、命名分发及图片驱动生命周期；局部范围验收通过，RouteMatched／完整resolver、注册期绑定等剩余项见上述计划。
- 模型字段与Blade验收记录已随 `f80096ea6` 入库。清理开始时 `app/models/user.rs` 另有将密码／记忆令牌字符串改为字段常量的未提交修改；本次保留，不纳入原验收结论，也不代为提交。清理期间模型字段实现、依赖及其他协作修改仍在推进，归对应任务处理。
- 模型顶部字段布局已完成并通过本主题三库生成／查询、编译正反、严格Clippy、真实User及HTTP认证、三语文档验收，见[字段验收末节](audits/model-fields/README.md#模型顶部生成布局2026-11-23)。保留密码／令牌修改并完成实际回归；已按用户2026-11-23追加授权纳入本次本地提交，未推送，不计为全框架或发布验收通过。
- 模型表名与字段生成已进一步完成：TABLE首位、数据库真实列顺序、标准metadata复用具体模型TABLE、自定义表及旧区域安全迁移，三库消费者、真实User／认证HTTP、严格Clippy及三语文档通过，见[最新字段验收](audits/model-fields/README.md#模型表名复用与数据库列顺序2026-11-23)。已按用户2026-11-23追加授权纳入本次本地提交，未推送。
- 模型字段14项完整需求复核完成：修复旧区混入业务项／其他模型时误删，以及未重建新模型刷新丢失自定义表名；保留表描述和三语生成说明协作改动。三库生成／刷新／编译正反例、关系／联表／更新、真实User／批量只读检查、认证HTTP、fmt／严格Clippy及三语文档验收通过，见[完整需求复核](audits/model-fields/README.md#完整需求复核与安全刷新2026-11-23)。非ASCII／冲突列、动态配置反射和类型保障边界仍按该记录；用户2026-11-23追加授权本地提交，未推送。
- 模型字段生成本轮已移除固定三语分支，接入统一Lang与console语言资源；按AST和配置式注释结构刷新，不依赖标题。三库生成与查询、18种语言资源扩展机制、DB_PREFIX真实User刷新、严格Clippy、终端交互、认证HTTP和三语站点验收通过，见[统一语言资源与刷新区域识别](audits/model-fields/README.md#统一语言资源与刷新区域识别2026-11-23)。User真实生成结果与现有文件一致；用户随后追加授权将本轮改动本地提交，未授权推送。安全刷新遇到宏缺失而仍留配置式说明时保守拒绝；18语资源后续已补齐，技术及母语审校状态见18语验收记录。
- 用户已明确授权清空开发库：本机PostgreSQL openrust重建及4项迁移通过，10张表与全部字段注释为可读中文，无schema翻译键；User刷新及check通过、内容不变。未执行Seeder，users=0，详见[开发库注释重建](audits/model-fields/README.md#开发库注释重建2026-11-23)。本轮仅更新操作记录，未提交；保留其他协作者的18语言计划。
- Reverb 完整登录协议、Fortify 偶发失败调查、PCRE2上游跟进、真实服务、Windows和分发批准继续按[待办](todo.md)执行。

- 2026-11-25 Artisan第十一簇矩形表格与表格／列样式已验：真实固定源149向量、SQLite模型投影、独立Artisan退出码与HTTP成功／错误恢复通过，116个不同父消费者（含三语直接正文36例）、严格门禁和12组浏览器通过；第十簇a0e4dcbdb已提交。本簇及完整Helper SDK剩余边界见[表格核对](audits/artisan-tutorial/table-contracts.json)与[最新验收](audits/artisan-tutorial/README.md)。继续进度条等，不把局部验收算作整章完成，不推送。

## 已完成范围的接续入口

以下只表示对应记录所述源码组合与范围通过；其他引擎、实机、Windows、release、完整workspace或真实供应商等未验边界以各记录为准，不因整理重新计为通过。

| 范围 | 现行记录 |
| --- | --- |
| BCP 47本地迁移及Seeder收尾 | [迁移验收](audits/03-07/locale-bcp47-2026-11-22.md) |
| 语言中间件、回调、URL／头／加密偏好、候选配置与欢迎页 | [语言与欢迎页](audits/03-07/welcome-language-2026-11-22.md) |
| Blade原生Rust块 | [原生块验收](audits/03-08/native-rust-blocks-2026-11-23.md) |
| Blade app助手、容器访问及提交后复查 | [Blade应用与容器](audits/03-08/blade-app-container-2026-11-23.md) |
| 基础HTTP方法及实际消费者 | [路由验收](audits/04-01/README.md) |
| 模型字段生成、配置复用、批量检查与数据库列说明 | [字段验收](audits/model-fields/README.md) |
| 具体错误转换与传播 | [错误转换验收](audits/error-conversions-2026-11-23.md) |
| 框架版本查询 | [版本验收](audits/01-01/framework-version-2026-11-22.md) |
| 设置、数据库翻译、Artisan本地化 | [设置](audits/settings/README.md)、[翻译](audits/localization-database/README.md)、[Artisan](audits/06-08/README.md) |
| 国内支付与订阅计费 | [支付](audits/pay/README.md)、[订阅](audits/pay/cashier.md) |
| 运维扩展及组合 | [本地收尾](audits/08-04/README.md)、[扩展组合](audits/extension-final.md)、[复用取舍](audits/extension-design-review.md#扩展复用取舍) |
| L01–L22及清理后全量本地验收 | [历史修复](audits/laravel-code-audit-2026-11-21.md)、[全量本地验收](audits/08-04/clean-full-acceptance-2026-11-22.md) |

## 构建、证据与Git边界

临时源码、参考资料、日志和独占缓存统一在 `target/tmp/`。沿用[构建产物管理](conventions.md#构建产物管理)的增量、正常并发、独占锁和32 GB停线；本次仅清理计划与旧文档归档，不删除构建缓存、验收日志、下载依赖、交付物或数据。历史路径只代表当时位置，旧批次部分产物曾被清理，不能假定仍存在。

Git按用户当次授权执行。此前“提交代码”已完成为 `1f36d7a9f`；用户随后授权将本次归档清理本地提交；不含推送或发布，不把旧批次授权继承为发布授权。所有未完成范围继续保留。

- Rust原生命名迁移N-01至N-06已完成本批验收并按授权逐批本地提交，不推送；N-05=e84eb735d、N-06=4ea3aaa37，前置哈希与最终范围见[专项记录](audits/rust-naming/README.md)。三语、真实HTTP/Artisan/MySQL/Redis/PostgreSQL、生成消费者、20库Rustdoc与命名门禁已验收；远端CI及跨平台/供应商发布矩阵未因此关闭。原模型/交接在途及两份许可删除暂存保留。


## URL Generation／Validation教程闭合（2026-11-24）

固定两章URL14节、Validation179节已逐项核定；本轮补齐ForEach、fluent、Aware setter、email模式、Password、直接验证／after服务、条件多字段、消息目录、错误模板／old、正则与FormRequest命名失败目标等关联入口。最新隔离组合55目标237项0忽略、严格Clippy／格式、三语构建浏览器、实际main HTTP／Artisan与真实生成器消费者通过。详细差异、证据和边界见[最终复核](audits/docs-tutorials/final-review-2026-11-24.md)。该结论只覆盖两个固定教程，保留既定URL策略与原生适配，不将完整类API／其他章节／跨平台发布计作完成；Settings按其独立记录保持已闭合。API响应、配置、路由与路由原型的其他在途改动完整保留。本轮按功能簇本地提交，不推送。
