# 簡訊

在應用 `Cargo.toml` 的 `[features].default` 中加入 `"sms"`，或透過 `./artisan install:init` 選裝簡訊。完整安裝 `./artisan install:full` 已包含此擴充。擴充自行載入簡訊設定並註冊通知管道與 Worker 處理器。佇列連線和投遞快取可獨立設定。

應用程式與 Worker 都需啟用 `sms`。關閉時骨架略過簡訊設定，框架不註冊傳送驅動程式與簡訊任務處理器。佇列和快取分別選擇驅動程式，單機使用資料庫佇列與檔案快取即可，無需 Redis 或簡訊專用資料表。

`SMS_SENDER` 優先於 `SMS_DRIVER`，均未設定時使用 `log`。啟動時在本機檢查預設設定、驅動程式註冊和佇列設定。設定無效時回傳 `openrust::foundation::StartupError::Sms`。

透過原生 `openrust_sms::sms` 模組使用應用的預設或具名簡訊設定傳送訊息。收件號碼須帶 `+` 和國家代碼，傳送時會移除空格、連字號、點和括號。

```rust
use openrust_sms::sms::{self, Message};

let result = sms::to("+1 (555) 555-0123")
    .sender("log")
    .send(Message::new("Your order shipped."))
    .await?;
```

`SentSms::id()` 回傳可用的供應商訊息 ID。`Message::from` 可為 Telnyx、Twilio、Vonage 及支援此功能的自訂驅動程式設定單則訊息的傳送方。日誌驅動程式在本機記錄投遞，要求設定層級傳送方的供應商會拒絕逐則覆寫。

原生傳送器支援逐則指定傳送方時，`Message::from` 優先於具名設定的 `from` 及全域 `SMS_FROM`。傳送方在實際傳送或佇列派發時確定，等待這兩個操作均需要應用上下文。

透過 `queue` 將加密的文字簡訊派發給 Worker。使用 `SMS_QUEUE_CONNECTION` 與 `SMS_QUEUE` 設定簡訊預設佇列，也可在待派發簡訊上覆寫。目前資料庫交易提交後才派發簡訊。

```rust
use openrust::time::ToSpan;
use openrust_sms::sms;

sms::to("+15555550123")
    .queue("Your order shipped.")
    .on_connection("database")
    .on_queue("messages")
    .delay(5.minutes())
    .await?;
```

測試中持有 `sms::fake()` 可記錄目前應用的原生簡訊傳送和佇列派發。佇列訊息在交易提交後才計入記錄。

```rust
let fake = sms::fake();
sms::to("+15555550123").send("Example message").await?;
fake.assert_sent_where(|message| message.to() == "+15555550123");
```

統一簡訊 API 使用與[檔案儲存](filesystem.md)相同的具名驅動程式設計。`Storage::disk` 依名稱選擇由已註冊驅動程式支援的磁碟，`Sms::driver` 同樣依名稱選擇由已註冊供應商驅動程式支援的簡訊設定。多個設定可共用同一個驅動程式，並各自指定參數。

應用在 `sms` 設定區段中提供預設的 `log` 設定。自訂設定載入器替換簡訊設定時，必須提供 `default` 及 `drivers` 下對應的具名設定；缺少設定會回傳錯誤。

## 驅動程式生命週期 {#sms-driver-lifecycle}

`SmsManager` 沿用具名驅動程式模式。同一應用程式首次解析設定時建立驅動程式，後續呼叫重用該驅動程式及對應範本設定；不同設定、不同應用程式各自獨立。呼叫 `default_driver` 或預設傳送方法時讀取目前預設設定名稱。

更新設定或註冊替換工廠後，清除已解析驅動程式，再重新取得：

```rust
Sms::forget_drivers()?;
let sender = Sms::driver("aliyun")?;
```

`Sms::get_default_driver()` 回傳目前預設設定名稱，不建立驅動程式。`forget_drivers` 影響之後的解析，已持有的 `SmsSender` 保留原驅動程式和設定。驅動程式建立失敗後可以重試。常駐 Worker 修改設定後，視需要重新產生設定快取並重新啟動 Worker。

## 內建供應商

在應用程式環境中透過 `SMS_SENDER` 選擇預設設定，並為應用程式與 Worker 設定該供應商的憑證。內建和自訂供應商都使用同一個 `Sms::driver` 入口。

| 設定 | 支援的內容 | 環境變數 |
| --- | --- | --- |
| `log`（預設） | 純文字和範本。應用程式日誌記錄號碼末四碼和訊息類型。 | 無 |
| `telnyx` | 文字 | `TELNYX_KEY` 或 `TELNYX_API_KEY`，`SMS_FROM` 或 `TELNYX_MESSAGING_PROFILE_ID` |
| `vonage` | 純文字 | `SMS_VONAGE_API_KEY`、`SMS_VONAGE_API_SECRET`、`SMS_VONAGE_FROM` |
| `twilio` | 純文字與廠商審核範本，範本使用具名變數 | `SMS_TWILIO_ACCOUNT_SID`、`SMS_TWILIO_API_KEY_SID`、`SMS_TWILIO_API_KEY_SECRET`，以及 `SMS_TWILIO_FROM` 或 `SMS_TWILIO_MESSAGING_SERVICE_SID` |
| `aliyun` | 中國內地審核範本，以及透過 SendMessageToGlobe 傳送國際純文字 | `SMS_ALIYUN_ACCESS_KEY_ID`, `SMS_ALIYUN_ACCESS_KEY_SECRET`. 內地範本用 `SMS_ALIYUN_SIGN_NAME`。國際文字可設定 `SMS_ALIYUN_SENDER_ID` 和 `SMS_ALIYUN_MESSAGE_TYPE`（`OTP`、`NOTIFY`、`MKT`）。 |
| `tencent` | 廠商審核範本，使用依序排列的變數 | `SMS_TENCENT_SECRET_ID`、`SMS_TENCENT_SECRET_KEY`、`SMS_TENCENT_SDK_APP_ID`、視需要設定 `SMS_TENCENT_SIGN_NAME`，以及 `SMS_TENCENT_REGION`（預設 `ap-guangzhou`） |
| `smsbao` | 內地和國際文字 | `SMS_SMSBAO_USERNAME`, `SMS_SMSBAO_API_KEY` |
| `yunpian` | 內地文字或具名範本，以及國際文字 | `SMS_YUNPIAN_API_KEY` |

## 傳送簡訊

日常傳送使用預設設定。需要指定供應商或帳號時，可以直接傳入設定名稱。

```rust
use openrust_sms::Sms;

Sms::send_text("+85255550123", "Your order has shipped.").await?;

Sms::driver("aliyun")?
    .send_template("+8613800138000", "login_code", [("code", "123456")])
    .await?;
assert_eq!(receipt["accepted"], true);
```

預設的 `log` 驅動程式記錄訊息類型和號碼末四碼。需要實際傳送時，將 `SMS_SENDER` 設為對應的供應商或具名設定。

## 設定

### 開發環境使用 log

省略 `SMS_SENDER` 或設為 `log`。以下呼叫只記錄訊息類型和號碼末四碼，無需聯絡簡訊供應商。

```dotenv
SMS_SENDER=log
```

```rust
Sms::send_text("+8613800138000", "本機簡訊測試").await?;
```

### 阿里雲同時傳送內地和國際簡訊

使用阿里雲時，設定 `SMS_SENDER=aliyun`，填寫 `SMS_ALIYUN_ACCESS_KEY_ID` 和 `SMS_ALIYUN_ACCESS_KEY_SECRET`。內地範本需要 `SMS_ALIYUN_SIGN_NAME`，國際文字則依目標市場要求填寫 `SMS_ALIYUN_SENDER_ID`。省略 `SMS_ALIYUN_MARKET` 時，同一設定可向兩個市場傳送，驅動程式會依收件號碼選擇介面和端點。國際及港澳台號碼使用 `+` 和國家或地區區碼。

自動選擇市場時，內地號碼也要加上 `+` 和國家或地區區碼。只有將設定限制為 `mainland` 時，才接受 11 位內地本地手機號碼。

在設定的 `templates` 下將業務範本名稱對應到供應商範本 ID。騰訊雲等依序接收變數的介面，也可以透過 `id` 和 `parameter_order` 將具名變數轉換為廠商要求的順序。各市場獨有的參數放在 `markets.mainland` 或 `markets.international` 下，共用憑證填在設定外層。

下例為現有 `aliyun` 設定的補充欄位。使用自訂端點時才需設定 `SMS_ALIYUN_GLOBAL_ENDPOINT`。如果某個市場使用獨立帳號，可在對應的市場下覆寫兩個憑證欄位。

```rust
"templates": {
    "login_code": "SMS_123",
},
"markets": {
    "international": {
        "endpoint": get(env, "SMS_ALIYUN_GLOBAL_ENDPOINT", Value::Null)?,
    },
},
```

驅動程式會在發出請求前檢查訊息類型。阿里雲內地簡訊需要通過審核的簽名和範本，此處接入的國際介面接受純文字。業務已持有供應商範本 ID 時，可用 `SmsMessage::template` 建立訊息並呼叫驅動程式的 `send`。

同一個業務範本名稱可以在一個市場使用廠商範本 ID，在另一個市場使用正文。在 `markets.international` 的 `templates` 中加入同名對應即可覆寫共用設定。`{code}` 之類的預留位置來自呼叫時傳入的具名變數，缺少變數時會在發出請求前回報錯誤。

```rust
"templates": {
    "login_code": "SMS_123",
},
"markets": {
    "international": {
        "templates": {
            "login_code": {"text": "Your verification code is {code}."},
        },
    },
},
```

### 簡訊寶單帳號傳送內地和國際簡訊

在 `.env` 填寫使用者名稱和 API Key。省略 `SMS_SMSBAO_MARKET`，驅動程式會依收件號碼選擇內地或國際介面。

```dotenv
SMS_SENDER=smsbao
SMS_SMSBAO_USERNAME=your-username
SMS_SMSBAO_API_KEY=your-api-key
```

傳入帶有已審核簽名的完整正文。傳送到中國內地以外的號碼時，帶上 `+` 和國家或地區區碼。

```rust
Sms::send_text("+8613800138000", "【範例商店】您的訂單已出貨。").await?;
Sms::send_text("+85255550123", "【範例商店】您的訂單已出貨。").await?;
```

### 雲片單帳號

在 `.env` 中設定預設配置和 API Key。

```dotenv
SMS_SENDER=yunpian
SMS_YUNPIAN_API_KEY=your-api-key
```

傳送帶有已審核簽名的完整正文，驅動程式會依號碼選擇內地或國際市場。

```rust
Sms::send_text("+8613800138000", "〖範例商店〗您的訂單已出貨。").await?;
```

### 騰訊雲範本依序傳入變數

在 `.env` 中設定騰訊雲憑證、應用程式 ID 和已審核簽名。

```dotenv
SMS_SENDER=tencent
SMS_TENCENT_SECRET_ID=your-secret-id
SMS_TENCENT_SECRET_KEY=your-secret-key
SMS_TENCENT_SDK_APP_ID=your-app-id
SMS_TENCENT_SIGN_NAME="Your Brand"
```

將以下欄位加入 `sms` 設定區段的 `drivers.tencent`，並將 `id` 換成通過審核的範本 ID。

```rust
"templates": {
    "login_code": {
        "id": "123456",
        "parameter_order": ["code", "minutes"],
    },
},
```

業務程式碼傳入具名變數即可。即使呼叫時先寫 `minutes`，OpenRust 也會依設定先傳送 `code`。

```rust
Sms::send_template(
    "+8613800138000",
    "login_code",
    [("minutes", "5"), ("code", "246810")],
)
.await?;
```

### Twilio 同時傳送純文字和範本

在 `.env` 中填入帳號 SID、API Key 和寄件號碼。使用 Messaging Service 時，可用 `SMS_TWILIO_MESSAGING_SERVICE_SID` 指定服務。

```dotenv
SMS_SENDER=twilio
SMS_TWILIO_ACCOUNT_SID=ACyour_account_sid
SMS_TWILIO_API_KEY_SID=SKyour_api_key_sid
SMS_TWILIO_API_KEY_SECRET=your-api-key-secret
SMS_TWILIO_FROM=+12025550100
```

將以下欄位加入 `sms` 設定區段的 `drivers.twilio`，並將範例 ID 換成你的 Twilio Content SID。

```rust
"templates": {
    "order_shipped": "HXyour_content_sid",
},
```

兩次呼叫都使用同一個 Twilio 設定。範本變數的鍵依實際範本填寫。

```rust
let sms = Sms::driver("twilio")?;
sms.send_text("+12025550123", "您的訂單已出貨。").await?;
sms.send_template("+12025550123", "order_shipped", [("1", "A1024")])
    .await?;
assert_eq!(receipt["accepted"], true);
```

### Vonage 傳送純文字

設定 `SMS_SENDER=vonage` 並填寫 Vonage 憑證及傳送身分。每個具名設定在 `sms` 設定區段中獨立設定 `api_key`、`api_secret`、`from` 和可選的 `endpoint`。驅動自動選擇 Unicode 編碼。需要業務追蹤識別碼或送達回執位址時，在設定中指定 `client_reference` 和 `status_callback`。

```dotenv
SMS_SENDER=vonage
SMS_VONAGE_API_KEY=your-key
SMS_VONAGE_API_SECRET=your-secret
SMS_VONAGE_FROM=YourBrand
```

```rust
Sms::send_text("+12025550123", "您的訂單已出貨。").await?;
```

## 通知和 Worker

簡訊擴充註冊 `sms` 通知管道。需要固定具名設定時，可用 `ChannelManager::extend` 註冊 `SmsChannel::using("aliyun")`。實作 `to_sms` 並回傳 `SmsMessage`，統一提供純文字、供應商審核範本或設定中的業務範本。管道從 `sms` 路由鍵下的 `NotificationRoute::Sms` 取得號碼，並傳給該方法。

```rust
impl Notification for LoginCode {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["sms".into()])
    }

    fn to_sms(
        &self,
        _: &dyn Notifiable,
        to: String,
    ) -> NotificationResult<Option<SmsMessage>> {
        SmsMessage::named_template(to, "login_code", [("code", self.code.as_str())])
            .map(Some)
    }
}
```

佇列儲存選定的設定名稱和訊息。Worker 註冊相同的管道及設定名稱，從自身設定解析範本並讀取憑證。Redis 佇列可用 `./artisan queue:work redis` 啟動 Worker。重新命名前請先處理舊工作，或保留原名稱直到舊工作完成。變更設定後，若使用設定快取，請重新產生並重新啟動常駐 Worker。

傳送驗證碼等敏感內容時，可以覆寫 `Notification::should_encrypt`，為簡訊管道傳回 `true`。派送端和 Worker 須使用相同且有效的應用程式加密金鑰。佇列和失敗工作會儲存密文，供應商憑證仍由 Worker 從自己的設定讀取。

## 提交結果與送達

`send_text`、`send_template` 和 `SmsSender::submit` 回傳 `SmsSubmission`，內含供應商、提交狀態和廠商訊息 ID（如有）。`Logged` 表示已記錄在本機，`Accepted` 表示廠商已受理。業務可以儲存這筆結果，在驗證廠商回執或主動查詢後，用供應商和訊息 ID 呼叫 `record_delivery` 更新送達狀態。底層 `send` 仍回傳廠商原始回應。

### 排隊簡訊的投遞狀態

使用 `QUEUE_CONNECTION` 選擇佇列連線。簡訊透過框架快取記錄投遞狀態，預設使用 `CACHE_STORE`。也可以將 `SMS_DELIVERY_STORE` 指向 `config/cache.rs` 中已設定的快取儲存區，與佇列分開選擇。例如，Redis 佇列可以搭配資料庫快取，資料庫快取使用框架的通用快取資料表。所有派送端和 Worker 必須使用同一個共用快取儲存區。內建 `database`、`redis` 和 `file` 支援原子更新。跨主機使用 `file` 時，共用檔案系統須支援檔案鎖、原子重新命名和持久寫入。自訂快取儲存區需要支援原子比較並更新，且能保留已提交狀態。快取儲存區不具備所需功能時，佇列派送會失敗。

每次派送分配一個投遞 ID。Worker 原子領取並持久化 `submitting` 後才請求供應商。已受理結果會在觸發 `NotificationSent` 前持久化。只有供應商明確未受理且錯誤可重試時，工作才可按佇列策略使用原 ID 重試。遇到回應遺失、結果不明、領取後程序中斷或投遞記錄缺失時，自動重試、`queue:retry` 和重播都不會補發。

可用 `Sms::queued_status(id)` 查詢狀態。驗證回執或廠商查詢結果，且能唯一對應這筆投遞時，可用 `Sms::confirm_queued_acceptance(id, &submission)` 確認受理。查無記錄、對應不唯一或回執延遲時繼續核對。

切換投遞快取儲存區時，先處理完待消費工作，或遷移並核對目前的快取記錄後再恢復。舊版使用獨立檔案保存狀態的待處理工作，在缺少快取記錄時會停止發送。清空快取儲存區或逐出投遞記錄也會阻止相關工作繼續發送。如果應用程式快取經常清空，可以設定具名快取儲存區。舊備份或落後的快取副本可能使已發送的工作回到可發送狀態。切換至這類快取前先暫停派送端和 Worker，並根據供應商證據對帳後再重放。

## 註冊供應商 {#custom-sms-providers}

在應用程式服務提供者的 `register` 中解析 `SmsManager`，呼叫 `extend` 註冊工廠。工廠接收選定的設定，回傳實作 `SmsDriver` 的驅動程式。多個具名設定可以共用同一個驅動程式。


以下是使用共用 HTTP 用戶端的完整純文字驅動，註冊 `example` 工廠。放入應用 Provider 模組，在 `bootstrap/providers.rs` 加入 `ExampleSmsProvider`。接入實際供應商時替換端點協定與回執驗證；範例不發送供應商審核範本。

```rust
use openrust_sms::{SmsDriver, SmsManager, SmsMessage};
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    notifications::{
        NotificationError, NotificationFuture, NotificationResult,
    },
    support::{ProviderResult, ServiceProvider, facades::Http},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

pub struct ExampleSmsProvider;
impl ServiceProvider for ExampleSmsProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .make::<SmsManager>()?
                .extend("example", |profile| {
                    let endpoint = profile["endpoint"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| failure("短信端点未配置"))?;
                    Ok(Arc::new(ExampleSms {
                        endpoint: endpoint.into(),
                    }))
                });
            Ok(())
        })
    }
}

struct ExampleSms {
    endpoint: String,
}
impl SmsDriver for ExampleSms {
    fn send(&self, message: SmsMessage) -> NotificationFuture<'_, NotificationResult<Value>> {
        Box::pin(async move {
            if message.approved_template().is_some() {
                return Err(failure("示例驱动仅支持纯文本"));
            }
            let response = Http::accept_json()
                .map_err(|_| failure("HTTP 客户端不可用"))?
                .without_redirecting()
                .timeout(Duration::from_secs(5))
                .max_response_bytes(16 * 1024)
                .post(
                    &self.endpoint,
                    &json!({"to":message.to(), "text":message.content()}),
                )
                .await
                .map_err(|_| failure("短信供应商连接失败"))?;
            if !response.successful() {
                return Err(failure("短信供应商未接受请求"));
            }
            let receipt: Value = response.json().map_err(|_| failure("短信回执无效"))?;
            if receipt["accepted"] != true {
                return Err(failure("短信供应商拒绝请求"));
            }
            Ok(receipt)
        })
    }
}
fn failure(message: &'static str) -> NotificationError {
    NotificationError::Delivery {
        source: message.into(),
    }
}
```

在 `sms` 設定區段的 `drivers` 中增加具名設定，例如 `"example_primary": {"driver":"example", "endpoint":"https://sms.example/api/messages"}`。金鑰由環境設定提供。依名稱發送：

```rust
use openrust_sms::{Sms, SmsMessage};

let receipt = Sms::driver("example_primary")?
    .send(SmsMessage::new("+12025550123", "Hello")?)
    .await?;
assert_eq!(receipt["accepted"], true);
```

同一工廠可供多個具名設定使用，每個設定保留獨立快照。替換工廠只影響新解析的發送器；呼叫 `Sms::forget_drivers()` 重建快取，既有 `SmsSender` 句柄繼續保留舊快照。HTTP、Artisan 和 Worker 各程序均須註冊 Provider：佇列通知只序列化設定名和訊息，不序列化閉包、端點憑據或發送器物件。叢集各 Worker 部署相同 Provider 和具名設定，投遞記錄重用既有共用資料庫與佇列。測試端點回傳成功回執不代表電信商實際送達。
