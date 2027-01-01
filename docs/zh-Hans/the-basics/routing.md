# 路由

扩展可通过 `registrar.routing()` 追加 `web`、`api` 或无分组的 `routes`，也可以用 `assets` 挂载资源。扩展路由文件先于应用路由文件执行。应用显式指定的 `api_prefix` 和 `health` 优先于扩展默认值。应用显式指定的 `commands` 和 `channels` 路由文件也优先于扩展默认值。需要与应用命令并存的扩展命令应通过 `registrar.commands()` 注册。

在 `routes/web.rs` 中声明 Web 路由。框架向 `routes` 传入可变路由器。首页和语言切换保留各自的名称。

```rust
use openrust::routing::Router;

use crate::app::http::controllers::{
    home_controller::HomeController, locale_controller::LocaleController,
};

pub fn routes(route: &mut Router) {
    route.get("/", HomeController::index).name("home");
    route
        .post("/locale", LocaleController::store)
        .name("locale.store");
    route.fallback(async || openrust::abort(404));
}
```

默认应用已经预设并注册 `routes/api.rs` 和 `config/api.rs`，编写普通 API 不需要 Sanctum。需要 API 认证时再运行 `./artisan install:api`，安装 Sanctum 并向未改动的空 API 骨架加入受保护的 `/user`。已有业务路由默认保留，只有显式 `--force` 才覆盖；保留自定义路由文件时，手动追加受保护入口。在 `routes/api.rs` 中定义 API 路由。应用从 `config/api.rs` 加载 `api.prefix`，并应用 `api` 中间件组。未设置 `API_PREFIX` 时，前缀默认为 `/api`。在 `.env` 中设置 `API_PREFIX=api/admin` 可挂载到 `/api/admin`，设置 `API_PREFIX=` 可省略前缀。在 `with_routing` 中显式调用 `Routing::api_prefix(...)` 时，以该调用为准。 重复安装时保留已有的 `config/api.rs`，包括使用 `--force` 时。

在 `routes/api.rs` 的 `pub fn routes(route: &mut Router)` 中声明 API 路由，路径相对于 API 前缀。

`{id}` 表示必填参数。在末尾参数上加 `?` 即可省略它，例如 `/profiles/{id?}/{tab?}` 或 `/report/{name}.{format?}`。使用 `request.route("id")` 读取匹配值。省略参数时返回 `None`，也可以用路由的 `defaults` 提供字符串默认值。参数后面还有必填参数或固定文本时，该参数仍须提供。

用 `Route::r#where` 指定正则表达式，也可使用 `where_number`、`where_alpha`、`where_alpha_numeric`、`where_uuid`、`where_ulid` 或 `where_in`。在注册路由前调用 `Router::pattern`，可给后续路由的同名参数设置约束。单条路由上的约束优先。`where_in` 将值拼成正则的备选分支，正则元字符保留原义。没有显式约束的路由使用 Rust 的线性正则引擎。显式约束使用 PCRE2，支持环视、命名反向引用和 `(*MARK:...)`。例如，`r"(?!admin\z)[a-z]+"` 排除 `admin`。匹配使用 UTF-8 和 Unicode 字符属性。无效表达式会使注册失败。运行时达到 PCRE2 的匹配、深度或堆内存上限时，按未匹配处理。在 `/paired/{id}/{tab?}` 中，将 `tab` 的约束设为 `r"\k<id>"`，可要求传入的 `tab` 与 `id` 相同。反向引用可指向同一路径或同一域名中的其他捕获组。分组和全局约束的引用在注册路由时解析。

匹配时按 UTF-8 对路径执行百分号解码，并忽略查询字符串。路由已登记请求方法时，无效路径参数返回 404。无显式约束的路径模板匹配但请求方法未登记时，返回 405 和 `Allow`。自动 OPTIONS 返回 200 和同一方法列表。应用可注册全局中间件 `ValidatePathEncoding`，对无效路径返回 400。匹配路由和检查可用方法时都应用约束。例如 `/profiles/{id?}` 是限制数字 ID 的 GET 路由时，`POST /profiles/7` 返回 405 和 `Allow`。如果没有其他路由匹配该路径，`POST /profiles/alice` 返回 404。

`Router::get` 同时注册 GET 和 HEAD。HEAD 保留响应状态和响应头，发送空响应体。未知路径返回 404。路径存在但方法不受支持时返回 405，并附带 `Allow` 响应头。路径存在且未显式注册 OPTIONS 时，路由器返回 200 并列出允许的方法。

## HTTP 方法

直接调用 `Router` 的常规 HTTP 方法、`on`、`redirect` 或 `fallback` 会返回 `&mut Route`。可以直接链式设置名称和中间件。非法路径、空方法列表或不支持的方法会令应用启动失败。`try_on` 可立即返回注册错误。

下面的 `Route` 门面示例使用独立的注册作用域，门面方法仍返回 `Result`。

```rust
use openrust::{http::Method, support::facades::Route};

Route::get("/users", UserController::index)?.name("users.index")?;
Route::post("/users", UserController::store)?;
Route::put("/users/{id}", UserController::replace)?;
Route::patch("/users/{id}", UserController::update)?;
Route::delete("/users/{id}", UserController::destroy)?;
Route::options("/users", UserController::options)?;
Route::query("/users/search", UserController::search)?;
Route::r#match(&[Method::PUT, Method::PATCH], "/profile", ProfileController::update)?;
Route::any("/callback", CallbackController::handle)?;
```

多个指定方法共用处理器时使用 `r#match`，集合包含 GET 时自动补充 HEAD。空集合返回 `RoutingError::MissingMethods`。只有端点确实需要接受七种常规方法时才使用 `any`，集合依次为 GET、HEAD、POST、PUT、PATCH、DELETE、OPTIONS，不包含 TRACE 或 CONNECT。

同一域名内，HEAD 请求先选择更具体的路径。仅在路径同等具体时，显式 HEAD 优先于 GET 自动提供的 HEAD。例如，`HEAD /reports/latest` 优先匹配 `GET /reports/latest`，而非 `HEAD /reports/{year}`。

## 视图路由

GET/HEAD 路由只返回视图时，使用 `Route::view`。前两个参数是 URI 和视图名称。Rust 要求显式传入第三个选项参数；`Default::default()` 表示空数据、状态 200 和不附加响应头。

```rust
use openrust::{routing::ViewRouteOptions, support::facades::Route, view::ViewData};

Route::view("/preview", "welcome", Default::default())?;
Route::view("/hello/{name}", "welcome", ViewRouteOptions {
    data: ViewData::from_iter([("name".into(), "Taylor".into())]),
    ..Default::default()
})?;
```

模板放在 `resources/views`，例如 `welcome.blade.html`。路径和域名捕获参数覆盖 `data` 的同名值，随后执行视图创建器和组合器。用 `ViewRouteOptions` 的 `status` 和 `headers` 设置自定义响应。PHP 中在状态参数位置传响应头数组的写法，改用显式 `headers` 字段。参数名称不要使用 `view`、`data`、`status` 或 `headers`。当前路由默认值只承载字符串，不支持通过 `Route::defaults` 任意修改这四项类型化视图设置；绑定模型对象也不会自动转换为视图数据。

用 `Route::view(uri, view, options)?.name("welcome")?;` 命名视图路由。 渲染使用当前应用的视图工厂和中间件。模板不存在或创建器／组合器失败时，沿用普通 HTTP 异常管线。

## 后备路由

在 `routes/web.rs` 中声明后备路由，处理没有普通路由匹配的 GET 和 HEAD 请求。后备路由继承当前组的前缀、域名和中间件。普通路由的处理器返回 404 时，请求随即结束。

```rust
use openrust::support::facades::Route;

Route::fallback(NotFoundController::show)?;
```

普通路由优先。路径有普通路由而方法不匹配时，返回带 `Allow` 的 405，或自动响应 OPTIONS。路径仅匹配后备路由时，其他方法直接返回 404，跳过后备处理器及其路由中间件。匹配的 GET 或 HEAD 后备路由优先于静态文件挂载。

注册 API 路由文件时，框架为配置的 API 前缀添加默认 JSON 404 后备路由，前缀本身也受覆盖。空前缀对应根作用域。在 API 路由文件中声明 `Route::fallback` 可以替换这一默认路由。API 路由错误默认返回 JSON，应用显式配置的异常响应策略可以覆盖该格式。

用 `Route::fallback(handler)?.name("missing")?;` 命名后备路由。 `Router::fallback` 返回可变路由；`route.fallback()` 可标记已有路由，`route.set_fallback(false)` 取消标记。路由缓存保持该优先级。


处理器可以显式返回另一条命名路由的响应。`respond_with_route` 使用同一个请求 URI 重新绑定目标路由、运行其路由中间件，并替换请求的当前路由参数与名称；不会生成重定向，也不会将请求 URI 改成目标路径。

监听 `openrust::routing::events::RouteMatched` 可以在路由中间件执行前观察选中的路由。事件包含请求元数据、路由元数据及模型绑定前已解码的路由参数。

已匹配的请求默认通过 `get_route_resolver()` 返回当前路由的快照回调，包含已经解析的模型绑定。应用可设置自定义解析器。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::Route,
};

fn show_missing(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(Route::respond_with_route("missing", request))
}
```

先按上文用 `Route::fallback(...)?.name("missing")?` 登记 `missing`，再将 `show_missing` 登记为处理器。Rust 显式借用可变请求；HTTP 内核通过应用容器提供共享的运行期路由器，每个请求保留独立路由状态。名称不存在时返回错误，渲染为 HTTP 500。直接使用 `Router` 时也提供同名方法。运行期路由器在 HTTP 启动后可解析；路由注册仍使用注册作用域。

## 挂载静态目录

框架自动提供应用的 `public/` 目录。默认将 `storage/app/public` 挂载到 `/storage`，无需修改 `routes/web.rs` 或创建软链接。`/storage/private/local` 下的私有文件需要有效签名。

请求依次匹配业务路由、最具体的存储挂载、网站公共目录、扩展包资源和兜底路由。若 `public/storage/photo.jpg` 和 `storage/app/public/photo.jpg` 同时存在，`/storage/photo.jpg` 只由后者响应。挂载内文件缺失或无权访问时返回 404，不再查找网站目录。

静态文件有可用的修改时间时，响应会携带 `Last-Modified`。GET 或 HEAD 请求可以把该值放入 `If-Modified-Since` 重新验证文件。文件未修改时返回 `304 Not Modified`，响应体为空。

## 路由装配

在 `bootstrap/app.rs` 使用 `with_routing(|routing, config| { … })`。服务提供者启动后，框架用最终配置调用闭包一次。在闭包中调用 `routing.web(routes::web::routes)`、`routing.api(routes::api::routes)` 和 `routing.channels(routes::channels::routes)`，通过 `routing.health("/up")` 设置健康检查。

`web`、`api` 和 `routes` 每次调用都会按声明顺序追加一个路由文件。签名 Webhook 等需要自行指定中间件的入口可使用 `Routing::routes`，它不附加默认路由组或 API 前缀。请在路由文件中配置端点验签。全局中间件仍会执行。

路由文件可以接收 `&mut Router` 并直接注册处理器。以下函数通过 `.api(api_routes)` 注册。

```rust
use openrust::prelude::Router;

fn api_routes(router: &mut Router) {
    router.get("/status", || "ready");
}
```

已有的无参注册函数仍可使用 `Route` 门面。

## 健康检查

`bootstrap/app.rs` 的 `health("/up")` 注册健康端点。健康时返回 200。HTML 页面的标题显示应用名称，正文显示 “Application up” 和从接收请求到渲染的耗时。期望 JSON 的请求返回 `{"status":"up"}`。HEAD 不发送正文。

应用或扩展在同一路径注册 GET 或 HEAD 时，应用启动会失败。请调整健康检查或冲突路由的路径。POST 可以使用同一路径。

健康路径的 GET 和 HEAD 在通过请求路径和来源校验后，直接执行健康检查。独立进程在正常启动时先引导应用，再开启 HTTP 监听。启动失败时，进程报告错误并退出。直接调用尚未就绪的 HTTP 内核会返回 503。

```sh
curl -i http://localhost:8000/up
curl -i -H 'Accept: application/json' http://localhost:8000/up
```

端点会分发 `openrust::foundation::events::DiagnosingHealth`。可以注册同步监听器检查数据库或缓存等依赖。监听器失败时，框架报告错误并返回 500，响应为 “Application experiencing problems” 页面或 `{"status":"down"}`。调试模式下由常规异常处理器渲染错误。健康页内置样式。维护模式下仍可访问配置的健康路径。

## 查看路由列表

用 `route:list` 查看生效的路由，用 `--json` 输出结构化结果。可按路径、方法、名称、域名、处理器或中间件筛选。`--except-path` 接收逗号分隔的子串。`--sort=definition` 保留注册顺序，`--reverse` 反转结果。

集成测试用 `app.get(...).await` 启动 HTTP 内核后，仍可用 `app.artisan(["route:list", "--json"]).await` 查询同一应用的路由。

```sh
./artisan route:list --json --method=HEAD
```

用 `-v` 查看每条路由声明的中间件。用 `-vv` 展开中间件组，按请求执行顺序显示类型名称，并应用排除规则和保留别名参数。输出范围为路由中间件。使用 `--json` 时，`middleware` 仍是数组，`--middleware` 按当前详细级别的内容筛选。

```sh
./artisan route:list -vv --json --middleware=SubstituteBindings
```

路由列表保留 `{post:slug}` 等绑定字段、可选标记和 `{tenant}.example.test` 等域名模板。文本和 JSON 输出都包含通过 `set_action` 登记的控制器动作。同一方法、域名和路径的后一次注册会替换前一次注册，即使绑定字段不同。其他 HTTP 方法仍使用原路由。

```sh
./artisan route:list --domain=example.test --action=PostController --json
```

应用启动后，可通过 `app.routes()` 查看组装好的路由。`iter()` 遍历路由表，`handled_by(handler)` 查找仍会发给指定函数的路由。每条记录提供实际分发的 `methods`、带前导斜杠的 URI 模板、`handler` 或直接目标描述，以及按执行顺序排列的路由中间件类型名。后备路由列在末尾。Artisan 清单字段可从 `./artisan route:list` 或 `Router::get_routes()` 读取。

```rust
for route in app.routes().handled_by(show_report) {
    println!("{} {} {}", route.methods.join("|"), route.uri, route.handler);
}
```

在应用上下文中可用 `route!(show_report, 7)` 生成链接。已经有明确的来源地址时，可调用 `app.routes().destination(HandlerId::of(show_report), 7.into_params(), origin)`，分别取得解析后的来源和已编码的路径，查询字符串包含在路径中。使用该入口时导入 `openrust::routing::HandlerId` 和 `openrust::url::RouteParams`。如果同一处理器注册到了不同目标，调用会返回歧义错误。

可从 Prelude 或 `openrust::url` 导入 `route!`。复用参数时，可以将元组、具名数组、向量或切片作为一个表达式传入。`route!(show_report, parameters)?` 和 `redirect!(show_report, parameters)` 接收相同的参数集合。

使用域名模板的路由将生成的主机名转为小写，并采用传入来源的协议和显式端口。路径及查询值保留原有大小写。

## 路由缓存 {#route-caching}

使用 `route:cache` 为部署后的应用生成匹配索引。

```sh
./artisan route:cache
./artisan route:clear
```

缓存按 HTTP 方法和路径首段保存候选项。Rust 仍在启动时注册处理器、模型绑定和中间件。索引按注册顺序保存候选项。是否加载索引都使用相同的路由匹配优先级。索引缺失、不可读或与当前路由结构不匹配时，使用常规匹配。路由改变后重新运行 `route:cache`，用 `route:clear` 移除索引。

默认路径为 `storage/framework/cache/routes.json`。用 `APP_ROUTES_CACHE` 指定绝对路径或相对应用根目录的路径。使用配置缓存时，将此项设为服务的进程环境变量，因为启动时可能跳过 `.env`。

启动后，`get_cached_routes_path()` 返回解析后的路径，`routes_are_cached()` 表示本次启动是否加载了有效索引。

## 路由参数

必填参数写成 `{id}`，末尾的可选参数写成 `{id?}`，默认值用 `defaults` 设置。参数不符合约束时，继续匹配其他路由，均未匹配则返回 404。

异步处理器可以通过 `Params<T>` 接收类型化路由参数，Prelude 也导出了此类型。单参数可使用一个值，多参数可使用元组，按域名参数、路径参数的顺序读取，也可以使用可反序列化的具名结构体。可选段用 `Option<T>` 表示。

使用 `request.route_as("site")?` 按名称读取类型化参数。如果域名和路径均声明 `site`，可用 `(u64, u64)` 等元组读取，域名值排在前面。标量类型要求恰好匹配一个参数。参数值无法解析时返回 404。

```rust
use openrust::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct ArchiveParams {
    year: u16,
    month: Option<u8>,
}

async fn archive(Params(params): Params<ArchiveParams>) -> String {
    format!("{}:{:?}", params.year, params.month)
}

fn register(router: &mut Router) {
    router.get("/archive/{year}/{month?}", archive);
}
```

值无法解析时，直接返回 404。处理器声明与路由不匹配时返回 500，例如用单个值接收两个参数，或缺少必需参数。如果处理器已有请求对象，可用 `request.route_as::<T>("year")?` 读取单个参数，错误处理规则相同。

使用 `/files/{*path}` 这样的末尾通配符捕获 URI 中剩余的非空路径，包括斜杠。通配符应占用最后一个完整路径段，不能写成可选参数或指定模型绑定字段。

注册时会拒绝以 `:` 或 `*` 开头的路径段。请将 `:id` 改为 `{id}`，将 `*path` 改为 `{*path}`。在 `{post:slug}` 中，绑定字段须以 ASCII 字母或下划线开头，只能包含 ASCII 字母、数字和下划线。参数名的 32 字节限制只适用于 `post`，不适用于 `slug`。

```rust
use openrust::prelude::*;

async fn file(Params(path): Params<String>) -> String {
    path
}

fn register(router: &mut Router) {
    router.get("/files/{*path}", file);
}
```

用 `route!` 生成链接时，逐段编码值并保留分隔符。传入 `archive/../manual page` 会得到 `/files/archive/%2E%2E/manual%20page`。

同一个异步处理器需要路由参数、应用服务和类型化配置时，可同时声明 `Params<T>`、`Inject<S>` 和 `Section<C>`，按参数声明顺序解析。

```rust
use openrust::{
    config::Section,
    contracts::config::Repository,
    prelude::*,
};

async fn composed(
    repository: Inject<dyn Repository>,
    Params(id): Params<u64>,
    options: Section<RouteOptions>,
) -> String {
    let locale = repository.get("app.locale").unwrap();
    format!("{}:{id}:{}", options.label, locale.as_str().unwrap())
}
```

`RouteOptions` 是应用中实现了 `ConfigSection` 的类型，用于读取处理器所需的配置段。

### 编码分隔符 {#encoded-path-separators}

编码成 `%2F` 的斜杠留在原路径段内。下例的 `GET /documents/sales%2F2025` 向处理器传入 `sales/2025`。字面斜杠分隔路径段。参数只解码一次，因此 `%252F` 得到文本 `%2F`。使用 `route!(document, "sales/2025")` 生成的链接保留参数边界。

其他段含编码斜杠时，独立参数约束仍然生效。下面第二条路由接受 `/collections/17/sales%2F2025`，非数字集合 ID 会被拒绝。PCRE 环视和反向引用可以读取整条解码路径，捕获的参数仍遵守原路径段边界。

```rust
use openrust::{routing::{Params, RoutingError}, support::facades::Route};

#[derive(serde::Deserialize)]
struct Document {
    key: String,
}

async fn document(Params(Document { key }): Params<Document>) -> String {
    key
}

pub fn register_documents() -> Result<(), RoutingError> {
    Route::get("/documents/{key}", document)?;
    Route::get(
        "/collections/{id}/{key}",
        |Params(Document { key }): Params<Document>| async move { key },
    )?
    .where_number("id")?;
    Ok(())
}
```

### 路由匹配优先级 {#route-specificity}

路由器按 HTTP 方法分别匹配路径。同一方法和域名内，字面段优先于参数，参数优先于通配符。按下方声明，GET `/contacts/create` 命中 `/contacts/{id}`，POST `/contacts/create` 命中字面路径。不支持的方法返回 405 和 `Allow: GET, HEAD, POST`。自动 OPTIONS 返回 200 和相同的方法列表。符合条件的域名路由优先于无域名路由。多个域名组匹配时，按各组选中处理器的注册顺序决出结果。

```rust
use openrust::support::facades::Route;

Route::get("/contacts/{id}", || "contact")?;
Route::post("/contacts/create", || "created")?;
```

### 重复的路由定义 {#duplicate-route-definitions}

应用启动时会拒绝 HTTP 方法、域名和注册路径模板均相同的普通路由。内联绑定字段（例如 `{ticket:slug}`）与 `{ticket}` 使用同一路径，错误会给出两处注册位置。不同方法或域名可以使用相同的模板。GET 隐式支持的 HEAD 与显式注册的 HEAD 可以共存。同组同前缀的后备路由仍以后注册的为准。

```rust
use openrust::{
    http::{Method, Response, StatusCode},
    routing::{Router, RoutingError},
};

fn register_tickets(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/tickets/{ticket}", || "ticket");
    router.try_on(&[Method::HEAD], "/tickets/{ticket}", || {
        Response::empty(StatusCode::NO_CONTENT)
    })?;
    router.post("/tickets/{ticket}", || "updated");
    Ok(())
}
```

### 尾部可选参数与共享路径 {#optional-route-conflicts}

占满尾部路径段的可选参数会同时检查省略与提供该段的路径。例如 GET `/reports/{year?}` 已覆盖 GET `/reports` 和 GET `/reports/{year}`。可以为后者单独注册 POST，该路径会同时支持 GET、POST 和 GET 隐式支持的 HEAD。使用自定义 PCRE 约束的路由继续采用原生模式匹配。

```rust
use openrust::routing::Router;

fn register_reports(router: &mut Router) {
    router.get("/reports/{year?}", || "report");
    router.post("/reports/{year}", || "saved");
}
```

### 共享路径的参数名 {#route-parameter-shapes}

同一域名内，共享同一路径的处理器应使用一致的参数名。例如，同时注册未设置路由约束的 `/profiles/{id}` 和 `/profiles/{slug}` 会导致启动失败，即使 HTTP 方法不同。尾部可选段展开后的路径也接受此项检查。显式参数约束仍可按匹配值区分路由。

```rust
use openrust::routing::Router;

fn register_profiles(router: &mut Router) {
    router.get("/profiles/{id}", || "profile");
    router.post("/profiles/{id}", || "saved");
}
```

### 自定义请求抽取器 {#custom-request-extractors}

从请求头或请求扩展读取值时实现 `FromRequestParts`。参数按签名顺序提取，后面的抽取器可以读取前面插入的扩展。读取正文的参数实现 `FromRequest`，一个处理器最多接收一个，放在参数末尾。使用 `Request::body_bytes` 读取正文会应用配置的大小限制。抽取错误由应用的异常渲染器处理。 要让自定义抽取器参与 Precognition，把 `FromRequest::VALIDATES` 设为 `true`。预验证成功时返回 204，并跳过处理器动作。

```rust
use openrust::{
    http::{FromRequest, FromRequestParts, HttpError, Request, RequestParts},
    routing::Router,
};

struct Project(String);

impl FromRequestParts for Project {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        parts.headers.get("x-project")
            .and_then(|value| value.to_str().ok())
            .map(|value| Self(value.to_owned()))
            .ok_or(HttpError::InvalidRequest)
    }
}

struct Message(String);

impl FromRequest for Message {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let body = request.body_bytes().await?;
        String::from_utf8(body.to_vec()).map(Self).map_err(|_| HttpError::InvalidRequest)
    }
}

async fn store(Project(project): Project, Message(message): Message) -> String {
    format!("{project}: {message}")
}

fn register_messages(router: &mut Router) {
    router.post("/messages", store);
}
```

### Axum 抽取器 {#axum-extractors}

处理器可直接接收 `axum::extract::Query<T>`、`axum::Form<T>` 或 `axum::Json<T>`。表单和 JSON 正文参数放在最后。需要应用验证消息或 Web 表单错误袋时，使用框架的 `Query<T>` 和 `Valid<T>`。

对于 GET 请求，`Form<T>` 只解码查询串。使用 `axum::extract::RawQuery` 取得当前 URI 中尚未解码的查询串。将 `axum::extract::RawForm` 放在最后一个参数位置，可在 GET 请求中取得原始查询字节，在其他方法的请求中取得 URL 编码的表单字节。

读取原始正文时，将 `axum::body::Bytes`、`bytes::BytesMut` 或 `String` 放在处理器的最后一个参数位置。这些抽取都受应用请求正文限额约束。`BytesMut` 提供可修改的缓冲区。使用 `String` 时，无效 UTF-8 返回 Axum 的 400 拒绝响应。

要逐帧读取正文，请将 `axum::body::Body` 或 `axum::extract::Request` 放在最后一个参数位置。原生请求包含实际处理方法、当前 URI、请求头、扩展和已匹配的路径参数。尚未读取的正文以流交给处理器，并执行实际生效的请求或路由限额。中间件已经缓冲的正文从请求缓存交付。

```rust
use axum::{Form, extract::Query};

#[derive(serde::Deserialize)]
struct Page {
    page: u32,
}

#[derive(serde::Deserialize)]
struct Entry {
    title: String,
}

async fn submit(Query(page): Query<Page>, Form(entry): Form<Entry>) -> String {
    format!("{}: {}", page.page, entry.title)
}
```

在处理器中直接声明 `axum::extract::Path<T>`，可将已匹配的路径参数读取为单个值、元组或具名结构体。声明 `Option<Path<T>>` 时，如果抽取器需要参数而路由没有提供任何路径参数，便得到 `None`。参数值转换失败时，应用异常渲染器返回 400，参数数量与处理器声明不符时返回 500。需同时读取域名和路径参数时使用 `Params<T>`。

其他 Axum 抽取器可通过 `AxumParts<T>` 读取请求元数据，或通过 `AxumBody<T>` 读取正文。正文抽取使用现有的有界缓存。适配器保留 Axum 拒绝响应的原状态、响应头和正文。请求正文超限等抽取前的错误由应用异常渲染器处理。在应用 Cargo 依赖中加入框架使用的 Axum 版本。

处理器可以直接声明 `axum::extract::OriginalUri`、`axum::Extension<T>` 或 `Option<axum::Extension<T>>`。`OriginalUri` 保留外层 Axum 路由器移除挂载前缀前的路径和查询串。可选扩展缺失时得到 `None`，必需扩展缺失时返回 Axum 的 500 拒绝响应。

处理器也可以直接接收 `axum::http::{Method, Uri, Version, HeaderMap}` 和 `axum::extract::ConnectInfo<T>`。`Uri` 包含当前请求目标。运行挂载 OpenRust 的 Axum 路由器时，可通过 `into_make_service_with_connect_info::<SocketAddr>()` 提供 TCP 对端地址。测试可注入 `axum::extract::connect_info::MockConnectInfo`。连接信息缺失时，必需的 `ConnectInfo<T>` 返回 Axum 的 500 拒绝响应。

使用 `axum::http::request::Parts` 或 `axum::http::Extensions` 获取请求元数据快照，两者都包含实际匹配的路径参数。`axum::extract::NestedPath` 提供外层挂载前缀，缺少挂载时返回 Axum 的 500 拒绝响应。`axum::extract::State<T>` 接收实现 `axum::extract::FromRef<()>` 的类型。应用注册的服务可通过框架的 `Inject<T>` 读取。

处理器也可以直接接收 `axum::extract::RawPathParams`，它按路由顺序提供从请求路径实际捕获并解码的值。自定义 Axum 抽取器和路由中间件可以通过 Axum 的路径抽取器读取同一组值。直接使用 `Path<T>` 或 `Option<Path<T>>` 时还会应用路径参数声明的默认值。

处理器可以直接声明 `axum::extract::MatchedPath` 或 `Option<axum::extract::MatchedPath>`，读取外层 Axum 路由的匹配。缺少匹配时，可选参数得到 `None`，必需参数返回 Axum 的 500 拒绝响应。通过 `Request::current_route()` 读取当前匹配的 OpenRust 路由。

```rust
use axum::extract::Extension;
use openrust::{
    http::{AxumBody, AxumParts, RequestId},
    routing::Router,
};

async fn receive(
    AxumParts(Extension(id)): AxumParts<Extension<RequestId>>,
    AxumBody(message): AxumBody<String>,
) -> String {
    format!("{id}: {message}")
}

fn register_bridge(router: &mut Router) {
    router.post("/bridge", receive);
}
```

### 按值接收请求 {#owned-request}

将 `Request` 放在异步处理器的参数末尾，即可读取正文和请求元数据。普通路由使用有大小限制的输入缓存。使用 `streaming_body(limit)` 配置的路由会将一次性正文流交给处理器。

```rust
use openrust::{http::{HttpError, Json, Request}, routing::{Params, RoutingError}, support::facades::Route};
use serde_json::{Value, json};

async fn save(Params(id): Params<u64>, mut request: Request) -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({"id": id, "message": request.input("message").await?})))
}

fn register_owned() -> Result<(), RoutingError> {
    Route::post("/owned/{id}", save)?;
    Ok(())
}
```

HTTP 管线保留自己的请求元数据，供处理器返回后的中间件使用。处理器可以通过 `request.session_mut()` 修改当前 Web 会话，返回后由管线保存。带有借用会话的请求应在处理器内使用。

### 诊断路由处理器 {#debug-handler}

给异步函数添加 `#[debug_handler]`，可在函数定义处检查签名。编译器会定位到不受支持的参数或返回类型。读取正文的提取器应放在 `Params<T>` 等参数之后。如果函数持有不满足 `Send` 的值跨过 `.await`，编译器会指出该值和对应的等待位置。

```rust
use openrust::{http::Json, routing::{Params, debug_handler}};

#[debug_handler]
async fn store(Params(id): Params<u64>, Json(title): Json<String>) -> String {
    format!("{id}: {title}")
}
```

## 路由分组

分组共享 URI 前缀、名称前缀、域名、中间件和约束。域名限定路由应先于相同路径的不限域名路由注册。域名和路径的占位符都可以通过 `request.route` 读取。

链式配置路由组，在组回调内使用门面声明路由。GET 路由接受 HEAD，自动 OPTIONS 返回匹配路径和域名所允许的方法。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register() -> Result<(), RoutingError> {
    Route::domain("{tenant}.example.test")
        .prefix("admin")
        .name("admin.")
        .r#where("id", "[0-9]+")?
        .group(|| {
            Route::get("/reports/{id?}", || view("welcome", ()))?
                .name("reports.show")?
                .defaults("id", "1")?;
            Ok(())
        })
}
```

接收显式 Router 的路由文件也可以通过 `prefix`、`domain` 或 `middleware` 开始链式配置组。嵌套组继承外层的前缀和中间件，可以覆盖域名。

```rust
use openrust::routing::Router;

fn catalog(router: &mut Router) {
    router
        .prefix("/v1")
        .prefix("/catalog")
        .domain("example.test")
        .group(|router| {
            router.get("/status", || "catalog");
        })
}
```

需要按类型排除路由中间件时，在 `group` 前链式调用 `Router::without_middleware::<M>()`。嵌套路由以及从 `web` 或 `api` 继承的路由中间件也受此设置影响。单条路由使用 `without_middleware_type::<M>()`。仍可按名称排除，全局中间件继续执行。

```rust
use openrust::{
    foundation::http::middleware::PreventRequestForgery,
    routing::Router,
};

fn callbacks(router: &mut Router) {
    router
        .prefix("/callbacks")
        .without_middleware::<PreventRequestForgery>()
        .group(|router| {
            router.post("/provider", verify_callback);
        })
}
```

示例中的 `verify_callback` 由应用提供，负责验证供应商的回调签名。

### 仅继承外层属性的分组 {#groups-inheriting-attributes}

只需继承外层分组的属性时，使用 `router.group(|router| { ... })`。要添加前缀、域名或中间件，可使用链式配置。已有 `RouteGroup` 配置值时，用 `router.group_with(settings, register)` 传入。注册错误会传给调用方。门面的显式配置入口仍是 `Route::group(settings, register)`。 需要在闭包内传播错误时，使用 `try_group` 并返回 `Result<(), RoutingError>`。

```rust
use openrust::routing::Router;

fn register_report_routes(router: &mut Router) {
    router.prefix("/reports").group(|router| {
        router.group(|router| {
            router.get("/summary", || "summary");
        })
    })
}
```

## 读取当前路由

路由中间件与处理器可用 `request.current_route()` 读取匹配的 URI 模板、域名、处理器及有序参数。该方法返回 `Option<&CurrentRoute>`，需要在请求借用结束后保留快照时可调用 `clone()`。直接视图和重定向路由的 `handler()` 会显示目标。全局中间件在匹配前运行，此时没有当前路由。未匹配到路由时也没有当前路由。

```rust
if let Some(route) = request.current_route() {
    let uri = route.uri();
    let domain = route.domain();
    let post = route.param("post");
    let handled_by_comment = request.route_is(comment);
}
```

向 `route_is` 传入原始处理器函数可按类型判断。传入 `&["posts.*"]` 这样的模式列表，继续按解析后的路由名称匹配。

## 跨源资源共享（CORS）

在 `config/cors.rs` 中配置路径、来源、方法和请求头。全局 `HandleCors` 中间件对匹配路径且带有 `Access-Control-Request-Method` 的 `OPTIONS` 请求返回空正文 HTTP 200。来源被拒绝时，响应省略 `Access-Control-Allow-Origin`。预检响应仍按配置处理允许方法和请求头。CORS 策略也适用于路由响应，包括 404。

`HandleCors` 在转交请求前检查来源。即使路由会规范化请求头，响应也会按最初的检查结果添加相应头部。

未设置 `CORS_PATHS` 时，`cors.paths` 沿用默认路径 `api/*` 和 `sanctum/csrf-cookie`。API 路由前缀与 CORS 路径独立配置。若 API 挂载到 `/v1`，可设置 `CORS_PATHS=v1/*,sanctum/csrf-cookie` 为这些路径启用 CORS。设置 `CORS_PATHS=*` 可覆盖所有路径，设置 `CORS_PATHS=` 可关闭 CORS。跨域凭据默认关闭。路径映射可按主机覆盖路径，用数字字符串键表示共用路径。`allowed_origins_patterns` 使用 Rust 正则引擎支持的模式。HTTP 内核在启动时加载并校验策略。 显式设置来源白名单时，即使只有一个条目，请求的 `Origin` 也必须匹配。带凭据的响应只暴露明确列出的响应头。

在 `with_middleware` 中调用 `middleware.skip_cors_when(|request| request.is("api/internal/*"));`，可在当前应用中按请求跳过 CORS。任一回调返回 `true` 时，`HandleCors` 将请求交给后续中间件并保留原有响应头。预检 `OPTIONS` 同样适用。

```bash
curl -i -X OPTIONS http://127.0.0.1:8000/api/example \
  -H 'Origin: https://example.com' \
  -H 'Access-Control-Request-Method: GET'
```

## 定义限流器

在服务提供器的 boot 阶段注册策略，再用 `middleware_name("throttle:uploads")` 附加到路由。用 `Limit::by` 划分计数键，`response` 自定义拒绝响应，或用 `after` 选择哪些响应消耗额度。拒绝返回 HTTP 429，并附带 `Retry-After`、`X-RateLimit-Reset`、`X-RateLimit-Limit` 和 `X-RateLimit-Remaining`。

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Limit},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, RoutingError},
    support::facades::{RateLimiter, Route},
};

fn register_limits() -> CacheResult<()> {
    RateLimiter::r#for("uploads", |_| Limit::per_minute(5))
}

fn routes() -> Result<(), RoutingError> {
    Route::group(RouteGroup::new(), |router| {
        router.get("/uploads", upload).middleware_name("throttle:uploads");
        Ok(())
    })
}

fn upload(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}
```

用 `middleware_name("throttle:30,0.5,uploads:")` 将额度设为每 30 秒 30 次。只写 `throttle` 时默认每分钟 60 次。`throttle:5|20,1,uploads:` 分别给访客和已认证用户每分钟 5 次和 20 次。访客按路由声明的域名和连接对端 IP 共享额度，已认证请求按认证标识共享额度。为不同规则设置不同的前缀即可分别计数。

使用 `throttle:5|upload_limit,1,uploads:` 可以从认证用户读取 `upload_limit`，访客仍使用固定额度。数据库用户提供器可读取字段。应用模型可通过 `Authenticatable::get_auth_attribute` 暴露属性，并委托 `Model::get_attribute_value` 应用访问器与类型转换。额度接受有符号 64 位范围内的非负数和数值字符串。属性缺失或非数字属于配置错误。

### 使用 Redis 节流

在 `with_middleware` 中调用 `middleware.throttle_with_redis()`，让命名和数字节流别名使用默认 Redis 连接。使用相同 Redis 连接设置和键前缀的进程共享配额。Redis 原子检查并消耗各项额度。使用 `after` 的规则在响应返回后计数。

使用[默认 Redis 集群](../database/redis.md#clusters)时，同一命名策略的计数器位于同一哈希槽，Redis 可以一起检查和计数。不同命名策略可以使用不同的槽。从旧集群键格式升级后，命名策略开启新的计数窗口，旧计数器按原到期时间清理。

## 路由模型绑定

使用 `Route::model::<Post>("post")?` 在应用 Router 注册显式绑定。也可以通过 Router 返回的路由调用 `.model::<Post>("post")?`，为该路由声明模型参数。使用 `request.route_model::<Post>("post")` 读取已解析的模型。模型缺失返回 404，可通过 `missing` 自定义响应。

模型默认按主键查询。可覆盖 `get_route_key_name` 使用 slug，也可为单条路由指定 `{post:slug}`。嵌套的自定义键通过前一个已绑定的模型限定查询范围。使用 `scope_bindings` 为默认键开启作用域，或通过 `without_scoped_bindings` 关闭。子模型通过 `resolve_child_route_binding` 选择类型化关系。`with_trashed` 可包含软删除记录。默认 `web` 和 `api` 组在处理器前执行绑定。

使用 `Router::scope_bindings()` 让整组通过父模型解析子模型，包括默认键绑定。嵌套组可调用 `without_scoped_bindings()`，关闭默认键和自定义键的父模型作用域。单条路由显式设置时优先生效，同级路由保持各自的设置。

```rust
router.scope_bindings().prefix("/group-models").try_group(|router| {
    router
        .get("/accounts/{account}/posts/{post}", lookup)
        .model::<Account>("account")?
        .model::<Post>("post")?;
    Ok(())
})?;
```

### 声明式模型作为处理器参数 {#declared-route-model}

使用 `#[model]` 声明的模型可直接用作处理器参数。路由占位符使用模型类型的 snake_case 名称。默认使用主键，可用 `route_key = "slug"` 选择另一声明字段，也可用 `{article:slug}` 为单条路由指定字段。自定义键类型需要支持反序列化。

对于 `/sections/{section}/articles/{article:slug}`，路由可通过 `Section::articles` 在指定栏目下查找文章。路由依次尝试父模型上按子占位符复数命名的关系、子模型上与父占位符同名的关系、父模型上唯一的关系、子模型上唯一的关系。同一侧有多条关系时，唯一未筛选的关系优先于带筛选的关系。父记录不存在或子记录不符合所选关系时返回 404。关系存在歧义时返回配置错误。如果两个占位符之间没有可识别的关系，子模型使用自己的查询。可用 `scope_bindings()` 为主键启用作用域，或用 `without_scoped_bindings()` 关闭该路由的作用域。

```rust
use openrust::{model::model, route, routing::{Router, UrlResult}};

#[model(route_key = "slug")]
struct Article {
    id: i64,
    slug: String,
    title: String,
}

async fn show(article: Article) -> String {
    article.title
}

async fn show_by_id(article: Article) -> String {
    article.title
}

# fn routes(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
router.get("/articles/{article}", show);
router.get("/admin/articles/{article:id}", show_by_id);
# Ok(())
# }

# fn links(article: &Article) -> UrlResult<(String, String)> {
let public = route!(show, article)?;
let admin = route!(show_by_id, article)?;
# Ok((public, admin))
# }
```

可将模型值或引用直接传给 `route!`、`redirect!` 和签名 URL 函数。目标路由决定使用哪个值。像 `{article}` 这样的占位符使用模型的默认路由键，`{article:id}` 使用声明的 `id` 字段，也可使用 `#[column]` 指定的列别名。占位符指定未知字段或字段类型不支持路由参数时，生成 URL 会返回错误。

### 在处理器中查找记录 {#looking-up-a-record}

应用记录可实现 `RouteModel` 并声明键的类型。`Bound<T>` 使用 `T::PARAMETER` 声明的参数名。调用方指定参数名时，可用 `request.model::<T>("name").await?`。两个入口在同一请求中共享已完成的查找，也可以复用显式绑定的记录。键不合法或记录不存在时返回 404。路由声明没有对应参数会返回配置错误。

```rust
use openrust::routing::Bound;

use crate::catalog::Product;

async fn show(Bound(product): Bound<Product>) -> String {
    product.name
}
```

## 重定向路由 {#redirect-routes}

没有指定协议和主机的重定向模板在填入参数后，会把路径开头的多个斜杠合并为一个。例如，`//files.example.test/archive` 会变成站内路径 `/files.example.test/archive`。跨站跳转请使用完整地址，例如 `https://files.example.test/archive`。

使用 `router.redirect(from, to)` 返回 302，`router.permanent_redirect(from, to)` 返回 301，或通过 `router.redirect_with_status(from, to, status)` 选择其他支持的状态。

```rust
router.redirect("/old/{id}", "/articles/{id}?from=archive");
router.permanent_redirect("/legacy/{*page}", "/guides/{*page}");
```

目标的路径、查询和片段可以引用来源参数。缺少 `{name?}` 时，独占的可选路径段会省略，段内、查询和片段中的占位符会变为空。字面花括号写成 <code v-pre>{{</code> 和 <code v-pre>}}</code>。目标模板有误时，路由注册返回错误。
