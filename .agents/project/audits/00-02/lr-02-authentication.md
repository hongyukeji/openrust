# LR-02 认证契约验收

## 请求身份与会话并存的密码校验 {#rel-v01-native-guard-password}

2027-01-01，Windows x64、Rust 1.99.0，基线 `1375e96de`。复核[固定框架的认证测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/authentication.rs#L1055)，对照本仓 `Request::authenticated`、`resolve_identity` 和 `validation/current_password.rs`。公开的 `#[validate(authenticated)]` 表单复用 `UpdatePassword`，只执行验证，避免密码更新掩盖身份选择。

通过原有 `native_user_provider` 的 HTTP 内核和真实登录 Cookie，在请求中同时提供会话与 Bearer。带密码的请求身份在没有 Cookie 和存在别人的 Cookie 时均能提交自己的密码。改用会话密码、同编号但没有密码、不同编号但没有密码都返回 422，错误字段为 current_password。未知令牌即使带有 Cookie 也返回 401。对照正常改密、旧 Cookie 失效及密码替换后重新登录。限流核对相同模型和编号共用额度，另一编号和相同编号的另一模型独立计数，访客另按 IP 分开。

守卫 `rel-v01-api` 运行 `cargo test --locked --offline -p openrust-framework --test native_user_provider`。使用 SQLite 和项目独立 MySQL、PostgreSQL 夹具。另跑 `native_request_guard`、`auth_cache_reset`、`validation_current_password` 和 `testing_request_identity`，覆盖认证缓存、命名守卫、用户解析失败重试与测试身份隔离。日志在 `target/tmp/lr06-view/second-auth.log` 和 `second-{mysql,postgres}-native_user_provider.log`。

五个默认目标共 17 项通过。外库各复验自定义提供器生命周期。密码与会话使用 TestApp 的 HTTP 内核，命名守卫用真实 TCP，不将前者计作外部网络。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 请求守卫优先的唯一性排除 {#rel-v01-guard-unique-exclusion}

2027-01-01，Windows x64、Rust 1.99.0，基于 `1375e96de`。固定框架 [src/validation/database.rs](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/validation/database.rs#L453) 的 `id_text` 只接受数字或字符串。[声明式用法](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/validation.md#L1227)复用已登记用户。OpenRust 同时测试 `Rule::unique_in::<String>(…).ignore_user()`，两种写法都经 `auth::user_id` 和 `Unique::resolve_exclusion`。

实际 TCP HTTP 中默认 Guard 可解析 17，正文也传入 17，而 `Authenticate::via::<TokenGuard>()` 解析 18。数字及文本形式的 18 都可提交自身邮箱，提交 17 的邮箱返回 422 且错误定位到 email。复合 ID 返回 500，未通过请求守卫的请求返回 401。无请求守卫时验证默认用户和访客的排除差异。登记会话模型 ExternalAccount 的认证列为 external_id，让 id=22 的记录拥有 external_id=18。外部模型读取 18 时只能忽略这条记录，异型 TokenUser 的 18 则只能忽略 id=18 的记录。两种写法都核对允许和拒绝，测试模型沿用应用密码与记住令牌字段的序列化排除。

`cargo test --locked --offline -p openrust-framework --test validation_database_exclusion` 通过隔离 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。项目夹具分别提供 `TEST_MYSQL_URL` 与 `TEST_POSTGRES_URL`，显式要求对应连接。日志位于 `target/tmp/lr06-view/` 下 `second-six.log` 和 `second-{mysql,postgres}-validation_database_exclusion.log`。

初版夹具漏建模型查询所需的 password 和 remember_token 列。排查 HTTP 500 后补齐两列，并把插入改为显式列清单。复跑三库均通过，未修改生产认证逻辑。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 2027-01-01 Axum 请求提取与类型化验证链接 {#rel-v01-axum-authentication}

在 `f7dbc5c29` 的原生 Windows x64、Rust 1.99.0 上，使用普通认证参数的处理器可以核验类型化链接，改用 `AxumParts<EmailVerification<U>>` 时，重复签名的同会话请求返回 500。原提取器以请求部件构造临时请求，再从该请求进入容器作用域，导致应用的请求元数据被临时对象覆盖。三个认证提取器现在先确认部件属于当前请求，再共用关联到真实请求的受限句柄。密码重置仍按当前应用的 Web 守卫配置解析提供器。 [固定 Laravel Rust 认证守卫](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/auth/guard.rs#L229) · [固定邮箱验证](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/verification.md)

实际 HTTP 内核用 `AxumParts` 核对访客 401、登录后读取正确复合标识、重复签名 403 且未写入、有效链接验证和幂等回访、已验证会话继续通过保护路由。自定义提供器通过 `AxumParts<Passwords<U>>` 核对跨账户拒绝、并发令牌仅成功一次、消费后的拒绝、重新读取哈希后的登录。独立消费者核对 `auth::id_string` 的数字、保留前导零的字符串、复合 ID 与序列化失败，并用独立登录的第二个账户复验跨账户链接拒绝。正式邮件投递和完整部署组合仍按原认证记录验收。

本轮七个 Cargo 目标 25 项通过，更新后的并发密码重置与提取器夹具单独通过。工作区 879 个 Cargo 目标通过格式检查和全目标严格 Clippy，三语正文各通过 122 章和 124 份 Markdown 的检查。证据位于 `target/tmp/lr06-view/{auth-native-final-tests,auth-axum-and-continuous-final,auth-native-final-checks}.log` 和 `target/tmp/lr06-contracts/{auth-native-axum-parts,auth-native-third,auth-terms-docs}.log`。

## 2026-12-19 数据库密码重置身份隔离

MySQL 8.4.13 修复前在 `DatabaseTokenRepository` 复现大小写变体身份通过原令牌校验。查询保留邮箱索引条件并复核原文；领取和结算精确匹配哈希。创建改为插入冲突后仅更新相同地址，PostgreSQL 使用冲突忽略，其他驱动只处理唯一约束错误。清理包含已失效的截止秒。`password_reset` 在 SQLite、MySQL 和 PostgreSQL 18.7 启用真实数据库的组合中 7 项通过，过滤 Redis 项。覆盖并发签发与领取、变体地址拒绝、删除隔离、旧结算与过期清理。未推断默认 HTTP 提供器会将邮箱变体解析为不同账户。

## 2026-12-18 常驻内核、会话标识与到期边界

macOS arm64、Rust 1.100.0。`auth_cache_reset` 在同一 HTTP 内核并发交错两个租户的同号身份与访客，请求间不共享 Guard 选择与缓存。`session_database` 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证大小写和尾空格变体不能续写、读取或删除原 ID，会话并发创建、登出后条件保存及加密存储均通过。保留索引等值条件后追加精确比较；新建遇唯一冲突仅允许按原 ID 更新。

原先数据库和文件在截止点仍可读取，清理却会删除。现统一在超过期限后清理。`session_database` 控制应用时钟检查数组、实际文件与三库。`session_http` 的 `replayed_cookie_and_collection_observe_the_application_clock` 在三库从 HTTP 写入，前进 60 秒后通过 `session:garbage-collect` 保留并成功续读，续读后再前进 61 秒清除，原 Cookie 只得到访客。Cookie 驱动独立核对第 59 秒及第 60 秒重放。三语 `check_content.mjs` 通过。

启用 `sanctum`，配置三库并显式包含忽略用例，`authorization`、`sanctum_authentication`、`session_authentication` 和 `session_database` 共 24 项通过。`auth_cache_reset`、`auth_configured_extensions`、`broadcasting`、`native_request_guard`、`session_devices` 和 `session_http` 共 49 项通过；另复验 `password_reset`、`typed_credentials`、`password_user_bindings` 和 `validation_current_password`，未配置外部 Redis 密码重置夹具。

`8b97baae1` 的 `native_composite_identity` 通过。两个租户都使用编号 7，错误邮箱提交令牌返回 422，正确邮箱可使用一次，再次使用返回 `errors.email`。另一租户不能用新密码登录。登录后仅回传 Cookie 仍得到 `[1,7]`，未验证的邮箱访问受保护页面返回 403。结合 `native_user_provider` 的 `0007` 与 `7` 查找、失效账号、旧哈希写冲突和验证链接错误传递，覆盖原生提供器与包装用户。

## 2026-12-18 密钥轮换与凭据撤销

`openrust` 的 `typed_auth_configuration encrypted_sessions_and_recallers` 用三个应用共享 SQLite 加密会话。轮换期分别用旧会话和记住登录 Cookie 恢复用户 7，移除旧密钥后更新过的会话仍有效，原始 Cookie 返回 401。改密前保留未迁移设备，改密后立即查库只剩当前设备，旧设备再次访问返回 401。

`openrust-framework --features sanctum` 的 `sanctum_authentication fingerprint_tracking` 用当前密钥加密 Cookie，仅替换会话内的旧签名。轮换期首次访问 API 返回 200，移除旧密钥后该会话仍返回 200，未访问的旧签名返回 401。`session_devices`、`encryption`、`native_user_provider`、`test_response_auth` 共通过 19 项。明文和加密存储均核对独立计算的 v1 签名，覆盖无效密钥、凭据版本变化及访客回跳。普通 `abort(401)` 无 Location，也不写入 `url.intended`。

`openrust-fortify --features sanctum --test starter_credentials -- --include-ignored` 在隔离 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过一项。覆盖无密码用户撤销、旧模型签发、令牌过期和清理。原夹具在命令消费应用后沿用其连接，三库均报连接失败。改由新节点读取同一数据库，确认清理已持久化。

## 2026-12-18 模型提供器与重置令牌

三库再以空 SQLite 库作为默认连接，仅在 `auth.providers.users.connection` 指定的 `fixture` 库建表，`mapped_provider` 均通过。重复页面标记见 `0ff67dda3`。`06765329c` 保留应用错误里的验证字段与表单错误袋，显式指定 409 时仍返回 409。Rust 1.99.0 下 `typed_form_errors`、`native_error`、`exception_rendering`、`password_reset` 和 `error_conversions` 共 55 项通过。`eadc0a933` 后补跑 `database_time_boundary`、`model_fields` 和新增显式状态断言的 `typed_form_errors`，共 11 项通过。

`cargo test --locked -p openrust --test typed_auth_configuration` 在 SQLite 上通过 8 项。通过 `TEST_TYPED_AUTH_DATABASE_URL` 分别指定隔离 MySQL 8.4.13 与 PostgreSQL 18.7，筛选 `mapped_provider` 和 `password_updates_respect_model_hooks`，各通过 2 项。

独立 `AuthConfig::finish` 报告缺少验证页面和重复守卫。应用发现验证路由后，从 `Registry` 解析 `Users<MappedAccount>`，拒绝错误用户类型。登录名、密码、邮箱、验证时间和记住登录令牌分别使用列别名。旧快照不能验证已变更的邮箱，写入令牌后新邮箱与密码保持原值。MySQL 修复前拒绝带 `Z` 后缀的时间戳，改用模型填充的 UTC 日期时间后验证成功。

错误密码返回 `handle` 字段错误，会话与记住登录 Cookie 均能恢复身份。`Passwords::send_reset_link_with` 对旧邮箱不触发回调。新邮箱的令牌首次改密成功，再次使用由 500 修复为 422 且含 `errors.email`。旧密码无法登录，新密码登录成功。此处通过回调接收令牌，未投递外部邮件。

最低版本运行 `cargo +1.99.0 test --locked -p openrust-framework --doc model_users -- --nocapture`，反例在 `.session::<Users<Member>>()` 处产生 E0271，指出认证 ID 为 `u64`，模型主键为 `String`。

## 2026-12-18 记住登录与具名守卫

`cargo test --locked -p openrust-fortify --features sanctum --test starter_ui browser_devices` 通过 8 项。默认功能下此模块不参与编译。共享会话测试改写 `user_id` 元数据后，仍能列出实际登录的设备，撤销 Web 身份后管理员 `99` 继续访问。结合 `session_authentication_on_mysql` 对登录、记住登录恢复及注销后的 `user_id` 断言和 `testing_request_identity` 的模拟身份隔离检查，覆盖数据库会话归属。

`62669a7aa` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 上通过 `cargo test --locked -p openrust-framework --features redis --test native_user_provider`。登录并立即改密后，只带新签发的记住登录 Cookie 可恢复用户。请求先删除 Cookie 再改密时，响应保留删除指令。提供器改密期间轮换令牌后，响应没有补发旧令牌，旧凭据返回 401，新会话仍能访问账号。

`0290c43e5` 在 SQLite 和独立 MySQL 8.4.13 各通过 `--test test_response_auth` 8 项，外部库指定 `TEST_ELOQUENT_MYSQL_URL`。Web 用户 `001` 和员工 `002` 分别保存在 `_auth.web.id` 与 `login_staff`。退出当前 Web 设备只删除 `remember_web`，用退出后的会话或单独的 `remember_staff` 均能通过 `auth:staff` 恢复员工身份。

## 2026-12-18 包装用户与唯一性排除

通过构建守卫运行 `cargo test --locked -p openrust-framework --features redis --test testing_request_identity --test native_request_guard --test validation_database_exclusion`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过 11 项。外部库分别只传 `TEST_MYSQL_URL` 或 `TEST_POSTGRES_URL`。增加混合守卫断言后在三库单跑 `unique_excludes_only_the_wrapped_members_configured_key` 通过。

`member_key` 与 `id` 交叉指向不同记录。包装用户只排除自身 `member_key`，正文伪造的键无效。另一类型的请求守卫与会话测试身份并存时按令牌用户的 `id` 排除，提交会话用户邮箱返回 422 且错误落在 `email`。受保护表单对访客返回 401，嵌套会话身份触发提供器查询失败时返回 500。

## 请求守卫优先级与跨账号会话

macOS 默认功能，通过构建守卫运行 `cargo test --locked -p openrust-framework`，按下列名称追加 `--test`。

- `0ff67dda3` 的 `auth_page_discovery`、`handler_urls` 验证启动时合并报告重复页面、缺 GET 和缺少实际参数，转义花括号不能代替参数。容器解析 `Pages` 后生成的重置与验证链接可访问。
- `b2b0aa98e` 的 `testing_request_identity` 验证 `Auth::of` 缺会话不构造提供器，失败后同请求重试并复用成功实例，下一请求重新构造。`native_request_guard`、`request_facade`、`request_facade_full` 覆盖无状态路由、独立 Axum 提取、借用取消、替换与恢复。
- `8b3a00b9d` 的 `native_user_provider` 修复前账号 `0008` 被错误限流。修复后同一用户 `0007` 的会话与请求守卫共享额度，`0008` 与另一用户类型的 `0007` 独立计数。`native_request_guard` 验证默认认证返回 401，显式优先级允许前置中间件返回 409。三语站点两种挂载共 12 项浏览器检查通过，每种挂载验证 6723 个锚点链接。
- `7aeb013a4` 的 `session_authentication` 分别筛选 `session_authentication_on_sqlite` 与 `session_authentication_on_mysql`。后者指定独立库 `TEST_ELOQUENT_MYSQL_URL` 和 `REQUIRE_ELOQUENT_MYSQL=1`。删除账号 `002` 后混入 `001` 的有效记住登录 Cookie，响应轮换会话并删除 Cookie，MySQL 8.4.13 会话归属为空。单独使用原凭据仍可恢复 `001`，改密后旧凭据失效。仍需补验同请求令牌轮换与具名守卫。

7837d40d8 session/mod.rs、testing/response.rs：web 身份键由 login_web 迁为嵌套 _auth.web.id，公开 session::USER_ID_KEY 和 auth::USER_ID_KEY。原会话不迁移，具名守卫仍隔离。影响登录恢复、设备归属检查、密码变更清理、Fortify 和 TestResponse。

对照 `7837d40d8` 的 `auth/mod.rs`，派生验证和两种限流使用统一的类型与 JSON 标识，数字限流旧键不迁移。`user_id` 对包装用户先取原生类型再选主键列，仍依赖本仓可变请求。

7837d40d8 src/model/users.rs 按模型列元数据查找登录字段。派生宏保留 LOGIN_FIELD 作为表单名，向动态用户契约增加有默认实现的 username_column，主键、密码、令牌和重置邮箱使用模型实际列。非模型的手写契约沿用默认字段名。

对照 7837d40d8 src/model/users.rs：model::Users<M> 从动态提供器别名迁移至原生 UserProvider。显式构造动态服务仍用 auth::EloquentUserProvider::new；保留应用模型注册、连接选择与守卫读写，补充 Registry 解析及派生邮箱写入。

对照 7837d40d8 auth/mod.rs、guard.rs：新增 AuthConfig::__page、finish、Registry::definition 与 guard::Definition。原生提供器解析参数沿用本仓 Arc<Container>；现有动态模型提供器仍需独立适配。应用容器注册最终页面和注册表，保留旧版路由发现入口。

对照 7837d40d8 auth/pages.rs：保留现有 GET/ANY 页面要求，Pages::check_routes 返回问题列表，应用装配合并重复标记及路由错误；容器中的 Pages 提供 reset_password、verify_email 处理器。尚未运行启动及 HTTP 消费者。

对照 7837d40d8 auth/guard.rs load、remember_token：会话中有身份但解析失败或用户消失时不再回退到记住登录。恢复失败删除无效 Cookie；update_password 和 logout_other_devices 只续签原先通过校验且写回后仍有效的令牌。保留具名守卫设备拒绝的局部清理。待真实 HTTP 验收。

7837d40d8 auth/guard.rs：会话及记住登录按解码后的应用密钥签发 HMAC，接受轮换密钥。迁移影响包括旧版无密钥 Cookie 摘要、直接使用 base64 配置文本的旧指纹失效；不兼容旧格式。保留凭据版本和守卫隔离。同步常规守卫、Sanctum、密码变更与重置清理。

7837d40d8 auth/mod.rs、auth/middleware.rs 和 core/src/crypt/hmac.rs：新增 signed、unauthenticated，复用 aws-lc-rs 及锁定的 hex 0.4.3；密码重置保留二进制缓存，HTTP 渲染仅识别带访客错误且状态为 401 的应用错误。待实测。

7837d40d8 auth/guard.rs 的 Auth::of 在匹配会话上解析提供器，按请求复用成功结果；请求守卫可单独使用。计划由 SessionUsers 增加默认初始化钩子，原生提供器在请求上下文复用，动态守卫保留原配置入口。待验收请求隔离、失败重试与缺少会话。

7837d40d8 auth/guard.rs 会话和记住登录使用可序列化的类型化标识。AuthIdentifier 新增 Array、Object，影响穷举匹配；限流、Reverb、验证通知、测试身份改用 Display。数据库 JSON 复合值保留结构，不把 JSON 文本猜作对象。待验收会话、记住登录和标识隔离。

7837d40d8 auth/verification.rs 以原生 Authenticatable 和派生登记为准。放宽 Passwords<U>、EmailVerification<U> 及两套路由提取器的额外动态约束；动态用户增加默认隐藏方法用于识别会话包装内的原生用户。密码重置保留提供器对象用于签名和写回。待集中覆盖纯原生用户与原有双契约模型。

7837d40d8 的 session<P: UserProvider> 不要求用户另实现动态接口。迁移 SessionUsers 的用户约束和测试身份转换，原生用户在守卫边界包装，派生及既有双契约类型保留动态能力。Auth 的登录、验证使用原生 LOGIN_FIELD，旧动态用户迁移到显式 legacy 方法。消费者：session_authentication、test_response_auth、password_reset；待运行。

对照 7837d40d8 的 http/src/auth/mod.rs：原生 UserProvider 和 Provider<U>（含后续 find_by_email）从 AuthResult 迁至 openrust::Result。影响应用自定义实现及直接匹配错误的调用方；迁移 native_user_provider、testing_request_identity、password_reset，动态 contracts::auth::UserProvider 保留 AuthResult。登录、重置、写入冲突与 HTTP 错误传播待集中验收。

对照 7837d40d8 crates/http/src/auth/mod.rs、src/model/users.rs：UserProvider::__id_column 默认 id，模型提供器取 metadata 主键，auth::user_id 按用户类型选择会话提供器列，未匹配的动态用户保留原列。testing_request_identity 增加 member_key 断言，尚未运行。

对照 7837d40d8 crates/http/src/auth/mod.rs：RequestGuard::user 由 &mut Request、AuthResult 改为 &Request、框架 Result。迁移 native_request_guard、native_user_provider、testing_request_identity 的六个实现与三语示例。动态 via_request 不变。待验 400、401、重复提取及身份隔离。

对照 7837d40d8 crates/http/src/auth/guard.rs：AuthCache 共享作用域 RequestHandle，实际身份仍由当前请求及会话守卫管理。Auth::of 检查内核建立的缓存归属；native_request_guard 新增直接读取与外来部件拒绝用例。待集中编译和实际 HTTP 验收。

类型化 check_password 按 7837d40d8 guard.rs 读取原生 auth_password，动态 Identity 和 DatabaseUser 使用 check_legacy_password 保留旧错误传播；待 HTTP 验证。

对照 7837d40d8 crates/http/src/auth/guard.rs：RequestUser::insert 复用请求守卫身份安装逻辑，Auth<U> 的 user、id、check 与策略调用不再要求动态用户契约。native_request_guard 新增仅实现原生契约的 HTTP 消费者，尚未编译或运行。

## 类型化守卫标识迁移（开发中）

7837d40d8 crates/http/src/auth/guard.rs 的 Auth<U>::id 返回 Option<U::Id>。原 Option<AuthIdentifier> 调用迁至 identifier，包括仅实现对象安全契约的授权、广播和 DatabaseUser 消费者。动态 Guard 与门面不变。应用 User 和派生 NamedUser 分别按 u64、String 约束 HTTP 消费者，待集中验证。

## 认证请求部件提取（开发中）

对照 7837d40d8 的 crates/http/src/auth/guard.rs 和 src/auth/{mod,verification,passwords}.rs，Auth、EmailVerification、Passwords 的 Axum FromRequestParts 复用 RouteDependency，新增守卫 Clone 和脱敏 Debug；auth 根导出 PendingAttempt、PendingLogin、AuthenticateVia、RedirectIfAuthenticated。保留既有门面及守卫 id 返回契约。未编译，待 HTTP 核对直接参数与 AxumParts 的会话一致性、提取失败和跨请求隔离。

## 类型化密码重置（开发中）

对照 7837d40d8 的 src/auth/passwords.rs，新增 ResetPasswordEmail 和 auth::reset-password 内嵌视图，Debug 隐藏链接及令牌。Passwords<U> 通过 SessionUsers 注册的类型化提供器注入，按 54c44ad0 使用 find_by_email。默认缓存按用户加锁，60 秒限流、60 分钟过期，HMAC 绑定邮箱，发送失败只回收对应记录。重置前消费令牌，写回后重读用户并安排会话清理。既有 broker 保留。

改由 AuthManager 按 web 会话守卫配置解析提供器，替代仅适用于 SessionUsers 的独立绑定。Eloquent 核对模型类型、从主库读取并复用 update_password_hash 条件更新及回读；自定义提供器核对 SessionConfigured，再由 NativeProvider 转发。骨架 User 可转为邮件 Address。待分别验证骨架默认配置、非邮箱登录的类型化提供器及用户类型错配拒绝。

密码重置回读同时检查类型化 ID、守卫 ID 与新哈希。沿用 SessionGuard 的旧指纹回收条件，未开启登录指纹校验时单独记录 web 回收指纹，不改变 auth.session 行为。待验旧登录、回读哈希不一致、改密后并发新登录、多守卫共存和无指纹记录。

未编译运行。native_verification_mail_view.rs 已补 HTTP 邮件消费用例；仍需真实处理器、队列、非邮箱登录、密钥轮换、过期、并发消费、旧发送失败与新签发交错、写回失败和多会话验收。

## 请求用户标识（开发中）

对照 7837d40d8 的 crates/http/src/auth/mod.rs::user_id，新增 auth::user_id，供 unique.ignore_user 复用。请求守卫优先，保持 JSON ID 类型。OpenRust 当前 Request::user 需要可变借用，动态主键列返回 String 而非静态引用，错误沿用 AuthResult。native_request_guard.rs 加入带前导零字符串 ID 的 HTTP 对照。未编译、未验收；待验证访客、动态列、混合守卫和三库排除行为。

## 类型化验证链接标识（开发中）

对照 7837d40d8 的 src/auth/verification.rs，SessionGuard::verify_email 改为 Request::validate_signature，与 temporary_signed_route_to 共享原生绝对签名契约。native_user_provider.rs 已补重复签名返回 403 且重新读取用户仍未验证的断言。未运行，待三库 HTTP 与邮件回归。

对照固定 7837d40d8 的 crates/http/src/auth/mod.rs::id_string 和 src/auth/verification.rs。新增 auth::id_string，EmailVerification::url 和会话验证按 auth_id 读写，提供器刷新后同时检查类型化 ID、原守卫 ID 和邮箱。自定义模型两种 ID 文本不同需重发链接。未编译；待真实 HTTP 和邮件消费者验证数字、字符串、序列化失败及刷新身份变化。

### 请求守卫与无类型身份

数据库唯一性规则：对照固定版 `auth::user_id` 和 `src/validation/database.rs::id_text`，请求身份保存 JSON 标识，`Unique::resolve_exclusion` 优先取请求守卫的数字或字符串标识。会话模型同型时取认证标识列，异型或无注册时取 id，显式列继续由 DatabasePresenceVerifier 覆盖。[三库排除验证](#rel-v01-guard-unique-exclusion)覆盖声明式、手写入口及上述主键差异。

基点 `52f5bc8da`，开发中。固定框架 `7837d40d8` 的 `auth/request.rs`、`auth/guard.rs`、`auth/mod.rs::Identify` 和 `tests/authentication.rs` 要求无类型消费者优先使用请求守卫。新增 `Request::authenticated`，为兼容可变会话解析借用 `&mut Request`。保留原有 `user(guard)` 和 `user_as::<U>(guard)` 契约。

请求守卫与测试身份同步保存类型、序列化 ID 和可选密码哈希。未指定守卫的当前密码、表单授权和数字限流使用该身份；显式守卫和原会话用户路径保留。[请求身份实测](#rel-v01-native-guard-password)覆盖请求守卫和会话并存、无密码、同编号、访客、失效及测试身份隔离。

### Sanctum 单条撤销

基点 `0eb833930`。真实 HTTP 夹具限定信任回环主机，避免 SPA 示例域名导致 400。关系查询按归属列类型绑定。PostgreSQL 实测单条撤销传入整数 0 与字符串归属列比较时报错，现按主键定位并按文本比较归属，保留原始归属复核和删除锁。错误归属返回 false，不更改公开签名。

WSL2 Linux x86_64 Rust 1.95.0，隔离守卫 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test scheduling --test sanctum_purge --test sanctum_authentication --no-fail-fast`。调度报告 20 通过、2 个子进程入口忽略，含 Artisan 钩子顺序和失败输出；不计独立 Redis 验收。Sanctum 认证报告 6 通过（含无 MySQL 环境直接返回）、1 忽略，SQLite 清理通过。另用 Docker MySQL 8.4.13 和 PostgreSQL 18.7 显式执行各自 Bearer/SPA 真实 HTTP 测试及 `TOKEN_PURGE_DRIVER` 指定的清理测试，各两项通过。含取消回滚、105 条物理删除及其他归属保留。

### 安装后模型消费者

基点 `bb1917613`。WSL2 Linux x86_64，Rust 1.95.0，Docker MySQL 8.4.13。复制下节真实安装产物并同步本批框架差异，设置 `MODEL_LAYERING_INSTALLED` 和独立编译的 `MODEL_LAYERING_PARSER`，守卫下由 `tests/mysql_acceptance.py` 驱动 `tests/generated_model_layering.py` 安装后阶段。日志在 `target/tmp/rel-v01-wsl/native/model-layering-w_by4wt7`。首装和安装后复验分批执行。

Sanctum、Passport、Fortify 组合通过构建、重装保留动作、迁移、路由清单、`layering:probe`、真实 HTTP、应用包格式化、`cargo clippy --locked --features sanctum,passport,fortify --bin main -- -D warnings` 和回滚。HTTP 和 Artisan 均创建、验证、重复验证、按类型化主键回读、检查敏感列隐藏并删除用户。已有 API 文件未生成 /api/user，改在验收副本显式注册 Sanctum 路由验证匿名 401。Clippy 修正调度旧钩子输出传参和 Sanctum 表名借用。调度钩子与令牌存储独立回归、最终 REL-V01 另验，无公开接口变化。

### 生成应用安装阶段

基点 `dffdc19e7`，WSL2 Linux x86_64、Rust 1.95.0，在独占构建守卫下运行 `python3 -B tests/mysql_acceptance.py -- python3 -B <隔离源码>/tests/generated_model_layering.py`，预设同版本 `MODEL_LAYERING_PARSER`。MySQL 8.4.13，目录 `target/tmp/rel-v01-wsl/native/model-layering-kkm2x2sx`。默认应用真实 HTTP、迁移、普通／字段／自定义模板模型生成、覆盖拒绝通过。Sanctum、Passport、Fortify 首装和重装通过模型差异检查，Fortify 无效隐藏列与语法错误拒绝、零部分写入、恢复后重装通过。

旧动作断言只接受 User::create，实际生成的是 `<User as Model>::create`。改用语法令牌后对该目录的实际动作单独检查通过，13 项分层契约回归通过。未跑到安装后的服务编译、HTTP、Artisan 探针、Clippy 及回滚。验收卷余 630 MiB，进程退出后持锁清理编译目录，卷内恢复约 20 GiB。接续需重建解析器，工具 PATH 包含 lr03-lint/bin 和 lr03-clippy/bin。此批仅改测试，不改变开发者接口。

### 生成应用模型检查

基点 `ce3c62929`。旧检查只识别手写 `ModelState` 和显式 Clone。语法桥接补充声明式 User 的模型属性及隐藏数组，核对安装前后允许的差异。覆盖骨架源码模拟首次新增隐藏配置、已有配置追加、误放 fillable、其他结构体、重复配置及无关字段修改。

WSL2 Linux x86_64 Rust 1.95.0，守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test model_layering_parser` 通过 2 项。以该二进制设置 `MODEL_LAYERING_PARSER` 运行 `python3 -B tests/generated_model_layering_contract_test.py -v` 通过 13 项。仅检查验收工具，未改变公开接口。联合脚本仍使用旧 fillable、hidden 语法，需迁移后执行真实安装流水线。

### 钩子撤销认证写入

基点 `276973c23`。原条件只约束旧记录，钩子可在撤销目标修改后留下附加字段，或同时更换邮箱。现对声明式认证条件更新检查最终写入列，拒绝修改主键、改写受保护邮箱或缺失目标变更。公开签名不变。独立 `HookUser` 通过提供器尝试恢复旧哈希，通过 `MustVerifyEmail` 测试附加修改、拒绝、撤销验证时间及更换邮箱，重新查询确认无部分保存。

沿用下节守卫命令与组合，SQLite 10 项含真实 HTTP、Docker PostgreSQL 18.7 两项、MySQL 8.4.13 三项通过。三语内容和 Rust 格式通过。未计入生成应用、SMTP 或最终发布验收。

### 改密钩子和邮箱验证

基点 `511dadea6`，对照固定框架 `7837d40d8` 的 `src/model/users.rs` 和 `tests/model_users.rs`。公开签名不变。声明式模型验证邮箱从写库单独读取，执行更新生命周期，更新条件包括主键、精确邮箱与空验证时间。旧邮箱或重复操作不发 `Updated`，不保存调用者未提交的姓名修改。撤销验证及非声明式模型仍直接条件更新。独立 `Users<HookUser>` 实测改密钩子改写附加字段、拒绝时保留旧哈希与空时间戳。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test typed_auth_configuration --test email_verification_persistence --test password_reset_http -- --skip http_authentication_links_from_real_smtp --skip mysql_verification_requires_current_email_and_emits_once`，SQLite 10 项通过，含真实 HTTP。Docker 验收脚本分别在 PostgreSQL 18.7 和 MySQL 8.4.13 运行改密钩子与指定连接邮箱竞争，均通过；MySQL 另通过 `mysql_verification_requires_current_email_and_emits_once`。三语内容与格式通过。未运行真实 SMTP、macOS 或最终交付组合。

### 凭据版本竞争

基点 `7f29ff004`。首次 SQLite 复验发现声明式模型默认投影未含额外的凭据版本，导致旧快照报配置错误。认证提供器按已有作用域配置为声明式模型补选版本列，普通查询不变。通过 `Updating` 监听器在读取和改密 SQL 之间仅推进版本，旧快照改密返回未认证，哈希保持原值且未触发 `Updated`。刷新后成功，仅发一次 `Updated`。

沿用显式改密的 WSL2 Linux Rust 1.95.0 隔离守卫命令，SQLite 6 项通过。Docker PostgreSQL 18.7、MySQL 8.4.13 加密会话分别通过 `password_changes_keep_the_current_device_and_revoke_the_other_device`。竞争由真实提供器调用和数据库更新触发，不等同于双主机验收。

### 显式改密的条件模型更新

基点 `207970b06`。对照固定 `7837d40d8` 的 `src/model/users.rs` 及 `tests/model_users.rs`，声明式用户从写库查询，显式改密复用更新钩子、时间戳和事件。保存时在同一条 UPDATE 核对旧哈希和可选凭据版本，未命中不发更新成功事件。非声明式模型继续使用原直接写入。未改公开签名。

WSL2 Linux Rust 1.95.0 隔离守卫，`cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test typed_auth_configuration` 6 项通过。Docker PostgreSQL 18.7、MySQL 8.4.13 加密会话精确复验 `password_changes_keep_the_current_device_and_revoke_the_other_device`，错误密码未触发更新，HTTP 改密写入时间戳并触发 Updating 和 Updated，两个并发写入仅一个成功且只发一次 Updated。相同组合以 16 MiB 测试栈运行 `--test database_typed_eager --test database_model_write_values -- sqlite declared_model_update_failures_through_http` 5 项通过。自定义改密钩子、凭据版本竞争与邮箱验证写入另验。

### 令牌写入事件隔离

基点 `28f255c5d`，对照固定框架 `7837d40d8` 的 `tests/model_users.rs`。在应用用户模型注册 `Updating` 和 `Updated` 监听器。HTTP 登录及退出后令牌已轮换，两个事件均未触发；同一用户修改名称并保存后，按顺序各触发一次。仅验证 Eloquent 模型事件，未将其作为声明式改密钩子已实现的证据。

沿用下节 WSL2 Linux Rust 1.95.0 构建守卫及隔离源码。SQLite 的 `typed_auth_configuration` 6 项通过，Docker PostgreSQL 18.7 与 MySQL 8.4.13 的加密会话分别通过 `password_changes_keep_the_current_device_and_revoke_the_other_device`。

### 记住登录令牌轮换

从 `bc69bfb4d` 接续。对照上游 `7837d40d8` 的 `crates/http/src/auth/guard.rs`、`crates/core/src/str/random.rs` 与 `tests/model_users.rs`。将守卫原 43 位 Base64URL 令牌改为 60 位字母数字，复用会话 ID 的拒绝采样和错误传播，不改 ID 长度。自定义短列须能保存至少 60 个字符。

守卫下 WSL2 Linux Rust 1.95.0，隔离快照 `cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test typed_auth_configuration` 六项通过。Docker PostgreSQL 18.7、MySQL 8.4.13 用隔离 URL 设置 `TEST_TYPED_AUTH_DATABASE_URL`、`TEST_TYPED_AUTH_SESSIONS=encrypted`，精确复跑 `password_changes_keep_the_current_device_and_revoke_the_other_device` 通过。HTTP 登录和退出后回读令牌，核对长度、字符集、轮换、更新时间仍为空及旧 Cookie 401。首次 PostgreSQL 仅带记住登录 Cookie 导致原会话仍在，改为同浏览器携带两枚 Cookie 后通过。

`model::Users` 仍为 Eloquent 提供器别名，令牌写入走直接更新；未实测模型事件计数。改密仍用带旧哈希条件的直接更新，需保留并发防护并接入模型钩子与事件，不据此关闭模型提供器。

固定 Laravel Rust v0.1.3，`7837d40d8508957fd0e48a25d0087c851095fcc9`。用户提供器、守卫、会话与令牌继续复用现有实现。

## 类型化用户提取

对照 `docs/authentication.md#retrieving-the-logged-in-user` 与 `crates/http/src/auth/guard.rs`。在 `auth` 和 `prelude` 导出 `Authenticated<U>(pub U)`，可和 `Params<T>`、`Json<T>` 等在正式路由中组合。它通过现有请求句柄与 `Request::user` 解析当前守卫，使用原有身份缓存和错误管线，只有访客返回未认证。类型不匹配在处理器执行前返回服务错误。直接读取可选身份使用 `Request::user_as::<U>(guard)`，保留原有未定类型的用户读取入口。未配置登录页面的访客走原有 401；现有中间件的显式跳转保持原语义。固定版的页面标注、浏览器的自动登录跳转、`Auth<U>` 管理方法和任意 Axum 提取器组合继续核对。

实际验收：

- 默认 25 项按测试框架结果通过。其中两个外部数据库分支在默认组合按条件跳过，另有实际 MySQL 8.4.13 两项及 PostgreSQL 18.7 一项通过。覆盖真实 TCP 自定义守卫的身份、访客和错误模型类型，Web 实际内核的会话、CSRF 与类型化 JSON，以及三语文档的提取示例。
- Sanctum 14 项按测试框架结果通过，其中三个外库分支按条件跳过，PostgreSQL 组合标记忽略。MySQL 8.4.13、PostgreSQL 18.7 的两条令牌与 SPA 专项另以独占数据库运行并通过。真实 Bearer 令牌可进入类型化处理器；隔离容器已回收。
- 初轮失败记录保留。补齐旧 Session 和 Sanctum 夹具中缺失的英语配置，按已发布的生成 API 路由核对结构化成功响应。Web CSRF 夹具改用实际表单形状的 JSON 对象，覆盖成功、无效字段 422 与无效 JSON 400。
- 范围格式、启用 Sanctum 的目标 Clippy（沿用既有基线例外）、三语站点锚点和 12 项浏览器检查通过。真实 Artisan 输出 6 条路由，根应用 GET 和 HEAD `/up` 返回 200，SIGINT 退出 0。

执行日志与隔离源码位于 `target/tmp/lr02-authenticated-extractor/`。

## 登录页、首页与访客回访

对照固定版 `docs/authentication.md#marking-pages`、`macros/http/src/auth_page.rs` 及认证 `pages.rs`、`middleware.rs`。通过 `#[auth::page(login)]` 和 `#[auth::page(home)]` 标记处理器，按应用装配后的路由表建立页面映射。同一应用重复标记时在路由启动阶段报错。应用显式启用 crate 发现时，该 crate 的标记须有 GET 路由。其他 crate 的未挂载页面不会污染当前应用。

普通浏览器未认证响应在异常渲染阶段使用已标记的登录页，真实 GET 请求有会话时写入原地址，`Redirect::intended` 消费后清除。JSON 请求、现有显式跳转、自定义异常渲染和未配置登录页的 401 保留原语义。`guest` 使用已注册的首页，未标记首页时仍按原有默认目标处理。密码重置和邮箱验证页及其通知消费者归下一批。

默认 27 项通过，含真实环回 TCP、实际页面回访、会话、HEAD、显式地址优先、重复页面拒绝、Artisan 路由清单和三语提取示例。MySQL 8.4.13 独占夹具复验浏览器回访通过。Sanctum 组合 12 项通过，PostgreSQL 专项按原标记忽略，MySQL 可选令牌分支本次未在该组合提供数据源。未知页面类型和同步处理器两个编译拒绝符合预期。首轮 TCP 夹具未启动内核而返回 503，补齐引导后复验通过。

宏严格 Clippy、启用 Sanctum 的框架目标 Clippy（沿用既有例外）、范围格式、三语锚点和 12 项浏览器检查通过。根应用实际 Artisan 列出 6 条路由，GET／HEAD `/up` 200，SIGINT 退出 0。独占 MySQL 夹具与文档构建产物已回收，日志保留于 `target/tmp/lr02-auth-pages/`。

## 邮件用途的认证页面

对照固定版 `passwords.md`、`verification.md` 与认证页面注册表。补齐 `reset_password`、`verification_notice`、`verify_email` 三种标记。启动时从 GET 路由核对重置令牌和签名验证参数。默认重置邮件和验证邮件通过已标记的处理器生成链接，沿用有效期、签名服务和现有用户能力。保留旧命名路由与自定义邮件／URL 回调。已登录的未验证用户在浏览器访问时可跳转到标记的提示页，有会话的 GET 保存原地址，JSON 请求仍为 403。显式提示路由继续优先。

默认测试 14 项通过，其中 MySQL／Redis 令牌库分支按缺省环境跳过。无标记时的旧命名路由和原有路径编码另经实际邮件回访验证。内核实测重置邮件发送到本地数组传输，邮件链接携带邮箱并回到标记的表单路由。实际 TCP 核对提示页、签名回访、模型主键、并发幂等、邮箱变化、到期、旧命名路由和 403。MySQL 8.4.13 与 PostgreSQL 18.7 各复验 2 项，Fortify 的命名路由消费者复验通过。临时数据库已回收。首轮 Fortify 构建触及 32 GB 停线，守卫释放 51,401,154,560 字节后以同一源码重新执行全部验收，首轮中断未计入通过。

范围格式、宏严格 Clippy、框架目标 Clippy（沿用既有基线例外）、三语文档与 12 项浏览器检查均通过。实际 Artisan 路由列表 6 条，根应用 GET／HEAD `/up` 200，SIGINT 退出 0。本站构建产物已回收，日志和隔离源码位于 `target/tmp/lr02-auth-mail-pages/`。

## 类型化守卫的会话入口

对照固定版 `auth/guard.rs` 与 Authentication 的登录、可选身份与登出示例。新增 `auth::guard::Auth<U>` 用于异步处理器，保留既有 `auth::Auth` 门面和旧的显式请求调用。类型化入口复用本请求选中的守卫，支持 `user`、`id`、`check`、`validate`、`attempt`、`login` 与 `logout`。登录构造器支持 `remember`，复用会话更新、加密 Cookie、凭据事件和密码哈希服务。类型检查发生在写入会话及重算密码哈希前。单独验证凭据可按既有守卫配置重算密码哈希并返回刷新的用户，但不登录。默认使用 `email`，模型可以通过 `username_field` 指定其他列。登录失败使用对应字段和现有语言词条走验证错误管线。

已与拥有型 `Valid<T>` 组合验收。使用借用型 `ValidRequest` 的异步示例仍需核对请求作用域，按 Rust 的单一可变借用管理约束处理。类型化策略、当前密码验证、密码更新、对应派生与配置登记另按实际接口推进。

默认 26 项通过。两个外库可选分支另由实际 MySQL 8.4.13 三项与 PostgreSQL 18.7 一项验收。实际 TCP 覆盖替代身份列、错误字段、验证后仍是访客、密码哈希更新、类型不符时不写密码和会话，以及无会话请求守卫。Web 内核覆盖 CSRF、JSON 422、浏览器回跳、密码不闪存、实际会话标识更新、记住登录和登出。根应用 `User` 补齐 `Clone`，三语文档中的实际处理器用该模型登录，并与独立骨架测试一并通过。Sanctum 组合 18 项通过，含条件式外库分支；独占 PostgreSQL 的令牌专项保持忽略标记。

现有 `Authenticatable` 使用能保留整型与字符串的 `AuthIdentifier`，因此 `id` 返回该类型。固定版的类型化 `Auth<U>` 直接位于 `auth`，本实现保留原门面全名，类型化句柄位于 `auth::guard`。

目标 Clippy（沿用既有例外）、范围格式、三语站点锚点及 12 项浏览器检查通过。实际 Artisan 列出 6 条路由，根进程 GET 与 HEAD `/up` 返回 200，SIGINT 退出 0。构建产物按范围回收，最终验收记录位于 `target/tmp/lr02-typed-auth/delivery/`。

## 类型化守卫的策略与当前密码

对照固定版 `Auth<U>::can`、`authorize` 和 `check_password`。策略沿用同一 `Ability` 契约，普通用户策略拒绝访客，接收可选用户的策略可以允许访客。拒绝状态和消息进入原有异常管线。密码检查沿用应用哈希服务，访客或未设置密码的用户返回 false，会话确认状态保持原样。

默认组合 23 项通过，两个条件式外库分支另用真实数据库执行。MySQL 8.4.13 专项 2 项、PostgreSQL 18.7 专项 1 项与 Sanctum 组合 12 项通过。实际 TCP 处理器核对借用策略参数、访客可选身份、403 文案及 404 拒绝。真实 Web 内核用当前会话核对正确密码、错误密码、访客和确认状态。

范围格式、目标 Clippy（沿用既有基线例外）、三语正文链接和 12 项浏览器检查通过。实际 Artisan 路由列表、根应用 GET 与 HEAD `/up`、SIGINT 退出 0 均已核对。临时数据库和站点产物已回收，证据保留于 `target/tmp/lr02-typed-auth-policy-password/`。

## 类型化会话守卫配置

对照固定版 `docs/authentication.md`、`src/foundation/mod.rs` 的 `with_auth` 与 `crates/http/src/auth/mod.rs` 的 `AuthConfig::session`。应用可声明 `auth.session::<Users<User>>()`，复用已经编译的 Eloquent 模型和既有用户提供器。配置在 Provider 注册后写入 `web` 守卫和 `users` 提供器。已有默认守卫、其他守卫及显式凭据指纹配置继续生效。通过该入口显式启用的 `web` 默认核对密码指纹，旧的无指纹会话需重新登录。其他会话守卫保持原有默认行为。

本实现使用现有 `Repository` 配置接口，重复声明以应用启动错误返回。上游 `AuthConfig::discover`、通用原生 `Provider<U>`、模型派生和类型化密码更新仍按各自入口验收。

默认组合 6 项通过，包含实际应用骨架、重复声明、显式守卫设置、缓存配置重载及 Web 登录。独占 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 1 项真实内核登录专项，确认密码更新后的旧 `web` 会话被拒绝，同一应用的既有守卫会话继续有效。Sanctum 组合 13 项通过，PostgreSQL SPA 专项沿用原忽略标记。三语文档的三个配置片段在同一个消费者中分别执行，三语站点锚点与 12 项浏览器检查通过。

独立副本的真实 `./artisan config:cache` 保存已编译模型和守卫配置，保留全局指纹默认值。缓存下的 `route:list --json` 输出 6 条路由，二进制在随机环回端口的 GET 和 HEAD `/up` 均返回 200，SIGINT 退出 0，`config:clear` 移除验收缓存。首轮二进制复验未通过，验收脚本在生成缓存后才设置禁用的 Runner 和端口，重试在生成缓存前固定这两项。范围格式及目标 Clippy（沿用既有基线例外）通过。日志在 `target/tmp/lr02-typed-auth-configuration/delivery/`，临时数据库与站点产物已回收。

## 显式发现认证页面

对照固定版 `crates/http/src/auth/mod.rs` 的 `AuthConfig::discover`、认证 `pages.rs` 和 `src/tests/auth_pages.rs`。附加包可在 `with_auth` 中按 crate 名选择已链接的页面标记，可以单独选择或与会话守卫一起配置。重复发现去重，多个闭包的选择在当前应用合并。仍由路由装配核对真实挂载、GET 方法、重置和邮件验证参数及重复页面。此前已经通过挂载而生效的页面，以及骨架的通用服务发现保持兼容。显式选择认证页面本身不导入服务工厂。固定版在启动检查中返回一组页面问题，本实现沿用路由启动的首个错误。

默认组合 14 项通过，覆盖应用隔离、未挂载诊断、其他服务互不干扰及既有登录和验证页。Sanctum 组合 9 项通过，专项 PostgreSQL SPA 仍按原标记忽略。隔离副本链接带真实 `#[auth::page(login)]` 的独立 crate，在启动装配时执行三个文档片段。实际 Artisan 路由清单包含包路径。真实 HTTP 的浏览器请求 302 后回访页面 200，JSON 请求 401，GET／HEAD `/up` 200，SIGINT 退出 0。取消挂载后，Artisan 拒绝启动并指向包源码标记的位置。

范围格式、目标 Clippy（沿用既有基线例外）、三语站点与 12 项浏览器检查通过。首轮测试夹具使用了不支持的单元类型响应，改用框架 `Response` 后复验。首次浏览器检查缺少 Playwright 模块路径，使用本机已有模块和 Chromium 复验。独立包、临时配置和站点产物已清理。过程和通过日志见 `target/tmp/lr02-auth-page-discovery/`。

## 类型化密码更新

对照固定版 `docs/authentication.md` 的修改密码与其他设备、`auth/guard.rs` 的 `Auth<U>::update_password` 及提供器密码更新契约。Web 处理器可在验证当前密码和新密码后调用类型化入口。提供器复用原密码哈希和凭据版本的写入条件，从主库重新读取写入结果。只有身份、模型及新哈希匹配才刷新当前设备。更新会轮换会话 ID、CSRF 和已有的记住登录 Cookie，并发布其他设备退出事件。启用会话指纹的内置提供器从主库读取凭据，避免使用滞后的读副本。

类型化更新要求当前守卫启用会话指纹，原有关闭指纹的登录守卫继续使用原有会话行为。自定义提供器可实现新的 `update_password_hash` 契约。此批覆盖旧会话和 Cookie 的拒绝，固定版数据库与内存会话的主动物理回收继续单列核对。

默认应用消费者 6 项通过，含读写拆分 SQLite 的滞后读副本、原密码验证、当前设备 CSRF 更新、原密码重新哈希与并发写入。实际 MySQL 8.4.13、PostgreSQL 18.7 对完整更新测试分别通过 1 项。启用 Sanctum 的框架组合 23 项通过，既有 PostgreSQL SPA 专项按原标记忽略。

隔离副本通过真实 Artisan `migrate --force`、`db:seed --force` 和 `route:list --json`。三个语言的实际示例分别进入 Web 路由，用 SQLite 数据库会话验证错误密码 422、正确更新 204、当前设备仍为 200、其他设备的会话和独立记住登录 Cookie 均为 401、旧密码登录 422 和新密码登录 204。GET／HEAD `/up` 返回 200，SIGINT 退出 0。范围格式、目标 Clippy（沿用既有基线例外）、三语文档锚点和 12 项浏览器通过。

Fortify 凭据回归在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过 1 项。首次回归因原夹具缺少默认语言而在登录前返回 500，补齐语言配置后复验。读写拆分夹具初轮缺少 SQLite 文件，补齐两个独立文件后通过。执行日志保留于 `target/tmp/lr02-typed-password-update/`。独立运行器临时修改的骨架已还原，站点产物和临时数据库容器已回收。

## 密码更新后的会话主动回收

对照固定版 `crates/http/src/session/mod.rs`、`store.rs` 与 `middleware.rs`。保存当前设备的新会话后，数据库和数组存储会清理携带旧指纹的其他会话。数据库按账号索引分批读取，删除前再次核对原始正文，避免删除并发改写后的记录。明文和加密会话遵守相同的清理条件。凭据核对同时包含守卫、账号标识与旧指纹。含有其他守卫登录的记录保留，适应项目继续支持的多守卫会话。不能直接枚举会话的存储沿用原有读写和失效判断。若删除失败，已保存的新会话继续使用，旧凭据仍会被指纹验证拒绝。

根应用默认 6 项、Sanctum 组合 24 项通过，既有 PostgreSQL SPA 专项沿用忽略标记。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 的明文和加密矩阵各通过两项，均在旧设备再次访问前直接检查数据库删行，并核对同一记录的其他守卫仍可访问。数组存储的直接消费者确认旧记录已删除，当前及无关记录保留。数据库方言本批实测覆盖上述三库。

实际 Artisan 迁移、播种与路由清单通过。真实二进制的三语处理器在加密 SQLite 中分别将同一用户旧会话数从 2／3／3 降为 1。通过临时触发器阻止一个旧会话删除后，密码更新仍返回 204，当前设备为 200，旧设备为 401，应用日志有清理失败告警。GET／HEAD `/up` 均为 200，SIGINT 退出 0。范围格式、目标 Clippy（沿用既有例外）、三语文档和 12 项浏览器检查通过。独占容器、临时数据库、文档产物均已回收。证据保留于 `target/tmp/lr02-stale-session-cleanup/`。

## 原生认证凭据类型

对照固定版 `crates/core/src/hash/mod.rs`、`crates/core/src/auth/remember_token.rs` 及 `docs/hashing.md`。新增 `hash::PasswordHash`、`auth::RememberToken` 和 `hash::make`、`check`、`needs_rehash`。凭据类型隐藏调试内容，通过现有数据库 `Value` 和类型化模型列按文本读取和写入。自由函数沿用应用选定的驱动，支持已有 bcrypt 和 Argon 配置。需要逐次选项或具体失败原因时使用原有 `Hash` 门面。

类型化创建和 `Auth<U>::update_password` 共用 72 字节上限。超限通过原有错误管线返回 422。固定版的独立 `PasswordTooLong` 类型在此体现为 `HashError::PasswordTooLong` 分支。兼容的字节型 `Hash::make` 与数据库字段格式保持现行行为。固定上游的完整模型派生、SQLx 类型适配及通用类型化用户提供器仍分别跟踪。

SQLite 的 bcrypt 与 Argon2id 分别通过实际 HTTP 创建、类型化模型列写入、文本读取和验证。MySQL 8.4.13 与 PostgreSQL 18.7 分别复验真实数据往返。四个编译负例确认两个类型均无 Serde 序列化和反序列化。既有哈希、哈希属性转换、异常转换及真实认证共 47 项，根应用认证 6 项均通过。两处旧测试最初因替换配置后缺失语言项阻断实际 HTTP，补齐夹具后重新执行通过。

实际 Artisan 路由清单及三语文档的哈希更新示例均在真实二进制执行，覆盖匹配时升级、无需升级、密码错误与 75 字节密码返回 422。GET／HEAD `/up` 200，SIGINT 退出 0。范围格式、目标 Clippy（沿用既有基线例外）、三语文档锚点和 12 项浏览器检查通过。临时数据库与站点产物已回收，隔离应用已还原，日志保留于 `target/tmp/lr02-native-credential-types/`。

## 用户身份派生

对照固定版 `macros/http/src/authenticatable.rs`、`crates/http/src/auth/mod.rs` 和认证文档。新增 `auth::Authenticatable` 类型化 Trait 及同名派生。惯例字段和 `#[auth(...)]` 都可声明标识、密码或记住登录令牌。凭据字段接受类型化值或 `Option`。用户名显式标记优先，邮箱字段为后备。派生同时生成现有 `contracts::auth::Authenticatable` 实现，继续使用已装配的请求守卫、类型化用户提取和凭据检查。

在原生入口保留字段的实际标识类型。现有守卫的身份兼容层保留 64 位以内整数的符号，字符串保持原值，UUID、ULID 使用文本形式。现有会话格式不增加复合标识。重复标记、缺字段和凭据类型错误由派生或编译器报告。通用类型化用户提供器和邮箱验证派生继续单独验收。

默认 12 项、Sanctum 组合 8 项通过。既有 PostgreSQL SPA 专项沿用忽略标记。验证惯例字段、重命名字段、可空凭据、凭据写回、泛型 UUID／ULID 及真实内核中的 `Authenticated<U>` 和 `Auth<U>`。编译负例覆盖缺字段、重复字段标记、无效角色、错误凭据类型和复合标识。三语文档的 `Member` 各通过实际请求守卫。访客 401，已认证 200，标识保留前导零。真实 Artisan 路由清单、GET／HEAD `/up` 200、SIGINT 退出 0。宏严格 Clippy、框架目标 Clippy（沿用既有基线例外）、范围格式、三语文档锚点与 12 项浏览器通过。隔离夹具和站点产物已回收，日志保留于 `target/tmp/lr02-native-auth-derive/`。

## 类型化用户提供器服务

对照固定版 `crates/http/src/auth/mod.rs` 的 `UserProvider`、`Provider<U>` 和类型化会话配置。应用可将自定义异步容器服务传给 `auth.session::<Members>()`。既有 `model::Users<M>` 与 `contracts::auth::UserProvider` 入口保持。只有守卫实际读取用户时才解析服务。原生服务可通过分别实现 `find` 和 `find_for_login` 决定现有会话和新登录的资格，通过 `update_password` 和 `update_remember_token` 写入凭据。兼容层只接受约定的登录字段，对返回身份重新做精确核对，并复用已有哈希、记住登录和会话撤销机制。

当前提供器的 `User` 实现原生和既有身份契约，`Authenticatable` 派生会生成两者。直接实现 `SessionUsers` 的适配器需补充隐藏的注册方法，以明确使用模型工厂或自定义容器服务。邮箱验证回调已定义，自动接入邮箱验证守卫等派生继续跟踪。

实际 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过 1 个类型化服务消费者，覆盖延迟容器解析、具名登录字段、保留前导零的标识、读取会话、旧哈希升级、记住登录、密码修改及旧快照拒绝。禁用账户后，实际回访返回 401。默认骨架与 Eloquent 认证 6 项、Sanctum 组合 16 项通过，既有 PostgreSQL SPA 定向测试沿用忽略标记。

三语配置在隔离应用分别通过真实 Artisan `config:cache`、`route:list --json` 和 `config:clear`。实际 HTTP 核对配置缓存下登录、记住登录恢复、错误密码 422、修改成功后当前设备可用、旧记住登录凭据 401 和新密码重新登录。GET／HEAD `/up` 200，SIGINT 退出 0。范围格式、目标 Clippy（沿用既有例外）、三语锚点与 12 项浏览器通过。首轮实际应用夹具把签名里的用户和表单类型留为私有，修正夹具可见性后重跑。测试 SQLite 文件、配置缓存、临时容器和站点产物已清理。证据保留于 `target/tmp/lr02-native-user-provider/`。

## 邮箱验证派生与路由保护

对照固定版 `macros/http/src/authenticatable.rs`、`crates/http/src/auth/verification.rs`、`auth/middleware.rs` 及邮箱验证文档。原生 `MustVerifyEmail` 派生登记具体用户类型。支持邮箱和状态字段的惯例名及显式标记。验证状态可用布尔值、可选时间戳、当地日期时间和带时区日期时间。内存状态回调使用当前应用时钟和时区。新 `RequireVerifiedEmail` 与原有 `verified` 都识别派生出的状态。新入口为未标记提示页的未验证请求返回 403；原有具名提示页和旧身份能力继续兼容。此批覆盖派生和路由保护；原生 `EmailVerification<U>` 的签名验证、通知与提供器条件写入仍在后续批次。

默认组合 9 项和 Sanctum 组合 8 项通过，既有 PostgreSQL SPA 专项保持忽略。四个编译负例验证缺字段、状态类型错误、泛型派生和封闭 Trait。三语示例由实际 Artisan 路由清单确认装配，并通过真实 HTTP 验证 401、302 到标记页、JSON 403 和已验证 200。GET／HEAD `/up` 200，SIGINT 退出 0。范围格式、宏严格 Clippy、框架目标 Clippy（沿用既有基线例外）、三语构建、锚点与 12 项浏览器检查均通过。隔离应用已还原。日志保留于 `target/tmp/lr02-derived-email-verification/`。

## 类型化签名链接和邮件验证

固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `src/auth/verification.rs` 定义 `EmailVerification<U>`、`InvalidVerificationLink` 和 `VerificationEmail`。本批接通处理器参数的 `url`、`send_link` 和 `verify`。URL 使用既有绝对签名和标记处理器，类型化有效期固定 60 分钟。邮件使用现有本地化邮件组件，通过应用的默认队列投递，保留应用给出的收件人名称。旧通知 URL、队列和回调保持原样。

验证先使用当前类型化会话身份，再查签名及有效期，并比对用户标识和确切邮箱。可用异常渲染器单独处理身份不匹配的 403。提供器按当前邮箱和原状态条件写入，框架重新读取并核对身份、邮箱和新状态，然后刷新请求内身份。已验证用户的有效链接重访保持幂等。类型化入口不派发旧工作流的 `Verified`。当前可使用类型化自定义提供器。原生模型提供器的自动写入、邮件独立视图和服务器启动前的验证页面组合检查继续登记。

默认组合 5 项、Sanctum 组合 11 项通过，既有 PostgreSQL SPA 专项保持忽略。MySQL 8.4.13 和 PostgreSQL 18.7 分别通过自定义提供器消费者。覆盖篡改和过期、访客、精确邮箱比较、已验证后跳过发送、条件写入和请求内用户刷新，并复验旧链接。真实 Artisan 路由清单与三语文档处理器各在 SQLite 实际二进制通过；从数组邮件传输提取链接，交叉账户、改址和篡改请求返回 403，访客返回 401，重复回访仅验证一个账户并捕获一封邮件。GET／HEAD `/up` 200，SIGINT 退出 0。首轮验收夹具的可见性、重复页面标记和响应构造已修正后重新验证。范围格式、目标 Clippy（沿用既有基线例外）、三语文档构建、锚点及 12 项浏览器检查通过。隔离应用已还原，临时数据库、容器与站点产物已清理。证据保留于 `target/tmp/lr02-native-email-verification/`。

## HTTP 启动的邮箱验证页面检查

对照固定版 `crates/http/src/auth/pages.rs::check_verification`、`src/foundation/console.rs::serve_with_output` 与 `src/testing/request.rs`。类型化会话用户派生 `MustVerifyEmail` 后，HTTP 需要含 `{id}` 和 `{hash}` 的 `verify_email` 处理器。显式类型化提供器的用户未派生时，报告两个验证页面各自的配置问题。现有默认守卫、旧模型能力与既有页面检查仍按原约定工作。HTTP 内核、默认 HTTP Runner 和测试请求读取同一检查。没有启用 HTTP 的 Runner 组合与独立 Artisan 仍可运行。维护模板可按既有约定早期响应 503，配置不合法时不会交接常规请求。

隔离实际应用中，两种错误配置的默认 HTTP 启动都退出 1，端口保持可绑定。禁用 HTTP 后均正常退出 0。`./artisan list`、独立二进制的 `artisan route:list --json` 及缺页配置下的实际 SQLite `migrate --force` 通过；`artisan serve --no-reload` 拒绝错误配置并退出 1。正确配置下实际 GET／HEAD `/up` 及验证路由 200，SIGINT 退出 0。

默认组合 10 项、Sanctum 组合 12 项通过，原 PostgreSQL SPA 专项保持忽略。补入维护回归使用的英语夹具后，真实 TCP 的预渲染交接和启动失败保留维护响应均通过。当前源目标 Clippy（沿用基线例外）、格式、三语文档锚点与 12 项浏览器检查通过。隔离应用、迁移数据库和构建站点已回收。证据保留于 `target/tmp/lr02-auth-verification-pages/`。

## 类型化邮箱验证邮件的独立视图

对照固定版 `docs/verification.md#customizing-the-verification-email` 和 `resources/views/auth/verify-email.html`。类型化 `VerificationEmail` 经既有 Markdown 邮件组件渲染框架内置的 `auth::verify-email`，先查应用的 `resources/views/vendor/auth/verify-email.blade.html`。邮件视图可覆盖 HTML 和纯文本，接收 `url` 和与签名共用的 `minutes`。采用现有 Blade 邮件语法和命名空间规则；旧验证通知继续使用既有通用模板和回调。18 个词典的新增有效期文案均校验 `:minutes` 占位符。

定向默认及 Sanctum 组合各 4 项通过。原生邮件覆盖默认视图、繁体中文正文、同进程两应用覆盖隔离、HTML 签名链接转义和纯文本 URL。实际 Artisan 路由清单以及三语处理器实际二进制通过：英语和简体中文检查默认到期文案，繁体中文环境装入教程中的 Blade 覆盖。实际收到的链接继续核对访客 401、篡改、交叉账户与更换地址 403、有效和重访 204，且只验证一个账户、投递一封邮件。GET／HEAD `/up` 200，SIGINT 退出 0。

目标 Clippy（沿用基线例外）、格式、三语文档构建、锚点及 12 项浏览器检查通过。隔离源码内的模板覆盖及应用补丁已还原，临时数据库和站点产物已移除。证据保留于 `target/tmp/lr02-native-verification-view/`。

## 路由的类型化请求守卫

对照固定版 `crates/http/src/auth/{mod,middleware,guard}.rs` 和认证文档。新增实现于容器服务的 `auth::guard::RequestGuard`，通过 `Authenticate::via::<G>()` 挂到路由。身份按请求和具体用户类型保存。首个成功解析供相同类型的后续中间件与 `Authenticated<U>`、`Auth<U>`、未指定守卫名的 `Request::user_as` 共用；不同类型可并存。显式命名的守卫及旧 `AuthManager::via_request` 继续使用原入口。类型化 Trait 放在 `guard` 子模块，保留既有根路径同名的运行时守卫类型。当前流式请求正文不实现 `Sync`，异步 Trait 使用 `&mut Request` 传入原请求。

仅有路由身份时，会话操作要求有同型的 Web 会话守卫和会话。更改密码或验证邮箱时，已解析的路由身份必须与实际会话标识一致，防止一个账户的请求操作另一个账户的会话。受影响的旧邮箱通知和路由保护有回归覆盖。

默认组合 6 项、Sanctum 组合 20 项通过，保留原 PostgreSQL SPA 专项忽略；有条件的既有 MySQL 会话用例不计作实际 MySQL 证据。显式 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的同型跨账户密码写入全部返回 403 且原哈希不变。实际三语教程由 Artisan 确认路由，通过实际 GET、HEAD、未认证 401 及服务错误传播。每个二进制复验 48 并发请求，两种账号与访客不串用，GET／HEAD `/up` 200，SIGINT 退出 0。初轮发现共享借用续过异步边界不满足 Send，经可变借用复验；另修正了隔离夹具的路由响应类型和 Python 模块名冲突。目标 Clippy（沿用既有例外）、范围格式、三语站点、锚点及 12 项浏览器检查通过。隔离应用及临时容器和站点产物已清理，证据位于 `target/tmp/lr02-native-request-guard/`。
### 请求守卫与测试身份复验

基于 `23d54b7c9`，WSL2 使用 Rust 1.99.0 和锁定依赖，经 `tests/build_guard.py` 运行 `native_request_guard` 与 `testing_request_identity`。前者 3 项通过，覆盖独立 Axum、守卫跨异步等待、请求内缓存、注入替换、脱敏和请求隔离。原生用户路由显式挂载请求守卫，注入仅在当次请求生效，后续访客返回 401。

`testing_request_identity` 的 4 项分别在默认数组会话、隔离 Docker MySQL 8.4.13 和 PostgreSQL 18.7 通过。每个并行用例使用独立会话表，消除共享建表竞争。覆盖类型化与动态身份、重定向和克隆请求，以及测试身份没有写入持久登录字段。原生用户提供器的三库验证见[最低工具链账本](../rel-v01-msrv.md)。日志位于 `target/tmp/rel-v01-linux-tools/request-identity.log`。

基于 `a5bb402b1`，同一环境通过 `validation_database_exclusion` 的 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 各 1 项，覆盖实际路由模型绑定、当前守卫的自定义主键和校验排除。授权 HTTP 消费者在三库各通过 1 项，另通过 2 项授权决策与事件。MySQL 和 PostgreSQL 专项为对应 URL 设置必需标志，以确认测试连接了隔离数据库。应用骨架的 `typed_auth_configuration` 7 项通过。框架的 `derived_authenticatable` 2 项、`broadcasting` 14 项、`test_response_auth` 7 项通过，覆盖 HTTP、Artisan 广播及会话身份。日志位于 `target/tmp/rel-v01-linux-tools/` 下的 `validation-exclusion.log` 和 `authorization-three-db.log`。

## 类型化策略属性与授权前置钩子

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的授权教程及 `macros/http/src/policy.rs`。通过 `openrust::auth::policy` 检查类型自身 impl 中的能力签名、统一用户类型和异步 Send。一次声明同步 `before`，可接收能力名称。已认证用户得到 `Some(bool)` 时短路，`None` 执行动作。访客跳过钩子，由参数是否允许 `Option<&User>` 决定分派。沿用 `Ability`、`Decision`、`Access` 与实际请求认证。宏为既有决定类型转换提前返回，不要求旧 Decision 实现新增方法，也不自动注册命名 Gate。 [固定策略宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/http/src/policy.rs)
- 基线消费者缺少属性而编译失败。最终六项编译负例实际拒绝异型用户、接收者、按值用户、过多参数、异步 before 与非 Send 能力。真实 TCP 覆盖认证提前允许、异步提前拒绝、访客分派、None 回退，以及动作原有 404 拒绝。macOS ARM64、Rust 1.95.0 默认组合 8 项通过，含 SQLite 实际授权和命名 Gate 查找。inertia,sanctum 组合 7 项通过。MySQL 和 PostgreSQL 的旧 Gate 用例本批未运行。
- 实际 Artisan 运行由英文、简体及繁体授权教程提取的消费者 3 项通过。格式、全工作区严格 Clippy、三语站点、3 个锚点和 12 项浏览器检查通过。可选组合首次触及磁盘停线，守卫持锁清理释放 21,771,366,400 字节，冷恢复后完整通过。编译负例脚本首次断言的诊断措辞过窄，补入按值用户用例并分别核对接收者与用户类型拒绝。临时源码和文档构建产物已清理。证据保留于 `target/tmp/lr02-policy-attribute/`。

## Windows 认证页面与测试请求身份复验

后续在相同 Windows x64、Rust 1.99.0、锁文件及 `inertia,sanctum` 组合下，按 `d2a67976f` 更新相关快照文件并核对 Git blob，经守卫运行 `native_file_response`、`native_request_guard`、`native_user_provider`、`session_authentication` 和 `testing_request_builder`。实际执行的 21 项通过，覆盖文件名编码与显式响应头、守卫默认及显式优先级、类型化提供器生命周期、SQLite 会话、失效会话清理和跨协议回跳。另有 1 项 MySQL 测试因缺少连接变量提前返回，本轮不计入 MySQL 实测。日志为 `target/tmp/rel-win-http-0078fbab0/consumer-d2a67976f.log`。

原生 Windows x64 使用 Rust 1.99.0，基于 `0078fbab0` 隔离快照更新与 `4cbe8fb7d` 有关的两份框架生产源码及两份测试文件，核对 Git blob 与原锁文件。`Cargo.lock` 的 SHA-256 为 `d47dc4340acc95a9c40a3bf6ffe745338e7397045d32a93401a3f6b294fe4c8d`。

经 `tests/build_guard.py` 运行 `cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test auth_page_discovery --test testing_request_identity`。首次构建触及 32 GB 停线，守卫清理释放 64,143,396,864 字节。复跑将 `CARGO_PROFILE_DEV_DEBUG` 和 `CARGO_PROFILE_TEST_DEBUG` 设为 `0`，两组各通过 5 项。覆盖启动时报告路由冲突和被转义的参数占位符、生成重置和验证链接、请求身份隔离，以及 `Auth::of` 首次解析失败后重试且仅在当前请求复用成功结果。复跑日志为 `target/tmp/rel-win-http-0078fbab0/auth-4cbe-nodebug.log`。本批使用默认数组会话，后续主线变更及最终候选按对应矩阵复验。
