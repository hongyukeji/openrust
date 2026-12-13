# 前端

## 支持状态 {#support-status}

默认支持 Blade、公共文件和 JSON 响应。启用可选的 `inertia` feature 后，Web 路由可以返回 Inertia 页面。

应用骨架提供 `resources/js/app.tsx` React 和 Vite 入口。在项目根运行 `npm ci`、`npm run types:check` 和 `npm run build`，生成 `public/build`。首页默认使用 Blade。

运行 `npm run dev` 同时启动 HTTP 服务、队列 Worker 和 Vite。应用源码、`.env`、Cargo 文件、迁移或 Schema 转储变更时，HTTP 服务和 Worker 会自动重启。启动使用数据库的 Worker 前，请先运行应用迁移。单独启动 Vite 使用 `npm run dev:vite`。例如，同时运行 `cargo run --locked --features inertia` 并在 `.env` 设置 `INERTIA_HOME=true`，即可在 `/` 使用内置的 `Welcome` 页面。

欢迎卡片显示框架版本，并提供项目源码、开发文档与部署指南入口。文档优先使用当前语言，缺少对应译本时链接到英文版。图案遵循浏览器的减少动态效果偏好。

设置 `INERTIA_HOME=true` 后，骨架也使用 `resources/js/pages/Error.tsx` 呈现 Web 错误，包括未匹配的页面。响应保留 HTTP 错误状态码，API 错误继续使用 JSON。

应用的 Inertia 中间件为 Web 页面共享 `name` 和 `status`，分别读取 `APP_NAME` 和当前会话。可将字符串闪存到 `status` 键，供下一次请求的页面读取。会话没有字符串状态时，页面会收到 `null`。

## 可用入口 {#available-entry-points}

Blade 用法见[视图](../the-basics/views.md)，资源清单和开发服务器接入见[资源构建 / Vite](../the-basics/vite.md)。

## Inertia 页面 {#inertia-pages}

启用项目的 `inertia` feature，定义以下处理器，并在 Web 路由注册时调用 `register`。路由通过 Web 组获得浏览器会话。

```rust
use openrust::{
    head::{self, Head},
    inertia::{self, Middleware, Page, props},
    routing::RoutingError,
    support::facades::Route,
};

struct Pages;

impl Middleware for Pages {}

async fn index() -> Page {
    head::merge(Head::new().title_template("%s").title("Example"));
    inertia::render("Pages/Index", props! { name => "Ada" })
}

pub fn register() -> Result<(), RoutingError> {
    Route::get("/pages", index)?.middleware(inertia::middleware(Pages))?;
    Ok(())
}
```

创建 `resources/views/app.blade.html`，在 `<head>` 中插入 `{!! $inertia_head !!}`，在正文插入 `{!! $inertia !!}`。首次访问时适配器渲染根视图，后续 Inertia 请求返回页面 JSON。默认资源版本使用 Vite 清单哈希。测试中可使用 `response.assert_inertia().component("Pages/Index").equals("name", "Ada")` 检查两种响应。

实现 `Middleware::share` 时使用 `&Request` 读取共享属性。自定义 `Middleware::root_view` 返回 `Result<Html, HttpError>`，可使用 `RootPage::body`、`RootPage::head` 和 `RootPage::view`。正文和头部为可信的 `Html` 值，也可通过普通 Blade 输出标签呈现。

根 Blade 布局可以读取当前 Web 请求的查询参数和闪存输入。布局包含普通 HTML 表单时，使用 `@csrf` 生成令牌字段。

可在 `bootstrap/app.rs` 中通过 `middleware.web(|web| { web.append(inertia::middleware(Pages)); });` 一次配置 Web 中间件组，保留默认会话和 CSRF 中间件。同一配置入口也提供 `middleware.api`，支持 `prepend`。

Inertia 中间件可在 `Middleware::configure` 中通过 `Config::observe_page` 注册回调。回调接收首访 HTML 和后续 Inertia 响应已解析的页面对象，包括局部刷新实际选中的属性。

## 直接页面和属性修饰器 {#page-props}

只需要共享属性的页面可以用 `Router::inertia` 注册 GET 和 HEAD。用 `always` 让属性出现在每次响应中，用 `once` 让客户端复用属性，用 `deep_merge` 在局部重载时合并嵌套值。需要传递显式空值时使用 `null`。

```rust
use openrust::{
    inertia::{self, Page, props},
    routing::{Router, RoutingError},
};

pub fn extra_pages(router: &mut Router) -> Result<(), RoutingError> {
    let middleware = inertia::middleware(Pages);
    router.inertia("/about", "Pages/About")?.middleware(middleware.clone());
    router.get("/dashboard", dashboard)?.middleware(middleware);
    Ok(())
}

async fn dashboard() -> Page {
    inertia::render("Pages/Dashboard", props! {
        alerts => inertia::always(5),
        name => inertia::once(|| async { "Ada" }),
        layout => inertia::deep_merge(serde_json::json!({"columns": 2})),
        note => inertia::null(),
    })
}
```

### 组合页面响应 {#compose-page-response}

用 `Response::new` 将页面与状态码和响应头组合。Inertia 中间件仍负责解析异步属性，并选择 HTML 或协议 JSON。

```rust
use openrust::{
    http::{Response, StatusCode},
    inertia::{self, props},
};

fn queued_report() -> Response {
    Response::new((
        StatusCode::ACCEPTED,
        [("cache-control", "no-store"), ("x-report-state", "queued")],
        inertia::render("Reports/Queued", props! { ready => false }),
    ))
}
```

## 无限滚动 {#infinite-scroll}

将框架分页器传给 `inertia::scroll`。如果数据应在请求该属性时才加载，使用 `scroll_with`。带总数、简单和游标三种分页保留各自的查询参数名，并向客户端提供上一页和下一页的标识。

```rust
use openrust::{
    inertia::{self, Page, props},
    pagination::Paginator,
};

pub fn directory(users: Paginator<String>) -> Page {
    inertia::render("Pages/Directory", props! {
        users => inertia::scroll(users),
    })
}
```

## 实时属性 {#live-props}

使用 `inertia::on(&event)` 订阅事件声明的所有频道，采用实际广播使用的事件名。无需构造事件即可指定频道时，实现 `BroadcastName` 并使用 `on_channel`。广播该事件时使用同一固定名称。本地开发时，配置 Reverb 广播连接并运行 `./artisan reverb:start`。在前端客户端配置订阅，收到事件后请求局部重载。

```rust
use openrust::{
    contracts::{broadcasting::ShouldBroadcast, events::Event},
    broadcasting::BroadcastChannel,
    http::HttpError,
    inertia::{self, BroadcastName, Page, props},
};

pub struct OrderUpdated;

impl Event for OrderUpdated {
    fn name(&self) -> &str {
        Self::NAME
    }
}

impl ShouldBroadcast for OrderUpdated {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["orders".into()]
    }
}

impl BroadcastName for OrderUpdated {
    const NAME: &'static str = "OrderUpdated";
}

pub fn orders() -> Result<Page, HttpError> {
    Ok(inertia::render("Orders/Show", props! {
        order => inertia::live("shipped", inertia::on(&OrderUpdated)?),
        metrics => inertia::lazy(|| async { 42 })
            .live(inertia::on_channel::<OrderUpdated>("orders")),
    }))
}
```

### 直接推送属性值 {#broadcast-prop-values}

实现 `ShouldBroadcast::broadcast_props` 可随事件发送属性的新值。客户端直接应用匹配的实时属性，无需额外发起 HTTP 请求。返回空映射时，事件载荷保持原样，客户端照常局部重载。频道里的所有订阅者收到同一份载荷。使用 Inertia 3.11 或更新版本，并配置客户端的 `live` 传输，例如 Reverb 对应的 `live: echo()`。

```rust
use openrust::{
    broadcasting::{BroadcastChannel, BroadcastPayload, BroadcastResult},
    contracts::{broadcasting::ShouldBroadcast, events::Event},
};
use serde_json::json;

pub struct OrderStatus {
    pub status: Option<&'static str>,
}

impl Event for OrderStatus {
    fn name(&self) -> &str {
        "OrderStatus"
    }
}

impl ShouldBroadcast for OrderStatus {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["orders".into()]
    }

    fn broadcast_props(&self) -> BroadcastResult<BroadcastPayload> {
        Ok(self.status.into_iter().map(|status| ("order".into(), json!(status))).collect())
    }
}
```

## 验证错误 {#validation-errors}

表单请求使用现有 Web 验证流程。验证失败重定向后，错误进入 Inertia 页面属性 `errors`。`X-Inertia-Error-Bag` 可为默认错误包指定作用域，具名表单错误包保留原名称。默认每个字段返回第一条消息。在 `Middleware::configure` 中调用 `config.all_errors(true)` 可返回全部消息。

```rust
use openrust::http::{HttpError, Response};

pub async fn reject_duplicate_email() -> Result<Response, HttpError> {
    openrust::invalid!(email => "This email is already registered.");
}
```

## 异常页面 {#error-pages}

在 `Middleware::error_page` 中返回组件名称，为经过 Inertia 中间件的路由渲染异常页面。页面保留 HTTP 状态码，并收到包含 `status` 和 `message` 的 `error` 属性。采用同一中间件的 Web 后备路由可以覆盖未匹配的 URL。JSON 异常和调试页面继续遵循应用原有异常策略。

```rust
impl Middleware for Pages {
    fn error_page(&self) -> Option<&str> {
        Some("Pages/Error")
    }
}
```

自定义异常渲染器可通过 `request.inertia()` 渲染其他组件。路由处理器也可直接接收类型化的 `Inertia` 参数。

### 延迟属性的错误 {#prop-errors}

可失败的属性可以返回 `openrust::Result<T>`。异常处理器生成异常页面时保留原有的状态码和响应头。附加在错误上的诊断上下文用于报告和调试。

```rust
use openrust::{
    Error, Result,
    inertia::{self, props, Page},
};

async fn load_report() -> Result<String> {
    Err(Error::new(410, std::io::Error::other("The report is archived."))
        .context("report lookup")
        .with_header("x-report-state", "archived"))
}

async fn archived_report() -> Page {
    inertia::render("Reports/Show", props! {
        report => inertia::try_lazy(load_report),
    })
}
```

## 重定向与历史记录 {#inertia-navigation}

用 `inertia::location` 发起浏览器整页跳转。Inertia 请求收到 HTTP 409 及 `X-Inertia-Location`，普通浏览器请求收到 302。重定向前调用 `clear_history`、`preserve_fragment` 和 `flash`，数据经 Web 会话传到下一页。`encrypt_history` 设置当前页的策略，页面级设置优先。在 `with_exceptions` 中调用 `exceptions.render_async::<TokenMismatch>(expired)`。Inertia 请求的 CSRF 令牌失效时，处理器返回 303，并在会话中闪存一次性消息。通过 `Middleware::share` 把会话提示传为 `props.status`。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Redirect, Request, Response, StatusCode, middleware::TokenMismatch},
    routing::RedirectOptions,
    support::facades::Redirect as RedirectFacade,
    inertia,
};

pub fn checkout() -> Result<Response, HttpError> {
    inertia::location("https://checkout.example/pay")
}

pub fn finish() -> Result<Redirect, HttpError> {
    inertia::clear_history()?;
    inertia::preserve_fragment()?;
    inertia::flash("notice", "saved")?;
    Ok(Redirect::to("/complete"))
}

pub fn expired<'a>(
    _: &'a TokenMismatch,
    request: &'a mut Request,
) -> HttpFuture<'a, Result<Option<Response>, HttpError>> {
    Box::pin(async move {
        if !request.headers().contains_key("x-inertia") {
            return Ok(None);
        }
        let options = RedirectOptions {
            status: StatusCode::SEE_OTHER,
            ..Default::default()
        };
        let redirect = RedirectFacade::back(request, Some("/complete"), options)?
            .with(request, "status", serde_json::json!("Please try again."))?;
        Ok(Some(redirect.into()))
    })
}
```

`Inertia::back()` 和 `back_with_errors()` 优先采用同源 `Referer`，其次使用会话记录的上一页，最后回到 `/`。OpenRust 把空的 `200` Inertia 响应转换为重定向时也遵循这个顺序。

资源版本与根视图使用同一份 Vite 构建清单。优先读取标准路径 `public/build/.vite/manifest.json`，其次读取插件路径 `public/build/manifest.json`。生产模式复用已加载的清单直到重启。设置 `APP_DEBUG=true` 后，重新构建清单会刷新资源与版本，持有旧版本的客户端收到整页重载响应。

## Inertia DevTools {#inertia-devtools}

在 `.env` 中设置 `INERTIA_DEVTOOLS_ENABLED=true` 并重启应用。安装 Inertia DevTools 浏览器扩展后，通过 `localhost` 或 `127.0.0.1` 打开应用。录制要求 `APP_ENV=local` 和回环连接。记录器在内存中最多保留 128 条记录，有效期为十分钟。记录包含已解析的页面属性、状态码和路由元数据，敏感属性会被脱敏。记录器省略请求正文和凭据头。

## 测试页面 {#inertia-page-testing}

用 `response.assert_inertia()` 获取页面并执行下列断言。`scope`、`first` 和 `each` 可进入嵌套数据。作用域内默认检查额外键，结尾使用 `etc()` 可允许其余键。`load_deferred_groups` 复用原测试请求上下文，只请求指定分组。

```rust
pub async fn assert_delivery(page: &openrust::inertia::AssertablePage) {
    page.component("Pages/Delivery")
        .has_any(&["records", "totals"])
        .scope("records", |records| {
            records
                .has_count_in("data", 1..=2)
                .contains("recent", 2)
                .each("data", |row| row.satisfies("id", |id: u64| id > 0).etc())
                .etc()
        })
        .first("records.data", |row| row.equals("title", "Arrival").etc())
        .deferred("summary", &["totals"])
        .deferred("sidebar", &["tasks"])
        .flash("ready", true)
        .has_flash("ready")
        .missing_flash("other");

    let deferred = page.load_deferred_groups(&["sidebar"]).await;
    deferred.equals("tasks", 2).missing("totals").missing("records");
}
```

## 服务端渲染 {#server-side-rendering}

设置 `INERTIA_SSR=true` 启用服务端渲染。运行 `npm run dev` 后，只要 Vite 热文件存在，适配器就会请求开发服务器的 `/__inertia_ssr`。若 WSL 漏掉挂载的 Windows 盘上的文件变动，在 WSL 终端运行 `CHOKIDAR_USEPOLLING=1 npm run dev`。部署时运行 `npm run build:ssr` 生成 `public/build` 和 `bootstrap/ssr/app.js`，再与应用一起运行 `npm run ssr`。默认生产渲染端监听 `127.0.0.1:13714`。缺少产物、渲染端不可达或渲染失败时，自动回退到浏览器渲染页面。

## 范围 {#scope}

前端客户端由应用自行安装和配置，应用骨架未提供前端模板或安装命令。框架已接入根视图、共享和可选属性、局部重载、版本协商、重定向和会话闪存。
