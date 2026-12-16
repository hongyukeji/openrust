# HTTP 請求

## 請求標頭 {#request-headers}

用 `request.header("X-Trace")` 或傳入 `HeaderName` 讀取首個可見 ASCII 值。缺少請求標頭、名稱無效或首個值含非 ASCII 字元時會回傳 `None`。用 `has_header` 檢查是否存在，用 `headers()` 讀取完整對應。`bearer_token()` 從不區分大小寫的 Bearer 方案後擷取非空權杖。若要按 UTF-8 讀取並由核心將無效名稱或無效 UTF-8 轉為 HTTP 400，可用 `try_header` 或 `try_bearer_token`。

用 `headers_mut()` 修改後續處理使用的請求標頭。它會重新讀取快取的媒體偏好、語言和原始 Cookie。應用程式繼續使用已解析的代理狀態和已解密的 Cookie。

```rust
use axum::http::HeaderValue;
use openrust::http::{HttpError, Json, Request};
use serde_json::{Value, json};

async fn request_info(mut request: Request) -> Result<Json<Value>, HttpError> {
    request.headers_mut().insert("x-source", HeaderValue::from_static("guide"));
    Ok(Json(json!({
        "source": request.header("x-source"),
        "origin": request.origin(),

`host()` 回傳生效的主機名稱，保留原始拼寫並去掉連接埠。IPv6 字面位址保留方括號。缺少有效主機資訊時回傳 `localhost`。需要小寫且去掉尾端點號的應用程式主機名稱時使用 `get_host()?`，需要包含非預設連接埠時使用 `http_host()?`。
        "prefetch": request.prefetch(),
    })))
}
```

### 瀏覽器語言偏好 {#language-preferences}

`request.get_languages()` 依權重由高到低傳回有效的 `Accept-Language` 範圍，同權保留輸入順序。標籤使用 BCP 47，例如 `en-US`、`zh-Hant`；`*` 保留為萬用字元。多個同名請求標頭合併處理，重複標籤保留最高有效權重。無效標籤、非法或重複的權重參數、`q=0` 項目會被忽略；權重必須介於 0 到 1，最多三位小數。沒有有效範圍時傳回空清單。

```rust,ignore
let languages = request.get_languages();
let preferred = request.get_preferred_language(Some(&["en", "fr-FR"]))?;
```

`get_preferred_language` 依請求偏好逐一比對有序候選：先完整標籤，再語言／文字體系／地區組合及基礎語言。萬用字元或沒有相符項目時選擇首個候選。傳入 `None` 或空候選時，傳回請求的首選範圍，沒有則為 `None`。候選使用其他語言介面相同的 BCP 47 驗證；任意候選無效都會傳回翻譯錯誤，即使前面的候選已相符。傳回值是 `Result` 包裝的獨立 `Option<String>`。 這是偏好選擇助手，不會自動傳回 406；忽略的 `q=0` 項目不形成永久排除清單，沒有相符項目時仍使用有序候選的首項。

這兩個方法始終讀取標準 `Accept-Language`，不受 `app.locale_header` 影響，不改變應用程式語言，也不依中文地區推斷文字體系。業務、翻譯與頁面需要目前實際語言時使用 `App::current_locale()?`。全域 `SetLocale` 另按配置來源選擇語言，更換其標頭不會改變 Request 標準方法；可透過 `middleware.set_locale(...)` 覆寫候選或關閉辨識，見[應用程式語言協商](../digging-deeper/localization.md#locale-header)。標準解析結果依請求快取，透過 `parts_mut()` 修改標頭時失效；自訂協商標頭共用解析器，但不使用該標準標頭快取。

## 請求路徑、主機和 URL {#request-path-host-and-method}

請求和受信任代理提供的主機名稱只接受 ASCII 字母、數字、點、底線和連字號，IPv6 位址須用方括號包裹。明確指定的連接埠須為一至五位十進位數字，且不能超出 `u16` 範圍。受信任代理的 `X-Forwarded-Port` 還須非零。

`path()` 傳回保留斜線與路由掛載前綴的原始編碼路徑。用 `trimmed_path()` 讀取移除兩端斜線的應用程式路徑，或用 `decoded_path()` 進一步進行百分號解碼。`segments()` 和從 1 開始的 `segment(index)` 讀取解碼後的應用程式路徑區段。`is(pattern)` 比對解碼後的應用程式路徑，`resembles(pattern)` 比對原始編碼路徑並忽略兩端斜線。`route_is(&["reports.*"])` 比對目前的路由名稱，`is_method("GET")` 檢查生效的 HTTP 方法。

`origin()` 傳回生效的通訊協定和主機，並保留明確指定的連接埠。`url()` 加上原始編碼路徑，`full_url()` 也保留原始查詢字串的順序和編碼，兩者皆傳回 `String`。需要包含可信代理基底路徑及正規化查詢的應用程式 URL 時，使用 `normalized_url()?` 和 `normalized_full_url()?`。請求門面、Blade 請求輔助函式與 `full_url_is(patterns)?` 使用這種應用程式 URL。簽名驗證使用原始請求目標。

`resembles` 的模式可寫成可讀路徑。`resembles("café/*")` 比對 `/caf%C3%A9/menu`，模式中已有的百分號編碼會原樣保留。

### 建構查詢 URL {#building-query-urls}

傳入有序鍵值對可新增或取代查詢參數，傳入原始參數名稱清單可移除參數。兩種呼叫均傳回 `String`。

```rust
use openrust::http::{Json, Request};
use serde_json::{Value, json};

async fn query_links(request: Request) -> Json<Value> {
    let sorted = request.full_url_with_query([("sort", "name"), ("dir", "asc")]);
    let second_page = request.full_url_with_query([("page", 2)]);
    let first_page = request.full_url_without_query(["page", "filters"]);

    Json(json!({"sorted": sorted, "second_page": second_page, "first_page": first_page}))
}
```

比對範圍是名稱相同的參數及其方括號子項。其餘參數保留原有順序和重複項。例如移除 `filters` 會移除 `filters[role]`，並保留 `filters.role`。這些呼叫保留生效的來源位址、可信代理基底路徑和結尾斜線。既有 JSON 物件和借用切片寫法繼續使用正規化的查詢參數，移除時支援點路徑。

## 取得輸入

### 取得全部輸入 {#retrieving-all-input-data}

用 `request.all().await?` 一起讀取一般輸入和上傳檔案。`RequestValue` 表示 JSON 純量、帶整數或字串鍵的有序集合，以及型別化的 `UploadedFile`。

輸入樹中的 JSON 數字使用 `RequestValue::Number`。例如，`input.get("items.0.amount").and_then(RequestValue::as_number)` 回傳 `InputNumber`，透過 `as_str()` 可讀取原有精度、尾端零和指數寫法。查詢參數和表單文字保留字串型別。對 `RequestValue` 做窮舉比對時，需要處理 `Number` 分支。

一般輸入與上傳檔案同名時，優先使用一般輸入，明確的 null 也優先。巢狀集合保留兩邊各自獨有的欄位。上傳檔案仍可從檔案集合讀取。

用 `request.all_only(&["items.1.photo", "name"]).await?` 依路徑選取欄位，缺少的欄位保留為 null。用 `request.keys().await?` 依序列出一般輸入鍵和檔案鍵。兩邊都提供的鍵會出現兩次。

### 取得單一輸入值 {#retrieving-an-input-value}

欄位名稱可直接傳入，既有 `Some(key)` 和 `None` 呼叫仍可使用。預設值分別用 `request.input_or("name", "訪客").await?`、`request.query_or("page", "1")?` 和 `request.post_or("name", "訪客").await?`。`input_or` 保留明確的 null；`query_or`、`post_or` 在缺少值或 null 時使用預設值。空字串、零和 false 均保留。解析錯誤仍向上傳遞。讀取查詢參數優先用 `query`，不另加意義重疊的 `get` 別名。

```rust
let name = request.string_or("name", "訪客").await?;
let page = request.integer_or("page", 1).await?;
let remember = request.boolean("remember").await?;
let keyword = request.query_or("keyword", "")?;
let title = request.post_or("title", "").await?;
```

用 `request.query("key")` 讀取精確的頂層查詢鍵。用 `request.input("team.name").await` 讀取巢狀輸入，傳入 `None` 可讀取整組輸入。JSON 和表單的頂層欄位優先於查詢參數。只讀取 JSON 本文時使用 `request.json`。

用 `request.post(None).await?` 讀取本文參數集合，或用 `request.post("name").await?` 讀取精確的頂層鍵。JSON 請求會讀取解碼後的本文。查詢參數和 multipart 上傳物件各自透過獨立集合讀取。明確的 null 在完整集合中保留，依名稱讀取該值時回傳 `None`。

用 `request.fluent(Some("user")).await?` 將一組一般輸入包裝為獨立的 `Fluent` 屬性集合。傳入 `None` 可包裝全部一般輸入，欄位缺少或為 null 時可用 `fluent_or("user", default)` 提供預設屬性集合。純量無法建構屬性集合，會回傳 HTTP 400。用 `fluent_only(&["user.name", "document"]).await?` 取得保留上傳物件的獨立型別化快照。用 `get` 讀取路徑，用 `value` 讀取精確的頂層鍵。

用 `scope("user")` 取得獨立的子屬性集合。純量和檔案以索引 `0` 包裝。用 `set("user.name", RequestValue::Value(serde_json::json!("Ada")))?` 修改型別化屬性集合。萬用字元路徑會更新現有成員，原請求的輸入不受影響。

OpenRust 成功讀取一般本文後會保留原始位元組。一般本文預設上限為 2 MiB，框架 multipart 解析器處理上傳時預設為 16 MiB。直接讀取 multipart 的原始位元組仍受一般本文上限約束。框架將上傳檔案串流寫入暫存儲存空間，欄位名稱、文字值和檔案中繼資料計入一般本文額度。每個表單部分的標頭最多 16 KiB。上傳的原始位元組超出一般額度時，仍可透過檔案與表單介面讀取解析結果。輸入無效傳回 400，超量傳回 413。

請求緩衝區在收到資料區塊時複製位元組。multipart 預讀僅複製檢查範圍內的資料，正式解析時依原順序重播本文。

### 請求邊界 {#request-boundaries}

路徑經百分號解碼後若不是有效 UTF-8，路由器在執行路由中介層及處理器前回傳 HTTP 404。需要回傳 HTTP 400 時，可在全域中介層堆疊前置 `openrust::http::middleware::ValidatePathEncoding`。宣告的 `Content-Length` 超過設定上限時，框架在讀取本文前回傳 HTTP 413。明確設定 `APP_REQUEST_BODY_LIMIT` 後，該位元組數同時覆寫兩項應用程式預設值。可用 `LimitBody` 或 `LimitUploads` 分別覆寫。串流路由沿用明確指定的串流上限。專案隨附的 Nginx 設定預設為 16 MiB，提高經代理的請求上限時需同步調整 `client_max_body_size`。

HTTP 中介層或傳輸包裝器回報本文超限時，框架傳回 HTTP 413。請求本文讀取逾時傳回 HTTP 408，其他本文讀取失敗傳回 HTTP 400。

`APP_REQUEST_FIELD_LIMIT` 預設為 1024，分別限制查詢字串、URL 編碼表單和 multipart 表單中的欄位數。multipart 檔案部分計入欄位數。設定 `APP_REQUEST_MULTIPART_TEXT_LIMIT` 可為每個 multipart 文字部分另加位元組上限。超出上限會傳回 HTTP 413。對應的應用程式設定鍵為 `app.request_field_limit` 和 `app.request_multipart_text_limit`。

### 請求診斷 {#request-diagnostics}

`format!("{request:?}")` 顯示方法、路徑、請求標頭及已取得的輸入。它遮蔽 `Cookie`、`Authorization` 和 `Proxy-Authorization`，以及標準密碼鍵與驗證辨識的密碼欄位。查詢參數只顯示在輸入快照中。格式化使用已有的本文快取，未讀取的本文會保留原狀。`RequestHandled::payload` 的診斷快照也會遮蔽密碼。應用程式明確呼叫 `request.input(...)` 仍能讀取提交值。

### 型別化查詢參數 {#query-string-input}

可從 `openrust::http::Query` 或 Prelude 匯入型別化查詢擷取器。

用 `#[openrust::query]` 宣告查詢型別，在處理器中接收 `Query<T>`。它只讀取 URL 查詢字串。同一個處理器仍可接收路由參數與型別化本文。

```rust
use openrust::prelude::*;

#[openrust::query]
#[serde(deny_unknown_fields)]
struct Search {
    #[validate(min_length(2))]
    q: String,
    store: u32,

    #[default = 1]
    #[serde(alias = "p")]
    page: u32,
}

async fn index(Query(search): Query<Search>) -> String {
    format!("{}: store {}, page {}", search.q, search.store, search.page)
}
```

必填參數缺少、為空白或無效時回傳 400。`Option<T>`、`#[default]`、`#[default = 運算式]` 或 `#[serde(default)]` 提供備用值。空白或無效值使用備用值，其他有效值繼續保留。已有請求實例時，使用 `request.query_as::<T>().await?`。

請求 `?q=x&store=invalid&page=unknown` 時，400 回應同時包含 `q` 的長度錯誤和 `store` 的解碼錯誤。無效的 `page` 使用預設值。

型別化查詢的請求診斷會遮蔽使用 `Password` 型別或密碼驗證規則的欄位及其確認欄位。框架將舊輸入暫存到工作階段時也會移除這些欄位。

在獨立的 Axum 路由器中，`Query<T>` 會將目前請求部件交給驗證規則。處理器可在它之後繼續擷取本文。

Rust 欄位名稱以底線開頭時，也可用 `#[default = 運算式]` 設定查詢預設值，並透過 Serde 指定查詢參數名稱。

使用 `#[serde(deny_unknown_fields)]` 後，`?q=rust&store=2&extra=` 會回傳 400，並指出未知參數 `extra`。已宣告參數的空值仍使用對應的預設值。

有預設值的查詢參數同時使用主名稱和別名送出時，該欄位使用預設值。例如 `page=2&p=3` 會使用第 1 頁。

### 型別化 JSON 本文 {#typed-json-bodies}

用 `Json<T>` 作為處理器的最後一個參數，解析 JSON 本文。回傳 `Json(value)` 即可送出 JSON 回應。路由參數和注入的服務可以放在本文參數前面。

```rust
use openrust::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct Post {
    title: String,
    published: bool,
}

async fn store(Json(post): Json<Post>) -> Json<Post> {
    Json(post)
}
```

`Json<T>` 接受 `application/json` 和以 `+json` 結尾的媒體型別。JSON 本文缺少或語法無效會回傳 400，大小超出上限會回傳 413，媒體型別不支援會回傳 415。本文與 `T` 不相符時會回傳 422，並依欄位路徑回報可定位的解碼錯誤。例如送出 `{"title":false}` 時，會回報 `title` 型別錯誤及缺少 `published` 欄位。

處理器按值接收 `Request` 時，可以用 `request.json::<T>()?` 將已緩衝的原始本文解碼為物件、陣列或純量。HTTP 輸入正規化作用於根物件。借用請求的中介軟體可以先呼叫 `load_input().await?`，也可以用 `json_as::<T>().await?` 一次讀取並解碼。依點路徑查找欄位時，使用 `json_field(Some("items.0.sku")).await?`。

同步方法接受 `FromInput` 型別，包括內建純量、輸入型別的集合，以及透過 `#[openrust::input]` 或 `#[derive(Deserialize, Validate)]` 宣告的 DTO。解碼時會執行 DTO 宣告的欄位轉換。請求診斷會遮蔽已宣告的密碼及其確認欄位，其他欄位解碼失敗時同樣適用。僅實作 Serde `Deserialize` 的 DTO 可使用 `json_as::<T>().await?`。

型別化 `Password` 最多接受 72 個 UTF-8 位元組。超出上限時回傳 422，依送出的欄位路徑回報錯誤，並可同時回報其他欄位的解碼錯誤。根物件包含巢狀容器的確認欄位時，診斷會遮蔽確認值中對應的密碼。如果確認值的結構無法定位密碼，則遮蔽整個確認值。 自訂 Serde 欄位解碼器讀取 `Password` 時，請求會用實際送出的 JSON 鍵回報錯誤和遮蔽內容，即使 DTO 最終將結果存為其他型別。

#### JSON 十進位數字 {#decimal-json-numbers}

`Decimal` 欄位保留送出的數字原文，包括小數尾零和超出有限浮點範圍的指數。`request.json_as::<T>()` 也支援這種解碼。`f64` 欄位仍要求有限數值。

```rust
use openrust::{http::Json, numeric::Decimal};
use serde::Deserialize;

#[derive(Deserialize)]
struct Price {
    amount: Decimal,
}

async fn quote(Json(price): Json<Price>) -> Json<Decimal> {
    Json(price.amount)
}
```

### 型別化輸入

用 `request.integer("page").await?`、`request.float("price").await?`、`request.boolean("remember").await?` 或 `request.string("name").await?` 讀取。缺少值時分別使用 `0`、`0.0`、`false` 和空字串。自訂預設值用 `integer_or("page", 1)`、`float_or("price", 1.25)`、`boolean_or("remember", true)` 或 `string_or("name", "訪客")`，再加 `.await?`。明確的 null 不會被一般預設值取代，而是依原有規則轉換。

嚴格轉換用 `integer_strict("value", 42)`、`float_strict("value", 1.25)`、`boolean_strict("value", true)` 或 `string_strict("label", "fallback")`。缺少值或型別無效時採用預設值；嚴格模式不是表單驗證，不會因此回傳 422。點號路徑和輸入優先順序保持不變。`str`、`str_or`、`str_strict` 分別是對應字串方法的同義入口。

缺少值時使用預設值。啟用嚴格模式後，無效值也使用預設值。例如，`"01"` 無法讀作嚴格整數，但可以讀作浮點數。關閉嚴格模式後，數值依 PHP 強制轉換，可讀取字串開頭的數字部分。布林讀取忽略大小寫，識別 `1`、`true`、`on`、`yes` 為真，`0`、`false`、`off`、`no` 為假。寬鬆模式下無法識別的布林輸入會傳回 false。正文格式錯誤仍會傳回輸入錯誤。

使用 `request.string_strict("label", "fallback").await?.trim()` 取得可鏈式操作的字串，`request.str` 是同義入口。嚴格模式接受文字和數字。`request.array(Some("items")).await?` 保留清單和關聯物件，將純量包成單項清單，缺少值或 null 時傳回空清單。`request.collect` 傳回保留原始鍵的集合。傳入 `None` 可讀取整組輸入。

實作 `BackedEnum`，並以 `String` 或 `i64` 為 backing 型別。用 `request.r#enum::<Stage>("stage", None).await?` 讀取單項，用 `request.enums::<Stage>("list").await?` 讀取集合。集合保留原始鍵和重複項目，略過未知 case。單項遇到未知 case 時採用給定的預設值。無法轉換的 backing 型別會傳回 HTTP 400。

使用 `request.date("when", None, None).await?` 依應用程式時區解析日期。以 `request.date("formatted", Some("!d/m/Y H:i:s.u"), Some("Asia/Tokyo")).await?` 指定 PHP 格式和時區。缺少值、null 和空白時傳回 `None`，日期無效時傳回 HTTP 400。解析結果保留實際時區和微秒。

測試中，`TestApp::travel_to` 和凍結時間方法會為相對日期及格式中省略的欄位提供參考時刻。例如，`tomorrow` 從所用時區的凍結日期計算。格式以 `!` 開頭時，省略的欄位會重設。詳見[控制測試時間](../testing/mocking.md#interacting-with-time)。

使用 `request.interval("duration", None).await?` 讀取 ISO 8601 區間或 `2 hours 30 minutes` 等表示式。欄位以指定單位提供數值時，使用 `request.interval("seconds", Some("second")).await?`。結果保留日曆分量和微秒，明確傳入的 90 秒仍屬於秒分量。缺少輸入或只有空白時傳回 `None`，區間或單位無效時傳回 HTTP 400。

### 透過動態屬性讀取輸入 {#retrieving-input-via-dynamic-properties}

用 `request.field("name").await?` 執行框架動態請求屬性的查找順序。先讀取合併後的輸入和檔案，明確的 null 也算命中。欄位缺少時檢查目前比對路由的同名繫結模型或原始參數。比對 `RequestField::RouteModel(model)` 後用 `model.downcast::<T>()` 讀取繫結模型。一般欄位、上傳檔案和原始路由參數使用 `RequestField::Value`。

### 取得部分輸入 {#retrieving-a-portion-of-the-input-data}

用 `request.only(&["user.name", "document"]).await?` 從一般輸入和上傳檔案中選取欄位。缺少的路徑會略過，明確的 null 和型別化檔案會保留。`request.except(&["document"]).await?` 移除欄位並保留其餘數字鍵。用 `array_only` 或 `collect_only` 將選取欄位讀為型別化陣列或集合。

## Request 門面 {#request-facade}

無請求參數的路由回呼可直接使用 `openrust::support::facades::Request`。門面借用目前的原始請求，讀寫同一份輸入、上傳、使用者與 Session，不會提前消費或複製請求本文。

```rust
use openrust::{http::HttpError, support::facades::{Request, Route}};
use serde_json::json;

Route::post("/profile", || async {
    let name = Request::input("name").await?;
    Request::merge(json!({"verified": true})).await?;
    Ok::<_, HttpError>(json!({"name": name}))
})?;
```

不需要請求參數的控制器動作以 `ControllerDispatcher::without_request(Controller::show)` 註冊，回傳型別仍為 `HttpFuture<'_, Result<T, HttpError>>`；動作及其服務可直接使用門面。明確接收 `&mut http::Request` 的處理器已獨佔借用請求，可使用實例；呼叫使用門面的服務前，以 `request.with_container(async { /* 呼叫服務 */ }).await` 借出請求，完成或取消後自動還原。在 `RequestHandle::with_mut`／`with_async` 回呼內，使用收到的請求，不要再次借用門面。

| 功能 | 入口範例 |
| --- | --- |
| 中繼資料與 URL | `method`、`uri`、`path`、`header`、`full_url`、`get_port` |
| 輸入與上傳 | `input`、`all`、`only`、`file`、`all_files`、`merge`、`replace` |
| 型別化輸入 | `integer`、`string`、`r#enum`、`date`、`interval`、`clamp` |
| 內容協商 | `accepts`、`prefers`、`get_format`、`get_preferred_format` |
| 工作階段與快閃 | `session`、`old`、`flash`、`flash_only`、`flush` |
| 使用者與路由 | `user`、`route`、`route_parameter`、`get_user_resolver`、`set_user_resolver`、`set_route_resolver` |
| 驗證與簽章 | `validate`、`validate_with_bag`、`has_valid_signature` |
| 擴充 | `r#macro`、`mixin`、`has_macro`、`flush_macros`、`call` |

`session(|store| ...)`／`get_session(|store| ...)` 在一次安全借用內存取 Store，引用不得離開回呼。`route()` 回傳可擁有的 `ResolvedRoute`，包含名稱、中繼資料、參數及模型繫結；具名參數或模型用 `route_parameter(name)`。`UserResolver`／`RouteResolver` 為明確型別的請求級回呼。使用者解析器接收可變請求與可選 Guard，回傳非同步 `HttpFuture<AuthResult<...>>`，可等待業務查詢。`set_json` 僅接受物件或陣列，驗證失敗時保留原輸入。條件輸入回呼在分支未選中時回傳 `None`，並先釋放內部借用再執行業務回呼。

在 HTTP 請求中，`get_user_resolver()` 會傳回請求自訂解析器或目前應用程式的使用者解析器。使用內建解析器時，傳入 `None` 可使用該請求選定的守衛。

`instance()` 及 `Facade::get_facade_root()` 回傳 `RequestHandle`，以 `with`、`with_mut`、`with_async` 存取實例；句柄可在同一 HTTP 請求的多次借用之間重用，包括建構注入，但僅在請求被借出時可存取；HTTP 請求結束後失效。容器的 `request` 名稱與 `RequestHandle` 型別也解析到目前句柄，不跨請求快取。`Facade::swap(Arc::new(RequestHandle::from_request(request)))` 替換目前借用的請求，供明確重建或測試使用，不會改動其他請求的容器繫結。

`get_payload()` 讀取表單或 JSON 載荷，不混入 URL 查詢參數；`get_content()` 回傳受大小限制的原始位元組。`uri()` 回傳完整的 `support::Uri`，傳輸層原始 URI 則由請求實例的 `uri()` 讀取。請求語言設定使用 BCP 47，獨立於 `App::set_locale`；格式擴充也按請求隔離。`dump` 輸出選定資料；`dd` 透過 HTTP 例外結束目前回應，不退出伺服器程序。

### 原生服務的設定與建構邊界 {#request-facade-native-boundaries}

PHP 程序全域設定不複製成並行請求共用的可變靜態狀態，對應入口如下：

| 原機制 | OpenRust 入口 |
| --- | --- |
| 全域變數擷取、全域工廠及回寫全域變數 | 伺服器明確提供 `http::Request<Body>` 給 `Request::capture`／`create`／`create_from_base`；自訂工廠使用一般函式或閉包，不讀寫 PHP 全域變數 |
| 從框架請求建構 | `create_from` 轉移框架請求所有權，保留輸入快取、上傳及 Session |
| 複製／重新初始化 | `duplicate().await` 匯出獨立的 `http::Request<Bytes>` 傳輸快照；`initialize(native_request)` 替換目前借用的請求。快照保留原始本文，不複製後續輸入覆寫、Session、路由模型或中介軟體狀態，不能視為完整框架請求複本；需要原狀態時使用句柄 |
| 可信代理及主機的程序級設定與讀取 | 在 `bootstrap/app.rs` 的 `with_middleware` 中持有並設定 `trust_proxies`／`trust_hosts`，或使用既有 `trustedproxy` 設定；不新增全域 Request 靜態開關 |
| 方法覆寫設定 | 在裝配回呼外以 `MethodOverride::new(parameter, allowed)` 建構並檢查策略，再呼叫 `middleware.method_override(policy)`；`None` 允許現有安全規則下的目標方法，空清單關閉全部覆寫。`parameter=false` 只關閉 `_method`，允許清單也限制覆寫標頭。GET、HEAD、CONNECT、TRACE 不可加入允許清單 |

`get_http_method_parameter_override()` 與 `get_allowed_http_method_override()` 讀取目前應用的有效策略，在路由比對前套用，不會跨應用洩漏。沒有 CGI 入口的原生服務中，`get_script_name()` 為空字串，基礎路徑來自可信代理前綴。`server(key)` 回傳明確的傳輸中繼資料，`REMOTE_ADDR` 保留原始連線地址，客戶端地址使用 `ip()`。

全域預設策略允許 PUT、PATCH 和 DELETE。可透過 `MethodOverride::new` 明確設定應用程式所需的目標方法。

在 multipart 表單中，把隱藏的 `_method` 欄位放在第一個檔案欄位前。路由比對前只探測有限的本文前綴，正常解析時重播已讀位元組。方法覆寫標頭仍優先。表單本文超過路由比對前的讀取上限時，可以透過標頭或查詢參數覆寫方法。

## 用戶端 IP 位址 {#request-ip-address}

`request.ip()` 回傳第一個解析出的用戶端 `IpAddr`，傳輸層未提供對端位址時回傳 `0.0.0.0`。IPv4 對應的 IPv6 位址按 IPv4 回傳。需要用 `None` 表示缺少對端位址時，使用 `request.get_client_ip()`。用 `request.ips()` 讀取位址鏈。設定受信任代理後，位址鏈會略過受信任節點，從最近的未受信任位址開始。若所有節點都受信任，則只包含鏈中的第一個受信任位址。見[受信任代理設定](#configuring-trusted-proxies)。

在目前 HTTP 請求內的控制器和服務中，也可以透過 IP 門面讀取：

```rust
use openrust::support::facades::Request;

let ip = Request::ip()?;   // Option<std::net::IpAddr>
let ips = Request::ips()?; // Vec<std::net::IpAddr>
```

`Request::get_client_ip()` 和 `Request::get_client_ips()` 提供對應的 IP 入口，請求實例也提供這兩個別名。它們讀取 HTTP 核心依受信任代理原則解析的連線資訊。HTTP 請求缺少傳輸位址時回傳 `None`／空清單；不在目前 HTTP 請求內時，門面回傳 `BindingResolutionError::FacadeNotSet`。獨立啟動的工作不會繼承此上下文，背景工作需要的位址應明確傳入。其他入口與借用邊界見 [Request 門面](#request-facade)。

## 內容協商 {#content-negotiation}

用 `request.acceptable_types()` 讀取所有 `Accept` 請求標頭中允許的媒體類型，按品質權重排序，排除 `q=0` 的項目。相同權重保留用戶端宣告順序。

用 `accepts` 檢查接受的媒體類型或副檔名，用 `prefers` 從候選中選擇。缺少該請求標頭或候選皆不相符時，`prefers` 傳回 `None`。

```rust
use axum::http::{HeaderValue, header};
use openrust::http::{Body, Request, Response, StatusCode};

async fn guide(request: Request) -> Response {
    let (mime, body) = match request.prefers(&["text/html", "text/markdown"]) {
        Some("text/markdown") => ("text/markdown", "# Installation"),
        _ => ("text/html", "<h1>Installation</h1>"),
    };
    Response::new((StatusCode::OK, Body::from(body)))
        .header(header::CONTENT_TYPE, HeaderValue::from_static(mime))
}
```

`wants_json()` 和 `wants_markdown()` 檢查第一個允許的媒體類型。請求命中透過 `Routing::api` 註冊的路由，或首選類型為 JSON 時，`expects_json()` 傳回真。未帶有 `X-Inertia` 的 XMLHttpRequest，在沒有可接受類型或首選萬用字元時也會傳回真。`is_json()` 檢查請求本文的 `Content-Type`。

相容入口 `get_acceptable_content_types()` 和 `format(...)` 繼續使用第一個 `Accept` 請求標頭。相容清單保留媒體參數和 `q=0` 的項目。依用戶端權重選擇回應時使用 `acceptable_types()` 和 `prefers`。

### 原生 HTTP 請求 {#native-http-requests}

HTTP 服務將原生請求交給 `Kernel::handle_transport`，由它呼叫 `Request::from_http` 建立框架請求。信任代理處理和方法覆寫在這次請求的生命週期內執行。

使用 `Request::from_http(native)` 和 `request.into_http()` 在框架與原生 HTTP 中介軟體之間移交同一個請求。往返轉換保留已解析的輸入、上傳檔案和請求擴充。`load_input().await?` 在設定的本文限制內讀取輸入。重複呼叫和原生 HTTP 往返後的讀取會沿用解析結果，並繼續檢查目前的本文限制。`content()` 讀取已快取的原始位元組，multipart 請求傳回 `None`。中介軟體改寫 `Content-Type` 後，已讀取本文的分類保持穩定。已解析的 multipart 資料和上傳檔案控制代碼透過請求擴充移交。 往返轉換適用於本文和請求目標維持原樣的請求。路由綁定、工作階段借用等應用程式生命週期狀態由原框架請求持有。

`uri()` 和 `original_uri()` 傳回原始請求目標，保留 Axum 掛載前綴和原始查詢字串。`effective_uri()` 傳回用於應用程式路由的 URI，其來源由可信代理策略決定。

```rust
use openrust::http::{Body, HttpError, Request};

async fn hand_off(
    native: axum::http::Request<Body>,
) -> Result<axum::http::Request<Body>, HttpError> {
    let mut request = Request::from_http(native);
    request.load_input().await?;
    request.extensions_mut().insert(42_u32);
    Ok(request.into_http())
}
```

使用 `extension::<T>()` 和 `extensions_mut()` 讀取和附加型別化中繼資料，`id()` 讀取 HTTP 核心指派的請求識別碼。在路由中可用 `request.to_http_request().await?` 建立獨立的原生副本，框架請求仍可讀取本文。一般傳輸轉換仍可使用 `From` 和 `Into`。

轉換後的請求攜帶傳輸 URI 和 `method()` 傳回的生效方法，包含方法覆寫後的結果。用 `get_real_method()` 讀取原始方法。`version()` 和 `extensions()` 讀取對應的傳輸中繼資料。

傳回原生型別的寫法見[原生 HTTP 回應](./responses.md#native-http-responses)。

### 檢查輸入是否存在 {#input-presence}

用 `request.has(&["profile.name"]).await?` 檢查鍵是否存在，明確設為 `null` 的鍵也算存在。用 `has_any` 檢查任一鍵，用 `missing` 檢查是否有鍵缺少。這些檢查也識別上傳檔案。

用 `filled`、`is_not_filled` 和 `any_filled` 檢查輸入值。缺少的值、`null` 和空白字串視為空。布林值、零和空陣列視為已填寫。只有上傳檔案的欄位可用 `has_file` 檢查。

用 `when_has`、`when_filled` 或 `when_missing` 在條件成立時執行非同步回呼。`when_has` 和 `when_filled` 將合併後的欄位作為 `Option<RequestValue>` 傳給回呼。比對 `RequestValue::File(file)` 即可操作上傳檔案。回呼執行時回傳 `Some(result)`，可用 `unwrap_or_else` 提供預設結果。

### 合併額外輸入 {#merging-additional-input}

用 `request.merge(serde_json::json!({"profile.name": "Ada"})).await?` 按點路徑設定輸入。`merge_if_missing` 保留請求已有的鍵，包括明確的 `null`、查詢後備值和上傳檔案。用 `replace` 傳入物件或陣列可取代目前的輸入來源。

JSON 請求更新 JSON 輸入。非 JSON 的 GET 或 HEAD 更新查詢資料。其他請求更新表單輸入，並繼續使用查詢後備值。這些方法保留原始 URI、原始本文和上傳檔案。

## 舊輸入 {#old-input}

在使用工作階段中介層的路由中，用 `request.flash().await?` 儲存目前輸入，供下一次請求讀取。用 `request.flash_only(&["profile.name", "page"]).await?` 選取欄位，或用 `request.flash_except(&["password", "password_confirmation"]).await?` 排除欄位。欄位選擇支援點路徑。上傳檔案保存在檔案資料中。

`flash`、`flash_only` 和 `flash_except` 在選取輸入後會移除密碼欄位、驗證器標記的敏感欄位和 `dont_flash` 指定的路徑。明確選取欄位不能覆寫這些排除規則。

用 `request.old(Some("profile.name"))` 讀取舊輸入的一個欄位，或用 `request.old(None)` 取得整份資料。先比對字面鍵，再解析點路徑。明確空值保留為 `Some(Value::Null)`，缺少時可用 `Option` 方法提供預設值。

用 `request.flush()?` 將舊輸入替換為空。工作階段內的其他值仍可讀取。舊輸入在下一次請求結束後過期。

## Cookie {#cookies}

用 `request.cookie("theme")` 依字面名稱讀取第一個可用值，回傳 `Option<String>`，空 Cookie 會回傳 `Some(String::new())`。使用 `EncryptCookies` 的路由會解密受保護的 Cookie 並略過無效值。需要應用程式 Cookie 集合時使用 `request.cookie_input(None)?`，依鍵讀取用 `request.cookie_input(Some("theme"))?`，檢查集合中是否有該鍵用 `request.has_cookie("theme")?`。

啟用 `EncryptCookies` 後，受保護的 Cookie 會在進入處理器前解密並驗證。驗證失敗時，整個集合仍保留該鍵，其值為 null。依名稱讀取會傳回 `None`，呼叫端可用 `Option` 提供預設值。

## 輸入修剪與正規化 {#input-trimming-and-normalization}

全域中介層先修剪查詢、JSON 與表單中的字串，再把空字串轉為 `null`。頂層 `current_password`、`password` 與 `password_confirmation` 略過修剪，其中的空字串仍會轉為 `null`。原始 URI、本文及上傳檔案仍可讀取。

在 `bootstrap/app.rs` 設定欄位模式，或為特定請求略過某一層中介層：

```rust
.with_middleware(|middleware, _| {
    middleware
        .trim_strings(["rows.*.secret"])
        .skip_trim_strings_when(|request| request.is("hooks/*"))
        .convert_empty_strings_to_null(|request| request.is("hooks/*"));
})
```

欄位模式使用點路徑和 `*` 萬用字元。例外只對設定它的應用程式生效。

JSON 陣列的路徑以從零開始的元素索引開頭。`0.sku` 符合第一項的 SKU，`*.sku` 符合所有元素的 SKU。最上層 JSON 字串使用路徑 `0`。型別化 JSON 讀取預設修剪這些字串，並將空字串轉為 `null`。若要為指定路徑保留空字串，可用 `middleware.replace(...)` 安裝 `openrust::foundation::http::middleware` 下的 `ConvertEmptyStringsToNull::except(["*.note"])`。

### 首次讀取時轉換輸入 {#lazy-input-normalization}

應用程式首次讀取查詢、JSON 或表單資料時才執行輸入正規化。正規化中介層本身不讀取本文，原始傳輸位元組仍可存取。無需輸入的路由可以保持本文未讀，直接使用的 Axum 擷取器可以回傳自己的解碼錯誤。

中介層透過 `Request::transform_input` 註冊應用程式轉換，閉包接收輸入物件的具名欄位。轉換會立即更新已讀取的輸入，未讀取的輸入則在解碼時套用。各輸入來源依註冊順序執行轉換。

```rust
use openrust::http::Request;
use serde_json::Value;

fn normalize_email(request: &mut Request) {
    request.transform_input(|input| {
        if let Some(Value::String(email)) = input.get_mut("email") {
            *email = email.to_lowercase();
        }
    });
}
```

## 檔案 {#files}

### 讀取上傳檔案 {#retrieving-uploaded-files}

用 `request.file("attachments.0").await?` 讀取單一 multipart 上傳檔案。`UploadedFile` 提供檔案位元組，以及用戶端提供的檔名和媒體類型。儲存前應驗證檔案內容。

用 `request.file_value("photos.*.image").await?` 讀取一組檔案或萬用字元比對結果，用 `request.all_files().await?` 讀取整個檔案集合。兩者用 `UploadedFileValue` 表示檔案及帶鍵集合。沒有檔名和內容的預留欄位會被移除。具名的零位元組檔案和有內容的未命名檔案都算一次上傳。保留其餘檔案的數字索引。

`request.has_file("attachments").await?` 檢查單一檔案或集合的直接成員。若要檢查更深層的檔案，請指定巢狀欄位或使用萬用字元選取。

輸入讀取及 JSON 回應的完整範例見[控制器](./controllers.md)。

### 檔案名稱、類型和副檔名 {#upload-file-metadata}

用 `client_name()`、`client_extension()` 和 `client_content_type()` 讀取瀏覽器送出的資訊。`content_type()` 和 `extension()` 用前 8192 個位元組的內容特徵識別格式。純文字和 CSV 通常沒有檔案特徵。用 `size()` 讀取位元組數，用 `bytes().await?` 讀取檔案內容。

```rust
use openrust::http::UploadedFile;
use serde_json::{Value, json};

async fn describe(file: &UploadedFile) -> std::io::Result<Value> {
    let bytes = file.bytes().await?;
    Ok(json!({
        "name": file.client_name(),
        "size": file.size(),
        "content_type": file.content_type(),
        "read_bytes": bytes.len(),
    }))
}
```

### 上傳暫存路徑 {#upload-temporary-path}

multipart 上傳會依收到的資料區塊寫入受管暫存檔案，用 `path().await?` 取得檔案路徑。透過 `UploadedFile::from_bytes` 建立的上傳物件會在首次呼叫時建立暫存檔案。上傳物件的複本共用該檔案，最後一個上傳物件釋放後刪除。框架同時保留限額內的位元組供 `get()` 和 `body_bytes()` 讀取。

對於 multipart 上傳，`bytes().await?` 從暫存檔案讀取，`store` 系列方法從該檔案串流寫入設定的磁碟。暫存檔案遺失時，這些方法會傳回錯誤。請將此路徑視為唯讀。透過 `UploadedFile::from_bytes` 建立的上傳物件使用傳入的位元組讀取和儲存。

```rust
use openrust::http::UploadedFile;

async fn count_lines(file: &UploadedFile) -> std::io::Result<usize> {
    let path = file.path().await?;
    let contents = tokio::fs::read_to_string(path).await?;
    Ok(contents.lines().count())
}
```

讀取路徑時保留一個擁有它的上傳物件。需要在請求結束後保留內容時，將上傳儲存到已設定的磁碟。

### 保留上傳檔案 {#keeping-uploaded-files}

等待 `store` 儲存上傳檔案並產生檔名，或用 `store_as` 指定檔名。兩個方法都傳回相對於磁碟根目錄的路徑。使用 `.disk(name)` 可選擇具名磁碟，省略時使用預設磁碟。

```rust
use openrust::http::UploadedFile;

async fn save_avatar(avatar: &UploadedFile) -> openrust::Result<(String, String)> {
    let preview = avatar.store("avatars").disk("public").await?;
    let original = avatar.store_as("avatars", "original.png").await?;
    Ok((preview, original))
}
```

### 上傳檔案數量限制 {#upload-count-limit}

每個 multipart 請求預設最多上傳 20 個檔案。用 `SERVER_MAX_FILE_UPLOADS` 設定 `server.max_file_uploads`。檔案數超過上限時，即使本文大小仍在位元組限制內，HTTP 核心也會傳回 413。設定為 `0` 可禁止上傳檔案。

multipart 解析器會在接收資料區塊時檢查文字欄位限額，在讀取每個具名檔案前檢查檔案數量。解析成功後，框架會在上傳限額內保留原始本文，`body_bytes()` 可讀取相同的位元組。

```sh
SERVER_MAX_FILE_UPLOADS=10 ./artisan config:show server.max_file_uploads
```

### 表單欄位上限 {#form-field-limit}

URL 編碼表單和 multipart 表單每個請求預設最多接收 1000 個一般欄位。同名欄位分別計數。multipart 檔案部分不計入此上限，查詢字串和 JSON 內容也不受此上限影響。使用 `SERVER_MAX_INPUT_VARS`（`server.max_input_vars`）調整上限。

```sh
SERVER_MAX_INPUT_VARS=50 ./artisan config:show server.max_input_vars
```

現有 `APP_REQUEST_FIELD_LIMIT` 仍限制查詢參數項數及表單總項數。表單所需總項數超過該上限時，需要同時提高它。超出任一上限都會傳回 HTTP 413。

框架讀取請求輸入時套用此上限，包括框架本身的驗證擷取器。單獨接入的 Axum Form 擷取器沿用 Axum 的表單解析。

## 設定可信任代理 {#configuring-trusted-proxies}

在應用程式裝配時設定可信任的代理位址。來自非可信任對端的轉送標頭不會生效。策略接受 IPv4 與 IPv6 的確切位址和 CIDR。標頭遮罩指定允許代理設定的欄位。

萬用字元 `*` 僅信任目前連線的代理，位址可以變動。`**` 是同義寫法。兩種寫法都優先於設定中的位址和 CIDR。`request.ip()` 選擇轉送鏈中距離該代理最近且與它位址不同的節點。

```rust
use openrust::http::TrustedProxyHeaders;

.with_middleware(|middleware, _| {
    middleware
        .trust_proxies(&["192.0.2.10", "10.20.0.0/16"], TrustedProxyHeaders::DEFAULT)
        .expect("valid trusted proxy policy");
})
```

預設遮罩 `TrustedProxyHeaders::DEFAULT` 對應 X-Forwarded 欄位。RFC 7239 使用 `FORWARDED`，AWS 負載平衡欄位使用 `AWS_ELB`。同時啟用的兩組標頭發生衝突時回傳 HTTP 400。

動態清單可以呼叫 `middleware.try_trust_proxies(proxies.split(','))`。它接受 IP 位址、CIDR 網段或 `*`，使用預設標頭遮罩。`InvalidProxy` 指出首個無效項目，原有策略保持不變。直接連線來源不可信時，核心移除 `Forwarded` 和表示用戶端位址、主機、連接埠、前綴及通訊協定的五個 `X-Forwarded-*` 標頭。

`Request::secure` 反映生效的協定。URL 產生使用轉送來源及前綴，路由比對使用傳入路徑。

應用程式裝配未指定代理策略時，HTTP 啟動會從設定儲存庫讀取 `trustedproxy.proxies`，支援以逗號分隔的字串或陣列。選用的 `trustedproxy.headers` 支援數值遮罩或 `HEADER_X_FORWARDED_AWS_ELB` 等框架預設名稱。明確的 `trust_proxies` 優先，包含空位址清單。

## 設定可信任 Host {#configuring-trusted-hosts}

應用程式設定了 URL 時，預設接受 `app.url` 的主機及其子網域。可透過 `trust_hosts` 為原始主機和轉送後的主機指定明確的允許清單。模式使用不區分大小寫的 PCRE 運算式，比對移除連接埠的主機名稱。驗證失敗時，在進入路由前回傳 HTTP 400。

```rust
.with_middleware(|middleware, _| {
    middleware
        .trust_hosts(&[r"^edge\.example\.com$"], true)
        .expect("valid host patterns");
})
```

啟用 `subdomains` 可同時信任 `app.url` 的主機及其子網域。用 `trust_hosts_with` 可在每次請求時非同步取得模式。環境名稱恰好為 `local` 或 `testing` 時會略過 Host 驗證。

設定 `MANAGED_CLOUD=1` 後，應用程式預設信任直接連線的負載平衡器。只有在 `MANAGED_CLOUD` 未設定時，才讀取平台注入的 `LARAVEL_CLOUD`。即使平台變數已啟用，明確設定 `MANAGED_CLOUD=0` 也會關閉託管平台模式。解析結果儲存為 `app.managed_cloud`。修改後請重建設定快取並重新啟動常駐程序。正式環境仍會檢查有效主機是否符合 `app.url` 或其子網域，除非另行設定主機原則。明確設定的代理原則優先。

HTTP 與資料庫共用此開關。值不區分大小寫。`1`、`true`、`(true)`、`yes`、`on` 啟用，未設定、空值、`0`、`false`、`(false)`、`no`、`off`、`null`、`(null)`、`empty`、`(empty)` 關閉。其他值會導致設定錯誤。僅在受信任的平台代理後啟用此開關，避免用戶端偽造轉送資訊。

## 請求中繼資料

`ajax()` 檢查 `X-Requested-With: XMLHttpRequest`，`pjax()` 檢查 `X-PJAX`。`prefetch()` 識別 `X-Moz`、`Purpose` 和 `Sec-Purpose` 中不區分大小寫的 `prefetch`，也識別 `Sec-Purpose: prefetch;prerender`。預取請求不覆蓋 Session 上一頁位址和路由。`user_agent()` 傳回可選標頭值。`fingerprint()` 要求已匹配路由，按方法、網域、URI 和用戶端 IP 產生摘要。透過 `user(guard).await` 使用指定 Guard 解析目前使用者。
