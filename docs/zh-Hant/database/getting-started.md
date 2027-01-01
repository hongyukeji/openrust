# 資料庫

## 設定 {#configuration}

應用程式骨架從 `DATABASE_URL` 讀取預設連線位址。兩個變數都已設定時，預設連線優先使用 `DATABASE_URL`。既有設定可繼續使用 `DB_URL`。預設連線也會讀取 `DB_MAX_CONNECTIONS`、`DB_TIME_PRECISION`、`DB_STICKY`、`DB_READ_HOSTS` 和 `DB_WRITE_URL`。用 `DB_CONNECTION` 選擇具名連線。未設定時，非空的 `DATABASE_URL` 會使用 `postgres` 作為連線名稱，無 URL 的應用程式使用 SQLite。

`artisan install:init` 在更新檔案前會略過設定快取，重新載入應用程式設定並檢查預設連線的寫入端點。設定了 `DB_WRITE_URL` 時，該位址必須可用。

未設定 `DB_DATABASE` 時，MySQL、MariaDB、PostgreSQL 和 SQL Server 從應用程式名稱產生預設資料庫名稱。設定中的 `database_name` 方法沿用 ASCII 轉寫，將字母轉為小寫，並將連續空白或特殊字元合併為底線。移除開頭的數字及底線，例如 `123 Store` 轉為 `store`；結果為空時回傳設定錯誤，提示明確設定 `DB_DATABASE`。明確設定的 `DB_DATABASE` 或非空 `DB_URL` 優先於預設資料庫名稱的產生。結果最多保留 63 個 ASCII 位元組，並移除尾部底線。例如，`ExampleStore` 轉為 `examplestore`，`My Shop-V2` 轉為 `my_shop_v2`。明確設定的 `DB_DATABASE` 原樣使用。SQLite 繼續使用檔案路徑預設值。連線前建立對應資料庫，既有資料庫可用 `DB_DATABASE` 明確指定。

應用程式從 `config/database.rs` 讀取資料庫設定，預設連線為 `sqlite`。請先建立 `database/database.sqlite`，也可設定 `DB_DATABASE=:memory:` 使用臨時資料庫。SQLite 相對路徑以應用程式根目錄為基準。記憶體資料庫使用單一實體連線，預設使用私有快取，可在 URL 中明確啟用共用快取。

應用程式內建 SQLite 3.54.1。可寫入的 SQLite 檔案預設使用 WAL。SQLite 連線預設使用 `synchronous=NORMAL`，鎖定等待逾時為 5 秒，並啟用外鍵約束。URL 支援 `journal_mode`、`synchronous`、以毫秒計的 `busy_timeout`、`foreign_keys` 和 `statement_cache_capacity`。例如，`sqlite://database/app.sqlite?mode=rwc&busy_timeout=1500` 允許 SQLite 建立檔案，鎖定等待上限為 1.5 秒。這些 URL 參數優先於對應的連線設定。使用 `mode=ro` 以唯讀方式開啟現有檔案。

SQLite 統一透過 `rusqlite` 執行框架查詢、交易和遷移。 未指定資料庫 URL 時，`artisan install:init` 會在更新應用程式設定前建立缺少的父目錄，並開啟或建立指定的 SQLite 檔案。明確設定 `DATABASE_URL` 時，依 URL 指定的模式開啟資料庫。

在程式碼中設定 SQLite 時，從 `openrust::config::database` 匯入 `ConnectionConfig` 和 `SqliteOptions`。將結果轉為 `openrust::config::Value`，放入 `database.connections`。相對檔名以應用程式根目錄為基準。`SqliteOptions::new()` 使用獨立的記憶體資料庫。用 `create_if_missing(true)` 允許連線建立檔案，用 `read_only(true)` 以唯讀方式開啟檔案。

```rust
use openrust::config::{
    ConfigError, Value,
    database::{ConnectionConfig, SqliteOptions},
};

fn reporting_connection() -> Result<Value, ConfigError> {
    ConnectionConfig::sqlite(
        SqliteOptions::new()
            .filename("database/reporting.sqlite")
            .create_if_missing(true),
    )
    .try_into()
}
```

MySQL 使用 `DB_CONNECTION=mysql`，並設定 `DB_HOST`、`DB_PORT`、`DB_DATABASE`、`DB_USERNAME` 和 `DB_PASSWORD`。應用程式透過 `DB_URL` 設定連線的 `url`，由它提供驅動及連線憑證。應用程式的 MySQL 連線預設要求 TLS。可用 `MYSQL_ATTR_SSL_CA` 啟用憑證及主機名稱驗證，也可在連線設定中指定 `ssl_mode` 和 `ssl_ca`。 `verify_identity` 驗證憑證鏈及伺服器名稱。`verify_ca` 驗證憑證鏈。

MySQL 和 MariaDB 預設透過 `mysql_async` 在 TCP 連線上執行框架查詢、交易和遷移。Unix 通訊端連線必須使用原生驅動程式、UTF-8 路徑並明確設定 `ssl_mode=disabled`。需要 TLS 時請使用 TCP。

MySQL 和 MariaDB 使用 `mysql_async`，PostgreSQL 使用 `tokio-postgres`。請從連線設定、URL 和 `read`、`write`、`direct` 覆寫項目移除 `native_driver=false`。框架會在建立連線池前拒絕該選項。

框架執行時不再依賴 SQLx。透過 `Row` 讀取結果，使用 `DatabaseError::as_server_error()` 取得伺服器診斷。斷線偵測器不再辨識外部 SQLx 錯誤。

匯出和還原 Schema 快照需要使用原生寫入連線。MySQL 和 MariaDB 跨連線子查詢的兩端都要使用原生驅動程式，且伺服器端點必須相符。

在非 Unix 平台上，MySQL、MariaDB 和 PostgreSQL 不接受非空的 `unix_socket`。

### MariaDB {#mariadb}

設定 `DB_CONNECTION=mariadb`，主機、資料庫、憑證及 TLS 設定與 MySQL 相同。透過 `DB_URL` 設定時使用 `mariadb://`。若要驗證伺服器憑證及名稱，請將 `MYSQL_ATTR_SSL_CA` 指向伺服器 CA 憑證，並讓 `DB_HOST` 使用憑證所涵蓋的名稱或位址。

MariaDB 方言支援 JSON 欄位更新與由 JSON 產生欄位。`uuid()` 在 10.7 之前使用 `char(36)`，從 10.7 起使用原生 `uuid`。資料庫佇列從 10.6 起使用 `SKIP LOCKED`。實測版本請參閱[發佈矩陣](../prologue/releases.md)。

### SQL Server {#sql-server}

設定 `DB_CONNECTION=sqlsrv`，並設定 `DB_HOST`、`DB_PORT`、`DB_DATABASE`、`DB_USERNAME` 和 `DB_PASSWORD`。連線 URL 使用 `sqlsrv://`。資料庫驅動程式使用 Rust TDS 用戶端，需要 TLS 並驗證伺服器憑證。使用私有 CA 時，將 `DB_SSL_CA` 指向簽發憑證，並使用伺服器憑證涵蓋的主機名稱或位址。

實測安裝使用 SQL Server 2017 或 2022 上已建立的資料庫。啟動 HTTP 和資料庫佇列 Worker 前執行 `artisan migrate --force`。實測建置請參閱[發佈矩陣](../prologue/releases.md)。

透過 IPv6 連線時，`DB_HOST` 使用 `::1` 等字面位址，連接埠單獨設定在 `DB_PORT`。URL 中的位址用方括號包住，例如 `sqlsrv://user:password@[::1]:1433/app`。

### MySQL 5.7 TLS {#mysql-57-tls}

MySQL 5.7.44 需要能透過 ECDHE 協商 TLS 1.2 的伺服器建置。Oracle 通用 Linux 封存檔使用 RSA 伺服器憑證及下列 `mysqld` 設定。透過 `ssl-ca`、`ssl-cert` 和 `ssl-key` 設定 CA、伺服器憑證及私密金鑰。

```ini
[mysqld]
require_secure_transport=ON
tls_version=TLSv1.2
ssl_cipher=ECDHE-RSA-AES128-GCM-SHA256:ECDHE-RSA-AES256-GCM-SHA384
```

應用程式的 `MYSQL_ATTR_SSL_CA` 指向 CA 憑證，`DB_HOST` 使用伺服器憑證中的名稱或位址。

#### Oracle Linux 7 映像 {#mysql-57-oracle-linux-7}

原版 `mysql:5.7` 映像缺少 MySQL 用戶端所需的伺服器端 ECDHE 設定。從儲存庫根目錄建置衍生映像。它為固定的 MySQL 5.7.44 伺服器啟用臨時曲線選擇，並套用上方的 TLS 設定。

```sh
docker build --platform linux/amd64 -t openrust/mysql57-ecdhe docker/mysql57-ecdhe
```

使用 `openrust/mysql57-ecdhe` 時沿用原映像的資料庫掛載與環境變數。掛載 RSA 伺服器憑證和私密金鑰，並將容器內的路徑傳給 `--ssl-ca`、`--ssl-cert` 和 `--ssl-key`。應用程式透過 `MYSQL_ATTR_SSL_CA` 和 `DB_HOST` 驗證憑證與伺服器名稱。請參閱[發佈矩陣](../prologue/releases.md)。

### 讀寫連線

在 `config/database.rs` 的具名連線中設定 `read` 和 `write`。每個角色繼承共用設定，並覆寫自己的欄位。MySQL 在建立連線池設定時打亂主機清單，主機無法連線時會嘗試下一個。密碼由環境提供。

```json
{
  "driver": "mysql",
  "database": "app",
  "username": "app",
  "read": { "host": ["replica-1", "replica-2"] },
  "write": { "host": "primary" },
  "sticky": true
}
```

查詢預設走讀庫。寫入和交易走寫庫。`sticky` 預設為 `true`，同一次 HTTP 請求或 Artisan 執行中，修改資料後的查詢走寫庫。設為 `false` 可關閉此行為。Eloquent 的 `first_or_create` 和 `update_or_create` 一律從寫庫開始查找，包括關閉 `sticky` 時。直接使用 `DatabaseManager` 時，連線複本共用路由狀態，可用 `forget_record_modification_state` 清除。用 `select_from_write_connection` 將單次查詢送往寫庫。

型別化查詢的 `update()` 或 `delete()` 影響零列時，不會讓後續讀取切換到寫入端，也不會清除先前寫入的黏著狀態。請直接使用框架的 `QueryResult`，不再轉換 SQLx 驅動程式結果。

需要讓同一工作階段的後續請求讀到最近寫入的資料時，在 `web` 群組的 `StartSession` 後加入 `openrust::http::middleware::PreventStaleDatabaseReads::default()`。預設連線寫入後兩秒內，讀取使用寫入端。唯讀請求不會延長時間。用 `PreventStaleDatabaseReads::new(std::time::Duration::from_secs(5))` 改為五秒，傳入 `Duration::ZERO` 則關閉。


MySQL 或 PostgreSQL 拒絕連線時，透過 `error.original()` 比對 `DatabaseError::ConnectionRefused { endpoint, .. }` 取得主機和連接埠或通訊端路徑。原生驅動程式直接回報拒絕結果。連線池已滿時，仍在 `acquire_timeout` 內等待可用連線。

透過 `error.original()` 比對 `DatabaseError::Pool { reason, .. }`，無須檢查 SQLx 錯誤。`PoolError::TimedOut` 表示取得連線逾時，`PoolError::Closed` 表示連線池已關閉。

使用 SQLite、MySQL 或 PostgreSQL 時，可將 `openrust::Error` 傳給 `db::is_unique_violation(&error)`、`db::is_foreign_key_violation(&error)` 或 `db::is_check_violation(&error)`，分別判斷唯一、外鍵或 CHECK 約束衝突。取得 `DatabaseError` 時可直接呼叫同名方法，如 `error.is_foreign_key_violation()`。

引擎回報錯誤時 `error.as_server_error()` 傳回 `Some(&ServerError)`，連線池逾時則傳回 `None`。`kind` 是統一的 `ErrorKind`，`code` 是 SQLSTATE 或 SQLite 延伸碼，`mysql_errno` 是 MySQL 錯誤編號。PostgreSQL 還可能提供 `constraint` 和 `routine`。

參數轉換失敗會傳回 `DatabaseError::Encode`。`ColumnDecode` 標明出錯的欄位，內部可能包含 `DatabaseError::Decode`。可沿錯誤鏈查看原始轉換錯誤。

`DatabaseError::Io` 的 `source` 提供原始 `std::io::Error`。包含端點資訊的連線拒絕錯誤使用 `ConnectionRefused`。

用 `db::is_lost_connection(&error)` 判斷應用程式錯誤是否來自中斷或無法繼續服務的連線。`Query` 預設不重送失敗陳述式。僅在交易外且陳述式可安全重複執行時呼叫 `retry_on_lost_connection()`。

MySQL、MariaDB 在借出重複使用的連線時檢查連線狀態。原生 PostgreSQL 檢查閒置至少一分鐘的連線，系統暫停時間也計入閒置時間。每次檢查最多使用 `acquire_timeout` 內的五秒。檢查失敗時，連線池會捨棄該連線，並在剩餘時間內取得可用連線。

PostgreSQL、MySQL、MariaDB 和檔案型 SQLite 可在具名連線或連線 URL 中按秒設定 `idle_timeout` 和 `max_lifetime`，預設分別為 600 秒與 1800 秒。在連線設定中將欄位設為 `null` 即可停用對應限制。記憶體 SQLite 會保持連線開啟以保留資料庫內容。

原生驅動程式會將主機休眠的時間計入這兩項限制。進行中的交易會保留連線，直到交易結束。

在 PostgreSQL、MySQL、MariaDB 或 SQLite 的連線設定中設置 `init_sql`，可在每次建立實體連線時執行可信 SQL。依執行順序提供 SQL 字串陣列。所有陳述式成功後，連線池才會借出連線。等待連線、建立連線及執行這些陳述式共用同一個 `acquire_timeout`。

## 查看資料庫結構 {#inspecting-the-database}

執行 `./artisan db` 開啟預設連線的命令列用戶端，或用 `./artisan db pgsql` 指定連線。請將對應的 `sqlite3`、`mysql`、`mariadb`、`psql` 或 Go 版 `sqlcmd` 放入 `PATH`。SQLite 需要已有的資料庫檔案。PostgreSQL 設定直連時預設使用直連，`--pooled` 選擇連線池端點。`--read` 和 `--write` 分別選擇讀取、寫入連線，不能同時使用。用戶端結束代碼會傳回呼叫端。

SQL Server 連線設定資料庫登入憑證後可執行 `./artisan db sqlsrv`。Artisan 透過子程序環境傳遞密碼。用戶端要求加密連線，並使用系統信任存放區。連線設定了自訂 `ssl_ca` 時，Artisan 會拒絕啟動用戶端。需要使用私有 CA 時，請設定系統信任存放區並省略該連線的 `ssl_ca` 設定。[安裝 sqlcmd](https://learn.microsoft.com/en-us/sql/tools/sqlcmd/sqlcmd-download-install)

用 `db:show` 列出資料表與檢視表，用 `db:table` 查看資料表的欄位、索引和外部索引鍵。兩者預設使用應用程式的資料庫連線，可傳入 `--database` 選擇已設定的具名連線。

```sh
./artisan db:show
./artisan db:table users --database=pgsql
./artisan db:table public.users --database=pgsql --json
```

命令讀取結構中繼資料，無需掃描資料列。資料表名稱遵循 Schema API 的前綴和選用 schema 限定規則。指令碼可傳入 `--json`。連線未知、資料表缺少或查詢失敗時，傳回結束代碼 1。

### 監控連線數

執行 `./artisan db:monitor` 查看預設連線寫入伺服器的連線數。若要同時檢查多個具名連線並設定警示門檻，可執行 `./artisan db:monitor --databases=mysql,pgsql --max=100`。

MySQL 和 MariaDB 讀取 `Threads_connected`，PostgreSQL 統計整個執行個體的用戶端連線，SQL Server 統計目前帳號可見的使用者工作階段。統計包含監控連線本身。SQLite 無伺服器統計，命令傳回結束代碼 1。

當連線數達到或超過指定的正整數門檻時，命令顯示 `ALERT`，並為每個連線名稱派發一次 `openrust::database::events::DatabaseBusy` 事件，包含 `connection_name` 和 `connections`。檢查成功時即使觸發警示也傳回結束代碼 0。省略 `--max` 時只報告連線數。

## 執行 SQL

在應用程式生命週期內使用 `Db::select`、`Db::select_one`、`Db::scalar`、`Db::insert`、`Db::update`、`Db::delete` 和 `Db::statement`。SQL 使用 `?` 預留位置，參數另行傳入。`select_one` 傳回可選資料列，`scalar` 在無相符資料列時傳回 SQL null，有結果時須只有一個欄位。`update` 和 `delete` 傳回受影響的列數。`unprepared` 執行原始 SQL，應傳入由應用程式控制的文字。

`Db::connection(Some("name"))` 解析具名連線並共用應用程式內的連線池。查詢非同步執行，參數使用具型別的值。MySQL 無號整數和定點小數保留完整精確度，定點小數結果以文字表示。

SQLite 查詢傳回 `REAL` 時，讀取為 `Decimal` 會捨入到 15 位有效數字並移除尾端的零，避免 `0.1 + 0.2` 等結果帶有二進位浮點誤差。SQLite 文字和整數保留其十進位精確度。

`Decimal` 在輸出符合剖析位數上限時使用一般十進位文字。帶小數位的零會保留其位數，例如 JSON 中的 `"0.00"`。MySQL 和 PostgreSQL 保留定點欄位在資料庫中儲存的小數位。SQLite 需要原樣保留寫入的小數位時，使用 `TEXT` 欄位。

```rust
use openrust::{config::Repository, database::{DatabaseManager, Value}};
use std::sync::Arc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Repository::new([(
        "database".into(),
        serde_json::json!({
            "default": "sqlite",
            "connections": {
                "sqlite": {"driver": "sqlite", "database": ":memory:", "max_connections": 1}
            }
        }),
    )].into());
    let manager = DatabaseManager::new(
        Arc::new(config),
        std::env::current_dir()?,
    );
    let connection = manager.connection(None)?;
    connection.statement("CREATE TABLE IF NOT EXISTS notes (body TEXT)", &[]).await?;
    connection.insert("INSERT INTO notes VALUES (?)", &["A bound value".into()]).await?;
    let value = connection.scalar("SELECT body FROM notes WHERE body = ?", &["A bound value".into()]).await?;
    assert_eq!(value, Value::from("A bound value"));
    Ok(())
}
```

### 查詢多個結果集 {#selecting-multiple-result-sets}

使用 `Db::select_result_sets` 執行可傳回多個結果集的 MySQL 預備陳述式，例如預存程序呼叫。結果依傳回順序排列，並保留空結果集。MySQL 的 `CALL` 還會在最後傳回一個空的狀態結果集。

傳入 `true` 時遵循正常的讀取連線路由，傳入 `false` 時使用寫入連線。在交易中透過交易物件呼叫此方法，查詢會在交易所在連線上執行。SQLite 對此介面傳回 `DatabaseError::UnsupportedOperation`。

```rust
use openrust::database::{Connection, DatabaseResult, Row};

async fn find_active_users(db: &Connection, active: bool) -> DatabaseResult<Vec<Vec<Row>>> {
    db.select_result_sets("CALL find_active_users(?)", &[active.into()], true).await
}
```

### 使用具名繫結 {#using-named-bindings}

使用 `:name` 預留位置，並透過 `Bindings::Named` 傳入對應的值。鍵可以帶前導冒號，鍵的排列順序無須與 SQL 一致。

為每個具名參數繫結值，每條陳述式使用一種預留位置。SQLite 允許重複使用同一個名稱。使用 MySQL 原生預備陳述式時，每個預留位置使用不同名稱。

```rust
use openrust::{database::{Bindings, DatabaseResult, Row}, support::facades::Db};

async fn find_user(id: i64) -> DatabaseResult<Option<Row>> {
    Db::select_one(
        "SELECT * FROM users WHERE id = :id",
        Bindings::Named(&[("id", id.into())]),
    ).await
}
```

### 使用多個資料庫連線

用 `Db::connection(Some("reporting"))` 按名稱選擇連線。用 `::read` 和 `::write` 後綴直接選擇對應角色，例如 `Db::connection(Some("reporting::read"))`。

#### 作用域內的預設連線 {#scoped-default-connection}

用 `Db::using_connection` 為同一個 Future 內的查詢、模型和新交易選擇具名預設連線。明確指定的連線優先。Future 回傳、發生 panic 或被丟棄後，恢復外層的預設連線。連線在作業需要時解析。

在應用程式作用域內，`db::using_connection` 可原樣回傳任意非同步結果，例如 `db::using_connection("reporting", async { db::manager().default_connection_name() }).await` 直接回傳連線名稱。

```rust
use openrust::database::Db;

let total = Db::using_connection("reporting", async {
    Db::table("reports")?.count().await
}).await?;
```

`openrust::task::spawn` 和 `openrust::task::spawn_blocking` 會把目前的選擇帶入新任務。原生 Tokio 任務可透過明確傳入的資料庫管理器使用其設定預設值。新建的 `Application::scope` 從設定中的預設連線開始。已開啟的交易繼續使用原本的連線。

#### 執行時選擇連線 {#execution-time-connection}

`Db::table` 在查詢執行時解析目前應用的預設連線。透過 `connection("reporting")` 可選取已設定的具名連線。`to_sql()` 和 `get_bindings()` 使用目前連線產生診斷資訊，同一個建構器可在另一個應用作用域執行並重新解析連線。`Connection::table` 使用明確指定的連線，`Transaction::table` 使用所繫結的交易。

```rust
use openrust::database::Db;

let named = Db::table("execution_routes")?.connection("reporting");
let marker = named.value::<String>("marker").await?;
```

#### 直連別名 {#direct-connection-alias}

對 MySQL 和 SQLite，`Db::connection(Some("mysql::direct"))` 會讓讀寫操作都使用該連線的寫入端點。將 `mysql` 換成實際連線名稱。查詢記錄和事件會以 `QueryRole::Direct` 標示。未設定獨立直連端點時也會回退到寫入端點。

PostgreSQL 的 `direct` 設定非空時，`Db::connection(Some("pgsql::direct"))` 會選擇獨立端點。依需要設定 `DB_DIRECT_HOST`、`DB_DIRECT_PORT`、`DB_DIRECT_USERNAME`、`DB_DIRECT_PASSWORD` 與 `DB_DIRECT_SSLMODE`。具名連線的 `direct` 選項繼承其基礎設定。遷移和帳本操作預設使用該端點。明確指定 `::read`、`::write`、`::direct` 後綴時，依呼叫端指定的角色執行。

PgBouncer 交易池使用 `max_prepared_statements=0` 時，選用原生驅動程式並將 `statement_cache_capacity` 設為 `0`。查詢建構器、`Connection::query` 和 `query!` 在交易內外均使用無名預備陳述式。設定 `sslmode=verify-full` 可驗證伺服器憑證和主機名稱。使用私有憑證授權單位時，以 `sslrootcert` 指定 CA 憑證路徑。

PostgreSQL 的 `SslMode::Allow`（`allow`）先嘗試明文連線。舊版型別化設定將 `allow` 解析為 `prefer`。需要優先嘗試 TLS 時，請明確使用 `SslMode::Prefer`（`prefer`）。兩種模式都允許明文連線。

使用 `Connection::query` 或 `query!` 時，PostgreSQL 會保留可為 NULL 的基本型別與 `Decimal` 的參數型別。例如，`None::<i32>` 是 `integer` 參數，`None::<Decimal>` 是 `numeric` 參數。同一型別參數在 `Some` 和 `None` 間切換時可重用快取的預備陳述式。

PostgreSQL 根據所在運算式或目標欄位推斷字串、ULID、JSON 和向量參數的 SQL 型別。運算式有型別歧義時，在 SQL 中明確轉換預留位置，例如 `concat($1::text, $2::text)`。

當 PostgreSQL 推斷出 `uuid` 或 `inet` 時，`Connection::query` 和 `query!` 可以繫結 UUID 字串，以及帶選用網路前綴的 IPv4 或 IPv6 位址。PostgreSQL 也接受 `cidr`、`numeric` 等由 SQL 上下文決定型別的字串值。具名和無名陳述式均可混用文字格式的字串參數與二進位格式的型別化參數。

PostgreSQL 預設使用原生驅動程式。直連的陳述式快取容量預設為 100，每個實體連線依 SQL 文字及參數型別快取陳述式。

在程式碼中使用 `openrust::config::database` 的 `ConnectionConfig::postgres(PostgresOptions::new())` 建立 PostgreSQL 連線。可在 `PostgresOptions` 設定位址、資料庫、TLS 憑證及啟動參數。啟用雙向 TLS 時同時設定客戶端憑證和私密金鑰。將連線轉為 `openrust::config::Value` 後加入 `database.connections`。憑證相對路徑以應用程式根目錄為基準。明確使用 Unix 通訊端時，傳入通訊端所在目錄。

Artisan 會將所選連線的 TLS 憑證傳給 PostgreSQL 用戶端。`schema:dump` 呼叫 `pg_dump`，載入 SQL 快照時呼叫 `psql`，載入自訂封存檔時呼叫 `pg_restore`。請在執行 Artisan 的主機上安裝這些 PostgreSQL 用戶端程式。

在交易外，如果 PostgreSQL 在執行前拒絕快取的結果欄位結構，或回報預備陳述式已釋放，驅動程式會重新預備並重試一次。在交易內，呼叫端會收到 PostgreSQL 錯誤。

PostgreSQL 查詢結果可以將文字型別、列舉標籤、`citext`、`json` 和 `jsonb` 解碼為 Rust 的 `String`。UUID 使用 `Uuid` 讀取，精確小數使用 `Decimal`。如需將其他欄位讀取為文字，在 SQL 中轉換結果，例如對 `inet` 欄位使用 `SELECT host::text AS host`。

`DB_POOLED=true` 或設定 `direct` 端點時，預設原生連線在集區端點使用無名陳述式。集區端點不接受 `native_driver=false`。設定正數 `statement_cache_capacity`，連線使用具名陳述式，須啟用 PgBouncer 的具名陳述式追蹤。讓應用程式和伺服器的 `search_path` 保持一致，遷移使用直連端點。

#### 設定連線的時間精度 {#database-connection-time-precision}

將 `ConnectionConfig::time_precision` 設為 `0` 到 `6`，可控制小數秒位數。型別化連線預設使用 `6`。呼叫 `Database::apply_env` 時，`DB_TIME_PRECISION` 會覆寫預設連線的精度。

當 `SUM` 傳回 PostgreSQL `NUMERIC` 或 MySQL `DECIMAL` 時，`scalar::<i64>()` 可以讀取 `42.00`，但會拒絕 `42.01` 和超出 `i64` 範圍的值。文字欄位不做此轉換。衍生 `Newtype` 的型別沿用內部型別的解碼規則。

使用 `db::Value::json(value)` 明確以 JSON 繫結可序列化的值。例如 `db::Value::json(vec![1_u8, 2])` 繫結的是 `[1,2]`，而非二進位資料。序列化失敗時，執行查詢會回傳錯誤。

SQLite 型別化 SQL 將時間戳記轉為 UTC 並明確寫入 `+00:00`，例如 `2024-02-29T23:30:00.120+00:00`。本機日期時間保留原值，不附加時區偏移。原生驅動程式在格式化前依設定截斷小數秒。

PostgreSQL 二進位解碼會拒絕無限日期和時間戳記、超出支援範圍的日期時間以及 `TIME '24:00:00'`。使用 `try_get` 處理欄位解碼錯誤；如需保留字面值，請在 SQL 中明確轉換為文字。

MySQL 和 MariaDB 的 `TIME` 可以表示時長。負值和達到或超過 24 小時的時長應以文字讀取，不應視為一天中的時間。二進位協定中的全零日期解碼為 `NULL`，午夜仍是有效時間。

將 SQLite 結果讀為 Jiff `DateTime` 或 `Timestamp` 時，整數表示 Unix 秒，浮點數表示儒略日。對於文字，`DateTime` 保留當地日期和時間，`Timestamp` 依偏移量換算，未指定偏移量時使用 UTC。

框架查詢在編碼前依設定精度截斷型別化時間及日期時間參數。Schema 時間欄位省略精度時會使用連線精度。欄位定義優先使用明確指定的精度。

#### 設定讀寫端點 {#typed-database-endpoints}

使用 `ConnectionConfig::read` 和 `ConnectionConfig::write` 指定 `Endpoint`。像是 `replica:5432` 的位址會繼承來源連線的資料庫、憑證和選項。完整 URL 可為同一資料庫驅動提供獨立的連線設定。讀寫端點共用連線池限制及工作階段初始化。

用 `DB_READ_HOSTS` 設定以逗號分隔的位址或完整 URL 清單，並用 `DB_WRITE_URL` 設定寫入端的 URL。已設定讀取端時，如果所有候選連線均失敗，讀取會回傳讀取端錯誤。交易和寫入成功後的黏滯讀取使用寫入端。

#### 定義資料庫設定區段 {#typed-database-configuration-section}

應用程式可在 `#[openrust::config::section(key = "database")]` 函式中回傳 `Database`，並透過 `add_connection` 新增具名連線。`Database::from_env` 從 `DB_CONNECTION` 讀取預設連線名稱，變數缺少時使用 `postgres`。新增連線後呼叫 `apply_env`，即可用 `DATABASE_URL`、`DB_MAX_CONNECTIONS` 和 `DB_STICKY` 覆寫預設連線的對應設定。

啟用[託管平台模式](../the-basics/requests.md#configuring-trusted-hosts)時，型別化設定會將 PostgreSQL、MySQL 或 MariaDB 的 `DATABASE_URL` 憑證中直接寫出的 `+` 解讀為空格。憑證中的加號以 `%2B` 表示。

HTTP 與資料庫共用此開關。值不區分大小寫。`1`、`true`、`(true)`、`yes`、`on` 啟用，未設定、空值、`0`、`false`、`(false)`、`no`、`off`、`null`、`(null)`、`empty`、`(empty)` 關閉。其他值會導致設定錯誤。僅在受信任的平台代理後啟用此開關，避免用戶端偽造轉送資訊。

#### 連線池逾時和工作階段初始化 {#database-pool-timeouts-and-initialization}

SQLite、PostgreSQL、MySQL 和 MariaDB 可透過 `ConnectionConfig` 的 `acquire_timeout`、`idle_timeout` 和 `max_lifetime` 設定時長，例如 `Duration::from_millis(250)`。取得逾時涵蓋等待連線和建立工作階段。將 `idle_timeout` 或 `max_lifetime` 欄位設為 `None` 可關閉對應限制。

使用 `initialize` 在每次建立實體連線時依序執行可信任的 SQL。初始化失敗的連線無法用於查詢。傳入 SQL 字面值或透過 `AssertSqlSafe` 明確宣告為可信任的陳述式。

`openrust::db::SqlStr::from_static` 儲存靜態 SQL 時無須配置記憶體。對已審查的執行期 SQL，可匯入 `openrust::db::SqlSafeStr` 並使用 `AssertSqlSafe(sql).into_sql_str()`。這個包裝不會驗證或跳脫輸入，使用者提供的值應作為參數繫結。

#### 設定 MySQL 和 MariaDB {#mysql-and-mariadb-connection-options}

使用 `openrust::config::database` 的 `ConnectionConfig::mysql(MySqlOptions::new())` 或 `ConnectionConfig::mariadb(MySqlOptions::new())`。將設定轉為 `openrust::config::Value` 後加入 `database.connections`。可設定每個實體連線的字元集和陳述式快取容量，容量為零時停用預備陳述式快取。使用明確的 Unix 通訊端時，將通訊端檔案路徑傳給 `socket`。

`MySqlOptions` 預設使用 `SslMode::Prefer`。使用 `SslMode::VerifyFull` 驗證伺服器身分。啟用雙向 TLS 時同時設定用戶端憑證和私密金鑰。憑證相對路徑以應用程式根目錄為基準。Artisan 執行 MySQL 和 MariaDB 快照用戶端時也會傳遞這些憑證。

#### 中斷、重連及清除連線 {#reconnecting-database-connections}

`Db::disconnect` 退役目前的讀寫連線池，下一次非同步操作依目前設定建立新池。`Db::reconnect` 立即更新連線池，保留邏輯連線與查詢日誌。`Db::purge` 同時清除快取的連線，下次解析會建立新的邏輯連線。

`Db::purge` 保留進行中的交易和讀寫路由狀態。舊控制代碼繼續使用原連線池，後續解析的控制代碼使用新池。如需立即停用原池，請先呼叫 `Db::disconnect` 再呼叫 `Db::purge`。

進行中的交易繼續使用原工作階段直到結束。已取得工作階段的操作可以完成，新操作使用替換後的連線池。

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

async fn refresh_database() -> DatabaseResult<()> {
    Db::disconnect(None)?;
    let connection = Db::reconnect(None).await?;
    assert_eq!(connection.scalar("SELECT 1", &[]).await?, 1.into());
    Db::purge(None)?;
    Ok(())
}
```

#### 復原中斷的資料庫連線 {#recovering-lost-connections}

在交易外執行陳述式時，驅動程式回報連線中斷後會更新連線池並重試一次。重試成功只派送一次 `QueryExecuted`。最外層 `BEGIN` 期間中斷連線也可重試一次。

作用中交易的斷線錯誤交給呼叫端。集區游標可在傳回第一列前重試。如果伺服器在回應遺失前已完成寫入，重試可能再次執行該寫入。

### 預演查詢 {#previewing-queries}

用 `Db::pretend` 或指定連線的 `pretend` 收集 SQL。預演只記錄 SQL，讀取操作傳回空結果，寫入操作依方法傳回成功或零影響列。查詢前回呼和查詢事件仍會執行。傳回的項目包含轉換後的 SQL 和原始繫結值，預演記錄獨立於即時查詢記錄。

```rust
use openrust::{
    database::{DatabaseResult, QueryLogEntry},
    support::facades::Db,
};

async fn preview_settings_update() -> DatabaseResult<Vec<QueryLogEntry>> {
    Db::pretend(|connection| {
        Box::pin(async move {
            connection
                .update("UPDATE settings SET enabled = ? WHERE id = ?", &[1.into(), 42.into()])
                .await?;
            Ok(())
        })
    })
    .await
}
```

預演作用於目前非同步範圍中的指定連線。獨立啟動的工作會進入自己的範圍。用 `pretending()` 檢查目前是否在預演，用 `without_pretending` 在預演中明確執行實際操作。交易的開始、提交及回復需要實際執行範圍。

### 查詢執行前回呼 {#before-executing}

用 `Db::before_executing` 或 `DatabaseManager::before_executing` 向所有連線註冊，也可以在指定連線上呼叫 `before_executing`。回呼收到執行時間為零的 `&QueryInfo`。先執行管理器回呼，再依註冊順序執行連線回呼。回呼傳回錯誤會中止本次查詢及後續回呼。游標第一次輪詢時執行回呼。驅動程式重播同一次查詢時會略過回呼。

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

async fn read_value() -> DatabaseResult<Option<i64>> {
    Db::before_executing(|query| {
        if query.sql == "SELECT ? AS n" {
            assert!(query.read);
            assert_eq!(query.bindings.len(), 1);
        }
        Ok(())
    })?;

    Db::default_connection()?.query("SELECT ? AS n").bind(42_i64).scalar().await
}
```

需要在非同步回呼中存取 SQL、繫結、連線和進行中的交易控制代碼時，使用 `before_executing_with_transaction`。透過門面呼叫時會註冊到預設連線。

### 連線建立事件 {#connection-established}

透過 `ConnectionEstablished` 初始化應用程式連線。連線解析傳回延遲開啟的控制代碼，第一次非同步操作會在使用連線池前等待事件完成。也可透過 `establish().await` 明確觸發。每個具名連線在每次建立連線池時派發一次。監聽器可直接在事件提供的連線上等待 SQL 執行。 派送傳回監聽器錯誤時，由發起操作接收該錯誤。如果派送在監聽器執行期間被取消，下一次操作會重試派送。

```rust
use std::{error::Error, sync::Arc};
use openrust::{
    contracts::events::Event as EventPayload,
    database::events::ConnectionEstablished,
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::{Db, Event},
};

fn connected<'a>(
    payload: &'a dyn EventPayload,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        let event = payload.downcast_ref::<ConnectionEstablished>()
            .ok_or(EventError::InvalidPayload)?;
        println!("Established {}", event.connection.get_name());
        Ok(None)
    })
}

async fn subscribe() -> Result<(), Box<dyn Error + Send + Sync>> {
    Event::listen(ConnectionEstablished::NAME, Arc::new(connected), Delivery::Sync)?;
    Db::connection(None)?.establish().await?;
    Ok(())
}
```

### 監聽查詢事件 {#listening-for-query-events}

`db::listen` 和 `DatabaseManager::listen` 為管理器下的所有連線註冊同步 `QueryInfo` 回呼。`connection.listen` 只對該連線及其複本生效。管理器回呼先執行。游標只在首次成功回應時通知一次。原先接收 `QueryExecuted` 事件的 `connection.listen(listener)?` 改用 `connection.listen_event(listener)?`，`Db::listen` 不變。

同步監聽器也會收到執行成功的交易控制陳述式，包括建立、釋放和復原儲存點。這些通知沒有繫結參數。需要目前的交易層級時，請訂閱交易生命週期事件。

透過 `Db`、連線或交易呼叫 `scalar`、`insert`、`update` 或 `delete` 時，`QueryInfo` 和驅動程式執行錯誤的查詢詳細資料都會記錄應用程式的呼叫位置。`Db` 在執行操作時解析連線，在進入作用域前建立的 Future 也會使用該作用域的預設連線。

游標在首次回應前失敗時，不會傳送成功通知。後續擷取資料列失敗時，監聽器已執行過一次，不會重複通知。即使 PostgreSQL 分批擷取資料列，也可透過 `error.query_error()` 查看原始查詢及呼叫位置。

交易和儲存點控制語句執行成功後，框架會在釋放工作階段鎖後通知監聽器。巢狀回復及其儲存點釋放合併為一次通知。捨棄交易觸發的自動清理不會傳送通知。

管理器和連線的 `before_starting_transaction` 回呼接收連線名稱和目前層級（最外層交易開始前為零）。回傳錯誤可阻止開啟交易或儲存點。連線的非同步掛鉤改用 `before_starting_transaction_with_context`，`Db` 門面保留非同步介面。

使用 `Db::listen` 監聽應用程式連線的成功查詢。`QueryExecuted` 包含原始 SQL、繫結參數、讀寫角色、連線和 `Duration` 耗時。游標在首次成功回應時派送一次，包括空結果。計時截至該回應。等候連線集區連線的監聽器可在游標釋放連線後繼續執行，包括呼叫端提前捨棄游標時。

### 監控累計查詢耗時 {#monitoring-cumulative-query-time}

使用 `Db::when_querying_for_longer_than` 監控預設連線，也可在具名連線上註冊。累計耗時超過門檻後，每個處理器執行一次。`reset_total_query_duration` 清除耗時。`allow_query_duration_handlers_to_run_again` 允許處理器再次執行。

```rust
use std::{sync::Arc, time::Duration};
use openrust::{
    contracts::events::Event as EventPayload,
    database::{DatabaseResult, events::QueryExecuted},
    events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::Db,
};

fn report_query<'a>(
    payload: &'a dyn EventPayload,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        let query = payload.downcast_ref::<QueryExecuted>()
            .ok_or(EventError::InvalidPayload)?;
        println!("Query on {} took {:?}", query.connection.get_name(), query.time);
        Ok(None)
    })
}

fn subscribe() -> DatabaseResult<()> {
    Db::listen(Arc::new(report_query))
}

fn monitor_cumulative_time() -> DatabaseResult<()> {
    Db::when_querying_for_longer_than(Duration::from_millis(500), Arc::new(report_query))
}
```

### 檢視查詢日誌 {#inspecting-query-logs}

`QueryExecuted::to_raw_sql()` 將原始陳述式及繫結值呈現為診斷 SQL。呈現時保留引號文字、識別字及註解裡的預留位置。資料庫仍使用預備陳述式與獨立繫結執行查詢。

查詢日誌預設關閉。可在連線上開啟，也可透過 `Db` 為預設連線開啟。`get_query_log` 傳回 SQL 及繫結值，`get_raw_query_log` 傳回嵌入值的 SQL。`disable_query_log` 停止記錄，`flush_query_log` 清除已記錄的項目。

```rust
use openrust::{database::{DatabaseResult, RawQueryLogEntry}, support::facades::Db};

async fn inspect_value() -> DatabaseResult<Vec<RawQueryLogEntry>> {
    Db::enable_query_log()?;
    let result = Db::select("SELECT ? AS inspected", &[42.into()]).await;
    Db::disable_query_log()?;
    result?;
    let log = Db::get_raw_query_log()?;
    Db::flush_query_log()?;
    Ok(log)
}
```

## 資料庫交易

單次交易使用 `connection.transaction(async |tx| { ... })`，最多嘗試三次使用 `connection.transaction_with_attempts(3, async |tx| { ... })`。同一連線上的查詢和模型共用交易。不可重複的副作用應放在重試回呼之外。原有裝箱回呼改用 `connection.transaction_boxed(callback, attempts)`。`Db::transaction` 門面仍接收兩個參數。

MariaDB 啟用 InnoDB 快照隔離時，`first_or_create` 或 `update_or_create` 的鎖定讀取遇到快照之後提交的紀錄，可能傳回錯誤 `1020`。MariaDB 會復原整筆交易。仍有嘗試次數時，資料庫驅動程式會開啟新的外層交易並重跑回呼。只設定一次嘗試時會傳回原始資料庫錯誤。

```rust
use openrust::database::{Connection, DatabaseResult, Value};

pub async fn add_note(connection: &Connection) -> DatabaseResult<Value> {
    connection
        .transaction_with_attempts(3, async |transaction| {
            transaction
                .insert("INSERT INTO notes (body) VALUES (?)", &["hello".into()])
                .await?;
            connection
                .scalar(
                    "SELECT COUNT(*) FROM notes WHERE body = ?",
                    &["hello".into()],
                )
                .await
        })
        .await
}
```

手動控制時呼叫 `begin_transaction().await?`，然後在傳回的控制代碼上呼叫 `commit` 或 `roll_back(None)`。在控制代碼上再次呼叫 `begin_transaction` 會建立儲存點。`roll_back(Some(level))` 復原到指定層級，層級零復原整個交易。捨棄活動的控制代碼會復原尚未提交的操作。MySQL 的 DDL 等陳述式可能隱含提交，請放在要求不可分割性的交易之外。

用 `transaction.scope(...)` 讓一般查詢加入手動交易。在同一連線內巢狀呼叫 `Db::transaction` 會建立儲存點。巢狀交易失敗會復原自己的寫入，外層可繼續。使用交易的工作須在開啟交易的工作中等待，儲存點分支須依序執行。需要獨立工作階段時，透過 `connection.outside_transaction()` 使用連線集區。

### 交易內的串流讀取 {#transaction-cursors}

PostgreSQL 對可以宣告游標的查詢使用伺服器端游標，每批讀取 1000 列。兩次取資料之間可在同一連線上執行其他查詢。游標使用宣告時的快照，批次間寫入的資料不會出現在該游標的結果中。首批結果傳回時，查詢日誌記錄一次原始 SQL。

下例在同一個 PostgreSQL 交易中將符合條件的 ID 從 `cursor_sources` 寫入 `cursor_copies`。

```rust
use futures_util::TryStreamExt as _;
use openrust::database::{Connection, DatabaseError, DatabaseResult};

pub async fn copy_rows(connection: &Connection, minimum: i64) -> DatabaseResult<()> {
    connection
        .transaction(async |_| {
            let query = connection
                .table("cursor_sources")
                .r#where("id", ">", minimum)
                .order_by_column("id", "asc");
            let mut rows = query.cursor_rows();
            while let Some(row) = rows.try_next().await? {
                let id = row.get("id").ok_or(DatabaseError::InvalidScalar)?;
                connection
                    .statement(
                        "INSERT INTO cursor_copies VALUES ($1)",
                        std::slice::from_ref(id),
                    )
                    .await?;
            }
            Ok(())
        })
        .await
}
```

SQLite、MySQL 以及 PostgreSQL 中無法宣告游標的陳述式（例如修改資料的 CTE）會在串流讀取期間占用連線。讀完或捨棄游標後再執行其他查詢。MySQL 或 MariaDB 原生游標在傳回一列後被捨棄時，下一個命令會在原交易連線上清理剩餘結果。讀取期間發生斷線會中斷交易。提前捨棄的 PostgreSQL 伺服器端游標會在下次宣告時清理。儲存點結束後，在該儲存點中開啟的游標無法繼續取資料。

在資料庫回應前取消取資料會中斷交易。

### SQL 範本 {#sql-templates}

受管理查詢的 `bind` 在查詢診斷中記錄參數的 Rust 型別。`bind_visible` 還會記錄原始參數的 `Debug` 文字。敏感值使用 `bind`。

監聽器透過 `QueryExecuted::query_info()` 取得受管理查詢及連線、交易和 Schema 工作階段中一般 SQL 的執行資訊，包括連線名稱、驅動程式、含預留位置的 SQL、參數診斷和呼叫位置。一般位置參數和具名參數的值在 `QueryInfo` 中隱藏。受管理查詢的驅動程式執行失敗時，`DatabaseError::query_error()` 傳回的 `query` 欄位提供相同資訊。錯誤文字會顯示連線名稱、驅動程式和 SQL。可以透過 `source()` 讀取原始驅動程式錯誤。

`QueryInfo.driver` 現為 `db::Driver`。可分別比對 `db::Driver::MariaDb` 和 `db::Driver::MySql`，或用 `info.driver.as_str()` 取得設定名稱。繫結診斷型別為 `db::Binding`。一般連線及交易陳述式在驅動程式執行失敗時也會附帶查詢資訊，包括 SQL Server。請使用預留位置，直接寫入 SQL 的常值仍然可見。

`QueryInfo::read` 表示使用讀取方法，包括明確使用寫入連線的讀取。`joined_transaction` 標記透過連線加入既有交易的查詢，直接在交易上建立的查詢值為 `false`。`elapsed` 統計驅動程式執行時間，排除等候連線集區及應用程式處理資料指標結果的時間。

受管理查詢的 `DatabaseError::query_location()` 指向查詢建立處，也涵蓋查詢前回呼拒絕、取得連線失敗和框架驗證錯誤。可對 `DatabaseError::original()` 比對原始資料庫錯誤。轉換為 `openrust::Error` 時，應用程式診斷會使用查詢位置。

SQLite 和 PostgreSQL 上的 `Query::insert_returning_id` 從單欄整數 `RETURNING` 讀取 ID。陳述式沒有傳回資料列時得到 `None`。MySQL 和 MariaDB 省略 `RETURNING`，由驅動程式讀取產生的自動遞增 ID。

受管理的查詢可繫結 `u8`、`u16`、`u32`、`u64` 和 `usize` 無號參數。PostgreSQL 以 `bigint` 繫結這些型別與其型別化 `NULL`。PostgreSQL 和 SQLite 在執行查詢前拒絕超過 `i64::MAX` 的值。MySQL 和 MariaDB 接受完整的 `u64` 範圍。

受管理的 `Connection::query`、`Transaction::query` 和 `query!` 可繫結 `openrust::time::civil::{Date, Time, DateTime}`、`Timestamp` 和 `ZonedDateTime`。`ZonedDateTime` 依其 UTC 時刻繫結。可選值為空時繫結對應參數型別的 SQL `NULL`，連線精度適用於小數秒。

`Connection::query`、`Transaction::query` 以及在受管理的連線或交易上呼叫的 `database::query!` 傳回 `Query`。`statement`、`insert` 和 `unprepared` 傳回 `QueryResult`。用 `rows_affected()` 讀取影響列數，用 `last_insert_id()` 讀取驅動程式回傳的 ID。PostgreSQL 用 `RETURNING` 讀取插入的 ID。`select_result_sets()` 為每組結果傳回一個 `ResultSet`，包括空結果集。用 `each_as` 串流讀取實作 `FromRow` 的紀錄。

`database::query!` 接收 SQL 字串常值。巨集依選定的驅動程式，將 `{id}`、`{user.profile.email}` 等擷取值繫結為參數。只傳入 SQL 常值時，建立查詢會保留應用程式當時的預設連線。需要明確選擇連線時，將連線作為第一個參數傳入。

```rust
use openrust::database::{self, DatabaseResult};

pub async fn load_note(id: i64) -> DatabaseResult<Option<String>> {
    database::query!("SELECT note FROM template_records WHERE id = {id}")
        .scalar::<String>()
        .await
}
```

在 `IN` 中以 `{...ids}` 展開清單，在 `INSERT` 中以 `{...records(id, profile.note)}` 展開多筆資料列。清單或資料列集合至少要有一個元素。常值大括號以 <code v-pre>{{</code> 和 <code v-pre>}}</code> 表示，SQL 引號和註解內的常值大括號也使用相同寫法。查詢結果使用框架 `Row`。

對執行時期選定驅動程式的查詢，在具名欄位結構體上衍生 `database::FromRow`，再透過 `select_as` 或 `select_one_as` 讀取。欄位與資料庫欄位名稱不同時，以 `#[db(rename = "column")]` 指定資料庫欄位名稱，以 `#[db(json)]` 將 JSON 欄位解碼為目標型別。

SQL 範本可以繫結 `Uuid`、`Ulid`、`IpAddr`、`Ipv4Addr` 和 `Ipv6Addr`，也可以透過 `scalar` 或 `FromRow` 讀取這些型別。`Uuid` 在 PostgreSQL 使用 `uuid` 欄位，在 MySQL 和 SQLite 使用文字欄位。ULID 和 IP 位址在三種驅動程式上皆使用文字欄位。可空的識別碼和位址以 `Option<T>` 表示。

```rust
use openrust::database::{Connection, DatabaseResult, query};
use ulid::Ulid;
use uuid::Uuid;

pub async fn load_contact_id(
    connection: &Connection,
    reference: Ulid,
) -> DatabaseResult<Option<Uuid>> {
    query!(
        connection,
        "SELECT id FROM neutral_contacts WHERE reference = {reference}"
    )
    .scalar::<Uuid>()
    .await
}
```

應用程式型別可衍生 `database::Json`，接著在 `query!` 中繫結為 JSON，或透過 `scalar` 和 `FromRow` 解碼。繫結使用 Serde 的 `Serialize`，讀取使用 `Deserialize`。支援的向量、切片和陣列可直接繫結為 JSON 集合。讀取集合時使用 `database::Json<T>` 或帶有 `#[db(json)]` 的欄位。`Vec<u8>` 繫結為二進位資料。`Option::None` 繫結為 SQL `NULL`，`serde_json::Value::Null` 繫結為 JSON `null`。

```rust
use openrust::database::{self, Connection, DatabaseResult, query};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, database::Json)]
pub struct Preferences {
    #[serde(alias = "language")]
    pub locale: String,
}

pub async fn load_preferences(
    connection: &Connection,
    id: i64,
) -> DatabaseResult<Option<Preferences>> {
    query!(
        connection,
        "SELECT preferences FROM neutral_profiles WHERE id = {id}"
    )
    .scalar::<Preferences>()
    .await
}
```

#### 列舉與新型別參數 {#scalar-derive-parameters}

無欄位 `Enum` 將 Serde 序列化名稱繫結為文字，讀取文字欄位時也接受宣告的別名。PostgreSQL 的託管 SQL 查詢也支援原生列舉。插入或比較原生列舉欄位時，繫結衍生後的 Rust 列舉。讀取時可用 `String` 取得標籤，也可解碼為 Rust 列舉。未知標籤會導致 Rust 列舉解碼失敗。

單欄位 `Newtype` 依其內部型別繫結與解碼，包括可為空的參數。下例使用 `BIGINT` 識別碼與可為空的 `TEXT` 狀態欄位。資料列不存在或欄位為 SQL `NULL` 時，函式回傳 `None`。

```rust
use openrust::{Enum, Newtype, database::{Connection, DatabaseResult, query}};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, PartialEq, Serialize, Enum)]
#[serde(rename_all = "snake_case")]
enum ContactStatus {
    PendingReview,
    #[serde(rename = "enabled", alias = "old-active")]
    Active,
}

#[derive(Debug, PartialEq, Newtype)]
struct ContactId(i64);

async fn contact_status(
    connection: &Connection,
    id: &ContactId,
) -> DatabaseResult<Option<ContactStatus>> {
    let result = query!(
        connection,
        "SELECT status FROM neutral_scalar_bindings WHERE id = {id}"
    )
    .scalar::<Option<ContactStatus>>()
    .await?;
    Ok(result.flatten())
}
```

#### 使用 SQL 讀取模型 {#sql-model-rows}

以 `#[model]` 宣告的模型會自動實作 `FromRow`。查詢應包含每個已宣告的欄位，設定了 `#[column]` 時使用該欄位名稱。可空欄位宣告為 `Option<T>`。透過 SQL 讀取的模型關聯處於未載入狀態。

```rust
use openrust::{database::{Connection, DatabaseResult, query}, model::model};

#[model(table = "template_model_notes")]
pub struct TemplateNote {
    pub id: i64,
    #[column("note")]
    pub text: Option<String>,
}

pub async fn load_model_note(
    connection: &Connection,
    id: i64,
) -> DatabaseResult<Option<TemplateNote>> {
    query!(connection, "SELECT id, note FROM template_model_notes WHERE id = {id}")
        .select_one_as::<TemplateNote>()
        .await
}
```

模型會保留實際讀取它的連線。修改欄位後呼叫 `Model::save()` 會寫入該連線。透過 `cursor_as`、交易或支援該語法的驅動程式傳回的型別化 `RETURNING` 結果讀取模型時，也會保留連線。

### 型別化 SQL 查詢 {#typed-sql-queries}

`Connection::query`、`Transaction::query` 和 `query!` 均回傳 `Query`。參數使用 `QueryParameter`，純量結果使用 `QueryDecode`。`bind` 只記錄 Rust 型別，僅對可寫入日誌的值使用 `bind_visible`。

。

`Query` 的 `cursor`、`each` 和所有 `RETURNING` 方法均使用框架 `Row`。請在 SQL 中明確轉換 PostgreSQL 專有型別：範圍使用 `bounds::text AS bounds`，含空值的整數陣列使用 `to_jsonb(numbers) AS numbers`，分別透過 `row.try_get::<String>("bounds")?` 和 `row.try_get::<serde_json::Value>("numbers")?` 讀取。

在 `Connection::query` 或 `Transaction::query` 中使用 `PgTextArray(&tags)` 繫結 PostgreSQL `text[]`。普通字串清單仍繫結為 JSON。`None::<PgTextArray>` 表示帶型別的 SQL `NULL`，與空陣列不同。SQLite 和 MySQL 不接受 `PgTextArray`。

```rust
use openrust::database::{Connection, DatabaseResult, PgTextArray};

pub async fn read_tags(db: &Connection) -> DatabaseResult<Option<Vec<String>>> {
    db.query("SELECT $1::text[]")
        .bind(PgTextArray(&["read", "write"]))
        .scalar::<Vec<String>>()
        .await
}
```

依驅動程式的語法使用預留位置。PostgreSQL 使用 `$1`，SQLite 和 MySQL 使用 `?`。讀取遵循連線的讀寫設定，需要從寫入端讀取時請呼叫 `use_write_connection`。`cursor` 和 `each` 按需讀取。PostgreSQL 伺服器端游標可在批次間釋放交易連線，其他驅動程式的串流持有連線，直到讀取完成或捨棄串流。

型別化游標在第一個驅動程式回應時記錄查詢，空結果也會記錄。即使提早捨棄游標，等待串流歸還集區連線的監聽器也會在連線歸還後繼續執行。

### 託管工作階段 {#native-sqlx-access}

透過框架 `QueryParameter` 繫結參數。PostgreSQL 整數範圍可用 `int4range($1, $2)` 和兩個 `i32` 參數建構。

使用 `transaction.query(sql)` 存取目前的工作階段。在交易外查詢時使用 `connection.clone().outside_transaction().query(sql)`。



下例使用 PostgreSQL，假設 `native_access_probe` 資料表包含 `tags text[]` 欄位。

```rust
pub async fn write_native_tags(tags: Vec<String>) -> openrust::Result<()> {
    use openrust::database::{Db, PgTextArray};

    let mut transaction = Db::default_connection()?.begin_transaction().await?;
    transaction.query("INSERT INTO native_access_probe (tags) VALUES ($1)")
        .bind(PgTextArray(&tags))
        .insert()
        .await?;
    transaction.commit().await?;
    Ok(())
}
```



### 共用連線介面 {#connection-interface}

同一段 SQL 或建構器程式碼需要同時支援集區 `Connection` 和綁定實體工作階段的 `Transaction` 時，可使用 `&mut dyn ConnectionInterface`。明確傳入具名或定位 `Bindings`。`select`、`select_one`、`scalar` 和 `cursor` 的讀取角色參數傳入 `false` 時，集區連線會走寫入端。交易中的查詢一律使用交易自己的工作階段。交易的開始、提交及回滾由具體的連線和交易控制代碼管理。

```rust
use openrust::database::{Bindings, ConnectionInterface, DatabaseResult, Value};

pub async fn answer(connection: &mut dyn ConnectionInterface) -> DatabaseResult<Value> {
    connection
        .scalar("SELECT :answer AS answer", Bindings::Named(&[("answer", 42.into())]), false)
        .await
}
```

### SQL Server 自動回滾 {#sql-server-automatic-rollback}

SQL Server 在陳述式失敗時可能自動回滾整筆交易。交易回呼傳回該錯誤時，資料庫驅動程式會先檢查伺服器端交易狀態。伺服器已回滾時，回呼會傳回原始陳述式錯誤並關閉交易控制代碼。若剩餘交易無法回滾至儲存點，資料庫驅動程式會回滾整筆交易。確認回滾後，執行對應的 `after_roll_back()` 回呼。

### 交易事件 {#transaction-events}

透過應用程式事件分派器訂閱。`TransactionBeginning` 在交易或儲存點建立後觸發。`TransactionCommitting` 在最外層提交前觸發。`TransactionCommitted` 在交易層級下降並執行該層應執行的提交回呼後觸發。`TransactionRolledBack` 在明確復原或交易回呼失敗引發的復原完成後觸發一次。

仍有作用中層級時，監聽器可透過事件上下文使用目前的交易。最外層提交或復原後，事件包含連線及層級 0。最外層提交後監聽失敗時傳回 `DatabaseError::AfterCommit`，已提交的資料保留。

```rust
use std::sync::Arc;
use openrust::{
    contracts::events::{Event as EventPayload, Listener},
    database::events::TransactionCommitted,
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::Event,
};

struct ReportCommit;

impl Listener for ReportCommit {
    fn handle<'a>(
        &'a self,
        payload: &'a dyn EventPayload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = payload.downcast_ref::<TransactionCommitted>()
                .ok_or(EventError::InvalidPayload)?;
            if event.level == 0 {
                println!("Committed on {}", event.connection.get_name());
            }
            Ok(None)
        })
    }
}

fn register() -> EventResult<()> {
    Event::listen(TransactionCommitted::NAME, Arc::new(ReportCommit), Delivery::Sync)
}
```

`db::default_connection()` 和 `db::connection("reporting")` 從目前的應用程式取得連線。呼叫連線或交易的 `driver()` 可以區分 SQL 方言，包括 `Driver::MySql` 和 `Driver::MariaDb`。

`db::manager().connection_names()` 依名稱排序列出已註冊的連線，包括尚未使用的連線。`db::manager().connect(config)?` 根據 `ConnectionConfig` 建立獨立連線，不註冊名稱，也不改變預設連線。

`manager.default_connection_name()` 傳回目前 `using_connection` 作用域的預設連線名稱。`manager.connection("reporting")?.name()` 傳回解析後的連線名稱。管理器的 `connection`、`disconnect` 和 `purge` 接受 `&str` 或 `Option<&str>`。持有 `String` 時請傳入 `name.as_str()`，不要傳入 `Some(&name)`。

用 `manager.add_connection("reporting", config)?` 在執行期間註冊或替換連線。舊控制代碼保留原本的連線池，新控制代碼沿用同一註冊項目的交易身分。即使替換項目使用不同驅動程式，在進行中的交易內建立的查詢仍採用原有的方言、資料表前綴與參數設定。`manager.remove_connection("reporting")` 移除名稱，之後重新註冊會取得獨立的交易身分。變更只對目前的管理器生效。

`manager.configuration("reporting")?` 傳回已註冊的 `ConnectionConfig` 副本，不建立連線池。修改副本不會改變原有註冊項目，須呼叫 `add_connection` 才能替換。能讀取設定不代表資料庫 URL 有效。

`connection.close().await` 停止所有複本借出新連線，並等待已借出的連線歸還。請先歸還自己持有的連線。`connection.disconnect()` 允許下次查詢重建連線池，但不能撤銷管理器關閉。`configuration()` 回傳建立時的設定快照，可能含憑證。`driver_name()` 回傳底層驅動程式名稱（MariaDB 使用 MySQL），`server_version().await?` 每次都查詢寫入資料庫。

優先使用繫結參數。對於欄位預設值等不接受預留位置的地方，`connection.escape(value)?` 將 `db::Literal` 轉為目前方言的 `SqlStr`，無須開啟連線。可傳入字串、位元組切片、數字、布林值和 `Option`。含 NUL 的文字和非有限浮點數會被拒絕。請勿用它處理資料表或欄位名稱。

呼叫 `let closing = manager.shutdown();` 後，管理器立即停止借出新連線。先結束進行中的交易並歸還借出的連線，再執行 `closing.await`。捨棄等待工作不會重新開啟連線池，可再次呼叫 `manager.shutdown().await` 繼續等待。需要稍後重新連線時請使用 `disconnect`。

`Application::start` 等所有伴隨服務停止後才關閉資料庫。Artisan 的 `run_terminal` 在命令終止後關閉資料庫。兩者都只使用 `server.shutdown_timeout` 的剩餘時間，略過從未建立的管理器。自行託管 `into_router()` 時，請在請求和背景工作結束後自行關閉管理器。

`db::transaction(async |tx| { ... })` 在成功時提交，失敗時回滾。使用 `db::after_commit` 註冊提交後的操作。遇到可重試的並行錯誤時，`db::transaction_with_attempts(3, async |tx| { ... })` 最多執行三次，包含首次執行。巢狀交易只執行一次。

`db::transaction` 和 `db::transaction_with_attempts` 的回呼與傳回值使用 `openrust::Result<T>`。可以直接用 `job.dispatch().await?` 傳遞錯誤。回呼失敗時交易回滾，並傳回原始錯誤。若提交後派送失敗，資料庫變更已經生效。請先核對投遞結果，再視需要單獨重試任務。

交易開始階段失敗也計入嘗試次數。只有目前資料庫驅動程式識別的並行錯誤才可重試。提交後的回呼失敗不會重播已提交的交易。

使用 `openrust::db::begin().await?` 在預設連線上開啟交易，或使用 `connection.begin().await?` 指定連線。根交易的 `level()` 為 1。`let mut nested = tx.begin().await?;` 借用父交易並建立儲存點。`nested.commit().await?` 僅釋放儲存點，不提交父交易。`nested.rollback().await?` 復原這一層的修改。直接捨棄未提交的控制代碼時，框架會在下一次操作前回滾儲存點。

### 交易回呼 {#transaction-callbacks}

`Db::before_starting_transaction` 在預設連線註冊掛鉤，在最外層交易或儲存點開始前執行。掛鉤收到連線，巢狀開始時還可借用作用中的交易。掛鉤傳回錯誤會中止本次開始操作。

`Db::after_commit(|| async { … }).await?` 在目前交易中註冊回呼。最外層交易提交成功、工作階段釋放後執行。沒有活動交易時立即執行。儲存點復原時捨棄在該儲存點註冊的回呼。提交後回呼失敗會傳回 `DatabaseError::AfterCommit`，此時資料已儲存。

使用 `tx.scope(async |tx| { ... }).await?` 讓一般查詢加入手動交易。使用 `tx.after_commit(|| async { Ok(()) }).await?` 登記提交後的工作。已關閉或中斷的交易會拒絕登記。既有裝箱回呼可改用 `scope_boxed` 和同步登記入口 `after_commit_boxed`。

呼叫 `tx.observe()`，或在交易作用域內呼叫 `openrust::db::observe_transaction()`，即可觀察本次交易嘗試，觀察器不佔用連線。作用域外後者傳回 `None`。結果未定時 `observer.outcome()` 傳回 `None`。請在交易外等待 `observer.wait()`，結果為 `TransactionOutcome::Committed`、`RolledBack` 或資料庫未能確認結果時的 `Unknown`。釋放儲存點後仍須等待外層交易結束。提交後回呼失敗時，結果仍為 `Committed`。

`Transaction::after_roll_back` 為目前層級註冊回呼。`Transaction::after_commit_at_level` 可在仍開啟的父層級登記提交回呼。交易已關閉或中斷時，兩個入口都會回傳錯誤。儲存點提交後，復原回呼保留在父交易，直到最外層交易結束。確認復原後執行已撤銷層級的回呼。最外層復原回呼在工作階段歸還後執行。

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

async fn run_with_callbacks() -> DatabaseResult<()> {
    Db::before_starting_transaction(|connection, active| {
        Box::pin(async move {
            match active {
                Some(transaction) => transaction.scalar("SELECT 1", &[]).await?,
                None => connection.scalar("SELECT 1", &[]).await?,
            };
            Ok(())
        })
    })?;

    let mut transaction = Db::begin_transaction().await?;
    transaction.after_roll_back(|| Box::pin(async {
        println!("Transaction rolled back");
        Ok(())
    }))?;
    transaction.roll_back(None).await
}
```
