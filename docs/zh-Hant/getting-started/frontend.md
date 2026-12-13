# 前端

## 支援狀態 {#support-status}

預設支援 Blade、公開檔案和 JSON 回應。啟用選用的 `inertia` feature 後，Web 路由可以回傳 Inertia 頁面。

應用程式骨架提供 `resources/js/app.tsx` React 與 Vite 入口。在專案根執行 `npm ci`、`npm run types:check` 與 `npm run build`，產生 `public/build`。首頁預設使用 Blade。

執行 `npm run dev` 同時啟動 HTTP 服務、佇列 Worker 與 Vite。應用程式原始碼、`.env`、Cargo 檔案、遷移或 Schema 傾印變更時，HTTP 服務與 Worker 會自動重啟。啟動使用資料庫的 Worker 前，請先執行應用程式遷移。單獨啟動 Vite 使用 `npm run dev:vite`。例如，同時執行 `cargo run --locked --features inertia` 並在 `.env` 設定 `INERTIA_HOME=true`，即可在 `/` 使用內建的 `Welcome` 頁面。

歡迎卡片顯示框架版本，並提供專案原始碼、開發文件與部署指南入口。文件優先使用目前語言，缺少對應譯本時連結至英文版。圖案遵循瀏覽器的減少動態效果偏好。

設定 `INERTIA_HOME=true` 後，骨架也使用 `resources/js/pages/Error.tsx` 呈現 Web 錯誤，包括未配對的頁面。回應保留 HTTP 錯誤狀態碼，API 錯誤繼續使用 JSON。

應用程式的 Inertia 中介層為 Web 頁面共用 `name` 和 `status`，分別讀取 `APP_NAME` 和目前會話。可將字串閃存到 `status` 鍵，供下一次請求的頁面讀取。會話沒有字串狀態時，頁面會收到 `null`。

## 可用入口 {#available-entry-points}

Blade 用法見[視圖](../the-basics/views.md)，資源清單與開發伺服器整合見[資源建置 / Vite](../the-basics/vite.md)。

## Inertia 頁面 {#inertia-pages}

啟用專案的 `inertia` feature，定義以下處理器，並在 Web 路由註冊時呼叫 `register`。路由透過 Web 群組取得瀏覽器工作階段。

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

建立 `resources/views/app.blade.html`，在 `<head>` 插入 `{!! $inertia_head !!}`，在正文插入 `{!! $inertia !!}`。首次造訪時配接器會渲染根視圖，後續 Inertia 請求會回傳頁面 JSON。預設資源版本使用 Vite 清單雜湊。測試中可使用 `response.assert_inertia().component("Pages/Index").equals("name", "Ada")` 檢查兩種回應。

實作 `Middleware::share` 時使用 `&Request` 讀取共享屬性。自訂 `Middleware::root_view` 回傳 `Result<Html, HttpError>`，可使用 `RootPage::body`、`RootPage::head` 和 `RootPage::view`。正文和頁首為可信的 `Html` 值，也可透過一般 Blade 輸出標籤呈現。

根 Blade 版面可以讀取目前 Web 請求的查詢參數及暫存輸入。版面含一般 HTML 表單時，使用 `@csrf` 產生權杖欄位。

可在 `bootstrap/app.rs` 中透過 `middleware.web(|web| { web.append(inertia::middleware(Pages)); });` 一次設定 Web 中介軟體群組，保留預設工作階段和 CSRF 中介軟體。同一設定入口也提供 `middleware.api`，支援 `prepend`。

Inertia 中介軟體可在 `Middleware::configure` 中透過 `Config::observe_page` 註冊回呼。回呼會收到首訪 HTML 與後續 Inertia 回應已解析的頁面物件，包括局部重新載入實際選取的屬性。

## 直接頁面和屬性修飾器 {#page-props}

只需要共用屬性的頁面可以用 `Router::inertia` 註冊 GET 和 HEAD。用 `always` 讓屬性出現在每次回應，用 `once` 讓用戶端重用屬性，用 `deep_merge` 在局部重新載入時合併巢狀值。需要傳遞明確的空值時使用 `null`。

```rust
use openrust::{
    inertia::{self, Page, props},
    routing::{Router, RoutingError},
};

pub fn extra_pages(router: &mut Router) -> Result<(), RoutingError> {
    let middleware = inertia::middleware(Pages);
    router.inertia("/about", "Pages/About")?.middleware(middleware.clone());
    router.get("/dashboard", dashboard)?.middleware(middleware);
    Ok(())
}

async fn dashboard() -> Page {
    inertia::render("Pages/Dashboard", props! {
        alerts => inertia::always(5),
        name => inertia::once(|| async { "Ada" }),
        layout => inertia::deep_merge(serde_json::json!({"columns": 2})),
        note => inertia::null(),
    })
}
```

### 組合頁面回應 {#compose-page-response}

用 `Response::new` 將頁面與狀態碼和回應標頭組合。Inertia 中介軟體仍負責解析非同步屬性，並選擇 HTML 或協定 JSON。

```rust
use openrust::{
    http::{Response, StatusCode},
    inertia::{self, props},
};

fn queued_report() -> Response {
    Response::new((
        StatusCode::ACCEPTED,
        [("cache-control", "no-store"), ("x-report-state", "queued")],
        inertia::render("Reports/Queued", props! { ready => false }),
    ))
}
```

## 無限捲動 {#infinite-scroll}

將框架分頁器傳給 `inertia::scroll`。若資料應在請求該屬性時才載入，請使用 `scroll_with`。含總數、簡單和游標三種分頁會保留各自的查詢參數名，並向用戶端提供上一頁及下一頁的識別值。

```rust
use openrust::{
    inertia::{self, Page, props},
    pagination::Paginator,
};

pub fn directory(users: Paginator<String>) -> Page {
    inertia::render("Pages/Directory", props! {
        users => inertia::scroll(users),
    })
}
```

## 即時屬性 {#live-props}

使用 `inertia::on(&event)` 訂閱事件宣告的所有頻道，採用實際廣播使用的事件名稱。無須建構事件即可指定頻道時，實作 `BroadcastName` 並使用 `on_channel`。廣播該事件時使用同一固定名稱。本機開發時，設定 Reverb 廣播連線並執行 `./artisan reverb:start`。在前端用戶端設定訂閱，收到事件後請求局部重新載入。

```rust
use openrust::{
    contracts::{broadcasting::ShouldBroadcast, events::Event},
    broadcasting::BroadcastChannel,
    http::HttpError,
    inertia::{self, BroadcastName, Page, props},
};

pub struct OrderUpdated;

impl Event for OrderUpdated {
    fn name(&self) -> &str {
        Self::NAME
    }
}

impl ShouldBroadcast for OrderUpdated {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["orders".into()]
    }
}

impl BroadcastName for OrderUpdated {
    const NAME: &'static str = "OrderUpdated";
}

pub fn orders() -> Result<Page, HttpError> {
    Ok(inertia::render("Orders/Show", props! {
        order => inertia::live("shipped", inertia::on(&OrderUpdated)?),
        metrics => inertia::lazy(|| async { 42 })
            .live(inertia::on_channel::<OrderUpdated>("orders")),
    }))
}
```

### 直接推送屬性值 {#broadcast-prop-values}

實作 `ShouldBroadcast::broadcast_props` 可隨事件傳送屬性的新值。用戶端直接套用符合的即時屬性，無須額外發出 HTTP 請求。傳回空映射時，事件酬載維持原樣，用戶端照常局部重新載入。頻道內的所有訂閱者收到同一份酬載。使用 Inertia 3.11 或更新版本，並設定用戶端的 `live` 傳輸，例如 Reverb 對應的 `live: echo()`。

```rust
use openrust::{
    broadcasting::{BroadcastChannel, BroadcastPayload, BroadcastResult},
    contracts::{broadcasting::ShouldBroadcast, events::Event},
};
use serde_json::json;

pub struct OrderStatus {
    pub status: Option<&'static str>,
}

impl Event for OrderStatus {
    fn name(&self) -> &str {
        "OrderStatus"
    }
}

impl ShouldBroadcast for OrderStatus {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["orders".into()]
    }

    fn broadcast_props(&self) -> BroadcastResult<BroadcastPayload> {
        Ok(self.status.into_iter().map(|status| ("order".into(), json!(status))).collect())
    }
}
```

## 驗證錯誤 {#validation-errors}

表單請求沿用既有 Web 驗證流程。驗證失敗重新導向後，錯誤會進入 Inertia 頁面屬性 `errors`。`X-Inertia-Error-Bag` 可為預設錯誤包指定範圍，具名表單錯誤包會保留原名。預設每個欄位會回傳第一則訊息。在 `Middleware::configure` 中呼叫 `config.all_errors(true)` 即可回傳所有訊息。

```rust
use openrust::http::{HttpError, Response};

pub async fn reject_duplicate_email() -> Result<Response, HttpError> {
    openrust::invalid!(email => "This email is already registered.");
}
```

## 例外頁面 {#error-pages}

在 `Middleware::error_page` 回傳元件名稱，為經過 Inertia 中介軟體的路由渲染例外頁面。頁面保留 HTTP 狀態碼，並取得含 `status` 與 `message` 的 `error` 屬性。採用相同中介軟體的 Web 後備路由也可涵蓋未符合的 URL。JSON 例外及偵錯頁面繼續遵循應用程式既有例外策略。

```rust
impl Middleware for Pages {
    fn error_page(&self) -> Option<&str> {
        Some("Pages/Error")
    }
}
```

自訂例外渲染器可透過 `request.inertia()` 渲染其他元件。路由處理器也可直接接收型別化的 `Inertia` 參數。

### 延遲屬性的錯誤 {#prop-errors}

可以失敗的屬性可以回傳 `openrust::Result<T>`。例外處理器產生例外頁面時保留原有的狀態碼和回應標頭。附加在錯誤上的診斷資訊用於報告和除錯。

```rust
use openrust::{
    Error, Result,
    inertia::{self, props, Page},
};

async fn load_report() -> Result<String> {
    Err(Error::new(410, std::io::Error::other("The report is archived."))
        .context("report lookup")
        .with_header("x-report-state", "archived"))
}

async fn archived_report() -> Page {
    inertia::render("Reports/Show", props! {
        report => inertia::try_lazy(load_report),
    })
}
```

## 重新導向與歷史記錄 {#inertia-navigation}

用 `inertia::location` 發起瀏覽器整頁跳轉。Inertia 請求收到 HTTP 409 及 `X-Inertia-Location`，一般瀏覽器請求收到 302。重新導向前呼叫 `clear_history`、`preserve_fragment` 和 `flash`，資料經 Web 工作階段傳到下一頁。`encrypt_history` 設定目前頁面的策略，頁面層級設定優先。在 `with_exceptions` 中呼叫 `exceptions.render_async::<TokenMismatch>(expired)`。Inertia 請求的 CSRF 權杖失效時，處理器會回傳 303，並在工作階段閃存一次性訊息。經 `Middleware::share` 把工作階段提示傳為 `props.status`。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Redirect, Request, Response, StatusCode, middleware::TokenMismatch},
    routing::RedirectOptions,
    support::facades::Redirect as RedirectFacade,
    inertia,
};

pub fn checkout() -> Result<Response, HttpError> {
    inertia::location("https://checkout.example/pay")
}

pub fn finish() -> Result<Redirect, HttpError> {
    inertia::clear_history()?;
    inertia::preserve_fragment()?;
    inertia::flash("notice", "saved")?;
    Ok(Redirect::to("/complete"))
}

pub fn expired<'a>(
    _: &'a TokenMismatch,
    request: &'a mut Request,
) -> HttpFuture<'a, Result<Option<Response>, HttpError>> {
    Box::pin(async move {
        if !request.headers().contains_key("x-inertia") {
            return Ok(None);
        }
        let options = RedirectOptions {
            status: StatusCode::SEE_OTHER,
            ..Default::default()
        };
        let redirect = RedirectFacade::back(request, Some("/complete"), options)?
            .with(request, "status", serde_json::json!("Please try again."))?;
        Ok(Some(redirect.into()))
    })
}
```

`Inertia::back()` 和 `back_with_errors()` 優先採用同源 `Referer`，其次使用工作階段記錄的上一頁，最後回到 `/`。OpenRust 將空的 `200` Inertia 回應轉換成重新導向時也遵循這個順序。

資源版本與根視圖使用同一份 Vite 建置清單。優先讀取標準路徑 `public/build/.vite/manifest.json`，其次讀取外掛路徑 `public/build/manifest.json`。正式環境重用已載入的清單直到重新啟動。設定 `APP_DEBUG=true` 後，重新建置清單會更新資源與版本，持有舊版本的用戶端收到整頁重新載入回應。

## Inertia DevTools {#inertia-devtools}

在 `.env` 設定 `INERTIA_DEVTOOLS_ENABLED=true` 並重新啟動應用程式。安裝 Inertia DevTools 瀏覽器擴充功能後，透過 `localhost` 或 `127.0.0.1` 開啟應用程式。記錄要求 `APP_ENV=local` 與回環連線。記錄器在記憶體中最多保留 128 筆記錄，有效期限為十分鐘。記錄包含已解析的頁面屬性、狀態碼與路由中繼資料，敏感屬性會隱去其值。記錄器省略請求本文與憑證標頭。

## 測試頁面 {#inertia-page-testing}

用 `response.assert_inertia()` 取得頁面並執行下列斷言。`scope`、`first` 和 `each` 可進入巢狀資料。作用域內預設檢查額外鍵，結尾使用 `etc()` 可允許其餘鍵。`load_deferred_groups` 重用原測試請求內容，只請求指定群組。

```rust
pub async fn assert_delivery(page: &openrust::inertia::AssertablePage) {
    page.component("Pages/Delivery")
        .has_any(&["records", "totals"])
        .scope("records", |records| {
            records
                .has_count_in("data", 1..=2)
                .contains("recent", 2)
                .each("data", |row| row.satisfies("id", |id: u64| id > 0).etc())
                .etc()
        })
        .first("records.data", |row| row.equals("title", "Arrival").etc())
        .deferred("summary", &["totals"])
        .deferred("sidebar", &["tasks"])
        .flash("ready", true)
        .has_flash("ready")
        .missing_flash("other");

    let deferred = page.load_deferred_groups(&["sidebar"]).await;
    deferred.equals("tasks", 2).missing("totals").missing("records");
}
```

## 伺服器端渲染 {#server-side-rendering}

設定 `INERTIA_SSR=true` 啟用伺服器端渲染。執行 `npm run dev` 後，只要 Vite 熱檔案存在，配接器就會請求開發伺服器的 `/__inertia_ssr`。若 WSL 漏掉掛載的 Windows 磁碟上的檔案變動，在 WSL 終端執行 `CHOKIDAR_USEPOLLING=1 npm run dev`。部署時執行 `npm run build:ssr` 產生 `public/build` 和 `bootstrap/ssr/app.js`，再與應用程式一起執行 `npm run ssr`。預設正式渲染端監聽 `127.0.0.1:13714`。缺少產物、無法連線至渲染端或渲染失敗時，自動回退至瀏覽器渲染頁面。

## 範圍 {#scope}

前端用戶端由應用程式自行安裝與設定，應用骨架尚未提供前端範本或安裝指令。框架已接入根視圖、共用與選用屬性、局部重新載入、版本協商、重新導向及工作階段暫存。
