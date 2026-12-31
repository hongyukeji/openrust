# 視圖

## 建立與呈現視圖

將視圖放在 `resources/views`。路由透過 `view` 回傳具名視圖。例如 `view("admin.profile", ())` 依照 `view.paths` 的目錄順序，在每個目錄尋找 `admin/profile.blade.html` 和 `admin/profile.html`。

### Jinja 視圖中的路由連結 {#jinja-route-links}

建置應用程式時向 Cargo 傳入 `--features minijinja`，即可將一般 `.html` 視圖當作 Jinja 範本呈現。未啟用時直接傳回一般 HTML 檔案原文。Blade 視圖使用 `.blade.html` 副檔名。

```html
<a href="{{ route('posts::show', post, tab='comments') }}">閱讀文章</a>
```

使用 `route:list` 顯示的完整 Rust 處理器路徑，也可以從 `::` 後開始寫後綴，例如 `articles::show`。位置引數依序填入預留位置，具名引數依名稱填入預留位置或加入查詢字串。映射使用自身的 `id`，或使用 `{post:slug}` 等預留位置指定的欄位。如果路徑比對到多個處理器，請指定更完整的模組路徑。輸出到 HTML 屬性時，範本會跳脫連結。

可以將整數視圖值直接傳給 `route('posts::show', post_id)`。無號整數在 `u64::MAX` 範圍內可保留 URL 中的全部位數。數值視圖資料也可參與範本運算。

### Jinja 範本助手 {#jinja-template-helpers}

使用 `url(path)` 或 `vendor_asset(namespace, path)` 產生連結，並用 `vite(...)`、`vite_react_refresh()`、`csp_nonce()` 和 `head()` 輸出頁面資源與中繼資料。

在啟動工作階段的 Web 路由中，`session(key)`、`csrf_token()` 和 `csrf_field()` 使用該請求的工作階段。`old(key, fallback)` 優先讀取 `with_input(...)` 明確傳入的值，其次讀取工作階段快閃資料。`error(field)` 傳回首則驗證訊息，使用 `error(field, form="login")` 讀取具名錯誤包。

直接回填表單用 `view("form", ()).with_input(&request)`，重新導向後回填用 `Redirect::back().with_input(&request)`。兩者都讀取已解析的輸入快照，並過濾密碼欄位和設定的排除項目。若尚未載入本文，先呼叫 `request.load_input().await?`。手動過濾的對應表請從 `view.with_input(map)` 遷移到 `view.with_input_map(map)`。

自訂引擎從 `template.data_layers().request["errors"]` 讀取預設表單欄位，從 `form_errors` 讀取所有表單。請將 `errors.default.email` 改為 `errors.email`。請求明確提供的資料優先於工作階段錯誤。郵件算繪不繼承請求的工作階段。

可以直接走訪 `errors.email` 或 `form_errors.login.email`。缺少欄位時傳回空清單，缺少表單時傳回空的錯誤對應表。讀取不存在的鍵不會改變計數或走訪順序。

MiniJinja 的 `old("items.0.code")` 和型別化 `Session::old` 逐層讀取物件和陣列。名為 `items.0.code` 的扁平鍵不能覆蓋巢狀值。檢視中缺少該路徑時，`old()` 先查詢工作階段，再使用預設值。

HTML 視圖會逸出一般值，`with_html(...)` 繫結的可信 HTML 會直接呈現。純文字郵件視圖依原文輸出值。使用 `view(...).fragment("summary")` 可單獨呈現具名區塊。

### 格式化日期、JavaScript 與屬性 {#jinja-formatting-helpers}

`date` 篩選器接受 ISO 時間戳記、本地日期時間、日期和 Unix 秒值。可傳入 strftime 格式及選用的 IANA 時區，例如 `created_at|date("%H:%M", tz="America/Chicago")`。相對日期使用 `for_humans`，簡寫使用 `compact_for_humans`。

使用 `value|js` 將資料編碼成可用於指令碼或引號包裹屬性的 JavaScript 運算式。對應的 Rust 函式是 `openrust::view::js(value)`。使用 `attributes(props).merge(class=["button", {"active": active}])` 合併屬性和條件類別。屬性包支援 `only`、`except`、`has` 和 `get`。

在正式模式下，MiniJinja 依應用程式、副檔名和輸出格式重用已編譯的範本。除錯模式會在下次呈現時讀取範本變更。每次呈現使用各自的工作階段、舊輸入和視圖資料。可透過 `with_views` 為其他副檔名註冊 `openrust::view::MiniJinja::new()`。

### 將檢視渲染為 HTML {#rendering-a-view-as-html}

在應用程式作用域內呼叫 `render()` 取得 `Html`。渲染會借用檢視，因此仍可重用或複製它。範本需要非同步的請求或授權輔助方法時，直接傳回 `View`。

```rust
use openrust::{
    http::{Html, HttpError},
    view::view,
};

async fn receipt_total() -> Result<Html, HttpError> {
    let receipt = view("receipt", ())
        .with("title", "Income & expenses")
        .fragment("total");

    Ok(receipt.render()?)
}
```

## 傳遞資料給視圖

使用 `with` 傳遞資料。[Blade 範本](./blade.md)可透過 `$name` 讀取該值。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register() -> Result<(), RoutingError> {
    Route::get("/hello", || view("greeting", ()).with("name", "James"))?;
    Ok(())
}
```

### 原生視圖值 {#native-view-values}

視圖資料使用 `ViewData`，它是依插入順序排列的 `ViewValue` 映射。數值經過陣列、引入視圖、版型、匿名和類別元件及已註冊指令回呼時，保留 `INF`、`-INF`、`NAN` 和負零。既有的 `serde_json::Value` 輸入用 `.into()` 轉換；先經 JSON 編碼變成 null 的數值無法恢復。

```rust
use openrust::view::{ViewData, ViewValue};

let mut data = ViewData::new();
data.insert("number".into(), f64::INFINITY.into());
data.insert("items".into(), vec![f64::NAN, -0.0].into());
data.insert("profile".into(), serde_json::json!({"name": "James"}).into());
let value = ViewValue::Object(data);
assert!(value.to_json().is_err());
```

`ViewValue::to_json()` 和 Serde 序列化會遞迴拒絕非有限數。在 JSON 邊界處理傳回的 `Result`；一般 Blade 回顯不經 JSON 編碼，可以渲染同一個值。

## 與所有視圖共用資料

使用應用程式建構器的 `with_views` 共用資料並登記範本目錄。套件可在 Provider 註冊時透過 `registrar.views()` 宣告預設值。應用程式宣告優先於 Provider 預設值，包括延遲載入的 Provider 註冊的預設值，個別視圖傳入的資料優先於共用值。

```rust
builder.with_views(|views, config| {
    views
        .share("app_name", config.get("app.name"))
        .namespace("reports", "resources/reports");
})
```

命名空間會從應用程式根目錄下的 `resources/reports` 尋找 `reports::summary`。啟用 `minijinja` feature 時，可用 `views.minijinja(|env| { ... })` 新增篩選器和函式。MiniJinja 先執行套件的環境回呼，再執行應用程式的環境回呼。延遲 Provider 註冊回呼後也遵循該順序。

### 自訂引擎與嵌入視圖 {#custom-engines-embedded-views}

實作 `openrust::view::Engine`，並在 `with_views` 或 `registrar.views()` 中呼叫 `views.engine("md", Markdown)`。使用 `template.source()?` 讀取範本並傳回 `Html`。視圖名稱省略副檔名時，查找器依註冊順序的反向順序嘗試。使用 `reports::monthly/summary.md` 這類路徑指定副檔名。

使用 `views.namespace("reports", openrust::embed!("resources/reports"))` 將目錄編譯至二進位檔。`resources/views/vendor/reports` 中的檔案優先。應用程式啟用除錯模式且原始目錄存在時，即時讀取原始目錄。啟用 MiniJinja 時，嵌入的 HTML 可以依命名空間名稱引用其他範本。

### 自訂引擎的資料與錯誤 {#custom-engine-context}

使用 `template.data()` 讀取合併值。`template.data_layers()` 分別提供應用程式預設值、請求資料、視圖資料與可信 HTML，後一層覆蓋前一層。請求包含工作階段時，可使用 `template.session()` 讀取。引擎可透過 `template.old_input()` 取得明確傳入的舊輸入，並使用 `template.is_plain_text()` 識別純文字郵件。產生 Markdown 郵件的文字版本時，可透過 `template.format()` 取得輸出格式。

傳回 `TemplateError::new(message, template.path()).line(number).contents(template.source()?)`，開發環境的錯誤頁面會顯示失敗行。原始碼可以來自嵌入範本。

## 視圖組合器

在服務提供者的 `boot` 方法中註冊組合器。它會在符合的視圖呈現前執行，視圖名稱可使用 `*` 萬用字元。需要在建立視圖時執行回呼，可以使用 `View::creator`。

```rust
use openrust::{support::facades::View, view::ViewResult};

fn configure_views() -> ViewResult<()> {
    View::share("site", "Example Site")?;
    View::composer("dashboard", |view| {
        view.data_mut().insert("title".into(), "Dashboard".into());
        Ok(())
    })
}
```

## 檢視契約 {#view-contracts}

使用 `View::contract()` 取得目前應用程式的檢視工廠，也可從容器解析 `dyn contracts::view::Factory`。檢視保留所屬工廠，更新資料後可以再次呈現。`make` 和 `file` 的檢視資料優先於合併資料。

```rust
use openrust::view::{ViewData, ViewResult};

fn render_card(factory: &dyn openrust::contracts::view::Factory) -> ViewResult<String> {
    let mut view = factory.make("contract_card", ViewData::new(), ViewData::new())?;
    view.with("title", "<card>".into());
    view.render()
}
```

使用 `file` 時，檔案須位於已設定的檢視目錄內。相對路徑依應用程式的檢視目錄順序查找。`add_namespace` 和 `replace_namespace` 管理命名空間目錄。工廠的 creator 和 composer 支援一組檢視名稱或萬用字元模式。明確指定的檔案支援 `.blade.html`、`.html` 或 `.css`。

Engine 契約要求明確提供檢視根目錄，用以限定檔案讀取範圍。契約呈現是同步的。在非同步處理器中，可將直接呈現交給阻塞執行緒，或傳回檢視並由框架呈現。

## 最佳化視圖

Blade 範本在首次使用時編譯。來源檔案變更後，Blade 編譯器會在 `view.compiled` 重新產生編譯成品，預設目錄為 `storage/framework/views`。可以使用 Artisan 預先編譯視圖或清除編譯成品。

```sh
./artisan view:cache
./artisan view:clear
```
## 條件與集合渲染

`View::render_when` 條件為真才渲染，`render_unless` 相反。`render_each(view, data, iterator, empty)` 接收鍵值對，把鍵公開為 `key`、值公開為指定迭代變數，再串接各項結果。空集合渲染空視圖，或直接傳回 `raw|` 後的文字。子視圖繼承共用資料，不自動繼承父視圖區域變數。`get_shared` 傳回擁有所有權的快照。啟動階段的 `share` 值作為預設值；請求或佇列作用域內的修改只影響該作用域，顯式視圖資料覆蓋共用同名鍵。
