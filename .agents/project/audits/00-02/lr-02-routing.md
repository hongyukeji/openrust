# LR-02 路由公开契约

## Windows 原生流式上传与具名磁盘 {#rel-v01-multipart-windows}

`filesystem_local::application_scope_and_public_mount_work_over_http` 原仅 Unix 编译。Windows 首轮在启动时拒绝 Unix 文件模式配置，去掉该配置后显式公开写入仍返回 500。诊断确认本地适配器在 Windows 返回 `UnsupportedOperation`。回归保留 Unix 权限分支，在 Windows 验证显式公开写入失败且目标不存在，再由 `store_as(...).disk("public")` 按默认 ACL 规则落盘。没有更改驱动策略，也未逐项读取系统 ACL。

实际 TCP 请求覆盖 PNG 内容识别、哈希文件名、私有与公开路径、越界与遗失暂存文件、独立应用根。`filesystem_local` 9、`request_body_limits` 14、`request_body_timeout` 3、`request_input` 48、`validation_typed_uploads` 5 项通过。故障复现见 `disk-direct-all.log`、`disk-config-all.log`、`disk-debug-all.log`，单项通过见 `disk-windows-all.log`。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`win-check-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。`win-check-all.log` 的七个目标共通过 98 项，包含 Vite 需额外环境变量才写出的浏览器夹具入口。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 2026-12-31 通配符、临时签名与具名参数消费者 {#rel-v01-handler-links}

在 Windows x64、Rust 1.99.0 上复用冻结 `968058847` 的 `handler_urls` 四项、`request_signature_tutorial` 六项及实际 Artisan 缓存后的 `wildcard_routes` 四项。与该候选相同的路由和签名源另执行四个 Rust 消费者，包含扩展了断言的实际 TCP 和 Artisan 回归。日志为 `target/tmp/lr06-contracts/{lr02-focused-regression,lr02-routing-regression,route-todo-fixed,handler-remaining-second}.log`。

普通和签名处理器 URL 保留 `docs//user%20guide/` 的连续与尾部斜杠，按名 URL 保留连续斜杠并沿现有规则移除结尾。四种链接实际回访，删掉中间空路径段后签名路由返回 403。重复查询键和空值保持顺序，空格编码为 `+`、字面加号为 `%2B`，原始链接通过，改写字节或名称被拒。临时链接覆盖 `Moment` 可接受的绝对与相对来源、同名可选 `expires` 段省略、重复 `expires` 和到期拒绝。自定义标量多层引用、可选参数、模型引用、手写字段投影、签名生成及模型重定向均使用实际 HTTP 处理器，重定向位置核对目标 slug。

## 2026-12-31 重定向模板缓存前后实测 {#rel-v01-redirect-templates-cache}

Windows x64、Rust 1.99.0。冻结 `968058847` 通过 `cargo test --locked --offline -p openrust-framework --test wildcard_routes` 中生成 Artisan 路由缓存后重启的真实 TCP 消费者。同锁、路由源码未变的视图修复快照执行相同消费者的未缓存组合，并断言启动后的路由表确实没有读入缓存。两组分别通过四项，涵盖静态双斜杠、可选段省略、通配符、查询和片段编解码、绝对地址及非法注册拒绝。保留原应用的既有路由缓存证据。

缓存组合在 `target/tmp/lr06-contracts/lr02-routing-regression.log`，未缓存组合在 `target/tmp/lr06-contracts/route-todo-fixed.log`。正式反向代理及目标平台按发布账本接续。 [三语路由案例](../laravel-rust-navigation.md#lr06-requests-and-routing)

Windows x64 上以 `0078fbab0` 的隔离快照和本批测试修正，用 Rust 1.99.0 锁定依赖运行 `request_body_limits`、`routing_literal_patterns`、`url_defaults_tutorial` 和 `urls`，分别通过 14、3、1、8 项。首轮 multipart 测试在等待目录项元数据时超时，改为直接读取暂存文件并匹配请求结束前写入的 1,024 字节后通过。验收覆盖真实 HTTP、路由缓存、受信 Host、签名上传限额和文件保留。定向 rustfmt 与稳定版严格 Clippy 通过。守卫 `rel-win-http-0078fbab0`，日志位于 `target/tmp/rel-win-http-0078fbab0/`。

## 2026-12-17 按值中间件和独立 Axum

`753f518e1`、`d3577673a` 在框架组和独立 `InertiaLayer` 中复验必选与可选句柄共享页面属性，缺层时分别返回 500 和 `None`。`RequestId` 优先复用扩展，无扩展时接受 128 字节合法标头，缺省生成 32 位十六进制标识。`typed_session` 3 项通过，编码失败不改动原值和闪存，重复 `flash` 和 `keep` 只保留一轮。`broadcasting` 默认 14 项、`inertia,sanctum` 16 项通过，含真实 POST 携带 Cookie 读回频道授权、新会话及证明错误返回 403。

`a20a04c0a`、`69f500c28` 的 `middleware_functions` 3 项、`axum_extractors` 2 项及 `routing_extractors` 3 项通过。手写实现和宏都能把 `Next` 交给辅助函数。嵌套会话在正常响应和 403 短路后均可回读，调用下游前或下游返回后取消请求，克隆句柄均不能再读写。借用外层保留 Axum 422 及原始标头，按值内层接收元组配置并转交流式正文，4 字节通过，5 字节返回 413。实际应用二进制在隔离目录执行 `make:middleware Admin/EnsureTenant`，重跑保留编辑，`--force` 恢复模板。使用 Cargo 构建结果中的依赖搜索路径，`rustc --edition=2024 --emit=metadata` 编译模块树和路由注册通过。

`837fe18e0`、`dfaa27d3f` 的 `standalone_middleware` 默认 5 项、`inertia,sanctum` 6 项通过。单条路由、路由组和 Axum 均复用默认栈，独立 Web 组在应用作用域签发 Cookie。独立组只展开选中的嵌套引用，拒绝循环、未知别名和未启动的有状态 API。实际 TCP 验证 `AroundLayer` 覆盖 200、404、403、413、503，正文经中间件读取后仍可交给原生处理器。

## 2026-12-17 路由缓存与本地上传

`fdd1b41fc` 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证长绑定字段 `external_public_record_identifier_v2` 生成 `public%2F19`，经 HTTP 绑定回 ID 19。`8ec5fe8c7` 修正省略扩展名后生成 `/file.` 的错误。固定上游 `7837d40d8` 仅允许完整尾段可选，本仓保留带分隔符的可选参数。实际 TCP 经 302 和 Artisan 路由缓存前后验证 `/%7Btag%7D/file` 与 `/%7Btag%7D/file.txt` 均可访问。`routing_compiled_matrix`、`routing_literal_patterns`、`routing_named`、`wildcard_routes` 和 `handler_urls` 共 16 项通过。

在 `fdd1b41fc` 独立工作树复现签名上传断管、multipart 边界 413 和默认参数教程 400。`c4ee306fb` 恢复签名 PUT 的 16 MiB 默认上传限额，3 MiB 文件写入成功，分块超限返回 413 且保留旧文件。multipart 字段名与文件名计入普通文本预算，合计 2 MiB 通过，再多 1 字节被拒绝。`8a7b8766b` 另验普通正文限额 4 字节、上传限额 8 字节，上传 9 字节未覆盖原文件。`9c6669224` 的教程以配置的受信主机和本机动态端口复验默认参数、模型绑定和路由优先级。`request_body_limits` 14 项、`request_route_limits` 10 项和 `alignment_http` 8 项均通过。

## 2026-12-17 域名、签名和会话回收

`4013b11f0` 的 `routing_params` 5 项通过，包括错误注册后仍可匹配其他路由、非法域名的启动错误和自定义正则不能跨标签匹配。`handler_urls` 默认与 MiniJinja 各 4 项通过。`signature` 优先于字段投影失败，`expires` 优先于未注册处理器，另验延迟转换、可选引用和带签名的模型链接。`routing_literal_patterns` 3 项、`routing_methods` 2 项通过。带前缀的可选段和重定向仍需单独核对。会话回收见 [HTTP 复验](lr-02-http-testing.md#2026-12-17-macos-http-与会话复验)。

routing_params 新增非法域名注册原子性及 .+ 约束下 a.b.example.test 请求 /posts/13/comments 返回 404 的用例，待集中验收。

域名模板迁移影响：按 7837d40d8 routing/domain.rs 的 parse 与 captures，空标签和部分标签参数不再注册；将 pre-{tenant} 改为 {tenant} 并传入完整标签。跨点号约束改用多个独立参数。routes 和 vendor 的静态 domain 调用未检出此类依赖。前批 f9412c986 已推送 master。

对照 7837d40d8 routing/domain.rs 的 captures、host：域名捕获按 ASCII 小写交给消费者；依赖原大小写的租户查找应改用小写键。处理器域名参数走 to_route_param，显式空值为 InvalidParameter，缺失为 MissingParameter。handler_urls、routing_params 已改，未运行。前批注册校验 a52172eda 已推送 master。

注册影响（7837d40d8 routing/pattern.rs 的 paths、field_problem）：以冒号或星号开头的段从静态路径改为 InvalidUri，参数迁移为 {id}、{*path}。未在应用 routes 找到依赖该字面形式的声明。绑定字段只需 ASCII 标识符，不受捕获组名长度与保留字限制。routing_literal_patterns 待运行。前批转义 f17819aca 已推送 master。

对照 7837d40d8 routing/pattern.rs 的 validate_segment、Segment::parse：路径双花括号按静态文本匹配，生成 URL 时只编码一次。handler_urls 用 /{{tag}}/item-{id} 检查同名查询参数、HTTP 回读与错误路径 404，未运行。上游只允许完整尾段可选，现有中间可选段扩展本批未变。前批首错短路 1fbdae302 已推送 master。

对照 7837d40d8 routing/table.rs 的 fill 与 routing/url.rs 的 take，resolve_params 在缺必填、域名标签非法或可选段断档时停止后续转换。handler_urls 新增 UnexpectedConversion，覆盖缺域名、签名链接缺路径值和跳传月份，未运行。

对照 7837d40d8 routing/signed.rs，签名链接在目标查找及参数转换前拒绝 signature 和 expires 具名键。handler_urls 增加永久与临时签名错误优先级用例，尚未运行。

按 7837d40d8 routing/url.rs 延迟保存 RouteParam，目标路由解析域名和路径字段时调用 __to_route_field，额外查询参数使用 to_route_param。handler_urls 补充自定义字段、签名和失败路径；未运行。

对照 7837d40d8 routing/url.rs，新增 RouteParam::__to_route_field 默认实现、引用及 Option 转发、模型适配器和声明宏实现。handler_urls 已补契约断言。普通参数默认 into_url_value 仍提前转为字符串，未闭合。

对照 e67594d1f session/middleware.rs 的 ensure_browsers_keep，按最终编码的名称、等号和密文计算浏览器预算，调试或 testing 环境返回错误，其他环境报告错误后保留响应；仍受通用 64 KiB 响应头限制。session_http 已补环境分支，未运行。

迁移影响：按 7837d40d8 和 e67594d1f session/middleware.rs，内置 cookie 会话改用一个加密 Cookie 承载 id/data/expires，停用旧指针及按 ID 命名的载荷 Cookie，已有浏览器会话需重新登录。自定义驱动不变。

对照 7837d40d8 与 e67594d1f 的 session/middleware.rs，已有记录解密失败按空属性启动并保留 Write::Existing，缺失记录按发布版签发新 ID。session_http 增加两种损坏文件的实际请求用例，尚未运行。

对照 7837d40d8 session/middleware.rs，路由入口快照 URL、查询参数与名称，返回时复查预验证状态。typed_session 新增下游改写 URI 及方法的消费者；未运行。

对照 7837d40d8 session/middleware.rs，StartSession 在路由执行及会话写入成功后抽样回收，回收错误只记录警告；独立 session:garbage-collect 仍传播错误。实际 HTTP 和 Artisan 尚未验收。

对照 7837d40d8 session/mod.rs 增加公开 csrf_token/ csrf_field，复用请求上下文隔离当前会话，统一两个模板引擎的隐藏字段。typed_session 已增加连续轮换断言，未运行。

类型化 Session 轮换迁移：按 7837d40d8 session/mod.rs 和 session/middleware.rs 将 regenerate、invalidate 改为同步 Result，调用者移除 .await。原 ID 延迟到保存前删除，连续轮换保留第一个 ID。Store 原异步入口仍兼容。尚待 HTTP 与驱动失败验收。

迁移影响（7837d40d8 session/mod.rs）：类型化 Session 常规读写由 Result 改为直接值、Option 或 ()；显式错误处理改用 try_*，HTTP 与广播使用方同步迁移。底层 Store、静态门面不变。驱动异步再生成与失效仍独立核对。未验收。

对照 7837d40d8 的 Session 部件提取，按值中间件通过请求扩展按需取得会话句柄，使用原 SessionLease 交接，未启动时拒绝提取。尚需 HTTP 验证转发前后写入、取消、嵌套、提前返回和无会话失败；未关闭。

对照 7837d40d8 的 FromRequestParts 与 OptionalFromRequestParts 实现：RequestId 与框架抽取共用标头回退逻辑；Inertia 优先使用框架句柄，独立路由委托协议层。实际 HTTP 及 inertia 开关组合尚未验收，Session 按值提取未闭合。

2026-12-15：b6dc64bc0 包含按值中间件取消转发、Inject/Section 请求级 Axum 提取，46d45744d 为三语文档；均已推送 origin/master。git diff --cached --check 通过，尚未编译、运行 HTTP 或 Artisan，不能据此关闭专项。

后续实现：移除宏专用 OwnedNext，按值宏与 make:middleware 直接实现公开 trait。Next 通过一次性通道在原任务内交还请求和接收响应，借用栈保留响应后处理。待实际编译及 HTTP、Artisan、扩展组合验收。

公开迁移影响：按 7837d40d8 pipeline.rs 将 http::Middleware / http::Next 切换为按值请求、无生命周期 Next、openrust::Result<Response>。手写借用实现继续使用 contracts::http::Middleware，Next<'a> 改为 http::BorrowedNext<'a>。框架、扩展、生成模板及借用宏消费者同步迁移，不变更队列、HTTP 客户端和通用 Pipeline。

按 7837d40d8 macros/http/src/middleware.rs 与 http/middleware/pipeline.rs 增加按值宏入口，沿用借用型底层 Middleware，通过 OwnedNext 移交请求并归还会话。旧借用入口保留 RouteDependency。宏外直接实现上游按值 trait、把 Next 传给独立函数的类型一致性仍待处理。实际消费者未验收。

Web/API 组复用于 Route、RouteGroup 和独立 Router 时保留默认条目与编辑顺序。独立装配仅递归解析本组引用，遇到循环或未注册名称拒绝装配；普通路由保留命名引用至应用装配。待验证嵌套组、循环、未引用的无效组与默认栈复用。

对照 7837d40d8 的 http/middleware/pipeline.rs 和 http/mod.rs，新增 http::{Around, AroundLayer, AroundService, call_next} 及 MiddlewareGroup::apply_to_router。独立 Router 匹配前执行 Next 链，转发已解析输入和限制，拒绝未解析的独立别名。实际 HTTP 消费者与 Sanctum 组合未验收，本项保持开放。

## CacheHeaders 时间与条件请求

对照 `7837d40d8` 的 `crates/http/src/http/middleware/cache.rs` 和 `crates/core/src/clock.rs`。`max_age`、`s_maxage` 参数从 `Into<ExactDuration>` 改为 `Into<ZonedDateTimeArithmetic>`，现有 ExactDuration、Duration、Span、SignedDuration 可直接传递。只实现旧转换的自定义类型须先显式转为 ExactDuration。

`4ca188a8e` 在 macOS、Rust 1.100.0 经构建守卫运行 `cargo test --locked -p openrust-framework --test request_input cache` 通过 7 项，启用 `--features inertia,sanctum --test inertia_http` 通过 10 项。闰年二月一个月折算 2505600 秒，负值归零。普通响应和延迟渲染均在下游删除条件头后仍识别第二行弱 ETag，返回 304。显式 ETag 保留处理器状态。

## 输入转换中间件

固定 `7837d40d8` 的 `crates/http/src/http/middleware/input.rs` 使用 `TrimStrings::except(fields)` 构造实例。原 `trim.except(fields)` 改为 `trim.extend_exceptions(fields)`。`08410e2a5` 同平台默认功能 `request_input` 48 项和 `request_route_limits` 10 项通过。实测追加规则保留已有例外及跳过回调，顶层三个密码字段保留空白，嵌套数组按完整路径处理。裁剪 Unicode 空白和 NUL，保留 U+200B。借用处理器仅读查询时未轮询 JSON 正文，按值 Request 会预加载正文。204 和 304 按完整头名检查，避免误匹配 X-Content-Type-Options。

## 请求来源主机与端口

对照 `7837d40d8` 的 `crates/http/src/http/request.rs` 中 `is_valid_host` 和 `hosts_are_validated`。`4285f56ba` 同平台默认功能 `cargo test --locked -p openrust --test trusted_proxies` 通过 13 项。实际 TCP 验证直连与可信代理接受 IPv6、下划线及端口 1 和 65535。非法方括号主机、用户信息、非十进制或超过五位及 u16 范围的端口返回 400，转发端口零也被拒绝。非可信转发头不改变来源。

## 工作流恢复链接

2026-12-19，Windows x64 MSVC。基于 `86f9d8640` 归档，叠加 `e4e67dbb3`、`37c2c853e` 的代码及本批 HTTP 用例。对照固定 v0.3.0 [恢复链接](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/url.rs#L175-L206)和[签名来源规范化](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/signed.rs#L197-L212)。本批补验已有实现，未调整生产接口。

- 由构建守卫运行 Rust 1.99.0 `cargo test --locked --offline -p openrust-framework --test workflow_store signed_resume_link`，内存与 SQLite 通过 2 项。用 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 的隔离连接分别设置 `TEST_WORKFLOW_WORKER_URL`，对相同测试程序执行 `--exact database_workflow_signed_resume_links_deliver_to_waiting_runs`，MySQL 8.4.13、PostgreSQL 18.7 各通过 1 项，容器已回收。
- 通过真实 TCP 和 HTTP 内核取得默认与自定义链接，另一个主机或非默认端口均返回 403。保持路径和查询串，主机名改用混合大小写并加上默认端口 80，原令牌仍能完成恢复。默认入口首次返回 202、再访问 404，自定义响应由 `2:Delivered` 变为 `2:NotFound`。
- 同一批 HTTP 内核用例覆盖表单空格、加号与 &、忽略配置冲突、追加跟踪参数、重复签名与过期参数、到期边界、HEAD、JSON 回调及类型错误后重新恢复。数据库用例直接回读结果 42，并回滚迁移。
- 稳定版 1.100.0 全工作区严格 Clippy 和分批 rustfmt 通过。三语站点构建及内容检查通过，Edge 在根路径和 `/docs/` 共通过 12 组检查，两种路径各核对 6819 个章节锚点。日志见 `target/tmp/rel-win-flow-86f9/` 的 `signed*.log`、`*-origin.log`。本批未验证跨主机部署与最终候选制品。

### 早期开发记录

按固定上游 ResumeUrl::fmt 的表单编码规则追加令牌和恢复值，已有目标查询串不重编码。workflow_store.rs 增加自定义处理器的空格、加号和 & 原文及解码断言，待运行。

OpenRust 额外约束：Resume<T> 保留 workflow_token、workflow_value 的签名覆盖，避免全局忽略配置改变令牌或恢复来源。普通签名请求不增加保留字段。workflow_store.rs 增加冲突配置、令牌和值变更、正文入口追加恢复值和普通追踪参数对照，未执行。

固定 7837d40d8 的 crates/workflow/src/workflow/url.rs 使用 signed::sign_path 和 Request::validate_signature。默认与 respond 目标共用原生绝对地址签名，Resume<T> 在读取令牌和正文前严格验签。普通具名路由签名入口不变；旧链接的原点规范化、到期参数和忽略参数需要单独回归。workflow_store.rs 已补重复签名、重复过期参数被拒后原令牌仍能恢复的用例。未编译、未运行。

对照 7837d40d8 routing/redirect.rs：无显式来源的重定向模板统一收拢路径开头的多个斜杠。原先依赖 //host 的路由须显式指定 https://host；绝对地址和路径内部斜杠不改。待路由缓存前后实测。

按 7837d40d8 routing/url.rs 的 encode_path 及 routing/table.rs 的 fill，处理器通配符路径在格式化时保留空段与尾斜杠。按名入口保留既有格式化。handler_urls 已补普通及签名链接生成用例，未编译、未验收。

对照 7837d40d8 crates/http/src/routing/signed.rs：处理器临时链接改接 Into<Moment>，保留 Expiration 的转换，外部仅实现 Into<Expiration> 的类型须显式转换或实现 Into<Moment>。先填路径再追加 expires，防止同名占位符消耗有效期。旧按名签名路径不变。未编译、未验收。

迁移影响：按 7837d40d8 crates/http/src/routing/table.rs 的 fill 对齐处理器链接。未消费具名参数保留空值、重复键和顺序，空格编码为 +，字面加号为 %2B。处理器签名 URL 在编码后签名，旧按名入口不变。待实际 HTTP 验收。

迁移影响：对齐 7837d40d8 crates/http/src/routing/url.rs 的引用转发。Rust 一致性规则不允许同时保留 &M: UrlRoutable 特化和 &T: RouteParam 通用转发。仅实现 UrlRoutable 的手写类型在处理器链接中改传 url::model(&value)，声明式模型由宏自动实现，按名 URL 入口不变。待实测。

基准为 Laravel Rust Framework v0.1.3 `7837d40d8508957fd0e48a25d0087c851095fcc9`。沿用 LR-01 的 HTTP、Artisan 和共享路由表证据，按公开入口分批补齐。

## 路由文件与默认路由组

| 上游入口及行为 | 本地裁决 |
| --- | --- |
| `Routing::web` 与 `Routing::api` 可反复调用，按声明顺序累加 | 保留现有链式签名及组内注册方式，单槽改为同一有序列表。每个 Web 文件继承 `web`，每个 API 文件继承 `api` 与解析后的 API 前缀。 |
| `Routing::routes` 注册没有默认组和前缀的文件 | 使用同一列表与现有 Facade 注册作用域。属于端点的中间件由文件显式注册，全局中间件仍生效。已有 `Routing::new` 允许创建自定义 Router，保留其入口与先于路由文件的装配顺序。 |
| `with_routing` 向配置闭包提供 `Routing` 和配置，路由文件回调接收 `&mut Router` | 本地 `with_routing_config` 提供装配后的 Repository。`web`、`api`、`routes` 支持显式 Router 回调并兼容已有无参文件。回调接收 `&mut Router` 或使用原有 Facade，注册错误用 `Result` 传播。 |

默认应用明确声明原有的 API、Web 顺序。自定义应用原本依赖两组固定装配顺序时，应按所需顺序声明。重复 URI 的现行替换策略保持原行为，固定上游的重复定义错误归下一簇。套件、广播认证和健康路径保持现有应用装配顺序。

固定依据为 [路由文件源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/files.rs) 和 [路由文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/routing.md#the-default-route-files)。

在 macOS ARM64、Rust 1.95.0 从 `59a570473` 干净归档叠加本簇文件。隔离运行 `cargo test --offline --locked -p openrust --test route_catalog_lifecycle`，默认和 `--features sanctum` 各三项通过。HTTP 内核验收两组 Web 的 CSRF 拒绝、两组 API 的自定义前缀、无组端点的成功及错误前缀 404。实际 Artisan `route:list --json --sort=definition` 验证顺序与路由组。注册错误保留原变体，后续路由回调未执行。三语路由文档、站点及两种路径前缀的浏览器检查通过。定向 Clippy 沿用已证实的三个基线排除项。证据为 `target/tmp/lr02-route-files/{tests,sanctum,clippy,docs}.log`。

### 无组路由的签名 Webhook 消费者

以 `adb706d4a` 归档叠加 `a7bf88b67` 的路由装配代码和两份夹具改动。用 `cargo test --no-run --offline --locked -p openrust --test webhooks_app --features webhook-client,webhook-server` 构建实际二进制，在 SQLite 运行 `tests/webhooks_routes_acceptance.py`。原生 `Route::webhooks` 通过 `Routing::routes` 挂载到 `/callbacks/webhook`。在普通、配置和路由缓存、唯一名称三种组合，实际验证正确签名持久化并由独立 Worker 消费，错误签名保持既有拒绝状态且不产生记录或任务，带 API 前缀的同一路径返回 404，Artisan 显示路由没有默认组。

SQLite 全套路由进程验收通过，主路由套件为 148 次实际 HTTP、89 个独立 Worker。共享后端与多节点专项仍引用 Webhook 独立账本。证据为 `target/tmp/lr02-webhook-ungrouped/{build,consumer}.log`。

### 显式 Router 回调与兼容签名

在 `089985849` 干净归档叠加本批文件。已有无参函数继续使用原登记作用域。带 `&mut Router` 的函数复用同一组装配及路由表，可以捕获从配置读取的值。三语路由配置示例的具名 `api_routes` 函数直接在公开测试消费者注册，HTTP 验证自定义前缀下的响应。测试混用两种签名，验证早期返回错误、附加中间件和实际 Artisan 顺序。

`route_catalog_lifecycle` 三项和 `application_prelude` 一项通过，Sanctum 的路由组装三项通过。定向 Clippy、三语构建及浏览器检查通过。首次测试误将底层 Router 的 `name` 返回值当作 `Result`，修正消费者后重新执行。日志为 `target/tmp/lr02-router-callbacks/{tests,tests-v2,sanctum,clippy,docs}.log`。

## 多方法路由

对照[固定 Router::on](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/router.rs#L167)，新增 `Router::on` 的标准方法校验。GET 同时注册 HEAD。空列表返回 `MissingMethods`，不受支持的方法返回 `UnsupportedMethod`，混合错误列表整体拒绝。原 `r#match` 和 QUERY 入口继续可用。同 URI 重复定义时的既有替换策略仍待与上游冲突检测统一裁决。

在 `089985849` 归档叠加 `8bfd7df2d` 的回调源码和本批方法源码，Rust 1.95.0 实测 GET、HEAD、POST、TRACE、CONNECT 经 HTTP 内核分发，未注册的 DELETE 返回 405，Artisan 输出实际注册的方法。两项方法测试、三项路由生命周期回归、定向 Clippy 和三语站点浏览器检查通过。最初并发快照切换时 Clippy 复用了旧路由元数据，分开运行并重新编译修改后的框架后通过。日志为 `target/tmp/lr02-router-on/{tests-v2,clippy,clippy-v2,docs}.log`。

## 链式路由组

固定上游的 `Router::prefix`、`domain`、`middleware` 从同一 Router 创建链式路由组。OpenRust 的新入口返回 `RouterGroup<'_>`，沿用原有组栈登记。多次设置前缀按调用顺序拼接，嵌套组继承前缀和中间件，最近的域名设置优先。回调可传播 `RoutingError`。已有 `RouteGroup::new()` 与 `Router::group(settings, callback)` 入口继续可用。

固定依据为[路由组实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/router.rs#L308)及[路由文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/routing.md)。类型化中间件排除、组级模型作用域、无配置裸组签名和 Head 元数据各自跟踪。

在 `a1abeb388` 干净归档叠加本批。首次应用测试的相对 URI 由 `TestApp` 补成应用域名，指定的 Host 无法覆盖绝对 URI 的域名。改用绝对 URI 表达不同域后，实际应用内核和 Artisan 通过。路径前缀、域名覆盖、双层中间件、旧入口、错误恢复均有用例。三语页面和站点浏览器检查通过。证据位于 `target/tmp/lr02-router-groups/`。

根应用 `router_groups`、`router_on` 和 `route_catalog_lifecycle` 共七项通过。框架 `routing_groups` 两项通过，使用真实 TCP 校验三语示例路径和错误域的 404，在 Artisan 路由缓存、清除及损坏回退后再次发请求。首次旧测试夹具返回 500，更新夹具使用真实 transport、测试密钥、内存 Session 和同源请求头后通过，未修改生产错误处理或中间件默认设置。HTTP 与 Artisan 原始日志为 `{tests,tests-v2,tcp,tcp-v2}.log`。

根测试和框架测试的定向 Clippy 通过，沿用此前确认的三种基线 lint 排除项，日志为 `{clippy,clippy-framework}.log`。范围格式及 `git diff --check` 通过。浏览器验收后移除隔离站点的约 90 MiB 构建目录，保留源码、共享 Cargo 缓存和日志。

## 按类型排除路由中间件

固定上游 [`Router::without_middleware` 和 `RouteGroup::without_middleware`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/router.rs#L346) 接收具体类型，作用于子组和继承的 Web／API 路由中间件。OpenRust 通过现有中间件注册表解析后筛选同一类型。HTTP 预解析、无预解析时的分发与 Artisan 展开列表共用此路径。全局管线保持独立。单条路由用 `without_middleware_type::<M>()`；已有 `Route::without_middleware(name)` 的按名调用继续可用。两种入口可组合。

在 `fc20ac35e` 隔离快照使用 Rust 1.95.0，根应用的两组测试共六项通过。嵌套回调组和单条排除路由接收无 CSRF token 的 POST，未排除路由返回 419。Artisan `route:list --json -vv` 的四条路由均保留 `StartSession`，仅普通路由保留 `PreventRequestForgery`。框架两项真实 TCP 测试通过，覆盖无 token 的 POST、正常路由 419、路由缓存、损坏回退及清除。定向 Clippy、三语站点构建与浏览器检查通过。原始日志为 `target/tmp/lr02-routing-middleware/{tests,tcp,clippy,docs}.log`。移除本批约 90 MiB 站点输出，保留日志及复用 Cargo 缓存。

## 组级模型绑定

固定上游 [`Router::scope_bindings` 与 `Router::without_scoped_bindings`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/router.rs#L353) 将设置传给子组及其路由。OpenRust 用最近的组配置给现有路由绑定设置赋值，单条路由可继续覆盖。组的默认状态沿用原有规则，自定义键会请求父模型作用域，默认键按原行为解析。模型加载、软删除及绑定错误复用现有 Eloquent 管线。

以 `16f038e82` 为父快照。实际 TCP 通过 SQLite 与 MySQL 8.4.13，在 Artisan `route:cache` 后验证父子匹配返回 200、错误父模型返回 404，以及子组关闭父作用域、单条路由双向覆盖和同级路由隔离。SQLite 基础命令中的 MySQL 测试由无凭据条件跳过其实际场景。随后 `tests/mysql_acceptance.py` 注入独占数据库，严格要求实际 MySQL 路径，独立一项通过。框架另两项 TCP 路由及缓存回退通过。MySQL 专用容器按本批标签复查已删除。日志位于 `target/tmp/lr02-route-group-binding/{sqlite,mysql,docs,clippy}.log`。

定向 Clippy、范围格式、三语内容、站点及浏览器均通过。移除隔离站点生成目录约 90 MiB，保留验收日志、源码和复用缓存。

## 类型化路由参数

固定依据为 [`Params`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/params.rs) 与 [`Request::route_as`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/request.rs)。公开 `routing::Params<T>` 和 Prelude 支持单个值、元组及具名结构体。域名参数先于路径参数。可选段可读为 `None`。转换失败返回 404，处理器的参数声明错误返回 500。请求具名读取也保留现有自定义路由解析器。Serde 反序列化复用固定 Rust 上游，原始来源与 MIT 声明列入 `THIRD_PARTY_NOTICES.md`。旧版未找到对应的公开 `Params` 或 `route_as`。

匹配参数使用已有 Arc 共享给请求部件，分发前清除。OpenRust 的 `Router` 和 `Route` Facade 注册接受单个 `Params<T>` 的异步处理器，直接调用应用的响应和异常管线。原生部件的 `FromRequestParts` 由同一解析器处理。其他抽取器与 Params 的多参数组合、固定上游的类型化 CurrentRoute、通配符和路由优先级继续独立核对。

以 `648cb5951` 为父快照。首次测试夹具在持有非 Sync 请求引用的异步块中编译失败，改为移动已有的可变借用。首次 TCP 应用缺少应用配置，补齐独占夹具配置后通过。最终两项专项、两项 TCP 路由回归通过，专项覆盖三语示例、域名及路径参数顺序、可选段、404、500、无有效路由、Facade 登记以及真实 Artisan 路由清单。请求门面 11 项和 Eloquent SQLite 实际 TCP 回归通过。回归命令未提供 MySQL URL，该条按自身条件未执行实际数据库路径。定向 Clippy、范围格式、文档内容、三语站点和浏览器检查通过。证据为 `target/tmp/lr02-routing-params/{tests,tests-v2,tests-v3,regression,clippy,docs}.log`。隔离站点生成目录约 90 MiB 已清理。

### 域名与路径的同名参数

固定 Laravel Rust `7837d40d8` 先合并有序域名和路径参数，再按名称将所有匹配值交给 `route_as`。OpenRust 从同一匹配结果保留原生顺序，供 `Params<T>`、`CurrentRoute` 和 `Request::route_as` 使用。发生同名时，现有 `Request::route` 和模型绑定仍按路径值读取，原生元组按域名、路径顺序读取。首次 TCP 回归暴露同名值在分派阶段被覆盖，解决后由同一夹具核对两种入口。 [固定请求路由 API](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/request.rs#L73)

基于 `6877e99ad` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test routing_params --test handler_urls --test routing_named`，10 项通过。真实 TCP 覆盖同名元组、标量类型不匹配、无效值返回 404 和既有路径值读取，同时复验命名分发、Artisan 路由清单及缓存、处理器链接与签名。工作区格式、三语站点和 `/`、`/docs/` 的桌面及移动端浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/repeated-route-param-*.log`。macOS 本机及 REL-V01 继续验收。

## 当前路由与处理器身份

对照固定 [`CurrentRoute`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs) 和 [`RouteHandler`、`HandlerId`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/handler.rs)。正式 Router 和 Facade 注册在适配异步输出、参数、模型或表单后仍保留原处理器身份。通过 `Request::current_route()` 读取匹配的 URI 模板、域名、处理器和有序参数；请求分发重置身份和参数。Rust 以借用的 `CurrentRoute<'_>` 视图提供已有请求元数据，避免按请求重新分配描述。不可用类型身份的旧 trait 对象继续提供现有动作描述。具体视图、重定向目标描述和应用级 HandlerId 路由表继续核对。

`Request::route_is` 接受原始处理器函数或现有的借用名称模式列表，后者保留自定义路由解析器。使用了自定义解引用包装的旧代码可先转换到 `&[&str]`。函数项和闭包按具体类型区分，事先强制转换为同签名函数指针会共享类型，应传入原函数项。

以 `fb9733ef9` 为父快照。真实 TCP 验证全局中间件看不到当前路由、路由中间件收到域名和顺序正确的参数、按真实处理器和旧名称模式识别，以及 Artisan 输出保持原有条目。处理器标识区分显示名相同的闭包。专项三项、命名路由三项、Request Facade 十七项通过。定向 Clippy、范围格式、三语内容、站点构建和浏览器检查通过。最终日志为 `target/tmp/lr02-current-route/{tests-v2,clippy-v2,docs}.log`。隔离站点生成目录已清理。

### 当前路由的借用和目标描述

固定 Laravel Rust `7837d40d8` 的 `Request::current_route()` 返回 `Option<&CurrentRoute>`。OpenRust 将实际匹配写入请求扩展，路由身份按路由共享，路径与域名参数按请求持有。调用方可以克隆 `CurrentRoute` 并在处理器执行后读取快照。直接视图和重定向的 `handler()` 提供目标描述，普通处理器继续按 Rust 类型识别。应用内核开始处理和路由替换时清除前次匹配。 [固定请求入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/request.rs)

基于 `51aae7528` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test routing_params --test routing_shortcuts --test routing_named`，10 项通过。实际 TCP 验证借用地址稳定、克隆快照、域名与路径参数顺序、视图和重定向描述。真实 Artisan 路由与 Blade 缓存、命名分发和取消后的作用域也通过。全工作区格式、三语站点构建和 `/`、`/docs/` 的 6 项浏览器检查通过。全仓严格 Clippy、macOS 和 REL-V01 仍待复验。日志见 `target/tmp/rel-v01-wsl/lr02-current-route-borrow/`。

## 应用路由表

对照固定 [`Application::routes`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/mod.rs#L276) 和 [`RouteTable`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L164)。应用在启动装配完成时发布借用只读表，未启动和仅控制台应用返回空表。提供 `iter`、`len`、`is_empty`、`handled_by`，使用同一个 Router 的活动方法索引，后备放末尾。保留现有 `RouteInfo` 字段和 Artisan JSON 格式。公开表使用未展开的路由中间件名称，已有 `route:list -vv` 提供展开结果。原有覆盖策略仍生效，按处理器生成 URL 及固定上游的字段形状继续核对。

以 `0894297c5` 为父快照。根应用和框架定向八项通过，包含两项实际 TCP 及 Artisan 缓存。验证应用表只包含实际分发的方法，替换 GET／HEAD 不移除同 URI 的 POST，表尾的后备路由仍能接收未匹配请求。Artisan 的原有登记排序和 JSON 保持兼容。Sanctum 组合四项通过，实际表包含其额外路由。定向 Clippy、三语站点和浏览器检查通过。已清理隔离站点生成目录。原始日志为 `target/tmp/lr02-route-table/{final-tests,final-clippy,sanctum,docs}.log`。

### 应用路由表的公开字段

固定 Laravel Rust `7837d40d8` 的 `RouteInfo` 提供活动方法数组、URI 模板、域名、处理器或直接目标和路由中间件名称。OpenRust 使用同一活动方法索引生成应用表与清单。应用表保留注册方法顺序，识别标准 `ANY`，从应用路由中间件注册表展开组和排除规则。认证页面发现读取活动方法数组。用于 `Router::get_routes()` 和 Artisan 输出的 `RouteListEntry` 提供具名、动作及源码位置字段。 [固定路由表](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs)

基于 `f6dbba40b` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 使用锁定依赖。默认组合的 `routing_groups`、`routing_shortcuts`、`controller_resource_registration` 通过 14 项。`inertia,sanctum` 组合的根应用 `route_catalog_lifecycle`、框架 `inertia_props` 和 `auth_page_discovery` 通过 12 项。覆盖实际 HTTP、缓存装配、Artisan JSON、Inertia 目标和登录页发现。全工作区格式与三语站点构建通过，`/` 与 `/docs/` 的 6 项浏览器检查通过。全仓严格 Clippy、macOS 与 REL-V01 平台组合仍待复验。日志见 `target/tmp/rel-v01-wsl/lr02-route-info/`。

### 应用表的中间件执行顺序

应用路由表和 HTTP 路由使用同一段默认语言中间件插入逻辑。在 Web 路由中，语言选择安排在 Cookie 解密和队列装配后。有状态 API 在状态中间件后选择语言。公开表提供路由中间件的实际类型和顺序。

真实 TCP 复验发现路由门面的视图入口缺少目标描述。路由器和门面现使用同一个视图注册入口，保留各自的调用位置。基于 `835b10a11` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test routing_shortcuts --test inertia_props`，8 项通过。直接视图、Web 门面视图和重定向的实际执行顺序与应用表一致，已覆盖普通启动和 Artisan 路由缓存。工作区格式、三语站点构建和 `/`、`/docs/` 的 6 项浏览器检查通过。随后在相同工具链用 `60c967431` 的源码和锁文件执行默认组合 `cargo test --locked --offline -p openrust-framework --test routing_shortcuts --test routing_groups --test routing_named`，通过 8 项，其中包含实际 TCP、Artisan 缓存的生成和清除、缓存失效回退和命名路由分派。全仓严格 Clippy、macOS 与 REL-V01 仍待复验。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/` 的 `combination.log` 和 `default.log`。

### 按处理器解析路由表目标

核对固定 Laravel Rust 的 [`RouteTable::destination` 和 `Destination`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L267)。应用路由表可以脱离请求上下文，以调用方提供的来源解析活动处理器。`Destination` 在 `routing::table` 公开，按上游区分 `origin` 和带查询的 `path`。同域同 URI 的多方法登记视为同一目标。域名模板替换主机并继承来源的协议和显式端口，路径参数和模型字段复用框架的处理器参数填充。多余具名参数使用表单查询编码，根路由的 `Destination::url()` 省略空路径斜线。失败通过框架已有 `UrlError` 返回。应用上下文 `url::route` 继续使用既有 URL 服务的格式化和来源策略。固定基线的 MiniJinja `route` 接入及其他路由表模块导出仍待按各自消费者核对。

基于 `f48ad79e5` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test handler_urls --test urls`，10 项通过。已启动应用从公开表生成带显式端口和查询的域名链接，再通过实际 TCP 访问。根路径、同地址多方法、缺失处理器、歧义、参数缺失、非法域名、可选占位跳过和多余位置参数均已验证。既有 Artisan、按名 URL、签名和重定向测试通过。工作区格式、三语内容与站点构建、标准桌面／移动浏览器、章节锚点和新增示例在 `/` 与 `/docs/` 的页面检查通过。全仓严格 Clippy 在 `f947aa97a` 已有的 `openrust-routing-macros/src/once.rs:75` 停于 `clippy::nonminimal_bool`。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/destination*.log`。macOS 与 REL-V01 继续验收。

域名大小写复验对照固定 [`Domain::host`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/domain.rs#L63)，并核对旧版 `6d1a81924` 的 `routing/url_generator.rs`。基于 `e89c19faf` 的消费者先复现 `AcME` 原样进入目标主机名，修复后 `RouteTable::destination` 使用小写主机名，沿用传入的 HTTPS 和显式端口，查询值 `New Entries` 保留大小写。用返回的主机和路径通过真实 TCP 访问原处理器。WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test handler_urls --test routing_named -j 1`，6 项通过，覆盖 Artisan 路由缓存。工作区格式、三语内容、站点构建及两种部署路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/destination-host-*.log`。

### 应用与套件的视图配置

- 实现与验收提交 `a1d7b604e92c798cfafc75676ba3ecdc5c2482ea` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `44d0d79bcc70026d2b96490c5fe802ac3cd4230c`。应用的 `with_views` 与扩展的 `Registrar::views()` 共用 `ViewConfig`。配置使用既有视图查找器和应用共享数据，目录相对于应用根解析，应用声明晚于立即加载的 Provider，视图自有数据优先。MiniJinja 配置按注册顺序应用，可添加或覆盖过滤器和函数。固定上游的自定义引擎、编译嵌入的命名空间及延迟 Provider 优先级继续核对。 [固定上游 Builder](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L655-L660) · [固定上游 ViewConfig](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/view/config.rs#L26-L111)

- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test view_render_html --test view_finder --test package_assets`，10 项通过。启用 `minijinja` 后运行 `view_render_html` 和 `view_render_stack`，4 项通过。应用 HTTP 内核渲染 Blade 和普通 HTML，覆盖 Provider 数据与目录、应用覆盖、视图自有数据优先、MiniJinja 过滤器先后顺序及关闭 feature 后的 HTML 原文。三语站点构建和双前缀 6 项浏览器检查通过。Rust 日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/application-views-default.log` 和同目录的 `application-views-minijinja.log`。文档日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/application-views-v030-docs.log`。

### 自定义视图引擎与嵌入命名空间

- 实现与验收提交 `2752407f50ddc326f94a627ed7fe557303ea6b49` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `12c6dfb8730a28edbd1b6d95693992264d6b20f3`。新增 `view::Engine`、`Template`、`ViewFile` 和 `ViewSource`，应用及套件可按扩展名注册引擎，最近注册的扩展名优先用于省略扩展名的查找。`ViewConfig::namespace` 接收目录或 `embed!` 生成的资源。查找优先检查应用的套件覆盖目录，调试模式读取还存在的源目录，部署可直接读取嵌入文件。MiniJinja 的模板引用和自定义引擎共用查找器。固定版的 Template 多层数据、会话、邮件输出格式及模板诊断类型继续核对。 [固定上游 ViewConfig](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/view/config.rs) · [固定上游引擎测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/view_engines.rs)

- WSL2 Linux x86_64、Rust 1.95.0 经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test package_assets --test view_finder --test view_render_html`，12 项通过。加上 `--features minijinja` 执行 `package_assets` 和 `view_render_html`，7 项通过。真实 Axum TCP 验证引擎选择、同扩展名覆盖、显式扩展名、应用覆写、嵌入 MiniJinja 引用和引擎拒绝模板块后的 HTTP 500。应用内核验证调试模式看到磁盘编辑及源目录移除后的嵌入回退。三语站点构建与双前缀六项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/view-engines-default-final.log`、同目录的 `view-engines-minijinja-final.log` 及 `target/tmp/rel-v01-wsl/lr02-route-stack/view-engines-v030-docs.log`。

### 自定义模板引擎的渲染上下文

- 实现与验收提交 `652918692b239c6909bfcd76a75e4fa81829c96e` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `096ee99bc73efcbe0f3b4146cba9c46f485dd89e`。`Template` 提供应用默认值、请求共享值、视图数据和可信 HTML 四层，合并时后一层覆盖前一层。HTTP 阻塞渲染器通过只读 `TemplateSession` 使用原请求会话快照，配置使用应用现有的 `Repository`，旧输入通过 `View::with_input` 显式传入。邮件将 HTML、显式纯文本及 Markdown 生成的文本版本传入引擎。自定义引擎可以通过 `TemplateError` 附带源码和行号，由现有调试页显示。 [固定上游引擎契约](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/view/engine.rs) · [固定上游引擎测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/view_engines.rs)

- WSL2 Linux x86_64、Rust 1.95.0 经构建守卫运行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test package_assets --test view_finder --test view_render_html --test mail_notifications`，49 项通过，3 项按套件标记跳过。启用 `minijinja` 运行 `package_assets` 和 `view_render_html`，8 项通过。实际 HTTP 内核覆盖四层优先级、Web 会话、无会话请求、请求退出后的隔离、显式旧输入、配置读取、三种邮件输出格式，以及调试页中的模板行和生产错误响应的脱敏。邮件回归还覆盖 Artisan Worker。三语站点及双前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/template-context-default-final.log`、同目录的 `template-context-minijinja-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/template-context-v030-docs.log`。

- 固定上游的延迟 Provider 优先级仍待核对。自带 MiniJinja 对显式旧输入及纯文本格式的消费继续与固定版模板助手行为对照。

### 内置 MiniJinja 的模板上下文与助手

- 实现与验收提交 `12c1998706745955999828ba132ad1a39b65d28b` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `e50bca48669d8cedefcf427fb99fcfac12a9f7ed`。内置 HTML 引擎使用与自定义引擎共用的 `Template`，支持应用和请求数据、可信 HTML、显式旧输入、请求会话、具名块及邮件转义模式。接入 `url`、`vendor_asset`、`vite`、`vite_react_refresh`、`csp_nonce`、`head`、`session`、`csrf_token`、`csrf_field`、`old` 和 `error`，保留既有 `route` 的原生处理器索引。模板解析和执行错误附带文件与行号。内置引擎的日期、JavaScript、属性助手及环境缓存仍待对照。 [固定上游 MiniJinja](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/view/jinja.rs)

- WSL2 Linux x86_64、Rust 1.95.0 经构建守卫运行 `cargo test --locked --offline --no-default-features --features minijinja --no-fail-fast -p openrust-framework --test package_assets --test view_render_html`，9 项通过。关闭 `minijinja` 后运行 `package_assets`、`view_finder`、`view_render_html`，13 项通过。HTTP 内核实测会话及无会话的失败分支、CSRF 字段、两类旧输入、默认和具名错误包、可信标记、具名块、Vite 与 Head 助手，以及 HTML 和纯文本邮件的转义差异。关闭 feature 后通过真实 Axum 请求复验普通 HTML 原文。三语站点构建及双前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/jinja-context-enabled-final.log`、同目录的 `jinja-context-disabled-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/jinja-context-v030-docs.log`。

### MiniJinja 日期、JavaScript 与属性包

- 实现与验收提交 `63ced610d8f748f58110d3e41b7ee740fecd4f7f` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `6738ce40dcd44eb4f3f3b4667e83d554a91edfbf`。日期过滤器支持 UTC、IANA 时区、时间戳和日期，相对时间跟随应用时钟。新增公共 `view::js` 和 `view::Attributes`，MiniJinja 使用同一实现。验证属性名，合并类名和样式，并在输出时分别处理文本、可信 HTML 和布尔属性。保留 Blade 已有属性和 JavaScript 语义。内置引擎的环境缓存及延迟 Provider 优先级继续跟踪。 [固定上游日期过滤器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/view/jinja/dates.rs) · [固定上游属性与 JavaScript 用例](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/views.rs)

- WSL2 Linux x86_64、Rust 1.95.0 经构建守卫运行 `cargo test --locked --offline --no-default-features --features minijinja --no-fail-fast -p openrust-framework --test package_assets --test view_render_html`，11 项通过。关闭 MiniJinja 后加跑 `view_finder`，14 项通过。HTTP 内核覆盖时区、Unix 秒和应用固定时钟，无效时区及非法属性名返回 500。实际模板输出核对了类名、布尔值、属性引号、HTML 和 JavaScript 转义。关闭 feature 后 Rust 公开助手仍可用。三语站点构建及双前缀 6 项浏览器检查通过。日志为 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/jinja-filters-enabled-final.log`、同目录的 `jinja-filters-disabled-final.log` 及 `target/tmp/rel-v01-wsl/lr02-route-stack/jinja-filters-v030-docs.log`。

### MiniJinja 环境缓存与延迟 Provider 优先级

- 实现与验收提交 `69979e43e420b2a21ff80b712fc6ce087f6a2f5b` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `f9019fcf4d7d43ab7318dfb1ef80003462f1cbf9`。公开 `view::MiniJinja` 引擎按应用视图查找器、扩展名、输出格式及配置版本复用生产环境，调试模式每次重新加载。会话和旧输入随单次渲染上下文传递。显式文件入口沿用调用方绑定的源文件，通过逻辑名称查找的模板及其引用使用已编译模板缓存。 [固定上游引擎](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/view/jinja.rs)
- OpenRust 延迟 Provider 的视图注册沿用应用覆盖套件的顺序。套件可新增命名空间、共享数据和扩展名。应用已声明的值、命名空间和引擎优先，MiniJinja 环境回调按套件在先、应用在后执行。注册引擎、命名空间或环境回调后，后续渲染重新建立受影响的环境。

- WSL2 Linux x86_64 使用 Rust 1.95.0。经构建守卫运行 `cargo test --locked --offline --no-default-features --features minijinja --no-fail-fast -p openrust-framework --test package_assets --test view_render_html --test view_finder`，18 项通过。同一组测试关闭 MiniJinja 并加入 `-p openrust --test deferred_lifecycle`，33 项通过。HTTP 实测不同应用共用显式引擎、生产缓存、调试热读、会话和旧输入隔离，以及环境预热后延迟 Provider 的覆盖和新增行为。延迟生命周期套件同时覆盖真实 HTTP、Artisan 和启动失败。三语文档构建及双前缀 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/jinja-cache-enabled-final.log`、同目录的 `jinja-cache-disabled-final.log` 及 `target/tmp/rel-v01-wsl/lr02-route-stack/jinja-cache-v030-docs.log`。

### MiniJinja 处理器链接

固定版的 `route()` 在模板中按 `route:list` 显示的 Rust 处理器路径后缀查找路由，支持位置参数、具名参数、额外查询字段及映射的 `id` 或指定字段。本地复用 `RouteTable::destination`、现有应用与 HTTP 作用域、视图查找和文件读取。后缀按 `::` 分段匹配，歧义和未命中提供更完整的处理器路径提示。Jinja 的包含和继承按现有视图名称在已配置目录解析同扩展名模板。旧版 `6d1a81924` 的 `view.rs` 已使用 MiniJinja，当前沿用重建后的视图工厂与目录边界。[固定路由助手](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/view/jinja/routes.rs) · [MiniJinja 2.24.0](https://docs.rs/crate/minijinja/2.24.0)

本批以应用和框架的显式 `minijinja` feature 接入普通 `.html`，保留既有应用的默认文件渲染及 Blade 优先级。固定基线默认启用的装配、公开引擎与环境配置、生产环境缓存、其他模板助手与平台组合仍待核对。

以 `96c60c217` 及本批文件在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test handler_urls -j 1`，默认与 `--features minijinja` 各 4 项通过。真实 TCP 核对模板按处理器链接往返、位置和具名参数、映射字段、查询编码与 HTML 转义，以及歧义、缺字段和缺处理器的失败路径。两种配置均验证 Blade 优先级，默认配置验证普通 HTML 原文与 Artisan 消费者。格式、三语内容与站点构建通过，两种部署路径的 6 项浏览器检查通过。记录位于 `target/tmp/rel-v01-wsl/lr02-route-stack/` 的 `minijinja-enabled.log`、`minijinja-disabled-retry.log` 和 `minijinja-docs-*.log`。

### 路由文件归属与 JSON 协商

对照固定 [`routing::table::Group`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L31)、[`Routing` 路由文件装配](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/files.rs#L15) 和 [`Request::expects_json`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/request.rs#L10)。`routing::Routing`、`routing::Group`、`routing::table::Group` 和 `routing::table::CurrentRoute` 对应上游公开路径。应用路由文件的组归属经路由登记传给当前匹配。`expects_json` 对 API 文件的匹配返回真，AJAX 回退读取 `X-Inertia`，在无可接受媒体类型或首选通配符时生效。`q=0` 仍从可接受列表排除，若排除后列表为空则使用上游 AJAX 回退。OpenRust 的 `is_api_request` 继续提供按应用配置前缀和 API 中间件识别的接口。

基于 `0ab496d32` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test api_prefix_boundary --test request_input`，49 项通过。真实 TCP 覆盖 API 文件的自定义和空前缀、嵌套路由组、Web 文件、手动加 API 中间件的无组路由、未匹配请求的既有异常配置、`X-Inertia`、`X-PJAX` 和零权重 Accept。工作区格式、三语内容及站点构建、`/` 和 `/docs/` 的桌面与移动端验收均通过。

固定 `8efbac6ac` 在相同平台执行 `cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test api_prefix_boundary --test inertia_validation --test auth_page_discovery`，10 项通过，覆盖实际 TCP API 边界、认证页面发现与应用隔离、Inertia 错误包和会话回传。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/negotiation-*.log`。macOS 本机及 REL-V01 继续验收。

### HTTP 请求作用域元数据

请求作用域按已有 `Metadata` 截取有效 URI、主机、广播 Socket、基础路径、客户端地址和请求属性。正常内核入口、来源校验失败时的异常入口，以及路由后刷新均从请求采集相同字段。

基于 `eb251dc34` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test request_facade --test middleware_lifecycle --test urls`，23 项通过。覆盖可信代理、直连 TCP、早期 400 异常中的请求门面、跨应用隔离和取消清理，以及中间件流式终止、签名和重定向。工作区格式和差异检查通过。`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 复验消除了请求作用域的 `too_many_arguments`，仍报告框架库另外 10 项诊断。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/request-context-*.log`。

## 按处理器生成 URL

固定 [URL 生成文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/urls.md)及 [`url::route`、`RouteParam` 与 `RouteParams`](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/url.rs)。`route!`、`url::route`、`route_to` 通过活动方法地址按处理器身份查找，允许同域同路径有多个方法，遇到不同目标返回歧义错误。实现域名标签、具名查询、位置参数、显式空值、模型路由键、占位符指定字段和分段编码。旧按名链接保留应用的参数默认值与既有行为。两类链接共用已有 URL 服务和可信 HTTP 来源。生成器仍遵守项目显式 APP_URL 优先设置。跨段通配符、按处理器签名和重定向入口继续核对。既有单段动态路由对编码斜杠返回 404，单独保留在路径匹配对账。

以 `d73911e41` 为父快照。新公开消费者使用真实 TCP 获取域名和模型字段链接，再用对应 Host 访问生成链接。实际 Artisan `url:handler-probe` 使用非默认应用端口。借用参数、同地址多方法、未知处理器、歧义、可选段留空、额外位置参数及非法域名均有用例。额外旧 URL 套件首次四项 HTTP 返回 500，父提交隔离快照复现。夹具补齐应用语言、符合长度的 Web 加密键和内存会话后七项通过，保留旧签名输出与安全断言。最终共十四项通过。范围格式、定向 Clippy、三语内容、站点和浏览器检查通过，并清理站点产物。日志为 `target/tmp/lr02-handler-urls/{baseline-urls,tests-v3,clippy-v3,docs}.log`。

## 按处理器生成签名链接

对照固定 [签名链接实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/signed.rs)。`url::signed_route`、`temporary_signed_route` 和 `temporary_signed_route_to` 使用处理器身份生成绝对链接。时间参数接收原生 `SystemTime` 和 `Duration`，相对时长从已有应用时钟计算。复用原签名键、HMAC 和请求验证；新入口按具名查询传入顺序签名，旧入口保持既有排序、绝对及相对选项。保留 `expires`、`signature` 参数限制。

以 `9a7737f25` 为父快照。真实 TCP 验证永久与临时链接访问成功，修改查询或更换实际 Host 后 403，推进应用时钟后临时链接 403，永久链接仍可用。直接传入绝对时刻与相同应用时钟的 60 秒时长结果一致。既有 URL 七项及新消费者一项全部通过，覆盖 Artisan 命令、旧签名、上一个密钥、重定向和 Storage 签名回归。定向 Clippy、三语内容、站点和浏览器检查通过。原始证据为 `target/tmp/lr02-handler-signatures/{final-tests,final-clippy,docs}.log`，隔离站点生成目录已清理。

## 注册路由级重定向

以 OpenRust `b2101d8aaecb8d570c8f2f2f243f3994df834b9f` 为父快照，核对固定 Laravel Rust `7837d40d8` 的 `Router::redirect`、`Router::permanent_redirect`、目标模板解析与路由测试。`Router::redirect(from, to)` 默认 302，`permanent_redirect` 返回 301。Router 原三参数入口迁至 `redirect_with_status`。PHP 风格 `Route` Facade 的显式状态签名接入同一注册逻辑。本地 Router 延续 `Result<&mut Route, RoutingError>` 和现有注册方法集合。

模板在加入路由表前编译和核对，可引用路由组域名、前缀及路径参数。目标支持完整可选段、带文字的可选参数、字面花括号、绝对地址和查询及片段中的参数。动态协议或主机、未知参数、可选参数标记及段顺序不合法时返回 `InvalidRedirectTarget`。固定源码提供解析依据，编码及 HTTP 响应沿用现有路由组件。

WSL2 Linux x86_64 和 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test wildcard_routes --test urls --test optional_route_conflicts`，14 项通过。实际 Artisan 生成路由清单与缓存，重启读取缓存后通过 TCP 核对 301、302、303 和 Location。错误模板测试核对注册错误及路由表状态。旧优先级夹具改用独立字面路径，重复注册继续由独立冲突套件覆盖。三语示例编译、站点构建、6 项浏览器检查及格式检查通过。证据在 `target/tmp/rel-v01-wsl/lr02-redirect-routes/`。macOS 本机和 REL-V01 待平台验收。

## 按处理器重定向

对照固定 [响应文档的路由重定向和闪存](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/responses.md#redirecting-to-routes)。增加 Prelude 的 `redirect!` 和 `http::Redirect::route`，复用按处理器生成 URL，并用现有 `RedirectResponse` 与请求响应转换生成状态、Location、响应头和闪存。查询用锁中已存在的 `serde_urlencoded`，增加直接依赖边。状态沿用现有 `StatusCode` 和重定向状态校验。保持旧 Facade／`RedirectResponse` 的立即构造入口。新类型的其他非路由入口与通用响应契约后续核对。

以 `9885732e6` 为父快照。真实 TCP 验证 303 的 Location 带查询与片段、自定义响应头、加密会话 Cookie 往返与闪存仅供下一请求读取、301 入口、无处理器时走默认错误响应 500。既有 URL 七项、专项一项、根应用 Prelude 与路由四项共十三项通过。三语内容、站点、浏览器、定向 Clippy 和范围格式通过。首次快照缺少新增依赖边的锁文件，补入实际锁文件后复验。日志为 `target/tmp/lr02-handler-redirects/{tests,tests-v2,application,clippy,docs}.log`，隔离站点生成目录已清理。

## 跨段通配符

对照固定[路由参数文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/routing.md#route-parameters)、[模板解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/pattern.rs)与[HTTP 回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/routing.rs)。`{*path}` 可捕获末尾非空多段路径，沿用现有参数与约束系统，拒绝可选、非末尾和内联字段形式。普通匹配路由优先，再试通配符，后备在最后。现有普通动态和字面定义的相对顺序保持。固定上游的完整逐段特异性、原始路径边界及普通参数中的编码斜杠另行裁决。

按名和按处理器链接共用逐段编码，保留路径分隔、点路径编码。通配符重定向在路径保留斜杠，查询按单值编码。展开相对目标时固定站内路径方向，沿用原 Location 校验。首次组合复验发现相对链接解析会归一化已编码的点段，通配符改用 HTTP URI 提取原始路径后通过。

以 `4c559ee40` 为父快照。实际 Artisan 路由列表与缓存、重启装载缓存及真实 TCP 成功。验证非法模板、普通路由优先、缺失段 404、按名相对和按处理器绝对 URL 回访、重定向路径和查询。专项两项及路由、旧 URL、签名／重定向消费者共十二项通过。定向 Clippy、范围格式、三语站点和浏览器通过。证据位于 `target/tmp/lr02-wildcard-routes/{tests,tests-v2,clippy-v2,docs-v2}.log`。隔离站点生成目录已清理。

## 路由参数与服务抽取组合

固定 [处理器抽取顺序](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/handler.rs) 支持把请求部件抽取器与容器依赖同用。把 `Params<T>` 合入现有处理器参数适配，按声明参数顺序解析 `Params<T>`、`Inject<T>`、`Section<T>`。只根据实际参数类型取得容器或参数快照，单独 Params 保留无应用容器的直接 Router 入口。请求正文末位抽取器与自定义抽取器契约继续核对。

以 `2b14d325f` 为父快照。真实 TCP 调用三参数异步处理器，收到当前应用配置仓库、路由数值和类型化配置段，非法数值仍返回 404。直接无应用容器的 Router、已验签名／重定向／通配符、应用服务发现和 Artisan 列表／缓存回归合计九项通过。首次新增测试用了框架未直接依赖的 BodyExt，改用现有 Axum 正文读取辅助函数后复验。定向 Clippy、范围格式、三语站点和浏览器通过，清理隔离站点生成目录。证据位于 `target/tmp/lr02-extractor-composition/{final-tests-v2,final-clippy-v2,docs}.log`。

## 按需路由模型

对照固定 Laravel Rust v0.1.3 的 `crates/http/src/routing/model.rs`、`Request::model` 和 Models「Route model binding」。手动 `RouteModel` 声明参数名和键类型，模型可由 `Bound<T>` 抽取或由 `Request::model` 按名称获取。每次路由匹配共享请求参数和绑定字段元数据，只在查找时建立定位信息和缓存。复用已绑定对象，同一参数与类型并发查询只执行一次。无效键和记录缺失返回 404，未声明参数和查询错误分别沿用配置错误及异常渲染。显式删除作用域和父参数裁剪按路由设置传给模型回调。

真实 TCP 覆盖标准键、默认规则拒绝未实现的自定义字段、手动自定义键、作用域内外、显式绑定复用、同请求并发查找与跨请求隔离。13 项路由、查询和验证回归通过。独占 MySQL 8.4.13 和 SQLite 各复验原有绑定，容器已回收。测试应用和隔离骨架的 Artisan 路由列表、范围格式、目标 Clippy（既有基线例外）、三语构建、6 个锚点和 12 项浏览器检查通过。三语路由和验证示例直接提取并逐语编译运行，3 项消费者通过。

成功和缺记录结果缓存至本次路由匹配，查询错误保持原始 `HttpError` 并允许下一次查找重试。固定上游由 `#[model]` 实现的自动关系查询和直接模型参数仍待 LR-03 模型契约。已有 Eloquent、软删除、关联和 `missing` 回调继续使用原有显式绑定入口。证据保存在 `target/tmp/lr02-bound-route-model/`。

### 声明式模型直接提取

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `#[model]`、`RouteModel`、参数提取及 Models 指引。声明式模型按类型的 snake_case 参数名提取，支持默认主键、`route_key` 和单条路由字段覆盖。`Bound<T>`、直接模型参数和 `Request::model` 共用按需查找。自定义路由键沿用上游的反序列化要求，已迁移仓内 ULID 包装类型。

WSL2／Rust 1.95.0 的 SQLite 路由套件通过 3 项。声明式直取的实际 HTTP 回归另在 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 1 项，覆盖主键、别名列、缺记录、非法键和未声明字段。三语站点构建及两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-declared-route-model/`。

根应用与框架的 600 个测试目标通过 `cargo check --locked --offline --keep-going -p openrust -p openrust-framework --tests`。改动范围格式与 Git 差异检查通过。macOS 本机与最终交付组合待平台验收。

### 声明式模型嵌套路由绑定

按固定版本 `src/model/route.rs`、`macros/model/src/relation.rs`、`crates/http/src/routing/model.rs` 和 `tests/routing.rs` 的作用域规则，用现有关系查询加载子模型。优先按父模型上的子参数复数关系名匹配，随后按子模型上的同名反向关系匹配，再查找父侧或子侧唯一的关系。同侧多条候选中，唯一未筛选关系可作为唯一候选。选行关系不参与推导。不存在可识别的关系时按子模型自己查询，存在歧义则返回配置错误。自定义字段默认启用作用域，主键可由路由或组显式启用。祖先链在最近独立绑定的参数截断。嵌套递归复用同一请求的模型缓存及显式绑定结果。

基于 `e15238965` 叠加本批源码，在 WSL2／Rust 1.95.0 运行 `cargo test --locked --offline -p openrust-framework --test implicit_route_model`。SQLite 通过 4 项，MySQL 8.4.13 和 PostgreSQL 18.7 分别通过 2 项声明式绑定测试。实际 HTTP 覆盖主键和自定义键的作用域、跨父记录 404、独立祖先、带筛选的反向关系及自定义所属键、多对多、无关系回退和歧义错误。分别在三库用查询日志确认同一请求只查询每个模型一次。三语站点构建通过，根路径与 `/docs/` 下合计 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-scoped-route-model/`。macOS 本机与最终平台组合仍待验收。

根应用和框架的测试目标在首轮快照通过 `cargo check --locked --offline --keep-going -p openrust -p openrust-framework --tests`。调整歧义错误文案和内部常量后，重新通过三库消费者及定向 Clippy。Clippy 严格运行在既有代码中报告六类 lint，定向复验仅豁免这六类，详情见 `clippy.log`、`clippy-baseline.log` 和 `clippy-final.log`。WSL2 全工作区格式检查通过。

### 声明式模型生成 URL

对照固定版本 `docs/models.md` 的路由键示例、`macros/model/src/model.rs` 的 `RouteParam` 及 `crates/http/src/routing/table.rs` 的占位符转换。以处理器生成链接时，声明式模型值和引用都按目标占位符选择键。显式字段和绑定共用同一套 Rust 字段名与 SQL 列别名映射，冲突时优先 Rust 字段名。未知字段或不满足绑定约束的类型返回可定位字段的 `UrlError::ModelRouteField`。旧按路由名的 URL 入口继续使用现有属性读取。

迁移影响。新增的隐藏变体 `UrlValue::OwnedModel` 持有模型，直到路由确认目标字段。仓内的穷尽匹配已更新。外部代码若穷尽匹配 `UrlValue`，需要处理这个变体。手动 `UrlRoutable` 继续通过原有方法生成路由参数。固定上游对任意 `&T` 转发 `RouteParam` 提供 blanket impl，当前保留 `&M: RouteParam where M: UrlRoutable` 以兼容已有手动模型，该引用泛型差异仍需单独核对。

以 `9ed98684b` 叠加本批源码。WSL2／Rust 1.95.0 中，实际 HTTP 验证默认键、主键覆盖、Rust 字段名和数据库列别名、编码斜杠、拥有值和引用、签名链接回访及重定向。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的声明式路由回归通过，未知及不可用字段触发预期错误。处理器 URL 的真实 TCP 和 Artisan 验证通过。三语站点构建及两种挂载路径下的 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-model-urls/`。macOS 本机与最终平台组合仍待验收。

三语路由示例从 Markdown 提取后逐份以 Rust 1.95.0 编译通过。旧式 Eloquent 路由绑定及缓存命令另在 SQLite 和 MySQL 回归通过。首轮全量编译发现枚举主键模型需要保留声明和使用数据库的能力。修正后，模型照常编译，不支持的默认键在生成 URL 时返回字段错误。最终快照通过 `cargo check --locked --offline --keep-going -p openrust -p openrust-framework --tests` 和三库消费者复验。全工作区格式检查通过，定向 Clippy 沿用前一批的六类既有诊断例外。

### 资源级模型绑定作用域

对照固定 Laravel Rust `crates/http/src/routing/resource.rs` 的 `ResourceRoutes::scope_bindings` 和 `without_scoped_bindings`。OpenRust 的显式 `Router` 控制器与 `Route` 门面链式入口共用资源登记。资源的最后一次作用域设置应用到各个动作并覆盖所在组，单个动作的 `configure` 可以再覆盖。既有 `scoped` 继续设置字段并开启作用域，随后调用 `without_scoped_bindings` 仍使用设置的键。旧版 `origin/v0.x` 的 `vendor/openrust/framework/src/routing/resource.rs` 只提供资源动作筛选。固定上游的 `resource!` 模块动作发现及 `Resource`／`ResourceRoutes` 的其余公开入口继续核对。

以 `9c1a1bda6` 叠加本批改动，在 WSL2／Rust 1.95.0 运行框架的 `controller_resource_middleware`、`controller_resource_registration`、`eloquent_route_binding` 和 `implicit_route_model`。SQLite 实际验证声明式主键的归属检查、跨父记录 404、显式反向覆盖路由组，以及关闭作用域后查看和编辑仍依 `slug` 查找。MySQL 8.4.13 通过声明式消费者和 Eloquent 的同一组 TCP 请求。SQLite 与 MySQL 的 Eloquent 夹具先执行 Artisan `route:cache`，再启动新的 HTTP 应用。PostgreSQL 18.7 通过声明式消费者。另由控制器回归验证 Artisan 路由清单。三语站点构建、六项浏览器检查及三份提取示例的 Rust 编译通过。日志位于 `target/tmp/rel-v01-wsl/lr02-resource-scope/`。macOS 本机与最终平台组合待验收。

全工作区格式检查通过，定向 Clippy 沿用前一批的六类既有诊断例外。

### 资源处理器注册

对照固定 Laravel Rust 的 `docs/routing.md#resource-routes`、`macros/http/src/resource.rs` 与 `crates/http/src/routing/resource.rs`。新增 `resource!` 的模块动作发现及显式动作列表。直接 `Resource` 与控制器描述共用 `Router::resource` 及路径装配。显式列表保留顺序，同一动作的后一次设置生效。资源支持改名、参数别名、单例、浅层嵌套、排除动作、按动作配置中间件、页面头部和模型作用域。直接处理器保留路由身份，可按处理器生成 URL。资源配置在作用域结束时注册，应用启动会报告配置错误，也可通过 `register()` 立即取得错误。

原控制器描述及其 `Result` 调用沿用原有入口。显式 turbofish 现在填写资源描述类型，例如 `resource::<ResourceController<MyController>>`，普通推导调用无需迁移。原版 `origin/v0.x` 的资源动作表模型只覆盖五种动作，当前沿用本仓支持七种动作的路径装配。资源中间件沿用 `MiddlewareEntry`，固定上游 `IntoMiddleware` 的元组、Tower 层与限制组合继续随 HTTP 中间件契约核对。

以 `7becafe9c` 叠加本批源码。WSL2／Rust 1.95.0 的 `controller_resource_registration`、`controller_resource_middleware`、`implicit_route_model` 与 `eloquent_route_binding` 回归通过。HTTP 覆盖动作发现、显式顺序、浅层路径、单例、参数别名、按动作中间件、处理器 URL 和非法配置。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证资源内的声明式模型绑定、父子拒绝和作用域覆盖。Artisan 实际验证路由清单，旧式 SQLite 和 MySQL Eloquent 保留路由缓存回归。三语站点构建、六项浏览器检查、三份提取示例编译及三个宏负例通过。日志位于 `target/tmp/rel-v01-wsl/lr02-handler-resources/`。macOS 本机和最终平台组合待验收。

根应用与框架的 597 个测试目标通过编译检查。全工作区格式检查通过，定向 Clippy 沿用六类已有诊断例外。

### 资源与路由的中间件组合

对照固定 Laravel Rust `crates/http/src/http/middleware/pipeline.rs` 的 `IntoMiddleware` 与 `crates/http/src/routing/resource.rs` 的 `middleware`、`middleware_for`。在资源动作、单条路由、路由组和门面登记中接受单项、最多六项的元组及 `MiddlewareGroup`。组合按声明顺序展开并进入现有路由栈，按类型排除和正文限制沿用已登记的类型。已有可转换为 `MiddlewareEntry` 的单项继续可用。Tower `layer` 的传输层适配仍待补齐。

以 `5314798fc` 叠加本批源码，在 WSL2／Rust 1.95.0 运行 `request_route_limits`、`controller_resource_registration`、`controller_resource_middleware`、`middleware_functions`，共 14 项通过。实际 HTTP 验证组合顺序、组的插入和移除操作、更新动作覆盖正文限额、413 抢先于中间件，以及按类型排除继承的路由中间件。三语站点构建、六项浏览器访问和三份提取示例编译通过。日志位于 `target/tmp/rel-v01-wsl/lr02-middleware-composition/`。

根应用与框架的 597 个测试目标通过编译检查。全工作区格式检查通过，定向 Clippy 沿用六类已有诊断例外。

### Tower 路由中间件

对照固定 Laravel Rust `crates/http/src/http/middleware/pipeline.rs` 的 `Layer`、`layer` 和 Tower 0.5.3 的 `Layer`、`Service` 契约。加入公开的 `http::layer`，复用锁定的 Tower 版本及 Axum `Route`，可用于路由、路由组、处理器资源和已有 `IntoMiddleware` 组合。层可修改原生请求、提前返回响应或包装下游响应。单次下游调用继续在原 OpenRust 请求任务中运行，保留已有绑定、会话和异常处理。按层类型或包装类型排除。已解析的 multipart 数据继续交给下游，普通正文可由层改写。传输层提前打开延迟文件并执行既有文件响应准备逻辑。全局入口及专用文件、流式层组合仍需独立验证。

基于 `5f05b4683` 叠加本批源码，在 WSL2／Rust 1.95.0 运行 `controller_resource_registration`、`implicit_route_model`、`request_route_limits`，17 项通过。HTTP 验证请求和响应头、正文替换、层短路返回 403、按两种类型排除、双层请求中的会话续用及响应 Cookie。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 的声明式模型消费者通过，含 Tower 层资源中的父子键作用域与跨父记录拒绝。三语站点构建、六项浏览器访问及三个提取示例编译通过。日志位于 `target/tmp/rel-v01-wsl/lr02-tower-layer/`。

根应用与框架的 597 个测试目标通过编译检查。全工作区格式检查通过，定向 Clippy 沿用六类已有诊断例外。隔离 Linux 构建盘在持有 Cargo 锁后删除了四个已被替代的编译文件，空闲空间由 599 MiB 恢复到约 1.7 GiB。

### Tower 全局注册与响应兼容

核对固定 Laravel Rust `MiddlewareConfig::{append, prepend}`、应用装配的 `global.apply_to_router` 与内核的健康探测分流。`with_middleware` 的全局注册接收 `IntoMiddleware`，包括 Tower 层、原生实例、元组和组。OpenRust 已有的命名别名与组在 HTTP 启动时展开，未知名称导致启动错误。默认中间件位于前置和追加项之间，应用的正文限额和超时从已装配的栈读取。健康探测保留独立入口。

Tower 层收到已经准备的文件和字节范围响应。延迟文件打开失败时，保留原有的非文件响应头，并交由应用的异常处理。流式正文继续逐块发送，断连时在原请求作用域释放。配置级全局、Web 和 API 联动的 `remove`／`replace`，以及可重复调用内层的 Tower 服务语义仍待核对。

基于 `d28886914` 叠加本批源码，在 WSL2／Rust 1.95.0 通过 `request_route_limits`、`native_file_response`、`stream_response_scope`、`health_routing` 和 `middleware_lifecycle` 共 22 项。覆盖全局前置与追加顺序、404 和短路响应、未知别名启动错误、413、文件 Range／HEAD、发送后文件清理，以及真实 TCP 断连清理。优雅退出夹具修正了单线程 libtest 在同一行输出用例名和监听地址时的地址读取，复验通过。全工作区格式、三语示例编译、站点构建及六项浏览器访问通过。日志位于 `target/tmp/rel-v01-wsl/lr02-global-tower/`。

五组定向 Clippy 通过并沿用六类已有诊断例外。根应用与框架启用 `inertia,sanctum,fortify` 时，600 个测试目标通过锁定依赖的编译检查。为隔离 Linux 编译盘腾出空间，持 Cargo 锁回收了两个上一批测试二进制，共 424,214,360 字节。

### 应用和路由组中间件编辑

核对固定 Laravel Rust 的 `MiddlewareConfig::{remove, replace}` 和 `MiddlewareGroup::{remove, replace, contains, names}`，参见 `crates/http/src/http/middleware/pipeline.rs` 及其中的测试。应用配置入口向全局、Web、API 三个栈按配置调用顺序应用编辑。替换接收 `IntoMiddleware`，在第一个匹配位置插入整组替换项并移除其它同类型项。移除和查询均识别 Tower 层本身和 `Layer<L>`。命名别名按注册类型匹配，独立命名组经自身的注册配置调整。应用装配时补齐全局默认项后再应用编辑，随后计算限额和超时。

基于 `cc772b1e8` 叠加本批源码，WSL2／Rust 1.95.0 的 `request_route_limits` 与 `middleware_lifecycle` 共 13 项通过。覆盖默认字符串转换的实际变化、三个栈中同类型项的顺序与移除、Tower 两种类型写法和 `route:list --json -vv` 的展开结果。工作区格式、三语原例编译、站点构建及六项浏览器访问通过。日志位于 `target/tmp/rel-v01-wsl/lr02-middleware-edits/`。

启用 `inertia,sanctum` 后，框架 515 个测试目标通过锁定依赖的编译检查。该功能组合的运行验收随交付平台验证。

### Tower 下游重试与取消

固定 Laravel Rust 将 Tower 层直接装在 Axum 的路由或路由器上，每次调用都有自己的原生请求。OpenRust 的适配器现在可接收多次下游调用，每次采用层提供的传输请求并从进入层时的元数据恢复，保留当前应用作用域和外层已经打开的会话。单次调用的取消会释放当前下游 future，后续调用仍可继续。框架不缓冲或复制请求正文，是否重放及如何提供正文由层的策略决定。 [Tower 0.5.3 Policy](https://docs.rs/tower/0.5.3/tower/retry/trait.Policy.html)

同层下游仍依次运行。固定上游支持拥有各自请求的并发调用。OpenRust 的会话存储由请求独占，并发分支如何隔离请求作用域以及选择返回给外层的会话状态仍需核对。

基于 `fa4ad32ba` 叠加本批源码，WSL2／Rust 1.95.0 的 `request_route_limits` 和 `stream_response_scope` 共 13 项通过。Tower 原生 `RetryLayer` 实测全局和 Web 路由从 503 到 200，覆盖新正文、查询和路由参数、会话及响应 Cookie。全局重试按重放请求重新进入会话中间件，路由重试续用外层会话。另验证取消挂起调用后继续执行和真实 TCP 断连清理。全工作区格式、三语文档站构建和六项浏览器访问通过。日志位于 `target/tmp/rel-v01-wsl/lr02-tower-retry/`。

### 未启动会话的路由下游并行 {#tower-parallel-route-calls}

以 `68a5e3e74` 为开发基线。固定 Laravel Rust 将 Tower 层直接应用到 Axum，每次调用持有独立请求。OpenRust 已匹配、尚未启动会话的路由现在并行执行下游调用。分支各自持有请求属性、认证句柄、校验脱敏状态、排队 Cookie 与页面 Head。外层取回选中响应对应的分支状态。顺序重试继承已交付尝试的请求属性与 Cookie。 [固定 Laravel Rust 中间件流水线](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/pipeline.rs)

Windows x64、Rust 1.99.0。回归用两个实际路由调用到达同一屏障，修复前超时。修复后，两条分支核对各自的 URL、属性、Cookie 和 Head。快分支保留原路由标题，并把自己的属性、Cookie 和 Head 带回外层，慢分支被释放。守卫内执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test request_route_limits --test stream_response_scope --test head_rendering --test cookies`，26 项通过，含全局／Web 顺序重试及 TCP 断连。全局层和已启动会话路由的并行状态选择仍待实现。

### 已启动会话的路由下游并行 {#tower-parallel-route-sessions}

以 `7ef1c8046` 为开发基线。已匹配路由的 Tower 分支各有会话属性、会话缓存和令牌。持久化写入、删除和清理其他登录状态先随分支暂存。外层收到选中响应后，落实该分支的更改并保留原会话租约。在响应扩展中核对来源，确保只有本次 Tower 层调用产生的分支状态可被接收。 [固定 Laravel Rust 中间件流水线](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/pipeline.rs)

Windows x64、Rust 1.99.0。真实 HTTP 用原 Cookie 启动两个分支，慢分支调用 `invalidate` 和 `save` 后被取消，快分支保存自己的值。下一请求回传原 Cookie，仍读到原登录标记和快分支的数据。守卫内运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test request_route_limits --test stream_response_scope --test session_http --test response_session_facades --test typed_session --test session_authentication`，默认 58 项通过。额外由隔离 MySQL 8.4.13 和 PostgreSQL 18.7 分别实测重放 Cookie、会话过期与清理。全局层在路由匹配前启动会话的并行路径继续跟踪。

### 全局 Tower 层的并行下游与会话锁 {#tower-parallel-global-sessions}

以 `fb2d1b9a6` 为开发基线。全局层在路由匹配前为每次下游调用建立独立的请求作用域。下游新开的持久会话先暂存写入、失效和回收操作，下游 Cookie 会话在对应分支中生成客户端载荷。启用会话阻塞时，同一入站请求内分支共用对应会话锁，选中响应写回后释放。请求取消时由锁的析构释放路径归还。 [固定 Laravel Rust 中间件流水线](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/pipeline.rs)

Windows x64、Rust 1.99.0。旧实现在两个全局下游请求的屏障处超时。修复后使用同一原 Cookie 验证会话选中写回、慢分支撤销隔离、整条请求取消以及后续请求再次取得同一锁。默认相关套件 69 项通过，正反例在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的隔离数据库各复跑一次。覆盖 `request_route_limits`、`stream_response_scope`、`session_http`、`response_session_facades`、`typed_session`、`session_authentication`、`cookies` 和 `head_rendering`。全仓及交付组合按统一验收顺序处理。

## 路由处理器诊断

以下为 v0.1.3 历史记录。独立诊断位置见[处理器的参数和返回类型诊断](#debug-handler-check-spans)。

对照固定 Laravel Rust v0.1.3 的「When a function can't handle requests」、`macros/http/src/debug_handler.rs` 和 `crates/http/src/routing/handler.rs`。新增 `routing::debug_handler`，用正常注册时的 `IntoRouteHandler` 在异步函数定义处检查签名，额外让编译器定位跨 `.await` 的非 Send 值。检查仅由不执行的函数项触发，路由处理器及类型标识保持原样。固定上游为 Axum 的前置参数、最后参数和输出分别生成检查，本实现使用实际注册约束给出整体签名诊断，覆盖项目已有的多种响应适配方式。前置参数的单独定位、通用 Axum 自定义提取器和拥有型请求仍有差异。

默认路由及验证回归 12 项通过，涵盖真实 TCP 的正反例。Sanctum 组合 11 项、三语文档提取的 HTTP 内核示例 3 项均通过。5 个独立失败编辑样例核对了参数顺序、未知参数、非法响应、跨 await 的非 Send 值与同步函数诊断，均按预期编译失败。宏 crate 严格 Clippy、框架目标 Clippy（沿用既有基线例外）、范围格式、三语锚点、12 项浏览器检查、实际 Artisan 路由清单、根进程 GET 和 HEAD `/up` 及 SIGINT 退出 0 均通过。证据位于 `target/tmp/lr02-debug-handler/`。

### 处理器的参数和返回类型诊断 {#debug-handler-check-spans}

以 `e0160a843` 为本地开发基线。固定 v0.3.0 分别诊断前置参数、末尾参数、输出和非 Send Future。OpenRust 保留完整的 `IntoRouteHandler` 注册检查，另外定位各参数与返回类型。参数诊断复用原生抽取和 FormRequest 适配，输出诊断使用对应路由适配。已有 `impl Trait` 返回由实际 Future 推断。 [固定版处理器说明](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/handlers.md#when-a-function-cant-handle-requests) · [固定版宏源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/macros/http/src/debug_handler.rs)

Windows x64、Rust 1.99.0。隔离消费者在原版仅收到函数名处的签名错误。修复后，编译器指出放错位置的 `Request`、未知末尾参数和有参或无参处理器的具体不支持返回类型。非 Send 仍指出跨 `.await` 的 `Rc`。同次编译接受嵌套的 `Result<impl Responsable, HttpError>`。临时消费者保留在 `target/tmp/artisan-db-sqlsrv/routing_debug_diagnostics.rs`。

构建守卫内运行 `cargo test --locked --offline -p openrust-framework --test routing_extractors --test axum_extractors --test form_request_unknown_fields --test typed_request_validation --test test_response_auth`，27 项全部执行并通过。实际 TCP 覆盖原生及 Axum 参数、`impl Responsable` 返回、表单与前后注入参数、Precognition、正文限制和会话。另运行 `cargo test --locked --offline -p openrust-framework --doc debug_handler`，两条编译失败用例通过。相同五个测试目标、框架库和宏库的严格 Clippy 通过，全仓格式及三语内容检查通过。

## 同一方法的逐段路由优先级

对照固定版 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Route parameters](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/routing.md#route-parameters)、`crates/http/src/routing/dispatch.rs` 及 `tests/routing.rs`。同一 HTTP 方法的候选先按域名范围，再按路径从首段比较。字面段优先于参数，带较长固定前缀的参数优先于普通参数，同一位置的参数优先于通配符。具有域名的匹配路由优先于无域名路由；多个域名组均能匹配时以先匹配的组为准。普通路由全部不匹配后，按相同规则选后备，因此带前缀的 API 后备优先于根后备。路径、域名同等优先级及相同 URI 覆盖继续沿用注册规则。

真实 TCP 在修改前复现 `/users/create` 被先注册的 `/users/{user}` 接走。默认组合 26 项通过，包括带缓存／无缓存、10,000 条路由的匹配矩阵、动态约束、前缀参数、后备、路由列表与 405。历史 PHP 路由用例中采用注册顺序的预期已切换到固定 Rust 规则；隔离补齐既有回归夹具的默认语言，保留错误分支验证。实际根二进制借助 Artisan 的 `route:list --json`、`route:cache` 和 `route:clear` 验证了两次启动；GET、HEAD、域名与路径优先级及 `/up` 通过，SIGINT 均退出 0，隔离缓存已清除。现有缓存格式 v1 与候选顺序保持，已验证反复生成字节一致。

旧的同形规则继续支持自定义匹配约束。方法间选择、普通参数的编码斜杠、原始路径边界及有冲突的上游模板处理继续单独核对。当前交叠域名组以首次匹配为准，固定实现按各组最优路径对应方法的注册位置裁决；同一域名分次注册且交叠域名夹在中间的组合留在跨域分发复验。未执行性能基准。证据位于 `target/tmp/lr02-routing-specificity/`。

Sanctum 组合 6 项、目标 Clippy（沿用已有三个基线例外）、范围格式、三语站点锚点和 12 项浏览器检查通过。隔离探针和站点产物已复原或移除。

## 跨方法路径选择、重叠域名和 HEAD

以下记录对应 v0.1.3 历史验收。当前按 HTTP 方法匹配路径的契约见 [v0.3.0 发布后差异账本](../laravel-rust-v030-delta.md#按-http-方法匹配路由)。

对照固定 `crates/http/src/routing/dispatch.rs` 与正常路径的 Axum 方法分发。先在各域名组选择最具体的路径，再匹配 HTTP 方法，因此显式路径的方法限制不会被更宽泛的参数路由或后备处理器覆盖。多个域名组均有处理器时，按是否指定域名及各组所选处理器的注册位置裁决。没有同类竞争的无域名字面路由沿用提前命中，缓存继续使用既有方法与首段索引。显式 HEAD 优先于自动补充的 GET HEAD。Router、Facade、配置闭包和资源注册共用同一自动补充行为。保留现有 Allow 顺序和缓存格式。默认后备方法集与固定 Rust 仍有差异，另批处理；保护日志的保守预扫描沿用原筛选。

macOS ARM64、Rust 1.95.0、锁定依赖。基线复现 `GET /contacts/create` 错误进入参数处理器并返回 200。修复后返回 405 和 `Allow: POST`，OPTIONS 返回 200 及同一方法集，带真实 CSRF Cookie 的 POST 命中固定路径。冷启动、Artisan `route:cache` 后的启动均实测，包含显式 HEAD、一般参数、后备、重叠域名和探活。两次 SIGINT 退出 0，`route:list --json` 和 `route:clear` 成功。默认路由和资源消费者 21 项通过，含 10,000 路由矩阵；Inertia 与 Sanctum 组合 8 项通过。实际 Artisan 三语示例 3 项、范围格式、定向 Clippy（沿用三类基线排除）、三语三个锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-route-resolution/`。

## 默认后备方法

固定 `Router::fallback` 显式登记常用方法并执行所在组的中间件。原先 POST 未知路径错误地得到只允许 GET／HEAD 的 405。Router 和 Facade 改用统一支持集合，固定上游的七个方法均进入后备，原生 QUERY 也沿用应用 `any` 集合。已有普通路径仍先判定 405／自动 OPTIONS，窄范围声明的自定义后备仍按自己的方法集处理。PHP Reference 文件保留原始结果，当前 PUT／POST／OPTIONS 等使用固定 Rust 的消费者断言。

macOS ARM64、Rust 1.95.0、锁定依赖。默认路由 6 项及 Inertia＋Sanctum 4 项通过。实际二进制冷启动和缓存启动实测：受保护的未知 POST 无令牌返回 419，带有效 Cookie 和 XSRF 令牌返回 404。显式排除 CSRF 的后备处理常用方法，含 POST、OPTIONS 及 QUERY；已知路径的方法错误仍为 405 并附 Allow。两次 SIGINT 退出 0，Artisan 路由清单和缓存生成／清除通过。Artisan 三语消费者 3 项和应用路由目录 4 项，范围格式、定向 Clippy（基线三类排除）、三语资源和 12 项文档浏览器检查通过。证据位于 `target/tmp/lr02-route-fallback/`。

## 编码斜杠与原始路径段

固定 Rust 使用匹配后的 Axum `RawPathParams`，旧 v0.x 也直接交给 Axum。当前 Router 支持注册期 PCRE 约束、域名与路由缓存，因此复用原匹配器和捕获索引，先保留原 URI 的路径段边界，再用一次解码的值填充参数。常见无转义路径保留借用，编码斜杠在匹配用文本中替换为等长标记，参数值仍从真实解码文本按原始跨度读取。PCRE 保留解码值求值，并核对捕获没有越过原路径结构。

基线错误把 `/documents/sales%2F2025` 交给 `/documents/sales/2025` 的固定路由。修复后进入单段参数，`%252F` 只解码一次，通配、约束及分组后备保留原路径边界。由处理器生成的 URL 回访得到同一参数。未变更静态文件路径规则。本地传输前置解码遇到无效 UTF-8 仍返回 400，固定 Axum 已捕获参数分支为 404。涉及编码斜杠与复杂 PCRE 跨参数约束的组合继续单列，不能从本批的普通参数和单约束用例推定通过。

macOS ARM64、Rust 1.95.0、锁定依赖。默认路由、URL 和通配回归 13 项通过，串行矩阵覆盖 10,000 路由。实际根二进制在冷启动和缓存启动时验证原始边界、双编码、真实 NUL 参数、字面路由拒绝、单项约束、通配、后备和链接回访，均 SIGINT 退出 0。Artisan 路由清单、缓存生成和清除以及三语示例 3 项通过。Inertia＋Sanctum、正文边界回归、范围格式、定向 Clippy（既有三类排除）、三个文档锚点和 12 项文档浏览器检查通过。证据在 `target/tmp/lr02-encoded-path/`。

## 自定义请求部件和正文抽取器

对照固定 Rust 的 [处理器文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/handlers.md#handler-arguments) 与 `crates/http/src/routing/handler.rs`。公开 `openrust::http::{FromRequestParts, FromRequest}` 接入既有 Router、Facade 与 `#[debug_handler]`。部件按签名顺序访问同一请求元数据，先写入的扩展可供后续部件和正文抽取器使用。正文只允许一个抽取器，放在末尾。继续使用当前 Request、大小限制、应用错误渲染与请求作用域；没有将请求重建为第二份 Axum 请求。已有 `Params`、`Inject`、`Valid`、`Json` 与借用的 `ValidRequest` 继续使用同一处理器管线。Precognition 自定义抽取通过 `VALIDATES` 显式开启，只解析／验证并返回状态，跳过动作。

固定版允许任意 Axum 抽取器作为参数，Axum 自己生成拒绝响应。本簇的原生 Trait 返回应用 `HttpError`，不等同于直接支持 `axum::extract` Trait。直接注册第三方参数、应用会话参数及请求 ID 仍按独立条目核对。两个正文参数与正文在前由真实编译拒绝。

macOS ARM64、Rust 1.95.0、锁定依赖。MySQL 8.4 夹具下默认组合 21 项通过，既有 Precognition Chromium 专项未启动，本批无前端行为改动。新 TCP 测试含依赖顺序、同一请求扩展、并发隔离、混合 Params／Json、错误 400、超限 413、预验证成功 204 和失败 400。实际根二进制与 Artisan 路由清单验证公开注册，Artisan 使用三语原文运行 3 项测试，SIGINT 退出 0。Inertia＋Sanctum 可选组合 12 项通过，既有外部夹具项跳过 1 项。范围格式、定向 Clippy（既有三类仓库基线排除）、三语锚点和 12 项文档浏览器检查通过。证据在 `target/tmp/lr02-route-extractors/`。

## 请求 ID 和日志关联

对照固定 Rust 的 [RequestId](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request_id.rs) 与 `src/foundation/kernel.rs`。HTTP 内核为请求创建一个标识。合格的 1 至 128 字节 ASCII 传入值保留，其余使用现有系统随机源生成 32 位十六进制值。相同标识由 `openrust::http::RequestId` 类型化参数和 `Request::id` 读取，并添加到最终响应；应用自己设置的响应头保持原值。日志使用现有请求作用域的 Context 记录 `request_id`，包括已有响应终止作用域。固定 Rust 使用 tracing span。本地原生日志从 Context 读取结构化字段。原始请求头不重写，分布式 TraceContext 保持独立。本批未改变独立子任务或自定义流生产者的日志作用域。

macOS ARM64、Rust 1.95.0、锁定依赖。请求、异常、探活和日志默认组合 23 项通过，最终请求 ID 测试补验响应终止日志。Inertia＋Sanctum 组合 6 项通过。实际根二进制验证 GET/HEAD 探活、404、合法 ID、并发无效 ID 替代、显式响应头和真实文件里的处理器／终止记录，SIGINT 退出 0。真实 Artisan 路由清单、三语原文测试 3 项、目标 Clippy（既有三类基线排除）、范围格式、三语锚点及 12 项浏览器检查通过。证据在 `target/tmp/lr02-request-id/`。

## 类型化会话参数

对照固定 Rust 的 [Session 定义](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/session/mod.rs) 和 [处理器文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/handlers.md#handler-arguments)。`openrust::session::Session` 及 prelude 提供类型化路由参数，静态管理入口使用 `openrust::support::facades::Session`。复用同一请求的 Store、Cookie 与驱动，无会话路由在动作前返回 500。已覆盖克隆共享、类型化读取、读不到目标类型时保留原值、旧输入、闪存、ID 与令牌轮换、清空保留令牌、作废及之前访问路径。

本地用请求身份约束句柄的生命周期，访问、序列化和存储错误返回原生 `Result`。删除旧会话由现有驱动异步执行，固定 Rust 以写入阶段调度删除。现有列表的替换、追加及删除留空按固定版处理；非连续索引改为关联对象时保留原值，固定 Rust 在这个边界重建对象。使用类型化中间件入口的专项留在路由／中间件契约，不能从处理器注册结果推定。

macOS ARM64、Rust 1.95.0、锁定依赖。默认组合 27 项通过，其中条件数据库用例用独占服务另跑。MySQL 8.4 与 Redis 8 组合 19 项通过，包含真实数据库会话、Redis 会话与锁，临时容器已回收。早期会话测试夹具缺默认语言导致 500，补英语后全部重跑。实际根二进制运行 Artisan 迁移与路由清单，在 SQLite 持久会话上验证回传 Cookie、闪存轮换、旧会话数据库记录删除、令牌和缺少会话的 500，SIGINT 退出 0。Artisan 三语示例 3 项、Inertia＋Sanctum 可选消费者 7 项、定向 Clippy（既有三类基线排除）、范围格式、三语锚点及 12 项文档浏览器检查通过。证据在 `target/tmp/lr02-typed-session/`。

## 第三方 Axum 抽取器适配

对照固定 Rust 的 [Handler 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/handler.rs) 和 Handler arguments。应用可在同一个原生处理器使用 `AxumParts<T>`、`AxumBody<T>`、`Params<T>` 与其他原生参数。部件适配器使用真实 Parts，正文适配器复用 `Request::to_http_request` 的有界缓存，并保留请求头与扩展。适配器保留第三方拒绝的状态、头部和正文，不经异常报告和渲染回调。普通准备响应异常及框架正文读取错误仍走原例外处理机制。

使用显式标记选择抽取管线，因为 `Json<T>`、`Params<T>` 等已有原生语义又实现 Axum Trait，两个自动注册入口会造成类型推导歧义。固定 Rust 直接接收第三方类型，且依赖 Axum 路由状态的 Path 不能直接复用本地参数，应用使用原生 `Params<T>`。正文适配器按有界缓存提供原始请求，流式原生请求仍使用框架原入口。这些是具体的兼容差异，不能将适配器通过记为全部直接入口完成。

macOS ARM64、Rust 1.95.0、锁定依赖。默认和异常回归 7 项通过，含第三方自定义部件／正文、同一 RequestId 扩展、原生参数混合、422、400、413 和普通异常回调。实际根应用的隔离清单将既有 Axum 版本用作正常依赖，实际二进制通过 POST、不同请求 ID、无效及超限正文、探活和 SIGINT 退出。首次缺正常依赖的失败复现后已补入三语步骤。Artisan 路由清单与三语原文 3 项、Inertia＋Sanctum 组合 6 项、范围格式、定向 Clippy（既有三类基线排除）、文档锚点及 12 项浏览器检查通过。32 GB 停线清理后只重跑未完成门禁。证据在 `target/tmp/lr02-axum-extractors/`。

## 仅继承外层属性的路由组

`router.group(|router| ...)` 在当前作用域执行注册，因此继承父组已有的域名、前缀和中间件，无需分配或压入空配置。本地闭包继续返回 `Result<(), RoutingError>` 传递注册错误。原先直接传入配置值的调用迁移为 `router.group_with(settings, register)`。链式配置和静态 `Route::group(settings, register)` 保持现有签名。默认路由文件、广播认证、Sanctum 和 Passport 都在原配置组中注册。历史测量用的独立原型按历史版本保存。 [固定 Router::group](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/router.rs#L365)

macOS ARM64、Rust 1.95.0、锁定依赖。框架默认回归 21 项通过，含 10,000 路由匹配矩阵、命名元数据、路由缓存和中间件排除。根应用 37 项、URL 策略 1 项、可选 Inertia＋Sanctum 10 项以及 MySQL 8.4 下的 Passport 授权码套件 53 项通过。Sanctum 专项 1 项和 Passport 外部浏览器专项 3 项保持跳过。旧 HTTP 夹具补充默认语言，并分别核对字面优先级、下层参数路由按方法替换、编码斜杠、API 默认异常格式和通用 HTML 状态页。实际根二进制在冷启动和缓存启动核对继承前缀内的 GET／HEAD、外部路径 404、探活以及 SIGINT 退出 0。Artisan 路由清单、缓存写入／清除、三语原文 3 项、根应用、框架和 Passport 的目标 Clippy（既有基线排除）、范围格式、三语锚点和 12 项浏览器检查通过。磁盘停线期间保留其他构建，恢复可用空间后复验未完成范围。证据在 `target/tmp/lr02-bare-group/`。

## 应用启动拒绝重复路由注册

在应用、包及公开资源路由装配结束后，检查普通路由的域名、明确登记的方法与归一化模板。内联绑定字段归同一注册路径。明确的 HEAD 与 GET 自动补充的 HEAD 可以共存，后备路由继续按相同域名和前缀替换。报告首个重复及两处定义位置，发生在路由缓存读取前。无应用装配的独立 Router 保持原有调度能力，可选参数展开的交集和参数形状冲突另行核对。 [固定 Laravel Rust 路由编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L540)

macOS ARM64、Rust 1.95.0、锁定依赖。基线实测同一路径重复 GET 时启动成功。修复后实际运行应用、Artisan 路由清单和缓存命令均以状态 1 拒绝重复，并保留原缓存文件的字节。不同方法、域名、显式 HEAD 和后备替换已验。既有方法测试改用合法的不相交方法集，并复验不同登记顺序与路由缓存。默认框架消费者 10 项通过，Artisan 三语示例 3 项通过，实际 HTTP 缓存启动和 SIGINT 退出 0。Inertia＋Sanctum 组合 13 项通过，既有外部夹具跳过 1 项。MySQL 8.4 的 Passport 授权码真实消费者另验 1 项。范围格式、定向 Clippy（既有基线排除）、三语锚点及 12 项站点浏览器检查通过。证据在 `target/tmp/lr02-route-conflicts/`。

## 尾部可选参数展开与方法选择

按照固定基线，将占满完整尾部段的可选参数展开成每个实际路径，在应用装配中检查同域、同方法的重叠。不同 HTTP 方法可登记在同一个展开路径；路径优先级和 `Allow` 按实际匹配路径确定。判定时使用保留分段边界的匹配路径，编码斜杠仍作一个参数内容。显式健康路由维持既定优先级，独立 Router 同方法重叠仍优先使用原来更具体的必选模板。中间可选段与自定义 PCRE 属于本框架的兼容扩展，仍按原模板解析。 [固定可选段解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/pattern.rs) [固定路由编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs)

macOS ARM64、Rust 1.95.0、锁定依赖。旧版复现可选路由遗漏重叠诊断，以及不同方法本应命中却返回 405。默认框架消费者 17 项通过，覆盖根路径、双尾段、域名、独立 Router、健康检查、编码斜杠、路由清单与 10,000 条路由的冷热匹配。实际二进制用已缓存路由处理 GET、隐式 HEAD 与 POST；重叠时启动、Artisan 路由列表及重建缓存以状态 1 拒绝，列出两处定义并保留已有缓存，正常运行 SIGINT 退出 0。Artisan 直接执行三语文档代码 3 项通过，三语文档锚点及 12 项浏览器检查通过。Inertia＋Sanctum 组合的消费回归通过，外部 MySQL 专项未提供夹具，PostgreSQL 专项显式跳过。定向 Clippy 使用与上一批相同的三个既有 lint 排除。证据在 `target/tmp/lr02-optional-route-conflicts/`。

## 同域模板的参数名称冲突

固定上游先按实际路径收集各 HTTP 方法，再将路径模板写入同域的匹配树。本框架在应用启动、读取路由缓存前拒绝静态文字和变量位置一致但参数名不同的普通路由，诊断包括两个模板和两个注册位置。尾部可选段按展开后的路径核对。相同名称的不同方法、不同域名、普通参数与跨段通配符可组合，显式 PCRE 约束与原生的中间可选段及参数后缀继续使用原有匹配行为。 [固定编译入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L542) [固定失败用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/http.rs#L558)

macOS ARM64、Rust 1.95.0、锁定依赖。父快照中确认同形不同名可以启动。最终真实 HTTP 复验同名方法、异域、约束与原生扩展。实际二进制和 Artisan 在同形冲突下以状态 1 退出，既有缓存文件字节不变。合法缓存启动的 GET、HEAD、POST 及 SIGINT 退出 0 通过。默认框架相关消费者 14 项通过，其中独立两个专项以最终夹具复验；根应用路由目录 4 项通过，Artisan 三语文档示例 3 项通过。目录测试由已不允许的重复 GET 夹具调整为同地址独立 GET、POST，保留处理器身份和公开消费断言。定向 Clippy 沿用已登记的三个既有 lint 排除，三语构建、章节锚点及 12 项浏览器检查通过。可选组合数据库专项不在本批实测范围。证据见 `target/tmp/lr02-route-shapes/`。

## 类型化函数中间件

对照固定 Rust v0.1.3 的 [middleware 宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/http/src/middleware.rs)和[实际消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/middleware_functions.rs)。应用通过 `#[middleware]` 定义异步函数，前置原生抽取项复用路由依赖解析，`&mut Request` 与 `Next<'_>` 沿用当前请求管线，尾部可克隆的配置由工厂函数接收。宏生成 PascalCase 类型供按类型排除。路由继续接受既有 Arc 中间件，并可直接注册工厂产出的实例。旧 v0.x 的 Axum/Tower 适配未引入第二条运行管线。固定 Rust 的所有权式 Request、直接第三方抽取签名及全局注册写法差异继续登记和核对。

macOS ARM64、Rust 1.95.0、锁定依赖。原基线编译拒绝属性及函数工厂入口。最终默认真实 HTTP 和回归 12 项通过，可选 Inertia／Sanctum 7 项通过。应用与路由中间件顺序、抽取失败、403、真实 TCP、类型排除、CORS 404 与 SIGINT 关停均有消费者证据。旧生命周期夹具因缺 `app.locale` 返回 500，补齐配置并按照当前异常响应核对 404 后 5 项通过。宏签名解析测试和严格宏 Clippy 通过，三语教程由实际 Artisan 编译运行 3 项，路由清单按既有约定将实例显示为 Closure，测试复验了该分类；站点构建、三个锚点和 12 项浏览器检查通过。根工作区格式检查通过。全工作区严格 Clippy 暴露七处既有诊断，本批定向检查暂排除三类既有 lint，后续独立修正并复验。证据在 `target/tmp/lr02-typed-middleware/`。

## 严格 Clippy 核心门禁

在 macOS ARM64、Rust 1.95.0 锁定依赖环境，修正认证解析、验证比较、容器注册回调的七处生产诊断（含私有应用装配的参数分组），以及响应断言、HTTP 观测夹具的四处诊断。保留公开签名、运行行为和错误传播。默认组合回归 116 项通过，覆盖认证、自定义异常、服务发现、HTTP 路由中间件、响应断言、验证比较和教程。实际二进制的 Artisan 路由清单返回六条，GET／HEAD 探活、JSON 404 及 SIGINT 退出 0 已验。根工作区格式检查及 `cargo clippy --offline --locked -p openrust-framework -p openrust-routing-macros --all-targets --keep-going -- -D warnings` 通过，无 lint 排除。全工作区检查还报告 `openrust-ai` 七处、`openrust-evm-wallet-vanity` 三处既有诊断，留给对应包复验。

定向验收曾触及 32 GB 停线并退出 75，首次发送收尾信号返回 EPERM。确认项目构建进程已退出后，守卫按项目规则重新获取 Cargo 锁，清理 39,891,173,376 字节的产物，随后复验通过。源码、日志和锁保留。证据见 `target/tmp/lr02-strict-gate/`。

## 无效 UTF-8 路径

固定 Rust 将无法解码为 UTF-8 的路径参数作为未匹配页面返回 HTTP 404。本地取消内核的强制 400，路由路径解码失败走既有 404 异常管线，保留全局中间件，且不进入路由参数绑定、路由中间件、静态文件查找或处理器。应用仍可在全局栈前置既有 `ValidatePathEncoding` 以显式保留 400。原生路由在方法选择前解码路径。固定路由器的跨方法选择和异常之外的请求边界继续按各自入口核对。查询字符串的解析规则沿用自身契约。 [上游路由装配](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L780) [上游真实消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/routing.rs#L368)

macOS ARM64、Rust 1.95.0、锁定依赖。实际旧二进制以三个坏路径复现默认 400。修正后默认框架 HTTP 与观测 38 项、根应用真实 HTTP 和 Artisan 16 项、Inertia／Sanctum 43 项通过。核对非 UTF-8 参数、未登记路径、HEAD 无正文、有效编码路径和原有显式 400。根测试原先同时登记重叠 GET，已按该夹具既有 POST 按 ID 与 GET 按 slug 的断言意图改为不重叠登记，原有路由编号和列表字段保留。实际二进制探活、GET／HEAD 无效路径 404、Artisan 路由清单和 SIGINT 退出 0 通过。范围严格 Clippy、根工作区格式、三语站点构建、三个文档锚点与 12 项浏览器检查通过。证据见 `target/tmp/lr02-invalid-utf8/`。

## 编码斜杠与独立参数约束

固定 Rust 以路由分段匹配，再从 RawPathParams 解码参数。OpenRust 的显式 PCRE 约束属于既有扩展。旧版在完整解码路径上验证正则时会误把另一参数内部的编码斜杠当作分隔符。现在保留完整匹配，必要时用现有路径结构和独立参数的 PCRE 表达式核验原始捕获范围。参数仍只解码一次。全路径锚点、环视和反向引用的编码分隔符组合见[后续回归](#contextual-route-encoded-path)。 [固定 Rust 路由解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs#L780)

macOS ARM64、Rust 1.95.0、锁定依赖。旧版通过实际 TCP 复现混合路由错误返回 404。修正后默认框架 8 项、根应用 16 项、Inertia／Sanctum 6 项通过。编译三语共用教程原文进入实际二进制，验证单次解码、两种编码、数字约束失败及未编码斜杠的 404，冷启动及路由缓存启动结果一致。Artisan 路由清单、缓存与清除、探活、SIGINT 退出 0、定向严格 Clippy、根格式检查及三语站点和 12 项浏览器检查均通过。证据见 `target/tmp/lr02-pcre-encoded/`。

## 编码斜杠与完整路径约束 {#contextual-route-encoded-path}

基线 `88af81b1e` 在真实 TCP 上将 `/mixed-repeat/sales%2Fcurrent/sales%2fcurrent` 返回 404。默认捕获遇到解码后的斜杠会提前结束，反向引用又依赖前一参数，因此独立求值无法恢复该匹配。编码斜杠需要重试时，完整 PCRE 表达式继续读取解码路径，每个参数在捕获结束处核对原始路径结构给出的字节范围，末尾再核对可选参数和全路径边界。使用现有 vendored PCRE2 的匹配回调，作用域结束后恢复普通匹配。锁定依赖未变更。 [固定路由参数实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/table.rs#L1045) [PCRE2 回调契约](https://pcre2project.github.io/pcre2/doc/pcre2callout/)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p pcre2 --lib`，25 项通过，包含回溯、错误范围拒绝和恢复普通匹配。框架执行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-framework --test routing_encoded_path --test routing_compiled_matrix --test routing_literal_patterns --test routing_params`，14 项通过。真实 TCP 在冷启动和 Artisan 缓存启动下验收两种编码大小写、Unicode、环视、反向引用、相邻与可选参数，以及不匹配的 404。首次路由矩阵经本机代理收到 502，为回环地址设置 `NO_PROXY=127.0.0.1,localhost` 后重跑通过。框架库、四个路由目标和 PCRE2 库严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/contextual-route-encoded-path-{baseline,ranges,verified}.log`。

## Rust 1.100 全工作区严格检查

在 macOS ARM64、Rust 1.100.0、Clippy 0.1.100 上，基于 `f9b199849` 的隔离源码核对 33 个工作区成员。四处框架诊断已修正，并处理全仓检查展开后发现的 AI、网关、钱包、签名和测试夹具诊断。网关只在内部协议辅助函数提前返回失败时装箱 HTTP 结果，路由层恢复原结果。两个公开测试替身枚举和两个 Tungstenite 握手夹具保留限定在各自声明上的带说明 lint 预期，以维持构造方式和依赖接口。

`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 通过。隔离源码中 33 个成员的格式检查通过。证据见 `target/tmp/clippy-1-100/workspace-strict-confirmed.log` 和 `fmt-snapshot.log`。构建曾触及磁盘停线，项目守卫持锁清理编译产物后恢复。

定向回归覆盖实际 Artisan 控制器生成、图像转换和 HTTP 响应、数据库验证规则、Redis 8 单实例限流、AI SDK 与网关 HTTP／Gemini／回退／Live，以及内容审核、Reverb、Webhook 签名和钱包匹配。图像夹具补齐语言配置。AI 工具调试测试按既有验收记录使用 8 MiB 测试线程栈，36 项通过。现有跨进程专用忽略项与独立 Redis 集群未复跑。证据见同目录 `regressions-final.log`。

## 处理器按值接收 Request

- 对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/http/src/{http/request.rs,routing/handler.rs}`。旧版 v0.x 通过 Axum 的 `RequestInfo` 提取部件。当前用现有原生 `FromRequest` 接入 `Router`、`Route` 和 `#[debug_handler]`，以 `Request` 作为唯一的末尾正文参数，前置的类型化路由参数及请求扩展由原有抽取链提供。
- 普通路由在有界缓存中读取正文并预加载 JSON、表单和 multipart，保留现有输入变换、原生参数与正文限制。显式流式路由交付原生单次流，沿用流式大小限制。响应管线继续持有原传输头、路由上下文及终止回调；处理器内可以修改自己的传输头。正文缓存复用共享字节，Web 会话通过归还槽将同一 Store 交回中间件正常保存。携带会话的按值请求作用域限于处理器，越过返回边界会报告错误。现有借用版请求入口和第三方适配器保持。
- 实际 TCP 通过同一请求的自定义部件、类型化路径、JSON、表单、正文和流式超限。覆盖解析失败、middleware 在处理器之后仍能检查请求、文件上传，以及 Web 会话写入、实际会话 Cookie 回传和控制器返回错误后的会话写回。直接第三方 Axum 抽取签名与依赖其私有路由参数的入口仍按独立项核对。
- macOS ARM64 / Rust 1.95.0 默认回归 20 项，可选 Inertia／Sanctum 及会话回归 38 项。最终提取器 3 项额外定向复验通过。实际 Artisan 提取、编译和运行三语文档 3 例，真实二进制 GET／HEAD /up、JSON 404 和 SIGINT 退出 0。根格式、Rust 1.100.0 全工作区严格 Clippy、三语站点、3 个目标锚点和 12 项浏览器检查通过。
- 初轮夹具用了不存在的响应头变更方法，且错误选取了第一个 Set-Cookie。改用公开 header 方法和具名应用会话 Cookie 后复验。实际 Artisan 初轮临时测试依赖根应用未引入的 http crate，改用框架的 MakesHttpRequests。单独运行二进制探针时曾漏传禁用附属 Runner 的变量，已用本批 HTTP 验收配置复验。中间失败均未计为通过。日志位于 `target/tmp/lr02-owned-request/`，临时教程及站点构建产物已回收，保留编译缓存。Linux 与 Windows 实机复验归发布阶段。

## 无效路径参数的跨方法分派

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`crates/http/src/routing/dispatch.rs` 的方法选择及 `table.rs` 的 `RawPathParams` 拒绝。路径解码失败时只使用原 URI 做无显式约束的模板和方法选择。已登记的方法返回 404，其他方法得到 405 和 `Allow`，自动 OPTIONS 返回 200 和相同方法集合。无法为 PCRE 提供合法解码值的路径按未匹配处理。全局 `ValidatePathEncoding` 先行拒绝时返回 400。
- macOS ARM64／Rust 1.95.0。父提交在真实 TCP 上将跨方法的匹配模板返回 404。修复后框架回归 51 项，根应用 HTTP 16 项，Inertia／Sanctum 组合 32 项通过。用隔离副本临时路由构建实际二进制，实测普通和缓存启动的 GET／HEAD 404、POST 405、OPTIONS 200、未登记路径 404、非法数字参数及 `%25FF` 单次解码。两轮探活通过且 SIGINT 退出 0。Artisan `route:list --json`、`route:cache` 及 `route:clear` 通过，临时路由和缓存已恢复。严格工作区 Clippy、格式、三语正文和 12 项浏览器检查通过。首次构建缺少路径约束访问器，补齐后磁盘守卫触线，清理 26,085,916,672 字节后完整复验。证据见 `target/tmp/lr02-invalid-path-methods/`。

## 原生路径 URL 与单段编码

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`docs/urls.md`、`crates/http/src/routing/url.rs`、`crates/core/src/http/url.rs` 和 `tests/context.rs`。新增 `url::to` 和 `url::encode_segment`。前者由当前请求 origin 或无请求时的应用配置连接路径，保留原始查询文本和完整引用。后者复用已有处理器 URL 的编码，保留点号段和编码分隔符。应用创建和启动是既定的两个阶段，作用域示例在启动后解析 URL 服务。
- macOS ARM64／Rust 1.95.0。父提交实际消费者因缺两个入口而无法编译。修复后默认 14 项和 Inertia／Sanctum 组合 11 项通过，覆盖作用域外拒绝、当前请求与命令 origin、斜杠、查询、大写百分号编码及原有签名回访。旧 URL 夹具曾重复登记 GET 并被既定冲突规则拒绝，改为在同一路由两次设置动作以保留旧动作缺失的断言。实际制品以不同 Host 与 APP_URL 验证 HTTP 和 Artisan 的 origin，SIGINT 退出 0。三语示例经实际 Artisan 3 项通过。格式、工作区全目标严格 Clippy、三处文档锚点和 12 项浏览器检查通过。首次文档夹具没有启动应用，补充启动后复验。磁盘守卫清理 24,546,164,736 字节后复用原候选。证据见 `target/tmp/lr02-native-path-urls/`。
### 编译嵌入的包资源与版本 URL

- 固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `embed!`、`Embedded::get`、`Routing::assets`、`url::vendor_asset` 和 Blade 同名辅助函数均有实际消费者。路由配置沿用现有链式所有权接口。复用既有路由未匹配流程和公开文件服务，顺序为显式路由、公开目录、嵌入资源。重复命名空间整组替换；资源字节和散列在应用间隔离。隐藏文件及目录不嵌入，开发读目录使用已有受限文件访问。包模板嵌入和 Registrar 另按对应批次核对。 [固定 Rust 资源服务](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/assets.rs)
- 基线消费者因缺少编译宏及注册和 URL 公共入口编译失败。最终 macOS ARM64、Rust 1.95.0 默认组合 42 项、`inertia,sanctum` 组合 6 项通过。实际 TCP 覆盖显式路由及公开覆盖、MIME、GET/HEAD、ETag 和 304、缓存版本、新旧命名空间、调试热读与回退。实际 `main` 的 Blade 页面与 CSS 返回 200，HEAD 无正文，条件 GET 返回 304，SIGINT 退出 0。真实 Artisan 使用 `APP_URL` 输出实际版本地址，提取三语教程示例运行 3 项通过。
- 工作区格式和全工作区严格 Clippy 通过。三语站点构建、6 个新增文档锚点、12 项浏览器检查通过。日志保存在 `target/tmp/lr02-package-assets/`；隔离应用探针源码已还原，文档构建产物已回收，保留可复用 Cargo 缓存。该批未改存储驱动；Linux 和 Windows 按发布矩阵复验。
### 处理器的直接 Axum 路径参数 {#direct-axum-path}

以 `92015fd22` 为开发基线。固定 Laravel Rust 路由处理器接收 Axum 的 `FromRequestParts`。原生 `Router::get` 原来拒绝注册 `Path<T>` 和 `Option<Path<T>>`；现复用匹配后的路径值及项目已有的参数反序列化器，按原路径顺序提取。域名同名参数仍可通过 `Params<T>` 的原有契约读取。`Path<T>` 的值或字段失败走应用 400，数量或不支持的类型走 500。`Option<Path<T>>` 在路由没有捕获值且抽取器需要值时得到 `None`。 [固定 Laravel Rust 处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs) · [Axum 0.8.9 Path](https://docs.rs/axum/0.8.9/src/axum/extract/path/mod.rs.html)

Windows x64、Rust 1.99.0 的原生 HTTP 处理器验证单值、元组、具名结构、同名域名、编码斜杠与空格、转换与字段失败、数量错误及可选路径。另验证声明在路径模板中的默认值和附加元数据默认值的边界。回环请求按本机环境设置 `NO_PROXY=127.0.0.1,localhost`。守卫内执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test routing_params --test routing_literal_patterns --test request_route_limits`，24 项通过。第三方抽取器读取 Axum 路径的结果见下节。

### 通用 Axum 抽取器的路径值 {#generic-axum-path}

以 `84c65c81d` 为开发基线。固定 Laravel Rust 允许 Axum 抽取器读取标准路由路径。原生 HTTP 的 `AxumParts<T>` 和 `AxumBody<T>` 使用同一组实际路径捕获，路由中间件的 Axum 抽取和处理器参数 `RawPathParams` 也接入此路径。临时 Axum 路由服务为捕获建立 Axum 自身的请求扩展，应用抽取器仍使用原请求部件或已有的有界正文请求。直接 `Path<T>` 与 `Option<Path<T>>` 继续应用声明路径参数的默认值。复用请求重新分发时清除前一条路由的 Axum 捕获。[固定 Laravel Rust 处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs) · [Axum 0.8.9 RawPathParams](https://docs.rs/axum/0.8.9/axum/extract/struct.RawPathParams.html)

原基线的独立 `AxumParts<T>` 和正文中的内嵌 `Path` 均在 HTTP 请求返回 500，拒绝正文报告缺失路径参数。

Windows x64、Rust 1.99.0 下，守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_params --test routing_literal_patterns --test request_route_limits`，28 项通过。原生请求验证域名与路径同名、附加默认值、原 URI、抽取器对请求扩展的写回、独立正文抽取、正文限额及重新分发。真实 TCP 验证直接 `RawPathParams`、路由中间件的 `Path`、带斜杠和百分号的通配值按顺序解码，以及整数解析失败返回 400。

守卫另运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test routing_extractors --test wildcard_routes`，7 项通过，复验自定义抽取顺序、multipart、会话、通配路由优先级和路由缓存。框架库、`axum_extractors` 和 `routing_params` 的严格 Clippy、改动文件格式及三语文档内容检查通过。

### Axum 路径抽取保留外层路由标识 {#axum-outer-matched-path}

2026-12-27 从 `01d8927d7` 接续。固定 Laravel Rust 启用了 Axum 的 `matched-path`。OpenRust 通过临时 Axum 路由生成路径捕获，Axum 也会在临时部件中登记该路由的 `MatchedPath`。合并前移除临时标识，以便继续读取外层 Axum 路由的匹配信息。OpenRust 当前路由由 `Request::current_route()` 提供。 [固定 Laravel Rust 依赖](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/Cargo.toml#L250-L252) · [Axum 匹配路径](https://docs.rs/axum/0.8.9/axum/extract/struct.MatchedPath.html)

旧版在隔离源码中用 `--features axum/matched-path` 模拟应用已启用此功能的依赖组合。实际 HTTP 提取得到解码值 `a/b`，并把外层匹配 `/bridge/{*tail}` 替换成临时匹配 `//{*value}`。日志为 `target/tmp/artisan-db-sqlsrv/axum-outer-matched-path-baseline.log`。

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test routing_params --test axum_extractors --test routing_extractors --test wildcard_routes`，20 项通过。真实 TCP 验证外层匹配仍为 `/bridge/{*tail}`，框架自己的路由为 `/api/inspection/{value}`。无外层匹配的请求返回空的 Axum 路由标识，两种请求均读回 `a/b`。依赖树确认固定的 Axum 0.8.9 启用了 `matched-path`，锁文件一致。框架库及四个测试目标严格 Clippy、修改文件格式、三语正文与差异检查通过。修复后日志为 `target/tmp/artisan-db-sqlsrv/axum-outer-matched-path-final.log`。

### 处理器直接抽取 Axum 外层匹配路径 {#direct-axum-matched-path}

2026-12-27 从 `5c04dfe4e` 接续。固定 Laravel Rust 的入参支持 Axum `FromRequestParts`，Axum 0.8.9 为 `MatchedPath` 提供必需与可选两种抽取。OpenRust 基线编译时对两种直接声明均报 E0277。现将它们接入已有请求部件抽取，外层匹配可与当前 OpenRust 路由和实际路径捕获分别读取。 [固定 Laravel Rust 路由处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L81-L103) · [Axum 匹配路径抽取](https://docs.rs/axum/0.8.9/axum/extract/struct.MatchedPath.html)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，17 项通过。真实 TCP 核对通过外层 Axum 路由转发时两种声明的匹配值、通过普通回退转发时可选参数为 `None` 及必需参数返回 Axum 500。用例保留 `AxumParts<Option<MatchedPath>>`、`Request::current_route()` 及编码斜杠参数的断言，并通过 `#[debug_handler]` 编译检查。框架库与三个测试目标严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-matched-path-{baseline,final}.log`。

### 处理器直接抽取 Axum 请求元数据 {#direct-axum-metadata}

2026-12-27 从 `d7810b05e` 接续。固定 Laravel Rust 的处理器允许直接接收符合 Axum `FromRequestParts` 的参数。OpenRust 旧版的相同处理器无法编译，`OriginalUri`、`Extension<T>` 和 `Option<Extension<T>>` 原先需通过 `AxumParts` 传入。现在这三个入口复用 Axum 对原请求部件的抽取及已有的拒绝响应转换。 [固定 Laravel Rust 处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L81-L103) · [Axum 原始 URI](https://docs.rs/axum/0.8.9/axum/extract/struct.OriginalUri.html)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，15 项通过。编译覆盖 `#[debug_handler]`。实际 TCP 请求通过外层 Axum 挂载到 OpenRust，原始 URI 保留挂载前缀和 `%2F`，两项请求扩展按原值传入。应用测试客户端验证绝对 URI 回落、可选扩展缺失返回 `None`、必需扩展缺失返回 Axum 500 及原拒绝正文。首轮测试夹具对绝对 URI 宿主的预期已按实际传输格式修正。框架库及三个测试目标严格 Clippy、修改文件格式、三语正文与差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-metadata-{baseline,final,retry}.log`。

### 处理器直接抽取 HTTP 传输信息 {#direct-axum-transport-parts}

2026-12-27 从 `9f3949a7c` 接续。固定 Laravel Rust 的路由参数接受 Axum 部件抽取器。旧版 OpenRust 对直接声明 `Method`、`Uri`、`Version`、`HeaderMap` 和 `ConnectInfo<SocketAddr>` 的处理器报告 E0277。现在通过现有的 Axum 适配器从实际请求部件抽取这五类参数，并复用 Axum 的连接信息拒绝响应。 [固定 Laravel Rust 路由处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L81-L103) · [Axum HTTP 部件抽取](https://docs.rs/axum-core/0.5.6/src/axum_core/extract/request_parts.rs.html#19-68) · [Axum ConnectInfo](https://docs.rs/axum/0.8.9/axum/extract/connect_info/struct.ConnectInfo.html)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，共 17 项通过。新用例在 `#[debug_handler]` 下将五种参数与末尾的 JSON 正文组合。真实 TCP 核对 PATCH、嵌套后的当前 URI、保留百分号编码的查询、HTTP/1.1、请求头和回环对端。TestApp 核对模拟对端及缺失连接信息时的 Axum 500。首轮夹具预期相对 URI，按 TestApp 实际补齐 `http://localhost` 的行为修正后通过。框架库与三个测试目标严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-parts-{baseline,final,retry}.log`。

### 处理器直接抽取原始二进制和文本正文 {#direct-axum-raw-body}

2026-12-27 从 `228c5fda2` 接续。固定 Laravel Rust 的末尾入参支持 Axum 正文抽取，Axum 将 `Bytes` 缓冲为原始字节，并将 `String` 解码为 UTF-8。OpenRust 基线里两种直接声明均触发 E0277。现在由原有的有界正文缓存和 Axum 拒绝响应适配处理这两种参数。 [固定 Laravel Rust 路由处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L81-L103) · [Axum 原始正文抽取](https://docs.rs/axum-core/0.5.6/src/axum_core/extract/request_parts.rs.html#100)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，18 项通过。真实 TCP 核对 16 字节上限处的二进制、保留空白的 UTF-8 文本、上一参数中的 HTTP 方法，以及无效 UTF-8 的 Axum 400 和两条路由超限时的 413。两种正文类型均通过 `#[debug_handler]` 编译检查。框架库与三个测试目标严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-raw-body-{baseline,final}.log`。

### 处理器直接接收 Axum 原生请求与正文流 {#direct-axum-transport-stream}

2026-12-27 从 `745d77e2d` 接续。固定 Laravel Rust 允许最后一个参数使用 Axum `FromRequest`，Axum 自身以原始流交付 `Request` 与 `Body`。OpenRust 基线对这两种直接签名报告 E0277。实现接入应用现有的原生传输限额，移交未读正文或重用已缓存的字节，并为原生请求安装实际匹配的路径扩展。 [固定 Laravel Rust 路由处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L88-L104) · [Axum 原生传输抽取](https://docs.rs/axum-core/0.5.6/src/axum_core/extract/request_parts.rs.html#164)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，19 项通过。真实 TCP 上传在处理器收到首帧后续发字节，验证流式路由上限、实际处理方法、当前 URI 查询串、请求头和编码路径参数。直接 `Body` 读取中间件预先缓冲的正文，并对有声明长度与分块传输的超限请求返回 413。两种签名均通过 `#[debug_handler]` 编译核对。框架库与三个测试目标严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-transport-stream-{baseline,final}.log`。

### GET 表单与原始查询、表单抽取 {#direct-axum-form-query}

2026-12-27 从 `ae3221851` 接续。Axum 0.8.9 在 GET 中通过 `RawForm` 读取查询串，`Form<T>` 再解码这些字节。OpenRust 基线能返回正确的 GET 查询值，但会先轮询正文，`RawForm` 和 `RawQuery` 的直接签名同时出现 E0277。现将 GET 表单交给 Axum 处理原始请求部件，并把两个原始抽取器接入原生路由。其他方法的表单正文经框架有界缓存交付。 [固定 Laravel Rust 路由参数](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L88-L104) · [Axum RawForm](https://docs.rs/axum/0.8.9/src/axum/extract/raw_form.rs.html#38-52)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，21 项通过。GET 用例用可观测正文流核对零次轮询，覆盖表单解码成功与缺字段时的 400。原始抽取器用例验证查询缺失、重复键、`%2B` 和字面加号、POST 查询与正文分离、不支持媒体类型时返回 415。框架库与三个测试目标严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-form-{baseline,final}.log` 和同目录的 `direct-axum-raw-form-baseline.log`。

### Axum 部件快照、嵌套前缀、状态与可变正文 {#direct-axum-state-snapshot}

2026-12-27 从 `f0ddc0b47` 接续。固定 Laravel Rust 接收 Axum 的 `FromRequestParts<()>` 和末尾正文抽取器。OpenRust 基线对直接声明 `Parts`、`Extensions`、`NestedPath`、`State<T>` 和 `BytesMut` 报告 E0277。请求部件及扩展快照接入现有 Axum 路径参数，嵌套前缀使用外层请求扩展，`State<T>` 沿用 Axum 的 `FromRef<()>` 派生，可变正文经应用的有界缓存交付。 [固定 Laravel Rust 路由参数](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/handler.rs#L88-L104) · [Axum 原生抽取](https://docs.rs/axum-core/0.5.6/src/axum_core/extract/request_parts.rs.html) · [Axum 状态派生](https://docs.rs/axum/0.8.9/axum/extract/trait.FromRef.html)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test axum_extractors --test routing_extractors --test routing_params`，22 项通过。嵌套 TCP 请求核对捕获的编码路径参数、外层前缀、派生状态和互相独立的两个扩展快照。`BytesMut` 核对二进制原文、修改缓冲及超限的 413。TestApp 验证缺少嵌套前缀时返回原生 500。框架库与三个测试目标严格 Clippy、修改文件格式、三语正文及差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/direct-axum-state-snapshot-{baseline,final}.log`。

### 处理器的直接 Axum 输入参数

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）Handlers 的 Axum 抽取段落。直接支持原生 `axum::extract::Query<T>`、`axum::Form<T>` 及 `axum::Json<T>`，复用现有 `AxumParts`、`AxumBody`、有界正文缓存和 Axum 拒绝错误分派。查询与其他请求部件可一起抽取。正文类型仅作为末尾参数。Cargo 锁只补已存在的两个 Axum 依赖关联，无升级。
- 启用上游依赖特性后的基线仍复现处理器特征未实现。实际 TCP 通过查询、表单、JSON 及原生参数混用，并验收原生 400／415／422 的内容类型及框架 413。畸形 JSON 被当前全局正规化提前识别时仍使用应用 JSON 异常渲染。固定版默认正规化按需读取，该差异在后续批次处理。Axum 私有路径参数及其他第三方抽取器的直接签名仍按各自契约继续核对。
- macOS ARM64、Rust 1.95.0 默认组合 37 项、`inertia,sanctum` 7 项通过。三语文档示例经实际 Artisan 请求验收 3 项，初次夹具误用根包未依赖的独立 `http`，改用 `axum::http` 后通过。全工作区格式及严格 Clippy、站点构建、三个锚点及 12 项浏览器检查通过。构建守卫触线后持锁清理 20,849,127,424 字节，恢复后完成默认验收。临时教程与站点产物已回收，证据保留在 `target/tmp/lr02-direct-axum-input/`。
### 输入按需正规化与自定义转换

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`http/request.rs::transform_input` 和默认输入中间件。默认修剪与空串转换只登记请求级回调，输入首次解码时按顺序处理；应用公开方法接收具名字段映射，已读的缓存立即更新，重复读取不会重复转换。空查询与表单允许补充字段，保持未补充时的既有空数组表示。正文、上传项和原始 URI 继续使用原缓存与限制。 [固定请求实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)
- 基线实际 TCP 中，忽略正文的路由仍因畸形 JSON 先行返回 400。最终同请求返回 200，直接 Axum JSON 非法语法保留原生纯文本 400，应用主动读取时仍使用自身异常渲染。JSON 和表单测试覆盖既有修剪、空值、原始字节、分离的查询与正文缓存、早注册和晚注册、同次多读及两个来源为空时的补充字段。正文上限、流式读取、上传和旧输入禁止回填密码均复验。
- macOS ARM64、Rust 1.95.0 默认 56 项、`inertia,sanctum` 18 项、实际 Artisan 三语教程 3 项通过。全工作区严格 Clippy 与格式、三语站点、3 个锚点及 12 项浏览器检查通过。默认验收及最后 Artisan 初次触及磁盘停线，守卫分别释放 20,379,303,936 和 20,173,344,768 字节后恢复。早期可选组合因后续完善空输入场景而主动结束，未计入通过。临时教程和站点产物已回收，保留 `target/tmp/lr02-lazy-input/` 证据。

## 原生 Request 往返与读取

以 `379632266` 为父快照，对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/request.rs` 中 `from_http`、`into_http`、`load_input`、`content`、`extension` 与 `extensions_mut`。服务内核和 TestApp 承接原生输入，移交已读取的 JSON／表单、解析后的 multipart 文件、请求扩展和原始方法。原生调用方可重放缓冲的非 multipart 正文。multipart 在原生扩展内携带已解析状态；回到框架后既有 `body_bytes` 仍能访问原始有界缓存，`content` 与固定版一样返回 None。套用现有 `From`、`Into`、`to_http_request` 调用时保留既有传输行为。往返复用要求正文和请求目标一致；代理、路由绑定、会话借用和作用域仍由应用生命周期管理。沿用已有 `id` 并验收传输请求里的真实标识。

按值 Request 预加载仍阻止非法 JSON 与超限正文。只有完整、合法且含超出浮点范围数字的 JSON 可把数字类型判定延后到 `Request::parse`；继续拒绝非 Decimal 超范围字段。基线使用相同 TCP 正例复现 `wide/owned 1e400` 返回 400，修复后按值处理器收到精确 Decimal，范围超出规则返回 422，非法 JSON 和普通浮点溢出仍返回 400。通用 serde JSON 解码与数据库写入不计入本批。

macOS ARM64、Rust 1.95 隔离验收：默认 48 项，可选 inertia＋sanctum 45 项，均无失败。HTTP 实测包含 JSON、URL 编码表单和真实 multipart 的往返、扩展、原始字节和缓存转换只执行一次；覆盖未读正文、大小限制与按值/借用处理器。TestApp 请求消费者回归 23 项通过、1 项由父测试安排的子进程入口标记忽略。实际 `main artisan test` 编译并执行三语文档原例 3 项通过。全工作区 fmt 与严格 all-targets Clippy、站点构建、12 项浏览器检查及三语锚点通过。可选组合和严格 Clippy 的首次运行分别触发磁盘守卫，释放 19,237,965,824 与 18,659,733,504 字节后重跑通过，中断运行未计入结果。Artisan 首次运行的三项消费者通过后因验收脚本被编辑导致外层退出失败，冻结脚本后重跑并以退出 0 的记录为准。证据见 `target/tmp/lr02-native-request-roundtrip/`。

### 已读取正文的类型

固定 Laravel Rust `7837d40d8` 的 `Request::content()` 根据已载入的正文状态返回字节，`into_http` 按相同状态决定是否转交原生正文。OpenRust 将字节读取时的 multipart 分类保存在有界缓存中，转换时以实际解析结果判定 multipart 文件和表单的移交。中间件在阅读后改写 `Content-Type` 时，`content()` 和原生传输继续使用已读取的状态。Webhook 控制器使用有界 `body_bytes_with_limit`，保留回调收到的原始字节。 [固定请求实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)

基于 `62693bac5` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 使用锁定依赖验收。框架 `request_input` 和 `request_body_limits` 通过 59 项，验证改写媒体类型后的 JSON、表单和 multipart 实际 TCP 往返，原生正文、上传句柄、字节限额与失败缓存均通过。Webhook Client `factories` 通过 18 项，覆盖已注册路由的原始目标、回调限额和无效签名短路。全工作区格式、三语站点构建和 `/`、`/docs/` 的 6 项浏览器检查通过。本次未重跑内容审核供应商联调、全仓严格 Clippy 或平台组合。日志见 `target/tmp/rel-v01-wsl/lr02-buffered-content/`。

### 重复加载请求输入

固定 Laravel Rust `7837d40d8` 的 `Request::load_input()` 在正文成功解析后复用结果，每次调用都按当时生效的正文限额检查。OpenRust 在请求内记录成功加载的输入类型，并随原生往返和按值处理器传递。已解析的表单继续执行接收应用的字段及文件限制。宽精度 JSON 的类型化 Decimal 回退仍由声明类型决定，普通加载失败继续传播。 [固定请求实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)

基于 `4a534621e` 的隔离候选在 WSL2 Linux x86_64／Rust 1.95.0 使用锁定依赖。框架 `request_input`、`request_body_limits` 和 `decimal_validation` 通过 63 项。真实 TCP 覆盖改写媒体类型后的重复加载、原生往返、上传文件及宽精度 JSON。接收应用的文件数量上限仍返回 413。Webhook Client `factories` 通过 18 项。全工作区格式、三语站点构建以及 `/` 和 `/docs/` 的 6 项浏览器检查通过。全仓严格 Clippy、macOS 本机与 REL-V01 平台组合仍待验收。日志见 `target/tmp/rel-v01-wsl/lr02-load-input/`。

## 原生 Accept 内容协商

对照 Laravel Rust `7837d40d8` 的 `docs/requests.md#content-negotiation` 与 `crates/http/src/http/request.rs` 中 `acceptable_types`、`accepts`、`prefers`、`wants_json`。由所有 Accept 字段按质量值排序，稳定保留同权重顺序，排除零权重并支持常用文件扩展名、通配符和结构化媒体后缀。复用已有符合引号边界的标头分割，避免把引号中的逗号或分号当成媒体类型或参数分隔符。固定版使用普通分割，本批用带引号的复合参数真实请求验证了语言适配。框架 Request 和门面公开 `acceptable_types`；原 PHP 风格的 `get_acceptable_content_types`、`format` 与 `matches_type` 保留独立兼容行为。

根应用异常与探活通过当前请求协商。普通请求仅传 `application/json;q=0` 时选择 HTML；重复字段中有更高权重的 JSON 时选择 JSON。API 路径仍依应用既定异常配置返回 JSON。非 PJAX XMLHttpRequest 的无头、空头和通配符保留 JSON 回退，显式禁止的类型不进入回退。基线相同断言复现零权重请求仍得到 JSON。复验期间修正已有门面反例缺失的 query 夹具，确保故意提交的非法正文到达 `get_payload`。实际缺失请求头由 TCP 裸请求覆盖，因为 reqwest 默认补充通配符。

macOS ARM64 与 Rust 1.95 隔离实测。默认 66 项、inertia＋sanctum 组合 49 项、三语原例的实际 Artisan 3 项通过。根二进制验证探活、网页和 API 错误共 10 个 GET／HEAD 响应的状态、媒体类型及正文规则，SIGINT 退出 0。全工作区格式、严格 Clippy、三语站点构建、浏览器 12 项及三语锚点通过。构建守卫 2 次触及磁盘停线，自动清理后重跑，通过数只记退出 0 的运行。证据见 `target/tmp/lr02-native-accept/`。

## 原生请求头、可信来源与预取

对照 Laravel Rust `7837d40d8` 的 `docs/requests.md` 和 `crates/http/src/http/request.rs`。公开 `headers_mut` 使后续媒体、语言和原始 Cookie 消费者重读最新请求头，保留已读取的正文／查询及 Cookie 中间件的解密结果。公开 `origin`、`is_secure` 和 `resembles`。来源沿用已审核的代理应用结果，保留显式端口而不加代理基础路径。手工请求缺主机时使用 localhost。模式按编码后的原始路径匹配并忽略两端斜杠。Request 门面复用原生实例的来源及路径判断。

`bearer_token` 仅接受位于 Authorization 开头的不区分大小写的 Bearer 方案及随后非空的令牌。保留已有 Rust 错误返回签名，头值编码异常仍可通过 HTTP 错误渲染。预取识别新增 `Sec-Purpose: prefetch;prerender`，其余预取标头仍按各自完整值比较。基线真实应用反例中预渲染未识别预取，修复后 WEB Session 保留原跳转地址及路由。裸 TCP 同时覆盖受信与不受信代理、默认 443 的显式保留、原始编码斜杠、请求头缓存刷新、有效与无效 Bearer 形式，以及正文和查询的继续读取。

补齐实例签名后，`header(impl AsHeaderName)` 与 `bearer_token()` 返回 `Option<&str>`。`header` 读取首个可见 ASCII 值，原生名支持 `HeaderName`。原有 UTF-8 及无效输入错误语义由 `try_header` 和 `try_bearer_token` 接续。门面、内容类型解析及现有身份消费者迁到对应入口。 [固定版请求访问器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)

基于 `07be387b2` 的候选快照在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test request_input --test native_request_guard --no-fail-fast -j 1`，通过 46 项。真实 TCP 覆盖首个重复值、非 ASCII 的 UTF-8 值、类型化头名、Bearer 方案、代理内外两种来源和请求头缓存刷新。无效名称通过构造的原生请求复验。根应用六个 feature 同时开启时，代理和驱动集成夹具通过编译检查。请求、认证及本地化三语站点的两个挂载路径共 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-request-headers/`。

框架、Fortify、Horizon、Passport 和 Telescope 的测试目标通过 `cargo check --tests --locked --offline`，框架的既有彩票测试有一条未使用导入告警。全工作区格式通过。六扩展应用组合的运行期和原生平台验收继续归 REL-V01。本机 Docker Linux Engine 管道缺失，Webhook 和内容审核的共享后端复验继续沿各自账本跟踪。

### 原生客户端 IP

固定版的 `Request::ip()` 返回 `IpAddr`，先取可信代理确定的客户端地址，再取直连对端，缺地址时为 `0.0.0.0`。IPv4 映射的 IPv6 对端返回 IPv4。需要保留缺失状态的会话、限流、请求事件、Fortify 设备和门面使用 `get_client_ip()`。三语请求文档分别说明实例与门面的用法。 [固定版请求访问器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)

基于 `2cf4bb2eb` 的候选快照在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test request_facade --test testing_request_builder --no-fail-fast -j 1`，通过 14 项。真实 TCP 覆盖可信和非可信代理，构造及内核请求覆盖直连 IPv4、IPv6、映射地址、缺少地址和错误作用域。三语请求页在两个挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-client-ip/`。

Fortify 执行 `cargo test --locked --offline -p openrust-fortify --test starter_ui native_csrf_and_login_rate_limits_remain_enforced -j 1`，实际 TCP 应用通过 CSRF 与登录限流回归，应用使用本批同步修改的 Provider 模板。全工作区格式通过。全仓严格 Clippy 沿用前批已登记的基线告警，最终平台组合继续归 REL-V01。

### 原生请求主机

固定版的 `Request::host()` 返回 `String`，沿用有效请求来源，保留主机拼写和 IPv6 方括号，移除端口，无可用主机时返回 `localhost`。OpenRust 从内核已确定的有效来源读取。`get_host()` 和请求门面继续返回小写且去掉尾点的应用主机，保留错误处理。`http_host()` 继续提供带非默认端口的应用主机。 [固定版请求访问器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)

基于 `91678e027` 的候选快照在 WSL2 Linux x86_64、Rust 1.95.0 执行框架 `request_input` 与 `request_facade_full`，通过 62 项。根应用 `trusted_proxies` 及 Webhook Client 的 `factories` 通过 24 项，覆盖真实 TCP、可信主机拒绝、大小写与尾点、IPv6、签名门面、挂载路径和 Webhook 验签。所有测试使用锁定依赖。全工作区格式、三语站点构建和 6 项浏览器检查通过。全仓严格 Clippy 的基线告警和平台发布矩阵仍待处理。日志见 `target/tmp/rel-v01-wsl/lr02-request-host/`。

macOS ARM64／Rust 1.95 隔离验证。默认 69 项、inertia＋sanctum 58 项，三语文档消费者实际 Artisan 3 项通过。MySQL 8.4.13 的真实 Passport 资源守卫用例通过，含有效令牌、签名和声明拒绝、认证提供器及实际用户查找。全工作区格式、严格 Clippy、三语站点、浏览器 12 项及三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑。通过数仅计最终退出 0 的运行。证据见 `target/tmp/lr02-request-metadata/`。

### 原生请求 Cookie

固定版的 `Request::cookie(&str)` 返回首个可用的 `Option<String>`，保留解析后的字面名称及空值。加密中间件按实际名称验证保护前缀，无效值从原生查找中略过。应用解析入口迁到 `cookie_input`，供请求门面、维护旁路、会话、登录记住状态和 Passport 使用。 [固定版请求访问器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs)

基于 `c146d0cfd` 的隔离候选在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test cookies --test testing_request_cookies`，通过 10 项。真实 TCP 覆盖字面点号、空值、重复值、加密 Cookie 原样回传和篡改值略过。全工作区格式、三语站点构建及 `/` 和 `/docs/` 的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-native-cookie/`。

使用锁定依赖构建 Passport 的 `authorization_code` 测试程序，在 MySQL 8.4.13 和 `REQUIRE_MYSQL=1` 下运行 `default_grants::mysql_cookie`，实际 HTTP 通过 3 项，覆盖有效 Cookie、CSRF 失败、Bearer 优先级、过期、注销和应用隔离。构建首次耗尽 WSL 验收卷，持有 Cargo 锁回收约 974 MiB 的已验产物后重跑通过，验收卷最终可用 722,616 KiB。全仓严格 Clippy 与平台组合仍待复验。

### 原生请求签名验证

对照固定 Laravel Rust `7837d40d8` 的 `routing/request.rs`、`routing/signed.rs` 和 `routing/middleware.rs`。原生 `Request::has_valid_signature()` 返回布尔值，`validate_signature` 与 HTTP `ValidateSignature` 共享原始请求目标、属主应用密钥和时钟。验签保留签名覆盖字段的原始编码和顺序，按解码后的名称匹配应用级和路由级忽略项。重复的签名或期限字段、无效签名及有效签名下的非法期限归为 `InvalidSignature::Incorrect`，通过签名校验的过期链接归为 `Expired`。期限不能被忽略。处理器链接按相同规则规范化来源和尾部斜杠。 [固定版验签实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/signed.rs)

原先接收模式布尔值的请求方法迁到 `try_has_valid_signature(absolute)`，工作流回调和邮件验证继续调用该入口。具名路由、相对签名和 `signed` 路由别名保留其应用契约。

基于 `fa30a1a41` 的候选在 WSL2 Linux x86_64／Rust 1.95.0 使用锁定依赖。框架 `request_signature_tutorial`、`handler_urls` 和 `urls` 通过 16 项，覆盖真实 TCP、Artisan 生成链接、原始查询串、忽略项合并、重复字段、类型化错误、自定义渲染与原有具名链接。真实 HTTP 的 `email_verification_identity` 通过 2 项，`workflow_store` 的 `workflow_signed_resume_link_delivers_to_waiting_run` 通过。全工作区格式、三语站点构建和两个路径的 6 项浏览器检查通过。macOS、本批全仓严格 Clippy 及 REL-V01 平台组合仍待复验。日志见 `target/tmp/rel-v01-wsl/lr02-native-signature/`。

## 请求级加密器

对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/request.rs` 中 `Request::encrypter` 和 `crates/core/src/crypt/mod.rs` 中 `of_request`。HTTP 内核在代理校验之前把当前应用的加密器访问入口写入请求扩展。应用已注册的加密器由其容器按需解析，请求保留同一单例的共享引用，而不是按请求复制密钥。请求公开 `encrypter() -> Result<&Encrypter, HttpError>`；门面返回 `Arc<Encrypter>`，供无请求参数的处理器使用。独立请求没有应用绑定，未配置密钥的普通无加密路由仍可启动并处理请求。

真实 TCP 使用两套应用密钥验证实例和 Crypt 门面同源、跨应用拒绝和历史密钥轮换。可信代理转发主机非法时，自定义异常渲染可使用同一应用密钥，返回的密文由该应用成功解密。真实请求覆盖无密钥时的加密故障和普通响应，测试未将密钥写入响应。修正原 Cookie 和 Crypt TCP 夹具缺少默认应用语言的问题，未调整业务默认配置。

macOS ARM64／Rust 1.95 隔离验收。默认 34 项、inertia＋sanctum 18 项、三语加密教程实际 Artisan 3 项通过。工作区格式、严格 all-targets Clippy、三语站点构建、12 项浏览器检查和三语锚点均通过。构建守卫 2 次触及磁盘停线，清理后重跑，通过数只计最终退出 0 的运行。证据见 `target/tmp/lr02-request-encrypter/`。

## 上传文件元数据与字节读取

对照 Laravel Rust `7837d40d8` 的 `docs/requests.md#file-names-types-and-extensions`、`crates/http/src/http/upload.rs` 和固定签名探测上限。公开 `client_name`、`client_extension`、`client_content_type`、`content_type`、`extension`、`size` 和异步 `bytes`。前两类元数据分别来自浏览器声明及前 8192 字节的内容签名。纯文本和 CSV 无签名时返回 None。兼容的存储名称仍可使用既有的文本检测，文件验证与已有本地存储消费者均复验。字节读取使用本框架现有的有界正文缓存，保留已有零拷贝 `get`，不引入每个文件的额外磁盘写入。临时文件路径、上传数量边界及原生存储 Builder 仍单列。

真实 multipart TCP 验证 PNG 声明为文本和 CSV 声明为 PNG 的两种请求。客户端文件名及扩展名保持本值，真实 MIME 与扩展名来自签名，文本存储名称仍有 txt 后缀。请求读取的字节与客户端所提交内容一致。

macOS ARM64／Rust 1.95 隔离验收。默认 51 项、inertia＋sanctum 41 项和三语请求教程实际 Artisan 3 项通过。全工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑，通过数只计最终退出 0 的运行。证据见 `target/tmp/lr02-upload-metadata/`。

## 单个请求的上传文件数量

对照固定 Laravel Rust `7837d40d8` 的 `crates/core/src/config/server.rs` 和 `crates/http/src/http/upload.rs`。应用由 `server.max_file_uploads` 配置独立文件上限，环境变量 `SERVER_MAX_FILE_UPLOADS` 默认为 20，超出返回 413。`filename=""` 且内容空的未选择文件占位不计数，具名空文件和有内容的无名文件计数。旧的正文缓冲与总表单项限制继续生效。应用接收已解析的原生 Request 时重新核对较严的上限，限额内保留已变更的表单字段。

回归先用未修改的框架通过 TCP 复现第 21 个文件仍返回 200，修复后默认第 20 个通过、第 21 个返回 413。实测 0 和 2 的应用覆盖、匿名占位、具名空文件及已解析请求。实际 main 二进制先通过探活，在限额为 2 时连续请求 2、3、2 个文件得到 200、413、200，SIGINT 退出 0。实际 Artisan 确認默认值 20、非法负值退出 1，并直接执行三语教程的命令验证覆盖为 10。

macOS ARM64／Rust 1.95 隔离验收。默认 47 项、inertia＋sanctum 44 项和三语 Artisan 示例 3 条通过。全工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-upload-count/`。字节级上传／正文限制、普通输入字段上限、临时文件及存储 Builder 继续单列。

## 普通表单字段数量

对照固定 Laravel Rust `7837d40d8` 的 `docs/middleware.md#body-size`、`crates/core/src/config/server.rs`、URL 编码解析和 multipart 上传入口。应用由 `server.max_input_vars` 配置，环境变量 `SERVER_MAX_INPUT_VARS` 默认 1000。URL 编码和 multipart 普通字段计数均包含重复名称，multipart 文件不计入这一上限。请求转交时保留原始传输计数，已有字段变更无法掩盖超限，合规变更保留。原有查询／总表单项、单文本 part 字节限额和文件数独立生效。由于保留对旧总项配置的支持，提到总项上限以上时需要同时配置 `APP_REQUEST_FIELD_LIMIT`。第三方 Axum Form 保留原生抽取器行为。

旧版本实际 TCP 接受 1001 项 URL 编码表单（HTTP 200）。修复后，默认 1000 个普通字段通过，1001 个返回 413。multipart 中加入 20 个文件仍允许 1000 个普通字段。也实测 0 上限、同时提高两个配置到 1200／1250、查询和 JSON 独立、已解析请求的同名字段和合法变更。实际 main 二进制探活通过，发入 2、3、2 个普通字段和 1 个文件，得到 200、413、200，SIGINT 退出 0。真实 Artisan 输出默认 1000、非法配置退出 1，三语教程的直接配置消费者均显示 50。

macOS ARM64／Rust 1.95 隔离验收。默认 59 项、inertia＋sanctum 56 项和三语 Artisan 示例 3 条通过。全工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-form-field-count/`。

## 处理器超时及异常报告

对照固定 Laravel Rust `7837d40d8` 的 `docs/middleware.md#timeouts`、`crates/http/src/http/middleware/limits.rs`、路由装配与固定消费者。公开 `Timeout::after`、`Timeout::none` 和 `TimedOut::after`。处理器默认 30 秒，路由、路由组、全局分别可调整。超时丢弃请求处理器 future，HTTP 返回 503，同一异常管线报告可按类型读取的 `TimedOut`。现有全局配置保持 Arc 装配，路由及组接受直接中间件值或既有实例。固定上游的 Jiff 1 算术入口对应当前 Jiff 0.2 的 `ZonedArithmetic`，异常公开时长沿用标准库 `Duration`。会话及错误管线沿原接口执行。正文、上传限额和临时文件另行核对。

TCP 消费者验证组级和路由覆盖、关闭超时、取消后 Future Drop、报告三次且读取到精确配置时长、慢前置中间件及迟到的响应字节。用三语教程提取相同 Rust 代码构建应用，实际 Artisan `route:list` 返回配置过 `Timeout` 的路由，实际二进制请求教程路由 200，短时限及默认时限分别在 0.035 秒、30.007 秒返回 503，后续探活 200 及 SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 74 项、inertia＋sanctum 63 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-http-timeout/`。

## 显式正文和上传字节上限

对照固定 Laravel Rust `7837d40d8` 的 `docs/middleware.md#body-size`、`limits.rs`、路由装配、`spoofing.rs` 和固定请求测试。公开 `LimitBody`、`LimitUploads` 的 `bytes`、`megabytes` 和 `none`。路由、组和全局按就近次序取值，普通正文和 multipart 整体分别限额。正文配置也独立限制 multipart 的文本字段合计。请求匹配后、组与路由中间件运行前检查声明长度。原生提取器、显式流式入口和手动移交正文在读取时检查实际字节，已缓存正文重新检查。普通正文已按明确配置读取时，直接 Axum 提取器采用此约束。现有 APP 配置仍提供未显式配置时的 8 MiB 回退，原生 2 MiB／16 MiB 默认值及扩展兼容另行验收。

multipart 的方法覆写使用最多 64 KiB 的前缀探测，首个文件前的 `_method` 生效，已读块按原顺序交还解析。既有请求头优先和面向应用的目标方法配置保留。URL 编码表单声明长度超过匹配前读取阈值时可将覆写放在请求头或查询参数，路由仍能使用其更高的显式上限读取正文。

真实 TCP 验证声明过限时跳过组的读取中间件、同组路由放宽限额、分块超限、取消上限、普通 multipart 文本合计、整个上传的独立限额、两种字段顺序及保留上传数据、原生 Axum 超过其默认 2 MiB 的直接提取。实际二进制编译三语教程示例并由 Artisan 展示两种限制，正常请求和配置限额内的 9 MiB 请求均成功。普通正文超 10 MiB 及 multipart 超 16 MiB 均在客户端发送载荷前返回 413，后续探活成功，SIGINT 退出 0。

诊断确认原有 CSRF 夹具遗漏 app.locale 导致请求 500。补上夹具语言配置后，现有 CSRF HTTP 回归通过。

macOS ARM64／Rust 1.95 隔离验收。默认 79 项、inertia＋sanctum 58 项、全工作区格式和严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-body-byte-limits/`。

## 普通正文和上传默认额度

对照固定 Laravel Rust `7837d40d8` 的公开中间件文档、`http/middleware/limits.rs`、`storage/web.rs` 和固定请求消费者。独立默认值为普通正文 2 MiB 和 multipart／本地签名上传 16 MiB。multipart 普通字段合计受普通正文额度约束。保留 `APP_REQUEST_BODY_LIMIT` 对两项默认值的字节覆盖及 `APP_REQUEST_MULTIPART_TEXT_LIMIT` 的独立细分覆盖。两项应用配置未设置时让框架计算默认额度。直接 Axum 消费者使用框架既定的完整读取结果。转交未读取的原生请求时保留流，按接收路由配置限额。项目附带的 Nginx 上限同步为 16 MiB。

接入默认额度后，注册的 Webhook 入口仍采用既有 8 MiB 上限或显式应用配置。Gemini 的分片端点继续按 8 MiB 和更低的应用配置限制分片。真实 HTTP 消费者验证约 3 MiB Webhook 正文仍通过端点筛选、存储和派发夹具，超限不派发。Gemini SQLite 和本地协议对端验收超过 2 MiB 的分片与后续批处理。真实签名存储路由接受超过普通正文额度的上传，实际分块超限 413 后保留原文件。原生请求转交的提升限额亦已复验。

实测 main 二进制普通正文 2 MiB 通过、再多一字节返回 413、上传 3 MiB 可读取。三语请求中间件示例、实际 Artisan 配置和路由列表、探活与 SIGINT 退出 0 通过。使用仓库配置的 Nginx 容器语法检查退出 0。本批原始应用 HTTP 从本机运行，代理端到端及实机平台组合归发布复验。multipart 临时文件及流式落盘继续单列。

macOS ARM64／Rust 1.95 隔离验收。核心默认 69 项、inertia＋sanctum 54 项、Webhook 17 项、Gemini 1 项通过。全工作区格式和严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 3 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-default-input-limits/`。

## 上传文件的受管临时路径

对照固定 Laravel Rust `7837d40d8` 的 `UploadedFile::path`、请求教程及 v0.x `request/uploaded_file.rs` 的 `TempPath` 所有权和后台写入处理。公开异步 `path().await`，返回 `io::Result<&Path>`。首次访问将现有有界正文中的上传字节写入唯一暂存文件，失败以 I/O 错误传播。Rust 适配把额外 I/O 延迟到路径消费者。受管路径由上传对象的克隆共享，最后一个所有者释放时清理。保留既有 `from_bytes` 和零拷贝 `get` 入口。流式 multipart 落盘和原生存储 Builder 继续单列。

实际 TCP 上传请求用同一文件的两个克隆 并发取得路径、按路径读取字节并在请求完成后核对删除。独立上传对象验证保留最后一份克隆期间路径仍可读取。用三语教程提取实际 Rust 代码构建应用，Artisan 看到新消费者，真实 HTTP 数出两个有效行。无效临时目录使该请求返回 500，探活仍成功。正常运行的暂存目录在请求完成后为空，SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 61 项、inertia＋sanctum 48 项通过。全工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-upload-path/`。

## 原生方法覆写

对照固定 Laravel Rust `7837d40d8` 的 `defaults.rs` 和 `http/middleware/spoofing.rs`。公开全局 `SpoofMethods`，在路由匹配和应用追加的全局中间件之前应用覆写。默认只允许 POST 覆写为 PUT、PATCH 或 DELETE，拒绝作为覆写目标的值保持原方法。文本请求头优先，包括不支持的请求头值。非文本头与未提供头相同，继续检查表单。URL 编码表单无有效长度或超过全局额度时从查询／请求头指定方法。multipart 在首个文件前探测字段，转交完整正文。显式 `MethodOverride::new` 保留旧允许范围和非法输入响应。路由直接调用继续复用同一解析入口。

实际消费者验证默认方法集合、全局中间件已看到生效方法、重复挂载复用结果、显式兼容策略、HTTP 原始方法、分块传输和允许的头部覆写。现有 CSRF 回归验证非法目标保持 POST 时仍执行令牌校验。实际 main 使用从三语教程提取的表单字段，完成有效 PATCH、不支持的 OPTIONS 头、无声明长度的正文和 PUT 请求头及非文本覆写头回退的五次 HTTP 验收。实际 Artisan 路由列表与 SIGINT 退出 0 通过。

macOS ARM64／Rust 1.95 隔离验收。默认 73 项、inertia＋sanctum 48 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。构建守卫 3 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-spoof-methods/`。

## 原生请求查询 URL

对照固定 Laravel Rust `7837d40d8` 之 `Request::full_url_with_query`、`full_url_without_query` 及 `tests/requests.rs`。原生有序键值对与名称迭代器返回 `String`。替换或清除名称相同的参数及方括号子项，保留其余参数的顺序与重复项，删除全部参数时去掉问号。生成结果复用可信来源解析并保留生效端口、代理基础路径和末尾斜杠。借用 JSON 对象及旧名称切片通过参数类型保留现有 `Result`、规范化查询和点路径语义，旧请求门面仍走该分支。普通 `url()/full_url()` 与签名验证继续走各自原有公开契约。

验收覆盖公开路由的直接调用和旧门面、可信代理基础路径与端口、原始路径末尾斜杠、重复参数和方括号。三语教程同一示例提取为实际应用路由，用实际二进制验证保序、替换、清除、完整删除、探活与 SIGINT 退出 0。独立 Artisan `route:list --path=query-links --json` 找到教程路由。

macOS ARM64／Rust 1.95 隔离验收。默认 80 项、inertia＋sanctum 55 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。因上一批 Clippy 增量缓存多次触发磁盘停线，仅此批 Clippy 关闭增量，保留测试与构建的默认增量。构建守卫 1 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-request-url-query/`。

## 创建、空响应与状态组合

固定 Laravel Rust `7837d40d8` 的响应教程、`http/success.rs` 和响应转换源码。公开 `Created<T>`、`NoContent`、`(StatusCode, T)` 和 `Response::with_status`，由现有输出转换与 HTTP 内核执行。创建响应使用框架 JSON 序列化。状态元组先执行原本的响应构造；序列化或渲染失败继续由应用异常管线处理。原生 `from_http/into_http` 复用既有传输转换；本批验证协议版本、重复头、请求扩展和正文。既有 `Response::new(status, body)` 保留，固定版单参数构造及统一同步 `IntoResponse` 与旧输出约定的签名差异仍单列。

真实二进制编译三语正式教程，从实际 HTTP 验收 POST → JSON 201、DELETE → 无正文 204、GET 和 HEAD → 202，验证探活与 SIGINT 退出 0。实际 Artisan 枚举三条教程路由。内核测试另覆盖状态修改、JSON 状态元组及失败回退 500。

macOS ARM64／Rust 1.95 隔离验收。默认 18 项、inertia＋sanctum 10 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 1 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-response-success/`。

## 响应闪存与下一次会话请求

对照固定 Laravel Rust `7837d40d8` 的 `http/response.rs`、`http/flash.rs`、会话中间件及 Inertia 协议适配。公开 `Response::with(key, value)`，序列化结果在响应扩展暂存，出站会话中间件统一写入同一个会话 Store。不具备可保存会话的响应丢弃暂存值并记录警告；无法序列化的键记录错误并跳过；Precognition 不保存。既有 Redirect 自身的旧输入及错误袋入口保持。Inertia 更换含片段的重定向响应时接续携带暂存数据。

内核消费者覆盖同一个键后写生效、结构数据、无效序列化、匿名客户隔离、同一个 Cookie 请求只读到一次，以及无会话的 API。Inertia 真协议回归覆盖 409 `X-Inertia-Redirect` 后下一次请求读到值和再下一次清除。三语教程的实际二进制通过数组会话和实际数据库会话 SQLite 3.54.1／MySQL 8.4.13／PostgreSQL 18.7 的 Cookie 回传。用实际 Artisan 列出两条教程路由，并为三库实际执行初始化迁移。四组进程均通过探活和 SIGINT 退出 0。只回收本轮临时 SQLite 文件及两批标签容器。

macOS ARM64／Rust 1.95 隔离验收。默认 17 项、inertia＋sanctum 16 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-response-flash/`。

## 视图的状态码和响应头

对照固定 Laravel Rust `7837d40d8` 的响应教程、`view/mod.rs` 和 `http/response_headers.rs`。在 `View` 本体提供保持具体类型的 `with_status`、`with_header` 和 `with_headers`。同名响应头替换前值，包含默认 Content-Type。沿用现有异步渲染、Blade 请求作用域和视图数据断言。无效名称和值进入当前应用异常边界，返回 500，避免让自定义状态掩盖失败。原生 Inertia `Page` 继续使用此前验收的实现。响应转换、普通响应字符串头部和其余 Cookie 签名不是本批交付项。

真实 Artisan 列出三语正式教程的路由，实际二进制 GET／HEAD 分别验证 202、RSS 媒体类型、多个响应头和 HEAD 空正文。非法响应头经 API 异常策略返回 JSON 500，探活和 SIGINT 退出 0。内核消费者另外验证重复响应头替换、非法值和 `assert_view_is`。

macOS ARM64／Rust 1.95 隔离验收。默认 32 项、inertia＋sanctum 24 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 1 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-view-response/`。

## 响应头构造与应用异常

对照固定 Laravel Rust `7837d40d8` 的响应教程、`http/into_response.rs` 与 `http/response_headers.rs`。公开 `Response::with_header` 及接收有序键值对的 `with_headers`，既有 `HeaderMap` 保留同名多值。现有 `ResponseOutput` 增加直接构造的三个方法，保持其原有 fallible 转换与应用异常职责；统一同步 `IntoResponse` 所有类型、Cookie 签名与单参数 `Response::new` 仍属其他公开契约。View 和 Response 共用头部解析，保留 View 的具体类型。

无法转换的名称、值或响应载荷通过所在应用的异常处理，只执行一次。异常渲染自己的响应构造失败时回落到相应错误状态。内核消费者覆盖响应头替换、重复 Cookie、业务 201 与 Location、自定义响应渲染及失败回落。实际二进制编译三语教程路由，HTTP 获得 JSON 201＋Location／缓存头、字符串 202 和应用 JSON 500。Artisan 路由列表、探活及 SIGINT 退出 0 通过。

macOS ARM64／Rust 1.95 隔离验收。默认 40 项、inertia＋sanctum 32 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 1 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-response-headers/`。

## 类型化返回与预期地址重定向

对照固定 Laravel Rust `7837d40d8` 的响应教程、`session/redirect.rs`、`auth/redirect.rs` 和 `http/redirect.rs`。公开 `Redirect::back()`、`Redirect::intended(handler, parameters)` 与数字状态设置。复用当前请求 URL 解析和应用会话；返回上一页保留本项目既有同源策略。登录前地址使用既有键并只消费一次；没有已记录的目标时走已注册的处理器链接。框架在构造 HTTP 响应时读取已归还的会话，因此按值 Request 的处理器也能正常使用。查询参数和片段仍可以与两种入口一起构造。

实际内核回归中走认证中间件、登录、真实同一 Cookie、受保护页面和处理器后备，旧重定向门面仍可用。额外覆盖无登录记录、同源 Referer、跨站 Referer 回退、查询与片段和状态闪存。三语正式示例编入真二进制，实测数值 303、跨站回退、同一会话只消费一次及路由后备，Artisan 列出所有示例，进程探活和 SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 27 项、inertia＋sanctum 20 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-typed-redirect/`。

## 生成内容的类型化下载

对照固定 Laravel Rust `7837d40d8` 的响应教程、`http/download.rs` 和公开 `stream` 导出。提供 `Download::new`、`stream`、`try_stream`、媒体类型和响应头构造。复用现有附件名称编码、应用异常报告及 HTTP 正文流。非法文件名沿用框架已有验证；不存在本地文件读取或文件删除。分块失败报告首个错误并终止传输，避免客户端把部分内容当成完整文件。提供固定 `stream` 导出中的流特征、辅助函数和宏，经下载消费者使用。

实际内核测试覆盖 Unicode 文件名、媒体类型覆盖、成功分块、无效头部、失败后不发送剩余内容及同应用只报告一次；SSE 同一报告路径也复验。三语教程编入实际二进制，用 HTTP 验证内存和流式 CSV、HEAD、客户端实际读到的部分正文、传输错误以及应用进程仅记录一次源错误。Artisan 路由列表、后续探活与 SIGINT 退出 0 通过。

macOS ARM64／Rust 1.95 隔离验收。默认 55 项、inertia＋sanctum 53 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-generated-download/`。

## 类型化本地文件响应

对照固定 Laravel Rust `7837d40d8` 的响应教程、`http/file.rs` 及实际文件消费者。公开 `File::new`、`download`、`name`、`content_type` 及附件响应头入口。相对路径取应用根目录，找不到文件或目标为非普通文件时返回 404。复用现有文件正文、范围解析和 Unicode 附件名称。类型化响应按文件修改时间检查 GET／HEAD 的条件和单区间，在普通文件响应中保留现有 `If-Range` 机制。调用者可设置缓存策略，类型化文件不主动声明公用缓存。原有 Response::file／download 调用继续使用其原路径、范围和缓存默认。临时文件发送结束及断开清理的 `delete_after_send` 单独验收。

实际 HTTP 三语教程覆盖应用根相对文件、200 内联与附件、304／412 修改时间条件、GET／HEAD 206、416、404 和缓存头。内核消费者还有格式无效的多区间请求、目录、Unicode 附件与媒体类型覆盖。实际 Artisan 列出示例路由，真实二进制通过探活和 SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 59 项、inertia＋sanctum 52 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 2 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-native-file/`。

## 发送完成与断开时清理一次性文件

对照固定 Laravel Rust `7837d40d8` 的响应教程和 `http/file.rs` 发送生命周期。公开 `File::delete_after_send`。只对已选择发送的文件正文挂接清理，先释放正文和文件读取句柄，再在阻塞工作线程移除应用指定的唯一临时路径；正常完成与取消共用一次删除。HEAD、304、416 等未发送文件正文的响应保留文件。删除路径附在现有响应扩展中，通用响应类型大小保持不变。旧文件响应继续沿用已有生命周期。调用者负责使用单次响应独占的应用路径。固定 File 的可克隆类型签名、统一同步响应转换及便捷 Cookie 构造另行核对。

内核消费者覆盖非空和空文件、HEAD、304、416、中间件改为 204 后仍保留、完整发送后回访 404。真实 HTTP 向客户端发送了一部分 32 MiB 文件，确认路径仍存在后客户端主动断开，再观察路径删除。三语示例编入实际应用并由 Artisan 列出。真实 HTTP 另外验证完整下载删除、错误／仅响应头保留及继续探活；SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 60 项、inertia＋sanctum 53 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 4 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-file-cleanup/`。

## JsonStream 逐项响应

对照固定 Laravel Rust `7837d40d8` 的响应教程、`http/streamed.rs` 和逐项编码测试。公开 `JsonStream::new`、`try_new`、`key` 与响应头配置。复用既有逐项编码流程。原生 JSON 流使用固定 Rust 的 Serde 编码保留 UTF-8 和斜杠，旧工厂沿用原转义规则。生成内容下载与原生 JSON 流共用应用内报告和截断正文流程。既有 `StreamedJson` 和 SSE 对应入口维持现有调用。

内核验证根数组、具名数组、空结果、UTF-8 字节、响应头、源失败和序列化失败时的部分数据及单次报告。三语教程编入真二进制并由实际 Artisan 显示。真实 GET／HEAD 验证成功数据、响应头、无正文和源失败时客户端发现 JSON 截断、应用仅记录一次错误，探活及 SIGINT 退出 0。复验文件下载、SSE 和现有门面路径。

macOS ARM64／Rust 1.95 隔离验收。默认 56 项、inertia＋sanctum 54 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。仅本次 Clippy 依照资源压力关闭增量，正常测试及构建仍使用默认增量。构建守卫 4 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-native-json-stream/`。

## HTML 响应与可信片段

对照固定 Laravel Rust `7837d40d8` 的响应、视图文档及 `http/html.rs`。公开 `http::Html` 和 `view::Html`、原样响应及 `View::with_html`。Blade 仅在值带有私有可信标记时绕过文本转义；普通 `View::with`、序列化回读及原有视图字符串值维持转义。标记沿用已有视图值容器，框架不改变公开枚举的穷举匹配。上游 `View::render(&self) -> Html` 的公开方法和现有消费式渲染生命周期另行核对。

内核消费者核对 HTML 类型、视图名称、数据绑定、可信片段、普通值转义以及标记在 JSON 回读后的边界。回归发现原有双应用视图夹具缺少默认语言，路由在渲染前报 `app.locale must be a string`。补齐测试配置后复验两应用的 INF、NAN、JSON 失败及恢复，未修改语言中间件。同步编译三语教程，真实 Artisan 检查路由；HTTP 核对直接 HTML、可信正文，验证普通文本转义与 HEAD 无正文。探活及 SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 23 项、inertia＋sanctum 17 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。Blade 行内示例使用现有的 `v-pre`，避免文档站将双花括号当作 Vue 插值重新求值。默认组合以常规增量编译三次触及 32 GB 停线。仅本批受影响的验收命令关闭增量，避免重复触线。未改仓库配置、停线或测试组合。构建守卫 4 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-native-html/`。

## Streamed 分块响应与生产者

对照固定 Laravel Rust `7837d40d8` 的响应教程和 `http/streamed.rs`。公开 `Streamed::new/channel`、`Sender::send`、`ClientGone` 和媒体类型／响应头。通道容量为 16，响应转换后异步执行生产者，默认为纯文本并禁用代理缓冲。请求来源、URL 和路由只读元数据随生产者进入应用作用域，不转移请求正文或会话写入权。应用报告失败，客户端断开提供可识别的 HTTP 499，退出生产者时跳过报告。既有低层流式响应继续可用。SSE 的原生生产者和应用关闭边界跟随下一批处理。

内核验证两种构造、生产者请求 URL、响应头、首个失败、panic 及 499。编译三语教程并在真实 Artisan 确认路由。HTTP 核对成功串流、自定义媒体类型、首个源错误、客户端中断，以及后续探活与退出。复验 JSON 流、下载、会话与现有 SSE。

macOS ARM64／Rust 1.95 隔离验收。默认 57 项、inertia＋sanctum 55 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。因连续触及 32 GB 停线，本批继续仅对同一隔离验收工作流关闭增量。仓库配置、正常开发及停线均不变。构建守卫 3 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-streamed/`。

## 原生服务器发送事件与关停

对照固定 Laravel Rust `7837d40d8` 的响应教程、`http/sse.rs` 和生产者生命周期。公开 `sse::EventStream`、`Event`、`EventData` 和 `sse::Sender` 的文本、HTML 及 JSON 入口。正常结束支持默认帧、应用自定义帧以及显式省略。生产者错误复用应用报告并省略最终帧，非法事件报告后跳过。事件数据按固定 Rust 的 Serde 默认编码，保留原有 SSE 工厂用法。保活间隔沿用项目已有 Jiff 0.2 的 `ZonedArithmetic`，以 UTC 将时间跨度转为实际持续时间，对应固定上游 Jiff 1.0 的接口。视图作为事件数据按模板渲染生命周期单独核对。旧 `v0.x` 存在持有原请求作用域到正文结束的 `ScopeBody` 及 TCP 断开后的单次回收测试；本批沿用实际 TCP 验证方式，正文对同一请求级服务实例的访问及回收另行核对。

内核验证具名／匿名事件、ID、Unicode、CRLF、无效字段、结束选择和生产者失败。真实 Artisan 显示三语教程路由并运行维护模式 down/up。普通监听与从早期预渲染维护恢复的监听分别打开 SSE，实测默认约 15 秒保活或显式 60 ms，SIGINT 时打开的连接自然关闭、没有最终帧，服务均退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 60 项、inertia＋sanctum 58 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。未优化组合在 32 GB 停线下多次中断。最终隔离验收沿用 Rust 1.95、同一源码和功能组合，仅对当前工作流关闭增量、限制编译并发和代码生成单元并使用 `opt-level=1`。未优化组合未计通过。按用户要求终止在跑的可选组合并持锁清理项目编译产物，核对 13 个编译配置目录，释放 1,867,063,296 字节，可用 37,698,052,096 字节，Git 状态一致。再核对并移除 22 份无人占用的旧验收二进制副本，实测额外释放 2,708,058,112 字节。再清理 237 个无人占用的 Node 编译缓存目录，释放 1,610,997,760 字节。三次合计释放 6,186,119,168 字节，最后一次清理后可用 39,016,775,680 字节。清理前完成的默认组合验收记录保留，可选组合随后重建。仓库配置和停线均不变。构建守卫 6 次触及磁盘停线，清理后重跑。只计最终退出 0 的运行。证据见 `target/tmp/lr02-event-stream/`。

## 可克隆的文件响应配置

对照固定 Laravel Rust `7837d40d8` 的 `http/file.rs` 和待发送响应头的源码。公开 `File` 实现 `Clone` 和 `Debug`。克隆保留路径、名称、媒体类型、清理标志、响应头及首个非法响应头的错误。响应头解析沿用现有校验及应用异常；打开文件和处理范围仍发生在实际发送路径。

实际内核及三语教程消费者验证两个克隆使用独立下载名，保留相同文件内容与缓存头，非法头从克隆到发送仍返回 500。复验现有条件请求、范围、一次性文件清理及下载、会话消费者。真实 Artisan 显示教程路由，探活和 SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收。默认 61 项、inertia＋sanctum 54 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。继续复用本轮经磁盘停线调整的隔离构建，关闭增量，使用四个并发与代码生成单元及 opt-level=1。测试与实际入口均采用同一源码和功能组合，仓库配置和停线不变。证据见 `target/tmp/lr02-file-builder-clone/`。

## 借用视图渲染 HTML

固定 Laravel Rust `7837d40d8` 的 `view/mod.rs` 提供 `View::render(&self)`、`Clone` 和 `Debug`。在当前应用作用域中，OpenRust 复用现有 Factory、Blade、共享绑定及片段处理，使用借用入口直接返回 `Html`。离开应用作用域时按固定版本触发 panic。响应路径继续提供原有异步请求数据和授权查询，错误仍由应用异常处理。同步返回的错误采用已有的 `ViewError`。

SQLite 分页的真实 HTTP 消费者已迁移到类型化正文，并复验分页视图样式、错误回退与应用隔离。内核覆盖同一视图重复渲染、克隆、片段、字符转义、缺失视图及无应用上下文。三语发布示例被编入真实二进制，Artisan 列出入口，HTTP 验证片段、错误回退、HEAD 无正文和探活，SIGINT 退出 0。视图作为事件数据与正文任务作用域按对应生命周期继续核对。

macOS ARM64／Rust 1.95 隔离验收。默认 23 项、inertia＋sanctum 17 项、全工作区格式及严格 all-targets Clippy、站点构建、12 项浏览器检查与三语锚点通过。继续复用经磁盘停线调整的隔离构建，关闭增量并复用 opt-level=1 的同一 Rust 1.95 配置。仓库配置和停线均不变。证据见 `target/tmp/lr02-view-render/`。

## Axum 挂载前的原始请求目标

固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/request.rs::uri` 优先读取 Axum 的 `OriginalUri`。OpenRust 的 `original_uri()` 复用该扩展，普通请求回退到传输 URI。应用路由按挂载后的路径匹配。Webhook 接收控制器取挂载前的原始路径及查询串，沿用 HTTP 内核按可信代理策略处理后的协议和主机。这使验签消费者可以读取完整回调目标，并保持已存回调 URL 的来源格式。

以 `5f0c25425` 为父快照，在 WSL2／Rust 1.95.0 使用锁定依赖验收。Webhook 工厂与注册路由 18 项、框架原生请求响应 7 项通过。实际 TCP 请求经过 Axum 的 `/edge` 挂载进入 Webhook 控制器，验签读取完整路径、保留大小写的百分号编码、重复查询项和原始正文字节，随后返回 202 并派发。三语站点构建及 12 次实际页面访问通过。证据位于 `target/tmp/rel-v01-wsl/lr02-original-callback-uri/`。

## 原生请求路径与应用路径

以 OpenRust `7464d403b5323d8da9a2b1a3c2db10d42e5e1c33` 为父快照，核对固定 Laravel Rust `7837d40d8` 的 `Request::path` 和 `Request::resembles`。两个入口读取 Axum 挂载前的 URI，保留百分号编码。旧版的应用路径裁剪迁到 `trimmed_path`，PHP 风格门面、Blade、解码、日志及 Pail 沿用该应用路径。请求 URI 和 URL 的公开契约继续核对。

WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework -p openrust --test trusted_proxies --test request_facade_full --test blade_request_config`，通过 32 项。实际 TCP 经嵌套路由验证原始挂载前缀、尾部斜杠、百分号编码大小写、原始路径匹配和应用路由命中。可信来源、门面及 Blade 消费者同时通过。代理夹具显式配置应用语言，并使用单个有效的 Bearer 值。三语文档构建和 6 项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr02-request-path/`。

Fortify 的 HTTP 认证用例实际执行 13 项，MySQL 条件用例未连接数据库。Pail 的日志身份测试通过 1 项。Telescope 实际 HTTP 邮件预览测试通过 1 项，覆盖带尾部斜杠的预览和下载。组合测试构建曾因 WSL 镜像空间不足中断，取得 Cargo 锁回收旧产物后完成。Telescope 从同次构建的测试二进制执行具名用例。其他扩展套件及 macOS 本机留待组合复验。

## 原始请求 URI 与完整 URL

以 OpenRust `c36f8eb2143961c0563279f73822a998e7c189bf` 为父快照，核对固定 Laravel Rust `7837d40d8` 的 `uri`、`url`、`full_url` 及有序查询参数入口。`uri` 读取原始请求目标。`url` 和 `full_url` 使用有效来源和原始路径，后者保留原始查询字节及顺序。有序查询参数入口基于同一原始路径。可信代理处理后的路由 URI 由 `effective_uri` 提供。应用主机匹配、签名、会话和 Webhook 来源消费者继续使用相应的应用侧入口。

原先返回 `Result` 的 URL 读取迁移至 `normalized_url` 和 `normalized_full_url`，沿用应用路径、代理基础路径和查询规范化的契约。请求门面、Blade 和 JSON 查询参数的调用形式继续使用规范化入口。

WSL2 Linux x86_64、Rust 1.95.0 与锁定依赖通过 34 项。实际 TCP 验证嵌套挂载、IPv6 显式端口、可信代理、重复查询参数及原始编码。框架的查询和签名教程回归通过，Webhook Client 的实际挂载路由仍按原始目标验签。三语站点构建、6 项浏览器检查及格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-request-uri/`。

模型网关的 Gemini 批上传调用迁至规范化 URL，`cargo check --locked --offline -p openrust-ai-gateway` 通过。网关运行时与最终平台组合继续按专项验收。

## 传输包装器正文超限

固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/request.rs::is_over_limit` 通过错误来源链识别 `http_body_util::LengthLimitError`。OpenRust 将签名文件上传已有的判断移到公共 HTTP 模块内部，保留原来的来源链深度上限。缓冲读取和流式路由遇到此错误时返回 413，其他底层读取错误返回 400。缓冲失败仍保存在原请求上，重复读取返回原失败类别。

以 `664e061d1` 为父快照，在 WSL2／Rust 1.95.0 使用锁定依赖验收。框架正文限额 11 项、Webhook 工厂与注册路由 17 项、签名文件上传和下载的定向回归 1 项全部通过。注册的 Webhook 控制器在包装器报告正文超限时返回 413，验签、存储及派发次数均未增加。工作区格式、三语站点构建及六次实际页面访问通过。证据位于 `target/tmp/rel-v01-wsl/lr02-body-error/`。

## multipart 分块解析与原始正文

对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/upload.rs::read`。原生表单从有界流解析 multipart，在读到文本数据块时检查单项和合计，在读取具名文件前检查文件数。成功时保留整个有界原始正文，包括结束边界后的字节，因此现有原始正文消费者可继续读取相同的数据。文件仍按既有 `UploadedFile` 机制存储，流式落盘继续单列。

以 `de25d8b0d` 为父快照，WSL2／Rust 1.95.0 的正文限额 13 项、请求输入 44 项和 Webhook 工厂及注册路由 18 项通过。新增验收确认正文流仍挂起时超限文本返回 413，成功解析后可重读完整原文。实际 TCP 覆盖文件、表单与原生请求转换。三语站点构建及六次实际页面访问通过。证据位于 `target/tmp/rel-v01-wsl/lr02-incremental-multipart/`。

## multipart 上传暂存

复用固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/upload.rs::store` 和现有 `UploadedFile` 暂存所有权。multipart 文件随数据块写入各自的临时文件，`path()` 直接返回已写入的路径，最后一个文件所有者释放时清理。暂存 I/O 错误保留底层来源并返回 500。为兼容现有同步 `get()` 和原文消费者，框架仍在请求限额内保留文件与正文的字节。

以 `b68e39400` 为父快照，WSL2／Rust 1.95.0 的正文限额 14 项、请求输入 44 项和 Webhook 工厂 18 项通过。隔离子进程在暂存文件出现字节前暂缓发送末尾边界，验证文件提前写入、内容完整及最后一个所有者释放后的清理。真实 HTTP 上传、临时路径和 Webhook 注册路由复验通过。全工作区格式、三语站点构建及六次实际页面访问通过。证据位于 `target/tmp/rel-v01-wsl/lr02-multipart-staging/`。

## multipart 暂存文件读取与存储

固定 Laravel Rust `7837d40d8` 的 `http/upload.rs::bytes` 从暂存文件异步读取，`storage/disk.rs::put_file_as` 打开源文件后流式写入目标。原生 multipart 两个入口沿用这一行为，源文件缺失分别返回 I/O `NotFound` 和存储 `NotFound`。同步 `get()` 及原始正文继续使用请求限额内的字节。显式 `from_bytes` 构造的上传保留内存读取与存储，即使曾为文件处理库生成路径。现有上传存储方法的公开签名沿用，固定上游 `PendingStore::disk` 语法仍待迁移核对。

以 `6ffc86beb` 为父快照，WSL2／Linux x86_64、Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --test filesystem_local --test request_input --test validation_typed_uploads`，分别通过 10、45 和 5 项。真实 TCP 验证公开及私有磁盘写入、暂存文件缺失后的读取及存储错误和无目标文件，类型化上传完成存储与读回。全工作区格式、三语站点构建及六次浏览器访问通过。证据位于 `target/tmp/rel-v01-wsl/lr02-upload-storage/`。最终平台组合另待 REL-V01。

## 上传存储 Builder

对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/upload.rs`、`crates/http/src/storage/upload.rs` 与 `docs/requests.md#keeping-uploaded-files`。开发期公开签名从 `store(directory, disk)` 和 `store_as(directory, name, disk)` 迁移到 `store(directory)` 和 `store_as(directory, name)`，具名磁盘通过 `.disk(name)` 选择。公开 `http::PendingStore` 实现 `IntoFuture<Output = Result<String>>`，等待时解析当前应用的磁盘并写入。每次自动命名由 40 个随机字母数字和可识别的内容扩展名组成。文件系统明确拒绝时通过统一错误返回并关联入口位置。禁用磁盘错误传播时，Builder 把失败结果转换为错误。磁盘层公开 `put_file`、`put_file_as` 的独立签名、路径规范化与错误策略继续按存储契约核对。

以 `124be8d0d` 为父快照，WSL2／Linux x86_64、Rust 1.95.0 的本地存储 10 项、请求输入 45 项和类型化上传 5 项全部通过。实际 HTTP 核对默认和具名磁盘、等待前无目标文件、同一上传重复保存时得到不同名称、公开和私有路径读回、未知磁盘及暂存文件缺失。全工作区格式、三语站点构建、六次页面访问及三语示例独立编译通过。证据位于 `target/tmp/rel-v01-wsl/lr02-pending-upload/`。

2026-12-26 在 `84c65c81d` 复核 `PendingStore`。固定 v0.3.0 和当前实现均在等待时选择默认或具名磁盘，再分别调用 `put_file` 或 `put_file_as`。历史消费者验收沿用，当前平台随 multipart 和 REL-V01 复验。[固定 v0.3.0 上传存储](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/storage/upload.rs)

## 磁盘上传入口

按固定 Laravel Rust `7837d40d8` 的 `crates/http/src/storage/disk.rs` 和 `crates/http/src/storage.rs` 核对磁盘方法及默认磁盘便捷入口。磁盘及 `Storage` 门面上的 `put_file(directory, &file)` 和 `put_file_as(directory, &file, name)` 返回 `openrust::Result<String>`。自动名称使用 40 个随机字母数字和可识别的内容扩展名。目录空值指向磁盘根目录。分段规范化后返回磁盘相对路径，绝对路径、父级路径、反斜杠、控制字符和暂存保留名前缀被拒绝。现有磁盘校验也禁止冒号，以兼顾 Windows 路径。方法传播实际写入错误。显式传写入选项的调用使用对应的 `_with_options` 方法，沿用磁盘 `throw` 策略。外部驱动的 `Filesystem` trait 承接写入选项。上传 Builder 与磁盘方法共享写入、命名和路径行为。

以 `f1ea5cd5d` 为父快照，WSL2／Linux x86_64、Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --test filesystem_local --test validation_typed_uploads` 及同选项的 `--test filesystem_custom`，分别通过 11、5 和 4 项。真实 TCP 验证默认磁盘门面与具名磁盘、规范化后读回、空目录、不同的随机名称、无效路径和暂存文件消失。自定义后端在 `throw=false` 时从直接入口返回原始驱动错误，通过带选项的 trait 返回 None。三语站点构建、六次页面访问及三语示例独立编译通过。全仓品牌检查报告了其他文件的既有条目，本批文件无命中。证据位于 `target/tmp/rel-v01-wsl/lr02-disk-uploads/`。真实 S3 与 macOS、Windows 原生验收仍待完成。

以 `41937467f` 为父快照，用本机回环的 SeaweedFS 4.53 复验 `put_file_as`。在 Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --test filesystem_s3 disk_upload_returns_the_path_of_an_object_written_over_s3 -- --exact` 并设置 `REQUIRE_S3_UPLOAD=1`。通过 1 项，过滤 6 项。实际 S3 客户端从规范化后的具名前缀读取同一份 9 MiB 内容，另一磁盘前缀找不到对象，服务端无残留的分段上传。临时桶和回环服务正常清理。日志位于 `target/tmp/rel-v01-wsl/lr02-disk-uploads-s3/s3.log`。托管对象存储在交付组合中继续验收。

## 流式正文持有请求作用域

固定 Laravel Rust `7837d40d8` 的 Streamed/SSE 消费者在应用上下文中运行。旧分支 `v0.x` 的 ScopeBody 和实机断开测试进一步证明了应用约定：正文轮询使用处理器使用过的同一请求级服务实例，正文释放后清理其资源。这批复用容器、门面、请求元数据和语言作用域。正文及通道生产者各自保留请求作用域，最后一个使用方负责释放。正文被丢弃时，在原作用域内析构底层流。已缓冲的普通响应保持原生命周期。请求正文及可变请求借用仍在处理器内结束。

HTTP 内核消费者验证原生未知长度正文及通道生产者解析实例的指针一致、HEAD 不轮询正文，流结束后释放。真实 TCP 消费者读取首块后立即断开，验证正文在原作用域内析构且资源只释放一次。真实主程序验证三语同一示例、Artisan 路由列表、分块、生产者失败导致正文截断、断开返回 `ClientGone` 和 SIGINT 退出 0。

macOS ARM64／Rust 1.95 隔离验收，默认 60 项，inertia＋sanctum 58 项，工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查和三语锚点通过。构建守卫清理 1 次，清理后继续，仅计退出 0 的运行。证据 `target/tmp/lr02-stream-response-scope/`。

## SSE 视图事件

对照固定 Laravel Rust `7837d40d8` 的 `http/sse.rs` 与 `view/mod.rs`，`EventData` 接收 `View`，发送时复用已有视图渲染、片段和转义规则。缺失视图由真实异常处理器报告，跳过该帧并继续发送。在嵌套请求消费正文时，轮询正文屏蔽外层可变请求借用，保留当前流的作用域。

实际应用编译三语文档示例，Artisan 列出路由，HTTP 验证命名事件、转义后的模板片段、失败帧跳过、HEAD 无正文、探活和 SIGINT 退出。内核消费者另外验证报告一次，并对嵌套请求检查内、外 URL 分别来自各自请求。

macOS ARM64／Rust 1.95 隔离验收，默认 16 项，inertia＋sanctum 16 项，工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查和三语锚点通过。证据 `target/tmp/lr02-sse-view-data/`。

## 自定义同步响应转换

对照固定 Laravel Rust `7837d40d8` 的 Responses of Your Own 与 `http/into_response.rs`。应用可通过 `openrust::http::IntoResponse` 或 prelude 实现同步转换，在实际路由返回自定义类型。支持已接入的头部与状态构造、双方都可转换的 Result、原生状态码、字节与 Body。应用异常仍读取同一构造错误，未添加新的错误处理路径。原 fallible 响应输出下沉为内部实现，现有 Facade 和 Fortify 消费者已迁移。单参数构造器、通用原生响应元组、异步响应类型的同步适配、Cookie 签名及借用 Request 的 fallible 自定义返回接线另行核对。

主程序编译三语同一教程消费者，Artisan 列出实际路由。HTTP 验证自定义 JSON 正文、202、缓存头、原生裸状态、HEAD 无正文和 SIGINT 退出。内核复验可转换的 Err 分支、二进制字节、已有验证异常和响应工厂。MySQL 专项明确过滤，本批响应转换未改数据库验证规则。Fortify 账户删除真实 HTTP 回归 10 项单独通过。

macOS ARM64／Rust 1.95 隔离验收，默认 37 项，inertia＋sanctum 37 项，工作区格式、严格 all-targets Clippy、站点构建、12 项浏览器检查和三语锚点通过。构建守卫清理 1 次，清理后继续，仅计退出 0 的运行。证据 `target/tmp/lr02-into-response/`。

## 单参数构造响应和状态元组

对照固定 Laravel Rust `7837d40d8` 的 `http/response.rs` 与 `http/into_response.rs`。`Response::new(value)` 接收实现 `IntoResponse` 的值。`(StatusCode, R)` 先转换响应再更新状态，保留响应头、已缓冲正文和构建错误。原双参数调用迁移成状态与正文元组。按默认和功能组合的 Rust 编译诊断唯一定位 174 个调用（框架 20、其他默认目标 144、可选目标 10），另更新类型内部两个调用及对应三语教程。保持原有 SDK 和传输类型构造不动，对原本靠类型推断得到的正文显式保留 `Body` 类型。可选验收时发现 Sanctum 测试夹具触发的 manual_async_fn 检查，以等价 async 方法修正并复验其删除事务行为。

主程序编译三语构造示例，Artisan 列出路由，HTTP 验证 202 JSON、原始正文、HEAD 和 SIGINT 退出。回归覆盖自定义返回类型、状态覆盖、错误标记、文件、事件流、异常渲染和流作用域。任意 Axum 响应部件组合及请求感知响应的同步适配仍按其契约核对。

macOS ARM64／Rust 1.95 隔离验收，默认 18 项，inertia＋sanctum 19 项，工作区格式、默认及 inertia、sanctum、fortify 组合的严格 all-targets Clippy、站点构建、12 项浏览器检查和三语锚点通过。构建守卫清理 4 次，清理后继续，仅计退出 0 的运行。证据 `target/tmp/lr02-native-response-constructor/`。

## 文件响应的同步组合与延迟打开

对照固定 Laravel Rust `7837d40d8` 的 `http/file.rs` 和 `errors/boundary.rs`。`File` 可经 `IntoResponse` 构造并与状态、响应头组合，文件实际打开延迟到中间件返回之后的 HTTP 内核边界。复用现有文件范围、日期条件、发送后清理和异常渲染。保留占位响应的常规头部与扩展，按实际文件重算传输头部。类型化响应支持带正文的自定义错误状态，禁止正文的状态仍按 HTTP 规则处理。

内核回归覆盖晚于构造才创建的文件、中间件替换正文时取消打开、缺失路径及其响应头、404 文件正文、覆盖非法传输头和范围请求。主程序编译三语示例，Artisan 列出路由，真实 HTTP 验证 202 下载、缓存头、206 范围、缺失 404、HEAD 无正文和正常退出。

macOS ARM64／Rust 1.95 隔离验收，默认 14 项，inertia＋sanctum 14 项，工作区格式、默认及 inertia、sanctum、fortify 组合的严格 all-targets Clippy、站点构建、12 项浏览器检查和三语锚点通过。构建守卫清理 1 次，清理后继续，仅计退出 0 的运行。证据 `target/tmp/lr02-pending-native-file/`。

## 视图的同步响应组合

对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/view/mod.rs`。`View` 实现 `IntoResponse`，可通过 `Response::new` 与状态、响应头组合。仅应用作用域中直接渲染并保留视图元数据。HTTP 中通过现有异步渲染保留 Blade 的请求、会话与鉴权能力，并在外层中间件消费响应前得到正文。渲染失败沿用已有异常管线，异常渲染器自己失败时回退到裸状态。

macOS ARM64／Rust 1.95.0 从同一隔离源码验收。默认响应、原生值、文件、视图与异常回归共 20 项通过；inertia＋sanctum 组合 17 项通过，均无忽略项。Rust 1.100.0 的工作区全目标 fmt 与严格 Clippy 通过，覆盖默认及 inertia＋sanctum＋fortify 组合。三语站点构建、12 项浏览器检查及 3 个视图章节锚点通过。

实际主程序编译三语相同的响应示例，Artisan 列出正常及缺失两条路由。真实 HTTP 验证探活 200、GET／HEAD 202、HTML 与缓存头、正文转义、缺失视图 500，以及 SIGINT 退出 0。隔离夹具已撤下。上次临时目录已不在工作区，本批重新取得证据，见 `target/tmp/lr02-view-resumed/`。

## 响应 Cookie 构造与回传

对照固定 Laravel Rust `7837d40d8` 的 `crates/core/src/cookie/builder.rs` 和 `crates/http/src/http/response_headers.rs`。响应、视图、文件、类型化重定向统一接入 `with_cookie`／`without_cookie`。原生构造复用上游使用的 cookie 0.18.2 序列化及项目会话默认值，区分空字符串与显式删除。原有会话 Cookie 工厂和 Passport 保留旧编码及按请求判断安全连接的入口。Rust Builder 占用原属性方法名，旧属性读取迁移到 `get_*`。

实际 TCP 验收响应头、加密值回传、文件、重定向和无效 Cookie 的 500。测试客户端回归覆盖 1970 年前到期时间、重定向历史删除和回拨时钟。三语同一正式示例编入实际主程序，Artisan 枚举路由，HTTP 验证普通设置、保留原路径的删除和重定向 Cookie，SIGINT 退出 0。

macOS ARM64／Rust 1.95.0 默认 24 项及 inertia＋sanctum 组合 16 项通过。Passport 以独占 MySQL 8.4.13 验收 3 项真实 Cookie 回归，涵盖刷新、注销、CSRF、应用隔离和密钥策略。工作区 fmt 和两组全目标严格 Clippy 通过，后者覆盖默认及 inertia＋sanctum＋fortify＋passport。三语站点、12 项浏览器检查和 3 个锚点通过。临时 MySQL 已回收。证据 `target/tmp/lr02-cookie-resumed/`。

## 通用响应元组

对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/into_response.rs`，支持单元素包装和最多 16 个前置响应部件，末尾值采用框架的 `IntoResponse`。状态、模板、响应头与自定义部件的约束和应用顺序沿用 Axum。已有框架构造错误保留原异常管线。普通传输正文直接参与组合；已有缓冲或打开文件的响应使用临时占位区分部件合并和整个错误响应替换，保留原有正文与框架状态。相关额外分配尚未单独测量。

默认 15 项和 inertia＋sanctum 组合 20 项在 macOS ARM64／Rust 1.95.0 通过。回归验证自定义部件清空扩展时原缓冲内容仍可访问、重复响应头、最大元组宽度、视图、文件范围、会话响应和非法头部。实际主程序编译三语示例，Artisan 列出路由，真实 HTTP 验证 GET／HEAD 202、缓存头、JSON 与 SIGINT 退出 0。

工作区 fmt、默认及 inertia＋sanctum＋fortify＋passport 两组严格全目标 Clippy、三语站点、12 项浏览器检查和 3 个教程锚点通过。证据 `target/tmp/lr02-response-tuples-resumed/`。

## 原生文本、字节与 Axum 响应

对照固定 Laravel Rust `7837d40d8` 的响应教程及 `crates/http/src/http/into_response.rs`。普通字符串返回 UTF-8 纯文本，可信 HTML 通过 Html 或视图输出。拥有型字节向量和字节数组采用二进制正文，键值数组可直接提供响应头。原先隐式序列化 Vec 和数组的已知消费者改为显式 Json，保留原 JSON 格式及序列化失败行为。补齐 Axum Json、Form、Html、Redirect、Sse 与标准字符串、切片和缓冲字节类型。bytes 沿用现有锁定版本。

真实主程序编译三语相同的路由示例，Artisan 枚举文本、JSON 与二进制路由，HTTP 核对各自的媒体类型和正文，SIGINT 退出 0。macOS ARM64／Rust 1.95.0 默认 7 项、应用探活 1 项和 inertia＋sanctum 组合 19 项通过，覆盖原有异常、视图、文件，及 Axum 表单、重定向和 SSE 消费者。

工作区 fmt、默认及 inertia＋sanctum＋fortify＋passport 两组严格全目标 Clippy、三语站点、12 项浏览器检查和教程锚点通过。证据 `target/tmp/lr02-native-adapters-resumed/`。

## 借用请求处理器的自定义响应

固定 Laravel Rust `7837d40d8` 的 `crates/http/src/routing/handler.rs` 接受抽取参数和通用 `IntoResponse` 输出。本地按值抽取沿原入口，已有 `&mut Request` 路由则使用 Rust 高阶生命周期约束，将处理器的普通或可失败输出交给现有 `Responsable` 转换。自定义状态、响应头、请求感知响应和应用异常渲染共用一条管线，保留 `Handler`、Registrar 和原处理器身份。原先直接返回 `HttpFuture<Result<Response, HttpError>>` 的借用型函数也经过该转换，因此在适配时新增一次 Future 装箱。本批未做性能基准。

实际主程序编译三语教程示例，Artisan 列出借用请求路由，真实 HTTP 覆盖 GET／HEAD 202 和解析失败的 JSON 404，探活 200、SIGINT 退出 0。macOS ARM64／Rust 1.95.0 默认 26 项和 inertia＋sanctum 组合 13 项通过，涵盖类型化输出、URL、请求门面、异常、Inertia 页面及具名验证错误。默认及 inertia＋sanctum＋fortify＋passport 两组全目标严格 Clippy、格式检查、三语站点、12 项浏览器检查和三个示例锚点通过。

证据 `target/tmp/lr02-borrowed-output/`。固定上游的根 `Error`／`Result` 及原生异常转换仍需按其独立契约验收。
