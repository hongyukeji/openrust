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

預設值、外層群組、內層群組、路由和處理器依序疊加。錯誤頁設定可覆寫這些層。一般頁面的自動標準網址預設去掉查詢參數，可用 `canonical_with_query` 指定保留的參數。

## 分頁連結 {#head-pagination}

`Head::paginated` 接受附總數、簡易或游標分頁器。標準網址保留分頁器的查詢參數，包括自訂游標名稱，可用的前後頁連結也會寫入標頭。游標超過編碼上限時會略過對應連結，其他中繼資料仍會轉譯。

```rust
use openrust::{head::{self, Head}, pagination::CursorPaginator};

fn attach_pagination<T>(page: &CursorPaginator<T>) {
    head::merge(Head::new().paginated(page));
}
```

## 套件與資源預設值 {#head-registrar-resources}

在服務提供者註冊階段使用 `Registrar::head()` 設定套件預設值。應用程式的 `with_head` 回呼隨後執行，可以覆寫套件設定。`ResourceController::with_head` 及資源門面的 `with_head` 會套用至每個已註冊動作，個別路由可繼續覆寫。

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

## Inertia 頁面 {#inertia-pages}

首屏 HTML 與 Inertia 的 `head` 屬性使用同一組帶穩定鍵的頭部標籤。局部重新載入只在請求該屬性時回傳這些標籤。如果變更屬性名稱，前端用戶端的 `serverHead` 選項也應使用相同的值。

```rust
use openrust::foundation::configuration::ApplicationBuilder;

pub fn configure_head(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_head(|head, _| {
        head.inertia_prop("_metadata");
    })
}
```

[前端整合](../getting-started/frontend.md#inertia-pages)

## 範圍 {#scope}

SSR 首屏會保留框架 Head 標籤，以及渲染端提供的不同鍵標籤。請參閱[伺服器端渲染](../getting-started/frontend.md#server-side-rendering)。
