# LR-02 HTTP 测试应用与响应

## 并行测试请求与跨重定向报告 {#rel-v01-response-redirect-report}

对照固定框架 [测试请求](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/request.rs) 和 [响应断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/response.rs)。在 `test_response_errors` 使用实际 `TestApp` 和 `MakesHttpRequests`。同一个 POST 的副本分别跟随与停止跳转，另发无需报告的异常请求。两次 303 切换为 GET，最终响应保留各跳报告，按来源链读取的业务编号为 1、2、17，渲染异常指向最后的 17。未跟随的副本只记录第一次报告，静默请求和后续请求无报告。测试通过内核执行，不需要外部服务。

`response-matrix-all.log` 在 `1dd407919` 加本批改动的快照上执行 24 个目标，通过 183 项，忽略一项由父测试以独立环境启动的路由缓存入口。覆盖原生与旧请求、JSON、Head、元数据、正文截断和超时、响应体失败、Cookie 与身份重放、附件、服务替换、异常上下文与处理器恢复、真实 HTTP 和 Artisan。Inertia、跨平台与正式制品仍以各自清单为准。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`registrar-fixed-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## Rust 视图函数与浏览器跨进程重启 {#rel-v01-vite-reload}

新增 `vite_facade` 两项回归。用有效的应用 URL 验证 `view::{vite,vite_react_refresh,use_csp_nonce,csp_nonce}`，仅调试热开发输出重启脚本，nonce 可设置与清空。内核验证调试 GET 以 `boot` 和 32 位十六进制进程标识开流、等待后续事件，同进程重连标识保持不变。现有并发请求回归验证隔离。

`reload-browser.log` 用一次性应用运行真实 `artisan serve --no-reload` 与 Chrome 159 无头实例。仅热开发模块由回环空模块代替，Blade、脚本与 SSE 来自应用。非调试 GET、HEAD、POST 与调试 HEAD、POST 均为 404。模板两次 `@vite` 只连接一次。连续三次启动调试进程，记录三个不同标识。浏览器掉线自动重连，第一次 `app:restarted` 调用 `preventDefault()` 保留页面，第二次未拦截，累计恰好两次页面加载。三个调试进程收到 Ctrl+Break 时未完成的流均读到 EOF，进程返回 0。

`frontend-verify.log` 独立验证默认安装、类型检查、生产构建和 Vite 交付，再安装 Inertia 并检查类型和构建。首次缺少 SSR 产物，补 `npm run build:ssr` 后 `node tests/frontend/vite_delivery.mjs --inertia` 通过，见 `frontend-ssr.log`。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`win-check-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。`win-check-all.log` 的七个目标共通过 98 项，包含 Vite 需额外环境变量才写出的浏览器夹具入口。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 启动前替换与 TestApp 启动后登记的执行顺序 {#rel-v01-testing-instance-order}

2027-01-01，Windows x64 MSVC、Rust 1.99.0。`1375e96de` 加本批回归。核对固定框架 `e67594d1` 的 [src/testing.rs](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing.rs#L190-L214)、[替换用例](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/container.rs#L453-L520)和 `docs/testing.md` 的 trait 示例。OpenRust 的 `Application::swap`、`swap_as` 保留对应签名。额外的异步 `TestApp::instance` 先完成引导，再替换指定键。没有变更生产服务的注册策略。

隔离执行 `cargo test --locked --offline -p openrust-framework --test testing_service_swap`。三项通过。首次 Artisan 触发启动，Provider 注册、启动、命令及 HTTP 均得到启动前的替身。移除具体类型后 Artisan 读取工厂，trait 键仍命中替身。另一应用无法解析首个应用的实例。反向顺序下，`TestApp::instance` 触发的 Provider 看到原实例，替换后用指针身份、Artisan 输出与 HTTP 响应逐项验证。移除延迟服务替身后恢复注册失败。日志为 `target/tmp/lr06-view/second-six.log` 和 `current-testing_service_swap.log`。

### 本批复验环境 {#rel-v01-jan-windows-gate}

本次 Windows x64 的实际消费验收由仓库根的 `scripts/build_guard.py --workflow rel-v01-api` 启动。使用 MSVC、Rust 与 Cargo 1.99.0，`--source target/tmp/lr01-04/src` 来自 `1375e96de` 加本轮回归，沿用 `target/tmp/ts20/src/target/tmp/win20/cargo-target` 缓存，始终由 Cargo 锁串行构建。日志统一在 `target/tmp/lr06-view/`。快速诊断还使用已编译框架库执行相同 Rust 测试，核对该库构建目录中的三份事务相关源码与并行提交 `957fc3234` 一致，正式测试均使用 Cargo 锁定依赖。三库各用独立夹具，未配置的条件分支不计入通过数。

首次 Clippy 触及 32 GB 停线。停止后等待并行构建退出，按批次标签关闭遗留 MariaDB 夹具。守卫获得全部锁，记录释放 40,287,252,480 字节，清理后可用 75,105,116,160 字节，锁文件保持不变。日志 `cleanup-after-stop.log` 和 `target/tmp/build-guard-events.jsonl`。

守卫 `--final-checks` 完成全仓格式和 `cargo clippy --workspace --all-targets --locked -- -D warnings`，退出码均为 0，见 `continuation-final2.log`。九个测试文件与隔离快照逐一核对，最终 `--final-checks` 再验 879 个目标的格式和全仓严格 Clippy，均通过，见 `recheck-final.log`。除并行数据库分支的补充诊断外，本批验收结论限于上述快照和各条目所列组合。

## 2026-12-31 数据库会话下的跨请求写后读取 {#rel-v01-session-read-after-write}

Windows x64、Rust 1.99.0，经构建守卫在与冻结 `968058847` 相同的数据库和会话源码上完成五项实际 HTTP 验收。使用隔离的 SQLite 主库、延迟副本和真实数据库会话。业务写入使带同一 Cookie 的后续读取选择主库，默认两秒、自定义五秒及准确到期后均回到副本。零秒关闭该行为，另一会话仍读取副本。未配置会话由 HTTP 返回 500，连接不可用的写入返回错误且不创建数据库文件。另将会话清理抽样设为百分之百，核对过期行确实被清理，并验证内部会话写入和清理不触发业务连接粘滞。

守卫 `win20` 的消费者证据位于 `target/tmp/lr06-contracts/db-sticky-final.log` 和 `db-sticky-collected.log`。选定生产环境的数据库 TLS 和主备拓扑继续由 P0-03 验收。 [外部目标与恢复条件](../rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-31 可信地址策略与默认安全响应头 {#rel-v01-host-proxy-security-headers}

Windows x64、Rust 1.99.0、与冻结 `968058847` 相同的代理、中间件和签名 HTTP 源码。含视图启动修复的快照经真实 HTTP 内核补验六项，全部通过，无忽略。生产式主机配置覆盖字面名与大小写、显式端口、仅限子域的匹配、重复 Host、空名单、替换与移除、提前探活及测试环境旁路。配套的全局栈位置和类型替换复用四个既有 Cargo 目标的 39 项结果。

同一入口核对动态代理配置解析失败保留旧策略、IPv4、IPv6、空名单及通配符。无对端与未受信对端不能用转发头改写地址，处理器读不到已清除的六个头。安全响应头覆盖正常页、404、非法 Host、探活与静态文件，保留显式 DENY，验证全局移除后只在 Web 组启用。

证据为 `target/tmp/lr06-contracts/host-todo-final.log` 与 `lr02-routing-regression.log`。独立实际代理、TLS 和最终网络拓扑按 [正式目标条件](../rel-v01-distribution.md#rel-v01-p0-12-approval) 接续。

## CORS 在转交请求前判断来源 {#cors-incoming-origin}

2026-12-28 从 `46a21378a` 接续。固定 Laravel Rust 在转交普通请求前判断 `Origin`，在返回时将结果应用于响应。OpenRust 基线在处理器规范化请求头后才判断，实际 TCP 返回 HTTP 200 却缺少允许来源。现在全局中间件在调用后续处理前取得允许来源，返回时继续按现有顺序合并 `Vary`、凭据及公开响应头。预检仍由中间件直接应答。 [固定 HTTP 热路径与 CORS](https://github.com/laravel/rust-framework/commit/5052144da8c2ac5f82e7d390dce1e54e129cfa74)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo test --locked --offline -p openrust-framework --test middleware_lifecycle`，5 项通过。实际 TCP 核对三种来源在普通路由、规范化标头的路由及预检中的结果，同套件覆盖 404、跳过策略及现有 `Vary`。定向严格 Clippy、所涉格式和三语正文通过。日志见 `target/tmp/fixed-delta-close/cors-baseline.log`、`framework-fixed-literals.log` 和 `cors-docs.log`。

## Windows 异常诊断的源码路径 {#windows-error-source-paths}

2026-12-26 从 `94ff1a331` 接续。原生 Windows 在 `native_error` 和 `http_panic_boundary` 各复现三项失败。实际 Rust 调用位置和 HTTP 诊断使用反斜线，测试只匹配正斜线。结构化文件名现在按路径组件比对，HTML 和消息中的文件位置在比对时统一分隔符。仍逐项核对目标文件、行号、错误类型及敏感字段脱敏。

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test native_error --test http_panic_boundary --test http_observation`，三个目标分别通过 11、4、13 项。同范围及框架库的严格 Clippy 通过。

## HTTP 生命周期快照和延后派发 {#deferred-http-lifecycle}

2026-12-26 从 `680f60204` 接续。固定 Laravel Rust #443 要求减少正常请求未被消费的观测工作。本仓公开的事件延后契约在回调成功后重新选择监听器。旧内核在没有消费者时仍构造 `RequestReceived`，并在 `RequestHandled` 的快照门禁中遗漏显式延后作用域。目前两个 HTTP 事件都在存在监听器、匹配替身或同一分发器的延后作用域时创建快照。[固定 HTTP 热路径改动](https://github.com/laravel/rust-framework/commit/5052144da8c2ac5f82e7d390dce1e54e129cfa74)

旧版消费者复现默认请求无条件复制一次元数据，实际选择了延后事件但随后替换的事件替身只收到开始事件。定向回归比对请求扩展的复制次数，并通过真实内核请求核对延后作用域释放的开始与完成快照，包括原始查询参数、已选路由、响应状态和独立属性映射。

Windows x64、Rust 1.99.0 在守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_observation --test events --test api_prefix_boundary`。HTTP 观测 13 项、事件测试目标报告 8 项、API 前缀 6 项通过。另有三个独立进程夹具由各自父测试实际启动。默认事件测试实际使用 SQLite。MySQL 分支另连隔离 MySQL 8.4.13 运行 `event_delivery_over_http_on_mysql`，1 项通过。框架库与这三个测试目标的严格 Clippy、全仓 878 个目标的格式和三语正文检查通过。

在后续主线 `cfc6405ef` 的 HTTP 内核和分发器上，经同一守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-telescope --test provider -- --exact request_received_loads_monitored_tags_before_application_recording`，1 项通过。Telescope 的独立 Provider 通过实际请求确认应用开始记录前已加载监控标签。

## HTTP 内核取消与请求跨度 {#cancelled-http-request-span}

2026-12-26 从 `4f7215201` 接续。固定 Laravel Rust #443 在订阅器关闭请求跨度时跳过跨度绑定、插入和记录。OpenRust 之前仍将处理 Future 绑定到禁用跨度，也只在正常返回后移除启用的跨度。现用请求借用作用域负责在返回或取消时移除跨度。关闭跨度时直接调用处理流程，独立应用观测仍执行。[固定 Laravel Rust #443](https://github.com/laravel/rust-framework/commit/5052144da8c2ac5f82e7d390dce1e54e129cfa74)

独立内核消费者进入实际路由后取消处理，在仍持有原请求时检查订阅器收到的关闭事件。修复前该事件尚未发生。随后以同一个请求对象分别在关闭和启用订阅器时执行 HEAD，核对 204，以及启用时单独创建和结束新的请求跨度。访问日志过滤、其余请求热路径和完整发布候选在各自范围继续跟踪。

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test http_observation --test api_prefix_boundary --test maintenance_prerender`，共 19 项通过。独立进程实际执行另一个全局订阅器夹具。三个目标与框架库的严格 Clippy、全仓 878 个目标的格式及三语内容检查通过。新用例也通过应用独立观测器核对取消和两次完成。数据库错误响应的 Windows 回归仍比对真实调用文件与行号，测试按平台路径组件比较文件后缀。

同一 Rust 1.99.0 快照启用 `opentelemetry` 的框架库编译检查通过。实际 OTLP 导出仍按集中验收矩阵执行。

## 全局中间件的类型位置 {#global-middleware-placement}

2026-12-26 从 `2262a2599` 接续。固定 Laravel Rust `e67594d1` 的中间件教程提供前置、追加和同类型替换。全局栈的定点插入及一对多替换补充参考固定 Laravel PHP `1449bf24`。OpenRust 保留既有单参数 `replace` 的跨栈规则，在 `MiddlewareConfig` 增加 `insert_before::<M>`、`insert_after::<M>` 和 `replace_global::<M>`。这些入口按已经装配的全局类型定位，保留元组顺序与同一类型反复插入的顺序。配置继续经原有中间件注册表装配。[Laravel Rust 固定教程](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/middleware.md) · [Laravel PHP 固定实现](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Configuration/Middleware.php)

Windows x64、Rust 1.99.0、默认框架功能经构建守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test request_route_limits`，11 项通过。新增消费者覆盖实际 HTTP 内核的已匹配请求和 404、内置裁剪保留、空值转换替换、具名替换项、锚点缺席及连续编辑。三语文档内容检查通过。发布候选的整仓检查与平台组合归集中验收。

## 来源覆盖与三种文件响应

macOS 默认功能，经构建守卫运行 `cargo test --locked -p openrust-framework --test testing_request_builder --test typed_redirect_navigation`，6 项通过。`29f4ba936` 对照上游 `7837d40d8` 的 `src/testing/request.rs`，`.from()` 与显式 Referer 最后设置者生效。相对来源沿用应用协议，HTTP 请求遇到 HTTPS 来源时回退，完整同源 HTTP 来源正常回跳。

`254cc50ed` 的 `native_file_response` 5 项通过。`Download`、`File`、存储 `FileResponse` 各验 ASCII、UTF-8、CRLF 和自定义头，12 个请求均只返回一个 Content-Disposition，正文完整，无额外 X-Test 头。`test_response_metadata`、`alignment_http` 另验重复参数回退、缺头及文件名不匹配诊断和 PHP 首参数断言。

Windows x64 使用 Rust 1.99.0 的既有 `typed_session` 测试程序补验 `95c46d1d2`。核对测试源码、框架运行源码和锁文件与构建输入一致。通过守卫 `rel-win-typed-session-mysql-95c` 启用隔离 MySQL 8.4.13 后，共享会话用例实际创建数据库会话表并验证请求导航、Cookie 与 Facade 的状态一致性。同批数组会话闪存和 SQLite 会话轮换失败用例均通过。日志 `target/tmp/rel-win-http-0078fbab0/typed-session-mysql.log`。

Windows x64 使用 Rust 1.99.0 和锁定依赖启用 `inertia`，补验 `7884f7491` 的 `axum_extractors` 与 `standalone_middleware`。复用框架与 Inertia 生产源码相同的隔离快照并按 Git 摘要核对两个测试文件。7 项通过，覆盖按值中间件保留 Axum 拒绝与分块正文、独立栈的 Web 和 API 分组装配以及循环分组拒绝。日志 `target/tmp/rel-win-http-0078fbab0/axum-7884.log`。

Windows x64 使用 Rust 1.99.0 和锁定依赖启用 `inertia`，复验 `5adec6744` 对应的框架运行源码与五组消费者测试。复用 `0078fbab0` 隔离快照，核对框架、Inertia 源码和根清单及锁文件一致，再同步 `inertia_http` 与 `standalone_middleware` 的测试源码。Inertia 的错误、HTTP、导航和验证共 22 项，独立 Axum 中间件另有 2 项，均通过。覆盖真实 TCP、页面属性与共享状态、重定向、验证错误袋和闪存，以及独立路由栈的正文重放和注册失败。守卫 `rel-win-inertia-5adec`，日志 `target/tmp/rel-win-http-0078fbab0/inertia.log`。此批覆盖 Rust HTTP 契约，前端制品及后续 Axum 用例另有验收范围。

Windows x64 使用 Rust 1.99.0 和锁定依赖复验主线 `28fd6441a` 的默认组合。复用 `0078fbab0` 隔离快照，核对框架生产源码和根清单及锁文件与目标提交一致，再按 Git 摘要核对四份测试源码。`middleware_functions` 3 项、`request_id` 2 项、`typed_request_validation` 7 项、`typed_session` 3 项全部通过。覆盖按值中间件的会话归还、短路及取消后句柄失效、请求标识共享、实际 TCP 请求的授权与校验、会话轮换写入失败及 Cookie 行为。守卫 `rel-win-owned-request-28fd`，日志见 `target/tmp/rel-win-http-0078fbab0/owned-request.log`。本轮采用默认配置，数据库会话与 Inertia 组合继续按各自验收范围跟踪。

## 2026-12-17 macOS HTTP 与会话复验

- `53b984d4b` 验证明文 4096 字节可恢复，4097 字节建立新会话。生产配置在加密后超限时报告并发送，明文超限时报告并跳过会话 Cookie，两次均保留正文和 XSRF。`session_http` 20 项、`cookies` 6 项通过。`bc93d7648` 验证 `ValidRequest::into_parts` 写入后会话归还，预验证 204 和错误 422 不覆盖已有的标题。`typed_request_validation` 7 项、`axum_extractors` 1 项通过。启用 `inertia` 运行 `inertia_http`、`inertia_navigation`、`inertia_errors`、`inertia_validation` 共 21 项通过，包括片段响应替换、一次性闪存及重定向错误袋。
- `0fe345464` 的 SQLite 触发器分别拒绝连续轮换中的删除和插入，两种失败均返回 500 且不签发会话 Cookie。删除失败时原身份数据仍可读取，删除成功后插入失败则原 Cookie 只能得到空会话。`6053200c3` 的 `session_database` 分别接入 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7，确认缺失记录返回空，未加密身份 JSON 与无效 UTF-8 均丢弃身份，旧请求保存不会恢复已删除行，缺表时返回存储错误。
- `b00fe64c2` 的 `typed_session` 通过数组与 MySQL 会话验证入口地址和查询参数跨 AJAX、预取及预验证请求保留。`typed_redirect_navigation` 另验同源 Referer 和会话回退。`040b30152` 的 `package_assets` 默认 9 项、MiniJinja 12 项通过，两个引擎均输出正确转义的 CSRF 隐藏字段并关闭自动填充。无会话或切换应用时辅助函数报错，返回原应用后令牌可用。
- `103a29173` 对照 Laravel Rust v0.3.0 `src/testing/response.rs`，计数失败区分路径不存在、不可计数及数量不符，保留分段字段名。`test_response_assertions` 39 项、`test_response_json_matches` 9 项通过，覆盖空路径、空键、带点键、嵌套结构、重复项和片段。`axum_extractors`、`controller_resource_middleware`、`middleware_exclusions`、`middleware_functions`、`middleware_lifecycle` 共 12 项通过。
- `9835ed0d9` 在数组会话中以三个独立 Cookie 模拟两个账号、三台设备。当前设备因载荷超限保存失败时返回 500，不签发新会话 Cookie，三个原 Cookie 都能读回身份。使用原 Cookie 成功重试后，只有同账号的另一台设备失效。`session_devices` 默认 4 项通过，三库复验的 3 项在这条新用例之前运行。
- `18f6e5b71`、`ac769a101` 的 `session_http` 默认套件 19 项通过。SQLite 的主库与读库使用不同文件，开启 `sticky` 和百分之百回收。路由读取读库标记，主库触发器验证保存先于回收。预验证不增删会话。删除被拒绝时 HTTP 仍返回 200，`session:garbage-collect` 退出 1，移除故障后重试成功并删除过期行。
- `router_groups`、`typed_request_validation`、`implicit_route_model`、`testing_request_attachments`、`test_response_auth`、`test_response_assertions`、`package_assets`、`native_errors_registration`、`session_http`、`validation_password_input` 默认组合共 100 项通过。另验 `auth_assertions`、`testing_request_identity`、`testing_request_cookies`、`request_route_limits` 和 `alignment_http`。默认运行中按环境提前返回的数据库分支另行验收。
- `4013b11f0` 在 `routing_params` 分别验证 `try_on` 即时拒绝非法域名和链式 `get` 启动时报告同一错误。`handler_urls`、`routing_literal_patterns`、`routing_params` 在默认和 MiniJinja 下通过。`typed_form_errors` 以两种顺序交替提交类型化和传统表单，核对错误袋合并与替换、敏感字段排除及下一轮过期。`validation_web` 在数组和 MySQL 会话各 5 项通过。
- `fa4452bdd` 的 `package_assets` 默认 8 项、MiniJinja 11 项通过。直接构造未读取 JSON 的请求，捕获视图后再加载，旧输入仍为空。完整 HTTP 内核下，视图保留普通字段、过滤密码和通配符排除的 PIN，正文优先于同名查询参数。
- `5648fedb7` 为 `session_http` 隔离 MySQL 表前缀。两个测试进程共享同一个 MySQL 8.4.13，各连独立 Redis，开启 `redis` 并要求会话、缓存和请求锁后端实际可用，各 20 项通过。`0b1090301` 的 `test_response_auth` 在 SQLite、MySQL 各 7 项通过。`2050a29c3` 在注册阶段配置加密数据库会话，`session_authentication` 开启 MySQL 后 8 项通过。
- `session_devices` 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 下各通过数组、普通数据库和加密数据库会话三项。`session_database` 在三库分别验证会话写入竞争、删除后旧请求写入、过期回收及载荷上限。MySQL 另验 `typed_session`、`response_session_facades`。以上使用隔离数据库和本机 HTTP 服务。

LR-02：接续已推送的 51b16a6a7。借用型预验证分支仅解析依赖及验证输入，不调用业务处理器。typed_request_validation 增加按值与借用入口 HTTP 204、422 对照及普通提交，待运行。

LR-02：对照 7837d40d8 validation/mod.rs，ValidRequest<T> 按值返回 (T, Request)，原独占借用入口迁至 BorrowedValidRequest<'_, T>。原请求修改依赖保留借用，模型绑定消费者迁至按值。前批 780828f6c 已推送 master。

LR-02：对照 7837d40d8 auth/guard.rs 的 update_password，写入成功后查无用户改为返回完整登出结果；刷新哈希不匹配仍拒绝。native_user_provider 增加停用、重新启用后新旧会话拒绝用例，待三库运行。前批 659091bdb 已推送 master。

LR-02：接续 1c81ee1f2（已推送 master），Context::scope 传递仅能同步操作会话的弱引用；归还请求前撤销，后续借用不复用。扩展 context_session_remains_writable_after_scheduling_cleanup 覆盖子任务写入及旧上下文拒绝，未编译运行。与上游独立存储句柄不同，不能在请求归还后继续写入。

LR-02：7837d40d8 session/mod.rs、auth/guard.rs 的 SessionInternals。新增 of 和 destroy_other_sessions，复用保存成功后的按用户清理；原 SessionGuard 保留更严格的指纹匹配。of 目前要求请求在当前作用域内可借用，与上游可独立持有的会话仍有差异。router_groups 新用例未运行。前批 497763b95 已推送 master。

LR-02：对照 7837d40d8 session/mod.rs 的 flash_keys 与 save，旧、新键列表分别按完整字符串数组解码，异常列表不再部分生效。router_groups 新增两次 HTTP 请求和普通持久字段对照，待运行。前批 9b6461113 已推送 master。

LR-02：7837d40d8 http/redirect.rs、http/flash.rs、session/middleware.rs 将闪存随响应交给 StartSession。公开 session::Flash，Redirect::with、with_input、with_errors 不再提前改会话；会话中间件内侧替换响应时需要显式保留扩展。保留 RedirectResponse::with(request, ...) 即时写入接口。前批 a6c3a6c92 已推送 master。

LR-02：对照 7837d40d8 session/mod.rs 和 session/middleware.rs，公开 session::StartSession 和 SessionSeed，原私有 TestSessionSeed 已替换。测试请求写入同一扩展，StartSession 在加载会话后取出并逐键写入。router_groups 请求头负例及扩展正例待运行。前批 3aa2b75c9 已推送 master。

LR-02：对照 7837d40d8 session/forgery.rs，公开 session::PreventRequestForgery，except 改为消费自身，allow_same_site 改为无参数，use_origin_only 改为 origin_only。应用配置 prevent_request_forgery 三参数入口保持不变。前批 8e711ad9c 已推送 master。

对照 7837d40d8 src/testing/request.rs 的 multipart 和 escape_name，使用带引号的 UTF-8 name，避免 name*。本地保留拒绝控制字符规则并扩展至文本字段。testing_request_attachments 待运行。前批 ed930ad9c 已推送 master。

对照 7837d40d8 src/testing/response.rs 的 logged_in_id：无守卫元数据时使用 USER_ID_KEY，保留本地显式守卫与默认守卫优先级。新增会话快照对照用例，尚未运行，待补未解析守卫的实际 HTTP 证据。前批 367def219 已推送 master。

对照 7837d40d8 src/testing/response.rs 的 form_errors、validation_errors，类型化字段与消息断言不再反序列化无关错误袋，具名表单先要求会话。test_response_assertions 混合来源用例已补，未运行。前批 60d67232e 已推送 master。

对照 7837d40d8 src/testing/json.rs assert_scoped：进入直接子项时把该项记录在父层，空路径 each 覆盖全部项目，first 只覆盖首项。test_response_json_matches 新增真实路由正反场景，待运行。

对照 7837d40d8 src/testing/json.rs difference 和 response.rs：assert_json、assert_exact_json、assert_similar_json 报告首处差异路径与原因；相似比较以排序后位置为准，片段匹配不构造逐项诊断。待运行。

对照 7837d40d8 src/testing/request.rs：from 固定调用时的 Host 或 URI authority，应用启动后使用 app.url 的协议解析相对来源，保留绝对值和后续显式 Referer 覆盖。testing_request_builder 新增三种 HTTP 消费场景，未运行。

对照 7837d40d8 testing/response.rs:730、2112，assert_download 的首个 filename* 解码失败时回退首个 filename，诊断区分缺少响应头、无附件名和实际名称不符。保留引号转义及语言标签支持，PHP 断言不变。test_response_metadata 新增重复参数和三种诊断用例，未执行。

响应头迁移影响：固定 7837d40d8 http/file.rs、http/download.rs 和 storage/web.rs 的原生 File、Download、存储 FileResponse 使用带引号的 ASCII filename，必要时追加 UTF-8 filename*。调用方按参数解析，不能依赖旧的裸文件名字符串；旧响应工厂、FilesystemAdapter 和流式响应工厂仍沿用 filename_header。待真实 HTTP 验证、下载断言及自定义响应头覆盖。

## 处理器签名重定向（开发中）

固定 7837d40d8 的 testing/response.rs 使用 routing/signed.rs::verify。处理器断言改为复用请求入口的严格绝对签名校验并传入断言时钟，拒绝重复签名并区分无效与过期。具名路由旧入口不变。test_response_metadata.rs 增加重复签名与过期诊断，未运行。

### 跨请求写后读取

基点 `52f5bc8da`。对照固定版 `7837d40d8` 的 src/http/middleware/prevent_stale_database_reads.rs 与 tests/session_database.rs，新增可选 PreventStaleDatabaseReads。会话保存默认连接最后修改时间，窗口内设置当前作用域读写路由。数据库会话处理器的连接副本不标记业务写入，避免会话清理产生错误的写库偏好。

待集中验收：读写分离真实 HTTP、数据库会话回收、不同会话隔离、两秒默认及五秒自定义窗口、精确到期、零值禁用、未装配会话与连接错误。

### 动态可信代理

基点 `52f5bc8da`。固定版 `7837d40d8` 的 http/middleware/proxies.rs、pipeline.rs、tests/defaults.rs 对应 try_trust_proxies 和 InvalidProxy。保留既有带掩码的 trust_proxies，新增动态名单入口，解析错误不替换原配置。通配符沿用已验的 3d0c025b 修复，仅信任直连代理。未受信请求在进入中间件前清除六个转发头。

待集中验收：动态名单失败后保留旧策略、IPv4/IPv6、空名单、通配符及缺少对端地址、处理器原始头与有效来源。

### 可信主机名单

基点 `52f5bc8da`，开发中。固定框架 `7837d40d8` 的 http/middleware/hosts.rs、pipeline.rs 与 tests/defaults.rs 对应 TrustHosts::new、only 和全局替换。现有 trust_hosts(patterns, subdomains) 是正则入口，Rust 不支持同名方法按参数数量重载，新增 trust_only_hosts(hosts) 及 replace(TrustHosts::only(hosts))。内核按编辑结果在代理处理后、路由和提前响应前执行全局主机检查，默认保留既有应用域名及动态名单策略。

待集中验收：生产域名、子域与根域、重复 Host、客户端和代理来源、空名单、显式移除和替换、健康检查、local/testing 跳过策略。

### 默认安全响应头

基点 `52f5bc8da`，开发中。固定版 `7837d40d8` 的 crates/http/src/defaults.rs、http/middleware/security.rs 和 tests/defaults.rs 对应全局 SecurityHeaders。按编辑后的全局栈决定是否为提前返回和异常替换响应补头，保留显式值。另从 http::middleware 公开已有 TrimStrings 和 ConvertEmptyStringsToNull。

待集中验收：正常页、404、非法 Host、健康检查、静态文件、显式 DENY、全局移除及 Web 组单独启用。

### 逐次恢复限流

基点 `52f5bc8da`，开发中。对照固定版 `7837d40d8` 的 crates/cache/src/rate_limit.rs、http/middleware/throttle.rs 及 tests/rate_limiting.rs，新增 rate_limit 和 Throttle，保留原固定窗口。按纳秒恢复时间计算额度，使用 Store::compare_and_swap 同步写值和有效期，冲突最多尝试 100 次，多周期拒绝或失败时归还已扣额度。内存与数据库复用 Engine::change，Redis 使用 Lua，故障转移与请求缓存转发。保留既有永久 compare_and_set。认证模型新增带默认实现的 auth_model_type，统一请求和会话用户限流键。

待集中验收：应用冻结时钟、并发、缓存与 Redis、跨模型和跨守卫身份、全局及自定义键、多周期拒绝不扣费、嵌套响应头、业务代码双问号与 HTTP 429、缓存故障。

### 开发服务重启通知

基点 `52f5bc8da`，开发中。固定框架 `7837d40d8` 的 `src/foundation/kernel.rs`、`crates/http/src/view/{mod,reload}.rs` 和 `tests/views.rs` 对应调试 GET 事件流、热开发脚本和 Rust 视图函数。新入口按品牌规范采用 `/_dev/reload` 与 `app:restarted`。复用 EventStream 的 15 秒保活及关停信号；模板、视图函数和资源门面共用 Vite 渲染。

2027-01-02 Windows x64 已完成[实际 HTTP、浏览器重连和服务关停](#rel-v01-vite-reload)。

### 异常来源链截断

基点 `dcdb4adfe`。固定上游 `7837d40d8` 的 `TestResponse::diagnose` 展开错误来源。自定义 Rust 错误可能返回自身，沿用本仓日志快照策略，在重复引用或超过 32 项时标记截断。真实应用 GET /200 加入自引用的共享异常后，故意检查缺失的响应头，确认失败信息包含头名和截断提示。

WSL2 Linux x86_64，Rust 1.95.0，沿用下节守卫命令，响应断言、元数据、JSON 与异常处理四套分别通过 39、14、8、22 项。此批只验证测试诊断，不改变业务异常渲染。

### 响应失败摘要

以 `310723ddb` 为基点，对照固定 `7837d40d8` 的 `TestResponse::summary/status_line/excerpt` 和 `tests/testing.rs`。通用响应诊断与 JSON 解析错误共用状态、重定向目标及正文摘要。HTML 从 `<body` 起算，捕获异常的 HTML 服务端错误省略正文。只限制正文摘要，异常及验证错误另列。首次回归发现 JSON 转义导致中文不可读，恢复单独解码显示 `errors`，不重复打印整份文档。

WSL2 Linux x86_64，Rust 1.95.0，守卫隔离运行 `cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test test_response_assertions --test test_response_metadata --test test_response_json_matches --test exception_handler_fake`，38 + 14 + 8 + 22 项通过。实际 POST /fixture 验证 1999 字节后跨界汉字不被拆分，页头和尾部不进入摘要。三语内容、定向 rustfmt 通过，未计入跨平台或浏览器验收。

### 具名表单失败诊断

2026-12-14，基点 `407a0a10d`。核对 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs` 中 `diagnose` 和 `has_errors`。响应诊断从会话快照的 `errors` 读取所有表单，任一表单含字段时显示错误对象，不再要求重定向或默认包非空。公开签名不变。

WSL2 Linux x86_64、Rust 1.95.0，隔离快照经构建守卫执行 `cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test test_response_assertions --test test_response_metadata`，37 + 14 项通过。应用 HTTP 入口 `GET /flash` 返回 200，故意断言缺失头，确认诊断包含 login 包、字段与错误，不输出旧输入邮箱。三语 HTTP 测试指南同步，未复验浏览器或其他平台。

## 默认测试语言

固定 Laravel Rust v0.1.3 Testing 的实际应用消费者要求最小测试配置可直接分发 HTTP。本仓三语 HTTP 教程也直接使用 `TestApp::create`。此前测试应用只提供环境名，语言中间件及视图服务仍要求有效应用语言。默认夹具现提供 `en`，替换加载器的夹具继续明确配置语言。生产配置未改。

在父提交 `a7bf9e511` 的隔离源码复现 `alignment_http` 8 项和 `api_response` 2 项失败。应用语言修复后，其中 9 项恢复，包括真实 TCP 上的 API 对象和数据库模型序列化。已确认剩余 1 项实际收到 403，但显式 JSON 回调返回 false 仍得到 JSON，属于异常响应优先级。定向隔离重跑时只排除此项，其失败证据保留。TestResponse 的断言、捕获、元数据 47 项通过。

三语文档提取的健康路由示例 3 项均直接运行通过。独立 Artisan 路由列表、范围格式、目标 Clippy（既有基线例外）、三语文档构建和 12 项浏览器检查通过。临时应用目录独立创建并回收。验收文件为 `target/tmp/lr02-json-float-roundtrip/` 下 `baseline-tests.log` 和 `locale-*.log`。

## 显式异常格式优先级

固定 Laravel Rust v0.1.3 的 Errors 文档使用请求协商作缺省处理，并允许回调选择实际响应。现有 `should_render_json_when` 的布尔回调按 PHP 补充基线执行，显式结果优先于默认格式。匹配 API 路由及生效前缀的默认 JSON 和 `ApiResult` 保留。根应用回调已使用 `is_api_request() || expects_json()`，无需改动。使用过仅检查路径的自定义回调时，应使用 `is_api_request()` 判断空前缀下的已匹配 API 路由。[固定 PHP Handler](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Exceptions/Handler.php#L863)

27 项定向回归全部通过。真实 TCP 验证覆盖 API 匹配 401、API 未匹配 404、显式 HTML 与 JSON，以及带 Session 的验证失败按策略选择 302 或 422。父提交失败的异常格式测试恢复。恢复另外两组旧异常回归夹具的语言配置后，异常回调、报告、现成响应、重定向和默认渲染测试均通过。开启 Sanctum 后，API 前缀与 HTTP 对齐的 11 项复验通过。

实际根二进制使用多段 API 前缀，API 404 保留 JSON 包装，Web 404 根据 Accept 返回普通 JSON 或 HTML，SIGINT 退出 0。隔离 Artisan 路由列表、异常 Artisan 消费者、范围格式、目标 Clippy（既有基线例外）、三语内容及站点和 12 项浏览器检查通过。证据保存在 `target/tmp/lr02-exception-json-policy/`。

## 响应读取与重定向目标

对照固定 Laravel Rust v0.1.3 Testing「Redirect assertions」「Header and download assertions」「Inspecting responses directly」及 `TestResponse`。新增 `header`、`text`、`cookie`、`assert_header_present`、`assert_cookie_present`、`assert_json_count_at` 和 `assert_redirect_to`。严格点路径读取数组或对象，旧通配路径入口保留。相对 Location 以当前请求路径为基准，预期的路径按请求来源解析。新断言检查 3xx 状态和 Location，兼容保留旧 `assert_redirect` 可接受的其他状态。未绑定请求的基础响应仅能比较绝对地址。

真实 HTTP 内核测试验证相对及跨源重定向、非文本头、加密和明文 Cookie、删除指令以及响应时间与测试时钟的区别。独立探针验证空路径计数、缺失路径、非集合值、无效 UTF-8 替换及通配符拒绝。61 项回归通过，包括直接提取执行的三语健康路由消费者。实际隔离根二进制 GET 和 HEAD `/up` 均为 200，JSON 正文及 HEAD 空正文通过，SIGINT 后退出 0。实际 Artisan 路由列表、范围格式、目标 Clippy（沿用既有基线例外）、三语正文、站点构建、页面锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-response-accessors/`。

## 会话与验证错误断言

### 会话值和旧输入的严格断言

对照固定 Laravel Rust `7837d40d8` 的 `src/testing/response.rs`，`assert_session_has` 与 `assert_session_has_input` 对 Serde 预期值进行 JSON 比较，区分缺失字段与显式 `null`。单参数 `assert_session_missing` 接受缺失或值为 `null` 的会话字段，`assert_session_missing_input` 要求字段缺失。原生断言在没有会话快照时失败，继续使用请求响应诊断。PHP 比较与可选预期值迁移至对应的 `*_php` 入口，批量断言继续沿用 PHP 比较。

以 `5a045395c` 为父快照，WSL2／Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --test alignment_http --test test_response_assertions`，通过 8 项 HTTP 对齐及 36 项响应断言。真实 Web 路由验证数值与字符串分开比较、显式空值、缺失键和闪存数组的路径访问。PHP 固定夹具的宽松比较和验证错误回归通过。三语站点构建及六次浏览器访问、全工作区格式检查通过，日志位于 `target/tmp/rel-v01-wsl/lr02-session-assertions/`。
运行 `cargo test --locked --offline -p openrust-reverb --test user_auth_contract` 通过 1 项，覆盖请求认证及会话再闪存。夹具显式设置应用语言，并先断言种子请求成功，再读取响应 Cookie。其他迁移的调用点保留在后续套件复验范围。

### 会话快照与验证错误的初始验收

对照固定 Laravel Rust v0.1.3 Testing「Cookies and sessions」「Validation assertions」及 `TestResponse`。新增 `session`、`assert_session_present`、`assert_session_where`、`assert_invalid_in` 和 `assert_invalid_messages`。点路径读取实际捕获的快照，区分缺失和 null。类型谓词只对能够解码的值执行。命名错误包需要至少一项实际错误。片段检查使用默认错误包及 JSON 同名字段优先顺序。该批保留了当时的宽松 Session 比较和旧验证断言签名。

真实 HTTP 内核覆盖实际 Web Session、闪存、嵌套路径、空值、命名错误包、JSON 及错误字段覆盖。61 项测试通过，含编译执行的三语教程 3 项。Web 验证四项最初因旧夹具缺少 locale 返回 500，为夹具显式配置英语后通过。四项另在实际 MySQL 8.4.13 会话驱动串行复验并回收容器。隔离根二进制 GET 和 HEAD `/up` 返回 200，SIGINT 退出 0。实际 Artisan、范围格式、目标 Clippy（沿用既有基线例外）、三语正文、站点锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-response-session/`。

## 渲染异常与报告断言

对照固定 Laravel Rust v0.1.3「Testing errors」和 `TestResponse::error/assert_error/assert_error_where/assert_reported/assert_not_reported/assert_nothing_reported`。内核前置错误和路由中间件经过同一 HTTP 异常装配。测试调用内将原始 `Arc<HttpError>` 附于已渲染响应，源链使用现有有界类型查找。报告继续复用现有请求范围的捕获，保留其筛选与停止行为。生产请求不附加测试错误元数据。旧分支的 TestResponse 没有这些异常入口。

真实 HTTP 内核覆盖包装的付款错误、类型谓词、同一错误的报告、抑制报告仍渲染、成功响应独立报告和仅返回 500 状态。早期回归暴露了路由错误走 Next 的第二入口，新共享函数让两条路径使用同一个捕获边界。默认 44 项通过，含三语示例 3 项与原异常 Fake 回归。实际根应用 Artisan、GET 和 HEAD `/up` 及 SIGINT 退出 0、范围格式、目标 Clippy（沿用既有基线例外）、三语正文、站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-response-exceptions/`。

启用 Sanctum 后另复验 HTTP 对齐和类型异常断言 9 项，均通过。

## 视图值与片段断言

### 视图字段相等与缺失的公开契约

固定 Laravel Rust `7837d40d8` 的 `TestResponse::assert_view_has` 通过 Serde 比较视图自身的 JSON 值，`assert_view_missing` 使用相同的视图数据快照。已接入这两个公开入口，显式 `null` 算作字段存在。PHP 风格的共享数据、宽松比较和模型身份可以通过 `assert_view_has_php`、`assert_view_missing_php` 及模型专用断言检查。`assert_view_equals` 仍可调用同一严格比较逻辑。

以 `8e903bfc2` 为父快照，在 WSL2／Rust 1.95.0 运行 `cargo test --locked --offline -p openrust-framework --test test_response_metadata --test blade_facade`。通过 14 项响应元数据及 7 项 Blade 消费者测试。实际路由覆盖普通响应、嵌套字段、显式空值、创建器与组合器、共享数据、模型和集合身份。全工作区格式、三语站点构建、六次浏览器访问及三语示例编译通过。证据位于 `target/tmp/rel-v01-wsl/lr02-view-assertions/`。

### 视图快照与片段的初始验收

对照固定 Laravel Rust v0.1.3 Testing「View assertions」与 `TestResponse::{assert_view_present, assert_view_where, assert_fragment_is}`。新断言读取实际渲染视图的局部绑定，含创建器、组合器和显式 null。类型谓词通过 Serde 解码。片段名称仅在恰好选中且实际输出一个具名 Blade 片段时记录，缺块依旧输出完整页面。现有 `view_data(Option<&str>)` 和视图共享数据断言保持兼容，固定上游 `view_data(&str)` 和同名 `assert_view_has` 的签名差异继续单列。

27 项回归通过，覆盖实际 Blade、HTTP 视图元数据、片段遗漏回退、组合片段、整页、共享键拒绝、值转换失败及三语文档提取示例。早期验证发现旧 Blade HTTP 夹具缺少 locale，显式配置后恢复通过。实际 Artisan 路由列表 6 条，隔离根二进制 GET 与 HEAD `/up` 返回 200，SIGINT 退出 0。范围格式、目标 Clippy（沿用既有基线例外）、三语站点、3 个页面锚点与 12 项浏览器检查通过。证据位于 `target/tmp/lr02-response-views/`。

### TestResponse 视图数据签名

从 `1c8b7efe7a6c432f3425c245917a6c83c5c6143d` 接续。固定 Laravel Rust v0.3.0 声明 `TestResponse::view_data(&self, name: &str) -> Option<&Value>`，读取视图自身 JSON，支持点路径并保留显式 `null`。OpenRust 原有泛型重载移除，`view_data` 复用渲染时的局部 JSON 缓存和现有点路径规则。原 `Option<&str>` 调用迁到公开的 `view_snapshot`，继续读取原生值及共享数据。旧方法的 `ViewDataKey` 也随泛型签名移除。 [固定上游视图断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/response.rs#L1333-L1438)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test test_response_metadata --test blade_facade`，21 项通过。实际 Blade 和 HTTP 验证独立参数生命周期的公开函数签名、点路径借用、显式空值、共享数据边界、原生模型及片段。缺视图或键时，JSON 读取返回 `None`，快照按原契约让测试失败。三语相同示例通过最低工具链编译。三语站点构建及两种部署前缀共 12 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/view-data-tests.log`、`view-data-doc-snippet.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/view-data-v030-docs.log`。macOS 本机及 REL-V01 复验仍开放。

2026-12-14，交付提交 `df2fd27d9453e881f6492126b28b9a61d668cd03` 已推送，`git ls-remote --exit-code origin refs/heads/master` 返回同一提交。

## 结构化 JSON 断言

对照固定 Laravel Rust v0.1.3 Testing「JSON assertions」、`TestResponse::assert_json_matches` 以及 `AssertableJson` 的 13 个断言和读取入口。沿用响应 JSON 解码缓存和原生点路径。根和每个子范围均核对直属对象键或数组索引，`etc()` 只影响当前层；类型谓词按 Serde 读取。回归确认旧解码入口拒绝 null 和 false。新入口允许这两个合法根值，旧入口保持原行为，即使新入口已缓存该值。

旧 `testing::AssertableJson<'_>` 和 `assert_json_with` 的可变闭包及原有规则保持，新入口使用借用响应值的 `testing::json::AssertableJson<'_>`。上游从 `testing` 直接导出同名拥有型类型，此处保留显式子模块路径以兼容现有调用。

52 项回归通过（含三语文档实际执行 3 项）。实际 HTTP 内核验证计数、缺失、显式 null、类型谓词、列表和对象范围、额外键、空集合及无效 JSON。实际 Artisan 路由列表、根二进制 GET 和 HEAD `/up` 及 SIGINT 退出 0、范围格式、目标 Clippy（沿用既有基线例外）、三语站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-json-matches/`。

#### 原生 JSON 断言的公开类型

从 `45c688de7acb0d28a7b40fe92318a3018ca37125` 接续 Laravel Rust v0.3.0。原生 `assert_json_matches` 需要从 `testing` 导入无生命周期参数的 `AssertableJson`，才能直接复用上游的具名断言函数。影响范围为显式标注测试断言类型的 Rust 消费者。原生子模块仍导出同一类型并移除类型上的生命周期参数，PHP 风格的可变断言类型迁移到 `testing::PhpAssertableJson`。 [固定上游导出](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing.rs#L50) · [固定上游断言类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/json.rs#L282)

原生闭包各层共享响应已解码的 JSON，`first` 和 `each` 直接使用实际键，保留含点及空键。首轮应用夹具的 `app.get` 解析到本仓容器方法，已在回归和三语示例中显式使用 `MakesHttpRequests::get`。

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test test_response_json_matches --test test_response_assertions --test test_response_errors`，45 项通过。实际 HTTP 消费者验证具名回调、根与嵌套范围、字面键、缺失与错误诊断，以及 PHP 风格可变回调和手动构造入口。三语同一示例通过最低工具链编译。macOS 本机与 REL-V01 复验仍开放。测试及示例日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/assertable-json-tests-final.log` 和 `assertable-json-doc-snippet.log`。

三语测试文档和升级指南的内容与站点构建均通过，根路径及 `/docs/` 下共 12 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/assertable-json-v030-docs-final.log`。

2026-12-14，交付提交 `eef29ef58bac7a9a9460ec05d623d857d0f94053` 已推送，`git ls-remote --exit-code origin refs/heads/master` 返回同一提交。

## 会话认证与状态码断言

对照固定 Laravel Rust v0.1.3 Testing「Authentication assertions」及 `TestResponse::{assert_authenticated, assert_guest, assert_authenticated_as, assert_status}`。上游直接读取会话身份键。项目支持命名守卫，测试响应记录本请求选定守卫或配置默认守卫的真实会话键，不再解析用户，也不读取令牌守卫的内存身份。严格比较身份 JSON 值，受保护的 Web 会话缺失时断言失败。状态码通过 `http::IntoStatusCode` 支持现有类型和整数，保留状态码比较语义。

54 项回归通过，含实际执行的三语示例 3 项。正常 Web 内核和默认 CSRF 检查覆盖无令牌 419、会话及令牌回传、未知身份 401、登录、同一 Cookie 后续请求、退出、命名守卫、标识前导零及无会话 API。用户查询和会话断言先在 SQLite 通过，又用独立 MySQL 8.4.13 通过相同登录退出契约，测试容器已回收。目标 Clippy（沿用既有基线例外）、范围格式、三语正文和站点锚点、12 项浏览器检查、实际 Artisan 路由列表、根二进制 GET/HEAD `/up` 和 SIGINT 退出 0 均通过。证据位于 `target/tmp/lr02-response-auth/`。

### 原生会话登录标识断言

固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestResponse::assert_authenticated_as` 接受原生 `Authenticatable`，并比较 `auth_id()` 序列化后的 JSON 值。OpenRust 接入该签名，命名守卫继续使用本次请求所选的会话键。旧认证接口的 trait 对象迁移到 `assert_authenticated_as_legacy`。

WSL2 Linux x86_64／Rust 1.95.0 基础框架三组套件通过 12 项。实际 HTTP 验证前导零标识、错误标识和类型、访客、无会话 API、会话 Cookie 回传以及命名守卫。MySQL 8.4.13 与 PostgreSQL 18.7 复验同一原生登录及测试身份消费者，共通过 10 项。三语站点构建和 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-native-login-assertion/`。

启用 `inertia,sanctum` 的会话认证和 Inertia 表单套件共通过 10 项。范围格式和 Git 差异检查通过。macOS 本机与 REL-V01 最终组合待平台验收。

## 失败的响应正文流

对照固定 Laravel Rust v0.1.3 `TestResponse::assert_body_failed`、测试请求的 `read_body` 和「Streamed responses」的实际示例。启用 `TestApp::with_body_failure_capture(true)` 后，真实内核的流失败保留部分正文及错误。释放未经确认的响应会令测试失败，已在展开其他错误时保留首个失败。大小和时间上限仍返回请求错误。现有 `TestApp::call` 与 `TestResponse::from_base_response` 默认返回正文流错误，沿用既有调用方依赖的行为。固定上游原生测试请求则默认捕获流失败。

首轮触及 32 GB 停线并退出 75，未计为验收。持锁清理释放 58,617,827,328 字节后从同一隔离快照复验，23 项通过。覆盖原默认模式、实际应用流的部分正文、应答及未应答错误、已有 panic、后续请求、隔离和上限。三语示例直接编译运行，实际 Artisan 路由列表、根 HTTP 的 GET/HEAD `/up` 及 SIGINT 退出 0、目标 Clippy（沿用既有例外）、范围格式、站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-body-failures/`。

### 响应流失败诊断

固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的测试请求 `read_body` 在默认请求入口保留已收到的正文，`TestResponse::diagnose` 在断言失败时带上流错误。OpenRust 的 `MakesHttpRequests` 已默认保留部分正文，本批把捕获的流错误接入共用响应诊断。开发者文档同时说明直接 `TestApp::get`、`TestApp::call` 的捕获配置和 `assert_body_failed` 的确认方式。

WSL2 Linux x86_64／Rust 1.95.0 基础框架六组套件通过 19 项。真实 HTTP 验证原生请求的 JSON 读取失败同时报告已收到的正文和原始流错误，Head 断言在确认流错误后仍报告中断原因。部分正文、超限、超时和重试请求回归通过。三语站点构建和 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-stream-diagnostics/`。

启用 `inertia` 后，异常响应、Head 及原生测试请求三组套件通过 9 项。范围格式与 Git 差异检查通过。macOS 本机与 REL-V01 最终组合待平台验收。

## 借用视图的 JSON 数据

对照固定 Laravel Rust v0.1.3 的 `TestResponse::view_data(&str) -> Option<&Value>`。同一入口接受字符串点路径，返回视图自身的 JSON 数据引用。现有 `Some(key)` 与 `None` 调用继续返回原生 `ViewValue` 快照。Rust 用类型化键分派同时支持两种返回类型。非视图、缺失键及无法序列化的投影返回 `None`；显式 null 仍是已提交值。

实测发现视图绑定的模型原生对象绑定到所属应用作用域，渲染后无法重新序列化。最终从测试任务向阻塞渲染传入捕获标识，在模型和服务投影原有授权范围内创建局部 JSON 快照。生产渲染不执行这项测试序列化；原生视图对象的作用域限制仍生效。类型断言和视图读取共用该快照。

61 项回归通过，覆盖创建器、组合器、模型和集合只读投影、共享键、显式 null、非视图、旧快照与三语实际教程。实际 Artisan 路由列表、根二进制 GET/HEAD `/up` 和 SIGINT 退出 0、目标 Clippy（沿用既有例外）、范围格式、三语站点锚点与 12 项浏览器检查通过。证据位于 `target/tmp/lr02-view-data/`。同名 `assert_view_has` 的后续迁移见[视图字段相等与缺失的公开契约](#视图字段相等与缺失的公开契约)。Head／Inertia 按各自契约继续核对。

## 按处理器断言重定向

对照固定 Laravel Rust v0.1.3 Testing「Redirect assertions」。`assert_redirect_to_route(handler, params)` 使用已登记处理器的类型标识和当前响应的 URL 生成器。保留原来按路由名传参的语义。按处理器检查签名的入口为 `assert_redirect_to_signed_handler(handler, params)`，复用真实签名校验、应用时钟及目标比较。旧 `assert_redirect_to_signed_route(name, params, absolute)` 保留显式绝对／相对模式。Rust 同一个固有方法只接受一个参数数量，两个签名各保留清晰入口。

59 项回归通过，覆盖绝对与相对 Location、处理器缺失和重复注册、路由参数不符、签名有效及到期、原有名称和动作断言、签名回访、现有重定向和三语示例。真实 TCP 的处理器 URL 测试覆盖签名链接与 Artisan 命令。独立根应用的 Artisan、GET/HEAD `/up` 与 SIGINT 退出 0、目标 Clippy（沿用既有例外）、范围格式、三语锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-response-redirect-handler/`。

### 处理器签名重定向契约

复核固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`。在 `924f91aa4772b73545177be7e42467ea03982ee5` 上，将两参数处理器入口迁移到 `assert_redirect_to_signed_route(handler, parameters)`，将原三参数调用迁移到 `assert_redirect_to_named_signed_route(name, parameters, absolute)`。具名入口继续支持绝对和相对模式，也可传入 `None` 仅检查签名。两处用途的仓内调用与三语示例一并迁移。处理器入口按产生该响应的请求 URL 解析 Location，用应用时钟验证绝对签名，再移除原始查询中的 `expires` 和 `signature` 字段后比较完整目标，保留其他字段的编码、顺序和重复键。

WSL2 Linux x86_64、Rust 1.95.0，使用构建守卫执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test test_response_metadata --test handler_urls`，16 项通过。覆盖实际内核的目录相对 Location、重复查询键的保留和顺序不匹配、签名过期、具名签名和现有重定向断言。TCP 与 Artisan 消费者覆盖生产签名链接生成及回访。三语站点构建、两种挂载路径的 6 项浏览器检查、作用域格式及 Git 差异检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-signed-route-assertion/`。macOS 本机及最终特性组合留待对应平台验收。

### 处理器与具名路由断言的公开签名

从 `d1b59a1e211887945bdd5c232ae3acd0a8b5a2d5` 接续 Laravel Rust v0.3.0。`assert_redirect_to_route` 采用 `H: RouteHandler<Arguments>` 和 `impl RouteParams`，支持向库的泛型辅助函数传入上游声明的处理器类型。移除本地 `RedirectRoute` 及其重载标记。原具名调用迁至 `assert_redirect_to_named_route`，沿用请求作用域内的 URL 生成器和原有位置比较。处理器和签名入口继续通过已登记处理器查找路由。 [固定上游处理器断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/response.rs#L473-L501)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test test_response_metadata --test handler_urls --test testing_request_cookies`，22 项通过。实际 HTTP 和 Artisan 覆盖处理器泛型调用、具名路由、参数不匹配、缺少或重复处理器登记、签名与过期、客户端 Cookie 回传。三语同一示例通过最低工具链编译，三语站点构建及 12 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/route-assertion-tests.log`、`route-assertion-doc-snippet.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/route-assertion-v030-docs.log`。macOS 本机和 REL-V01 仍待复验。

2026-12-14，交付提交 `a42a5d32d821eeaad682d52f95a170c13b7065ad` 已推送，`git ls-remote --exit-code origin refs/heads/master` 返回同一提交。

### 无参数重定向断言

固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs` 和 Testing 文档将 `assert_redirect()` 定义为 3xx 且含可读取的 Location，并在认证、上传和模型应用测试直接调用。旧版 `origin/v0.x` 的 `vendor/openrust/framework/src/testing/response.rs` 提供状态和响应头检查。当前框架复用 `status.is_redirection()`、`header("location")` 及响应摘要，让通用断言、目标断言和签名断言共用状态与头字段门禁。

将仓内断言目标的 `assert_redirect(Some(target))` 调用迁移到 `assert_redirect_to(target)`，验证地址头但允许 201 状态的用法可分别调用 `assert_created()` 和 `assert_location(target)`。`assert_redirect(None)` 迁移到无参数入口。后续继续核对重定向回访、会话错误与子串断言的上游参数契约。

在 WSL2 Linux x86_64／Rust 1.95.0 使用构建守卫运行 `cargo test --locked --offline -p openrust-framework --no-default-features --test test_response_metadata --test handler_urls --test alignment_http --test exception_handler_fake --test native_errors_registration`。42 项实际运行通过，另 8 项 MySQL／Redis Worker 用例因连接变量未配置而提前返回。实际 HTTP 覆盖 300 携带 Location、201 携带 Location、302 缺 Location、不可读的 Location，以及既有认证异常、签名和回访入口。签名链接的真实 TCP 和 Artisan 消费者通过。三语构建、两种挂载路径的 6 项浏览器检查与差异检查通过。证据见 `target/tmp/rel-v01-wsl/lr02-redirect-status/`。

首次启用 Inertia 的编译因隔离 ext4 验收卷空间不足退出。对独占目录中的 `openrust-framework` 编译产物先执行 Cargo 清理预览，确认范围后清理并复核 Cargo 锁 inode。验收卷可用空间由 518,279,168 字节增至 5,283,495,936 字节，日志与源码快照保留。

重跑 `cargo test --locked --offline -p openrust-framework --no-default-features --features inertia --test inertia_errors --test inertia_validation` 后实际通过 7 项，覆盖表单错误、会话错误包、资源版本复载和异常重定向。macOS 本机与 REL-V01 最终组合待平台验收。

### 重定向回访与验证字段

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`src/testing/request.rs`、`tests/testing.rs` 以及 Testing 的回访示例。旧版 `origin/v0.x` 的 `vendor/openrust/framework/src/testing/response.rs` 提供状态和响应头检查。当前实现从测试分发记录实际发送的 Referer，缺少 Referer 时给出 `TestRequest::from` 用法，回访目标按原请求地址比较。生产重定向仍通过现有前页解析。子串断言采用 `&str`、区分大小写，允许空子串匹配已验证的 Location。

`assert_redirect_back_with_errors(&[...])` 和 `assert_redirect_back_without_errors()` 共用单参数 `assert_invalid(fields)` 与 `assert_valid(fields)`。这些方法合并默认表单和 JSON 正文的字段集合，点号保留字段名语义。空字段切片分别要求至少一项、以及没有任何错误。旧错误位置与消息匹配迁至 `assert_invalid_at` 和 `assert_valid_at`，具名回访错误使用 `assert_redirect_back().assert_session_has_errors(...)`。仓内调用与三语示例同步迁移。

WSL2 Linux x86_64／Rust 1.95.0 通过构建守卫运行 `cargo test --locked --offline -p openrust-framework --no-default-features --test test_response_assertions --test test_response_metadata --test testing_request_builder`，52 项通过。实际 HTTP 覆盖 `.from()`、手工 Referer、来源缺失、异源与错误跳转、默认和具名错误包、非 JSON Content-Type 的可解码正文、字面点号及子串空值。三语站点构建、两种挂载路径的 6 项浏览器检查与差异检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-redirect-back/`。停线恢复使用守卫持锁清理，Windows 项目盘实际释放 7,566,458,880 字节，WSL 验收卷实际释放 11,329,773,568 字节。

同一源码启用 `inertia` 后运行 `cargo test --locked --offline -p openrust-framework --no-default-features --features inertia --test inertia_errors --test inertia_validation`，7 项通过，覆盖表单错误、会话错误包和异常重定向。macOS 本机与 REL-V01 最终组合留待平台验收。

### 响应头精确值与存在性

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`tests/testing.rs` 与 Testing 的响应头章节。旧版 `origin/v0.x` 的 `vendor/openrust/framework/src/testing/response.rs` 同样以 `HeaderValue::to_str` 检查精确文本。当前 `assert_header(name, value)` 和 `assert_header_contains(name, text)` 接收字符串切片，使用 `header` 读首个头值。头名称按 HTTP 规则忽略大小写，下划线和连字符分别寻址，值保留大小写。可读取的头支持空子串。存在断言读 HeaderMap，缺失断言检查可读取值，非 ASCII 头可通过两项检查。

将 `assert_header(name, None)` 迁移到 `assert_header_present(name)`。精确文本入口替换 `HeaderExpectation`，多候选头断言可根据需要用 `header` 自行检查，原始字节可从 `headers()` 读取。预验证成功断言复用精确值比较，继续要求标记为 `true`。

WSL2 Linux x86_64／Rust 1.95.0 使用构建守卫运行 `cargo test --locked --offline -p openrust-framework --no-default-features --test test_response_assertions --test test_response_metadata --test exception_handler_fake --test response_header_builders`。64 项实际通过，另 8 项 Worker 用例因缺少 MySQL／Redis 连接配置提前返回。实际 HTTP 覆盖带有空值、UTF-8、不可读字节、不同分隔符、重复值的响应头，同时验证响应构建器、预验证、断言诊断及真实 Artisan 异常回归。三语站点构建及两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-response-headers/`。

启用 `inertia` 运行 `cargo test --locked --offline -p openrust-framework --no-default-features --features inertia --test inertia_http --test inertia_errors --test inertia_validation`，15 项通过，覆盖缓存和 ETag、局部重载、表单与错误响应头。范围内的格式和 Git 差异检查通过。macOS 本机与 REL-V01 最终组合待平台验收。

### 204 空正文断言

固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`tests/testing.rs` 和 Testing 状态章节规定 `assert_no_content()` 要求 204 和零字节正文。旧版 `origin/v0.x` 提供通用状态断言。复查固定框架的 `IntoStatusCode` 入口、24 个具名状态断言及 2xx、4xx、5xx 边界，本地入口已由状态消费者覆盖。

迁移旧可选状态参数。需要对其他状态检查空正文时使用 `assert_status(status).assert_content("")`。`assert_successful_precognition` 使用同一 204 空正文条件后检查成功标记。框架的闪存响应与 AI 扩展的本地 HTTP 消费者同步迁移。

首轮用路由夹具发送带正文的 204 时，HTTP 内核按状态清除了正文。保留这条实际 HTTP 验收，并用公开的 `TestResponse::from_base_response` 捕获未经内核清理的响应，逐一拒绝普通文本、空格和 `0`。空正文的 200 也会拒绝。WSL2 Linux x86_64／Rust 1.95.0 通过构建守卫运行 `cargo test --locked --offline -p openrust-framework --no-default-features --test test_response_assertions --test native_response_flash --test exception_handler_fake`，49 项实际通过，另 8 项 Worker 因 MySQL／Redis 连接配置缺失提前返回。三语站点构建和两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-no-content/`。

`cargo test --locked --offline -p openrust-ai --test live native_responses_websocket_uses_the_named_connection -- --exact` 通过本地 HTTP 路由及回环 WebSocket 服务验收迁移后的 204 断言。范围格式与 Git 差异检查通过。macOS 本机与 REL-V01 最终组合待平台验收。

### 正文原文、HTML 转义与顺序断言

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`tests/testing.rs` 的 Blade 转义示例及 Testing 文档。旧版 `origin/v0.x` 的响应测试类型未提供对应入口。当前 `assert_see` 和 `assert_dont_see` 同时匹配原文与项目 HTML 转义器生成的文本，HTML 专用断言逐字匹配。顺序断言选取最早命中并越过完整匹配，因此重复文本需要独立命中，`0` 也参与比较。三个显式转义入口接续旧批量处理与 PHP 对照夹具，仓内调用和三语示例已迁移。

WSL2 Linux x86_64／Rust 1.95.0 基础框架 15 个定向套件实际通过 130 项，另有 10 项 MySQL／Redis 用例在缺少测试连接时提前返回。实际响应覆盖原文、转义、严格 HTML、最早匹配、零字符和重复字符，并复验认证、错误报告和真实 Artisan 调用。Vite HTTP 夹具首轮缺少显式应用语言，补配后该套件 7 项通过。三语构建与两种挂载路径的 6 项浏览器检查通过。证据位于 `target/tmp/rel-v01-wsl/lr02-response-text/`。

启用 `openrust-framework/inertia` 的根应用及 Chat、Horizon、Pennant、Pulse、Telescope 组合实际通过 93 项。覆盖根应用 HTTP 与 Artisan、Inertia 表单和错误响应、Chat 全部随包语言的页面、Horizon 页面、Pennant Blade 与 Telescope HTTP 客户端错误入口。Telescope 的 3 项外部数据库用例提前返回，Horizon 的 Redis 拓扑用例按夹具标记忽略。Horizon 的错误测试补配应用语言，Telescope 的调用归属夹具拆开调用与等待后通过。范围格式与 Git 差异检查通过，macOS 本机和 REL-V01 最终组合进入平台验收。

### 严格 JSON 比较与根计数

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`src/testing/json.rs` 以及 Testing 的 JSON 章节。旧版 `origin/v0.x` 提供完整 JSON 比较。上游方法名现复用仓内已验证的严格实现。`assert_json` 递归比较子集并按位置匹配数组前缀。`assert_exact_json` 保留数组顺序。`assert_similar_json` 递归忽略数组顺序并保留重复项。三者接受可序列化值，区分标量、对象和数组。`assert_json_count(count)` 检查根集合，字段使用 `assert_json_count_at(path, count)`。

PHP 对照夹具的宽松比较、完整比较、相似比较和通配路径计数迁至四个带 `_php` 后缀的入口。已有严格入口继续委托统一实现。认证缓存重置与 Chat 调用迁移到固定上游的子集和路径计数入口，三语示例同步迁移。响应 JSON 读取签名、片段、缺失和结构断言继续按所属批次核对。

WSL2 Linux x86_64／Rust 1.95.0 的基础框架 7 个定向套件实际通过 79 项。另有 8 项 Worker 因缺少 MySQL／Redis 测试连接提前返回。覆盖实际 HTTP 的数组前缀、类型、数字键、根标量、null、false、重复项、无效 JSON、序列化失败及根和字段计数，保留 PHP 夹具回归。三语站点构建与两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-comparison/`。

启用 `openrust-framework/inertia` 的框架与 Chat 组合通过 9 项，覆盖 Chat 归档消息计数与随包语言页面、API 模型与集合，以及 Inertia 会话闪存和导航。范围格式与 Git 差异检查通过。macOS 本机和 REL-V01 最终组合进入平台验收。

### JSON 片段与路径缺失

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`src/testing/json.rs`、`tests/testing.rs` 和 Testing 的 JSON 片段说明。旧版 `origin/v0.x` 只有完整 JSON 比较。当前原生片段与缺失断言在同一个 JSON 节点上使用严格子集比较，按数组位置和标量类型匹配。缺失断言报告命中的路径。路径缺失按具体字段与索引查找，显式 null 算作存在。

原 PHP 逐键片段、缺失参数和通配符路径保留为显式 PHP 入口，固定 PHP 对照夹具同步迁移。原生批量片段与批量路径交给同一套严格规则，三语文档已更新。

WSL2 Linux x86_64／Rust 1.95.0 的基础框架实际通过 61 项。另 8 项依赖 MySQL 或 Redis 的 Worker 用例因缺少测试连接提前返回。应用 HTTP 回归验证同节点匹配、跨节点拒绝、数组前缀、可序列化结构、标量、错误路径、空路径、显式 null 和无效 JSON。三语站点构建和两种挂载路径的 6 项浏览器检查通过。验收日志在 `target/tmp/rel-v01-wsl/lr02-json-fragments/`。

启用 `inertia` 后，JSON 断言和 Inertia 导航套件通过 8 项，覆盖会话闪存及导航响应。范围格式与 Git 差异检查通过。macOS 本机和 REL-V01 最终组合待平台验收。

### JSON 字段值与类型化谓词

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`tests/testing.rs` 和 Testing 的字段断言示例。旧版 `origin/v0.x` 未提供点路径谓词。当前值比较接收任意 `Serialize` 预期，通过具体点路径定位值并保留 JSON 类型。谓词接收反序列化后的值，路径缺失和类型不符会在执行谓词前失败。显式 null 可作为 `Option<T>::None` 验证，空路径定位响应根。

原 PHP 通配路径及缺失值回退移到 `assert_json_path_php` 和 `assert_json_path_where_php`。固定 PHP 对照夹具保留原规则，HTTP 错误诊断消费者按字段类型迁移。

WSL2 Linux x86_64／Rust 1.95.0 的基础框架 11 个定向套件实际通过 92 项。另有 8 项 Worker 因缺少 MySQL／Redis 测试连接提前返回。验证覆盖实际 HTTP 的根值、字段类型、显式 null、缺失字段、谓词拒绝、反序列化失败和非法 JSON，并复验 HTTP 及 Artisan 的错误报告。三语站点构建与两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-path-values/`。

启用 `inertia` 后，JSON 断言与 Inertia 错误响应套件通过 9 项。范围格式与 Git 差异检查通过。macOS 本机和 REL-V01 最终组合待平台验收。

### JSON 结构断言

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/response.rs`、`src/testing/json.rs`、`tests/testing.rs` 和 Testing 的结构断言示例。`assert_json_structure` 和 `assert_exact_json_structure` 接收可序列化的规则。命名字段要求对象键存在，`*` 对数组元素或对象值递归，`null` 规则接受当前位置的任意值。精确模式检查未声明通配符层级的额外对象键，并继续检查通过通配符到达的子对象。

PHP 键类型转换、嵌套 JSON 字符串解码及显式数据覆盖继续由 `assert_json_structure_with_data` 和 `assert_exact_json_structure_with_data` 提供。固定 PHP 对照夹具迁移至这两个入口，三语开发者文档说明迁移方法。

WSL2 Linux x86_64／Rust 1.95.0 基础框架的四个定向套件通过 71 项，含用 MySQL 8.4.13 和 Redis 7.0.15 单独补跑的 8 项真实 Artisan Worker 测试。实际 HTTP 覆盖嵌套规则、对象与数组通配、数字键、显式 null、无效 JSON、缺少字段及额外字段路径。三语站点构建和两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-structure/`。

启用 `inertia` 的 JSON 断言及错误响应套件通过 10 项。范围格式与 Git 差异检查通过。macOS 本机和 REL-V01 最终组合待平台验收。

### 读取完整 JSON 响应

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestResponse::json`、`tests/testing.rs` 的无效响应诊断和 Testing 文档的邀请链接读取例。固定上游的 `json()` 直接返回完整的 `serde_json::Value`，包括 `null`、`false` 等根标量。无效正文的失败诊断包含状态、重定向位置或正文摘录。原 `origin/v0.x` 和 OpenRust 的类型化错误返回迁移至 `try_json::<T>()`，原生断言和成功读取共享响应 JSON 缓存。

WSL2 Linux x86_64／Rust 1.95.0 下，根应用、框架及 AI、AI 网关、Horizon、Pulse、Reverb、Scout、Socialite、Telescope 的 687 个测试目标通过 `cargo check --locked --offline --keep-going --tests`，启用了框架的 Inertia 与 Sanctum 和根应用的 Inertia。三语文档构建和两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-read/`。

基础框架的 `test_response_json_matches`、`test_response_assertions` 和 `alignment_http` 共通过 51 项。实际 HTTP 覆盖对象和根标量读取、类型不符与无效正文的解析错误、重定向诊断和原有 PHP JSON 断言。

启用 `inertia` 的 JSON、错误响应和表单验证套件共通过 14 项。范围格式及 Git 差异检查通过。macOS 本机和 REL-V01 最终组合待平台验收。

## Cookie 与下载名称断言

对照固定 Laravel Rust v0.1.3 的 TestResponse Cookie 与下载断言。新增 `assert_cookie(name, &str)` 和 `assert_download(&str)` 调用形式。直接传字符串时，Cookie 必须由当前响应写入且有效，值经现有 Cookie 与加密读取机制取得。下载断言从实际附件响应解析名称，优先采用有效的 UTF-8 `filename*`，并识别引号中的分号和转义。原有 `Some(&str)` 和 `None` 调用延续各自的值校验与存在性语义，`assert_plain_cookie` 保持原入口。

默认组合 68 项通过。路由缓存部署子夹具由父测试启动，直接运行标记为忽略。另有 Sanctum 21 项和从三语文档提取执行的 3 项通过。真实内核覆盖加密、明文、有时效及移除的 Cookie，以及实际文件下载、Unicode 名称、内联响应和错误名称。实际 Artisan 路由列表、根应用 GET 与 HEAD `/up`、SIGINT 退出 0、范围严格 Clippy、三语站点锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-cookie-download-assertions/`。

### Cookie 和下载断言的公开签名

从 `998b0bdd929840d719062b28d466b9cfc45c2583` 接续 Laravel Rust v0.3.0。`assert_cookie` 和 `assert_download` 使用具体 `&str` 参数，测试消费者可以把它们绑定为上游签名的函数指针。`status` 和 `headers` 可用于 `const fn`。旧可选参数调用分别迁至 `assert_encrypted_cookie` 和 `assert_download_php`，继续支持强制解密、附件首个参数和仅检查存在的场景。原生附件断言复用已有文件名解析，包括对带语言标记的 UTF-8 扩展参数和引号转义的支持。 [固定 Cookie 断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/response.rs#L106-L205) · [固定下载断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/response.rs#L711-L742)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework --test test_response_metadata --test native_file_response --test generated_download --test testing_request_cookies --test alignment_http --test request_route_limits`。42 项通过，覆盖真实 HTTP 的有效及删除 Cookie、加密回传、Tower 层、流式文件、Unicode 下载和错误文件名。首轮具名绑定测试误用 PHP 的单引号去除规则，按固定原生解析保留字面单引号后复验通过。三语示例通过最低工具链编译，三语站点构建及两种部署前缀的 12 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/response-cookie-download-tests-final.log`、`response-cookie-download-doc-snippet.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/response-cookie-download-v030-docs.log`。macOS 本机与 REL-V01 复验仍开放。

2026-12-14，交付提交 `f1ad9c64c78ab088eb758cfcde637eb7e75a9993` 已推送，`git ls-remote --exit-code origin refs/heads/master` 返回同一提交。

### Cookie 删除断言与回传时间

以 OpenRust `ff6464da758818c77bf1371234e5138fbb5504f9` 为父快照核对固定 Laravel Rust `7837d40d8` 的 `TestResponse::removes`、`has_expired`、`assert_cookie_expired` 及测试请求回传。删除断言使用响应接收时间。现有 `assert_cookie_not_expired` 和回传请求使用应用的测试时钟。非正数 Max-Age 立即删除，正数 Max-Age 覆盖 Expires，单独的 Expires 在超出指定时间后失效。缺少头和显式删除各有断言入口。

在 WSL2 Linux x86_64、Rust 1.95.0 上运行 `cargo test --locked --offline -p openrust-framework --test test_response_metadata --test testing_request_cookies --test session_authentication`，通过 25 项实际回归，MySQL 条件用例未连接数据库。HTTP 消费者覆盖绝对与相对到期、等于边界和超过边界、测试时钟推进后的断言失败、空 Cookie、加密回传及重定向删除。SQLite 会话认证、三语站点构建及 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-cookie-assertions/`。macOS 本机和 REL-V01 待平台验收。

## 应用实例的 GET 测试请求

从 `9a5f59d3df95fbc8250295e6dcdda30a3d3a4d76` 接续。固定 Laravel Rust v0.3.0 从 `MakesHttpRequests` 向 `Application` 提供 `app.get(...).await`。OpenRust 原有同名容器固有方法优先参与方法解析，使上下游调用形态不同。应用实例命名解析迁移至 `Application::make_named`，沿用 `make_with_named` 的命名并保留 `ServiceKey` 和原异步解析路径。门面调用继续经 `App::get` 访问。迁移影响覆盖框架、Artisan 和扩展测试调用点。 [固定测试请求](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/request.rs#L22-L95)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework -p openrust --test testing_request_builder --test test_response_json_matches --test starter_testing --test deferred_lifecycle --test container_process`。32 项 Rust 测试和 16 项独立 Artisan 进程检查通过。实际应用覆盖 GET 正常与流失败、启动时服务解析、并发延迟 Provider、命名服务及作用域。首轮编译发现 `factory_named` 仍调用旧入口，迁移后通过。三语相同 HTTP 示例通过最低工具链编译，站点构建和 30 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/application-test-get-tests-final.log`、`application-test-get-doc-snippet.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/application-test-get-v030-docs.log`。

同一环境执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework -p openrust --test environment_file --test environment_lifecycle`，35 项通过，含真实 Artisan 的环境文件与配置缓存检查。使用 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-webhook-client -p openrust-webhook-server -p openrust-cashier -p openrust-horizon -p openrust-pay -p openrust-framework --test provider --test factories --test configuration --test protocol --test sms_manager --test sms_vonage`，64 项通过。短信独立 Worker 由父用例启动，Horizon 的专用 Redis 8 用例继续按其专项执行。扩展首轮链接时 WSL2 镜像空间耗尽，持锁回收八个旧测试程序后重跑。支付回调夹具缺少 `app.locale`，补齐后 204 和失败路径均通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/application-test-get-extensions-verified.log` 和 `application-test-get-environment.log`。macOS 本机与 REL-V01 复验仍开放。

2026-12-14，交付提交 `9e23b0cad9dc63e140b1370b5c4e0e9d1242b13c` 已推送，`git ls-remote --exit-code origin refs/heads/master` 返回同一提交。

## 应用级测试请求的构建与分发

对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/testing/request.rs` 与 Testing「Making requests」。`MakesHttpRequests` 为应用提供按方法构建请求、请求头、Bearer 令牌、来源地址、指定对端 IP、JSON、URL 编码表单和原始正文。由于 `Application::get` 已是容器服务解析入口，显式使用 `MakesHttpRequests::get(app, uri)`；其余方法可在应用上直接调用。默认相对 URL 使用应用设置，Host 头可选另一来源，模拟对端为 127.0.0.1，请求标记同源。预设来源页按最终请求的来源解析。

`TestApp::call` 与新构建器使用同一内核、请求终止和响应捕获。原调用保留返回 `Result`、未设置对端及默认返回正文流错误的行为。新构建器的 `await` 返回 `TestResponse`，也提供 `send().await` 处理分发失败；部分正文流错误可断言。Cookie 回传、Session 种子、模拟身份、附件及跟随重定向留作后续独立验收。

默认组合 17 项、Sanctum 12 项及直接提取执行的三语文档示例 3 项通过。内核回归覆盖连接 IP 与转发头、Host 覆盖、绝对及相对 URL、端口、查询尾部斜杠、来源地址、并行请求、正文与 CSRF 419。真实 Artisan 路由清单及实际二进制的 GET、POST、PUT、PATCH、DELETE 和跨站请求通过，GET／HEAD `/up` 200，SIGINT 后退出 0。最初的样例把固有 `get` 当成 HTTP 入口，已改为公开 Trait 的显式调用；原始正文夹具改为读取实际字节。目标 Clippy（沿用既有例外）、范围格式、三语站点、锚点及 12 项浏览器检查通过。隔离应用探针已还原，站点产物已移除，证据保留于 `target/tmp/lr02-test-request-builder/`。

### 测试请求的失败位置

对照固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `MakesHttpRequests`、`TestRequest::new` 和异步分发。直接等待 `TestRequest` 失败时附带构造位置，克隆请求保留原位置。可失败的 `send().await` 继续返回错误，超过重定向上限时带上最后响应的状态与诊断。

WSL2 Linux x86_64／Rust 1.95.0 下，Cookie、请求构建和附件三个套件通过 9 项。真实 HTTP 重定向回归检查循环上限、最后响应的 302 状态和克隆前的精确构造行。三语站点构建与两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-request-failure-location/`。

启用 `inertia` 后，Cookie 与导航回归共通过 8 项。范围格式和 Git 差异检查通过。macOS 本机与 REL-V01 最终组合待平台验收。

## 测试 Cookie 回传与同源重定向

对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 中 `TestRequest::cookie/with_cookies_from/follow_redirects` 及 Testing 的 Cookie 和重定向章节。测试构建器可指定明文 Cookie；标记仅通过内部请求扩展传递，普通 HTTP Cookie 继续走现有解密和名称校验。回传使用原始响应头的值，保留加密载荷，遵守响应的删除与有效期；手动传入值可覆盖回传值。同源重定向保存沿途有效的 Cookie 和报告。307／308 保留方法与字节，其他重定向改 GET 或保持 HEAD。跨来源时返回原响应，最多跟随十次，正文流失败的响应保留供断言。

回归覆盖 API 与 Web 的手动明文、Unicode 与分隔符、真实加密回传、普通头明文拒绝、删除、Unix epoch 到期、测试时钟推进后过期、首个重定向覆盖旧值、沿途 Cookie、302 方法转换、307／308 重放、HEAD 和跨源停止及循环保护。三语示例直接提取执行；真实 Artisan 装配和二进制 HTTP 验证加密原文、删除、302 到 307 的回传、308 POST 字节回放、GET／HEAD `/up`，以及 SIGINT 退出 0。首轮实际二进制夹具误用了根应用仅测试可见的 `http` crate，改为由实际响应类型推断请求头类型后复验。

默认与 Sanctum 组合各 26 项，三语文档消费者 3 项均通过。目标 Clippy（沿用既有例外）、范围格式、三语站点锚点和 12 项浏览器检查通过。隔离路由、测试及站点产物已回收。验收证据位于 `target/tmp/lr02-test-request-cookies/`。

## 测试会话预设与模拟用户

对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestRequest::with_session/acting_as`、`crates/http/src/session/middleware.rs` 和类型化认证消费者。会话预设接收对象、合并并支持点路径，由 Web Session 加载后消耗一次。测试身份通过请求扩展按用户类型注入，可供类型化参数、同类型的 Web 会话认证及路由级请求守卫使用。跟随重定向时保留测试身份，后续请求通过实际 Cookie 恢复会话，原预设不会再次写入。模拟用户不写入持久登录和数据库会话的用户列。

默认数组会话、实际 MySQL 8.4.13 和 PostgreSQL 18.7 均通过身份隔离、同请求两种消费者、次请求访客、会话预设合并、重定向仅应用一次、并发双用户以及数据库会话用户列为空。三语教程示例已直接编译并运行。真实 Artisan 路由清单及根二进制实际 HTTP 验证 Web 写入和加密会话 Cookie 回访、独立访客及伪造测试身份请求头 401、GET／HEAD `/up` 与 SIGINT 退出 0。

### 原生测试身份的类型约束

核对固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestRequest::acting_as`、请求身份存储、`Authenticate::via` 和类型化处理器。原生 `Authenticatable` 用户可以用于 `acting_as` 和 `RequestGuard`，并可由 `Authenticated<U>` 或 `Request::user_as` 读取。会话守卫在已注册的用户类型匹配时恢复原有会话认证调用所需的接口，保留现有会话调用方和测试身份隔离。

WSL2 Linux x86_64／Rust 1.95.0 基础认证与 HTTP 套件通过 13 项。真实 HTTP 验证原生守卫成功、无身份拒绝、模拟身份优先于守卫结果、后续访客请求及 Web 会话拒绝其他类型。使用 MySQL 8.4.13 和 PostgreSQL 18.7 各复验测试请求身份和会话用户提供器，共通过 10 项。三语站点构建以及两种挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-native-test-identity/`。

启用 `inertia,sanctum` 的三组测试实际通过 14 项，包括分别使用 MySQL 与 PostgreSQL 补跑的两项 Sanctum HTTP 与 Artisan 验收。范围格式与 Git 差异检查通过。macOS 本机和 REL-V01 最终组合待平台验收。

默认组合 12 项、Sanctum 组合 18 项通过，保留原 PostgreSQL SPA 专项忽略；已有条件式驱动用例不计作本批实际会话证据。两个数据库隔离批次各复验 2 项，临时容器已移除。目标 Clippy（沿用既有例外）、范围格式、三语站点和 12 项浏览器检查通过。隔离源码中的探针和文档消费者已还原、站点产物已移除。证据位于 `target/tmp/lr02-test-request-session/`。

## 测试请求的 multipart 附件

对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestRequest::attach`、`crates/client/src/http/client/attachment.rs` 及 Testing 上传章节。`Attachment` 提供内存字节、应用相对路径、大小及 PNG 夹具、文件名和媒体类型。原生测试请求复用当前 HTTP 客户端的 multipart 编码器。表单字段与文件组合为同一正文；禁止混用 JSON 或原始正文。请求在发送前完成编码，从而在 307／308 保持原字节和边界。出站客户端既有 `PendingRequest::attach` 和流式 `attach_file` 继续处理原有 Part 调用，出站附件接口归 LR-04 联合核对。

定向回归覆盖有效 PNG、伪造媒体内容 422、重复文件键、Unicode 文件名、相对路径字节、307 后字段和附件保留、缺文件、目录、无效字段或文件名及正文冲突。直接提取运行三语上传示例。实际 Artisan 路由清单和根二进制验证有效上传、422 失败、多个实际文件字节和普通字段、GET／HEAD `/up`、SIGINT 退出 0。

默认和 Sanctum 组合各 14 项、直接提取的三语教程消费者 3 项、三个文档锚点和 12 项浏览器检查均通过。目标 Clippy 沿用本批之前的三个基线 lint 例外。隔离源码中的探针已还原，站点构建产物已移除。证据位于 `target/tmp/lr02-test-request-attachments/`。

## 严格序列化的 JSON 和视图断言

固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestResponse` 通过 `assert_json`、`assert_exact_json`、`assert_similar_json` 和 `assert_view_has` 接收可序列化数据。应用通过 `assert_json_contains`、`assert_json_exact`、`assert_json_similar` 和 `assert_view_equals` 使用这些严格行为。既有双参数 JSON 子集及视图可选值方法需要兼容，Rust 无法按参数数量重载；现有完整和相似断言也包含与原生 JSON 不同的 PHP 数组兼容规则和标量根值处理，视图旧入口保留模型身份比较和共享值。新断言复用已缓存的原生 JSON 和视图自身数据。

默认和 Sanctum 组合各 16 项通过，覆盖可序列化结构体、空值与缺失键、严格类型、数组位置、重复数组项、非法 JSON 及序列化失败、视图自身数据与共享数据。三语源码示例逐份提取，在实际内核 HTTP 响应上执行。真实 Artisan 列出 5 条探针（GET 自动包含 HEAD），根二进制通过对象、数组、null、false、Blade 渲染及 GET／HEAD `/up`，SIGINT 后退出 0。实际验收中修正探针的 GET 方法判断与 Python 脚本文件名，复验通过。

目标 Clippy 沿用既有三个基线例外，范围格式、站点三个锚点和 12 个浏览器检查通过。隔离路由、模板、测试及文档产物已复原或移除。日志位于 `target/tmp/lr02-test-response-serialized/`。`assert_head` 和 `assert_inertia` 待与其真实渲染消费者联合验收。

## 测试属性宏及应用作用域

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Testing](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/testing.md#unit-and-application-tests)、`macros/core/src/testing.rs` 和 `tests/testing_attribute.rs`。新增 `#[openrust::test]`，可运行同步或异步单元测试，也可接收拥有的 `Application` 及显式 `app = 工厂路径`。应用测试先执行真实引导，然后在同一应用容器作用域中执行测试。有显式工厂时允许省略测试参数。无需测试应用的同步函数直接使用标准测试属性，异步函数使用独立当前线程 Tokio 运行时。

默认工厂路径 `app::testing::create` 已由独立消费者实测；根应用仍是二进制骨架，暂用显式工厂。随后的骨架测试配置需联合验收 `for_testing`、环境覆盖、按需数据库初始化、稳定 Faker 种子及生成器，沿用原 `TestApp` 的公开契约。

默认组合 23 项通过，另有路由缓存的原部署子进程入口保留忽略。Sanctum 组合 11 项通过。真 TCP 验证测试启动回调、两次访问和容器共享，同一进程的其他测试各有独立应用。测试体启动失败保护、普通异常及标准 `Result` 返回均实测。真实 Artisan `route:list --json` 与 `./artisan test` 通过，后者运行三语正文原样提取的 6 项单元及内核 HTTP 示例。宏 crate 的 all-targets 严格 Clippy、框架目标 Clippy（沿用三个基线例外）、范围格式、三语锚点和 12 项浏览器检查通过。首次编译定位到测试夹具捕获闭包不符合现有配置函数指针，改为无捕获加载器后复验。

四个真实编译负例均按预期拒绝，包括不支持的属性选项、多参数、泛型及工厂返回类型不一致。临时消费者、负例源码和三语站点构建产物已移除。证据位于 `target/tmp/lr02-test-attribute/`。

## 测试工厂的环境选择与覆盖

核对固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Configuring your tests](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/testing.md#configuring-your-tests)、`ApplicationBuilder::for_testing/replace_env/with_env/with_envs` 和 `Env::from_testing_dir`。复用环境快照、dotenv 加载和应用引导。指定测试目录时优先读取 `.env.testing`，缺失后读取 `.env`。继承进程环境且优先于文件，再应用单应用的覆盖。可用 `config::Env` 提供完整替代快照。需要直接加载的应用跳过既有配置缓存读取，普通应用保持缓存策略。未修改进程环境和工作目录。

缓存和会话使用已有的 `array` 驱动，广播使用 `null` 驱动。缺失的调试、bcrypt、队列、邮件和密钥按本机测试用途初始化。显式覆盖优先，包括显式给出的密钥。用既有加密服务按实际 cipher 生成定长密钥，密钥不写入磁盘。其他扩展的测试默认值、应用骨架的默认工厂、数据库策略和 Faker 种子按实际消费者另验。

默认框架组合 28 项通过，已有部署子进程入口保留 1 项直接运行忽略。Sanctum 组合 10 项通过。真 TCP 与已有测试客户端验证了同根目录两应用的独立覆盖、进程优先于文件、完全替换、普通文件回退、坏缓存保留且跳过、实际 AES-128-GCM 加解密和两组应用密钥不能互解。首次 TCP 夹具只完成应用引导，内核仍返回 503，补齐已存在的 HTTP 内核引导后通过。目标 Clippy 沿用此前三个基线例外。

根应用配置及缓存 8 项通过。原清单补入早已由应用加载的 `api` 段。实际 `./artisan test` 三语提取的测试工厂各 1 项通过。隔离根程序 `./artisan route:list --json`、真实欢迎页读取覆盖后的名称、GET／HEAD `/up` 和 SIGINT 退出 0 均通过。三语构建、三个锚点、12 项浏览器检查和范围格式通过。隔离环境文件、消费者、装配探针与站点产物已移除或复原。证据位于 `target/tmp/lr02-testing-environment/`。

## 应用骨架的默认测试工厂

对照固定骨架 `d72b9cec3a1ee5917950983e35148fff3f471321` 的 `src/{main,lib,testing}.rs`。Cargo 的 `app` 库共用原装配，`main.rs` 仍只连接 Tokio 和框架运行入口。应用库提供 `app::testing::{create,configure}`，支持 `#[openrust::test]` 的默认路径和显式工厂覆盖。保留包名、`main` 二进制、Artisan 入口、路由名、Provider 及迁移和命令清单。由 Rust 类型自动生成的路由动作路径从 `main::` 开头改为 `app::`。Horizon 默认监控范围加入 `application.rs`。

测试工厂使用每个应用独立的 SQLite 内存数据库，并清除继承的服务器数据库 URL。缓存和会话用 `array`，队列用 `sync`，广播用 `null`，邮件和短信使用日志。与固定骨架的自动刷新差异保留在后续数据库测试契约。当前由测试按需运行迁移，已有生成测试入口继续使用原 `TestApp`。对外服务驱动和版本组合仍按其专项验收。

默认和 Sanctum 各 2 项真实应用测试通过。外部 MySQL URL 作为真覆盖反例，仍在内存 SQLite 执行 4 个应用迁移并验证双应用表隔离。启动、Artisan 和注册表 45 项通过。在修改前同一框架源码复现两项旧启动夹具失败，分别复核启动诊断和外部 503 响应的边界，以及未挂载路由使用有效默认语言时的 404。Horizon 配置 8 项通过，两个错误响应夹具补入默认语言，Redis 专项仍保留独立包装器忽略标记。本批未重跑实际 Redis 工作流。目标 Clippy 沿用既有三个排除。三语站点锚点和 12 项浏览器检查已通过。

实际 `./artisan test` 执行原样提取的三语默认工厂示例 3 项。源码模式与独立制品的真实 GET `/`、GET `/api`、GET／HEAD `/up` 及正常 SIGINT 退出码 0 均通过。实际 Artisan 路由清单、源码模式 `inspire` 和 `init:full --dry-run` 通过。初次预检正确拒绝 Passkeys 的 HTTP IP 来源，按既有开发契约传 localhost 后通过。预检无写入，也未在本批重跑完整安装。独立部署目录、探针及站点产物已移除。证据位于 `target/tmp/lr02-starter-testing/`。

## 按测试名称初始化 Faker

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `testing::__seed_test`、`macros/core/src/testing.rs` 和 `Factories::seed_faker_default`。测试属性宏用模块路径及测试名计算 FNV-1a 种子，引导前写入当前应用容器。现有 Faker 和 Eloquent 工厂按原有的绑定、语言及连接机制查找生成器，首次创建时使用测试默认种子。显式 `Faker::seed` 可重置当前生成器，应用外独立实例和普通运行时保持现有随机机制。复用既有 RNG，固定测试名与调用顺序的复现与上游一致。确切样本值由各框架自身的生成器决定。

默认框架运行结果含 11 项，其中 MySQL 条件用例未连接数据库。独立 MySQL 8.4.13 验收实际执行 1 项工厂写入及关系回归，临时容器已移除。根应用 3 项通过，覆盖从固定全名得出的预期 UUID 序列和显式种子覆盖。真实 SQLite 持久化、实际 TCP 请求和同进程异步应用均通过重现、隔离及显式重置检查。三语站点构建、锚点、12 项浏览器检查和范围格式通过。

首次编译触及 32 GB 停线，中断不计验收。守卫持锁释放 45,939,527,680 字节，恢复后以同一隔离快照重建并复验。证据位于 `target/tmp/lr02-faker-seed/`。

Sanctum 组合 11 项通过，其中 MySQL 条件用例沿用同一批独立真实证据。目标 Clippy 沿用既有三个基线排除。实际 `./artisan test` 运行三语原样示例共 3 项，独立 Artisan 路由清单成功。临时教程源码已移除。

## 自动迁移 SQLite 测试数据库

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Testing the database](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/testing.md#refreshing-the-database)、`ApplicationBuilder::refresh_database` 和 `src/db/provider.rs`。默认应用工厂在引导时通过现有 `Migrator` 迁移每应用的私有 SQLite 内存库。测试属性宏复用数据库任务作用域及现有回滚执行器。成功回滚后保留 SQLite 连接，使该应用的迁移表继续可用。连接在回滚失败或查询中止后按原机制退出复用。

仅测试配置可启用自动刷新。默认连接为文件或服务端库时拒绝自动迁移，迁移指定其他连接也会在执行前失败。SQLite 事务允许预备的单条 DDL 和数据语句。SQLx SQLite 可执行拼接语句，故测试作用域拒绝多语句调用，带分号的数据值可通过参数绑定。既有托管 MySQL 刷新入口和保护策略保持。自动管理服务器数据库、测试 Seeder 及跨测试复用基线继续跟踪。

默认框架 10 项、根应用 3 项和 Sanctum 10 项通过。用实际 TCP 核对引导完成时已有表，在应用测试回调中以 HTTP 写入再读回，回调返回错误后实测写入回滚且迁移账本保留。生产配置、已有数据库文件、迁移指定外库及拼接事务语句均被拒绝，文件字节一致。实际 Artisan `migrate:status` 列出 4 项启动迁移。根隔离用例首轮遇到仅供 MySQL 使用的 DDL 保护，区分后通过。独立 MySQL 8.4.13 的原刷新回归 3 项通过，容器已移除。目标 Clippy 沿用三个基线排除，三语站点、三个锚点、12 项浏览器检查及范围格式通过。

实际 `./artisan test` 直接运行三语教程提取的示例共 3 项，独立 `./artisan route:list --json` 返回 6 条路由。临时教程源码和站点产物已移除，证据位于 `target/tmp/lr02-db-refresh/`。

## 测试事务内播种

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Seeding the database](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/testing.md#seeding-the-database)、`ApplicationBuilder::seed` 和 `seeders::seed_test`。测试可调用 `Application::seed` 执行异步夹具。构建器的 `seed` 按声明顺序在应用启动和迁移后、测试主体前执行。播种与测试共享现有应用作用域和回滚事务，失败时保留源错误并跳过测试主体。只有启用了 `refresh_database` 且已进入 SQLite 内存库测试事务时才执行夹具。框架 SQL 执行器在播种期间拒绝其他连接，即使夹具捕获了预先解析的连接。

固定上游在引导完成阶段调用构建器夹具。本仓现有刷新边界由测试属性宏在引导完成后打开，故夹具和测试主体同处该边界。普通 `boot` 只准备迁移，独立进程也不共享该内存事务。现有 `TestApp` 的命名播种和 Artisan 入口继续可用。固定 Rust 的 `#[seeder]`、`seed_once`、播种调用图去重及服务器数据库副本池继续在 LR-02／LR-03 跟踪。

macOS ARM64、Rust 1.95.0、锁定依赖。默认框架和 Sanctum 各 13 项、根骨架 3 项通过。已验实际内核请求读取播种前置数据和测试内新增数据、多个夹具次序、同一作用域服务、错误回滚以及拒绝外库后文件未创建。真实 TCP 对照应用启动可见迁移但没有任何种子或未提交写入。实际 `./artisan test` 直接运行三语教程提取的 6 个示例，`./artisan route:list --json` 返回 6 条路由。目标 Clippy 沿用三个基线排除。三语站点、三个锚点、12 项浏览器检查及范围格式通过。工作区格式检查发现已有 `openrust-ai` 与 `openrust-ai-gateway` 文件差异，本批不包含这些文件。证据位于 `target/tmp/lr02-test-seeders/`，隔离教程探针和站点产物已移除。

实际 `./artisan migrate --seed --force` 使用独立 SQLite 文件执行四项迁移并写入一条默认用户，外部只读查询核对成功。MySQL 8.4.13 命名播种及 PostgreSQL 18.7 迁移回滚各通过一项，临时容器已回收。服务端数据库运行的是现有路径的回归，新的自动刷新和测试播种仍限定 SQLite 内存库。工作区严格 Clippy 在未改动的 `auth/auth_manager.rs`、`container/discovery.rs`、`foundation/application.rs` 分别报告布尔简化、类型复杂度和参数数量的基线问题。

工作区严格 Clippy 的同批日志还记录了 `validation/validator.rs` 中四处布尔表达式简化，合计七个诊断。相关文件均未纳入播种提交。

## 克隆测试请求与调试输出

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [TestRequest 公开类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/testing/request.rs)。`TestRequest` 实现 `Clone` 和 `Debug`。克隆复用应用与其容器，复制请求配置、待回传 Cookie、会话预设、身份扩展、文件配置和重定向标记。实际发送仍走现有请求构建器。与上游派生调试输出有一处有意差异，本仓只报告方法、计数、正文长度和重定向标记，避免把带签名的 URI、认证值、会话或文件内容写入诊断。

macOS ARM64、Rust 1.95.0，默认和 Sanctum 各 11 项通过。实际 HTTP 内核覆盖原始正文与表单分支、IP、请求头和来源覆写、加密及明文 Cookie、307／308 后保留方法与文件、并发会话预设及认证身份。调试负例确认签名、令牌、来源、Cookie、正文和会话值均不输出。MySQL 8.4.13 与 PostgreSQL 18.7 各 3 项会话／身份回归通过，验收容器已回收。

真正的 `./artisan test` 执行三语教程提取的 3 项，`./artisan route:list --json` 成功。根二进制 TCP 验证 GET `/`、GET `/api`、GET／HEAD `/up` 与 SIGINT 退出 0。定向 Clippy 沿用三个基线 lint 排除，范围格式、三个文档锚点和 12 项浏览器检查通过。文档探针与隔离站点产物已移除。证据位于 `target/tmp/lr02-test-request-clone/`。

## HTML Head 断言

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [TestResponse::assert_head](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/testing/response.rs) 和 `head::AssertableHead`。本批完成普通 HTML 响应入口及 `title`、`meta`、`link`、`schema`、`has` 和 `missing`。解析复用现有 html5ever 依赖，正确区分标签、实体、注释和脚本原文。解析范围止于页面头部，忽略模板内容。断言拒绝非 HTML 和传输中断的正文，标题要求恰好一项。保留固定上游的 `data-inertia` 标签键识别，Inertia 协议响应继续待联合验收。

默认框架 20 项、Sanctum 组合 2 项通过。实际 Blade 通过 HTTP 内核渲染，覆盖带实体的标题和链接、OG 属性、JSON-LD、隐式头部、同名正文标签、脚本和注释。负例验证重复标题、JSON 和流传输中断。首轮流测试缺少既有 `assert_body_failed()` 确认，按测试捕获契约修复夹具后通过。动态 Head 构建器、默认／错误／路由层、Blade 运行时入口以及 Inertia 分支仍有交付项，本批只关闭普通 HTML 响应断言。

macOS ARM64、Rust 1.95.0、锁定依赖。实际 `./artisan test` 通过三语欢迎页示例共 3 项，`./artisan route:list --json` 返回 6 条路由。根二进制 TCP 验证欢迎页标题与 viewport、API、GET／HEAD 探活和 SIGINT 退出 0。范围格式、定向 Clippy（既有三个 lint 排除）、三语站点三个锚点及 12 项浏览器检查通过。独有的文档探针与构建站点已移除，证据保留于 `target/tmp/lr02-test-head-html/`。

## 路由、配置与 Blade 页面头部

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Head 实现](https://github.com/laravel/rust-framework/tree/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/head)。复用固定上游的 MIT 构建器、分层规则、标签和 JSON-LD 结构。声明改用现有配置仓库、路由组、应用容器、请求作用域与日志管线，无新 Cargo 依赖。许可证保留在框架包和发行声明。应用配置合并在注册阶段，路由分派确定组和单条路由的层，处理器可调用 `head::merge`。异常渲染优先合并通用和状态专用配置。普通自动 canonical 忽略未列出的查询键，错误默认移除 canonical。

Blade 的 `{!! head() !!}` 使用已对标签值与 JSON-LD 转义的结果。首轮 HTTP 暴露同步 Blade 工作者只继承 URL 导致路由和运行时层消失，已扩展现有只读渲染快照，保留请求和容器边界。基础渲染覆盖默认值、内外组、路由及当前处理器优先级，验证并发请求隔离、错误覆盖、脚本结束字符编码和无效 JSON-LD 在调试及普通路径上的行为。超出应用作用域时，`head::render` 返回 HTTP 错误。Inertia 传输的键控标签、SSR、套件 Registrar、资源路由与现有可失败的游标分页链接仍各自跟踪。

macOS ARM64、Rust 1.95.0。应用路由、响应和渲染回归 6 项，Schema 单元 3 项，Sanctum 2 项，Head Rustdoc 15 项通过。实际 `./artisan test` 执行从三语文档提取的 6 项欢迎页和动态页面示例。实际 `route:list`、`route:cache` 与 `route:clear` 通过。独立二进制在缓存前后均通过 TCP GET 校验渲染标题、路由描述与指定查询键的 canonical，两个进程均以 SIGINT 退出 0。首轮 TCP 探针文件名遮蔽标准库 `http`，改名后完成两轮实测。三语站点与三个锚点、12 项浏览器验收、定向 Clippy（既有排除 3 类）和范围格式通过。临时启动配置、路由缓存、Blade 视图、教程探针及站点产物已复原或移除，日志位于 `target/tmp/lr02-head-render/`。

## Head 套件与资源路由

对照固定 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 [Registrar::head](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/container/registrar.rs) 与 [Resource::with_head](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/resource.rs)。Provider 通过真实的 `Application::register_services` 写入套件默认和错误层，应用注册回调随后覆盖对应键。Grouped Facade、单条 Facade 与资源 Facade 复用路由元数据。现有 Rust 资源注册返回错误传播结果，资源级配置从控制器配置或待登记门面提交，在每条动作的自定义回调前应用。主路由注册和缓存格式保持原有契约。

实际 HTTP 内核验证了套件错误标题与内容层、应用同键覆盖，以及集合、成员和独立路由的优先级。两套现存 TCP 回归暴露旧夹具未配置语言、密钥、会话和同源请求。基线复现了中间件测试的 500，隔离诊断定位缺少 `app.locale`。补齐环境后，最后一条旧断言仍按 PHP 注册顺序预期动态路由。固定 Rust 优先使用同一方法及域名组中的字面路由，故仅更正现行行为断言与三语教程。历史 PHP 证据原样保留，本批未修改匹配机制。

macOS ARM64、Rust 1.95.0。默认组合 12 项、Sanctum 3 项通过，覆盖 2 项控制器和资源中间件 TCP、7 项资源登记与 TCP 以及 3 项动态 Head。实际 Artisan 路由目录及三语教程提取的 9 项通过。范围格式、定向 Clippy（沿用三个基线排除）、三语站点、六个锚点与 12 项浏览器检查通过。临时配置、模板、教程探针和站点产物已清理，证据位于 `target/tmp/lr02-head-registration/`。

## Inertia 页面协议与响应断言

按固定 7837d40d8508957fd0e48a25d0087c851095fcc9 的 [HTTP Inertia 装配](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/inertia/mod.rs) 及其锁定的协议包核对。旧版分支未找到可复用的 Inertia 实现。复用 inertia-laravel-rust 0.1.1 与宏 0.1.0 的原始 Rust 源码及 MIT 许可。发布包校验分别为 c1323e064cc9a54ce7052cb13f8656cc6d895d67cc471b111bffd50807ae908c 与 8439b71c57856c8b250f35070b4a6a2fea830ab8acf49cde0edbdc4572525f9e。原始清单在 1.95.0 下拒绝构建。兼容性探针用忽略版本标记确认源码可编译，正式构建通过项目内的原版源码及本地清单，声明已实测的 1.95，关闭发布并把宏指向固定本地包；正式命令未绕过版本检查。锁文件沿用本仓已有的 jiff 1.0.1，上游参考锁定 1.0.0。功能通过可选 inertia feature 启用。

`inertia::middleware` 接入真实 Web 链，首屏使用 Blade 根视图，后续协议请求仍经原路由及中间件。协议层借用单次请求的状态与既有会话，透传应用响应并只合回协议会话键。`Middleware::share` 需要 `&mut Request`，因为应用请求的流式 Body 为 `Send`、无法经共享引用跨 await。跳转使用内核校验的 scheme 和 host。Vite 提供默认资源版本。HTTP 响应断言可检查首屏 HTML 与协议 JSON。Head 属性与带键标记、SSR 默认装配、异常页面与错误包、自动重载测试辅助、广播及剩余公开入口继续逐项核对。

macOS ARM64、Rust 1.95.0、锁定依赖，Inertia 实际内核测试 2 项通过，覆盖首屏、局部可选属性、旧版本 409、缺少中间件 500、变更请求 303 与会话 Cookie 往返后仅一次可见的闪存。真正的 `main artisan test --offline --locked --features inertia` 运行三语文档提取的 3 个消费者，`main artisan route:list --json` 列出 Web 页面路由。真实 TCP 验证 `GET /up`、页面首屏和 JSON、Vite 清单版本、伪造转发协议头时的 409 跳转及 SIGINT 退出 0。首次 Artisan 探针借用了显式 Router 后调用 Facade，已改用无参登记闭包并补齐探针中的 Application trait 导入。首次 TCP 使用未解码的 HTML 搜索组件名，改为提取页面 JSON 后通过。三语站点、三个锚点及 12 项浏览器检查通过。探针代码、临时 Blade、Vite 清单及站点构建产物已清理。证据位于 `target/tmp/lr02-inertia-http/` 和 `target/tmp/lr02-inertia-upstream/`。

默认关闭功能时的普通 Head 断言 2 项，`inertia,sanctum` 组合的协议 HTTP 2 项均通过。范围格式、组合定向 Clippy 通过，沿用三类已有基线 lint 排除。组合运行首次触及 32 GB 守卫，停止后持锁清理编译输出 43,249,557,504 字节。清理后在同一源码快照重新构建并通过两个组合，保留首轮停线日志。未重复运行历史数据库或发布平台验收。

## Inertia Head 标签与局部重载

对照固定框架的 `share_head`、`RootPage::head` 和 `HeadConfig::inertia_prop`。同一套 Head 渲染器生成普通 Blade 标签或带 `data-inertia` 的标签。键使用既有合并身份，图片子字段沿用父键前缀。初次 Blade 从已经解析的页面属性复用标记，无需再次渲染。局部重载通过上游 lazy 属性选择，只在客户端要求时传送。保留其他 SSR 标签并过滤同键和重复标题，SSR 网关启动与回退仍待验。应用定义可通过 `HeadConfig::inertia_prop` 覆盖属性名，页面和共享属性试图写入保留路径时归入现有错误边界。

macOS ARM64、Rust 1.95.0。Inertia 组合下内核 9 项、Inertia 与 Sanctum 组合 4 项、关闭功能的普通 Head 5 项全通过。实际二进制的三语示例组合通过 Artisan 3 项，真实 TCP 覆盖首屏、协议 JSON、局部重载中的同一稳定标题、Vite 版本和来源校验，SIGINT 退出 0。首次测试固定应用名自动附在标题后，调整验收预期保留该行为。TCP 的部分数据响应还保留上游强制共享的空错误包，按实际协议验证。范围格式、定向 Clippy（沿用三类基线排除）、六个三语锚点和 12 项浏览器检查通过。快照临时模板、清单和站点产物已清理。证据位于 `target/tmp/lr02-inertia-head/`。协议 JSON 的 `assert_head` 及 `assert_inertia` 自动重载继续核对。

## 协议包和宏包命名

将两份本地派生包迁至 `vendor/openrust-inertia` 和 `vendor/openrust-inertia-macros`。保留上游 0.1.1／0.1.0 版本、固定归档校验和来源链接，两份 MIT 许可逐字一致。源代码差异限于过程宏的包引用和重导出，应用继续通过 `openrust::inertia` 导入 `props!`。两个包从应用工作区成员中排除，锁文件仅迁移本地包名及依赖边。启用 feature 时依赖树包含两个包，默认组合均不包含。

macOS ARM64、Rust 1.95.0、`--locked`。启用组合 4 项真实内核回归，三语示例经实际 Artisan 3 项通过，`route:list --json` 成功。TCP 首屏、JSON、局部头部属性、版本冲突和 SIGINT 退出 0 均通过。默认组合普通 Head 5 项通过，实际二进制 Artisan `list`、GET `/`、GET／HEAD `/up` 和 SIGINT 退出 0 均通过。证据位于 `target/tmp/lr02-inertia-packages/`，隔离临时清单、视图和重复目录已清理。

## Inertia 测试重载与协议 Head 断言

补齐固定 Testing 与 Inertia 教程的 `assert_inertia`、`reload`、`reload_only`、`reload_except`、`load_deferred_props` 及协议 JSON `assert_head`。协议断言解析首屏的页面数据脚本，忽略根视图里的其他 JSON。自动重载复用同一个测试应用、客户端请求头、IP 和响应 Cookie，以同源 GET 重发，替换旧协议头并清除旧正文。浏览器会话在连续重载中保留。应用拥有 `resources/js/pages` 时，组件断言也检查相应文件。测试占用的会话和应用状态随测试客户端释放。协议 JSON 的 Head 断言读取应用配置的属性名；局部响应缺少该属性时按断言失败处理。

macOS ARM64、Rust 1.95.0、锁定依赖。Inertia 专项 5 项，Inertia 与 Sanctum 组合 13 项，默认功能回归 13 项均通过。首次借用式测试处理器改为既有 `HttpFuture<Result<Response, HttpError>>` 后通过。实际 Artisan 运行三语文档拼装的 3 项消费者，检验配置、HTML、协议 JSON 和自动局部重载。二进制 TCP 回归覆盖启动、探活、首屏、协议标签、版本冲突和 SIGINT 退出 0。范围格式、定向 Clippy（沿用基线的三类排除）、三语站点、三个锚点和 12 项浏览器检查通过。日志位于 `target/tmp/lr02-inertia-testing/`。

## Inertia 服务端渲染与回退

对照固定框架的 `config::inertia::Inertia`、HTTP Inertia 的 `config` 装配和 Inertia 教程的 SSR 段。应用配置只在启用 inertia feature 时加载 `INERTIA_SSR`，默认关闭。沿用固定协议包的 HTTP 网关，使用应用 Vite 热文件、默认生产服务和 `bootstrap/ssr/app.js`，缓存策略沿用应用调试配置。应用 `Middleware::configure` 在默认配置组装之后执行，第一个响应的 Head 和标记去重沿用同一解析结果。

macOS ARM64、Rust 1.95.0、锁定依赖。Inertia 组合和 Sanctum 组合各 6 项实际内核回归，通过 Node 渲染端的生产协议和 Vite 热文件路径，覆盖页面级关闭、应用级关闭、渲染失败、产物缺失和渲染端不可达。实际二进制的三语 Artisan 3 项和普通 Inertia TCP 回归通过。实际 `config:show inertia` 读取启用及关闭，错误配置退出非零。以真实 Node HTTP 夹具执行 `node bootstrap/ssr/app.js`，核对渲染后的首屏、Head 去重及 SIGINT；未安装或验收实际 Vue／React／Svelte 项目的完整前端构建。关闭 feature 的根二进制锁定构建、范围格式、定向 Clippy（沿用基线三类排除）、三语三个锚点及 12 项浏览器检查通过。临时模板、热文件、产物和进程已清理。证据位于 `target/tmp/lr02-inertia-ssr/`。

## Inertia 表单错误与会话回传

对照固定 Inertia 教程的表单验证章节及 `Session::pull` 和版本冲突处理。协议页面读取现有 Web 验证产生的 `ViewErrorBag`，保留包名、字段和消息顺序，并与协议错误合并。普通 Web 错误由现有闪存老化，适配器只移除已消费的协议存储键，无需覆盖同次请求产生的新错误。带协议版本头的 409 重新闪存，随后浏览器加载页面仍能读取原错误与输入。默认只交付字段第一条错误，遵循 `X-Inertia-Error-Bag` 和 `Config::all_errors`，原有 422 JSON 保持不变。

macOS ARM64、Rust 1.95.0。实测先复现默认包与具名包在 Inertia 页面上缺失，修复后专项 2 项通过。Inertia 与 Sanctum 组合共 8 项、关闭功能的 Web 和 Blade 验证回归 9 项通过。三语示例经实际 Artisan 3 项通过，真实 TCP 使用原生 XSRF Cookie，通过 POST、302、旧版本 409、下次访问的错误展示和一次性消费。首次 TCP 将 `@csrf` 放入根 Blade，复现缺少请求作用域的 500。Inertia JS 的标准 Cookie 提交已验收，Blade 根视图的请求作用域另行收口。

范围格式、定向 Clippy（基线三类排除）、三语三个锚点及 12 项浏览器检查通过。首轮 Clippy 触及 32 GB 停线，守卫停止进程组时收到系统权限错误。确认无存活项目构建后使用守卫持锁清理 42,306,461,696 字节并复验通过。未计入中断运行的结果。证据位于 `target/tmp/lr02-inertia-validation/`。本批保留范围内的日志，临时文档产物和应用探针已清理。

## Inertia 异常页和请求句柄

对照固定上游 `Middleware::error_page`、`Request::inertia`、类型化 `Inertia`、`Page::with_status/with_header/with_headers/preserve_big_integers` 与异常章节。请求句柄与协议中间件共享同一状态，接入本仓的类型化路由依赖和原生 Response。仅在请求经过 Inertia 中间件并配置异常组件时渲染组件。保留自定义异常渲染器优先级、HTTP 状态与元数据、原有 JSON 协商和调试视图。属性求值失败通过已有异常边界，错误页重新共享属性，逐项跳过二次失败的属性。 [逐类型对照](lr-02-inertia-contracts.md)

macOS ARM64、Rust 1.95.0。异常页与验证内核 5 项、Inertia 和 Sanctum 组合 11 项、关闭功能的异常及 Head 8 项均通过。实际 Artisan 运行 3 组三语示例，实际 TCP 验证 Web 后备 404 的 HTML 和协议 JSON、普通 API 的 JSON 404、原有表单错误回传与 SIGINT 退出 0。类型化句柄、共享属性、显式错误包回跳、状态及响应头、调试 500、失败属性恢复和自定义渲染器已有专项证据。范围格式、定向 Clippy（沿用三类基线排除）、三语三个锚点和 12 项浏览器检查通过。日志位于 `target/tmp/lr02-inertia-errors/`，临时应用探针与站点产物已清理。

## Inertia 根 Blade 请求作用域

从 `111ae41ce787ee0e400675c49a3250449d855f10` 接续，新增 MiddlewareGroup 的 `contains`、`names` 和 `is_empty`，在配置闭包中反映直接可解析的中间件类型、默认栈及已登记的编辑。Web 的会话默认组在实际启用会话驱动后装配，未解析的嵌套组仍由路由组解析机制处理。Rust 1.95.0／WSL2 启用 inertia，`inertia_props` 5 项和 `inertia_navigation` 4 项通过，配置查询及由其编辑的真实 HTTP 结果均通过。三语站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-group-inspect/`。

从 `069c322f2b0ab87ea64a2550900f1b317d319068` 接续，核对固定上游 MiddlewareGroup 的 `remove` 和 `replace`。组配置按调用顺序应用，直接实例按中间件类型识别，已注册别名复用真实别名解析。替换保留同类型首个位置，缺失的类型保持原组，嵌套组引用沿用独立组解析。Rust 1.95.0／WSL2 启用 inertia，`inertia_props` 5 项和 `inertia_navigation` 4 项通过。实际 HTTP 覆盖多实例替换、别名移除、调用顺序和 Web/API 隔离。三语构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-group-edits/`。组配置期 `contains/names` 查询与完整前端装配仍在后续范围。

从 `e60d054f14b53296f86261e742189fd9dd905d68` 接续，核对固定骨架 `src/app.rs` 通过 `middleware.web` 注册 Inertia，以及框架的 MiddlewareGroup。新增 `Middleware::web/api` 和默认组的 `append/prepend`，在配置生成 Cookie、Session、CSRF、API 限流和绑定中间件后应用调整，保留显式 `group` 的整体替换优先级。组级 `remove/replace` 与完整前端装配继续接续。Rust 1.95.0／WSL2 开启 inertia，`inertia_props` 4 项和 `inertia_navigation` 4 项通过，实际 HTTP 验证共享属性、Web 会话前后执行顺序、API 组隔离和页面协议。三语构建和六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-inertia-web-group/`。

从 `7d20a5120c003d7825232cb92a1c73c8c13afc2a` 接续，对齐固定上游 `Middleware::share(&Request)`、`Middleware::root_view` 及 `RootPage::body/head` 原生 Html 契约。根视图使用 View::render，页面正文和头部使用可信 Html 绑定，保留请求作用域和错误管线。Rust 1.95.0／WSL2 启用 inertia 运行 `inertia_asset_version`、`inertia_http`、`inertia_errors`、`inertia_props`、`inertia_navigation` 共 22 项通过，实际 HTTP 覆盖普通 Blade 输出、历史 raw 输出、错误页、部分刷新、会话和资源版本。三语文档构建及六项浏览器检查通过。证据脚本 `target/tmp/rel-v01-wsl/lr01-inertia-middleware/`。

以真实 HTTP 在根 Blade 的 `@csrf` 复现 500，定位为初版 Inertia 根模板经同步视图工厂直接渲染，未携带 HTTP 请求数据。保持 `Middleware::root_view` 的同步应用接口，协议包添加默认兼容的异步根视图接线。首次页面将已有页面数据按所有权传给原生 Blade 工作者，无需重新克隆页面属性或请求正文。普通 Blade 和 Inertia 根模板共用已存在的请求查询通道和上下文快照。实际验证 `@csrf` 使用真实会话令牌，查询和旧输入来自对应请求。JSON 页仍走协议 JSON，SSR 和异常根页复用同一渲染。

macOS ARM64、Rust 1.95.0、锁定依赖。Inertia 组合 12 项、Sanctum 组合 12 项、默认 Blade 与 Head 回归 12 项均通过。三语实例经实际 Artisan 3 项。真实 TCP 使用根模板生成的令牌及真实 Cookie 通过表单 POST、302、版本冲突、错误读取与闪存老化，额外验证普通和协议 404、JSON 协商及 SIGINT 退出 0。范围格式、定向 Clippy（既有三类基线排除）、三语三个锚点及 12 项浏览器验收通过。正式源码没有首轮派生包的文档缺失警告。证据位于 `target/tmp/lr02-inertia-root-view/`，临时应用文件及站点产物已清理。

## Inertia 直接页面与属性修饰器

对照固定 `Router::inertia` 和 Inertia 的属性修饰器段。直接页面注册 GET／HEAD，使用共享属性，标注 `inertia <组件>` 动作，无处理器身份。沿用原路由注册和缓存，Rust 入口返回与现有路由注册一致的 `Result`。补齐 `deep_merge`、`once` 和 `null` 的公开重导出，使用原协议的惰性、局部选择、常驻、一次性缓存、合并和显式空值机制。

macOS ARM64、Rust 1.95.0。专项 2 项、Inertia 和 Sanctum 组合 7 项、关闭功能时的路由方法、分组和快捷路由 7 项通过。实际 Artisan 运行三语示例 3 项，路由列表与 `route:cache`／`route:clear` 成功。真实二进制在冷启动和加载路由缓存后均验证直接 GET／HEAD、局部响应的属性合并、既有异常和表单路径，均以 SIGINT 退出 0。首轮修正测试对路由清单 URI 的预期，沿用清单中无前导斜杠的形式。范围格式、定向 Clippy（基线三类排除）、三语三个锚点和 12 项浏览器检查均通过。日志位于 `target/tmp/lr02-inertia-props/`，应用探针和站点产物已清理。

## Inertia 滚动分页

固定上游以 `scroll`／`scroll_with` 附加导航和合并元数据。通过 `ProvidesScrollMetadata` 接入原生 `LengthAwarePaginator`、`Paginator` 和 `CursorPaginator`。页码来自原分页器，游标沿用原生编码。原生游标编码可失败，通过新增的可失败元数据入口让错误走属性异常响应。已有第三方分页器的无错误 trait 实现继续有效。

macOS ARM64、Rust 1.95.0、锁定依赖。滚动专项 2 项和 Sanctum 组合 4 项通过，包含当前游标、前后页、自定义参数和追加／前插元数据，以及超限游标失败。真实 TCP 的局部页用实际分页器返回合并元数据，已有表单、探活和异常路径继续通过，SIGINT 退出 0。真实 Artisan 三语示例 3 项通过。关闭功能的 SQLite 分页及实际 TCP 回归在分页夹具显式配置 `app.locale` 后通过，首轮失败原因为翻译服务要求该字段。范围格式、定向 Clippy（沿用基线三类排除）、三语锚点及 12 项文档浏览器检查通过。日志在 `target/tmp/lr02-inertia-scroll/`。MySQL／PostgreSQL 分页未在本批重跑。

## Inertia 实时属性

对照固定实时属性文档及 `on`／`on_channel`。复用实际广播事件的频道和别名。公共、私有和成员频道共享原生类型，协议元数据以频道类型区分访问权限，频道名称保持原始名称。`on_channel` 使用公开 `BroadcastName` 得到静态名称，避免从可能与实际广播不一致的 Rust 类型名推断。运行期别名使用 `on(&event)`。

macOS ARM64、Rust 1.95.0、锁定依赖。原生内核通过公共、私有、成员频道、别名、空频道失败、静态名称及限频元数据。实际 `main` 与 `main artisan reverb:start` 在独立回环端口运行。独立 WebSocket 消费者按真实页面元数据订阅公共频道，HTTP 触发应用事件，经原生广播收到相同频道和事件名，随后实际局部重载仅返回目标属性。两个进程 SIGINT 退出 0。Artisan 执行三语示例 3 项，Inertia＋Sanctum 组合 5 项，范围格式、定向 Clippy（基线三类排除）、三语三个锚点和 12 项文档浏览器检查通过。证据在 `target/tmp/lr02-inertia-live/`。本批未引入 SPA SDK，正式浏览器自动订阅及私有／成员授权集成留在对应扩展组合验收。

## Inertia 导航、历史与过期回跳

公开自由函数 `inertia::flash` 对照固定上游返回序列化错误。原实现返回 200 并丢弃错误值，修复后经原生异常处理返回 500；保留请求句柄和 Page 方法链原有签名。跨站导航的普通请求返回 302，Inertia 请求返回 409 和 `X-Inertia-Location`。PUT 302 按协议转为 303，清除历史、保留片段及闪存通过同一个 Web 会话传到下一页并老化。页面级历史配置覆盖当前请求配置。CSRF 在 Inertia 中间件前执行，JSON 保持 419，三语教程的 `respond_async` 使用原生异步响应阶段和 Web 会话在 Inertia 访问中返回 303 及一次性提示。

macOS ARM64、Rust 1.95.0、锁定依赖。导航、异常及验证内核共 9 项通过。实际二进制通过 302／409、携带真实令牌和 Cookie 的 PUT 303、会话老化、闪存序列化失败、JSON 419 与过期回跳，SIGINT 退出 0。Artisan 三语消费者 3 项；关闭功能时 Head 2 项及异常套件通过，异常套件中的 Redis 专项因无夹具未执行。范围格式、定向 Clippy（沿用基线三类排除）、三语三个锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-inertia-navigation/`。前端 Web Crypto 和浏览器历史仍属于实际客户端组合验收。

## Inertia 广播推送属性

对照固定广播 trait 和实时教程的推送一节，`ShouldBroadcast::broadcast_props` 在启用 Inertia 时提供可失败的原生 JSON 对象。沿用协议包组装 `__inertia.props`，保留业务载荷与点路径。空对象保持旧载荷，生成失败由既有广播异常传播。直接和队列派发共用同一生成点；关闭功能保持原始路径。测试夹具补上翻译服务要求的 `app.locale`，两项既有实际 HTTP 回归随之通过。

macOS ARM64、Rust 1.95.0、锁定依赖。原生广播及 Inertia 专项 5 项通过，含实际 HTTP 私有／成员鉴权与 SQLite Artisan Worker。真实二进制与独立 Reverb 以回环端口运行。Chrome 使用 Inertia React 3.11.0、Echo React／Echo 2.6.3 和 Pusher JS 8.6.0。两客户端实际收到 WebSocket 事件，空新值触发局部重载并发送当前 Socket ID，推送值直接更新 UI 且没有额外 HTTP 请求，发起连接未收到该更新。故障入口返回 500，页面值保留。两服务 SIGINT 退出 0。三语 Artisan 3 项、默认广播套件、定向 Clippy（既有三类基线排除）、范围格式、三语三个锚点与 12 项文档浏览器检查通过。首次默认回归触及磁盘停线后由守卫清理，重试通过；日志和固定客户端锁文件位于 `target/tmp/lr02-inertia-broadcast/`。未在本批重新运行服务器数据库或私有／成员频道浏览器组合。

## Inertia 的资源版本和页面测试契约

复现两个差异：生产修改清单后返回新版本 409，但根视图仍使用旧资源；调试模式没有读取 Vite 默认的 `build/.vite/manifest.json`。对照固定 `laravel-vite-rust 0.1.1`，版本与资源标签从同一清单快照得到。生产已加载清单复用至重启，调试按文件修改时间刷新。优先 Vite 原生路径，并继续支持插件路径及定制清单。保留公开 Vite 哈希的即时读取及本地 MD5 版本表示，原生浏览器协议的版本值是比较用标识。Inertia 请求使用已解析清单的版本。两个实际 HTTP 反例均通过。

实际消费者核对 `RootPage` 自定义布局和视图数据仅限 HTML，嵌套属性的追加、反向合并与匹配键、一次性属性有效期及强制刷新、历史标志、Page 闪存、作用域断言与分组重载。Artisan 使用三语文档示例运行实际应用请求，不另外复制断言行为。

macOS ARM64、Rust 1.95.0、锁定依赖。默认和启用 Inertia 的 Vite 套件各 12 项通过，浏览器夹具强制启用并实际生成资源标签。Inertia 专项的资源版本、自定义根模板、直接页面、属性行为和 SSR 回归通过。真实二进制分别以生产和调试模式启动，验证根 HTML 资源、版本更新、409 整页重载、局部合并字段、页级标志及 SIGINT 退出 0。实际 Artisan 三语消费者 3 项，Clippy（既有三类排除）、范围格式、三语锚点及 12 项文档浏览器验证通过。早期尝试失败的语言夹具、请求版本头和磁盘中断日志均保留。守卫清理后补齐验收，证据在 `target/tmp/lr02-inertia-inventory/`。

## 请求调试与诊断快照的凭据遮蔽

固定 Rust `Request: Debug` 公开契约显示方法、路径、请求头和输入；遮蔽三种凭据头以及验证识别的密码和确认字段。本框架格式化只读取现有正文缓存和查询值，查询字符串不写入路径展示。类型化验证在授权前登记字段检查器，授权代码即使自行读取正文，格式化仍会遮蔽由输入类型声明的密码与别名。同一遮蔽作用于 `RequestHandled::payload` 的诊断副本。公开请求及事件原始 URI、显式输入读取和会话旧输入的现有语义保持。未运行动态规则的拒绝请求只能依据已知字段遮蔽。 [固定 Request Debug](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/request.rs#L73)

macOS ARM64、Rust 1.95.0、锁定依赖。旧快照实际公开消费者编译报 `Request` 未实现 `Debug`。最终 TCP 覆盖 403、422、200，在同一进程实查密码别名、确认字段、动态密码、Cookie／Authorization／Proxy-Authorization、查询值、常规字段及验证后类型自身保留值。未读流断言和旧输入回归通过。41 项默认消费者、Telescope 实际请求和上传快照 2 项、Inertia＋Sanctum 13 项通过。实际二进制 Artisan 路由清单和 8 项消费者通过。范围格式、定向 Clippy（三个既有 lint 排除）、三语站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-request-diagnostics/`。

## 游标分页页面的 Head 链接

固定版 `Head::paginated` 通过 `Paginated` 接受带总数、简单和游标分页器，并以当前请求的分页查询键生成规范地址。本框架为现有 `CursorPaginator` 实现同一契约，复用游标查询名和链接生成器。分页器原有可失败的编码 API 保持；Head 采用固定的可选链接语义，超过编码上限仅省略对应链接，可用的另一方向链接和规范地址仍渲染。 [固定 Paginated 契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/http/mod.rs) [固定游标实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs#L175)

macOS ARM64、Rust 1.95.0、锁定依赖。旧快照公开消费者因游标分页器未实现 `Paginated` 而编译失败。修复后真实 HTTP 内核和 Blade 渲染验证首屏、下一页、上一页、非默认游标名、去除无关查询字段，以及超长游标保留另一链接。实际二进制通过 TCP 返回 200，核对规范地址和前后链接并以 SIGINT 退出 0。实际 Artisan 的路由列表和三语示例 3 项通过。初次文档夹具未进入 HTTP 作用域，补齐真实路由后通过。默认 6 项和 Inertia＋Sanctum 组合 11 项通过。定向 Clippy（既有三个基线排除）、三语锚点和 12 项浏览器检查见 `target/tmp/lr02-head-cursor/`。隔离启动探针和临时视图已复原清理。

## 编译期播种函数及命令入口

- 固定对照 Laravel Rust 框架 v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `macros/database/src/seeder.rs`、`crates/database/src/db/seeders.rs`、`docs/seeding.md` 和 `tests/seeders.rs`。旧版 v0.x 的生成命令提供显式 Seeder 类，没有可复用的编译期函数注册。
- `openrust::database::seeder` 支持无参数异步函数、`default` 与 `without_events`。`ApplicationBuilder::discover_services` 限定命令候选的 crate，创建应用时检查重名和重复默认。`db:seed` 可选默认函数、位置名称或 `--class`，保留原类入口、连接选项和类输出。注册包装兼容现有 `ProviderResult` 与可转换的错误类型。
- 编译期函数的同一次命令调用共享事务与去重范围。使用现有连接作用域、SQL 保护和模型事件作用域。当前接线要求在所选连接执行支持事务的预处理语句。其他连接、另开非事务会话以及不安全语句受现有保护限制。
- macOS ARM64、Rust 1.95.0。隔离源码编译三语教程的同一段代码，实际 `main artisan migrate --force`、无名称播种和指定名称播种均退出 0；指定失败函数退出 1 并报告根错误。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的真实 HTTP `/up`、`/seed-probe` 均返回 200，后者确认两次成功命令共两行、嵌套重复调用去重、失败写入未提交。三个 HTTP 进程收到 SIGINT 均退出 0。两个服务端夹具自动删除。
- `testing_refresh_database` 默认和 `inertia,sanctum` 组合各 6 项通过，含模型事件静默与恢复、旧测试事务及失败回滚。`database_testing` 使用实际 MySQL 的 15 项回归全部通过。初轮两个旧夹具覆盖配置时遗漏必需的 `app.locale`，补齐为 `en` 后复验通过。传统 SQLite 和真实 MySQL Artisan 播种各 1 项通过，夹具同样补齐 locale。宏包全目标严格 Clippy、框架定向 Clippy（沿用既有三项全局约束豁免）、改动文件格式、三语文档构建、三个章节锚点和 12 个浏览器场景通过。
- 测试默认播种 `seed_once`、跨测试调用图、自动刷新服务器数据库、编译期函数的逐项 Artisan 进度及对应生成器继续单列。没有把显式 MySQL 测试夹具算作自动服务器刷新。命令和原始输出位于 `target/tmp/lr02-compiled-seeder/`。

## 测试基线播种与单次测试的调用图

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `ApplicationBuilder::seed_once`、`seeders::registered/seed_test`、`docs/testing.md` 与 `tests/seeders.rs`。构建器支持最后一次设置生效，使用函数类型查找 `#[seeder]` 注册元数据。未标记函数明确拒绝，缺 `refresh_database` 时创建失败。测试环境内迁移后提交基线播种；每次测试载入基线调用图，跳过已完成的子播种。
- `Application::seed` 与构建器的 `seed` 共享该测试的完成图。以所选物理连接的保存点包住每次新调用。失败还原写入并允许再次尝试，取消或控制语句失败后停止使用状态未知的事务。旧的普通测试夹具可重复运行。编译期 Artisan 在已有事务内使用同一保存点，保留事务外整批提交与回滚。
- 实际 SQLite 测试 HTTP 读取确认基线一行、测试内新种子两行、测试回滚后仍一行。基线失败、未登记函数、未刷新、成功去重、失败重试及取消回归通过。初轮 Debug 默认线程栈复现栈溢出；对种子事务 Future 装箱后用默认栈复验。MySQL 8.4.13 托管测试事务中运行真实 Artisan 调度，成功和失败保存点及外层回滚均通过。
- macOS ARM64、Rust 1.95.0。默认组合在提供真实 MySQL 时 13 项通过。`inertia,sanctum` 组合执行其余 12 个用例通过，MySQL 专项因未配置夹具按条件返回。实际 `main artisan test --offline --locked --test lr02_seed_once_tutorial` 直接提取并执行三语文档，各运行 `#[openrust::test]`、真实测试数据库和内核 `/up`，3/3 通过。定向格式、宏包全目标严格 Clippy、框架定向 Clippy（沿用三项基线豁免）、三语站点构建、三个章节锚点及 12 个浏览器场景通过。
- 自动测试工厂目前对每个应用使用私有 SQLite 内存数据库。固定上游的服务器数据库副本、按种子命名的槽位、跨应用重用及重建尚待验收，托管 MySQL 保存点通过不替代这一范围。逐函数 Artisan 进度继续跟踪。原始记录位于 `target/tmp/lr02-seed-once/`。

## 编译期播种进度与迁移前查名

- 固定基线 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `src/db/seed.rs`、`src/db/commands.rs` 的 `SeedAfter::seeder` 和 `tests/seeders.rs`。编译期函数结束时报告名称和耗时，子函数在父函数结束前即可显示。沿用控制台进度通道，终端进度使用 stderr，捕获调用沿用框架的缓冲输出语义。全局完成行在提交成功后显示，失败保留根错误。原类 Seeder 的 RUNNING／DONE 输出与参数保持。
- `db:seed` 及迁移共用名称解析。编译期注册存在时，找不到名称会列出排序后的候选。`migrate --seeder` 单独即可播种。`migrate:fresh` 和 `migrate:refresh` 在执行数据库操作前检查要求的种子。现有确认、禁止破坏性命令、`--pretend` 和 `--graceful` 条件继续适用。
- macOS ARM64、Rust 1.95.0。真正的 `main artisan` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 上复验成功迁移播种、按连接调用、空名称沿用默认种子、子函数在父函数仍运行时从 stderr 读到一条进度、失败退出 1、未知种子拒绝清库。通过真实 HTTP GET `/up` 和 `/seed-probe` 查到三条已提交记录，证明失败写入回滚且非法清库没有删除业务表；SIGINT 均退出 0。三语种子范例直接取自文档，内容相同。
- 真实 MySQL 托管数据库与测试刷新回归合计 28 项通过；传统 SQLite 和 MySQL Artisan 各 1 项通过；`inertia,sanctum` 实际命令回归 1 项通过。定向 Clippy（沿用三项基线豁免）、范围格式、三语站点构建、三个锚点和 12 个浏览器场景通过。夹具容器与隔离注入文件均清理，原始证据位于 `target/tmp/lr02-seeder-progress/`。
- 固定 Rust 的源码、测试和两处骨架中未提供 `make:seeder` 函数生成器。继续保留现有 PHP 对照的类生成入口，函数使用 `#[seeder]` 声明。应用目前通过 `discover_services` 限定函数发现；固定版独立的 `Seeders` 配置入口及服务器测试副本仍单列。

## 按最终配置发现编译期播种器

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `ApplicationBuilder::with_seeders`、`db::Seeders::discover` 和 `tests/seeders.rs`。新增公开 `database::Seeders` 与 `ApplicationBuilder::with_compiled_seeders`。在 Provider 注册后用最终仓库值执行回调。重复发现同一 crate 去重，多次回调合并，并保留 `discover_services` 已发现的函数。冲突错误包含函数路径，固定顺序诊断重名和重复默认。旧的类入口及用法保留。
- 以 Rust 1.95.0 用真实编译检测同名入口同时接受切片和闭包的候选。无类型注解的闭包报 E0282，已有数组调用还需要额外兼容实现。因此使用独立的闭包入口，保留两种消费者的常用写法。原错误位于 `overload.log`；新增能力的基线在 `baseline.log` 确认缺方法。
- macOS ARM64、Rust 1.95.0。把三语文档原样的发现函数装入隔离根骨架，移除该隔离应用的自动发现，从而仅通过公开回调注册。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的实际二进制中，测试环境可运行具名播种，local 环境同名命令退出 1。验证三库的覆盖及否定路径、错误迁移预检、GET `/up` 与 `/seed-probe` 200、已提交 3 行及 SIGINT 退出 0。仓库实际骨架的注册配置保持。
- 真实 MySQL 的数据库回归及应用测试 30 项通过，包含最终配置、两次回调、重复 crate 和函数／旧类冲突。旧类 Artisan 在 SQLite 和 MySQL 上各 1 项通过。`inertia,sanctum` 的配置回调消费者 1 项通过。定向 Clippy（沿用三项基线豁免）、范围格式、三语站点和三个锚点、12 个浏览器场景通过。原始日志在 `target/tmp/lr02-seeder-registry/`。
- 服务器测试副本和跨应用基线重用继续按 LR-02／LR-03 的测试数据库范围处理。

## 托管 MySQL 测试库的引导自动刷新

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `crates/database/src/db/migrations/refresh.rs`、`ApplicationBuilder::refresh_database` 与 `docs/testing.md`。将引导自动迁移接入现有 `TestApp::mysql` 所持有的默认库。迁移管理器和测试播种共享同一个默认连接归属检查。复用已验证的 MySQL 所有者、连接验证及回滚，保留已有 SQLite 内存库机制及普通连接的拒绝边界。
- `seed_once` 引导提交基线后，`TestApp::database_transaction` 使用同一调用图。测试事务里的配置播种和按需播种共享连接，所写的额外记录随事务回滚。托管库之外的连接在任何迁移前拒绝；原数据库目录经另一个连接验证不变。基线反例在 MySQL 8.4.13 真实复现此前自动刷新拒绝托管库。
- macOS ARM64、Rust 1.95.0，MySQL 8.4.13。真实环回 HTTP 在事务前、事务中由隔离请求、事务完成后均读取 1 条基线。事务内同一请求作用域先读取两条，再通过 `app.seed` 增至三条。事务内运行实际 Artisan 调度的 `migrate:status` 成功。关闭夹具后独立库和临时 MySQL 容器按原路径回收。
- 默认组合 32 项实际通过，含 17 项 SQLite／MySQL 自动刷新和 Seeder 回归、15 项既有数据库测试；`inertia,sanctum` 组合在真实 MySQL 下 17 项通过。三语章节直接提取后经实际 `main artisan test --offline --locked --test lr02_managed_mysql_tutorial` 运行 3 项通过。范围格式、定向 Clippy（沿用三项基线排除）、三语站点、三个锚点和 12 个浏览器场景通过。原始记录位于 `target/tmp/lr02-managed-mysql-refresh/`。
- 本批需要现有托管 MySQL 夹具。直接基于配置分配或重用测试库，以及按固定版支持 PostgreSQL、持久 SQLite、按种子划分槽位和指纹刷新，继续跟踪。

## 由应用测试配置分配独立 MySQL 库

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `crates/database/src/db/migrations/refresh.rs`、`ApplicationBuilder::refresh_database` 与 `docs/testing.md`。在测试环境并启用应用自动刷新时，由已解析的默认 MySQL 基础连接配置分配独立库。连接驱动与显式托管夹具共用凭据解析、TLS 选项、受验证的所有权和回收。测试使用单一服务器，不使用原配置的读写副本覆盖。
- 自动库关闭遵循已持有的连接和所有权标记。标准应用测试成功、启动失败、启动或测试 panic 展开时都等待回收，保留测试原错误。显式 `TestApp::close()` 也等回收结果。原 MySQL 测试来源没有迁移或播种写入。同一出入口在 production 环境拒绝创建测试库。
- 在 macOS ARM64、Rust 1.95.0、MySQL 8.4.13 实测不同库名、原目录不变、真实迁移、按需播种、内核 HTTP 与 Artisan `migrate:status`。外部连接在失败、panic 和正常退出后检查确认独立 schema 均已删除。原有 SQLite 默认测试工厂继续回归。
- 三语章节中的应用测试例通过实际 `main artisan test --offline --locked --test lr02_auto_mysql_tutorial` 从源码生成并运行。默认数据库及 Seeder 回归共 33 项、真实 MySQL 的 `inertia,sanctum` 组合 18 项、根骨架默认 SQLite 3 项、定向 Clippy（沿用三项基线排除）、范围格式、三语站点、三个锚点和 12 个浏览器场景通过。原始证据位于 `target/tmp/lr02-auto-mysql/`。
- 当前每个应用分配并回收新库。固定基线的持久副本、按播种器与编译分组的槽位、指纹变化后的复用／重建，以及自动 PostgreSQL 和持久 SQLite 继续跟踪。硬退出后的持久回收尚未验收。显式托管库已有的收据恢复入口保持。

## 文件型 SQLite 的独立应用测试库

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `crates/database/src/db/migrations/refresh.rs`、文件型 SQLite 的 slot 选择及 `docs/testing.md`。应用测试配置指向文件时，为应用创建独立可写的 SQLite 文件，在其上迁移与播种。普通路径和只读 SQLite URL 使用同一所有权边界。默认内存连接复用原入口。
- 默认测试库是迁移、事务及种子唯一允许自动修改的连接。测试退出时等待 SQLite 连接池关闭再移除临时文件，连接未释放时保留对应目录并报告失败。现有托管／自动 MySQL 库和常规非测试 SQLite 继续走原驱动。源文件保持原字节。
- macOS ARM64、Rust 1.95.0。通过框架的公开应用测试和数据库入口复验文件存在、基线一行、测试内临时播种两行、回收后文件消失及源文件字节保留。实际应用二进制在隔离启动快照使用文件配置，环回 `/up` 和业务查询返回 200，SIGINT 退出 0 后独立文件已回收。首轮真实请求的临时目录断言引用了错误目录，改用构建守卫传入的 TMPDIR 后通过。
- 默认数据库及应用测试回归 34 项、`inertia,sanctum` 组合 19 项、根骨架默认内存 SQLite 3 项，以及真实 `main artisan test` 的三语章节示例 3 项均通过。MySQL 专项使用 8.4.13。格式与范围差异检查、定向 Clippy（沿用三项基线排除）、三语站点、三个锚点和 12 个浏览器场景通过。证据在 `target/tmp/lr02-file-sqlite/`。
- 当前文件副本按应用建立和回收，固定上游跨应用槽位重用、指纹刷新和 PostgreSQL 自动配置继续核对。现有手动 `TestApp::sqlite` 夹具无需改变用法，和构建器刷新混用的生命周期另行核对。

## 由应用测试配置分配独立 PostgreSQL 库

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `crates/database/src/db/migrations/refresh.rs`、`ApplicationBuilder::refresh_database` 和 `docs/testing.md`。通过同一引导与事务契约支持 PostgreSQL。复用源连接的配置解析、TLS 和搜索路径，明确使用基础连接为测试库分配独立名称。测试不会沿用读、写和 direct 端点覆盖。
- 为生成的库登记所有权标记。新连接验证当前库名、数据库 OID 和标记，回收同样验证 OID 与标记后执行。清理先关闭本测试应用的连接池，保留原数据库配置来源的表和内容。复用原有 SQLite 和 MySQL 测试工作流。
- macOS ARM64、Rust 1.95.0、PostgreSQL 18.7 和 MySQL 8.4.13。真实 PostgreSQL 应用测试验证独立建库、迁移、基线播种与回滚、真实 HTTP 和 Artisan。改到原库的连接被拒绝，同一名字下改变所有权标记也被拒绝，恢复标记可重连。正常结束与基线播种失败后，由独立管理连接核对测试库均已删除。原库表目录保持。
- 默认三库回归 37 项，含用独占夹具显式运行的 PostgreSQL 时间绑定专项 1 项。`inertia,sanctum` 组合 21 项、根骨架默认 SQLite 3 项、实际 `main artisan test --offline --locked --test lr02_auto_postgres_tutorial` 的三语示例、定向 Clippy（沿用三项基线排除）、范围格式、三语站点、三个锚点和 12 个浏览器场景通过。验收日志位于 `target/tmp/lr02-auto-postgres/`。
- 自动配置覆盖 SQLite 内存／文件、MySQL、PostgreSQL。仍需复用固定上游按构建和种子分组的持久槽位、指纹改变后的重建、被强制终止后的恢复。该范围涉及迁移嵌入和构建指纹，已保留在测试数据库与迁移账本。

## Provider 启动后刷新测试数据库

固定 Laravel Rust 通过 Registrar 将迁移交给统一注册表，再刷新测试库。本地既有包可以在 Provider 的 `boot` 中调用 `load_migrations_from`。保留早期独立测试库分配及环境校验，在已启动的普通与延迟 Provider 完成后统一执行迁移和 `seed_once`，然后装配路由和运行 `booted` 回调。保留生产环境拒绝、配置库所有权、数据库连接验证、独立数据库的回收及测试事务。 [固定测试刷新](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/migrations/refresh.rs) [固定数据库 Provider](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/db/provider.rs)

macOS ARM64、Rust 1.95.0、锁定依赖。旧版真实应用测试复现包表缺失使基线播种失败。新测试在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 上核对实际连接驱动、两条迁移、HTTP 数据和测试事务，SQLite 另以真实 TCP 访问刚启动的应用。默认回归 41 项、Inertia／Sanctum 加三库组合 23 项，最终驱动断言、实际 Artisan 骨架测试、目标严格 Clippy、根格式和三语站点浏览器均复验。移入应用启动后显式装箱异步准备，解决默认异步布局查询深度限制。32 GB 停线清理后复验剩余门禁。证据见 `target/tmp/lr02-late-package-migrations/`。

### SQLite 持久测试槽位

- 固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/database/src/db/migrations/refresh.rs` 与编译迁移宏以文件锁租用测试槽位，用构建指纹判断重建，测试事务结尾回滚。编译标记接入现有应用和包迁移，指纹覆盖有效迁移、配置、排除项和快照字节。租用限于可确认编译标记且尚未解析连接池的文件型 SQLite。原数据库文件、手工无标记迁移、已解析连接及服务器独立库沿用原隔离路径。
- 实测同槽复用、并发独立、状态缺失及快照或构建变化后重建、已打开连接回退、异常丢弃和强杀真实子进程后的事务恢复。源 SQLite 文件哨兵保持完整。
- Rust 1.95.0/macOS ARM64 通过默认 53 项回归、可选 HTTP 功能及实际 MySQL 8.4.13 和 PostgreSQL 18.7 回归 28 项。三语教程提取编译执行及应用编译登记消费者共 4 项，骨架 Artisan／HTTP 另 3 项。独立二进制实测 GET 和 HEAD /up、JSON 404、Artisan route:list、SIGINT 退出 0。格式、目标严格 Clippy、三语站点、三页锚点及 12 项浏览器检查通过。
- 中间失败为调用链 Send 类型推导、临时教程夹具依赖未声明，以及磁盘停线。分别通过既有 HttpFuture 边界、现有应用依赖和守卫清理后复验；失败批未计为通过。原始记录见 `target/tmp/lr02-test-slots/` 的 regression-final、optional-final、artisan、http-artifact、clippy-final 与 docs 日志。服务器持久槽位和 Linux、Windows 目标复验仍待对应批次。

### PostgreSQL 持久测试槽位

- 对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/database/src/db/migrations/refresh.rs` 与旧版 `testing/database/{lease,marker}.rs`。沿用编译迁移指纹、Schema 快照、`seed_once` 和测试事务，并与 SQLite 共用文件租约和基线状态。PostgreSQL 保留随机独立名称，通过私有记录、数据库 OID／注释及独占管理连接的咨询锁确认复用；外部活跃连接会使当前槽位跳过。所有权不匹配时拒绝，不修改该库。
- Provider 阶段保留先分配独立库的策略。只在具备迁移构建标记、默认连接及其角色尚未解析时，才在刷新前切换到槽位。提前解析时仍使用并回收原独立库。已有 Provider 消费者因此不会在中途换库；可复用槽位在专用测试服务器上保留。复用依赖原私有记录；克隆、迁移测试服务器时应按测试环境生命周期管理这些库。
- 专项覆盖实际应用请求、同槽回滚、已缺失的基线与迁移构建变化后重建（包括 PostgreSQL 类型）、并发分配、外部活跃连接、所有权标记变化及真实子进程强制退出后的复用。定向验收最初只比较了启动错误最外层文本，现从错误链核对所有权错误并复验源库的数据。
- macOS ARM64 / Rust 1.95.0。PostgreSQL 18.7 定向 5 项、SQLite 槽位 5 项通过。最终可选 Inertia／Sanctum 组合在真实 MySQL 8.4.13、PostgreSQL 18.7 上共 48 项回归通过。三语教程由主二进制 Artisan 提取编译并执行，连同编译应用迁移登记、同槽复用和实际 migrate:status 共 4 项通过。最低版构建的二进制实测 TCP GET 和 HEAD /up、JSON 404 及 SIGINT 正常退出。根格式、Rust 1.100.0 全工作区严格 Clippy、三语站点、三目标锚点及 12 项浏览器检查通过。
- 中间发现的 Clippy 冗余结构更新已修复。一次磁盘停线由守卫持锁清理，释放 34,943,553,536 字节并恢复检查。临时教程源码、文档构建输出和本批测试容器已清理，保留可复用编译缓存及 `target/tmp/lr02-postgres-test-slots/` 下的 focus-final、optional、clippy、main、artisan、http-artifact、docs 和守卫日志。MySQL 持久槽位、Linux 与 Windows 实机复验仍按对应批次推进。

### MySQL 持久测试槽位

- 对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/database/src/db/migrations/refresh.rs`，复用旧版 `testing/database/lease.rs` 保留到当前实现的服务器租约、活动连接检查和所有权存储过程。MySQL 和 PostgreSQL 共用槽位分配、私有收据、迁移指纹与播种历史。MySQL 保留随机测试 Schema 名称，复用前核对 server UUID、独占管理连接的数据库锁以及存储过程标记。显式托管夹具的恢复收据仍用于确认后回收；持久槽位使用另一种内部记录，测试结束后保留。
- 专项覆盖并发两个应用、跳过活跃的外部连接、提前解析时沿用独立库并回收、所有权变更时拒绝修改，以及真实子进程强杀后的事务回滚和同槽复用。实际 MySQL 应用事务拒绝可隐式提交的 DDL，并回滚之前的写入。另用独立驱动会话使基线标记随 DDL 隐式提交而丢失，验证下次测试清理残留表、重跑迁移和播种。迁移构建变化仍会触发同槽重建，所有权存储过程保持可核验。
- macOS ARM64 / Rust 1.95.0，MySQL 8.4.13、PostgreSQL 18.7 和文件型 SQLite 的槽位专项各 5 项通过。最终 Inertia／Sanctum 组合 53 项通过，包括保持原有显式托管库回收、异常事务和已有 PostgreSQL 行为。实际主二进制 Artisan 编译运行三语教程，连同根应用编译登记、同槽复用及 migrate:status 共 4 项通过；实际 TCP GET 和 HEAD /up、JSON 404 和 SIGINT 退出 0。根格式、Rust 1.100.0 全工作区严格 Clippy、三语文档、目标锚点和 12 项浏览器验收通过。首轮尝试在测试事务内执行 DDL 被原有保护拒绝，未计为通过；最终测试分别验证拒绝及外部失效后的恢复。
- 证据保留于 `target/tmp/lr02-mysql-test-slots/` 的 focus、optional、clippy、artisan、http-artifact 和 docs 日志。专用测试容器、临时教程和文档构建产物已回收，保留可复用 Cargo 缓存。按固定源码复验的 Linux 与 Windows 目标留在发布验收。

## Inertia 页面参与通用响应组合

固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/into_response.rs` 将协议包的 `inertia::Response` 接入通用转换。本地协议类型通过既有 Axum 转换传递待渲染页；应用 `Page` 也实现 `IntoResponse`。两个入口沿用既有异步属性、Blade 首屏和 Inertia JSON，构造失败继续走框架异常渲染链。

macOS ARM64／Rust 1.95.0，使用三语教程代码编译实际主程序。Artisan `route:list` 枚举新路由，真实 HTTP 验证首屏 HTML 和协议 JSON 均返回 202 与自定义响应头和 no-store 缓存指令、旧客户端版本返回 409，默认探活 200 且 SIGINT 退出 0。默认语言中间件为 Cookie 协商页面附加 private，实测保留。inertia＋sanctum 组合 20 项通过，涉及具名验证错误、异常页、SSR、导航、Head、借用处理器、直接调用协议 Axum 层和漏装中间件。关闭 inertia 的 Head、视图及元组回归 6 项通过。默认和 inertia＋sanctum＋fortify＋passport 两组全目标严格 Clippy、格式检查、三语站点、12 项浏览器检查及三个教程锚点均通过。

证据 `target/tmp/lr02-inertia-response-resumed/`。其他客户端组合沿 [Inertia 公开契约](lr-02-inertia-contracts.md) 的交付边界。

## 根 Error／Result 与 HTTP 异常管线

对照固定 Laravel Rust `7837d40d8` 的 `crates/core/src/error.rs`、`crates/core/src/errors/report.rs` 及 `crates/http/src/errors/mod.rs`。接通根 `Error`／`Result`、`ErrorContext`、`OrAbort`、`abort` 系列函数和 `fail`。用锁文件已有的 anyhow 版本保留原始类型及诊断链。应用错误走现有响应延迟标记和 `HttpError` 分派。应用响应保留显式或派生状态、已附加响应头和现有自定义渲染器。调试可见上下文，生产服务端错误保留隐藏诊断的规则。已有 `http::abort` 和领域类型的 HTTP 转换继续支持。

实际主程序编译三语教程示例，Artisan 列出两个示例路由。真实 HTTP 验证文件存在的 200、I/O 错误的 500 去除诊断、显式 503 的公开文案和重试响应头，探活 200，SIGINT 退出 0。macOS ARM64／Rust 1.95.0 默认 10 项、inertia＋sanctum 13 项通过。覆盖原错误类型与位置、定制渲染和同名响应头优先级、报告回调、生产与调试输出，以及既有异常和固定派生状态回归。两组严格全目标 Clippy、工作区格式、三语站点、12 项浏览器检查和三个教程锚点通过。

本批交付根类型和基础 HTTP 消费者。固定版的按异常类型配置状态、显式 report、终端调用点及宏入口仍按各自契约跟踪。证据 `target/tmp/lr02-native-error/`。

### abort! 宏

对照固定 `7837d40d8` 的 `crates/core/src/error.rs`，接通仅状态码、文案表达式、隐式格式捕获和显式格式参数。宏通过 `From` 返回当前处理器所用的错误类型，保留调用位置，兼容根 `Result` 与原有 `HttpError`。真实主程序编译三语教程示例，Artisan 列出对应路由，HTTP 返回 409 和格式化文案，探活 200 且 SIGINT 退出 0。

macOS ARM64／Rust 1.95.0 默认 9 项、inertia＋sanctum 7 项通过。两组严格全目标 Clippy、工作区格式、三语站点与 12 项浏览器检查通过。证据 `target/tmp/lr02-abort-macro/`。

### 根 Error 的应用状态配置

固定 Laravel Rust `7837d40d8` 的 `crates/http/src/errors/mod.rs` 和 `crates/core/src/errors/report.rs` 在应用响应边界解析错误类型。现有 `with_exceptions` 的 `Exceptions::status::<E>` 采用同一优先级。显式状态优先于最后匹配的注册项，注册项优先于派生状态。配置只影响应用异常处理阶段，独立 `Error::status()` 仍使用原始状态。4xx 使用匹配的错误文案，默认跳过报告。

实际主程序编译三语教程并经应用装配注册状态。Artisan 路由清单和真实 HTTP 410 及原文案通过，探活 200、SIGINT 退出 0。macOS ARM64／Rust 1.95.0 默认 10 项、inertia＋sanctum 10 项通过。校验显式覆盖、覆盖派生状态、最后注册优先、客户端状态不报告及原有异常回归。两组严格全目标 Clippy、格式、三语站点、12 项浏览器检查及三个教程锚点通过。历史 `HttpError` 分支沿用原分类，根 `Error` 进入既有报告和渲染链。显式报告入口另行核对。证据 `target/tmp/lr02-configured-error-status/`。

### Inertia 属性错误的装箱恢复

对照固定 `7837d40d8` 的 `crates/http/src/inertia/mod.rs` 和 `crates/core/src/error.rs`。延迟属性的 `PropError` 还原原有应用 `Error`，保留身份、类型、显式状态、诊断上下文、来源和响应头。其他来源由其装箱内容和原始类型名进入既有异常处理，位置为空。Inertia 410 页面遵循上游状态短语 Gone，普通 JSON 返回原始用户文案，两者都隐藏开发诊断。

macOS ARM64／Rust 1.95.0 默认 10 项、inertia＋sanctum 16 项通过，包含非报告的客户端错误和原有属性／中间件回归。以真实主程序编译三语示例。Artisan 枚举示例路由，真实 HTTP 首屏、Inertia JSON、普通 JSON 均返回 410 并保留响应头，探活 200、SIGINT 退出 0。两组全目标严格 Clippy、格式、三语站点、12 项浏览器检查和三个教程锚点通过。证据 `target/tmp/lr02-inertia-prop-error/`。

### 根 report 显式报告

对照固定 `7837d40d8` 的 `crates/core/src/error.rs`、`context/mod.rs` 与 `errors/report.rs`。提供同步根 `report(error)`，沿用报告规则、配置状态、类型化回调、日志与请求级捕获。普通报告在原调用返回前完成，4xx 按报告规则忽略，某个回调 panic 后继续余下回调和原业务流程。无应用作用域时写标准错误。

异步缓存限流是本地既有扩展。若标准报告在限流处挂起，应用生命周期继续同一报告 Future 并保留调用处上下文。同步入口不主动打开尚未解析的认证请求借用，沿用已有的身份。现有异步报告接口仍可等待完整管线。原生错误作为传输包装内来源时，精确 Fake 类型选择和报告断言另行核对。独立手工作用域没有应用终止阶段，异步续作由当前 Tokio 运行时驱动。

macOS ARM64／Rust 1.95.0 默认 25 项、inertia＋sanctum 14 项通过。MySQL 8.4.13 和 Redis 8.10.3 的实际 Worker 各 4 项通过。修复旧 HTTP 测试夹具缺少语言配置及日志上下文新增请求 ID 后的断言。三语教程实际编译，Artisan 退出 0，HTTP 200，两者均报告一次并继续。探活 200、SIGINT 0、两组严格全目标 Clippy、格式与三语站点含 12 项浏览器检查和三个锚点通过。证据 `target/tmp/lr02-root-report/`。

### 响应断言的报告与渲染诊断

固定框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `TestResponse::diagnose` 汇总捕获的报告、已渲染的错误和会话验证信息。OpenRust 的响应断言按捕获顺序显示全部报告及来源，补充尚未出现在报告中的已渲染异常，并保留验证消息。`assert_not_reported` 的失败消息包含实际匹配到的错误。报告断言继续基于实际捕获的报告。

WSL2 Linux x86_64／Rust 1.95.0 基础框架三个套件实际通过 40 项，包含分别使用 MySQL 8.4.13 与 Redis 7.0.15 补跑的 8 项 Artisan Worker 测试。实际 HTTP 验证同一响应中的多条报告、来源链和验证消息，以及 404 已渲染但未报告的路径。三语站点构建与 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-report-diagnostics/`。

启用 `inertia` 的错误响应和 JSON 断言套件通过 11 项。范围格式与 Git 差异检查通过。macOS 本机与 REL-V01 最终组合待平台验收。

### 原生错误的类型断言与限流顺序

对照固定 `7837d40d8` 的 `tests/errors.rs` 和 `crates/core/src/context/mod.rs`。在上批已提交源码复现两项失败，配置为 404 的原生错误被测试 Fake 记录，配置为 503 的原生错误丢失响应报告断言。报告资格使用配置后的状态，记录和精确匹配保留实际错误对象。既有 `HttpError::Internal` 的根与来源区分保留。来自 `TestResponse::assert_error` 和 `assert_reported` 的消费者均通过。

另复现同步报告首轮轮询时，两个文件缓存限流任务可能在入队前相互占锁，导致第二次报告在五秒后按后端失败回退被写入。现在缓存准入在应用收尾阶段按原有生命周期启动，移交前不获取锁。文件缓存场景连续 8 次通过，每次仅记录一次报告并保留调用处上下文。

macOS ARM64／Rust 1.95.0 默认 32 项、inertia＋sanctum 16 项通过。MySQL 8.4.13／Redis 8.10.3 Worker 各 4 项通过。真实 Artisan 分别运行两项公开断言，真实 HTTP 410 复验通过，探活 200、SIGINT 0。两组严格全目标 Clippy、格式、三语站点、12 项浏览器检查和章节锚点通过。证据 `target/tmp/lr02-native-error-assertions/`。

### 同步报告在测试 Fake 中保持恢复行为

固定 `7837d40d8` 的 `report` 在报告后继续，测试响应仍记录符合条件的错误。本地复现开启异步重抛的 Fake 时，同步入口把用于中止异步调用的 Pending Future 留到收尾，造成请求超时。同步入口现在仅记录所选报告，未选报告交给原处理器。该路径保留按类型过滤和配置状态，只有标准处理器参与同步首轮轮询。既有异步重抛测试仍通过。

在 macOS ARM64／Rust 1.95.0 验证默认 20 项、inertia＋sanctum 17 项。实际 MySQL 8.4.13 和 Redis 8.10.3 Worker 各 4 项通过。真实 Artisan 运行新增的回归，教程消费者实测 HTTP 200、Artisan 退出 0，各报告一次并继续，探活与 SIGINT 正常。两组严格全目标 Clippy、格式、三语站点、12 项浏览器检查和三个示例锚点通过。证据 `target/tmp/lr02-sync-report-fake/`。

### HTTP panic 边界

对照固定 `7837d40d8` 的 `crates/core/src/errors/panic.rs`、`crates/http/src/errors/boundary.rs`、`crates/http/src/errors/mod.rs` 和 `tests/errors.rs`。父快照中处理器在 await 后的 panic 直接中止请求。请求处理内核现将展开中的 panic 转为原生 Error，通过既有异常管线报告、渲染并保留给 TestResponse。全局和路由组中间件经同一边界。响应本身的渲染或最终回调 panic 时，内置回退不再调用故障处理代码，始终使用 500，并报告新的 panic。调试回退固定为简洁 JSON；生产回退按请求协商并隐藏源码信息。

OpenRust 使用标准库每轮 Future 轮询捕获和调试 backtrace，保留原 panic 位置与类型，不记录错误装箱位置。保留应用已有的 JSON 错误格式和错误页面选择，调试 JSON 附带类型、文件、行号和来源。流式正文已发送响应头后的失败仍由正文机制处理。完整异常 Builder、包注册和调试页面仍按对应入口对账。

macOS ARM64／Rust 1.95.0 默认 22 项、Inertia＋Sanctum 26 项通过。实际主程序编译三语报告回调；Artisan 枚举三条夹具路由并执行 panic 回归。真实 TCP 验证生产和调试的 500、类型化报告回调收到位置、GET／HEAD 探活、故障后 200 及两次 SIGINT 退出 0。默认和 Inertia／Sanctum／Fortify／Passport 组合的严格全目标 Clippy、根工作区格式、三语站点、12 项浏览器检查及三个锚点通过。此批未改动数据库或缓存驱动，Linux／Windows 归发布复验。首次测试未接到另一处 Next 调用点，修复后复验；嵌套快照的格式命令因 Cargo 排除包工作区识别失败，改为在已核对源码的根工作树运行全工作区格式。证据 `target/tmp/lr02-http-panic-boundary/`。

### 原生异常配置与包注册

对照固定 `7837d40d8` 的 `docs/errors.md`、`crates/http/src/errors/mod.rs`、`src/foundation/mod.rs` 和 `src/container/registrar.rs`。父快照的公开消费者无法调用 `ApplicationBuilder::with_errors` 或 `Registrar::errors`。应用回调在常规 Provider 注册后执行，取得最终的配置仓库。包的状态和渲染配置先登记，应用的后登记项优先。原生响应回调按包、应用的登记顺序累积。原生报告观察服务端失败，保留可共享的实际错误类型、状态和诊断。显式重定向和验证重定向共用旧输入过滤。

OpenRust 使用现有 `Repository` 契约读取最终配置，复用标准异常处理器。旧 `with_exceptions` 的回调和顺序沿用原有入口。直接借用外部错误的兼容入口可以继续使用旧报告回调，原生 `report_all` 的 `Error` 适配需要原生或已有共享所有权。此批验收普通 Provider，延迟 Provider 在应用启动后登记的优先级另行核对。调试错误页与更广的诊断输出继续对账。

macOS ARM64／Rust 1.95.0 默认 36 项、Inertia＋Sanctum 40 项通过。实际主程序编译三语示例，Artisan 列出示例路由并运行公开消费者回归。真实 TCP 验证 503、自定义正文和响应头、GET／HEAD 探活及 SIGINT 退出 0。语言中间件会附加 private，按 Cache-Control 指令复核 no-store。默认和 Inertia／Sanctum／Fortify／Passport 两组全目标严格 Clippy、根工作区格式、三语站点、12 项浏览器检查及三个锚点通过。包注册、应用覆盖、回退、顺序和原生旧输入脱敏在 HTTP 测试消费者验证。此批未改动数据库或缓存驱动，Linux／Windows 归发布复验。证据 `target/tmp/lr02-errors-registration/`。

### 延迟 Provider 的错误规则优先级

固定 `7837d40d8` 的异常注册先处理 Provider，再处理应用。OpenRust 支持按类型解析服务后才装载的 Provider。父快照实测首次解析前由应用返回 402，解析后被套件的 409 覆盖。登记现在按套件和应用归入同一个异常处理器的两个有序位置，状态和渲染先尝试应用。生效后的套件渲染器可在应用返回 None 时回退，报告及最终响应回调仍先套件后应用。脱敏与忽略条件继续累加。

macOS ARM64／Rust 1.95.0 默认 22 项及 Inertia＋Sanctum 26 项通过。真实 Artisan 枚举夹具路由并运行回归。实际 TCP 复验首次服务解析返回 200、解析前后均 402、包回退和响应头顺序，GET／HEAD 探活及 SIGINT 退出 0。两个组合全目标严格 Clippy、工作区格式、三语站点、12 项浏览器检查与三个锚点通过。证据 `target/tmp/lr02-deferred-errors/`。这一补批不涉及数据库驱动，Linux／Windows 归发布复验。

### 服务端异常的调试 JSON 与浏览器诊断页

对照固定 `7837d40d8` 的 `docs/errors.md`、`crates/http/src/errors/mod.rs`、`page.rs` 及 `tests/errors.rs`。父快照复现普通原生错误的 JSON 缺少类型、文件与行号，HTML 缺少源码和请求上下文。默认调试 JSON 附带类型、来源和可用的位置，普通 JSON 与既有 API 信封均适用，保留历史 sources 字段。浏览器诊断页使用原生错误或 panic 的可靠位置，显示应用源码片段、当前行、视图位置、原因链、请求头和路由。调用栈复用标准库 Backtrace，在调试 HTTP 的现有轮询作用域内捕获。源码片段按原生调用位置读取，不依赖符号化选帧或额外依赖。

诊断源码读取限定在应用根内的普通源码／模板文件并限制大小。请求诊断过滤认证、Cookie、API 密钥和敏感头值，省略查询串。敏感路由使用模板，隐藏参数和 Referer。生产环境继续隐藏诊断，显式 abort_with 的公开消息可见。渲染器自身 panic 仍使用独立的最小回退。

macOS ARM64／Rust 1.95.0 默认 22 项、Inertia＋Sanctum 26 项通过。实际主程序验证生产和调试 HTTP、原生错误位置及行高亮、Blade 模板诊断、敏感路由、显式中止、探活和两次 SIGINT 退出 0。真实 Artisan 枚举路由并执行两项公开回归。默认和 Inertia／Sanctum／Fortify／Passport 的全目标严格 Clippy、根格式、三语站点、12 项浏览器检查与三个锚点通过。证据 `target/tmp/lr02-debug-errors/`。Linux／Windows 仍按发布矩阵复验。

### 应用错误页选择与失败回退

对照固定 `7837d40d8` 的 `crates/http/src/errors/mod.rs::error_view` 及错误页文档。父快照的实际 TCP 请求复现应用 4xx 被框架 404 覆盖，调试模式下失败的 404 模板把响应替换为 500。现在依次选择应用精确页、状态族页和框架默认页。保留已发布错误模板和原异常的状态及响应头。已选模板失败时，单独报告视图错误，通过内置页交付原响应，最终 respond 获得原始异常。调试模式的服务器错误继续使用诊断页，JSON 仍不进入 HTML 模板。

macOS ARM64／Rust 1.95.0 默认 23 项、Inertia＋Sanctum 27 项通过。实际主程序在调试与生产模式复验 404 精确页和状态族页、失败模板只报告一次、原异常回调、503 的 Retry-After 和 HEAD，验证探活与两次 SIGINT 退出 0。真实 Artisan 枚举路由并运行回归。默认与 Inertia／Sanctum／Fortify／Passport 的全目标严格 Clippy、根格式、三语站点、12 项浏览器检查和三个目标锚点通过。证据 `target/tmp/lr02-error-pages/`。Linux／Windows 按发布矩阵复验。

### 自定义异常渲染器返回的失败视图

对照固定 `7837d40d8` 的 `ErrorHandler::respond`、`render_failed_renderer` 和 `a_renderer_that_fails_is_rendered_and_reported_in_its_place`。父快照实际 HTTP 复现 renderer 返回缺失视图后仅发送空 500，无法解析 JSON。当前在最终 respond 前解析异常渲染器返回的视图和构造错误。视图失败保留名称和类型，走报告与默认渲染。最终 respond 和测试响应继续关联原异常，保留其响应头。正常返回的视图也先完成渲染，响应回调获得已渲染的响应及其 Content-Type。

macOS ARM64／Rust 1.95.0 默认 26 项、Inertia＋Sanctum 30 项通过。实际主程序在调试和生产模式复验缺失及有效 Blade 视图、JSON 500、原异常和响应头、单次报告、探活及两次 SIGINT 退出 0。真实 Artisan 枚举路由并执行定向 HTTP 回归。默认与 Inertia／Sanctum／Fortify／Passport 全目标严格 Clippy、根格式、三语站点、12 项浏览器检查及三个锚点通过。最终 respond 回调自身返回失败视图及文件替换的头部行为另行核对。证据 `target/tmp/lr02-renderer-failure/`。

### 最终异常响应回调返回的失败视图

对照固定 `7837d40d8` 的 `ErrorHandler::respond` 和 `ResponseBoundary`。父快照复现最终回调返回缺失视图仅发送空 500。最终回调之后复用异常响应准备，失败视图经默认渲染并按名称和类型报告一次，保留原异常断言和应用错误的自定义响应头。回退不再次进入渲染器或最终回调。有效的最终视图继续以其响应状态交付已渲染 HTML。

macOS ARM64／Rust 1.95.0 默认 27 项、Inertia＋Sanctum 31 项通过。实际主程序在调试及生产模式验证回调只进入一次、命名视图错误只报告一次、JSON 默认 500、原响应头和最终视图成功渲染。两次 GET／HEAD 探活及 SIGINT 退出 0。真实 Artisan 枚举路由并执行公开回归。默认与 Inertia／Sanctum／Fortify／Passport 全目标严格 Clippy、根格式、三语站点、12 项浏览器检查及三个锚点通过。附件打开失败及替换文件正文时的响应头继续核对。证据 `target/tmp/lr02-responder-failure/`。

### 异常附件的正文头与缺失回退

对照固定 `7837d40d8` 的 `ResponseBoundary::call`、`serve_pending_file`、`in_place_of` 及附件渲染测试。父快照实测异常返回的文件缺失后，内核重新进入异常处理，并让新正文携带旧的 content-encoding。现在渲染器或最终回调返回的待发送文件，在最终回调之后使用原有 File 逻辑打开。成功时保留响应状态与自定义非正文头，用文件的实际长度及正文替换占位值。打开失败直接使用应用默认异常渲染，不再次调用应用渲染器与最终回调，并保留原异常供断言。普通路由的延迟文件仍在 HTTP 内核处理。

macOS ARM64／Rust 1.95.0 默认 32 项、Inertia＋Sanctum 36 项通过。实际主程序以调试和生产模式验收两类回调的有效文件 503、正确文件媒体类型与长度、HEAD 无正文、缺失文件的默认 JSON 404、移除旧正文头、请求内单次回调、探活和两次 SIGINT 退出 0。真实 Artisan 枚举附件探针路由并执行原异常断言。默认与 Inertia／Sanctum／Fortify／Passport 全目标严格 Clippy、根格式、三语站点、12 项浏览器检查及三个锚点通过。证据 `target/tmp/lr02-exception-file/`。

## 测试服务替换与应用时钟

静态核对 OpenRust `253a06576f4eb0db521f105760deb05e08751e2b`、Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9`，并检查旧版 `origin/v0.x` `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 的测试模块，未找到可复用的 `swap`／`swap_as`。本次运行环境是 Windows，macOS 消费者回归待执行。以下差异仍开放。 [上游测试接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/testing.rs#L109-L216) · [上游测试教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/testing.md)

| 公开契约 | 当前调用链与差异 | 下一次消费者验收 |
| --- | --- | --- |
| 应用 `swap(T) -> Arc<T>`、`swap_as(Arc<T>) -> &Self` | 上游同步替换具体类型或 trait 绑定，创建应用后即可登记。`TestApp::instance(Arc<T>)` 同时支持这两种类型，但先等待 `boot`，再调用容器 `instance`。本地常规 Provider 登记、发现和 `boot` 均在此之前执行；把 `instance` 直接提前也需要解决 Provider 重新绑定覆盖替身的问题。 | 建议复用类型化容器并先核对启动期覆盖时机。由 HTTP 处理器、Provider 启动及首次运行的 Artisan 命令分别解析具体类型和 trait。核对共享 `Arc`、已有消费者持有原实例、另外一个应用的隔离、缺失绑定、延迟 Provider、真实工厂失败时可用替身启动，以及真实启动错误仍可观察。 [上游容器测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/container.rs#L453-L520) |
| `now`、`travel`、`travel_to`、`freeze_time`、`freeze_second`、`travel_back` | 上游在 `Application` 上同步控制时钟，`now()` 和日历位移使用 UTC，可接收 Jiff span、duration 或绝对时间。现有 `TestApp` 通过 `Date` 和异步 `Wormhole` 使用配置时区，回调另有作用域恢复语义。现有的纽约 DST、月末、负时间和范围错误用例约束公开行为。添加上游入口前先裁决兼容方案。`time_travel.rs` 已包含双应用实际 HTTP、Artisan 和模型写入，以及回调嵌套、错误和取消的消费者，当前快照未重跑。 | 在 macOS 以 Rust 1.95.0 重跑已登记消费者并核对直接应用入口、UTC 日历位移、时间戳、整秒、回到系统时钟和并发隔离。 [上游时钟测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/time.rs) |
| 签名 URL、会话及缓存的到期时间 | `UrlGenerator::has_valid_signature` 通过 `current_time` 读取所属应用时钟，Cookie 和会话处理器各有时钟调用链。`DatabaseSessionHandler` 写入 `last_activity`、读取和清理使用的 `cutoff` 仍直接计算系统时间，`FileSessionHandler` 则用系统时间比较文件修改时间。数组、文件和数据库缓存的 TTL 路径可追溯到 `cache::engine::now` 的系统时间。上游测试用应用时间实测签名、会话和缓存的过期边界。 | LR-02 用真实请求验证签名链接和同一 Cookie 在过期前、临界与过期后的行为，并核对两个应用的时钟隔离和会话清理。缓存时钟归 LR-04，分别验证应用控制的 TTL 与外部后端 TTL。 [上游签名测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/signed.rs) · [上游会话测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/session_database.rs) · [上游缓存测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/cache.rs) |

[简体中文](../../../../docs/zh-Hans/testing/mocking.md) · [繁體中文](../../../../docs/zh-Hant/testing/mocking.md) · [English](../../../../docs/en/testing/mocking.md) 已按当前 API 说明启动顺序和适用的时间消费者。

Windows／Node 24.15.0 对三语执行 `npm --prefix docs run build`，命令入口和版本来源 3 项、三语各 117 个导航章节及 119 份正文、VitePress 渲染均通过。固定上游索引与章节账本的 67 个入口逐项同序，Testing 对应的 15 个三语路径有效。Chrome 158 通过 `docs/tests/check_browser.mjs` 的两种前缀 12 组桌面及移动回归，另核对三语 Testing 锚点实际渲染出的服务注册和会话时钟说明。文档快照位于 `target/tmp/lr02-testing-contract/site/`。

### 应用服务替换候选

固定上游在 `Application::create` 时装配服务槽，`swap` 和 `swap_as` 直接替换类型对应的槽。OpenRust 的 Provider、编译期发现和 Registrar 在首次启动时登记，普通 `instance` 会被此时的同键绑定替换。隔离候选复用容器的类型键、绑定表示和同步／异步解析路径，将测试替身作为当前应用的优先实例。Provider 注册和启动都能读取先装入的替身，延迟服务可读取替身而跳过该键的 Provider 加载。已经构造的消费者仍持有自己收到的实例。`TestApp::instance` 沿用先启动再安装的调用顺序。 [固定替换 API](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/testing.rs#L190-L214) · [固定容器实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/container/services.rs)

候选三语 `testing/mocking.md` 说明具体类型与 trait、启动前安装和已有消费者。Windows／Node 24.15.0 运行 `npm --prefix docs run build` 通过，三语内容检查和 VitePress 构建通过。Chrome 通过 `/` 与 `/docs/` 下三语 `#mocking-objects` 六组页面检查。日志位于 `target/tmp/rel-v01-wsl/service-swap-candidate/`。

隔离源码基线为 `0a1929923247c732e4753d7fca54d7aadd5d8ead`，其框架、三语文档和 `Cargo.lock` 与接手续点 `54b3a7e2e` 一致。WSL2 Linux x86_64／Rust 1.95.0 通过构建守卫执行 `cargo test --locked --offline -p openrust-framework --test testing_service_swap --test container_offsets --test app_facade_api --no-fail-fast`，9 项通过。三个新增消费者覆盖 Provider 注册及启动、首个 Artisan 命令、HTTP 类型化注入、共享 `Arc`、未登记类型、已有消费者、跨应用隔离、延迟 Provider 与实际启动失败。其余六项覆盖现有容器与应用门面的行为。运行日志为 `target/tmp/rel-v01-wsl/service-swap-candidate.log`。

补丁 `target/tmp/rel-v01-wsl/service-swap-candidate/service-swap.patch` 的 SHA-256 为 `a6c15a8a8395d192414c9360f4ce351bb8a3426a30d44928cae95278d049b320`，通过 `rustfmt --check` 和 `git apply --check --whitespace=error`。LR-02 在 macOS 复验并合入，同时接续独立的应用时钟与 UTC 日历位移；本轮只验证默认 feature 的定向消费者。

以 `3a18631b14a74f6794054e4b488f51b46d3279b4` 为基线重制候选。旧消费者的 `assert_see` 已迁移为当前单参数签名。新增消费者验证 `TestApp::instance` 在 Provider 注册和启动后安装实例，HTTP 读取新实例与原有 Provider 快照。WSL2、Rust 1.95.0 下经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test testing_service_swap --test container_offsets --test app_facade_api --no-fail-fast`，分别通过 4、4、2 项。候选三语 VitePress 构建与六次浏览器页面访问通过。

补丁与日志位于 `target/tmp/rel-v01-wsl/lr02-service-swap-current/`。补丁 `service-swap.patch` 的 SHA-256 为 `a17d167228743d62cded5f7fb9fbd2e257def6b66b4bbeb7465669e7470a3db5`，已通过影响文件格式检查和 `git apply --check --whitespace=error`。本机当前可运行 Windows 与 WSL2，macOS 本机复验及候选合入待完成。

2026-12-25 在 `4f307f7a6` 主线重新接续。旧补丁在当前工作区不可见，按固定 v0.3.0 的签名实现 `Application::swap(T) -> Arc<T>` 与 `swap_as(Arc<T>) -> &Self`。启动前安装的替身按应用和类型键解析，Provider 同名注册时仍可取得替身，清除根实例后可重新使用普通绑定。Windows x64 和 Rust 1.99.0 使用守卫在隔离快照运行 `testing_service_swap`，两项通过，覆盖 Provider 注册及启动、HTTP 调用、跨应用隔离和延迟 Provider 的失败路径。旧候选的 WSL2 证据对应原快照，跨平台、Artisan 及启动后测试替换的全量组合归集中验收。[固定应用替换 API](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing.rs#L190-L214) · [固定容器消费者](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/container.rs#L453-L520)

### 应用时钟与 UTC 日历位移候选

固定 Laravel Rust 的根 `now()` 在应用作用域读取 UTC 时间。`Application::travel` 按 UTC 进行 Jiff 日历运算，`travel_to` 接收时间戳或带时区的瞬间；`freeze_time`、`freeze_second` 和 `travel_back` 同步更新当前应用。固定实现允许 Unix 纪元起至无符号纳秒上限减一的瞬间，UTC 月末按有效日期收束。OpenRust 候选复用既有 `TestClock`，在构造时供应用、`TestApp` 与 `DateFactory` 共享。已有 `Wormhole` 和局部回调继续按配置时区与原有范围工作。`now()` 与签名校验使用应用时钟；Cookie 会话和密码确认共用现有应用时间读取。 [固定时钟](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/clock.rs) · [固定时间消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/time.rs)

候选三语 `testing/mocking.md` 增补直接应用入口、UTC 月末位移及与原 `TestApp` 时钟的关系。Windows／Node 24.15.0 的 `npm --prefix docs run build` 通过，Chrome 在 `/` 与 `/docs/` 实际打开三语 `#interacting-with-time`，六组通过。构建和浏览器日志位于 `target/tmp/rel-v01-wsl/application-clock-candidate/`。

WSL2 源码归档标记为 `067446a926a46b82d27bd0118beaae7c8628c241`，框架、三语文档和 `Cargo.lock` 与接手续点 `fc8f3624c` 一致。首轮通过 UTC 与旧夹具测试以及同一签名链接的真实 TCP 截止秒检查。原样回传旧会话 Cookie 的测试发现过期载荷仍可读。二进制保留旧的 `confirmation_seconds` 独立符号，且库编译发生在两个会话源文件更新前，确认该轮编入旧的 Cookie 时钟。重编后过期响应进入根值 `null` 检查，原 JSON 断言拒绝这种根值，改为断言原始响应体。两轮日志位于 `target/tmp/rel-v01-wsl/application-clock-candidate/`。

最终在 WSL2 Linux x86_64／Rust 1.95.0 下经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test application_clock --test handler_urls --test time_travel --no-fail-fast`，12 项全部通过。覆盖 Unix 纪元和纳秒上限、UTC 月末及时间跨度、应用隔离、局部回调恢复、HTTP 和 Artisan、同一签名链接的 TCP 截止秒及同一原始 Cookie 的截止秒校验。日志 `target/tmp/rel-v01-wsl/application-clock-candidate.log`，补丁 `target/tmp/rel-v01-wsl/application-clock-candidate/application-clock.patch` 的 SHA-256 为 `d07903c59aa7034f20c30385d513ef705942983eaff897c781b7f23ca85579d8`。macOS 本机验收及正式合入仍开放。

三个 LR-02 候选已在同一基线解决 `Application` 方法插入位置的冲突，并将三库会话夹具改为调用 `Application::travel_to`。组合补丁 `target/tmp/rel-v01-wsl/lr02-testing-combination/lr02-testing-combination.patch` 的 SHA-256 为 `65d8eac7c18327eda4c1d97589d10674851ea0dbb88400eca8a5c2696a42ed0c`，已通过 `git apply --check --whitespace=error`。合并后的三语文档通过构建及两个主题在 `/` 与 `/docs/` 的 12 组 Chrome 检查，日志与组合补丁同目录。组合运行验收使用项目内脚本 `target/tmp/rel-v01-wsl/run-lr02-testing-combination.sh` 接续。

2026-12-04，WSL2 Linux x86_64／Rust 1.95.0 用上述组合补丁和锁文件，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test application_clock --test session_clock_contract --test testing_service_swap --test handler_urls --test time_travel --no-fail-fast -- --nocapture`。五组共 20 项通过。会话消费者通过 SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 的真实连接验证 HTTP 写入、等值读取以及 Artisan 清理。同一快照也验证文件和数组会话、服务替换的启动顺序与应用隔离、TCP 签名链接及原始 Cookie 的截止秒。日志为 `target/tmp/rel-v01-wsl/lr02-testing-combination.log`，隔离数据库进程已退出。该证据用于 macOS 本机复验及候选合入，REL-V01 的原生 Linux 最终组合仍开放。

主线已包含 `661ecc44083979db0608e303870df613179ba442` 的原生应用时钟实现与三语说明。该提交的 `time_travel` 在 WSL2、Rust 1.95.0、`inertia` 下通过 7 项，包含 HTTP、Artisan 和模型消费者。应用时钟后续进入 macOS 本机及最终平台组合复验。会话清理边界继续按下节跟踪。 [应用原生时间位移验收](../07-01/README.md#应用原生时间位移)

### 会话读取与清理的过期边界

在 OpenRust `d240df080` 与固定 `7837d40d8` 逐个核对存储时钟。上游数据库用应用时钟写入 `last_activity`，读取保留等于截止值，清理只删除小于截止值的记录。OpenRust 的数据库读取也保留等值，但清理使用 `<=`，同一记录在边界仍可读、仍会被清理。用独立 SQLite 3.42.0 将源码中的谓词应用于截止值前、等于及后各一条记录，实际重现这一差异。该验证覆盖查询条件。HTTP 与 Artisan 回归在 macOS 执行。 [上游数据库存储](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/session/database.rs) · [上游 HTTP 回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/session_database.rs)

固定上游将数组会话对应的内存存储读、写和清理统一到应用时钟，OpenRust 使用 `Instant`。文件存储在上游按应用时间比较系统文件修改时间，读和清理都使用严格 `>`，写文件仍由操作系统更新 mtime。OpenRust 文件读取使用 `>`，清理使用 `>=`，两者直接读取系统时间。用隔离文件的真实 mtime 执行两个边界谓词，分别保留及删除恰达到有效期的文件。移植时应在进入 `spawn_blocking` 前捕获所属应用时钟，沿用已有安全文件访问、锁与原子写。 [上游文件及内存存储](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/session/store.rs)

恢复顺序先验证数据库 `session:garbage-collect` 和持有原 Cookie 的 HTTP 读取在同一截止值上的一致性，再验证数组的并发应用隔离和文件驱动的 mtime 边界。草拟的三个消费者已用 Rust 1.95.0 `rustfmt --check` 解析，尚未编译或运行。夹具和 SQLite 日志在 `target/tmp/lr02-session-contract/`。Windows 会话未找到授权的 macOS 入口，Docker 引擎当前不可连接。macOS 上由 LR-02 接续运行 Rust 及三库验收。另按固定上游的并发退出用例核对在途请求能否重新保存已删除的会话。 [上游并发退出测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/session_stores.rs)

实现接缝在 `SessionServiceProvider` 与 `SessionManager`。HTTP 工厂直接构造数据库处理器，设备查询及 Artisan 清理另走 `database_handler()`，文件清理和 HTTP 共享 `file_handler()`。修改时要覆盖这些路径，并核对处理器直接构造与应用管理的默认时钟。现有初始迁移的 `last_activity` 为整数，固定上游数据库用 `Timestamp`。边界用例应先使用当前记录格式验收，精度或列类型变更须按 LR-03 单独核对。

三语测试教程补充数组会话当前使用单调时钟。Windows／Node 24.15.0 经构建守卫运行 `npm --prefix docs run build`，内容及站点构建通过。Chrome 158 在 `/` 与 `/docs/` 验证三语教程的实际锚点和时钟说明，共六组通过。 [简体中文](../../../../docs/zh-Hans/testing/mocking.md#interacting-with-time) · [繁體中文](../../../../docs/zh-Hant/testing/mocking.md#interacting-with-time) · [English](../../../../docs/en/testing/mocking.md#interacting-with-time)

#### Linux x86_64 消费者复现

在 WSL2 `x86_64-unknown-linux-gnu` 安装项目内 Rust 1.95.0 工具链，核对官方组件校验值。使用 `067446a926a46b82d27bd0118beaae7c8628c241` 的独立 Git 归档及原 `Cargo.lock`，仅叠加临时消费者。经构建守卫执行 `cargo test --locked --offline -p openrust-framework --test session_clock_contract --test time_travel --test typed_session --no-fail-fast`。`readelf` 确认新测试程序为 x86-64 ELF64。三个新用例通过编译，并分别在实际入口复现了以下差异。

| 消费者 | 实际结果 |
| --- | --- |
| SQLite 数据库会话 | 冻结时间后，经 Web 路由写入 `last_activity` 仍取系统时间。该断言先失败，数据库的截止值清理仍以此前 SQL 探针为证据。 |
| 数组会话 | 并发请求两个独立应用。推进其中一个应用的时钟后，该应用仍通过原 Cookie 读到已保存值。 |
| 文件会话 | 手动固定文件 mtime，测试应用内运行 `session:garbage-collect`。将应用时钟推进到超期后，旧会话文件仍存在。 |

同轮类型化会话用例通过。现有 `time_travel` 有两项通过，一项覆盖 HTTP／Artisan／模型的组合用例在读取语言服务时失败。该夹具替换了 `app` 配置却缺少 `locale`，HTTP 返回 500。初次编译时，新夹具的配置加载回调捕获变量，改用公开接口要求的函数指针后通过编译。原结果保存在 `target/tmp/rel-v01-wsl/session-consumers-corrected.log`。

在同一隔离快照的既有夹具中补 `locale: en`，执行 `cargo test --locked --offline -p openrust-framework --test time_travel --test typed_session --no-fail-fast`。时钟三项和类型化会话一项全部通过，确认原 HTTP 500 来自夹具配置。该修正目前保留在临时快照，结果见 `target/tmp/rel-v01-wsl/time-positive.log`。会话存储的三项功能差异仍待修复。

#### 会话时钟修复候选

候选基线为 OpenRust `0a1929923247c732e4753d7fca54d7aadd5d8ead`。补丁位于 `target/tmp/rel-v01-wsl/session-candidate/session-clock.patch`，SHA-256 为 `31fe9965c838d6ec253c20dc0d1225d89faf1f9d03db453dd87935e1227c3086`，通过 `git apply --check --whitespace=error`。补丁包含会话实现、三个回归消费者、既有夹具的语言配置和三语测试教程，当前仅用于隔离预验收。

会话 Provider 把同一应用的 `TestClock` 传给数据库、数组及文件处理器。数据库写入、读取、设备索引和清理统一使用该时钟，整数秒记录在恰等于截止值时保留。数组采用应用时钟记录写入及计算有效期。文件处理器先在请求任务中取得时钟，再进入阻塞文件操作，读和清理均以实际 mtime 为基准。普通应用使用系统时钟，文件原子写入和 mtime 来源沿用既有实现。

WSL2 Linux x86_64／Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test session_clock_contract --test time_travel --test typed_session --test session_database --no-fail-fast`。八项实际用例通过，包含原来失败的数组隔离、SQLite 读写及 Artisan 等值清理、文件 mtime 的 Artisan 清理，以及时钟和类型化会话回归。MySQL 测试函数因缺少 `TEST_SESSION_MYSQL_URL` 未执行数据库路径，PostgreSQL 未运行。三语候选 `npm --prefix docs run build` 及 Chrome 的 `/` 和 `/docs/` 六组渲染检查通过。日志位于 `target/tmp/rel-v01-wsl/session-candidate.log` 和 `target/tmp/rel-v01-wsl/session-candidate/`。正式合入由 macOS 主线接续，并在相应三库复验。并发退出后旧请求能否重新保存已删除会话另行核对。

同一候选补跑 `cargo test --locked --offline -p openrust-framework --test session_http file_sessions_persist_across_applications_and_prune_expired_files -- --exact`，真实 TCP 文件会话用例通过。覆盖普通进程使用系统时钟、两个应用共享会话目录、加密载荷、轮换和过期清理。日志为 `target/tmp/rel-v01-wsl/session-candidate-tcp.log`。

#### 三库消费者复验

2026-12-04 在同一源码基线追加三库回归，应用通过自身数据库连接打印实际版本，使用 `REQUIRE_SESSION_CLOCK_DATABASES=1` 和 `REQUIRE_SESSION_MYSQL=1` 禁止缺失连接时跳过。WSL2 Linux x86_64、Rust 1.95.0／`Cargo.lock` 下实际运行 SQLite 3.54.1、独占环回 MySQL 8.4.13 与 PostgreSQL 18.7。消费者分别断言 HTTP 写入冻结秒、Artisan 保留等值记录、越过一秒后 HTTP 读不到旧载荷、Artisan 删除另外一条逾期记录。两个服务各使用项目内临时数据目录，运行后停止。

经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test session_clock_contract --test time_travel --test typed_session --test session_database --no-fail-fast -- --nocapture`，11 项通过。包含三库边界、数组隔离、文件清理、SQLite 和 MySQL 存储往返、时间位移及类型化会话。日志 `target/tmp/rel-v01-wsl/session-clock-three-db.log`，补丁 `target/tmp/rel-v01-wsl/session-candidate/session-clock-three-db.patch` 的 SHA-256 为 `6429dcaf6804fd258170915782bcde6d0ba84c0d7c8048859f6dbf68777a4aa0`。

最终夹具使用 Schema Builder 创建与骨架迁移一致的 `last_activity` 整数列和索引。重新在上述三库运行 `cargo test --locked --offline -p openrust-framework --test session_clock_contract -- --nocapture`，5 项全部通过。接续使用 `target/tmp/rel-v01-wsl/session-candidate/session-clock-three-db-schema.patch`，SHA-256 为 `388d034739cfb6115d7197ca29f15d11af8cf7cb06a712b7c45dc684357ae487`，通过 `rustfmt --check` 和 `git apply --check --whitespace=error`。日志 `target/tmp/rel-v01-wsl/session-clock-three-db-schema.log`。macOS 本机验收、正式合入和 REL-V01 保持开放。

2026-12-10，以 `f4711446fc519bd220d238c46c3cd28df50b9670` 重制候选，合并时保留当前主线的会话条件写入和应用时钟。三库夹具使用 `Application::travel_to` 控制所属应用时钟，通过 `first_row` 读取实际存储行。WSL2、Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --test session_clock_contract --test session_http`，通过 5 项截止值消费者与 19 项 HTTP 回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13 均在截止秒保留旧会话，超过一秒后无法读取旧载荷且 Artisan 清理过期记录。数组应用隔离、文件实际修改时间与 Redis 8.10.3 条件写入回归也通过。

候选三语站点构建、六次浏览器访问和影响文件格式检查通过。补丁与日志位于 `target/tmp/rel-v01-wsl/lr02-session-clock-current/`。`session-clock.patch` 的 SHA-256 为 `8ebde7b2f48224db65e11191c7182eb1dfe533cbab227daae405ec2b695267e0`，通过 `git apply --check --whitespace=error`。macOS 本机复验、候选合入及 REL-V01 仍开放。

#### 并发失效后的会话保存

固定 Laravel Rust 的会话中间件依据首次读取是否取得载荷，向 `SessionStore::write` 传递 `Write::Existing` 或 `Write::New`。数据库仅对前者执行按 ID 更新，Redis 使用 `SET XX`。上游 `tests/session_database.rs` 用两个并行 HTTP 请求断言，先开始的请求在退出完成后返回时，原会话 ID 仍无持久记录。 [固定存储契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/session/store.rs) · [固定数据库消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/session_database.rs)

本仓 `StartSession` 在路由返回后调用 `Store::save`。`Store::start` 读取载荷时没有保留写入来源，`SessionHandler::write` 也没有区分两种写入，数据库实现一律调用 `upsert`。已确认接口和数据库调用链有差异。接续由 LR-02 维护者先用受控请求顺序复验退出后保存，再核对数组、文件、Redis 及加密包装，保留现有处理器的公共调用契约。当前时钟候选的验收范围是会话过期。

以 `329f9dbb7` 为父快照实现 `Write::Existing` 和 `Write::New`。请求在读取和 ID 轮换时记录写入模式。数据库现有记录只按 ID 更新。数组在同一锁内检查和写入，文件在现有写入与删除锁内检查并发布，Redis 使用带有效期的 `SET XX`。加密包装转交模式。自定义处理器可通过 `SessionHandler::write_with_mode` 接入，默认仍调用其原有的 `write`。自定义缓存存储可提供原子的 `put_if_present`。

WSL2／Linux x86_64、Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --test session_http --test session_database`，通过 HTTP 19 项和存储 3 项。真实 TCP 验证加密数组、文件和 Redis 会话在失效后的保存行为，新 ID 继续正常读写。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均验证现有记录条件更新。Redis 8.10.3 验证具名连接和前缀。三语站点构建、六次浏览器访问和全工作区格式检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-session-write-mode/`。日常 macOS、REL-V01 平台组合和其他自定义缓存驱动的条件更新各按实际契约继续验收。

SQLite 应用认证入口另通过 `cargo test --locked --offline -p openrust-framework --test session_authentication session_authentication_on_sqlite -- --exact`，执行 1 项，过滤 7 项。
