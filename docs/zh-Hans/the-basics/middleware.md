# 中间件

应用的 Web 组在 `bootstrap/app.rs` 中通过 `web.append(default_middleware)` 注册默认中间件。它定义在 `app/http/middleware/mod.rs`，默认将请求交给下一层。

扩展通过 `registrar.middleware()` 注册中间件。应用在构造时执行 `with_middleware`，因此回调可以捕获 `Rc`。HTTP 内核装配中间件栈时，先按注册顺序应用扩展声明，再应用全局、`web` 和 `api` 栈的应用配置。例如，`middleware.remove::<Audit>()` 可以移除扩展直接注册的 `Audit`。回调执行时无法检查服务提供者在后续启动阶段才添加的成员。

在 `bootstrap/app.rs` 的 `with_middleware` 闭包中配置全局中间件，使用 `append` 追加或 `prepend` 前置。用 `RouteGroup::middleware` 为路由组设置中间件，用 `Route::middleware` 为单条路由设置中间件。

全局中间件包裹路由匹配过程，也能读取 404 和 405 响应。匹配路由后，先执行外层路由组的中间件，再执行内层路由组和单条路由的中间件。每一层都可以调用 `next.run(request).await` 继续执行并读取返回的响应，也可以直接返回响应，跳过其余中间件和路由处理器。

## 生成中间件 {#generating-middleware}

```sh
./artisan make:middleware Admin/EnsureTenant
```

命令会创建 `app/http/middleware/admin/ensure_tenant.rs` 并声明对应的 Rust 模块。生成的中间件默认把请求交给下一层。启用时，可将实例挂到路由或路由组，也可在 `with_middleware` 中调用 `middleware.append(std::sync::Arc::new(crate::app::http::middleware::admin::ensure_tenant::EnsureTenant))`。

默认保留已有源文件。传入 `--force` 才会覆盖。需要自定义模板时，执行 `./artisan stub:publish` 后编辑 `stubs/middleware.rs.stub`。

## 以异步函数编写中间件 {#function-middleware}

按值中间件可在 `Request` 前提取 `openrust::http::RequestId`。提取器优先使用应用已设置的标识，其次读取请求头，缺失或无效时生成新标识。启用 `inertia` 后，用 `openrust::inertia::Inertia` 要求请求带有 Inertia 状态，或用 `Option<Inertia>` 允许状态缺失。

在 `StartSession` 之后，按值 `#[middleware]` 函数可在 `Request` 前声明 `openrust::session::Session`。在 `next.run(request).await` 前后使用这个句柄代替 `request.session()`。下游运行时独占会话存储。未启动会话时提取失败。

按值传入 `Request` 时，`#[middleware]` 生成与函数同名的类型。注册 `pass_through` 时不加括号。`Next` 后的配置参数成为元组字段。`Request` 前的参数使用 Axum 的 `FromRequestParts<()>` 提取，失败时直接返回拒绝响应，不调用下游。返回值可用 `Response` 或 `openrust::Result<Response>`。

```rust
use openrust::http::{Next, Request, Response, middleware};

#[middleware]
async fn pass_through(request: Request, next: Next) -> openrust::Result<Response> {
    Ok(next.run(request).await)
}
```

`make:middleware` 生成 `openrust::http::Middleware` 实现。其 `async fn handle(&self, request: Request, next: Next) -> openrust::Result<Response>` 可以把 `next` 传给接收 `Next` 的辅助函数。保留借用请求的实现时，导入 `openrust::contracts::http::Middleware`，将 `Next<'a>` 改为 `openrust::http::BorrowedNext<'a>`。

使用 `#[middleware]` 把函数转换为类型化中间件工厂。在 `&mut Request` 和 `BorrowedNext` 之前声明路由抽取项和服务依赖，在其后声明配置值。生成的工厂创建中间件值，每次请求会克隆配置值。函数可返回 `Response` 或 `Result<Response, HttpError>`。

```rust
use openrust::{
    http::{HttpError, BorrowedNext, Request, Response, StatusCode, abort, middleware},
    routing::{Params, Router, RoutingError},
};

#[derive(serde::Deserialize)]
struct Article {
    id: u64,
}

#[middleware]
async fn match_parity(
    Params(article): Params<Article>,
    request: &mut Request,
    next: BorrowedNext<'_>,
    expected: u64,
) -> Result<Response, HttpError> {
    if article.id % 2 != expected {
        return Err(abort(StatusCode::NOT_FOUND, "找不到文章", Default::default()));
    }
    Ok(next.run(request).await)
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/articles/{id}", || "Article")
        .middleware(match_parity(0));
    Ok(())
}
```

函数式与 Trait 中间件共用请求、异常渲染和下游处理。可通过 `without_middleware_type::<MatchParity>()` 按类型排除示例中间件。

## 默认语言中间件 {#locale-middleware}

框架自动装配 `openrust::http::middleware::SetLocale`，在安全 Web 路由的 Cookie 解密和队列之后、普通 Web Session 之前执行；无状态 API 不读取偏好 Cookie。保存、关闭、执行顺序及回调见[自动与固定语言](../digging-deeper/localization.md#locale-preference)和[自定义语言选择](../digging-deeper/localization.md#custom-locale-selection)。[URL 选择](../digging-deeper/localization.md#locale-query)与[`app.locale_header`](../digging-deeper/localization.md#locale-header)可独立配置或关闭。默认候选在启动时从[应用翻译资源](../digging-deeper/localization.md#available-locales)发现，显式候选列表优先。

## 命名组与优先级

在 `with_middleware` 中通过 `middleware.web` 或 `middleware.api` 配置默认组。`append` 和 `prepend` 添加条目。`remove::<M>()` 移除类型为 `M` 的直接中间件条目，包括已注册别名。`replace` 在同类型条目的首个位置完成替换，目标不存在时保持该组原样。操作按调用顺序执行。

`contains::<M>()`、`names()` 和 `is_empty()` 可在配置过程中检查组成员，返回能够解析的直接中间件类型。Web 默认组包含会话栈，应用配置会话驱动后启用。

在 `with_middleware` 中用 `group` 注册命名组，用 `alias` 注册单个实例。组成员可以是 `MiddlewareEntry::Instance`，也可以用 `MiddlewareEntry::named` 引用另一个组或别名。通过 `middleware_name` 将组名或别名附加到路由或路由组。名称缺失或引用成环会使应用在监听前启动失败。

用 `priority` 传入按执行顺序排列的具体中间件类型 ID，例如 `TypeId::of::<Authenticate>()`。框架先展开组，再将顺序颠倒的高优先级项移到它前面遇到的低优先级项之前。未列入优先级的条目保留彼此的相对顺序。同一个实例经多次引用时只执行一次。优先级作用于路由中间件链。全局中间件按配置顺序在路由链外层运行。

`Authenticate::via::<G>()` 默认沿用 `Authenticate` 的优先级，在限流前确定请求身份。要单独调整某个守卫的顺序，在 `priority` 中指定 `TypeId::of::<openrust::auth::AuthenticateVia<G>>()`。

在路由或路由组上用 `without_middleware("name")` 排除指定的别名或组。排除也适用于通过嵌套组引用的同一实例。全局中间件仍会执行。

## 可终止中间件

实现 `TerminableMiddleware`，在 HTTP 传输层释放响应正文后取得请求和响应的元数据。在 `with_middleware` 中用 `append_terminable`、`prepend_terminable` 或 `alias_terminable` 注册。向组内加入具体实例时用 `MiddlewareEntry::terminable`。

内核先按解析后的顺序调用匹配路由的终止回调，再调用全局回调。请求处理与终止阶段使用同一个已注册实例。传输层消费流式正文期间，终止回调会等待。客户端断开并且传输层释放正文时也会执行回调。

直接调用 `Kernel::handle` 的应用应在传输结束后，用请求和响应部件调用 `Kernel::terminate`。内置 HTTP 服务会自动处理。

优雅退出时，内置 HTTP 服务停止接受新连接，等待现有连接和终止回调结束后再退出。

## 默认 Web 和 API 组

配置会话驱动后，默认 `web` 组依次运行 `EncryptCookies`、`AddQueuedCookiesToResponse`、`StartSession`、`ShareErrorsFromSession`、`PreventRequestForgery` 和 `SubstituteBindings`。默认 `api` 组运行 `SubstituteBindings`。

### API 请求限流

默认 `api` 组不启用限流。先按[路由限流](routing.md#定义限流器)在服务提供者的 `boot` 方法中注册命名策略，再在 `with_middleware` 中启用：

```rust
.with_middleware(|middleware, _| {
    middleware.throttle_api(Some("api"), false);
})
```

参数须显式传入：`Some("api")` 选择 `api` 策略，`false` 保持当前后端。传入其他名称可选择对应策略，传入 `None` 可关闭默认 API 组内的限流。多次调用时使用最后指定的策略；此方法不会代替应用注册策略。

第二个参数传入 `true` 时会调用 `throttle_with_redis()`，将 API 及其他路由的 `throttle` 别名统一切换为 Redis。后续传入 `false` 不会撤销该切换。

默认 API 组依次执行 `stateful_api()` 启用的有状态会话中间件、限流中间件和 `SubstituteBindings`。通过 `group("api", ...)` 显式替换组时，以自定义组为准，不受 `throttle_api` 调用顺序影响。

## 向现有组追加 {#append-existing-group}

在路由注册阶段，包括 Provider 的 `load_routes_from` 回调中，使用 `Route::push_middleware_to_group` 向已有组追加，不替换原生 Cookie、Session 或优先级装配。不存在的组会创建；同名条目或同一实例不会重复追加。分组回调已持有路由器时使用 `Router::push_middleware_to_group`；注册错误正常返回。组排除和解析后的路由元数据也包含这些条目。

```rust
use openrust::{routing::MiddlewareEntry, support::facades::Route};

Route::push_middleware_to_group("web", MiddlewareEntry::named("auth.session"))?;
```

## 修改应用中间件栈 {#edit-application-middleware}

用 `middleware.trust_only_hosts(["shop.example.com", "*.partner.test"])` 指定字面主机名单。匹配忽略大小写和端口。`*.partner.test` 只接受子域，不包含 `partner.test` 本身。空名单拒绝所有主机。默认 `TrustHosts` 使用 `APP_URL` 的主机及其子域。`local` 和 `testing` 环境跳过主机检查。正则名单仍使用 `trust_hosts(patterns, subdomains)`。

全局中间件 `openrust::http::middleware::SecurityHeaders` 在响应缺少对应头时补充 `X-Frame-Options: SAMEORIGIN` 和 `X-Content-Type-Options: nosniff`，包括错误响应。应用显式设置的 `X-Frame-Options: DENY` 等值优先。要仅在 Web 组启用，可用 `middleware.remove::<SecurityHeaders>().web(|web| { web.prepend(SecurityHeaders); });`。

在 `with_middleware` 中调用 `MiddlewareConfig::remove::<M>()` 或 `replace(...)`，可修改全局、Web 和 API 栈中的匹配项。在 `web` 或 `api` 回调中调用同名方法即可单独修改一组。替换项插入每个栈的第一个匹配位置，其余匹配项会被移除。`contains` 和 `remove` 均可通过 Tower 层类型或 `Layer<L>` 匹配。要更改自定义命名组的内容，请修改它的注册。

使用 `insert_before::<M>(...)` 和 `insert_after::<M>(...)`，可在全局栈指定类型的前后插入中间件。使用 `replace_global::<M>((first, second))` 按元组顺序替换指定类型。指定类型缺席时跳过编辑。要围绕一组替换项插入，先调用 `replace_global`，再按同一类型插入。多次前插时最新项排在最前，多次后插时最新项排在最后。

`TrimStrings::except` 保留默认密码字段例外，并添加指定路径。对已有实例使用 `trim.extend_exceptions(paths)` 追加例外。裁剪只移除首尾的 Unicode 空白字符和 NUL 字符。

```rust
use openrust::{
    http::middleware::{ConvertEmptyStringsToNull, TrimStrings},
    http::MiddlewareConfig,
};

fn configure(middleware: &mut MiddlewareConfig) {
    let trim = TrimStrings::except(["reference"]);
    middleware.replace(trim).remove::<ConvertEmptyStringsToNull>();
}
```

## HTTP 方法覆写 {#spoof-methods}

全局 `SpoofMethods` 中间件允许 POST 表单在路由匹配前选择 PUT、PATCH 或 DELETE。表单可使用隐藏字段 `_method`，客户端也可发送 `X-HTTP-Method-Override`。该请求头包含文本值时优先使用它，原始传输方法仍可通过 `get_real_method()` 读取。

```html
<form method="post" action="/reports/1">
    <input type="hidden" name="_method" value="PATCH">
</form>
```

multipart 表单需要把 `_method` 放在首个文件字段前。没有声明长度或超过全局缓冲额度的 URL 编码表单，可通过请求头或查询参数指定覆写方法。应用需要自定义策略时，使用 `MethodOverride::new`。

## Tower 层 {#tower-layers}

用 `MiddlewareGroup::apply_to_router(router)` 在 Axum 匹配路由前执行中间件，未命中的请求也会经过该组。独立组请直接传入实例；未解析的名称和未初始化的有状态 API 中间件会在组装时触发 panic。原生 Tower 中间件可实现 `openrust::http::Around`，用 `AroundLayer` 包装，通过 `call_next(next, request).await` 转发请求。

复用已配置的 Web 或 API 组时，默认成员和编辑顺序都会保留。普通路由在应用组装时解析名称；独立路由使用调用时已有的配置递归展开嵌套组，遇到循环引用会拒绝装配。

用 `openrust::http::layer` 包装服务错误类型为 `Infallible` 的 Tower 层，可应用到单条路由、路由组、资源动作或全局中间件栈。在 `with_middleware` 中通过 `prepend` 或 `append` 注册全局层。全局层也处理路由错误响应，GET 和 HEAD 健康探测会跳过全局栈。Tower 层传递原生 HTTP 请求时，处理器在当前应用中运行。可用 `without_middleware_type` 按层类型排除继承的路由层。

Tower 层可在收到响应后再次调用内层服务，例如使用 `RetryLayer`。重试策略为每次重放提供新的正文。全局层和路由层也可并行调用内层服务。每次调用使用独立的请求与会话状态，层选中的响应将该次调用的状态和排队 Cookie 带回外层中间件。选中分支的会话写入和失效操作在层返回响应时生效。启用会话阻塞时，同一入站请求内使用同一会话的分支共用会话锁，锁在选中分支写回结束后释放。

文件响应在交给 Tower 层前已准备好字节范围等响应头，文件不可用时交给层的是已渲染的错误响应。流式响应仍然分块提供正文。

```rust
use openrust::{
    foundation::configuration::ApplicationBuilder,
    http::{Body, layer},
    routing::{Router, RoutingError},
};
use tower::util::MapRequestLayer;

fn stamp(mut request: http::Request<Body>) -> http::Request<Body> {
    request.headers_mut().insert("x-app", "notes".parse().unwrap());
    request
}

fn routes(route: &mut Router) -> Result<(), RoutingError> {
    route.get("/status", || async { "Up" })
        .middleware(layer(MapRequestLayer::new(stamp)));
    Ok(())
}

fn configure_global(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_middleware(|middleware, _| {
        middleware.prepend(layer(MapRequestLayer::new(stamp)));
    })
}
```

## 请求正文字节上限 {#request-body-limits}

`LimitBody` 限制普通正文的字节数，以及 multipart 文本字段的总字节数。`LimitUploads` 限制整个 multipart 正文，包括文件和分隔边界。路由配置优先，其次是路由组和全局中间件。声明长度超限时，在执行路由中间件前返回 HTTP 413。没有声明长度的正文在读取时检查。

JSON 对象键和数组下标各自连同上级路径累计计入键名预算，上限为有效 `LimitBody` 的十倍。超限返回 HTTP 413。`LimitBody::none()` 同时关闭键名预算。`TrimStrings` 和 `ConvertEmptyStringsToNull` 转换 JSON 时沿用同一路由策略。

```rust
use openrust::{
    http::{Method, middleware::{LimitBody, LimitUploads}},
    support::facades::Route,
};

Route::match_with(&[Method::POST], "/reports/import", import_report, |route| {
    route.middleware(LimitBody::megabytes(10));
    route.middleware(LimitUploads::megabytes(16));
    Ok(())
})?;
```

两个类型都可用 `bytes(..)` 精确设置字节数，或用 `none()` 取消该上限。全局设置在中间件配置中通过 `Arc::new(...)` 追加。普通正文默认 2 MiB，multipart 正文默认 16 MiB，由本地磁盘注册的签名上传也使用上传额度。显式设置 `APP_REQUEST_BODY_LIMIT` 可按字节调整应用默认值。

## 处理器超时 {#handler-timeouts}

处理器默认有 30 秒返回响应。超过时限时，框架丢弃处理器 future、报告 `TimedOut` 异常并返回 HTTP 503。计时从处理器开始，已返回的流式响应可以继续发送。

使用 `Timeout::after` 配置时限。路由配置优先，其次是路由组和全局中间件。需要无限等待的路由可以使用 `Timeout::none()`。

```rust
use openrust::{http::middleware::Timeout, support::facades::Route, time::ToSpan};

Route::get_with("/reports/export", export_report, |route| {
    route.middleware(Timeout::after(2.minutes()));
    Ok(())
})?;
```

异常报告回调可使用 `TimedOut::after()` 取得配置的标准库时长。全局超时通过应用中间件配置追加 `Arc::new(Timeout::after(duration))`。
