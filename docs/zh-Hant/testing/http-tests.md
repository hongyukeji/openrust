# HTTP 測試

## 分派請求

使用 [TestApp](getting-started.md) 設定應用程式，並在測試程序中經 HTTP 核心分派請求。空 GET 使用 `get`，需要指定方法、請求標頭與內容時，將 HTTP 請求傳給 `call`。
測試應用程式預設使用 `testing` 環境和 `en` 語言。取代設定載入器時，請為應用程式設定測試所需的語言。

```rust
use openrust::{foundation::configuration::Routing, testing::TestApp};

#[tokio::test]
async fn health_route_responds() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().health("/up"))
    })?;
    test.get("/up").await?.assert_ok();
    Ok(())
}
```

## 建立應用程式測試請求 {#native-request-builder}

匯入 `MakesHttpRequests` 或測試 Prelude，可在應用程式實例上建立測試請求，等待後取得 `TestResponse`。常用方法有 `get`、`head`、`post`、`put`、`patch` 和 `delete`，其他方法透過 `request(method, uri)` 傳送。

```rust
use openrust::{
    foundation::configuration::Routing,
    testing::{MakesHttpRequests, TestApp},
};

#[tokio::test]
async fn test_health_requests() {
    let fixture = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().health("/up"))
    }).unwrap();
    let app = fixture.app();

    app.get("up")
        .header("accept", "application/json")
        .with_ip([203, 0, 113, 7])
        .await
        .assert_ok();
    app.head("/up").await.assert_ok().assert_content("");
}
```

相對位址使用 `APP_URL`，自訂 Host 標頭可更改相對請求的主機。請求預設來自 `127.0.0.1`，並傳送 `Sec-Fetch-Site: same-origin`。使用 `header`、`token`、`with_ip` 和 `from` 設定請求標頭、Bearer 權杖、對端位址或來源頁。`json` 同時設定內容類型和 Accept 標頭。`form` 傳送 URL 編碼表單，`body` 傳送原始位元組。

直接等待請求時，分派失敗會使測試失敗。需要自行處理分派錯誤時使用 `send().await`。回應開始後發生正文串流錯誤，可用 `assert_body_failed` 檢查。

### 回傳 Cookie 和跟隨重新導向 {#test-request-cookies-and-redirects}

使用 `cookie` 提供測試明文值。`with_cookies_from` 回傳實際回應標頭中的 Cookie，包括加密值。已刪除和過期的 Cookie 不會送出。手動指定的同名 Cookie 優先於回應回傳值。

`follow_redirects` 最多跟隨十次同源重新導向。307 和 308 保留方法和正文，HEAD 保留，其他重新導向使用 GET。沿途設定的有效 Cookie 會繼續回傳。跨來源重新導向直接回傳供斷言。

```rust
use openrust::{Application, testing::MakesHttpRequests};

pub async fn check_cookie_round_trip(app: &Application) {
    let response = app.post("/cookies/start").follow_redirects().await;
    response.assert_ok();
    app.get("/cookies/current")
        .with_cookies_from(&response)
        .cookie("theme", "dark")
        .await
        .assert_ok()
        .assert_json_path("theme", &serde_json::json!("dark"));
}
```

### 預設工作階段和模擬使用者 {#test-request-session-and-user}

`with_session` 接收物件作為 Web 工作階段的初始資料，支援點路徑。多次呼叫會合併資料，跟隨重新導向時只在第一個請求套用預設。

`acting_as` 接受實作 `openrust::auth::Authenticatable` 的使用者。相符的 `Authenticated<U>` 處理器與 `Authenticate::via` 中介層會讀取該身分。已設定的 `web` 工作階段守衛也可以讀取與其註冊型別相符的測試使用者。測試用戶端跟隨重新導向時保留該身分，工作階段中不會寫入登入紀錄。

```rust
use openrust::{Application, testing::MakesHttpRequests};
use serde_json::json;

use crate::app::models::Member;

pub async fn check_cart(app: &Application, member: &Member) {
    app.get("/identity/web")
        .acting_as(member)
        .with_session(json!({"cart.quantity": 2}))
        .await
        .assert_ok()
        .assert_json_path("cart.quantity", &json!(2));
}
```

### 上傳測試附件 {#test-request-attachments}

使用 `attach` 傳送 multipart 檔案，其他欄位使用 `form`。`Attachment::from_data` 接收記憶體位元組，`Attachment::from_path` 在傳送時讀取磁碟檔案。相對路徑以應用程式根目錄為準。預設媒體類型依檔名推斷，可使用 `named` 或 `mime` 設定用戶端中繼資料。

上傳測試保留 `標題`、`附件[]` 等 UTF-8 欄位名稱。欄位名稱包含控制字元時，請求會在傳送前遭拒。

使用 `fake` 驗證檔案大小規則，使用 `fake_image` 產生指定尺寸的 PNG。處理器仍會檢測並驗證實際檔案內容。multipart 上傳不能同時攜帶 JSON 或原始正文。

```rust
use openrust::{Application, http::client::Attachment, testing::MakesHttpRequests};

pub async fn upload_avatar(app: &Application) {
    app.post("/upload/avatar")
        .attach("avatar", Attachment::fake_image("avatar.png", 32, 32))
        .form([("display_name", "Ada")])
        .await
        .assert_ok();
}
```

### 重複使用測試請求 {#clone-test-request}

複製已設定的 `TestRequest`，可以為每次請求分別設定標頭、Cookie、工作階段值或本文。每個請求有獨立的設定，並使用同一個應用程式。偵錯輸出只顯示方法、本文長度等中繼資料，請求值不會出現在輸出中。

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn probes_the_same_application_twice(app: Application) {
    let request = app.get("/up");
    request.clone().header("x-test-probe", "first").await.assert_ok();
    request.header("x-test-probe", "second").await.assert_ok();
}
```

直接等待 `TestRequest` 時，分派失敗會在 panic 訊息中顯示請求的建立位置，複製的請求也會保留這個位置。需要在測試中處理錯誤時，使用 `send().await`。

## 檢查回應

`TestResponse` 提供狀態、回應標頭與內容。使用 `assert_status`、`assert_header`、`assert_content` 或 `assert_exact_json` 斷言。內容擷取限制為 1 MiB，逾時為五秒。驗證連線中繼資料等傳輸行為時，啟動監聽器並使用 HTTP 用戶端。

### 讀取回應值 {#native-response-inspection}

用 `header` 讀取文字標頭、`assert_header_present` 檢查標頭是否存在、`text` 讀取正文。`assert_json_count_at(path, count)` 檢查點路徑定位的陣列或物件的項目數。空路徑代表回應根。

```rust
use openrust::{foundation::configuration::Routing, http::Body, testing::TestApp};

#[tokio::test]
async fn inspect_health_response() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().health("/up"))
    })?;
    let response = app
        .call(http::Request::get("/up")
            .header("accept", "application/json")
            .body(Body::empty())?)
        .await?;
    response.assert_ok()
        .assert_header_present("content-type")
        .assert_json_count_at("", 1);
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert!(response.text().contains("up"));
    Ok(())
}
```

`assert_redirect()` 檢查狀態為 `3xx` 且有可讀取的 `Location` 標頭。使用 `assert_redirect_to("/account")` 可同時核對目標同源和路徑。相對 `Location` 以原請求為基準。`201 Created` 回應可用 `assert_created()` 檢查狀態，再用 `assert_location(...)` 單獨檢查位址。用 `cookie(name)` 讀取 Cookie 值，可解密時回傳明文。`assert_cookie_present` 檢查回應送出時設定了有效 Cookie，刪除指令會讓斷言失敗。

## 回應斷言

`assert_json_path` 檢查點路徑，`assert_json_structure` 檢查巢狀或萬用字元結構，`assert_json_validation_errors` 檢查 JSON `errors` 物件中的欄位。`assert_redirect`、`assert_session_has`、`assert_download` 檢查實際回應及工作階段狀態。不提供 PHP Cookie 反序列化及 PHP 斷言的全部可選參數。斷言失敗會透過 panic 顯示不符的值或缺少的鍵。

### Cookie 和下載斷言 {#cookies-and-downloads}

直接傳入預期字串。Cookie 斷言檢查回應設定有效的 Cookie，能解密時使用解密後的值，否則使用明文。下載斷言讀取附件的實際檔名，優先使用 UTF-8 的 `filename*` 參數。

```rust
response.assert_cookie("preferences", "Ada Lovelace");
download.assert_download("报告 7; \"final\".csv");
```

`assert_download` 讀取第一個 `filename*` 參數。無法以 UTF-8 解碼時，改用第一個 `filename`。斷言失敗時會區分缺少回應標頭、無法解析附件名稱和檔名不符。

用 `assert_encrypted_cookie(name, Some(text))` 要求 Cookie 解密成功並比對明文。用 `assert_download_php(Some(text))` 比對第一個檔名參數。兩種方法傳入 `None` 時分別檢查 Cookie 或附件回應標頭。

`assert_cookie_expired(name)` 檢查回應到達時是否刪除了 Cookie。`assert_cookie_not_expired(name)` 檢查 Cookie 在目前測試時鐘下是否仍可用。`assert_cookie_missing(name)` 檢查回應是否缺少同名 Set-Cookie 標頭，刪除指令也算作同名標頭。

判斷斷言和回傳時，Max-Age 優先於 Expires。Max-Age 為零或負數時立即刪除，為正數時從回應到達時計起。只有 Expires 的 Cookie 在測試時鐘超過該時間後到期。剛好到期時 Cookie 仍有效，工作階段 Cookie 沒有到期時間。

## 狀態與正文斷言

`assert_successful`、`assert_client_error`、`assert_server_error` 檢查狀態範圍；`assert_created`、`assert_not_found`、`assert_unprocessable` 等具名斷言檢查準確狀態。`assert_no_content()` 要求狀態為 204 且本文為零位元組。檢查其他狀態的空本文時，可鏈式呼叫 `assert_status(status).assert_content("")`。`assert_successful_precognition` 還要求成功回應標頭。使用 `assert_header_present("x-probe")` 檢查回應是否帶有該標頭。

`assert_see(text)` 和 `assert_dont_see(text)` 比對原文或其 HTML 跳脫形式。`assert_see_html(markup)` 和 `assert_dont_see_html(markup)` 逐字比對 HTML。`assert_see_in_order(&[...])` 在上次命中後繼續搜尋，每次選擇原文與跳脫形式中最早出現的位置。使用 `assert_see_with_escape`、`assert_dont_see_with_escape` 或 `assert_see_in_order_with_escape` 可指定跳脫規則。`assert_see_html_in_order` 解碼實體後比對。`assert_see_text`、`assert_dont_see_text` 和 `assert_see_text_in_order` 移除標籤、解碼 HTML 4.01 實體並正規化空白後比對。

回應標頭斷言先查找原名稱，也接受底線與連字號互作別名。用 `headers()` 查看原始名稱。

```rust
response.assert_successful().assert_header_missing("x-error");
response.assert_see_in_order(&["Ada", "Bob"]);
response.assert_see_html("<strong>Ada</strong>");
response.assert_see_text_in_order(&["Ada", "Bob"], false);
```

## JSON 斷言

`assert_json(expected)` 按型別檢查遞迴子集。`assert_exact_json(expected)` 比對完整文件，忽略物件鍵順序。`assert_similar_json(expected)` 還會遞迴忽略清單順序。`assert_json_count(count)` 檢查根陣列或物件的項目數，`assert_json_count_at("data", count)` 檢查點路徑定位的集合。欄位名稱本身含點號時，使用 `assert_json_count_at_segments(2, &["data", "a.b"])`。需要 PHP 比對或路徑規則時，使用 `assert_json_php`、`assert_exact_json_php`、`assert_similar_json_php` 或 `assert_json_count_php`。

比對失敗時，斷言會指出第一處差異的路徑，例如 `data.2.email`。`assert_similar_json` 中的陣列索引對應排序後的清單。

欄位名稱含點號時，可透過 `json_at_segments` 讀取。相同的路徑段可傳給 `assert_json_path_at_segments` 做嚴格比較，或傳給 `assert_json_path_at_segments_where` 做述詞檢查。 需要忽略清單順序時，使用 `assert_json_path_canonicalizing_at_segments`。

`assert_json_fragment(fragment)` 搜尋一個包含完整片段的 JSON 值。陣列按位置比對，純量按型別和值比對。`assert_json_missing(fragment)` 檢查片段在整份文件中缺失。`assert_json_fragments` 獨立檢查多個片段。需要按 PHP 規則逐鍵比對時，使用 `assert_json_fragment_php`、`assert_json_missing_php` 或 `assert_json_missing_exact`。

使用 `response.json()` 讀取完整的 JSON 回應。它回傳 `serde_json::Value`，包括 `null` 與 `false` 等根純量。本文無效時會 panic，並顯示狀態和回應摘錄。需要讀取型別化資料或處理解碼錯誤時，使用 `response.try_json::<Payload>()`。原 `response.json::<Payload>()` 呼叫可以沿用原型別遷移到 `try_json`。

`assert_json_path(path, expected)` 序列化預期值，並按具體點路徑比對 JSON 的型別和值。`assert_json_paths` 對多個路徑執行相同比對。需要把缺少的值當作 null 處理時，使用 `assert_json_path_php`。需要忽略清單順序時使用 `assert_json_path_canonicalizing` 或 `assert_json_paths_canonicalizing`。批次路徑預期使用 `serde_json::Map<String, Value>`。`assert_json_missing_path` 和 `assert_json_missing_paths` 檢查具體點路徑是否缺失。明確的 `null` 算作存在。萬用字元路徑使用 `assert_json_missing_path_php`。`assert_json_structure(["data", "meta"])` 要求兩個物件鍵都存在。巢狀結構可寫為 `{"data":{"*":["id"]}}`，其中 `*` 將巢狀規則套用到每個陣列元素或物件值。結構規則為 `null` 時接受該處的任意值。`assert_exact_json_structure` 還拒絕未宣告 `*` 的層級中的額外物件鍵，包括由萬用字元比對到的子物件。PHP 的鍵型別轉換和巢狀 JSON 字串解碼可使用 `assert_json_structure_with_data` 與 `assert_exact_json_structure_with_data`。`assert_json_is_array(key)`、`assert_json_is_object(key)` 區分解碼後的清單與關聯結構；空物件按空清單處理。 欄位名稱含點號時，使用 `assert_json_is_array_at_segments` 或 `assert_json_is_object_at_segments`。

用 `assert_json_with` 在型別化閉包中鏈式檢查欄位。用 `has_scope` 進入巢狀物件或清單，再用 `first` 或 `each` 檢查清單項目。根物件和巢狀層需要檢查所有欄位，也可以呼叫 `etc()` 允許目前層級有額外欄位。

用 `where_all` 批次嚴格比較值，`where_type` 或 `where_all_type` 檢查 `integer`、`double` 等 PHP 型別，`where_contains` 嚴格檢查集合是否包含指定值。多個替代型別用豎線分隔。只用包含斷言檢查某個欄位時，再用 `has` 標記該欄位已檢查。

已有替代型別清單時，用 `where_all_type_any` 為每個欄位傳入型別名稱切片。

包含斷言的述詞需要同時讀取值和鍵時，使用 `where_contains_entry_matching`。陣列索引以十進位字串傳入。

用 `count_between` 檢查包含兩端的數量範圍，用 `has_all` 或 `has_any` 檢查一組欄位，也可用 `has_first` 檢查首項並指定選用的總數。

在閉包式斷言中，用 `dump(Some("field"))` 查看指定欄位，用 `dump(None)` 查看目前層級。`dd()` 回傳包含目前層級 JSON 的診斷錯誤。

用 `TestResponse::dump_at_segments` 按明確路徑段查看 JSON 值。`dd_json_at_segments` 回傳包含該值的終止診斷。

用 `PhpAssertableJson::from_value(&value)` 檢查獨立的 JSON 陣列或物件測試資料。用 `from_response(&response)` 在閉包外借用已解碼的回應。對手動建立的斷言層，呼叫 `interacted()` 檢查是否已涵蓋所有欄位。

用 `when` 或 `unless` 依條件執行斷言，用 `when_else` 或 `unless_else` 提供另一個分支。閉包沿用目前的斷言層級。

使用 `assert_json_path_where("meta.total", |total: u64| total > 0)` 先反序列化欄位，再檢查條件。路徑缺失或型別無法反序列化時立即失敗。明確的 `null` 可在 `Option<T>` 條件中讀取為 `None`。

`json_at(Some("data.items"))` 從解碼後的回應讀取指定路徑。用 `collect(None)` 將整份回應轉為保留鍵的集合，或用 `collect(Some("data.items"))` 轉換指定路徑。JSON 格式無效或根值為 `null` 或 `false` 時，兩種方法都會回傳錯誤。有效回應中的缺少或空值路徑轉換為空集合。 欄位名稱含點號時，使用 `collect_at_segments(&["data", "a.b"])`。

## 工作階段與驗證斷言

用 `assert_session_has_where` 和 `assert_session_has_input_where` 對工作階段與快閃輸入傳入型別化條件。缺少鍵或明確空值時，條件會收到 `Value::Null`。 需要斷言工作階段值不符合條件時，使用 `assert_session_missing_where`。 使用 `assert_session_has_all_where` 可依序用各自的條件檢查多個工作階段欄位。 使用 `assert_session_has_all_with` 和 `SessionExpectation` 可在一次斷言中組合欄位存在、值比對和自訂條件。 用 `assert_session_has_inputs_with` 組合檢查快閃輸入。快閃輸入的空值比對會檢查欄位是否存在且值非空。

`assert_session_has(key, expected)` 和 `assert_session_has_input(key, expected)` 將預期值序列化為 JSON 後嚴格比對。預期 `null` 時，會符合明確儲存的 `null`。`assert_session_missing(key)` 接受缺少的鍵或值為 `null` 的工作階段鍵。`assert_session_missing_input(key)` 要求快閃輸入鍵不存在。用 `assert_session_present(key)` 檢查非空的工作階段值。PHP 風格的比對可透過 `*_php` 方法和現有的批次斷言呼叫。

`assert_session_has_errors(&keys, format, error_bag)` 接受欄位清單或精確訊息物件。預設訊息格式傳 `None`，預設包傳 `"default"`。`assert_session_has_errors_in(error_bag, &keys, format)` 先指定包。`assert_session_doesnt_have_errors` 拒絕指定錯誤；選擇為空時要求整個 errors 項不存在。`assert_session_has_no_errors` 同樣檢查該項不存在。

精確比較訊息時，數字和數字字串是不同的值。`assert_session_has_errors` 會先將布林預期值轉為字串 `"1"` 或 `""`。`assert_session_doesnt_have_errors` 使用原值。 為萬用字元欄位繫結精確訊息時，傳入某個符合欄位完整且有序的訊息清單。

`assert_valid(&["email"])` 檢查指定欄位沒有錯誤，`assert_valid(&[])` 檢查所有欄位。`assert_invalid(&["email"])` 要求列出的欄位都有錯誤，`assert_invalid(&[])` 要求至少有一項錯誤。這些斷言合併預設工作階段錯誤包與 JSON 的 `errors` 物件。需要指定錯誤包或 JSON 路徑時，使用 `assert_valid_at`、`assert_invalid_at` 或 `assert_only_invalid`。這些明確指定位置的方法在 Content-Type 恰為 `application/json` 時檢查 JSON，否則檢查工作階段。

`assert_json_validation_errors(&["email"])` 檢查標準 JSON 錯誤欄位。訊息預期或其他錯誤路徑使用 `assert_json_validation_errors_at(&errors, response_key)`；單欄位使用 `assert_json_validation_error_for`；排他欄位集合使用 `assert_only_json_validation_errors`；無錯誤檢查使用 `assert_json_missing_validation_errors`。斷言讀取已擷取的工作階段快照，不消耗快閃值。不接受動態 PHP 閉包和 PHP 序列化物件。

### 型別化工作階段值和驗證訊息 {#native-session-assertions}

用 `session(key)` 讀取工作階段快照的值，包含暫存值。明確的 null 保留為值，缺少鍵時回傳 `None`。`assert_session_present` 要求非空值。`assert_session_where` 依閉包參數型別讀取工作階段值，缺少鍵或型別錯誤都會讓斷言失敗。

```rust
let response = app.get("/login/check").await?;
response
    .assert_session_present("attempts")
    .assert_session_where("attempts", |attempts: u32| attempts > 0)
    .assert_invalid_in("login", &["email"]);
assert_eq!(response.session("attempts"), Some(&serde_json::json!(1)));
```

`assert_invalid_in` 檢查工作階段中的具名表單。傳入空欄位清單時，要求表單至少有一項錯誤。`assert_invalid_messages` 在 JSON 或預設表單中檢查訊息片段。同名欄位優先採用 JSON 中的錯誤。

`assert_invalid_in` 要求回應帶有工作階段。這些斷言僅讀取指定表單，其他表單格式異常不會影響欄位或訊息檢查。

斷言失敗時，即使回應不是重新導向，回應診斷也會列出工作階段中具名表單的驗證錯誤。

回應診斷顯示 HTTP 狀態、可用的重新導向目標和最多 2,000 位元組的本文摘要。摘要依 UTF-8 字元邊界截斷，HTML 含有 `<body` 時從該處開始。已捕獲例外的伺服器錯誤不顯示 HTML 摘要。單獨列出的例外和驗證錯誤不受此長度限制。

例外來源鏈出現重複錯誤或超過 32 項時，診斷會停止展開並標明已截斷。

### 已渲染的例外和例外報告 {#native-response-errors}

用 `error` 讀取核心轉譯回應時處理的例外。`assert_error` 檢查型別，`assert_error_where` 檢查該型別例外的具體值。斷言沿例外來源鏈尋找。用 `assert_reported` 和 `assert_not_reported` 檢查請求期間的例外報告。請求可以報告例外後繼續成功回傳，轉譯的例外也可以依設定省略報告。

依錯誤類型設定狀態碼後，HTTP 回應仍保留原始型別供 `assert_error` 使用。錯誤實際被報告時，也可以使用原始型別呼叫 `assert_reported`。

回應斷言失敗時，診斷依序列出擷取的報告，並顯示已轉譯的例外或驗證訊息。

```rust
let response = app.get("/api/checkout").await?;
response.assert_status(openrust::http::StatusCode::INTERNAL_SERVER_ERROR)
    .assert_error_where(|error: &PaymentFailed| error.0 == 17)
    .assert_reported::<PaymentFailed>();
```

### 檢視值與片段 {#native-view-assertions}

用 `assert_view_present` 檢查傳給該檢視的值，包括明確的 null。`assert_view_where` 依閉包參數型別讀取值。這兩個斷言檢查檢視自身的繫結，包含建立器和組合器設定的資料。需要確認回應僅輸出一個具名 Blade 片段時，用 `assert_fragment_is`。

用 `view_data("item.name")` 借用檢視自身繫結中的 JSON 值。路徑缺失或回應未渲染檢視時回傳 `None`。用 `view_snapshot(Some(key))` 讀取指定原生值，或用 `view_snapshot(None)` 讀取整組原生資料。快照所需的檢視或欄位缺失會使測試失敗。

```rust
let response = app.get("/api/panel").await?;
response.assert_view_present("item.name")
    .assert_view_where("item.name", |name: String| name == "Ada")
    .assert_fragment_is("left");
assert_eq!(response.view_data("item.name"), Some(&serde_json::json!("Ada")));
```

### 分層 JSON 斷言 {#native-json-matches}

用 `assert_json_matches` 依點路徑和型別述詞檢查 JSON 回應。匯入 `openrust::testing::AssertableJson` 可撰寫具名斷言函式。每個物件或陣列層都會核對直屬項目，可在該層呼叫 `etc()` 允許額外項目。需要依 PHP 規則比對時，使用 `assert_json_with` 和接收可變 `PhpAssertableJson` 的回呼。

`each("", …)` 檢查目前集合的所有項目，`first("", …)` 只檢查首項。使用 `first` 後，仍需檢查其餘項目或在目前集合範圍內呼叫 `etc()`。

```rust
use openrust::testing::{AssertableJson, MakesHttpRequests};

fn assert_users(json: &AssertableJson) -> &AssertableJson {
    json.has_count("data", 2)
        .first("data", |user| user.equals("name", "Ada").etc())
        .each("data", |user| user.satisfies("id", |id: u64| id > 0).etc())
        .scope("meta", |meta| meta.equals("total", 2).has("cursor"))
}

app.get("/api/users").await.assert_json_matches(assert_users);
```

### 比較序列化值 {#serialized-assertions}

向 `assert_json`、`assert_exact_json` 或 `assert_similar_json` 傳入實作 `Serialize` 的 Rust 值。子集允許額外物件鍵和末尾陣列項目，完整比對保留陣列順序，相似比對遞迴忽略陣列順序並保留重複項目數量。三種斷言都保留 JSON 型別，支援純量根值。

用 `assert_view_has(key, expected)` 按 JSON 比對渲染檢視自身的繫結。即使預期值為 `null`，鍵也必須存在。用 `assert_view_missing(key)` 檢查檢視自身的繫結中是否缺少該鍵。明確的 `null` 仍算存在。

```rust
use openrust::testing::TestResponse;
use serde_json::json;

fn check_responses(users: &TestResponse, numbers: &TestResponse, card: &TestResponse) {
    users.assert_json(json!({"data": [{"id": 1}]}));
    numbers.assert_exact_json([1, 2]).assert_similar_json([2, 1]);
    card.assert_view_has("user.name", "Ada")
        .assert_view_has("user.nil", Option::<String>::None);
}
```

### 工作階段驗證與狀態碼 {#native-auth-assertions}

對啟用工作階段的路由回應使用 `assert_authenticated`、`assert_guest` 和 `assert_authenticated_as`。斷言讀取該請求選定的工作階段守衛，缺省時讀取應用程式設定的預設守衛。`assert_authenticated_as(&user)` 比較 `openrust::auth::Authenticatable::auth_id()` 的 JSON 值。透過 `openrust::contracts::auth::Authenticatable` 取得的使用者可用 `assert_authenticated_as_legacy`。`assert_status` 接受整數或 `StatusCode`。

若請求守衛和預設守衛都無法解析，認證斷言會讀取 Web 工作階段身分。已選定的守衛沒有登入使用者時，不會回退到 Web 身分。

```rust
let response = post(&mut app, "/login/001", None).await?;
response.assert_status(204).assert_authenticated_as(&user);
```

### 斷言回應串流失敗 {#native-body-failure}

透過 `MakesHttpRequests` 建立的請求會保留回應串流失敗前收到的位元組。對此回應的斷言失敗時，診斷會顯示串流錯誤。用 `assert_body_failed` 確認預期的串流錯誤。釋放未經確認的回應會使測試失敗。超限和逾時會在請求呼叫中回傳錯誤。直接呼叫 `TestApp::get` 或 `TestApp::call` 時，啟用 `with_body_failure_capture(true)` 可保留部分回應。

```rust
app.with_body_failure_capture(true);
let response = app.get("/broken").await?;
response.assert_ok().assert_body_failed();
assert_eq!(response.text(), "id,name\n");
```

### 依處理器斷言重新導向 {#native-handler-redirect-assertions}

向 `assert_redirect_to_route` 傳入已登記的函式和路由參數。簽章連結用 `assert_redirect_to_signed_route` 核對處理器路由、參數、簽章和應用程式時鐘下的到期時間。相對 `Location` 以產生該回應的請求位址為基準。檢查具名路由或明確的相對簽章時，使用 `assert_redirect_to_named_signed_route`。 目標由路由名稱指定時，使用 `assert_redirect_to_named_route`。

```rust
let response = app.get("/api/redirect/handler").await?;
response.assert_redirect_to_route(handler_target, "a b");

let signed = app.get("/api/redirect/handler-signed").await?;
signed.assert_redirect_to_signed_route(handler_target, "a b");
```

處理器簽章斷言與請求入口共用絕對簽章驗證。網址必須恰好包含一個 `signature`，最多包含一個 `expires`。斷言會區分簽章無效和連結已過期。

### Inertia 重新載入 {#inertia-reloads}

啟用 `inertia` feature 後，`assert_inertia()` 可以透過同一個測試應用程式執行完整或局部重新載入。重新載入會沿用初始請求的標頭及瀏覽器 Cookie。若存在 `resources/js/pages`，`component` 亦會檢查相應的元件檔案。

```rust
use openrust::{foundation::Application, testing::MakesHttpRequests};

pub async fn check_page(app: &Application) {
    let response = app.get("/pages").await;
    let page = response.assert_ok().assert_inertia();
    page.component("Pages/Index").equals("name", "Ada");

    page.reload_only(&["name"])
        .await
        .equals("name", "Ada");
}
```

首屏 HTML 和含頭部屬性的 JSON 回應都支援 `assert_head()`。局部重新載入須請求該屬性，才能斷言頁面頭部。

### HTML 標頭區段斷言 {#html-head-assertions}

使用 `assert_head()` 檢查轉譯後的 HTML 標題、中繼資料、連結和 JSON-LD。可執行範例見 [Head 斷言](../packages/head.md#available-entry-points)。

## 設定正文擷取

每個 `TestApp` 預設使用 1 MiB 正文上限與五秒擷取逾時。大回應或慢回應可透過 `with_response_capture` 覆寫，後續請求立即生效，且只影響目前測試應用。超限或逾時會丟棄正文串流，應用仍可處理後續請求。

```rust
use std::time::Duration;
use openrust::testing::{ResponseCaptureOptions, TestApp};

let mut test = TestApp::create(|builder| builder)?;
test.with_response_capture(ResponseCaptureOptions {
    max_bytes: 8 * 1024 * 1024,
    timeout: Duration::from_secs(30),
});
```

這些限制只屬於處理程序內測試擷取工具。傳輸行為及無界串流使用實際監聽器和 HTTP 用戶端測試。

## 重新導向、串流、Cookie 與檢視斷言

`assert_location(uri)` 透過應用程式 URL 產生器正規化雙方位址。`assert_redirect_contains(text)` 比對區分大小寫的子字串。送出請求時用 `.from("/form")` 設定 `Referer`，再用 `assert_redirect_back()` 檢查目標。`assert_redirect_back_with_errors(&["email"])` 也檢查指定欄位的驗證錯誤，`assert_redirect_back_without_errors()` 檢查預設錯誤包和 JSON 均無驗證錯誤。需要檢查具名工作階段錯誤包時，可鏈式呼叫 `assert_session_has_errors`。 `assert_redirect_to_named_route`、`assert_redirect_to_action` 接受明確的路由參數。`assert_redirect_to_named_signed_route(name, parameters, absolute)` 檢查真實簽章及到期時間；`name=None` 時不比較具名路由。

傳入相對路徑時，`from` 使用應用程式 URL 的通訊協定與呼叫當下的請求主機。要變更來源主機，請先設定 `Host`。絕對來源位址按原文傳送。

`assert_header(name, value)` 精確比對第一個標頭值。`assert_header_contains(name, text)` 比對區分大小寫的子字串，允許傳入空字串。兩種斷言都要求標頭值可以讀作 ASCII 文字。標頭名稱不區分大小寫，`x-probe` 和 `x_probe` 是不同欄位。`assert_header_missing(name)` 檢查是否缺少可讀值。`assert_header_present(name)` 檢查欄位是否存在，包含空值和不可讀值。

`assert_streamed`、`assert_not_streamed` 檢查回應類型。`streamed_content`、`assert_streamed_content` 同時支援檔案回應。`assert_streamed_json_content` 比較編碼位元組，包括 Unicode 與斜線跳脫，不比較解碼後的 JSON。替換回應本文會清除原串流或檢視中繼資料。

[Cookie 斷言](#cookies-and-downloads)涵蓋回應刪除指令、有效期限和回應標頭是否存在。

`assert_view_is`、`assert_view_has_php`、`assert_view_has_all`、`assert_view_missing_php`、`view_snapshot(Some(key))` 讀取 creator 與 composer 執行後的原始檢視資料，包括共用資料。使用 `assert_view_has_where` 對檢視欄位傳入型別化條件，支援點號路徑。缺少欄位或明確空值時，條件會收到 `ViewValue::Null`。用 `assert_view_missing_php` 檢查欄位是否缺少。

`offset_get("user.name")` 按字面鍵讀取檢視或 JSON 的頂層值。`ResponseOffset` 區分檢視值、JSON 值和位元組。明確空值仍作為值傳回，缺少的鍵傳回 `None`，兩種情況的 `offset_exists` 都傳回 false。對 JSON 字串使用數字索引時傳回一個位元組，負索引從尾端計數。

`assert_view_has_all(&bindings)` 支援在同一批中混用欄位選擇器和具名預期值。選擇器本身也可以是清單或繫結物件。整數選擇器按十進位欄位名稱查找。
使用 `assert_view_has_all_with` 和 `openrust::testing::ViewExpectation` 在同一批中檢查欄位存在、值相等和述詞條件。斷言按傳入順序執行。
使用 `assert_view_missing_any` 檢查清單中是否至少缺少一個欄位。空清單通過，明確空值視為欄位存在。
用 `ViewValue::from_model(&model)?` 綁定 Eloquent 模型，再用 `assert_view_has_model("record", &expected)` 比較主鍵、資料表名稱和連線。範本從唯讀快照讀取模型的序列化屬性。把模型快照作為預期值傳入 `assert_view_has_php` 時，也使用相同的身分比較。
用 `ViewValue::from_model_collection(&records)?` 綁定 Eloquent 集合，範本可依原集合順序逐項讀取快照。`assert_view_has_model_collection("records", &expected)` 核對集合大小，並依相同的集合鍵比較模型身分。將集合快照作為預期值傳入 `assert_view_has_php` 時也依集合鍵比較。

`get_cookie(name, decrypt)` 回傳第一個同名的回應 Cookie 與解析後的屬性。讀取框架加密的 Cookie 時傳入 `true`。缺少 Cookie 時回傳 `Ok(None)`，值無效時回傳錯誤。

使用 `TestResponse::from_base_response(response, options).await` 檢查在 `TestApp` 之外建構的回應。它保留回應中繼資料，並與應用程式測試夾具共用本文大小和時間限制。
