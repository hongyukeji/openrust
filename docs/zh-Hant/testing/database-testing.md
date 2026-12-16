# 資料庫測試

## 隔離資料庫

用 `TestApp::sqlite` 為每個測試應用程式建立自己的 SQLite 檔案。夾具在 Provider 註冊階段替換資料庫連線並選擇 SQLite。檔案位於測試根目錄內，平行測試使用各自的資料。

檢查暫存目錄是否已刪除前，先呼叫 `test.close().await?`，等待應用程式連線池關閉及 SQLite 工作執行緒釋放檔案控制代碼。直接捨棄測試應用程式不會等待工作執行緒結束。

### 自動遷移 SQLite 測試資料庫 {#automatic-sqlite-refresh}

預設應用程式測試工廠透過建構器呼叫 `refresh_database()`。應用程式引導時，已註冊的遷移在該應用程式的獨立 SQLite 記憶體資料庫中執行。使用 `#[openrust::test]` 宣告的應用程式測試在交易內執行，測試結束時回復寫入。

自動重新整理在應用程式的 Provider 啟動後、組裝路由及執行 `booted` 回呼前執行。套件在 Provider 的 `boot` 中登記的遷移也會執行。框架在這些遷移完成後執行 `seed_once`。

```rust
use openrust::{Application, support::facades::{Db, Schema}};

#[openrust::test]
async fn starts_with_the_users_table(_app: Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    assert!(Schema::has_table("users").await?);
    assert_eq!(Db::connection(None)?.table("users").count().await?, 0);
    Ok(())
}
```

自動遷移僅在測試環境使用預設的記憶體 SQLite 連線。遷移若指定其他連線，會在執行前失敗。受管理的 MySQL 可使用下文的測試環境與交易介面。

### 使用檔案型 SQLite 測試資料庫 {#automatic-file-sqlite-refresh}

檔案型 SQLite 的測試應用程式使用獨立的可寫入檔案。遷移具有編譯識別，且 Provider 尚未解析連線時，框架可重複使用該測試檔案，並在使用期間持有獨佔檔案鎖。遷移、選定的 Schema 快照或資料庫設定變更時重建測試資料庫。槽位缺少已完成的基準記錄時會先重建，再執行測試。原設定指向的資料庫檔案維持原樣。

```rust
use openrust::{Application, support::{ProviderResult, facades::{Db, Schema}}, testing::MakesHttpRequests};

fn file_sqlite_application() -> Application {
    app::testing::configure()
        .with_env("DB_DATABASE", "database/database.sqlite")
        .create()
        .unwrap()
}

#[openrust::test(app = file_sqlite_application)]
async fn starts_with_a_writable_test_file(app: Application) -> ProviderResult {
    let connection = Db::connection(None)?;
    assert!(std::path::Path::new(connection.get_database_name()).is_file());
    assert!(Schema::has_table("users").await?);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

### 在測試交易中填入種子資料 {#seeding-test-transaction}

在測試中呼叫 `app.seed(函式).await?` 寫入資料。在應用程式測試建構器註冊 `seed(函式)`，可在測試主體前執行測試夾具。多個夾具依宣告順序執行。種子函式傳回 `ProviderResult`，使用目前應用程式的資料庫連線。測試結束時一併回復夾具資料和測試寫入。

```rust
use openrust::{Application, support::{ProviderResult, facades::Db}, testing::MakesHttpRequests};

async fn add_author() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO users (name, email, password) VALUES (?, ?, ?)",
            &["Author".into(), "author@example.test".into(), "fixture".into()],
        )
        .await?;
    Ok(())
}

fn application_with_author() -> Application {
    app::testing::configure().seed(add_author).create().unwrap()
}

#[openrust::test(app = application_with_author)]
async fn starts_with_an_author(app: Application) -> ProviderResult {
    assert_eq!(Db::connection(None)?.table("users").count().await?, 1);
    app.get("/up").await.assert_ok();
    Ok(())
}

#[openrust::test]
async fn seeds_an_author_on_demand(app: Application) -> ProviderResult {
    app.seed(add_author).await?;
    assert_eq!(Db::connection(None)?.table("users").count().await?, 1);
    Ok(())
}
```

建構器要求啟用 `refresh_database()`。填入種子資料會在應用程式啟動和遷移完成後，於測試交易內執行。在交易外呼叫 `Application::seed` 會傳回錯誤。若建構器的夾具失敗，測試主體不會執行，交易會回復。

### 一次性播種基準資料 {#seed-once}

啟用 `refresh_database()` 後，把標記了 `#[seeder]` 的函式傳給建構器的 `seed_once(函式)`。播種在遷移之後執行，資料在測試交易開啟前提交。多次呼叫 `seed_once` 時，以最後一次為準。應用程式測試工廠目前為每個應用程式建立獨立的 SQLite 記憶體資料庫。

```rust
use openrust::{Application, database::seeder, support::{ProviderResult, facades::Db}, testing::MakesHttpRequests};

#[seeder]
async fn baseline_author() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO users (name, email, password) VALUES (?, ?, ?)",
            &["Author".into(), "author@example.test".into(), "fixture".into()],
        )
        .await?;
    Ok(())
}

fn application_with_baseline() -> Application {
    app::testing::configure()
        .seed_once(baseline_author)
        .seed(baseline_author)
        .create()
        .unwrap()
}

#[openrust::test(app = application_with_baseline)]
async fn starts_from_seeded_baseline(app: Application) -> ProviderResult {
    app.seed(baseline_author).await?;
    assert_eq!(Db::connection(None)?.table("users").count().await?, 1);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

同一測試內，基準資料與先前成功的 `seed` 已執行的註冊函式會略過。每次新增的播種呼叫都有自己的儲存點，失敗的寫入會回復，函式也不會視為已完成。未標記的一般夾具函式保留原有呼叫方式，可以執行多次。

## 遷移與填充

在 Builder 回呼中依應用程式的組裝方式註冊遷移和 Seeder，再執行 `test.artisan(["migrate", "--seed"]).await.assert_successful()`。在同一夾具內重新建表和填充時使用 `migrate:fresh --seed`。新夾具從空資料庫檔案開始，透過各自的資料庫檔案實現隔離。

### 執行 Seeder {#running-seeders}

呼叫 `test.seed().await?` 執行已註冊的 `DatabaseSeeder`。用 `seed_with` 傳入一個或多個 Seeder 名稱，依清單順序執行。空清單會直接成功。用 `seed_on("reports", None)` 在具名連線上執行預設 Seeder，或傳入 `Some(&[...])` 選擇指定的 Seeder。

每個 Seeder 都透過停用互動的 Artisan `db:seed` 執行。指令失敗時會立即回傳錯誤並停止清單。位於測試交易時，選定連線的寫入會隨該交易復原。其他連線依各自的交易邊界提交。

```rust
use openrust::testing::TestApp;

async fn populate(
    test: &mut TestApp,
    seeders: &[&str],
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.seed().await?;
    test.seed_with(seeders).await
}
```

## 受管 MySQL 測試資料庫 {#managed-mysql-test-schemas}

用 `TestApp::mysql` 在專用 MySQL 測試伺服器上分配獨立資料庫。在 Builder 中註冊遷移和 Seeder，再透過 Artisan 執行。帳號需要建立與刪除測試資料庫、建立歸屬標記預存程序，以及讀取 `performance_schema` 伺服器活動資料表的權限。

受管 MySQL 測試資料庫的建立、應用程式查詢和 `TestApp::recover_mysql` 回收均使用 `mysql_async`。請從管理 URL 和連線設定中移除 `native_driver=false`。可使用 TCP，或在 Unix 上指定 UTF-8 通訊端路徑並設定 `ssl_mode=disabled`。

```rust
use openrust::testing::TestApp;

async fn run_migrations(
    admin_url: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::mysql(admin_url, |builder| builder).await?;
    test.artisan(["migrate"]).await.assert_successful();
    test.close().await
}
```

呼叫 `close().await` 等待清理。它先關閉應用程式連線池，再核對管理租約、歸屬標記及其他使用中的連線。核對失敗時，錯誤會提供保留的資料庫名稱以便檢查。夾具被捨棄時，會在仍運作的 Tokio runtime 上嘗試清理。

### 在應用程式測試中使用 MySQL {#application-tests-mysql}

將測試應用程式的預設連線設為 MySQL，並提供含有資料庫名稱的 URL。應用程式啟動時，`refresh_database()` 在所設定的伺服器上準備獨立 Schema。請使用專用測試伺服器和有權限建立測試 Schema、預存程序及查看 `performance_schema` 活動的角色。

遷移具有編譯標識且預設連線尚未解析時，應用程式可在檔案鎖和伺服器租約下重複使用測試槽位。重複使用前會核對伺服器身分和 Schema 所有權預存程序；若有作用中連線，則跳過該槽位。測試交易會回復一般寫入，並拒絕可能隱含提交的 DDL。如果交易保護之外的資料庫操作使基準記錄失效，下次測試會重建槽位。若 Provider 提前解析了連線，仍使用原本的獨立 Schema，測試結束後回收。可重複使用的槽位在兩次執行之間保留在測試伺服器。

```rust
use openrust::{Application, support::{ProviderResult, facades::Schema}, testing::MakesHttpRequests};

fn mysql_test_application() -> Application {
    app::testing::configure()
        .with_env("DB_CONNECTION", "mysql")
        .with_env("DB_URL", std::env::var("TEST_MYSQL_URL").unwrap())
        .create()
        .unwrap()
}

#[openrust::test(app = mysql_test_application)]
async fn starts_from_a_separate_mysql_schema(app: Application) -> ProviderResult {
    assert!(Schema::has_table("users").await?);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

### 在引導時準備受管 MySQL 資料庫 {#managed-mysql-on-boot}

在 `TestApp::mysql` 建立的夾具上，用 `ApplicationBuilder::refresh_database()` 在應用程式引導時準備預設資料庫。`seed_once` 提交基準資料，`database_transaction` 為測試開啟回復交易，並讀取基準資料的播種呼叫圖。執行遷移前會核對資料庫歸屬。

```rust
use openrust::{
    database::{migrations::MigrationEntry, seeder},
    support::{ProviderResult, facades::Db},
    testing::TestApp,
};

#[seeder]
async fn baseline_author() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO users (name, email, password) VALUES (?, ?, ?)",
            &["Author".into(), "author@example.test".into(), "fixture".into()],
        )
        .await?;
    Ok(())
}

async fn check_baseline(
    admin_url: &str,
    migrations: &'static [MigrationEntry],
) -> ProviderResult {
    let mut test = TestApp::mysql(admin_url, |builder| {
        builder
            .with_migrations(migrations)
            .refresh_database()
            .seed_once(baseline_author)
    }).await?;

    test.database_transaction(|test| Box::pin(async move {
        test.app().seed(baseline_author).await?;
        test.assert_database_count("users", 1).await?;
        Ok(())
    })).await?;

    test.close().await
}
```

### 復原遺留的 MySQL 測試資料庫 {#recovering-mysql-test-schemas}

若要在測試程序遭終止後復原，請使用 `TestApp::mysql_with_recovery` 或 `TestApp::mysql_connections_with_recovery`。傳入夾具暫存根目錄之外、已存在的本機私有目錄。Unix 上使用權限 `0700`。每個資料庫在建立前會寫入一份 `test_db_<id>.json` 歸屬紀錄。紀錄包含伺服器識別碼和歸屬權杖，須妥善保管。連線 URL 和憑證另行保存。

在新程序中傳入歸屬紀錄路徑和原專用測試伺服器的管理連線 URL。刪除資料庫之前，復原流程會驗證伺服器 UUID、取得資料庫租約，再檢查歸屬預存程序與連線活動。租約仍被持有、資料庫仍在使用或無法驗證歸屬時，復原會回傳錯誤並保留紀錄。清理成功後會刪除紀錄，重複復原會直接成功。

```rust
use std::path::Path;
use openrust::testing::TestApp;

async fn recover_test_schema(admin_url: &str, receipt: &Path) -> std::io::Result<()> {
    TestApp::recover_mysql(admin_url, receipt).await
}
```

## PostgreSQL 應用程式測試 {#application-tests-postgres}

將 PostgreSQL 設為測試應用程式的預設連線，並提供含有資料庫名稱的 URL。使用專用測試伺服器，以及有權限建立和管理測試資料庫的角色。每個測試應用程式在該伺服器上使用獨立資料庫。

`refresh_database()` 僅使用原生 PostgreSQL 驅動程式。請從連線設定和 URL 中移除 `native_driver=false`。框架會在每個新建原生工作階段核對資料庫身分，並於釋放測試槽位前關閉連線。逐陳述式儲存點也涵蓋串流查詢。

遷移具有編譯標識且 Provider 尚未解析連線時，`refresh_database()` 可重複使用 PostgreSQL 測試槽位。槽位使用期間，框架持有檔案鎖，並透過原生 PostgreSQL 專用管理連線持有諮詢鎖。重複使用前會核對已配置資料庫的 OID 和所有權標記，並跳過仍有作用中連線的資料庫。測試寫入在結束後回復，缺失或過期的基線在下次測試前重建。Provider 提前解析連線時，測試繼續使用原本的獨立庫，結束後回收。可重複使用的槽位在兩次執行之間保留在測試伺服器。

在 PostgreSQL 測試交易中，預備執行的 `ALTER TABLE` 可能使快取查詢失效。查詢失敗時會傳回 PostgreSQL 原始 SQLSTATE。框架回復該陳述式的儲存點並清理失效陳述式，下一個查詢會依更新後的結構重新預備。測試結束時仍會回復本次變更。

```rust
use openrust::{Application, support::{ProviderResult, facades::Schema}, testing::MakesHttpRequests};

fn postgres_test_application() -> Application {
    app::testing::configure()
        .with_env("DB_CONNECTION", "pgsql")
        .with_env("DB_URL", std::env::var("TEST_POSTGRES_URL").unwrap())
        .create()
        .unwrap()
}

#[openrust::test(app = postgres_test_application)]
async fn starts_from_a_separate_postgres_database(app: Application) -> ProviderResult {
    assert!(Schema::has_table("users").await?);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

## 更新資料庫 {#refreshing-the-database}

在受管 MySQL 夾具上呼叫 `refresh_database`。它在首次回呼前執行 `migrate:fresh`，後續回呼使用同一組選項時沿用遷移後的基線。每次回呼都有獨立的復原交易。具名 Seeder 優先於 `seed`。

```rust
use openrust::testing::{RefreshDatabaseOptions, TestApp};

async fn check_baseline(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let options = RefreshDatabaseOptions { seed: true, ..Default::default() };
    test.refresh_database(options, |test| Box::pin(async move {
        test.assert_database_count("items", 1).await
    })).await
}
```

遷移或 Seeder 失敗會直接傳回錯誤，可以再次呼叫以重試準備。回呼傳回錯誤且交易復原成功時會保留基線。交易中斷或選項變更後，下次呼叫會重新準備。呼叫在遷移期間被取消時，下一次更新會先等待執行中的遷移結束。

將 `without_migration_events` 設為 `true`，可在準備期間抑制所選連線的查詢等連線事件。遷移生命週期事件、查詢日誌和其他連線的事件仍可使用。測試回呼和準備階段以外的命令會正常分發連線事件。

## 重建與復原遷移 {#database-migrations}

需要在測試中自行提交交易時，使用 `run_database_migrations`。它會在夾具的受管預設 MySQL 連線先執行 `migrate:fresh`，回呼結束後再執行 `migrate:rollback`。回呼回傳錯誤或 panic 時也會復原同一個測試資料庫。

設定 `drop_views` 可在重建時一併刪除檢視表。設定 `seed` 可執行預設 Seeder，也可透過 `seeder` 指定名稱。取消該 Future 後，呼叫 `close().await` 或啟動下一次資料庫重設，完成待處理的復原。

```rust
use openrust::testing::{DatabaseMigrationsOptions, TestApp};

async fn check_empty_items(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.run_database_migrations(DatabaseMigrationsOptions::default(), |test| {
        Box::pin(async { test.assert_database_empty("items").await })
    }).await
}
```

## 測試之間清空資料表 {#database-truncation}

每次測試前，在受管夾具上呼叫 `truncate_database_tables`。首次呼叫會在預設連線執行 `migrate:fresh`。後續呼叫會清空所選連線中有資料的資料表，並依選項重新填充預設連線。用 `drop_views` 控制首次重建是否刪除檢視表，用 `seed` 或 `seeder` 選擇填充方式。

`connections_to_truncate` 為空時使用預設連線。`tables` 提供共用篩選規則，`tables_by_connection` 為具名連線指定規則。篩選項使用目錄中的實際資料表名稱，可加上資料庫名稱。`only` 非空時只清空列出的資料表，否則保留 `except` 中的資料表及遷移紀錄表。

清表會在獨占寫入工作階段停用並恢復外鍵檢查。MySQL 清表會隱含提交，請在測試交易外呼叫。取消 Future 後，下次資料庫重設或 `close().await` 會等待仍在執行的清表。

```rust
use openrust::testing::{DatabaseTruncationOptions, TestApp};

async fn reset_items(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.truncate_database_tables(DatabaseTruncationOptions {
        seed: true,
        ..Default::default()
    }).await?;
    test.assert_database_count("items", 1).await
}
```

## MySQL 交易隔離 {#mysql-transaction-isolation}

為測試應用程式設定專用的 MySQL 測試庫。先執行遷移和基礎填充，再呼叫 `test.database_transaction`。回呼中，使用預設連線的 HTTP 請求、程序內 Artisan 命令和資料庫斷言共用一個工作階段。成功和失敗都會回復，應用程式交易使用儲存點。

```rust
use openrust::testing::TestApp;

async fn check_seeded_items(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.database_transaction(|test| Box::pin(async move {
        test.artisan(["db:seed"]).await.assert_successful();
        test.assert_database_has("items", &[("name", "seeded".into())]).await
    })).await
}
```

使用 InnoDB 資料表。結構變更在回呼外執行。同一工作階段上的操作應逐一等待完成。另行啟動的工作、外部程序和其他具名連線有各自的交易邊界。

## 多個測試連線 {#multiple-test-connections}

呼叫 `TestApp::mysql_connections`，為每個具名伺服器 URL 建立獨立的受管資料庫。第一個名稱成為預設連線。`refresh_database` 透過 `migrate:fresh` 準備預設連線。在回呼前用 `migrate --database=<名稱>` 準備次要資料庫。

```rust
use openrust::testing::{RefreshDatabaseOptions, TestApp};

async fn run_test(
    url: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::mysql_connections(&[("mysql", url), ("reports", url)], |builder| {
        builder
    }).await?;
    test.artisan(["migrate", "--database=reports"]).await.assert_successful();
    let options = RefreshDatabaseOptions {
        connections_to_transact: vec!["mysql".into(), "reports".into()],
        ..Default::default()
    };
    test.refresh_database(options, |_| Box::pin(async { Ok(()) })).await?;
    test.close().await
}
```

用 `connections_to_transact` 選擇每次回呼結束後復原的連線，空清單選用預設連線。夾具已準備好時，`database_transaction_on` 可直接執行相同的復原流程。

## 模型工廠 {#model-factories}

發出請求或檢查資料庫前，可用模型工廠建立測試紀錄。模型工廠使用應用程式的 Eloquent 連線，寫入遵循同一夾具的交易規則。工廠定義與狀態見 [Eloquent 工廠](../eloquent/factories.md)。

## 資料庫斷言

在測試中匯入 `openrust::testing::prelude::*`，即可在 `Application` 上使用 `InteractsWithDatabase`。等待 `app.assert_database_has("items", json!({"name": "fixture", "description": null}))`，在目前的測試交易中檢查資料列的值。在等待前鏈式呼叫 `.connection("reports")` 可選用具名連線。斷言從寫入連線讀取，失敗時回報呼叫位置。模型斷言使用模型的連線及主鍵，包含已軟刪除的紀錄。

### 測試夾具上的資料庫斷言

用 `assert_database_has` 和 `assert_database_missing` 檢查資料列的值，支援空值。用 `assert_database_count` 核對資料列數，用 `assert_database_empty` 檢查空資料表。對應的 `On` 方法接受選填的連線名稱。

```rust
use openrust::{database::query::Record, testing::TestApp};

#[tokio::test]
async fn keeps_records_in_the_test_database() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::sqlite(|builder| builder)?;
    let db = test.database().await?;
    db.get_schema_builder()
        .create("items", |table| {
            table.id();
            table.string("name", 40);
        })
        .await?;
    db.table("items")
        .insert(&[Record::from([("name".into(), "fixture".into())])])
        .await?;
    test.assert_database_has("items", &[("name", "fixture".into())]).await?;
    test.assert_database_count("items", 1).await?;
    Ok(())
}
```

### 軟刪除與模型斷言 {#soft-deletion-and-model-assertions}

`assert_soft_deleted` 要求符合條件的資料列在 `deleted_at` 有值。`assert_not_soft_deleted` 要求存在符合條件的資料列，且其 `deleted_at` 為空。需要指定欄位名稱或連線時，使用 `assert_soft_deleted_on` 或 `assert_not_soft_deleted_on`。

將 Eloquent 模型傳給 `assert_model_exists` 或 `assert_model_missing`，依模型連線和主鍵查詢。已軟刪除的資料列仍視為存在。`assert_soft_deleted_model` 和 `assert_not_soft_deleted_model` 也會使用模型設定的軟刪除欄位。

```rust
use openrust::{database::eloquent::Model, testing::TestApp};

async fn assert_archived(
    test: &mut TestApp,
    model: &impl Model,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.assert_model_exists(model).await?;
    test.assert_soft_deleted_model(model).await
}
```

### 資料庫查詢次數 {#expects-database-query-count}

在要統計的程式碼前呼叫 `expects_database_query_count(expected, None)`。它統計目前測試應用程式所有連線產生的查詢。傳入 `Some("reports")` 可限定為具名連線。`pretend` 模式產生的查詢也會計入。執行失敗的 SQL 和夾具準備期間停用資料庫事件時的查詢不計入。

呼叫 `close().await` 核對次數並等待測試資料庫清理。次數不符會回傳錯誤，夾具仍會清理測試資料庫。夾具正常離開作用域時，次數不符會使測試失敗。

```rust
use openrust::testing::TestApp;

async fn count_queries(
    mut test: TestApp,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.expects_database_query_count(1, None).await?;
    test.database().await?.select("SELECT 1", &[]).await?;
    test.close().await
}
```
