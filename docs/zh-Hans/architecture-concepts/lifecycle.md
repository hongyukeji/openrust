# 请求生命周期

Tokio 入口将 `app::configure().try_create()` 交给 `openrust::foundation::run_application`。框架先选择运行入口，再创建应用。无参数时调用 `Application::start()` 运行 HTTP，首个参数为 `artisan` 时调用 [`Application::handle_command`](../digging-deeper/artisan.md)。

在 `bootstrap/app.rs` 中，`app::configure()` 从 `Application::configure()` 创建 `openrust::foundation::ApplicationBuilder`。通过 `app::create()` 直接获取应用，或用 `try_create()` 向进程入口传播装配错误。独立宿主可用 `Application::configure_at(base_path)` 指定根目录。引导时加载环境和配置，执行所有普通 Provider 的 `register`，再执行各 Provider 的 `boot`，然后注册共享路由。进程环境变量优先于环境文件。

进程环境中的绝对路径 `APP_BASE_PATH` 优先。未设置时，源码构建使用构建时记录的应用 crate 目录，`cargo run --release` 也采用这条规则。启用 `standalone` 特性的构建使用可执行文件所在目录。HTTP 和 Artisan 都从选定的应用根目录读取 `.env`，启动时的工作目录不影响选择。

使用 `cargo build --release --locked --features standalone` 构建，把 `target/release/main`（Windows 上为 `target/release/main.exe`）与 `resources/views/welcome.blade.html` 一并放入发布目录，保留视图文件的相对路径，即可整体迁移。二进制与应用分开部署时，将 `APP_BASE_PATH` 设为应用根目录的绝对路径。部署静态资源时，按原相对路径保留 `public/`。使用默认公共磁盘挂载时，将要公开的存储文件放在 `storage/app/public/` 或配置的目录中。

HTTP Kernel 创建时应用中间件配置，引导后解析路由中间件栈，完成后才绑定监听端口。Console Kernel 引导同一个应用，随后注册命令。

HTTP 内核运行[中间件](../the-basics/middleware.md)，并通过框架[路由器](../the-basics/routing.md)分发请求。名为 `home` 的路由通过 `HomeController::index` 处理 `GET /`。可通过 `APP_HOME_URL` 设置 `app.home_url`，目标支持有效的路径或绝对 HTTP(S) URL，原请求的查询字符串追加在目标已有查询参数之后、片段之前。`APP_HOME_URL` 默认为空字符串。未设置、留空、目标无效或会跳回当前页面时，`HomeController::welcome` 在 `/` 直接渲染 `resources/views/welcome.blade.html`。Blade 视图通过 `config()` 读取应用名称和版本，通过 `app()->currentLocale()` 读取当前应用语言。修改模板后，下次请求即可看到结果。

`bootstrap/mod.rs` 使用 `openrust::application_defaults!(crate)` 登记源码根目录、配置加载、包和服务提供者、服务发现和数据填充。`Application::configure()` 自动应用这些默认值。独立宿主用 `configure_at(path)` 自行装配。`bootstrap/app.rs` 直接用 `openrust::db::migrations!(fn migrations = "database/migrations");` 声明迁移清单。

默认应用通过 `bootstrap/app.rs` 中的 `with_routing(|routing, _| { … })` 声明 Web 路由、API 路由、广播频道及健康路径。Web 路由使用[默认 Web 中间件组](../the-basics/middleware.md)。Provider 注册后，应用自动发现已编译模块中的 `#[command]` 和 `#[schedule::tasks]`。默认的 `routes/channels.rs` 为已认证用户声明 `default-channel` 私有频道。广播服务仍需配置驱动，gRPC 按需安装。应用引导完成后，`/up` 处理器返回 `200 OK`。


路由或中间件返回 HTTP 错误时，内核应用 `bootstrap/app.rs` 中声明的[异常渲染策略](../the-basics/errors.md#将异常渲染为-json)。

延迟 Provider 在首次解析服务时加载。Console Kernel 在注册命令前加载所有剩余延迟 Provider；HTTP Kernel 保留未使用项。执行顺序及异步解析见[延迟服务提供者](providers.md#延迟服务提供者)。

## 启动配置与服务初始化

同步的 `create()` 和 `try_create()` 在调用线程选择环境并定稿启动配置。Artisan 进程在创建应用前读取 `--env`。包默认配置写在 `ServiceProvider::config` 中。配置未缓存时，按 Provider 的顺序运行该钩子，使用 `merge_startup_config` 保留应用覆写。命中配置缓存时直接使用已定稿的值。

`with_auth`、`with_routing` 和 `with_middleware` 按声明顺序读取这份配置。它们在应用跨线程共享前执行完毕，可以捕获 `Rc`。I/O 和服务绑定初始化放在异步 `register` 和 `boot` 中。这两个钩子修改运行期配置时，启动回调不会再次执行。嵌入式宿主需要指定环境时，应在创建应用前选好。

## 使用 Axum 承载应用 {#serve-with-axum}

通过 `Application::into_router()` 将 OpenRust 应用交给自建的 Axum 监听器。首个请求完成 HTTP 内核启动。如果需要在监听前取得 Provider 或配置错误，可在转换前调用 `app.boot().await`。HTTP 内核运行应用路由和中间件。监听器、连接超时和关停由你的服务器管理。

启动失败时，已配置的探活入口对 GET 和 HEAD 返回 503，其他请求返回 500。服务器日志记录启动错误。Artisan 启动时生命周期回调失败，命令会在标准错误中报告原始原因。回调发生 panic 时会同时显示可取得的源码位置。

```rust
let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
axum::serve(listener, app.into_router()).await?;
```

## 请求完成事件 {#request-handled}

中间件执行结束或异常渲染为响应后，HTTP Kernel 在当前应用作用域派发 `openrust::foundation::http::events::RequestHandled`。使用现有 `Event::listen` 或 `Event::listen_class` 监听 `OpenRust\Foundation\Http\Events\RequestHandled`。事件提供 `request`、`response` 元数据快照（`RequestParts` / `ResponseParts`）、独立的 `attributes` 属性映射、`route_name` 及单调时钟计量的 `duration: Duration`。创建事件不读取或缓冲正文，流式响应保持流式；事件表示响应生成完成，不表示下载发送完成。请求在生成响应前被取消时不派发。

`RequestHandled.request_started_at` 为请求开始时的 Unix 毫秒时间（`i64`），在中间件和错误渲染前采集。`duration` 继续用单调时钟计算；统计窗口应直接使用开始时间判断。

`RequestHandled.response_content` 仅共享 JSON／文本构造或 `Response::set_content` 已缓冲的字节，`Response::get_content` 可读取这些已知内容。不透明正文和流返回 `None`；观察事件不会读取或缓冲流。
