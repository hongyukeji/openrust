# Head

## 支援狀態 {#support-status}

在 [Blade 版面配置和元件](../the-basics/blade.md)中撰寫頁面中繼資料。應用程式 HTTP 測試可以檢查轉譯後的 HTML 標頭區段。

## 可用入口 {#available-entry-points}

`TestResponse::assert_head()` 傳回 `head::AssertableHead`。可鏈式呼叫 `title`、`meta`、`link`、`schema`、`has` 和 `missing` 檢查實際回應。標題斷言要求恰好有一個標題。`schema` 檢查 JSON-LD 物件的 `@type`。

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

## 範圍 {#scope}

斷言要求完整的 HTML 回應，只檢查標頭區段元素。頁面中繼資料建構器、預設及路由層級的中繼資料、Inertia 回應斷言分別追蹤。
