# URL 產生

依處理器產生 URL 時，萬用字元參數中的空路徑區段會保留。例如，給 `/files/{*path}` 傳入 `docs//user guide/`，產生的路徑為 `/files/docs//user%20guide/`，包含結尾的斜線。 透過 `Url::route` 依路由名稱產生時會保留中間的空路徑區段，並移除結尾斜線。

依處理器產生 URL 時，未填入預留位置的具名參數依原順序加入查詢字串，保留重複鍵與空值。例如，兩個 `tag` 的值分別為 `Some("a b+c")` 和 `None` 時，查詢字串為 `?tag=a+b%2Bc&tag=`。簽章連結也先依此規則編碼再簽章。

依處理器產生 URL 時，可以傳入任意 `RouteParam` 的參照，包括選用值與自訂純量。宣告式模型可直接傳 `&post`。若手寫型別只實作了 `UrlRoutable`，請將 `&post` 改為 `openrust::url::model(&post)`，保留目標預留位置（如 `{post:slug}`）指定的欄位。

參照和 `Some(model)` 會保留預留位置指定的欄位。例如 `{post:slug}` 使用模型的 `slug` 而非主鍵。傳入 `None` 可省略選用參數。

對於 `{tenant}.example.test`，請求 `AcME.example.test` 時取得的租戶名稱是 `acme`。處理器連結使用 `to_route_param()` 轉換網域參數，不做模型欄位投影。每個標籤不得為空，只能包含 ASCII 字母、數字、連字號或底線。

每個網域參數必須佔滿一個標籤。兩層子網域應寫成 `{region}.{tenant}.example.test`。即使為 `{tenant}` 設定 `.+` 限制，也不能符合 `a.b`。

路由路徑用雙大括號表示字面大括號。`/{{tag}}/item-{id}` 中只有 `id` 是預留位置。傳入 `id = 7` 和 `tag = "news"` 會產生 `/%7Btag%7D/item-7?tag=news`。

處理器連結先解析網域參數，再解析路徑參數。缺少必填值或略過選填參數後又傳入後續值時，產生連結的流程立即停止，不再轉換查詢參數。

處理器連結（包含簽章連結）會先依目標預留位置解析 `RouteParam`，再編碼。欄位選取失敗時停止產生 URL。額外的具名參數使用 `to_route_param()` 取值，並在查詢字串中保留原順序。

## 命名路由 URL

透過 `Url::route` 傳入路由名稱與有序參數。傳 `true` 取得絕對 URL，傳 `false` 取得路徑。`RouteParameter` 支援具名參數和位置參數。替換路由預留位置後剩餘的參數會加入查詢字串。

用 `RouteParameter::model("article", &article)?` 或 `RouteParameter::positional_model(&article)?` 傳入 Eloquent 模型。`{article:slug}` 透過 Eloquent 讀取 `slug`，套用對應存取器或型別轉換。未指定綁定欄位的預留位置使用模型的路由鍵。產生 URL 時借用模型，只讀取選中的欄位，無須查詢資料庫。必填欄位缺少時回傳 `UrlError::MissingParameter`，存取器或型別轉換失敗時回傳 `UrlError::ModelAttribute`。

```rust
use openrust::{
    database::eloquent::Model,
    routing::{RouteParameter, UrlResult},
    support::facades::Url,
};

fn article_link(article: &impl Model) -> UrlResult<String> {
    Url::route("article", &[RouteParameter::model("article", article)?], true)
}
```

## 依處理器產生 URL

使用 Prelude 的 `route!` 或 `url::route` 直接參照已登記的處理器。路由 URI 調整後，連結會隨登記位置更新。

```rust
use openrust::{prelude::*, url};

let archive_url = route!(archive, 2026, None::<u8>)?;
let month_url = url::route(archive, (2026_u16, 10_u8))?;
let report_url = route!(report, tenant = "acme", id = 7, "utm-source" = "reports")?;
```

位置參數先填入網域，再填入路徑。必要參數或網域標籤要明確傳入。尾端的選用參數可以省略或傳入 `None`。額外的具名參數會成為查詢字串。

傳入模型參照會使用模型的路由鍵，或 `{post:slug}` 這類預留位置指定的欄位。自訂型別可實作 `url::RouteParam`。處理器未登記、對應不同網域或路徑、位置參數過多，或省略前面的選用參數卻為後面的參數賦值時，URL 產生會回傳錯誤。

## 簽名 URL

使用 `Url::signed_route` 產生長期連結，或使用 `Url::temporary_signed_route` 和 `SystemTime` 設定到期時間。在目的路由掛載與簽名模式對應的 `signed` 或 `signed:relative` 中介軟體。遭竄改或已到期的連結會傳回 HTTP 403。簽名依設定原樣使用 `APP_KEY`，輪替時可以透過 `APP_PREVIOUS_KEYS` 保留舊連結。

依處理器產生簽章連結時，使用 `url::signed_route` 或 `url::temporary_signed_route`。暫時連結接受可轉換為 `Moment` 的值，包括 `SystemTime`、`Duration` 和匯入 `openrust::time::ToSpan` 後的 `30.minutes()`。簽章涵蓋絕對來源、路徑和查詢字串。`signature` 與 `expires` 是保留參數名稱。到期時間在填入路徑後附加至查詢字串。

具名參數含 `signature` 或 `expires` 時，產生器會在查找處理器或轉換自訂參數前回傳 `UrlError::ReservedSignatureParameter`。

```rust
use std::time::Duration;
use openrust::url;

let link = url::signed_route(secured, [("id", 7), ("z", 2), ("a", 1)])?;
let temporary = url::temporary_signed_route(secured, Duration::from_secs(60), 9)?;
```

### 在請求上驗證簽名 {#validating-signed-route-requests}

使用 `request.has_valid_signature()` 驗證依處理器產生的絕對簽章連結。為路由掛載 `openrust::http::middleware::ValidateSignature` 可統一驗證簽章。依路由忽略參數可使用 `ValidateSignature::ignore(["utm_source"])`，應用程式層級忽略參數透過逗號分隔的 `APP_SIGNED_URL_IGNORE` 設定，也適用於請求實例方法。中介軟體會回傳 HTTP 403，例外處理器可辨識 `openrust::url::InvalidSignature::Incorrect` 或 `Expired`。

```rust
use openrust::http::{HttpError, HttpFuture, Request, Response, StatusCode};

fn unsubscribe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !request.has_valid_signature() {
            return Ok(Response::empty(StatusCode::FORBIDDEN));
        }
        Response::json(StatusCode::OK, request.query("email")?)
    })
}
```

驗證具名路由連結時可使用 `try_has_valid_signature(true)` 或 `has_valid_relative_signature()`。

用 `has_valid_signature_while_ignoring(&["page", "order"], true)` 或 `has_valid_relative_signature_while_ignoring(&["page", "order"])` 允許指定查詢鍵變更。被忽略的值不受簽名保護。簽名只涵蓋 URL，不涵蓋 JSON 或表單本文：即使是 GET 請求，也應透過 `request.query(...)` 讀取已簽名值；`input(...)` 可能讀到本文中未簽名的覆寫值。

## 請求 URL 與資源 URL

`Url` Facade 在 HTTP 請求內產生連結時，依序使用明確設定的 `APP_URL`、目前請求的通訊協定與主機、從監聽設定推導出的 `app.url`。Artisan 直接使用 `app.url`。監聽位址的回退規則請參閱[設定](../getting-started/configuration.md)。`Url::asset` 支援 `ASSET_URL`。一般 URL 可使用 `Url::to`、`Url::current` 和 `Url::query`。

`Url::current()` 傳回移除查詢字串的目前 URL。`Url::full()` 傳回移除尾斜線、查詢字串正規化後的完整 URL。`Url::previous(request, fallback)` 依序使用同源 Referer、上一個工作階段 URL 和備用位址。`Url::previous_path(request, fallback)` 只傳回路徑，並移除應用程式的基礎路徑和尾端斜線。在 Web 路由中，`request.session()?.previous_route()` 傳回上次記錄的路由名稱。`previous_uri()` 在有上一個 URL 時傳回解析後的 `openrust::support::Uri`。

### 由路徑產生 URL {#joining-a-url-path}

`url::to` 使用目前請求的通訊協定、主機和連接埠。在 Artisan 或其他沒有請求的已啟動應用範圍中使用 `app.url`。它移除路徑首尾斜線並保留查詢字串。絕對 URL、通訊協定相對 URL 和片段參照直接回傳。用 `url::encode_segment` 編碼單一路徑區段。

```rust
use openrust::url;

let about = url::to("/about/?lang=en");
let segment = url::encode_segment("sales/2025");
```

### 套件資源 URL {#package-asset-urls}

在請求或已啟動的應用程式作用域中，用 `url::vendor_asset` 產生已註冊命名空間的資源 URL。HTTP 使用請求來源，Artisan 使用 `APP_URL`。已註冊檔案用 `?id=` 攜帶內容雜湊。檔案或命名空間不存在時，產生的 URL 不帶版本。

```rust
let stylesheet = openrust::url::vendor_asset("theme", "css/site.css");
```

Blade 中呼叫同一個輔助函式。

```blade
{{ vendor_asset('theme', 'css/site.css') }}
```

註冊方式和服務順序見[編譯嵌入的套件資源](../digging-deeper/packages.md#compiled-package-assets)。

## 請求層級的 URL 預設值 {#default-values}

在產生連結前呼叫 `Url::defaults`，通常放在路由中介層。多次呼叫會合併目前請求的預設值，後續請求各自使用獨立的預設值。明確傳入的具名和位置參數可覆寫預設值。使用自訂繫結欄位時，指定如 `"article:slug"` 的鍵。預設值也適用於動作 URL、簽章連結和路由重新導向。在 Artisan 中，可用 `Url::generator()?.with_defaults(...)` 為單一產生器設定預設值，再匯入 `openrust::contracts::routing::UrlGenerator` 呼叫產生器方法。

```rust
use openrust::{http::Request, routing::UrlResult, support::facades::Url};

fn articles_url(request: &mut Request, locale: &str) -> UrlResult<String> {
    Url::defaults(request, &[("locale", locale)]);
    Url::route("articles.index", &[], true)
}
```

## 控制器動作 URL {#urls-for-controller-actions}

註冊 Rust 處理常式時為路由設定穩定的動作識別碼。用 `Url::action` 產生 URL，用 `Redirect::action` 重新導向。參數規則與命名路由相同。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteParameter, Router, RoutingError},
    support::facades::Url,
};

const SHOW: &str = "ArticleController@show";

fn show(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}

fn register(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/articles/{article}", show).set_action(SHOW)?;
    Ok(())
}

fn article_url() -> Result<String, openrust::routing::UrlError> {
    Url::action(SHOW, &[RouteParameter::named("article", "42")], true)
}
```

網域路由優先，同類生效路由中取第一筆註冊。Rust 註冊編譯好的處理常式，因此明確宣告動作識別碼。
## 產生策略

複製請求的 `UrlGenerator` 後，可呼叫 `force_scheme`、`force_https`、`force_root_url`、`format_host_using`、`format_path_using`。這些方法需要該產生器的可變借用，不修改其他請求的策略。傳入 `None` 清除強制協定或根位址。格式化器作用於產生路徑和具名路由，包括簽章位址；驗證簽章時使用產生時相同的絕對或相對模式。信任代理需另行設定，使請求來源使用預期的轉送網域和協定。


## 資源來源與預設參數

透過 `UrlGenerator::use_origin(Some(root))` 覆蓋產生 URL 的來源，傳入 `None` 恢復請求或設定來源。`use_asset_origin(Some(root))` 覆蓋資源來源，`None` 清除資源來源（包括設定的 CDN）。這些修改屬於目前產生器實例及其複本。`secure_asset(path)` 要求 HTTPS，但保留明確的資源來源。`asset_from(root, path, secure)` 使用自訂根位址，通訊協定採用目前請求或強制通訊協定。`get_default_parameters()` 讀取命名預設參數。`Url` Facade 同樣提供 `secure_asset`、`asset_from` 和 `get_default_parameters`。

`Url::full()` 移除路徑尾斜線，並正規化查詢字串（排序鍵和統一編碼），與 `request.full_url()` 一致。根網址有查詢時保留 `/?`，無查詢時不保留尾斜線。

## 查詢過濾與過期連結

請求實例與門面亦接受 `SignatureQueryFilter::Predicate(&callback)`，回呼決定忽略哪些查詢鍵，其值不受簽章保護。原有陣列、切片及 Vec 寫法保留。在 `bootstrap/app.rs` 註冊例外渲染器即可自訂無效簽章回應；回傳 None 使用預設回退。

```rust
use openrust::{http::{HttpError, Request, Response, StatusCode}, routing::SignatureQueryFilter};

fn valid_link(request: &Request) -> Result<bool, HttpError> {
    let ignore = |key: &str| key == "page" || key.starts_with("tracking_");
    request.has_valid_signature_while_ignoring(SignatureQueryFilter::Predicate(&ignore), true)
}

fn exceptions(exceptions: &mut openrust::foundation::configuration::Exceptions) {
    exceptions.render::<HttpError>(|error, _| {
        matches!(error, HttpError::InvalidSignature)
            .then(|| Response::empty(StatusCode::FORBIDDEN))
    });
}
```

## URL 預設值與中介軟體優先級 {#url-defaults-middleware-priority}

在 `with_middleware` 中，以設定預設值的中介軟體型別呼叫此函式，並照常將中介軟體註冊到路由或群組；相對優先級不會自動註冊中介軟體。`prepend_to_priority_list` 插入最早命中的型別之前，`append_to_priority_list` 插入最晚命中的型別之後。目標不存在時附加，已存在的型別不重複加入。相對項目在 `priority(...)` 之後裝配，不依賴設定呼叫順序。

```rust
use std::any::TypeId;
use openrust::{
    contracts::http::Middleware,
    foundation::configuration,
    routing::middleware::SubstituteBindings,
};

fn prioritize_url_defaults<T: Middleware + 'static>(middleware: &mut configuration::Middleware) {
    middleware.prepend_to_priority_list(
        [TypeId::of::<SubstituteBindings>()],
        TypeId::of::<T>(),
    );
}
```

## 鏈式 URI 物件 {#fluent-uri-objects}

`Uri::to`、`route`、`action`、`signed_route` 和 `temporary_signed_route` 復用同一 URL 服務及請求預設值。元件方法傳回新值並驗證修改的元件，不改變原 URI；可用 `with_scheme`、`with_host`、`with_port`、`with_path`、`with_query` 和 `with_fragment` 組合。

```rust
use openrust::{routing::RouteParameter, support::Uri};

fn article_uri() -> Result<Uri, Box<dyn std::error::Error + Send + Sync>> {
    Ok(Uri::route("article", &[RouteParameter::named("article", "42")], false)?
        .with_query(&serde_json::json!({"sort": "new"}))?
        .with_fragment("part")?)
}
```
