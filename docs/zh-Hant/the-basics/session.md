# 工作階段

設定 `SESSION_DRIVER=memory` 可將工作階段保存在行程內。複製 `session::MemoryStore` 會共用記錄，獨立建立的實例互相隔離。讀取和垃圾回收使用應用程式時鐘。行程結束後資料即消失。

實作 `session::SessionStore`，透過 `registrar.sessions().extend("custom", async |app| { ... })` 註冊工廠，並設定 `SESSION_DRIVER=custom`。初始化成功後，應用程式共用儲存實例。每次寫入都會傳入請求身分與有效期限。遇到 `Write::Existing` 時，只更新仍存在的記錄，避免恢復並行請求已登出的工作階段。

伺服器端記錄不存在時，工作階段使用新 ID。記錄存在但無法解密時，工作階段保留原 ID，捨棄所有屬性並產生新的 CSRF 權杖。儲存層的讀取錯誤仍會向上傳遞。

`SESSION_DRIVER=memory` 與 `array` 使用相同的行程內工作階段儲存區，不能跨行程共用，重新啟動後資料會遺失。內建和自訂驅動程式名稱都忽略 ASCII 大小寫。應用程式快取設定前會將 `SESSION_DRIVER` 中的 ASCII 字母轉換為小寫。初始化安裝對其支援的工作階段驅動程式使用同一比對規則。未註冊的驅動程式在啟動時回傳 `StartupError::Session`。

## 設定

`session` 設定區段使用含具名欄位的物件。應用程式啟動時會拒絕陣列。

用 `SESSION_DRIVER=database` 將工作階段儲存在設定的資料庫和 `sessions` 資料表中。使用工作階段路由前先執行應用程式遷移。`array` 驅動程式將資料保存在目前的應用程式程序中。用 `SESSION_ENCRYPT=true` 加密儲存內容。

內建資料庫驅動程式的 `SESSION_TABLE` 接受單獨的資料表名稱或 `schema.table`。每一段須以 ASCII 字母或底線開頭，其餘字元可以是 ASCII 字母、數字或底線。名稱無效時啟動會回傳 `StartupError::Session`。既有資料表名稱不符合規則時，請在升級前透過遷移重新命名，並更新 `SESSION_TABLE`。

設定驗證守衛後，資料庫驅動程式會在請求結束時將目前守衛的使用者 ID 寫入 `user_id`。訪客請求寫入 `NULL`。自訂工作階段資料表的 `user_id` 欄位型別應能儲存應用程式使用的使用者識別碼。

用 `SESSION_DRIVER=file` 將工作階段儲存在 `storage/framework/sessions`。可透過應用程式設定的 `session.files` 指定其他目錄。`native` 是 `file` 的別名。用 `SESSION_DRIVER=null` 在目前請求中使用工作階段，請求結束後捨棄工作階段狀態。

用 `SESSION_DRIVER=redis`、`memcached` 或 `dynamodb` 將工作階段儲存在快取後端。`SESSION_STORE` 選擇具名快取儲存，預設使用驅動程式名稱。Redis 的 `SESSION_CONNECTION` 選擇連線名稱，預設為 `default`。應用程式設定中的 `session.prefix` 可覆寫 Redis 工作階段使用的快取前綴。工作階段使用獨立的 Redis 儲存庫，一般快取保留自己的連線和前綴。後端會在 `SESSION_LIFETIME` 分鐘後使儲存內容失效。

內建 Redis 工作階段後端需要啟用 `redis` Cargo feature。未啟用時，如果應用程式也沒有註冊名為 `redis` 的自訂工作階段驅動程式或快取驅動程式，啟動會回傳 `StartupError::Session`。

`SESSION_DRIVER=cookie` 將 `id`、`data` 和 `expires` 存入單一加密工作階段 Cookie。請勿在 `EncryptCookies` 中排除此名稱。原雙 Cookie 格式的工作階段會失效。`SESSION_EXPIRE_ON_CLOSE` 不會取消內容有效期限。瀏覽器的 4096 位元組限制依編碼後的 `名稱=密文` 計算，不計 Cookie 屬性。偵錯模式或 `testing` 環境下超限會使請求失敗。其他環境會回報錯誤並傳送回應，但瀏覽器可能保留舊工作階段。複製的 Cookie 在到期前仍可重播。工作階段阻塞需要伺服器端驅動程式。

設定工作階段驅動程式後，預設 `web` 群組會在處理器執行前啟動工作階段。自訂群組需要將 `EncryptCookies` 放在 `StartSession` 前面。 Cookie 驅動程式還需要在兩者之間放置 `AddQueuedCookiesToResponse`。

## 清理過期工作階段 {#clearing-expired-sessions}

資料庫、檔案和陣列驅動程式按應用程式時鐘計算閒置時間。恰好達到 `SESSION_LIFETIME` 時仍可讀取，超過期限後才會清理。資料庫以秒記錄活動時間。加密工作階段 Cookie 在 `expires` 指定的秒數開始失效。測試時可用 `travel_to` 和 `travel` 控制這些邊界。

資料庫工作階段 ID 區分大小寫。即使資料庫的唯一索引忽略大小寫，不同 ID 也不能讀寫或刪除彼此的工作階段；建立時發生這類衝突會傳回儲存錯誤。

```sh
./artisan session:garbage-collect
```

`StartSession` 僅在工作階段儲存成功後依 `session.lottery` 設定抽樣清理。預先驗證請求跳過自動清理。自動清理失敗時應用程式記錄警告並保留回應，手動指令則直接回報失敗。

指令會立即清理目前設定的資料表或檔案目錄中的過期工作階段，並回報刪除數量。有效期限依目前設定計算，尚未到期的工作階段會保留。Redis 等快取驅動程式由儲存後端處理到期，指令會提示無須手動清理。自訂工作階段驅動程式須提供自己的維護入口。

## 使用工作階段

在路由中介軟體堆疊中依序設定 `EncryptCookies` 和 `StartSession`，再用 `request.session()` 或 `request.session_mut()` 存取已載入的工作階段。路由回傳後，中介軟體儲存工作階段並附加工作階段 Cookie。匯入 `Session` trait 即可呼叫工作階段方法。

```rust
use openrust::{
    contracts::session::Session,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
};

fn remember(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let session = request.session_mut()?;
        session.put("profile.name", "Ada".into())?;
        session.flash("message", "Saved".into())?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

`only` 篩選頂層鍵，`except` 從副本移除指定鍵或點號路徑。`exists` 和 `missing` 區分明確空值與缺少的鍵，`has` 和 `has_any` 檢查非空值。`remember` 接收傳回 `Result` 的閉包，只在鍵缺少或值為空時運算並儲存。

用 `push` 向陣列或關聯陣列追加值。`increment` 和 `decrement` 接收明確的整數步長，傳回更新後的 JSON 值。輸入無效時傳回錯誤並保留原值。

用 `put_many` 同時寫入多個鍵，支援點號路徑。`replace` 更新指定鍵並保留其他屬性。`has_old_input(Some(key))` 檢查指定快閃欄位是否非空，`has_old_input(None)` 檢查舊輸入是否包含任何項目。

## 型別化工作階段參數 {#typed-session-argument}

在 `request.with_container(...)` 內擷取上下文，並在傳回前等待透過 `Context::scope` 執行的子任務結束。子任務可在本次借用期間透過 `Session::of` 存取工作階段。舊上下文無法存取後續借用。

驗證擴充可匯入 `openrust::session::SessionInternals`。`Session::of(&context)` 要求上下文屬於目前請求且工作階段可借用。`destroy_other_sessions` 在工作階段儲存成功後由支援該操作的儲存區執行清理。它不驗證憑證，應用程式應使用驗證守衛。

行程內請求可將 `openrust::session::SessionSeed(values)` 插入請求擴充。`openrust::session::StartSession` 載入工作階段後取出這個 JSON 對應表，寫入的值會與一般工作階段資料一同儲存。請勿使用不可信的請求標頭或表單欄位建立此對應表。

在啟動工作階段的路由（例如 `web` 群組）中，將 `openrust::session::Session` 宣告為處理器參數。處理器、複製的工作階段控制代碼和 `openrust::support::facades::Session` 門面會存取同一份工作階段。缺少工作階段中介軟體時，請求會在執行處理器之前回傳 500。靜態呼叫時從 `support::facades` 匯入門面。

```rust
use openrust::{http::HttpError, session::Session};

pub async fn show(session: Session) -> Result<String, HttpError> {
    Ok(session.get::<String>("cart.item").unwrap_or_default())
}
```

型別化工作階段讀取直接回傳值或 `Option`，`put`、`flash` 等寫入回傳 `()`。失敗時這些方法記錄錯誤並回傳預設值。授權判斷或需要明確處理錯誤時請使用 `try_get`、`try_put` 等 `try_*` 方法。呼叫 `session.regenerate()?` 保留資料，或用 `session.invalidate()?` 清空資料。兩者都會立即輪替 ID 和 CSRF 權杖。即使連續輪替，儲存時驅動程式也只刪除最初的 ID。對既有陣列的下一個索引寫入會附加項目，刪除某個索引時該位置保留 `null`。

對符合路由的 GET 頁面瀏覽，`StartSession` 在下游中介層改寫請求前記錄 URL 和查詢字串，回應傳回後再更新 `session.previous_url()`。AJAX、預先擷取及已確認的預先驗證請求不會覆蓋上一頁。

使用 `openrust::session::csrf_token()?` 讀取目前的權杖，使用 `openrust::session::csrf_field()?` 產生經過 HTML 跳脫的 `_token` 隱藏欄位。兩者都需要已啟動的工作階段。輪替工作階段後請重新呼叫輔助函式取得新權杖。

## 快閃資料

`_flash` 是工作階段儲存區的保留欄位。若某個快閃鍵清單含有非字串值，框架會忽略整份清單，避免誤刪其中部分鍵對應的資料。

`Redirect::with`、`with_input` 和 `with_errors` 將資料附在重新導向回應上，由 `StartSession` 在回應傳回時儲存。位於 `StartSession` 內層的中介軟體若替換回應，需將 `openrust::session::Flash` 擴充移至新回應才能保留這些值。

`flash` 寫入的值在目前請求和下一次請求可用。用 `keep` 延長指定欄位的可用時間，或用 `reflash` 將所有快閃資料保留到再下一次請求。

## 重新產生工作階段 ID

`regenerate(true)` 刪除儲存中的舊 ID、保留工作階段屬性並輪替 CSRF 權杖。用 `invalidate()` 清除工作階段屬性並輪替 ID。

工作階段 Cookie 指向已過期或不存在的記錄時，下次 HTTP 請求會啟動新的工作階段並簽發新的 ID 和 CSRF 權杖。儲存中仍有效的工作階段會繼續使用原 ID，即使工作階段屬性為空。

請求從資料庫、檔案、陣列或 Redis 驅動程式載入工作階段後，儲存時只更新仍存在的記錄。記錄已刪除時，這次儲存會略過更新。新的工作階段或重新產生的 ID 可以建立記錄。自訂驅動程式可實作 `SessionHandler::write_with_mode`，對 `Write::Existing` 原子執行條件更新。

## 工作階段快取 {#session-cache}

應用程式骨架已在 `config/cache.rs` 中定義 `session` 快取儲存庫。若自行替換快取設定，請保留 `cache.stores.session`，並將其 `driver` 設為 `session`。

在已啟動工作階段的路由中呼叫 `request.session()?.cache()?`。它與 `Cache::store(Some("session"))` 取得相同的儲存庫。快取項目隨目前的工作階段保存，支援常用快取操作和到期時間。`flush()` 只清除目前的快取命名空間，保留一般工作階段屬性與其他快取命名空間。重新產生工作階段 ID 會保留快取，使工作階段失效則會清空快取。

```rust
use openrust::{
    cache::Ttl,
    contracts::cache::Repository as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
};

fn cache_banner(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let cache = request.session()?.cache()?;
        cache.put("dashboard.banner", &"ready".into(), Some(Ttl::Seconds(300))).await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

`SESSION_CACHE_KEY` 設定命名空間，預設為 `_cache`。工作階段驅動程式會將快取與工作階段資料一併持久化。操作需要有效的 HTTP 工作階段，因此 `./artisan cache:clear session` 無法清除這些項目。同一工作階段的請求需要循序寫入時，可使用支援鎖定的快取儲存庫來啟用工作階段阻塞。

## 工作階段阻塞

預設情況下，使用同一個工作階段的請求可以並行執行。註冊工作階段路由時呼叫 `block(lock_seconds, wait_seconds)`，可以讓使用同一個工作階段 ID 的請求依序執行。

```rust
use openrust::support::facades::Route;

Route::get_with("/profile", remember, |route| {
    route.block(10, 10);
    Ok(())
})?;
```

第一個參數是鎖定的有效期，第二個參數是等待已被占用的鎖定的最長時間。中介軟體在讀取工作階段前取得鎖定，儲存後釋放。等待逾時交由例外處理器處理，預設回傳 HTTP 500。

用 `SESSION_BLOCK=true` 為所有啟動工作階段的路由啟用阻塞。用 `SESSION_BLOCK_LOCK_SECONDS` 和 `SESSION_BLOCK_WAIT_SECONDS` 設定預設值，兩者均預設為 10 秒。路由上的明確設定覆蓋預設值。`without_blocking()` 清除路由層級設定。啟用全域阻塞後，這條路由仍使用全域設定。

用 `SESSION_BLOCK_STORE` 選擇支援不可分割鎖定的快取儲存體，例如 `redis`。省略此設定時使用預設快取儲存體。多個應用程式程序需要使用共用儲存體，`array` 快取只協調同一個程序中的請求。

## 新增自訂工作階段驅動程式

實作 `SessionHandler`，負責讀取、寫入、刪除和回收工作階段記錄。處理器儲存框架提供的位元組。在服務提供者的 `boot` 方法中呼叫 `Session::extend` 註冊工廠。工廠可存取目前容器和請求，為這次請求建立處理器。

```rust
use std::time::Duration;
use openrust::{
    foundation::Application,
    http::HttpFuture,
    session::ArraySessionHandler,
    support::{ProviderResult, ServiceProvider, facades::Session},
};

struct AppSessionProvider;

impl ServiceProvider for AppSessionProvider {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            let storage = ArraySessionHandler::new(Duration::from_secs(120 * 60));
            Session::extend("app_memory", move |_, _| Ok(storage.clone()))?;
            Ok(())
        })
    }
}
```

將這個服務提供者註冊到應用程式並設定 `SESSION_DRIVER=app_memory`。範例將記錄保存在應用程式程序內，跨程序持久化可使用共用後端。

## 預設 Cookie 名稱

預設名稱為 `Str::slug(APP_NAME) + "-session"`，例如 `My App` 對應 `my-app-session`，`ExampleStore` 對應 `examplestore-session`。升級會改變舊版預設 Cookie 名稱，使瀏覽器原登入工作階段不可見；需要沿用時明確設定 `SESSION_COOKIE`。快取與 Redis 預設前綴也使用同一 slug；保留既有資料命名空間時明確設定 `CACHE_PREFIX`、`REDIS_PREFIX`。


## 讀取工作階段設定

`SessionManager::should_block()` 讀取 `session.block`，`block_driver()` 讀取 `session.block_store`。`default_route_block_lock_seconds()` 和 `default_route_block_wait_seconds()` 傳回鎖持有與等待時長，均預設 10 秒。`get_session_config()` 傳回建立管理器時使用的設定快照，保留自訂鍵；建立後修改設定儲存庫不會更新該快照。

## 工作階段門面 {#session-facade}

匯入 `support::facades::Session` 可直接操作目前 HTTP 請求已載入的工作階段。讀寫、快閃資料、舊輸入、CSRF 權杖與 ID 輪換共用 `StartSession` 的 Store；中介軟體仍負責請求結束後的持久化。沒有活動請求或未設定 Session 時回傳錯誤，不建立空工作階段。

```rust
use openrust::{
    http::HttpError,
    support::facades::{Route, Session},
};

Route::get("/visits", || async {
    let visits = Session::increment("visits", 1)?;
    Session::flash("message", serde_json::json!("Saved"))?;
    Ok::<_, HttpError>(visits)
})?;
```

`get` 回傳 `Option<Value>`；`get_or` 只對缺少的鍵使用預設值，明確的 `null` 仍回傳 `null`。`all`、`only`、`except` 回傳副本，避免將參考帶出請求借用。`regenerate`、`migrate`、`invalidate`、`start` 和 `save` 是非同步方法。持有 `&mut Request` 時，直接使用請求實例，或透過 `request.with_container(async { ... }).await` 安全借出後呼叫門面。

## 唯讀資料庫工作階段中繼資料 {#database-session-metadata}

已獲授權的帳戶管理程式可用 `SessionManager::database_handler()`，依設定的連線、資料表及有效期建立原生資料庫處理器。其他工作階段驅動、以 `database` 同名註冊的自訂替代驅動會回傳錯誤。

`DatabaseSessionHandler::sessions_for(user_id)` 透過 `user_id` 索引讀取未過期候選，回傳 ID、IP、User-Agent 與 Unix 秒活動時間，按最近活動排序。同一個 `user_id` 仍不足以證明真實 Guard 及認證使用者歸屬。

逐筆呼叫 `SessionManager::read_database_session(&id).await?`，沿用原生解密及 Store 解碼，保持唯讀，不儲存、不更新活動時間、不回收工作階段，也不替換目前請求的工作階段。非法 ID 回傳錯誤；缺失、過期或 JSON 無法解碼時沒有認證登入屬性。使用 `SessionGuard::session_belongs_to_user(config, guard, user, &attributes)?` 核對：必須具有相符的 Guard 登入身分與目前憑證指紋，缺失、偽造或過期指紋不能通過。

這些底層入口將敏感內部 ID 與屬性交給受信任的伺服器程式。公開裝置回應須另做授權並使用不透明識別碼，禁止序列化整份工作階段或洩漏原始 ID、CSRF 權杖與登入指紋。裝置撤銷與帳戶管理路由屬於另外的生命週期操作。

## 依條件刪除資料庫工作階段 {#conditional-session-removal}

授權並排除目前裝置後，用 `SessionManager::destroy_database_session_if(&id, user_id, matches).await?` 撤銷一筆原生資料庫工作階段。`user_id` 是資料庫值，`matches` 是接收解密後屬性表參照並回傳布林值的同步閉包。在閉包中用 `SessionGuard::session_belongs_to_user` 核對守衛身分和指紋，遇到 `SessionGuard::session_has_other_guard(guard, attributes)` 為真時拒絕刪除，以免影響共用工作階段的其他守衛。不要把原始工作階段 ID 交給用戶端。

僅實際刪除回傳 `true`。過期、缺失、歸屬驗證未通過、使用者索引不符或驗證後內容已變更時回傳 `false`。此操作不取消已經執行中的請求，也不輪替記住登入權杖。

## 附加工作階段身分策略 {#session-identity-policies}

透過 `Auth::add_session_validator("device-policy", callback)?` 註冊所屬應用的非同步策略。回呼接收實際 Guard 名稱、已解析使用者與唯讀原生 Store，回傳 `AuthFuture<AuthResult<bool>>`，原生密碼／憑證檢查仍須通過。回傳 `false` 會拒絕認證並以401清除已解析裝置狀態；錯誤向外傳遞，不回退放行。remember 恢復也會在重新產生工作階段 ID 前執行策略，可核對原始工作階段。

具名註冊保持冪等：同名替換保留原註冊位置，不同名稱依序執行，遇拒絕或錯誤即停止。`Auth::remove_session_validator("device-policy")?` 回傳是否移除了策略。註冊、替換與刪除只影響所屬應用的 AuthManager；回呼在釋放註冊表鎖後非同步執行。成功解析後，目前請求繼續沿用原生快取身分。這是新認證解析的邊界，不追溯取消正在執行業務的請求。

策略套用於 AuthManager 建立的工作階段 Guard；直接使用底層 `SessionGuard::new` 不附帶應用註冊表。沒有策略時保持原生行為。這些入口提供持久化裝置規則的接線點，裝置撤銷仍需具有授權的持久化狀態及交易規則。

自訂策略拒絕只登出實際 Guard，保留其他 Guard 與無關工作階段資料；原生憑據指紋失效仍保留既有的完整工作階段清理行為。
