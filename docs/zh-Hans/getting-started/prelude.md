# 常用导入

在路由和处理器文件中使用 `openrust::prelude::*`，可导入常用的 HTTP 类型、路由、会话入口和视图函数。

```rust
use openrust::prelude::*;

fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
}
```

`Route` 是装配作用域中的路由门面，`Router` 用于显式持有路由器。`Session` 是当前请求的会话门面。用 `view("welcome", ())` 返回命名视图。专用类型和 trait 从各自模块导入。

`Authenticated<U>` 和 `Valid<T>` 也可用于 Axum 处理器。将 `Valid<T>` 放在最后，以便读取请求正文。独立 Axum 路由器通过 `UserResolver` 请求扩展提供用户身份。没有 OpenRust 应用作用域时，验证使用默认工厂，字段错误返回 422 JSON。

使用 `data!` 通过变量或显式键构造视图数据，支持原生视图值和实现 `serde::Serialize` 的值，包括结构体、数组及嵌套的 `data!` 表达式。将其作为 `view` 的第二个参数。原生 Blade 对象和非有限数可通过 `with_data` 绑定，序列化失败会在渲染阶段返回。Prelude 还包含字符串方法和模型列表方法。

```rust
use openrust::prelude::*;

let users = vec!["Ada", "Grace"];
let page = view("users.index", data! { users, title => "Members" });
```

对于实现 `serde::Serialize` 的结构体或映射，使用 `view("users.index", page_data)`。序列化失败会在渲染阶段返回，`()` 表示空数据。

Prelude 也导入 `DatabaseRules`。从 `openrust::validation` 导入 `Rule`，即可调用 `Rule::exists(Category::ID)` 或 `Rule::unique_in::<String>("users", "email")`。

## 测试常用导入

集成测试使用 `openrust::testing::prelude::*`，它包含应用常用导入，以及 `TestApp`、`TestResponse`、`TestCommandResult` 和 `json!`。对已配置的 `TestApp`，用 `app.get("/hello").await?` 发送请求，用 `app.artisan(["route:list"]).await` 调用 Artisan。

`MakesConsoleRequests` 为 `Application` 提供 `app.command("route:list --json").await` 和 `app.command_args(["route:list", "--json"]).await`。从 `TestApp` 可通过 `app.app()` 获取应用。字符串形式处理引号和转义，无需启动 Shell。需要原样传递带空格或引号的参数时，使用 `command_args`。两种方法都返回包含退出状态、标准输出和标准错误的 `TestCommandResult`。
