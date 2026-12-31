# 身份认证

在应用请求上下文中，处理器可直接提取 `auth::guard::Auth<User>`、`auth::EmailVerification<User>` 和 `auth::Passwords<User>`，也可通过 `http::AxumParts<T>` 提取。克隆守卫共享当前请求，不会复制用户快照，请勿传给后台任务。登录构造器可从 `auth::PendingAttempt` 和 `auth::PendingLogin` 导入。

## Guard 与用户提供器

`auth.guards` 配置选择 Guard 及其提供器。`session` Guard 使用当前 Web 请求的 Session。受保护路由使用 `auth` 中间件别名，访客路由使用 `guest`。通过 `Auth::guard(request, None)?.user().await?` 读取身份。每个请求独立保存已解析身份与选中的 Guard。

### 注册会话守卫 {#registering-the-session-guard}

在应用构建器上使用 `with_auth`，为会话守卫指定 Eloquent 用户模型。

```rust
use openrust::model::Users;
use crate::app::models::User;

let builder = builder.with_auth(|auth, _config| {
    auth.session::<Users<User>>();
});
```

这会配置 `web` 守卫和 `users` 提供器，保留其他守卫和提供器选项。已显式配置的默认守卫仍然生效。类型化守卫签发的会话默认与用户当前的凭据指纹关联。现有应用启用后，尚未关联凭据的旧 `web` 会话需要重新登录。

### 注册自定义用户提供器 {#registering-a-custom-user-provider}

应用可在容器服务上实现 `auth::UserProvider`，然后通过 `auth.session::<Members>()` 选择该服务。返回的 `User` 可使用 `Authenticatable` 派生。在匹配的会话路由中，`Auth<U>` 会解析提供器并在本次请求内复用。没有会话时，请用 `Authenticate::via` 设置匹配的请求守卫。

启动时，框架汇总重复登记的认证页面，并通过 `auth::Pages::check_routes` 检查标记的 GET 路由。重置密码链接需要 `{token}`，邮箱验证链接需要 `{id}` 和 `{hash}`。路由登记后，扩展可从容器解析 `auth::Pages`。

使用原生用户提供器时，路由登记后可从容器解析 `auth::Registry`，调用 `registry.definition::<Member>()` 取得会话定义。用户类型不匹配会返回错误。`registry.pages` 包含已标记的页面。

`model::Users<User>` 为派生 `Authenticatable` 的模型实现 `auth::UserProvider`。登录时按 `email` 或标有 `#[auth(username)]` 的字段查找。密码与邮箱验证更新执行模型钩子，记住登录令牌只写令牌列。需要显式构造旧提供器时使用 `auth::EloquentUserProvider::new`。

在 `handle` 上同时标记 `#[auth(username)]` 和 `#[column("login_name")]` 时，登录查询使用 `login_name`，表单错误仍指向 `handle`。认证 ID 类型必须与模型主键类型一致。派生宏也会读取主键、邮箱、密码和记住登录令牌的列映射。

返回 `Err(auth::unauthenticated())` 拒绝访客。浏览器可跳转到已登记的登录页，JSON 请求返回 401。`auth::signed(&encrypter, bytes, signature)` 使用当前和历史密钥校验完整的十六进制 HMAC-SHA256 签名。

会话与记住登录 Cookie 的指纹使用当前应用密钥签发。轮换期间请将旧密钥保留在 `app.previous_keys`。使用旧版无密钥 Cookie 摘要或直接用 base64 配置文本计算指纹的用户需要重新登录。

会话用户不存在时，守卫不会使用记住登录 Cookie 切换到其他账号。修改密码前，Cookie 必须匹配当前用户、令牌和指纹；修改后原令牌仍有效才会续签。

`auth::UserProvider` 和 `auth::Provider<U>` 返回 `openrust::Result`。查无用户时返回 `Ok(None)`，存储错误用 `?` 传播。会话用户只需实现 `auth::Authenticatable`，标识可以是字符串、整数、JSON 数组或对象。复合标识请手写 `auth::Authenticatable`，保持序列化结果稳定。`Passwords<U>` 和 `EmailVerification<U>` 不再要求另行实现旧用户契约；启用邮箱验证需派生 `MustVerifyEmail`。`attempt` 和 `validate` 使用 `LOGIN_FIELD`。仅实现旧契约的用户改用 `attempt_legacy`、`validate_legacy` 和 `login_legacy`。

```rust
use crate::app::auth::Members;

let builder = builder.with_auth(|auth, _| {
    auth.session::<Members>();
});
```

用 `find` 决定哪些用户可恢复会话，用 `find_for_login` 决定哪些用户可登录。保存密码哈希时，将传入用户的旧凭据作为更新条件，防止较早的请求覆盖已更新的密码。会话守卫也用该提供器存储记住登录令牌。

## 读取类型化用户 {#retrieving-a-typed-user}

处理器要求用户已登录时，使用 `Authenticated<User>`。当前守卫会在处理器运行前解析身份，访客收到应用的未认证响应。声明的模型应与守卫返回的模型一致，类型不匹配时返回服务端错误。

```rust
use openrust::{auth::Authenticated, contracts::auth::Authenticatable};
use crate::app::models::User;

async fn profile(Authenticated(user): Authenticated<User>) -> String {
    format!("User {}", user.get_auth_identifier())
}
```

`unique(..., ignore = user)` 使用模型提供器声明的主键。自定义 `UserProvider` 默认使用 `id`，可覆盖 `__id_column()` 指定其他列。同类型请求守卫使用该列，其他类型的请求身份使用 `id`。

中间件验证身份后可调用 `RequestUser::insert(request.extensions_mut(), user)`。`Authenticated<U>` 和 `Auth<U>` 的只读方法共享该请求身份，不创建会话。用户只需实现 `openrust::auth::Authenticatable`。

路由注入与 `Auth::<U>::of(request.parts()).await?` 共享当前请求的守卫句柄。持有可变请求时，通过 `request.with_container(auth.id()).await?` 读取身份。其他请求的部件会被拒绝。

在 OpenRust 的 HTTP 请求内，可用 `AxumParts` 提取 `Auth<U>`、`EmailVerification<U>` 和 `Passwords<U>`。这些提取器与原生路由注入共享请求作用域，包括当前会话和已匹配的验证路由。

`check_password` 使用模型的 `auth_password()`，访客和无密码用户返回 false。仅实现动态契约的用户改用 `check_legacy_password`，保留哈希驱动错误。

允许访客访问时，在当前请求上调用 `request.user_as::<User>(None).await?`，访客返回 `None`。传入守卫名称可以显式选择守卫。

### 派生用户身份 {#deriving-an-authenticatable-user}

在具名结构体上使用 `#[derive(Authenticatable)]`，结构体须包含标识、密码哈希和记住登录令牌字段。后两项可用 `Option` 表示没有对应凭据。默认读取 `id`、`password` 和 `remember_token`，可通过 `#[auth(...)]` 指定其他字段。登录字段采用 `username` 标记或邮箱字段。

该派生同时实现 `openrust::contracts::auth::Authenticatable`。模型为密码重置、邮箱验证或动态属性自行实现该契约时，添加 `#[auth(manual_contract)]`，即可同时使用类型化派生和显式实现。默认 `User` 采用这种写法。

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

会话守卫生成由 60 个字母或数字组成的记住登录令牌。使用 `model::Users` 时，退出登录会轮换令牌，使旧的记住登录 Cookie 失效，不修改 `updated_at`。写入记住登录令牌时不会触发模型的 `Updating` 或 `Updated` 事件。

使用声明式用户模型时，`Auth::update_password` 通过模型更新流程保存密码，并按配置写入 `updated_at`。写入时校验旧密码哈希和已配置的凭据版本，过期写入不会触发 `Updated`。

如果更新钩子恢复旧密码哈希，改密失败，钩子的其他改动也不会写入。

当 `auth.session_credential_version_attribute` 适用于用户表时，即使模型未声明该列，认证提供器也会读取它。读取后、写入前版本发生变化，即使密码哈希不变，本次改密也会被拒绝。

`auth_id()` 保留字段的 Rust 类型。派生出的用户可由现有请求守卫返回，并通过 `Authenticated<Member>` 读取。现有守卫按原格式存储有符号和无符号整数，并以文本保存字符串、UUID 和 ULID。

类型化守卫的 `auth.id().await?` 返回 `Option<U::Id>`，保留模型的标识类型。需要原来的 `Option<AuthIdentifier>` 返回值，或用户只实现了动态认证契约时，改用 `auth.identifier().await?`。动态守卫的 `id()` 保持不变。

使用 `auth::USER_ID_KEY`（`_auth.web.id`）读取 Web 会话用户标识。旧的 `login_web` 会话不迁移。其他守卫使用 `SessionGuard::storage_key(name)`。`TestResponse` 检查保存的会话，不把临时 `acting_as` 身份视为会话登录。

登录身份验证规则和按用户限流优先使用请求守卫，其次使用会话。限流键包含用户类型和 JSON 标识，不同类型的用户即使 ID 相同也分别计数。数字限流规则变更键名后会重新计数。

## 标记认证页面 {#marking-authentication-pages}

标记登录页和登录后首页的处理器，并登记各自的 GET 路由。未登录的浏览器请求会跳转到标记的登录页。有会话的 GET 请求会保留完整 URL，供 `Redirect::intended` 登录后回访。期望 JSON 的请求继续收到未认证响应。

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

为登录页附加 `guest`，已登录用户会跳转到标记的首页。中间件显式配置的跳转地址仍然优先。

如果已链接的扩展提供认证页面，可在 `with_auth` 中指定它的 Rust crate 名，要求装配其标记的处理器。每个选中的处理器都需要登记 GET 路由。闭包可单独声明发现，无需在其中设置会话守卫。重复指定同一 crate 只生效一次。

```rust
let builder = builder.with_auth(|auth, _config| {
    auth.discover("account_pages");
});
```

给[重置表单](./passwords.md)使用 `#[auth::page(reset_password)]`，给[邮箱验证页面](./verification.md)使用 `verification_notice` 或 `verify_email`。

## 用类型化守卫登录 {#typed-guard-sign-in}

在异步处理器中从 `auth::guard` 导入 `Auth<User>`，使用当前请求选定的守卫。它可以与 `Valid<Login>` 等拥有型表单提取器组合。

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

凭据不匹配时，`attempt` 为登录字段返回验证错误。`validate` 可查找并验证用户，应用确认可以登录后再调用 `login(&user).await`。使用 `user`、`id`、`check` 读取身份，使用 `logout` 结束会话。需要显式传入请求实例时，仍可使用 `auth::Auth` 门面。

登录字段默认为 `email`。可在模型的 `Authenticatable` 实现中覆盖 `username_field`。

通过 `auth.check_password(&password).await?` 核对当前密码。访客和未设置密码的用户返回 `false`。需要记录最近一次确认时，使用[密码确认流程](#password-confirmation)。

### 修改密码 {#changing-a-password}

在已认证的 Web 处理器中调用 `update_password`。调用前验证当前密码和新密码。守卫更新数据库哈希，并轮换当前设备的会话 ID 和 CSRF 令牌，并刷新已有的记住登录 Cookie。其他设备再次提交旧会话或旧 Cookie 时失去认证。该入口依赖 `with_auth` 启用的会话凭据指纹。

数据库和数组会话存储会在当前设备保存新会话后删除匹配的旧会话。包含其他守卫登录状态的记录会保留。存储驱动无法主动删除旧记录时，旧凭据仍无法通过指纹验证。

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

如果密码写入后用户提供器已查不到该用户，`update_password` 会返回登出并使会话失效的结果。继续执行需要登录的操作前，请通过 `auth.check().await?` 确认登录状态。

## 手动认证用户

用应用选定的查询列和密码创建 `Credentials`。`attempt` 验证凭据，按配置升级密码哈希，成功后轮换 Session ID 和 CSRF 令牌。登录处理器可使用 `attempt_throttled`，限流键由规范化账号和可信客户端地址生成。限流器原子记账，达到上限返回带 `Retry-After` 的 429，验证通过后清除计数。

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

## 记住用户与登出

将 remember 参数设为 `true` 会签发加密、HTTP-only 的 Cookie。Guard 使用持久化 remember 令牌和当前密码哈希的指纹恢复会话。`logout` 清除当前 Guard 并轮换令牌。若应用还需要丢弃整个会话并轮换 CSRF 令牌，使用 `logout_and_invalidate`。

通过类型化模型列读写记住登录令牌时，可使用 `auth::RememberToken`。该类型以文本绑定，调试输出隐藏内容。读取数据库返回值时使用 `RememberToken::try_from(value)`。

## HTTP Basic 认证 {#http-basic-authentication}

在 Web 路由上使用 `auth.basic`，通过会话 Guard 认证。默认按 `email` 查找用户。可用 `auth.basic:web,username` 指定 Guard 和查找字段。凭据缺失或无效时，响应为 HTTP 401，并带有 `WWW-Authenticate: Basic`。已有有效会话也可通过中间件。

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

在 API 处理器中调用 `Auth::once_basic(request, "email", &[]).await?` 可仅认证当前请求。请通过 HTTPS 传输 Basic 凭据。

## 认证事件 {#authentication-events}

凭据认证开始时，应用派发 `Attempting`，提供器验证通过后派发 `Validated`。会话登录依次派发 `Login` 和 `Authenticated`。读取已有会话派发 `Authenticated`，通过 remember Cookie 恢复会话时派发带 `remember = true` 的 `Login`。尝试失败时派发 `Failed`，其中可能包含提供器找到的用户。`Logout` 与 `CurrentDeviceLogout` 分别表示普通登出和当前设备登出。

`Attempting` 和 `Failed` 的同步监听器可通过 `credentials(context)` 借用凭据。请避免将密码写入日志。`Validated` 监听器可通过 `user::<T>(context)` 借用类型化用户。

登录触发限流时，`Lockout` 携带 Guard 名和重试等待时间。同步监听器可通过 `request(context)` 借用请求元数据。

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

## 使其他设备的会话失效 {#invalidating-sessions-on-other-devices}

在需要执行会话失效的路由中，将 `auth.session` 放在 `auth` 之后。在已认证的 Web 处理器中验证请求，再调用 `Auth::logout_other_devices(request, password).await?`。Guard 校验当前密码、更新已存储的哈希，按需刷新当前设备的 remember Cookie，并派发 `OtherDeviceLogout`。仍带旧指纹的会话下次访问受保护路由时会被拒绝。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register_account_routes() -> Result<(), RoutingError> {
    Route::get_with("/account", || view("account", ()), |route| {
        route.middleware_name("auth").middleware_name("auth.session");
        Ok(())
    })
}
```

## 密码确认 {#password-confirmation}

在敏感 Web 路由上，将 `password.confirm` 放在 `auth` 之后。中间件使用 `auth.password_timeout`，单位为秒，默认 10,800。使用 `password.confirm:password.confirm,300` 可覆盖确认路由和时限。需要确认时，浏览器跳转到命名路由，原目标地址存入会话。JSON 请求收到 HTTP 423。

密码确认表单通过受 CSRF 保护的 POST 提交。`Auth::confirm_password` 通过用户提供器校验当前账号密码，并记录成功确认。自行验证密码后，也可调用 `request.session_mut()?.password_confirmed()?` 记录确认。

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

## 自定义 Guard 和提供器

认证模型在 `config/auth.rs` 的 `auth.providers` 中选择。`openrust::auth::model!` 对应 PHP 的模型类引用：返回类名，并保留编译后的类型工厂。`AppServiceProvider` 和 `bootstrap/app.rs` 无需登记模型：

```rust
let user = openrust::auth::model!(crate::app::models::User);
let admin = openrust::auth::model!(crate::app::models::Admin);

let providers = serde_json::json!({
    "users": {"driver": "eloquent", "model": user},
    "admins": {"driver": "eloquent", "model": admin},
});
```

使用前在应用的模型模块中声明 `Admin`。新增模型类引用后须重新构建；`AUTH_MODEL` 可选择已引用且编译的模型，未知类名在解析 Eloquent 提供器时失败。即使配置缓存绕过加载函数，链接器仍保留类型工厂。框架按需解析工厂，不查询用户表，可变认证状态按应用隔离。可用第二个参数指定稳定别名，例如 `model!(Admin, "app::models::Admin")`。`AuthManager::register_model` 保留为显式运行时扩展入口。也可为 `database` 提供器配置表和字段；用 `provider` 注册提供器，用 `via_request` 注册无状态请求解析器。内置 `token` 守卫读取 Bearer 标头，支持将令牌哈希后再查询数据库。

令牌守卫通过 Eloquent 提供器读取 `storage_key` 指定的列，包括用户模型未声明的列。默认列为 `api_token`。提供器在序列化已认证的模型时隐藏该列。

读写分离时，令牌守卫使用内建数据库或 Eloquent 提供器从写库读取凭据，避免滞后的副本继续接受已撤销的令牌。Sanctum 也从写库加载令牌所属用户。自定义提供器自行选择读取连接。

对于通过 `AuthManager::register_model` 注册的身份，`manager.user_morph_class(user)?` 返回真实 Eloquent 多态标识，遵循模型连接及自定义 `get_morph_class`。此 Rust 适配入口保留多态映射错误，未注册身份返回 `None`；非模型操作者应显式配置，不猜测表名或类型名。

同步回调可用 `manager.resolved_user(None)` 或 `Auth::resolved_user(None)?` 读取当前 HTTP 请求中已解析的身份，无需启用日志监听。`None` 遵循 `should_use` 和默认 Guard，`Some("web")` 显式选择指定 Guard。这些 Rust 适配入口不会触发异步认证或查询用户提供器；尚未解析、访客或处于所属请求作用域之外时返回 `None`。需要惰性认证的回调应先在异步中间件中解析 Guard。

### 类型化请求守卫 {#typed-request-guards}

将可变请求传给 `auth::user_id(request).await?`，可取得当前用户的 JSON 标识和主键列名，访客返回 `None`。请求守卫优先。仅当其用户类型与会话模型相同时，才沿用会话模型的主键列，否则使用 `id`。唯一性规则 `ignore_user()` 使用同一身份。

在容器服务上实现 `auth::guard::RequestGuard`，并为目标路由挂上 `Authenticate::via::<G>()`。守卫可以通过请求头查找当前身份。同一次请求中，同一用户类型成功解析一次后会复用该身份。 异步守卫使用 `&mut Request` 借用，因为流式请求正文不实现 `Sync`。

无需指定模型时，用 `request.authenticated().await?` 判断登录状态。它和 `#[validate(authenticated)]` 优先识别请求守卫的身份。未指定守卫的 `current_password` 只核对此身份的密码；即使会话用户有密码，请求身份没有密码时也会验证失败。数字限流按模型类型和 ID 区分请求身份。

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

`Authenticated<ApiAccount>`、`Auth<ApiAccount>` 和 `Request::user_as::<ApiAccount>(None)` 都可读取路由身份。显式指定守卫名时仍读取该配置守卫。会话操作要求为同一用户类型配置会话守卫。原有命名请求守卫继续通过 `AuthManager::via_request` 注册。

## 请求认证缓存 {#request-auth-cache}

身份变更提交后，可以清理已解析的 Guard，再重新取得当前用户：

```rust
use openrust::support::facades::Auth;

Auth::forget_guards(request)?;
let current = Auth::user(request).await?;
```

此入口对应固定基线的 `AuthManager::forgetGuards`。Rust 将缓存放在传入请求中，保留 `should_use` 选择、应用默认驱动及正在解析的重入保护；已缓存的用户或访客会按需重新解析，不影响其他请求或应用。也可直接调用 `AuthManager::forget_guards`。此操作本身不会退出会话、轮换 CSRF／Cookie 或撤销令牌；账户 Action 显式完成这些变更后再清理缓存。

`Auth::has_resolved_guards(request)` 检查认证管理器是否已为当前请求构造守卫。守卫构造成功后即返回 `true`，调用 `forget_guards` 后恢复为 `false`。也可直接通过 `AuthManager` 检查。

用类型化的 `UserResolver` 调用 `Auth::resolve_users_using` 或 `AuthManager::resolve_users_using`，可注册应用共享的用户解析回调。Request 和 Gate 共享此回调，请求借给容器时也可异步注入 `dyn Authenticatable`。回调接收当前可变请求和指定守卫。Request 优先使用本请求设置的回调，`should_use` 为当前请求恢复基于守卫的身份解析。
