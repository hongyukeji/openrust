# Head

## 支持状态 {#support-status}

通过 `ApplicationBuilder::with_head` 设置默认值。路由器、路由组和单条路由也提供 `with_head`。处理器可以调用 `head::merge` 写入当前页面的元数据。

## 可用入口 {#available-entry-points}

`TestResponse::assert_head()` 返回 `head::AssertableHead`。可链式调用 `title`、`meta`、`link`、`schema`、`has` 和 `missing` 检查实际响应。标题断言要求恰好有一个标题。`schema` 检查 JSON-LD 对象的 `@type`。

```rust
use openrust::{Application, testing::MakesHttpRequests};

fn application() -> Application {
    app::testing::configure()
        .with_env("APP_NAME", "Example Application")
        .create()
        .unwrap()
}

#[openrust::test(app = application)]
async fn welcome_includes_page_metadata(app: Application) {
    MakesHttpRequests::get(&app, "/")
        .await
        .assert_ok()
        .assert_head()
        .title("Example Application")
        .meta("viewport", "width=device-width, initial-scale=1")
        .missing("robots");
}
```

## 渲染页面元数据 {#rendering-head}

在 Blade 布局的 `<head>` 内调用助手。渲染器转义标签值并保护 JSON-LD 脚本内容。可用 `assert_head` 检查渲染出的 HTML。

```html
<!doctype html>
<html><head>{!! head() !!}</head><body>About</body></html>
```

```rust
use openrust::{
    Application,
    foundation::configuration::Routing,
    head::{self, Head},
    routing::Router,
    testing::MakesHttpRequests,
    view::view,
};

fn application_with_head() -> Application {
    app::testing::configure()
        .with_head(|settings, _| {
            settings.defaults(Head::new().title_template("%s | Example").canonical());
        })
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router
                .get("/article", || {
                    head::merge(Head::new().title("About"));
                    view("head-demo", ())
                })?
                .with_head(Head::new().description("About this application"));
            Ok(())
        }))
        .create()
        .unwrap()
}

#[openrust::test(app = application_with_head)]
async fn article_has_metadata(app: Application) {
    MakesHttpRequests::get(&app, "/article")
        .await
        .assert_ok()
        .assert_head()
        .title("About | Example")
        .meta("description", "About this application");
}
```

默认值、外层组、内层组、路由和处理器按顺序叠加。错误页配置可覆盖这些层。普通页面的自动规范地址默认去掉查询参数，可以用 `canonical_with_query` 指定保留的参数。

## 分页链接 {#head-pagination}

`Head::paginated` 接受带总数、简单或游标分页器。规范地址保留分页器的查询参数，包括自定义游标名称，可用的前后页链接也会写入头部。游标超过编码上限时会省略对应链接，其他元数据仍会渲染。

```rust
use openrust::{head::{self, Head}, pagination::CursorPaginator};

fn attach_pagination<T>(page: &CursorPaginator<T>) {
    head::merge(Head::new().paginated(page));
}
```

## 套件与资源默认值 {#head-registrar-resources}

在服务提供器注册阶段使用 `Registrar::head()` 设置套件默认值。应用的 `with_head` 回调随后运行，可以覆盖套件配置。`ResourceController::with_head` 及资源门面的 `with_head` 会应用到每个已注册动作，单条路由可继续覆盖。

```rust
use openrust::{
    Application,
    foundation::configuration::Routing,
    head::Head,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider, facades::Route},
    testing::MakesHttpRequests,
    view::view,
};

struct CatalogProvider;

impl ServiceProvider for CatalogProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|services| {
            services.head().defaults(Head::new().description("Package description"));
        }))
    }
}

fn catalog_application() -> Application {
    app::testing::configure()
        .with_providers(vec![Box::new(CatalogProvider)])
        .with_head(|settings, _| {
            settings.defaults(Head::new().description("Application description"));
        })
        .with_routing(Routing::default().web(|| {
            Route::with_head(Head::new().meta("section", "Catalog")).group(|| {
                Route::get("/catalog", || view("head-demo", ()))?
                    .with_head(Head::new().exact_title("Catalog"))?;
                Ok(())
            })
        }))
        .create()
        .unwrap()
}

#[openrust::test(app = catalog_application)]
async fn catalog_uses_application_defaults(app: Application) {
    MakesHttpRequests::get(&app, "/catalog")
        .await
        .assert_ok()
        .assert_head()
        .title("Catalog")
        .meta("section", "Catalog")
        .meta("description", "Application description");
}
```

## Inertia 页面 {#inertia-pages}

首屏 HTML 和 Inertia 的 `head` 属性使用同一组带稳定键的头部标签。局部重载仅在请求该属性时返回这些标签。如果更改属性名称，前端客户端的 `serverHead` 选项也应使用同一个值。

```rust
use openrust::foundation::configuration::ApplicationBuilder;

pub fn configure_head(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_head(|head, _| {
        head.inertia_prop("_metadata");
    })
}
```

[前端接入](../getting-started/frontend.md#inertia-pages)

## 范围 {#scope}

SSR 首屏保留框架 Head 标签，以及渲染端提供的不同键标签。参见[服务端渲染](../getting-started/frontend.md#server-side-rendering)。
