# 邮件

## 生成邮件类型 {#generating-mailables}

用 Artisan 生成 Rust 邮件类型。用 `--view` 同时生成 Blade 模板，用 `--test` 生成配套功能测试。

```sh
./artisan make:mail OrderShipped
./artisan make:mail Billing/InvoiceReady --view=mail.billing.invoice --test
```

在终端运行不带名称的 `./artisan make:mail`，可输入类型名称并选择 Markdown 视图、空白 Blade 视图或不创建视图。传入选项时，Artisan 只询问名称。使用 `--no-interaction` 或管道输入时，需显式提供名称。

生成的类型位于 `app/mail`，文件和模块目录使用 snake_case。构建前需在上级 `mod.rs` 声明生成的模块。默认视图名以 `mail.` 开头，后接连字符格式的名称各段。`--force` 可覆盖 Rust 源码，已有视图会保留。应用可在 `stubs/` 覆盖源码模板。

## 发送邮件

实现 `Mailable`，提供信封和内容。通过 `Mail::to` 添加收件人。可用 `Mail::mailer(Some("smtp"))` 选择命名邮件器，或覆盖 `Mailable::mailer`。

```rust
use openrust::{
    mail::{MailResult, Mailable, mailables::{Content, Envelope}},
    support::facades::Mail,
};

pub struct OrderShipped;

impl Mailable for OrderShipped {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope { subject: "Order shipped".into(), ..Envelope::default() })
    }

    fn content(&self) -> MailResult<Content> {
        Ok(Content { text: Some("Your order is on its way.".into()), ..Content::default() })
    }
}

pub async fn send_order() -> MailResult<()> {
    Mail::to("customer@example.test")?.send(&OrderShipped).await?;
    Ok(())
}
```

`Content` 支持文本、HTML 和带数据的命名视图。可用 `view` 和 `text_view` 生成两种 MIME 正文。附件提供字节、文件名和 MIME 类型，自定义邮件头通过 `headers` 提供。密送地址保留在投递信封中，邮件头会移除 Bcc。

MIME 的 `Date` 邮件头使用组装邮件时应用时钟的 UTC 时间。读取已组装邮件的延迟附件时保留原日期。入队邮件由 Worker 使用自身的应用时钟组装。

### 附件 {#attachments}

从 `Mailable::attachment_sources` 返回附件来源。用 `Attachment::from_path` 读取本地文件，`from_storage` 读取默认磁盘，`from_storage_disk` 读取指定磁盘，`from_data` 接收生成的字节。用 `r#as` 设置显示名称，用 `with_mime` 覆盖 MIME 类型。

```rust
use openrust::mail::{
    MailResult,
    mailables::{Attachment, AttachmentSource},
};

impl Mailable for MonthlyReport {
    fn attachment_sources(&self) -> MailResult<Vec<AttachmentSource>> {
        Ok(vec![
            Attachment::from_path(&self.local_report),
            Attachment::from_storage("reports/monthly.csv"),
            Attachment::from_storage_disk("s3", "reports/annual.pdf")
                .r#as("annual-report.pdf")
                .with_mime("application/pdf"),
            Attachment::from_data(self.generated_report.clone(), "summary.csv")
                .with_mime("text/csv"),
        ])
    }
}
```

文件和磁盘附件默认使用文件名。S3 优先使用对象的内容类型。本地文件先检测类型，再按扩展名回退。生成字节的默认类型是 `application/octet-stream`。发送时才读取文件或磁盘，队列中的邮件由 Worker 读取，因此路径或磁盘必须对 Worker 可用。生成的字节随队列载荷保存。

用 `Attachment::from_uploaded_file(&file)` 附加 HTTP 请求中的上传文件。默认使用客户端提供的文件名和检测到的 MIME 类型，无法识别时采用客户端声明的类型。上传字节随队列邮件保存。用 `Attachment::from_cloud_storage(path)?` 选择 `filesystems.cloud` 配置的磁盘，默认是 `s3`。

`mail::Attachment::from_url(url)` 直接返回附件，渲染和入队时校验地址。原有的 `mail::mailables::Attachment::from_url(url)?` 在构造时校验。`Message::attach` 和 `Message::embed` 均可接收路径、上传文件、URL 和内存附件。遍历 `email.attachments()` 时可用 `content_id()` 识别内嵌图片。

`Email::attachments()` 和 Resend 请求保留 `Message::attach` 与 `Message::embed` 的调用顺序和 Content-ID，也适用于 Resend 托管模板。文件名相同的附件各自保留。有 HTML 正文时，MIME 将内嵌图片与 HTML 放在同一组，各组内保留声明顺序。没有 HTML 时，这些文件按声明顺序作为普通 MIME 附件发送。

`mail::Attachment::from_url(url)` 只接受不含凭据的绝对 HTTPS 地址，下载不跟随重定向。`Message::attach` 可接收字节附件或延迟读取的来源。相对路径以应用根目录为准。`Attachment::from_upload(file).await?` 立即读取上传文件。Resend 通过 `path` 自行下载 URL 附件。用 `email.to_mime().await?` 获取包含附件的完整 MIME。每封邮件由本地读取的附件（含本地下载和内嵌图片）共用 25 MiB 限额。下载的附件超过剩余限额时，Worker 在本次尝试将任务标记为失败。发送前可用 `Email::attachment_sources()` 查看延迟来源。

### 内嵌附件 {#inline-attachments}

从 `Mailable::inline_attachments` 返回 `InlineAttachment`，用 `cid()` 取得图片地址。视图和附件使用相同的 Content-ID。

```rust
let logo = InlineAttachment::new("logo@example.test", Attachment {
    name: "logo.png".into(),
    mime: "image/png".into(),
    bytes: logo_bytes,
});
let image_src = logo.cid();
```

将 `image_src` 传入 Blade 的 `<img src="{{ $image_src }}">`，也可用它作为 Markdown 图片的地址。Worker 随任务收到图片字节。SMTP 等原始 MIME 传输会将图片与 HTML 一起发送，浏览器预览把匹配的图片地址转换成数据 URL。Postmark、Resend 和 Cloudflare 通过 JSON 附件字段传递原文件名和 Content-ID。Mailgun 表单 API 用 Content-ID 作为内嵌分段的文件名，使其与 HTML 引用匹配。Mailgun 原始 MIME 模式保留原文件名。

### 可附加对象 {#attachable-objects}

领域对象负责选择附件时，实现 `Attachable`。在邮件类型返回附件来源时，用 `to_mail_attachment()` 转换对象。

```rust
use openrust::{
    contracts::mail::Attachable,
    mail::{MailResult, mailables::{Attachment, AttachmentSource}},
};

struct Report(String);

impl Attachable for Report {
    fn to_mail_attachment(&self) -> MailResult<AttachmentSource> {
        Ok(Attachment::from_url(&self.0)?.r#as("report.pdf"))
    }
}
```

### 标签和元数据 {#tags-and-metadata}

设置 `Envelope::tags` 和 `Envelope::metadata` 来分组和追踪邮件。两个字段都会随队列邮件保存。

```rust
impl Mailable for OrderShipped {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            subject: "Order shipped".into(),
            tags: vec!["shipment".into()],
            metadata: [("order-id".into(), "R123".into())].into(),
            ..Envelope::default()
        })
    }
}
```

测试中可用 `assert_has_tag` 和 `assert_has_metadata` 核对声明。SMTP 和原始 MIME 使用 `X-Tag` 和 `X-Metadata-*` 头。Mailgun 的结构化 API 把标签映射为 `o:tag`，元数据映射为 `v:*`。Postmark 接受一个标签和一组元数据。SES 和 SES v2 将信封元数据追加到配置的供应商标签。Resend 将标签作为名称与值发送，元数据保留在邮件头中。Cloudflare 在邮件头中保存元数据和最后一个标签。

### 定制邮件消息 {#customizing-the-message}

在服务提供者启动时向应用的 `MailManager` 注册邮件定制回调，并在 `Envelope::using` 按执行顺序列出。回调收到 `MessageDraft`，其中包含信封、邮件头及已渲染的文本和 HTML。回调在读取声明的附件和触发投递事件之前执行，也可以向草稿添加附件。

```rust
manager.register_message_customizer("shipment.tracking", |draft, data| {
    if let Some(code) = data["code"].as_str() {
        draft.headers.text.insert("X-Tracking-Code".into(), code.into());
    }
    Ok(())
})?;
```

```rust
impl Mailable for OrderShipped {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            subject: "Order shipped".into(),
            using: vec![
                MessageCustomization::new("shipment.tracking", serde_json::json!({"code":"R123"})),
            ],
            ..Envelope::default()
        })
    }
}
```

队列邮件保存回调名称和 JSON 数据。Worker 应用注册同名回调，并在每次投递尝试时执行。回调缺失或返回错误时，本次尝试停止。邮件预览使用原始内容。

## 配置

使用 `registrar.mail().extend("custom", async |app, definition| { ... })` 注册异步传输工厂，驱动名不区分大小写。通过 `definition.name()` 和 `definition.settings::<Settings>()?` 读取邮件器名称及其专属设置。首次发送时才执行工厂，初始化失败后下次发送会重试。

使用 `openrust::config::mail::MailerConfig`，通过 `registrar.mail().add_mailer("reports", MailerConfig::custom("custom").settings(options))` 注册进程内参数。工厂可借用原始对象，替换内置传输时可通过 `definition.config()` 查看类型化配置。读取 JSON 配置请使用 `definition.json_settings::<Settings>()?`。每个 Worker 启动时都需要注册进程内对象。

在解析邮件器前，通过 `registrar.mail().configure(config)` 注册 `openrust::config::mail::Mail::from_env(env)` 返回的配置，替换邮件器列表、默认邮件器、发件人、队列和标识，保留 Markdown 选项。默认发件人的显示名依次取 `MAIL_FROM_NAME`、`APP_NAME`。邮件上显式指定的发件人优先。Markdown 页眉和页脚使用 `app.name`。模板可通过 `mail_logo` 读取 `MAIL_LOGO_URL`。用 `Address::new(email).with_name(name)` 创建带显示名的邮箱地址。MIME 和 API 投递使用国际化域名的 ASCII 形式。

`mail::to(["a@example.com", "b@example.com"]).cc(&copies).mailer("reports")` 按顺序追加收件人并为发送或排队指定邮件器，也可以从 `mail::mailer("reports")` 开始。`Recipients` 支持单个地址、数组、向量和可转换为地址的借用切片。若 `&User` 可转换为 `Address`，也可传入 `&Authenticated<User>`。

用 `Message::new().subject("报告").text("已生成").attach(Attachment::from_bytes("data", "report.txt"))` 构建邮件。自定义传输需将 `Transport::send` 的参数由 `&Message` 改为 `&Email`，后者是已组装的邮件。

`Email::id()` 标识一次投递。Resend 将它用作幂等键，Worker 重试相同队列载荷时沿用该值。`SentMessage::id()` 返回供应商提供的回执 ID，没有回执时为 `None`。自定义传输可读取 `to()`、`cc()`、`bcc()`、`html()` 和 `text()`。`has_to`、`has_cc` 和 `has_bcc` 支持 Unicode 和 ASCII 两种域名形式。

`mail::render(message)?` 同步返回 `Email`，无需收件人，不发送邮件，也不读取异步附件源。路由直接返回该邮件时优先显示 HTML，其次是纯文本，两者都没有时返回空 HTML。没有收件人时，`formatted()` 返回空字节向量。即使没有收件人，也可用 `email.to_mime().await?` 导出包含邮件头和附件的预览。实际发送仍需收件人。

对 `OrderShipped` 使用 `#[derive(openrust::mail::Mailable)]`，默认主题为 `Order Shipped`，视图为 `mail.order-shipped`。可用 `#[mail(subject = "Order {id}", view = "mail.order", text = "mail.order-text")]` 覆盖。地址字段使用 `#[mail(to)]`、`cc`、`bcc` 或 `reply_to`。标有 `#[mail(attach)]` 的字段不进入视图数据。路由可直接返回派生邮件。手写邮件只需实现 `build()`。已有的 `envelope()` 和 `content()` 实现由默认构建方法调用。

```rust
use openrust::mail::{Mailable, Message};

struct OrderShipped { id: u64 }

impl Mailable for OrderShipped {
    fn build(&self) -> openrust::Result<Message> {
        Ok(Message::new()
            .subject(format!("Order {}", self.id))
            .text("Your order has shipped."))
    }
}
```

自定义传输返回 `SentMessage::new(id)`，没有供应商 ID 时返回 `SentMessage::default()`。`mail::send` 返回该回执。借用式门面与 `MessageSent` 事件使用 `DeliveredMessage`，通过 `message` 读取已组装邮件，通过 `receipt` 读取回执。

内置传输写入 `X-Resend-Email-ID` 等供应商回执头时，`message.formatted()` 和 `message.to_mime().await?` 均包含该头。读取延迟附件后，完整 MIME 仍保留该头。

`Message::tag("type", "receipt")` 为 Resend 和 SES 添加键值标签。名称和值分别限 1 至 256 个 ASCII 字母、数字、下划线或连字符。`Message::with` 保存可序列化的 `TransportOption`，排队后仍可通过 `Email::option::<T>()?` 读取。可传入 `resend::Topic::new(id)` 或 `resend::Template::new(id).variable("name", name)`。Resend 托管模板提供正文，不能与 HTML 或纯文本正文同时使用。

`Message::new().view(view)` 渲染 HTML，并开启 `mail_text` 再次渲染以生成纯文本。显式 `text()` 无论调用先后均优先。`html()` 和 `text()` 也可分别传入视图。邮件视图保留应用共享数据与本地数据，不注入请求共享数据、会话、验证错误和旧输入。

用 `mail::send(message).await?` 立即发送，或用 `mail::to(address).queue(message).on_connection("redis").on_queue("emails").await?` 排队。两者都在等待时才执行，事务中的派发会等到提交后进行。门面仍可使用 `Mail::to(address)?.send(&message).await?` 借用邮件对象。

`mail::to(address).send_background(message)?` 在返回前渲染模板并检查收件人。事务提交后才启动投递，回滚时丢弃。应用关停会等待已接收的任务。异步附件读取和传输失败由异常处理器报告。后台发送不提供持久化队列保证。

用 `MAIL_QUEUE_CONNECTION` 和 `MAIL_QUEUE` 设置邮件入队的默认连接和队列。发送时可分别覆盖这两个值。传输未注册、队列连接不存在、组合邮件器列表为空或存在循环引用时，启动返回 `StartupError::Mail`。

`config/mail.rs` 定义默认邮件器、命名邮件器和发件人。骨架默认使用 `log` 驱动，在 debug 级别写入 MIME 邮件。`array` 驱动可通过 `Mailer::sent` 检查当前应用的邮件。

应用在 `booted` 回调结束后校验最终的 `mail` 配置，包括默认邮件器、已注册的传输、组合邮件器和队列引用。显式提供的 `mail` 配置段必须为对象。邮件器在投递需要时才连接供应商。

使用 SMTP 时设置 `MAIL_MAILER=smtp`，再配置 `MAIL_HOST`、`MAIL_PORT` 或 `MAIL_URL`。URL 覆盖其提供的连接字段。`smtps` 使用隐式 TLS。`smtp` 在服务器支持时使用 STARTTLS，配置凭据时必须成功升级 TLS。

SMTP 默认使用系统信任库校验证书链和服务器主机名。私有 CA 可通过进程环境变量 `SSL_CERT_FILE` 或 `SSL_CERT_DIR` 提供受信任证书；发信进程和 Worker 应使用相同的信任配置。

SMTP 信封地址保留带引号的本地部分。显示名称包含 CR 或 LF 时返回邮件组装错误。无效或超长服务端回复，以及 STARTTLS 回复后夹带的明文会使投递失败；协议错误不回显服务端回复或凭据。原始 SMTP 数据会转义 CR、LF 和 CRLF 后的行首点，防止提前结束邮件正文。

选择 `sendmail` 可运行 `MAIL_SENDMAIL_PATH` 配置的程序，支持通过标准输入输出进行 SMTP 的 `-bs` 模式，以及从标准输入投递邮件的 `-t` 模式。

选择 `ses`、`ses-v2`、`postmark`、`resend`、`mailgun` 或 `cloudflare` 通过供应商投递。先在 `config/services.rs` 配置对应服务，再用 `MAIL_MAILER` 选择邮件器。

- SES 和 SES v2 使用 AWS 凭据或 AWS SDK 凭据链。SES v2 支持 `ConfigurationSetName`、`EmailTags` 和 `ListManagementOptions` 等邮件器选项。单封邮件可用 `X-SES-TENANT-NAME` 或 `X-SES-LIST-MANAGEMENT-OPTIONS` 头覆盖邮件器的对应选项，列表头可写为 `contactListName=updates; topicName=weekly`。SES v2 从原始邮件的 `From` 头读取发件人地址和显示名。
- Postmark 使用 `POSTMARK_TOKEN`，Resend 使用 `RESEND_KEY`。
- Mailgun 使用 `MAILGUN_DOMAIN` 和 `MAILGUN_SECRET`。使用 EU API 时设置 `MAILGUN_ENDPOINT=api.eu.mailgun.net`。默认 `https` 方案提交已组装的 MIME 邮件。若要提交 multipart 字段，将 `scheme` 设为 `api`。
- Cloudflare 使用 `CLOUDFLARE_ACCOUNT_ID` 和 `CLOUDFLARE_KEY`。

在 `config/mail.rs` 中，`failover` 在当前邮件器发送失败时切换，`roundrobin` 轮流使用邮件器。两者均通过 `mailers` 指定邮件器列表，并在 `retry_after` 秒内跳过失败的传输。

## Markdown 邮件

将 `Content::markdown` 设为包含 CommonMark 的命名 Blade 视图。邮件器生成 HTML 和纯文本两种版本，并将主题样式内联到 HTML。框架自带默认主题。若要使用应用样式，设置 `MAIL_MARKDOWN_THEME=receipt`，再将 `receipt.css` 放到 `resources/views/vendor/mail/html/themes/`。可通过 `text_view` 提供自己的纯文本版本。

```rust
let content = Content {
    markdown: Some("markdown-receipt".into()),
    with: [("name".into(), serde_json::json!("Sam"))].into_iter().collect(),
    ..Content::default()
};
```

### 生成 Markdown 邮件 {#generating-markdown-mailables}

用 `--markdown` 生成使用邮件组件的 Blade 模板。声明模块并重新构建后即可使用新类型。两个视图选项同时出现时选择 Markdown 模板。

```sh
./artisan make:mail Orders/ShipmentNotice --markdown=mail.orders.shipment
```

### 编写 Markdown 邮件 {#writing-markdown-messages}

用 `<x-mail::message>` 包裹 Markdown 邮件视图。组件使用应用名称和 URL 生成页眉，同时添加页脚。用名为 `subcopy` 的插槽添加补充说明。按钮支持 `url`、`color` 和 `align`。面板正文按 Markdown 渲染。表格组件在 HTML 中渲染 Markdown 表格，生成纯文本时省略该表格。

可用 `<x-mail::header url="https://example.com">`、`<x-mail::footer>` 和 `<x-mail::subcopy>` 分别添加独立的页眉、页脚和补充说明。默认页脚按应用时区显示年份，并按邮件语言查找 `All rights reserved.`。可在对应语言的 JSON 翻译文件中添加这个键。

```blade
<x-mail::message>
# Order ready

<x-mail::button :url="$url" color="success">
Review order
</x-mail::button>

<x-mail::panel>Keep this receipt for your records.</x-mail::panel>

<x-mail::table>
| Item | Qty |
| --- | ---: |
| Book | 1 |
</x-mail::table>

<x-slot:subcopy>Contact support if you have questions.</x-slot:subcopy>
</x-mail::message>
```

用 `<x-mail::layout>` 包裹整个视图，即可自行组合邮件区块。命名插槽为 `head`、`header`、`subcopy` 和 `footer`。`head` 接收写入 HTML 文档头部的内容，纯文本邮件会省略该插槽。

```blade
<x-mail::layout>
<x-slot:header>
<x-mail::header :url="$url">订单</x-mail::header>
</x-slot:header>

# 订单已就绪

<x-slot:footer>
<x-mail::footer>感谢您的订购。</x-mail::footer>
</x-slot:footer>
</x-mail::layout>
```

### 自定义 Markdown 布局 {#customizing-the-components}

将 HTML、纯文本布局、组件模板和默认样式表发布到 `resources/views/vendor/mail`。

修改 `html/` 或 `text/` 下的 `header.blade.html`、`footer.blade.html` 和 `subcopy.blade.html` 即可定制这些区块。内置 `message` 模板也使用这三份模板。

发布后的默认布局用 `$mail_content` 放置组装好的内容，邮件表格默认宽 570 px 并适应窄屏。使用显式布局时，自定义模板可用 `$slot` 放置正文，再单独安排 `$header`、`$subcopy` 和 `$footer`。

#### 自定义单封邮件的 CSS {#customizing-the-css}

将 `receipt.css` 放到 `resources/views/vendor/mail/html/themes/`，并在邮件的 `Content` 中设定 `theme: Some("receipt".into())`。

```rust
use openrust::mail::mailables::Content;

let content = Content {
    markdown: Some("mail.receipt".into()),
    theme: Some("receipt".into()),
    ..Content::default()
};
```

主题应用于该 Markdown 邮件的 HTML 版本，队列投递也会采用同一设置。未指定主题或提供空字符串时，邮件器采用应用的 Markdown 主题。应用在入队前从视图和主题目录读取样式表。

### Markdown 扩展与安全编码 {#markdown-extensions-and-encoding}

CommonMark 和表格始终可用。在 `config/mail.rs` 的 `mail.markdown.extensions` 中填写需要启用的扩展名，默认为空。支持 `strikethrough`、`task_lists`、`footnotes` 和 `smart_punctuation`。未知扩展名会导致邮件器返回配置错误。

将 `mail.markdown.secured_encoding` 设为 `true` 后，Markdown 正文中通过 `{{ $value }}` 插入的字符串按字面显示。比如值为 `[View](https://example.com)` 时，邮件会原样显示该文本。模板可以写 `[View]({{ $url }})` 来动态指定链接目的地。HTML 转义和 URL 过滤仍然生效。该选项默认关闭，按应用生效，涵盖自动生成的纯文本邮件。

```sh
./artisan vendor:publish --tag=mail-views
```

编辑 `html/layout.blade.html` 和 `text/layout.blade.html` 可添加页眉、页脚或外层内容。保留 `{!! $slot !!}` 作为渲染后正文的位置。修改 `html/themes/default.css` 可更新默认主题。`mail.markdown.paths` 中的相对路径按应用根目录解析，按声明顺序查找，随后使用标准发布目录。只有传入 `--force` 才会覆盖已有文件。

## 邮件入队

让 `Mailable::queue_options` 返回队列选项后，`send` 会将邮件入队。`send_now` 立即发送。`PendingMail::queue` 接收连接、队列、延迟和可选事务。`after_commit` 将分派延后至事务提交。应用在入队前渲染命名视图，并使用应用密钥加密邮件快照。Worker 解密后读取外部附件。轮换密钥时请保留旧密钥，直到在途任务处理完毕。`Email::decrypt` 可读取加密的 `email` 字段，不下载外部文件。用 `./artisan queue:work --stop-when-empty` 消费邮件队列。

队列邮件和邮件通知默认最多尝试三次，重试间隔为 10 秒和 60 秒。邮件 HTTP API 或附件下载返回 4xx 时停止重试，408、409 和 429 除外。附件总量超限也会停止重试。

导入 `openrust::time::ToSpan` 后，可用 `DispatchOptions::default().delay(10.minutes())` 设置相对延迟。同一入口也支持绝对 `Timestamp` 或 `Moment`。

## 渲染邮件 {#rendering-mailables}

调用 `mailable.render().await?` 可直接取得正文，不发送或入队。渲染采用该邮件的语言和 Markdown 主题，优先返回 HTML，纯文本邮件返回文本正文。

### 在浏览器预览邮件 {#previewing-mailables-in-the-browser}

在应用路由中调用 `to_response()`，即可用对应的媒体类型显示 HTML 或纯文本正文。

预览 HTML 时，`to_response()` 和 `mailable.render().await?` 会读取 `<img src="cid:…">` 引用的延迟内嵌附件，并把图片地址替换为数据 URL。引用的附件无法读取时返回渲染错误。普通附件和未被引用的延迟来源不会读取。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    mail::Mailable,
    support::facades::Route,
};

fn preview_order(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { OrderShipped.to_response().await })
}

Route::get("/mail-preview/order", preview_order)?;
```

## 扩展邮件传输和投递事件

在应用服务提供者中用 `MailManager::extend` 注册 Rust 传输工厂，通过邮件器的 `transport` 配置选择它。派发器在调用传输前发出 `MessageSending`，在传输接受邮件后发出 `MessageSent`。监听器返回 `false` 可以取消投递。取消时，`send` 和 `send_now` 都返回 `Ok(None)`。

## 测试邮件

### 测试邮件内容 {#testing-mailable-content}

直接在邮件类型上核对声明的主题和地址，可传入显示名称一并匹配。在测试应用作用域内，HTML 和纯文本断言使用邮件的语言渲染正文，无需发送邮件。HTML 断言传入 `true` 会转义预期内容，传入 `false` 可匹配标记。顺序断言依次匹配不重叠的内容，并识别 HTML 实体。

```rust
receipt
    .assert_has_subject("Receipt for Sam")
    .assert_to("sam@example.test", None)
    .assert_see_in_html("A & <Sam>", true)
    .await
    .assert_see_in_order_in_text(&["Plain", "receipt"])
    .await;
```

可在邮件类型上断言附件声明，无需读取文件或请求存储服务。用 `assert_has_attachment_from_storage_disk` 核对指定磁盘，用 `assert_has_no_attachments` 核对没有声明普通附件。

```rust
receipt
    .assert_has_attachment_from_storage("reports/monthly.csv", None, None)
    .assert_has_attached_data(b"total,42", "summary.csv", Some("text/csv"));
```

### 测试邮件发送 {#testing-mailable-sending}

保留 `mail::fake()` 返回的守卫，按类型记录原生邮件。释放守卫后恢复上一层记录器。事务内的排队邮件只在提交后出现。

```rust
use openrust::mail;

let sent = mail::fake();
mail::to("buyer@example.com").queue(OrderShipped { id: 42 }).on_queue("orders").await?;
sent.assert_queued_where::<OrderShipped>(|email| {
    email.mailable().id == 42 && email.queue() == "orders"
});
```

在测试应用中调用 `Mail::fake()`，可以检查邮件并跳过传输和入队。断言区分即时发送和排队发送。用 `Mailable::kind()` 选择邮件记录，用匹配断言检查信封或队列选项。

```rust
let mail = Mail::fake()?;
Mail::to("ops@example.test")?.send_now(&receipt).await?;
mail.assert_sent_matching(receipt.kind(), |entry| {
    entry.envelope.to.iter().any(|to| to.address == "ops@example.test")
});
mail.assert_nothing_queued();
```

## 默认地址与取消

`Mailer::always_to`、`always_from`、`always_reply_to`、`always_return_path` 配置当前邮件器。启动时设置的地址作为应用默认值；请求和队列作用域内的覆盖只影响当前执行。`always_to` 在邮件定制完成后替换收件人并清空抄送、密送。配置支持 `mail.to`、`mail.from`、`mail.reply_to`、`mail.return_path`。取消时 `send`、`send_now` 和 `PendingMail` 都返回 `Ok(None)`，不调用传输、不派发 `MessageSent`；需要消息的旧调用端应显式处理 `Option<SentMessage>`。


## 清除已解析的邮件实例

`MailManager::forget_mailers()` 清除全部已解析的邮件实例并返回管理器。下次调用 `mailer(...)` 时，按原有配置和工厂重新创建实例。调用方已经持有的 `Arc` 句柄仍可使用，直到持有者释放。
