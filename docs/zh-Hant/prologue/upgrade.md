# 升級指南

## 升級至指定原始碼版本 {#source-upgrade}

記錄應用程式目前的原始碼提交並選定要升級至的 OpenRust 原始碼提交，在獨立簽出目錄準備目標原始碼。應用程式使用 `vendor/openrust-framework/` 中的框架，同一份簽出附帶升級指南與 `CHANGELOG.md`。核對起始提交至目標提交之間的變更及中間遷移，遷移時保留應用程式啟用的功能與設定。

在 PATH 中設定 Node.js 與 Cargo，從目標簽出的應用程式根目錄執行以下命令，找出其文件目錄。

```sh
node .agents/skills/upgrading-openrust/scripts/docs-path.mjs
```

開啟傳回目錄下的 `zh-Hant/prologue/upgrade.md`。英文與簡體中文分別位於 `en` 和 `zh-Hans`。使用程式碼代理時，可要求它依 `upgrading-openrust` 技能將應用程式升級至指定提交。對於較早的簽出，從目標簽出將該技能的整個目錄複製至 `.agents/skills/`，並在應用程式的 `AGENTS.md` 登記。

完成遷移後，依預定功能組合檢查格式、Clippy 和測試。執行 `./artisan route:list`，Windows 使用 `artisan.bat route:list`，核對路由後透過 HTTP 驗證。

## 原生 Rust API 命名

應用程式與擴充套件的 Rust 呼叫統一使用 `with_routing`、`handle_command`、`get_facade_root`、`Db`、`Url` 等原生命名。目前預發布原始碼只維護一套名稱，不長期保留 camelCase 別名。同步重建產生的 Rust 程式碼和自訂 trait 實作。JSON 鍵、佇列載荷、事件字串、CLI 名稱、資料庫內容與既有範本運算式保留契約，不對既有資料做文字取代。見 [API 命名與檢查](../reference/api.md)。

## 從 v0.x 原始碼遷移

將[預設交易](../database/getting-started.md)回呼及傳回值的明確型別標註從 `DatabaseResult<T>` 改為 `openrust::Result<T>`。明確傳回資料庫錯誤時使用 `Err(error.into())`，透過 `error.downcast_ref::<DatabaseError>()` 檢查具體錯誤。`Connection::transaction` 仍傳回 `DatabaseResult<T>`。

在應用程式作用域內，使用 `queue::manager()` 直接取得 `Inject<QueueManager>`，移除呼叫後的 `?`。需要 `Arc` 或處理解析錯誤時，使用 `queue::QueueFacade::manager()?`。`default_connection()` 現在回傳 `&str`，若要在管理器釋放後保留名稱，可呼叫 `.to_owned()`。自訂[佇列](../digging-deeper/queues.md)驅動程式建立 `QueueMetrics` 時須填寫 `approximate`，精確計數可使用 `..Default::default()`。

原先向 `queue::validate` 傳入設定儲存庫的程式碼，請改傳 `openrust::config::queue::Queue` 的參考。依賴自動啟動檢查的應用程式無須明確呼叫。請核對 `booted` 中的修改，確保預設連線存在、驅動程式已註冊且資料表名稱有效。

將 Artisan 測試結果的明確型別標註從 `TestCommand` 改為 `TestCommandResult`。`TestCommand` 現在用於在執行前設定測試命令、應答和訊號。 [主控台測試](../testing/console-tests.md)

在 `assert_json_matches` 的具名回呼中匯入 `openrust::testing::AssertableJson`，移除型別的生命週期參數。為 `assert_json_with` 的可變回呼標註型別，或用 `from_value`、`from_response` 建立測試資料時，匯入 `openrust::testing::PhpAssertableJson`。 [JSON 斷言](../testing/http-tests.md#native-json-matches)

在整合測試中匯入 `MakesHttpRequests` 或測試 Prelude，在 `Application` 上呼叫 `app.get(path).await`。依服務鍵解析時，將 `app.get::<T>(key).await` 改為 `app.make_named::<T>(key).await`。 [HTTP 測試](../testing/http-tests.md)

原先透過 `view_data(Some(key))` 或 `view_data(None)` 讀取的原生檢視資料，改用 `response.view_snapshot(Some(key))` 或 `response.view_snapshot(None)`。用 `response.view_data(key)` 借用檢視自身繫結中的 JSON 值。 [HTTP 測試](../testing/http-tests.md#native-view-assertions)

原先傳入可選參數的 `assert_cookie(name, expected)` 和 `assert_download(expected)` 呼叫，分別改用 `assert_encrypted_cookie(name, expected)` 和 `assert_download_php(expected)`。原生 `assert_cookie` 和 `assert_download` 接收字串切片。 [HTTP 測試](../testing/http-tests.md)

原先透過 `assert_redirect_to_route(name, parameters)` 依路由名稱斷言重新導向的呼叫，改用 `assert_redirect_to_named_route(name, parameters)`。`assert_redirect_to_route` 接收已登記的處理器。 [HTTP 測試](../testing/http-tests.md#native-handler-redirect-assertions)

將比對 `app.encrypter()` 錯誤的 Rust 程式碼遷移至 `openrust::encryption::KeyError`。`APP_KEY` 與 `APP_PREVIOUS_KEYS` 中以 `base64:` 開頭的金鑰須使用標準 Base64，並在需要時保留填補字元。修正編碼時應保留既有資料使用的解碼後金鑰位元組。 [應用程式加密](../security/encryption.md#application-encrypter)

應用程式 Builder 的 `with_schedule` 現在接收排程物件與最終設定。既有接收單一參數且傳回 `Result` 的回呼改用 `with_schedule_fallible`。 [任務排程](../digging-deeper/scheduling.md)

既有接收應用程式和 Artisan 輸出的 `schedule.call(|app, output| …)` 改用 `schedule.call_with_output(|app, output| …)`。使用型別化相依注入的非同步函式或閉包由 `schedule.call` 登記。 [任務排程](../digging-deeper/scheduling.md)

既有接收應用程式和主控台輸出的排程鉤子改用 `before_io`、`after_io`、`on_success_io` 和 `on_failure_io`。對應的型別化完成鉤子接收 `Event<TaskResult>`。 [任務鉤子](../digging-deeper/scheduling.md#task-hooks)

需要沿用程序內 Artisan 排程時，改用 `schedule.command_args(name, args)`。用 `schedule.command(line).args(args)` 排程命令，測試環境之外會啟動獨立程序。將 `schedule.exec(program, args)` 改為 `schedule.exec(program).args(args)`。

既有接收 `&Application` 的同步排程條件改用 `when_app` 和 `skip_app`。`when` 和 `skip` 現在接收非同步述詞。

手動建立的酬載從 `schedule.job(payload, queue, connection)` 遷移到 `schedule.job_payload(payload, queue, connection)`。型別化任務用 `schedule.job(job)`，需要覆寫路由時鏈式呼叫 `on_queue` 或 `on_connection`。

部署前，將 `APP_URL` 設定為公開 URL。預設主機原則接受該 URL 的主機及其子網域。應用程式服務於其他網域時，請設定 `trust_hosts`，並透過 HTTP 驗證反向代理及健康檢查使用的主機名稱。 [可信主機](../the-basics/requests.md#configuring-trusted-hosts)

應用程式骨架在 `app/models/user.rs` 中將 `User.id` 宣告為 `u64`。採用該模型時，參照其主鍵的 Rust 參數與欄位也使用 `u64`。自訂輸入提供的有號值應先透過 `u64::try_from` 轉換，再用作使用者 ID。

遷移比對 `http::RequestValue` 的程式碼時，為 `Request::all`、`Request::only` 或 `Request::field` 讀取的 JSON 數值欄位處理 `RequestValue::Number` 分支。使用 `as_number()` 讀取精確數字並進行整數或浮點轉換。 [請求輸入](../the-basics/requests.md#retrieving-all-input-data)

比對 `validation::InputValue` 的自訂驗證規則也需要處理其 `Number` 分支。規則需要讀取送出的數字位數時，使用 `as_exact_number()`。 [自訂驗證規則](../the-basics/validation.md)

對於 PostgreSQL 查詢結果，將讀取 UUID、數值或日期時間欄位的 `String` 欄位改為對應的 Rust 型別。呼叫端需要文字時，在 SQL 中用 `::text` 轉換結果欄位。 [資料庫查詢](../database/getting-started.md#sql-templates)

資料表查詢和模型查詢的 `to_sql()` 傳回 `Sql`。需要 SQL 文字時使用 `to_sql()?.text()`，需要持有所有權的字串時再呼叫 `.to_owned()`。將 `to_sql_with_bindings()` 改為 `to_sql()`，透過 `Sql::bindings()` 讀取繫結值。SQL 快照改用對應連線的預留位置。 [SQL 預覽](../database/queries.md#binding-categories)

PostgreSQL 預設使用原生驅動程式。集區連線預設使用無名陳述式。原生驅動程式處理 PostgreSQL 伺服器錯誤時，可從 `DatabaseError::Postgres` 讀取 SQLSTATE。 [PostgreSQL 連線](../database/getting-started.md#direct-connection-alias)

PostgreSQL 集區連線不再因明確設定 `native_driver=true` 而啟用具名陳述式。只有在連線集區支援具名陳述式時，才將 `statement_cache_capacity` 設為正數。

MySQL 和 MariaDB 使用 `mysql_async`，PostgreSQL 使用 `tokio-postgres`。請從連線設定、URL 和 `read`、`write`、`direct` 覆寫項目移除 `native_driver=false`。框架會在建立連線池前拒絕該選項。

框架執行時不再依賴 SQLx。透過 `Row` 讀取結果，使用 `DatabaseError::as_server_error()` 取得伺服器診斷。斷線偵測器不再辨識外部 SQLx 錯誤。

型別化查詢的 `update()` 或 `delete()` 影響零列時，不會讓後續讀取切換到寫入端，也不會清除先前寫入的黏著狀態。請直接使用框架的 `QueryResult`，不再轉換 SQLx 驅動程式結果。

匯出和還原 Schema 快照需要使用原生寫入連線。MySQL 和 MariaDB 跨連線子查詢的兩端都要使用原生驅動程式，且伺服器端點必須相符。

請從 PostgreSQL 連線設定和 URL 中移除 `emulate_prepares`。設為 `true` 會傳回設定錯誤。需要無名陳述式時，使用原生驅動程式並設定 `statement_cache_capacity=0`，參數仍單獨繫結。啟用 `pooled=true` 時須移除 `native_driver=false`，否則連線設定會遭拒。

請從應用程式環境中移除 `DB_MYSQL_NATIVE_DRIVER`。MySQL 和 MariaDB 預設使用原生驅動程式。

MySQL / MariaDB: Unix 通訊端連線必須使用原生驅動程式、UTF-8 路徑並明確設定 `ssl_mode=disabled`。需要 TLS 時請使用 TCP。

SQLite 僅使用 `rusqlite`。請移除 `DB_SQLITE_NATIVE_DRIVER` 和 SQLite 連線設定及 URL 中的 `native_driver`。原生 SQLite 錯誤可透過 `DatabaseError::Sqlite` 處理，常見約束錯誤可用與驅動程式無關的判斷方法。 [SQLite 設定](../database/getting-started.md#configuration)

將 `transaction.typed_query::<DB>(sql)` 改為 `transaction.query(sql)`，透過框架 `QueryParameter` 繫結參數。PostgreSQL 整數範圍可用 `int4range($1, $2)` 和兩個 `i32` 參數建構。

已移除 `TypedConnection::native_pool`。`connection.close().await` 阻止所有副本借出新連線並等待已借連線歸還。`connection.disconnect()` 允許下次查詢重建連線池，但不能撤銷管理器關閉。

`DatabaseError` 的 `Driver`、`Postgres`、`Mysql` 和 `Sqlite` 變體新增 `server` 欄位。模式比對請使用 `..`，透過 `error.as_server_error()` 讀取診斷，取代驅動程式型別向下轉換。

請直接比對 `DatabaseError::Encode { .. }` 和 `DatabaseError::Decode { .. }`，不再從 `Driver.source` 拆解 SQLx 轉換錯誤。

請從 `openrust::db` 而非 SQLx 匯入 `AssertSqlSafe`、`SqlSafeStr` 和 `SqlStr`。連線與交易查詢、`initialize` 和 `escape` 現在使用框架 SQL 型別。

Windows 使用者請移除 `unix_socket` 並設定 TCP 主機與連接埠。MySQL、MariaDB 和 PostgreSQL 現在會在建立連線時拒絕非空的 Unix 通訊端路徑。

`Driver.source` 改為裝箱的標準錯誤，不再公開 `sqlx::Error`。伺服器錯誤碼請用 `as_server_error()` 取得，I/O 失敗請比對 `DatabaseError::Io { source, .. }`。

原生 `Query` 現在與其他驅動程式一樣，需要明確啟用斷線重試。請檢查依賴自動重送的呼叫。

將 `Transaction::native` 和 `NativeConnection` 替換為 `Transaction::query`，託管陳述式參與查詢日誌和交易回滾。

將 `TypedConnection<DB>` 替換為 `Connection`，移除 `.typed::<DB>()`。將 `TypedQuery<DB>` 替換為 `Query`，刪除 `TypedQueryBackend` 約束。

`Query::select` 和 `select_one` 現在回傳 `Vec<Row>` 和 `Option<Row>`。請將 `row.get::<T, _>(name)` 改為 `row.try_get::<T>(name)?`。

使用 `Query::scalar::<T>()` 讀取單欄結果，並為自訂結果型別實作 `QueryDecode`。呼叫 `scalar::<Option<T>>()` 時，沒有資料列會回傳 `None`，SQL `NULL` 會回傳 `Some(None)`。結果列包含多欄時回傳 `DatabaseError::InvalidScalar`。

`Query` 的 `cursor`、`each` 和所有 `RETURNING` 方法均使用框架 `Row`。請在 SQL 中明確轉換 PostgreSQL 專有型別：範圍使用 `bounds::text AS bounds`，含空值的整數陣列使用 `to_jsonb(numbers) AS numbers`，分別透過 `row.try_get::<String>("bounds")?` 和 `row.try_get::<serde_json::Value>("numbers")?` 讀取。

在 `Connection::query` 或 `Transaction::query` 中使用 `PgTextArray(&tags)` 繫結 PostgreSQL `text[]`。普通字串清單仍繫結為 JSON。`None::<PgTextArray>` 表示帶型別的 SQL `NULL`，與空陣列不同。SQLite 和 MySQL 不接受 `PgTextArray`。

移除 `TypedQuery::select_result_sets` 和 `TypedResultSet<DB>`。改用 `connection.query(sql).select_result_sets().await?`，交易中也使用相同寫法。每個 `ResultSet` 提供 `rows` 和 `result`，透過 `row.try_get::<T>(name)?` 讀取欄位，透過 `result.rows_affected()` 取得受影響的列數。

`Query` 的 `statement`、`insert` 和 `unprepared` 現在回傳框架的 `QueryResult`。用 `rows_affected()` 讀取受影響的列數，用 `last_insert_id()?` 讀取 SQLite 或 MySQL 產生的 ID。PostgreSQL 在此處回傳 `None`，請使用 `RETURNING`。

SQLite 可透過 `ConnectionConfig::sqlite` 接收型別化的 `SqliteOptions`。將連線轉為設定值，放入 `database.connections`。 [SQLite 設定](../database/getting-started.md#configuration)

PostgreSQL 可使用 `ConnectionConfig::postgres` 和 `PostgresOptions` 設定連線。將結果轉為連線設定值後放入 `database.connections`。 [PostgreSQL 設定](../database/getting-started.md#configuration)

MySQL 和 MariaDB 的 TCP 連線預設使用 `mysql_async`，適用於 Artisan 遷移和受管理的 MySQL 測試資料庫。原生驅動程式錯誤可透過 `DatabaseError::Mysql` 處理，常見約束錯誤可用與驅動程式無關的判斷方法。 [MySQL 和 MariaDB 設定](../database/getting-started.md#configuration)

已移除 `TypedConnection::acquire`。透過 `Db::default_connection()` 或 `Db::connection(Some(name))` 取得連線後呼叫 `query` 或 `begin`。 [託管工作階段](../database/getting-started.md#native-sqlx-access)

將自訂 `QueryParameter` 傳入受管理查詢的 `Query::bind_visible` 時，該型別須實作 `Debug`。參數的除錯文字可記錄時，可為該型別實作 `Debug`。使用 `bind` 時只記錄 Rust 型別。 [SQL 範本](../database/getting-started.md#sql-templates)

`DatabaseError` 的 `Driver`、`Postgres`、`Mysql` 和 `Sqlite` 變體含有選用的查詢診斷。只讀取 `operation` 和 `source` 的比對模式需加上 `..`。用 `DatabaseError::query_error()` 讀取查詢診斷。 [SQL 範本](../database/getting-started.md#sql-templates)

將原有四參數的 `before_executing` 回呼移至 `before_executing_with_transaction`。`before_executing` 回呼現在接收 `&QueryInfo`，`Db::before_executing` 向應用程式的所有連線註冊該回呼。 [查詢回呼](../database/getting-started.md#before-executing)

一般 SQL 游標現在在首次成功回應時派送一次 `QueryExecuted`，包括空結果。依賴讀取全部資料的程式碼應在游標讀取結束後才執行下一步。 [查詢事件](../database/getting-started.md#listening-for-query-events)

依列舉變體比對受管理查詢的 `DatabaseError` 時，請使用 `error.original()`。框架錯誤現在可同時攜帶原始錯誤和查詢位置。 [資料庫診斷](../database/getting-started.md#listening-for-query-events)

原生 SQLite 呼叫 `Query::insert_returning_id` 時，在插入陳述式加入 `RETURNING id`。需要 SQLite 連線最近一次插入資料列編號的程式碼可呼叫 `insert()` 並讀取 `QueryResult::last_insert_id()`。 [SQL 範本](../database/getting-started.md#sql-templates)

準備新的檢出目錄，對照目前的 `.env.example` 逐項遷移應用程式設定。依現有啟動結構接入應用程式路由、Provider 和設定。將 `APP_SERVER_HOST` 遷移為 `APP_HOST`，將 `SERVER_PORT` 遷移為 `APP_PORT`，並核對公開的 `APP_URL`。重新建置並部署 `main`。原始碼命令使用 `./artisan`，部署後使用 `./main artisan`。 [應用程式生命週期](../architecture-concepts/lifecycle.md)

升級後可用 `DATABASE_URL` 設定預設資料庫。更新部署環境中衝突的 `DB_URL`，遷移前用 Artisan 核對選取的連線。 [設定](../database/getting-started.md)

排程工作現在預設並行執行。如果後續工作依賴上一個工作的結果，請先登記前置工作並對它呼叫 `blocking()`。[依序執行工作](../digging-deeper/scheduling.md#running-tasks-in-order)

`schedule:run` 遇到工作失敗時會先執行其餘到期工作，再以狀態碼 1 結束。請更新依賴該狀態碼的指令碼和監控。獨立的 `schedule:work` 每分鐘啟動新的 Artisan 程序。[執行排程器](../digging-deeper/scheduling.md)

## 保留應用程式資料

備份資料庫與持久化儲存。現有資料依賴正式環境金鑰時保留該金鑰。用舊環境的副本驗證加密資料、Cookie 及工作階段。對照目前遷移核對資料庫結構和遷移紀錄，在副本先執行遷移及應用程式自己的資料轉換。 [遷移](../database/migrations.md) · [加密](../security/encryption.md)

## 驗證部署

使用鎖定檔建置新產物，在預備環境驗證 `/up`、應用程式路由、Artisan 與啟用的佇列 worker。核對部署後的檢視、翻譯及公開檔案路徑。保留上一版二進位檔和部署設定。舊二進位檔無法讀取新資料庫結構時，復原應用程式須配合資料庫復原或已驗證的反向遷移。 [部署](../getting-started/deployment.md)
