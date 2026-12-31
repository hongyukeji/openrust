# 会话

设置 `SESSION_DRIVER=memory` 可将会话保存在进程内。克隆 `session::MemoryStore` 会共享记录，独立创建的实例互相隔离。读取和垃圾回收使用应用时钟。进程退出后数据丢失。

实现 `session::SessionStore`，通过 `registrar.sessions().extend("custom", async |app| { ... })` 注册工厂，并设置 `SESSION_DRIVER=custom`。初始化成功后，应用共享存储实例。每次写入都会传入请求身份和有效期。遇到 `Write::Existing` 时，只更新仍存在的记录，避免恢复并发请求已注销的会话。

服务端记录缺失时，会话使用新 ID。记录存在但无法解密时，会话保留原 ID，丢弃全部属性并生成新的 CSRF 令牌。存储读取错误仍会向上返回。

`SESSION_DRIVER=memory` 与 `array` 使用相同的进程内会话存储，不能跨进程共享，重启后数据丢失。内置和自定义驱动名都忽略 ASCII 大小写。应用缓存配置前将 `SESSION_DRIVER` 中的 ASCII 字母转换为小写。初始化安装对其支持的会话驱动使用同一匹配规则。未注册的驱动在启动时返回 `StartupError::Session`。

## 配置

`session` 配置段使用带具名字段的对象。应用启动时会拒绝数组。

用 `SESSION_DRIVER=database` 将会话保存在配置的数据库和 `sessions` 表中。使用会话路由前先运行应用迁移。`array` 驱动将数据保存在当前应用进程中。用 `SESSION_ENCRYPT=true` 加密存储载荷。

内置数据库驱动的 `SESSION_TABLE` 接受单独的表名或 `schema.table`。每一段须以 ASCII 字母或下划线开头，其余字符可以是 ASCII 字母、数字或下划线。名称无效时启动返回 `StartupError::Session`。已有表名不符合规则时，请在升级前通过迁移重命名，并更新 `SESSION_TABLE`。

配置认证守卫后，数据库驱动在请求结束时把当前守卫的用户 ID 写入 `user_id`。访客请求写入 `NULL`。自定义会话表的 `user_id` 列类型应能保存应用使用的用户标识。

用 `SESSION_DRIVER=file` 将会话保存在 `storage/framework/sessions`。可通过应用配置的 `session.files` 指定其他目录。`native` 是 `file` 的别名。用 `SESSION_DRIVER=null` 在当前请求中使用会话，请求结束后丢弃会话状态。

用 `SESSION_DRIVER=redis`、`memcached` 或 `dynamodb` 将会话保存在缓存后端。`SESSION_STORE` 选择具名缓存存储，默认使用驱动名。Redis 的 `SESSION_CONNECTION` 选择连接名，默认为 `default`。应用配置中的 `session.prefix` 可覆盖 Redis 会话使用的缓存前缀。会话使用独立的 Redis 仓库，普通缓存保留自己的连接和前缀。后端在 `SESSION_LIFETIME` 分钟后使载荷过期。

内置 Redis 会话后端需要启用 `redis` Cargo feature。未启用时，如果应用也没有注册名为 `redis` 的自定义会话驱动或缓存驱动，启动会返回 `StartupError::Session`。

`SESSION_DRIVER=cookie` 将 `id`、`data` 和 `expires` 存入一个加密会话 Cookie。不要在 `EncryptCookies` 中排除该名称。原双 Cookie 格式的会话会失效。`SESSION_EXPIRE_ON_CLOSE` 不取消载荷有效期。浏览器的 4096 字节限制按编码后的 `名称=密文` 计算，不计 Cookie 属性。调试模式或 `testing` 环境下超限会使请求失败。其他环境会报告错误并发送响应，但浏览器可能保留旧会话。复制的 Cookie 在过期前仍可重放。会话阻塞需要服务端驱动。

配置会话驱动后，默认 `web` 组会在处理器运行前启动会话。自定义组需要把 `EncryptCookies` 放在 `StartSession` 前面。 Cookie 驱动还需要在两者之间放置 `AddQueuedCookiesToResponse`。

## 清理过期会话 {#clearing-expired-sessions}

数据库、文件和数组驱动按应用时钟计算空闲时间。恰好达到 `SESSION_LIFETIME` 时仍可读取，超过期限后才会清理。数据库按秒记录活动时间。加密会话 Cookie 在 `expires` 所指的秒开始失效。测试时可用 `travel_to` 和 `travel` 控制这些边界。

数据库会话 ID 区分大小写。即使数据库的唯一索引忽略大小写，不同 ID 也不能读写或删除彼此的会话；创建发生此类冲突时会返回存储错误。

```sh
./artisan session:garbage-collect
```

`StartSession` 仅在会话保存成功后按 `session.lottery` 配置抽样清理。预验证请求跳过自动清理。自动清理失败时应用记录警告并保留响应，手动命令则直接报告失败。

命令立即清理当前配置的数据库表或文件目录中的过期会话，并报告删除数量。有效期按当前配置计算，未过期会话保留。Redis 等缓存驱动由存储后端处理到期，命令会提示无需手动清理。自定义会话驱动需要提供自己的维护入口。

## 使用会话

在路由中间件栈中按顺序配置 `EncryptCookies` 和 `StartSession`，再用 `request.session()` 或 `request.session_mut()` 访问已加载的会话。路由返回后，中间件保存会话并附加会话 Cookie。导入 `Session` trait 即可调用会话方法。

```rust
use openrust::{
    contracts::session::Session,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
};

fn remember(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let session = request.session_mut()?;
        session.put("profile.name", "Ada".into())?;
        session.flash("message", "Saved".into())?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

`only` 筛选顶层键，`except` 从副本中移除指定键或点号路径。`exists` 和 `missing` 区分显式空值与缺失键，`has` 和 `has_any` 检查非空值。`remember` 接收返回 `Result` 的闭包，只在键缺失或值为空时计算并保存。

用 `push` 向数组或关联数组追加值。`increment` 和 `decrement` 接收显式整数步长，返回更新后的 JSON 值。输入无效时返回错误并保留原值。

用 `put_many` 同时写入多个键，支持点号路径。`replace` 更新指定键并保留其他属性。`has_old_input(Some(key))` 检查指定闪存字段是否非空，`has_old_input(None)` 检查旧输入是否包含任何条目。

## 类型化会话参数 {#typed-session-argument}

在 `request.with_container(...)` 内捕获上下文，并在返回前等待通过 `Context::scope` 运行的子任务结束。子任务可在本次借用期间通过 `Session::of` 访问会话。旧上下文不能访问后续借用。

认证扩展可导入 `openrust::session::SessionInternals`。`Session::of(&context)` 要求上下文属于当前请求且会话可借用。`destroy_other_sessions` 在会话保存成功后由支持该操作的存储执行清理。它不验证凭据，应用代码应使用认证守卫。

进程内请求可将 `openrust::session::SessionSeed(values)` 插入请求扩展。`openrust::session::StartSession` 加载会话后取出这个 JSON 映射，写入的值与普通会话数据一样会持久化。不要用不可信的请求头或表单字段构造该映射。

在启动会话的路由（如 `web` 组）中，把 `openrust::session::Session` 声明为处理器参数。处理器、克隆后的会话句柄和 `openrust::support::facades::Session` 门面访问同一份会话。缺少会话中间件时，请求在执行处理器前返回 500。静态调用从 `support::facades` 导入门面。

```rust
use openrust::{http::HttpError, session::Session};

pub async fn show(session: Session) -> Result<String, HttpError> {
    Ok(session.get::<String>("cart.item").unwrap_or_default())
}
```

类型化会话读取直接返回值或 `Option`，`put`、`flash` 等写入返回 `()`。失败时这些方法记录错误并返回默认值。授权判断或需要显式处理错误时请用 `try_get`、`try_put` 等 `try_*` 方法。调用 `session.regenerate()?` 保留数据，或用 `session.invalidate()?` 清空数据。两者都会立即轮换 ID 和 CSRF 令牌。即使连续轮换，保存时驱动也只删除最初的 ID。向现有数组的下一个索引写入会追加元素，删除某个索引时该位置保留 `null`。

对匹配路由的 GET 页面访问，`StartSession` 在下游中间件改写请求前记录 URL 和查询字符串，响应返回后再更新 `session.previous_url()`。AJAX、预取和已确认的预验证请求不会覆盖上一页。

使用 `openrust::session::csrf_token()?` 读取当前令牌，使用 `openrust::session::csrf_field()?` 生成经过 HTML 转义的 `_token` 隐藏字段。两者都需要已启动的会话。轮换会话后请重新调用辅助函数获取新令牌。

## 闪存数据

`_flash` 是会话存储的保留字段。若某个闪存键列表含有非字符串值，框架会忽略整个列表，避免误删其中部分键对应的数据。

`Redirect::with`、`with_input` 和 `with_errors` 将数据附在重定向响应上，由 `StartSession` 在响应返回时保存。位于 `StartSession` 内层的中间件若替换响应，需将 `openrust::session::Flash` 扩展转移到新响应才能保留这些值。

`flash` 写入的值在当前请求和下一次请求可用。用 `keep` 延长指定字段的可用期，或用 `reflash` 将所有闪存数据保留到再下一次请求。

## 重新生成会话 ID

`regenerate(true)` 删除存储中的旧 ID、保留会话属性并轮换 CSRF 令牌。用 `invalidate()` 清空会话属性并轮换 ID。

会话 Cookie 指向已经过期或不存在的记录时，下次 HTTP 请求会启动新会话并签发新的 ID 和 CSRF 令牌。存储中仍有效的会话会继续使用原 ID，即使会话属性为空。

请求从数据库、文件、数组或 Redis 驱动加载会话后，保存时只更新仍存在的记录。记录已删除时，这次保存会跳过更新。新会话或重新生成的 ID 可以创建记录。自定义驱动可实现 `SessionHandler::write_with_mode`，对 `Write::Existing` 原子执行条件更新。

## 会话缓存 {#session-cache}

应用骨架已在 `config/cache.rs` 中定义 `session` 缓存仓库。若自行替换缓存配置，请保留 `cache.stores.session`，并将其 `driver` 设为 `session`。

在已启动会话的路由中调用 `request.session()?.cache()?`。它与 `Cache::store(Some("session"))` 取得同一个仓库。缓存条目随当前会话保存，支持常用缓存操作和过期时间。`flush()` 只清除当前缓存命名空间，保留普通会话属性和其他缓存命名空间。重新生成会话 ID 会保留缓存，使会话失效则会清空缓存。

```rust
use openrust::{
    cache::Ttl,
    contracts::cache::Repository as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
};

fn cache_banner(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let cache = request.session()?.cache()?;
        cache.put("dashboard.banner", &"ready".into(), Some(Ttl::Seconds(300))).await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}
```

`SESSION_CACHE_KEY` 配置命名空间，默认是 `_cache`。会话驱动随会话数据持久化缓存。操作需要活跃的 HTTP 会话，因此 `./artisan cache:clear session` 无法清除这些条目。同一会话的请求需要串行写入时，可使用支持锁的缓存仓库来启用会话阻塞。

## 会话阻塞

默认情况下，使用同一个会话的请求可以并发执行。注册会话路由时调用 `block(lock_seconds, wait_seconds)`，可以让使用同一个会话 ID 的请求依次执行。

```rust
use openrust::support::facades::Route;

Route::get_with("/profile", remember, |route| {
    route.block(10, 10);
    Ok(())
})?;
```

第一个参数是锁的有效期，第二个参数是等待已被占用的锁的最长时间。中间件在读取会话前获取锁，保存后释放。等待超时交由异常处理器处理，默认返回 HTTP 500。

用 `SESSION_BLOCK=true` 为所有启动会话的路由启用阻塞。用 `SESSION_BLOCK_LOCK_SECONDS` 和 `SESSION_BLOCK_WAIT_SECONDS` 设置默认值，两者均默认 10 秒。路由上的显式设置覆盖默认值。`without_blocking()` 清除路由级设置。开启全局阻塞后，这条路由仍使用全局设置。

用 `SESSION_BLOCK_STORE` 选择支持原子锁的缓存存储，例如 `redis`。省略该配置时使用默认缓存存储。多个应用进程需要使用共享存储，`array` 缓存只协调同一进程中的请求。

## 添加自定义会话驱动

实现 `SessionHandler`，负责读取、写入、删除和回收会话记录。处理器存储框架提供的字节。在服务提供者的 `boot` 方法中调用 `Session::extend` 注册工厂。工厂可访问当前容器和请求，为本次请求创建处理器。

```rust
use std::time::Duration;
use openrust::{
    foundation::Application,
    http::HttpFuture,
    session::ArraySessionHandler,
    support::{ProviderResult, ServiceProvider, facades::Session},
};

struct AppSessionProvider;

impl ServiceProvider for AppSessionProvider {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            let storage = ArraySessionHandler::new(Duration::from_secs(120 * 60));
            Session::extend("app_memory", move |_, _| Ok(storage.clone()))?;
            Ok(())
        })
    }
}
```

将此服务提供者注册到应用并设置 `SESSION_DRIVER=app_memory`。示例将记录保存在应用进程内，跨进程持久化可使用共享后端。

## 默认 Cookie 名称

默认名称为 `Str::slug(APP_NAME) + "-session"`，例如 `My App` 对应 `my-app-session`，`ExampleStore` 对应 `examplestore-session`。升级会改变旧版默认 Cookie 名称，使浏览器原登录会话不可见；需要继续使用旧会话时显式设置 `SESSION_COOKIE`。缓存和 Redis 默认前缀也使用同一 slug；保留既有数据命名空间时显式设置 `CACHE_PREFIX`、`REDIS_PREFIX`。


## 读取会话配置

`SessionManager::should_block()` 读取 `session.block`，`block_driver()` 读取 `session.block_store`。`default_route_block_lock_seconds()` 和 `default_route_block_wait_seconds()` 返回锁持有与等待时长，均默认 10 秒。`get_session_config()` 返回创建管理器时使用的配置快照，保留自定义键；创建后修改配置仓库不会更新该快照。

## 会话门面 {#session-facade}

导入 `support::facades::Session` 可直接操作当前 HTTP 请求已经加载的会话。读写、闪存、旧输入、CSRF 令牌和 ID 轮换共用 `StartSession` 的 Store；中间件仍负责请求结束后的持久化。没有活动请求或未配置 Session 时返回错误，不创建空会话。

```rust
use openrust::{
    http::HttpError,
    support::facades::{Route, Session},
};

Route::get("/visits", || async {
    let visits = Session::increment("visits", 1)?;
    Session::flash("message", serde_json::json!("Saved"))?;
    Ok::<_, HttpError>(visits)
})?;
```

`get` 返回 `Option<Value>`；`get_or` 只对缺失键使用默认值，显式 `null` 仍返回 `null`。`all`、`only`、`except` 返回副本，避免将引用带出请求借用。`regenerate`、`migrate`、`invalidate`、`start` 和 `save` 是异步方法。持有 `&mut Request` 时，直接使用请求实例，或通过 `request.with_container(async { ... }).await` 安全借出后调用门面。

## 只读数据库会话元数据 {#database-session-metadata}

已获授权的账户管理代码可用 `SessionManager::database_handler()`，按配置的连接、表和有效期创建原生数据库处理器。其他会话驱动、以 `database` 同名注册的自定义替代驱动会返回错误。

`DatabaseSessionHandler::sessions_for(user_id)` 通过 `user_id` 索引读取未过期候选，返回 ID、IP、User-Agent 和 Unix 秒活动时间，按最近活动排序。同一个 `user_id` 仍不足以证明真实 Guard 及认证用户归属。

逐条调用 `SessionManager::read_database_session(&id).await?`，复用原生解密及 Store 解码，保持只读，不保存、不刷新活动时间、不回收会话，也不替换当前请求的会话。非法 ID 返回错误；缺失、过期或 JSON 无法解码时没有认证登录属性。使用 `SessionGuard::session_belongs_to_user(config, guard, user, &attributes)?` 核对：必须具有匹配的 Guard 登录身份及当前凭据指纹，缺失、伪造或过期指纹不能通过。

这些底层入口把敏感内部 ID 和属性交给受信任的服务端代码。公开设备响应须另做授权并使用不透明标识，禁止序列化整份会话或泄露原始 ID、CSRF 令牌及登录指纹。设备撤销和账户管理路由属于另外的生命周期操作。

## 按条件删除数据库会话 {#conditional-session-removal}

在授权并排除当前设备后，用 `SessionManager::destroy_database_session_if(&id, user_id, matches).await?` 撤销一条原生数据库会话。`user_id` 是数据库值，`matches` 是接收解密后属性表引用并返回布尔值的同步闭包。在闭包中用 `SessionGuard::session_belongs_to_user` 核对守卫身份和指纹，遇到 `SessionGuard::session_has_other_guard(guard, attributes)` 为真时拒绝删除，以免影响共用会话的其他守卫。不要把原始会话 ID 交给客户端。

仅实际删除返回 `true`。过期、缺失、归属校验未通过、用户索引不匹配或校验后正文已变更时返回 `false`。此操作不取消已经执行中的请求，也不轮换记住登录令牌。

## 附加会话身份策略 {#session-identity-policies}

通过 `Auth::add_session_validator("device-policy", callback)?` 注册所属应用的异步策略。回调接收实际 Guard 名称、已解析用户和只读的原生 Store，返回 `AuthFuture<AuthResult<bool>>`，原生密码／凭据检查仍须通过。返回 `false` 会拒绝认证并以401清除已解析设备状态；错误向外传播，不回退放行。remember 恢复也会在重新生成会话 ID 前执行策略，可核对原始会话。

具名注册保持幂等：同名替换保留原注册位置，不同名称依次执行，遇拒绝或错误即停止。`Auth::remove_session_validator("device-policy")?` 返回是否移除了策略。注册、替换和删除只影响所属应用的 AuthManager；回调在释放注册表锁后异步执行。成功解析后，当前请求继续复用原生缓存身份。这是新认证解析的边界，不追溯取消正在执行业务的请求。

策略作用于 AuthManager 创建的会话 Guard；直接使用底层 `SessionGuard::new` 不附带应用注册表。没有策略时保持原生行为。这些入口提供持久化设备规则的接线点，设备撤销仍需具有授权的持久化状态及事务规则。

自定义策略拒绝只退出实际 Guard，保留其他 Guard 和无关会话数据；原生凭据指纹失效仍保留既有的整份会话清理行为。
