# 資料填充

## 編寫 Seeder

用 `make:seeder` 在 `database/seeders/` 產生 Rust Seeder。產生器會寫入具名的 `ENTRY: SeederEntry`，手寫 Seeder 也提供相同的常數。OpenRust 建置時會自動探索該目錄和子目錄中的檔案，並透過 `bootstrap/app.rs` 的 `with_seeders` 接入清單。此目錄中的每個 Rust 檔案提供一個項目，`mod.rs` 用於模組宣告。`run` 接受 `SeederContext`，可取得所選連線和應用程式服務。

Artisan 執行 Seeder 及其子 Seeder 時會暫時停用 Eloquent 的批次賦值保護。`Model::create` 和 `fill` 等方法可以設定受保護的屬性，仍會套用修改器與型別轉換。指令成功或失敗時都會恢復保護。獨立的 Tokio 工作（包括透過 `tokio::spawn` 建立的工作）保留各自的保護。

```sh
./artisan make:seeder CatalogSeeder
```

### 呼叫其他 Seeder

`DatabaseSeeder` 是預設入口。用 `call` 依序執行子 Seeder。`call_silent` 隱藏子項的進度輸出。`call_once` 跳過本次執行中已成功的 Seeder。`call_with` 可傳入參數，子項用 `parameters()` 讀取。

用 `call_with_many(names, parameters)` 依序傳入相同的值給多個 Seeder。用 `call_silent_with(names, parameters)` 隱藏這些 Seeder 的進度行，或用 `call_once_with(names, silent, parameters)` 跳過已成功的 Seeder 並選擇是否顯示進度。各 Seeder 透過 `parameters()` 讀取參數。發生錯誤時停止執行清單，失敗的 Seeder 可以重試。

下列範例需要 `plans` 資料表具有唯一的 `code` 欄位和一個 `label` 欄位。重複執行時，upsert 更新同一筆資料列。

將子 Seeder 放在 `database/seeders/catalog_seeder.rs`。

```rust
use openrust::database::{
    DatabaseFuture, DatabaseResult, query::Record,
    seeder::{Seeder, SeederContext, SeederEntry},
};

pub(super) const ENTRY: SeederEntry = SeederEntry::new("CatalogSeeder", &CatalogSeeder);

pub struct CatalogSeeder;

impl Seeder for CatalogSeeder {
    fn run<'a>(
        &'a self,
        context: &'a mut SeederContext<'_>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let label = context.parameters().get("label").cloned()
                .unwrap_or_else(|| "Standard".into());
            let row = Record::from([
                ("code".into(), "standard".into()),
                ("label".into(), label),
            ]);
            context.connection().table("plans")
                .upsert(&[row], &["code"], Some(&["label"]))
                .await?;
            Ok(())
        })
    }
}
```

在 `database/seeders/database_seeder.rs` 中依登錄名稱呼叫它。

```rust
use openrust::database::{
    DatabaseFuture, DatabaseResult, query::Record,
    seeder::{Seeder, SeederContext, SeederEntry},
};

pub(super) const ENTRY: SeederEntry = SeederEntry::new("DatabaseSeeder", &DatabaseSeeder);

pub struct DatabaseSeeder;

impl Seeder for DatabaseSeeder {
    fn run<'a>(
        &'a self,
        context: &'a mut SeederContext<'_>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(context.call_once_with(
            &["CatalogSeeder"],
            true,
            Record::from([("label".into(), "Standard plan".into())]),
        ))
    }
}
```

## 編譯期播種函式 {#compiled-seeders}

預設應用程式執行 `database/seeders/mod.rs` 的 `database()`，它透過 `db:seed` 選定的連線呼叫型別化 `UserFactory`。指定 `DatabaseSeeder` 類別名稱也會執行同一套播種邏輯。

在無參數、無泛型的安全非同步函式上加入 `#[seeder]`。函式所在的 crate 需要透過 `ApplicationBuilder::discover_services` 組裝，專案骨架已接入應用程式 crate。用 `#[seeder(default)]` 標記一個預設函式，也可用位置參數或 `--class` 指定已註冊的函式名稱。

```rust
use openrust::{database::seeder, support::{ProviderResult, facades::Db}};

#[seeder]
async fn roles() -> ProviderResult {
    Db::connection(None)?
        .statement("INSERT INTO roles (name) VALUES (?)", &["viewer".into()])
        .await?;
    Ok(())
}

#[seeder(default)]
async fn initial_data() -> ProviderResult {
    roles().await
}
```

先遷移播種所需的資料表。Artisan 在選定連線的交易內執行編譯期播種函式。在所選連線上使用支援交易的預備陳述式。同一次命令呼叫的子播種函式只執行一次，失敗會回復。加入 `without_events` 可以靜默該函式及巢狀呼叫的模型事件。

Artisan 在每個編譯期函式結束時顯示名稱與耗時，交易提交後顯示完成。用 `migrate --seeder=initial_data` 在遷移後執行具名播種器。名稱無效時，Artisan 會列出已註冊的名稱，並在執行遷移或刪除資料表前拒絕命令。

### 設定函式探索 {#compiled-seeder-discovery}

`with_compiled_seeders` 在 Provider 註冊後讀取最終設定。可用它探索其他已連結 crate 的播種函式，或依設定選擇 crate。重複呼叫 `Seeders::discover` 只登記一次。多次宣告建構器回呼會合併探索的範圍。現有 `with_seeders` 繼續接收類別註冊清單。

播種函式同名、登記多個預設函式或與類別項目同名時，框架回傳 `openrust::foundation::StartupError::Seeders`。透過 `discover_services` 探索的衝突在 `try_create()` 時檢查，透過 `with_compiled_seeders` 探索的衝突在 `boot()` 讀取最終設定後檢查。

```rust
use openrust::foundation::configuration::ApplicationBuilder;

fn discover_fixtures(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_compiled_seeders(|seeders, config| {
        if config.get("app.env").is_some_and(|env| env == "testing") {
            seeders.discover(env!("CARGO_CRATE_NAME"));
        }
    })
}
```

## 執行 Seeder

未註冊預設編譯期播種函式時，`db:seed` 執行 `DatabaseSeeder` 類別。用 `--class` 或位置參數指定類別。以 `Admin/CatalogSeeder` 產生的 Seeder 可用 `--class='Admin\CatalogSeeder'` 執行。用 `--database` 選擇連線。Seeder 內透過 `Db` 門面存取時預設使用所選連線，其他工作各自保留自己的連線選擇。

```sh
./artisan db:seed
./artisan db:seed --class=CatalogSeeder
./artisan migrate:fresh --seed --seeder=CatalogSeeder
```

也可以在 `migrate --seed` 或 `migrate:refresh --seed` 後填充資料。用 `--seeder` 選擇指定類別。Seeder 失敗會停止後續呼叫，並傳回失敗結束碼。

### 在正式環境中強制執行 Seeder

正式環境會提示確認。部署流程已確認資料變更時，使用 `--force`。

```sh
./artisan db:seed --force
```

## 使用模型工廠 {#using-model-factories}

模型繫結、狀態、回呼及關聯工廠請見 [Eloquent 工廠](../eloquent/factories.md#factory-model-binding)。

應用程式在 `database/factories` 提供預設 `UserFactory`。遷移空資料庫後，`./artisan db:seed` 使用它建立已驗證的範例帳號 `test@example.com`，密碼為 `password`。模型依應用程式設定雜湊密碼。預設 Seeder 使用選定的資料庫，執行期間靜默模型事件。對同一帳號重複執行預設 Seeder 會收到電子郵件重複錯誤。

將 Seeder 選定的連線傳給 `create_on`，即可沿用 `db:seed --database=…` 的連線選擇。可在 Seeder 的 `run` 中呼叫下方函式。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::Factory},
    seeder::SeederContext,
};

async fn seed_flights<M: Model>(context: &SeederContext<'_>) -> DatabaseResult<()> {
    Factory::<M>::new(|| Attributes::from([("name".into(), "Flight".into())]))
        .sequence(|index| Attributes::from([("name".into(), format!("Flight {index}").into())]))
        .count(3)
        .create_on(context.connection())
        .await?;
    Ok(())
}
```

## 靜默模型事件 {#muting-model-events}

註冊 Seeder 時呼叫 `without_model_events()`，可在執行期間靜默 Eloquent 模型事件。它呼叫的子 Seeder 會繼承此範圍。成功傳回或發生錯誤後皆會恢復模型事件。Seeder 進度輸出與工廠回呼照常執行。

```rust
use openrust::database::seeder::SeederEntry;

pub(super) const ENTRY: SeederEntry =
    SeederEntry::new("DatabaseSeeder", &DatabaseSeeder).without_model_events();
```
