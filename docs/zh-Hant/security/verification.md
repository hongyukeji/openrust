# 信箱驗證

## 衍生電子郵件驗證 {#deriving-email-verification}

在具體使用者型別上衍生 `MustVerifyEmail`，預設讀取 `email` 和 `email_verified_at`。其他欄位名稱可加 `#[auth(email)]` 或 `#[auth(email_verified_at)]`。驗證狀態可以是布林值、可選時間戳記、當地日期時間或含時區日期時間。

```rust
use openrust::{
    auth::{Authenticatable, MustVerifyEmail, RememberToken},
    hash::PasswordHash,
    time::Timestamp,
};

#[derive(Clone, Authenticatable, MustVerifyEmail)]
pub struct Member {
    pub id: u64,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    pub password: Option<PasswordHash>,
    pub remember_token: Option<RememberToken>,
}
```

為路由附加 `RequireVerifiedEmail` 以檢查衍生的狀態。已登入但尚未通過驗證的使用者在存取 HTML 時會前往標記的提示頁。預期 JSON 或應用程式未標記提示頁時回傳 403。訪客採用正常的未驗證回應。

## 型別化驗證連結 {#typed-verification-links}

已登入使用者開啟含重複 `signature` 或 `expires` 參數的連結時，處理器回傳 403，不會呼叫提供者寫入驗證狀態。轉寄連結時請保留原始簽章查詢字串。

`EmailVerification<U>` 使用 `auth::id_string(&user.auth_id())` 產生並核對連結中的使用者識別碼。字串保留原文，其他識別碼採用 JSON 表示。若自訂使用者的舊認證識別碼與此結果不同，請重新傳送驗證連結。

在 `web` 路由群組的處理器中接收 `EmailVerification<Member>`。將傳送處理器註冊為有速率限制的 POST 路由，將標記的處理器註冊為含有 `{id}` 和 `{hash}` 的 GET 路由。實作 `From<&Member> for Address` 指定收件者。

型別化工作階段使用者派生 `MustVerifyEmail` 後，HTTP 啟動前必須註冊 `verify_email` 頁面。僅為支援電子郵件驗證的型別化工作階段使用者標記驗證頁面。設定頁面期間，獨立 Artisan 命令仍可執行。

```rust
use openrust::{
    auth::{EmailVerification, guard::Auth, page},
    http::{HttpError, Response},
    mail::Address,
};

use crate::app::models::Member;

impl From<&Member> for Address {
    fn from(member: &Member) -> Self {
        member.email.as_str().into()
    }
}

pub async fn send_verification(
    auth: Auth<Member>,
    verification: EmailVerification<Member>,
) -> Result<Response, HttpError> {
    let member = auth.user().await?.ok_or(HttpError::Unauthenticated)?;
    verification.send_link(&member).await?;
    Ok(Response::no_content())
}

#[page(verify_email)]
pub async fn verify_email(
    verification: EmailVerification<Member>,
) -> Result<Response, HttpError> {
    verification.verify().await?;
    Ok(Response::no_content())
}
```

`url(&member)` 產生有效期限為 60 分鐘的絕對簽章連結。`send_link(&member)` 透過預設佇列傳送 `VerificationEmail`，已驗證的使用者不會收到郵件。驗證處理器自行檢查簽章。未簽署、被更改或已過期的連結回傳 403。身分或原電子郵件地址不相符時回傳 `InvalidVerificationLink`，狀態碼為 403。訪客遵循應用程式的未認證回應。

在型別化工作階段提供者中實作 `UserProvider::mark_email_as_verified`。寫入時同時比對使用者識別碼、目前電子郵件地址的精確值和未驗證狀態。處理器重新讀取並回傳持久化後的使用者。重複開啟有效連結會保留現有狀態。型別化流程直接呼叫提供者，下方舊流程由請求物件分派 `Verified`。

### 自訂驗證郵件視圖 {#typed-verification-email-view}

型別化 `VerificationEmail` 透過郵件元件渲染 `auth::verify-email`。建立 `resources/views/vendor/auth/verify-email.blade.html` 可同時自訂 HTML 和純文字郵件。視圖接收 `$url` 和 `$minutes`。

```blade
<x-mail::message>
Custom verification, {{ $minutes }} minutes.

<x-mail::button :url="$url">Confirm email</x-mail::button>
</x-mail::message>
```

## 驗證路由

使用現有通知監聽器時，認證使用者透過 `Authenticatable` 提供 `contracts::auth::MustVerifyEmail`。派送 `Registered` 時，框架會對具備該能力且尚未驗證的使用者傳送通知。

用 `#[auth::page(verification_notice)]` 標記提示頁處理器，用 `#[auth::page(verify_email)]` 標記簽章連結處理器。為兩者登記 GET 路由，並為簽章路由宣告 `{id}` 和 `{hash}`，附加 `auth` 和 `signed`。應用程式也可以沿用具名路由 `verification.notice` 和 `verification.verify`。在連結處理器中載入目前登入帳號的可變模型，再呼叫 `fulfill`。

```rust
use openrust::{
    contracts::auth::MustVerifyEmail,
    foundation::auth::EmailVerificationRequest,
    http::{HttpError, Request},
};

pub async fn verify(
    request: &mut Request,
    user: &mut dyn MustVerifyEmail,
) -> Result<(), HttpError> {
    EmailVerificationRequest::fulfill(request, user).await
}
```

驗證請求核對目前登入的使用者和目前的信箱摘要。首次驗證會儲存時間並派送 `Verified`。重複開啟有效連結時，時間與事件次數維持不變。連結有效期取 `auth.verification.expire`，預設 60 分鐘。

<span id="verification-after-email-change"></span>

驗證連結只適用於目前信箱的精確拼法，包括大小寫。應用程式更換信箱時，應在同一次資料庫更新中清除 `email_verified_at`，並傳送新連結。儲存驗證狀態時，應以目前信箱和未設定的驗證時間作為更新條件。用 `where_exact_text` 比對信箱可避免定序影響。並行請求中只有寫入時間戳記的一次會派送 `Verified`。

預設 `User` 將條件更新委託給 `openrust::auth::email_verification::set_verification`，傳入模型及電子郵件、驗證時間與更新時間的欄位名稱。此方法使用模型的連線與資料表，比對主鍵及精確電子郵件，成功寫入後才同步記憶體屬性。狀態已符合目標或電子郵件過時時回傳 `false`，資料庫錯誤繼續向上傳遞。宣告式模型驗證電子郵件時執行更新掛鉤，寫入成功才派送 `Updated`。撤銷驗證仍不派送模型事件。`Verified` 事件仍由 `EmailVerificationRequest::fulfill` 負責派送。

如果更新掛鉤更換電子郵件或清空驗證時間，驗證回傳 `false`，本次變更均不寫入。

<span id="default-email-verification-mail"></span>

預設驗證郵件提供本地化按鈕，純文字版本包含暫時簽署的連結。

### 自訂驗證郵件 {#custom-verification-email}

在服務提供者的啟動方法中，用 `VerifyEmail::to_mail_using` 替換郵件內容。回呼接收使用者和已產生的連結。可透過 `VerifyEmail::create_url_using` 在算繪郵件前提供其他連結。目標路由使用簽署中介軟體時，應產生相應的簽署 URL。

```rust
use openrust::{
    auth::{AuthResult, notifications::VerifyEmail},
    notifications::messages::{MailDelivery, MailMessage},
};

fn customize_verification_mail() -> AuthResult<()> {
    VerifyEmail::to_mail_using(|_, url| {
        Ok(MailDelivery::Message(Box::new(
            MailMessage::new()
                .subject("Confirm your email")
                .action("Verify email", url),
        )))
    })
}
```

## 重送和保護路由

將重送入口命名為 `verification.send`，使用 `auth` 和 `throttle:6,1`，對尚未驗證的使用者呼叫 `send_email_verification_notification`。

使用 `verified` 保護路由。未驗證使用者請求 HTML 時重新導向標記的提示頁，JSON 請求回傳 403。有工作階段時，中介層會保留 GET 請求的網址。可用 `verified:your.route` 指定其他提示頁。
