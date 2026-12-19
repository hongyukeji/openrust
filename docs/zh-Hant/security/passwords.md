# 密碼重設

在處理器中注入 `openrust::auth::Passwords<User>`，使用者型別須與 `web` 工作階段守衛一致。預設 Eloquent 提供者在重設時從主資料庫讀取使用者。自訂型別化提供者的登入欄位不是電子郵件時須實作 `find_by_email`。

為含 `{token}` 的 GET 頁面標記 `#[auth::page(reset_password)]` 後呼叫 `send_reset_link(email)`。骨架已為 `openrust::mail::Address` 實作 `From<&User>`。透過 `send_reset_link_with(email, send)` 自行投遞時，不需要標記頁面或轉換郵件地址。

預設快取須支援鎖。未知信箱和 60 秒內的重複請求均回傳成功但不投遞。`validate(email, token)` 不消耗連結，`reset(email, token, &password)` 在寫入密碼前消耗權杖。請求有工作階段時，其他工作階段的清理安排在儲存後執行。

支援主動清理的工作階段驅動程式只刪除使用者與舊憑證指紋均相符的其他工作階段。缺少指紋或同時登入其他守衛的工作階段會保留。不能僅靠主動清理保證所有驅動程式上的舊工作階段失效。

`openrust::auth::ResetPasswordEmail` 包含重設連結和權杖，預設郵件檢視顯示 60 分鐘有效期限。可用 `resources/views/vendor/auth/reset-password.blade.html` 覆寫檢視，使用 `$url` 和 `$minutes`。單獨寄送郵件不會簽發或驗證權杖。

## 請求密碼重設連結

註冊接收重設請求和呈現表單的路由。為表單處理器加上 `#[auth::page(reset_password)]`，並在路由中宣告 `{token}`。連結的查詢字串包含電子郵件地址。應用程式也可以沿用具名路由 `password.reset`。密碼代理透過設定的提供器查找使用者，使用者透過 `Authenticatable` 提供 `CanResetPassword` 能力。

只提交電子郵件憑據時，密碼代理透過 `UserProvider::find_by_email` 查找使用者。使用電子郵件登入的型別化提供器可沿用預設實作。使用使用者名稱登入的提供器需要實作電子郵件查找。Eloquent 使用者模型可使用 `email` 欄位，或用 `#[auth(email)]` 標記自訂電子郵件欄位。包含多個欄位的憑據查找仍會套用所有篩選條件。

```rust
use openrust::{
    auth::{AuthResult, Credentials, passwords::PasswordResetStatus},
    database::Value,
    support::facades::Password,
};

pub async fn request_reset(email: &str) -> AuthResult<PasswordResetStatus> {
    let credentials = Credentials::new([("email", Value::from(email))], "");
    Password::send_reset_link(&credentials, None).await
}
```

預設使用者透過 `ResetPassword` 傳送連結。可在 `send_reset_link` 的第二個參數傳入自訂傳送回呼。透過回傳狀態的 `as_str()` 取得翻譯鍵。代理對請求連結和未成功的重設套用設定的最短回應時間。

<span id="default-password-reset-email"></span>

預設重設郵件包含本地化按鈕、純文字連結及有效期限說明。說明按 `auth.defaults.passwords` 選擇的預設代理讀取 `auth.passwords.<broker>.expire`，單位為分鐘。

### 自訂重設郵件 {#custom-reset-email}

在服務提供者的啟動方法中，透過 `ResetPassword::create_url_using` 自訂連結，或透過 `ResetPassword::to_mail_using` 替換郵件內容。兩個回呼均接收使用者與重設權杖。自訂郵件回呼負責建立連結。預設使用者透過 `send_to` 傳送，將使用者傳給回呼。

```rust
use openrust::{
    auth::{AuthResult, notifications::ResetPassword},
    notifications::messages::{MailDelivery, MailMessage},
};

fn customize_reset_mail() -> AuthResult<()> {
    ResetPassword::to_mail_using(|user, token| {
        let url = ResetPassword::new(token).url(user.get_email_for_password_reset())?;
        Ok(MailDelivery::Message(Box::new(
            MailMessage::new()
                .subject("Reset your account password")
                .action("Change password", url),
        )))
    })
}
```

## 重設密碼

應用程式先驗證新密碼和確認欄位，再向 `Password::reset` 傳入查找憑證、權杖、新密碼和持久化回呼。回呼負責雜湊並儲存新密碼、輪替記住我權杖，並可派送 `PasswordReset`。寫入成功後回傳成功。

儲存庫在回呼前保留權杖，使並行請求無法重複使用。回呼成功後刪除保留，失敗時釋放仍屬於這次請求的保留。回呼中斷後，保留可能持續到權杖過期或使用者重新申請連結。

## 權杖儲存

資料庫權杖依 `CanResetPassword::get_email_for_password_reset` 回傳的電子郵件地址逐字比對。若業務忽略大小寫，請在使用者提供者中統一回傳已儲存的標準地址。如果唯一索引將兩個不同地址視為相同，儲存庫會拒絕覆寫既有權杖。

用 `Password::broker(Some("users"))` 選擇代理，或設定 `auth.defaults.passwords`。預設資料表為 `password_reset_tokens`。`expire` 的單位為分鐘，`throttle` 的單位為秒。多執行個體使用快取權杖時，設定 `cache` 驅動和共用儲存。可執行 `./artisan auth:clear-resets` 清除過期的資料庫權杖，命令接受選用的代理名稱。

在同一資料庫的其他已授權密碼變更流程中，可在變更密碼的交易內呼叫 `openrust::auth::passwords::DatabaseTokenRepository::revoke_pending(&mut tx, "password_reset_tokens", email).await?`。傳入實際設定的資料表名稱和正規化的重設信箱。沒有權杖或已撤銷待用權杖時回傳 `true`；回傳 `false` 或發生錯誤時應復原整筆交易。已領取的權杖由進行中的重設流程使用。請勿在密碼重設服務自身的回呼中呼叫此方法，也不適用於快取權杖。
