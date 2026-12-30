# 測試入門

`try_create()` 在啟動前檢查明確指定的環境設定和 `refresh_database()`。無效的明確環境設定可能回傳 `StartupError::Env`。為啟動回呼載入設定失敗時回傳 `StartupError::ConfigurationFailed`。在非 `testing` 環境重新整理資料庫會回傳 `StartupError::RefreshDatabase`。`create()` 執行相同檢查，建構失敗時會 panic。繼承程序環境且無須提早載入設定時，應用程式在 `boot()` 載入設定，讓 Artisan 可以選擇環境。

應用程式在服務提供者和 `booted` 回呼執行後檢查搜尋、佇列和工作流程的最終設定。回呼中的設定變更會用於啟動檢查。缺少驅動程式時分別回傳 `StartupError::Search`、`StartupError::Queue` 或 `StartupError::Workflow`。搜尋設定使用物件。設定中的引擎名稱必須是非空字串，前綴為字串，佇列開關為布林值。啟動時使用與工作派發相同的時長解析規則檢查 `search.debounce_for` 和 `search.max_wait`。

## 執行測試 {#running-tests}

整合測試放在應用程式的 `tests/` 或相應 crate 下。使用已提交的鎖定檔執行工作區測試。

透過 Artisan 執行應用程式測試，或透過 Cargo 執行所有工作區成員的測試。使用 Artisan 時，可在測試篩選名稱前傳入 Cargo 選項，並在篩選名稱後以 `--` 傳入 Rust 測試執行器選項。遇到與 Artisan 同名的 Cargo 選項時，在 `test` 後立即加上一個 `--`，例如傳遞 Cargo 的 `--help`。

```sh
./artisan test --locked --test feature artisan_inspire_prints_an_attributed_quote -- --exact
cargo +1.99.0 test --workspace --locked
```

Artisan 從應用程式根目錄執行 Cargo，即時輸出結果並回傳 Cargo 的結束狀態。優先使用環境中的 `CARGO` 執行檔，未設定時從執行檔搜尋路徑呼叫 `cargo`。

## 平行測試 {#parallel-tests}

```sh
./artisan test --parallel --processes=4 --locked --test feature
./artisan test --parallel --processes=2 --test feature health -- --exact
./artisan test --parallel --test feature -- --list
```

Cargo 統一建置測試產物，原生執行器列舉符合的 libtest 案例，每個案例在獨立子程序執行，`--processes` 限制同時執行的子程序數。每個子程序取得獨立字串 `TEST_TOKEN`。案例失敗時命令傳回 1，Ctrl+C 傳回 130；列舉不會執行案例。支援篩選名稱、`--exact`、`--skip name`、`--ignored`、`--include-ignored`、`--nocapture` 及 `--show-output`，不支援的執行器選項明確報錯。普通 `artisan test` 繼續轉交 Cargo。

在測試 Provider 的 boot 方法內註冊鉤子，此時已進入所屬應用的門面上下文：

```rust
use openrust::{
    contracts::foundation::Application as _,
    support::facades::ParallelTesting,
    testing::ParallelTestError,
};

pub fn register_parallel_hooks() -> Result<(), ParallelTestError> {
    ParallelTesting::set_up_process(|app, token| Box::pin(async move {
        app.config()?.set("testing.token", token)?;
        Ok(())
    }))
}
```

`set_up_test_case`／`tear_down_test_case` 回呼接收真實可變 `TestApp`；程序與資料庫鉤子接收真實應用和 token。`set_up_test_database_before_migrating`、`set_up_test_database` 分別在受管 MySQL 夾具首次遷移準備前後執行；重複重設不重複觸發。回呼或遷移失敗後，重試不會把既有資料庫重新當作新建。

產生的功能測試使用 `TestApp::run_parallel_test`。既有功能測試可用它包裝測試正文，以執行案例鉤子；原生平行子程序還會自動執行程序鉤子。正文傳回錯誤或 panic 後仍執行清理。自訂執行器可用 `ParallelTesting::run_process`，也可明確呼叫六個 `call_*_callbacks` 入口；不要為原生子程序再包一層程序生命週期。

`option`、`token` 保留 false 與字串的區別。`resolve_options_using(Some(Arc::new(...)))`、`resolve_token_using` 設定所屬應用的解析回呼，傳 None 恢復建立服務時的程序環境快照；解析錯誤向上傳播。原生回呼接收具型別應用／夾具參數，其他依賴透過應用解析。回呼在註冊鎖外執行，可重入註冊。

預設應用服務在案例回呼前，把全域快取前綴設為 `原前綴 + test_<token>_`；`--without-cache` 保留原設定。儲存驅動仍遵循原規則：驅動層級前綴優先，檔案快取路徑不變，設定前已解析的倉儲保留舊前綴，需要時明確 purge。字串前綴重複設定時保留最初的基值；明確 null 遵循固定的重新擷取行為，通常使用字串前綴。

啟用 `view.compiled` 時，程序建立 `原路徑/test_<token>`。設定同時更新組態及已解析的 View／Blade 編譯器，先前建立的視圖實例也使用新目錄。程序正常結束只清理目前 token 子目錄，保留父目錄和其他 token。缺失或停用的編譯路徑保持原狀；明確 null 在設定更新後可重新擷取。用於路徑的自訂 token 若含分隔符或保留字元，會在檔案操作前報錯。

應用綁定預設啟用這些隔離行為。獨立建構的 `testing::ParallelTesting::new` 只提供生命週期服務；自訂替換需要標準隔離時，建構後呼叫 `with_default_isolation()`。

目前適配為每個案例獨立程序，並非跨案例常駐工作程序；現有受管 MySQL 夾具仍各自建立及清理資料庫。資料庫測試策略的自動接線、取消時的非同步鉤子／資料庫回收及 Linux／Windows 原生程序驗收仍單列待補，不能憑生命週期入口認定這些能力已提供。

用例結束時僅執行已註冊的清理回呼，不再重新設定快取前綴或編譯視圖路徑；清理回呼可以讀取測試正文修改後的設定。

### 可重用的平行測試資料庫

在 `run_parallel_test` 前呼叫 `TestApp::with_parallel_database()` 宣告測試案例使用資料庫。平行子行程將預設連線切換至 `<原資料庫名>_test_<token>`；既有測試資料庫會重用，預設保留。不存在時建立，再依序執行兩種資料庫回呼，重用時不重複執行。SQLite `:memory:` 保持原樣。既有受管 MySQL 夾具自行擁有獨立資料庫，不能疊加這兩種歸屬模式。

```sh
./artisan test --parallel --recreate-databases --drop-databases --test feature
./artisan test --parallel --without-databases --test feature
```

`--recreate-databases` 在行程準備時刪除對應 token 測試資料庫；`--drop-databases` 在行程正常清理時刪除。`--without-databases` 停用切換、建立及上述兩個刪除選項。這些操作保留原資料庫。URL、讀／寫候選及 PostgreSQL 直連端點皆使用對應測試資料庫，憑證及其他連線選項保持原設定。

此標記宣告資料庫相依，不自動選擇遷移或重設策略。在 `run_parallel_test` 正文中透過 `test.artisan(["migrate", "--force"]).await.assert_successful()` 執行所需遷移；SQLite、MySQL、PostgreSQL 皆支援顯式與重複遷移。各資料庫測試策略的自動遷移、交易及重設接線仍待補齊，不能假定受管 MySQL 重設助手已支援可重用資料庫。

## 測試環境 {#test-environment}

Artisan 給 Cargo 子程序設定 `APP_ENV=testing`。應用程式以該環境啟動時優先讀取 `.env.testing`，缺少時讀取 `.env`。程序環境和所選檔案都未定義 `CACHE_STORE` 或 `SESSION_DRIVER` 時，引導器分別補上 `array`。資料庫測試設定應放在測試環境中。修改環境設定前，可用 `./artisan config:clear` 清除應用程式的設定快取。

## 建立測試應用程式

用 `TestApp` 建立具有獨立暫存根目錄和服務容器的應用程式。啟動前可在 `test.root()` 下準備測試檔案。回呼接收一般應用程式 Builder，可以註冊本次測試所需的 Provider、路由和設定。

```rust
use openrust::{contracts::foundation::Application as _, testing::TestApp};

#[tokio::test]
async fn boots_a_test_application() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| builder)?;
    std::fs::write(test.root().join("fixture.txt"), "test data")?;
    test.boot().await?;
    assert_eq!(test.app().config()?.get("app.env"), Some("testing".into()));
    Ok(())
}
```

`boot` 執行應用程式引導，無須繫結連接埠。預設設定使用 `testing` 環境，自訂設定載入器提供自己的設定。測試夾具離開作用域時清理其暫存目錄。測試輔助工具不修改程序環境和工作目錄。

在首次 `boot`、HTTP 請求或 Artisan 命令前，把 `.env.testing` 寫入 `test.root()`。設定載入器可以從環境參數讀取目前夾具內的值，收到的 `APP_ENV` 為 `testing`。夾具忽略從程序繼承的 `APP_CONFIG_CACHE`、`APP_PACKAGES_CACHE`、`APP_ROUTES_CACHE` 和 `APP_EVENTS_CACHE` 路徑。要為夾具指定自訂路由快取時，在它的 `.env.testing` 中設定 `APP_ROUTES_CACHE`。

## 測試屬性巨集 {#test-attribute}

用 `#[openrust::test]` 宣告同步或非同步測試。無參數的測試可獨立執行。透過 `app = 工廠路徑` 啟動測試應用程式，並在該應用程式的容器作用域中執行測試。即使測試不接收參數，明確指定工廠也會建立應用程式作用域。工廠為每個測試傳回獨立的 `Application`。

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn checks_rust_values() {
    assert_eq!("42".parse::<u32>().unwrap(), 42);
}

fn test_application() -> Application {
    Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([("app".into(), serde_json::json!({"locale": "en"}))].into())
        })
        .with_route_files(openrust::foundation::configuration::Routing::default().health("/up"))
        .create()
}

#[openrust::test(app = test_application)]
async fn health_check(app: Application) {
    app.get("/up").await.assert_ok();
}
```

應用程式骨架已提供 `app::testing::create`，接收 `Application` 的測試可以省略工廠參數。預設工廠沿用應用程式裝配，為每個應用程式提供獨立的 SQLite 記憶體資料庫。工廠在啟動時執行已註冊的遷移，並在每個應用程式測試結束後回復寫入。可呼叫 `app::testing::configure()` 自訂工廠。只有二進位目標的專案仍可使用明確指定的工廠。

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn health_check(app: Application) {
    app.get("/up").await.assert_ok();
}
```

### 設定測試應用程式工廠 {#application-test-environment}

`for_testing` 以指定的目錄為應用程式根目錄，優先讀取 `.env.testing`，檔案缺少時讀取 `.env`。程序環境優先於檔案。缺少的設定使用本機測試預設值，例如記憶體快取與工作階段、同步佇列。金鑰為空時為目前應用程式產生獨立金鑰。

```rust
use openrust::{Application, foundation::configuration::Routing, support::facades::Config};
use openrust::testing::MakesHttpRequests;

fn test_application() -> Application {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    Application::configure_at(root.clone())
        .for_testing(&root)
        .with_env("APP_NAME", "Billing")
        .with_config(|_, env| {
            Ok([("app".into(), serde_json::json!({
                "name": env.get_utf8("APP_NAME")?,
                "env": env.get_utf8("APP_ENV")?,
                "locale": "en",
            }))].into())
        })
        .with_route_files(Routing::default().health("/up"))
        .create()
}

#[openrust::test(app = test_application)]
async fn configured_application(app: Application) {
    assert_eq!(Config::string("app.name").unwrap(), "Billing");
    assert_eq!(Config::string("app.env").unwrap(), "testing");
    app.get("/up").await.assert_ok();
}
```

`with_env` 和 `with_envs` 只覆蓋目前應用程式的值，並優先於已讀取的值。`replace_env(Env::from_iter(...))` 從明確提供的值開始。這些建構器選項直接載入設定，避免舊的設定快取覆蓋測試值。記憶體快取與工作階段使用 `array`，捨棄廣播使用 `null`。

### 可重現的測試資料 {#test-faker-seed}

應用程式測試屬性巨集依完整測試名稱初始化 Faker 的亂數種子。輸入與呼叫順序相同時，重複執行同一測試會產生相同的亂數序列。每個應用程式與語言使用各自的產生器。測試資料需要獨立於測試名稱的固定序列時，在 Faker 實例上呼叫 `reseed`。

```rust
use openrust::{Application, database::eloquent::factories::fake};

#[openrust::test]
fn same_seed_repeats_the_sequence(_app: Application) {
    let faker = fake(Some("en")).unwrap();
    faker.reseed(42);
    let first = faker.uuid();
    faker.reseed(42);
    assert_eq!(faker.uuid(), first);
}
```

## 建立測試 {#creating-tests}

Artisan 將功能測試寫入 `tests/feature/`，將單元測試寫入 `tests/unit/`。產生的功能測試會啟動暫存應用程式並檢查健康路由，單元測試使用 Rust 標準測試入口。

```sh
./artisan make:test HealthTest
./artisan make:test GreetingTest --unit
```

在 `tests/feature/main.rs` 宣告 `mod health_test;`，在 `tests/unit/main.rs` 宣告 `mod greeting_test;`，讓 Cargo 探索測試檔案。巢狀名稱也需要宣告各層模組。然後執行指定測試。

```sh
cargo +1.99.0 test --locked --test feature test_health_test
cargo +1.99.0 test --locked --test unit test_greeting_test
```

需要存取應用程式私有模組的程式庫內部測試放在 `tests/unit/`，在 `tests/unit/mod.rs` 宣告。根目錄的 `lib.rs` 僅在測試時引入該模組。執行 `cargo test --locked -p openrust --lib` 執行這些測試。不要在獨立的 `tests/unit/main.rs` 中重複宣告。

使用 `-f` 或 `--force` 覆寫既有測試檔案。在應用程式根目錄加入 `stubs/test.rs.stub` 或 `stubs/test.unit.rs.stub` 可自訂樣板。產生器會將 `{{test}}` 替換為 Rust 測試函式名稱。
