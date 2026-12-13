# 上下文

在請求、命令、任務或應用作用域中，透過 `openrust::context` 為目前執行加入可序列化的資料。公開資料會進入日誌上下文，隱藏資料透過 `get_hidden` 讀取。

```rust
use openrust::context::{self, Context};

async fn record_tenant() {
    context::add("tenant", 42_u64);
    context::add_hidden("token", "secret");
    let scope = Context::current().expect("application context");
    tokio::spawn(scope.scope(async {
        assert_eq!(context::get::<u64>("tenant"), Some(42));
        assert!(context::has("tenant"));
        context::forget_hidden("token");
    })).await.unwrap();
}
```

`Context::current()` 在應用作用域之外回傳 `None`。複製上下文會共享同一執行作用域，`is_request()` 判斷是否為 HTTP 請求。資料輔助函式在應用作用域之外觸發 panic。`get` 和 `get_hidden` 在鍵缺少或無法反序列化為指定型別時回傳 `None`。已儲存的 JSON null 可透過 `get::<Option<T>>` 讀取為 `Some(None)`。序列化失敗會記錄日誌並保留既有值。`all` 回傳公開資料，`forget` 移除公開鍵。

`Application::scope` 在首次使用時啟動應用程式，再於獨立執行作用域中執行非同步閉包或 Future。啟動失敗時會 panic。需要處理啟動錯誤時，請先呼叫 `boot().await`。即使在 HTTP 請求中巢狀呼叫，每個作用域的上下文資料、記憶化結果和作用域服務也各自獨立。需要延續既有上下文時，透過 `Context::current()` 擷取，並使用其 `scope` 方法。

```rust
let url = app.scope(async || {
    openrust::url::to("/users")
}).await;
```

## 記憶化資料

使用 `openrust::once` 在請求、命令、任務或應用作用域中重複使用同一呼叫位置的非同步計算結果。依賴鍵的資料使用 `once_for`。也可透過 `openrust::context` 呼叫這兩個函式。

```rust
async fn squared(number: u64) -> u64 {
    openrust::once_for(number, |number| async move { number * number }).await
}
```

閉包不能擷取外部變數。結果必須可複製，包括以 `Result` 回傳的錯誤。並行呼叫共用同一次計算。如果所有等候者均已取消，下次呼叫會重新計算。計算發生 panic 時傳播給等候者，下次呼叫可以重試。兩個函式均需要應用上下文。

在非同步函式上使用 `#[openrust::once]`，以函式的全部參數為鍵記憶化結果。參數須實作 `Hash`，並擁有所有權或具有靜態生命週期。支援不接收 `self` 的關聯函式。

```rust
#[openrust::once]
async fn display_name(id: u64, name: String) -> String {
    format!("{id}: {name}")
}
```

## 擷取上下文

在 HTTP 請求或 Artisan 命令中，透過 `Context` Facade 為目前執行加入資料。例如，中介軟體可以呼叫 `Context::add("trace_id", trace_id.into())?`。`add_many` 批次加入，`add_if` 保留既有值。鍵依字串精確比對。

鍵缺少或值為 JSON null 時，`get` 回傳 `None`，可用 `has` 區分兩種情況。`only` 和 `except` 讀取子集，`forget` 移除鍵，`pull` 同時讀取並移除。`push`、`pop` 和 `stack_contains` 操作 JSON 清單，比對使用嚴格相等。計數器使用具溢位檢查的整數運算。

## 作用域上下文

`Context::scope(future, data, hidden).await` 在目前上下文之上疊加臨時資料。同步回呼使用 `scope_sync`。完成、錯誤、取消或 panic 後恢復外層欄位。並行子作用域各自維護臨時欄位。

應用程式工作可在 `Container::scope` 內從容器解析 `openrust::log::context::Repository`。不同的執行生命週期各用一個儲存庫。佇列整合會接入自動傳遞與還原事件。

```rust
use openrust::log::{LogContext, context::Repository};

fn main() {
    let context = Repository::default();
    context.add("trace_id", "outer".into());
    context.add_hidden("job_token", "secret".into());

    context.scope_sync(
        || assert_eq!(context.get("trace_id"), Some("inner".into())),
        LogContext::from_iter([("trace_id".into(), "inner".into())]),
        LogContext::new(),
    );
    assert_eq!(context.get("trace_id"), Some("outer".into()));
    assert!(context.get("job_token").is_none());
    assert_eq!(context.get_hidden("job_token"), Some("secret".into()));
}
```

## 隱藏上下文

透過 `add_hidden`、`get_hidden` 與對應方法保存不應進入日誌中繼資料的欄位。公開 Context 欄位作為第二個 JSON 物件附加到日誌，排在單筆日誌欄位之後。預留位置替換只讀取單筆日誌欄位。

在編譯後的參數注入中繼資料中使用 `openrust::container::attributes::Context::<T>::new(key)`。透過 `.hidden()` 讀取隱藏欄位，透過 `.with_default(value)` 或 `.with_default_using(factory)` 為缺少或 null 設定預設值。欄位須可反序列化為宣告的 Rust 型別。 [日誌](../the-basics/logging.md)

## 佇列 Context

`Queue::dispatch` 在加入佇列前擷取公開與隱藏 Context。Worker 在每次嘗試的獨立作用域中恢復這些欄位。隱藏欄位不會寫入記錄，但會進入佇列承載資料，可使用 `dehydrating` 回呼移除。在應用程式啟動時登記 `dehydrating` 和 `hydrated` 回呼。

```rust
use openrust::support::facades::Context;

fn configure_queue_context() -> Result<(), openrust::log::context::ContextError> {
    Context::dehydrating(|context| context.forget_hidden("secret"))?;
    Context::hydrated(|context| context.add("hydrated", serde_json::json!(true)))?;
    Ok(())
}
```
