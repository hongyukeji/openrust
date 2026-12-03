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
                    view("head-demo")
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

## 范围 {#scope}

Inertia 响应和 SSR 接线分别跟踪。
