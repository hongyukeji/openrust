# 常用导入

在路由和处理器文件中使用 `openrust::prelude::*`，可导入常用的 HTTP 类型、路由、会话入口和视图函数。

```rust
use openrust::prelude::*;

fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
}
```

`Route` 是装配作用域中的路由门面，`Router` 用于显式持有路由器。`Session` 是当前请求的会话门面。用 `view("welcome")` 返回命名视图。专用类型和 trait 从各自模块导入。

## 测试常用导入

集成测试使用 `openrust::testing::prelude::*`，它包含应用常用导入，以及 `TestApp`、`TestResponse`、`TestCommand` 和 `json!`。对已配置的 `TestApp`，用 `app.get("/hello").await?` 发送请求，用 `app.artisan(["route:list"]).await` 调用 Artisan。
