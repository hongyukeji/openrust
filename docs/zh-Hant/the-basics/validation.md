# 驗證

巢狀映射可使用 UUID、ULID、IP 位址、字元或布林值作為鍵。解碼成功後，驗證規則依正規化的鍵查找成員，錯誤路徑保留提交時的拼寫。不同鍵解碼為同一個值時，驗證會回報鍵衝突。清單和映射的值也可使用 `NonZeroU32` 等非零整數型別。

整數映射鍵使用標準十進位寫法：可以用 `0`、`1` 和有號的 `-1`，不能用 `01`、`+1` 或 `-0`。要保留前導零，請使用字串鍵。表單的布林鍵 `on` 與 `true` 會發生衝突。巢狀映射還支援用 `jiff::Timestamp`、本地日期、時間、日期時間和 `jiff::SignedDuration` 作鍵。

如果 `counts` 使用整數鍵，`counts[01]` 的錯誤路徑為 `counts.01`，保留提交時的拼寫。在驗證錯誤預算內，一次請求可以同時回報多個無效鍵。

例如，宣告 `type Counts = BTreeMap<u32, u8>` 後，提交 `counts[01]=2&counts[3]=300` 可同時回報 `counts.01`（鍵無效）與 `counts.3`（值超出範圍）。

表單清單內嵌集合時，驗證錯誤保留提交時的索引。例如，即使清單中只有一個群組，`groups[9][contacts][5][name]` 的錯誤路徑仍為 `groups.9.contacts.5.name`。

集合內嵌清單也保留提交索引。例如，`groups[7][3]` 的值無效時，即使該清單在集合中與另一項合併，錯誤路徑仍為 `groups.7.3`。

集合欄位宣告 `#[transform(uppercase)]` 或 `#[transform(lowercase)]` 時，驗證器會先轉換巢狀文字值，再查找去除重複後保留的集合成員。映射鍵保留原始大小寫。例如，轉大寫會將 `{"regionCode":"eu"}` 轉為 `{"regionCode":"EU"}`。

## 驗證已建構的值 {#validating-a-constructed-value}

為結構體衍生 `Validate`，即可在命令、匯入任務或服務中驗證已建構的記錄。

```rust
use openrust::validation::{Validate, ValidationResult};

#[derive(Validate)]
struct ImportedPost {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required)]
    body: String,
}

async fn check(post: &ImportedPost) -> ValidationResult<()> {
    post.validate().await
}
```

規則依宣告順序執行。`min_length` 和 `max_length` 依 Unicode 字元計算文字長度。`Option::None` 表示欄位缺失，`required` 會拒絕該欄位。應用程式內使用已註冊的驗證器，可透過 `#[validate(rule(運算式))]` 使用擴充規則。獨立呼叫使用內建驗證器。用 `#[validate(form = "post")]` 指定錯誤袋名稱。

衍生巨集預設使用 Rust 欄位名稱，也支援 Serde 輸入重新命名。一般欄位須實作 `Serialize`，巢狀輸入型別使用自己的結構體投影。範例中的記錄本身只需衍生 `Validate`。

## 手動建立驗證器

用 `Validator::make` 建立驗證器，再呼叫 `validate().await`。回傳值包含通過驗證的欄位。用點路徑和 `*` 選擇巢狀元素。用 `nullable` 允許明確的 null，用 `sometimes` 在欄位存在時才執行規則。

```rust
use openrust::{
    contracts::validation::Validator as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, RuleSet},
};

fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Data::new(request.input(None).await?.unwrap_or_default())?;
        let rules = RuleSet::parse([
            ("name", "required|string|min:2"),
            ("users.*.email", "required|string"),
        ])?;
        let input = Validator::make(data, rules)?.validate().await?;
        Response::json(StatusCode::OK, input.into_value())
    })
}
```

`email` 與 `email:rfc` 接受僅有警告的 RFC 地址。`strict` 拒絕 RFC 解析警告；`filter`、`filter_unicode` 使用原生式過濾，後者允許地址本地部分中的 Unicode 字母與數字。`spoof` 檢查 Unicode 高度限制腳本組合。`dns` 檢查郵件域 DNS，包含 MX 拒收記錄與地址記錄回退，不檢查信箱是否存在。逗號組合表示所有檢查都須通過。單獨使用 DNS 或 spoof 不會額外加入 RFC 語法校驗。未知模式字串按 RFC 回退。

## 驗證型別化請求 {#validating-typed-requests}

將 `Valid<T>` 放在路由處理器的最後一個參數。框架先授權，再解碼輸入並執行規則，全部通過後才呼叫處理器。

```rust
use openrust::prelude::*;
use serde::Serialize;

#[openrust::input]
#[derive(Serialize)]
#[validate(anyone)]
struct StorePost {
    #[validate(required, max_length(255))]
    title: String,
}

async fn store(Valid(post): Valid<StorePost>) -> Json<StorePost> {
    Json(post)
}
```

`#[openrust::input]` 會衍生 `Deserialize` 和 `Validate`，也可以明確衍生這兩個 trait。驗證及錯誤路徑使用 `#[serde(rename = "...")]` 與 `#[serde(rename_all = "camelCase")]` 指定的輸入欄位名稱。只需解碼非檔案輸入時，用 `request.parse::<T>().await?`，這一步不執行授權和宣告規則。Request 門面也提供 `Request::parse::<T>()`。需要授權和規則驗證的提交使用 `Valid<T>`。

用 `#[validate(anyone)]` 允許公開提交，用 `#[validate(authenticated)]` 要求使用者已登入。業務授權可自行實作 `ValidatesRequest`。它的 `rules` 掛鉤會收到原有規則，可用 `RuleSet::append_field` 附加依賴請求的條件。已有請求實例時，可用 `request.validate_input::<T>().await?`。

JSON 輸入遵循 Serde 的型別。對於 URL 編碼表單，`count=2` 可解碼成整數，`published=on` 可解碼成 `true`，字串欄位仍以文字讀取。驗證失敗時沿用應用程式的 JSON 錯誤或 Web 重新導向。

型別化請求和查詢用 `#[serde(alias = "...")]` 接受別名，仍按宣告欄位執行同一套規則。規則引用使用宣告的輸入名稱。錯誤鍵優先使用用戶端實際送出的名稱，欄位未送出時使用宣告的輸入名稱。

### 分別指定輸入與輸出名稱 {#serde-input-output-names}

Serde 分別宣告輸入與輸出名稱時，驗證使用反序列化名稱。本例接收 `displayName` 和字面鍵 `group.code`，回傳 JSON 時序列化為 `display-name` 和 `group-code`。兩個方向可以寫在不同屬性中。

```rust
#[openrust::input]
#[derive(serde::Serialize)]
#[serde(rename_all(serialize = "kebab-case"))]
#[serde(rename_all(deserialize = "camelCase"))]
#[validate(anyone)]
struct Contact {
    #[validate(required, min_length(3))]
    display_name: String,

    #[serde(rename(serialize = "group-code"))]
    #[serde(rename(deserialize = "group.code"))]
    #[validate(required, min_length(2))]
    group_code: String,
}
```

### 透過策略授權 {#authorizing-with-a-policy}

表單可以在驗證輸入前呼叫策略方法。在 `PUT /posts/{post}` 等路由上，`route("post")` 依策略參數的 `RouteModel` 型別查找記錄。路由已透過 `.model::<Post>("post")` 綁定模型時，策略使用該綁定。策略與處理器共享解析出的模型，找不到記錄時回傳 404。策略方法可以是同步或非同步函式，接收 `&User` 時要求登入，接收 `Option<&User>` 時可自行判斷訪客權限。可回傳布林值或 `Access`，也可透過 `Result` 回傳兩種結果。策略無需路由參數時可寫 `authorize(PostPolicy::create)`。

```rust
use crate::policies::PostPolicy;

#[openrust::input]
#[validate(authorize(PostPolicy::update, route("post")))]
struct UpdatePost {
    #[validate(required, max_length(255))]
    title: String,
}
```

### 自訂欄位解碼器 {#custom-field-decoders}

欄位使用專用輸入格式時，可以宣告 `#[serde(deserialize_with = "...")]` 或 `#[serde(with = "...")]`。`Valid<T>` 對 JSON 和表單使用同一個解碼器。多個欄位解碼失敗時，回應可依提交時的欄位名稱分別回報錯誤。用 `#[validate(invalid = "...")]` 設定錯誤文案。

同一回應可同時回報解碼錯誤和其他欄位的宣告規則錯誤。解碼失敗的欄位仍可回報已宣告的型別或格式錯誤，缺少或為 null 時可回報必填類錯誤。欄位型別不符時，其自訂業務規則在解碼成功後才執行。

某個欄位解碼失敗時，宣告規則仍可讀取成功解碼的欄位及其文字轉換結果。本例中，提交無效裝置編號並指定模式 `live` 時，會同時收到裝置編號錯誤與簽名缺少錯誤。

使用 Serde 預設序列解碼器的 `Vec` 中，即使某個元素解碼失敗，宣告規則仍可依提交索引讀取已成功解碼的欄位。含自訂集合解碼器或會去除重複值的集合在此錯誤處理過程中使用原始值。

比較解碼值的條件可以讀取成功解碼欄位的 Serde 預設值。對請求本文使用 `required_if` 時，被參照的欄位仍須實際提交。

```rust
use serde::{Deserialize, Deserializer};

fn decode_hex<'de, D: Deserializer<'de>>(source: D) -> Result<u32, D::Error> {
    let input = String::deserialize(source)?;
    u32::from_str_radix(&input, 16).map_err(serde::de::Error::custom)
}

#[openrust::input]
#[validate(anyone)]
struct UpdateDevice {
    #[validate(min_value(1))]
    count: u32,
    #[serde(alias = "legacyId", deserialize_with = "decode_hex")]
    #[validate(invalid = "Enter a hexadecimal device ID.")]
    device_id: u32,
    #[transform(uppercase)]
    mode: Option<String>,
    #[validate(required_if(mode, "LIVE"))]
    signature: Option<String>,
}
```

自訂解碼欄位可以省略時，使用 Serde 的 `default` 宣告預設值。

欄位型別為 `InputNumber` 時，自訂解碼器可呼叫 `InputNumber::deserialize(source)` 讀取 JSON 數字原文。預驗證及相鄰欄位出錯後的欄位診斷也使用相同的數字寫法。

### 根據請求附加規則 {#adding-rules-from-the-request}

在 `ValidatesRequest::rules` 中使用已解碼的表單和目前請求附加規則。下面的訂單表單查找實作了 `RouteModel` 的商品，並按庫存限制數量。處理器隨後呼叫 `request.model("product").await?` 會重用查找結果。授權失敗時不會執行此規則回呼。

```rust
use openrust::prelude::*;
use openrust::validation::{Rule, RuleSet};

use crate::catalog::Product;

#[openrust::input]
struct StoreOrder {
    #[validate(required, min_value(1))]
    quantity: u32,
}

impl ValidatesRequest for StoreOrder {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        Ok(request.user(None).await?.is_some())
    }

    async fn rules(&self, request: &mut Request, rules: RuleSet) -> Result<RuleSet, HttpError> {
        let product: Product = request.model("product").await?;
        Ok(rules.append_field("quantity", [Rule::max_value(product.stock)])?)
    }
}
```

### 流式建構規則 {#fluent-input-rules}

用 `Rules` 依宣告順序加入規則。對同一欄位再次呼叫 `field` 會附加規則。可傳入陣列、迭代器，也可用元組混合規則和建構器。`label` 設定顯示名稱。`nullable` 略過 null 值的一般規則，`sometimes` 在未提交鍵時略過全部規則。

```rust
use openrust::validation::{Rule, Rules};

let rules = Rules::new()
    .field("name", [Rule::required().message("Enter :attribute.")])
    .field("name", [Rule::max_length(20)])
    .label("name", "project name")
    .field("format", (Rule::required(), Rule::regex(r"/\A[a-z]+\z/")))
    .nullable("description");
let input = serde_json::from_value(serde_json::json!({
    "name": "Example",
    "format": "text",
    "description": null
}))?;
rules.validate(&input).await?;
```

規則依賴請求時，實作 `ValidatesRequest::fluent_rules(&self, request: &mut Request, rules: Rules)` 並回傳附加後的 `Rules`。目前的請求可用於查找路由參數和模型。既有的 `ValidatesRequest::rules` 掛鉤繼續接收 `RuleSet`。

### 流式規則的欄位別名 {#fluent-rule-aliases}

用 `alias` 為 `Rules` 驗證的欄位加入請求別名。提交多個名稱時，優先使用主要名稱，其次依宣告順序尋找別名。錯誤鍵使用實際提交的名稱。請求的型別化欄位在流式規則前解碼，這些欄位的解碼別名用 Serde 宣告。

```rust
use openrust::validation::{Rule, Rules};

let rules = Rules::new()
    .field("contact.email", [Rule::required(), Rule::email()])
    .alias("contact.email", "address");
let input = serde_json::from_value(serde_json::json!({
    "contact": {"address": "reader@example.org"}
}))?;
rules.validate(&input).await?;
```

### 用 Rules 驗證巢狀物件與集合 {#fluent-collection-rules}

用 `nested::<T>` 驗證物件，`each::<T>` 驗證清單中的物件，`each_value` 為每項加入規則。型別化項目規則與 `each_value` 一起執行。`keyed` 驗證映射的各項，`nullable_items` 允許項目為 null，`item_label` 設定錯誤訊息中的項目名稱。錯誤保留實際提交的清單索引或映射鍵。

```rust
use openrust::validation::{Rule, Rules};

#[openrust::input]
struct LineItem {
    #[validate(required, max_length(12))]
    sku: String,
}

let rules = Rules::new()
    .nested::<LineItem>("primary")
    .each::<LineItem>("items")
    .each_value("tags", [Rule::string(), Rule::max_length(20)])
    .item_label("tags", "tag")
    .each_value("notes", [Rule::string()])
    .keyed("notes")
    .nullable_items("notes");
let input = serde_json::from_value(serde_json::json!({
    "primary": {"sku": "A12"},
    "items": [{"sku": "B17"}],
    "tags": ["new"],
    "notes": {"public": null}
}))?;
rules.validate(&input).await?;
```

### 物件與集合的形狀錯誤訊息 {#fluent-invalid-messages}

用 `invalid` 設定物件或集合的形狀錯誤提示。用 `item_invalid` 設定集合項目需要物件時的提示。可用 `:attribute` 引用顯示名稱。明確規則失敗時保留該規則的訊息。型別化欄位的 Serde 解碼錯誤可用欄位上的 `#[validate(invalid = "...")]` 自訂。

```rust
use openrust::validation::Rules;

#[openrust::input]
struct ShipmentLine {
    #[validate(required)]
    sku: String,
}

let rules = Rules::new()
    .each::<ShipmentLine>("items")
    .label("items", "shipment items")
    .invalid("items", "Send :attribute as a list.")
    .item_label("items", "shipment item")
    .item_invalid("items", "Send each :attribute as an object.");
let input = serde_json::from_value(serde_json::json!({
    "items": [{"sku": "A12"}]
}))?;
rules.validate(&input).await?;
```

### 請求可以省略的欄位 {#fields-a-request-may-leave-out}

部分更新使用 `Sometimes<T>`。未送出的欄位為 `Sometimes::Missing`，包括 `required` 在內的規則都會略過。送出的欄位為 `Sometimes::Present(value)`，依原本的規則驗證。

```rust
use openrust::prelude::*;

#[openrust::input]
#[validate(anyone)]
struct EditProfile {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,

    #[validate(max_length(1000))]
    bio: Sometimes<Option<String>>,
}
```

`Sometimes<Option<T>>` 收到明確的 null 時會得到 `Present(None)`。用 `is_missing()` 判斷是否保留原值，用 `is_null()` 判斷是否清空可空欄位，用 `present()` 讀取已送出的值。輸入和查詢巨集會補上預設值。手動衍生 Serde 反序列化時，為 `Sometimes` 欄位加上 `#[serde(default)]`。

### 轉換輸入欄位 {#transforming-input-fields}

在 `#[openrust::input]` 或 `#[openrust::query]` 結構體欄位上宣告 `#[transform(lowercase)]` 或 `#[transform(uppercase)]`。大小寫轉換依循 Unicode，可用於字串，以及選用值、清單、集合和映射值中的字串。映射鍵保留原值。泛型欄位的型別支援 `TransformText` 時，也可使用相同宣告。

```rust
#[openrust::input]
#[validate(anyone)]
struct RegisterUser {
    #[transform(lowercase)]
    #[validate(required, email, confirmed)]
    email: String,

    #[transform(uppercase)]
    #[validate(required, min_length(2), max_length(2))]
    country: String,
}
```

型別化請求解碼時會執行轉換，驗證、請求規則及處理器都讀取轉換後的值。預設值、`Request::parse` 和 `Json<T>` 本文解碼也會執行轉換。Web 表單失敗後仍依原始輸入回填。

使用 `confirmed` 時，確認欄位採用宣告的輸入名稱加上 `_confirmation`，主欄位使用別名時也遵循同一規則。驗證器依欄位型別解碼確認值，套用相同轉換後再比較。型別化請求透過 `fluent_rules` 新增的 `Rule::confirmed()` 也採用此規則。

型別化數值欄位會在解碼後比較數值。表單可用 `042` 確認值為 `42` 的欄位。JSON 中整數型別的欄位及確認值都應提交為數字。

### 將輸入儲存到模型 {#saving-the-input-to-a-model}

用 `#[openrust::input(fills = Post)]` 將已驗證欄位連結到模型。模型宣告型別化 `Column<Post, T>` 常數，例如 `Post::HEADLINE` 和 `Post::SUMMARY`。輸入欄位和目標欄名不同時使用 `#[fill(column = "headline")]`。只參與驗證的欄位使用 `#[fill(skip)]`。

```rust
use openrust::{
    http::{HttpError, Json},
    model::create,
    validation::{Sometimes, Valid},
};
use serde_json::{Value, json};

use crate::models::Post;

#[openrust::input(fills = Post)]
#[validate(anyone)]
struct StorePost {
    #[fill(column = "headline")]
    #[validate(required, max_length(60))]
    title: String,
    summary: Sometimes<Option<String>>,
}

async fn store(Valid(form): Valid<StorePost>) -> Result<Json<Value>, HttpError> {
    create!(Post { ..&form }).await?;
    Ok(Json(json!({ "title": form.title })))
}
```

填入範圍由輸入型別宣告的欄位決定。模型仍執行大量賦值白名單、型別轉換和持久化事件。`create!` 中的明確欄位優先。參與填入的欄位支援 `Clone` 時，可以用 `..&form` 繼續使用表單。更新現有記錄用 `update_filled(&mut post, form).await?`。`Sometimes::Missing` 省略該欄，`Sometimes::Present(None)` 向可空欄位寫入 NULL。

### 和已驗證輸入一起使用請求 {#retaining-the-validated-request}

將 `ValidRequest<T>` 放在非同步處理器的最後一個參數，`into_parts()` 以傳值方式傳回 `(T, Request)`。需要修改中介層使用的原始請求時，請將原來帶生命週期的參數遷移為下例中的 `BorrowedValidRequest`。

```rust
async fn store_owned(input: ValidRequest<StorePost>) -> Json<StorePost> {
    let (post, request) = input.into_parts();
    let _client_ip = request.ip();
    Json(post)
}
```

```rust
fn store(
    input: BorrowedValidRequest<'_, StorePost>,
) -> HttpFuture<'_, Result<Json<StorePost>, HttpError>> {
    Box::pin(async move {
        let (post, request) = input.into_parts();
        let _client_ip = request.ip();
        Ok(Json(post))
    })
}
```

透過包裝型別讀取輸入，用 `request()` 查看請求，或用 `request_mut()` 修改請求。`into_parts()` 回傳型別化輸入與借用的請求。用 `HttpFuture` 將處理器的非同步執行繫結到此借用。使用 Request 門面的處理器，可用 `Request::validate_input::<T>().await?` 和 `Request::json_as::<T>().await?` 委派目前的請求。

### 回傳業務驗證錯誤 {#adding-errors-after-validation}

輸入通過宣告規則後，用 `invalid!` 回傳業務驗證的欄位錯誤。欄位可寫識別字、`"items.0.code"` 這類路徑或字串運算式。同一欄位有多則訊息時，傳入清單。

```rust
use openrust::prelude::*;

#[openrust::input]
#[validate(anyone, form = "booking")]
struct Booking {
    #[validate(required)]
    starts_on: String,
}

async fn book(Valid(input): Valid<Booking>) -> Result<&'static str, HttpError> {
    if input.starts_on == "taken" {
        invalid!(starts_on => ["The room is unavailable.", "Choose another day."]);
    }
    Ok("Booked")
}
```

API 用戶端會收到 422 和欄位錯誤。有工作階段的瀏覽器會回到表單並顯示錯誤及舊輸入。用 `#[validate(form = "booking")]` 為錯誤袋命名。送出非空的 `_form` 可指定某個表單實例，宣告規則和後續業務錯誤都使用該實例。若需明確指定錯誤位置，用 `ValidationException::for_form`。

需要先收集多則錯誤時，從 `openrust::validation` 匯入 `InvalidInput`，對每個問題呼叫 `add(field, message)`。有錯誤時用 `Err(errors.into())` 回傳。要跳轉至指定位置，可回傳 `Redirect::to("/cart").with_errors(errors)`。兩種方式皆可用 `errors.for_form("booking")` 指定錯誤袋。

`Valid<T>` 驗證失敗和 `InvalidInput` 觸發的 HTML 自動重新導向也只會暫存目前表單的錯誤。

在同一個重新導向上連續呼叫 `with_errors` 可以保留多個表單的錯誤。同名表單以最後一次的訊息為準。上一個請求的錯誤不會再次寫入快閃資料。

重新導向需要 `_form` 時，會在寫入任何快閃資料前讀取輸入。本文逾時（408）或超限（413）會中止重新導向，不會留下部分快閃資料。所有錯誤袋都透過 `for_form` 指定時，略過這次讀取。不同錯誤袋可以共存，同一錯誤袋以最後一次寫入為準。

用 `view("booking.form", ()).with_errors(&errors)` 直接顯示錯誤，不寫入下一次請求的工作階段。`View` 和 `Redirect` 都接受錯誤物件或其參照。表單名稱依序取明確指定的 `for_form`、已讀取的 `_form`、驗證型別宣告的表單名稱和 `default`。在 MiniJinja 中用 `error("email", form="booking")` 讀取具名錯誤。

### 列舉和 ID 欄位 {#enum-and-id-fields}

為無欄位列舉衍生 `Enum`，使用 Serde 宣告輸入名稱。`one_of` 等規則按解碼後列舉的序列化名稱比對。為單欄位結構體衍生 `Newtype`，可驗證內部值，處理器仍接收獨立的 Rust 型別。

```rust
use openrust::prelude::{Enum, Newtype};

#[derive(serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum Visibility {
    Draft,
    Published,
    TeamOnly,
}

#[derive(serde::Deserialize, Newtype)]
struct CategoryId(i64);

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[validate(one_of("published", "team_only"))]
    visibility: Visibility,
    #[validate(min_value(1))]
    category_id: CategoryId,
}
```

`min_value` 和 `max_value` 按數值比對。像 `CategoryId` 這類元組包裝型別，可以透過 `Params<CategoryId>` 讀取路由參數，也可以傳給路由連結產生函式。字串包裝型別可用 `#[transform(uppercase)]` 或 `#[transform(lowercase)]` 轉換內部文字。

無法辨識的 Serde 列舉成員名稱使用送出欄位的標準列舉驗證訊息，缺少必填欄位則使用必填訊息。回應會指出欄位名稱，省略被拒絕的值及 Serde 的列舉清單。可用 `#[validate(invalid = "請選擇可見性。")]` 自訂欄位無法解碼時的訊息。

### 巢狀輸入物件 {#nested-objects}

巢狀欄位可用 `serde_json::Value` 或 `serde_json::Map<String, Value>` 接收原始 JSON。比較兩個原始 JSON 欄位時，`same` 和 `different` 忽略物件鍵的順序，但保留陣列順序。對物件使用 `contains(1)` 時，只查找值中的數字 `1`，不符合字串 `"1"` 或名為 `"1"` 的鍵。

清單和映射的值可以使用 `jiff::civil::DateTime`、`jiff::civil::Time`、`jiff::Zoned`、`jiff::SignedDuration` 和 `ExactDuration`。條件規則依解析後的值比較前四種型別以及 UUID、ULID 和 IP 位址。例如，IPv6 位址 `::1` 與 `0:0:0:0:0:0:0:1` 相等。`ExactDuration` 不符合文字條件。

為每個巢狀物件定義自己的 `#[openrust::input]` 型別。外層輸入也會執行巢狀物件的規則，包括清單及映射中的物件。只有接收請求的外層型別需要宣告提交授權。

```rust
#[openrust::input]
#[validate(anyone)]
struct StoreOrder {
    shipping: Address,
    billing: Option<Address>,
}

#[openrust::input]
struct Address {
    #[validate(required, max_length(255))]
    city: String,
}
```

用戶端可送出 JSON 物件，表單可用 `shipping[city]` 這類名稱。驗證錯誤會附上位置，例如 `shipping.city`、`items.1.label` 或 `titles.fr.label`。省略選用物件時不會執行其子欄位規則。

手寫規則時使用 `Rule::allowed_keys(["en", "fr"])` 和 `Rule::required_keys(["en"])`。兩者按提交時的鍵名逐字比較，不使用型別轉換後的鍵。陣列索引寫成 `"0"`、`"1"` 等字串。

### 集合規則 {#collection-rules}

在集合欄位宣告 `min_items`、`max_items` 和 `list`，在 `each(...)` 中宣告逐項規則。使用 `bail` 時，集合規則失敗會略過其下的驗證，因此可以用數量上限阻止逐項查詢資料庫。

```rust
use std::collections::BTreeMap;

use openrust::validation::Rule;

#[openrust::input]
#[validate(anyone)]
struct Assignment {
    #[validate(bail, min_items(1), max_items(20), list, each(rule(Rule::exists_named("tags", Some("id")))))]
    tags: Vec<u64>,
    #[validate(allowed_keys("en", "fr"), required_keys("en"), each(nullable, max_length(120)))]
    titles: BTreeMap<String, Option<String>>,
}
```

`required_keys` 檢查鍵是否存在，值可以為 null。逐項錯誤顯示在具體路徑上，例如 `tags.2` 或 `titles.fr`。

清單和映射可用 `contains(...)` 要求包含全部指定值，用 `doesnt_contain(...)` 拒絕任一指定值，用 `distinct` 檢查清單元素或映射值是否重複。

```rust
#[openrust::input]
struct UpdateRoles {
    #[validate(required, contains("member"), doesnt_contain("owner"), distinct)]
    roles: Vec<String>,
}
```

文字比較區分大小寫。比較參數按宣告的成員型別解析，因此 `contains("1")` 能比對 `Vec<u64>` 中解碼後的整數。原始 JSON 成員仍區分字串 `"1"` 和數字 `1`。

在 `Vec<String>` 中，`contains(1)` 不符合 `"1"`。在 `Vec<Decimal>` 中，`contains("1.00")` 能比對 `1.0`。`doesnt_contain` 使用相同的比較規則。映射只比較值，不比較鍵。

對於型別化的十進位數，`confirmed` 將 `1.0` 和 `1.00` 視為相等，`distinct` 會拒絕同時包含這兩個值的清單。比較不會改變解碼後的小數位數。巢狀物件中的集合忽略成員順序，清單則保留順序。

對於 `BTreeSet` 等集合，`max_items` 檢查原始送出數量，`min_items` 檢查解碼後的成員數量。`distinct` 會拒絕在解碼或欄位轉換時合併的重複項。

### 自訂訊息和標籤 {#custom-messages-and-labels}

用 `label = "..."` 設定訊息中的欄位名稱，也可為 `each(...)` 串接 `.label(...)` 替每個元素設定名稱。為單條規則串接 `.message(...)` 可覆寫該條提示。錯誤鍵仍採用送出的欄位路徑。

```rust
#[openrust::input]
struct UpdateRoles {
    #[validate(
        max_items(10).message("最多選擇 :max 個:attribute。"),
        label = "帳戶角色",
        each(max_length(50).message("第 :position 個:attribute不能超過 :max 個字元。"))
            .label("角色"),
    )]
    roles: Vec<String>,
}
```

訊息可用 `:attribute`、`:Attribute` 或 `:ATTRIBUTE` 讀取標籤、用 `:max` 等規則參數，以及用 `:index` 或 `:position` 表示清單位置。首項索引為 0，位置為 1。

送出值無法解碼為宣告的型別時，可用欄位的 `invalid = "..."` 或 `each(...)` 的 `.invalid(...)` 指定提示。

```rust
#[openrust::input]
#[validate(anyone)]
struct ReserveTickets {
    #[validate(required, label = "票數", invalid = "請輸入整數:attribute。")]
    quantity: u32,
    #[validate(each(nullable).label("座位").invalid("第 :position 個座位號碼必須是整數。"))]
    seats: Vec<Option<u32>>,
}
```

`Request::parse` 和型別化查詢也使用這類提示。缺少必填欄位或一般規則失敗時，仍使用對應規則的訊息。

型別化請求、明確解析和型別化查詢可在同一份輸入中回報多個型別錯誤。錯誤路徑包含清單位置、映射鍵、巢狀欄位名稱和 Serde 接受的別名。

映射部分解碼且可還原時，驗證依解碼後的鍵對應還原成員。錯誤路徑保留送出的寫法，包括展開寫法的 IPv6 位址。同一次送出的等價鍵仍會回報衝突。

宣告式清單首次解碼失敗後，後續診斷從失敗位置繼續檢查，並使用送出時的原始索引。

JSON 解碼重試時可略過已讀取的序列前綴。新增錯誤與還原值均以完整序列確認。自訂 Serde 存取器拒絕縮短的序列時，後續重讀使用完整序列。

診斷用預留文字成功讀過某個清單欄位後，後續相同欄位可優先嘗試該文字。這讓解碼器能以更多重讀預算回報原始索引上的錯誤。

`Request::parse` 先檢查宣告欄位，錯誤報告達到上限後結束診斷重讀。驗證需要讀取成功解碼的相鄰欄位時，可還原這些欄位的值供規則判斷。只有原始輸入成功解碼時，請求處理器才會收到解碼值。

### 文字、選項與位數 {#typed-text-rules}

可在型別化輸入上直接宣告文字規則。位數規則計算 ASCII 數字。需要保留前置零時使用 `String`。`same` 和 `different` 與所在物件中被引用欄位的解碼值比較。輸入宣告中的 `one_of` 和 `not_one_of` 依欄位型別解讀文字候選。例如 `"02"` 匹配整數 `2`，`"on"` 匹配 `true`。字串逐字比較，保留前置零並區分大小寫。程式化 `Rule::one_of` 和 `Rule::not_one_of` 對傳入的 JSON 值依型別和值比較。

對於 `Decimal` 欄位，`one_of("1.00")` 接受 `1.0`，`not_one_of("1.00")` 則拒絕它。`required_if` 等條件規則也按十進位數值比較。

對 `jiff::Zoned` 欄位，`one_of` 和 `not_one_of` 比較同一時刻，時區可以不同。浮點候選必須在欄位精度下為有限值。`Option`、`Sometimes` 或 `Box` 包裝的 JSON 值沿用純量比對，例如 `one_of("1")` 接受 JSON 的 `true`。

用 `same` 或 `different` 比較型別化欄位時，`Decimal` 值 `1.00` 等於整數 `1`，但不等於字串 `"1.00"`。兩個集合的成員順序不同仍可相等。

```rust
#[openrust::input]
#[validate(anyone)]
struct UserProfile {
    #[validate(required, alpha_dash, ascii, lowercase, not_one_of("root", "admin"))]
    username: String,
    #[validate(starts_with("+1", "+44"))]
    phone: String,
    #[validate(required, digits(4))]
    pin: String,
    #[validate(same(pin))]
    repeat: String,
}
```

```rust
#[openrust::input]
#[validate(anyone)]
struct JobOptions {
    #[validate(one_of("02", "04"))]
    attempts: u32,
    #[validate(not_one_of("off"))]
    enabled: bool,
}
```

### 數值範圍與小數位數 {#typed-numeric-rules}

數值規則使用十進位比較。`gt`、`gte`、`lt` 和 `lte` 引用同一物件內的另一欄位。`decimal(2)` 要求兩位小數，`decimal(2, 4)` 接受一個範圍。要保留提交值的尾零，請傳送十進位字串並用 `String` 接收。`multiple_of` 使用精確的十進位值進行比較。JSON 數字讀入 `f64` 時會捨入到可表示的值。整數欄位保留整數精度。

```rust
#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: String,
    #[validate(between(0.0, 5.0))]
    minimum_rating: f64,
    #[validate(between(0.0, 5.0), gte(minimum_rating))]
    maximum_rating: f64,
}
```

#### 精確十進位值 {#exact-decimal-values}

精確十進位輸入使用字串解析。整數透過 `From` 轉換，`TryFrom<f32>` 和 `TryFrom<f64>` 轉換有限的二進位浮點值並拒絕非有限值。透過 `with_scale` 調整小數位數，使用 `normalized` 移除尾零。

需要精確十進位運算的金額可使用 `numeric::Decimal`。`Valid<T>` 和 `Request::parse` 會從表單文字、JSON 字串和 JSON 數字中保留 `Decimal` 欄位送出的數字與尾零，包括 `1e400` 之類的值。`Json<T>` 和 `Request::json_as` 同樣保留 `Decimal` 欄位的 JSON 數字原文。Decimal 值會序列化為字串。`round(digits)` 採用四捨六入五成雙。

已宣告的 Decimal 欄位超出有限浮點範圍時，解析後的輸入會以字串保留送出的數字原文，原始 JSON 位元組仍可讀取。物件鍵重複時，型別化解碼會檢查該鍵最後一次出現的值。

用 `openrust::validation::InputNumber` 搭配 `Json<T>`、`Request::json_as` 或已緩衝的 `Request::json` 讀取 JSON 數字原文。`as_str()` 保留送出時的寫法。`as_i64()` 與 `as_u64()` 要求範圍內的整數字面量，`as_f64()` 溢位時回傳 `None`。Serde JSON 會寫出原始數字。

`#[openrust::input]` DTO 可宣告 `InputNumber` 欄位，供 `Request::parse` 或 `Valid<T>` 讀取。巢狀欄位和使用 Serde 別名的欄位皆保留 JSON 數字原文。加上引號的數字屬於字串，解碼為 `InputNumber` 時會出錯。

```rust
use openrust::numeric::Decimal;

#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: Decimal,
}
```

解碼後仍會執行宣告規則。以下輸入接受非負數值，無須恰好兩位小數。

```rust
#[openrust::input]
#[validate(anyone)]
struct ScientificAmount {
    #[validate(required, min_value(0))]
    amount: Decimal,
}
```

### 日期和時間戳 {#typed-temporal-rules}

`%f` 和 `%.f` 接受最多九位小數秒，包含末尾的零。用 `%.3f` 要求小數點後恰好三位。

用 `date` 驗證 `YYYY-MM-DD` 日曆日期，用 `datetime` 驗證帶秒和明確偏移的 RFC 3339 時間戳。`after` 等規則按實際時刻比較時間戳，按日期比較日曆值。規則引用同一物件的欄位。以「今天」為邊界的規則使用應用程式時鐘的 UTC 日期。其他格式的日期和本地時間可用 `date_format` 與 strftime 格式。`time::civil::Date` 與 `time::Timestamp` 欄位會自動檢查對應格式。時間戳規則檢查提交文字，避免解碼的正規化掩蓋閏秒等格式錯誤。

```rust
use openrust::time::{Timestamp, civil::Date};

#[openrust::input]
#[validate(anyone)]
struct Appointment {
    starts_on: Date,
    #[validate(required)]
    starts_at: Timestamp,
    #[validate(required, after(starts_at))]
    ends_at: Timestamp,
    #[validate(date_format("%d/%m/%Y"))]
    booked_on: String,
    #[validate(timezone)]
    timezone: String,
}
```

### URL、識別碼與規則運算式 {#typed-format-rules}

`url` 接受 HTTP 和 HTTPS 絕對網址，可用 `url("https")` 等限制協定。用 `uuid` 驗證帶連字號的 UUID，或用 `uuid(7)` 限制版本。欄位宣告中的規則運算式使用 Rust 語法，無需分隔符號，格式無效會回報編譯錯誤。在程式碼中附加相同規則可用 `Rule::url_schemes`、`Rule::uuid_version`、`Rule::rust_regex` 和 `Rule::rust_not_regex`。

查詢字串接受原始方括號，例如 `?filter[status]=active&sort[]=name`。路徑和片段中的方括號應寫成 `%5B` 和 `%5D`。驗證會保留提交的字串。

查詢字串和表單中的型別化清單接受不連續的數字鍵。例如，`items[10]=pen&items[2]=paper` 解碼為 `["paper", "pen"]`。請使用 `0` 和 `2` 這類標準的非負整數鍵。如果鍵 `10` 的值未通過驗證，錯誤使用提交時的路徑 `items.10`。映射欄位保留其鍵。

不連續的數字鍵清單解碼失敗時，後續診斷依數字鍵順序從失敗項目開始。先前已成功解碼的元素不會再次占用診斷預算。

JSON 中的型別化清單也接受使用這類鍵的物件。例如，`{"items":{"10":"pen","2":"paper"}}` 按與表單相同的順序解碼清單。型別化映射仍接收 `"10"` 和 `"2"` 兩個鍵。

網域名稱可以有一個結尾的 DNS 根點，例如 `https://example.test./`。開頭的點和連續的點會產生空網域標籤，驗證會拒絕這類網址。

使用 `str::Uuid`、`str::Ulid` 或標準函式庫的 IP 位址型別可以接收解析後的值，並自動套用對應的格式規則。

ULID 驗證會檢查正規化前的提交文字。即使欄位型別是 `str::Ulid`，首字元也必須是 `0` 到 `7` 之間的數字。

```rust
use std::net::Ipv6Addr;

use openrust::str::{Ulid, Uuid};

#[openrust::input]
#[validate(anyone)]
struct RegisterDevice {
    #[validate(required, uuid(7))]
    device_id: Uuid,
    key: Ulid,
    address: Ipv6Addr,
    #[validate(url("https"))]
    callback: String,
    #[validate(regex(r"\A[A-Z]{3}-[0-9]{4}\z"))]
    code: String,
}
```

### 型別化輸入的郵件地址 {#typed-email-addresses}

在型別化輸入上用 `#[validate(email)]` 檢查郵件地址語法。它支援國際化網域和本地部分，拒絕未加引號本地部分中的註解，並檢查 UTF-8 本地部分和地址總長度。規則集中的同等檢查用 `Rule::email_address()`，單獨檢查字串用 `validation::valid_email`。需要 RFC 警告處理、DNS 或防欺騙時使用可設定的郵件規則。

```rust
#[openrust::input]
#[validate(anyone)]
struct Subscribe {
    #[validate(required, email)]
    email: String,
}
```

### 型別化輸入的資料庫規則 {#typed-database-rules}

用 `exists` 和 `unique` 在預設連線的資料表中檢查提交值。省略欄名時採用 Rust 欄位名稱，支援請求的 Serde 名稱或別名。`filter` 可用查詢建構器條件限制參與檢查的資料列。用 `each(...)` 檢查每個清單項目；提交量不受限制時同時使用 `bail` 和數量上限。

```rust
use openrust::database::query::Conditions;

fn active() -> Conditions {
    Conditions::default().r#where("active", "=", 1)
}

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[serde(rename = "categoryId", alias = "category")]
    #[validate(required, exists("validation_categories", filter = active()))]
    category_id: u32,
    #[validate(required, unique("validation_posts", "headline", filter = active()))]
    title: String,
    #[validate(bail, max_items(20), each(exists("validation_categories", "category_id")))]
    tags: Vec<u32>,
}
```

#### 查詢模型宣告的欄位 {#typed-model-columns}

在 Eloquent 模型上宣告 `Column<Model, ValueType>`，即可在 `exists` 或 `unique` 中使用它。規則讀取模型的資料表和連線。編譯器核對 Rust 欄位型別，支援集合成員和相容的數值型別。範例中的 `Category` 已實作 `Model`。

```rust
use openrust::database::{eloquent::Column, query::Conditions};

impl Category {
    const ID: Column<Self, i64> = Column::new("id");
    const LABEL: Column<Self, String> = Column::new("label");
}

#[openrust::input]
#[validate(anyone)]
struct ModelLookup {
    #[serde(alias = "selected")]
    #[validate(exists(Category::ID, filter = Conditions::default().r#where("active", "=", 1)))]
    category_id: Option<u32>,
    #[validate(required, unique(Category::LABEL).message("Choose another :attribute."))]
    label: String,
    #[validate(bail, max_items(4), each(exists(Category::ID)))]
    tags: Vec<i32>,
}
```

使用 `Rule::exists` 和 `Rule::unique` 查詢模型欄位。預設連線上的指定資料表可使用 `Rule::exists_in::<T>` 和 `Rule::unique_in::<T>` 按 Rust 型別讀取純量。既有的雙參數 `Rule::unique_named(table, column)` 和 `Rule::exists_named(table, column)` 可繼續用於動態規則。

```rust
use openrust::validation::{DatabaseRules, Rule, Rules};

fn category_rules() -> Rules {
    Rules::new()
        .field("model", [Rule::exists(Category::ID).message("No model matches :attribute.")])
        .field("unique", [Rule::unique(Category::LABEL).message(":Attribute is already used here.")])
        .field("default", [Rule::exists_in::<u32>("typed_default_categories", "id")])
}
```

兩個建構器都支援 `.message(...)` 覆蓋查詢無符合資料或重複時的提示。輸入型別錯誤沿用自己的提示。

使用 `.filter(col("active").eq(1))` 將查詢限定為符合條件的資料列。多個篩選條件必須同時符合，可用 `None::<Conditions>` 省略選用條件。

#### 排除正在更新的資料列 {#unique-ignore-row}

用 `ignore = user` 讓已登入的使用者保留目前的電子郵件地址。驗證器使用目前的驗證守衛，訪客會檢查所有資料列。用 `user("external_key")` 可將同一個使用者識別碼與另一個欄位比較。寫入動作仍須各自授權。

```rust
#[openrust::input]
#[validate(anyone)]
struct UserEmail {
    #[validate(required, unique("validation_exclusion_users", "email", ignore = user))]
    email: String,
}
```

型別化模型欄位可用 `ignore = route("team")`。驗證器與 `Bound<Team>` 共用路由模型查詢，支援按 slug 綁定，最後比對模型主鍵。模型缺失時傳回路由的 404。使用資料表名稱時寫明模型型別 `route::<Team>("team")`。

```rust
#[openrust::input]
#[validate(anyone)]
struct TeamEdit {
    #[validate(required, unique(Team::LABEL, ignore = route("team")))]
    label: String,
}
```

程式化規則提供 `ignore_user()`、`ignore_route::<Team>("team")` 和 `ignore_column("external_key")`。已知明確識別碼時使用 `ignore(id)`，預設欄位為 `id`。可透過 `ignore_column` 指定其他欄位，傳入 `None::<i64>` 代表不排除任何記錄。

`ignore_user()` 優先使用請求守衛的身分，其 ID 必須能序列化為字串或數字。請求使用者與已設定的工作階段使用者屬於同一模型型別時，使用該模型的認證識別欄位；否則使用 `id`。明確指定的 `ignore_column()` 始終優先。

#### 按綁定的路由模型篩選 {#database-route-filters}

資料庫規則可以使用目前路由綁定模型的主鍵。在 `filter` 中寫 `route::<Team>("team")`，並指定模型型別和參數名稱。模型欄位可以用 `eq`、可為空的欄位可以用 `is_null` 建立條件。用 `&`、`|` 和 `!` 組合條件。指定資料表名稱時可透過 `database::query::col` 建立相同條件。

```rust
#[openrust::input]
#[validate(anyone)]
struct AssignLabels {
    #[validate(
        bail,
        max_items(4),
        each(exists(
            Label::ID,
            filter = Label::TEAM_ID.eq(route::<Team>("team"))
                & Label::ARCHIVED_AT.is_null()
                & (Label::ACTIVE.eq(true) | !Label::HIDDEN.eq(true))
        ))
    )]
    labels: Vec<i64>,
}
```

團隊缺失時傳回 HTTP 404。驗證規則和處理器共用同一個路由綁定。程式化規則可用 `filter_with_request` 從請求取得模型查詢 Future，再把它移入篩選器的 Future。

```rust
use openrust::{
    database::query::col,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{DatabaseRules, Rule, RuleSet, Rules},
};

fn unique_label_name(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new().field(
            "name",
            [
                Rule::unique(Label::NAME).filter_with_request(|request| {
                    let team = request.model::<Team>("team");
                    Box::pin(async move {
                        let team = team.await?;
                        let id = team.get_key().cloned().ok_or(HttpError::NotFound)?;
                        Ok(col("team_id").eq(id))
                    })
                }),
            ],
        );
        request.validate(RuleSet::try_from(rules)?).await?;
        Response::json(StatusCode::OK, json!({"verified":true}))
    })
}
```

### 欄位存在與接受確認 {#typed-presence-rules}

`required` 要求提交非空值，整數可以為零，布林值可以為 false。`present` 要求提交鍵，`missing` 要求省略鍵，`filled` 要求已提交的選用鍵有值。`prohibited` 只接受空值或省略。`accepted` 和 `declined` 驗證核取方塊。HTML 表單會省略未勾選的核取方塊，可用 Serde 預設值接收選用布林欄位。

```rust
#[openrust::input]
#[validate(anyone)]
struct RegisterTerms {
    #[serde(default)]
    #[validate(accepted)]
    terms: bool,
    #[serde(default)]
    newsletter: bool,
    #[validate(present)]
    memo: Option<String>,
    #[validate(filled)]
    nickname: Option<String>,
}
```

### 引用其他欄位 {#typed-rule-field-references}

在比較規則中可寫 Rust 欄位名稱或以點號連接的 Rust 欄位路徑。輸入巨集檢查完整的 Rust 欄位名稱，包括開頭的底線，並解析為 Serde 名稱。帶引號的字串直接表示序列化路徑。清單中的每個物件各自解析引用。

```rust
#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct QuantityRange {
    #[serde(rename = "minUnits")]
    _min_units: u64,
    #[validate(gte(_min_units))]
    max_units: u64,
}
```

### 宣告式條件規則 {#declared-conditional-rules}

條件不成立時允許省略的欄位用 `Option<T>`。引用採用 Rust 欄位名稱，支援巢狀欄位和 Serde 改名。清單中的每個物件各自檢查同物件欄位。

```rust
#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct StoreShipment {
    delivery_mode: String,
    #[validate(required_if(delivery_mode, "ship"))]
    address: Option<String>,
    #[validate(prohibited_if(delivery_mode, "ship"))]
    pickup_notes: Option<String>,
}
```

`required_with` 和 `required_with_all` 分別檢查任一或全部引用欄位是否有值。`required_without` 和 `required_without_all` 檢查空值。`present_*` 和 `missing_*` 判斷請求是否提交對應的鍵，明確傳入 null 也算提交。當前欄位有值時，`prohibits` 要求引用的欄位均為空。

文字比較區分大小寫。布林值和數值也匹配等價的請求文字，例如 `"on"` 匹配 `true`，`"2"` 匹配 `2`。依賴其他欄位的核取方塊狀態時，使用 `required_if_accepted`、`required_if_declined`、`prohibited_if_accepted` 或 `prohibited_if_declined`。`accepted_if` 和 `declined_if` 則檢查當前欄位的核取方塊值。

### 已解碼欄位的條件比較 {#decoded-conditional-rules}

用 Rust 欄位名稱引用浮點數、日期或時間欄位時，按解碼後的型別比較。讀數轉為 `f32` 後等於 `0.3` 時，必須填寫 `reading_note`。`2025-01-01T12:00:00Z` 與規則中的偏移時間表示同一時刻，因此必須填寫 `time_note`。

```rust
use openrust::time::Timestamp;

#[openrust::input]
#[validate(anyone)]
struct SensorReading {
    reading: f32,
    observed: Timestamp,
    #[validate(required_if(reading, 0.3))]
    reading_note: Option<String>,
    #[validate(required_if(observed, "2025-01-01T07:00:00-05:00"))]
    time_note: Option<String>,
}
```

加引號的欄位路徑使用序列化後的欄位名稱和原始值比較規則。

### 型別化集合的條件比較 {#aggregate-conditional-rules}

列表按順序比較元素。集合按成員比較，忽略順序和重複值。映射比較鍵以及各鍵對應的解碼值。下例中，`[2, 3]` 和 `[3, 2, 3]` 都要求填寫 `reason`。

```rust
use std::collections::BTreeSet;

#[openrust::input]
#[validate(anyone)]
struct ShipmentGroups {
    groups: BTreeSet<u32>,
    #[validate(required_if(groups, [3, 2]))]
    reason: Option<String>,
}
```

### 型別化結構體的條件 {#struct-conditional-rules}

型別化結構體依序列化名稱和已解碼型別比較宣告欄位，忽略比較物件中結構體未宣告的鍵。比較物件省略的鍵以 null 處理。本例提交讀數 `0.3000000005` 且沒有偏移量時，必須填寫 `notes`。加引號的欄位路徑仍比較完整物件。

Serde 預設值即使沒有提交，也參與型別化比較。本例省略 `revision` 時解碼為 `1`。請求正文的欄位存在檢查仍依實際提交判斷。

```rust
use serde_json::json;

#[openrust::input]
struct Reading {
    #[serde(alias = "sample")]
    value: f32,
    offset: Option<i32>,
    #[serde(default = "standard_revision")]
    revision: u32,
}

fn standard_revision() -> u32 {
    1
}

#[openrust::input]
#[validate(anyone)]
struct Calibrate {
    readings: Vec<Reading>,
    #[validate(required_if(readings, json!([{"value":0.3,"revision":1,"source":"lab"}])))]
    notes: Option<String>,
}
```

### JSON 值的條件比較 {#json-conditional-rules}

對衍生了 `database::Json` 的型別，條件規則比較欄位解碼後重新序列化得到的完整 JSON 值。比較物件和陣列時保留成員型別。純量條件沿用一般的布林和數值轉換。在這個範例中，提交 `{"locale":"fr"}` 或使用 Serde 別名提交 `{"language":"fr"}`，都必須填寫 `confirm`。

```rust
use openrust::database;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize, Serialize, database::Json)]
struct Preferences {
    #[serde(alias = "language")]
    locale: String,
}

#[openrust::input]
struct Profile {
    preferences: Preferences,
    #[validate(required_if(preferences, json!({"locale":"fr"})))]
    confirm: Option<String>,
}
```

### 程式化條件規則 {#programmatic-conditional-rules}

以 `_value` 結尾的條件建構方法接收欄位路徑和一個型別化比較值。巢狀欄位從所屬物件查找依賴。字串區分大小寫。陣列和物件按完整值比較。

```rust
use openrust::validation::{Rule, Rules, ValidationResult};
use serde_json::{Map, Value};

async fn validate_shipment(input: &Map<String, Value>) -> ValidationResult<()> {
    Rules::new()
        .field("address", [Rule::required_if_value("delivery", "ship")])
        .field("signature", [Rule::required_if_value("registered", true)])
        .field("pickup_code", [Rule::prohibited_unless_value("delivery", "pickup")])
        .validate(input)
        .await
}
```

依賴另一個輸入欄位時使用 `required_if_value`。既有的 `required_if` 接收布林值或回呼。依賴欄位未提交時，`required_if_value` 會略過。其他型別化條件比較 null 時，也匹配缺少的依賴欄位。用 `RuleValue::try_from` 轉換 `i128` 和 `u128`。超出驗證器精確表示範圍的 JSON 整數會被拒絕。

對於 `i64` 和 `u64` 欄位，`required_if` 在 JSON 和表單中都能區分最大值與相鄰的較小整數，也能區分 `i64::MIN` 和 `i64::MIN + 1`。超出範圍的整數會按提交的欄位名稱回傳 422，不會觸發相依欄位的必填錯誤。

`f32` 和 `f64` 欄位只接受有限值。語法正確但超出欄位範圍的 JSON 數字（如 `f32` 的 `1e39` 或 `f64` 的 `1e309`）依提交欄位回傳 422。表單中的 `NaN` 和 `inf` 也回傳 422。JSON 語法錯誤（如 `1e+`）回傳 400。

清單以 `rows` 提交時，`Valid<T>` 和 `Json<T>` 使用提交的欄位名稱和原始索引回報錯誤，例如 `rows.0.wire` 和 `rows.2.wide`。中間的有效項目不會改變錯誤索引。

## 驗證傳入請求 {#validating-incoming-requests}

在處理器中直接呼叫 `request.validate(rules).await?`。它使用應用程式驗證器和目前請求，只傳回通過驗證的輸入。失敗走正常的 JSON 422 或 Web 重新導向／Session 錯誤管線。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};

fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("title", "required|string|max:255")])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

用 `request.validate_with_bag("post", rules).await?` 選擇具名錯誤包。Request 門面轉發至同一實例方法。在驗證中介軟體中，Precognition 會依 `Precognition-Validate-Only` 篩選欄位，並在預驗證成功時提前傳回，後續業務邏輯不會執行。一般路由動作不參與預驗證執行；需要預驗證時使用 Form Request 或驗證中介軟體。

## 資料庫驗證規則 {#database-validation-rules}

用 `exists:table,column` 要求存在符合條件的資料列，用 `unique:table,column` 拒絕已有的值。省略欄位名稱時使用欄位名，在資料表名稱前加 `connection.` 可指定具名連線。兩條規則都使用寫入連線。陣列形式的 `exists` 用一次查詢檢查所有不同的值是否存在。

字串規則的參數值含逗號時，用雙引號包住該值，如 `exists:directory.references,reference,namespace,"team,west"`。用於排除資料列的文字 ID 如 `001` 會保留前導零。陣列存在性驗證按純量字串形式統計不同輸入。

```rust
use openrust::validation::{Rule, RuleSet, ValidationResult};

fn account_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([
        ("account_id", "required|integer|exists:directory.accounts"),
        ("ref", r#"exists:directory.references,reference,namespace,"team,west""#),
    ])?
        .field("email", [
            Rule::unique_named("directory.accounts", Some("email"))
                .without_trashed(None)
                .into(),
        ])
}
```

流暢介面支援附加查詢條件和軟刪除篩選。更新資料列時，用 `ignore` 傳入可信的識別碼，或將應用程式已解析並授權的模型傳給 `ignore_model`。並行寫入的唯一性由資料庫唯一約束保證。

`r#where` 接收欄位或 `DatabaseWhere::callback`，以及單一或陣列型別化綁定值。陣列轉為 `where_in`；`where_not` 的陣列轉為 `where_not_in`，包含空陣列。回呼或空值約束明確傳入 `Value::Null`：Rust 無法多載方法參數數量或省略一般參數。回呼共用原巢狀查詢條件，明確空值佔位不增加 SQL 條件。使用範例前須設定名為 `directory` 的資料庫連線。

```rust
use openrust::{database::Value, validation::{Rule, RuleSet, ValidationResult, rules::DatabaseWhere}};
fn directory_rules() -> ValidationResult<RuleSet> {
    RuleSet::new()
        .field("id", [Rule::exists_named("directory.accounts", Some("account_id"))
            .r#where(DatabaseWhere::callback(|query| query.r#where("tenant", "=", 7).or_where("tenant", "=", 8)), Value::Null)
            .where_null("deleted_at").into()])?
        .field("email", [Rule::unique_named("directory.accounts", Some("email"))
            .r#where("tenant", [7, 8]).where_null("deleted_at").into()])
}
```

## 表單請求驗證 {#form-request-validation}

### 建立表單請求 {#creating-form-requests}

```sh
./artisan make:request StoreArticleRequest
./artisan make:request Admin/StoreArticleRequest
```

命令建立 `app/http/requests/store_article_request.rs`，巢狀名稱寫入 `admin/` 子模組。產生型別實作 `FormRequest`、衍生 `Default`，並提供 `authorize` 和 `rules`。預設拒絕授權，使用前須明確撰寫授權邏輯；規則初始為空，由應用程式宣告欄位。

在 `app/http/mod.rs` 宣告 `pub(crate) mod requests;`，並在 `app/http/requests/mod.rs` 宣告產生檔案的模組，例如 `pub(crate) mod store_article_request;`。Rust 需要編譯期模組宣告；產生器保留既有模組檔案。之後以 `ValidatedFormRequest<StoreArticleRequest>` 作為動作的型別參數。

`-f`／`--force` 覆寫既有檔案；不加選項重複產生會報告衝突、保留內容並結束為 0，與通用產生器契約一致；無效名稱或寫入錯誤結束為 1。`./artisan stub:publish` 發布 `stubs/request.rs.stub`，修改後用於後續產生。巢狀名稱接受 `/` 或 `\`，亦支援 `App/Http/Requests/StoreArticleRequest`。

將 `ValidatedFormRequest<F>` 宣告為 action 的型別參數。路由在呼叫 action 前建立表單請求，依序準備輸入、授權、驗證並呼叫 `passed_validation`。授權拒絕回傳 HTTP 403。

```rust
use openrust::{
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, Response, StatusCode},
    routing::RoutingError,
    support::facades::Route,
    validation::{RuleSet, ValidationResult},
};

#[derive(Default)]
struct StoreUser;

impl FormRequest for StoreUser {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("name", "required|string")])
    }
}

async fn store(form: ValidatedFormRequest<StoreUser>) -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, form.validated().all())
}

fn register() -> Result<(), RoutingError> {
    Route::post("/users", store)?;
    Ok(())
}
```

表單請求實作 `Default` 以便建立。需要建構依賴時，可在容器中為表單型別註冊暫時繫結。一般控制器方法用 `ControllerDispatcher::with_form_request`，資源控制器用 `ResourceController::action_with_form_request`。兩種控制器皆可接收原始請求及其路由參數。需要明確驗證時呼叫 `validate_resolved`。

## 檔案驗證 {#validating-files}

手動驗證 multipart 時使用 `Data::from_request`。FormRequest 會自動包含上傳檔案。透過 `validated.file` 讀取已驗證的檔案，支援 `attachments.0` 等點路徑。JSON 檢視中的檔案位置表示為 null。

### 型別化 multipart 欄位 {#typed-multipart-fields}

上傳欄位可以宣告為 `UploadedFile`、`Option<UploadedFile>` 或 `Vec<UploadedFile>`。`Valid<T>` 執行規則後把實際上傳檔案交給處理器。`Request::parse` 可以只解碼檔案及其他欄位。上傳內容取自 multipart 檔案分段，支援欄位別名。

```rust
use openrust::http::UploadedFile;

#[openrust::input]
#[validate(anyone)]
struct UploadProfile {
    #[validate(required, image, max_kilobytes(2048))]
    avatar: UploadedFile,
    #[serde(alias = "document")]
    #[validate(mimes("pdf"), max_kilobytes(10240))]
    resume: Option<UploadedFile>,
    #[validate(file, min_items(1), mimes("image/*"))]
    photos: Vec<UploadedFile>,
}
```

檔案規則也接受清單和有鍵的集合。每個成員都須是檔案且通過規則，空集合驗證失敗。檔案數量用 `min_items` 和 `max_items` 限制。

| 屬性 | 檢查內容 |
| --- | --- |
| `file` | 上傳檔案 |
| `image` | JPEG、PNG、GIF、BMP 或 WebP 的內容簽章 |
| `mimes("pdf", "video/*")` | 按副檔名、MIME 類型或 MIME 類別比對內容簽章 |
| `extensions("csv")` | 用戶端檔名的副檔名，忽略大小寫 |
| `min_kilobytes(10)` | 檔案至少有 10 × 1,024 位元組 |
| `max_kilobytes(2048)` | 檔案最多有 2,048 × 1,024 位元組 |

變更檔名或提交其他 MIME 標頭來上傳檔案，不會改變內容檢查結果。`image` 屬性排除 SVG。CSV 和一般文字沒有受支援的內容簽章。可用 `extensions("csv")` 檢查提交的檔名，並另外驗證內容。

程式化規則使用 `Rule::uploaded_file()` 直接取得 `Rule`。`Rule::file()` 繼續傳回可設定的 `File` 建構器。

```rust
use openrust::validation::{Rule, Rules};

fn attachment_rules() -> Rules {
    Rules::new().field("attachment", [
        Rule::required(),
        Rule::uploaded_file(),
        Rule::mimes(["pdf", "image/*"]),
        Rule::max_kilobytes(5120),
    ])
}
```

也可以驗證已建構的輸入。呼叫 `Validate::validate()` 會檢查 Rust 值持有的檔案，包括巢狀欄位。這會執行宣告的規則，無須 HTTP 請求授權。

```rust
use openrust::validation::{Validate, ValidationError};

async fn validate_profile(profile: &UploadProfile) -> Result<(), ValidationError> {
    profile.validate().await
}
```

### 字串規則與檔案建構器

`mimes` 和 `mimetypes` 從檔案內容推斷類型，`extensions` 檢查用戶端檔名的副檔名。內容和副檔名都有要求時可同時使用。用 `image:allow_svg` 或 `File::image(true)` 接受 SVG。`size`、`min`、`max` 和 `between` 以 KiB 計量檔案大小，每 KiB 為 1,024 位元組。

內容偵測會將 JSON 物件和陣列辨識為 `application/json`，將 CSV 內容辨識為純文字，並將空上傳辨識為 `application/x-empty`。需要檢查用戶端檔名的 CSV 副檔名時，使用 `extensions:csv`。

用 `dimensions` 限制寬、高或長寬比。比例可寫成小數或 `16/9` 這樣的分數。圖片規則允許的 SVG 會略過點陣圖尺寸限制。用 `encoding:UTF-8` 或 `File::default().encoding("UTF-8")` 檢查檔案位元組。可使用 UTF-8、ASCII、UTF-16、UTF-32、SJIS、CP932 和 EUC-CN 等受支援的編碼名稱。Windows Shift-JIS 擴充使用 CP932 或 SJIS-win。

單位元組檔案可用 `encoding:CP850` 或 `File::default().encoding("ArmSCII-8")` 驗證。CP850 接受所有位元組。ArmSCII-8 以及存在未定義位置的 Windows 和 ISO 編碼依 PHP mbstring 的字表拒絕這些位元組。編碼驗證保留上傳檔案的原始位元組。

驗證東亞雙位元組檔案時，請選擇檔案實際使用的編碼。`encoding:BIG-5` 和 `encoding:EUC-KR` 檢查標準位元組範圍，對應的 Windows 擴充可用 `File::default().encoding("CP950")` 或 `File::default().encoding("UHC")`。各編碼依 PHP mbstring 的字表拒絕不完整位元組對與未分配位置。

`encoding:EUC-CN` 驗證該編碼已分配的雙位元組位置，`encoding:CP936` 驗證 Windows 的位元組範圍。`encoding:GB18030` 和 `File::default().encoding("GB18030-2022")` 都遵循 PHP mbstring，接受相同的雙位元組及四位元組序列。

日文 EUC 檔案可依實際字表使用 `encoding:EUC-JP` 或 `encoding:eucJP-win`。Fluent 檔案規則也支援 `File::default().encoding("CP51932")` 和 `File::default().encoding("EUC-JP-2004")`。各變體已分配的雙位元組及三位元組位置依 PHP mbstring 驗證。

Shift-JIS 檔案驗證也支援 `SJIS-mac`、`SJIS-2004`、`SJIS-Mobile#DOCOMO`、`SJIS-Mobile#KDDI` 和 `SJIS-Mobile#SOFTBANK`。依實際編碼選擇規則，例如 `encoding:SJIS-mac` 或 `File::default().encoding("SJIS-Mobile#SOFTBANK")`。SoftBank 變體也會驗證舊式表情跳脫序列。

`encoding:ISO-2022-JP` 和 `encoding:JIS` 驗證日文跳脫序列，並要求輸入結束前切回 ASCII。檔案規則也支援 `ISO-2022-JP-MS`、`ISO-2022-JP-2004`、`ISO-2022-JP-MOBILE#KDDI` 及 `CP50220` 至 `CP50222`，各變體依 PHP mbstring 驗證字表和結束狀態。

HZ、EUC-TW 和 ISO-2022-KR 檔案可用 `encoding:HZ`、`File::default().encoding("EUC-TW")` 或 `encoding:ISO-2022-KR` 驗證。HZ 和 ISO-2022-KR 的跳脫與移位依循 PHP mbstring，EUC-TW 檢查 CNS 11643 第 1、2、14 平面的已分配位置。

四種行動版 UTF-8 按標準 UTF-8 驗證位元組。可用 `encoding:UTF-8-Mobile#DOCOMO` 或 `File::default().encoding("UTF-8-Mobile#SOFTBANK")`，另外兩個名稱為 `UTF-8-Mobile#KDDI-A` 和 `UTF-8-Mobile#KDDI-B`。驗證保留原始位元組中的私用區字元。

TIFF 和 ICO 上傳可以使用 `file` 和 `dimensions:width=100,height=100` 一起驗證。TIFF 從第一個影像目錄取得尺寸，ICO 從位元深度最高的項目取得尺寸，位元深度相同時取最後一個。尺寸驗證只讀取中繼資料。`image` 規則排除 TIFF 和 ICO。

PSD 和 JPEG 2000 上傳也可以使用這組規則。JP2 從第一個根層級碼流讀取尺寸，裸 JPEG 2000 碼流從 SIZ 標記讀取尺寸。`image` 規則也排除這兩種格式。

相同的中繼資料驗證也支援 IFF 點陣圖、WBMP、XBM，以及未壓縮或使用 zlib 壓縮的 SWF。SWF 的尺寸來自舞台矩形。

```rust
use openrust::{
    contracts::validation::Validator as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, Rule, RuleSet, rules::File},
};

fn upload(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Data::from_request(request).await?;
        let rules = RuleSet::new().field("image", [
            Rule::required(),
            File::image(false)
                .dimensions(Rule::dimensions().min_width(256).ratio("1/1"))
                .max("2mb")
                .into(),
        ])?;
        let validated = Validator::make(data, rules)?.validate().await?;
        let size = validated.file("image").map(|file| file.get_size());
        Response::json(StatusCode::OK, serde_json::json!({ "size": size }))
    })
}
```

### 傳輸編碼 {#transfer-encoding}

用 `base64` 驗證標準格式的 Base64 字串。上傳檔案的 `encoding:BASE64` 按 PHP mbstring 檢查字元表，允許 `=`、空格、定位字元及 CR/LF 出現在任意位置。`Quoted-Printable`、`HTML-ENTITIES` 和 `UUENCODE` 的 mbstring 相容檢查接受任意位元組。

```rust
use openrust::validation::{Rule, RuleSet, ValidationResult, rules::File};

fn transfer_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([("value", "required|base64")])?
        .field("upload", [Rule::required(), File::default().encoding("BASE64").into()])
}
```

### UTF-7 與 UTF7-IMAP {#utf7-encoding}

用 `UTF-7` 檢查標準 UTF-7，用 `UTF7-IMAP` 檢查 IMAP 的變體。兩者都會檢查移位段中的 UTF-16 碼元，拒絕錯誤的代理對和非零填充位元。UTF7-IMAP 的每個移位段都須以 `-` 結束。

```rust
use openrust::validation::{RuleSet, ValidationResult};

fn mailbox_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([
        ("subject", "required|string|encoding:UTF-7"),
        ("folder", "required|string|encoding:UTF7-IMAP"),
    ])
}
```

## 驗證錯誤回應格式

請求預期 JSON 時，驗證失敗回傳 HTTP 422，本文包含 `message` 和依欄位索引的 `errors`。展開後的欄位用點路徑表示，例如 `users.0.email`。可在目前語言的 `lang/<locale>/validation.json` 中覆寫規則訊息和欄位名稱。

規則路徑中的字面點號、星號和反斜線須以反斜線跳脫。完整路徑連同分隔符號和跳脫字元最多占 1,024 個 UTF-8 位元組，萬用字元展開後的路徑同樣受此限制。

自動驗證和型別化解碼累計達到 1,000 個失敗欄位，或欄位鍵與訊息累計達到 256 KiB 的 UTF-8 位元組時，停止新增錯誤。達到或超過位元組閾值的那筆錯誤會保留，第一筆錯誤也適用。

## 顯示驗證錯誤

啟用工作階段的 Web 路由驗證失敗時，會重新導向表單，並將錯誤及送出的輸入快閃至下一次請求。Blade 檢視透過 `$errors` 取得目前請求的錯誤包。可用 `request.old(Some("profile.name"))` 回填欄位。

重新導向依序使用明確設定的目標、同源 Referer、工作階段記錄的上一頁。上一頁的查詢字串會保留。沒有可用目標時會重新導向至 `/`。

### 命名錯誤包

在驗證器上呼叫 `validate_with_bag("profile")`，或覆寫 `FormRequest::error_bag`，即可指定錯誤包。在 Blade 中，`$errors->profile->name` 選取該包內 name 欄位的訊息。

### 排除敏感輸入

密碼欄位會從舊輸入排除。可在 `with_exceptions` 中用 `dont_flash` 註冊額外路徑。

```rust
use openrust::foundation::configuration::Exceptions;

fn configure(exceptions: &mut Exceptions) {
    exceptions.dont_flash(["profile.secret"]);
}
```
## 標準規則與驗證鉤子

規則解析支援 `numeric`、`date`、`in:a,b`、`regex:/pattern/u`、`required_if:field,value`、`exclude_if:field,value`、`accepted`、`url`、`uuid`、`array:key1,key2`。`array:key1,key2` 拒絕清單外的鍵；`in` 與 `array` 組合時逐項檢查陣列。被排除的欄位及上傳檔案不會出現在已驗證資料中，規則按宣告順序執行。

預設 `integer` 遵循 PHP 整數驗證，包含部分整數值浮點數和 `true`；`integer:strict` 只接受 JSON 整數，`boolean:strict` 只接受 JSON 布林值。數值大小規則支援負數和小數閾值，使用十進位比較。科學記號指數超出 -1000 至 1000 時傳回執行錯誤。

尺寸規則只在宣告 `numeric`、`integer` 或 `decimal` 時比較數值；其餘字串按字元數、陣列按項數、上傳檔案按 KB 計算。錯誤訊息類型由宣告的規則決定，優先順序為數值、array/list、檔案、字串。布林值和 null 使用純量文字長度；浮點數在比較前沿用 14 位有效數字的純量轉換。驗證結果保留原輸入類型。

浮點數先依 PHP 預設的 14 位有效數字轉為文字，例如浮點值 `1e13` 通過、`1e14` 不通過，而整數值 `100000000000000` 通過。`regex` 只接受字串或數值；布林值與未宣告 `nullable` 的 `null` 不通過。

正則包含 `|` 時，使用 `RuleSet::field` 的規則陣列並透過 `Rule::parse` 解析，避免被當成規則分隔符號。支援 PCRE2 修飾符 `i m s x u A U J n D S X r`；`D` 使 `$` 僅比對輸入末尾，多行模式下遵循 PCRE2 原生語義。`S` 接受但不額外 study，`X` 沿用 PCRE2 既有的嚴格跳脫檢查，`r` 限制 ASCII 與非 ASCII 字元間的大小寫折疊。忽略模式開頭的 ASCII 空白和修飾符間的空格／換行；未知修飾符（含修飾符間的定位字元）傳回 `InvalidRule`。

`Validator::after` 在規則檢查後執行，可追加錯誤。`sometimes` 按條件追加規則，萬用字元回呼收到所在父項。`stop_on_first_failure(true)` 在不同欄位間停止檢查，`bail` 只停止目前欄位。`safe()` 必須在驗證成功後呼叫，只公開已驗證資料。

FormRequest 順序為 `prepare_for_validation`、`authorize`、`with_validator`、驗證和 `after`、`passed_validation`。授權或驗證失敗不執行業務方法。攜帶 `Precognition-Validate-Only` 的預驗證成功後不呼叫 `passed_validation`；未帶該標頭時可能先呼叫，再短路業務方法。驗證器按請求隔離。

## 使用驗證後的資料 {#working-with-validated-input}

`Validator::safe()` 在驗證成功後傳回 `support::ValidatedInput`；`ValidatedFormRequest::safe()` 借用已驗證的結果。`only`、`except` 按具體巢狀路徑篩選，`merge` 傳回新結果，`collect` 傳回既有的 `Collection<RequestValue>`。原資料保持不變，借用和擁有式迭代均提供頂層鍵值對。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};
use serde_json::json;

fn store_safe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input = request.validate(RuleSet::parse([
            ("name", "required|string"),
            ("email", "required|email"),
        ])?).await?;
        let selected = input.only(&["name", "email"])?;
        let without_email = input.except(&["email"])?;
        let merged = input.merge(json!({"role": "reader"}))?;
        let collection = input.collect();
        Response::json(StatusCode::CREATED, json!({
            "selected": selected,
            "without_email": without_email,
            "merged": merged,
            "collection": collection,
            "name": input["name"],
        }))
    })
}
```

子集保留為型別化的 `ValidatedInput`，而非無型別陣列，以保留篩選和合併後的上傳檔案控制代碼。透過 `file()` 或型別化集合讀取檔案；JSON 投影將檔案表示為 `null`，不公開本機路徑。`to_array()` 和索引讀取此 JSON 投影。`contracts::support::{ValidatedData, Arrayable, ArrayAccess}` 提供對應泛型契約。手動建構 `ValidatedInput::new` 不執行驗證；不可信輸入應透過請求或驗證器處理。

## 列舉與值清單 {#rule-enum}

`Rule::r#enum::<E>()` 和 `rules::Enum<E>` 透過既有 `BackedEnum` 映射驗證應用列舉。`only`、`except` 接收列舉成員；非空 `only` 清單優先。`when`、`unless`、`when_else` 按條件設定同一個規則；Rust 沒有可選函式參數，`when_else` 明確傳入兩個分支。JSON 保持後備純量，不轉換成 Rust 列舉物件。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::BackedEnum,
    validation::{Rule, RuleSet},
};

#[derive(PartialEq)]
enum ServerStatus { Pending, Active }

impl BackedEnum for ServerStatus {
    type Backing = String;
    fn try_from_backing(value: String) -> Option<Self> {
        match value.as_str() {
            "pending" => Some(Self::Pending),
            "active" => Some(Self::Active),
            _ => None,
        }
    }
}

fn store_status(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Rule::r#enum::<ServerStatus>()
            .when(true, |rule| rule.only([ServerStatus::Active]));
        let data = request.validate(RuleSet::new()
            .field("status", [Rule::required(), rule.into()])?).await?;
        Response::json(StatusCode::CREATED, data)
    })
}

fn store_zone(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = request.validate(RuleSet::new()
            .field("zone", [Rule::required(), Rule::r#in(["first-zone", "second-zone"]).into()])?
            .field("topping", [Rule::not_in(["sprinkles", "cherries"]).into()])?).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

`Rule::r#in`、`rules::In`、`Rule::not_in`、`rules::NotIn` 保留每個清單成員邊界，包括逗號和引號。成員接收 `Into<serde_json::Value>`，重用既有純量轉換；清單中的應用列舉明確映射為後備值。`r#` 是 Rust 關鍵字所需語法，不改變方法名稱。型別化規則與一般規則放入同一個陣列時使用 `.into()`。

## 型別化輸入的自訂規則 {#native-custom-rules}

實作 `validation::ValidationRule`，在 `#[validate(...)]` 中引用規則的 Rust 名稱即可。也可以在規則集中使用 `Rule::custom(Slug)`。 規則宣告可以使用 Rust 運算式，例如 `Slug`、`checks::Slug::new()` 或帶泛型參數的建構運算式。逐項規則 `each(...)` 同樣支援這些寫法。

```rust
use openrust::validation::{Field, RuleError, ValidationRule};

pub struct Slug;

impl ValidationRule for Slug {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(value) if value.chars().all(|c| c.is_ascii_lowercase() || c == '-') => Ok(()),
            _ => Err(field.reject("The :attribute field must be a slug.")),
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct StoreArticle {
    #[validate(required, max_length(100), Slug)]
    slug: String,
}
```

`field.value` 讀取目前的驗證值，上傳檔案可用 `as_file()` 存取。`field.get("country")` 從同一個物件（包含清單項目）讀取其他欄位，`field.input.get("country")` 從完整輸入讀取。可透過 `Message::new(template).with("country", country)` 設定自訂預留位置，`Slug.message("請選擇有效的 :attribute。")` 可以覆寫該欄位的提示。`field.label()` 和 `field.other_label("country")` 讀取驗證器使用的欄位標籤。

規則可以等待資料庫查詢並透過 `?` 傳遞服務錯誤。`field.reject(...)` 透過範本回傳欄位錯誤。`RuleError::invalid(...)` 原樣顯示文字，保留其中看起來像預留位置的內容。前面加 `bail` 時，已有規則失敗會跳過後續檢查。`implicit()` 回傳 `true` 時也檢查缺漏、空字串和可空欄位中的 null。

### 讀取目前請求 {#custom-rule-request}

透過 `Valid<T>`、`ValidRequest<T>` 或 `request.validate(rules)` 執行規則時，可以用 `field.request(rule_name)` 讀取請求標頭和路由中繼資料。獨立驗證呼叫同一規則時回傳包含規則名稱的執行錯誤。

原生 `Query<T>` 處理器及目前請求的 `Request::query_as` 也可讀取同一請求。請在請求借用釋放前等待查詢驗證完成。單獨使用 Axum 擷取器時，規則也可從不含本文的請求檢視讀取請求標頭、URI 和請求擴充資料。

```rust
use openrust::validation::{Field, RuleError, ValidationRule};

struct RequestRegion;

impl ValidationRule for RequestRegion {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let request = field.request("request_region")?;
        let region = request.headers().get("x-region").and_then(|value| value.to_str().ok());
        if region.is_some() && field.value.and_then(|value| value.as_str()) == region {
            Ok(())
        } else {
            Err(field.reject("The region does not match this request."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct RegionalInput {
    #[validate(RequestRegion)]
    region: String,
}

#[openrust::query]
struct RegionalQuery {
    #[validate(RequestRegion)]
    region: String,
}
```

### 規則中的陣列、物件和上傳檔案 {#custom-rule-input-view}

用 `field.input.array(path)` 依陣列順序讀取元素，用 `field.input.object(path)` 讀取物件的鍵和值。這兩個檢視借用既有的上傳檔案。讀取根物件可用 `field.input.fields()`。輸入值的 `as_array()` 和 `as_object()` 提供 JSON 檢視。

路徑可使用宣告的輸入名稱或請求實際提交的別名。相鄰欄位的標籤使用相同對應。

`field.submitted_value()` 讀取目前欄位型別轉換前的值。`field.input.submitted()` 依用戶端送出時使用的鍵讀取完整輸入，包括別名及上傳檔案。這兩個入口讀取經過請求中介層和輸入準備的解析結果。例如表單送出的 `2` 在此檢視中仍為字串，型別化驗證值則可以是數字。

用 `InputValue::as_exact_number` 將 JSON 數值讀取為 `InputNumber`，再用 `as_str()` 取得含尾端零和指數寫法的數字文字。型別轉換改變目前值時，可從送出的欄位讀取原值。對 `InputValue` 做窮舉比對時，需要處理 `Number` 分支。

使用 `InputValue::get` 按字面鍵讀取物件。`value.get("a.b")` 讀取鍵 `a.b`，而 `value.get("a").and_then(|a| a.get("b"))` 讀取巢狀成員。鍵不存在或值不是物件時回傳 `None`。物件內的上傳檔案和數字原文會保留。窮舉比對時需增加 `InputValue::Container` 分支，也可以改用存取方法。

使用 `value.at(0)` 讀取陣列首項。`value.array()` 和 `value.object()` 走訪型別化成員，保留上傳檔案和數字原文。`as_array()` 和 `as_object()` 回傳 JSON 檢視。

```rust
use openrust::http::UploadedFile;
use openrust::validation::{Field, InputValue, RuleError, ValidationRule};

struct StartsWithManifest;

impl ValidationRule for StartsWithManifest {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let submitted = field.input.submitted();
        let first = submitted.array("documents")
            .or_else(|| submitted.array("attachments"))
            .and_then(|mut files| files.next());
        if first.and_then(InputValue::as_file)
            .is_some_and(|file| file.get_client_original_name() == "manifest.txt")
        {
            Ok(())
        } else {
            Err(field.reject("Upload manifest.txt as the first attachment."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct Upload {
    #[serde(alias = "documents")]
    #[validate(StartsWithManifest)]
    attachments: Vec<UploadedFile>,
}
```

## 鏈式規則建構器 {#fluent-rule-builders}

`rules::{StringRule, ArrayRule, Numeric, Date}` 編譯到既有規則管線，共用執行順序、錯誤訊息、萬用字元依賴和驗證投影。匯入 `RuleBuilder` 後可鏈式設定字串和陣列，同時保留既有 `Rule::min`、`Rule::max` 建構器；Rust 不允許靜態建構器與固有實例方法同名。型別化建構器也可直接透過 `.into()` 傳入。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleBuilder, RuleSet},
};

fn store_policy(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("name", [Rule::required(), Rule::string().alpha_dash(true).min(2).max(20)])?
            .field("amount", [Rule::required(), Rule::numeric(false).min(1).max(100).decimal(2, Some(2)).into()])?
            .field("starts_on", [Rule::required(), Rule::date().format("Y-m-d").after("2023-12-31").into()])?
            .field("website", [Rule::required(), Rule::url().protocols(["https"]).into()])?
            .field("id", [Rule::required(), Rule::uuid().version(4).into()])?
            .field("address", [Rule::required(), Rule::ip().version(4)?.into()])?
            .field("zone", [Rule::required(), Rule::timezone(["per_country", "US"]).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}

fn store_typed(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::validation::rules::{ArrayRule, Numeric, StringRule};
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("name", [StringRule::new().min(2).max(20).into()])?
            .field("profile", [ArrayRule::new(["name", "email"]).min(1).into()])?
            .field("count", [Numeric::new(true).integer(true).min(1).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_condition(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::validation::RuleCondition;
    Box::pin(async move {
        let required = RuleCondition::callback(|data| Ok(data.as_value()["requires_title"] == true));
        let rules = RuleSet::new()
            .field("title", [Rule::required_if(required).into()])?
            .field("metadata", [Rule::when(true, vec![Rule::array()], Vec::new()).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}

```

`Numeric` 支援小數位、位數、比較、倍數和嚴格整數檢查；小數邊界明確使用 `BigDecimal`。`Date` 支援格式、前後／相等、開閉區間及 today／now 快捷方法，重用目前應用時鐘和時區。日期參數接收字串或 `support::Date`，日期物件在新增約束時按當時格式轉換。建構器支援 `when`、`unless`、`when_else`。

`rules::{Url, Uuid, IpAddress, Distinct, Timezone}` 實作 `contracts::validation::ParameterizedRule`，自訂實作透過 `Rule::parameterized` 接入。`Rule::distinct().strict().ignore_case()` 設定元素比較。IP 版本接收 4 或 6，其他值傳回錯誤。URL 協定、UUID 版本（含 `nil`／`max`）及 `numeric:strict` 也支援字串規則。`integer_strict()`、`boolean_strict()` 在保留原零參數建構器的同時提供嚴格版本。

`Rule::when`、`Rule::unless` 在萬用字元展開前編譯選擇完整規則清單；`RequiredIf`、`RequiredUnless`、`ExcludeIf`、`ExcludeUnless`、`ProhibitedIf`、`ProhibitedUnless` 等布林／回呼物件按展開後的屬性編譯。`RuleCondition::lazy` 接收零參數回呼，`callback` 接收既有型別化 `Data`。條件在 `set_data`、`set_rules` 後重新執行，不在每次驗證時重複執行。

### 具名規則工廠 {#named-rule-factories}

具名工廠與字串規則使用同一個驗證器。`rules::{AcceptedIf, DeclinedIf, MissingIf, MissingUnless, PresentIf, PresentUnless}` 接收欄位及單一或清單比較值。`RequiredWith`、`RequiredWithout`、`PresentWith` 等欄位清單規則明確接收陣列或迭代器；Rust 方法沒有可變參數。參數化規則保留逗號和引號邊界。`ArrayKeys`、`Contains`、`DoesntContain`、`Regex`、`NotRegex` 也能作為實際型別透過 `.into()` 使用。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleBuilder, RuleSet},
};
fn store_factories(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("username", [Rule::required(), Rule::regex("/^[a-z]+$/").into(), Rule::confirmed().custom_field("confirmation")])?
            .field("terms", [Rule::accepted_if("account_type", ["personal", "business"]).into()])?
            .field("nickname", [Rule::exclude_with("username").into()])?
            .field("email", [Rule::required_without(["phone", "mobile"]).into()])?
            .field("settings", [Rule::present_if("account_type", "business").into()])?
            .field("profile", [Rule::array_keys(["name", "email"]).into()])?
            .field("roles", [Rule::contains(["reader"]).into(), Rule::doesnt_contain(["admin"]).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
```

`Confirmed::new().custom_field("confirmation")` 與 `Rule::confirmed().custom_field("confirmation")` 選擇自訂確認欄位。`CurrentPassword::new().guard("web")` 或 `Rule::current_password(None).guard("web")` 選擇具名認證 guard，取代預設選擇；需要實際認證 guard 及已設定的雜湊器。`Rule::file()` 傳回 `File`；`Rule::image_file(false)` 傳回 `ImageFile`。ImageFile 共用檔案大小、副檔名、編碼與尺寸限制；允許 SVG 時明確傳入 `true`。

## 接收資料與驗證器的規則 {#accessing-additional-data}

實作 `DataAwareRule::set_data` 接收目前型別化 `Data`，包括上傳中繼資料；實作 `ValidatorAwareRule::set_validator` 接收同一個驗證器的控制代碼。分別透過 `Rule::data_aware`、`Rule::validator_aware` 接入，兩種 trait 都實作時使用 `Rule::aware`。穩定 Rust 無法動態發現 `dyn ValidationRule` 上的可選 trait，因此由適配器明確選擇 setter；`Rule::custom` 保持一般無狀態入口。

```rust
use openrust::{
    contracts::validation::{DataAwareRule, ValidationRule, ValidatorAwareRule},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{
        Data, Rule, RuleContext, RuleFailure, RuleSet, ValidationError,
        ValidationFuture, ValidationResult, ValidatorHandle,
    },
};
use serde_json::{Value, json};

#[derive(Default)]
struct MatchesConfirmation { expected: Option<Value> }
impl DataAwareRule for MatchesConfirmation {
    fn set_data(&mut self, data: &Data) -> ValidationResult<()> {
        // 只保留当前规则需要的字段，不复制整份输入。
        self.expected = data.as_value().get("confirmation").cloned();
        Ok(())
    }
}
impl ValidationRule for MatchesConfirmation {
    fn validate<'a>(
        &'a self, _: &'a RuleContext<'_>, _: &'a str, value: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            Ok(if value == self.expected.as_ref() {
                Vec::new()
            } else {
                vec![RuleFailure::new("validation.confirmed")]
            })
        })
    }
}

#[derive(Default)]
struct NeedsReview { validator: Option<ValidatorHandle> }
impl ValidatorAwareRule for NeedsReview {
    fn set_validator(&mut self, validator: ValidatorHandle) -> ValidationResult<()> {
        self.validator = Some(validator);
        Ok(())
    }
}
impl ValidationRule for NeedsReview {
    fn validate<'a>(
        &'a self, _: &'a RuleContext<'_>, _: &'a str, _: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            let validator = self.validator.as_ref().ok_or(ValidationError::NotValidated)?;
            validator.with(|validator| {
                if validator.get_value("review")? == Some(&json!(true)) {
                    validator.errors_mut().add("review", "需要人工复核。");
                }
                Ok(())
            })?;
            Ok(Vec::new())
        })
    }
}

fn store_aware(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("value", [Rule::required(), Rule::data_aware(MatchesConfirmation::default())])?
            .field("status", [Rule::required(), Rule::validator_aware(NeedsReview::default())])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
```

同時實作兩個 trait 時，先執行 `set_data`，再執行 `set_validator`，最後執行 `validate`。一般缺失／空字串／nullable 跳過也跳過 setter，隱式規則沿用既有排程。setter 使用 `&mut self` 和 `ValidationResult<()>`，失敗進入原異常管線。只有同一狀態感知規則物件的 setter 與驗證期間循序借用，一般規則不加該鎖。

`ValidatorHandle::with` 安全讀寫原驗證器的值、訊息和錯誤包，`with_async` 支援非同步借用；巢狀衝突借用傳回錯誤，不無限等待。控制代碼僅在目前規則任務有效，完成或取消後失效，不繼承到新建子任務；同一驗證器執行期間禁止遞迴驗證。`RuleContext` 和已提供的 `Data` 是不可變快照，修改後應透過控制代碼讀取即時狀態。後續規則讀取更新後的值，取消時將原驗證器還給呼叫端。

`RuleContext::file()` 提供傳給規則的原始值所對應的上傳檔案，即使 setter 已取代該欄位仍可讀取。`context.data` 是 setter 執行後的快照，透過控制代碼讀取驗證器即時狀態；規範跳脫路徑保留在內部，規則參數接收可顯示的屬性名稱。

## 訊息包 {#message-bags}

使用 `MessageBag` 收集有序欄位錯誤，`ViewErrorBag` 管理具名包。`add` 去重，`merge(&other)` 保留重複。`first(key, format)` 在沒有訊息時傳回空字串。`get(key, format)` 傳回 `MessageLookup::Exact` 或保留欄位名的萬用字元映射；僅在確實需要扁平訊息時呼叫 `into_messages()`。

```rust
use openrust::support::{MessageBag, ViewErrorBag};

let mut messages = MessageBag::new([("email", ["Invalid email"])]);
messages.add_if(true, "name", "Required");
assert_eq!(messages.first(Some("email"), None), "Invalid email");
assert!(messages.has_any(["email", "phone"]));
messages.set_format(":key: :message");
assert_eq!(messages.first(Some("name"), None), "name: Required");
let mut errors = ViewErrorBag::new();
errors.put("profile", messages);
assert_eq!(errors.get_bag("profile").count(), 2);
assert_eq!(errors.count(), 0);
```

具名包計數及轉發的唯讀方法只針對 `default` 包。讀取缺失包不會登記它；用 `get_bag_mut` 修改已有包，或用 `put` 新增包。JSON 儲存原始訊息，不受顯示格式影響；反序列化恢復預設格式。訊息列表使用連續的 Rust 索引，JSON 選項遵循 Serde，不提供 PHP 陣列索引、JSON 位元旗標或執行期動態方法分派。


## 純量與數字位數規則

使用 `ascii`、`alpha`、`alpha_dash` 和 `alpha_num` 限制字元。三個 alpha 規則接受 `ascii` 參數，預設支援 Unicode 字母和組合標記，後兩者還接受數字。`list` 要求從零開始的連續整數鍵。位址格式使用 `ip`、`ipv4`、`ipv6` 和 `mac_address`；`hex_color` 接受以 `#` 開頭的 3、4、6 或 8 位十六進位顏色。

`json` 驗證純量中的 JSON 文字，剖析器接受少於 128 層的容器巢狀結構。`digits:n`、`digits_between:min,max`、`min_digits:n` 和 `max_digits:n` 按純量轉換後的 ASCII 數字計數，正負號及小數點不能通過數字位數規則。`decimal:n` 或 `decimal:min,max` 檢查小數位數，不接受科學記號。缺少必要參數或邊界不是數字時傳回 `InvalidRule`。這些規則沿用缺失欄位、空白字串和 `nullable` 行為；必須提供值時同時使用 `required`。

使用 `lowercase`、`uppercase` 檢查 Unicode 大小寫，不修改輸入。`starts_with:a,b`、`ends_with:a,b`、`doesnt_start_with:a,b`、`doesnt_end_with:a,b` 接受字串和數字，以任一非空參數比對。`not_regex:/pattern/flags` 拒絕符合的值，模式語法與 `regex` 相同；非法模式傳回 `InvalidRule`。模式含管道字元時，透過 `RuleSet` 傳入單獨的 `Rule::parse` 結果。

## 欄位存在與條件規則

`missing` 要求欄位缺失，明確傳入 `null` 也算存在。`filled` 允許缺失，但已提供的欄位不能是空值。`declined` 接受 `no`、`off`、`0`、整數零、`false` 字串或布林假值。`prohibited` 允許缺失和空值，拒絕已填寫的值。`same:other` 使用嚴格相等，`different:other,third` 對每個已提供的關聯欄位檢查嚴格不等。

條件存在規則包括 `accepted_if`、`declined_if`、`missing_if`、`missing_unless`、`missing_with`、`missing_with_all`、`present_if`、`present_unless`、`present_with`、`present_with_all`。條件必填使用 `required_unless`、`required_with`、`required_with_all`、`required_without`、`required_without_all`、`required_if_accepted`、`required_if_declined`。存在檢查把 null 視為存在；必填檢查還考慮空字串和空陣列。條件參數中的萬用索引按目前欄位展開。

`prohibited_if`、`prohibited_unless`、`prohibited_if_accepted`、`prohibited_if_declined` 和 `prohibits` 按條件拒絕已填寫的欄位。`exclude`、`exclude_unless`、`exclude_with`、`exclude_without` 從驗證結果移除符合的欄位，並移除子欄位錯誤和上傳檔案。排除按宣告順序執行，前面的必填失敗可能提早停止欄位驗證。`nullable` 不跳過隱式的存在規則。

## 陣列成員與格式規則

`array_keys:a,b` 限制允許的鍵；`required_array_keys:a,b` 要求全部鍵存在，`in_array_keys:a,b` 要求至少一個鍵存在。`contains:a,b` 對每個指定值使用寬鬆比較；`doesnt_contain:a,b` 以嚴格比較拒絕列出的字串。`not_in:a,b` 反轉 `in`；同時使用 `array` 時，反轉的是整個陣列的檢查結果。

`in_array:pool.*` 對展開的候選欄位使用嚴格相等檢查。`distinct` 在宣告的萬用欄位中拒絕重複值；`strict` 保留純量型別區別，`ignore_case` 對字串使用 Unicode 正則大小寫比對。`date_format:Y-m-d,Y/m/d` 接受任一給定格式，並檢查格式化結果與原輸入是否相等，錯誤訊息顯示第一個格式。`ulid` 檢查 26 個字元及首字元範圍。

`multiple_of:0.1` 檢查精確十進位餘數，除數為零時始終失敗。輸入或除數的科學記號指數超出 -1000 至 1000 時傳回執行錯誤。可透過 `:unexpected` 自訂額外陣列鍵的錯誤說明；`:Unexpected` 只將整段列表的首字元大寫，`:UNEXPECTED` 將全部字母大寫。

## 日期、大小與 DNS

`before:other`、`before_or_equal:other`、`after:other`、`after_or_equal:other` 和 `date_equals:other` 將日期與字面量或另一欄位比較，使用應用程式時區及測試時鐘。未宣告 `date_format` 時按整秒比較，宣告格式時納入微秒。要求輸入本身是有效日期時，同時使用 `date` 或 `date_format`。

`gt:other`、`lt:other`、`gte:other` 和 `lte:other` 比較數值、字串字元數、陣列項數或檔案 KB 數。數值輸入也可與字面量門檻比較；欄位值應同型別，雙方均為數值時可跨數值型別。每條比較規則獨立決定數值分類，不改變後續大小規則。

`timezone` 接受內建 IANA 2025b 資料中的精確識別碼。`timezone:all_with_bc` 包含相容別名，`timezone:asia` 等參數限制地區，`timezone:per_country,CN` 按國家篩選。識別碼區分大小寫，群組與國家參數不區分大小寫。無效群組或國家參數長度傳回 `InvalidRule`。

`active_url` 要求主機存在 DNS A 或 AAAA 紀錄，使用非同步 DNS 查詢，不因作業系統能解析數字 IP 就判為成功。`validator.set_dns_resolver(resolver)` 接受 Hickory 0.25 解析器，可指定名稱伺服器、逾時與重試策略；DNS 查詢失敗即驗證失敗。測試時用 `validator.fake_dns_lookups(true)` 對目前驗證器啟用僅檢查主機名稱的行為，傳入 `false` 恢復實際 DNS 查詢。開關按實例隔離，並行驗證器互不影響。

## 修改驗證器

用 `get_data`、`get_value` 和 `get_rules` 讀取輸入及展開後的規則。`get_rules` 按宣告順序傳回 `(欄位路徑, 規則)`，路徑使用原生跳脫。`set_value` 更新一個具體路徑，拒絕萬用字元。`set_data` 替換輸入，並恢復最近一次 `set_rules` 或工廠建立時的規則。`add_rules` 合併暫時規則；`append_rules` 同時將合併後的宣告作為下次重設的基準。

`set_custom_messages` 合併訊息。`set_attribute_names`、`set_value_names` 替換對應映射；`add_custom_attributes`、`add_custom_values` 按欄位合併。`get_localizer`、`set_localizer` 讀取或替換錯誤訊息使用的譯器。在驗證執行之外修改後，會捨棄快取的成功結果和錯誤，需要重新執行 `validate().await`，再讀取 `validated()` 或 `safe()`。

`get_exception`、`set_exception` 使用型別化函式 `fn(MessageBag, Option<&Localizer>) -> ValidationException`，可自訂實際拒絕回應的狀態、錯誤包及重新導向。固定回傳型別替代執行期例外類別名稱及繼承，每個驗證器獨立保存工廠。

## 註冊驗證擴充

在服務提供者中用 `Validator::extend` 註冊一般規則，`extend_implicit` 註冊缺失或空值也必須執行的規則，`extend_dependent` 註冊參數引用其他欄位的規則。名稱可用 `ProjectCode` 或 `project_code`，宣告統一使用 `project_code`。工廠建立驗證器時複製目前註冊項，後續註冊不會改變已建立的執行個體。

```rust
use openrust::support::facades::Validator;

Validator::extend("upper_code", |_, value, _, _| {
    Ok(value.and_then(serde_json::Value::as_str)
        .is_some_and(|value| value.chars().all(|ch| ch.is_ascii_uppercase())))
}, Some(":attribute 必須由大寫字母組成。"))?;
```

回呼接收欄位名稱、`Option<&Value>`、參數及唯讀驗證器，傳回 `ValidationResult<bool>`。一般規則略過缺失和空字串；`nullable` 略過 null，`sometimes` 仍限制缺失欄位。隱式規則可檢查缺失、空字串及 null。依賴規則將 `items.*.other` 替換為目前項目的具體路徑。執行錯誤透過 `Err` 傳播，不視為一般驗證失敗。非同步規則繼續使用 `Rule::custom` 和 `ValidationRule`。

用 `Validator::replacer` 註冊訊息替換回呼，參數為訊息、欄位、規則名稱、參數列表及唯讀驗證器，傳回最終訊息。先選擇自訂或翻譯訊息並替換欄位名稱，再呼叫替換器；註冊替換器後，由它處理 `:min` 等規則參數。`Factory::resolver` 接收並傳回擁有的驗證器，用於建立時的定制。Rust 使用閉包及明確解析的服務，不支援執行期 `Class@method` 字串或動態驗證器子類別。

單一驗證器可使用 `add_extension`、`add_implicit_extension`、`add_dependent_extension` 和 `add_replacer`；對應複數方法接受 `(String, Arc<回呼>)`。這些修改會清除既有驗證結果，需要再次驗證。

工廠預設 `exclude_unvalidated_array_keys()`：父欄位宣告無參數 `array` 或 `list` 且有子欄位規則時，只傳回經過驗證的子鍵。用 `include_unvalidated_array_keys()` 將之後建立的驗證器切換為包含父欄位全部鍵；呼叫 `exclude_unvalidated_array_keys()` 恢復預設。`array:name,email` 已明確限制允許鍵，不採用此裁剪策略。單一驗證器的 `exclude_unvalidated_array_keys` 布林欄位可獨立調整，`validated()` 和 `safe()` 隨即採用新策略。

## 自訂訊息與欄位顯示名稱 {#custom-validation-messages}

需要可選訊息和欄位顯示名稱時使用 `validate_with(rules, messages, attributes)`；具名錯誤包使用 `validate_with_bag_and_options(bag, rules, messages, attributes)`。Request 門面提供相同入口；原有 `validate` 和 `validate_with_bag` 預設行為不變。Rust 用額外方法表達 PHP 的可選參數。

```rust
use std::collections::BTreeMap;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};

fn store_with_messages(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("title", "required|string|min:3")])?;
        let messages = BTreeMap::from([("title.required".into(), "Please provide :attribute.".into())]);
        let attributes = BTreeMap::from([("title".into(), "article title".into())]);
        let data = request.validate_with(rules, messages, attributes).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

手動建立驗證器時呼叫 `Validator::make_with(data, rules, messages, attributes)`。Form Request 可覆寫 `messages()` 和 `attributes()`，兩者傳回 `BTreeMap<String, String>`。這些入口復用應用程式驗證工廠，保留 JSON 422、Web 重新導向／錯誤包和 Precognition；訊息只影響本次驗證器，不修改共用翻譯。

## 拒絕未知欄位 {#failing-on-unknown-fields}

在 `FormRequest::fail_on_unknown_fields` 傳回 `Some(true)`，拒絕正文中未宣告規則的欄位。`Some(false)` 明確關閉此表單的策略，預設 `None` 繼承應用程式預設值；應用程式預設關閉。

```rust
use openrust::{
    foundation::http::FormRequest,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{RuleSet, ValidationResult},
};

struct StoreArticle;

impl FormRequest for StoreArticle {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }

    fn fail_on_unknown_fields(&self) -> Option<bool> {
        Some(true)
    }
}

fn store_strict(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = StoreArticle.validate_resolved(request).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

在 Provider 的 boot 階段，透過 `app.container().make::<FormRequestDefaults>()?` 取得 `foundation::http::FormRequestDefaults`，呼叫 `fail_on_unknown_fields(true)`。這裡以應用程式狀態替代上游行程靜態開關，避免一個應用程式改變另一個應用程式。策略核對正文葉子鍵，支援巢狀、萬用字元宣告和確認欄位；查詢參數、上傳檔案、`_token` 和 `_method` 不在此拒絕範圍。只有 `array` 規則並不代表任意子鍵都獲授權。失敗復用已翻譯的 `validation.prohibited`、JSON 422 或 Web 錯誤包；Precognition 亦在成功回應前執行此檢查。

具名錯誤包亦可使用 `@error` 及其 `@else` 回退分支：

```blade
@error('title', 'article')
    <span>{{ $message }}</span>
@else
    <span>—</span>
@enderror
```

### 型別化輸入中的未知欄位 {#typed-unknown-fields}

型別化輸入可在結構體上宣告 `#[serde(deny_unknown_fields)]`。未宣告的鍵會依送出欄位名稱回報 `prohibited` 錯誤，空值亦然。宣告只作用於目前結構體；需要拒絕未知鍵的巢狀結構體須分別宣告。

```rust
use openrust::prelude::*;

#[openrust::input]
#[serde(deny_unknown_fields)]
#[validate(anyone)]
struct ArticleInput {
    title: String,
}

async fn store(Valid(article): Valid<ArticleInput>) -> Json<String> {
    Json(article.title)
}
```

`Valid<T>`、`Request::parse` 和 `Json<T>` 透過 HTTP 422 JSON 回應傳回欄位錯誤，嚴格的 `Query<T>` 則回傳 400。使用 `Valid<T>` 的 Web 表單可在重新導向後從表單錯誤袋讀取錯誤。

## 產生規則物件 {#creating-custom-rules}

使用不同名稱，分別產生一般規則和隱式規則：

```sh
./artisan make:rule Uppercase
./artisan make:rule RequiredTitle --implicit
```

檔案分別位於 `app/rules/uppercase.rs` 和 `app/rules/required_title.rs`。在 `app/rules/mod.rs` 宣告模組，並在 `app/mod.rs` 匯出 `rules` 模組；匯入產生的型別後交給 `Rule::custom`。支援 `Admin/Uppercase` 等巢狀名稱。`-i` 等同於 `--implicit`；`-f` / `--force` 覆寫既有檔案。不帶 force 的重名操作回報衝突並保留原檔案。

執行 `./artisan stub:publish` 後，可透過 `stubs/rule.rs.stub` 與 `stubs/rule.implicit.rs.stub` 自訂產生範本。兩種範本最初均回傳空失敗清單；隱式標誌本身不代表欄位必填。請在 `validate` 中實作拒絕邏輯，例如下文所示。範本使用模組限定匯入，型別命名為 `RuleContext`、`Box`、`Option` 或 `Result` 也不會與內部名稱衝突。

## 欄位層級閉包 {#using-closures}

直接向 `Rule::custom` 傳入同步閉包，無需應用程式層級註冊。參數為目前規則上下文、已還原跳脫的欄位名稱和 `Option<&Value>`，傳回 `RuleFailure` 清單。執行錯誤進入既有 HTTP 例外管線；規則物件保留既有非同步 `ValidationRule::validate` 契約。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleContext, RuleFailure, RuleSet, ValidationResult},
};
use serde_json::Value;

fn store_callback(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Rule::custom(|_: &RuleContext<'_>, attribute: &str, value: Option<&Value>| -> ValidationResult<_> {
            Ok(if value.and_then(Value::as_str) == Some("foo") {
                vec![RuleFailure::new(format!("The {attribute} is invalid."))]
            } else {
                Vec::new()
            })
        });
        let rules = RuleSet::new().field("title", [Rule::required(), Rule::string(), rule])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

## 隱式規則物件 {#implicit-rules}

覆寫 `ValidationRule::is_implicit()`，在欄位缺失、為空或 null 時亦執行，包括 nullable 欄位；`sometimes` 仍跳過缺失欄位。旗標本身不會拒絕輸入，是否傳回失敗由規則決定。普通閉包跳過缺失欄位、原始空字串和 nullable null；正常 HTTP 的空字串轉 null 發生在請求驗證前。`RuleContext::data` 借用本驗證器輸入，不向共用規則物件複製狀態。失敗訊息的翻譯鍵使用驗證器目前的翻譯器；本介面不提供ValidatorAware setter。

```rust
use openrust::{
    contracts::validation::ValidationRule,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleContext, RuleFailure, RuleSet, ValidationFuture, ValidationResult},
};
use serde_json::Value;

struct RequiredTitle;

impl ValidationRule for RequiredTitle {
    fn is_implicit(&self) -> bool { true }

    fn validate<'a>(
        &'a self,
        _context: &'a RuleContext<'_>,
        _attribute: &'a str,
        value: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            Ok(if value.is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())) {
                vec![RuleFailure::new("validation.required")]
            } else {
                Vec::new()
            })
        })
    }
}

fn store_implicit(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("title", [Rule::bail(), Rule::custom(RequiredTitle), Rule::string()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

## 翻譯規則失敗訊息 {#translating-validation-messages}

呼叫 `RuleFailure::translate`，傳入目前 `RuleContext`、替換參數與可選語言；`None` 使用目前驗證器語言。可使用 `lang/fr/rules.json` 中的 `rules.invalid` 等應用詞條。`translate_choice(context, count, replacements, locale)` 額外透過既有翻譯器選擇複數分支。每條失敗單獨保存選擇，不改變其他失敗或請求語言。缺少詞條保留鍵名，字面訊息仍替換參數；明確翻譯的訊息不被通用規則訊息覆寫。請使用 `RuleFailure::new` 建構失敗，翻譯標誌不進入 HTTP 序列化回應。明確的上下文借用原翻譯器並立即解析訊息，避免隱藏全域狀態和延遲語言選擇。

```rust
use openrust::validation::{RuleContext, RuleFailure};
use std::collections::BTreeMap;

fn localized_failure(context: &RuleContext<'_>) -> RuleFailure {
    RuleFailure::new("rules.invalid").translate(
        context,
        BTreeMap::from([("token".into(), "X".into())]),
        Some("fr"),
    )
}
```

## 任一完整規則組 {#rule-any-of}

`Rule::any_of` 接收多組備選規則。一組中的全部規則通過即可，成功後不再執行後續組；`rules::AnyOf::new` 提供相同建構器。缺失欄位也必須拒絕時，請在外層另加 `required`。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleSet},
};

fn store_choice(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let choice = Rule::any_of([
            vec![Rule::email()],
            vec![Rule::string(), Rule::min(6)],
        ]);
        let rules = RuleSet::new().field("contact", [Rule::required(), choice.into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_contact(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let choice = Rule::any_of([
            RuleSet::parse([("email", "required|email")])?,
            RuleSet::parse([("name", "required|string|min:6")])?,
        ]);
        let rules = RuleSet::new().field("contact", [Rule::required(), choice.into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

關聯輸入可傳入由 `RuleSet` 構成的備選組，每組驗證各自的欄位映射。子驗證器使用目前應用工廠，保留擴充、資料庫存在性驗證、自訂訊息和欄位顯示名稱；巢狀組內的上傳檔案保留型別化控制代碼。檢查規則組不會用子驗證器篩選後的結果替換外層值；需要拒絕額外欄位時，應宣告允許的陣列鍵。

此規則與其他驗證門面一樣，需要作用中的應用門面範圍。空備選清單拒絕已提供的值；單個空規則組則通過。所有組失敗時，在外層欄位回報 `validation.any_of`，並支援該規則的自訂訊息。

## 編譯每項規則 {#accessing-nested-array-data}

`Rule::for_each` 傳回 `NestedRules`。回呼在建立驗證器時執行，先於欄位驗證，接收目前值和展開後的屬性名稱。傳回 `Vec<Rule>` 表示目前值的規則，或傳回欄位相對於目前值的 `RuleSet`。替換整份資料或規則會重新編譯，重複驗證不會重複執行回呼。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleSet},
};
use serde_json::Value;

fn store_each(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("companies", [Rule::array()])?
            .field("companies.*.id", [Rule::for_each(|_value, _attribute| {
                Ok(vec![Rule::required(), Rule::integer(), Rule::min(1)])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_bulk(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("items", [Rule::array()])?
            .field("items.*.bulk", [Rule::sometimes(), Rule::parse("boolean:strict")?])?
            .field("items.*.quantity", [Rule::for_each_with(|_value, _attribute, _flat, item| {
                let bulk = item.and_then(|item| item.get("bulk")).and_then(Value::as_bool) == Some(true);
                Ok(vec![Rule::required(), Rule::integer(), Rule::min(if bulk { 10 } else { 1 })])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_nested(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("items", [Rule::array()])?
            .field("items.*", [Rule::for_each(|_value, _attribute| {
                RuleSet::parse([("id", "required|integer"), ("tag", "sometimes|string")])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

需要完整四個參數時，使用 `Rule::for_each_with` 或 `NestedRules::new`：目前值、屬性名稱、收集後的扁平資料和父項上下文。扁平映射使用規範轉義路徑，字面點與巢狀路徑不會互相覆蓋。自訂編譯器可實作 `contracts::validation::CompilableRules`，並呼叫 `Rule::compile`。傳回清單中的資料庫規則繼續使用既有工廠和存在性驗證器。 需要按檔案資訊編譯時，使用 `Rule::for_each_context` 或 `NestedRules::with_context`：`NestedRuleContext::file()` 讀取原型別化檔案，`data` 保留原始輸入，`flattened` 保留目前收集的映射；其中 `attribute` 是規範轉義路徑。自訂編譯器可透過 `CompilableRules::compile_context` 使用相同上下文。

編譯後的欄位保留萬用字元訊息比對、錯誤位置、Precognition 選擇和 validated 欄位篩選。既有不傳回 Result 的 `set_data` / `set_rules` 會保留編譯錯誤，下次 `get_rules` 或驗證傳回原錯誤種類；修正資料或規則後恢復。空的型別化映射仍序列化為 JSON 物件，不把 PHP 陣列／物件歧義引入既有回應契約。

## 陣列錯誤索引與位置 {#error-message-indexes-and-positions}

`:index` 從零開始，`:position` 從一開始，`:ordinal-position` 輸出 `2nd` 等序數。更深層數字路徑使用 `:second-index`、`:second-position`、`:second-ordinal-position`，也支援第三至第十層對應單字；`other` 對應第十一層數字段。沒有對應層級時保留佔位符。`:input` 使用純量或空值的顯示值，包括已設定的值標籤；陣列不替換。序數共用數字格式化的預設英語語言，與驗證訊息語言分別處理。

```rust
use std::collections::BTreeMap;
use openrust::{http::{HttpError, HttpFuture, Request, Response, StatusCode}, validation::RuleSet};
fn store_photos(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("photos.*.description", "required|string")])?;
        let messages = BTreeMap::from([("photos.*.description.required".into(), "請描述第 :position 張照片（:ordinal-position），輸入=:input。".into())]);
        let data = request.validate_with(rules, messages, BTreeMap::new()).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

## 信箱驗證模式 {#email-validation-modes}

`RuleBuilder` 保留原 `Rule::email()` 回傳型別並接通鏈式方法。`Email::new()` 提供型別化建構器，包含 `strict`、`when`、`unless`、`when_else` 與附加 `rules`。附加檢查透過原工廠建立巢狀驗證器，執行原 resolver 並讀取目前擴充註冊，使用原型別化資料、訊息及屬性；自訂 DataAware/ValidatorAware 規則接收這個巢狀驗證器。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Rule, RuleBuilder, RuleSet, ValidationResult, rules::Email},
};
fn store_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("email", [Rule::required(), Rule::email()
            .rfc_compliant(false).validate_mx_record().prevent_spoofing()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_native_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("email", [Email::new().with_native_validation(true).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_custom_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let email = Email::new().rfc_compliant(false)
            .rules([Rule::not_in(["blocked@example.com"]).into()]);
        let rules = RuleSet::new().field("email", [email.into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn configure_email_tests() -> ValidationResult<()> {
    Validator::fake_dns_lookups(true)
}
```

測試時，在應用作用域內呼叫 `Validator::fake_dns_lookups(true)`，或設定目前應用的 `Factory::fake_dns_lookups(true)`；傳入 `false` 恢復真實查詢。已建立的驗證器也會觀察其應用工廠的切換，其他應用不受影響；實例方法仍可明確覆寫單一驗證器。Rust 需要明確傳入布林值。DNS 模擬保留其他已選檢查與保留域處理；成功模擬用 `example.com` 等網域，不用 `.test`。

工廠的複製共用註冊表與 DNS 測試策略。需要獨立註冊狀態時，用 `Factory::default` 或 `Factory::new` 建立新工廠。

## 語言檔案訊息與欄位名稱 {#language-file-messages}

在 `lang/zh-Hant/validation.json` 建立或覆寫詞條。語言檔案 `custom` 的萬用字元可以跨巢狀路徑；行內訊息與欄位名稱的萬用字元只比對一層。尺寸專用訊息按宣告規則選擇 `numeric`、`array`、`file` 或 `string`，精確詞條優先。欄位名稱先查目前語言的完整 attributes 群組，再執行群組層級後備語言回退。未指定名稱的萬用字元欄位保留原路徑；一般欄位的底線或駝峰名稱轉換為單字。

```json
{
  "custom": {
    "photos.*.description": {
      "min": {
        "string": "第 :position 張：:attribute至少需要 :min 個字元。"
      }
    }
  },
  "attributes": {
    "photos.*.description": "描述"
  }
}
```

## 密碼策略 {#password-policies}

在 `bootstrap/providers.rs` 註冊此 Provider。`Password::defaults()` 讀取應用策略，`set_defaults` 註冊回呼；Rust 將無參數讀取與回呼設定分為兩個方法。沒有應用上下文時預設至少八個字元。`required()` 和 `sometimes()` 使用已設定的策略，`min(n)` 則建立新的明確策略。修改預設值不會改變已建立的策略物件。

```rust
use openrust::{
    foundation::Application,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::{ProviderResult, ServiceProvider},
    validation::{Rule, RuleSet, rules::Password},
};

struct PasswordServiceProvider;
impl ServiceProvider for PasswordServiceProvider {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            Password::set_defaults(|| Password::min(12).mixed_case().numbers())?;
            Ok(())
        })
    }
}

fn store_password(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Password::defaults()?.symbols().rules([Rule::max(64)]);
        request.validate(RuleSet::new().field("password", [rule.into()])?).await?;
        Ok(Response::empty(StatusCode::CREATED))
    })
}
```

### 宣告密碼策略 {#native-password-policy}

在 `with_services` 中註冊型別化的 `PasswordRule`，為 `#[validate(password)]` 和 `Rule::password()` 設定預設規則。預設需要至少八個字元。能依欄位指定獨立策略。用 `current_password` 核對目前登入使用者的密碼。

用 `hash::Password` 宣告密碼欄位。它讀取字串，偵錯輸出會遮蔽密碼，可直接傳給雜湊門面。型別化驗證最多接受 72 個 UTF-8 位元組。型別化請求驗證或解析後，舊輸入會移除密碼及確認欄位，包括別名和巢狀集合鍵下的值。

自訂 JSON 解碼器先將輸入緩衝到獨立的 `serde_json::Value` 時，請將 DTO 欄位宣告為 `hash::Password`。這樣 `Request::json` 可按提交的別名檢查位元組上限，並在請求診斷中遮蔽該欄位和確認欄位。

在巢狀清單中，請在清單項目的型別上宣告密碼欄位。即使自訂解碼器在讀取 `rows.0.passcode` 前就因 `rows.0.mode` 報錯，請求診斷仍能按提交的名稱遮蔽 `passcode` 和 `passcode_confirmation`。

巢狀輸入可以使用 `BTreeMap<u32, MemberInput>`，無需為 `MemberInput` 派生 `Serialize`。JSON 物件使用鍵 `"7"`，表單使用 `teams[7][label]`。如果前置零有意義，請保留字串鍵。

以 UUID 為鍵的巢狀記錄可使用 `HashMap<uuid::Uuid, MemberInput>`。編號必須大於零時，可使用 `IndexMap<std::num::NonZeroU32, MemberInput>`。無效 UUID 或零編號會導致解碼失敗。

查詢映射使用 `u32` 鍵時，`rows[7]` 與 `rows[07]` 指向同一個鍵。兩者同時提交時，必填映射回傳 HTTP 400，選填映射回退至 `None`，其他有效參數保留。

對於 `BTreeSet<u32>`，`each` 按提交位置報告錯誤。使用 `each(min_value(1))` 時，提交 `[9, 0, 0]` 會同時報告 `options.1` 和 `options.2`，即使集合只保留一個零。

`BTreeSet<Member>` 可以驗證巢狀輸入欄位，無需為 `Member` 派生 `Serialize`。兩個無效項目經轉換後相同時，錯誤仍使用各自提交的位置和別名，例如 `members.1.title` 和 `members.2.title`。

如果 `IndexSet<Contact>` 僅按 ID 判斷相等，驗證器會在每個相符的位置檢查集合保留的聯絡人。例如同一 ID 提交兩個姓名時，兩個位置都檢查第一個姓名。需要分別驗證每個姓名時，請使用 `Vec<Contact>`。

列表的 `#[validate(confirmed)]` 會比較解碼後的欄位。例如，若 `legacy` 是 `credential` 的別名，`members[0][legacy]` 可以與 `members_confirmation[0][credential]` 相符。欄位型別為 `Password` 時，舊輸入會移除兩處密碼，保留 `label` 等一般欄位。

集合成員使用 `confirmed` 時，每個提交項目都需要自己的確認值，包括重複項目。如果 `token` 是 `code` 的別名，請一起提交 `rows[5][token]` 和 `rows[5][code_confirmation]`。錯誤鍵使用提交的別名。

若要將 `members.*.code` 與同一項目的另一欄位比較，請使用 `confirmed:members.*.repeat`。即使集合移除重複項目，萬用字元仍會比對原提交位置。確認欄位 `repeat` 無需在 DTO 中宣告。

對 `Vec<IndexSet<String>>` 使用 `confirmed` 時，依清單順序比較各組，忽略組內成員的順序。調換組的順序或變更成員會導致確認失敗。

對於巢狀的 `#[openrust::input]` 欄位，`confirmed` 會依相同輸入型別解碼確認值，先套用子欄位的別名、自訂解碼器和文字轉換，再比較結果。巢狀型別無需派生 `Serialize`。

巢狀集合的錯誤路徑保留每一層提交的鍵。即使集合移除了重複聯絡人，`groups[3][contacts][5][name]` 的錯誤仍顯示為 `groups.3.contacts.5.name`。

字串集合的 `each` 按提交位置檢查轉換後的文字。`#[transform(uppercase)]` 在檢查長度前把 `ß` 轉為 `SS`。兩個無效項目即使轉換後相同，也會分別報錯。

型別化映射中的每個 UUID 只能使用一種寫法。兩個鍵僅大小寫不同、解碼為同一個 UUID 時，請求驗證會在映射欄位本身報錯。

無資料列舉欄位缺失或無效時，`Valid<T>` 可暫時使用第一個變體來識別動態密碼規則。請求仍會驗證失敗，原始輸入不會被取代。如果自訂解碼器阻止復原時也必須隱藏密碼，請使用 `hash::Password` 或靜態密碼規則。

如果解碼器將該獨立值轉為一般 `String`，請在 DTO 欄位上標註 `#[validate(password)]`，以便在請求診斷中遮蔽該欄位和確認欄位。`Request::json` 不執行驗證規則，`String` 也不會繼承 `hash::Password` 的 72 位元組上限。

型別化解碼失敗時，框架會嘗試用預留值補齊失敗欄位。若能取得暫時值，會呼叫 `ValidatesRequest::fluent_rules` 辨識密碼路徑，同時處理別名和確認欄位。請求仍使用原始輸入和宣告規則回傳解碼錯誤，動態規則和掛鉤錯誤不會覆寫它。欄位若在無法補齊型別時仍須遮蔽，請使用 `hash::Password` 或靜態密碼規則宣告。

請求驗證器在執行時確定的密碼規則也會保護對應的舊輸入。確認欄位和已宣告的別名同樣會移除，即使驗證已在前一個欄位停止。

```rust
use openrust::{
    foundation::configuration::ApplicationBuilder,
    hash::Password,
    validation::PasswordRule,
};

fn register_password_policy(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_services(|app| {
        app.instance(PasswordRule::min(12).letters().mixed_case().numbers());
    })
}

#[openrust::input]
#[validate(anyone)]
struct ResetPassword {
    #[validate(required, password(min = 12, symbols), confirmed)]
    password: Password,
}
```

使用 `letters`、`mixed_case`、`numbers`、`symbols`、`max`、`when`、`unless` 和 `when_else` 組合策略。`rules` 取代前一批附加規則。基本與附加規則使用原驗證工廠，包含自訂訊息和 aware 規則；複雜度檢查仍讀取原密碼。迭代策略取得基本與附加規則，複雜度和外洩檢查屬於策略本身。`applied_rules()` 傳回型別化狀態，`to_password_rules_string()` 產生 HTML `passwordrules` 屬性。

附加 `.uncompromised(0)` 拒絕任何已知外洩，傳入較高閾值則允許出現不超過該次數。預設驗證器只向外洩範圍 API 傳送 SHA-1 大寫雜湊的前五位並啟用填充，基本規則失敗時不查詢。依固定機制，連線例外會報告；服務無法連線或回應不成功時允許密碼通過，因此此檢查是本地策略的補充。預設逾時 30 秒。可替換 `UncompromisedVerifier` 契約接入其他來源；獨立工廠可呼叫 `set_uncompromised_verifier`。Trait 明確接收值與有號閾值，取代動態資料陣列。預設策略與繫結按應用隔離，不使用行程全域可變狀態。

## 直接驗證與手動錯誤重新導向 {#direct-validator-entries}

`Validator::validate` 建立並執行目前應用設定的驗證器；自訂訊息與欄位名稱使用 `validate_with`。`Factory::validate` 明確接收四個參數。具體驗證器的 `passes().await` 重新執行驗證，傳回與 `fails()` 相反的結果。

```rust
use openrust::{
    contracts::validation::Validator as _,
    foundation::http::FormRequest,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Redirect, Validator},
    validation::{AfterValidation, AfterValidationRule, Data, RuleSet, ValidationResult},
};

fn validate_article(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Validator::validate(
            Data::from_request(request).await?,
            RuleSet::parse([("title", "required|string|min:3")])?,
        ).await?;
        Response::json(StatusCode::CREATED, data)
    })
}

fn save_form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut validator = Validator::make(
            Data::from_request(request).await?,
            RuleSet::parse([("title", "required|string|min:3")])?,
        )?;
        if !validator.passes().await? {
            return Ok(Redirect::to("/edit", Default::default())?
                .with_errors(request, &validator, "article")?
                .with_input(request, None).await?.into());
        }
        Response::json(StatusCode::CREATED, validator.validated()?)
    })
}

struct CheckTitle;
impl AfterValidationRule for CheckTitle {
    fn after(&self, validator: &mut openrust::validation::Validator) -> ValidationResult<()> {
        if validator.get_value("title")?.and_then(|value| value.as_str()) == Some("blocked") {
            validator.errors_mut().add("title", "Title is blocked.");
        }
        Ok(())
    }
}

struct StoreArticle;
impl FormRequest for StoreArticle {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }
    fn after(&self) -> Vec<AfterValidation> {
        vec![CheckTitle.into_callback()]
    }
}
fn validate_form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = StoreArticle.validate_resolved(request).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

`with_errors` 接收驗證器、`MessageProvider`、訊息包或訊息陣列，例如 `[("title", "標題無效。")]`。既有訊息包保持借用直到工作階段儲存，適配器不會先複製一次。請求與錯誤包名稱需明確提供。`after_many` 附加盒裝回呼清單；`after_rule` 和 `after_rules` 註冊實作 `AfterValidationRule` 的服務。在 Form Request 中，`into_callback()` 將服務轉換為原回呼型別並保留其清單順序。這些入口適配動態可呼叫物件，不改變執行順序或驗證管線。

## 對多個欄位附加條件規則 {#conditional-multiple-fields}

`sometimes` 接收單一欄位、陣列、向量或借用切片，保留欄位順序、重複欄位及每個萬用字元項目的回呼上下文。條件在驗證前讀取原始資料，因此範例復用既有純量比較橋，保留數值字串和布林值的比較行為。Rust 回呼接收 `&Data` 與 `Option<&Value>`，取代動態 Fluent 物件。單欄位借用不配置新字串。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::{facades::Validator, php_integer_less_than_value, php_loose_string_value_equal},
    validation::{Data, Rule, RuleSet},
};

pub fn store_collector(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut validator = Validator::make(
            Data::from_request(request).await?,
            RuleSet::parse([("games", "required|integer|min:0")])?,
        )?;
        validator.sometimes(["reason", "cost"], vec![Rule::required()], |input, _| {
            let games = &input.as_value()["games"];
            php_integer_less_than_value(100, games) || php_loose_string_value_equal("100", games)
        })?;
        Response::json(StatusCode::CREATED, validator.validate_request(request).await?)
    })
}
```

行內訊息依序查找欄位／規則、規則、欄位，每層保留原生 `BTreeMap` 的遍歷順序。同層中較早的萬用字元詞條可以優先於後面的精確詞條；若不希望順序決定訊息，應避免重疊詞條。行內萬用字元只比對一層，也支援萬用字元規則名稱；語言檔案 custom 訊息仍走獨立的跨路徑查找。`sometimes` 條件為 false 時也記錄已解析萬用字元欄位的主名稱，供後續錯誤標籤使用。

## 顯示錯誤並還原表單輸入 {#displaying-errors-and-old-input}

`web` 中介層共享目前請求的 `$errors` 物件；沒有錯誤時也存在。可呼叫預設包的 `any`、`all`、`first`、`get`、`has`，或選擇具名包。`@error` 讀取第一條比對訊息並支援萬用字元欄位；`$message` 只在此指令內繫結。

```blade
@if ($errors->any())
    <ul>
        @foreach ($errors->all() as $error)
            <li>{{ $error }}</li>
        @endforeach
    </ul>
@endif

<input name="title" value="{{ old('title', 'Untitled') }}">
@error('title')
    <p>{{ $message }}</p>
@enderror

@error('title', 'login')
    <p>{{ $message }}</p>
@enderror
<p>{{ $errors->login->first('title') }}</p>
```

`old(key, default)` 與 `request()->old(key, default)` 透過 HTTP 渲染橋讀取既有工作階段快閃資料。缺失鍵使用預設值，已儲存的 `null` 仍為 null。傳回視圖或使用 `Response::view` 渲染，確保真實請求可用。轉義輸出會保護錯誤文字與舊輸入。後續請求按原機制回收快閃資料，範本快取仍讀取目前請求的錯誤和舊值。


## 表單請求的重新導向目標 {#form-request-redirect-targets}

透過 `redirect_to()` 指定 URL，或透過 `redirect_route()` 指定命名路由。明確 URL 優先，並經目前請求的 URL 產生器構造；命名路由僅在驗證失敗後解析。這裡用原生 trait 方法表達 URL／命名路由屬性。接受請求前須註冊 `dashboard`；未知路由傳播 URL 產生錯誤，不靜默後備。目標可解析時 JSON 失敗仍傳回 422；驗證成功不會解析失敗目標。

```rust
use openrust::{
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, Response, StatusCode},
    validation::{RuleSet, ValidationResult},
};

#[derive(Default)]
pub struct StorePostRequest;

impl FormRequest for StorePostRequest {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }

    fn redirect_route(&self) -> Option<&str> {
        Some("dashboard")
    }

    fn error_bag(&self) -> &str {
        "post"
    }
}

pub async fn store_post(_: ValidatedFormRequest<StorePostRequest>) -> Result<Response, HttpError> {
    Ok(Response::empty(StatusCode::CREATED))
}
```
