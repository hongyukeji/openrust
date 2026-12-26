# Pennant

Pennant 會從所有應用遷移組尋找 `feature::table!()`，各組總共只能宣告一次。型別化儲存設定錯誤會在啟動時回傳 `StartupError::Features`。

## 安裝 {#installation}

在應用 Cargo.toml 中啟用 `pennant` feature。透過 `./artisan` 執行時，將 `"pennant"` 加入 `[features].default` 並保留既有功能。套件探索自動載入 `PennantServiceProvider`，預設應用無需追加 Provider 註冊。

## 設定 {#configuration}

預設儲存為 `database`，透過 `PENNANT_STORE` 選擇；`array` 僅在目前生命週期儲存狀態。資料庫預設表為 `features`，特性名稱與作用域構成唯一鍵。需要自訂時發布設定：

```sh
./artisan vendor:publish --tag=pennant-config
./artisan migrate
```

設定歸屬擴充套件。發布的 Rust 設定需要接入編譯型設定載入器並重新建構；僅發布不會執行新的 Rust 檔案。命中設定快取時使用快取值，跳過套件環境讀取。Provider 登記預設表遷移，啟動時不查詢資料庫。使用自訂表或連線時，由應用提供匹配的遷移。

## 定義特性 {#defining-features}

在 Pennant 啟動後的應用 Provider 中登記定義。解析器接收擁有所有權的 `Scope`，回傳 JSON 值；`define_value` 定義常數。定義在應用內共用，解析值歸屬目前 HTTP 請求、Artisan 呼叫或佇列任務。

```rust
let store = app.make::<openrust_pennant::FeatureManager>().await?.store(None)?;
store.define_value("new-api", serde_json::json!(true))?;
store.define("theme", std::sync::Arc::new(|scope| Box::pin(async move {
    Ok(serde_json::json!(if scope == openrust_pennant::Scope::Null { "default" } else { "blue" }))
})))?;
```

## 判斷特性 {#checking-features}

只有 JSON `false` 表示關閉。`null`、零、空字串和陣列均為開啟。未知特性回傳 false 並發出 `UnknownFeatureResolved`，不會持久化此回退值。`all_are_active` 要求每個作用域的全部特性開啟；`some_are_active` 要求每個作用域至少有一個匹配特性。

兩個操作同時解析同一特性與作用域時，雙方使用先儲存的值。後續仍可透過明確啟用取代該值。

```rust
let user = store.r#for("user-42");
let enabled = user.active("new-api").await?;
let theme = user.value("theme").await?;
user.load_missing(&["new-api", "theme"]).await?;
let both = user.all_are_active(&["new-api", "theme"]).await?;
```

## 作用域 {#scopes}

使用 `for` 明確選擇作用域，`Scope::from_model` 轉換 Eloquent 模型，`globally` 選擇單一全域作用域。全域與匿名作用域彼此獨立。模型預設以具體 Rust 類別和主鍵識別；`use_morph_map(true)` 將類別部分切換為設定的 morph 別名。`FeatureScopeSerializeable` 配合 `Scope::from_serializable` 自訂序列化；`FeatureScopeable` 配合 `for_scopeable` 按所選 store 轉換識別。

預設作用域讀取原生認證已解析的身分。使用延遲載入 guard 時，先呼叫 `Feature::for_request(request).await?` 再判斷，或先執行認證中介軟體。`EnsureFeaturesAreActive` 會主動解析預設 guard。非 HTTP 場景請明確指定作用域，或設定 `FeatureManager::resolve_scope_using`。

## 型別化特性 {#typed-flags}

啟用 `pennant` 後，用 `openrust::feature::flag` 宣告型別化特性。使用 `&Scope` 接收已識別的作用域，使用 `Option<&Scope>` 處理訪客，省略作用域參數可宣告應用程式層級的特性。自訂作用域透過 `HasFeatures` 提供穩定的 `ScopeKey`。實作 `Authenticatable` 的型別會用使用者識別碼產生作用域鍵。

```rust
use openrust::feature::{self, flag};

#[flag(name = "checkout-preview")]
fn checkout_preview() -> bool {
    false
}

async fn preview_enabled() -> openrust::Result<bool> {
    feature::active(checkout_preview).await
}
```

特性回傳 `bool` 或表示豐富值的 `Option<T>`，可以使用非同步函式和 `openrust::Result`。預設函式執行時解析 `Inject<T>` 和 `Section<T>`。使用 `before = function` 為每次檢查提供暫時覆寫。選擇 `array` 儲存時，型別化特性值保存在應用程式執行個體的記憶體中。


在應用程式上下文中使用 `feature::fake(flag, value)` 或 `feature::fake_using(flag, |scope| ...)`。替身在該應用程式執行個體中優先於 `before` 和儲存值。`feature::load(flag, scopes)` 批次讀取仍需查詢的作用域，並將結果保留在目前請求或工作上下文中。下一次進入上下文時重新讀取儲存值。

並行首次解析型別化特性時，同一作用域內先寫入的有效值優先。如果儲存的 JSON 格式錯誤或不再符合特性型別，型別化檢查可以重新解析並寫入替代值。資料庫儲存會在寫入連線上確認目前值，僅更新本次讀到的失效值。如果另一個請求在修復期間寫入有效值，本次檢查會採用該值。修復成功時記錄警告。

使用 `feature::find(name)` 查找編譯期特性，或透過 `scope.features().find(name).await?` 同時查找目前儲存所宣告的特性。`feature::defined()` 依儲存名稱列出編譯期特性，`scope.features().all().await?` 讀取目前作用域的值。依名稱取得特性後，可用 `is_for::<Scope>()` 核對作用域，並用 `is_rich()` 判斷是否接收豐富值。`feature::everyone()` 批次更新或清除各作用域已儲存的值，首次遇到的作用域仍透過解析器取值。

匯入 `openrust::prelude::*` 後，使用者模型、`Option<User>` 和 `Option<&User>` 均可呼叫 `.features()`。依名稱查找特性並呼叫 `activate_with` 時，無效的 JSON 值會回傳 HTTP 422，儲存保留原值。

逐步發布時，在帶有作用域的特性解析器中呼叫 `openrust::lottery::Lottery::odds(1, 10).draw()`。首次結果依作用域儲存，後續檢查繼續使用，直到清除該值。應用程式層級的抽樣測試控制會影響新的解析。

## 型別化特性儲存 {#typed-feature-stores}

型別化特性解析注入服務失敗時，診斷會包含特性名稱。服務回傳的應用程式錯誤會保留 HTTP 狀態碼與回應標頭。解析失敗時不會儲存特性值，下次檢查可以重試。

使用 `Section<openrust::config::features::Features>` 讀取實際設定，其中包含 `store`、`connection` 和 `table`。儲存列舉 `Store` 區分 `Memory`、`Database` 和 `Custom(name)`。特性解析器可以將此設定區段作為注入參數。儲存名稱重複會導致啟動失敗，錯誤會列出兩處 Rust 宣告。

用 `FEATURE_STORE=memory` 選擇應用程式執行個體內的記憶體儲存，用 `FEATURE_STORE=database` 選擇資料庫儲存。`DB_FEATURE_CONNECTION` 選擇資料庫連線，`DB_FEATURE_TABLE` 預設為 `features`。自訂資料表或連線需要部署對應的遷移。省略 `FEATURE_STORE` 與資料庫設定時，既有應用程式可繼續用 `PENNANT_STORE` 選擇型別化特性的儲存。

在 `testing` 環境中，應用程式未指定儲存時，型別化特性預設使用記憶體。明確的儲存設定優先。

若要由應用程式管理標準特性資料表，在 `database/migrations/` 的 Rust 遷移中寫入 `openrust::feature::table!();`，再執行 `./artisan migrate`。此巨集會建立 `features` 資料表與 `(name, scope)` 唯一索引，並支援復原。如果套件遷移已建立資料表，原有遷移記錄會繼續涵蓋該資料表。

實作 `openrust::feature::FeatureStore`，以特性名稱與 `ScopeKey` 為鍵讀寫 JSON 文字。在 `with_services` 內用 `services.features().extend("remote", factory)` 註冊工廠，再設定 `FEATURE_STORE=remote`。驅動名稱不區分大小寫。選中的工廠接收應用程式容器，啟動時執行一次。工廠回傳錯誤會使應用程式啟動失敗。

透過 `FeatureStore::defined_for` 回傳儲存自行定義的名稱。作用域的 `find` 和 `all` 會包含這些特性，缺少儲存值時讀取為未啟用。明確啟用會寫入儲存。`feature::everyone()` 可更新既有紀錄或跨作用域清除值。

## 路由要求啟用型別化特性 {#require-feature}

使用 `.middleware(...)` 將 `RequireFeature::new(checkout_preview)` 加到路由。中介層可檢查全域特性，也可解析目前的使用者並檢查其作用域的特性。參數為 `&User` 的特性對訪客視為未啟用，參數為 `Option<&User>` 的特性可以定義訪客的結果。路由需要多項特性時可使用多個中介層執行個體。

特性未啟用時預設回傳 HTTP 400，除錯回應會包含特性的儲存名稱。用 `RequireFeature::new(checkout_preview).otherwise(upgrade)` 可執行備用路由處理器，它可以讀取原請求的參數和注入服務。團隊等其他作用域由應用程式中介層解析，再呼叫 `scope.features().active(flag).await?`。

## 與 Blade 共用特性 {#share-features}

將 `openrust::feature::ShareFeatures::<User>::new()` 加到路由或 Web 中介層群組。每個請求會批次讀取目前使用者或訪客的特性以及全域特性。同一請求後續的型別化檢查會重用已載入的儲存值。

自訂 `FeatureStore::get_many` 每次收到按字典順序排列且去重後的特性名稱。同名外部特性仍會按各自的作用域鍵讀取。

```blade
@if(feature('checkout-preview'))
    <a href="/checkout">試用新版結帳</a>
@endif
```

`feature(name)` 在特性未啟用時回傳 `false`，啟用時回傳其 JSON 值。請使用特性的儲存名稱。路由缺少 `ShareFeatures`、特性未知或特性屬於其他型別的作用域時，範本會回報算繪錯誤。

## 類別式特性 {#feature-classes}

實作 `FeatureDefinition`，用 `define_class` 登記非同步工廠。工廠可以解析容器依賴。`name` 指定自訂名稱；`accepts_null_scope` 明確替代 PHP 參數反射。`before` 回傳非空結果時覆蓋已儲存值，但不會持久化覆蓋值。既有快取優先；`flush_cache` 後重新執行鉤子。`before` 回傳 `None` 時交由驅動處理。

```rust
use openrust_pennant::{FeatureDefinition, FeatureFuture, Scope};
use serde_json::Value;
use std::sync::Arc;

struct NewApi;
impl FeatureDefinition for NewApi {
    fn name() -> &'static str { "new-api" }
    fn resolve<'a>(&'a self, _scope: &'a Scope) -> FeatureFuture<'a, Value> {
        Box::pin(async { Ok(Value::Bool(true)) })
    }
}
// Application Provider:
store.define_class(|| Box::pin(async { Ok(Arc::new(NewApi)) }))?;
```

Rust 模組和工廠在編譯時註冊，不提供 PHP 執行階段類別掃描、反射和巨集。列舉透過明確的字串表示傳入。工廠延遲執行，定義特性不會解析依賴。

`store.discover` 接收編譯後的註冊函數。透過 `store.instance::<NewApi>().await?` 取得型別明確的類別實例，呼叫應用自訂方法。`is_valid_for_scope` 控制 `all` 與 `load_all` 包含哪些定義。Eloquent 模型匯入 `openrust_pennant::concerns::HasFeatures` 後可呼叫 `features(store)`。`define_lottery` 重用原生 `Lottery`，與其他定義一樣儲存首次解析結果。

## 修改狀態 {#updating-values}

啟用操作寫入所選作用域。`activate_for_everyone` 更新已儲存作用域；首次遇到的新作用域仍使用解析器。`forget` 刪除狀態，使其重新解析。`flush_cache` 會清除 array 驅動已解析狀態，資料庫驅動保留持久值。

```rust
user.activate("new-api").await?;
user.activate_with_value(&["theme"], serde_json::json!("green")).await?;
user.deactivate("new-api").await?;
user.forget(&["theme"]).await?;
store.activate_for_everyone("new-api", serde_json::json!(true)).await?;
```

## 中介軟體 {#middleware}

在原生路由群組中用 `Arc::new(...)` 加入 `EnsureFeaturesAreActive::using(["new-api"])`。特性關閉時回傳 HTTP 400。`when_inactive` 接收目前中介軟體實例的非同步回應回呼。按路由需要設定認證／工作階段中介軟體。

## 命令 {#commands}

`pennant:feature` 在 `app/features` 建立 Rust 類別；請宣告其模組並在 Provider 註冊工廠。`stubs/feature.rs.stub` 可覆蓋範本。除非傳入 `--force`，既有檔案會保留。清理命令刪除儲存值並保留定義；`pennant:clear` 是 `pennant:purge` 的別名。部署後透過 `./main artisan` 執行。

執行 `./artisan feature:purge` 可清理目前型別化特性儲存中的值。傳入儲存名稱可清理指定特性。重複傳入 `--except=name` 可保留各指定特性，使用 `--except-defined` 可保留程式碼宣告的全部特性。使用 `FEATURE_STORE=memory` 時，每個處理程序各自持有特性值。

```sh
./artisan pennant:feature NewApi
./artisan pennant:purge new-api theme
./artisan pennant:purge --except=new-api --except=theme
./artisan pennant:purge --except-registered --store=database
./artisan pennant:clear
```

## 自訂驅動與事件 {#drivers-and-events}

透過 `FeatureManager::extend` 為設定驅動登記建立器，實作包含批次讀取的原生 `Driver` 契約。`stored` 是選用能力，預設回報不支援；提供批次寫入實作後才啟用 `supports_set_all`，否則逐項寫入並在每項後發出事件。建立器不得遞迴解析自身 store。事件使用原生 Dispatcher：`FeatureResolved`、`FeatureRetrieved`、`UnknownFeatureResolved`、`UnexpectedNullScopeEncountered`、`FeatureUpdated`、`FeatureUpdatedForAllScopes`、`FeatureDeleted`、`FeaturesPurged` 和 `AllFeaturesPurged`。快取命中同樣發出讀取事件；監聽失敗向呼叫方傳播。
