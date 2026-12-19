# 密码重置

在处理器中注入 `openrust::auth::Passwords<User>`，用户类型须与 `web` 会话守卫一致。默认 Eloquent 提供器在重置时从主库读取用户。自定义类型化提供器的登录字段不是邮箱时须实现 `find_by_email`。

为含 `{token}` 的 GET 页面标记 `#[auth::page(reset_password)]` 后调用 `send_reset_link(email)`。骨架已为 `openrust::mail::Address` 实现 `From<&User>`。通过 `send_reset_link_with(email, send)` 自行投递时，不要求标记页面或转换邮件地址。

默认缓存须支持锁。未知邮箱和 60 秒内的重复请求均返回成功但不投递。`validate(email, token)` 不消耗链接，`reset(email, token, &password)` 在写入密码前消耗令牌。请求带会话时，其他会话的清理安排在保存后执行。

支持主动清理的会话驱动仅删除用户和旧凭据指纹均匹配的其他会话。缺少指纹或同时登录其他守卫的会话会保留。不能仅靠主动清理保证所有驱动上的旧会话失效。

`openrust::auth::ResetPasswordEmail` 携带重置链接和令牌，默认邮件视图显示 60 分钟有效期。可用 `resources/views/vendor/auth/reset-password.blade.html` 覆盖视图，使用 `$url` 和 `$minutes`。单独发送邮件不会签发或验证令牌。

## 请求密码重置链接

注册接收重置请求和渲染表单的路由。给表单处理器加上 `#[auth::page(reset_password)]`，并在路由中声明 `{token}`。链接的查询字符串包含邮箱地址。应用也可以沿用命名路由 `password.reset`。密码代理通过配置的提供器查找用户，用户通过 `Authenticatable` 提供 `CanResetPassword` 能力。

只提交邮箱凭据时，密码代理通过 `UserProvider::find_by_email` 查找用户。使用邮箱登录的类型化提供器可沿用默认实现。使用用户名登录的提供器需要实现邮箱查找。Eloquent 用户模型可使用 `email` 字段，或用 `#[auth(email)]` 标记自定义邮箱字段。包含多个字段的凭据查找仍会应用全部筛选条件。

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

默认用户通过 `ResetPassword` 发送链接。可在 `send_reset_link` 的第二个参数传入自定义发送回调。用返回状态的 `as_str()` 获取翻译键。代理对发链请求和未成功的重置应用配置的最短响应时间。

<span id="default-password-reset-email"></span>

默认重置邮件包含本地化按钮、纯文本链接和有效期说明。说明按 `auth.defaults.passwords` 选中的默认代理读取 `auth.passwords.<broker>.expire`，单位为分钟。

### 自定义重置邮件 {#custom-reset-email}

在服务提供器的启动方法中，通过 `ResetPassword::create_url_using` 自定义链接，或通过 `ResetPassword::to_mail_using` 替换邮件内容。两个回调均接收用户和重置令牌。自定义邮件回调负责构建链接。默认用户通过 `send_to` 发送，将用户传给回调。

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

## 重置密码

应用先验证新密码及确认字段，再向 `Password::reset` 传入查找凭据、令牌、新密码和持久化回调。回调负责哈希并保存新密码、轮换记住我令牌，并可派发 `PasswordReset`。写入成功后返回成功。

仓库在回调前预留令牌，使并发请求无法重复使用。回调成功后删除预留，失败时释放仍属于本次请求的预留。回调中断后，预留可能持续到令牌过期或用户重新申请链接。

## 令牌存储

数据库令牌按 `CanResetPassword::get_email_for_password_reset` 返回的邮箱原文匹配。若业务忽略邮箱大小写，请在用户提供器中统一返回持久化的规范地址。如果唯一索引把两个不同地址判为相同，仓库会拒绝覆盖已有令牌。

用 `Password::broker(Some("users"))` 选择代理，或配置 `auth.defaults.passwords`。默认数据库表为 `password_reset_tokens`。`expire` 的单位为分钟，`throttle` 的单位为秒。多实例使用缓存令牌时，配置 `cache` 驱动和共享存储。可运行 `./artisan auth:clear-resets` 清理过期数据库令牌，命令接受可选代理名称。

在同库的其他已授权改密流程中，可在改密事务内调用 `openrust::auth::passwords::DatabaseTokenRepository::revoke_pending(&mut tx, "password_reset_tokens", email).await?`。传入实际配置的表名和规范化后的找回邮箱。没有令牌或已撤销待用令牌时返回 `true`；返回 `false` 或报错时应回滚整个事务。已领取的令牌归正在处理的重置流程使用。不要在密码重置服务自身的回调中调用此方法，也不适用于缓存令牌。
