# 路由

擴充套件可透過 `registrar.routing()` 追加 `web`、`api` 或未分組的 `routes`，也可以用 `assets` 掛載資源。套件路由檔案先於應用程式路由檔案執行。應用程式明確指定的 `api_prefix` 和 `health` 優先於套件預設值。應用程式明確指定的 `commands` 和 `channels` 路由檔案也優先於套件預設值。需要與應用程式命令並存的套件命令應透過 `registrar.commands()` 註冊。

在 `routes/web.rs` 宣告 Web 路由。框架將可變路由器傳給 `routes`。首頁與語言切換保留各自的名稱。

```rust
use openrust::routing::Router;

use crate::app::http::controllers::{
    home_controller::HomeController, locale_controller::LocaleController,
};

pub fn routes(route: &mut Router) {
    route.get("/", HomeController::index).name("home");
    route
        .post("/locale", LocaleController::store)
        .name("locale.store");
    route.fallback(async || openrust::abort(404));
}
```

預設應用已預留並註冊 `routes/api.rs` 與 `config/api.rs`，撰寫一般 API 不需要 Sanctum。需要 API 驗證時再執行 `./artisan install:api`，安裝 Sanctum 並向未修改的空 API 骨架加入受保護的 `/user`。既有業務路由預設保留，只有明確使用 `--force` 才覆寫；保留自訂路由檔案時，手動加入受保護入口。在 `routes/api.rs` 中定義 API 路由。應用程式從 `config/api.rs` 載入 `api.prefix`，並套用 `api` 中介軟體群組。未設定 `API_PREFIX` 時，前綴預設為 `/api`。在 `.env` 中設定 `API_PREFIX=api/admin` 可掛載至 `/api/admin`，設定 `API_PREFIX=` 可省略前綴。在 `with_routing` 中明確呼叫 `Routing::api_prefix(...)` 時，以該呼叫為準。 重複安裝時保留既有的 `config/api.rs`，包括使用 `--force` 時。

在 `routes/api.rs` 的 `pub fn routes(route: &mut Router)` 宣告 API 路由，路徑相對於 API 前綴。

`{id}` 表示必填參數。在末尾參數加上 `?` 即可省略，例如 `/profiles/{id?}/{tab?}` 或 `/report/{name}.{format?}`。使用 `request.route("id")` 讀取符合的值。省略參數時傳回 `None`，也可以用路由的 `defaults` 提供字串預設值。參數後面還有必填參數或固定文字時，仍須提供該參數。

用 `Route::r#where` 指定正規表示式，也可使用 `where_number`、`where_alpha`、`where_alpha_numeric`、`where_uuid`、`where_ulid` 或 `where_in`。在註冊路由前呼叫 `Router::pattern`，可替後續路由的同名參數設定限制。單一路由上的限制優先。`where_in` 將值接成正規表示式的替代分支，特殊字元保留原義。沒有明確限制的路由使用 Rust 的線性正規表示式引擎。明確限制使用 PCRE2，支援環視、具名反向參照和 `(*MARK:...)`。例如，`r"(?!admin\z)[a-z]+"` 排除 `admin`。比對使用 UTF-8 和 Unicode 字元屬性。無效表示式會使註冊失敗。執行時達到 PCRE2 的比對、深度或堆積記憶體上限時，視為未比對。在 `/paired/{id}/{tab?}` 中，將 `tab` 的限制設為 `r"\k<id>"`，即可要求傳入的 `tab` 與 `id` 相同。反向參照可指向同一路徑或同一網域名稱中的其他擷取群組。群組和全域限制的參照會在註冊路由時解析。

比對時以 UTF-8 對路徑執行百分號解碼，並忽略查詢字串。路由已登記請求方法時，無效路徑參數會傳回 404。無明確限制的路徑範本符合但請求方法未登記時，會傳回 405 和 `Allow`。自動 OPTIONS 會傳回 200 和同一份方法清單。應用可註冊全域中介層 `ValidatePathEncoding`，對無效路徑傳回 400。比對路由與檢查可用方法時都會套用限制。例如 `/profiles/{id?}` 是限制數字 ID 的 GET 路由時，`POST /profiles/7` 傳回 405 和 `Allow`。如果沒有其他路由符合該路徑，`POST /profiles/alice` 傳回 404。

`Router::get` 同時註冊 GET 和 HEAD。HEAD 保留回應狀態和標頭，傳送空的回應主體。未知路徑傳回 404。路徑存在但方法不受支援時傳回 405，並附帶 `Allow` 標頭。路徑存在且未明確註冊 OPTIONS 時，路由器傳回 200 並列出允許的方法。

## HTTP 方法

直接呼叫 `Router` 的一般 HTTP 方法、`on`、`redirect` 或 `fallback` 會傳回 `&mut Route`，可串接名稱與中介軟體。無效路徑、空方法清單或不支援的方法會使應用程式啟動失敗。`try_on` 可立即傳回註冊錯誤。

以下 `Route` 門面範例使用獨立的註冊作用域，門面方法仍傳回 `Result`。

```rust
use openrust::{http::Method, support::facades::Route};

Route::get("/users", UserController::index)?.name("users.index")?;
Route::post("/users", UserController::store)?;
Route::put("/users/{id}", UserController::replace)?;
Route::patch("/users/{id}", UserController::update)?;
Route::delete("/users/{id}", UserController::destroy)?;
Route::options("/users", UserController::options)?;
Route::query("/users/search", UserController::search)?;
Route::r#match(&[Method::PUT, Method::PATCH], "/profile", ProfileController::update)?;
Route::any("/callback", CallbackController::handle)?;
```

多個指定方法共用處理器時使用 `r#match`，集合包含 GET 時自動補充 HEAD。空集合回傳 `RoutingError::MissingMethods`。只有端點確實需要接受七種一般方法時才使用 `any`，集合依序為 GET、HEAD、POST、PUT、PATCH、DELETE、OPTIONS，不包含 TRACE 或 CONNECT。

同一網域內，HEAD 請求先選擇更具體的路徑。僅在路徑同等具體時，明確註冊的 HEAD 優先於 GET 自動提供的 HEAD。例如，`HEAD /reports/latest` 優先符合 `GET /reports/latest`，而非 `HEAD /reports/{year}`。

## 檢視路由

GET/HEAD 路由只傳回檢視時，使用 `Route::view`。前兩個參數是 URI 和檢視名稱。Rust 要求明確傳入第三個選項參數；`Default::default()` 表示空資料、狀態 200 和不附加標頭。

```rust
use openrust::{routing::ViewRouteOptions, support::facades::Route, view::ViewData};

Route::view("/preview", "welcome", Default::default())?;
Route::view("/hello/{name}", "welcome", ViewRouteOptions {
    data: ViewData::from_iter([("name".into(), "Taylor".into())]),
    ..Default::default()
})?;
```

範本放在 `resources/views`，例如 `welcome.blade.html`。路徑與網域擷取參數覆蓋 `data` 的同名值，隨後執行檢視建立器與組合器。用 `ViewRouteOptions` 的 `status` 和 `headers` 設定自訂回應。PHP 中在狀態參數位置傳標頭陣列的寫法，改用明確的 `headers` 欄位。參數名稱不要使用 `view`、`data`、`status` 或 `headers`。目前路由預設值只承載字串，不支援透過 `Route::defaults` 任意修改這四項型別化檢視設定；繫結模型物件也不會自動轉換為檢視資料。

用 `Route::view(uri, view, options)?.name("welcome")?;` 為檢視路由命名。 繪製使用目前應用程式的檢視工廠與中介軟體。範本不存在或建立器／組合器失敗時，沿用一般 HTTP 例外管線。

## 後備路由

在 `routes/web.rs` 中宣告後備路由，處理沒有一般路由符合的 GET 和 HEAD 請求。後備路由繼承目前群組的前綴、網域與中介軟體。一般路由的處理器傳回 404 時，請求隨即結束。

```rust
use openrust::support::facades::Route;

Route::fallback(NotFoundController::show)?;
```

一般路由優先。路徑有一般路由而方法不符時，傳回含 `Allow` 的 405，或自動回應 OPTIONS。路徑僅符合後備路由時，其他方法直接傳回 404，略過後備處理器及其路由中介軟體。符合的 GET 或 HEAD 後備路由優先於靜態檔案掛載。

註冊 API 路由檔案時，框架會為設定的 API 前綴加入預設 JSON 404 後備路由，前綴本身也受涵蓋。空前綴對應根範圍。在 API 路由檔案中宣告 `Route::fallback` 可以取代這條預設路由。API 路由錯誤預設傳回 JSON，應用程式明確設定的例外回應策略可以覆寫此格式。

用 `Route::fallback(handler)?.name("missing")?;` 為備援路由命名。 `Router::fallback` 傳回可變路由；`route.fallback()` 可標記既有路由，`route.set_fallback(false)` 取消標記。路由快取保持該優先順序。


處理器可以明確傳回另一條命名路由的回應。`respond_with_route` 使用同一個請求 URI 重新綁定目標路由、執行其路由中介軟體，並取代請求的目前路由參數與名稱；不會產生重新導向，也不會將請求 URI 改成目標路徑。

監聽 `openrust::routing::events::RouteMatched` 可以在路由中介軟體執行前觀察選中的路由。事件包含請求中繼資料、路由中繼資料及模型繫結前已解碼的路由參數。

已匹配的請求預設透過 `get_route_resolver()` 傳回目前路由的快照回呼，包含已經解析的模型繫結。應用程式可設定自訂解析器。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::Route,
};

fn show_missing(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(Route::respond_with_route("missing", request))
}
```

先按上文用 `Route::fallback(...)?.name("missing")?` 登記 `missing`，再將 `show_missing` 登記為處理器。Rust 明確借用可變請求；HTTP 核心透過應用容器提供共用的執行期路由器，每個請求保留獨立路由狀態。名稱不存在時傳回錯誤，渲染為 HTTP 500。直接使用 `Router` 時也提供同名方法。執行期路由器在 HTTP 啟動後可解析；路由註冊仍使用註冊作用域。

## 掛載靜態目錄

框架自動提供應用程式的 `public/` 目錄。預設將 `storage/app/public` 掛載至 `/storage`，無須修改 `routes/web.rs` 或建立符號連結。`/storage/private/local` 下的私有檔案需要有效簽章。

請求依序比對業務路由、最具體的儲存掛載、網站公開目錄、擴充套件資源及後備路由。若 `public/storage/photo.jpg` 和 `storage/app/public/photo.jpg` 同時存在，`/storage/photo.jpg` 僅由後者回應。掛載內檔案缺失或無權存取時傳回 404，不再查找網站目錄。

靜態檔案有可用的修改時間時，回應會帶上 `Last-Modified`。GET 或 HEAD 請求可將該值放入 `If-Modified-Since` 重新驗證檔案。檔案未修改時傳回 `304 Not Modified`，回應本文為空。

## 路由組裝

在 `bootstrap/app.rs` 使用 `with_routing(|routing, config| { … })`。服務提供者啟動後，框架以最終設定呼叫閉包一次。在閉包中呼叫 `routing.web(routes::web::routes)`、`routing.api(routes::api::routes)` 和 `routing.channels(routes::channels::routes)`，透過 `routing.health("/up")` 設定健康檢查。

`web`、`api` 和 `routes` 每次呼叫都會依宣告順序追加一個路由檔案。簽名 Webhook 等需要自行指定中介層的端點可使用 `Routing::routes`，它不附加預設路由群組或 API 前綴。請在路由檔案中設定端點驗簽。全域中介層仍會執行。

路由檔案可以接收 `&mut Router` 並直接註冊處理器。以下函式透過 `.api(api_routes)` 註冊。

```rust
use openrust::prelude::Router;

fn api_routes(router: &mut Router) {
    router.get("/status", || "ready");
}
```

既有的無參數註冊函式仍可使用 `Route` 門面。

## 健康檢查

`bootstrap/app.rs` 的 `health("/up")` 註冊健康端點。健康時回傳 200。HTML 頁面的標題顯示應用程式名稱，本文顯示「Application up」和從收到請求到算繪的時間。期望 JSON 的請求回傳 `{"status":"up"}`。HEAD 不傳送本文。

應用程式或擴充套件在同一路徑註冊 GET 或 HEAD 時，應用程式啟動會失敗。請調整健康檢查或衝突路由的路徑。POST 可以使用同一路徑。

健康路徑的 GET 和 HEAD 在通過請求路徑及來源驗證後，直接執行健康檢查。獨立程序在正常啟動時先初始化應用程式，再開啟 HTTP 監聽。啟動失敗時，程序會回報錯誤並結束。直接呼叫尚未就緒的 HTTP 核心會回傳 503。

```sh
curl -i http://localhost:8000/up
curl -i -H 'Accept: application/json' http://localhost:8000/up
```

端點會分派 `openrust::foundation::events::DiagnosingHealth`。可以註冊同步監聽器檢查資料庫或快取等相依服務。監聽器失敗時，框架回報錯誤並回傳 500，回應為「Application experiencing problems」頁面或 `{"status":"down"}`。除錯模式下由一般例外處理器算繪錯誤。健康頁面內建樣式。維護模式下仍可存取設定的健康路徑。

## 查看路由清單

使用 `route:list` 查看生效的路由，以 `--json` 輸出結構化結果。可依路徑、方法、名稱、網域、處理器或中介層篩選。`--except-path` 接收以逗號分隔的子字串。`--sort=definition` 保留註冊順序，`--reverse` 反轉結果。

整合測試以 `app.get(...).await` 啟動 HTTP 核心後，仍可用 `app.artisan(["route:list", "--json"]).await` 查詢同一應用程式的路由。

```sh
./artisan route:list --json --method=HEAD
```

用 `-v` 查看各路由宣告的中介層。用 `-vv` 展開中介層群組，依請求執行順序顯示型別名稱，並套用排除規則及保留別名參數。輸出範圍為路由中介層。使用 `--json` 時，`middleware` 維持陣列，`--middleware` 依目前詳細等級的內容篩選。

```sh
./artisan route:list -vv --json --middleware=SubstituteBindings
```

路由清單保留 `{post:slug}` 等繫結欄位、選用標記和 `{tenant}.example.test` 等網域樣板。文字和 JSON 輸出皆包含透過 `set_action` 登記的控制器動作。相同方法、網域和路徑的後一次註冊會取代前一次，即使繫結欄位不同。其他 HTTP 方法仍使用原路由。

```sh
./artisan route:list --domain=example.test --action=PostController --json
```

應用程式啟動後，可透過 `app.routes()` 查看組裝好的路由。`iter()` 遍歷路由表，`handled_by(handler)` 查找仍會分派給指定函式的路由。每筆記錄提供實際分派的 `methods`、含開頭斜線的 URI 樣板、`handler` 或直接目標描述，以及依執行順序排列的路由中介層型別名稱。後備路由列在末尾。Artisan 清單欄位可從 `./artisan route:list` 或 `Router::get_routes()` 讀取。

```rust
for route in app.routes().handled_by(show_report) {
    println!("{} {} {}", route.methods.join("|"), route.uri, route.handler);
}
```

在應用程式上下文中可用 `route!(show_report, 7)` 產生連結。已有明確的來源位址時，可呼叫 `app.routes().destination(HandlerId::of(show_report), 7.into_params(), origin)`，分別取得解析後的來源和已編碼的路徑，查詢字串包含在路徑中。使用此入口時匯入 `openrust::routing::HandlerId` 和 `openrust::url::RouteParams`。如果同一處理器註冊到了不同目標，呼叫會回傳歧義錯誤。

可從 Prelude 或 `openrust::url` 匯入 `route!`。重用參數時，可以將元組、具名陣列、向量或切片作為一個運算式傳入。`route!(show_report, parameters)?` 和 `redirect!(show_report, parameters)` 接收相同的參數集合。

使用網域名稱範本的路由會將產生的主機名稱轉為小寫，並採用傳入來源的通訊協定和明確指定的連接埠。路徑及查詢值保留原有大小寫。

## 路由快取 {#route-caching}

使用 `route:cache` 為部署後的應用程式產生比對索引。

```sh
./artisan route:cache
./artisan route:clear
```

快取依 HTTP 方法和路徑首段儲存候選項目。Rust 仍在啟動時註冊處理器、模型繫結和中介層。索引按註冊順序儲存候選項目。載入索引與否皆使用相同的路由比對優先順序。索引遺失、無法讀取或與目前路由結構不符時，使用一般比對。路由變更後重新執行 `route:cache`，用 `route:clear` 移除索引。

預設路徑為 `storage/framework/cache/routes.json`。用 `APP_ROUTES_CACHE` 指定絕對路徑或相對於應用程式根目錄的路徑。使用設定快取時，將這個值設為服務的程序環境變數，因為啟動時可能略過 `.env`。

啟動後，`get_cached_routes_path()` 回傳解析後的路徑，`routes_are_cached()` 表示這次啟動是否載入了有效索引。

## 路由參數

必要參數寫成 `{id}`，尾端的選用參數寫成 `{id?}`，預設值使用 `defaults` 設定。參數未符合限制時，繼續比對其他路由，均未比對成功則回傳 404。

非同步處理器可以透過 `Params<T>` 接收型別化路由參數，Prelude 也匯出了此型別。單一參數可使用一個值，多個參數可使用元組，依網域參數及路徑參數的順序讀取，也可以使用可反序列化的具名結構。選用區段用 `Option<T>` 表示。

使用 `request.route_as("site")?` 按名稱讀取型別化參數。如果網域和路徑都宣告 `site`，可以用 `(u64, u64)` 等元組讀取，網域值排在前面。純量型別要求恰好符合一個參數。參數值無法解析時回傳 404。

```rust
use openrust::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct ArchiveParams {
    year: u16,
    month: Option<u8>,
}

async fn archive(Params(params): Params<ArchiveParams>) -> String {
    format!("{}:{:?}", params.year, params.month)
}

fn register(router: &mut Router) {
    router.get("/archive/{year}/{month?}", archive);
}
```

值無法解析時，直接回傳 404。處理器宣告與路由不符時回傳 500，例如用單一值接收兩個參數，或缺少必要參數。如果處理器已有請求物件，可用 `request.route_as::<T>("year")?` 讀取單一參數，錯誤處理規則相同。

使用 `/files/{*path}` 這樣的尾端萬用字元擷取 URI 中剩餘的非空路徑，包括斜線。萬用字元應占用最後一個完整路徑區段，不能寫成選用參數或指定模型綁定欄位。

註冊時會拒絕以 `:` 或 `*` 開頭的路徑段。請將 `:id` 改為 `{id}`，將 `*path` 改為 `{*path}`。在 `{post:slug}` 中，繫結欄位須以 ASCII 字母或底線開頭，只能包含 ASCII 字母、數字和底線。參數名稱的 32 位元組限制只適用於 `post`，不適用於 `slug`。

```rust
use openrust::prelude::*;

async fn file(Params(path): Params<String>) -> String {
    path
}

fn register(router: &mut Router) {
    router.get("/files/{*path}", file);
}
```

用 `route!` 產生連結時，會逐段編碼值並保留分隔符號。傳入 `archive/../manual page` 會得到 `/files/archive/%2E%2E/manual%20page`。

同一個非同步處理器需要路由參數、應用程式服務和型別化設定時，可同時宣告 `Params<T>`、`Inject<S>` 和 `Section<C>`，依參數宣告順序解析。

```rust
use openrust::{
    config::Section,
    contracts::config::Repository,
    prelude::*,
};

async fn composed(
    repository: Inject<dyn Repository>,
    Params(id): Params<u64>,
    options: Section<RouteOptions>,
) -> String {
    let locale = repository.get("app.locale").unwrap();
    format!("{}:{id}:{}", options.label, locale.as_str().unwrap())
}
```

`RouteOptions` 是應用程式中實作了 `ConfigSection` 的型別，用於讀取處理器所需的設定區段。

### 編碼分隔符號 {#encoded-path-separators}

編碼成 `%2F` 的斜線保留在原路徑段內。下例的 `GET /documents/sales%2F2025` 將 `sales/2025` 傳給處理器。字面斜線分隔路徑段。參數只解碼一次，因此 `%252F` 得到文字 `%2F`。使用 `route!(document, "sales/2025")` 產生的連結保留參數邊界。

其他段含編碼斜線時，獨立參數約束仍然生效。下方第二條路由接受 `/collections/17/sales%2F2025`，非數字集合 ID 會被拒絕。PCRE 環視和反向參照可以讀取完整的解碼路徑，擷取的參數仍遵循原路徑段邊界。

```rust
use openrust::{routing::{Params, RoutingError}, support::facades::Route};

#[derive(serde::Deserialize)]
struct Document {
    key: String,
}

async fn document(Params(Document { key }): Params<Document>) -> String {
    key
}

pub fn register_documents() -> Result<(), RoutingError> {
    Route::get("/documents/{key}", document)?;
    Route::get(
        "/collections/{id}/{key}",
        |Params(Document { key }): Params<Document>| async move { key },
    )?
    .where_number("id")?;
    Ok(())
}
```

### 路由比對優先順序 {#route-specificity}

路由器依 HTTP 方法分別比對路徑。同一方法和網域內，固定路徑段優先於參數，參數優先於萬用字元。依照下方宣告，GET `/contacts/create` 符合 `/contacts/{id}`，POST `/contacts/create` 符合固定路徑。不受支援的方法會傳回 405 和 `Allow: GET, HEAD, POST`。自動 OPTIONS 傳回 200 和相同的方法清單。符合條件的網域路由優先於無網域路由。多個網域群組符合時，依各群組選中處理器的註冊順序決定結果。

```rust
use openrust::support::facades::Route;

Route::get("/contacts/{id}", || "contact")?;
Route::post("/contacts/create", || "created")?;
```

### 重複的路由定義 {#duplicate-route-definitions}

應用程式啟動時會拒絕 HTTP 方法、網域和註冊路徑樣板均相同的一般路由。行內繫結欄位（例如 `{ticket:slug}`）與 `{ticket}` 使用相同路徑，錯誤會提供兩處註冊位置。不同方法或網域可以使用相同的樣板。GET 隱含支援的 HEAD 可以與明確註冊的 HEAD 共存。同一群組、相同前綴的後備路由仍以較晚註冊者為準。

```rust
use openrust::{
    http::{Method, Response, StatusCode},
    routing::{Router, RoutingError},
};

fn register_tickets(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/tickets/{ticket}", || "ticket");
    router.try_on(&[Method::HEAD], "/tickets/{ticket}", || {
        Response::empty(StatusCode::NO_CONTENT)
    })?;
    router.post("/tickets/{ticket}", || "updated");
    Ok(())
}
```

### 尾部可選參數與共用路徑 {#optional-route-conflicts}

佔據完整尾部路徑區段的可選參數會同時檢查省略與提供該區段的路徑。例如 GET `/reports/{year?}` 已涵蓋 GET `/reports` 和 GET `/reports/{year}`。可以為後者單獨註冊 POST，該路徑會同時支援 GET、POST 和 GET 隱含支援的 HEAD。使用自訂 PCRE 約束的路由繼續採用原生樣式比對。

```rust
use openrust::routing::Router;

fn register_reports(router: &mut Router) {
    router.get("/reports/{year?}", || "report");
    router.post("/reports/{year}", || "saved");
}
```

### 共用路徑的參數名稱 {#route-parameter-shapes}

同一網域內，共用同一路徑的處理器應使用一致的參數名稱。例如，同時註冊未設定路由條件的 `/profiles/{id}` 和 `/profiles/{slug}` 會導致啟動失敗，即使 HTTP 方法不同。尾部可選區段展開後的路徑也會接受這項檢查。明確的參數條件仍可依比對值區分路由。

```rust
use openrust::routing::Router;

fn register_profiles(router: &mut Router) {
    router.get("/profiles/{id}", || "profile");
    router.post("/profiles/{id}", || "saved");
}
```

### 自訂請求抽取器 {#custom-request-extractors}

從請求標頭或請求擴充讀取值時實作 `FromRequestParts`。參數按簽章順序擷取，後面的抽取器可以讀取前面插入的擴充。讀取本文的參數實作 `FromRequest`，一個處理器最多接收一個，放在參數末尾。使用 `Request::body_bytes` 讀取本文會套用設定的大小限制。擷取錯誤由應用程式的例外轉譯器處理。 要讓自訂抽取器參與 Precognition，將 `FromRequest::VALIDATES` 設為 `true`。預驗證成功時回傳 204，並略過處理器動作。

```rust
use openrust::{
    http::{FromRequest, FromRequestParts, HttpError, Request, RequestParts},
    routing::Router,
};

struct Project(String);

impl FromRequestParts for Project {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        parts.headers.get("x-project")
            .and_then(|value| value.to_str().ok())
            .map(|value| Self(value.to_owned()))
            .ok_or(HttpError::InvalidRequest)
    }
}

struct Message(String);

impl FromRequest for Message {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let body = request.body_bytes().await?;
        String::from_utf8(body.to_vec()).map(Self).map_err(|_| HttpError::InvalidRequest)
    }
}

async fn store(Project(project): Project, Message(message): Message) -> String {
    format!("{project}: {message}")
}

fn register_messages(router: &mut Router) {
    router.post("/messages", store);
}
```

### Axum 抽取器 {#axum-extractors}

處理器可直接接收 `axum::extract::Query<T>`、`axum::Form<T>` 或 `axum::Json<T>`。表單和 JSON 本文參數放在最後。需要應用程式驗證訊息或 Web 表單錯誤袋時，使用框架的 `Query<T>` 和 `Valid<T>`。

對於 GET 請求，`Form<T>` 只解碼查詢字串。使用 `axum::extract::RawQuery` 取得目前 URI 中尚未解碼的查詢字串。將 `axum::extract::RawForm` 放在最後一個參數位置，可在 GET 請求中取得原始查詢位元組，在其他方法的請求中取得 URL 編碼的表單位元組。

讀取原始本文時，將 `axum::body::Bytes`、`bytes::BytesMut` 或 `String` 放在處理常式的最後一個參數位置。這些擷取都受應用程式請求本文上限約束。`BytesMut` 提供可修改的緩衝區。使用 `String` 時，無效 UTF-8 會傳回 Axum 的 400 拒絕回應。

若要逐幀讀取本文，請將 `axum::body::Body` 或 `axum::extract::Request` 放在最後一個參數位置。原生請求包含實際處理方法、目前的 URI、請求標頭、延伸資料及已比對的路徑參數。尚未讀取的本文會以串流交給處理常式，並套用實際生效的請求或路由上限。中介軟體已緩衝的本文會從請求快取交付。

```rust
use axum::{Form, extract::Query};

#[derive(serde::Deserialize)]
struct Page {
    page: u32,
}

#[derive(serde::Deserialize)]
struct Entry {
    title: String,
}

async fn submit(Query(page): Query<Page>, Form(entry): Form<Entry>) -> String {
    format!("{}: {}", page.page, entry.title)
}
```

在處理器中直接宣告 `axum::extract::Path<T>`，可將已比對的路徑參數讀取為單一值、元組或具名結構體。宣告 `Option<Path<T>>` 時，如果擷取器需要參數而路由沒有提供任何路徑參數，便得到 `None`。參數值轉換失敗時，應用程式的例外呈現器傳回 400，參數數量與處理器宣告不符時傳回 500。需要同時讀取網域和路徑參數時使用 `Params<T>`。

其他 Axum 擷取器可透過 `AxumParts<T>` 讀取請求中繼資料，或透過 `AxumBody<T>` 讀取本文。本文擷取使用現有的有界快取。轉接器保留 Axum 拒絕回應的原本狀態、標頭及本文。請求本文超限等擷取前的錯誤由應用程式的例外呈現器處理。在應用程式 Cargo 相依項目中加入框架使用的 Axum 版本。

處理常式可以直接宣告 `axum::extract::OriginalUri`、`axum::Extension<T>` 或 `Option<axum::Extension<T>>`。`OriginalUri` 保留外層 Axum 路由器移除掛載前綴前的路徑與查詢字串。選用延伸資料缺少時取得 `None`，必要延伸資料缺少時傳回 Axum 的 500 拒絕回應。

處理常式也可直接接收 `axum::http::{Method, Uri, Version, HeaderMap}` 和 `axum::extract::ConnectInfo<T>`。`Uri` 包含目前的請求目標。執行掛載 OpenRust 的 Axum 路由器時，可透過 `into_make_service_with_connect_info::<SocketAddr>()` 提供 TCP 對端位址。測試可注入 `axum::extract::connect_info::MockConnectInfo`。連線資訊缺少時，必要的 `ConnectInfo<T>` 會傳回 Axum 的 500 拒絕回應。

使用 `axum::http::request::Parts` 或 `axum::http::Extensions` 取得請求中繼資料的快照，兩者都包含實際比對的路徑參數。`axum::extract::NestedPath` 提供外層掛載前綴，缺少掛載時會傳回 Axum 的 500 拒絕回應。`axum::extract::State<T>` 接收實作 `axum::extract::FromRef<()>` 的型別。應用程式註冊的服務可透過框架的 `Inject<T>` 讀取。

處理常式也可以直接接收 `axum::extract::RawPathParams`，它按路由順序提供從請求路徑實際擷取並解碼的值。自訂 Axum 擷取器和路由中介軟體可以透過 Axum 的路徑擷取器讀取同一組值。直接使用 `Path<T>` 或 `Option<Path<T>>` 時還會套用路徑參數宣告的預設值。

處理常式可以直接宣告 `axum::extract::MatchedPath` 或 `Option<axum::extract::MatchedPath>`，讀取外層 Axum 路由的比對。缺少比對時，選用參數會取得 `None`，必要參數會傳回 Axum 的 500 拒絕回應。透過 `Request::current_route()` 讀取目前比對的 OpenRust 路由。

```rust
use axum::extract::Extension;
use openrust::{
    http::{AxumBody, AxumParts, RequestId},
    routing::Router,
};

async fn receive(
    AxumParts(Extension(id)): AxumParts<Extension<RequestId>>,
    AxumBody(message): AxumBody<String>,
) -> String {
    format!("{id}: {message}")
}

fn register_bridge(router: &mut Router) {
    router.post("/bridge", receive);
}
```

### 按值接收請求 {#owned-request}

將 `Request` 放在非同步處理常式的參數末尾，即可讀取本文和請求中繼資料。一般路由使用有大小限制的輸入快取。使用 `streaming_body(limit)` 設定的路由會把一次性本文串流交給處理常式。

```rust
use openrust::{http::{HttpError, Json, Request}, routing::{Params, RoutingError}, support::facades::Route};
use serde_json::{Value, json};

async fn save(Params(id): Params<u64>, mut request: Request) -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({"id": id, "message": request.input("message").await?})))
}

fn register_owned() -> Result<(), RoutingError> {
    Route::post("/owned/{id}", save)?;
    Ok(())
}
```

HTTP 管線保留自己的請求中繼資料，供處理常式返回後的中介軟體使用。處理常式可以透過 `request.session_mut()` 修改目前的 Web 工作階段，返回後由管線儲存。帶有借用工作階段的請求應在處理常式內使用。

### 診斷路由處理器 {#debug-handler}

為非同步函式加上 `#[debug_handler]`，可在函式定義處檢查簽名。編譯器會指出不支援的參數或回傳型別。讀取本文的擷取器應放在 `Params<T>` 等參數之後。如果函式持有不滿足 `Send` 的值跨過 `.await`，編譯器會指出該值和對應的等待位置。

```rust
use openrust::{http::Json, routing::{Params, debug_handler}};

#[debug_handler]
async fn store(Params(id): Params<u64>, Json(title): Json<String>) -> String {
    format!("{id}: {title}")
}
```

## 路由群組

群組共用 URI 前綴、名稱前綴、網域、中介層和限制。限定網域的路由應先於相同路徑的不限網域路由註冊。網域與路徑的預留位置都可透過 `request.route` 讀取。

鏈式設定路由群組，在群組回呼內使用門面宣告路由。GET 路由接受 HEAD，自動 OPTIONS 傳回相符路徑與網域所允許的方法。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register() -> Result<(), RoutingError> {
    Route::domain("{tenant}.example.test")
        .prefix("admin")
        .name("admin.")
        .r#where("id", "[0-9]+")?
        .group(|| {
            Route::get("/reports/{id?}", || view("welcome", ()))?
                .name("reports.show")?
                .defaults("id", "1")?;
            Ok(())
        })
}
```

接收顯式 Router 的路由檔案也可以透過 `prefix`、`domain` 或 `middleware` 開始鏈式設定群組。巢狀群組繼承外層的前綴和中介軟體，可以覆寫網域。

```rust
use openrust::routing::Router;

fn catalog(router: &mut Router) {
    router
        .prefix("/v1")
        .prefix("/catalog")
        .domain("example.test")
        .group(|router| {
            router.get("/status", || "catalog");
        })
}
```

需要依類型排除路由中介層時，在 `group` 前鏈式呼叫 `Router::without_middleware::<M>()`。巢狀路由以及從 `web` 或 `api` 繼承的路由中介層也會套用這項設定。單一路由使用 `without_middleware_type::<M>()`。仍可依名稱排除，全域中介層繼續執行。

```rust
use openrust::{
    foundation::http::middleware::PreventRequestForgery,
    routing::Router,
};

fn callbacks(router: &mut Router) {
    router
        .prefix("/callbacks")
        .without_middleware::<PreventRequestForgery>()
        .group(|router| {
            router.post("/provider", verify_callback);
        })
}
```

範例中的 `verify_callback` 由應用程式提供，負責驗證供應商的回呼簽章。

### 僅繼承外層屬性的群組 {#groups-inheriting-attributes}

只需繼承外層群組的屬性時，使用 `router.group(|router| { ... })`。若要新增前綴、網域或中介軟體，可使用鏈式設定。已有 `RouteGroup` 設定值時，用 `router.group_with(settings, register)` 傳入。註冊錯誤會傳給呼叫端。門面的明確設定入口仍為 `Route::group(settings, register)`。 需要在閉包內傳遞錯誤時，使用 `try_group` 並傳回 `Result<(), RoutingError>`。

```rust
use openrust::routing::Router;

fn register_report_routes(router: &mut Router) {
    router.prefix("/reports").group(|router| {
        router.group(|router| {
            router.get("/summary", || "summary");
        })
    })
}
```

## 讀取目前路由

路由中介層與處理器可用 `request.current_route()` 讀取比對的 URI 樣板、網域、處理器及有序參數。此方法傳回 `Option<&CurrentRoute>`，需要在請求借用結束後保留快照時可呼叫 `clone()`。直接檢視與重新導向路由的 `handler()` 會顯示目標。全域中介層在比對前執行，此時沒有目前路由。未比對到路由時也沒有目前路由。

```rust
if let Some(route) = request.current_route() {
    let uri = route.uri();
    let domain = route.domain();
    let post = route.param("post");
    let handled_by_comment = request.route_is(comment);
}
```

向 `route_is` 傳入原始處理器函式可依型別判斷。傳入 `&["posts.*"]` 這樣的模式清單，繼續依解析後的路由名稱比對。

## 跨來源資源共享（CORS）

在 `config/cors.rs` 中設定路徑、來源、方法和請求標頭。全域 `HandleCors` 中介軟體對路徑相符且帶有 `Access-Control-Request-Method` 的 `OPTIONS` 請求回傳空本文 HTTP 200。來源遭拒時，回應省略 `Access-Control-Allow-Origin`。預檢回應仍依設定處理允許的方法與請求標頭。CORS 策略也適用於路由回應，包括 404。

`HandleCors` 在轉交請求前檢查來源。即使路由會正規化請求標頭，回應也會依最初的檢查結果新增對應標頭。

未設定 `CORS_PATHS` 時，`cors.paths` 沿用預設路徑 `api/*` 和 `sanctum/csrf-cookie`。API 路由前綴與 CORS 路徑各自設定。若 API 掛載到 `/v1`，可設定 `CORS_PATHS=v1/*,sanctum/csrf-cookie` 為這些路徑啟用 CORS。設定 `CORS_PATHS=*` 可涵蓋所有路徑，設定 `CORS_PATHS=` 可停用 CORS。跨來源憑證預設關閉。路徑映射可按主機覆寫路徑，用數字字串鍵表示共用路徑。`allowed_origins_patterns` 使用 Rust 正規表示式引擎支援的模式。HTTP 核心在啟動時載入並驗證策略。 明確設定來源允許清單時，即使只有一個項目，請求的 `Origin` 也必須相符。帶憑證的回應只公開明確列出的回應標頭。

在 `with_middleware` 中呼叫 `middleware.skip_cors_when(|request| request.is("api/internal/*"));`，可在目前的應用程式中依請求略過 CORS。任一回呼傳回 `true` 時，`HandleCors` 將請求交給後續中介軟體並保留既有回應標頭。預檢 `OPTIONS` 同樣適用。

```bash
curl -i -X OPTIONS http://127.0.0.1:8000/api/example \
  -H 'Origin: https://example.com' \
  -H 'Access-Control-Request-Method: GET'
```

## 定義限流器

在服務提供者的 boot 階段註冊策略，再用 `middleware_name("throttle:uploads")` 附加到路由。用 `Limit::by` 劃分計數鍵，`response` 自訂拒絕回應，或用 `after` 選擇哪些回應消耗額度。拒絕回傳 HTTP 429，並附帶 `Retry-After`、`X-RateLimit-Reset`、`X-RateLimit-Limit` 和 `X-RateLimit-Remaining`。

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Limit},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, RoutingError},
    support::facades::{RateLimiter, Route},
};

fn register_limits() -> CacheResult<()> {
    RateLimiter::r#for("uploads", |_| Limit::per_minute(5))
}

fn routes() -> Result<(), RoutingError> {
    Route::group(RouteGroup::new(), |router| {
        router.get("/uploads", upload).middleware_name("throttle:uploads");
        Ok(())
    })
}

fn upload(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}
```

用 `middleware_name("throttle:30,0.5,uploads:")` 將額度設為每 30 秒 30 次。只寫 `throttle` 時預設每分鐘 60 次。`throttle:5|20,1,uploads:` 分別給訪客和已驗證使用者每分鐘 5 次和 20 次。訪客依路由宣告的網域和連線對端 IP 共用額度，已驗證請求依驗證識別碼共用額度。為不同規則設定不同的前綴即可分別計數。

使用 `throttle:5|upload_limit,1,uploads:` 可以從已驗證的使用者讀取 `upload_limit`，訪客仍使用固定配額。資料庫使用者提供器可讀取欄位。應用程式模型可透過 `Authenticatable::get_auth_attribute` 提供屬性，並委由 `Model::get_attribute_value` 套用存取器與型別轉換。配額接受有號 64 位元範圍內的非負數和數值字串。屬性缺失或非數字屬於設定錯誤。

### 使用 Redis 節流

在 `with_middleware` 中呼叫 `middleware.throttle_with_redis()`，讓命名和數字節流別名使用預設 Redis 連線。使用相同 Redis 連線設定和鍵前綴的程序共用配額。Redis 原子檢查並消耗各項額度。使用 `after` 的規則在回應回傳後計數。

使用[預設 Redis 叢集](../database/redis.md#clusters)時，同一命名策略的計數器位於同一雜湊槽，Redis 可以一起檢查和計數。不同命名策略可以使用不同的槽。從舊叢集鍵格式升級後，命名策略開啟新的計數視窗，舊計數器依原到期時間清除。

## 路由模型繫結

使用 `Route::model::<Post>("post")?` 在應用程式 Router 註冊顯式繫結。也可以透過 Router 回傳的路由呼叫 `.model::<Post>("post")?`，為該路由宣告模型參數。使用 `request.route_model::<Post>("post")` 讀取已解析的模型。模型缺失回傳 404，可透過 `missing` 自訂回應。

模型預設按主鍵查詢。可覆寫 `get_route_key_name` 使用 slug，也可為單條路由指定 `{post:slug}`。巢狀的自訂鍵透過前一個已繫結的模型限定查詢範圍。使用 `scope_bindings` 為預設鍵啟用作用域，或透過 `without_scoped_bindings` 關閉。子模型透過 `resolve_child_route_binding` 選擇型別化關聯。`with_trashed` 可包含軟刪除記錄。預設 `web` 和 `api` 群組在處理器前執行繫結。

使用 `Router::scope_bindings()` 讓整組透過父模型解析子模型，包括預設鍵綁定。巢狀群組可呼叫 `without_scoped_bindings()`，關閉預設鍵和自訂鍵的父模型作用域。單一路由明確設定時優先套用，同層路由保留自己的設定。

```rust
router.scope_bindings().prefix("/group-models").try_group(|router| {
    router
        .get("/accounts/{account}/posts/{post}", lookup)
        .model::<Account>("account")?
        .model::<Post>("post")?;
    Ok(())
})?;
```

### 宣告式模型作為處理器參數 {#declared-route-model}

使用 `#[model]` 宣告的模型可直接用作處理器參數。路由預留位置使用模型型別的 snake_case 名稱。預設使用主鍵，可用 `route_key = "slug"` 選擇另一宣告欄位，也可用 `{article:slug}` 為單條路由指定欄位。自訂鍵型別需要支援反序列化。

對於 `/sections/{section}/articles/{article:slug}`，路由可透過 `Section::articles` 在指定欄目下查找文章。路由依序嘗試父模型上按子預留位置複數命名的關聯、子模型上與父預留位置同名的關聯、父模型上唯一的關聯、子模型上唯一的關聯。同一側有多個關聯時，唯一未篩選的關聯優先於帶篩選的關聯。父記錄不存在或子記錄不符合所選關聯時回傳 404。關聯有歧義時回傳設定錯誤。如果兩個預留位置之間沒有可辨識的關聯，子模型使用自己的查詢。可用 `scope_bindings()` 為主鍵啟用作用範圍，或用 `without_scoped_bindings()` 關閉該路由的作用範圍。

```rust
use openrust::{model::model, route, routing::{Router, UrlResult}};

#[model(route_key = "slug")]
struct Article {
    id: i64,
    slug: String,
    title: String,
}

async fn show(article: Article) -> String {
    article.title
}

async fn show_by_id(article: Article) -> String {
    article.title
}

# fn routes(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
router.get("/articles/{article}", show);
router.get("/admin/articles/{article:id}", show_by_id);
# Ok(())
# }

# fn links(article: &Article) -> UrlResult<(String, String)> {
let public = route!(show, article)?;
let admin = route!(show_by_id, article)?;
# Ok((public, admin))
# }
```

可將模型值或參照直接傳給 `route!`、`redirect!` 和簽章 URL 函式。目標路由決定使用哪個值。像 `{article}` 這樣的預留位置使用模型的預設路由鍵，`{article:id}` 使用宣告的 `id` 欄位，也可使用 `#[column]` 指定的欄位別名。預留位置指定未知欄位或欄位型別不支援路由參數時，產生 URL 會回傳錯誤。

### 在處理器中查找記錄 {#looking-up-a-record}

應用記錄可實作 `RouteModel` 並宣告鍵的型別。`Bound<T>` 使用 `T::PARAMETER` 宣告的參數名稱。呼叫端指定參數名稱時，可用 `request.model::<T>("name").await?`。兩個入口在同一請求中共享已完成的查找，也可以重用明確繫結的記錄。鍵不合法或記錄不存在時回傳 404。路由宣告沒有對應參數會回傳設定錯誤。

```rust
use openrust::routing::Bound;

use crate::catalog::Product;

async fn show(Bound(product): Bound<Product>) -> String {
    product.name
}
```

## 重新導向路由 {#redirect-routes}

未指定協定與主機的重新導向範本在填入參數後，會將路徑開頭的多個斜線合併為一個。例如，`//files.example.test/archive` 會變成站內路徑 `/files.example.test/archive`。跨站跳轉請使用完整網址，例如 `https://files.example.test/archive`。

使用 `router.redirect(from, to)` 傳回 302，`router.permanent_redirect(from, to)` 傳回 301，或透過 `router.redirect_with_status(from, to, status)` 選擇其他支援的狀態。

```rust
router.redirect("/old/{id}", "/articles/{id}?from=archive");
router.permanent_redirect("/legacy/{*page}", "/guides/{*page}");
```

目的地的路徑、查詢及片段可以引用來源參數。缺少 `{name?}` 時，獨佔的選用路徑區段會省略，區段內、查詢及片段中的預留位置會變成空值。字面大括號寫成 <code v-pre>{{</code> 和 <code v-pre>}}</code>。目的地範本有誤時，路由註冊傳回錯誤。
