# 常用匯入

在路由和處理器檔案中使用 `openrust::prelude::*`，可匯入常用的 HTTP 型別、路由、工作階段入口和檢視函式。

```rust
use openrust::prelude::*;

fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
}
```

`Route` 是組裝作用域中的路由門面，`Router` 用於明確持有路由器。`Session` 是目前請求的工作階段門面。用 `view("welcome", ())` 傳回具名檢視。專用型別和 trait 從各自模組匯入。

`Authenticated<U>` 和 `Valid<T>` 也可用於 Axum 處理器。將 `Valid<T>` 放在最後，以便讀取請求本文。獨立 Axum 路由器透過 `UserResolver` 請求擴充提供使用者身分。沒有 OpenRust 應用程式作用域時，驗證使用預設工廠，欄位錯誤會傳回 422 JSON。

使用 `data!` 透過變數或明確鍵建立檢視資料，支援原生檢視值和實作 `serde::Serialize` 的值，包括結構體、陣列及巢狀的 `data!` 表達式。將其作為 `view` 的第二個參數。原生 Blade 物件和非有限數可透過 `with_data` 綁定，序列化失敗會在呈現階段回傳。Prelude 還包含字串方法和模型列表方法。

```rust
use openrust::prelude::*;

let users = vec!["Ada", "Grace"];
let page = view("users.index", data! { users, title => "Members" });
```

對於實作 `serde::Serialize` 的結構體或映射，使用 `view("users.index", page_data)`。序列化失敗會在渲染階段回傳，`()` 表示空資料。

Prelude 也匯入 `DatabaseRules`。從 `openrust::validation` 匯入 `Rule`，即可呼叫 `Rule::exists(Category::ID)` 或 `Rule::unique_in::<String>("users", "email")`。

## 測試常用匯入

整合測試使用 `openrust::testing::prelude::*`，它包含應用程式常用匯入，以及 `TestApp`、`TestResponse`、`TestCommandResult` 和 `json!`。對已設定的 `TestApp`，用 `app.get("/hello").await?` 傳送請求，用 `app.artisan(["route:list"]).await` 呼叫 Artisan。

`MakesConsoleRequests` 為 `Application` 提供 `app.command("route:list --json").await` 和 `app.command_args(["route:list", "--json"]).await`。從 `TestApp` 可透過 `app.app()` 取得應用程式。字串形式處理引號和逸出字元，無須啟動 Shell。需要原樣傳遞含空格或引號的引數時，使用 `command_args`。兩種方法都回傳包含結束狀態、標準輸出和標準錯誤的 `TestCommandResult`。
