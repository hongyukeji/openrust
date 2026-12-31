# 身分驗證

在應用程式的請求上下文中，處理器可直接擷取 `auth::guard::Auth<User>`、`auth::EmailVerification<User>` 和 `auth::Passwords<User>`，也可透過 `http::AxumParts<T>` 擷取。複製守衛會共用目前的請求，不會複製使用者快照，請勿傳給背景工作。登入建構器可從 `auth::PendingAttempt` 和 `auth::PendingLogin` 匯入。

## Guard 與使用者提供器

`auth.guards` 設定選擇 Guard 及其提供器。`session` Guard 使用目前 Web 請求的 Session。受保護路由使用 `auth` 中介軟體別名，訪客路由使用 `guest`。透過 `Auth::guard(request, None)?.user().await?` 讀取身分。每個請求獨立儲存已解析身分及選定的 Guard。

### 註冊工作階段守衛 {#registering-the-session-guard}

在應用程式的建構器上使用 `with_auth`，為工作階段守衛指定 Eloquent 使用者模型。

```rust
use openrust::model::Users;
use crate::app::models::User;

let builder = builder.with_auth(|auth, _config| {
    auth.session::<Users<User>>();
});
```

這會設定 `web` 守衛和 `users` 提供器，保留其他守衛和提供器選項。已明確設定的預設守衛仍然生效。型別化守衛簽發的工作階段預設與使用者目前的憑證指紋關聯。既有應用程式啟用後，尚未關聯憑證的舊 `web` 工作階段需要重新登入。

### 註冊自訂使用者提供器 {#registering-a-custom-user-provider}

應用程式可在容器服務上實作 `auth::UserProvider`，然後透過 `auth.session::<Members>()` 選取該服務。回傳的 `User` 可使用 `Authenticatable` 衍生。在相符的工作階段路由中，`Auth<U>` 會解析提供器並在本次請求內重用。沒有工作階段時，請用 `Authenticate::via` 設定相符的請求守衛。

啟動時，框架彙整重複登記的認證頁面，並透過 `auth::Pages::check_routes` 檢查標記的 GET 路由。重設密碼連結需要 `{token}`，電子郵件驗證連結需要 `{id}` 和 `{hash}`。路由登記後，擴充套件可從容器解析 `auth::Pages`。

使用原生使用者提供器時，路由登記後可從容器解析 `auth::Registry`，呼叫 `registry.definition::<Member>()` 取得工作階段定義。使用者型別不符會回傳錯誤。`registry.pages` 包含已標記的頁面。

`model::Users<User>` 為衍生 `Authenticatable` 的模型實作 `auth::UserProvider`。登入時按 `email` 或標記 `#[auth(username)]` 的欄位查詢。密碼與電子郵件驗證更新會執行模型掛鉤，記住登入權杖只寫入權杖欄位。需要明確建立舊提供器時使用 `auth::EloquentUserProvider::new`。

在 `handle` 同時標記 `#[auth(username)]` 和 `#[column("login_name")]` 時，登入查詢使用 `login_name`，表單錯誤仍指向 `handle`。認證 ID 型別必須與模型主鍵型別一致。衍生巨集也會讀取主鍵、電子郵件、密碼和記住登入權杖的欄位對應。

回傳 `Err(auth::unauthenticated())` 拒絕訪客。瀏覽器可重新導向已登記的登入頁面，JSON 請求回傳 401。`auth::signed(&encrypter, bytes, signature)` 使用目前及歷史金鑰驗證完整的十六進位 HMAC-SHA256 簽章。

工作階段與記住登入 Cookie 的指紋使用目前的應用程式金鑰簽發。輪替期間請將舊金鑰保留在 `app.previous_keys`。使用舊版無金鑰 Cookie 摘要或直接以 base64 設定文字計算指紋的使用者需要重新登入。

工作階段使用者不存在時，守衛不會使用記住登入 Cookie 切換至其他帳號。變更密碼前，Cookie 必須符合目前使用者、權杖與指紋；變更後原權杖仍有效才會續簽。

`auth::UserProvider` 和 `auth::Provider<U>` 回傳 `openrust::Result`。查無使用者時回傳 `Ok(None)`，儲存錯誤用 `?` 傳遞。工作階段使用者只需實作 `auth::Authenticatable`，識別碼可以是字串、整數、JSON 陣列或物件。複合識別碼請手動實作 `auth::Authenticatable`，保持序列化結果穩定。`Passwords<U>` 和 `EmailVerification<U>` 不再要求另行實作舊使用者契約；啟用電子郵件驗證需衍生 `MustVerifyEmail`。`attempt` 和 `validate` 使用 `LOGIN_FIELD`。僅實作舊契約的使用者改用 `attempt_legacy`、`validate_legacy` 和 `login_legacy`。

```rust
use crate::app::auth::Members;

let builder = builder.with_auth(|auth, _| {
    auth.session::<Members>();
});
```

用 `find` 決定哪些使用者可恢復工作階段，用 `find_for_login` 決定哪些使用者可登入。儲存密碼雜湊時，將傳入使用者的舊憑證作為更新條件，避免較早的請求覆蓋已更新的密碼。工作階段守衛也用該提供器儲存記住登入權杖。

## 讀取型別化使用者 {#retrieving-a-typed-user}

處理器要求使用者已登入時，使用 `Authenticated<User>`。目前的守衛會在處理器執行前解析身分，訪客收到應用程式的未驗證回應。宣告的模型應與守衛回傳的模型一致，型別不符時回傳伺服器錯誤。

```rust
use openrust::{auth::Authenticated, contracts::auth::Authenticatable};
use crate::app::models::User;

async fn profile(Authenticated(user): Authenticated<User>) -> String {
    format!("User {}", user.get_auth_identifier())
}
```

`unique(..., ignore = user)` 使用模型提供者宣告的主鍵。自訂 `UserProvider` 預設使用 `id`，可覆寫 `__id_column()` 指定其他欄位。同型別請求守衛使用該欄位，其他型別的請求身分使用 `id`。

中介層驗證身分後可呼叫 `RequestUser::insert(request.extensions_mut(), user)`。`Authenticated<U>` 與 `Auth<U>` 的唯讀方法共用該請求身分，不建立工作階段。使用者只需實作 `openrust::auth::Authenticatable`。

路由注入與 `Auth::<U>::of(request.parts()).await?` 共用目前請求的守衛控制代碼。持有可變請求時，透過 `request.with_container(auth.id()).await?` 讀取身分。其他請求的部件會被拒絕。

在 OpenRust 的 HTTP 請求中，可用 `AxumParts` 擷取 `Auth<U>`、`EmailVerification<U>` 和 `Passwords<U>`。這些擷取器與原生路由注入共用請求範圍，包括目前工作階段和已符合的驗證路由。

`check_password` 使用模型的 `auth_password()`，訪客和無密碼使用者回傳 false。僅實作動態契約的使用者改用 `check_legacy_password`，保留雜湊驅動程式錯誤。

允許訪客存取時，在目前的請求上呼叫 `request.user_as::<User>(None).await?`，訪客回傳 `None`。傳入守衛名稱可以明確指定守衛。

### 衍生使用者身分 {#deriving-an-authenticatable-user}

在具名結構體上使用 `#[derive(Authenticatable)]`，結構體須包含識別碼、密碼雜湊和記住登入權杖欄位。後兩項可用 `Option` 表示沒有對應憑證。預設讀取 `id`、`password` 和 `remember_token`，可透過 `#[auth(...)]` 指定其他欄位。登入欄位採用 `username` 標記或電子郵件欄位。

該派生同時實作 `openrust::contracts::auth::Authenticatable`。模型為密碼重設、電子郵件驗證或動態屬性自行實作該契約時，加入 `#[auth(manual_contract)]`，即可同時使用型別化派生和明確實作。預設 `User` 採用這種寫法。

```rust
use openrust::{
    auth::{Authenticatable, RememberToken},
    hash::PasswordHash,
};

#[derive(Clone, Authenticatable)]
pub struct Member {
    #[auth(id)]
    pub member_key: String,
    #[auth(username)]
    pub handle: String,
    pub password: Option<PasswordHash>,
    pub remember_token: Option<RememberToken>,
}
```

工作階段守衛產生由 60 個字母或數字組成的記住登入權杖。使用 `model::Users` 時，登出會輪換權杖，使舊的記住登入 Cookie 失效，不修改 `updated_at`。寫入記住登入權杖時不會觸發模型的 `Updating` 或 `Updated` 事件。

使用宣告式使用者模型時，`Auth::update_password` 透過模型更新流程儲存密碼，並依設定寫入 `updated_at`。寫入時檢查舊密碼雜湊和已設定的憑證版本，過期寫入不會觸發 `Updated`。

如果更新掛鉤還原舊密碼雜湊，變更密碼失敗，掛鉤的其他變更也不會寫入。

當 `auth.session_credential_version_attribute` 適用於使用者資料表時，即使模型未宣告該欄，驗證提供者也會讀取它。讀取後、寫入前版本發生變化，即使密碼雜湊不變，本次變更密碼也會遭拒。

`auth_id()` 保留欄位的 Rust 型別。衍生的使用者可由現有請求守衛回傳，並透過 `Authenticated<Member>` 讀取。現有守衛依原格式儲存有號和無號整數，並以文字保存字串、UUID 和 ULID。

型別化守衛的 `auth.id().await?` 回傳 `Option<U::Id>`，保留模型的識別碼型別。需要原本的 `Option<AuthIdentifier>` 回傳值，或使用者只實作動態認證契約時，改用 `auth.identifier().await?`。動態守衛的 `id()` 維持不變。

使用 `auth::USER_ID_KEY`（`_auth.web.id`）讀取 Web 工作階段使用者識別碼。舊的 `login_web` 工作階段不遷移。其他守衛使用 `SessionGuard::storage_key(name)`。`TestResponse` 檢查儲存的工作階段，不將暫時的 `acting_as` 身分視為工作階段登入。

登入身分驗證規則與依使用者限流優先使用請求守衛，其次使用工作階段。限流鍵包含使用者型別和 JSON 識別碼，不同型別的使用者即使 ID 相同也會分別計數。數字限流規則變更鍵名後會重新計數。

## 標記驗證頁面 {#marking-authentication-pages}

標記登入頁與登入後首頁的處理器，並登記各自的 GET 路由。未登入的瀏覽器請求會重新導向標記的登入頁。有工作階段的 GET 請求會保留完整 URL，供 `Redirect::intended` 在登入後返回。預期 JSON 的請求仍會收到未驗證回應。

```rust
use openrust::{auth::page, routing::{Router, RoutingError}};

#[page(login)]
async fn sign_in() -> &'static str {
    "Sign in"
}

#[page(home)]
async fn dashboard() -> &'static str {
    "Dashboard"
}

fn web(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/sign-in", sign_in).middleware_name("guest");
    router.get("/dashboard", dashboard).middleware_name("auth");
    Ok(())
}
```

為登入頁附加 `guest`，已登入的使用者會重新導向標記的首頁。中介層明確設定的重新導向網址仍優先。

如果已連結的套件提供驗證頁面，可在 `with_auth` 中指定它的 Rust crate 名稱，要求裝配其標記的處理器。每個選取的處理器都需要登記 GET 路由。閉包可單獨宣告探索，無須在其中設定工作階段守衛。重複指定同一 crate 只生效一次。

```rust
let builder = builder.with_auth(|auth, _config| {
    auth.discover("account_pages");
});
```

為[重設表單](./passwords.md)使用 `#[auth::page(reset_password)]`，為[電子郵件驗證頁面](./verification.md)使用 `verification_notice` 或 `verify_email`。

## 用型別化守衛登入 {#typed-guard-sign-in}

在非同步處理器中從 `auth::guard` 匯入 `Auth<User>`，使用目前請求選定的守衛。它可以與 `Valid<Login>` 等擁有型表單擷取器組合。

```rust
use openrust::{auth::guard::Auth, hash::Password, prelude::*};
use crate::app::models::User;

#[openrust::input]
#[validate(anyone)]
pub(crate) struct Login {
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

pub(crate) async fn login(auth: Auth<User>, Valid(form): Valid<Login>) -> Result<Redirect, HttpError> {
    auth.attempt(&form.email, &form.password)
        .remember(form.remember)
        .await?;
    Ok(Redirect::to("/dashboard"))
}
```

憑證不符時，`attempt` 會為登入欄位回傳驗證錯誤。`validate` 可查找並驗證使用者，應用程式確認可以登入後再呼叫 `login(&user).await`。使用 `user`、`id`、`check` 讀取身分，使用 `logout` 結束工作階段。需要明確傳入請求實例時，仍可使用 `auth::Auth` 門面。

登入欄位預設為 `email`。可在模型的 `Authenticatable` 實作中覆寫 `username_field`。

透過 `auth.check_password(&password).await?` 核對目前密碼。訪客和未設定密碼的使用者回傳 `false`。需要記錄最近一次確認時，使用[密碼確認流程](#password-confirmation)。

### 變更密碼 {#changing-a-password}

在已驗證的 Web 處理器中呼叫 `update_password`。呼叫前驗證目前密碼和新密碼。守衛更新資料庫雜湊，並輪替目前裝置的工作階段 ID 和 CSRF 權杖，並更新已有的記住登入 Cookie。其他裝置再次送出舊工作階段或舊 Cookie 時失去驗證。此入口依賴 `with_auth` 啟用的工作階段憑證指紋。

資料庫和陣列工作階段儲存會在目前裝置儲存新工作階段後刪除相符的舊工作階段。含有其他守衛登入狀態的紀錄會保留。儲存驅動程式無法主動刪除舊紀錄時，舊憑證仍無法通過指紋驗證。

```rust
use crate::app::models::User;
use openrust::{auth::guard::Auth, hash::Password, http::HttpError, prelude::*};

#[openrust::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn update(auth: Auth<User>, Valid(form): Valid<ChangePassword>) -> Result<Response, HttpError> {
    auth.update_password(&form.password).await?;
    Ok(Response::no_content())
}
```

如果密碼寫入後使用者提供者已查不到該使用者，`update_password` 會傳回登出並使工作階段失效的結果。繼續執行需要登入的操作前，請透過 `auth.check().await?` 確認登入狀態。

## 手動驗證使用者

用應用程式選定的查詢欄位與密碼建立 `Credentials`。`attempt` 驗證憑證，依設定升級密碼雜湊，成功後輪換 Session ID 和 CSRF 權杖。登入處理器可使用 `attempt_throttled`，限流鍵由正規化帳號與可信用戶端位址產生。限流器原子記帳，達到上限回傳帶有 `Retry-After` 的 429，驗證通過後清除計數。

```rust
use openrust::{
    auth::{AuthResult, Credentials},
    http::Request,
    support::facades::Auth,
};

async fn sign_in(
    request: &mut Request,
    credentials: &Credentials,
    throttle_key: &str,
    remember: bool,
) -> AuthResult<bool> {
    Auth::session_guard(request, None)?
        .attempt_throttled(credentials, remember, throttle_key, 5, 60)
        .await
}
```

## 記住使用者與登出

將 remember 參數設為 `true` 會簽發加密、HTTP-only 的 Cookie。Guard 使用持久化 remember 權杖和目前密碼雜湊的指紋恢復工作階段。`logout` 清除目前 Guard 並輪換權杖。若應用程式還需捨棄整個工作階段並輪換 CSRF 權杖，使用 `logout_and_invalidate`。

透過型別化模型欄位讀寫記住登入權杖時，可使用 `auth::RememberToken`。這個型別以文字繫結，除錯輸出隱藏內容。讀取資料庫回傳值時使用 `RememberToken::try_from(value)`。

## HTTP Basic 驗證 {#http-basic-authentication}

在 Web 路由上使用 `auth.basic`，透過工作階段 Guard 驗證。預設以 `email` 尋找使用者。可用 `auth.basic:web,username` 指定 Guard 和查找欄位。憑證缺少或無效時，回應為 HTTP 401，並附上 `WWW-Authenticate: Basic`。已有效的工作階段也可通過中介軟體。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register_basic_routes() -> Result<(), RoutingError> {
    Route::get_with("/profile", || view("profile", ()), |route| {
        route.middleware_name("auth.basic");
        Ok(())
    })?;
    Route::get_with("/profile/by-name", || view("profile", ()), |route| {
        route.middleware_name("auth.basic:web,username");
        Ok(())
    })
}
```

在 API 處理常式中呼叫 `Auth::once_basic(request, "email", &[]).await?` 可以只驗證目前請求。請透過 HTTPS 傳送 Basic 憑證。

## 驗證事件 {#authentication-events}

憑證驗證開始時，應用程式派發 `Attempting`，提供者驗證通過後派發 `Validated`。工作階段登入依序派發 `Login` 和 `Authenticated`。讀取現有工作階段派發 `Authenticated`，透過 remember Cookie 恢復工作階段時派發帶有 `remember = true` 的 `Login`。嘗試失敗時派發 `Failed`，其中可能包含提供者找到的使用者。`Logout` 和 `CurrentDeviceLogout` 分別表示一般登出和目前裝置登出。

`Attempting` 和 `Failed` 的同步監聽器可透過 `credentials(context)` 借用憑證。請避免將密碼寫入日誌。`Validated` 監聽器可透過 `user::<T>(context)` 借用具型別的使用者。

登入觸發限流時，`Lockout` 會帶有 Guard 名稱和重試等待時間。同步監聽器可透過 `request(context)` 借用請求中繼資料。

```rust
use std::sync::Arc;

use openrust::{
    auth::events::{Lockout, Login},
    contracts::events::{Dispatcher as _, Event},
    events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
};

fn record_auth_event<'a>(
    event: &'a dyn Event,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        if let Some(login) = event.downcast_ref::<Login>() {
            eprintln!("login guard={} remember={}", login.guard, login.remember);
        } else if let Some(lockout) = event.downcast_ref::<Lockout>() {
            eprintln!("lockout guard={} retry_after={}", lockout.guard, lockout.retry_after);
        }
        Ok(None)
    })
}

fn register_auth_events(dispatcher: &Dispatcher) -> EventResult<()> {
    dispatcher.listen("Login", Arc::new(record_auth_event), Delivery::Sync)?;
    dispatcher.listen("Lockout", Arc::new(record_auth_event), Delivery::Sync)
}
```

## 使其他裝置的工作階段失效 {#invalidating-sessions-on-other-devices}

在需要執行工作階段失效的路由中，將 `auth.session` 放在 `auth` 之後。在已驗證的 Web 處理常式中驗證請求，再呼叫 `Auth::logout_other_devices(request, password).await?`。Guard 檢查目前密碼、更新已儲存的雜湊，視需要更新目前裝置的 remember Cookie，並派發 `OtherDeviceLogout`。仍帶有舊指紋的工作階段下次造訪受保護的路由時會被拒絕。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register_account_routes() -> Result<(), RoutingError> {
    Route::get_with("/account", || view("account", ()), |route| {
        route.middleware_name("auth").middleware_name("auth.session");
        Ok(())
    })
}
```

## 密碼確認 {#password-confirmation}

在敏感的 Web 路由上，將 `password.confirm` 放在 `auth` 之後。中介軟體使用 `auth.password_timeout`，單位為秒，預設 10,800。可用 `password.confirm:password.confirm,300` 覆寫確認路由與期限。需要確認時，瀏覽器會重新導向命名路由，並將原始目的地儲存在工作階段。JSON 請求會收到 HTTP 423。

密碼確認表單透過受 CSRF 保護的 POST 送出。`Auth::confirm_password` 透過使用者提供者驗證目前帳號密碼，並記錄成功確認。自行驗證密碼後，也可呼叫 `request.session_mut()?.password_confirmed()?` 記錄確認。

```rust
use openrust::{
    auth::Auth,
    http::{HttpError, HttpFuture, Request, Response, StatusCode, abort},
    routing::{RouteGroup, RoutingError},
    support::facades::{Redirect, Route},
    view::view,
};

fn confirm(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let password = request.input(Some("password")).await?;
        let password = password.as_ref().and_then(serde_json::Value::as_str)
            .ok_or(HttpError::InvalidRequest)?;
        if !Auth::confirm_password(request, password).await? {
            return Err(abort(StatusCode::UNPROCESSABLE_ENTITY, "Invalid password.", Default::default()));
        }
        Ok(Redirect::intended(request, "/settings", Default::default())?.into())
    })
}

fn register_password_routes() -> Result<(), RoutingError> {
    Route::get_with("/confirm-password", || view("auth.confirm-password", ()), |route| {
        route.name("password.confirm").middleware_name("auth");
        Ok(())
    })?;
    Route::group(
        RouteGroup::new().middleware_name("auth").middleware_name("throttle:6,1"),
        |router| {
            router.post("/confirm-password", confirm);
            Ok(())
        },
    )?;
    Route::get_with("/settings", || view("settings", ()), |route| {
        route.middleware_name("auth").middleware_name("password.confirm");
        Ok(())
    })
}
```

## 自訂 Guard 和提供器

驗證模型在 `config/auth.rs` 的 `auth.providers` 中選擇。`openrust::auth::model!` 對應 PHP 的模型類別參照：回傳類別名稱，並保留編譯後的型別工廠。`AppServiceProvider` 和 `bootstrap/app.rs` 無須註冊模型：

```rust
let user = openrust::auth::model!(crate::app::models::User);
let admin = openrust::auth::model!(crate::app::models::Admin);

let providers = serde_json::json!({
    "users": {"driver": "eloquent", "model": user},
    "admins": {"driver": "eloquent", "model": admin},
});
```

使用前在應用程式的模型模組中宣告 `Admin`。新增模型類別參照後須重新建置；`AUTH_MODEL` 可選擇已參照且編譯的模型，未知類別名稱在解析 Eloquent 提供器時失敗。即使設定快取略過載入函式，連結器仍保留型別工廠。框架按需解析工廠，不查詢使用者資料表，可變驗證狀態按應用程式隔離。可用第二個參數指定穩定別名，例如 `model!(Admin, "app::models::Admin")`。`AuthManager::register_model` 保留為明確的執行階段擴充入口。也可為 `database` 提供器設定資料表與欄位；用 `provider` 註冊提供器，用 `via_request` 註冊無狀態請求解析器。內建 `token` Guard 讀取 Bearer 標頭，支援將權杖雜湊後再查詢資料庫。

權杖 Guard 透過 Eloquent 提供器讀取 `storage_key` 指定的欄位，包括使用者模型未宣告的欄位。預設欄位為 `api_token`。提供器在序列化已驗證的模型時隱藏該欄位。

讀寫分離時，權杖 Guard 使用內建資料庫或 Eloquent 提供器從寫入端讀取憑證，避免落後的副本繼續接受已撤銷的權杖。Sanctum 也從寫入端載入權杖所屬使用者。自訂提供器自行選擇讀取連線。

對於透過 `AuthManager::register_model` 註冊的身分，`manager.user_morph_class(user)?` 回傳真實 Eloquent 多型識別，遵循模型連線及自訂 `get_morph_class`。此 Rust 適配入口保留多型對應錯誤，未註冊身分回傳 `None`；非模型操作者應明確設定，不猜測資料表或型別名稱。

同步回呼可用 `manager.resolved_user(None)` 或 `Auth::resolved_user(None)?` 讀取目前 HTTP 請求中已解析的身分，無需啟用日誌監聽。`None` 遵循 `should_use` 和預設 Guard，`Some("web")` 明確選擇指定 Guard。這些 Rust 適配入口不會觸發非同步驗證或查詢使用者提供器；尚未解析、訪客或處於所屬請求作用域之外時回傳 `None`。需要惰性驗證的回呼應先在非同步中介軟體中解析 Guard。

### 型別化請求守衛 {#typed-request-guards}

將可變請求傳給 `auth::user_id(request).await?`，可取得目前使用者的 JSON 識別碼和主鍵欄名，訪客回傳 `None`。請求守衛優先。僅當其使用者型別與工作階段模型相同時，才沿用該模型的主鍵欄，否則使用 `id`。唯一性規則 `ignore_user()` 使用相同身分。

在容器服務上實作 `auth::guard::RequestGuard`，並為目標路由掛上 `Authenticate::via::<G>()`。守衛可以透過請求標頭查詢目前身分。同一次請求中，相同使用者型別成功解析一次後會重複使用該身分。 非同步守衛使用 `&mut Request` 借用，因為串流請求正文未實作 `Sync`。

無需指定模型時，用 `request.authenticated().await?` 判斷登入狀態。它和 `#[validate(authenticated)]` 優先識別請求守衛的身分。未指定守衛的 `current_password` 只核對此身分的密碼；即使工作階段使用者有密碼，請求身分沒有密碼時也會驗證失敗。數字限流按模型型別與 ID 區分請求身分。

```rust
use std::sync::Arc;

use openrust::{
    auth::{Authenticate, Authenticated, guard::RequestGuard},
    container::{Inject, singleton},
    http::Request,
    routing::RoutingError,
    support::facades::Route,
};

use crate::app::{models::ApiAccount, services::ApiKeyStore};

#[singleton]
pub struct ApiKeys {
    #[inject]
    keys: Inject<ApiKeyStore>,
}

impl RequestGuard for ApiKeys {
    type User = ApiAccount;

    async fn user(&self, request: &Request) -> openrust::Result<Option<ApiAccount>> {
        let Some(key) = request.bearer_token() else {
            return Ok(None);
        };
        Ok(self.keys.find(key).await?)
    }
}

async fn current(Authenticated(account): Authenticated<ApiAccount>) -> String {
    account.id.clone()
}

pub fn register() -> Result<(), RoutingError> {
    Route::get("/key-account", current)?
        .middleware(Arc::new(Authenticate::via::<ApiKeys>()))?;
    Ok(())
}
```

`Authenticated<ApiAccount>`、`Auth<ApiAccount>` 和 `Request::user_as::<ApiAccount>(None)` 都可讀取路由身分。明確指定守衛名稱時仍讀取該設定守衛。工作階段操作需要為相同使用者型別設定工作階段守衛。既有具名請求守衛仍透過 `AuthManager::via_request` 註冊。

## 請求認證快取 {#request-auth-cache}

身分變更提交後，可以清理已解析的 Guard，再重新取得目前使用者：

```rust
use openrust::support::facades::Auth;

Auth::forget_guards(request)?;
let current = Auth::user(request).await?;
```

此入口對應固定基線的 `AuthManager::forgetGuards`。Rust 將快取放在傳入請求中，保留 `should_use` 選擇、應用預設驅動及正在解析的重入保護；已快取的使用者或訪客會按需重新解析，不影響其他請求或應用。也可直接呼叫 `AuthManager::forget_guards`。此操作本身不會退出工作階段、輪換 CSRF／Cookie 或撤銷權杖；帳戶 Action 明確完成這些變更後再清理快取。

`Auth::has_resolved_guards(request)` 檢查驗證管理器是否已為目前請求建構守衛。守衛建構成功後即傳回 `true`，呼叫 `forget_guards` 後恢復為 `false`。也可直接透過 `AuthManager` 檢查。

使用型別化的 `UserResolver` 呼叫 `Auth::resolve_users_using` 或 `AuthManager::resolve_users_using`，可註冊應用程式共用的使用者解析回呼。Request 和 Gate 共用此回呼，請求借給容器時也可非同步注入 `dyn Authenticatable`。回呼接收目前的可變請求與指定守衛。Request 優先使用本請求設定的回呼，`should_use` 為目前請求恢復以守衛解析身分。
