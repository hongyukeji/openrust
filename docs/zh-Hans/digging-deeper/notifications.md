# 通知

## 生成通知 {#generating-notifications}

命令在 `app/notifications` 下生成 Rust 通知，文件和模块目录使用 snake_case。默认类型通过邮件渠道发送纯文本。

```sh
./artisan make:notification InvoicePaid
./artisan make:notification Billing/PaymentReceived --markdown=mail.billing.paid --test
```

在终端运行不带名称的 `./artisan make:notification`，可输入类型名称并选择是否创建 Markdown 视图。确认创建后，可接受建议的视图名称或另行输入。传入选项时，Artisan 只询问类型名称。使用 `--no-interaction` 或管道输入时，需显式提供名称。

两种内置模板都支持 `openrust::notification::to(&user).send(InvoicePaid).await?` 和 `openrust::notification::to(&user).queue(InvoicePaid).await?`。骨架 `User` 的邮箱为空时跳过邮件。原有通知门面仍可使用。已发布的自定义模板不会自动更新。

Markdown 选项同时生成 Blade 模板。省略视图名称时，用 `mail.` 加上以连字符分词的各名称段。该命令在生成或重新生成通知源码时会替换同路径的 Markdown 模板。用 `--force` 重新生成已有 Rust 类型，用 `--test` 生成配套功能测试。重新构建前，在上级 `mod.rs` 中声明新模块。应用可在 `stubs/` 覆盖源码模板。

## 发送通知

实现 `Notification::via` 选择渠道，再实现对应的内容方法。收件人实现 `Notifiable`，提供各渠道路由和可选的语言偏好。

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

邮件通知在 `to_mail` 返回 `MailDelivery::Message`，通过 `NotificationRoute::Mail` 提供地址。`MailDelivery::Mailable` 可发送自带收件人的完整邮件。`send_now` 可显式指定渠道。语言依次采用通知、发送器、收件人和应用的设置。

监听器可通过 `NotificationSending` 阻止投递。分派器也会发出 `NotificationSent`、`NotificationSkipped` 和 `NotificationFailed`。

用 `Notification::deliver_via("database")` 设置当前应用的默认通道，用 `Notification::delivers_via()` 读取。初始通道为 `mail`，通道查询传入 `None` 时使用该默认值。发送通知时使用通知的 `via` 列表或传给 `send_now` 的通道。

## 数据库通知

执行 `./artisan make:notifications-table`，将生成的迁移加入应用迁移列表，再执行 `./artisan migrate`。生成的关联键默认是无符号整数。模型使用 UUID 或 ULID 时，在生成的迁移中调整 `notifiable_id` 的列类型。

通过 `NotificationRoute::Database` 提供模型类型和主键。数据库渠道保存通知 UUID 和 JSON 数据。`DatabaseRoute::query` 按模型限制查询。`find` 返回可调用 `mark_as_read` 和 `mark_as_unread` 的记录。

使用 `DatabaseRoute::notifications`、`read_notifications` 和 `unread_notifications` 查询指定接收者的通知。结果按创建时间从新到旧排列，返回的查询构造器可继续追加条件。

通过 `DatabaseRoute::find` 和返回记录的状态方法操作通知，避免直接更新通知表。这些方法保留所选连接和收件人范围。重复标记已读或未读保持幂等；数据库错误向上传递，写入失败或记录已删除时不会改变内存中的已读状态。

## 通知入队

通过 `notification::to(...).queue(...)` 派发邮件、短信、Slack 或自定义渠道通知时，Worker 和失败任务列表显示通知类型。直接排队的邮件显示邮件类型。原生邮件和短信在事务提交前确定队列目标并加密消息，提交后才入队。

通过 `Notification::queue_options` 为每位收件人的每个渠道返回 `DispatchOptions`。每次投递有自己的队列任务。Worker 解析渠道并触发投递事件。在活动事务中，调用 `ChannelManager::send_in_transaction` 并启用 `after_commit`，使回滚时丢弃待入队通知。

导入 `openrust::time::ToSpan` 后，返回 `DispatchOptions::default().delay(5.minutes())` 即可延迟投递。每个渠道可以选择自己的延迟。

如果队列通知依赖可能在 Worker 启动前变化的状态，通过 `Notification::queue_guard` 返回带名称和 JSON 上下文的 `NotificationQueueGuard`。在 Worker 加载的服务提供者中，用 `ChannelManager::extend_queue_guard` 注册异步判定函数。结果为 false 时跳过该渠道并发出 `NotificationSkipped`。立即发送和未配置 guard 的队列通知沿用发送端的 `should_send`。

若要按渠道设置 Worker 限制，从 `queue_job_options` 返回 `JobOptions`。要为通知启用队列中间件，在发送端和 Worker 都加载的服务提供者中，用 `SendQueuedNotifications::register_middleware` 注册命名链，并让 `queue_middleware` 返回该名称。Worker 会对该任务运行队列的中间件管道。

## 按需通知

用 `Notifications::route` 直接向地址发送通知，无需加载模型。示例中的 `PaymentReceived` 是 `via` 包含 `mail` 的通知。可以链式调用 `route` 添加其他渠道地址。数据库渠道需要已持久化的收件人。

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

## 广播通知

在 `via` 中加入 `broadcast`。由 `to_broadcast` 返回 `BroadcastMessage`，或由 `to_array` 返回对象。用消息的 `connection` 和 `queue` 选择广播事件的队列连接和队列名。事件默认附加通知 ID 和类型。有数据库路由的模型默认在由模型类型和键组成的私有频道上接收事件。可以覆盖 `receives_broadcast_notifications_on` 自定义私有频道名，或用 `NotificationRoute::Broadcast` 为按需收件人指定频道。

## 邮件通知 {#mail-notifications}

### 格式化邮件消息 {#formatting-mail-messages}

在 `to_mail` 中返回 `MailMessage`，可发送响应式 HTML 通知和对应的纯文本正文。在 `action` 之前加入的正文行出现在按钮上方，之后加入的行则在按钮下方。用 `line_if` 或 `lines_if` 按条件加入正文。`error` 和 `success` 决定按钮颜色。默认问候语、结束语和复制链接说明按通知语言生成，结束语使用 `app.name`。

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

未指定主题时，邮件渠道根据通知类型名生成主题。运行 `./artisan vendor:publish --tag=notification-views`，可编辑 `resources/views/vendor/notifications/email.blade.html` 覆盖默认视图。 要为单条消息选择模板，可调用 `view` 设置 HTML 视图，再按需用 `text` 添加纯文本视图。对新消息直接调用 `text` 可只生成纯文本。

### 发件人和收件人 {#sender-and-recipients}

用 `from` 覆盖配置中的发件人，用 `reply_to`、`cc` 或 `bcc` 追加地址。可传邮箱字符串或带显示名的 `Address`。邮件渠道通过 `Notifiable::route_notification_for` 获取收件人，模型通知和按需通知都使用 `NotificationRoute::Mail`。通过 `MailDelivery::Mailable` 返回的自定义邮件自行声明收件人。

### 附件与消息定制 {#attachments-and-message-customization}

用 `attach` 或 `attach_many` 添加[附件来源](mail.md#attachments)，也可调用 `attach_data`、`attach_from_storage` 或 `attach_from_storage_disk`。队列 Worker 投递时解析文件与磁盘附件。用 `tag` 和 `metadata` 添加投递标记。在发送端和 Worker 应用中通过 `MailManager::register_message_customizer` 注册回调，再用 `with_message` 传入注册名和 JSON 数据。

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

示例使用注册名为 `invoice.trace` 的应用回调。若附件实现了 `Attachable`，把其 `to_mail_attachment()` 的返回值交给 `attach`。

### 预览通知邮件 {#previewing-mail-notifications}

用 `render().await` 获取正文，或在路由里返回 `to_response().await`。响应会按所选视图返回 HTML 或纯文本。预览只渲染模板，不发送邮件、读取普通附件或执行消息定制回调。

```rust
use openrust::{mail::Mailable, notifications::messages::MailMessage};

let mail = MailMessage::new()
    .markdown("mail.invoice.paid", data)
    .theme("billing")
    .priority(2);

let response = mail.to_response().await?;
```

### 邮件优先级 {#mail-priority}

用 `priority` 设置 MIME 的 `X-Priority`。1 为最高，5 为最低，超出范围时取最近的边界值。此优先级供收件方的邮件客户端使用。

## Markdown 邮件通知

运行 `./artisan make:notification InvoicePaid --markdown=mail.invoice.paid` 生成通知和 Blade 模板。用 `markdown` 选定渲染双正文的模板。`template` 调整 Markdown 模板并尊重已明确选择的视图，`theme` 可为单封邮件覆盖 Markdown 主题。构建方法按键合并视图数据，后提供的值优先。`to_mail` 返回的自定义可邮件对象也可使用同一套 [Markdown 渲染器和组件](mail.md#writing-markdown-messages)。

## 短信 {#sms-notifications}

使用 `sms` 渠道，在 `to_sms` 中返回 `SmsMessage`，并通过 `NotificationRoute::Sms` 指定号码。在 `config/sms.rs` 中按具名配置选择 Vonage 或其他供应商。配置、模板、自定义供应商和 Worker 投递见[短信](sms.md)。

### 自定义短信供应商 {#custom-sms-providers}

通过 `SmsManager::extend` 注册供应商，详见[注册供应商](sms.md#custom-sms-providers)。

## Slack 通知 {#slack-notifications}

用 `SLACK_BOT_TOKEN` 配置 Slack 应用的 Bot 令牌，用 `SLACK_BOT_USER_DEFAULT_CHANNEL` 配置默认频道。选择 `slack` 通知渠道并实现 `to_slack`，即可通过 Bot API 发送。

路由令牌优先于应用令牌。未设置 `SLACK_BOT_TOKEN` 时读取 `SLACK_BOT_USER_OAUTH_TOKEN`。Slack 队列通知默认最多尝试三次，重试间隔为 10 秒和 60 秒。限流和临时故障允许重试，`channel_not_found` 等明确拒绝会终止任务。

`config::slack::Slack::from_env` 读取 Bot 令牌、`SLACK_SIGNING_SECRET`、`SLACK_CLIENT_ID` 和 `SLACK_CLIENT_SECRET`。调试输出隐藏令牌和两项密钥。`services.slack.timeout` 统一设置 Bot API 和 Webhook 的请求超时，单位为正整数秒，默认 10 秒。

安装到工作区时，在会话中保存一次性随机 `state`，跳转到 `openrust::slack::authorize_url(&state, ["chat:write", "incoming-webhook"])?`。回调中取出并删除会话里的 `state`，校验通过后再调用 `openrust::slack::install(&code).await?`。返回的 `Installation` 包含工作区信息、权限范围、Bot 令牌和可选 Webhook。请妥善保管令牌和 Webhook 地址。

使用 `slack::Route::channel("C0123").token(token)` 指定工作区机器人，或用 `slack::Route::webhook(url)` 指定 Webhook。字符串转换时仅将 `https://` 前缀识别为 Webhook。导入 `openrust::notification::Channel` 后可调用 `openrust::notification::Slack::send(route, message).await?`。旧接口需要 `NotificationRoute` 时用 `route.into()` 转换。

自定义渠道可在定义 `async fn send(route, message)` 的固有实现上使用 `#[openrust::notification::channel(name = "alerts")]`。宏会注册 Worker 任务，并支持在入队前通过可选的同步 `check(&message)` 校验消息。

类型化 Slack 和自定义渠道可使用 `notification::to(&recipient).send(notice).await?` 或 `notification::to(&recipients[..]).queue(notice).on_queue("alerts").await?`。缺少路由时跳过对应渠道。整批消息通过校验后才开始投递。

使用 `notification::Mail` 时，接收人实现 `ReceivesMail::mail_address`，通知实现 `ToMail::mail`。返回 `None` 仅跳过邮件。邮箱地址会追加到邮件原有的收件人列表。未显式覆盖时，队列邮件沿用邮件器的连接和队列，并在事务提交后派发。

在固有实现上使用 `#[openrust::notification]`。默认先处理 `mail` 和 `sms`，再按声明顺序处理 `slack` 和 `#[via(Channel)]` 方法。接收人实现 `ReceivesSms::sms_number`，返回 `None` 时仅跳过短信。`sms` 方法可返回文本或 `sms::Message`。队列短信复用直接排队时的加密投递任务。

保留 `let notices = notification::fake();` 以拦截类型化通知。用 `notices.assert_sent_to::<InvoicePaid>(&user)` 断言接收人，或通过 `notices.sent::<InvoicePaid>()` 查看消息。队列通知在事务提交后才可见。释放替身会恢复上一层记录器或真实投递。`ToMail` 须返回满足 `'static` 的邮件对象。

将原始请求头和 POST 正文字节传给 `openrust::slack::interactions`，并配置 `SLACK_SIGNING_SECRET`。处理器先验证签名和五分钟时间窗口，再解析表单。`#[slack::action]` 同时注册动作和加密队列任务。存在回复地址时，Worker 可调用 `Interaction::reply`、`update` 或 `delete`。

用 `Button::action`、`Select`、`Overflow`、`UsersSelect` 或 `ConversationsSelect` 构建类型化的 `slack::Message`。`slack::markdown!` 转义插入的普通文本，保留显式提及和链接。在 `to_slack` 中用 `SlackMessage::try_from(message)?` 转换。交互回复和更新可直接接收类型化消息。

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

用 `using_block_kit_template` 追加 Slack JSON 构建器导出的区块，用 `to_block_kit_builder_url` 查看载荷。按钮和确认对话框描述 Slack 中显示的交互。应用需要注册 Slack 交互 URL 并处理回调。

显式 `NotificationRoute::Slack` 的频道优先于消息的 `to` 频道。二者都未指定时使用配置中的默认频道。外部工作区可用 `SlackRoute::make` 传入频道和 Bot 令牌。外部工作区令牌入队时通过 `APP_KEY` 加密，默认工作区令牌在投递时从配置读取。

```rust
use openrust::{
    notifications::NotificationRoute,
    support::facades::Notification as Notifications,
};

Notifications::route("slack", NotificationRoute::Slack("C0123456789".into()))?
    .notify(&InvoicePaid)
    .await?;
```

Bot API 使用 `chat.postMessage`。应用测试时，可将本地模拟服务的 HTTP URL 配置为 `services.slack.notifications.endpoint`。在 Slack 内确认送达需要安装应用、授予 Bot 权限并使用获授权的工作区。

### Block Kit 选择器 {#slack-block-kit-selects}

用 `static_select` 添加应用定义选项的下拉菜单，用 `users_select` 选择 Slack 工作区用户。第一个参数设置占位文字。对接应用回调时请设置明确的动作 ID。两种选择器都能放在动作区块，也能作为段落区块的附属组件。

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

重复的静态选项键会覆盖已有选项，位置保持原样。`initial_option` 按原始键查找，遇到未知键会返回错误。发送给 Slack 的选项值会转为规范小写形式。`focus(false)` 会发送明确的 false 值。投递前可用 `to_array` 检查类型化消息。

### 标题、分隔线与图片 {#slack-block-kit-visual-blocks}

用 `header_block_with`、`divider_block_with` 和 `image_block_with` 配置区块标识、图片替代文字和标题。上下文区块中的图片可通过 `ContextBlock::image_with` 设置替代文字。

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

区块标识最多 255 字节。独立图片 URL 最多 3,000 字节，替代文字最多 2,000 字节。标题按字节上限截断并保留 UTF-8 字符边界。缺少替代文字字段会在投递前报错。

### 元数据与线程回复 {#slack-metadata-and-replies}

可用 `metadata` 添加结构化元数据，也可将可复用的 `EventMetadata` 传给 `with_metadata`。Slack 收到 JSON 格式的 `event_type` 和 `event_payload`，空载荷也发送为对象。请勿在 Slack 消息元数据中存放密钥。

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

用 `thread_timestamp` 传入父消息的时间戳字符串。通过 Bot API 发送时，`broadcast_reply(true)` 也会把回复分享到会话，`broadcast_reply(false)` 则只保留在线程内。可分别使用 `clear_thread_timestamp()` 或 `broadcast_reply(None)` 省略对应字段。Slack 负责验证事件模式和应用线程行为。

### 传入 Webhook {#slack-incoming-webhooks}

将 HTTP(S) Webhook URL 作为 Slack 路由，可通过传入 Webhook 投递同一个 `SlackMessage`，包括 Block Kit。Slack 根据 Webhook 的安装配置决定投递目标。请求使用 JSON，URL 本身就是凭据。

```rust
async fn send_to_webhook(webhook_url: &str) -> NotificationResult<()> {
    Notifications::route("slack", NotificationRoute::Slack(webhook_url.into()))?
        .notify(&InvoicePaid)
        .await?;
    Ok(())
}
```

请在应用的密钥存储中保存 URL。Webhook URL 入队时用 `APP_KEY` 加密，由 Worker 解密。投递要求 HTTPS，本地测试可使用回环 HTTP。重定向和非成功 HTTP 状态会使投递失败。

### 旧式 Slack 附件 {#slack-legacy-attachments}

已有 Webhook 集成需要 Slack 旧式附件时，实现 `to_legacy_slack` 并返回 `notifications::messages::SlackMessage`。Webhook 优先使用该消息，未提供时回退到 `to_slack` 返回的 Block Kit 消息。Bot API 使用 `to_slack`。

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

附件可以指定自己的颜色，省略时继承消息级别的颜色。使用 `field` 添加短字段，使用 `field_with` 配合 `long()` 让字段独占一行。`timestamp` 接收日期时间，`timestamp_after` 在当前时间上增加秒数。旧式附件沿用相同的 Webhook 传输、加密和重试行为。

## 测试通知

在测试应用中调用 `Notifications::fake()` 记录通知分派，渠道和队列不会执行。用 `assert_sent_to_once` 断言模型收件人，用 `assert_sent_on_demand_once` 断言按需收件人。匹配断言可检查渠道、语言、路由以及 `Notification::fake_data` 提供的数据。

```rust
let notifications = Notifications::fake()?;
let target = Notifications::route(
    "mail",
    NotificationRoute::Mail(vec!["ops@example.test".into()]),
)?;
target.notify(&notice).await?;
notifications.assert_sent_on_demand_once(notice.kind());
```
