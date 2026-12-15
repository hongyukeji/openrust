# 邮箱验证

## 派生邮箱验证 {#deriving-email-verification}

在具体用户类型上派生 `MustVerifyEmail`，默认读取 `email` 和 `email_verified_at`。其他字段名可加 `#[auth(email)]` 或 `#[auth(email_verified_at)]`。验证状态可以是布尔值、可选时间戳、当地日期时间或带时区日期时间。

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

为路由附加 `RequireVerifiedEmail` 以检查派生的状态。已登录但未通过验证的用户在访问 HTML 时会前往标记的提示页。期望 JSON 或应用未标记提示页时返回 403。访客采用正常的未认证响应。

## 类型化验证链接 {#typed-verification-links}

已登录用户访问含重复 `signature` 或 `expires` 参数的链接时，处理器返回 403，不会调用提供器写入验证状态。转发链接时请保留原始签名查询串。

`EmailVerification<U>` 使用 `auth::id_string(&user.auth_id())` 生成并核对链接中的用户标识。字符串保留原文，其他标识采用 JSON 表示。若自定义用户的旧认证标识与此结果不同，请重新发送验证链接。

在 `web` 路由组的处理器中接收 `EmailVerification<Member>`。把发送处理器注册为带限流的 POST 路由，把标记的处理器注册为含有 `{id}` 和 `{hash}` 的 GET 路由。实现 `From<&Member> for Address` 指定收件人。

类型化会话用户派生 `MustVerifyEmail` 后，HTTP 启动前必须登记 `verify_email` 页面。仅为支持邮箱验证的类型化会话用户标记验证页面。配置页面期间，独立 Artisan 命令仍可运行。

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

`url(&member)` 生成有效期为 60 分钟的绝对签名链接。`send_link(&member)` 通过默认队列发送 `VerificationEmail`，已验证的用户不会收到邮件。验证处理器自行验签。未签名、被修改或已过期的链接返回 403。身份或原邮箱不匹配时返回 `InvalidVerificationLink`，状态码为 403。访客遵循应用的未认证响应。

在类型化会话提供器中实现 `UserProvider::mark_email_as_verified`。写入时同时匹配用户标识、当前邮箱的精确值和未验证状态。处理器重新读取并返回持久化后的用户。重复打开有效链接会保留现有状态。类型化流程直接调用提供器，下方旧流程由请求对象派发 `Verified`。

### 自定义验证邮件视图 {#typed-verification-email-view}

类型化 `VerificationEmail` 通过邮件组件渲染 `auth::verify-email`。创建 `resources/views/vendor/auth/verify-email.blade.html` 可同时自定义 HTML 和纯文本邮件。视图接收 `$url` 和 `$minutes`。

```blade
<x-mail::message>
Custom verification, {{ $minutes }} minutes.

<x-mail::button :url="$url">Confirm email</x-mail::button>
</x-mail::message>
```

## 验证路由

使用现有通知监听器时，认证用户通过 `Authenticatable` 暴露 `contracts::auth::MustVerifyEmail`。派发 `Registered` 时，框架会给具备该能力且尚未验证的用户发送通知。

用 `#[auth::page(verification_notice)]` 标记提示页处理器，用 `#[auth::page(verify_email)]` 标记签名链接处理器。为两者登记 GET 路由，并为签名路由声明 `{id}` 和 `{hash}`，附加 `auth` 和 `signed`。应用也可以沿用命名路由 `verification.notice` 和 `verification.verify`。在链接处理器中加载当前登录账号的可变模型，再调用 `fulfill`。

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

验证请求核对当前登录用户和当前邮箱摘要。首次验证会保存时间并派发 `Verified`。重复打开有效链接时，时间与事件次数保持不变。链接有效期取 `auth.verification.expire`，默认 60 分钟。

<span id="verification-after-email-change"></span>

验证链接只适用于当前邮箱的准确写法，包括大小写。应用更换邮箱时，应在同一次数据库更新中清除 `email_verified_at`，并发送新链接。保存验证状态时，应以当前邮箱和未设置的验证时间作为更新条件。用 `where_exact_text` 匹配邮箱可避免排序规则影响。并发请求中只有写入时间戳的一次会派送 `Verified`。

默认 `User` 将条件更新委托给 `openrust::auth::email_verification::set_verification`，传入模型及邮箱、验证时间和更新时间的列名。该方法使用模型的连接和表，匹配主键及精确邮箱，成功写入后才同步内存属性。状态已符合目标或邮箱过时时返回 `false`，数据库错误继续向上传递。声明式模型验证邮箱时执行更新钩子，写入成功才派发 `Updated`。撤销验证仍不派发模型事件。`Verified` 事件仍由 `EmailVerificationRequest::fulfill` 负责派发。

如果更新钩子更换邮箱或清空验证时间，验证返回 `false`，本次改动均不写入。

<span id="default-email-verification-mail"></span>

默认验证邮件提供本地化按钮，纯文本版本包含临时签名链接。

### 自定义验证邮件 {#custom-verification-email}

在服务提供器的启动方法中，用 `VerifyEmail::to_mail_using` 替换邮件内容。回调接收用户和已生成的链接。可通过 `VerifyEmail::create_url_using` 在渲染邮件前提供其他链接。目标路由使用签名中间件时，应生成相应的签名 URL。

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

## 重发和保护路由

将重发入口命名为 `verification.send`，使用 `auth` 和 `throttle:6,1`，对尚未验证的用户调用 `send_email_verification_notification`。

使用 `verified` 保护路由。未验证用户访问 HTML 时跳转到标记的提示页，JSON 请求返回 403。有会话时，中间件会保存 GET 请求的地址。可用 `verified:your.route` 指定其他提示页。
