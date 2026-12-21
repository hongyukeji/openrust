# 管理后台与管理 API

`vendor/openrust-admin` 同时提供管理后台、Rust 资源开发框架、迁移与管理 API。完整模式提供 `/admin`，界面资源随程序嵌入。使用独立前端时，纯 API 模式提供相同的数据和授权接口。当前版本使用应用的 `users` 表、整数主键和 Web 会话。

业务模块的创建、组合安装与停用见[模块化开发](modules.md)。

## 启用与授权 {#installation}

在应用根目录执行以下命令。仅需 API 时，将第一行替换为 `./artisan install:admin --api-only`。Windows 使用 `artisan.bat`。请将 `42` 换成已有用户编号。

```sh
./artisan install:admin
cargo build --locked
./artisan migrate
./artisan admin:user 42
```

两种模式都编译框架驱动和官方扩展，包含设置、审计、站内消息、Excel 和资源生成器。缓存、队列和存储沿用应用配置。使用外部服务时再配置连接和凭据，宿主登录路由仍由宿主发布。

后台预设默认关闭 Telescope 请求采集，避免向业务队列写入诊断任务。需要采集时设置 `TELESCOPE_ENABLED=true`，刷新配置缓存并重启常驻进程。应用显式配置优先。

Cargo 包名为 `openrust-admin`，Rust 中使用 `openrust_admin`。

重启应用后，用该用户的邮箱和密码登录。迁移会创建 `admin_roles`、`admin_role_users`、`admin_role_permissions`、`admin_menus` 和 `admin_media`。`admin:user` 将用户加入内置管理员角色，并把当前登记的能力授予这个共享角色。新增资源后再次执行命令，会影响所有内置管理员。应用定义的 Gate 仍会生效。

新应用还没有用户时，将最后一行换成 `./artisan admin:user --create`。按提示输入姓名、邮箱和密码，再确认创建。密码默认至少 6 个字符，最多 72 字节。创建用户和授予管理角色在同一事务中完成。已注册的邮箱请使用原用户编号授权。

在终端运行 `./artisan admin:user` 可按提示输入已有用户编号并确认授权。自动化部署时使用 `./artisan admin:user 42 --no-interaction`，省略编号会失败。

### 停用与原位重装 {#disable-reinstall}

用 `./artisan install:list` 对比清单和当前二进制。完整后台用 `./artisan uninstall:admin --dry-run` 预览，单独安装的纯 API 用 `./artisan uninstall:admin --api-only --dry-run`。博客、论坛和完整后台都依赖 `admin-api`。要完全停用 API，先逐个停用依赖它的功能。仅停用 `admin` 时，如果还有依赖方，管理 API 继续可用。

排空任务，停止所有应用副本、生产者、调度器和 Worker 后才能确认 `--offline`。使用其他队列连接时按[扩展管理说明](../digging-deeper/packages.md)补齐。完整后台执行 `./artisan uninstall:admin --offline --no-interaction`，纯 API 另加 `--api-only`。执行 `cargo build --locked`，核对 `install:list` 后重启服务。角色分配、迁移账本、数据和已发布文件均保留。部署时另行移除不再需要的公开文件。

恢复时用原安装命令重新启用，重编并执行待运行的迁移。已有管理员保留原角色，新增能力按需核对授权。

### 管理员忘记密码怎么办？ {#password-recovery}

有应用终端权限的维护人员可运行 `./artisan admin:reset-password 42`，将 42 换成未停用的内置管理员用户编号。两次输入新密码后确认，默认取消。输入不回显，遵循后台密码策略、最多 72 字节且必须与原密码不同。命令拒绝从参数、管道或非交互模式接收密码。

成功后请重新登录。原有本地会话下次请求时失效，记住登录令牌和此邮箱在默认表中的待用找回链接一并撤销。若链接已被领取、账户或密码在确认前变更，先核对状态再重试。启用活动日志时，检查 `admin.console.password.reset`。审计写入失败会另行提示，已提交的密码仍然生效。

使用宿主认证（例如 Fortify）、自定义密码重置服务或外部身份源的站点请走对应的恢复流程。此命令不处理外部令牌。

### 发布定制文件 {#publish-overrides}

安装后可直接使用内置界面。需要定制时才发布对应文件。执行 `./artisan vendor:publish --tag=admin-config` 生成 `config/admin.rs`。在 `config/mod.rs` 声明 `mod admin;`，返回配置映射前加入 `values.insert("admin".into(), admin::load(env)?);`。已有 `admin` 配置时手动合并，避免覆盖定制。重新构建并刷新配置缓存。

系统品牌设置会覆盖应用默认值，个人主色优先于系统主色。清除个人偏好后恢复系统主色。要单独修改博客文章的英文标题标签，在 `lang/vendor/blog/en/admin.json` 中写入 `{"articles":{"fields":{"title":"Editorial headline"}}}`。其他字段仍使用模块翻译，其他语言不受影响。

`./artisan vendor:publish --tag=admin-lang` 将服务端分类译文发布到应用语言目录下的 `vendor/admin`。语言目录需位于应用内。浏览器界面用语随前端制品交付。

界面模式下，`admin-views` 标签发布 `resources/views/vendor/admin/app.blade.html`。定制 Blade 外壳时保留变量转义、挂载节点、数据属性和脚本。`admin-assets` 将编译好的界面发布到公共目录下的 `vendor/admin`，这里的同名文件优先于内置资源。重复发布保留已有文件，升级后请对比定制并整组更新资源。纯 API 模式不发布外壳和前端资源。从界面模式切换时，先核对定制，再从部署目录移除不再需要的公开文件。

## 界面语言 {#language}

内置管理页面跟随框架选定的请求语言，包括角色、任职、设置、附件、消息和操作日志，支持 18 种内置语言。使用默认语言协商配置时，打开 `/admin?locale=ar` 可以预览从右到左的布局。后台内部导航会保留显式选择的语言。应用定义的资源、字段、动作和自定义菜单名称按原文显示。应用数据和服务器返回的消息可能使用其他语言。

为资源声明 `Resource::TRANSLATIONS`，例如 `blog::admin.articles`。在模块 Provider 中通过 `load_bundled_translations_from` 注册语言文件。以 `articles` 为前缀，`label` 表示菜单名，`fields.title` 表示标题字段名，`options.kind.question` 表示一个选项。菜单和 HTTP Schema 按请求语言显示，已定制的菜单名称和保存的字典优先，缺少译文时保留声明的文案。通过后台网址显式选择语言后，内置客户端读取菜单、Schema 等管理 API 时沿用该语言。CMS、博客和论坛内置英文、简中和繁中。切换语言不改变字段键和提交值。

## 用户名、手机号或邮箱登录 {#login-fields}

直接打开含筛选条件的后台链接，登录后会回到有权访问的页面。会话失效时，后台提示重新登录，不会自动重发未保存的请求。权限变化后，重新加载菜单会移除已无权访问的标签。账号失去后台准入后，刷新页面会返回 HTTP 403，仍可返回网站首页或退出后换账号登录。

默认用户表只有邮箱可用于登录。若宿主已有唯一的 `users.username` 和 `users.phone` 文本列，在 `config/mod.rs` 的 `admin` 配置中加入 `"login_fields": ["email", "username", "phone"]`，重新编译并更新配置缓存。只加入已存在、由宿主维护的登录字段。手机号按保存格式匹配，仍需密码。可修改的显示名 `name` 不用于登录。

如果还要允许内置管理员维护登录标识，在同一配置中显式加入 `"member_fields": ["username", "phone"]`。仅 `login_fields` 同时启用的用户名和手机号可维护。使用宿主验证手机号或找回密码时，请由宿主维护该字段。`GET /roles/members` 的 `data.member_fields` 列出可写标识。新增或修改成员时随 `name` 提交，省略保留原值。用户名为 1～64 个字符，以字母（含汉字）或下划线开头，后续还可用数字、点和连字符；手机号为 7～15 位数字，可带前导 `+`。与其他账号的登录标识冲突返回 409。

建号始终要填写宿主邮箱，同时须满足当前登录策略。查看 `GET /roles/members` 的 `data.initial_identifiers`。值为 `null` 时邮箱即可用于登录，非空数组如 `["username","phone"]` 表示还须至少填写其中一项。空数组意味着应先在宿主系统建号，再分配角色。提交时以最新策略为准，旧表单收到 422 时请刷新列表核对所需标识。

直接登录时，`GET /session` 的 `data.login_fields` 列出可用标识。向 `POST /login` 提交 `{"login":"admin","password":"…"}`，只有启用邮箱登录时才可沿用 `email` 和 `password`。若同一输入匹配多个用户，登录返回 401。同一账号的三种登录方式共享密码失败限流。

**内置登录图形验证**

在注册与安全中启用 `login_captcha`，默认为关闭。启用后，密码登录和发送短信或邮件验证码前都要先完成五位数字验证。可以换图或听语音。提交已收到的短信或邮件验证码时无需重复答题。宿主接管登录时由宿主决定验证流程。图形验证是辅助措施，请保留登录限流和适用的双因素认证。

独立客户端先读 `GET /session`。当 `data.login_captcha` 为真，使用同一会话和 CSRF 令牌向 `POST /login/captcha` 发送 `{}`。显示 `data.image`（PNG）并提供 `data.audio`（WAV）播放入口。在 `POST /login` 的密码请求或 `POST /login/code` 的发码请求中，`captcha_id` 传 `data.id`，`captcha` 传五位字符串，保留开头的零。有效期 120 秒，换图使原题失效。每题只能提交一次，答错或过期返回 422，登录失败后重新取图。多副本请共享会话和支持原子新增的缓存。

`admin` 自带 [captcha-rs](https://github.com/samirdjelal/captcha-rs) 渲染器。纯 API 可用 `cargo build --locked --features admin-api,openrust-admin/captcha` 启用，或向容器绑定 `dyn openrust_admin::security::LoginCaptcha`。自定义 `generate()` 在线程池运行，返回 `Result<CaptchaPrompt, HttpError>`。同模块的 `CaptchaPrompt` 包含仅服务端使用的 `answer`、PNG 与 WAV 的 Base64 数据 URI。禁止把答案写入日志或媒体元数据。

## 使用 Fortify 登录 {#fortify}

后台预设通过 `admin-api` 编译 Fortify。新项目尚未注册宿主认证时，后台仍使用内置登录。要接管登录，请按 [Fortify 安装指南](fortify.md) 执行 `./artisan fortify:install`，检查宿主的邮件验证和视图设置，重编译、执行迁移并重启应用。宿主接管后，`POST /api/admin/v1/login` 返回 404。请先确认宿主账号可以登录且已获后台授权。

如需关闭通行密钥，在 `config/fortify.rs` 的 `features` 中移除 `passkeys`，重新构建并刷新配置缓存、重启进程。密码和双因素登录仍由宿主管理。保留原凭据、应用密钥、用户标识密钥与 RP ID，重新启用时沿用原配置。后台仍依赖 Fortify 时，`uninstall:fortify` 会报告依赖链。

宿主同时注册 `login.store` 和 `password.request` 时，访客在密码登录框下可点击**忘记密码？**，进入宿主的密码找回页面。入口遵循宿主路由前缀。关闭宿主视图、未注册找回页面或正在进行双因素挑战时，后台隐藏该链接。独立客户端从 `GET /session` 的 `data.host_methods.forgot_password` 读取可用路径，切勿自行拼接地址。

启用 Fortify 后，后台使用宿主的登录流程。已开启双因素认证的用户输入密码后，再输入动态验证码，或选择“恢复码”。每枚恢复码只能成功使用一次。

独立前端先读取 `GET /session`。当 `login` 有值时，向该同源地址提交邮箱和密码。若响应中 `data.two_factor` 为 `true`，重新读取会话，向 `challenge` 地址提交 `code` 或 `recovery_code`。每次提交都使用最新的 `csrf_token` 设置 `X-CSRF-TOKEN`。验证成功返回 204，再读取会话，确认 `allowed` 为 `true` 后进入后台。

启用 [Fortify 通行密钥](fortify.md#passkeys)，执行迁移，配置后台的精确 Origin 与 RP ID。在 HTTPS 或 localhost 下，从头像菜单进入“修改密码”，填写通行密钥名称、确认当前密码并按设备提示操作。退出后选择“使用通行密钥登录”。注册入口依赖宿主的密码修改与确认路由。凭据由宿主保存，后台在登录后重新核对 `allowed`。

独立客户端读取 `GET /session`：宿主路由齐全时，访客使用 `host_methods.passkey`，获准用户使用 `host_methods.register`。将 `options` 和 `submit` 传给官方 Passkeys 客户端，注册前先向 `confirm` 提交当前密码。宿主认证请求携带 `X-OpenRust-Admin: 1` 以记录后台操作审计。第三方登录使用 `host_methods.providers` 中的链接，须配置 `user.socialite.providers` 并注册宿主命名路由 `user.providers.redirect`。回调、二次挑战与最终跳转由宿主管理。

入口仅当获准成员的 `GET /session` 提供 `host_methods.two_factor` 时可见，使用已开启 `confirmPassword` 的 [Fortify](fortify.md) 网页路由。在个人资料的“双因素认证”区验证当前密码，用验证器添加密钥并输入动态验证码。中断后可重新验证密码继续设置。请离线保存八个一次性恢复码。关闭面板、离开页面或等待两分钟后，页面会清除展示的内容。重新生成会立即作废全部旧码，也可在此停用双因素认证。

请完整使用返回的第三方登录链接，保留 `from_admin=1`。它仅用于关联发起登录的会话。启用 Activitylog 后，回调成功且具备后台准入时记录 `admin.api.login`，操作为 `socialite`，状态为实际跳转状态码。第三方身份本身不授予后台权限。专用后台可将 `fortify.redirects.login` 设为 `/admin`，这会影响宿主所有登录的跳转目标。

登录跳转后，如果站点从 `user.socialite.providers` 移除了该提供方，停用期间到达的匹配回调会被拒绝并消耗这次授权流程。恢复提供方后，请从登录页重新发起授权。原账号和绑定保留，后台仍会检查当前权限。

## 接入宿主 OIDC 登录 {#oidc}

先按 [OIDC](oidc.md) 配置提供方并实现宿主的固定登录与回调路由。以 `work` 为例，将两个 GET 路由分别命名为 `oidc.work.redirect` 和 `oidc.work.callback`，在 `config/admin.rs` 中设置 `"oidc_providers": ["work"]`。回调路径应与提供方登记的 `redirect` 路径一致。宿主负责校验回调，只凭已验证的签发者与主体查找已有绑定。登录成功后仍须具备 `admin.access` 且没有被停权。

设置为 `null` 以外的值（包括空数组）表示由宿主接管。即使没有可用的提供方，也不会重新开放内置密码、验证码登录或密码修改。设置为 `null` 表示取消 OIDC 接管，已有 Fortify 或 `login.store` 仍然生效。若只使用 OIDC，登录页只提供可用的第三方入口。与宿主密码登录并用时，保留宿主的 `login.store`。登录链接沿用 `from_admin=1`，启用 Activitylog 后可用 `oidc` 筛选成功的后台登录。

后台列表只控制入口展示。停用身份提供方时，还要在宿主关闭对应的登录和回调路由。更新配置缓存并重启常驻服务。

## 角色与菜单 {#roles}

在“用户管理”中按姓名或用户编号查找账号，点击“编辑”逐项添加或移除角色。入口沿用角色菜单的分组，直达地址是 `/admin/roles?tab=members`。列表显示除自己外的宿主用户，包括还没有后台角色的用户。只显示你有权分配的角色，空白不代表对方没有其他权限。

有组织数据时，宽屏左侧显示组织树。搜索部门会保留上级路径，点选节点筛选成员，点“全部”清除任职条件。窄屏从筛选区选择任职。切换宽窄屏或刷新页面会保留选择，成员可见范围和分页由服务端控制。

手机上点筛选按钮可展开或收起状态、角色、分组和可用的任职与日期条件。收起后保留条件，按钮会显示生效的条件数。点击重置清除条件。独立编辑页的保存与返回列表按钮在滚动时保留在页面底部。

“用户分组”与用户管理共用 `admin.users.manage`。运行 `./artisan migrate` 后，向 `POST /roles/groups` 提交 `{"name":"编辑部","code":"editors","enabled":true}`，可附加 `description`。标识仅接受 1～64 位英文字母、数字、下划线或短横线，统一存为小写。用 `GET /roles/groups` 查看人数，向 `/roles/groups/{record}` 发送 `PUT` 更新或 `DELETE` 删除空组。查询组内成员和候选人用 `GET /roles/groups/{record}/members` 与 `GET /roles/groups/{record}/candidates`，支持 `search`、`page` 和 `per_page`。向成员地址发送 `PUT` 加入或 `DELETE` 移出，正文 `{"ids":[1,2]}`，每批最多 100 个不重复的用户编号，整批成功或回滚。停用后只可移出。分组不授予角色或后台准入。

用 `GET /roles/groups?member_id=2` 查询该成员所在的分组，人数仍为各组总人数。向 `POST /roles/groups/{record}/transfer/{destination}` 提交 `{"ids":[1,2]}` 可以整批迁移成员。来源组可停用，目标必须是另一个启用组。成员已移出、已在目标组或目标已停用时返回 409，整批回滚。审计记录来源 `record`、目标 `destination` 和迁移成功的 `ids`。

`GET /roles/groups?search=edit&enabled=1&member_id=2&page=1&per_page=20` 可按名称或标识、启停和成员组合筛选。`enabled` 取 `1` 或 `0`，搜索中的 `%` 和 `_` 按字面匹配。提供 `page` 或 `per_page` 时按编号倒序分页并返回 `meta`，每页默认 20、最多 100；两者均省略时返回全部匹配项。

编辑分组时，`PUT /roles/groups/{record}` 可附带 `original` 对象，包含打开表单时的 `name`、`code`、`description` 和 `enabled`。后台表单自动提交这四项。如果已有其他人修改，返回 409，保留草稿。核对最新内容后重新打开表单。

独立客户端编辑分组或角色数据范围时，请保留原始快照。两个管理员基于同一快照同时提交不同修改时，先保存的修改生效，另一方收到 409。重新读取最新配置并核对差异后再提交。使用 `custom:group` 时，移出分组后再次访问旧链接会重新核验范围；无其他适用授权时，列表不返回该记录，详情、更新和删除均返回 404。

在“用户管理”按分组、姓名或编号、角色和状态组合筛选，点击“编辑”即可加入或移出分组。停用分组仍可筛选和移出，不可加入。分组不会授予后台角色，但可能改变共享分组策略允许访问的记录。

`GET /roles/members?group_id=3` 和 `POST /roles/members/lookup?group_id=3` 均支持按分组筛选。传 `0` 只返回未加入任何分组的用户，省略则返回全部可见用户。响应的 `data.groups` 提供分组编号、名称、标识和启用状态，`data.items[].group_ids` 列出该用户的全部分组。

生成客户端从 `GET /roles/members` 的 `data.items` 取成员，从 `meta` 取分页信息。登录标识是可选字段。未分配角色的前台账号可能只显示姓名，不返回邮箱。`POST /roles/members/lookup` 精确查询只返回操作者可维护的账号。授予或撤销角色后，重新读取目录和已选成员。建号时从 `initial_roles` 选择初始角色，发送额外登录标识前先检查 `member_fields`。

生成的客户端包含分组管理和成员转移接口。从 `data` 读取分组数组，先检查 `meta` 是否存在再使用分页。编辑时，请从提交内容和 `original` 快照中排除只读的 `id` 和 `members`。

同时具有 `admin.organization.manage` 时，可在用户管理选择组织、部门（含同组织下级）或岗位，并展开编辑抽屉中的任职面板分配和移除岗位。任职变更复用 `PUT` 或 `DELETE /organization/members/{user}/{department}/{position}`，会影响按部门授权的资源。

例如 `GET /roles/members?assignment=departments:5&group_id=3` 按部门和分组交叉筛选。`assignment` 也可为 `companies:1` 或 `positions:7`。每个账号只计一次，`data.items[].assignments` 列出其全部任职，按 `data.organization` 解析名称。没有组织管理权限时目录返回 `organization: null`，省略任职字段，尝试按任职筛选返回 403。

资源可声明 `const OWNER_COLUMN: Option<&'static str> = Some("author_id");`。该列必须是只读的宿主用户编号，新增和导入时由服务器写入当前用户。先运行 `./artisan migrate`。具有 `admin.roles.manage` 的内置管理员可在“数据权限”按普通角色、资源、读写分别配置。`GET /roles/scopes` 返回已登记资源、角色、部门及规则；向 `PUT /roles/{role}/scopes` 提交 `{"resource":"blog-articles","operation":"read","mode":"selected","departments":[3]}`。`operation` 为 `read` 或 `write`；`mode` 可选 `all`、`department_tree`、`selected`（指定部门）、`own`（本人）、`department`（同部门，无任职为空）或 `inherit`（删除本条限制），非指定模式传空数组。多角色取匹配策略的并集，无匹配时沿用业务规则。策略始终与 `Resource::scope` 取交集。`GET /roles/scopes/preview/{user}?resource=blog-articles&operation=read` 仅预览角色策略允许的所有者，不授予业务访问权限。

在数据权限中点击“选择核验用户”，按姓名或编号搜索，也可直接输入用户 ID。`GET /roles/scopes/users?search=2&page=1` 需要 `admin.roles.manage` 和内置管理员身份。结果只含编号和姓名，包括本人及无后台准入的账号。选择用户仅指定核验对象，不切换身份；更换对象后需重新预览。

在“预览已保存范围”中选择所有者任职组织，或按姓名、用户编号检索。`GET /roles/scopes/preview/1?resource=blog-articles&operation=read&organization_id=3&search=Reader` 只列出策略允许且在组织 3 下任一部门任职的匹配所有者。同一人多岗只计一次；不传 `organization_id` 时也可看到没有任职的所有者。筛选不改写策略，也不影响实际记录统计。

选择“直属部门（不含下级）”可进一步核对任职。`department_id=5` 仅匹配在部门 5 直接任职的所有者；与 `organization_id=3` 同时传入时，部门 5 必须属于组织 3。切换组织会清空部门选择。筛选不修改已保存策略，也不改变“核验记录数”的结果。

点击“所有者分组”选择已启用分组，或给预览请求加上 `group_id=7`。除范围管理权限外还需 `admin.users.manage`，可通过 `GET /roles/scopes` 的 `can_filter_groups` 判断。分组不存在或已停用时不匹配任何人。勾选“仅主职”（`primary=1`）时，[主职](#organization)必须同时符合选定的组织与直属部门，仅在该部门兼任的用户不会入选。两项筛选都只收窄已保存范围。

在带有 `OWNER_COLUMN` 的 `Resource` 实现中登记业务范围。例如，博客草稿和论坛主题使用以下声明：

```rust
const OWNER_SCOPES: &'static [openrust_admin::organization::OwnerScope] =
    &[openrust_admin::organization::SHARED_GROUP];
```

`GET /roles/scopes` 在 `custom` 下按资源返回策略标识和标签。`custom:group` 只匹配与当前用户共享至少一个启用分组的成员。无启用分组时该策略不匹配任何人。移出成员或停用分组后，下一次请求立即生效。分组不授予后台准入、角色或操作权限；博客和论坛仍限制为本人作品。

切换到自定义策略或替换它时必须提交 `original`，例如首次设置提交 `{"resource":"blog-articles","operation":"read","mode":"custom:group","departments":[],"original":{"mode":"inherit","departments":[]}}`。未登记的模式返回 422；策略下线后已保存的该分支不再匹配，管理员可依据原快照改选其他策略。

开发自有策略时，为 `OwnerScope` 提供唯一的 `mode`（`custom:` 加 1～9 个小写英文字母、数字或下划线）、`label` 和 `owners`。回调接收用户编号和 `read` 或 `write`，返回仅选择一列用户编号的查询构造器。框架构造查询时会遍历已登记策略，回调应只构建子查询，不执行读写。

在已保存范围的所有者列表上方点击“核验记录数”，或向 `POST /roles/scopes/effective/2` 提交 `{"resource":"blog-articles","operation":"read"}`。该操作要求内置管理员、`admin.roles.manage` 及资源 `view_any` 权限。它通过宿主用户提供器与 Gate 检查目标账号，结合停用状态、角色范围与资源自己的查询统计记录，不切换登录用户。审计记录操作者、目标用户和资源。

`access` 表示后台准入。`counts` 在 `read` 下返回 `view_any`、`view`，在 `write` 下返回 `update`、`delete`。`null` 表示目标无权限，0 表示已授权但无匹配记录；资源不支持或操作者未获授权的操作省略。统计不包含新建、动作和写入时的额外业务校验。

`department_tree`（本部门及下级）从用户当前的全部任职部门向下展开，限同一组织，调岗和分支移动后重新查询即生效。无任职时该策略不匹配任何人。`GET /roles/scopes` 的 `department_tree` 表示驱动是否支持（SQL Server 不支持）。`selected` 仅含明确勾选的部门。`all` 明确允许资源自身范围内的全部所有者，在多角色并集中覆盖其他角色限制；`inherit` 则只移除当前规则。两者都不会绕过资源授权。保存时建议附上 `"original":{"mode":"selected","departments":[3]}`（无规则时用 `inherit` 和空数组）；若模式或部门集合已改变则返回 409，刷新核对后再保存。

内置“网站设置”使用独立的 `website` 组，与自定义 `site` 组共存。升级后用 `./artisan admin:user 1` 为指定的内置管理员同步权限（将 `1` 换为实际用户编号）。`GET /settings/website` 需要 `admin.settings.website.view`，`PATCH` 另需 `admin.settings.website.update`。将上次响应的 `data.values` 完整对象放入 `original`，变更字段放入 `values`；过期返回 409。图标和 Logo 也接受本站公开图片路径，例如 `/images/icon.png`。刷新后台后，站名与图标用于 HTML 的 `application-name` 和 `icon`。宿主可通过 `openrust_settings::Settings<openrust_admin::Website>` 读取公开资料；时区、语言等信息由宿主按需使用，不改写进程配置。

运行 `./artisan migrate` 后，可在网站设置的 Logo、图标及后台外观的 Logo、登录背景中选择或上传图片。未设置后台 Logo 时使用网站 Logo。选择后先预览，保存后访客才可读取图片。上传需要 `admin.media.upload`；绑定需要 `admin.media.view` 和该设置组的查看、更新权限。没有 `admin.media.manage_all` 时仅可绑定本人附件。

客户端从 `GET /media?type=image&search=logo` 读取图片和 `references`。在 `GET /settings/{group}` 的 `public_images` 字段中选择目标，按原快照协议提交，例如 `values` 为 `{"logo":"media:42"}`。仅支持 PNG、JPEG 和 WebP。通过设置 API 维护引用，避免直接改写存储。公开地址为 API 前缀下的 `/branding/42`，原下载接口仍需登录。引用未解除时删除返回 409；清空、替换或恢复默认值解除最后一个公开引用后，公开地址返回 404。

网站设置与后台外观均支持恢复应用默认值。“撤销更改”仅丢弃表单草稿；“恢复默认值”确认后清除当前页面字段的持久化覆盖，刷新页面即可看到默认品牌和图标。读取 `GET /settings/{group}` 的 `data.resettable`，为真且具有该组查看与更新权限时，向 `POST /settings/{group}/reset` 仅提交 `original`（完整 `data.values`）。字段已锁定或快照过期返回 409。自定义 `SettingsPage` 默认关闭此功能，可声明 `const RESETTABLE: bool = true;`，仅 `FIELDS` 列出的字段会恢复。

“参数配置”按原组权限展示已登记字段，支持切换分组、按名称或键搜索及按覆盖状态筛选。要公开默认值，在 `SettingsPage` 中声明 `const PARAMETER_SCOPE: Option<&'static str> = Some("站点公开资料");`，说明参数影响范围。只对允许查看默认值的字段启用，不要登记凭据。`GET /settings/{group}` 返回 `scope`、`revision` 和 `parameters`，每个参数包含 `default`、`overridden`、`locked`。显式保存默认值仍算覆盖。

将响应的 `values` 作为完整 `original`，一并回传原 `revision`（包括 `null`）。修改时 `PATCH /settings/{group}` 另带 `values`，例如 `{"attempts":3}`。组同时开启 `RESETTABLE` 后，向 `POST /settings/ui_security/reset/attempts` 仅发送 `original` 和 `revision` 即可单独恢复该项。写入仍需查看及更新权限；锁定或版本过期返回 409，重新载入后再编辑。

在“注册与安全”管理后台内置登录的失败次数与限流窗口，以及新密码的最小长度。升级后按上文同步管理员权限。`GET /settings/ui_security` 需要 `admin.settings.ui_security.view`，修改和恢复还需 `admin.settings.ui_security.update`。PATCH 时提交完整 `original` 和 `values`，例如 `{"password_min":16,"attempts":3,"decay_seconds":120}`。长度允许 6～32 个字符（仍有 72 字节上限），失败次数 2～5 次，窗口 60～900 秒。默认值为 6、5、60。

在“注册与安全”勾选用户名、手机号、邮箱中的一项或多项。三个标识共支持七种非空组合，登录页共用一个输入框。手机号配合密码使用。关闭邮箱登录不会移除账号邮箱。`admin.login_fields` 未设置或为空列表时默认仅邮箱；显式配置 `["username","phone"]` 时不再自动加入邮箱。升级时如需保留邮箱登录，请把 `email` 加入列表。

`GET /settings/ui_security` 返回部署允许的 `context.configured_fields`。提交 `values` 如 `{"login_mode":"username_phone"}`；可选 `username`、`phone`、`email`、`username_phone`、`email_username`、`email_phone`、`email_username_phone`，默认 `configured` 跟随部署。生效方式取所选项与部署配置的交集；没有可用方式时保存返回 422。变更从下次登录生效，先确认管理员已绑定相应标识。若后续部署移除所有已选方式，需恢复配置，不会自动开放邮箱。`context.host_login` 为真时由宿主管理登录。

在“邮件与短信”启用后台邮件，并保存发件邮箱和名称。部署者用 `ADMIN_MAILER` 或 `admin.mailer` 选择命名邮件器，默认 `smtp`。使用 SES 或 SESv2 时，启用对应特性并指向[该传输方式的邮件器配置](../digging-deeper/mail.md)。端点和凭据由部署环境管理，变更后刷新配置缓存并重启。后台渠道默认关闭，发件人初值取自 `mail.from`。

`GET /settings/ui_mail` 需要 `admin.settings.ui_mail.view`，保存、恢复和试发还需要 `admin.settings.ui_mail.update`。按设置协议提交 `values`，例如 `{"enabled":true,"from_address":"team@example.test","from_name":"Editorial"}`。试发时向 `POST /settings/ui_mail/send-test` 只传 `revision`，使用已保存配置和当前登录者的邮箱。每人每分钟最多 3 次请求。204 表示邮件服务已受理。是否送达请检查收件箱。409 表示未启用或版本过期，502 或 503 表示投递或配置失败，429 表示限流。业务模块依赖启用 `settings` 的 `openrust-admin` 后可调用 `openrust_admin::send_admin_mail(to, subject, body).await?` 发送纯文本邮件。

`password_min` 和 `password_composition` 见[密码与免密登录](#login-methods)。内置 Guard 按账号和 IP 限流，达到上限继续登录返回 429；原路由限流仍生效。本人改密、逐台退出和退出其他设备共用每个账号每分钟 5 次的限额，新建成员单独限每分钟 10 次。Fortify 或宿主登录、改密及前台注册由对应服务管理。

`GET /roles/members?search=10&page=1` 要求 `admin.users.manage`。`data.roles` 是可分配角色，`data.items` 默认每页 20 人（`per_page` 可设为 1～100，超出范围返回 422），包含 `id`、`name` 和 `role_ids`。向 `/roles/{role}/users/{user}` 发送 `PUT` 添加角色，发送 `DELETE` 移除角色。每次操作重新检查授权，成功返回 204。移除用户最后一个授予 `admin.access` 的角色后，旧页面再次请求受保护接口也会收到 403。

`data.has_created_at=true` 时，可在用户管理按创建日期筛选。例如 `GET /roles/members?created_from=2024-02-01&created_through=2024-02-29` 包含首尾两天，按数据库保存的日期计算。起止日期均可单独使用，筛选时跳过创建时间为空的账号。精确标识查询也支持相同参数。缺少时间列、日期无效或起日晚于止日返回 422。

按姓名或用户编号搜索时使用 `GET /roles/members?search=10`。当 `data.manage_accounts` 为 `true` 时，还可切换为账号查询。向 `POST /roles/members/lookup?status=granted` 提交 JSON `{"login":"member@example.test"}` 和 CSRF 请求头，精确匹配邮箱或 `data.member_fields` 中的标识。查询只覆盖本人可维护的成员，沿用目录的角色、状态、排序与分页规则。界面不把此标识写入网址，刷新后需重新输入。

成员列表支持组合筛选。`GET /roles/members?status=granted&role=2` 在分页前按状态和可分配角色编号筛选。`status` 的取值为 `granted`（角色授予 `admin.access`）、`unassigned`（角色未授予准入）或 `suspended`（已禁用，优先于角色）。每条记录返回同名字段。列表反映后台角色授权；实际请求仍由宿主 Gate 决定。

若 `users` 表有 `created_at` 列，成员目录返回 `data.has_created_at: true`，可用 `sort=created_at` 或 `sort=-created_at` 按创建时间升序或降序排列。时间为空的账号排在末尾，同一时间按编号升序排列。`admin:user --create` 和后台新增成员时使用数据库当前时间填充已有的 `created_at` 和 `updated_at` 列。

使用标准 `users` 会话时，内置管理员可在“用户管理”新增成员。先创建包含 `admin.access` 的普通角色。目录的 `data.manage_accounts` 表示是否允许维护账号，`data.initial_roles` 列出可选初始角色编号。向 `POST /roles/members` 提交 `name`、`email`、`password`、`password_confirmation` 和整数 `role_id`。密码默认至少 6 个字符、不超过 72 字节。建号和授权一起提交，成功返回 201 和 `data.id`，邮箱重复返回 409。向 `PATCH /roles/members/{user}` 提交 `name` 修改成员姓名，成功返回 204。宿主接管登录、改密或资料更新时，通过宿主维护账号。

在“用户管理”中选择成员并点击“编辑”。`can_suspend` 为 `true` 时，可向 `/roles/members/{user}/suspension` 发送 `PUT` 禁用后台访问，发送 `DELETE` 恢复，成功均返回 204。只有具备成员管理权限的内置管理员可操作，不能禁用自己或其他内置管理员。`suspended` 为 `true` 时，新登录和旧会话访问后台均返回 403。角色和前台会话保留，恢复后仍须满足原有权限。

在成员目录中跨页勾选账号，确认编号后批量禁用或恢复后台访问。向 `/roles/members/suspensions` 发送 `PUT`（禁用）或 `DELETE`（恢复），JSON 请求体为 `{"ids":[7,9]}`。一次提交 1～100 个不重复的正整数。成功返回 204，重复操作结果相同。包含本人或其他内置管理员时返回 403，目标不存在返回 404，格式错误返回 422，失败时整批不生效。恢复只解除禁用，不授予角色。

具备 `admin.users.manage` 和 `admin.users.export` 的成员可跨页勾选并导出。升级后可运行 `./artisan admin:user 1` 同步内置管理员权限（将 1 换成已有管理员编号）。向 `POST /roles/members/export` 提交 `{"ids":[7,9]}` 和 CSRF 请求头，最多 100 个唯一正整数。本人或内置管理员返回 403，缺少目标返回 404。`members.xlsx` 仅含编号、姓名、可分配的角色名称和准入状态，角色以换行分隔。

在角色管理页创建角色，为需要登录后台的用户选择 `admin.access`，然后按需勾选资源权限。打开成员抽屉，在“添加成员”中按姓名或用户编号搜索，核对编号后确认添加。在“已有成员”中移除成员后，下次请求重新检查权限。移除全部成员后才能删除角色。内置管理员角色由命令管理。

`GET /roles/{role}/candidates` 返回可添加用户的编号和姓名，排除自己和已有成员。该接口和 `GET /roles/{role}/users` 均相对于管理 API 前缀，要求 `admin.users.manage`，支持 `page` 和 `search`。与成员目录和 `GET /organization/users` 共用 `per_page` 范围和默认值。数字按编号精确匹配，其他输入按姓名搜索。

菜单设置可更改名称、顺序和分组层级。各用户只能看到具有查看权限的入口。未登记业务资源时，工作台只显示用户有权访问的内置入口。

只负责分配成员的用户需要 `admin.access` 和 `admin.users.manage`。他们可以从“用户管理”进入，或通过 `GET /assignable-roles` 获取可分配角色的编号和名称。角色所含的全部权限都必须由操作者持有。内置管理员角色不在列表中。创建、编辑和删除角色另需 `admin.roles.manage`。

### 按任职选择分组成员 {#group-assignments}

打开分组的成员名单或“加入成员”。同时具有 `admin.users.manage` 和 `admin.organization.manage` 时，可组合姓名或用户编号与组织、部门（含下级）或岗位筛选。跨页最多勾选 100 人，更换筛选或切换名单会清空勾选。迁移时可按名称或标识搜索启用的目标分组。

例如 `GET /roles/groups/{record}/members?assignment=departments:5&search=Lee` 或 `/roles/groups/{record}/candidates?assignment=positions:7&page=1`。`companies:1` 表示组织。多岗用户只计一次，筛选项无效返回 422。没有组织权限时应省略 `assignment`，传入将返回 403。筛选只改变名单，分组变更不授予角色，但可能影响使用 `custom:group` 的资源范围。

### 解除下线资源的数据范围引用 {#retired-scopes}

如果角色已没有成员却仍被数据范围引用，在“数据权限”展开“未登记资源的数据范围”。`GET /roles/scopes` 的 `retired` 列出当前节点未登记所有者范围的资源、角色、读写操作、原策略和指定部门。停用模块时保留原规则，重新启用后继续生效。只有确认所有节点都已永久下线该资源时才点击“解除引用”。

具有 `admin.roles.manage` 的内置管理员可向 `DELETE /roles/{role}/scopes/retired` 发送 `{"resource":"old-reports","operation":"read","original":{"mode":"selected","departments":[5]}}`。成功返回 204，事务仅删除匹配的范围和部门引用，记录 `admin.api.scopes.retired`。角色仍有成员、资源已恢复、快照已过期或重复提交均返回 409。内置角色不能修改。若只有自定义策略下线，仍在原资源下选择替代策略。

### 维护和复制角色 {#role-details}

在“角色管理”按名称、标识或内置／自定义筛选。打开角色可查看成员数、说明和授权，保存前核对新增和撤销的能力。角色标识留空时显示 `role-{id}`。自定义标识全站唯一，去除首尾空格并转小写，限 1～64 个英文字母、数字、短横线或下划线。`administrator` 和 `role-` 前缀保留。说明最多 500 个字符。回滚 `000024` 迁移会删除自定义标识和说明，请先备份。

`GET /roles?kind=custom&search=review` 返回匹配的角色，`kind` 还可设为 `builtin`。从响应中取 `name`、`code`、`description`、`abilities` 作为 `original`。编辑时向 `PUT /roles/{role}` 提交新名称、能力、标识和说明及 `original`；不传标识或说明则保留原值。旧快照或重名、标识冲突返回 409。

点击“复制角色”并填写新名称，或向 `POST /roles/{role}/copy` 提交 `name`、可选的 `code` 和 `description` 以及 `original`。服务器复制源角色的当前能力、读写数据范围和指定部门，不复制成员，返回 201 和 `data.id`。复制带数据范围的角色还须是内置管理员。内置角色和超出本人授权的角色不可复制。审计事件 `admin.api.roles.copy` 记录源角色和新编号。先移除所有成员并把所有数据范围恢复为继承，再删除角色。

权限矩阵可按资源、操作名称或能力键过滤。“已授权”保留至少一个匹配角色拥有的能力，“未授权”保留至少一个匹配角色缺少的能力。只查看单个角色时，可先输入完整标识并核对匹配的角色。

### 同步权限目录 {#permission-sync}

安装或升级模块后，在权限矩阵点“同步能力”，或调用 `GET /permissions`。需要 `admin.roles.manage`。`abilities` 和 `permission_labels` 来自本节点代码登记和本人的 Gate 授权。同步只刷新目录，普通角色不会自动获得新能力。打开可编辑角色，在保存前按新增或撤销筛选变更。

内置管理员还可查看 `stale`，其中列出有未登记授权的自定义角色，且其余已登记授权都在本人可分配范围内。若某个模块只是临时停用，保留授权即可。确认**所有节点**都永久移除了所列能力后，才在该角色下点“清理授权”。独立客户端向 `POST /roles/{role}/permissions/sync` 原样提交该项的 `name`、`original` 和 `inactive`。事务中重新核对角色、完整授权和本节点未登记能力；快照变化返回 409，应重新查看目录。成功返回 `data.removed`，仅清理该角色列出的全部未登记授权，记录 `admin.api.permissions.sync` 审计。`permissions` 是保留的资源路径。

### 限制资源字段的读写 {#field-access}

在 `impl Resource` 中用 `const PROTECTED_FIELDS: &'static [&'static str] = &["summary"];` 保护已声明的摘要字段。主键 `id` 不能隐藏。假设 `ABILITY` 是 `blog.article`，权限矩阵会登记 `blog.article.fields.summary.read`；字段在表单中时还会登记 `blog.article.fields.summary.write`。升级已有资源后，按需为角色授权。只授予写权限不能读取或写入字段，资源操作权限和记录范围仍然生效。

编辑页和抽屉在表单上方显示只读摘要，包含当前账号可读、但不在可写表单中的详情字段。例如编辑文章时可以看到作者和版本。这些值没有同名输入框，修订号只通过版本检查参数提交。由服务端赋值的列可在 `creating()` 中设置。敏感列应从 `FIELDS` 中省略或使用字段权限保护。修改动作参数后关闭抽屉会要求确认，取消可保留输入，确认后放弃。

没有读权限时，界面定义、列表、详情、关联投影和 Excel 导出均省略该字段，使用它搜索、筛选或排序返回 422。没有写权限时，表单省略该字段，直接提交（含 `null`）或导入该字段返回 403；必填字段不可写时禁止创建和导入，仍可修改其他获准字段。静态 OpenAPI 的 `x-admin-read` 和 `x-admin-write` 标明所需能力。运行时以 `GET /schemas/{resource}` 为准。业务自定义动作及独立接口需自行复核相应字段授权。

### 重置成员密码 {#member-password}

在“用户管理”编辑有角色的成员，展开“重置成员密码”。核对姓名和编号，输入**操作者本人的当前密码**，再输入并确认成员的新密码。只有同时拥有 `admin.users.manage` 和 `admin.users.reset_password` 的内置管理员可操作。不能重置自己、其他内置管理员或没有后台角色的账号。宿主接管登录或账号维护时，请使用宿主的凭据管理流程。

成员的所有角色都必须在操作者可分配的范围内。独立客户端先读取 `GET /roles/members/7/password` 返回的 `revision` 和新密码规则，再用同一会话和 CSRF 令牌向同一路径发送 `PUT`，提交 `revision`、`current_password`、`password` 和 `password_confirmation`。密码校验失败返回 422，版本变化返回 409，请重新读取后确认。此操作与本人改密及设备强退共享限流。

成功返回 204，清除记住登录凭据，旧后台会话在下次请求时失效。独立 API 令牌须另行撤销。按 `admin.api.members.password.reset` 查询操作者、目标编号和结果。

### 查看和强退成员设备 {#member-devices}

使用内置改密入口和 `SESSION_DRIVER=database` 时，在“用户管理”编辑成员并展开“成员登录设备”。查看需要 `admin.users.manage` 和 `admin.sessions.view`，强退另需 `admin.sessions.revoke`。升级后用 `./artisan admin:user 1` 为已有内置管理员同步能力（替换为实际管理员编号）。本人请用[个人中心](#profile)，不能在此管理其他内置管理员。

可在列表按最近 5、15 或 60 分钟的活动筛选。批量强退只处理筛选结果中前 100 台可撤销设备，操作前请刷新列表并核对数量。最近活动时间不能证明成员仍在线。

`GET /roles/members/7/devices` 按最近活动时间返回网站会话，含 IP、浏览器标识和 Unix 秒数。非数据库驱动返回 `listed=false` 和空列表。只读用户和多 Guard 共用的会话没有 `device` 操作标识。向同一路径发送 `DELETE`，附 CSRF 令牌和 `{"devices":["列表返回的标识"],"current_password":"操作者本人的密码"}`。每次提交 1–100 个不同标识，须使用读取列表的同一会话。逐台核验并删除，`revoked` 是成功数，`changed` 是执行时已变化的数量。目标失效或标识不匹配返回 404 时请刷新列表。密码或格式错误返回 422。此操作与本人改密共用密码复核限流。

强退会结束所选设备的前后台网站会话，保留列表加载后新登录的设备、独立 API 令牌及记住登录凭据。按 `admin.api.members.devices.destroy` 查看操作者、目标用户和结果。要阻止重新进入后台，请禁用该成员的后台访问。

### 进入和退出维护模式 {#maintenance-mode}

在“注册与安全”查看[框架维护模式](../getting-started/configuration.md#maintenance-mode)。切换需要 `admin.settings.ui_security.view`、`admin.settings.ui_security.update` 和 `admin.maintenance.control`。升级后先核对授权。确认服务器上可以执行 `./artisan up`，然后在“开始维护”中输入自己的当前密码。操作影响整个网站，队列和调度沿用框架维护规则。

`GET /maintenance` 返回驱动、状态及能否操作。向 `POST /maintenance/prepare` 提交 `current_password`，保留会话和 HttpOnly 通行 Cookie。60 秒内用原会话向 `POST /maintenance` 提交返回的 `ticket`。两步均需 CSRF 令牌。未带回通行 Cookie、票据失效或状态冲突会返回 409。成功返回 204，普通请求返回 503，框架排除路径仍可访问。

保留操作浏览器，点击“结束维护”，或向 `DELETE /maintenance` 提交最新状态中的 `operation`。通行 Cookie 仅供本次维护使用，最长 12 小时，不代替登录或授权。若浏览器、权限或登录凭据不可用，请在同一部署执行 `./artisan up`。后台不会接管命令行启动的维护。按 `admin.api.maintenance.down` 和 `admin.api.maintenance.up` 查询操作日志。

后台支持 `file` 和 `cache` 维护驱动。默认缓存和所选维护缓存须使用 `file`、`database` 或 `redis`，多节点须共享会话、维护状态和缓存锁。进程内存储无法通过独立的 `./artisan up` 恢复，因此只显示状态。请勿在切换过程中同时通过命令行改写维护状态。

### 关闭或恢复公开注册 {#public-registration}

在“注册与安全”关闭“允许宿主开放注册”，可暂停 [Fortify](fortify.md) 的网页注册、用户套件 API 注册和首次第三方登录建号。已绑定的第三方身份仍可登录，管理员仍可创建成员。新注册用户不会自动获得后台权限。默认允许宿主按部署配置开放注册；未启用注册功能时，打开开关不会发布路由。

用 `GET /settings/ui_security` 查看 `context.registration_routes` 中检测到的命名路由。以返回的 `values` 作为 `original`，附上 `revision`、CSRF 令牌和 `values: {"allow_registration": false}`，向同一路径发送 `PATCH`。成功返回 204，旧版本返回 409。向 `POST /settings/ui_security/reset/allow_registration` 提交最新快照即可恢复默认。按 `admin.api.settings.ui_security.update` 查看变更日志。

此开关使用访客 Gate `fortify.registration`。如宿主已自行定义该 Gate，宿主负责叠加 `openrust_admin::security::current().await?.allow_registration`。独立注册控制器也须自行接入。旧站已发布的登录模板可能仍显示注册链接，更新模板后即可隐藏；服务端仍会拒绝已打开的表单。

### 密码与免密登录 {#login-methods}

在“注册与安全”设置内置登录的最长会话时间。`session_minutes` 默认 `0`，仅遵守宿主会话策略；设为 `5`–`1440` 时，从本设备登录起计时，持续操作也不会延长。宿主的 `SESSION_LIFETIME` 仍限制空闲时间。升级前已登录的会话从首次获准访问后台开始计时。缩短期限沿用原起点，因此保存者也可能需要重新登录。Fortify 或 `login.store` 接管时使用宿主策略。

到期后，下次受保护的后台请求返回 401，写操作不会执行。`GET /session` 返回未登录状态和新的 CSRF 令牌。此操作结束当前设备默认 Guard 的网站登录，保留其他 Guard 和其他设备。操作日志可按 `admin.api.session.expired` 筛选。重新登录后重新计时。

多进程部署时，管理页读取及提交前、内置登录校验、密码写入与后台邮件投递会通过[设置扩展](settings.md)的 `refresh()` 读取已保存的策略。各进程应连接同一设置库。提交成功后，新请求无需等待定期对账；策略刷新失败时请求失败，不能按旧策略放行。已在执行的请求不会被追溯取消。

在“注册与安全”设置新密码字符要求。`password_composition` 可选 `length`（默认，仅限制长度）、`alphanumeric`（字母和数字）、`mixed`（大小写字母和数字）或 `strong`（再要求符号）。例如向 `PATCH /settings/ui_security` 提交最新的 `original`、`revision`，并将 `values` 设为 `{"password_min":16,"password_composition":"strong"}`。独立客户端从 `GET /me` 读取这两项，在提交前提示用户。

新建成员、`PUT /me/password` 本人改密和 `./artisan admin:user --create` 共用框架的[密码策略](../the-basics/validation.md#native-password-policy)，最多 72 个 UTF-8 字节。字符要求未满足时，HTTP 返回 422，错误位于 `password` 字段。已有密码继续有效，宿主接管的改密表单使用宿主策略。

保存或恢复安全设置时，当前操作人必须保留至少一个可用入口。系统按[登录标识配置](#login-fields)和实际登录使用的查询检查账号。比如，甲的手机号与乙的用户名相同，同时启用两种标识时，这个号码不能唯一定位甲。若甲没有其他可用标识或验证码收件地址，更改返回 422，原设置继续生效。可以先补绑标识，或仅启用没有冲突的方式。检查不会尝试密码或发送验证码。[宿主接管登录](#fortify)时由宿主决定账号准入。

保存仅验证码登录的策略时，后台检查当前操作者在已启用渠道中是否至少有一个格式有效且唯一绑定的收件地址。缺失、格式错误或多人共用的地址不能作为唯一登录方式。返回 422 时原设置继续生效。此检查不会发送消息，切换前请在独立浏览器会话中实测收码。

“注册与安全”的 `password_login`、`sms_code` 和 `email_code` 分别控制密码、短信验证码和邮件验证码登录。默认仅启用密码，`login_mode` 只限制密码登录标识。可同时启用多种方式；只启用一种时隐藏切换标签。先为管理员绑定唯一且可信的收件地址并实测收码，再关闭密码登录。验证码是独立登录凭据，不是密码后的第二因素。宿主接管登录时仍走宿主认证流程。

请先在“邮件与短信”启用并测试后台邮件。关闭或恢复邮件设置前先关闭邮件验证码登录。短信登录要求 `admin.login_fields` 包含 `phone`，账号保存带 `+` 和国家代码的唯一完整号码。先[配置并试发短信](#sms-channel)，再启用短信验证码登录。

独立客户端读取 `GET /session` 的 `login_methods`。携带同一会话和 CSRF，向 `POST /login/code` 提交 `{"method":"email_code","login":"admin@example.test"}`。204 仅表示请求已处理，不披露账号是否存在。向 `POST /login` 提交相同字段及字符串 `code`（六位，保留前导零）。短信改用 `sms_code` 和手机号。成功后更新会话令牌。验证码限定原会话，核验时重新检查绑定、后台准入和停用状态。启用图形验证后，发码还要附上 `captcha_id` 和 `captcha`。验证六位码时只提交 `method`、`login` 和 `code`。

`code_ttl` 默认 300 秒（60–600），`code_interval` 默认 60 秒（30 至有效期），`code_daily` 默认每个地址 24 小时 10 次（1–20），`code_attempts` 默认单码 5 次（1–5）。多实例须共享缓存和会话。限流返回 429；发送失败不会签发有效验证码。

### 配置并试发短信 {#sms-channel}

在宿主配置[短信扩展](../digging-deeper/sms.md)，各节点使用相同的具名配置和共享缓存。升级后为负责短信的角色授予 `admin.settings.ui_sms.view`，修改、恢复和试发还需要 `admin.settings.ui_sms.update`。进入“邮件与短信 → SMS”，选择服务商配置并启用、保存。默认沿用非 `log` 的宿主通道及 `admin.sms_template`，宿主默认使用日志时后台短信关闭。修改或恢复前，先保留其他登录方式并关闭短信登录。

`GET /settings/ui_sms` 的 `data.context.profiles` 只列出配置名和驱动名。向同一路径 PATCH 返回的 `original`（即 `data.values`）、`revision` 和 `values`，例如 `{"enabled":true,"profile":"telnyx","sender":"","template":""}`。文本通道留空 `template`；具名模板传入 `code`，腾讯云传入一个位置参数。仅在驱动支持逐条设置发送方时填写 `sender`，阿里云、腾讯云等签名由宿主配置。端点和密钥仅配置在宿主。

向 `POST /settings/ui_sms/send-test` 仅提交最新 `revision`，每分钟最多请求 3 次。使用已保存的设置和当前账号唯一绑定的 `users.phone`，测试码不能用于登录。204 仅表示服务商已受理；409 表示版本冲突或通道关闭，422 表示输入或绑定号码无效，429 表示限流，502 或 503 表示未确认受理或配置不可用。保存不验证真实投递，请在启用登录前测试目标地区的号码。

## 页面导航和主题 {#navigation}

后台无法加载资源定义时，页面会标出失败的资源和 HTTP 状态。排查服务故障时，可用响应中的请求编号（`X-Request-Id`）查找日志。链接失效时可返回工作台，有站内浏览记录时也可返回上页。网络或服务恢复后，点击**重试**重新读取当前资源定义，后台不会重复提交表单。

在博客标签或论坛版块列表中点击创建。空表单提交时，抽屉标出必填项。保存成功后会在当前筛选条件下刷新列表。新记录只有符合筛选条件才会显示。

右上角铃铛打开本人的消息，头像菜单提供个人资料、修改密码、本人最近操作、界面偏好与退出。入口按可用功能和权限显示。宿主可在 `admin` 配置中设置 `"personal_pages": ["todos"]`，将已登记的个人待办放入头像菜单。`GET /menus` 仅对可见的个人入口标记 `personal: true`，位置由宿主决定。该选项不授权，也不限制记录范围；请在资源中按当前用户限定查询和写入。

多人共用浏览器时，主题、强调色、侧栏样式与折叠状态、布局、标签栏和面包屑按后台路径和账号分别保存。在个人界面偏好中恢复默认后，重新跟随站点颜色和布局，不会改动站点设置或其他账号的偏好。浏览器禁用存储时，更改仅在当前页面生效。

在菜单管理的树中拖动分组或资源调整顺序。选中资源后也可以用上下箭头排序，编辑名称和分组后点击保存。清空分组会恢复默认归类。权限管理、岗位管理等子页面跟随对应资源。个人中心的界面偏好支持左侧、顶部和混合布局。标签右侧的菜单可固定当前页或关闭其他未固定的标签。

选中资源后先填写分组，再按顺序输入子目录，每一级按回车确认。比如设置 `"group":"运营","subgroups":["内容","文章"]` 后，入口出现在“运营 → 内容 → 文章”。同一路径下名称不能重复。不同分支可以有同名目录。资源在第一个可见成员处形成目录，空目录不显示。默认的 `GET /menus` 返回资源入口。后台使用 `GET /menus?pages=1` 按当前权限独立同步用户管理、用户分组和权限管理等页面。移动或隐藏 `@members` 不会改变 `@groups` 和 `roles` 的位置或权限。移到自定义目录后仍可通过原页面编号打开。保存时只更新提交的资源，其他角色专用的目录仍然保留。

标准页面目录的 B03 打开博客评论审核，J03 打开安全事件，J04 打开异常记录，M01 打开成员会话。进入成员会话后选择成员，即可查看其设备。各入口沿用资源和操作本身的权限。生成管理资源、数据库结构、API 文档和 API 控制台仅在本地环境开放。

运行 `./artisan migrate` 后，菜单设置还可以选图标、按语言改名、隐藏或停用入口，并添加一项已登记的显示权限。`options` 示例为 `{"labels":{"en":"Library"},"icon":"tags","ability":"admin.media.view"}`。未翻译的名称沿用默认值。`hidden` 和 `disabled` 都将入口移出普通菜单，停用时保留定制。菜单管理者能在编辑树里找回入口并清空选项。不可隐藏菜单设置本身。请在目标接口配置真正的访问权限，知道网址的获准用户仍能访问。回滚该迁移前请先清空显示选项。

按名称、分组、资源键、类型或启停状态筛选菜单。清空筛选后可拖动排序。切换语言可预览译名。保存时仍提交完整草稿。使用 `PUT /menus` 时，将本次编辑的条目按 `GET /menus` 的原顺序放入 `original`，编辑后的副本放入 `items`，两组资源键须相同。遇到 409 时先核对保留的草稿，再载入最新菜单。

在 `config/admin.rs` 返回的配置中登记链接。每项使用一个不超过 95 个字符的稳定键，只含英文字母、数字、连字符或下划线。把示例网址换成你信任的目标。

```json
{
    "menu_links": {
        "site": { "label": "Visit site", "route": "home" },
        "docs": { "label": "Reference", "url": "https://docs.example.test/manual", "ability": "admin.media.view" }
    }
}
```

每项只填免参数的命名路由 `route` 或完整的 HTTPS 网址 `url`。外链使用域名，不带用户凭据或端口。配置变更后重新编译，使用配置缓存时重建缓存，重启常驻进程。菜单管理员在“添加链接”中选取目标、保存，再从导航栏打开新标签页。移除链接会删除该项的菜单设置，宿主登记仍在，可重新添加。已移除的路由或无权查看的链接不会展示。可选的 `ability` 限制入口可见性，目标页面仍须自行鉴权。

客户端用 `link:docs` 这样的资源键标识链接。保留服务端返回的 `href` 和原始快照，把 `items` 对应条目的 `unplaced` 设为 `false` 添加，设为 `true` 移除。篡改目标或漏传快照返回 422。

按 `Ctrl+K` 或 `⌘K` 搜索已授权的菜单，用上下方向键选择，回车打开。点击星标收藏或取消收藏，最近访问最多保留八个页面。收藏与最近访问按账号和后台路径保存在本机，只记录菜单键。点击头像查看个人中心或退出。`GET /me` 的 `permission_labels` 以当前账号的权限名为键，提供已登记资源、页面和设置组的名称及自定义操作标签。

在头像菜单的“界面偏好”中选择资源表格密度、标签栏和面包屑。表格工具栏的密度选择会同步到这项偏好，下次打开博客文章或论坛主题时沿用。偏好按浏览器、后台路径和账号分别保存。选择“恢复默认”会恢复标准密度、标签栏和面包屑，站点品牌设置保持原样。

长文本支持 Markdown 编辑与预览，保存的是原文。选中文字后可用工具栏加粗。预览和详情支持表格，链接在新标签页打开。外部图片只显示替代文字，不请求图片，也不渲染原始 HTML。`GET /schemas/articles` 的 `data.form` 复用新增操作的 OpenAPI 对象定义，可读取 `required` 和 `properties.title.maxLength` 渲染字段提示。最终校验由服务端执行。

资源列表把搜索词、筛选条件、排序、页码和每页数量保存在网址中。例如，支持按状态筛选和按标题排序的文章列表可以打开 `/admin/articles?filter[status]=draft&sort=-title&page=2&per_page=10`。重新打开链接时，服务器仍会检查当前账号的权限和数据范围。

使用列表 API 的等值筛选时，整数字段传整数，布尔字段传 `true`、`false`、`1` 或 `0`。例如 `GET /forum-boards?filter[parent_id]=7&filter[locked]=true` 查询上级为 7 的锁定版块。无效值返回 422。

以博客文章为例，用 `/admin/blog-articles?record=12` 打开详情，用 `?edit=12` 编辑，用 `?edit=new` 新建。一个链接只能指定一个操作，编号须为不带前导零的十进制正整数，最大为 `9007199254740991`。重复、冲突、编号无效或缺少相应操作权限时，页面保留列表查询条件，移除无效目标。

包含长文本字段的表单和手机窄屏表单使用独立页面。点击“记录列表”放弃未保存的修改。保存成功后会回到原列表，保留查询条件。桌面短表单使用抽屉。

后台页面请求超过 180 毫秒时，顶部显示加载条。并发请求全部结束后加载条消失，它不表示导入、导出等后台任务的完成比例。

页头的面包屑显示当前分组和页面。通过标签切换最近访问的页面，关闭当前标签会返回其他已打开的页面或工作台。标签按账号保存在当前浏览器标签页中，刷新后只保留有权限的菜单。标签菜单可局部刷新、关闭右侧未固定的标签。切换标签时，浏览器会在当前会话中按后台路径和账号保存资源列表的搜索词、筛选、排序、分页、回收站状态及滚动位置。刷新页面后切回其他标签仍可恢复，关闭标签即清除。不会将表单草稿、详情编号或精确账号查询写入标签存储。禁用会话存储时，切换状态仅在当前页面有效。界面偏好可隐藏标签栏与面包屑。首次打开时主题跟随系统，手动选择的深色或浅色模式保存在本机浏览器中。

## 自定义页面、组件与主题 {#pages}

把页面放在应用自己的 Rust 模块中，并从父模块引入。登记页面后重新编译，授予 `admin.access` 和 `admin.pages.briefing.view`。打开 `/admin/briefing`，或通过 `GET /schemas/briefing` 读取 `data.blocks`。页面读取业务数据时，在 `blocks` 内检查业务权限和数据范围。

```rust
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_admin::{Block, Page};

struct Briefing;
impl Page for Briefing {
    const PATH: &'static str = "briefing";
    const LABEL: &'static str = "编辑简报";
    const MENU_GROUP: Option<&'static str> = Some("编辑部");
    const DASHBOARD_ORDER: Option<u16> = Some(10);
    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async move {
            let (id, _) = openrust::auth::user_id(request).await?
                .ok_or_else(openrust::auth::unauthenticated)?;
            Ok(vec![Block::Details {
                title: "当前账号".into(),
                items: vec![("用户编号".into(), id.to_string())],
            }])
        })
    }
}
openrust_admin::register_page!(Briefing);
```

在 `Page` 或 `Resource` 上用 `MENU_GROUP` 指定初始分组。管理员保存的菜单位置优先，包括明确取消分组。`Page::DASHBOARD_ORDER` 让同一组页面区块也显示在工作台，数值小的在前，同值按路径排序。省略时仅显示独立页面。每个区块组独立调用已有的页面接口并检查权限，某一组失败不影响其他内容。修改菜单提交数据不能授权或增加工作台区块。

内置 `Text`、`Statistic` 和 `Details` 分别展示纯文本、统计值和键值列表。在 `config/mod.rs` 的 `load` 返回前加入 `values.insert("admin".into(), serde_json::json!({"title":"编辑部","primary":"#00796b","components":"/admin-components.js"}));`，重编并更新配置缓存。三个配置项均可省略。主色使用六位十六进制，组件模块使用同源绝对路径。

需要自定义渲染时，在上面的数组中加入 `Block::Component { title: "编辑".into(), name: "admin-editor", data: serde_json::json!({"id": id}) }`。让应用在 `/admin-components.js` 提供下面的 JavaScript 模块。页面只在使用自定义组件时加载模块，连接元素前把数据写入 `data` 属性。

```js
customElements.define('admin-editor', class extends HTMLElement {
    connectedCallback() { this.textContent = `编辑账号 ${this.data.id}` }
})
```

### 自定义文本输入 {#custom-inputs}

将下面的代码加入同一个同源模块。资源中使用 `Field::new("title", "Title").component("admin-headline").writable("required|string|max:160")`。元素名以 `admin-` 开头，后接小写英文字母、数字或连字符。控件在连接前接收 `value` 和 `disabled`，用户编辑后从元素发出冒泡的 `input` 事件。原生输入框的事件已冒泡，无需再次派发。

仅用于含 `string` 规则的可写文本字段，不能绑定固定选项、字典、主键或密码。资源表单和子表共用控件。加载失败时显示警告并退回文本框，服务器继续执行权限和字段规则。独立客户端从表单属性的 `x-admin-control.component` 读取名称，仍按字符串提交。

```js
customElements.define('admin-headline', class extends HTMLElement {
    input = document.createElement('input')
    get value() { return this.input.value }
    set value(text) { if (text !== this.value) this.input.value = text }
    set disabled(flag) { this.input.disabled = flag }
    connectedCallback() {
        this.input.setAttribute('aria-label', this.getAttribute('aria-label'))
        this.input.placeholder = 'Headline'
        this.replaceChildren(this.input)
    }
})
```

### 独立工具表单 {#tool-forms}

无需创建模型或迁移。把本例放在应用或模块已引入的页面文件中。查看权 `admin.pages.estimate.view` 和提交权 `admin.pages.estimate.submit` 需要分别授予。只有查看权时仅显示静态区块。提交到 `POST /pages/estimate/submit`，返回区块数组。修改任何输入后旧结果清空，校验失败时保留其他输入。请求沿用登录会话和 CSRF 保护。回调只使用验证后的参数，涉及具体对象时仍需自行授权。

```rust
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_admin::{Block, Field, FieldType, Page, ToolForm};

struct Estimate;

impl Page for Estimate {
    const PATH: &'static str = "estimate";
    const LABEL: &'static str = "用量估算";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("units", "数量")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1|max:100"),
            Field::new("note", "说明")
                .writable("required_if:units,100|nullable|string|max:40"),
        ],
        handle: |_, values| Box::pin(async move {
            let units = values["units"].as_i64().ok_or_else(|| openrust::abort(422))?;
            Ok(vec![Block::Statistic {
                title: "预计用量".into(),
                value: (units * 5).to_string(),
            }])
        }),
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

openrust_admin::register_page!(Estimate);
```

## 在资源页面插入区块 {#resource-slots}

在 `impl Resource` 中实现以下方法，就能在新增表单底部添加说明。其余位置默认留空。`Header` 和 `Toolbar` 显示在列表上方和工具栏，`Edit` 与 `Detail` 分别用于编辑表单和详情。当前账号没有对应操作权限时，服务端省略相应的区块，编辑还要求详情权限。

区块属于整个资源，随 `GET /schemas/{resource}` 返回，适合说明文字、统计和上文的同源组件。只提供当前账号可以看到的内容。不要在这里读取具体记录的私密字段，访问记录仍须使用已授权的详情接口。

```rust
fn blocks(
    slot: openrust_admin::ResourceSlot,
    _actor: &serde_json::Value,
) -> Vec<openrust_admin::Block> {
    match slot {
        openrust_admin::ResourceSlot::Create => vec![openrust_admin::Block::Text {
            title: "Catalog".into(),
            body: "Check the parent before saving.".into(),
        }],
        _ => Vec::new(),
    }
}
```

要为单条记录补充内容，可实现 `async fn record_blocks(actor: &Value, record: &Value) -> Result<Vec<Block>, HttpError>`。详情页会附加 `?blocks=1`。服务端核对记录归属、筛选可读字段和关联后才调用钩子，在 `data` 同级返回 `blocks`，默认是空数组。未传参数时跳过钩子并省略 `blocks`。钩子中额外查询的数据仍需单独授权。

用 `Block::Timeline { title, items }` 展示版本或操作记录。每一项是两个字符串组成的元组，分别表示事件和说明。界面按传入顺序显示纯文本。博客按版本倒序分批查询当前文章，每页最多 20 条，展示版本号、恢复来源和保存时间。历史正文、摘要和编辑者不会随时间线返回。

有大量记录时改用 `record_block_page(actor, record, cursor)`。前两个参数同 `record_blocks`，第三个是 `Option<openrust::pagination::Cursor>`。异步返回 `Result<(Vec<Block>, Option<String>), HttpError>`，末页的游标为 `None`。每次都按当前权限和记录限制查询范围，游标只用于定位。见[博客修订](blog.md#drafts)。

需要给独立编辑页加上[文字暂存](blog.md#autosave)时，在有版本列的资源上声明 `const AUTOSAVE_FIELDS: &'static [&'static str] = &["title", "summary"];`。只列出允许暂存的普通文本或多行文本字段，默认关闭。

可用 `Resource::BLOCK_ABILITIES` 声明查看记录区块所需的附加权限。`Resource::action_abilities(action)` 指定动作依赖的已有权限，动作列表、执行和队列消费均会检查。`Resource::selectable(query)` 用于在已授权的关联查询上追加条件，候选、已选值和写入校验共用。见[博客标签](blog.md#tags)。

### 从宿主扩展资源插槽 {#resource-hooks}

启用博客后，把以下声明放到应用已加载的模块中。第一项追加说明，第二项由宿主替换这条说明，最终只调用第二个回调。论坛可用 `module_forum::TopicResource`。引用资源的模块应声明对应依赖。

每个资源和插槽单独排序。先调用资源的 `blocks`，再执行追加项，最后执行显式替换项。同阶段按优先级从小到大、名称字典序执行。用 `.replace("default")` 替换当前插槽原有的全部默认区块。重复名称、重复替换、目标不存在或替换另一个替换项都会导致启动失败。回调只收到当前账号，只有插槽获准时才调用。修改注册后请重新编译并重启。

```rust
use module_blog::ArticleResource;
use openrust_admin::{Block, ResourceHook, ResourceSlot, register_resource_hook};

register_resource_hook!(ResourceHook::new::<ArticleResource>(
    ResourceSlot::Header,
    "editor.check",
    |actor| vec![Block::Text {
        title: "Editorial".into(),
        body: format!("Editor {actor}"),
    }],
).priority(10));

register_resource_hook!(ResourceHook::new::<ArticleResource>(
    ResourceSlot::Header,
    "site.check",
    |actor| vec![Block::Text {
        title: "Editorial".into(),
        body: format!("Site editor {actor}"),
    }],
).replace("editor.check"));
```

## 字段字典 {#options}

用 `./artisan admin:openapi` 生成会话客户端。四个字典操作使用 `/dashboard/dictionaries` 和 `/dashboard/dictionaries/{record}`。遇到 409 时重新获取条目，对比改动后再保存。请确认代理会转发 DELETE 的 JSON 请求体。个人令牌不能管理字典。

升级后运行 `./artisan migrate`，用 `./artisan admin:user 42` 为指定管理员同步 `admin.dictionaries.manage`。在“系统管理 → 数据字典 → 字典类型”点击已登记的 `todo_priority`，填写名称并保存，进入项目调整标签、颜色、启停和顺序。重新打开待办表单或筛选即可查看变化。停用项仍能显示和筛选，不能作为新值提交；编辑旧记录时省略未变的停用字段。

在 `impl Resource` 中声明 `const DICTIONARIES: &'static [(&'static str, &'static str)] = &[("kind", "forum_kind")];`，绑定可写文本字段。若字段有固定 `options`，创建类型时自动载入全部键，后台不能增删业务键。无固定选项时请先建立类型和项目，否则没有可写选项。已绑定项目只能停用，不能删除。每次请求读取数据库，无须清缓存。

字典变更后，在绑定该字典的资源列表点击工具栏的刷新按钮。列表保留当前筛选，并重新读取标签和禁用状态。字段定义读取失败时，点击重试即可重新加载。

`GET /dashboard/dictionaries` 返回 `items` 和字段引用 `bindings`。向同一路径 POST `{"code":"channels","label":"渠道","enabled":true,"entries":[{"value":"web","label":"网页","enabled":true}]}` 创建类型。对 `/{id}` 子路径 PUT 时提交去掉 `id` 的完整对象，包含 `revision` 和排好序的 `entries`（最多 500 项）；DELETE 传 `{"revision":1}`。旧版本、重名、删除非空或被引用类型返回 409。独立客户端从资源 Schema 的 `options`、`disabled_options`、`colors` 读取显示信息，从 `form.properties` 的 `enum` 读取可写值。静态 OpenAPI 标记 `x-admin-dictionary`。

在 `FIELDS` 中用 `Field::new("kind", "分类").options(&[("news", "新闻"), ("guide", "指南")]).filterable().writable("required|string")` 声明固定选项。多个资源可引用同一个常量切片。仅普通文本列支持字典，键必须唯一，键和显示名都不能为空。改动后重新编译。

列表和详情显示名称，遇到旧值时显示原值。表单、筛选和 Excel 导入使用存储键，例如 `news`。无效写入返回 422 和 `errors.kind`。独立客户端可读取 Schema 的 `fields[].options`，或从 OpenAPI 写入字段和筛选参数中读取 `enum` 与 `x-enum-labels`。

## 组织、部门、岗位与数据范围 {#organization}

执行 `./artisan admin:openapi` 导出 `/organization` 下的 14 个会话操作。使用目录中的数字 ID 区分同名部门。请求 `GET /organization/users` 时传入 `with_assignments=1` 读取任职。调岗用 PATCH `/organization/members/{user}/{department}/{position}`，路径填写原任职，JSON 中传入目标 `organization`、`department` 和 `position`。遇到 409 时刷新目录。

升级后运行 `./artisan migrate`，已有组织默认没有负责人。拥有 `admin.organization.manage` 的管理员可以在“组织管理”点击成员人数，按姓名或用户编号搜索，并从该组织任一层级的部门成员中选择负责人。任命不授予角色或后台访问权。兼任多个部门或岗位的成员只统计一次。

`GET /organization` 的 `companies` 返回 `members`、`leader_id` 和 `leader_name`。用 `GET /organization/companies/2/members?search=7&page=1&per_page=20` 读取候选人，向 `PUT /organization/companies/2/leader` 提交 `{"original":0,"leader_id":7}` 任命用户 7。交接时将 `original` 设为现任编号，解除时将 `leader_id` 设为 0。非本组织成员返回 422；现任已变化、向停用组织任命或撤销负责人在本组织的最后一项任职返回 409。其他组织的任职不计入。可在操作日志按 `admin.api.organization.company_leader` 查询交接。

岗位管理可以按名称或编码搜索。执行 `./artisan migrate` 后，已有岗位和新建时省略编码的岗位显示 `pos-岗位编号`，任职关系不变。向 `/organization/positions` POST `{"name":"编辑","department_id":3,"code":"desk_editor"}` 可指定编码。不同部门可用相同岗位名，编码全站唯一，包括已停用岗位。编码限 1～64 个英文字母、数字、下划线或短横线，去除首尾空格并保存为小写。`pos-` 前缀保留给系统。格式错误返回 422，重名或编码冲突返回 409。

向 `/organization/positions/7` PUT `{"name":"主编"}` 保留原编码，传 `"code":null` 恢复自动编码。任职仍按岗位编号关联，改编码不授予角色。跨部门调动岗位前须先调整冲突任职，否则名称和编码都不会保存。回滚岗位编码迁移前请备份自定义编码。

部门名称只需在同一组织的同一上级下唯一。比如“华东 / 支持组”和“华南 / 支持组”可同时存在。顶级部门共用上级 `0`，停用的部门仍占用名称。创建、改名或移动时若与同级重名，接口返回 409，原记录保持不变。可按名称筛选，核对完整路径后再查看直属成员。

跨组织移动前，先移走子部门、调整成员任职并解除角色对该部门的指定数据范围，否则返回 409。成功移动后可在操作日志中按 `admin.api.organization.rename` 查询 `move_department` 和部门编号。回滚到旧版前，请先处理同一组织内不同分支的重名；仍有冲突时回滚会停止，保留记录和同级唯一约束。

多级部门升级先运行 `./artisan migrate`，原部门保持顶级。向 `/organization/departments` POST `{"name":"平台组","organization_id":1,"parent_id":2}` 创建子部门。向 `/organization/departments/3` PUT `{"name":"平台组","parent_id":0}` 移回顶级；改名时省略 `parent_id` 保持原层级。上级必须属于同一组织，不允许挂到自身或后代。存在下级时不能删除或跨组织移动。任职使用完整部门路径，同部门权限仍按直接任职判断。

安装并执行迁移后，`admin_organizations` 中有一个启用的默认组织。新安装的组织名为“默认组织”，编码为 `default`，不会创建示例部门或岗位。可在组织管理直接改名。单组织时，新增部门和分配任职自动选中该组织；添加其他组织后可手动选择。未指定 `organization_id` 创建部门时使用当前默认组织，编辑时省略则保留原归属。

`GET /organization` 的 `companies` 返回 `is_default` 和稳定的 `code`；请按 `is_default` 判断当前默认组织。拥有 `admin.organization.manage` 时，可向 `PUT /organization/companies/2/default` 提交 `{"original":1}`，其中 1 是当前默认组织编号。目标已停用、原值过期、停用或删除当前默认组织均返回 409。切换会记录审计，不转移已有部门、岗位和任职，也不授予角色或扩大数据权限。

升级时，若存在未归属的部门，会为其建立独立默认组织，避免并入已有公司；否则优先使用编号最小的已启用组织。未绑定部门的旧岗位通过 `shared_organization_id` 保留在原组织内共享，跨部门任职编号不变。新岗位应指定部门。将共享岗位绑定到某个部门前，先调整其他部门的任职。回滚保留组织和部门归属；回滚前请备份，以便恢复默认选择和共享岗位范围。

独立客户端先向 `/organization/companies` POST `{"name":"某某公司"}`，用返回的 `data.id` 作为 `/organization/departments` 的 `organization_id`，再用部门编号作为 `/organization/positions` 的 `department_id`。三步均提供 `name`。不同组织可有同名部门。岗位与部门不匹配返回 422，删除仍有下级的组织返回 409。回滚前需消除跨上级重名并备份归属关系。

### 多级分类 {#category-tree}

内容应用在宿主 `categories` 表准备自增 `id`、`name`（80 字符）、`description`（500 字符）、`status`（`enabled` 或 `disabled`）和默认值为 0 的整数 `parent_id`。旧分类增加此列后即为顶级。用 `openrust_admin::register_resource!(openrust_admin::Categories);` 替换同路径登记并授予相应 `category.*` 权限。列表可展开、搜索和新增子分类。编辑上级会连同下级一起移动。

`GET /categories?tree=1` 按编号返回完整目录，客户端按 `parent_id` 组树。普通列表继续分页。向 `/categories/7` PATCH `{"parent_id":2}` 移动分支，传 0 回到顶级。不存在的上级、自身和后代返回 422，删除非叶节点返回 409。

[CMS 栏目](cms.md)复用树形编辑器。在对应的 `Resource` 实现中加入以下声明，依次传入与 `scope` 相同的表名、父键、标题列。列表和详情都要包含这两个可读字段。父键为可写、非空、默认 0 的整数，标题为文本。如果启用搜索，按标题搜索。两列不可设置为受保护字段。界面通过 `tree.parent` 和 `tree.label` 读取列名。只能选择可见的上级，有不可见子项时也不能删除。写入时按 ID 顺序锁定目录，大目录应先评估锁竞争。

```rust
const TREE: Option<openrust_admin::Tree> =
    Some(openrust_admin::Tree::new("cms_sections", "parent_id", "title").sortable("position"));
```

如需同级排序，在表中增加专用整数列 `position`，默认值可设为 `1000000`。请勿在 `FIELDS` 中声明这个列。资源需启用版本列，再在 `Tree::new(...)` 后调用 `.sortable("position")`。已安装博客的应用请执行 `./artisan module:migrate Blog --force` 增加顺序列。点击树表的“拖动排序”，拖动节点或使用上下箭头，确认后才会保存。

`POST /blog-categories/reorder` 要求列表和更新权限。用 `{"parent":5,"ids":[8,6],"versions":{"6":1,"8":2}}` 提交该父级下的所有同级节点，顶层用 0，最多 100 个。用 `?tree=1` 读回。节点集合或版本发生变化时返回 409，请刷新后重试。排序不改变父级。

### 成员任职与数据范围

运行 `./artisan migrate` 后，在“成员任职”按姓名或编号搜索，也可在组织树中选择组织、部门（含下级）或岗位。独立客户端可用 `GET /organization/users?with_assignments=1&assignment=departments:2&page=1`。将筛选值换成 `companies:1` 或 `positions:3` 可按组织或岗位查询。结果排除本人，按用户分页，每人列出全部任职；省略 `with_assignments` 时只返回编号和姓名。

在任职行点“设为主职”。一人最多一项主职，其他任职显示为兼任。新旧任职默认不指定主职，调岗保留主职标记，解除该任职后不会自动指定其他岗位。所有任职仍参与部门权限计算。需要 `admin.organization.manage`，不能操作本人。向 `PUT /organization/users/7/primary` 提交 `{"original":null,"primary":{"department":2,"position":3}}`。切换时 `original` 传当前主职的部门和岗位编号；取消时 `primary` 传 `null`。`original` 已过期或目标任职不存在返回 409。`GET /organization?user=7` 的 `assignments[].primary` 是布尔值；操作日志按 `admin.api.organization.primary` 查询。

在“用户管理”或“成员任职”中，点击现有任职旁的“调岗”，选择目标组织、部门和岗位，核对变更前后的完整路径再确认。调岗只替换所选任职。其他兼任和角色保留，后续请求按新任职计算部门数据范围。如果需要兼任，请用“分配岗位”。

独立客户端向 `PATCH /organization/members/7/2/3` 提交 `{"organization":1,"department":4,"position":5}`，将用户 7 在部门 2 的岗位 3 调到组织 1、部门 4 的岗位 5。需要 `admin.organization.manage`，禁止给自己调岗。成功返回 204，原任职和目标任职在同一事务内变更。岗位错配或原地调岗返回 422；原任职已撤销、目标已兼任、组织归属变化、目标停用或会使负责人失去必要任职时返回 409，原操作不会部分生效。请重新读取 `GET /organization?user=7` 后再决定是否重试。审计事件 `admin.api.organization.transfer` 的 `department`、`position` 为原任职，成功时 `ids` 依次为目标组织、部门、岗位编号。

升级后运行 `./artisan migrate` 创建 `admin_departments`、`admin_positions` 和 `admin_assignments`，再用 `./artisan admin:user 42` 同步管理员权限。将 `42` 换成实际管理员编号。`admin.organization.manage` 允许管理所有部门、岗位和其他用户的任职。它可以改变业务数据的可见范围，只授予可信的组织管理员。

在“部门岗位”中新增部门和岗位，再到“成员任职”按姓名或编号查找用户。一个人可以跨部门兼任多个岗位。`GET /organization?user=7` 返回目录和该用户的任职。向 `/organization/members/7/2/3` 发送 `PUT` 或 `DELETE`，可以添加或解除用户 7 在部门 2 的岗位 3。不能给自己分配或解除任职，删除仍有人任职的部门或岗位会返回 409。

在部门管理按组织和名称筛选，搜索子部门会显示完整路径。在岗位管理还可限定所属部门。点击“直属成员”人数查看名单。`GET /organization` 的部门和岗位包含 `members`，仅统计直接任职的不同用户，不含下级部门。同一用户在该部门兼任多岗只计一次。`GET /organization/departments/2/members` 和 `GET /organization/positions/3/members` 需要 `admin.organization.manage`，支持 `search`（姓名或用户编号）、`page` 和 `per_page`。只读名单包括本人，仅返回编号和姓名。

升级后运行 `./artisan migrate`。部门的 `sort_order` 为 0～999999 的整数，越小越靠前，同值按名称和编号排列。旧部门默认为 0，更新时省略则保留原值。

在部门行点击“设为负责人”，从直属成员中选择。`GET /organization` 返回 `leader_id` 和 `leader_name`。向 `PUT /organization/departments/2/leader` 提交 `{"original":0,"leader_id":7}`，`original` 是当前负责人编号，0 代表未指定。解除时传 `{"original":7,"leader_id":0}`。需要 `admin.organization.manage`，非直属成员返回 422，负责人已变化或移除其最后一个直属岗位返回 409。负责人身份不授予角色或数据权限。

部门默认启用。按部门状态筛选时，列表显示匹配部门的完整路径。向 `PUT /organization/departments/2/status` 提交 `{"enabled":false}` 停用，提交 `true` 可恢复。需要 `admin.organization.manage`。仍有下级部门、负责人、任职或指定部门数据权限引用时返回 409，先完成迁移和交接。停用后保留岗位定义，禁止新增下级、绑定岗位或分配成员。`GET /roles/scopes` 不列出已停用部门，直接提交其编号返回 404。

组织和岗位也支持按状态筛选。升级后执行 `./artisan migrate`，原记录默认启用。使用 `admin.organization.manage` 向 `PUT /organization/companies/1/status` 或 `PUT /organization/positions/3/status` 提交 `{"enabled":false}` 停用，改为 `true` 恢复。组织仍有部门（含已停用部门）或岗位仍有任职时返回 409。停用后无法向该组织新增或迁入部门，也无法向该岗位分配人员。操作保留原编号，不修改角色或数据范围。

在 `Resource::scope` 中使用 `openrust_admin::organization::same_department(Db::table("reports")?, "owner_id", actor)`，只查询所有者与当前用户至少共有一个部门的报表。没有任职时结果为空。岗位不授予操作权限，新增时仍需在 `creating` 中设置可信的所有者并校验任职资格。

## Excel 和 CSV 导入导出 {#excel}

资源列表可以选择「导出 CSV」，也可在导出地址追加 `format=csv`。省略格式时仍返回 XLSX。CSV 是带 UTF-8 BOM 的逗号分隔文件，文本以双引号包围。以公式标记开头的文本会增加单引号，避免被电子表格直接求值。部分软件会在重新保存时去掉保护。需要精确保留文本时使用 XLSX。

向同一个导入地址提交扩展名为 `.csv` 的 UTF-8 文件，可带 BOM。首行为可写字段名，最多 2 MiB、100 条记录，列数必须一致。包含逗号、换行或引号的字段用双引号包围，内部双引号写两次。空单元格按未提供处理。整数用十进制，布尔值用 `true`、`false`、`1` 或 `0`，集合用 JSON 数组。导入复用资源校验和整批事务。此处仅讲同步资源交换，成员目录仍使用 XLSX。

博客导入草稿需同时授予 `blog.article.create` 和 `blog.article.import`。论坛主题只开放导出。以下地址相对于后台 API 前缀。

1. 请求 `POST /blog-articles/import/template?format=csv` 下载仅含可写列名的模板。省略查询参数可下载 XLSX。列表导出可能包含只读列，导入请使用表单列名。
2. 将文件作为 multipart 字段 `file` 提交到 `POST /blog-articles/import/preview`，查看记录数 `data.total` 和失败列表 `data.failures`。每项只提供逻辑记录序号 `row`（从 2 开始）和字段名列表 `fields`（可能为空）。文件结构错误返回 422。预检准备数据但不写入草稿，校验钩子应避免副作用。
3. 核对后将文件再次提交到 `POST /blog-articles/import`。各步都核验两项权限。提交时会重新校验上传内容，关联检查、写入钩子或数据库约束仍可能拒绝整批写入。成功后每篇草稿从第 1 版开始。

预检有错误时，点击「下载错误清单」选择 CSV 或 XLSX。独立客户端可将同一文件再次作为 `file` 提交到 `POST /blog-articles/import/failures?format=csv`。省略格式时返回 XLSX。服务端重新核验创建和导入权限、字段访问权及文件内容，只输出 `row` 和 `fields` 两列。逻辑记录中的换行不另计一行。无错误时只有表头。清单不含单元格原值，也不写入草稿。

**后台导入博客草稿**

配置可由 Worker 直接消费的队列，例如 `QUEUE_CONNECTION=database`。让 Web 和 Worker 使用同一个数据库和可共享的私有上传盘。运行 `./artisan migrate --force` 创建回执表 `admin_transfers` 及队列批次表，再启动 `./artisan queue:work`。已有常驻进程需要重启。同步队列仍可直接导入，不能提交后台任务。

在博客文章列表选择文件，预检通过后勾选「后台执行」。打开「导入记录」查看本人的进度、取消排队任务或在修复权限和数据约束后重试。Worker 会重新验证账号、权限、文件摘要和每条记录。整个文件在同一事务内创建草稿，任一行失败则全部回滚。后台执行沿用同步导入的文件和行数限制。

会话客户端需具备查看列表、导入及创建权限。上传 `file` 到 `POST /blog-articles/import/queue`，202 返回 `id`、`batch` 和 `attempt`。通过 `GET /blog-articles/transfers` 每次读取最多 25 条本人的记录，下一页传 `before=末条编号`。将当前尝试编号（例如 `{"attempt":1}`）提交到 `POST /blog-articles/transfers/{id}/cancel` 或 `/retry`。取消返回 204，重试返回 202 并更新尝试编号。收到 409 时先刷新记录。所有写操作携带 CSRF 令牌。

后台任务最多允许领取三次。Worker 意外退出后，队列可在租约到期后重新投递。接手的 Worker 先核对回执，已完成的草稿不会再次创建。权限、文件或数据校验失败时需要人工处理。

成功后删除源文件。失败的文件自首次提交起可保留 24 小时，重试不延长时限。定时执行 `./artisan admin:transfers:prune` 清除到期文件，保留回执。自定义资源要同时设置 `IMPORT` 和 `QUEUED_IMPORT` 为 `true`，使用与回执相同的数据库连接，表单中不可包含密码字段。

### 后台导出与结果下载

在资源列表筛选后选择「后台导出 CSV」或「后台导出 XLSX」，再打开「导入导出任务」。这里仅显示本人仍有权限查看的任务，可按资源路径、方向、状态和提交时间筛选。等待中的任务可以取消，失败后可在保留期内重试。请启动队列 Worker，并让所有应用副本与 Worker 访问同一私有存储。

例如，请求 `POST /blog-articles/export/queue?format=csv&search=Alpha`，从 `GET /transfers?resource=blog-articles&direction=export` 获取回执，再通过 `POST /blog-articles/exports/{id}/download` 下载。每页最多 25 条，下一页用 `before` 指定上一页最后一个 ID。Worker 按执行时的数据和权限导出，最多 1000 行。执行与下载均需列表及导出权限。下载时重新核对可见列和筛选结果，变化时返回 409，请重新导出。结果自提交起保留 24 小时，过期返回 410。清理命令也会删除过期结果，已完成的回执仍保留。

使用 `admin,blog,forum` 构建并执行 `./artisan migrate`。博客需同时授予 `blog.article.view_any` 和 `blog.article.export`，论坛需同时授予 `forum.topic.view_any` 和 `forum.topic.export`。已有管理员可用 `./artisan admin:user 1` 同步权限（将 `1` 换成管理员编号）。在草稿或主题列表点击“导出 Excel”，或携带 CSRF 令牌和列表查询参数请求 `POST /blog-articles/export`、`POST /forum-topics/export`。每次下载重新核验作者和读取范围。工作簿只含列表列，不包含正文和作者编号。开启导出不会开放导入。

完整和纯 API 安装均已包含 Excel。在资源的 `impl Resource` 中按需加入 `const EXPORT: bool = true;` 或 `const IMPORT: bool = true;`，重新编译并授予对应权限。两个接口均需发送 CSRF 令牌。

以文章为例，`POST /articles/export?filter[status]=draft&sort=-title` 需要 `article.view_any` 和 `article.export`。响应是 XLSX 文件。导出沿用列表的数据范围、搜索、筛选、排序和 `grid()` 列，忽略分页。超过 1000 条时返回 422，请缩小范围。数字按文本写入，以保留长编号。

`POST /articles/import` 需要 `article.create` 和 `article.import`。提交 `multipart/form-data` 的 `file` 字段，使用不超过 2 MiB 的单工作表 XLSX，解压后最多 8 MiB。首行从 A1 开始连续填写 `form()` 的字段名，例如 `title` 和 `content`，后续最多 100 行。不要包含公式、只读列或空行。空表单不提供导入。每行沿用新增校验和 `creating`，整批在同一事务内新增，成功返回 201 和 `data.ids`。

## 工作台统计 {#dashboard}

数据概览中的操作分析使用当前账号可读的审计记录。按本地日期、本人或当前任职筛选，选择事件排行、每日趋势或来源，点击一行展开明细。时间按浏览器时区计算，结束日期包含当天。记录按编号倒序每次载入 20 条，比例、趋势和明细仅针对已载入的记录，点击「加载更多」继续。重置会清空筛选并重新读取。无记录的日期不补零。

`GET /audit` 要求 `admin.audit.view`。用 `module=login` 筛选来源。按当前任职筛选另需 `admin.organization.manage`，提供 `assignment=companies:1`、`departments:2` 或 `positions:3`。范围超过 1000 人时返回 422，请缩小范围。调岗后历史操作按新归属查询。

在「操作日志」中打开写入记录，可查看请求编号、HTTP 状态和已记录的目标。成功修改带版本号的资源后，可以对比新旧版本号。移入回收站和还原还会显示删除状态变化。表单仅列出提交过的可见列表字段名，不保存正文和密码值。失败请求保留状态，不记录已提交的变更。

启用 Excel 后，同时授予 `admin.audit.view` 和 `admin.audit.export` 才能导出当前筛选页。`POST /audit/export` 沿用 `GET /audit` 的筛选参数和游标，每次最多导出 20 条 CSV 记录，不含 IP、会话关联号和请求正文。通过 [Activitylog](./activitylog.md) 管理保留期限。例如 `./artisan activitylog:clean admin --days=90` 会删除超过 90 天的后台日志，运行前请确认保留要求。

在审计页打开「安全事件」。拥有 `admin.audit.view` 的安全员可以筛选拒绝访问、会话撤销、密码重置和权限变化。`GET /audit/risks?risk=reset&severity=high&state=open` 按编号倒序返回最多 20 项，用 `before` 继续翻页。核对原请求、主体、目标和时间后，再处理告警。

同时拥有 `admin.audit.respond` 时，向 `POST /audit/risks/{record}` 提交 `{"result":"acknowledged"}` 确认事件，再以 `verified`、`contained` 或 `false_positive` 记录核实正常、风险已控制或误报。确认和处置各自追加记录，保留原始事件。409 时刷新并核对处理人。处置结果用于留痕，实际强退或调整权限仍须执行对应操作。

启用 Admin 与 [Pail](../the-basics/logging.md#tailing-log-messages-using-pail) 后，用 `openrust_admin::register_page!` 在应用中注册 `openrust_admin::LogEvents`，并向运维账号授予 `admin.pages.log-events.view`。运行 `./artisan pail` 时，「运行日志」最多显示最近活动捕获中的 20 条完整记录，包含时间、级别、来源和有效的请求编号。日志正文与上下文留在捕获中。没有活动捕获时，页面会说明当前状态。

启用 [Pulse](./pulse.md) 后，工作台向通过 Pulse 授权的账号显示入口。开放指标访问前请配置 Pulse 的授权规则。

宿主编译了 OpenTelemetry 或 [New Relic](./new-relic.md) 后，可注册 `openrust_admin::TelemetryStatus`，并向运维账号授予 `admin.pages.telemetry-status.view`。「遥测状态」显示 OpenTelemetry 是否配置了追踪导出及当前进程的 New Relic 出口计数。送达结果请在收集端核对。可用框架生成的响应 `X-Request-Id` 查找追踪中的 `openrust.request.id` 属性。客户端提供的请求编号留在原请求流程中，指标维度不包含请求编号。

启用 [AI SDK](../ai/ai-sdk.md) 后，可注册 `openrust_admin::AiProviders` 并向运维账号授予 `admin.pages.ai-providers.view`。页面通过宿主的 AI 管理器解析具名文本模型，启用 Bedrock 时也会显示对应模型。业务调用继续走应用已有的 HTTP 或队列入口。

启用 [AI 网关](../ai/ai-sdk.md#model-gateway) 后，可注册 `openrust_admin::AiGatewayStatus` 并授予 `admin.pages.ai-gateway.view`。页面展示模型别名和上游顺序、分组限额，以及最近 20 次尝试的状态和 Token 用量。用量记录、输出配额、预算和计费按实际启用状态展示。网关配置和凭据继续由宿主管理。

启用 [Webhook Client](./webhook-client.md) 或 [Webhook Server](./webhook-server.md) 后，用 `openrust_admin::register_page!` 注册对应页面。在应用中实现 `WebhookScope`，指定记录范围和数据库连接。`INBOUND_PROFILES` 决定接收配置摘要展示哪些配置，`OUTBOUND_ENDPOINTS` 指定可暂停和恢复的端点。

- `WebhookReceipts<S>` 展示已验证请求的耗尽记录和处理尝试。
- `WebhookDeliveries<S>` 展示失败投递、结果待核对的尝试及已记录的 HTTP 状态码。
- `WebhookEndpoints<S>` 按页面显示的修订号暂停或恢复端点。收到 409 时先刷新页面再重试。

授予 `admin.pages.<page>.view` 可打开页面，授予 `admin.pages.<page>.submit` 可使用表单。默认页名为 `webhook-receipts`、`webhook-deliveries` 和 `webhook-endpoints`。申请人工重放时填写原因，由应用的重放策略授权，操作者来自登录账号。获准的重放由既有派发或恢复调度及队列 Worker 处理。结果不明时先向接收方核对，再决定是否申请重放。页面仅展示元数据，正文、目标 URL 和签名密钥留在原有存储中。

启用[支付扩展](./pay.md)后，可登记 `PayOrders<S>`，按业务记录对账、查询退款或提交已批准的退款。应用通过 `PayScope` 鉴权，并从业务记录取得商户、预期订单金额和具有稳定编号的已批准退款。表单使用这些服务端数据。金额冲突返回 409。渠道结果不明时，按原业务编号查询退款状态。订单与退款是否完成，以实际金额和状态为准。

启用 [Cashier](./billing.md) 后，可登记 `CashierBilling<S>`，查看指定业务主体的订阅和指定账单。应用通过 `CashierScope` 检查归属并提供计费配置和主体键。授权后可以向渠道核对已知订阅，并更新回调使用的同一份订阅记录。账单金额以货币最小单位展示。页面仅展示运维所需字段，支付凭据和账单下载地址留在原系统中。

按需使用 `openrust_admin::register_page!` 注册页面。授予 `admin.pages.pay-orders.view` 或 `admin.pages.cashier-billing.view` 可访问页面，相应的 `.submit` 权限用于提交表单。每次表单提交还会执行应用在范围钩子内定义的订单、退款和客户权限检查。支付和订阅回调继续使用既有验签处理器。

启用 [Web3](./web3.md) 后，可注册 `Web3Status<S>`，通过 `Web3Scope` 指定允许探测的具名连接。表单沿用框架的连接管理器核对链 ID，结果显示预期链 ID 和探测状态。

启用 [gRPC](../digging-deeper/grpc.md) 后，实现 `GrpcScope` 并注册 `GrpcStatus<S>`。每项 `GrpcCheck` 指定具名客户端和提供标准健康检查的服务。请求沿用应用已有的客户端拦截器和 TLS 配置，页面报告可服务、不可用、授权拒绝或超时状态。

`VanityStatus` 显示 `evm:wallet:vanity` 的登记状态。`TinkerStatus` 显示 `tinker` 的登记状态，并可通过 Tinker 的现有 Artisan 接口执行固定的 `inspire` 检查。交互工具仍通过终端使用。

按需使用 `openrust_admin::register_page!` 注册页面。授予 `admin.pages.<page>.view` 可打开页面，授予 `.submit` 可执行检查。默认页名为 `web3-status`、`grpc-status`、`evm-wallet-vanity` 和 `tinker-status`。

编译 [Inertia](../getting-started/frontend.md) 或 [MiniJinja](../the-basics/views.md#jinja-route-links) 后，可注册 `RenderingStatus<S>` 查看前端资源和视图状态。`RenderingScope::INERTIA_ENTRY` 指向应用的 Vite 入口，`RenderingScope::JINJA_VIEW` 指向接受空视图数据的专用诊断模板。页面显示默认首页和 SSR 配置、Vite 入口解析及模板渲染结果。页面仅展示渲染状态，模板输出仍由应用自己的视图提供。

授权 `admin.pages.rendering-status.view` 后可查看页面。Admin 随包提供的资源可与宿主前端同时使用。部署独立制品并启用 Inertia 首页时，随制品提供应用的 Vite 产物及 Inertia 根视图。

启用 Telescope、Activitylog 并配置 `TELESCOPE_ENABLED=true` 后，在审计页打开「异常日志」。读取摘要需要 `admin.audit.view` 和 `admin.exceptions.view`。关闭采集时列表返回 `enabled: false`。开启采集会存储诊断信息，请先配置访问控制和清理周期。

`GET /audit/exceptions?module=blog&class=PublishError` 按异常族分组，返回筛选范围内的次数、首末时间及最新样本。`created_from` 和 `created_before` 使用 Unix 秒，含起点、不含终点。用 `before` 继续翻页。`context.module`、`context.request_id` 和 `context.environment` 来自采集上下文，缺失时留空。

另授予 `admin.exceptions.trace` 可通过 `GET /audit/exceptions/{incident}/trace` 查看文件名、行号和最多 50 帧函数信息。不会返回绝对路径、参数或原始异常消息。另授予 `admin.exceptions.resolve` 可向 `POST /audit/exceptions/{incident}/resolve` 提交最新样本编号标记处理。收到 409 时刷新列表，核对是否已处理或出现了新样本。

首次打开工作台时，开站指引会列出有权访问的网站设置和用户管理入口。关闭后，当前浏览器按后台路径和账号记住选择。快捷入口优先显示收藏。最近登录使用本人活动记录，无需全站审计权限。具有 `admin.system.view` 权限时，`GET /dashboard` 还会返回 `data.versions.framework` 和 `data.versions.admin`。版本链接指向系统信息页。

资源计数、媒体、组织和最近操作分别加载。某项失败时可单独重试，其他卡片保持可用。顶部刷新会重新读取各项数据。个人待办只统计本人记录，团队任务可从待办卡片的「分配给我」进入。

工作台和数据概览可以切换已启用统计的资源。选择列表中带有 1～6 个选项的可筛选字段，用环形图或条形图查看分布。浏览器按后台路径和账号记住资源、字段及图形偏好。每个选项通过一次列表请求取得总数。百分比按这些选项的计数之和计算，未归类的记录不计入分母。点击图例进入相应筛选结果，点击总数则打开没有筛选条件的列表。

点击未读数进入仅显示未读消息的收件箱，或直接在工作台用勾选按钮标为已读。消息读取失败时可单独重试；图表请求失败不影响处理消息。

系统监控和开发工具分别检查以下只读权限。`GET /dashboard/system` 需要 `admin.system.view`，返回版本、操作系统、架构、路由和包数量、配置及路由缓存状态。`GET /dashboard/routes` 需要 `admin.routes.view`，只列出 HTTP 方法和路径模板。`GET /dashboard/packages` 需要 `admin.packages.view`，返回应用发现的包名及版本。独立前端从 `GET /me` 的 `abilities` 判断是否展示这些入口。

服务健康页每次刷新会重新探测数据库、缓存和队列。同步队列显示 `unconfigured`，独立服务访问失败显示 `error`，耗时超出 3 秒显示 `timeout`。当前页面保留最近一小时内至多 60 组样本，可按服务、状态和时段筛选响应时间。离开页面后清空。监控链接仅展示当前已登记且授权的入口，扩展页面仍独立鉴权。

系统信息页展示应用版本、环境类别、构建时是否启用调试断言、系统版本和运行时间。复制诊断信息仅包含这些字段、框架与后台版本、架构、路由数和扩展数。未识别的环境归为 `custom`，应用版本仅接受数字开头且最多 64 个字符的公开标识。扩展明细仍需独立授权。

缓存状态页通过 `GET /dashboard/cache` 检测默认仓储，显示存储名、状态、耗时和配置、路由缓存状态。仓储未提供命中率时显示“未采集”。在宿主 `admin` 配置中设置 `"cache_scopes": {"front-page": "blog:articles:front"}`，将公开别名关联到一个精确的逻辑键。别名由 1 至 64 个英文字母、数字、短横线或下划线组成。不要写入存储前缀或通配符。请为共享仓储的应用设置独立的 `CACHE_PREFIX`，修改配置后重新生成配置缓存并重启常驻进程。

仓储别名和配置中的驱动名不同时，页面会同时显示两者。独立客户端可读取 `data.configured_driver`，没有对应驱动配置时为 `null`。使用 DynamoDB 时，按[缓存指南](../digging-deeper/cache.md)配置缓存表和连接。探测只读取缓存键，不会将缓存表登记为 SQL 资源。状态为 `error` 或 `timeout` 时，检查表名、读取权限和网络。

默认没有已登记范围。查看需要 `admin.system.view`。失效操作还需要 `admin.cache.invalidate`，确认后发送 `POST /dashboard/cache/front-page/invalidate`，请求体为 `{}`。重复操作返回 204，未登记返回 404，附带自定义键或其他参数返回 422。只移除登记的缓存项，保留其他应用的缓存、配置缓存和路由缓存。启用操作审计时记录公开别名。

在 `"cache_locks": {"feed": "blog:feed:lock"}` 中单独登记只读锁。点击别名调用 `GET /dashboard/cache/feed/lock`，成功时只返回是否持锁。锁和可失效数据项必须使用不同的键。

同时启用后台和 `horizon`、`pulse` 或 `telescope` 时，`GET /dashboard` 的 `data.links` 提供工作台监控入口，每项含 `name` 和 `url`。后台检查命名路由及对应扩展的授权回调，检查失败时隐藏入口。打开链接时目标页面仍会执行自己的中间件。请配置同源监控路径，并让授权回调能在后台请求中判断当前用户。

在资源的 `impl Resource` 中添加 `const DASHBOARD_COUNT: bool = true;`，工作台就会显示该资源的记录数。点击卡片进入列表。`GET /dashboard` 的 `data.counts` 以资源路径为键。每个启用统计且拥有 `view_any` 权限的资源执行一次计数查询，沿用 `Operation::Index` 的数据范围，不附加页面筛选条件。

如果当前资源没有可绘制的统计字段且记录数为零，工作台会按当前 Schema 的创建权限显示新建入口，点击直接打开独立编辑页。只读账号仍可打开列表。树形资源和个人待办沿用各自的创建入口。

## 个人待办 {#personal-todos}

完整和纯 API 安装都会自动登记个人待办。运行 `./artisan migrate` 建立 `admin_todos`，用 `./artisan admin:user 1` 为实际管理员编号刷新权限。工作台支持快速添加、查看详情、完成与重新打开；从头像进入完整列表。`GET /menus` 的 `personal_tasks: true` 表示该入口支持待办卡片。配置 `admin.personal_todos` 为 `false` 可关闭自动登记。通过宏显式登记的同路径资源或页面优先。

如需沿用宿主待办，准备 `todos` 表：自增主键 `id`、整数 `owner_id`、`title`（160 字符）、允许空值的长文本 `content` 和字符串 `priority`、`status`。已有仅含标题的待办表可追加允许空值的 `content` 列。使用整数用户编号，在应用模块顶层登记 `openrust_admin::register_resource!(openrust_admin::PersonalTodos);`，按需授予 `todo.view_any`、`todo.view`、`todo.create`、`todo.update`、`todo.delete`。已有同路径资源时，请在原资源中加字段，不要重复登记。

从头像菜单进入待办，新增或编辑时可以写最多 20,000 字符的 Markdown 内容并预览。列表只显示摘要字段，查看详情可读正文。向 `POST /todos` 发送 `{"title":"复核选题","content":"- [ ] 确认日期","priority":"urgent","status":"pending"}`。优先级可选 `normal`、`urgent`，状态可选 `pending`、`done`。`PATCH /todos/1` 省略 `content` 会保留原文，传 `null` 可清空。归属由服务器设置，查询、统计和写入仅限本人。

用 `GET /todos?filter[priority]=urgent&filter[status]=pending` 查看本人的紧急未完成项，`search` 按标题搜索。工作台勾选后记录会移至「已完成」，切换到该列表取消勾选即可重开。两个账号即使角色相同，也不能读取、修改或删除彼此的待办，直接访问他人的编号返回 404。

## 系统公告 {#announcements}

在消息与协作中打开系统公告。授予 `admin.announcements.manage` 可管理本人撰写的公告，默认只能选择自己任职的部门。追加 `admin.announcements.all` 才可选择其他部门或全站。仅有全站范围权限不能管理公告。

1. 通过 `GET /announcements/departments` 选择部门。向 `POST /announcements` 保存草稿，例如 `{"title":"编辑提醒","content":"请核对封面","department_id":1,"pinned":true,"starts_at":0,"expires_at":2051222400}`。正文按纯文本显示。时间使用 Unix 秒，开始时间填零表示发布后立即显示。截止时间必填。全站使用部门编号零。
2. 在 `GET /announcements` 查看自己的草稿与历史。可按 `status`（`draft`、`published`、`withdrawn`）和生效时间 `from`（含）、`until`（不含）筛选。修改时向 `PATCH /announcements/1` 提交 `action=edit`、当前 `revision` 和完整的 `draft` 对象。
3. `GET /announcements/1/audience` 返回有后台准入且未停用的去重人数及最多十个样本。向同一公告的 PATCH 接口提交 `{"action":"publish","revision":1,"count":3}`，使用实际预览值。空受众禁止发布。修订或人数变化返回 409，请刷新并重新预览。实际名单在发布事务中确定，同人数的人员变动以发布时为准。
4. 成员从工作台或 `GET /me/announcements` 阅读。发布后新增成员不会补收，部门公告还要求当前在该部门任职。置顶优先，截止后不可见。工作台每 30 秒内刷新，也可手动刷新。用 `{"action":"withdraw","revision":2}` 撤回，下一次读取即隐藏，作者保留历史。撤回无法收回已读内容。

## 消息模板 {#message-templates}

给运营角色授予 `admin.messages.manage` 后，打开消息模板。每位作者按模板键、语言和渠道分别保存。语言标记按小写比较，`en` 和 `EN` 不能在同一渠道重复创建。标题和正文只替换声明的纯文本变量，参数中的大括号不会再次展开。

1. 向 `POST /message-templates` 提交 `{"code":"review","locale":"zh-Hans","channel":"database","draft":{"title":"审核提醒","body":"请检查 {{issue}}","variables":["issue"]}}`。变量名以小写字母开头，后面可用小写字母、数字和下划线，最多 64 个字符，最多 32 个不同变量。不使用变量时传空数组。
2. 向 `POST /message-templates/1/preview` 提交 `{"revision":1,"values":{"issue":"第十五期"}}`。漏传、多传、空值、标题换行或使用未声明变量均返回 422。确认后向同一模板的 `/test` 提交同样的数据，仅发给本人，每分钟最多三次。站内信可从收件箱查看。邮件和短信试发要求对应渠道已启用并具备该渠道设置的查看、修改权限。短信需绑定唯一号码和纯文本通道，不能借用登录验证码模板。真实外部渠道可能收费。
3. 通过 `GET /message-templates` 按 `locale`、`channel`（`database`、`mail`、`sms`）、`enabled`（0 或 1）筛选。向 `PATCH /message-templates/1` 发送 `{"action":"publish","revision":1}` 保存并启用新版本。编辑用 `action=edit`、完整的 `draft` 和当前修订号，启停用 `action=enable` 和布尔值 `enabled`。修改草稿不改已发布版本，旧修订冲突返回 409。用 `GET /message-templates/1/versions` 查看历史。

## 消息派发和发送记录 {#deliveries}

仅将 `admin.messages.dispatch` 授予可以面向全站后台账号发送消息的人员。先按[消息模板](#message-templates)发布自己的模板，再配置异步队列并运行 [Worker](../digging-deeper/queues.md)。试发和正式发送外部消息均可能收费，渠道设置需额外授权。

1. 在“发送消息”中选择已发布的语言版本，填写变量，按账号、部门或角色选人。部门按直接任职匹配。预览只统计能登录后台的不同账号，每批 1 至 100 人。可留空时间立即入队，或按浏览器本地时间预约未来 30 天内发送。
2. 核对人数、内容及渠道，可先试发给自己。五分钟内确认，同一确认单重复提交只返回原批次。名单或发布版本变化时重新预览。确认后修改模板不改已确认的内容。
3. 在“发送记录”按创建时间、模板键和状态筛选自己的记录。计划到期前可以整批取消。执行时重新检查发送权限、收件人范围和模板启停。只有明确未出站的失败项可按单条重试。提交中或结果不明时应核对渠道回执，不要新建相同批次。已受理不代表收件人已阅读。

接口以 `/api/admin/v1` 为前缀。向 `POST /deliveries/preview` 提交下例，向 `POST /deliveries/test` 试发或 `POST /deliveries` 确认时只提交响应中的 `{"ticket":"…"}`。请勿记录确认单或丢弃解密所需的应用密钥。

```json
{"template":1,"version":1,"values":{"issue":"15"},"audience":{"users":[2],"roles":[3]},"scheduled_at":0}
```

## 团队待办 {#team-tasks}

运行 `./artisan migrate` 创建 `admin_team_tasks`。用组织管理给派发人和负责人安排同一部门的任职，双方都要能进入后台。向主管角色授予 `admin.tasks.dispatch`。管理员可以用 `./artisan admin:user 1` 刷新自己的管理权限，请把 1 换成实际编号。

在「团队待办」选择「我派发的」，按姓名查找同部门成员，填写标题、正文、优先级和本地截止时间。主管只能查看本人派发的记录，可以按负责人、状态和逾期筛选。成员在「分配给我」中按派发人筛选并提交结果。改派后原负责人失去访问权限。双方不再同部门时记录保留，双方都无法继续访问。团队派发不会授予个人待办的访问权。

独立客户端使用以下会话接口。写请求需要 CSRF 令牌。

- `GET /team-tasks/members?name=Lin` 查找人选。向 `POST /team-tasks` 提交 `{"title":"复核文章","content":"检查引用","assignee_id":3,"priority":"urgent","due_at":2145916800}`。期限使用未来的 Unix 秒，优先级为 `normal` 或 `urgent`。
- `GET /team-tasks?assignee_id=3` 查看本人派发项，`GET /me/team-tasks?issuer_id=2` 查看分配给本人项。支持 `page` 和 `status`（`pending`、`done`、`revoked`、`overdue`）。
- 主管向 `PATCH /team-tasks/1` 提交 `{"action":"reassign","assignee_id":4,"revision":1}`。催办和撤销使用 `remind`、`revoke`，省略负责人。派发、改派和催办提交后会尝试发送不含任务内容的站内提醒，提醒投递失败不撤销已保存的任务。
- 负责人向 `PATCH /me/team-tasks/1` 提交 `{"action":"complete","revision":2,"result":"引用已确认"}`。只有待处理项可以操作。版本过期或状态冲突返回 409，刷新后再决定如何处理。

## 消息中心 {#notifications}

启用后台登录审计后，成功登录时会与该账号上一次成功登录比较。若两次都能识别的网络地址或设备平台发生变化，本人会在收件箱收到 `admin.login.changed`。可通过 `GET /notifications?type=admin.login.changed` 查看。首次登录、密码错误或还在等待二次验证时不提醒。通知不包含原始地址、浏览器标识或凭据。移动网络切换也可能触发提醒，登录环境仅用于提示，不参与授权。

两种安装模式都自动提供个人收件箱。`./artisan migrate` 复用已有的[数据库通知](../digging-deeper/notifications.md)迁移或 `notifications` 表，缺少时自动建表。回滚后台迁移会保留这张共享表。

让通知的 `via` 返回 `database` 渠道，在 `to_database` 的 `DatabaseMessage.data` 中提供字符串 `title` 和 `body`。导入 `use openrust::notifications::Notifiable;`，在请求或作业中调用 `openrust_admin::AdminRecipient(user_id).notify(&notice).await?`。`user_id` 为用户的 `i64` 编号。

业务模块可用 `AdminRecipient(user_id).route()` 获取框架的 `DatabaseRoute`，与后台共用一份站内信。只从已认证会话获取收件人，查询和标记已读都要限制通知类型。可参考[博客订阅](blog.md#notifications)。

运行 `./artisan admin:openapi` 生成会话客户端契约，包含收件箱和三项已读状态操作。启用 Activitylog 后也包含 `GET /me/activity` 和 `GET /audit`。消息筛选使用 UTC 日期，活动记录筛选使用 Unix 秒，记录时间返回毫秒。个人记录不接受账号参数，全局审计需要 `admin.audit.view`。个人令牌契约不包含以上操作。

`GET /notifications?page=1` 每页列出本人的 20 条后台消息，追加 `&unread=1` 只看未读。向 `/notifications/{uuid}/read` 发送 `PUT` 标为已读，发送 `DELETE` 恢复未读。两者均返回 204。

可组合查询 `GET /notifications?type=admin.bulk&created_from=2026-12-01&created_through=2026-12-31`。日期按 UTC 计算，含首尾两天。点标题查看全文和可选的 `sender` 文字。通知数据可带已登记的 `resource` 键，例如 `blog-articles`。列表按当前账号的权限返回资源键，详情只链接当前菜单可达的模块，目标接口再次鉴权。不会直接打开消息提供的网址。浏览器恢复联网后会刷新未读数和已打开的收件箱。全部已读覆盖本人的全部消息，包含筛选范围外的消息。

在消息中心点击「全部标为已读」，或向 `PUT /notifications/read` 发送空对象。操作覆盖本人所有分页中的后台未读消息，重复请求仍返回 204。其他接收人和宿主应用的消息不受影响。

## 附件管理 {#media}

### 使用个人头像 {#avatar}

在头像菜单的“个人资料”中点击“更换头像”，选择自己上传的图片。需要 `admin.media.view`，上传和裁剪另需 `admin.media.upload`。裁剪会生成 PNG 副本。核对预览再保存，顶栏和用户管理将显示新头像。移除只解除引用，原图和裁剪副本仍保留在媒体库。宿主管理个人资料时，此入口只读。

`GET /me/profile` 和用户目录在已设置时返回 `avatar_id`。向 `PUT /me/avatar` 提交 CSRF 令牌与 `{"original":null,"media_id":7}`，更换或移除时将 `original` 设为原编号，移除用 `media_id:null`。旧快照返回 409。本人或有 `admin.users.manage` 的用户通过 `GET /avatars/{user}/{record}` 读取当前头像的 PNG 缩略图。未登录、无权限或已替换的旧链接不能读取。头像引用不会公开发布原文件，在用文件禁止删除。按 `admin.api.avatar.update` 查询操作日志。

升级后运行 `./artisan migrate` 创建 `admin_media`，使用 `./artisan admin:user 1` 同步内置管理员权限，将 `1` 换成实际管理员编号。附件默认写入 `local` 磁盘的 `storage/app/private/admin/media`。请保持此目录私有，多副本部署需共享该目录。

授予 `admin.media.view` 后，可用 `GET /media?page=1` 每页列出 20 条附件，用 `GET /media/{id}` 下载。`admin.media.upload` 允许向 `POST /media` 提交 `multipart/form-data` 的 `file` 字段，默认支持不超过 5 MiB 的 JPEG、PNG、WebP 和 PDF，成功返回 201 和 `data.id`。`admin.media.delete` 允许调用 `DELETE /media/{id}`，成功返回 204。默认只能操作自己的附件，另授予 `admin.media.manage_all` 可跨账号操作。

媒体库支持按文件名、图片或 PDF、上传者编号及引用状态组合筛选。例：`GET /media?page=1&search=logo&type=image&user_id=2&usage=used`。`type` 接受 `image` 或 `pdf`，`usage` 接受 `used` 或 `unused`，`user_id` 是正整数。筛选先受原文件权限限制，再计算分页总数。引用状态仅统计登记在后台的媒体引用，未引用不代表其他业务没有使用。选择或拖放 1～20 个文件即可上传。后台逐个调用原上传接口并显示结果，重试仅提交失败项。每个文件分别校验权限、格式、大小和目标目录。

执行 `./artisan migrate` 后，新上传附件保存 `uploaded_at`（Unix 秒）。图片的 `width` 和 `height` 是文件头记录的像素尺寸，不按 EXIF 方向旋转。旧记录缺失的元数据、PDF 及无法识别的图片尺寸返回 `null`。媒体库按浏览器本地日期筛选，包含所选起止日。API 可单独或组合传入 `uploaded_from`（含）和 `uploaded_before`（不含），单位为 Unix 秒。例如 `GET /media?uploaded_from=1767225600&uploaded_before=1767312000` 查询 UTC 2026 年 1 月 1 日的上传记录。带日期条件时排除未知时间，区间为空或倒置返回 422。

媒体库和图片选择器通过 `GET /media/{id}/thumbnail` 按需生成最长边 192 像素的 PNG，保持比例且不放大。需要 `admin.media.view` 和原文件访问权。点击缩略图查看原图。

在媒体库选择「转换下载」，或请求 `GET /media/{id}/convert/{format}`。列表的 `conversions` 给出每个附件可选的扩展名。JPEG、PNG 和 WebP 图片支持 `jpg`、`png` 和 `webp`，编入 AVIF 时还可选 `avif`。转换沿用原件访问权，每分钟最多请求 10 次。下载副本不会覆盖原文件、创建附件或放宽上传格式。未启用的格式和不可见的文件返回 404，非图片或无法处理的内容返回 422。

点击“裁剪”，拖动选区或输入像素坐标，再点击“另存为 PNG”。独立客户端向 `POST /media/{id}/crop` 发送 `{"x":10,"y":20,"width":160,"height":90}`。原点是按 EXIF 方向摆正后的原图左上角。另需 `admin.media.upload`，并须允许 PNG 且输出不超过上传上限。成功返回 201 和 `data.id`，副本归当前用户，位于未归档目录，不继承原图引用。两种操作均使用框架 `image` 驱动，输入上限为 5 MiB、单边 8192 像素、总计 1600 万像素，宿主可进一步收紧。无法解码、超限、非图片或选区越界返回 422。

执行 `./artisan migrate` 后，可勾选文件批量删除。`DELETE /media` 接收 `{"ids":[1,2]}`，要求 1～100 个不重复的正整数。批删和清理均需要 `admin.media.view` 与 `admin.media.delete`。范围外或缺失的文件返回 404，仍有后台引用时返回 409，整批保留。

单删与批删先在事务内移除附件并登记磁盘清理，再删除实际文件。204 表示清理完成；202 的 `data.pending` 列出尚未清理的编号，此时附件已不可下载。修复存储问题后在媒体库点击“重试清理”，或用 `GET /media/cleanup` 获取当前可处理的前 100 个编号，向 `POST /media/cleanup` 提交 `{"ids":[2]}`。重试不接受存储路径。

执行 `./artisan migrate` 后，旧附件归入“未归档”。媒体库目录是按所有者划分的单层分类。移动不会修改存储路径、所有者、下载地址或已发布的图片。选择目录后上传可直接归档到自己的目录；勾选一项或多项后用“移动到”重新归档。

`GET /media/folders` 列出可见目录。`POST /media/folders` 和 `PUT /media/folders/{id}` 提交 `{"name":"Editorial"}` 新建和重命名。同一所有者不能重名。`DELETE /media/folders/{id}` 只允许删除空目录，否则返回 409。`GET /media?folder_id=3` 筛选目录，`POST /media?folder_id=3` 上传到本人的目录。省略编号时列表显示全部可见附件，上传默认未归档。

向 `POST /media/folders/3/move` 提交 `{"ids":[1,2]}`，每次 1～100 个不重复编号，目标 `0` 表示未归档。目录操作需要 `admin.media.view`；新增、重命名和移动另需 `admin.media.upload`，删除另需 `admin.media.delete`。`admin.media.manage_all` 可整理他人文件，但即使管理员也只能移入同一所有者的目录。编号不存在、越权或跨所有者归档返回 404，整批不生效。

在文件行点击“临时链接”，选择有效期后生成并复制。独立客户端向 `POST /media/{id}/link` 提交 `{"minutes":15}`（整数 1～60）。响应 `data.url` 为本站相对签名地址，`data.expires_at` 为 Unix 秒。请按原样访问该地址。链接不提供匿名访问：生成和下载均要求登录、`admin.media.view` 及当前文件可见性。签名无效或过期返回 403，文件删除或超出访问范围返回 404。移动目录不改变链接。

### 切换附件存储盘 {#media-disks}

媒体库的“磁盘”列显示附件所属盘。`GET /media?disk=s3&type=image` 可按磁盘组合筛选；`disk` 只允许 `local` 或 `s3`。仍按当前账号的媒体权限返回结果，不暴露实际存储路径。

“上传与存储”可为新上传和裁剪副本选择 `local` 或 `s3`。使用 S3 兼容私有桶前，在每个节点配置宿主的 `filesystems.disks.s3`，包括 `AWS_BUCKET`、`AWS_DEFAULT_REGION` 和凭据。按服务商要求设置 `AWS_ENDPOINT`、`AWS_USE_PATH_STYLE_ENDPOINT`。凭据由宿主管理，后台不接收或返回密钥。请在对象存储端禁止匿名访问；读写测试不检查桶策略。

`GET /settings/ui_uploads` 需要 `admin.settings.ui_uploads.view`。测试、保存和恢复还需 `admin.settings.ui_uploads.update`。以完整 `original` 和 `values`（例如 `{"disk":"s3","directory":"news","max_kib":1024,"pdf":false}`）调用 `POST /settings/ui_uploads/test`。测试写入、回读并删除临时文件，成功返回 204，不保存草稿。以相同请求体 `PATCH /settings/ui_uploads` 保存；保存和恢复时都会重新测试，失败返回 503 并保留旧设置。

升级时旧附件和待清理任务归入 `local`。切换后，下载、头像、缩略图、品牌图片和清理仍使用各文件的原盘。请保留原盘的目录、桶及访问权限。清理失败返回 202，恢复访问后按原编号重试。回滚磁盘迁移前先切回本地盘，迁移或删除远端附件并完成待处理的清理任务。

目录名限 1～48 位英文字母、数字、短横线或下划线。文件写入 `admin/{directory}/{user}`，不移动历史文件。上限为 1～5120 KiB，`jpeg`、`png`、`webp`、`pdf` 至少启用一种。具有上传权限的客户端用 `GET /media/policy` 获取 `extensions` 和 `max_kib`。

## 应用设置 {#settings}

应用的 `admin` 和 `admin-api` 默认启用 `settings`。`GET /settings/ui_brand` 需要 `admin.settings.ui_brand.view`；PATCH 另需 `admin.settings.ui_brand.update`。修改后台名称 `title` 和品牌色 `primary`（`#RRGGBB`）后刷新生效，个人选色优先。

在“后台外观”选择桌面默认布局 `layout`：`side`（默认左侧菜单）、`top`（顶部菜单）或 `mixed`（混合布局）。`watermark` 默认关闭，设为 `true` 后，登录工作区会重复显示当前账号编号，登录页不显示编号。水印只是视觉提示，不限制截图或导出。保存后刷新页面生效，窄屏仍使用抽屉导航。头像菜单中的个人布局按浏览器、后台路径和账号保存；选择“跟随全站”可清除覆盖，之后继续跟随管理员的调整。

预览会显示品牌色在浅色和暗色面板上的文字对比度。低于 4.5:1 时，页签文字使用调整后的颜色，已保存的品牌色不变。

要增加业务设置，按[数据库设置](settings.md)声明并注册 `SiteSettings`，再在同一模块添加以下代码。

```rust
use openrust_admin::{Field, FieldType, SettingsPage};

impl SettingsPage for SiteSettings {
    const LABEL: &'static str = "网站设置";
    const FIELDS: &'static [Field] = &[
        Field::new("title", "网站名称").writable("required|string|max:30"),
        Field::new("registration_enabled", "开放注册")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
}

openrust_admin::register_settings!(SiteSettings);
```

重新编译并迁移后，授予角色 `admin.settings.site.view` 查看设置，另授予 `admin.settings.site.update` 允许保存。只登记允许管理的文本、整数和布尔字段。登记加密字段会导致启动失败。

`GET /settings` 列出可见设置组。读取 `GET /settings/site` 后，将完整的 `data.values` 作为 `original`，把改动放入 `values`，向 `PATCH /settings/site` 提交。成功返回 204。设置已变更或锁定时返回 409，重新加载并核对后再保存。校验失败返回 422。

## 操作日志 {#audit}

启用 Activitylog 后，头像菜单里的“最近操作”通过 `GET /me/activity` 读取本人记录。`GET /me` 的 `personal_activity` 标明此入口是否可用。普通后台成员不需要全站审计权限。服务端固定登录人，传入 `actor` 返回 422。可用 `?module=blog-articles&status=200` 按模块和结果筛选，时间与翻页参数同操作日志。详情只在当前菜单可见时链接回模块，打开时重新检查权限。设备平台来自客户端自报，仅作提示，不保存完整浏览器标识。旧记录缺少平台或模块时不推断，按模块筛选时仅返回已标记的记录。

在「登录日志」中按账号、时间、HTTP 状态和登录渠道筛选。直接登录与从后台发起的宿主登录均可查询。例如 `GET /audit?event=admin.api.login&channel=password`。成功登录后打开详情，选择「同一会话」，查看这次登录关联的操作与退出。全局审计接口接受 `session_ref`，它是每次登录独立生成的随机关联号，不能用于登录。个人动态不公开也不接受此编号。未识别账号的失败尝试不关联会话。

`GET /audit?event=admin.api.login&actor=1` 按事件名和操作人编号筛选。两个参数均可省略，翻页时保留筛选条件。登录失败未识别操作人时，按编号查询不会返回该记录。

登录日志和操作日志支持按本地日期、HTTP 状态码和操作人组合筛选。例如 `GET /audit?event=admin.api.login&status=429&created_from=1767225600&created_before=1767312000` 查询 UTC 2026 年 1 月 1 日的登录限流记录。时间参数为 Unix 秒，含起点、不含终点，均可单独传入。`status` 为 100～599 的整数。翻页时保留筛选参数并传 `before` 记录编号。

同时具有 `admin.users.manage` 和 `admin.audit.view` 时，用户管理显示最近一次后台直接登录的时间和 IP。编辑用户后展开“登录日志”可翻页查看该账号的登录记录。`GET /roles/members` 的 `data.items[].last_login` 包含 `created_at`（Unix 毫秒）和 `ip`。无记录时为 `null`，无审计权限时省略此字段。数据来自 Activitylog 保留的登录事件，不代表当前在线状态。

登录审计的 `ip` 来自框架 `Request::get_client_ip()`，遵循宿主可信代理配置；旧记录或缺少连接地址时为 `null`。失败事件仍保留状态和来源地址，不按提交的标识关联用户。宿主登录和 Fortify 登录不经过此入口。

应用的 `admin` 和 `admin-api` 默认启用 [Activitylog](activitylog.md)，重编后运行 `./artisan migrate`。为需要查看日志的角色授予 `admin.audit.view`。已有管理员可再次运行 `./artisan admin:user 1` 同步新增权限，将 `1` 换成实际用户编号。

后台将经过审计中间件的写请求记录到 `admin` 日志组，包括后台直接登录、退出和业务动作。日志保存路由名、响应状态、已认证的用户编号和可用的目标编号，省略请求正文。宿主登录管线由应用记录。审计写入失败时框架报告异常，保留原请求结果。

在“操作日志”页面查看，或调用 `GET /audit`。`data.items` 按编号倒序返回最多 20 条记录，`created_at` 使用 Unix 毫秒时间戳。若 `data.next` 为 `42`，下一次请求 `GET /audit?before=42`。`null` 表示已到末页。

## 队列与调度 {#operations}

使用 SQS 时，队列页读取所选队列的近似消息数。具备权限的操作员可按原队列重试失败任务，并暂停、恢复 OpenRust Worker。连接配置见[队列驱动](../digging-deeper/queues.md)。启用 Horizon 后，只有通过宿主 Horizon 授权的成员才会看到面板入口。按部署应用的实际内存设置主进程与 Worker 上限。Redis 缓存可以与队列共享服务，各应用应使用各自的前缀，后台按登记的精确键执行失效。

系统监控使用 `GET /dashboard/queue` 和 `GET /dashboard/schedule`，分别需要 `admin.queue.view` 和 `admin.schedule.view`。追加 `/pause` 或 `/resume` 发送 POST，另需同组 `.control` 权限及 CSRF 令牌。同步连接无独立 Worker。调度暂停影响除 `even_when_paused()` 外的所有任务。

队列默认选中默认连接的默认队列。使用 `?connection=database&queue=mail&minutes=60` 选择 Worker 轮询发现的队列，或在 `admin.queues` 预先登记 `[["database","mail"]]`。暂停与恢复传同一对参数。趋势显示最近 15 或 60 分钟的处理与失败事件，空值表示没有采到事件。`POST /dashboard/queue/restart` 需要 `admin.workers.restart` 和查看权，通知所有连接的 Worker 完成当前作业后退出，需由进程管理器重新拉起。

运行 `./artisan admin:openapi` 导出失败任务与批次管理接口。客户端使用管理会话，写操作带 `X-CSRF-TOKEN`。这些全局操作只出现在会话契约中。查看权限为 `admin.failures.view`、`admin.batches.view`。执行操作还需要同组对应权限。

| 操作 | 请求 | 使用方式 |
| --- | --- | --- |
| 失败任务 | `GET /dashboard/failures?page=1` | 每页最多 50 项。用 `data.more` 判断是否继续读取 |
| 重试或删除失败项 | `POST /dashboard/failures/retry` 或 `POST /dashboard/failures/delete` | 提交 `{"ids":["job-id"]}`，使用 1 至 50 个互不重复的字符串编号，逐项核对 `data.items` |
| 批次 | `GET /dashboard/batches` | 每页最多 50 项，下一页用 `before` 传上一页末项编号 |
| 取消批次 | `POST /dashboard/batches/{batch}/cancel` | 成功返回 204。已完成或已取消返回 409 |
| 重试批次失败项 | `POST /dashboard/batches/{batch}/retry` | 没有可重试任务返回 409。结果 `queued` 仅表示已入队 |

从队列监控进入失败任务或批次时，页面会带上选中的连接和队列。查询在分页前执行。“筛选本页”只在已载入的结果中查找。批次查询必须同时填写 `connection` 和 `queue`，或同时留空。未显式指定投递目标的批次按当前默认连接和对应连接的默认队列归类。

失败任务支持按 `connection`、`queue`、`job` 精确匹配，可分别使用。界面的起止日期按浏览器本地日历计算，包含选中的结束日。API 使用 Unix 秒，包含 `failed_from`，不包含 `failed_before`。例如 `GET /dashboard/failures?connection=database&queue=default&job=blog.review`。

批次的 `progress` 按已处理数量计算。跟踪成员状态时，`succeeded` 仅统计成功任务，跳过的任务不计入成功。未跟踪时该字段为 `null`。导入提交人可以用任务中心的 `batch` 对照批次列表的 `id`。查看批次的权限不授予读取他人导入记录的权限。

`failed` 记录历史失败次数，`retryable` 表示当前还可重试的任务数。重试成功后前者可能仍大于零。后台批量审核在 Worker 开始处理前已取消时会跳过执行，原提交人收到取消回执。取消不会回滚已执行的作业。

需要人工触发的任务可写为 `schedule.command("inspire").hourly().allow_manual_run();`。先运行迁移。`POST /dashboard/schedule/{task}/run` 只接受空对象，需要查看权和 `admin.schedule.run`，仍检查环境、维护、暂停、过滤器及互斥锁。`GET /dashboard/schedule/{task}/history` 查看近 30 天的结果、耗时和脱敏失败原因。`GET /dashboard/system` 使用 `admin.system.view`，采样 CPU、内存、存储目录所在磁盘及数据库、缓存、队列的探测结果。

任务列表可按名称和最近一次结果筛选。没有近期记录的任务显示为暂无记录。

调度列表中的 `last` 只显示近 30 天的最后一次执行。历史页按记录编号倒序，每页最多 50 条。将上一页最后一条的正整数编号作为 `before` 继续读取。互斥或策略阻止执行时返回 409。手动触发不会更新调度器心跳。

队列的 `paused` 表示实际暂停状态，`global_paused` 和 `queue_paused` 分别表示全局与本队列标记。恢复本队列不会解除全局暂停。`sizes.oldest_pending_seconds` 表示最早待领取任务自创建以来的秒数，没有任务或驱动不支持时为空。

开启自动刷新后，可见页面每 15 秒更新。`heartbeat` 记录常驻 Worker 最近一次进入轮询的时间（60 秒内为近期）或 `schedule:run` 最近完成时间（150 秒内为近期）、退出码和耗时。退出码属于调度命令，不能代表每项任务的结果。记录在默认缓存保留 24 小时；Web、Worker 和调度进程需要共享缓存及命名空间。`--once` 不产生常驻轮询记录。长任务或长轮询可能让记录过期，近期活动也不能证明进程此刻在线。

`./artisan schedule:list --status-json` 显示暂停状态和计划时间，省略命令参数。各进程须共享缓存及命名空间。暂停状态不代表进程在线，仍需部署 `queue:work` 和 `schedule:work` 或定时执行 `schedule:run`。

## 业务模块 {#business-modules}

按需安装业务模块。使用指南见[CMS 模型、草稿与栏目](cms.md)、[博客](blog.md)、[论坛](forum.md)。

### 动作表单与权限 {#action-forms}

每次打开动作表单，都按新增记录和子项的规则填入初值。`.initial_option("local")` 选中可用选项，`.checkbox()` 初始为 `false`。取消后不会保留刚才的输入。`.only_when_required()` 隐藏已填写的字段时，提交值变为 `null`。直接调用 API 要自行传入必填参数，包括必填复选框的 `false`。

二次开发时，将改写完整表单的动作名列入 `Resource::EDIT_ACTIONS`。除了动作授权，框架还会核对更新权限、更新范围和可写表单字段的读写授权。动作内仍由模块负责业务校验和修订写入。动作及其参数使用模块翻译前缀下的 `actions.restore.label` 和 `actions.restore.fields.source_revision`。

## 个人中心 {#profile}

设备管理沿用[内置登录配置](#login-methods)。逐台退出使用[按条件删除数据库会话](../the-basics/session.md#conditional-session-removal)，批量退出使用[使其他设备的会话失效](../security/authentication.md#invalidating-sessions-on-other-devices)。

使用原生数据库会话时，可从头像菜单的“登录设备”逐台退出。在目标卡片上点“退出此设备”，输入当前账号密码确认。当前设备及其他未选中的设备保持登录。与其他 Guard 共用的会话不提供单独退出按钮。

独立客户端从 `GET /me/devices` 读取目标项的 `device`，向 `DELETE /me/devices` 提交 `{"device":"返回的设备标识","current_password":"…"}` 和 CSRF 令牌。标识仅对获取列表的当前会话有效，不是会话 ID。成功返回 204，密码或格式错误返回 422，目标已失效、标识不匹配或不支持逐台退出时返回 404。出现 404 请刷新列表。此操作结束选中的数据库会话，不撤销独立 API 令牌或宿主签发的记住登录凭据。

点击右上角头像，分别选择“个人资料”或“修改密码”。登录后读取 `GET /session` 的 `data.password_update`。值为 `me/password` 时，向管理 API 的 `PUT /me/password` 提交 `current_password`、`password` 和 `password_confirmation`。新密码须与当前密码不同，默认至少 6 个字符且不超过 72 字节。成功返回 204，当前会话失效，请重新登录。若返回以 `/` 开头的同源路径，请使用宿主的 `user-password.update` 路由并遵循其验证流程。值为空时隐藏修改密码入口。

使用内置改密入口时，点右上角头像 → 登录设备。`GET /me/devices` 仅返回本人信息，`items` 首项是当前请求的 IP 和浏览器标识（`agent`）。原生数据库会话下 `listed=true`，其余记录按最近活动时间 `last_activity`（Unix 秒）降序排列，逐条验证 Guard 身份及凭据指纹。其他驱动 `listed=false`，只能查看当前设备，仍可退出其他设备。浏览器标识由客户端提供，不能作为身份凭证。

使用内置改密入口时，可在同一页选择“退出其他设备”。向 `DELETE /me/other-sessions` 提交 JSON `{"current_password":"…"}`，密码错误返回 422，成功返回 204 并保留当前会话。后台通过 `auth.session` 拒绝旧凭据指纹。使用默认骨架的 `with_auth` 会话配置，或在登录前启用 `auth.session_fingerprint_on_login`，以覆盖登录后尚未访问后台的设备。此操作不撤销 API 令牌，也不保证物理删除会话文件。

从页头打开个人中心，查看本人的编号、姓名、邮箱、角色和当前权限。默认 `users` 会话可通过 `GET /me/profile` 读取资料，通过 `GET /me` 查询有效权限。`editable` 为 `true` 时，可向 `PATCH /me/profile` 提交 `{"name":"林编辑"}`，成功返回 204。姓名最多 100 个字符。启用 Fortify 或注册 `user-profile-information.update` 路由后，资料在后台只读，请通过应用修改。

个人资料只显示本人已配置的登录标识。将 `username`、`phone` 加入 `admin.login_fields` 前请准备对应的用户表字段。`PATCH /me/profile` 只允许修改姓名。若资料由宿主管理并提供 `user.profile` 页面，可通过响应中的 `profile_url` 前往修改。

用户模型提供当前邮箱的验证状态时，`email_verified` 表示该邮箱是否已验证。启用用户套件的邮箱验证后，在宿主页更换邮箱，返回个人资料即可通过 `verification_url` 进入验证页。请点击发到新地址的链接，旧邮箱链接无法完成验证。验证后重新打开个人资料，确认新地址已验证。没有对应页面时省略链接。

## 只读查看表结构 {#schema-browser}

仅在 `APP_ENV=local` 下向拥有 `admin.schema.view` 的成员开放。应用的 `config/admin.rs` 在原有设置中加入 `schema_tables`，默认没有可浏览的表。只登记允许开发者查看列名、默认值、注释、索引和外键的表。避免登记含有敏感默认值或注释的表。

```json
{
    "schema_tables": {
        "blog": { "table": "blog_articles" },
        "tags": { "connection": "pgsql", "table": "blog_tags" }
    }
}
```

打开「数据表结构」，按连接和表名选择目标，在字段框内筛选列名。接口 `GET dashboard/schema` 列出登记项，`GET dashboard/schema/blog` 返回结构。两者都使用管理 API 前缀，不接受 SQL、连接或表名查询参数，不返回业务行。外键目标未在同一连接登记时隐藏引用表。修改登记后重新生成已有的配置缓存并重启常驻进程。

在默认连接的登记项中写入实际存在的模型名 `model` 和可选的模块名 `module`，拥有 `admin.generator.view` 的开发者即可带入[生成器](#generate)。跳转只预填表单，预览仍按真实模型校验，需要手动执行命令才会写入源码。

## 生成管理资源 {#generate}

使用 `--module` 时，生成器把模块名和模型名转成蛇形命名，用点号连接为权限前缀。例如 `Blog` 和 `Forum` 中的 `Report` 分别得到 `blog.report` 和 `forum.report`。应用自身的模型仍使用单独的模型名。资源路径默认取表名，两个模块也要使用不同的路径。若映射到同一张表，请手写资源并分别限定可见数据。

资源与页面共用路径空间。不要占用后台内置路径，例如 `branding`、`avatars`、`maintenance` 和 `pages`。两个资源不能共用 `ABILITY`。遇到注册冲突时，先修正声明和对应授权，再重新编译并重启服务。

假设 `app/models/article.rs` 已声明 `Article`，应用已编译并完成迁移。先用 `./artisan model:show Article --json` 核对模型，再执行 `./artisan make:admin-resource Article --generate`。命令在 `app/admin/resources/article_resource.rs` 创建 `ArticleResource`，登记模块和资源。已有文件会保留。省略 `--generate` 时只生成编号字段。

在第三方模块中，先编译 Product 模型并运行 Shop 迁移，再执行 `./artisan make:admin-resource Product --module=Shop --generate`。编辑 `modules/shop/src/admin/resources/product_resource.rs`，让 `scope` 按所有者筛选并声明 `OWNER_COLUMN`。通过 `before_validate` 去掉商品名首尾空白，用 `before_save` 拒绝负库存。在模块中注册带 `DASHBOARD_ORDER` 的 `Page`，库存提醒计数沿用列表的所有者范围，提醒页面单独授权。重新编译并重启应用。重复生成会拒绝覆盖定制文件。

生成器支持默认连接、使用自增 `id` 的顶层模型。带全局作用域或软删除的模型需要手写资源。生成器比对模型和表结构，跳过隐藏字段、常见凭据和无法识别的类型。可写字段来自 `fillable`，以 `_id` 结尾的列、数据库外键（包括复合外键的每一列）和状态默认只读。未声明约束的关联请手动核对，按授权范围配置关系选择。检查 `FIELDS` 和验证规则，按业务调整 `scope()` 和 `creating()`。生成的 `scope()` 默认返回 403。实现业务范围后再授权。若确实允许有相应操作权限的账号访问全表，可在生成时显式加 `--global`。空表单会关闭新增和更新，删除权限单独控制。

生成前可执行 `./artisan model:show Article --json`。如果 `connection` 或 `deleted_at` 有值，或者 `global_scopes` 非空，请手写 `Resource::scope`，核对查询连接、行级范围和已删除记录的处理方式。预览和 `--global` 同样拒绝自动生成，已有文件保持不变。

重新编译应用后，运行 `./artisan admin:openapi` 检查 `/articles`，再给角色分配需要的 `article.*` 权限。生成文件通过 `openrust_admin::register_resource!` 登记一次。停用后台后，应用会跳过该模块。

先用 `./artisan make:admin-resource Article --generate --exclude=author_id,status --dry-run` 核对将要登记的文件和候选源码。`--exclude` 可以重复，不能排除主键或传入不存在的列。适合显示的短列注释会作为标签，可空列允许传 `null`。

在本地开发环境启用 Admin，设置 `APP_ENV=local` 并授予 `admin.generator.view`。进入「开发工具 → CRUD 生成器」，输入顶层模型名，可选填业务模块名，然后预览。需要已编译的模型、迁移完成的表和本地源码。核对可生成的列、默认连接与表名、具名关联、权限前缀、待登记文件和首处差异行。调整排除字段或搜索列后重新预览。清空搜索列会关闭搜索。

浏览器可以下载候选 `.rs` 文件或复制 CLI 命令。预览不会写入源码目录，也不会返回已有定制代码。仅下载文件不会登记模块。建议先给复制的命令加上 `--dry-run` 核对，再在本地执行。授予业务权限前请补齐授权范围与关联逻辑。网页不提供 `--global`，离开 `local` 环境后预览接口不可用。纯 API 模式在后台 API 前缀下，携带登录会话与 CSRF 令牌向 `dashboard/generator` 发送 POST 请求，正文如 `{"model":"Article","exclude":["status"],"search":["title"]}`。命令行用 `./artisan make:admin-resource Article --generate --dry-run --json` 取得结构化预览。

使用 `--generate` 时，生成器默认搜索保留下来的 `title` 和 `name` 文本列。用 `--search=title,content` 替换默认列，或用 `--no-search` 关闭搜索。`--search` 可重复传入。重复列、隐藏列、排除列、未生成的列和非文本列会在写入文件前报错。定制 `grid()` 时同步核对 `SEARCH`，所有搜索列都要包含在表格中。

`--generate` 和 `--global` 都会检查实际表结构。主键必须是单列自增整数 `id`。复合主键不能仅凭其中的 `id` 定位一条记录，开放行操作前请单独设计唯一记录标识。两个选项都不传时生成默认拒绝访问的骨架，需要自行实现 `scope`。

去掉 `--dry-run` 才写入。目标已存在时，预览报告内容相同或首次差异所在行，不输出原文件。实际生成拒绝覆盖，请将需要的字段手动合并到定制资源。

### 生成页面、工作台区块与动作 {#generate-components}

应用和业务模块都可以使用以下命令。使用单个 PascalCase 名称，可带或省略末尾的 Page、Widget、Action。

```sh
./artisan make:admin-page Warehouse
./artisan make:admin-widget Restock --module=Shop
./artisan make:admin-action Approve --module=Shop --dry-run
```

第一条在应用的 `app/admin/pages/` 生成页面。模块的页面、区块与动作分别放在 `modules/shop/src/admin/{pages,widgets,actions}/`。页面和区块复用 `Page::blocks`。按当前请求限定数据范围，编译后分别授予 `admin.pages.warehouse-page.view` 和 `admin.pages.restock-widget.view`。区块默认顺序为 100，可调整 `DASHBOARD_ORDER`。

预览无冲突后去掉 `--dry-run`。动作模板默认拒绝执行。实现业务逻辑后，在 Shop 的目标资源中显式加入下面的动作，保留其他已有动作。重新编译并按需授予该资源的 `approve` 权限。应用内的路径从 `crate::app::admin` 开始。

```rust
const ACTIONS: &'static [openrust_admin::Action] = &[
    crate::admin::actions::approve_action::ACTION,
];
```

### 资源写入钩子 {#write-hooks}

在 `impl Resource` 中只实现需要的步骤。普通创建、局部更新和 Excel 导入先检查表单字段和字段权限，再按表单顺序把本次提交的字段逐个交给 `before_validate`。只能修改当前值，修改后仍要通过规则和字典校验。例如博客会去掉标题两端空白。

```rust
fn before_validate(_: &Value, _: Operation, field: &'static Field, value: &mut Value) -> Result<(), HttpError> {
    if field.name == "title" && let Some(title) = value.as_str() {
        *value = Value::String(title.trim().to_owned());
    }
    Ok(())
}
```

写入使用资源连接的事务。创建时 `creating` 可补充服务端初始值，框架最后设置所有者。异步 `before_save(actor, id, input)` 收到只读的已验证输入，新增时编号为 `None`。修改与删除会在范围内重新查找并锁定记录。异步 `before_delete(actor, id)` 可以拒绝删除。

若多个记录需要协调加锁顺序，可实现异步 `Resource::before_update_lock(actor, input)`。单条更新时，它在事务内接收已验证的输入，先于目标行锁和版本检查。此时尚未确认目标行权限，请只锁定当前账号范围内的共用资源。返回错误会回滚，创建、删除和未提供更新内容的动作会跳过该钩子。参见 [CMS 关联](cms.md#relations)。

同步编辑动作可在异步 `Resource::action_patch(actor, id, action, parameters)` 中从当前账号可读的不可变快照构造更新字段。事务前返回 `Ok(Some(json))` 会复用字段校验和更新锁。通过范围、版本检查和 `before_action` 后，在动作处理器之前保存关联和子行。处理器报错会一起回滚。默认 `Ok(None)` 沿用动作自己的处理逻辑。树资源不支持返回更新字段。参见 [CMS 草稿恢复](cms.md#restore)。

同步批量编辑同时声明 `EDIT_ACTIONS` 和 `BULK_ACTIONS`。框架按主键顺序逐条请求更新字段，在一个事务里保存。回调只构造数据，避免在事务前发送通知。 [批量移动分类](blog.md#move-category)

覆盖 `Resource::insert_error(error: openrust::database::DatabaseError) -> openrust::http::HttpError` 可以转换主表插入失败时的数据库错误。默认保留原错误。CMS 模型在并发创建触发唯一约束时返回 409。该钩子不拦截验证、更新或子表写入，事务仍会回滚，包括同次导入的前面各行。不要向客户端返回数据库错误原文。

异步 `after_write(&Change, &mut openrust::database::Transaction)` 在事务内执行，可用同一连接写入修订或可靠任务记录。返回错误时整次写入回滚，包括同次导入的其他记录。最外层事务成功提交后，异步 `after_commit(Change)` 按写入顺序运行。通过 `openrust_admin::Change` 读取 `actor`、`id` 和 `operation`。此回调适合本地刷新，进程中断后不会自动补跑。树形资源使用相同的写入钩子。自定义动作由框架另外开启事务。

模块可在 Provider 的 `boot` 中用 `openrust::support::facades::Event::listen` 订阅 `openrust_admin::ResourceChanged::NAME`，传入监听器和 `openrust::events::Delivery::Sync`。在监听器中用 `event.downcast_ref::<openrust_admin::ResourceChanged>()` 取出事件。先按 `resource` 匹配资源路径（如 `blog-articles`），再读 `change.actor`、`change.id` 和 `change.operation`。重新查询业务数据时仍需校验权限。

每条变更的 `after_commit` 完成后才派发该事件。回滚时不派发。监听器返回错误时框架报告异常，已提交的请求仍然成功。进程中断不会补发，耗时操作会延长请求。必须可靠执行的任务请在事务内记录，并让消费者支持幂等重试。

行操作和批量操作也会调用写入钩子。所有目标通过范围、状态和版本检查后，Admin 按编号顺序调用 `before_action(actor, id, action, values)`，传入已验证的参数。任一条拒绝时，所有处理器都不会启动。每条处理器成功后，事务内的 `after_write` 收到 `Operation::Action(name)`。后续写入失败时整批回滚，`after_commit` 不会执行。提交成功后，回调按写入顺序执行。

请勿在校验或事务钩子中触发外部副作用。同一份修订只记录一次。例如博客的 `restore` 在处理器中保存来源版本，通用修订钩子会跳过这个动作。

在资源中实现 `Resource::display`，可为列表和详情中的可读列定制纯文本。回调只收到字段定义和该列的非空值。返回 `None` 沿用内置格式。响应保留原字段，将自定义文字放入 `$display`。保存时请省略这个只读属性。搜索、排序、编辑和导出仍用原值。请勿在逐行回调中查询数据库。

```rust
fn display(field: &openrust_admin::Field, value: &serde_json::Value) -> Option<String> {
    (field.name == "pieces").then(|| format!("× {value}"))
}
```

启用 Activitylog 后，详情请求加 `?blocks=1` 可同时读取业务区块和最近操作。只有能查看当前记录且拥有 `admin.audit.view` 的账号才会收到 `history`。按从新到旧顺序返回最多 20 条成功请求，显示事件、时间、操作者编号、状态和可选动作名。批量操作共用一条日志，不展示同批其他编号。HTTP 202 只表示已提交，执行结果请查批次回执。失败尝试请查看操作日志。

### 在受信任的进程中迁移资源 {#owned-transfer}

`openrust_admin::transfer::export_owned::<R>(actor, id).await` 按指定账号读取本人的可再次创建表单，排除记录编号和子项编号。需要声明归属、启用导出并具备完整读取范围。`openrust_admin::transfer::import_owned::<R>(tx, actor, data).await` 返回新增编号，沿用资源导入与创建权限、表单校验、关联写入和事务钩子。请在资源连接的 `tx.scope` 中调用，失败回滚，成功后提交。只允许受信任的命令或作业指定账号，不能直接使用外部请求提供的身份。可参考[博客迁入](blog.md#archive)。

### 在资源事务内登记任务 {#durable-resource-jobs}

在资源的 `impl Resource` 中借用当前事务，把文章编号交给同库的数据库队列。保留已有钩子中的修订记录等逻辑。业务写入与任务一起提交，任一步失败都会回滚。

```rust
async fn after_write(
    change: &openrust_admin::Change,
    tx: &mut openrust::database::Transaction,
) -> Result<(), openrust::http::HttpError> {
    use openrust::{queue::{DispatchOptions, Payload}, support::facades::Queue};

    if change.operation == openrust_admin::Operation::Create {
        Queue::manager()?
            .dispatch_in_database_transaction(
                Payload::new("articles.index", change.id)?,
                DispatchOptions {
                    connection: Some("database".into()),
                    queue: Some("indexing".into()),
                    ..Default::default()
                },
                tx,
            )
            .await?;
    }
    Ok(())
}
```

在 Provider 的 `boot` 中用 `Queue::register` 注册名为 `articles.index` 的处理器。用 `./artisan queue:work database --queue=indexing` 消费。处理器应复核文章状态，按业务键幂等写入。失败后用 `./artisan queue:failed` 查看记录，排除原因再执行 `./artisan queue:retry <uuid>`。此方法要求数据库队列与业务表在同一连接，传入其他驱动会报错。跨库或外部队列请使用[事务发件箱](../digging-deeper/queues.md#transactional-outbox)。

## 显示关联字段 {#relations}

博客草稿和论坛主题使用这项只读关联。列表、详情和导出展示有权限查看的作者姓名。新建和更新时传入 `author` 或 `author_id` 都会返回 422。用户改名后，下次读取即显示新姓名，文章和主题的版本号保持不变。

要在列表和详情中显示作者姓名，把 `FIELDS` 中的 `author_id` 换成 `Field::new("author", "作者")`，然后在 `impl Resource` 中声明关联。下面的示例只允许查看自己的姓名。

```rust
const BELONGS_TO: &'static [openrust_admin::BelongsTo] = &[openrust_admin::BelongsTo {
    field: "author",
    foreign_key: "author_id",
    display: "name",
    scope: |actor| Ok(Db::table("users")?.r#where("id", "=", actor.as_i64().ok_or_else(|| openrust::abort(403))?)),
}];
```

每个关联按页收集整数外键，去重后查询一次。作者不存在或不可见时，`author` 为 `null`，文章仍会显示。关联字段只读，不支持搜索、排序或筛选。按应用权限调整关联的 `scope`。

## 按权限选择分类和标签 {#relation-selects}

执行 `./artisan module:migrate Blog --force` 后，给作者授予博客分类、博客标签的查看列表权限。先在对应菜单新建分类和标签，再打开草稿。分类可分层管理，文章选一个分类，标签可搜索并多选。以下代码位于 `modules/blog/src/admin/resources/articles.rs` 的 `Resource` 实现内。

```rust
const SELECTS: &'static [openrust_admin::RelationSelect] = &[
    openrust_admin::RelationSelect::new::<super::categories::Categories>(
        "category_id", "分类", "name", openrust_admin::Link::BelongsTo,
    ).filterable(),
    openrust_admin::RelationSelect::new::<super::tags::Tags>(
        "tag_ids", "标签", "name",
        openrust_admin::Link::BelongsToMany {
            table: "blog_article_tag", parent: "article_id", related: "tag_id", max: 12,
        },
    ).filterable(),
    openrust_admin::RelationSelect::media(
        "cover_id", "封面", openrust_admin::MediaKind::Image, 1,
    ).thumbnail(),
    openrust_admin::RelationSelect::media(
        "attachment_ids", "附件", openrust_admin::MediaKind::File, 8,
    ),
];
```

对单图或头像调用 `.thumbnail()`，在普通分页列表和回收站预览。每列批量读取当前页引用和本人可见的媒体。没有授权或图片时省略编号。文件、多选和树表不支持此选项。

两个单选关联联动时，先登记上级，再对第二个 `BelongsTo` 选择器调用 `.depends_on("category_id", "parent_id")`。当前记录的两个关联列使用允许为空的整数编号。第二个参数是候选资源列表中公开的整数列。例如先选分类，再只列出该分类的直接子类。下级候选接口传 `?source=42`，搜索、分页、表格选择与按编号查找都受同一条件约束。表单更换上级会清空下级。

写入事务内重新核对配对关系。PATCH 可只传一个字段，但最终组合必须有效。改上级时，可传 `null` 清空下级，或同时传匹配的下级。客户端不能指定列名。当前支持一级联动，下级不单独用作列表筛选。

用 `RelationSelect::media` 关联媒体库中的图片 `MediaKind::Image`、圆形单头像 `Avatar` 或文件 `File`。上例中，接口用一个编号或 `null` 表示 `cover_id`，用最多八个不重复的编号表示 `attachment_ids`，按编号升序返回。上限为 1 时单选，2 至 100 时多选。关联保存在媒体引用表中，文章表无需新增列。资源路径与字段名合计最多 76 个字符，使用后请保持稳定。

发布文件时，在保存事务中用 `RelationSelect::media_snapshot::<R>` 记录作者的文件编号和名称。审核时锁定内容，在同一事务用 `sync_publication::<R>` 同步线上引用，撤稿传空集合。公开控制器须先校验内容可见性、当前修订和获批的文件编号，再以原作者编号调用 `download_published::<R>`。参见 [CMS 下载](./cms.md#downloads)。

[论坛附件](./forum.md#attachments)直接使用当前记录。对自定义写入，先授权业务操作和媒体选择，再在新建记录的同一事务内调用文件选择器的 `attach_files::<R>`。按已授权的记录和作者编号对调用 `linked_files::<R>`，一次最多 100 条记录。下载时重新检查业务权限后调用 `download_linked::<R>`。有独立草稿和已发布版本的资源仍应使用发布快照。

图库使用 `MediaKind::Image`，通过 `RelationSelect::published_image::<R>` 返回最长边不超过 1024 像素的 PNG。它与文件下载分开授权，同样需要先校验公开修订。参见 [CMS 产品图库](./cms.md#catalog)。

授予 `admin.media.view` 后可选用本人的文件。新增上传还需要 `admin.media.upload`。上传后文件立即进入私有媒体库，取消草稿也会保留。保存草稿时在同一事务内更新引用，移入回收站仍保留引用。解除关联或彻底删除草稿只释放相应引用，文件仍在媒体库里。仅被草稿引用的图片不能通过公开品牌地址访问。若选用已公开的品牌图片，它仍然公开。

对于声明了 `Tree` 的目标资源，分类选择器按层级加载。`GET /blog-articles/options/category_id?parent=0` 取根节点，将 `parent` 换成已授权分类的编号可取下一层。点击名称选择当前分类，点右侧箭头展开下级，通过路径返回上级。`has_children` 只计可见子项。输入关键词可跨层搜索。独立客户端省略 `parent` 时仍是平铺分页，带上它时 `search` 只过滤当前层。父项不存在或不可见返回 404，向普通标签传入 `parent` 返回 422。

独立客户端可用 `GET /blog-articles/options/tag_ids?search=Rust&page=1&per_page=20` 获取 `data` 中的 `id`、`label` 及 `meta` 分页。编辑选项要求文章列表和新增或更新权限。详情的 `related` 给出已选项名称。没有目标列表权限或已选项超出可见范围时，详情省略整组编号和名称，编辑时不要补空值。

为非树表的关联选择器调用 `.filterable()`，每个关联可按一个目标编号筛选。用 `GET /blog-articles?related[category_id]=2&related[tag_ids]=5` 查找直接属于分类 2 且含标签 5 的文章。列表、回收站和导出同时应用两项条件与当前账号的数据范围。目标不存在或不可见时没有匹配记录。未开放、不可读的关联或非法编号返回 422。筛选候选使用 `GET /blog-articles/options/tag_ids?filter=1&id=5`，省略 `id` 可分页浏览。要求有两个资源的列表权限和关联读取权限，无需授予编辑权限。

当多对多关系只能由单独的业务动作维护时，用 `.filter_only()` 代替 `.filterable()`。它只提供候选和筛选条件。普通表单不能写入这项关系，删除主记录也不会自动解绑，业务模块需要自行处理关联约束。树表保留完整可见目录，通过响应中的 `matched_ids` 标记直接匹配的节点，客户端在筛选结果中补齐祖先。见[按版主筛选](forum.md#boards)。

向 `PATCH /blog-articles/7` 提交 `{"versions":{"7":3},"category_id":2,"tag_ids":[5,9]}`。省略保持原值，`null` 解除分类，`[]` 清空标签。标签按集合保存，重复、越界或不可见的编号返回 422，缺少权限返回 403。先解除引用才能删除分类或标签。恢复正文版本保留当前关联。

二开时为父资源声明版本列，为目标资源选择未受保护的文本列表列。外键允许为空。中间表仅含两列正整数键，需要组合唯一约束和反向索引。写入要求同一数据库连接，只同步差集。带价格等业务字段的明细使用[有序子表](#child-rows)。

点击选择框旁的**从表格选择**，可以对照名称和编号，跨层搜索或跨页选择。弹窗显示已选数量和上限。取消会放弃本次选择，确认后只回填表单，保存记录才会写入关联。加载失败可在原处重试。

### 在其他模块复用资源 {#cross-module-select}

要在 Shop 复用博客标签，在 `modules/shop/Cargo.toml` 的 `[dependencies]` 中添加 `module-blog = { path = "../blog" }`。根清单的 `shop` 功能保留 `"admin-api"` 和 `"dep:module-shop"`，追加 `"blog"`。博客无需依赖商城。在商品资源中使用 `RelationSelect::new::<module_blog::TagResource>`，字段名为 `tag_ids`，显示列为 `name`，关联类型为 `Link::BelongsToMany`。选择器复用博客的作者范围和 `blog.tag.view_any` 权限，标签资源只由博客注册一次。

先迁移商品和标签，再由 Shop 创建 `shop_product_tag`。用 `product_id` 和 `tag_id` 分别引用 `products.id` 和 `blog_tags.id`。启用即时检查的外键，禁止级联删除，建立组合唯一约束和反向索引。删除仍被商品引用的标签返回 409，应先解除关联再重试。删除商品只移除相应关联，保留标签。物理删除失败时，同一事务中的子项和关联清理一并回滚。

## 多列搜索 {#column-search}

在 `impl Resource` 中设置 `const SEARCH: &'static [&'static str] = &["title", "summary"];`。默认为空，关闭关键词搜索。每列只能声明一次，须是列表中的文本字段。树形目录只能按名称列搜索，关联显示列不可用作搜索列。

`GET /blog-articles?search=Rust` 匹配标题或摘要。服务器把两列条件作为一组，限制在当前用户可见记录内，再应用筛选和分页。回收站和表格导出沿用相同规则。隐藏列不参与匹配，也不影响总数。没有可搜索列时请省略 `search`，否则返回 422。关键词最长 512 字节，`%` 与 `_` 遵循数据库 LIKE 通配符规则。

用 `GET /blog-articles?match[title]=Rust&match[summary]=指南` 同时要求标题含 Rust、摘要含“指南”。每项沿用 `search` 的 LIKE 规则和 512 字节上限。各列条件与全局搜索、筛选和区间同时生效。未声明或无权读取的搜索列返回 422。普通列表有两列以上可搜索时显示各列输入框。

逐列关键词默认全部匹配。加 `&match_mode=any` 可改成标题含 Rust **或**摘要含“指南”。全局搜索、分类、区间和当前账号的数据范围始终同时生效。切换匹配方式会清空跨页勾选，导出使用相同条件。只有提交了逐列关键词才能指定 `match_mode`，可选 `all` 或 `any`。

有查看权限时，双击列表行的普通单元格，或将焦点移到“查看”并按 Enter 或空格打开详情。窄屏下，“查看”在数据列前面。按 Esc 关闭后保留筛选和页码。回收站不提供详情入口。

在资源中声明 `const INLINE_EDIT: &'static [&'static str] = &["title"];` 可在列表直接编辑文章标题。论坛主题用同一入口选择类型。仅支持有版本列的非树形资源，字段须同时出现在列表和表单，不能是长文本或条件必填目标。`inline_edit` 只列出当前账号可以查看详情、更新记录并读写的字段。点击铅笔编辑，按 Esc 取消。保存仅提交该字段和行版本。校验失败会显示字段提示。发生版本冲突时先复制未保存内容，再刷新核对新值。

对于不可为空的布尔字段，可以用 `Field::new("priority", "加急").checkbox().writable("required|boolean:strict")`，并把 `"priority"` 明确加入 `INLINE_EDIT`。列表开关沿用更新接口，只提交该字段和当前行版本。请求中显示原值并禁止重复点击。校验失败或版本冲突时检查完整表单或刷新核对后再试。回收站和只读列表不提供开关。

用输入法编辑资源时，候选词组合期间的 Enter 和 Esc 不会提交表单、跳到下一步或取消行内编辑。结束选词后，行内编辑仍可按 Enter 保存、按 Esc 放弃。

在 `impl Resource` 中设置 `const RANGE_FILTERS: &'static [&'static str] = &["id"];` 后，可用 `GET /blog-articles?min[id]=20&max[id]=40&search=Rust` 查找编号 20 至 40 的匹配记录。两端都包含，可仅传一端，传相同数值可精确定位。普通列表支持可读的整数列和日期列。整数边界使用有符号 64 位十进制整数，不带多余的前导零。将 `visited_on` 声明为 `FieldType::Date` 并加入 `RANGE_FILTERS` 后，可用 `min[visited_on]=2024-02-01&max[visited_on]=2024-02-29` 筛选整个二月。日期边界使用 `YYYY-MM-DD`。未声明或无权查看的列、越界值及最小值大于最大值均返回 422。列表、回收站与导出共用条件，保存的筛选也会保留区间。

在资源表格中拖动列标题末端的分隔线可调整宽度。也可以按 Tab 聚焦分隔线，再用左右方向键每次调整 16 像素。双击分隔线或按 Delete 恢复该列默认宽度。自定义列宽限制为 80～800 像素，按后台路径、账号和资源保存在当前浏览器，不会写入分享链接。

## 按记录状态开放动作 {#action-states}

在 `impl Resource` 中将已登记的发布动作限定为草稿。`status` 必须是列表中可公开读取的文本列。每个动作至多声明一个条件，多个状态值满足其一即可。内置界面隐藏不可用的行动作，跨页批量操作要求每一项都符合条件。接口先核对动作权限与记录范围，再锁定并检查每条记录的当前状态。任一状态不符返回 404，整批不执行。版本、字段权限和业务校验仍然有效。

```rust
const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
    action: "publish",
    field: "status",
    values: &["draft"],
}];
```

独立客户端可从 `admin:openapi` 导出的单条和批量操作读取 `x-admin-action-state` 的 `field` 和 `values`，无需请求界面 Schema。

列表与详情动作使用同一组检查。删空当前页时回到最后一个有效页。

点**保存的筛选**，为搜索、过滤条件或排序命名，最多保存十组。当前浏览器按账号、后台路径、资源和回收站分别保存。共用设备请勿保存敏感关键词。应用时从第一页开始。字段不可用时该项禁用，点击垃圾桶可移除。

## 在编辑页执行记录动作 {#action-display}

登记 `restore` 动作后，将下面的代码放进 `impl Resource`。列表和详情使用同一段说明。有参数时显示在动作表单上方，无参数时显示在确认提示中。资源声明翻译前缀后，可在该前缀下设置 `actions.restore.confirmation`。图标使用已有键，例如 `history`、`tags`。

`on_edit` 让已保存记录在编辑页也能执行动作。修改表单后，先保存或放弃修改再恢复版本。`EDIT_ACTIONS` 单独约束写入权限。直接请求仍会检查权限、状态、版本和参数。加入 `BULK_ACTIONS` 后可从顶部工具栏对所选记录执行动作。

```rust
const ACTION_DISPLAY: &'static [openrust_admin::ActionDisplay] = &[
    openrust_admin::ActionDisplay {
        action: "restore",
        icon: Some("history"),
        confirmation: Some("从所选版本恢复标题、摘要和正文。"),
        on_edit: true,
    },
];
```

为资源实现 `action_destination` 可在同步单条动作成功后跳到另一个资源列表。博客草稿的提交审核使用下面的写法。返回已注册资源的 `PATH`，默认返回 `None`。会话请求仅在当前用户有目标资源的 `view_any` 权限时收到可选的 `data.redirect_resource`。内置界面保留后台前缀和语言，打开目标时重新鉴权。失败、批量和排队操作不会跳转。

```rust
fn action_destination(action: &str) -> Option<&'static str> {
    (action == "submit").then_some(super::Reviews::PATH)
}
```

## 表单分区 {#form-sections}

在 `impl Resource` 中按字段名组织表单。普通字段、关联选择和子表都可引用。未分组控件按原顺序追加。

```rust
const FORM_SECTIONS: &'static [openrust_admin::FormSection] = &[
    openrust_admin::FormSection::new("basics", "文章信息", &["title", "summary"]).columns(2),
    openrust_admin::FormSection::new("organize", "分类与标签", &["category_id", "tag_ids"])
        .columns(2)
        .collapsible(),
];
```

详情默认沿用表单分区，保留当前账号能读取的详情字段、关联和子表。编辑表单隐藏的只读值仍可在详情中显示。通过 `DETAIL_SECTIONS` 单独排列详情，使用 `Some(&[])` 取消分区。只在 `detail()` 包含 `id` 和 `title` 时使用下例。未分组项仍会显示，限制读取请设置字段权限。

```rust
const DETAIL_SECTIONS: Option<&'static [openrust_admin::FormSection]> = Some(&[
    openrust_admin::FormSection::new("identity", "记录信息", &["id", "title"]).columns(2),
]);
```

`columns` 接受 1 至 4，窄屏自动减少列数。`collapsible()` 提供可用键盘切换的折叠分区。错误定位时会展开对应分区。分区名和控件引用不能重复，也不能引用表单外字段。权限过滤后自动隐藏空分区。声明 `TRANSLATIONS` 后通过 `sections.basics` 等相对键翻译标题。

新增和编辑可选不同的布局。默认 `Sections` 分区展示，论坛使用 `Dividers` 分隔线。省略 `EDIT_LAYOUT` 时沿用 `CREATE_LAYOUT`。

```rust
const CREATE_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Steps;
const EDIT_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Tabs;
```

`Steps` 进入下一步前先校验当前分区，切换时保留输入，最后一步展示未分组控件。整张表单提交时才写入。`Tabs` 保留各页输入，提交出错时切换到第一个错误所在页。两种布局均需至少两个可见分区。服务端仍校验整次请求。修改后关闭抽屉会要求确认，离开独立页面时的提示受浏览器和用户交互限制。

在独立编辑页点**全屏**可以收起导航并保留输入。再次点击即可回到工作区。

## 主表联动必填 {#linked-fields}

在同一表单中声明配送方式和地址。选择邮寄或快递后，地址变为必填。自提时可传 `null` 清空。

```rust
Field::new("delivery", "配送方式").writable("required|string|in:pickup,ship,courier"),
Field::new("address", "地址").writable("nullable|required_if:delivery,ship,courier|string|max:255"),
```

`PATCH` 只提交 `delivery` 时，后台在锁定记录时读取原地址。原地址为空且新方式需要地址，返回 422 和 `errors.address`。仅清空地址时，也会核对原配送方式。补读值只参与校验，不写回，也不传给保存回调。触发字段和目标字段须在同一表单且不能使用受保护列。子表按行判定。

独立客户端读取写入属性的 `x-admin-required-if`。每项为字段名和匹配值，任一命中即必填。创建时还可参考 `allOf`。局部更新以服务端当前记录为准。

## JSON 与纯文本代码 {#code-controls}

使用文本列。JSON 字段传入包含整份文档的字符串，直接传对象或数组会被拒绝。服务端校验语法，业务含义由应用处理。代码片段按原文展示，不执行代码、不解析模板或 HTML。

编辑器保留原始文本。只读视图仅在不改变内容时为小型 JSON 文档缩进。较长文档、含重复键或可能被舍入的大数、已存储的非法文本均回退到原文。请显式配置长度限制和字段权限，不要在其中存放凭据。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("formatted", "介绍").rich_text().writable("nullable"),
    Field::new("settings_text", "配置").json().writable("nullable|max:3000"),
    Field::new("snippet", "代码片段").code().writable("nullable|max:2000"),
];
```

用文本列保存 `.rich_text()`。编辑器按需加载，接口传完整的 Quill Delta JSON 字符串，例如 `{"ops":[{"insert":"OpenRust","attributes":{"bold":true}},{"insert":"\n"}]}`。支持文字、加粗、斜体、下划线和删除线，以无格式换行结束。粘贴时只插入纯文本，附件用媒体选择器。服务器拒绝空白文档、嵌入对象、链接格式和增量编辑指令。每份文档最多 65,535 个 UTF-8 字节和 1,024 个操作。可空字段传 `null` 清除。

成对日期的结束列可写成 `Field::new("leaving_on", "离开日").kind(FieldType::Date).after_or_equal("visited_on").writable("nullable")`。两端在同一表单或同一子行中，必须可写且类型一致。日期用 `Date`，同一天的时刻用 `Time`（`HH:mm:ss`），跨午夜用 UTC 时间点 `UtcDateTime`。起点用常显的普通字段，两端均不能单独受字段权限保护。终点控件随起点调整下限，保留已有输入。填终点时必须有起点，两者可以相等。先清空可空终点再清起点，或在允许时同时传 `null`。仅更新一端时，服务端加锁读取另一列再校验。OpenAPI 的 `x-admin-after-or-equal` 标明起点列名。

用 `Field::new("keywords", "关键词").tags(8).writable("nullable")` 自由添加标签，固定选项用 `.multi_select(2, &[("pdf", "PDF"), ("epub", "EPUB")])`。两者接收有序且不重复的字符串数组。`.key_value(8)` 接收 `[["lang","zh"],["note",""]]` 这样的有序键值对。同名键即使值不同也拒绝。数据库实体仍用关联选择。

要逐行编辑操作步骤，可用 `Field::new("instructions", "步骤").repeater(8).writable("nullable")`。每行一段单行文本，最多 500 个字符。可新增、上移、下移或删除，保存后按界面顺序显示。空行、重复行和控制字符会被拒绝，区分大小写。需要多列或保留独立记录编号时，请用 `HAS_MANY` 子表。

需要双栏穿梭框时，使用 `Field::new("formats", "格式").transfer(2, &[("pdf", "PDF"), ("epub", "EPUB"), ("txt", "TXT")]).writable("nullable")`。两侧都可搜索，最多移入两项。接口沿用 `multi_select()` 的键数组，拒绝未知键或重复键。

数量上限可设 1 至 100。默认 HTTP 中间件先去除首尾空白，将空字符串转为 `null`。处理后的键和标签不能为空，区分大小写，最多 100 个字符，禁止首尾空白及控制字符。值可为 `null` 或最多 500 个字符。使用文本列，紧凑 JSON 不超过 16000 字节。HTTP 和钩子直接使用数组，Excel 单元格使用 JSON 文本。局部更新省略字段保留原值，传 `[]` 清空，可空列另可传 `null`。这些字段不参与标量筛选、排序或关键词搜索。

用 `Field::new("origin_code", "来源").hidden("backoffice")` 声明新增时的固定文本。服务端补齐省略值，拒绝其他值和修改请求中的此字段。标记会公开在元数据中，不能承载秘密或授权信息。请使用无首尾空格、无控制字符的 1 至 255 字节文本，保留在主表表单中，不加入分区、条件、列表或详情。

业务密码用 `Field::new("password", "业务密码").password()`，加入 `PROTECTED_FIELDS`，在表单中保留。自定义列表和详情必须排除此列。不可启用表格导入。字段为可选，表单留空会省略，编辑时保留原哈希。直接提交空值会被拒绝。密码受后台密码策略和 72 字节上限约束，交给框架 `Hash` 保存，不传给普通输入钩子，不在列表或详情回显。存储列应容纳哈希字符串。宿主账号的改密、恢复和会话撤销仍走专门的账号入口。

手机号用 `Field::new("mobile", "手机").mobile().writable("nullable")`，18 位中国居民身份证号码用 `.id_card()`。把两列加入 `PROTECTED_FIELDS`，保留在表单和详情中。默认列表和导出排除它们，自定义 `grid()` 也必须排除。分别授予字段读写权限，未获读权限时详情省略整项。手机号接受可选的 `+` 和 7 至 15 位数字。证件号检查数字格式、出生日期与校验位（大写 `X`），不校验行政区划或身份归属。控件不加密存储。仅在确有用途时收集，并审查日志、历史、备份与存储策略。

在长度为 7 的字符串列上使用 `Field::new("shade", "颜色").color().writable("nullable")`。可从色板选择，或手输 `#fF12ab` 这样的 RGB 值，保存时保留大小写。清空可选颜色提交 `null`，后台品牌色必填。接口不接受三位缩写或透明度。

## 整数滑块和星级评分 {#integer-controls}

`slider(-10, 10)` 接受 −10 到 10 的整数，最小值必须小于最大值。精确输入可以使用旁边的数字框，包括填入 0。初始滑块在左端，数字框为空代表未选择。`rating()` 接受一到五星，再点同一颗星可清空。用 `nullable` 允许清空，或用 `required` 要求必填。两者使用整数列，接口会拒绝字符串、小数和越界值。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("weighting", "权重").slider(-10, 10).writable("nullable"),
    Field::new("stars", "评分").rating().writable("nullable"),
];
```

## 精确小数、金额和百分比 {#decimal-controls}

用字符串列保存精确输入，按声明的小数位数提交字符串，例如 `"900719925474099312345.60"`。提交 JSON 数字、科学计数法或小数位数不符的值会校验失败。两位小数的百分比范围是 `"0.00"` 到 `"100.00"`，包含两端。金额使用固定的三位大写货币代码。提交时不要附带币种或百分号。

子表可以使用相同控件。按业务上限选择列长度及验证规则。接口通过 `x-decimal-places`、`x-currency` 和 `x-percent` 描述小数位、币种和范围。文本按字典序排列，这些控件会拒绝 `.sortable()`。按数值排序或计算时请单独提供数值投影。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("weight", "重量").decimal(5).writable("nullable"),
    Field::new("cost", "价格").money("CNY", 2).writable("nullable"),
    Field::new("progress", "完成度").percent(2).writable("nullable"),
];
```

## 日期、时刻和 UTC 时间点 {#temporal-controls}

按含义选择字段。`Date` 保存日历日期（`2024-02-29`），`Time` 保存独立时刻（`09:30:00`），`UtcDateTime` 保存 UTC 时间点（`2024-02-29T09:30:00Z`）。编辑器会明确标出 UTC，浏览器切换时区不会改变输入值。此控件要求精确到秒且以 `Z` 结尾。带偏移的时间请先换算为 UTC，带小数秒的输入会被拒绝。

支持原生 Temporal 的浏览器可点击 UTC 旁的地球图标，用本机时区或其他 IANA 时区输入日期和时间。预览 UTC 后确认，取消不会修改表单。夏令时跳过的时间无法确认，重复出现的时间须选择偏移量。仍可直接填写 UTC。保存后只保留 UTC 时间点，周期性预约请另存时区。

对应的字符串列长度分别为 10、8、20。子表可以使用相同控件。清空允许为空的字段会提交 `null`。服务端会校验格式。

```rust
use openrust_admin::{Field, FieldType};

const FIELDS: &[Field] = &[
    Field::new("visited_on", "日期").kind(FieldType::Date).writable("nullable"),
    Field::new("alert_time", "提醒时刻").kind(FieldType::Time).writable("nullable"),
    Field::new("verified_at", "核对时间").kind(FieldType::UtcDateTime).writable("nullable"),
];
```

## 单选按钮和复选框 {#field-controls}

用 `Field::new("glyph", "图标").options(&[("roles", "角色"), ("settings", "设置")]).icon_picker().writable("nullable")` 提供可搜索的工作区图标。按名称搜索，保存选项键，清空时提交 `null`。选项键没有对应图标时显示通用图标。服务端拒绝未声明的值。

固定选项可用 `tree_select()` 在树中搜索，或用 `cascader()` 逐层选取。先声明文本选项，再传入成对的子键和父键。没有父键的节点在根层，最多支持 32 层。未知键、一个子项重复指定父项、循环和绑定动态字典都会导致注册失败。每一层都可选，请求和数据库只保存当前节点的键，例如 `design`。需要按记录授权的选项使用 `RelationSelect`。

配送地区如果要求选到末级，把下面的 `.cascader(...)` 换成 `.region(...)`。应用提供并维护代码、名称和父子关系，扩展不内置行政区划数据。初值、提交与等值筛选只接受末级代码。用字符串保留前导零。OpenAPI 的 `enum` 给出可提交的值，`x-admin-region-options` 和 `x-admin-control.region` 给出完整选项与层级。

```rust
use openrust_admin::Field;

const CATALOG: Field = Field::new("catalog", "Catalog")
    .options(&[("books", "Books"), ("art", "Art"), ("design", "Design")])
    .tree_select(&[("art", "books"), ("design", "art")])
    .writable("required");

const MARKET: Field = Field::new("market", "Market")
    .options(&[("cn", "China"), ("zj", "Zhejiang"), ("hz", "Hangzhou")])
    .cascader(&[("zj", "cn"), ("hz", "zj")])
    .writable("nullable");
```

固定文本选项较少时，用 `radio()` 并列显示翻译后的标签。提交的仍是选项键，字典停用的选项不能重新选择。用 `checkbox()` 表示是或否。新记录和新增子项默认不勾选，保存表单时未勾选的值为 `false`。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("kind", "Source")
        .options(&[("web", "Web"), ("book", "Book")])
        .radio()
        .initial_option("web")
        .writable("required|string"),
    Field::new("visible", "Visible").checkbox().writable("required|boolean"),
];
```

默认仍用下拉框和开关。选项列表为空、单选按钮缺少选项、复选框允许空值时，字段注册失败。控件只改变显示方式，独立客户端继续按原 JSON 契约发送选项键和布尔值。可参考博客参考资料的来源和后台外观设置。

## 在同一表单编辑子项 {#child-rows}

若文章和主题共用一张资料表，在各自的 `HasMany` 声明中指定相同的 `foreign_key: "parent_id"` 和不同的固定类型，例如文章用 `morph: Some(("parent_type", "article"))`，主题用 `morph: Some(("parent_type", "topic"))`。类型值应稳定且在数据库的唯一索引下可区分。索引覆盖 `parent_type, parent_id, position`。

服务端按类型和父编号读写，子行只提交已声明的字段，编辑已有行时附带子行 `id`。类型、父编号、位置和编号列不能另作可写字段，大小写不同也会冲突。软删除保留子行。永久删除只清理当前父记录对应类型的子行。

新增子项时，编辑器将光标移到新行的第一个可见控件。详情和列表展开区按保存顺序显示子表，窄屏按行显示字段名和值。超过 10 行时在当前详情内分页，翻页不请求额外数据，也不截断编辑器提交的内容。

拖动子项编号旁的手柄即可调整顺序。用键盘时，聚焦手柄后按空格，按上下方向键移动，再按空格放下。也可以点上移或下移按钮。整行的编号、内容和暂时隐藏的输入会一起移动，保存主表后顺序才会写入数据库。

子表位置列使用大整数，正常保存后从 0 连续编号。可以给父键和位置加联合唯一索引，多态子表还需包含类型列。换位时在同一事务内短暂使用不冲突的较大位置，请勿将数据库位置约束限制在表单行数以内。如果已有子项超过 `max`，读取详情和提交替换数组（包括空数组）都会返回 409。先核对完整数据或调整上限，再编辑。

在启用版本检查的资源中声明 `HAS_MANY`，适合完全由父记录授权的小型有序子表。博客启用后执行 `./artisan module:migrate Blog --force`，再打开草稿编辑页。下面的声明与请求分别展示资源配置和 `PATCH /blog-articles/7`。

```rust
const HAS_MANY: &'static [openrust_admin::HasMany] = &[openrust_admin::HasMany {
    name: "references",
    label: "References",
    table: "blog_references",
    foreign_key: "article_id",
    position: "position",
    morph: None,
    max: 20,
    fields: &[
        openrust_admin::Field::new("title", "Name").writable("required|string|max:160"),
        openrust_admin::Field::new("kind", "Source")
            .writable("required|string")
            .options(&[("web", "Web"), ("book", "Book")]),
        openrust_admin::Field::new("url", "URL")
            .kind(openrust_admin::FieldType::Url)
            .only_when_required()
            .copyable()
            .writable("nullable|required_if:kind,web|max:1024"),
    ],
}];
```

博客参考资料用 `.only_when_required()` 将显示条件绑定到已有的 `required_if:kind,web`。选择网页才显示网址。临时切到书籍再切回，未保存的网址仍在；以书籍保存时内置表单提交 `url: null`。独立客户端切换类型也应显式清空旧值，直接提交不适用的网址会得到 422。主表只提交一项时，后端会锁定同一记录并补读另一项做校验，不会自动擦除旧值。单独使用 `required_if` 仍允许在其他情况下选填。

用于主表、子表和动作表单。目标字段须允许为空且没有初值，使用 `required_if` 引用同表单的可写文本或多行文本字段。多条条件中任一条成立就显示并要求填写。规则 `nullable|required_if:delivery,ship,courier|required_if:urgent,yes|string` 会在配送或加急时要求地址。局部更新会在锁内补读未提交的来源和目标，不把这些旧值传给写入钩子。同一来源不能重复列出相同候选值。隐藏条件不能替代读写授权。

以布尔值或整数触发时，声明来源类型并使用 `boolean:strict` 或 `integer:strict`。例如声明 `Field::new("priority", "加急").checkbox().writable("required|boolean:strict")` 和整数字段 `pieces`。给备注加上 `.only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string")`，表示勾选加急或件数恰好为 10 或 20 时必须填备注。请求直接提交 JSON 布尔值和整数。条件中写 `true`、`false` 或十进制整数，整数不能带前导零且须在 JavaScript 安全整数范围内。OpenAPI 的条件保留相同的 JSON 类型。

表单和子表可以用 `FieldType::Email` 或 `FieldType::Url` 指定输入类型。`.writable("required|max:254")` 仍负责必填和长度，类型会自动追加服务端字符串及格式校验。网址只允许 HTTP 和 HTTPS 的绝对地址。选择 `.copyable()` 让列表和详情提供复制按钮，例如 `Field::new("title", "标题").copyable()`。复制只使用已授权的显示值，未声明网址类型的普通文本不会自动变成链接。

```json
{
  "versions": { "7": 3 },
  "references": [
    { "id": 9, "title": "Handbook", "kind": "book" },
    { "title": "Manual", "kind": "web", "url": "https://example.test/guide" }
  ]
}
```

列表不加载子表。详情按顺序返回子项。提交时省略 `references` 保持原样，传空数组清空，传数组则替换整个集合。保留已有行的 `id`，新增行不传编号。服务端填写父键和序号，拒绝重复编号、跨父记录编号和额外字段。每行提交完整字段。网页来源必填 HTTP 或 HTTPS 网址，第二行的网址错误会标记 `references.1.url`。任一行失败，主记录、修订和子项一起回滚。

`max` 取 1 到 100。固定多态归属可用 `morph: Some(("owner_type", "product"))`，所有查询和写入均限定该类型。将集合名加入 `PROTECTED_FIELDS` 可以单独授权整组读写。只为没有独立权限的子项使用此机制，只有永久删除父记录才会删除所属子项。博客的正文修订不包含参考资料，恢复正文会保留当前参考资料。类型标识精确区分大小写，即使数据库列默认忽略大小写。

可以通过 `Field::new("status", "状态").writable("required|string").options(&[("enabled", "启用"), ("disabled", "停用")]).initial_option("enabled")` 为新表单或新增子行预选固定选项。编辑已有记录时保留原值。API 仍须提交必填字段，创建契约用 `x-admin-initial` 描述预选值。

## 保存后继续编辑或新增 {#editor-navigation}

有查看权限时，可展开普通列表行，直接核对最新字段、关联标签和有序子项。首次打开列表不会为每行请求详情。一次只展开一行，收起再展开会重新读取。加载失败可在原行重试。树形列表保留层级展开，回收站不提供预览。需要查看扩展区块或使用详情动作时，打开完整详情。

在资源列表中点“查看”或双击行。地址中的 `record` 可用于刷新详情，或将链接发给有权限的同事。关闭详情保留列表筛选。编辑器中点“保存”返回列表，点旁边的下拉菜单可继续编辑刚保存的版本，或打开空白表单继续新增。选项随账号权限显示，验证失败保留输入。

资源提供批量动作时，可跨页勾选最多 100 条记录。变更筛选、搜索或排序会清空勾选。开启版本检查的资源会提交勾选时的版本号，翻页不会替换版本。

## 防止覆盖其他人的修改 {#record-version}

在表中增加默认值为 1 的非空整数列 `revision`。在 `Resource` 中声明 `const VERSION_COLUMN: Option<&'static str> = Some("revision");`，并在 `FIELDS` 中加入 `Field::new("revision", "版本").kind(FieldType::Integer)`。列表和详情都要返回该字段，不能设为可写或按权限隐藏。所有其他写入路径也要在同一事务中递增版本。

后台根据读取时的版本提交表单。独立客户端从 Schema 的 `version_column` 读取列名，更新、删除和动作请求的 JSON 正文要附带 `versions`。例如第 5 条记录的版本是 3，删除时发送 `{"versions":{"5":3}}`，编辑时把修改的字段放在 `versions` 同级。批量操作须提供所有选中主键的版本。不要把 `versions` 用作业务字段。

创建时版本为 1。更新或动作成功后版本加一，重新读取后再操作。版本缺失或多余返回 422，版本过期返回 409 并回滚整批。编辑器保留输入，核对新内容再合并，避免直接用最新版本覆盖他人的修改。

## 从回收站恢复记录 {#resource-trash}

博客草稿和论坛主题支持回收站。更新后按启用的模块分别执行 `./artisan module:migrate Blog --force`、`./artisan module:migrate Forum --force`，再为角色授予所需的新权限。在列表打开“回收站”，可以恢复记录，也可确认永久删除。永久删除前文章的标签、资料和修订历史均保留。恢复整条记录与恢复历史正文是两个独立操作。

审核队列等只允许指定动作的资源可以声明 `const DELETABLE: bool = false;` 并将表单留空。即使宿主授予广泛权限，也不会注册通用删除路由、权限项、Schema 动作或 OpenAPI 操作。业务动作仍独立授权并限定数据范围。默认允许注册删除，关闭时不能同时配置回收站列。

有版本列的非树形资源可声明 `const DELETED_AT: Option<&'static str> = Some("deleted_at");`，对应可空的整数列，保存 Unix 秒。未声明时仍直接删除。移入和永久删除都会调用 `before_delete`，`before_restore` 可阻止恢复，`after_write` 能在同一事务内按操作处理关联数据。

例如文章 7 的当前版本为 3，向 `DELETE /blog-articles/7` 提交 `{"versions":{"7":3}}` 将其移入回收站。从 `GET /blog-articles/trash` 获取最新版本后，再提交给 `POST /blog-articles/7/restore` 或 `DELETE /blog-articles/7/force`。每次变更都校验版本。回收站需要资源的 `view_any` 和 `view_trashed`，恢复还需 `restore_deleted`，永久删除还需 `delete` 和 `force_delete`。版本过期返回 409，记录不可见或状态不符返回 404。

## 批量操作 {#bulk}

允许删除且有版本列的资源可声明 `const BULK_DELETE: bool = true;`。博客文章和论坛主题已开启。向 `POST /blog-articles/bulk/delete` 提交 `{"ids":[3,7],"versions":{"3":1,"7":4}}`，传入 1～100 个不重复的编号及勾选时对应的版本。服务端复用单条删除权限，逐条校验范围并执行删除钩子。一条冲突会回滚整批。软删资源只移入回收站，未配置 `DELETED_AT` 时会永久删除。

行操作和批量操作共用 `openrust_admin::Action`。在资源的 `ACTIONS` 列表中声明参数和处理函数。没有参数时使用 `fields: &[]`。处理函数接收已授权且限定主键的查询和 `ActionInput`，后者提供当前身份 `actor`、记录编号 `id` 与验证后的 `values`。下面的示例要求调用者有改名权限。

向 `POST /shelves/1/actions/rename` 发送 `{"new_title":"办公用品"}`。批量启用后向 `POST /shelves/bulk/rename` 发送 `{"ids":[1,2],"new_title":"办公用品"}`。动作参数单独声明，不能用 `id` 或 `ids` 命名，不接受未声明字段。表单验证失败后可以直接在原表单修改。批量先按主键顺序锁定并核对所有记录，全部通过才调用第一个处理函数。

```rust
openrust_admin::Action {
    name: "rename",
    label: "Rename",
    fields: &[openrust_admin::Field::new("new_title", "Title")
        .writable("required|string|max:32")],
    handle: |query, input| Box::pin(async move {
        let title = input.values["new_title"].as_str()
            .ok_or_else(|| openrust::abort(422))?;
        query.update(openrust::database::query::Values::new()
            .set("title", title.to_owned())).await?;
        Ok(())
    }),
}
```

在资源的 `ACTIONS` 中登记 `publish` 后，在同一个 `impl Resource` 中添加 `const BULK_ACTIONS: &'static [&'static str] = &["publish"];`。拥有发布权限的用户可以在表格中勾选记录并确认批量发布。独立客户端向 `POST /articles/bulk/publish` 提交 `{"ids":[2,3]}`，成功后从 `data.ids` 读取按升序排列的编号。

每次提交 1 至 100 个互不重复的正整数编号。服务端检查 `article.publish`，按编号逐条应用 `scope()` 并执行原动作。同一连接上的数据库变更在任何一条失败时整批回滚。将邮件、通知和其他外部操作安排在事务提交后执行。

### 把批量操作交给 Worker {#queued-actions}

资源声明版本列 `VERSION_COLUMN` 后，可将已经支持批量操作的动作加入 `const QUEUED_ACTIONS: &'static [&'static str] = &["publish"];`。不要把同一个操作列入 `EDIT_ACTIONS`。列表保留同步入口，增加「后台执行」。配置可直接消费的异步队列，例如数据库队列。完成队列及批次迁移，启动 `./artisan queue:work`。Worker 和 Web 应用需要使用相同代码、守卫、连接和批次存储。变更后重启常驻进程，停用模块前排空队列。

向 `POST /api/admin/v1/articles/bulk/publish/batches` 提交原批量参数、`ids` 和每个编号对应的 `versions`。成功受理返回 202，`data.id` 为批次编号。原提交人用 `GET /api/admin/v1/articles/bulk/publish/batches/{batch}` 查询 `data.status`，值为 `pending`、`completed`、`failed` 或 `cancelled`。页面停留期间自动刷新，查询失败时「重试」只重新读取状态。同步队列返回 503。更换 API 前缀和资源路径时相应调整地址。

权限临时失效等问题修复后，运维人员可执行 `./artisan queue:retry-batch <批次编号>`。任务不会自动重试。重新投递后仍用原提交人的当前权限和原记录版本执行，成功后原失败回执更新为完成并标为未读。重试前先核对实际记录，若版本已变，请刷新列表重新选择。主动取消的批次不能用重试恢复。

Worker 记录成功或失败后，提交人离开页面仍可从消息中心查看结果和批次编号。站内通知使用数据库通道，仅显示处理结果和批次编号，省略记录编号、输入和错误详情。通知写入失败时请用批次编号查状态并核对 Worker 日志。通知失败不会回滚或重做业务操作。

一次提交产生一个任务，最多 100 条记录。受理和执行都检查列表与动作权限、记录范围、状态和版本。执行前重新读取账号并检查停用状态，所有记录使用同一个事务。提交后重放原版本不能再次写入。任务参数可能落入队列和失败记录，请勿携带凭据。外部副作用由业务保证幂等，回执丢失时先核对批次与实际数据。

## 核对扩展与运行时开关 {#extension-status}

有 `admin.packages.view` 权限的成员可从 `/admin?tab=packages` 按名称、类型和编译状态筛选。默认清单取自应用根目录的 Cargo.toml，当前进程取自构建时启用的功能。两者与 `./artisan install:list` 使用相同的清单和依赖解析。独立部署缺少 Cargo.toml 时，默认选择和所需功能显示未知。清单格式错误、超过 1 MiB 或使用符号链接时，接口返回 503。

详情显示已发现的包及版本、相关功能和同名配置组的加载情况。配置值不会返回。另有 `admin.system.view` 权限时，可检查当前默认数据库、缓存及队列的连通状态。该检查不验证外部供应商凭据。先在终端按提示执行安装或停用预览，确认依赖和任务状态，再移除 `--dry-run` 执行操作、重编译并重启常驻进程。页面不会修改 Cargo.toml。

在 `/admin/settings?tab=features` 选择设置组，查看作用范围、当前值和默认值，按开关状态筛选。以私有媒体库为例，确认切换 PDF 后，新上传按新策略校验，恢复此项会重新使用默认值。页面沿用组的查看与更新权限、修订号、锁和保存前检查。启用操作审计时，变更可在设置组的更新和单项恢复事件中查看。

自定义 [设置组](#settings) 时，在 `SettingsPage` 实现中用 `const RUNTIME_SWITCHES: &'static [&'static str] = &["enabled"];` 选择已登记的可写布尔字段。同时声明 `RESETTABLE = true` 并用 `PARAMETER_SCOPE` 说明影响范围。重复、未登记或非布尔字段会导致注册失败。业务代码仍需读取该设置决定行为。

### 搜索索引维护 {#search-indexes}

启用 Admin 及 `search` 或 `scout`，为宿主的登录模型实现 `openrust_admin::SearchIndexes`，再用 `openrust_admin::register_search_indexes!` 注册。清单只列出允许后台操作员维护的模型。各项使用 Artisan 中完整的登记名，框架模型加 `search:` 前缀，Scout 模型加 `scout:` 前缀。

具备 `admin.pages.search-indexes.view` 的用户可打开 `/admin/search-indexes`，提交维护还需要 `admin.pages.search-indexes.submit`。可以导入符合索引条件的记录，或先清空指定索引再重新导入。清空重建期间，该模型的搜索结果可能暂时不完整。Worker 重新核对账号与页面权限，再执行对应的 Artisan 命令。提交后使用返回的批次编号，在队列页查看进度及重试失败项。若导入命令依自身配置继续派发任务，请再查看相应队列的索引完成情况。引擎收到哪些记录和字段由模型的索引规则决定。

### 实时广播与聊天 {#realtime-status}

启用 Admin 和 `reverb` 后，用 `openrust_admin::register_page!` 注册 `openrust_admin::RealtimeStatus`。具备 `admin.pages.realtime-status.view` 的成员可打开 `/admin/realtime-status`。将默认广播连接配置为正在运行的 [Reverb 服务](./reverb.md)。页面显示至少有一个有效订阅的连接数，并分别显示未配置、服务不可用和连接数为零的情况。

`chat` 注册了路由后，已登录的后台用户可从工作台或系统页面打开 Chat，继续使用自己的应用账号。私有频道按接收者授权，私聊历史按当前账号限定会话。连接中断期间保存的消息可在重连后通过历史记录读取。

### 编辑应用译文 {#language-lines}

启用 `admin-api` 和 `localization-database` 后，先发布并执行[语言表迁移](../digging-deeper/localization.md#database-translation-loader)。为少量纯文本词条实现 `openrust_admin::EditableMessages`，登记语言组、可编辑的键和规范化语言标签。在 `language_lines` 中为每个可编辑键准备一行，内容为现有语言映射或空 JSON 对象。用 `openrust_admin::register_page!` 注册 `LanguageLines<YourMessages>`。需要即时生效的请求处理器调用一次 `LanguageLines::<YourMessages>::load(&locale).await?`，再从返回的译器读取词条。译器读取写连接，保留应用的文件资源和语言回退。

具备 `admin.pages.language-lines.view` 才能打开 `/admin/language-lines`，发布或恢复还需 `admin.pages.language-lines.submit`。选中词条和语言，填入当前已有的数据库覆盖，提交校对后的译文，或恢复文件及回退逻辑。冲突时刷新后再编辑。同一行中其他语言的内容保持原值。

启用 `translate` 后，可用相同宏注册 `openrust_admin::TranslationPreview`。访问 `/admin/translation-preview` 需要 `admin.pages.translation-preview.view`，提交需要 `admin.pages.translation-preview.submit`。表单将原文交给应用[配置的默认翻译服务](./translate.md)，可能产生费用。仅提交公开文本，校对译文后再到译文编辑页发布。

### 按账号试用功能 {#personal-features}

站点设置中的开关影响整个配置作用域。若要让成员只为自己试用已授权的功能，可在启用 `admin` 或 `admin-api` 后注册个人试用页。先在应用 Provider 的 `boot` 中用 `openrust_pennant::Feature::define_value("article-preview", serde_json::json!(false))?;` 定义布尔特性。仅列出可由本人控制的选项，不要放入计费或授权规则。

```rust
use crate::app::models::User;
use openrust_admin::{FeatureSwitches, PersonalFeatures};

impl PersonalFeatures for User {
    const SWITCHES: &'static [(&'static str, &'static str)] =
        &[("article-preview", "文章编辑器预览")];
}

openrust_admin::register_page!(FeatureSwitches<User>);
```

使用 [Pennant 数据库存储](./pennant.md#installation)并运行迁移。为角色授予 `admin.access` 和 `admin.pages.personal-features.view` 查看当前取值，另授予 `admin.pages.personal-features.submit` 操作。访问 `/admin/personal-features` 试用或停用。恢复时删除本人的取值，下次读取重新执行应用规则。读取可能保存默认值。作用域取自登录模型，业务端应使用相同的模型作用域。功能开关不会安装扩展或授予访问权。

## 从路由查找接口文档 {#api-catalog}

`admin.routes.view` 允许成员查看应用的路由模板和 HTTP 方法。仅在 `APP_ENV=local` 下，另有 `admin.routes.inspect` 的成员才能查看名称和简化的处理器及中间件标识。匿名路由可能没有名称。按方法、模块及路径筛选后，可以复制 URI 模板。

在本地授予 `admin.docs.view` 后，成员可以从对应路由打开管理接口文档，查看参数、请求体、响应和错误定义。页面使用与 [Artisan 导出](#openapi) 相同的契约，按当前成员权限筛选操作。没有对应契约的路由不显示跳转。下载当前版本的 `admin.json`，在独立客户端目录执行页面复制的命令生成 TypeScript 类型。使用不同账号时重新下载，服务端仍会逐次检查权限与数据范围。

## 在本地调试接口 {#api-console}

在本地环境同时授予 `admin.docs.view` 和 `admin.console.view`，进入「接口调试」。选择资源和方法，打开端点，按契约填写路径及查询参数组成的 JSON 对象。例如请求 `GET /roles` 时可保留 `{}`。带 JSON 请求体的接口另填正文。调试台检查参数名、路径段、JSON 对象及必填键，业务规则由实际接口校验。直接进入面板使用 `?tab=api-console`，目录别名 `?tab=page-T05` 另需菜单管理权限。

请求使用当前会话和同源管理接口。写入前要确认，确认后会实际修改数据。发送前会重新检查可用操作。响应和耗时留在当前页面，复制示例只包含方法、路径模板及适用的空正文。调试台不接受任意 URL、请求头或文件上传。生产环境不开放调试台。

## 导出资源接口 {#openapi}

`./artisan admin:openapi > admin.json` 将已登记资源、动作及 Web 会话接口导出为 OpenAPI 3.1。未登记业务资源时仍可发现会话和本人权限入口。

启用设置后，先用 `GET /settings` 读取当前账号可见的[设置组](#settings)。以站点为例，`GET /settings/website` 返回可写字段的当前值、修订号和恢复范围。向 `PATCH /settings/website` 提交完整的 `original`、读取时的 `revision` 和只含改动项的 `values`，带上会话 Cookie 与 `X-CSRF-TOKEN`。成功返回 204。遇到 409 时重新读取并核对差异。要恢复站点名，向 `POST /settings/website/reset/name` 提交最新的 `original` 和 `revision`。

导出只包含已注册设置组支持的操作，个人令牌契约不含这些路径。本地接口文档按当前账号过滤。写入需同时具备查看与更新权限。独立客户端可以检查 `x-required-abilities`，服务端在每次请求时重新授权。

收到 JSON 错误时，按 HTTP 状态和 `ApiError.code` 决定下一步，用 `message` 提示用户。可选的 `errors` 按字段列出多条消息。`errors?.["references.0.url"]?.[0]` 读取子表第一行网址的首条错误。写入发生版本冲突时，先刷新并核对快照再提交。

先请求 `GET /session`，保留会话 Cookie，写请求将 `data.csrf_token` 放在 `X-CSRF-TOKEN`。宿主接管登录时按 `data.login` 进入宿主流程，导出中不提供直登的 `POST /login`、`POST /login/code` 和 `POST /login/captcha`。否则按 `login_methods` 选择已启用的方式。登录后使用更新的 Cookie 和令牌，通过 `GET /me` 读取本人权限，通过 `POST /logout` 退出，成功返回 204。每次请求仍由服务端授权。

用 `GET /menus` 读取当前用户的菜单。移动单项时向 `PUT /menus` 提交两个数组，`original` 放原始行，`items` 放修改后的副本。两组资源集合须一致，分别保留原顺序和新顺序。遇到 409 时重新加载再编辑。首层目录为 `group`，后续目录按顺序放入 `subgroups`。响应顶层的 `menu_depth` 是含首层在内的总层数上限。宿主配置 `admin.menu_depth` 默认为 4，可设为 2 至 32 的整数。调低前先移出过深的条目。

菜单管理者可用 `GET /dashboard/pages` 和 `GET /dashboard/pages/{page}` 核对目录。未接入的页面 `target` 为空，访问目标路由时仍须重新鉴权。

角色编辑器读取 `GET /roles` 和 `GET /permissions`。更新或复制角色时，在 `original` 对象中传入保存前的 `name`、`code`、`description`、`abilities`。复制不带成员，遇到 409 先重新加载。清理失效权限的 `POST /roles/{role}/permissions/sync` 使用不同的快照，`original` 为原权限键数组，同时传入最新预览中的角色名和失效子集 `inactive`。

私有附件先查 `GET /media/policy` 的扩展名与 KiB 上限，再通过 `POST /media` 的 multipart 字段 `file` 上传。用返回的编号下载、查看缩略图、裁剪或生成临时链接。保留签名链接的原始查询参数，访问时仍需登录和读取权限。

删除仍被引用的附件返回 409，清理完成返回 204。若返回 202，`data.pending` 列出待清理编号。可通过 `GET /media/cleanup` 复核，再向 `POST /media/cleanup` 提交 `{"ids":[42]}` 重试，每批接受 1～100 个不同编号。

在前端项目中运行 `npx openapi-typescript@7.13.0 admin.json -o schema.d.ts`，安装 `openapi-fetch@0.17.0`。已登录的同源页面可以用生成的类型查询文章。将 `baseUrl` 换成导出文件中的 `servers[0].url`。

```ts
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const client = createClient<paths>({ baseUrl: '/api/admin/v1', headers: { Accept: 'application/json' } })
const { data, error } = await client.GET('/articles', { params: { query: { page: 1, per_page: 20 } } })
```

### 管理自己的 OAuth 客户端 {#passport-clients}

先完成 [Passport 客户端配置](./passport.md#managing-clients)。启用 `admin` 或 `admin-api` 后，在宿主注册页面，类型参数使用 Web 会话的实际用户模型。

```rust
use crate::app::models::User;

openrust_admin::register_page!(openrust_admin::PassportClients<User>);
```

在后台配置中设置 `"passport_redirects": ["https://reader.example.com/callback"]`，只填写受信任的完整 HTTPS 地址。空列表禁止登记。重新编译、刷新配置缓存并重启应用。授予成员 `admin.access` 和 `admin.pages.passport-clients.view` 即可查看本人未撤销的客户端、可申请的授权范围及新令牌有效期。需要登记和撤销时，另授予 `admin.pages.passport-clients.submit`。

在默认界面打开 `/admin/passport-clients`，登记公开客户端时填写名称和与配置完全一致的回调地址。使用授权码和 PKCE，实际授权范围由 Passport 和用户同意决定。撤销前核对编号，撤销会使该客户端的访问令牌和刷新令牌失效，包括其他用户授予该客户端的令牌。页面不显示密钥。

独立客户端读取 `GET /session` 的 `data.profile_available`。仅为真时请求 `GET /me/profile`。以 `subject` 等其他列登录时，资料页不可用，仍可管理本人客户端。

### 用个人令牌调用资源 {#resource-token}

使用[完整用户套件](../getting-started/starter-kits.md#token-management-page)时，有后台权限的成员可从右上角个人菜单打开「个人访问令牌」。后台复用宿主的 `user.api-tokens.index`、`user.api-tokens.store` 和 `user.api-tokens.destroy` 路由。仅 API 预设、缺少任一路由或未编入 Sanctum 适配时，不显示该链接。独立客户端可从 `GET /session` 的 `data.host_methods.api_tokens` 读取同站路径。

先确认密码，再选择允许的能力。新令牌仅在签发响应中显示一次。撤销后，令牌客户端下次访问即失效，浏览器会话保持登录。后台准入和宿主账户权限分别校验，隐藏后台入口不会撤销站点令牌。

使用骨架用户模型时，先运行 `./artisan install:api --without-migration-prompt`，核对生成的文件，重新构建后运行 `./artisan migrate`。自定义模型请按安装器提示核对接入。浏览器请求设置 `credentials: "omit"`，避免自动带上会话 Cookie。生产环境使用 HTTPS。

移动端或服务账号可使用 [Sanctum 个人令牌](./sanctum.md)。宿主须已登记支持令牌的会话用户模型并安装令牌表。在需要开放的资源上声明 `const BEARER: bool = true;`，重新编译。默认关闭，既有会话地址和 CSRF 校验保持不变。

运行 `./artisan admin:openapi --bearer > admin-token.json` 只导出已开放资源。默认前缀下，向 `/api/admin/token/v1/articles` 发送 `Authorization: Bearer <token>`，不要携带 Cookie。以能力前缀为 `article` 的资源为例，读取列表需要账号与令牌同时具备 `admin.access` 和 `article.view_any`。查看受保护的备注还需要双方都允许 `article.fields.secret.read`。令牌不会扩展账号原有权限或记录范围。

使用同一用户模型的专用服务账号，并通过宿主管理令牌的签发、有效期和撤销。会话登录、账号管理和后台队列批次不在此入口开放。异步批次使用会话入口提交，避免令牌失效后任务继续以账号权限执行。

### 搭建独立编辑页 {#independent-editor}

启用博客和论坛后，可以在纯 API 模式下使用自己的编辑页。用会话契约生成客户端，先请求 `GET /session`。宿主接管登录时遵循返回的登录地址。使用密码登录时，让浏览器保留同源 Cookie。登录成功后读取新的 CSRF 令牌，每次写入时发送。同源浏览器可以通过来源信息完成 [CSRF 校验](../the-basics/csrf.md)，没有可信来源信息的客户端必须提交令牌。

用作者会话请求 `GET /me` 和 `GET /menus`。有 `blog-articles` 菜单和 `blog.article.create` 权限时显示文章编辑器，有 `forum-topics` 菜单和 `forum.topic.create` 权限时显示主题编辑器。向相应资源提交 `title` 和 `content`，讨论主题还需传 `kind: "discussion"`。按返回的 ID 读取已保存的草稿。两种编辑器都无需加载内置后台资源和界面 Schema。

遇到 422 时展示字段错误并保留输入。作者失去权限后停止提交，重新核对会话和权限再开放操作。用 `POST /logout` 退出。其他管理员在自己的资源列表中无法读取该作者的草稿。

### 比较两个版本的接口契约 {#openapi-diff}

在两个版本中使用相同的资源、前缀、登录方式和功能开关。分别用 `./artisan admin:openapi` 将输出保存为 `before/browser.json` 和 `after/browser.json`。已开放个人令牌时，再用 `--bearer` 分别导出 `token.json`。只在两次导出都成功后比较同一认证方式的文件。

在开发机或 CI 中安装 [oasdiff 1.46.0](https://github.com/oasdiff/oasdiff/releases/tag/v1.46.0)，分别执行两项检查。

```sh
oasdiff breaking before/browser.json after/browser.json --fail-on ERR --format json
oasdiff diff before/browser.json after/browser.json --fail-on-diff --format json
```

用 `token.json` 替换两处文件名即可检查令牌接口。第一项遇到删除接口、新增必填参数等破坏性变更时返回非零。第二项只要检测到差异就返回非零，包括新增接口。保留两份报告，单独复核 `servers`、`x-ability` 和 `x-required-abilities`。仅改变权限或前缀也可能使现有客户端无法调用。确认变更后重新生成客户端，并用实际角色验证允许和拒绝路径。

## 独立客户端 {#api}

默认前缀为 `/api/admin/v1`，其中 `/api` 跟随宿主 API 前缀。以下路径均相对此前缀。客户端发送 `Accept: application/json`，保留会话 Cookie，写入请求使用 JSON，并将当前令牌放在 `X-CSRF-TOKEN` 请求头中。

第一方前端部署在同站的另一个子域时，在 `bootstrap/app.rs` 启用 `middleware.stateful_api()`，在 `SANCTUM_STATEFUL_DOMAINS` 填写前端主机和端口。在 `config/cors.rs` 的 `allowed_origins` 精确列出含协议的前端来源，启用 `supports_credentials`，覆盖 `sanctum/csrf-cookie` 与实际 API 前缀。仅在全部子域可信时共享 `SESSION_DOMAIN`。生产环境使用 HTTPS 和安全 Cookie。

每次 fetch 都传 `credentials: 'include'`。先请求 `GET /sanctum/csrf-cookie`，再读取后台会话。登录时将 `XSRF-TOKEN` Cookie 做 URL 解码后放入 `X-XSRF-TOKEN`。登录成功后改用新的 `data.csrf_token` 发送 `X-CSRF-TOKEN` 写请求。丢弃旧令牌，写入失败时不要自动重放。

1. 请求 `GET /session`，读取 `data.csrf_token`。若 `data.login` 有值，使用宿主的登录地址和验证流程。
2. 默认向 `POST /login` 提交 `email` 和 `password`。登录后保存新 Cookie，重新请求 `/session` 取得轮换后的令牌和 `data.allowed`。
3. `GET /me` 返回用户编号和能力，`GET /menus` 返回可见入口。`GET /roles` 和 `GET /roles/{role}/users` 分别要求角色管理和成员分配权限。
4. 请求 `POST /logout`，成功返回 204。再次登录前重新获取会话。

例如，应用登记文章资源后，独立客户端可直接调用 `GET /articles?page=1&per_page=20`。`GET /schemas/articles` 为界面提供字段及操作信息。未登录返回 401，权限不足返回 403，限定范围内找不到记录返回 404，字段验证失败返回 422。参阅[身份认证](../security/authentication.md)和[授权](../security/authorization.md)。
