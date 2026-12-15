# 通知

## 產生通知 {#generating-notifications}

命令會在 `app/notifications` 下產生 Rust 通知，檔案和模組目錄使用 snake_case。預設類型會透過郵件管道傳送純文字。

```sh
./artisan make:notification InvoicePaid
./artisan make:notification Billing/PaymentReceived --markdown=mail.billing.paid --test
```

在終端機執行不帶名稱的 `./artisan make:notification`，可輸入類型名稱並選擇是否建立 Markdown 視圖。確認建立後，可接受建議的視圖名稱或自行輸入。傳入選項時，Artisan 只詢問類型名稱。使用 `--no-interaction` 或管線輸入時，需明確提供名稱。

兩種內建範本都支援 `openrust::notification::to(&user).send(InvoicePaid).await?` 和 `openrust::notification::to(&user).queue(InvoicePaid).await?`。骨架 `User` 的電子郵件地址為空時略過郵件。原有通知門面仍可使用。已發布的自訂範本不會自動更新。

Markdown 選項也會產生 Blade 範本。省略視圖名稱時，會在 `mail.` 後加入以連字號分詞的各名稱段。命令在產生或重新產生通知原始碼時，會覆寫同路徑的 Markdown 範本。用 `--force` 重新產生既有的 Rust 類型，用 `--test` 產生配套功能測試。重新建置前，在上層 `mod.rs` 宣告新模組。應用程式可在 `stubs/` 覆寫原始碼範本。

## 傳送通知

實作 `Notification::via` 選擇管道，再實作對應的內容方法。收件人實作 `Notifiable`，提供各管道路由和選用的語言偏好。

```rust
use openrust::{
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
    support::facades::Notification as Notifications,
};

pub struct InvoicePaid;

impl Notification for InvoicePaid {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }

    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage::new(serde_json::json!({"invoice": 42}))))
    }
}

pub async fn notify(customer: &dyn Notifiable) -> NotificationResult<()> {
    Notifications::send(&[customer], &InvoicePaid).await
}
```

郵件通知在 `to_mail` 回傳 `MailDelivery::Message`，透過 `NotificationRoute::Mail` 提供地址。`MailDelivery::Mailable` 可傳送自帶收件人的完整郵件。`send_now` 可明確指定管道。語言依序採用通知、傳送器、收件人和應用程式的設定。

監聽器可透過 `NotificationSending` 阻止投遞。派送器也會發出 `NotificationSent`、`NotificationSkipped` 和 `NotificationFailed`。

使用 `Notification::deliver_via("database")` 設定目前應用程式的預設通道，並用 `Notification::delivers_via()` 讀取。初始通道為 `mail`，通道查詢傳入 `None` 時使用此預設值。傳送通知時使用通知的 `via` 清單或傳給 `send_now` 的通道。

## 資料庫通知

執行 `./artisan make:notifications-table`，將產生的遷移加入應用程式遷移清單，再執行 `./artisan migrate`。產生的關聯鍵預設為無號整數。模型使用 UUID 或 ULID 時，在產生的遷移中調整 `notifiable_id` 欄位的類型。

透過 `NotificationRoute::Database` 提供模型類型和主鍵。資料庫管道儲存通知 UUID 和 JSON 資料。`DatabaseRoute::query` 依模型限制查詢。`find` 回傳可呼叫 `mark_as_read` 和 `mark_as_unread` 的記錄。

使用 `DatabaseRoute::notifications`、`read_notifications` 和 `unread_notifications` 查詢指定接收者的通知。結果依建立時間由新到舊排列，傳回的查詢建構器可繼續加入條件。

透過 `DatabaseRoute::find` 與傳回記錄的狀態方法操作通知，避免直接更新通知資料表。這些方法保留選取的連線與收件人範圍。重複標記已讀或未讀保持冪等；資料庫錯誤向上傳遞，寫入失敗或記錄已刪除時不會改變記憶體中的已讀狀態。

## 通知加入佇列

透過 `notification::to(...).queue(...)` 派發郵件、簡訊、Slack 或自訂管道通知時，Worker 和失敗任務清單顯示通知型別。直接排入佇列的郵件顯示郵件型別。原生郵件和簡訊在交易提交前確定佇列目標並加密訊息，提交後才加入佇列。

透過 `Notification::queue_options` 為每位收件人的每個管道回傳 `DispatchOptions`。每次投遞有自己的佇列任務。Worker 解析管道並觸發投遞事件。在使用中的交易裡，呼叫 `ChannelManager::send_in_transaction` 並啟用 `after_commit`，使交易回復時捨棄待加入佇列的通知。

匯入 `openrust::time::ToSpan` 後，回傳 `DispatchOptions::default().delay(5.minutes())` 即可延遲投遞。每個管道可選擇自己的延遲。

如果佇列通知依賴可能在 Worker 啟動前變動的狀態，透過 `Notification::queue_guard` 回傳帶名稱和 JSON 上下文的 `NotificationQueueGuard`。在 Worker 載入的服務提供者中，用 `ChannelManager::extend_queue_guard` 註冊非同步判定函式。結果為 false 時會跳過該管道並發出 `NotificationSkipped`。立即傳送和未設定 guard 的佇列通知沿用傳送端的 `should_send`。

若要依管道設定 Worker 限制，從 `queue_job_options` 回傳 `JobOptions`。要為通知啟用佇列中介軟體，在傳送端和 Worker 都載入的服務提供者中，用 `SendQueuedNotifications::register_middleware` 註冊具名鏈，並讓 `queue_middleware` 回傳該名稱。Worker 會對該工作執行佇列的中介軟體管線。

## 隨選通知

用 `Notifications::route` 直接向地址傳送通知，無需載入模型。範例中的 `PaymentReceived` 是 `via` 包含 `mail` 的通知。可鏈式呼叫 `route` 加入其他管道地址。資料庫管道需要已持久化的收件人。

```rust
use openrust::{
    notifications::{Notifiable, NotificationRoute},
    support::facades::Notification as Notifications,
};

Notifications::route(
    "mail",
    NotificationRoute::Mail(vec!["ondemand@example.test".into()]),
)?
.notify_now(&PaymentReceived, None)
.await?;
```

## 廣播通知

在 `via` 中加入 `broadcast`。由 `to_broadcast` 回傳 `BroadcastMessage`，或由 `to_array` 回傳物件。用訊息的 `connection` 和 `queue` 選擇廣播事件的佇列連線和佇列名稱。事件預設附加通知 ID 和類型。有資料庫路由的模型預設在由模型類型和鍵組成的私人頻道上接收事件。可覆寫 `receives_broadcast_notifications_on` 自訂私人頻道名稱，或用 `NotificationRoute::Broadcast` 為隨選收件人指定頻道。

## 郵件通知 {#mail-notifications}

### 格式化郵件訊息 {#formatting-mail-messages}

在 `to_mail` 中回傳 `MailMessage`，即可傳送響應式 HTML 通知與對應的純文字正文。在 `action` 之前加入的文字行出現在按鈕上方，之後加入的行則在按鈕下方。使用 `line_if` 或 `lines_if` 按條件加入正文。`error` 和 `success` 決定按鈕色彩。預設問候語、結語及複製連結說明依通知語系產生，結語使用 `app.name`。

```rust
use openrust::notifications::messages::{MailDelivery, MailMessage};

let delivery = MailDelivery::Message(Box::new(
    MailMessage::new()
        .subject("Invoice paid")
        .greeting("Hello!")
        .line("Your invoice has been paid.")
        .line_if(total > 0, format!("Amount paid: {total}"))
        .action("View invoice", invoice_url)
        .line("Thank you for your payment."),
));
```

未指定主旨時，郵件管道依通知類型名稱產生主旨。執行 `./artisan vendor:publish --tag=notification-views`，即可編輯 `resources/views/vendor/notifications/email.blade.html` 覆寫預設視圖。 若要為單則訊息選擇範本，可呼叫 `view` 設定 HTML 視圖，再按需使用 `text` 加入純文字視圖。對新訊息直接呼叫 `text` 可只產生純文字。

### 寄件人與收件人 {#sender-and-recipients}

使用 `from` 覆寫設定中的寄件人，並用 `reply_to`、`cc` 或 `bcc` 新增地址。可傳入電子郵件字串或帶顯示名稱的 `Address`。郵件管道透過 `Notifiable::route_notification_for` 取得收件人，模型通知和隨需通知均使用 `NotificationRoute::Mail`。透過 `MailDelivery::Mailable` 回傳的自訂郵件自行宣告收件人。

### 附件與訊息自訂 {#attachments-and-message-customization}

使用 `attach` 或 `attach_many` 新增[附件來源](mail.md#attachments)，也可呼叫 `attach_data`、`attach_from_storage` 或 `attach_from_storage_disk`。佇列 Worker 投遞時解析檔案與磁碟附件。使用 `tag` 和 `metadata` 新增投遞標記。在傳送端與 Worker 應用程式中透過 `MailManager::register_message_customizer` 註冊回呼，再用 `with_message` 傳入註冊名稱與 JSON 資料。

```rust
use openrust::{
    mail::{MessageCustomization, mailables::Address},
    notifications::messages::MailMessage,
};

let message = MailMessage::new()
    .from(Address {
        address: "finance@example.test".into(),
        name: Some("Finance".into()),
    })
    .reply_to("support@example.test")
    .tag("invoice")
    .metadata("invoice-id", "42")
    .line("Your invoice is ready.")
    .attach_data(b"total,42".as_slice(), "summary.csv", Some("text/csv"))
    .with_message(MessageCustomization::new(
        "invoice.trace",
        serde_json::json!({"id": 42}),
    ));
```

範例使用註冊名稱為 `invoice.trace` 的應用程式回呼。若附件實作了 `Attachable`，將其 `to_mail_attachment()` 的回傳值交給 `attach`。

### 預覽通知郵件 {#previewing-mail-notifications}

使用 `render().await` 取得正文，或在路由中回傳 `to_response().await`。回應依所選視圖提供 HTML 或純文字。預覽只渲染範本，不傳送郵件、讀取一般附件或執行訊息自訂回呼。

```rust
use openrust::{mail::Mailable, notifications::messages::MailMessage};

let mail = MailMessage::new()
    .markdown("mail.invoice.paid", data)
    .theme("billing")
    .priority(2);

let response = mail.to_response().await?;
```

### 郵件優先順序 {#mail-priority}

使用 `priority` 設定 MIME 的 `X-Priority`。1 為最高，5 為最低，超出範圍時取最近的邊界值。此優先順序供收件方的郵件用戶端使用。

## Markdown 郵件通知

執行 `./artisan make:notification InvoicePaid --markdown=mail.invoice.paid` 產生通知與 Blade 範本。使用 `markdown` 選定渲染雙正文的範本。`template` 調整 Markdown 範本並保留已明確選擇的視圖，`theme` 可為單封郵件覆寫 Markdown 主題。建構方法依鍵合併視圖資料，較晚提供的值優先。`to_mail` 回傳的自訂郵件也可使用相同的 [Markdown 渲染器與元件](mail.md#writing-markdown-messages)。

## 簡訊 {#sms-notifications}

使用 `sms` 管道，在 `to_sms` 中回傳 `SmsMessage`，並透過 `NotificationRoute::Sms` 指定號碼。在 `config/sms.rs` 中按具名設定選擇 Vonage 或其他供應商。設定、範本、自訂供應商和 Worker 投遞見[簡訊](sms.md)。

### 自訂簡訊供應商 {#custom-sms-providers}

透過 `SmsManager::extend` 註冊供應商，詳見[註冊供應商](sms.md#custom-sms-providers)。

## Slack 通知 {#slack-notifications}

用 `SLACK_BOT_TOKEN` 設定 Slack 應用程式的 Bot 權杖，用 `SLACK_BOT_USER_DEFAULT_CHANNEL` 設定預設頻道。選擇 `slack` 通知管道並實作 `to_slack`，即可透過 Bot API 傳送。

路由權杖優先於應用程式權杖。未設定 `SLACK_BOT_TOKEN` 時讀取 `SLACK_BOT_USER_OAUTH_TOKEN`。Slack 佇列通知預設最多嘗試三次，重試間隔為 10 秒和 60 秒。流量限制和暫時故障允許重試，`channel_not_found` 等明確拒絕會終止工作。

`config::slack::Slack::from_env` 讀取 Bot 權杖、`SLACK_SIGNING_SECRET`、`SLACK_CLIENT_ID` 和 `SLACK_CLIENT_SECRET`。偵錯輸出隱藏權杖與兩項密鑰。`services.slack.timeout` 統一設定 Bot API 和 Webhook 的請求逾時，單位為正整數秒，預設 10 秒。

安裝至工作區時，在工作階段中儲存一次性隨機 `state`，導向 `openrust::slack::authorize_url(&state, ["chat:write", "incoming-webhook"])?`。回呼中取出並刪除工作階段的 `state`，驗證通過後再呼叫 `openrust::slack::install(&code).await?`。回傳的 `Installation` 包含工作區資訊、權限範圍、Bot 權杖與選用的 Webhook。請妥善保管權杖和 Webhook 網址。

使用 `slack::Route::channel("C0123").token(token)` 指定工作區機器人，或用 `slack::Route::webhook(url)` 指定 Webhook。字串轉換時僅將 `https://` 前綴識別為 Webhook。匯入 `openrust::notification::Channel` 後可呼叫 `openrust::notification::Slack::send(route, message).await?`。舊介面需要 `NotificationRoute` 時使用 `route.into()` 轉換。

自訂管道可在定義 `async fn send(route, message)` 的固有實作上使用 `#[openrust::notification::channel(name = "alerts")]`。巨集會註冊 Worker 工作，並支援在入列前透過選用的同步 `check(&message)` 驗證訊息。

型別化 Slack 和自訂管道可使用 `notification::to(&recipient).send(notice).await?` 或 `notification::to(&recipients[..]).queue(notice).on_queue("alerts").await?`。缺少路由時略過對應管道。整批訊息通過驗證後才開始投遞。

使用 `notification::Mail` 時，接收者實作 `ReceivesMail::mail_address`，通知實作 `ToMail::mail`。回傳 `None` 僅略過郵件。電子郵件地址會加入郵件原有的收件人清單。未明確覆寫時，佇列郵件沿用郵件器的連線和佇列，並在交易提交後派送。

在固有實作上使用 `#[openrust::notification]`。預設先處理 `mail` 和 `sms`，再依宣告順序處理 `slack` 和 `#[via(Channel)]` 方法。接收者實作 `ReceivesSms::sms_number`，回傳 `None` 時僅略過簡訊。`sms` 方法可回傳文字或 `sms::Message`。佇列簡訊沿用直接排入佇列時的加密投遞工作。

保留 `let notices = notification::fake();` 以攔截型別化通知。以 `notices.assert_sent_to::<InvoicePaid>(&user)` 斷言接收者，或透過 `notices.sent::<InvoicePaid>()` 查看訊息。佇列通知在交易提交後才可見。釋放替身會恢復上一層記錄器或實際投遞。`ToMail` 須回傳符合 `'static` 的郵件物件。

將原始請求標頭和 POST 本文位元組傳給 `openrust::slack::interactions`，並設定 `SLACK_SIGNING_SECRET`。處理器先驗證簽章和五分鐘時間範圍，再解析表單。`#[slack::action]` 同時註冊動作和加密佇列工作。有回覆網址時，Worker 可呼叫 `Interaction::reply`、`update` 或 `delete`。

使用 `Button::action`、`Select`、`Overflow`、`UsersSelect` 或 `ConversationsSelect` 建立型別化的 `slack::Message`。`slack::markdown!` 跳脫插入的一般文字，保留明確的提及和連結。在 `to_slack` 中使用 `SlackMessage::try_from(message)?` 轉換。互動回覆和更新可直接接收型別化訊息。

```rust
use openrust::notifications::{
    Notifiable, Notification, NotificationResult, slack::SlackMessage,
};

struct InvoicePaid;

impl Notification for InvoicePaid {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["slack".into()])
    }

    fn to_slack(&self, _: &dyn Notifiable) -> NotificationResult<Option<SlackMessage>> {
        Ok(Some(SlackMessage::new()
            .text("Invoice paid")
            .header_block("Invoice paid")
            .section_block(|block| {
                block.field("*Amount:* 42").markdown();
            })
            .actions_block(|block| {
                block.button("Acknowledge payment").primary().confirm(
                    "Record this acknowledgement?",
                    |dialog| {
                        dialog.confirm("Continue").deny("Cancel");
                    },
                );
            })))
    }
}
```

用 `using_block_kit_template` 追加 Slack JSON 建構器匯出的區塊，用 `to_block_kit_builder_url` 檢視酬載。按鈕與確認對話框描述 Slack 中顯示的互動。應用程式須註冊 Slack 互動 URL 並處理回呼。

明確指定的 `NotificationRoute::Slack` 頻道優先於訊息的 `to` 頻道。兩者都未指定時，使用設定中的預設頻道。外部工作區可用 `SlackRoute::make` 傳入頻道和 Bot 權杖。外部工作區權杖加入佇列時透過 `APP_KEY` 加密，預設工作區權杖在投遞時從設定讀取。

```rust
use openrust::{
    notifications::NotificationRoute,
    support::facades::Notification as Notifications,
};

Notifications::route("slack", NotificationRoute::Slack("C0123456789".into()))?
    .notify(&InvoicePaid)
    .await?;
```

Bot API 使用 `chat.postMessage`。應用程式測試時，可將本機模擬服務的 HTTP URL 設為 `services.slack.notifications.endpoint`。在 Slack 內確認送達需要安裝應用程式、授予 Bot 權限並使用已授權的工作區。

### Block Kit 選擇器 {#slack-block-kit-selects}

用 `static_select` 新增應用程式定義選項的下拉選單，用 `users_select` 選擇 Slack 工作區使用者。第一個參數設定預留文字。串接應用程式回呼時請設定明確的動作 ID。兩種選擇器都能放在動作區塊，也能作為段落區塊的附屬元件。

```rust
use openrust::notifications::{NotificationResult, slack::SlackMessage};

fn review_message() -> NotificationResult<SlackMessage> {
    Ok(SlackMessage::new()
        .text("Invoice review")
        .try_actions_block(|actions| {
            actions
                .static_select("Choose a status")
                .id("invoice-status")
                .add_option("Needs review", "needs-review")
                .add_option("Paid", "paid")
                .initial_option("needs-review")?
                .focus(false);
            Ok(())
        })?
        .section_block(|section| {
            section.text("Assign invoice");
            section
                .users_select("Select a teammate")
                .id("invoice-owner")
                .initial_user("U012345");
        }))
}
```

重複的靜態選項鍵會覆蓋現有選項，位置維持原樣。`initial_option` 按原始鍵查找，遇到未知鍵會回傳錯誤。傳送給 Slack 的選項值會轉為規範小寫形式。`focus(false)` 會傳送明確的 false 值。投遞前可用 `to_array` 檢查型別化訊息。

### 標題、分隔線與圖片 {#slack-block-kit-visual-blocks}

用 `header_block_with`、`divider_block_with` 和 `image_block_with` 設定區塊識別碼、圖片替代文字和標題。情境區塊中的圖片可透過 `ContextBlock::image_with` 設定替代文字。

```rust
use openrust::notifications::slack::SlackMessage;

fn report_message() -> SlackMessage {
    SlackMessage::new()
        .text("Monthly invoice report")
        .header_block_with("Invoice report", |header| {
            header.id("invoice-report").text().emoji();
        })
        .divider_block_with(|divider| {
            divider.id("invoice-divider");
        })
        .image_block_with("https://example.test/invoices.png", |image| {
            image.id("invoice-chart").alt("Invoice counts by month");
            image.title("Monthly invoices");
        })
}
```

區塊識別碼最多 255 位元組。獨立圖片 URL 最多 3,000 位元組，替代文字最多 2,000 位元組。標題按位元組上限截斷並保留 UTF-8 字元邊界。缺少替代文字欄位會在投遞前回傳錯誤。

### 中繼資料與討論串回覆 {#slack-metadata-and-replies}

可用 `metadata` 新增結構化中繼資料，也可將可重用的 `EventMetadata` 傳給 `with_metadata`。Slack 收到 JSON 格式的 `event_type` 和 `event_payload`，空承載也以物件傳送。請勿在 Slack 訊息中繼資料內儲存密鑰。

```rust
use openrust::notifications::slack::{EventMetadata, SlackMessage};
use serde_json::json;

fn invoice_reply(parent_timestamp: &str) -> SlackMessage {
    let event = EventMetadata::make(
        "invoice_paid",
        [("invoice_id".into(), json!(42))].into_iter().collect(),
    );

    SlackMessage::new()
        .text("Invoice 42 paid")
        .with_metadata(event)
        .thread_timestamp(parent_timestamp)
        .broadcast_reply(false)
}
```

用 `thread_timestamp` 傳入父訊息的時間戳記字串。透過 Bot API 傳送時，`broadcast_reply(true)` 也會將回覆分享到對話，`broadcast_reply(false)` 則只保留在討論串。可分別使用 `clear_thread_timestamp()` 或 `broadcast_reply(None)` 省略對應欄位。Slack 負責驗證事件結構並套用討論串行為。

### 傳入 Webhook {#slack-incoming-webhooks}

將 HTTP(S) Webhook URL 作為 Slack 路由，可透過傳入 Webhook 投遞同一個 `SlackMessage`，包括 Block Kit。Slack 根據 Webhook 的安裝組態決定投遞目標。請求使用 JSON，URL 本身就是憑證。

```rust
async fn send_to_webhook(webhook_url: &str) -> NotificationResult<()> {
    Notifications::route("slack", NotificationRoute::Slack(webhook_url.into()))?
        .notify(&InvoicePaid)
        .await?;
    Ok(())
}
```

請在應用程式的密鑰儲存中保存 URL。Webhook URL 加入佇列時以 `APP_KEY` 加密，由 Worker 解密。投遞要求 HTTPS，本機測試可使用迴路 HTTP。重新導向和非成功 HTTP 狀態會使投遞失敗。

### 舊式 Slack 附件 {#slack-legacy-attachments}

現有 Webhook 整合需要 Slack 舊式附件時，實作 `to_legacy_slack` 並回傳 `notifications::messages::SlackMessage`。Webhook 優先使用該訊息，未提供時回退到 `to_slack` 回傳的 Block Kit 訊息。Bot API 使用 `to_slack`。

```rust
use openrust::notifications::{
    Notifiable, Notification, NotificationResult, messages::SlackMessage,
};

struct InvoicePending;

impl Notification for InvoicePending {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["slack".into()])
    }

    fn to_legacy_slack(&self, _: &dyn Notifiable) -> NotificationResult<Option<SlackMessage>> {
        Ok(Some(
            SlackMessage::new()
                .warning()
                .content("Invoice pending")
                .attachment(|attachment| {
                    attachment
                        .title("Invoice 42", Some("https://example.test/invoices/42"))
                        .field("Status", "pending")
                        .field_with(|field| {
                            field.title("Next step").content("Review payment").long();
                        });
                }),
        ))
    }
}
```

附件可以指定自己的顏色，省略時繼承訊息層級的顏色。使用 `field` 新增短欄位，使用 `field_with` 搭配 `long()` 讓欄位獨佔一行。`timestamp` 接收日期時間，`timestamp_after` 在目前時間上增加秒數。舊式附件沿用相同的 Webhook 傳輸、加密與重試行為。

## 測試通知

在測試應用程式中呼叫 `Notifications::fake()` 記錄通知分派，管道和佇列不會執行。用 `assert_sent_to_once` 斷言模型收件人，用 `assert_sent_on_demand_once` 斷言隨選收件人。比對斷言可檢查管道、語言、路由以及 `Notification::fake_data` 提供的資料。

```rust
let notifications = Notifications::fake()?;
let target = Notifications::route(
    "mail",
    NotificationRoute::Mail(vec!["ops@example.test".into()]),
)?;
target.notify(&notice).await?;
notifications.assert_sent_on_demand_once(notice.kind());
```
