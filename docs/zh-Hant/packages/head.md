# Head

## 支援狀態 {#support-status}

透過 `ApplicationBuilder::with_head` 設定預設值。路由器、路由群組和個別路由也提供 `with_head`。處理器可呼叫 `head::merge` 寫入目前頁面的中繼資料。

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

## 轉譯頁面中繼資料 {#rendering-head}

在 Blade 版面配置的 `<head>` 內呼叫輔助函式。轉譯器會跳脫標籤值並保護 JSON-LD 指令碼內容。可使用 `assert_head` 檢查轉譯後的 HTML。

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

預設值、外層群組、內層群組、路由和處理器依序疊加。錯誤頁設定可覆寫這些層。一般頁面的自動標準網址預設去掉查詢參數，可用 `canonical_with_query` 指定保留的參數。

## 範圍 {#scope}

Inertia 回應和 SSR 整合分別追蹤。
