# 短信

在应用 `Cargo.toml` 的 `[features].default` 中添加 `"sms"`，或通过 `./artisan install:init` 选装短信。完整安装 `./artisan install:full` 已包含此扩展。扩展自行加载短信配置并注册通知渠道和 Worker 处理器。队列连接和投递缓存可独立配置。

应用与 Worker 都需启用 `sms`。关闭时骨架跳过短信配置，框架不注册发送驱动与短信任务处理器。队列和缓存分别选择驱动，单机使用数据库队列与文件缓存即可，无需 Redis 或短信专用表。

`SMS_SENDER` 优先于 `SMS_DRIVER`，均未设置时使用 `log`。启动时在本地检查默认配置、驱动注册和队列配置。配置无效时返回 `openrust::foundation::StartupError::Sms`。

通过原生 `openrust_sms::sms` 模块使用应用的默认或具名短信配置发送消息。收件号码须带 `+` 和国家代码，发送时会移除空格、连字符、点和括号。

```rust
use openrust_sms::sms::{self, Message};

let result = sms::to("+1 (555) 555-0123")
    .sender("log")
    .send(Message::new("Your order shipped."))
    .await?;
```

`SentSms::id()` 返回可用的供应商消息 ID。`Message::from` 可为 Telnyx、Twilio、Vonage 及支持此功能的自定义驱动指定单条消息的发送方。日志驱动在本地记录投递，要求配置级发送方的供应商会拒绝逐条覆盖。

原生发送器支持逐条指定发送方时，`Message::from` 优先于具名配置的 `from` 及全局 `SMS_FROM`。发送方在实际发送或队列派发时确定，等待这两个操作均需要应用上下文。

通过 `queue` 将加密的文本短信派发给 Worker。使用 `SMS_QUEUE_CONNECTION` 与 `SMS_QUEUE` 配置短信默认队列，也可在待派发短信上覆盖。当前数据库事务提交后才派发短信。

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

测试中持有 `sms::fake()` 可记录当前应用的原生短信发送和队列派发。队列消息在事务提交后才计入记录。

```rust
let fake = sms::fake();
sms::to("+15555550123").send("Example message").await?;
fake.assert_sent_where(|message| message.to() == "+15555550123");
```

统一短信 API 使用与[文件存储](filesystem.md)相同的具名驱动设计。`Storage::disk` 按名称选择由已注册驱动支持的磁盘，`Sms::driver` 同样按名称选择由已注册供应商驱动支持的短信配置。多个配置可以复用同一驱动，并分别设置参数。

应用在 `sms` 配置段中提供默认的 `log` 配置。自定义配置加载器替换短信设置时，必须提供 `default` 及 `drivers` 下对应的具名配置；缺失设置会返回错误。

## 驱动生命周期 {#sms-driver-lifecycle}

`SmsManager` 沿用具名驱动模式。同一应用首次解析配置时创建驱动，后续调用复用该驱动及对应模板设置；不同配置、不同应用各自独立。调用 `default_driver` 或默认发送方法时读取当前默认配置名。

更新配置或注册替换工厂后，清除已解析驱动，再重新获取：

```rust
Sms::forget_drivers()?;
let sender = Sms::driver("aliyun")?;
```

`Sms::get_default_driver()` 返回当前默认配置名，不创建驱动。`forget_drivers` 影响之后的解析，已持有的 `SmsSender` 保留原驱动和设置。驱动创建失败后可以重试。常驻 Worker 修改配置后，按需重新生成配置缓存并重启 Worker。

## 内置供应商

在应用环境中通过 `SMS_SENDER` 选择默认配置，并给应用和 Worker 配置该供应商的凭据。内置与自定义供应商都使用同一个 `Sms::driver` 入口。

| 配置 | 支持的内容 | 环境变量 |
| --- | --- | --- |
| `log`（默认） | 纯文本和模板。应用日志记录号码尾号和消息类型。 | 无 |
| `telnyx` | 文本 | `TELNYX_KEY` 或 `TELNYX_API_KEY`，`SMS_FROM` 或 `TELNYX_MESSAGING_PROFILE_ID` |
| `vonage` | 纯文本 | `SMS_VONAGE_API_KEY`、`SMS_VONAGE_API_SECRET`、`SMS_VONAGE_FROM` |
| `twilio` | 纯文本和厂商审核模板，模板使用具名变量 | `SMS_TWILIO_ACCOUNT_SID`、`SMS_TWILIO_API_KEY_SID`、`SMS_TWILIO_API_KEY_SECRET`，以及 `SMS_TWILIO_FROM` 或 `SMS_TWILIO_MESSAGING_SERVICE_SID` |
| `aliyun` | 中国内地审核模板，以及通过 SendMessageToGlobe 发送国际纯文本 | `SMS_ALIYUN_ACCESS_KEY_ID`, `SMS_ALIYUN_ACCESS_KEY_SECRET`. 内地模板用 `SMS_ALIYUN_SIGN_NAME`。国际文本可设 `SMS_ALIYUN_SENDER_ID` 和 `SMS_ALIYUN_MESSAGE_TYPE`（`OTP`、`NOTIFY`、`MKT`）。 |
| `tencent` | 厂商审核模板，使用按顺序排列的变量 | `SMS_TENCENT_SECRET_ID`、`SMS_TENCENT_SECRET_KEY`、`SMS_TENCENT_SDK_APP_ID`、按需设置 `SMS_TENCENT_SIGN_NAME`，以及 `SMS_TENCENT_REGION`（默认 `ap-guangzhou`） |
| `smsbao` | 内地和国际文本 | `SMS_SMSBAO_USERNAME`, `SMS_SMSBAO_API_KEY` |
| `yunpian` | 内地文本或具名模板，以及国际文本 | `SMS_YUNPIAN_API_KEY` |

## 发送短信

日常发送使用默认配置。业务需要指定某个供应商或账号时，可以直接传入配置名。

```rust
use openrust_sms::Sms;

Sms::send_text("+85255550123", "Your order has shipped.").await?;

Sms::driver("aliyun")?
    .send_template("+8613800138000", "login_code", [("code", "123456")])
    .await?;
assert_eq!(receipt["accepted"], true);
```

默认的 `log` 驱动记录消息类型和号码末四位。需要真实发送时，将 `SMS_SENDER` 设为相应供应商或具名配置。

## 配置

### 开发环境使用 log

省略 `SMS_SENDER` 或设为 `log`。下面的调用只记录消息类型和号码末四位，无需联系短信供应商。

```dotenv
SMS_SENDER=log
```

```rust
Sms::send_text("+8613800138000", "本地短信测试").await?;
```

### 阿里云同时发送内地和国际短信

使用阿里云时，设定 `SMS_SENDER=aliyun`，填写 `SMS_ALIYUN_ACCESS_KEY_ID` 和 `SMS_ALIYUN_ACCESS_KEY_SECRET`。内地模板需要 `SMS_ALIYUN_SIGN_NAME`，国际文本按目标市场要求填写 `SMS_ALIYUN_SENDER_ID`。省略 `SMS_ALIYUN_MARKET` 时，同一个配置可以向两个市场发送，驱动根据收件号码选择接口和端点。国际及港澳台号码使用 `+` 和国家或地区区号。

自动选择市场时，内地号码也要带 `+` 和国家或地区区号。只有明确将配置限制为 `mainland` 时，才接受 11 位内地本地手机号。

在配置的 `templates` 下将业务模板名映射到供应商模板 ID。腾讯云这类按顺序接收变量的接口，可以用包含 `id` 和 `parameter_order` 的配置，将具名变量转换成厂商要求的顺序。各市场独有的参数写在 `markets.mainland` 或 `markets.international` 下，共用凭据填在配置外层。

下例是现有 `aliyun` 配置的补充字段。仅在使用自定义端点时设置 `SMS_ALIYUN_GLOBAL_ENDPOINT`。如果某个市场使用独立账号，可在相应市场下覆盖两个凭据字段。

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

驱动会在发起请求前校验消息类型。阿里云内地短信需要审核通过的签名和模板，这里接入的国际接口接收纯文本。业务已经持有供应商模板 ID 时，可以通过 `SmsMessage::template` 构造消息并调用驱动的 `send`。

同一个业务模板名可以在一个市场使用厂商模板 ID，在另一个市场使用正文。在 `markets.international` 的 `templates` 中加入同名映射即可覆盖共用设置。`{code}` 这样的占位符取自调用时传入的具名参数，缺少参数时在发送请求前报错。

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

### 短信宝单账号发送内地和国际短信

在 `.env` 填写用户名和 API Key。省略 `SMS_SMSBAO_MARKET`，驱动会根据收件号码选择内地或国际接口。

```dotenv
SMS_SENDER=smsbao
SMS_SMSBAO_USERNAME=your-username
SMS_SMSBAO_API_KEY=your-api-key
```

传入带审核签名的完整正文。发送到中国内地以外的号码时，带上 `+` 和国家或地区区号。

```rust
Sms::send_text("+8613800138000", "【示例商店】您的订单已发货。").await?;
Sms::send_text("+85255550123", "【示例商店】您的订单已发货。").await?;
```

### 云片单账号

在 `.env` 里设置默认配置和 API Key。

```dotenv
SMS_SENDER=yunpian
SMS_YUNPIAN_API_KEY=your-api-key
```

发送带已审核签名的完整正文，驱动按号码选择内地或国际市场。

```rust
Sms::send_text("+8613800138000", "〖示例商店〗您的订单已发货。").await?;
```

### 腾讯云模板按顺序传参

在 `.env` 里配置腾讯云凭据、应用 ID 和已审核签名。

```dotenv
SMS_SENDER=tencent
SMS_TENCENT_SECRET_ID=your-secret-id
SMS_TENCENT_SECRET_KEY=your-secret-key
SMS_TENCENT_SDK_APP_ID=your-app-id
SMS_TENCENT_SIGN_NAME="Your Brand"
```

把下面的字段加到 `sms` 配置段的 `drivers.tencent`，将 `id` 换成审核通过的模板 ID。

```rust
"templates": {
    "login_code": {
        "id": "123456",
        "parameter_order": ["code", "minutes"],
    },
},
```

业务代码传入具名参数即可。即使调用时先写 `minutes`，OpenRust 也会按配置先发送 `code`。

```rust
Sms::send_template(
    "+8613800138000",
    "login_code",
    [("minutes", "5"), ("code", "246810")],
)
.await?;
```

### Twilio 同时发送文本和模板

在 `.env` 里填写账号 SID、API Key 和发送号码。使用 Messaging Service 时，可用 `SMS_TWILIO_MESSAGING_SERVICE_SID` 指定服务。

```dotenv
SMS_SENDER=twilio
SMS_TWILIO_ACCOUNT_SID=ACyour_account_sid
SMS_TWILIO_API_KEY_SID=SKyour_api_key_sid
SMS_TWILIO_API_KEY_SECRET=your-api-key-secret
SMS_TWILIO_FROM=+12025550100
```

把下面的字段加到 `sms` 配置段的 `drivers.twilio`，将示例 ID 换成你的 Twilio Content SID。

```rust
"templates": {
    "order_shipped": "HXyour_content_sid",
},
```

两次调用都使用同一个 Twilio 配置。模板变量的键按实际模板填写。

```rust
let sms = Sms::driver("twilio")?;
sms.send_text("+12025550123", "您的订单已发货。").await?;
sms.send_template("+12025550123", "order_shipped", [("1", "A1024")])
    .await?;
assert_eq!(receipt["accepted"], true);
```

### Vonage 发送纯文本

设置 `SMS_SENDER=vonage` 并填写 Vonage 凭据及发送身份。每个具名配置在 `sms` 配置段中独立设置 `api_key`、`api_secret`、`from` 和可选的 `endpoint`。驱动自动选择 Unicode 编码。需要业务跟踪标识或送达回执地址时，在配置中设置 `client_reference` 和 `status_callback`。

```dotenv
SMS_SENDER=vonage
SMS_VONAGE_API_KEY=your-key
SMS_VONAGE_API_SECRET=your-secret
SMS_VONAGE_FROM=YourBrand
```

```rust
Sms::send_text("+12025550123", "您的订单已发货。").await?;
```

## 通知和 Worker

短信扩展注册 `sms` 通知渠道。需要固定具名配置时，可用 `ChannelManager::extend` 注册 `SmsChannel::using("aliyun")`。实现 `to_sms` 并返回 `SmsMessage`，统一提供纯文本、供应商审核模板或配置中的业务模板。渠道从 `sms` 路由键下的 `NotificationRoute::Sms` 获取号码，并传给该方法。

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

队列保存选中的配置名和消息。Worker 使用相同的渠道和配置名，从自身配置解析模板并读取凭据。Redis 队列可用 `./artisan queue:work redis` 启动 Worker。配置改名前先消费旧任务，或保留原名称直到旧任务完成。修改配置后，如已启用配置缓存，需重新生成并重启常驻 Worker。

发送验证码等敏感内容时，可以覆写 `Notification::should_encrypt`，为短信渠道返回 `true`。派发端和 Worker 须使用同一个有效的应用加密密钥。队列和失败任务保存密文，厂商凭据仍由 Worker 从自身配置读取。

## 提交结果和送达

`send_text`、`send_template` 和 `SmsSender::submit` 返回 `SmsSubmission`，包含供应商、提交状态和厂商消息 ID（如有）。`Logged` 表示本地已记录，`Accepted` 表示厂商已受理。业务可以保存该结果，在验证厂商回执或主动查询后，用供应商和消息 ID 调用 `record_delivery` 更新送达状态。底层 `send` 仍返回厂商原始响应。

### 排队短信的投递状态

使用 `QUEUE_CONNECTION` 选择队列连接。短信通过框架缓存记录投递状态，默认使用 `CACHE_STORE`。也可以将 `SMS_DELIVERY_STORE` 指向 `config/cache.rs` 中已配置的仓储，与队列独立选择。例如，Redis 队列可以搭配数据库缓存，数据库缓存使用框架的通用缓存表。所有派发端和 Worker 必须使用同一共享仓储。内置 `database`、`redis` 和 `file` 支持原子更新。跨主机使用 `file` 时，共享文件系统须支持文件锁、原子重命名和持久写入。自定义仓储需要支持原子比较并更新，并能保留已提交状态。仓储不具备所需能力时，排队派发会失败。

每次派发分配一个投递 ID。Worker 原子领取并持久化 `submitting` 后才请求供应商。已受理结果会在触发 `NotificationSent` 前持久化。只有供应商明确未受理且错误可重试时，任务才可按队列策略使用原 ID 重试。遇到响应丢失、结果不明、领取后进程中断或投递记录缺失时，自动重试、`queue:retry` 和重放都不会补发。

可用 `Sms::queued_status(id)` 查询状态。验证回执或厂商查询结果，且能唯一匹配这笔投递时，可用 `Sms::confirm_queued_acceptance(id, &submission)` 确认受理。查无记录、匹配不唯一或回执延迟时继续核对。

切换投递缓存仓储时，先处理完待消费任务，或迁移并核对当前缓存记录再恢复。旧版本使用独立文件保存状态的待处理任务，在缺少缓存记录时会停止发送。清空仓储或驱逐投递记录也会阻止对应任务继续发送。如果应用缓存经常清空，可以配置具名仓储。旧备份或落后的缓存副本可能使已发送的任务回到可发送状态。切换到这类缓存前先暂停派发端和 Worker，并按供应商证据对账后再重放。

## 注册供应商 {#custom-sms-providers}

在应用服务提供者的 `register` 中解析 `SmsManager`，调用 `extend` 注册工厂。工厂接收选中的配置，返回实现 `SmsDriver` 的驱动。多个具名配置可以复用同一驱动。


下面是使用共享 HTTP 客户端的完整纯文本驱动，注册 `example` 工厂。放入应用 Provider 模块，在 `bootstrap/providers.rs` 加入 `ExampleSmsProvider`。接入实际供应商时替换端点协议与回执校验；示例不发送供应商审核模板。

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

在 `sms` 配置段的 `drivers` 中增加具名配置，例如 `"example_primary": {"driver":"example", "endpoint":"https://sms.example/api/messages"}`。密钥由环境配置提供。按名称发送：

```rust
use openrust_sms::{Sms, SmsMessage};

let receipt = Sms::driver("example_primary")?
    .send(SmsMessage::new("+12025550123", "Hello")?)
    .await?;
assert_eq!(receipt["accepted"], true);
```

同一工厂可供多个具名配置使用，每个配置保留独立快照。替换工厂只影响新解析的发送器；调用 `Sms::forget_drivers()` 重建缓存，已有 `SmsSender` 句柄继续保留旧快照。HTTP、Artisan 和 Worker 各进程均须注册 Provider：队列通知只序列化配置名和消息，不序列化闭包、端点凭据或发送器对象。集群各 Worker 部署相同 Provider 和具名配置，投递记录复用现有共享数据库与队列。测试端点返回成功回执不代表运营商实际送达。
