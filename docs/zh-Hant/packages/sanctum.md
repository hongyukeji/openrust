# Sanctum

## 安裝 API 路由 {#installation}

預設 API 路由與設定不依賴 Sanctum。執行 `./artisan install:api`，將 Sanctum 加入應用程式的 Cargo 預設功能，並向未修改的空骨架加入受保護的 `/user`。檔案已有業務路由時，安裝器保留檔案，需手動加入受保護路由。互動終端會詢問是否執行待處理的遷移，確認後會先重新建置再遷移。CI 可使用 `--without-migration-prompt`，再單獨執行 `./artisan migrate`。使用 `--force` 覆寫既有 API 路由。 安裝器無法修改自訂啟動檔時，會保留產生的路由並提示手動註冊。產生的路由會在 `ApiResult.data` 中回傳已註冊驗證模型的可見屬性。選用的遷移失敗時，安裝器會顯示錯誤並保留鷹架。自動化需要遷移結束代碼時，請單獨執行 `./artisan migrate`。

預設應用程式骨架不預置 Sanctum 專屬設定或使用者模型註冊。啟用 Cargo 功能後，由套件提供預設設定。新應用程式執行 `install:api` 會發布權杖資料表遷移，並接入發布的設定和預設使用者模型。自訂使用者模型須實作 `HasApiTokens`，並在 `config/auth.rs` 中以 `openrust::auth::model!(YourUser, sanctum)` 參照；明確的執行階段擴充也可使用 `AuthManager::register_sanctum_model`。安裝器更新模型能力與設定中的類別參照，保留 `AppServiceProvider` 原樣。手動啟用功能時，可用 `vendor:publish --tag=sanctum-migrations` 發布遷移，以 `vendor:publish --tag=sanctum-config` 發布可編輯設定。手動發布後，在 `config/mod.rs` 宣告模組並將載入結果註冊至 `sanctum` 設定群組。

在終端機執行 `vendor:publish` 可互動選擇服務提供者或標籤。第三方套件在服務提供者的 `boot` 中呼叫 `publishes` 或 `publishes_migrations` 註冊編譯進程式的資源。啟用 `database.migrations.update_date_on_publish` 時，新遷移會使用新的時間戳記。關閉設定，或在服務提供者中呼叫 `VendorPublishCommand::dont_update_migration_dates`，可保留來源檔案日期。重複發佈沿用既有檔名，維持遷移帳本穩定。遷移發佈到 `database/migrations/` 後，重新建置即可將其納入編譯清單。

## 權杖資料表遷移 {#token-table-migration}

發佈後的遷移屬於應用程式。重新建置會將它納入遷移清單，即使關閉 Cargo 的 `sanctum` 功能也能執行或復原。

```sh
./artisan install:api --without-migration-prompt
./artisan migrate
./artisan migrate:status
```

遷移建立多型歸屬欄位、唯一的 64 字元權杖雜湊欄位、可為空值的能力和時間欄位，以及到期時間索引。此功能同時註冊 Sanctum 守衛與 CSRF Cookie 路由。

發佈的遷移使用 `table.morphs("tokenable")`，預設建立整數型 `tokenable_id`。歸屬模型使用 UUID 或 ULID 時，請在首次遷移前，從 `openrust::database::schema` 匯入 `Schema`，並在應用程式服務提供者的 `boot` 中呼叫 `Schema::morph_using_uuids()?` 或 `Schema::morph_using_ulids()?`。此設定適用於目前應用程式後續的 `morphs` 呼叫。權杖資料表本身的主鍵仍為整數。

## 簽發個人存取權杖 {#issuing-api-tokens}

使用 `Sanctum::personal_access_tokens` 解析出的權杖儲存庫建立權杖，傳入歸屬型別、歸屬 ID、名稱、能力和選用的到期時間。簽發時將傳回的 `plain_text_token` 交給用戶端。資料庫保存 SHA-256 摘要。`find_token` 查找憑證，`revoke_token` 依歸屬刪除權杖。`can` 支援精確能力及萬用字元 `*`。HTTP 守衛在驗證請求前檢查到期時間。 簽發、驗證時寫回及單筆撤銷都會走 Eloquent 生命週期。預設權杖回應包含 `updated_at`。

歸屬型別或 ID 不符時，`revoke_token` 回傳 `false`，不會刪除權杖。

```rust
use openrust::{auth::AuthResult, database::DatabaseManager, sanctum::{NewAccessToken, Sanctum}};

async fn issue(sanctum: &Sanctum, database: &DatabaseManager, user_id: u64) -> AuthResult<NewAccessToken> {
    sanctum.personal_access_tokens(database, "")?
        .create_token("app::models::User", user_id, "browser", &["reports:read"], None)
        .await
}
```

在服務提供者中透過應用程式的 `Sanctum` 服務呼叫 `use_personal_access_token_model::<M>()`，選擇 Eloquent 模型的資料表和連線。應用程式遷移負責建立自訂資料表，使用標準 Sanctum 屬性以及模型宣告的主鍵。簽發時套用模型的屬性修改器和轉換，並觸發 Eloquent 建立事件。Bearer 驗證透過模型的存取器和轉換讀取屬性，再透過同一模型實例儲存最後使用時間。`revoke_token` 依歸屬刪除模型實例，遵循模型刪除事件。Artisan 清理套用模型全域作用域並批次刪除，不逐筆觸發模型事件。

使用 UUID 或 ULID 主鍵時，在遷移中宣告對應的欄位，並在模型中用 `ModelMetadata::unique_id(UniqueId::Uuid)` 或 `UniqueId::Ulid` 設定產生策略。若主鍵欄位名稱不是 `id`，用 `primary_key` 宣告。憑證格式仍為 `<主鍵>|<密鑰>`。權杖與歸屬識別碼使用 `AuthIdentifier` 保留整數或字串型別。歸屬主鍵是字串時，遷移須使用相符的 `tokenable_id` 欄位型別，簽發和撤銷時傳入該歸屬識別碼。

SQLite、MySQL 與 PostgreSQL 均支援與遷移、模型中繼資料相符的整數、UUID 和 ULID 權杖主鍵，屬性轉換、歸屬查詢、撤銷與清理使用相同介面。PostgreSQL 的 `timestamp` 欄位接受資料庫日期時間文字與 ISO 8601 文字；無時區欄位保留本地日期時間，不儲存偏移。向這類欄位傳入日期時間文字，不要直接傳入未轉換的 Unix 整數。

可用 `SANCTUM_TOKEN_PREFIX` 為新簽發的權杖密鑰設定應用程式專用前綴。

自訂模型須實作 `PersonalAccessTokenModel`。預設 `find_token` 會驗證 SHA-256 摘要。覆寫方法會收到請求憑證和已設定的 Eloquent 查詢，可在附加條件或解碼憑證後呼叫 `find_token_by_digest`。覆寫方法須驗證其接受的憑證。

應用程式服務透過 `personal_access_token_model()` 傳回已註冊的模型型別名稱。使用 `current_application_url_with_port()` 取得應用程式 URL 的主機和明確連接埠。傳回值帶有前導逗號，可附加至有狀態網域設定。

## 模型權杖關聯 {#model-token-relationship}

在 Eloquent 歸屬模型上實作 `HasApiTokens`。使用 `user.tokens(&sanctum, &database)?` 查詢或撤銷該模型的權杖，使用 `user.create_token(&sanctum, &database, name, abilities, expires_at)` 簽發。關聯使用已設定的權杖模型及歸屬模型的多型別名和主鍵。`delete_token` 和 `delete` 依關聯範圍批次刪除。權杖可透過 `tokenable` 解析歸屬模型。歸屬模型可透過 `current_access_token`、`token_can` 和 `token_cant` 檢查目前請求的權杖及能力。

使用 `user.tokens_query::<DefaultPersonalAccessToken>(&sanctum, &database)?` 串接查詢。用 `user.tokens_relation::<DefaultPersonalAccessToken>(&sanctum)?` 取得關聯，再使用 Eloquent 的 `with("tokens", relation)` 預先載入。使用自訂模型時，請替換成已註冊的模型型別。簽發回應的內嵌權杖採用模型的屬性轉換、存取器、附加欄位及可見性，並一律排除摘要。直接序列化自訂模型時，應在模型中隱藏 `token` 欄位。

## 保護路由與檢查能力 {#protecting-routes}

`TokenAuthenticated` 事件後，Guard 在將權杖附加到請求前透過寫入端複核。權杖已刪除，或歸屬、摘要、名稱、能力、建立時間、到期時間發生變化時拒絕驗證，即使 `sanctum.last_used_at` 為 `false` 也會檢查。不能僅憑該事件判定請求已通過驗證。複核不會中止已通過檢查的請求。

在受保護的路由加上 `auth:sanctum`，以 `Authorization: Bearer <token>` 傳送憑證。憑證無效、到期或已撤銷時回傳 HTTP 401。`abilities:reports:read,reports:write` 要求具備兩項能力，`ability:reports:read,reports:write` 要求具備任一項。權杖已通過驗證但缺少能力時回傳 HTTP 403。

```rust
use openrust::{
    http::{ApiResult, Response, StatusCode},
    routing::RoutingError,
    support::facades::Route,
};

fn register() -> Result<(), RoutingError> {
    Route::get_with(
        "/reports",
        || Response::json(StatusCode::OK, ApiResult::success(["quarterly"])),
        |route| {
            route
                .middleware_name("auth:sanctum")
                .middleware_name("abilities:reports:read");
            Ok(())
        },
    )
}
```

簽發時以已註冊的 Provider 模型名稱作為權杖歸屬型別。預設應用程式使用 `app::models::User`。可在 `auth.guards` 為自訂 Sanctum 守衛設定 `provider`，省略時透過已註冊的 Eloquent 模型和 `MorphMap` 解析歸屬。以 `AccessToken::current_access_token(request)` 檢視目前請求的憑證。`sanctum.expiration` 以分鐘限制權杖最長有效期，與個別權杖的到期時間同時生效。Bearer 驗證成功後派發 `TokenAuthenticated` 事件並更新 `last_used_at`，可設定 `sanctum.last_used_at=false` 關閉。

使用 `get_access_token_from_request_using` 取代 Bearer 擷取邏輯。使用 `authenticate_access_tokens_using` 決定已查到的權杖是否有效，回呼接收權杖及內建到期和 Provider 檢查結果。權杖歸屬仍須成功解析。

在驗證管理器中以 `AuthManager::register_sanctum_model` 註冊支援權杖的模型。簽發時可明確呼叫 `NewAccessToken::to_json()` 或 `to_array()` 傳回明文憑證。內嵌權杖不含資料庫摘要，驗證事件資料可從 `TokenAuthenticated::token` 取得。

## SPA 驗證 {#spa-authentication}

在 `bootstrap/app.rs` 現有的 `with_middleware` 閉包呼叫 `middleware.stateful_api();`。以 `SANCTUM_STATEFUL_DOMAINS` 設定以逗號分隔的第一方前端主機，非預設連接埠須一併填寫。使用預設路由設定時，先請求 `GET /sanctum/csrf-cookie`，再經由應用程式的 Web 工作階段登入入口登入。後續 API 請求攜帶 Cookie。需要 CSRF 檢查時，將 URL 解碼後的 `XSRF-TOKEN` Cookie 值放入 `X-XSRF-TOKEN` 請求標頭。

跨來源第一方前端須為指定來源啟用攜帶憑證的 CORS。符合設定的 Referer 或 Origin 會啟用 Session、Cookie 和 CSRF 中介軟體。Sanctum 優先檢查已驗證的工作階段，再檢查 Bearer 權杖。第一方工作階段會通過權杖能力檢查，使用者操作權限由應用程式授權策略決定。

第一方請求成功記錄密碼指紋後，變更密碼會使該工作階段在下次請求時失效。若要替換前端中介軟體，先透過應用程式的 `alias` 方法註冊，再將別名填入 `sanctum.middleware.encrypt_cookies`、`sanctum.middleware.validate_csrf_token` 或 `sanctum.middleware.authenticate_session`。

在 `SANCTUM_STATEFUL_DOMAINS` 中加入 `__SANCTUM_CURRENT_REQUEST_HOST__`，或在逗號分隔的網域字串末尾附加 `Sanctum::current_request_host()`，即可比對目前請求的主機和連接埠。

## 清理過期權杖 {#pruning-expired-tokens}

啟用 Sanctum 功能後執行以下命令。預設保留已過期權杖 24 小時。清理會檢查權杖的明確到期時間，也會檢查設定 `sanctum.expiration` 時依建立時間計算的到期時間。應用程式支援透過 `SANCTUM_EXPIRATION` 設定有效期限，單位為分鐘。

```sh
./artisan sanctum:prune-expired --hours=24
```

## 測試 {#testing}

在測試中傳入擁有所有權的 Eloquent 使用者，用 `Sanctum::acting_as(&mut app, user, &["reports:read"], None)` 為 `TestApp` 後續請求設定身分和能力。預設選擇 Sanctum 守衛。可傳入 `Some("guard-name")` 指定守衛，或傳入 `["*"]` 授予全部能力。測試夾具直接提供身分和能力，無須簽發資料庫權杖。

傳回的共享使用者已清除 `was_recently_created` 狀態。

## 應用憑據策略 {#credential-policy}

可選的[使用者套件](../getting-started/starter-kits.md#credential-lifecycle)增加持久化撤銷，不修改獨立 Sanctum 預設值。`Sanctum::validate_token_owner_using` 註冊應用作用域內的檢查，在標準權杖檢查及歸屬解析後執行，回呼收到權杖和實際使用者。`PersonalAccessToken::get_attribute_value` 讀取自訂模型存取器／轉換，不序列化隱藏屬性。含暫態欄位的模型可覆寫 `PersonalAccessTokenModel::clone_token_model` 保留這些欄位。

自訂工作流程可用 `PersonalAccessTokens::create_token_in_transaction`，傳入交易、歸屬類型、歸屬識別碼和 `TokenOptions::new(name)`；建構器提供 `abilities`、`expires_at`、`attributes`、`secret`。交易必須屬於同一連線。額外屬性不能覆寫憑據欄位、時間戳記或所設定的主鍵，包括 JSON 路徑寫法。此儲存操作不能取代應用授權、近期驗證或套件的使用者列鎖／版本策略。一般呼叫繼續使用標準 `create_token`。期限檢查與清理使用應用時鐘，包括 `Date` 的測試時鐘覆寫。

帳戶操作需要共同交易時，`PersonalAccessTokens::find_owned_in_transaction` 僅鎖定並讀取本人權杖；`revoke_token_in_transaction` 透過設定的模型刪除，保留 Scope、屬性轉換及模型事件。兩者拒絕不同連線的交易；模型取消刪除會回傳錯誤，由呼叫方回滾整筆操作。鎖內重新檢查權杖時，`Sanctum::validate_token_for_owner(token, owner, now)` 重用有效期及應用回呼；呼叫方須傳入已驗證的歸屬身分、核對精確歸屬／Provider，並使用所屬應用時鐘。一般應用優先使用[使用者套件介面](../getting-started/starter-kits.md#account-tokens)。

## 交易內帳戶憑據清理 {#transactional-account-cleanup}

已完成授權的帳戶 Action 可在本人使用者交易內清理個人權杖：

```rust
use openrust::sanctum::HasApiTokens;

// user 與已取得寫入鎖的 transaction 由帳戶 Action 提供。
let removed = user.tokens(&sanctum, &database)?
    .purge_in_transaction(transaction).await?;
```

`TokenRelation::purge_in_transaction` 轉發到 `PersonalAccessTokens::purge_owned_in_transaction`。這是用於帳戶註銷的 Rust 交易擴充：保留精確的多型歸屬及所設定權杖模型的資料表／連線，包括被全域 Scope 或軟刪除隱藏的憑據，並透過每個模型的強制刪除生命週期實際清理。自訂模型取消或失敗會回傳錯誤，呼叫端須回滾整筆交易。支援整數、UUID、ULID 權杖主鍵；不同交易連線在寫入前拒絕，不代替呼叫端提交交易。

原有關係 `delete` 繼續按 Scope 批次刪除，模型事件行為保持原契約。帳戶 Action 應先檢查本人歸屬、能力和近期認證，再清理憑據；帳戶交易提交後[重設請求認證快取](../security/authentication.md#request-auth-cache)，使後續消費者不再重用舊使用者快照。
