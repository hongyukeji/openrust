# URL 生成

按处理器生成 URL 时，通配符参数中的空路径段会保留。例如，给 `/files/{*path}` 传入 `docs//user guide/`，生成的路径为 `/files/docs//user%20guide/`，包括末尾的斜杠。 通过 `Url::route` 按路由名生成时会保留中间的空路径段，并移除末尾斜杠。

按处理器生成 URL 时，未填入占位符的具名参数按原顺序进入查询串，保留重复键和空值。例如，两个 `tag` 的值分别为 `Some("a b+c")` 和 `None` 时，查询串为 `?tag=a+b%2Bc&tag=`。签名链接也先按此规则编码再签名。

按处理器生成 URL 时，可以传入任意 `RouteParam` 的引用，包括可选值和自定义标量。声明式模型可直接传 `&post`。如果手写类型只实现了 `UrlRoutable`，请将 `&post` 改为 `openrust::url::model(&post)`，保留目标占位符（如 `{post:slug}`）指定的字段。

引用和 `Some(model)` 会保留占位符指定的字段。例如 `{post:slug}` 使用模型的 `slug` 而非主键。传入 `None` 可省略可选参数。

对于 `{tenant}.example.test`，请求 `AcME.example.test` 时取到的租户名是 `acme`。处理器链接使用 `to_route_param()` 转换域名参数，不做模型字段投影。每个标签不能为空，只能包含 ASCII 字母、数字、连字符或下划线。

每个域名参数必须占满一个标签。两级子域名应写成 `{region}.{tenant}.example.test`。即使为 `{tenant}` 设置 `.+` 约束，也不能匹配 `a.b`。

路由路径用双花括号表示字面花括号。`/{{tag}}/item-{id}` 中只有 `id` 是占位符。传入 `id = 7` 和 `tag = "news"` 会生成 `/%7Btag%7D/item-7?tag=news`。

处理器链接先解析域名参数，再解析路径参数。缺少必填值或跳过可选参数后又传入后续值时，生成立即停止，不再转换查询参数。

处理器链接（包括签名链接）会先按目标占位符解析 `RouteParam`，再编码。字段选择失败时停止生成 URL。额外的具名参数使用 `to_route_param()` 取值，并在查询字符串中保留原顺序。

## 命名路由 URL

通过 `Url::route` 传入路由名称与有序参数。传 `true` 返回绝对 URL，传 `false` 返回路径。`RouteParameter` 支持命名参数和位置参数。替换路由占位符后剩余的参数会进入查询串。

用 `RouteParameter::model("article", &article)?` 或 `RouteParameter::positional_model(&article)?` 传入 Eloquent 模型。`{article:slug}` 通过 Eloquent 读取 `slug`，应用对应访问器或类型转换。没有指定绑定字段的占位符使用模型的路由键。生成 URL 时借用模型，只读取选中的字段，无需查询数据库。必填字段缺失返回 `UrlError::MissingParameter`，访问器或类型转换失败返回 `UrlError::ModelAttribute`。

```rust
use openrust::{
    database::eloquent::Model,
    routing::{RouteParameter, UrlResult},
    support::facades::Url,
};

fn article_link(article: &impl Model) -> UrlResult<String> {
    Url::route("article", &[RouteParameter::model("article", article)?], true)
}
```

## 按处理器生成 URL

使用 Prelude 的 `route!` 或 `url::route` 直接引用已登记的处理器。路由 URI 调整后，链接会随登记位置更新。

```rust
use openrust::{prelude::*, url};

let archive_url = route!(archive, 2026, None::<u8>)?;
let month_url = url::route(archive, (2026_u16, 10_u8))?;
let report_url = route!(report, tenant = "acme", id = 7, "utm-source" = "reports")?;
```

位置参数先填充域名，再填充路径。必需参数或域名标签要显式传入。末尾的可选参数可以省略或传入 `None`。额外的具名参数作为查询字符串。

传入模型引用会使用模型的路由键，或 `{post:slug}` 这类占位符指定的字段。自定义类型可实现 `url::RouteParam`。处理器未登记、对应不同域名或路径、位置参数过多，或跳过前面的可选参数再为后面的参数赋值时，URL 生成会返回错误。

## 签名 URL

用 `Url::signed_route` 生成长期链接，或用 `Url::temporary_signed_route` 和 `SystemTime` 设置到期时间。为目标路由挂载与签名模式对应的 `signed` 或 `signed:relative` 中间件。篡改或过期的链接返回 HTTP 403。签名按配置原样使用 `APP_KEY`，轮换时可以通过 `APP_PREVIOUS_KEYS` 保留旧链接。

按处理器生成签名链接时，使用 `url::signed_route` 或 `url::temporary_signed_route`。临时链接接受可转换为 `Moment` 的值，包括 `SystemTime`、`Duration` 和导入 `openrust::time::ToSpan` 后的 `30.minutes()`。签名覆盖绝对来源、路径和查询串。`signature` 与 `expires` 是保留参数名。到期时间在路径填充后追加到查询串。

具名参数含 `signature` 或 `expires` 时，生成器会在查找处理器或转换自定义参数之前返回 `UrlError::ReservedSignatureParameter`。

```rust
use std::time::Duration;
use openrust::url;

let link = url::signed_route(secured, [("id", 7), ("z", 2), ("a", 1)])?;
let temporary = url::temporary_signed_route(secured, Duration::from_secs(60), 9)?;
```

### 在请求上验证签名 {#validating-signed-route-requests}

用 `request.has_valid_signature()` 验证按处理器生成的绝对签名链接。为路由挂载 `openrust::http::middleware::ValidateSignature` 可统一验签。按路由忽略参数可用 `ValidateSignature::ignore(["utm_source"])`，应用级忽略参数通过逗号分隔的 `APP_SIGNED_URL_IGNORE` 配置，也适用于请求实例方法。中间件返回 HTTP 403，异常渲染器可识别 `openrust::url::InvalidSignature::Incorrect` 或 `Expired`。

```rust
use openrust::http::{HttpError, HttpFuture, Request, Response, StatusCode};

fn unsubscribe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !request.has_valid_signature() {
            return Ok(Response::empty(StatusCode::FORBIDDEN));
        }
        Response::json(StatusCode::OK, request.query("email")?)
    })
}
```

验证具名路由链接时可用 `try_has_valid_signature(true)` 或 `has_valid_relative_signature()`。

用 `has_valid_signature_while_ignoring(&["page", "order"], true)` 或 `has_valid_relative_signature_while_ignoring(&["page", "order"])` 允许指定查询键变化。被忽略的值不受签名保护。签名只覆盖 URL，不覆盖 JSON 或表单正文：即使是 GET 请求，也应通过 `request.query(...)` 读取已签名值；`input(...)` 可能读到正文中未签名的覆盖值。

## 请求 URL 与资源 URL

`Url` Facade 在 HTTP 请求内生成链接时，依次使用显式 `APP_URL`、当前请求的协议和主机、从监听配置推导的 `app.url`。Artisan 直接使用 `app.url`。监听地址的回退规则见[配置](../getting-started/configuration.md)。`Url::asset` 支持 `ASSET_URL`。普通 URL 可使用 `Url::to`、`Url::current` 和 `Url::query`。

`Url::current()` 返回去掉查询串的当前 URL。`Url::full()` 返回去掉尾斜杠、查询串规范化后的完整 URL。`Url::previous(request, fallback)` 依次使用同源 Referer、上一会话 URL 和回退地址。`Url::previous_path(request, fallback)` 只返回路径，并移除应用基路径和末尾的斜杠。在 Web 路由中，`request.session()?.previous_route()` 返回上一次记录的路由名。`previous_uri()` 在存在上一 URL 时返回解析后的 `openrust::support::Uri`。

### 由路径生成 URL {#joining-a-url-path}

`url::to` 使用当前请求的协议、主机和端口。在 Artisan 或其他没有请求的已启动应用作用域中使用 `app.url`。它移除路径首尾斜杠并保留查询串。绝对 URL、协议相对 URL 和片段引用直接返回。用 `url::encode_segment` 编码单个路径段。

```rust
use openrust::url;

let about = url::to("/about/?lang=en");
let segment = url::encode_segment("sales/2025");
```

### 包资源 URL {#package-asset-urls}

在请求或已启动的应用作用域中，用 `url::vendor_asset` 生成已注册命名空间的资源 URL。HTTP 使用请求来源，Artisan 使用 `APP_URL`。已注册文件用 `?id=` 携带内容散列。文件或命名空间不存在时，生成的 URL 不带版本。

```rust
let stylesheet = openrust::url::vendor_asset("theme", "css/site.css");
```

Blade 中调用同一个辅助函数。

```blade
{{ vendor_asset('theme', 'css/site.css') }}
```

注册方式和服务顺序见[编译嵌入的包资源](../digging-deeper/packages.md#compiled-package-assets)。

## 请求级 URL 默认值 {#default-values}

生成链接前调用 `Url::defaults`，通常放在路由中间件中。多次调用会合并当前请求的默认值，后续请求有独立的默认值。显式具名和位置参数可覆盖默认值。使用自定义绑定字段时，指定 `"article:slug"` 一类的键。默认值也适用于动作 URL、签名链接和路由重定向。在 Artisan 中，可以用 `Url::generator()?.with_defaults(...)` 给单个生成器设置默认值，再导入 `openrust::contracts::routing::UrlGenerator` 调用生成器方法。

```rust
use openrust::{http::Request, routing::UrlResult, support::facades::Url};

fn articles_url(request: &mut Request, locale: &str) -> UrlResult<String> {
    Url::defaults(request, &[("locale", locale)]);
    Url::route("articles.index", &[], true)
}
```

## 控制器动作 URL {#urls-for-controller-actions}

注册 Rust 处理器时为路由设置稳定的动作标识。用 `Url::action` 生成 URL，用 `Redirect::action` 跳转。参数规则与命名路由相同。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteParameter, Router, RoutingError},
    support::facades::Url,
};

const SHOW: &str = "ArticleController@show";

fn show(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}

fn register(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/articles/{article}", show).set_action(SHOW)?;
    Ok(())
}

fn article_url() -> Result<String, openrust::routing::UrlError> {
    Url::action(SHOW, &[RouteParameter::named("article", "42")], true)
}
```

域名路由优先，同类生效路由中取首条注册。Rust 注册编译好的处理器，因此显式声明动作标识。
## 生成策略

克隆请求的 `UrlGenerator` 后，可调用 `force_scheme`、`force_https`、`force_root_url`、`format_host_using`、`format_path_using`。这些方法需要该生成器的可变借用，不修改其他请求的策略。传入 `None` 清除强制协议或根地址。格式化器作用于生成路径和命名路由，包括签名地址；验证签名时使用生成时相同的绝对或相对模式。可信代理需单独配置，使请求来源使用预期的转发域名和协议。


## 资源来源与默认参数

通过 `UrlGenerator::use_origin(Some(root))` 覆盖生成 URL 的来源，传入 `None` 恢复请求或配置来源。`use_asset_origin(Some(root))` 覆盖资源来源，`None` 清除资源来源（包括配置的 CDN）。这些修改属于当前生成器实例及其克隆。`secure_asset(path)` 请求 HTTPS，但保留显式资源来源。`asset_from(root, path, secure)` 使用自定义根地址，协议采用当前请求或强制协议。`get_default_parameters()` 读取命名默认参数。`Url` Facade 同样提供 `secure_asset`、`asset_from` 和 `get_default_parameters`。

`Url::full()` 去除路径尾斜杠，并规范化查询串（排序键和统一编码），与 `request.full_url()` 一致。根地址带查询时保留 `/?`，无查询时不保留尾斜杠。

## 查询过滤与过期链接

请求实例与门面也接受 `SignatureQueryFilter::Predicate(&callback)`，回调决定忽略哪些查询键，其值不受签名保护。原有数组、切片及 Vec 写法保留。在 `bootstrap/app.rs` 注册异常渲染器即可定制无效签名响应；返回 None 使用默认回退。

```rust
use openrust::{http::{HttpError, Request, Response, StatusCode}, routing::SignatureQueryFilter};

fn valid_link(request: &Request) -> Result<bool, HttpError> {
    let ignore = |key: &str| key == "page" || key.starts_with("tracking_");
    request.has_valid_signature_while_ignoring(SignatureQueryFilter::Predicate(&ignore), true)
}

fn exceptions(exceptions: &mut openrust::foundation::configuration::Exceptions) {
    exceptions.render::<HttpError>(|error, _| {
        matches!(error, HttpError::InvalidSignature)
            .then(|| Response::empty(StatusCode::FORBIDDEN))
    });
}
```

## URL 默认值与中间件优先级 {#url-defaults-middleware-priority}

在 `with_middleware` 中，以设置默认值的中间件类型调用此函数，并照常将中间件注册到路由或组；相对优先级不会自动注册中间件。`prepend_to_priority_list` 插入到最早命中的类型之前，`append_to_priority_list` 插到最晚命中的类型之后。目标不存在时追加，已存在的类型不重复加入。相对条目在 `priority(...)` 之后装配，不依赖配置调用先后。

```rust
use std::any::TypeId;
use openrust::{
    contracts::http::Middleware,
    foundation::configuration,
    routing::middleware::SubstituteBindings,
};

fn prioritize_url_defaults<T: Middleware + 'static>(middleware: &mut configuration::Middleware) {
    middleware.prepend_to_priority_list(
        [TypeId::of::<SubstituteBindings>()],
        TypeId::of::<T>(),
    );
}
```

## 链式 URI 对象 {#fluent-uri-objects}

`Uri::to`、`route`、`action`、`signed_route` 和 `temporary_signed_route` 复用同一 URL 服务及请求默认值。组件方法返回新值并校验修改的组件，不改变原 URI；可用 `with_scheme`、`with_host`、`with_port`、`with_path`、`with_query` 和 `with_fragment` 组合。

```rust
use openrust::{routing::RouteParameter, support::Uri};

fn article_uri() -> Result<Uri, Box<dyn std::error::Error + Send + Sync>> {
    Ok(Uri::route("article", &[RouteParameter::named("article", "42")], false)?
        .with_query(&serde_json::json!({"sort": "new"}))?
        .with_fragment("part")?)
}
```
