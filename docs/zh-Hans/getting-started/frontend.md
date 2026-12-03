# 前端

## 支持状态 {#support-status}

默认支持 Blade、公共文件和 JSON 响应。启用可选的 `inertia` feature 后，Web 路由可以返回 Inertia 页面。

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

## 范围 {#scope}

前端客户端由应用自行安装和配置，应用骨架未提供前端模板或安装命令。框架已接入根视图、共享和可选属性、局部重载、版本协商、重定向和会话闪存。SSR 默认配置和异常页面仍待单独验收。
