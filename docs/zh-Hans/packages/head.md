# Head

## 支持状态 {#support-status}

在 [Blade 布局和组件](../the-basics/blade.md)中编写页面元数据。应用 HTTP 测试可以检查渲染后的 HTML 头部。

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

## 范围 {#scope}

断言要求完整的 HTML 响应，只检查头部元素。页面元数据构建器、默认及路由级元数据、Inertia 响应断言分别跟踪。
