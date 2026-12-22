# OpenRust Admin 验收记录

[逐项核验](#items) · [R7 macOS 逐页账本](admin-r7-pages.md) · [四模块进度](../todo.md#module-progress)

**最近一次用户现场验收未通过。** 整改后的[本机六组流程](#r7-site-workflows)和[页面目录](#r7-page-catalog)已复验。产品完整性、界面与操作体验仍按[现场验收整改](../plans/admin.md#现场验收整改)安排用户复验。

对应[专项计划](../plans/admin.md)。2026-12-18 在 macOS 上从 `dc6d97e79` 起步。以下命令从仓库根目录通过 `python3 -B tests/build_guard.py --workflow admin-core --` 执行，前端和格式检查使用独立工作流 `admin-ui` 和 `admin-format`。

## 2026-12-22 R7 同候选内容业务和浏览器复验 {#r7-candidate-recheck}

以 `2bdb5a213` 的框架及模块运行代码为基线，接续 `79b16aa77` 记录的六组空站和两项受 Blade 变更影响的真实应用复验。macOS ARM，隔离源码 `target/tmp/admin-relations/catalog315`，守卫工作流 `admin-forum-final`。

- 用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client --test blog_reviews -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 均通过。真实 HTTP 走不同作者、审核员和访客，核对草稿隔离、驳回、原稿保护及重提、轻量类型客户端、版本冲突、审核发布和批量回滚。5/5 含两项数据库夹具保护。
- 同一隔离源码用 `--features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`，三库均通过。经实际 HTTP、后台与 Worker 核对发帖和授权回复、版主边界、批量审核、过期批次与重领、举报和申诉。9/9 含两项数据库夹具保护。
- 同清单以 `--features admin-spa,admin-excel --test admin_preview -- --exact preview --nocapture` 复验 WebKit、Chromium、Firefox。以 `--features admin-spa --test admin_links -- --exact resource_links_respect_identity_and_current_permissions --nocapture` 复验三种布局、快捷入口、Blog/Forum 链接、18 种登录语言、RTL 和资源版本。暗色导航在 1440／390 像素分别覆盖 54／54 个页面，两项用例均 1/1。CMS 预览与广告位在本次 Blade 更新后亦用 SQLite 定向复跑通过。
- 上述五个阶段、全仓格式和严格 Clippy 退出码均为 0，日志 `target/tmp/admin-relations/r7-products315.log`、`r7-final315.log`。完整页面动作矩阵、实体设备、用户现场及原生 Linux x64、Windows 发布候选验收仍按待办执行。隔离夹具不调用真实付费服务。

## 2026-12-22 R7 六组空站联验 {#r7-site-workflows}

以 `870804a3c` 的产品源码加本批重启回归，在 macOS ARM 的隔离源码 `target/tmp/admin-relations/catalog315` 运行。工作流 `admin-forum-final`，各用例建独立 SQLite，多个宿主或 Worker 只在该用例内共享库。通过实际 Artisan 迁移与授权、HTTP、Chromium、独立 Worker 和适用的 TypeScript 客户端复验。

| 空站组 | 实测操作与证据 |
|---|---|
| R7-SITE-01 开站和个人工作 | 站长保存站名和简介，写入私人待办，实际关闭并重启宿主。新会话读到相同设置与正文。另一个同角色账号列表无记录，查看及编辑返回 404，原记录无变化。复跑工作台创建、完成、重开、指标重试、个人设置、改密和会话恢复。 |
| R7-SITE-02 团队管理 | 前台分组写入后核对后台角色表保持原值。组织树及任职依最新上级读取，核对受限成员和导出。逐设备及批量撤销后，另一进程旧会话返回 401。 |
| R7-SITE-03 设置与媒体 | 实际上传站点 Logo 后重启宿主，逐字节读回。旧表单返回 409，在用媒体拒绝删除且仍可读。另验证品牌投影、登录策略、目录、字典历史和双进程媒体引用。 |
| R7-SITE-04 通知与任务 | 两副本站内公告、模板版及收件范围，定向投递由独立数据库 Worker 完成。定位失败记录，修正接收者后只重试失败项，成功项重复请求返回 409，收件与尝试数保持正确。团队改派按当前所有者读取。 |
| R7-SITE-05 审计与运维 | 回读当前会话及动作的审计结果，核对异常和风险脱敏及权限。实际可区分队列零数据、未配置和故障，通过后台追踪处理结果。 |
| R7-SITE-06 开发与接入 | 本地 Schema、路由及生成的 API 契约经实际授权，开发页面生产限制仍生效。纯 API 实际无后台页面或脚本，两客户端互读修改见 [R7 用户故事](#r7-workflows)，生成保护及独立资源接入见 [契约回归](#independent-editor)。 |

- 复跑 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client --test admin_install -- --exact --test-threads=1 --nocapture variants::site_keeps_settings_and_private_work_after_restart variants::api_only` 2/2，通过真实进程重启与纯 API。首轮待办夹具遗漏必填的优先级和状态，服务返回 422。补齐输入后复跑，业务校验保持原样。
- 同一验收清单、features 下运行 `--test admin_links`，以 `--exact --test-threads=1 --nocapture` 选中六组对应的 23 项。首轮 22/23。R6 建立的服务健康夹具仍要求链接为空，完整组合已通过 Chat 扩展提供获准的同源入口。修正回归后，API 和浏览器核对唯一 Chat 链接及真实目标 200，独立监控包继续通过允许、拒绝和撤权及空列表。定向复跑两项均退出 0，见 `health315.log`。23 个选中场景全部有通过证据。 工作流日志 `target/tmp/admin-relations/site315b.log`。独立验收格式与两个受影响目标严格 Clippy 均退出 0。
- 下列命令复跑这 23 项。

```sh
./scripts/check --workflow admin-forum-final --source target/tmp/admin-relations/catalog315 --disposable -- \
  cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client \
  --test admin_links -- --exact --test-threads=1 --nocapture \
  login_restores_only_authorized_pages_without_replaying_writes \
  personal_tasks_remain_private_across_browser_and_api \
  personal_profile_and_password_require_the_current_identity \
  account_preferences_and_activity_follow_the_signed_in_member \
  organization_tree_and_assignments_follow_current_parents \
  member_identifiers_are_editable_only_for_authorized_accounts \
  queued_exports_recheck_permissions_and_projection_before_download \
  member_sessions_end_on_the_other_replica_after_one_or_bulk_revocation \
  website_and_brand_share_only_published_media \
  security_settings_preserve_access_and_reject_stale_changes \
  media_folders_preserve_referenced_files_across_replicas \
  dictionary_order_and_history_follow_current_revision \
  message_templates_keep_published_content_across_replicas \
  announcements_preserve_audience_and_history_across_replicas \
  delivery_workers_keep_the_audience_and_version_and_retry_only_failures \
  team_tasks_follow_the_current_assignee_only \
  audit_links_one_session_without_credentials_or_cross_account_disclosure \
  security_events_keep_originals_and_require_a_response_grant \
  exception_groups_hide_secrets_and_only_resolve_current_samples \
  monitor_separates_empty_queues_from_worker_presence_and_audits_each_result \
  service_probes_distinguish_failed_and_unconfigured_queues \
  registered_schema_is_local_read_only_and_reports_foreign_keys \
  route_metadata_and_api_documentation_follow_developer_permissions
```

- 同步 `origin/main` 到 `2bdb5a213` 后，重新核对该版本的 Blade 应用测试、站点重启和健康页，三组退出 0。见 `target/tmp/admin-relations/r7-sync315.log`。
- 本轮是本机空站流程验收。完整的 66 页逐项成功与失败路径、真实触屏和用户现场以及原生 Linux x64、发布候选 Windows 验收单列。

## 2026-12-22 R7 管理页面目录及权限联验 {#r7-page-catalog}

基于 `cef1e253a` 的隔离源码 `target/tmp/admin-relations/catalog315` 加本批，后续 `1c5cb33c1`、`ce184f079` 的改动与本批产品源码无重叠。macOS ARM，守卫工作流 `admin-forum-final`。直接复用博客评论资源、审计下的安全事件和异常面板、成员目录及会话服务。

- 首次在 `APP_ENV=testing` 查询目录时 56 项中 48 项已连接。B03 的旧资源键改到现有 `blog-comments`。J03、J04 接到已有风险与异常读取及操作。M01 选择成员后打开其现有设备会话区，继续受成员管理、会话查看和撤销权限约束。未新增存储或会话机制。初始证据见 `catalog-probe315.log`。
- 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_install -- --exact variants::complete_page_catalog --nocapture`。隔离 SQLite 经真实 Artisan 迁移和授权，管理员从本地环境的 56 个目录编号逐一读取实际入口和字段、筛选、动作清单。Chromium 390／1440 视口逐一打开真实书签，核对目标、正文、加载完成、错误提示和页面横向溢出，四个修正入口均请求对应实际接口。访客返回 401，未知编号返回 404。普通非本地环境仅 T01、T02、T04、T05 保留环境限制。有菜单编辑权的运营账号可读 J03，B03、J04、M01 均未接入其导航，对应直接请求返回 403。两种视口从 M01 选择成员，原设备区自动展开并读到登录记录。
- 前端锁定安装和 TypeScript、Vite 构建、全仓格式与严格 Clippy、独立 Rust 验收目标格式与严格 Clippy、三语文档和站点根路径与 `/docs/` 下 390／1440 宽浏览器检查均退出 0。`admin_menus` 的宿主外链、撤权与旧书签回归亦通过。日志见 `target/tmp/admin-relations/catalog315{b,final,-docs}.log`。
- 这里记录 56 个目录编号的入口复验，登录和个人区 L01～L03、P01～P07 已有各自验收入口。逐页完整操作、R7 现场、实体设备、部署与多平台发布继续按 [R7 待办](../todo.md#module-items)记录。

## 2026-12-22 R7 审核、授权与独立客户端 {#r7-workflows}

候选产品源码 `81b961b9c`，对应交付分支 `cef1e253a` 加本批验收断言。macOS ARM，工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。结合[安装与制品](#r7-macos)，原 13 项用户故事已逐项复验。R7 整体还包括逐页覆盖、现场验收和发布矩阵。

| 场景 | 实测 |
|---|---|
| R7-STORY-04 | `admin_install::variants::api_only` 实际登录轮换、退出和管理 API 状态通过。复制夹具中已登录会话记录，退出后正常请求和再次使用该记录都返回 401。 |
| R7-STORY-05 | `admin_links::blog_archives_preserve_author_media_links_and_rollback` 三库通过实际草稿持久化、回读、软删、永久删除、原地迁入与媒体字节比对。微调、送审和历史稿另由 Blog 审核验收实测。 |
| R7-STORY-06 | `admin_preview::preview` 验证授权后总数、关键词与草稿筛选、排序和第二页。独立客户端验收从实际 Blog 网格检查分页、列搜索和关联过滤。 |
| R7-STORY-07、08 | `blog_reviews` 三库通过两位作者读写隔离。作者修改另一位作者的稿件返回 404。提交无效标题时返回该字段的 422 错误，原正文和整条草稿回读一致。 |
| R7-STORY-09 | 审核员实际发布、撤稿和预约。验证已有公开版本、草稿与访客隔离，批审冲突和失败回滚。 |
| R7-STORY-10 | 三引擎预览以已打开的页面验证撤权后发布返回 403。Blog 在第二进程对已经登录的审核员撤权后也拒绝原操作。 |
| R7-STORY-11 | `admin_relations::independent_clients` 三库复验。Chromium 创建稿件后由只开启管理 API 的另一进程及 OpenAPI 生成客户端修改，浏览器刷新读取相同内容。复验 CMS 有序字段、Blog 主子表、Forum 相关资源和失败输入。 |

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_preview -- --exact preview --nocapture` 退出 0，1/1。WebKit 26.6 的 iPhone 13 模拟宽度、Chromium 153 的 Pixel 5 模拟宽度和 Firefox 155 桌面模式均成功。覆盖 RTL、返回和前进、快捷键、键盘焦点及撤权后的旧页面。见 `r7-review314.log` 首条命令。
- 使用 `ADMIN_CLIENT_DIR` 指向 `target/tmp/admin-resource-hooks/client` 后，`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test blog_reviews -- --test-threads=1 --nocapture` 退出 0，5/5 含两个夹具保护断言。相同 features 的 `--test admin_relations -- --exact independent_clients --nocapture` 三库退出 0。数据库归档回归用 `--features admin-spa --test admin_links -- --exact blog_archives_preserve_author_media_links_and_rollback --nocapture`，网络两库走现有 MySQL、PostgreSQL 隔离脚本。CLI、退出码、浏览器和严格 Clippy 见 `r7-workflow314e.log`、`r7-workflow314f.log`。
- 本批覆盖原用户故事及框架的代表性工作流。66 页的成功与失败矩阵仍按页号核对，实体设备及 Linux、Windows 正式候选留在 R7。

## 2026-12-22 R7 macOS 安装、制品与后台浏览器 {#r7-macos}

候选产品源码 `81b961b9c`，后续 `ee4ab7d30` 和 `8818aaa2d` 的变化限于验收、指南及交接。macOS ARM，构建守卫 `admin-forum-final`，SQLite 数据库，候选在隔离应用上启动。以下实测仅计入表列 R7 场景，现场、实体设备、Linux 和 Windows 发布候选验证及六组整站操作保留待办。

| 场景 | 实测 |
|---|---|
| R7-STORY-01 | `cargo tree --locked -p openrust --no-default-features -e normal` 退出 0，普通依赖树没有 `openrust-admin` 或 Admin 客户端资源依赖。 |
| R7-STORY-02 | `variants::bundled_ui` 1/1。空站迁移、授权、HTTP 健康页、登录与后台路由可操作，JS、CSS 的 HTTP 响应与预构建资源逐字节一致。 |
| R7-STORY-03 | `variants::api_only` 1/1。`/admin`、深链及两项 UI 资源返回 404，登录、后台 API 和授权可用。再构建 `admin-api`，用 Python mmap 在二进制中查找 33 字节 `admin.js` 及整份 `app.css` 字节，均未找到。内置 UI 同样检查均找到。两种本机开发制品分别为 335,037,872 和 340,709,024 字节。 |
| R7-STORY-12 | 实际运行应用的 PATH 指向只放制品的宿主目录。已嵌入的资源仍可通过 HTTP 加载，Chromium 能登录和执行管理操作。 |
| R7-STORY-13 | [独立制品搬迁](#rendering-modes)已用 `admin,standalone` 复验。SQLite 安装及角色授权后，Blade 与 Inertia 两种宿主在独立目录启动并登录、访问后台深链、刷新。 |

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_install -- --exact variants::browser_sync --nocapture` 退出 0，1/1。通过真实 Chromium 检查默认菜单、通知、成员与组织树、后台表单交互及流程集成。三个安装模式日志分别见 `r7-macos-311.log` 和 `r7-macos-browser313.log`。本机通过范围仍以这些用例实际断言为准；Blog、Forum 真实工作流与双客户端按 R7 后续场景联验。

## 2026-12-22 R6 视图和前端资源共存 {#rendering-modes}

基线 `ea96939f3` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。按固定 Laravel Rust v0.3.0 的视图与 Vite 装配核对前端边界。显式登记的 `RenderingStatus<S>` 复用框架的 Vite 与视图入口，两种模板功能独立编译，默认应用可继续使用 Blade。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_install -- --exact variants::rendering_modes --nocapture` 退出 0，1/1。实际 Artisan 迁移及授予后台权限后，搬迁独立制品，再分别启动 Blade 首页与 Inertia 首页。Chromium 在 390、1440 宽度访问首页，登录到独立后台，检查嵌入的 JS、CSS、深链及刷新。开启 Inertia 时实际收到 Welcome 的 X-Inertia 响应，浏览器加载现有 Vite 构建入口。宿主运行路径无 Node。MiniJinja 的专用模板实际输出 42，错误模板返回渲染失败，后台不返回模板内容或原始错误。证据见 `render309b.log`。
- 默认无两种适配器、分别单开及同时启用的 Admin 检查通过。验收目标严格 Clippy、最终源码全仓格式与严格 Clippy 通过。Blade 和 Inertia 各自通过 npm 类型检查和构建，三语 VitePress 站点在根和 `/docs/` 基址实测桌面及窄屏模块文档。见 `render309c.log`、`final309.log`、`frontend309b.log`、`frontend309c.log`、`docs309.log`。
- 本批渲染夹具用 SQLite。浏览器为本机 Chromium，Inertia SSR 只核对配置展示。实际 SSR Node 进程、其他浏览器、实体移动设备及正式发布矩阵仍随 R7。

## 2026-12-22 R6 网络与命令诊断 {#network-probes}

基线 `f248dfd5d` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。按 [Ethereum JSON-RPC](https://ethereum.org/developers/docs/apis/json-rpc/#eth_chainid)、[gRPC 健康检查协议](https://grpc.io/docs/guides/health-checking/) 和 [Artisan](https://laravel.com/php/docs/13.x/artisan#tinker) 核对。宿主登记具名连接和固定检查。Web3 沿用原连接管理器，gRPC 客户端使用现有拦截器和 TLS 装配，命令检查读取现有的 Artisan 帮助。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_runtime_probes -- --exact named_runtime_probes_use_real_services_and_recheck_access --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 1/1。HTTP 双进程、Artisan 迁移和 Chromium 390。Web3 在独占 Docker Anvil v1.5.1 上核对链 ID 31337，错误链 ID 被识别，响应挂起返回超时，未登记连接返回 404。结果不含 RPC 地址。夹具只查询链 ID，不使用账户或发送交易。
- 真实 Tonic 服务报告可服务、不可服务、未知服务。带已登记拦截器的客户端通过服务端鉴权，未附授权的客户端被拒绝。后台不披露元数据、上游地址或错误细节。Tinker 读取实际注册命令并执行固定的 `inspire` 探针，其他操作返回 422。EVM 地址工具从核心帮助取得真实登记状态，只有读取入口。撤权后两个已登录会话的探测和工具访问均被拒绝。
- 默认应用、无适配器的 Admin、四种单开组合和验收包严格 Clippy 通过。全仓格式、严格 Clippy、三语站点与两基址 390、1440 宽浏览器通过。日志 `runtime308a.log`、`runtime308b.log`、`strict308.log`、`docs308.log`。生产 RPC、gRPC TLS 证书配置、交互式控制台和发布环境另验。

## 2026-12-22 R6 支付和订阅账单 {#billing-operations}

基线 `6505f66af` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。核对 [Laravel Cashier](https://laravel.com/php/docs/billing) 的订阅、账单与业务主体，以及 [Paddle Webhook](https://developer.paddle.com/webhooks/about/how-webhooks-work/) 的事件身份约定。沿用 Pay 的商户管理、整数分及退款编号、Cashier 的投影和命令路径。后台由宿主登记和鉴权，服务端给出商户、原单、预期金额、已批准退款及计费主体。Cashier 的单账单读取同时按渠道账户和业务主体限定，读已提交写库；本批无新表及迁移。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_billing -- --exact payment_and_billing_follow_host_scope --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 1/1。真实应用 HTTP 多进程、Artisan 迁移和 Chromium 390、1440。Pay 经过实际 PayManager 和自定义测试驱动，在两进程中使用同一商户、订单和退款编号。金额不一致时拒绝，查询不存在的退款返回 409，重试保留同一编号。页面核对渠道状态及整数分，未经登记的业务引用拒绝，不回显驱动原始数据。
- Cashier 实际发送 Stripe 兼容 HTTP 到回环夹具，并走现有签名验证及业务 SQL 事务。重复发来同一事件时不再查询供应商，也只保留一条业务记录。第二进程读取同一账单并显示 1234 个货币最小单位，另一主体读取同一编号返回 404。按宿主授权核对订阅后，另一进程读到更新状态。账单地址和凭据无回显。宿主只读模式拒绝退款及订阅同步，撤销提交权限后两个现有会话均拒绝写操作。
- 分别构建关闭两项、仅 Pay、仅 Cashier，通过验收包严格 Clippy。全仓格式与严格 Clippy、现有 Pay 与 Cashier 的本机回调回归、三语站点和两基址 390、1440 浏览器验收通过。证据 `billing307d.log`、`strict307.log`、`native307.log`、`docs307b.log`。Admin 协议夹具使用测试驱动和 Stripe 兼容回环服务，真实商户、付费退款、Admin 对真实 Paddle 帐户和正式发布另验。

## 2026-12-22 R6 Webhook 接收、投递和端点 {#webhook-operations}

基线 `5d387daeb` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。参考 [Spatie Webhook Client](https://github.com/spatie/laravel-webhook-client) 的接收配置边界及 [Spatie Webhook Server](https://github.com/spatie/laravel-webhook-server) 的队列投递与尝试处理。宿主登记 `WebhookScope` 及页面，浏览器只提交操作和记录编号，权限按页面的读取与提交授予。读写通过现有数据库存储、注册策略、持久派发或恢复命令及既有 Worker。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol -- admin_ --nocapture --test-threads=1`，6/6，退出 0。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各两个用例，各独立库。接收端送入真实验签请求，模拟独立 Worker 持有处理租约时退出，耗尽后从 Admin 查看记录、配置及历史。两进程提交同一重放，一次登记成功，另一次 409。审计操作者来自登录账号。既有派发和独立 Worker 处理一次，读取并核对原始数据，后续派发无新任务。两个旧会话撤销提交权限后同为 403，继续可读。
- 出站端通过真实后台暂停及恢复已登记端点，旧修订返回 409，未登记端点返回 404。真实本机接收夹具先返回 503，后台读到失败和 HTTP 状态，发起重放时只登记。既有恢复命令将一条记录入队，独立 Worker 完成后接收方总请求数从 1 增至 2，再执行发送时无额外请求。撤权后两个已登录会话提交均为 403。其他范围通过现有仓储及命令隔离。后台 HTTP 与 Chromium 390、1440 页面核对记录和状态，正文、目标 URL、签名凭据无回显。日志 `webhook306d.log`。
- 默认应用和 Admin 无 Webhook、分别启用 Client 或 Server、独立验收包严格 Clippy、现有接收和出站重放协议回归及全仓格式与严格 Clippy 均退出 0。三语站点 VitePress 构建，根路径与子路径的 390、1440 宽模块页面验证通过。见 `native306.log`、`strict306.log`、`docs306.log`。本批使用本机签名和接收夹具，生产 Webhook 目标、发布制品和现场验收另验。

## 2026-12-22 R6 AI 模型、网关和 Bedrock {#ai-operations}

基线 `6b22a66a1` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。参考 [Laravel AI SDK](https://laravel.com/php/docs/ai-sdk) 的具名提供者、[LiteLLM 的模型别名及用量面板](https://docs.litellm.ai/docs/simple_proxy) 和 [Amazon Bedrock Converse](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_Converse.html)。沿用本仓 AI Manager、网关路由与账本，各页面由宿主显式登记。后台读模型绑定、路由顺序、配置上限和最近使用状态，不主动调用供应商。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_ai -- admin_ai_reports_routes_usage_and_failures_from_existing_gateway --exact --nocapture`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各独立空库，真实双 HTTP 进程和 Artisan 迁移，Chromium 390 页面复验。网关调用本机 OpenAI 兼容协议和 AWS Bedrock Converse 的实际出站路径，持久化输入和输出 Token，另一进程可读取近期记录。上游 HTTP 400 在后台可见，正文、凭据和供应商错误细节没有回显。可见具名提供者和目标顺序，网关把请求的输出上限从 200 收敛到配置的 32，实际线协议确认。
- 重新迁移启用预算与计费后，后台显示配置的每日上限。真实模型路径完成一笔夹具账单，`artisan ai:gateway:usage:list --billing --limit=1` 读取到结算记录。网关关闭时状态明确，模型代理路由返回 404。启用网关但关闭用量时不读取最近记录。原有两个登录会话跨进程撤销页面权限后均收到 403。日志 `ai305d.log`、`ai305-mysql.log`、`ai305-postgres.log`，均退出 0。本批局限于本机协议夹具，未向真实账号产生模型调用或费用。
- 验收包严格 Clippy、默认关闭和仅 AI／网关编译、全仓格式与严格 Clippy、三语站点和 390、1440 宽双基址浏览器验收退出 0。见 `check305.log`、`strict305.log`、`docs305.log`。外部模型账号、发布与生产吞吐另行验收。

## 2026-12-22 R6 论坛后台文本审核 {#forum-screening-current}

基线 `5f1e56b22` 加本批，macOS ARM，隔离源码 `target/tmp/admin-relations/host296`。与 CMS 的论坛发布与时间投影联验。使用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- <driver> --exact --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 1/1。见 `forum304-{sqlite,mysql,postgres}.log`。实际后台审核、视图、数据库队列、独立 Worker 及本机内容审核协议夹具共同验证部分回执、重复和迟到回执、内容修订后的审核以及人工批准和拒绝。旧批次不得提交部分决定，发布时刻也不会残留。中断、过期、原批次显式重试及只产生一次回执通过。配置缺失时入口返回可识别错误，仍可人工审核。窄屏浏览器、内容授权与撤权证据见同一日志。本批未调用真实审核服务。三语 CMS、论坛流程及严格检查的入口见 [CMS 组合装配](cms.md#public-sources)。

## 2026-12-21 R6 OpenTelemetry 和 New Relic {#telemetry-status}

基线 `2e26c56ac` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。复用本仓内建追踪、New Relic OTLP 导出器及其现有计数。参考 [New Relic 的 OTLP 接入契约](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/)。后台页面由宿主登记，不主动刷新出站队列。配置和计数仅反映本应用进程，收集端是否接收由实际出口证据确认。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test telemetry -- admin::telemetry_page_correlates_requests_without_exposing_credentials --exact --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各单独空库。真实 Admin HTTP 双进程、Artisan 迁移、独立本机 OTLP 收集器和 Chromium 390 宽。无配置时明确显示停用状态。开启后，后台请求的响应编号与两路追踪中的 `openrust.request.id` 一致，名称使用匹配路由模板。外部提供的请求编号仍按 HTTP 契约返回，采集记录中未出现。New Relic 真实指标已接收，指标未携带该字段。收集器拒绝一次追踪后，后台失败计数大于零。凭据、出口地址及外部编号通过页面与协议边界分别核对，撤权后两个进程中的旧会话均返回 403。见 `tele303f.log`、`tele303-mysql.log`、`tele303-postgres.log`，均退出 0。
- 初测确认两类导出器的字段约定不同。验收夹具分别解码原生与 New Relic OTLP，保留既有共享敏感内容检查。原生追踪在创建时写入框架生成的请求编号，在匹配路由后更新已有 Span 的名称，复验请求关联、外部 Propagation 和路由模板。
- 默认关闭、OpenTelemetry 单开、New Relic 单开、HTTP 观察与失败边界的框架回归、验收包及全仓严格检查通过。三语内容、站点构建、390 和 1440 宽两基址浏览器复验通过。见 `check303b.log`、`strict303.log`、`docs303.log`。本批使用本机协议夹具，生产收集平台账号、多副本统计聚合和正式发布另验。

## 2026-12-21 R6 日志、指标与异常 {#runtime-diagnostics}

基线 `93a09786e` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。Pulse 与 Telescope 保留各自的授权入口，参考 [Laravel Pulse](https://laravel.com/php/docs/13.x/pulse) 和 [Laravel Telescope](https://laravel.com/php/docs/13.x/telescope)。Pail 通过应用显式登记的 `LogEvents` 页面消费现有捕获。读取最近一个活动捕获文件的末尾 64 KiB，最多 20 条完整记录，后台只返回时间、来源、级别和符合格式的请求编号。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_observability -- diagnostics_use_runtime_data_and_respect_permissions --exact --nocapture`。实际 HTTP 双进程、Artisan 迁移、独立 Pail 采集和 Chromium 390 宽。无捕获时显示状态。有捕获时摘要与响应中的 `X-Request-Id` 一致。后台正文与 JSON 未出现探针日志正文、令牌值或请求路径。真实 Pulse 采集接口经写入和摄取后显示样本，第二账号从目标接口收到 403，工作台也不显示入口。实际服务器异常进入 Telescope，后台摘要及栈帧未回显异常内容。旧会话跨进程撤权后访问 Pail 和异常栈帧均收到 403，关闭采集的独立进程返回 `enabled: false`。
- SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 1/1，退出 0。日志 `observe302e.log`、`observe302-mysql.log`、`observe302-postgres.log`。早期夹具误用自选编号，改为验证框架实际编号。早期窄屏复验的 20 条窗口被调试事件填满，最终隔离夹具通过 `LOG_LEVEL=warning` 重跑，保持真实窗口和断言。
- `cargo test --locked -p openrust-pail --test files --test capture` 退出 0，验证多进程追加、捕获读取错误、64 KiB 窗口、最近文件、尾部残缺记录与符号链接。见 `observe302d.log` 的原生测试阶段。
- 验收包严格 Clippy、默认关闭与仅开启 Pail 编译、全仓格式和严格 Clippy、三语站点与 390、1440 宽根路径和子路径浏览器验收均退出 0。见 `check302.log`、`strict302.log`、`docs302.log`。本批未测大规模持续采集、外部 OTLP 出口及正式发布制品。

## 2026-12-21 R6 搜索索引与操作审计 {#search-audit}

基线 `35e482a14` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。参照 [Laravel Scout](https://laravel.com/docs/13.x/scout)和 [Meilisearch v1.15.2](https://github.com/meilisearch/meilisearch/releases/tag/v1.15.2)，使用本仓 Search 与 Scout 的导入命令、框架队列及现有批次库。宿主登记允许维护的模型，Worker 从主连接重新加载账号并复核 Admin 准入、页面及提交权限。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_indexes -- index_batches_follow_publication_and_authorization --exact --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各用独立空库与本机固定版 Meilisearch。未登记模型返回 422。排队后撤权返回 403，独立 Worker 复核授权后记录失败，引擎里未出现该索引。授权恢复后从现有失败入口重试，另外登录 Chromium 390 宽完成 Scout 重建。最终两个索引各一条可见记录，隐藏草稿未进入。批次分别显示成功 1、待处理 0、失败 0、可重试 0，失败表没有留项。见 `index301e.log` 及 `index301{mysql,postgres}.log`。
- 首轮导入和重试均完成，但普通批次仍保留曾失败的计数。使用框架已有的成员跟踪后复验成功数、失败数和可重试数，无需修改批次统计实现。重建按导入命令现有语义处理。嵌套索引任务跟随各自队列，普通批次显示导入命令的进度。
- `--features admin-spa --test admin_links -- audit_links_one_session_without_credentials_or_cross_account_disclosure --exact --nocapture` 三库各 1/1。两 HTTP 进程及实际浏览器验证登录请求关联、凭据脱敏、跨账号隔离、导出撤权、按日志组和保留期清理。见 `audit301{,mysql,postgres}.log`。
- 验收包严格 Clippy、默认关闭模式、全仓格式和严格 Clippy、三语构建和 390、1440 宽下根路径及子路径模块页均退出 0。见 `nested301.log`、`off301.log`、`strict301.log`、`docs301.log`。真实托管搜索、生产数据规模、外部搜索认证与正式发布另验。

## 2026-12-21 R6 SQS、Horizon 与 Redis {#queue-drivers}

基线 `316a87e45` 加本批，macOS ARM，守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。本批复用现有 Queue、Cache、Horizon 与后台操作。命令 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_queue_drivers -- <用例> --exact --nocapture`。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 分别为每条用例创建空库。所有队列和缓存请求只访问本机测试服务。

- `sqs_retry_and_worker` 使用独立 ElasticMQ 的 reports 队列和两个 HTTP 进程。撤权 403 时不入队，恢复后重试进入原队列，重复重试不添加第二条。暂停时 Worker 无法领取，恢复后独立 Artisan Worker 消费，失败仍使用同一 UUID 回写。后台清单不带任务私有内容。见 `sqs300a.log` 和 `queue300-*-sqs_retry_and_worker.log`。
- `redis_scopes_and_horizon` 使用 Redis 8、独立 Horizon 主进程和 Worker。队列面板发起失败任务重试，Horizon 统计收到失败结果，原失败 UUID 在业务库保持一致。撤销宿主运维权限后旧会话隐藏入口、Horizon 请求 403。使用 `horizon:terminate` 正常退出本夹具进程。
- 同一用例检查 Redis 仓储名和驱动、锁状态与精确键失效。附加任意键返回 422，登记范围仅删除目标键，保留邻近键、另一应用的前缀和锁。见 `horizon300c.log` 与 `queue300-*-redis_scopes_and_horizon.log`。调试宿主首轮超过 Horizon 默认内存，隔离夹具将主进程与 Worker 上限设为 512 MiB 后通过。
- 验收包严格 Clippy、全仓格式和严格 Clippy 退出 0。三语 VitePress 构建、根路径及子路径的 390 和 1440 宽页面通过。见 `nested300.log`、`strict300.log`、`docs300.log`。真实 AWS 账号、实际生产内存与吞吐按发布环境另验。

## 2026-12-21 R6 实时广播与聊天 {#realtime-chat}

基线 `1ac8f0a0b` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。参考 [Laravel Reverb](https://laravel.com/docs/13.x/reverb)和 [Pusher HTTP API](https://pusher.com/docs/channels/library_auth_reference/rest-api/)。后台复用现有广播端点、签名和 HTTP 客户端。查询只取 Reverb 的有效订阅连接数，宿主配置决定出站目标，返回结果限制为小型 JSON。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_realtime -- reports_reverb_connections_and_opens_chat --exact --nocapture`。实际迁移、三个账号、两个 HTTP 进程及内嵌 Reverb，分别在 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 运行。未监听时显示连接失败，监听后数量 0，真实 WebSocket 订阅后为 1 和 2，断开后回到 1。返回不包含应用密钥。撤销查看权限后两个现有会话的请求均返回 403。见 `chat299b.log`、`chat299mysql.log` 及 `chat299postgres.log`。
- 三库用已登录管理员从工作台打开 Chat。Chromium 390 宽跟随同源新标签页并收到真实连接状态。第三个管理员订阅别人的私有频道返回 403，查询其本人和发送者之间的会话为空。接收方收到不含正文的 WebSocket 事件，再从有权限的历史接口读取消息。关闭 Reverb 后新消息仍持久化，重启后接收方读到两条历史消息。
- 验收包严格 Clippy、Admin 关闭默认特性检查、Chat 原生回归、全仓格式及严格 Clippy 退出 0。三语内容、VitePress 构建、根路径和 /docs/ 下模块页、390 和 1440 宽检查通过。见 `nested299.log`、`off299.log`、`native299.log`、`strict299.log` 和 `docs299.log`。
- 本批为本机测试。生产反向代理、跨主机扩展及发布联验见相应待办。监控连接数仅对应已生效订阅，不用于推定在线人数。

## 2026-12-21 R6 短信与 SES 邮件 {#mail-adapters}

基线 `6fe6dcc8e` 加本批，macOS ARM，守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。后台使用宿主选定的命名邮件器。默认 SMTP，支持 `ses`、`ses-v2`，模板、验证码和试发共用已有邮件器。参考 [Laravel 邮件传输](https://laravel.com/docs/13.x/mail)，复用框架的 SES 适配。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_ses -- --nocapture` 在 SQLite 通过 3 项，另用 MySQL 8.4.13、PostgreSQL 18.7 分别加 `admin_uses_the_configured_mailer --exact` 通过。真实 Artisan 迁移与授予后台角色，两 HTTP 进程共享发件设置。SES v1 实收一条 SendRawEmail 表单请求，SESv2 实收一条 /v2/email/outbound-emails 请求，收件人均为当前登录邮箱。夹具收据返回后才确认成功。配置缺失或不支持返回 503，撤权返回 403，拒绝阶段零出站。见 `ses298f.log` 和 `ses298{mysql,postgres}.log`。
- 将目标换为 `--test admin_sms -- --test-threads=1 --nocapture`，4 项通过。使用本机 SMTP 和短信 HTTP 夹具，检查账号试发、队列 Worker、已送达与重试状态、失败保护、限流、脱敏和 Redis／文件缓存的现有配置。短信不访问真实供应商，生产邮件送达率、真实凭据和付费投递另验。见 `sms298.log`。
- `--features admin-spa,admin-excel --test admin_install -- variants::browser_sync --exact --nocapture` 通过，确认 SMTP 仍可在实际内置后台试发。三语构建、390 和 1440 宽、根路径和 /docs/ 页面通过。无默认功能 Admin 检查、验收包严格 Clippy、全仓格式与严格 Clippy 退出 0。首次走到媒体批量上传时，行在网络响应前仍显示等待。复跑改为先等待真实的 HTTP 201，再校验上传和重试结果。见 `browser298recheck.log`、`ui298.log`、`docs298.log`、`off298.log`、`nested298.log`、`strict298.log`。
- 首轮暴露 Cargo 复用验收库时保留旧快照的编译期路径。已改为运行时从当前目录定位，经守卫校验才允许访问。先前 Pennant、站点开关和译文实测核对为实际候选源码。邮箱环境变量未进入包默认配置时，首次诊断实际选用了 SMTP。现由 Admin Provider 在同步配置阶段读取 `ADMIN_MAILER`，宿主显式设置优先。

## 2026-12-21 R6 应用译文及翻译预览 {#translation-management}

基线 `2bc6da4e8` 加本批，macOS ARM，守卫 `admin-forum-final`，隔离宿主 `target/tmp/admin-relations/host296`。复用 [Spatie 数据库翻译来源](https://github.com/spatie/laravel-translation-loader)对应的本仓词条表、框架 Localizer 和 Translate 扩展。读请求重新装载小型语言组，数据库覆盖从主连接读取，沿用文件和语言回退。编辑限于宿主登记且预置的词条，更新在行锁内核对当前译文。预览拥有独立权限且只把明确提交的原文交给默认翻译服务。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client,admin-excel --test admin_databases -- language_lines::publish_and_preview --exact --nocapture`。分别在隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 执行。Artisan 实际迁移语言表并为测试用户赋权，启动两个 HTTP 进程。法语优先走语言协商，西语缺失时回退，发布后另一进程立即读到结果，保留同一行的另一语言，恢复后文件值重新生效。伪造语言返回 422，陈旧编辑 409，撤权 403。三库均 1/1，见 `lang297a.log`、`lang297mysql.log` 和 `lang297postgres.log`。
- 同一三库回归中，未配置翻译服务返回 503，无效语言返回 422，撤权返回 403。Chromium 390 宽先取待校对译文，再人工发布与恢复，两进程读取及表行数均对照。翻译使用本地替身。生产服务计费、跨主机部署延迟、正式发布和用户现场验收待单独核对。
- 默认及单开 `localization-database`、`translate` 的依赖树均无 Admin，`admin-api` 下启用相应后台适配。全功能 Admin 检查、验收包严格 Clippy、全仓格式和严格 Clippy 通过。三语文档内容、站点构建、根路径和 /docs/ 下的 390、1440 宽模块页均通过。见 `recheck297.log`、`tree297*.log`、`nested297.log`、`strict297.log`、`docs297.log`。

## 2026-12-21 R6 站点开关及个人试用 {#personal-switches}

基线 `a0f8dc3c7` 加本批，macOS ARM，守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。参考 [Pennant 作用域](https://laravel.com/docs/13.x/pennant)与[按作用域管理特性](https://github.com/laravel/pennant/blob/1.x/src/PendingScopedFeatureInteraction.php)，复用本仓 Feature 与 Settings，个人试用与站点策略分开。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client,admin-excel` 加下面的目标。每个目标单独使用 SQLite、MySQL 8.4.13、PostgreSQL 18.7，后两者分别用 scripts/fixtures 的临时库。三库各两项退出 0。

- ADM-ADAPTER.11 追加 `--test admin_links -- package_catalog_matches_artisan_and_does_not_activate_features --exact --nocapture`。复验[站点扩展开关](#extension-switches)，核对 CLI 与管理页面，取消预览版本不变，授权后收窄 PDF 规则，另一副本上传 422，陈旧写 409，恢复后 201，检查审计与权限。见 `settings296{,mysql,postgres}a.log`。
- ADM-ADAPTER.12 追加 `--test admin_databases -- pennant::personal_switches --exact --nocapture`。宿主以用户模型注册编辑器试用，第二个 HTTP 进程通过真实请求读到 preview，另一账号保持 classic。内部键不展示，伪造全局范围、他人 ID 或未开放键不能写入。撤权后重新检查读取和写入。恢复时只移除本人覆盖，行数由 2 变为 1，读取再按宿主规则。Chromium 390 宽实际启用和恢复。见 `pennant296{,mysql,postgres}a.log`。
- 普通依赖树核对默认、单独 pennant 和 admin-api。关闭时应用不引入后台，单开 Pennant 无需 Admin。宿主显式注册页面，不改变全局功能或授权逻辑。未测生产跨主机延迟、外部设备或单拆完整预设必需依赖。
- Admin 关闭模式、全功能严格 Clippy、嵌套验收包格式与严格 Clippy、全仓 `--final-checks` 均退出 0。三语检查与站点构建通过，根路径和 /docs/ 各 7,305 个链接、390 和 1440 宽模块页通过。见 `off296.log`、`lint296a.log`、`nested-merged296.log`、`strict296.log`、`docs296a.log`。

## 2026-12-21 R6 缓存驱动与私有媒体转换 {#storage-cache}

基线 `f4862d981` 加本批源码，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host294`。参考 [DynamoDB GetItem](https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_GetItem.html)、[媒体副本](https://spatie.be/docs/laravel-medialibrary/v11/converting-images/defining-conversions)与 [ravif](https://docs.rs/ravif/0.13.0/ravif/)。使用已有缓存、文件系统和图片能力，未引入新依赖或新表。下列验收命令退出 0，日志在快照上级目录。嵌套包命令前缀为 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel`。

- 07。追加 `--test admin_databases -- dynamodb::cache_panel --exact --nocapture`。SQLite 站点、独立 HTTP 进程和 DynamoDB Local。默认文件仓储、改用 editorial 别名、缓存配置、双副本读取、缺表探测失败、恢复读取均通过。移除查看或清理权限 403，伪造键 422，未知别名 404。390 宽度 Chromium 按登记别名清理返回 204，强一致读核对另一个前缀及相邻键原值保留，未透出连接和私有键，SQL 表清单不变。DynamoDB 只作缓存，SQL 模型和迁移的独立证据见[结构浏览](#schema-generator)、[模型生成](#generator-boundaries)及[资源事务](#transaction-jobs)。共享容器夹具另跑不带功能选项的 `--test driver_runtime -- dynamodb_local dynamodb_partial_failures --exact --nocapture`，2 项通过。见 `dy294a.log`、`driver295a.log`。
- 08。追加 `--test admin_storage -- media --exact --nocapture`，在 SQLite 站点和 SeaweedFS 私有桶，核对目录与桶探测、设置更新、未授权对象请求、失去桶配置、恢复访问。双副本分别转换本地和 S3 原件为 WebP、AVIF，检查文件头、PNG 原件字节和附件数量，缩略图、头像、引用与清理仍按原盘。仍有远端引用时回滚按预期拒绝。见 `store295a.log`。
- 09、10。`cargo test --locked -p openrust-admin --no-default-features --test session -- media::` 2 项通过。AVIF 未编入时无该选项，直接请求 404。非本人、撤权和不可用盘不能导出，损坏图片 422。使用 `--all-features --features openrust/avif` 再跑 session、access，75 项通过，原 3 项手工预览忽略。覆盖四种 MIME、禁止缓存和内容嗅探。见 `media295a.log` 和 `media295on.log`。
- 三库双副本。嵌套前缀追加 `--test admin_links -- media_folders_preserve_referenced_files_across_replicas cache_invalidation_respects_registered_scopes_and_application_prefixes --exact --test-threads=1 --nocapture`。SQLite 两项通过。MySQL 8.4.13 首轮缓存通过，媒体初始化复用同一临时库触发测试管理员邮箱唯一约束。保留断言，按用例分别用 `scripts/fixtures/mysql_acceptance.py`、`postgres_acceptance.py` 提供一次性独立数据库。MySQL、PostgreSQL 18.7 各两项通过。浏览器拖放 PNG 和 PDF，只有图片列出转换菜单，实际下载 AVIF 并从另一个进程解码为 1×1，PDF 转换 422。核对原件及引用、批量移动和删除，复验数据库缓存的前缀隔离与锁。见 `links295a.log`、`links295mysqla.log`、`links295{mysqlmedia,postgrescache,postgresmedia}b.log`。
- 两次前端构建、Admin 严格 Clippy、验收包格式及专项严格 Clippy、全仓守卫 `--final-checks` 通过。三语内容、VitePress 构建、根路径和子路径各 7,299 个锚点及 390、1440 宽度模块页通过。见 `ui294.log`、`ui295.log`、`lint295a.log`、`nested-merged295.log`、`strict295.log`、`docs295a.log`。
- 使用本机容器，不涉及真实 AWS 账号、跨主机限流或生产负载。仅为现有支持的图片提供私有副本，不放宽 AVIF 原件上传。默认应用不装后台，Admin 完整预设随包带驱动，未声称可单独卸载其必需依赖。

## 2026-12-21 R6 后台 Passport 客户端管理 {#passport-clients}

macOS ARM，`f8f4b405f` 加本批源码，在 `target/tmp/admin-relations/host293` 用构建守卫和独占工作流 `admin-forum-final` 验收。对照固定版[身份认证](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)、[Passport 客户端管理](https://laravel.com/docs/13.x/passport#managing-clients)和[撤销语义](https://www.rfc-editor.org/rfc/rfc7009.html)。沿用页面、工具表单、Passport 归属查询和令牌撤销机制，无新表和第三方依赖。

- `cargo tree --locked -p openrust -e normal --no-default-features` 分别不带功能、加 `--features passport`、加 `--features admin-api`。依次没有两包、只有 Passport、同时有两包。后台预设的单独停用拒绝、后台停用重编和重装见[认证依赖联验](#sanctum-cycle)。宿主未显式注册页面时不开放客户端管理。
- `python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_passport -- owned_clients --exact --nocapture`，MySQL 8.4.13 内外各 1 通过。复用 Passport 宿主，登录标识 77、88 与模型主键 1、2 分离。未登录 401、无后台授权和只有查看权提交 403。回调空清单和越界地址 422，精确批准后登记公开客户端。只列本人，其他成员撤销 404，不返回密钥。授权码同意并以 PKCE 换取 `read`，显示访问 60 秒、刷新 180 秒，核对实际签发范围与期限。撤销权限回收时提交 403，原令牌仍有效。恢复权限后撤销成功，再提交 404，资源访问 200 变 401，刷新报 401 `invalid_client`。
- 首轮移动端实测发现认证列为 `subject` 时资料接口的 401 导致前端反复检查会话。复用服务端资料能力判断，保留自定义改密路径，避免将 `subject` 当作 `users.id`。390 宽度 Chromium 登录后操作登记和撤销、重新加载确认列表，未见失败响应。对照原 Passport `--test authorization_code -- mysql_real_session_consent_pkce_confidential_and_single_use_code --exact` 同一隔离 MySQL 夹具通过。
- `cargo test --locked -p openrust-admin --test session --test access` 配合 `--no-default-features`、`--all-features` 分别 57、75 通过，原手工预览分别忽略 2、3 项。前端构建、Admin 全功能严格 Clippy、专项验收包格式及严格 Clippy、守卫全仓 `--final-checks` 通过。三语内容与站点构建、根路径和子路径各 7,299 个锚点、390 和 1440 宽度模块页通过。以上命令退出 0，见 `passport293e.log`、`tree293*.log`、`session293*.log`、`grant293a.log`、`ui293.log`、`lint293a.log`、`nested-merged293.log`、`strict293.log`、`docs293a.log`。
- 范围限宿主允许的 OAuth 公开客户端。未在后台开放机密签发或全局授权策略编辑。未连接外部服务，未以该专用宿主联验 SQLite、PostgreSQL、跨主机 OAuth。

## 2026-12-21 R6 后台个人令牌管理 {#sanctum-cycle}

ADM-ADAPTER.05，macOS ARM，基于 `96f65404b` 与[索引命名修复](02-05/README.md#long-generated-names)及本批改动。固定框架[认证文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)和 [Sanctum 令牌模型](https://github.com/laravel/sanctum/blob/4.x/src/HasApiTokens.php)用于区分会话与令牌。沿用 Fortify 完整用户套件的网页、本人令牌查询与凭据锁，未新建令牌表或独立签发接口。使用方法见[开发文档](../../../docs/zh-Hans/packages/admin.md#resource-token)。

- 根目录使用 `./scripts/check --workflow admin-forum-final --source target/tmp/admin-relations/host143 --disposable --`，日志在 `target/tmp/admin-relations/`。设置 Chromium 环境后用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_socialite -- admin_oauth --exact --nocapture`，独立 MySQL 和 PostgreSQL 分别加 `python3 -B scripts/fixtures/mysql_acceptance.py --` 与 `python3 -B scripts/fixtures/postgres_acceptance.py --`。SQLite 3.54.1、MySQL 8.4.13、PostgreSQL 18.7 各 1 项外层、3 项内层通过，退出 0。见 `tokens292d{sqlite,mysql,postgres}.log`。
- 原先仅检查令牌时，简化表导致资料、公告与通知 500。现在令牌宿主通过正式迁移注册表安装并重跑，断言重跑无待执行项并监测后台失败响应。MySQL 的 1059 通过框架级修复消除。1280 桌面浏览器从右上角菜单新开本人令牌页，确认密码，不允许的能力 422。勾选 `account:read` 后签发 201 且禁止缓存，重访后不再显示明文。独立 Cookie 容器使用 Bearer 读取身份 200，凭该令牌管理令牌 403。撤销后读取身份 401，原浏览器仍有后台权限，数据库令牌 0、用户 1。第三方登录场景中访客和无准入权成员无链接。
- `cargo test --locked -p openrust-admin --test session --test access` 分别使用 `--no-default-features` 和 `--all-features`，57 和 75 项通过，退出 0。2 和 3 项原有手工预览忽略。验证完整及残缺的宿主命名路由、定制路径、适配开关、资源权限、同主键异模型、混合 Cookie、过期及撤销。见 `session292offa.log`、`session292ona.log`。另跑 `cargo test --locked -p openrust-fortify --features socialite --test starter_ui -- token_web::` 4 项通过，覆盖仅 API、不合法能力、令牌归属等。见 `kit292a.log`。
- 同一隔离源码跑 `cargo test --manifest-path tests/acceptance/Cargo.toml --locked --features admin-spa,admin-excel --test admin_install -- authentication::fortify_round_trip --exact --nocapture`，见 `cycle292a.log`。验证实际安装器拒绝从后台预设单独移除 Fortify、Sanctum、Passport、Socialite、OIDC 并给出依赖链，清单保持不变。完整停用 Admin、重编后后台 404，重装、迁移及登录通过，保留原账号模型、已有通行密钥及自定义配置。只有 Fortify 登录时不显示完整套件的令牌管理链接。
- 前端构建、三语内容及文档构建、两种站点路径各 7,293 个锚点与 390、1440 宽度浏览器模块页通过。Admin 全功能严格 Clippy、验收包格式及专项严格 Clippy、守卫全仓 `--final-checks` 均退出 0。日志 `ui292.log`、`docs292c.log`、`lint292a.log`、`nested-merged292a.log`、`strict292a.log`。
- 未接入外部认证服务。三库浏览器使用本机独立测试宿主、数组会话，未做跨主机会话联验。宿主账户页面的管理权限和后台准入是两个独立判断。撤销后台访问不会隐式删除本人令牌。

## 2026-12-21 R6 OIDC 登录与后台准入 {#oidc-cycle}

ADM-ADAPTER.04，`8d8b49f71` 与本批差异，macOS ARM。对照固定版[认证入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)、[OpenID Connect 主体标识](https://openid.net/specs/openid-connect-core-1_0.html#ClaimStability) 和 [openidconnect-rs](https://github.com/ramosbugs/openidconnect-rs)。本仓已有可用的 RP、固定路由示例、已绑定用户和协议夹具。继续复用现有实现，未增加第三方库。后台只向宿主委托登录，不按邮箱自动开户或授予权限。公开配置见[接入说明](../../../docs/zh-Hans/packages/admin.md#oidc)。

- 验收命令从根目录使用 `./scripts/check --workflow admin-forum-final --source target/tmp/admin-relations/host143 --disposable --`。配置 Chromium 后用 `python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_oidc -- bound_admin --exact --nocapture`。MySQL 8.4.13，`oidc291i.log`，内外层各 1 项，退出 0。两个内核共享数据库会话和重放缓存，争用同一授权回调为 200、400，各一次，仅交换一次令牌。已有主体 `007` 绑定用户 101，旧会话失效，数值相似和未知主体均拒绝。站点登录后初始无权，授予 `admin.access` 后获准，停权拒绝，解禁恢复。
- 访客入口仅显示一次已配置的 work，错误路径、配置缺失或清空列表均隐藏入口。恢复后重新可见。第三个宿主使用 390 宽度 Chromium，未提供密码表单。内置密码请求 404、登录成功 200 分别写入审计，前者匿名，后者记录身份 101、oidc 和独立会话标识，未写入协议敏感字段。真实回调后 CSRF 已轮换。
- 夹具首次缺少 Facade 和语言配置，误把协议登记域名设为本机应用地址导致请求 400。最小协议夹具缺少数据库限流锁表，密码请求原返回 500，补齐锁表后为 404。浏览器通过本机协议服务获得授权响应，只将登记域名映射至本机回调，仍由 RP 验证原始参数。拒绝密码同样产生审计，按顺序分别断言两条，未减少覆盖。
- 同一源码通过 `cargo test --locked -p openrust-admin --no-default-features --test session -- oidc_takeover_never_falls_back_to_local_credentials_on_incomplete_setup --exact` 1 项、`-p openrust-admin --all-features --test access --test session` 74 项（另有 3 个手工预览未执行），`-p openrust --test application_skeleton` 2 项、MySQL 夹具 `-p openrust-oidc --test flow -- --test-threads=1` 2 项及 SQLite 的 `admin_socialite` 2 个内层场景。用 `cargo tree --locked -p openrust -e normal --no-default-features` 比较默认无两包、`--features oidc` 不带后台、`--features admin-api -i openrust-oidc` 接入。主程序 `cargo build --locked --bin main --no-default-features --features admin,blog,forum`、Admin 全功能 access/session 严格 Clippy、验收包格式和专项严格 Clippy、守卫 `--final-checks` 均退出 0。前端 `npm --prefix vendor/openrust-admin/resources/js run build`、三语内容及文档构建、两种站点路径各 7,290 个章内链接及三语 390、1440 浏览器复验退出 0。日志在 `target/tmp/admin-relations/` 下的 `*291b.log`、`social290oidcbsqlite.log`、`built291.log`、`oidclint291.log`、`ui291.log`、`docs291.log`。
- 本批未使用外部身份提供方或生产凭据。双副本为独立 HTTP 内核，同进程、同一个临时 MySQL 库。未验证跨主机、真实企业目录及其退出策略。Admin 提供方清单控制入口和登录接管，禁用站点认证须同时管理宿主路由。

## 2026-12-21 R6 第三方登录回调与撤权 {#socialite-cycle}

ADM-ADAPTER.03，基于 `a51ee14d3` 与本批差异。macOS，守卫 `admin-forum-final`，`--source target/tmp/admin-relations/host143 --disposable`，日志在候选上一级。对照固定版[认证入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)、[Socialite](https://laravel.com/php/docs/socialite) 和 [OAuth 安全实践](https://www.rfc-editor.org/rfc/rfc9700.html)。后台复用宿主和既有一次性凭据存储，保留登录方式和角色权限的独立判断。

- `social290b.log` 中提供方在授权跳转后停用，回调 404，恢复后携带回调前的 Cookie 再次请求，`me` 原本错误返回 200。Fortify 现在先核对提供方与会话中的授权流程，原子消费匹配记录后再决定是否可交换令牌。停用时不请求上游。未在停用期间返回的流程仍受原有效期约束。
- 设置 `ADMIN_PLAYWRIGHT_TEST`，执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_socialite -- admin_oauth --exact --nocapture`。分别直接执行或在 Cargo 前加 `python3 -B scripts/fixtures/mysql_acceptance.py --`、`python3 -B scripts/fixtures/postgres_acceptance.py --`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 2 个独立 HTTP 宿主场景通过，外层各 1 项，`social290i{sqlite,mysql,postgres}.log` 均退出 0。
- Chromium 核对未获准、获准、后台登录审计与不同会话标识。关闭注册不创建陌生账号。独立宿主清空 `user.socialite.providers` 后入口消失，直接发起和匹配回调均 404。恢复配置并重放原请求，返回登录页，`me` 为 401。重新登录后为 200，仅 1 个用户、1 个绑定。停权 403，取消停权后 200。站点登录和失败流程未冒记后台登录。两个宿主使用独立限流桶，未调高阈值。
- MySQL 按 JSON 原类型读取审计属性。分开核对浏览器输出和 Rust 测试结果。PostgreSQL 通过真实包迁移定位并修复[索引冲突](activitylog/README.md#prefixed-morphs)，`social290hpostgres.log` 原退出 101，修复后两个前缀各执行一次、重跑零次。
- `cargo test --locked -p openrust-fortify --features socialite --test starter_ui -- socialite:: --test-threads=1` 通过 7 项，独立 `--no-default-features` 检查、Socialite 严格 Clippy、验收 crate 格式与严格 Clippy、工作区 `--final-checks` 退出 0。关联筛选修复后再次运行三库双宿主及严格检查，`social290j{postgres,mysql,sqlite}.log`、`nested-merged290b.log`、`strict290b.log` 退出 0。`docs290.log` 三语检查、VitePress 构建、根路径和 `/docs/` 各 7,287 个章节链接及 390 / 1440 宽度五篇模块页面通过。
- 这里的恢复指宿主提供方恢复。后台依赖关系、整体停用与原位重装另见[认证宿主](#fortify-cycle)。采用本地 OAuth 协议端点，未调用真实 Google、GitHub，未验证真实供应商凭据或跨地域登录。

## 2026-12-21 R6 宿主认证与通行密钥完整往返 {#fortify-cycle}

基于 `ba775e811` 与本批差异，macOS，守卫 `admin-forum-final`，`--source target/tmp/admin-relations/host143 --disposable`，日志在候选上一级。对照固定版[认证与授权边界](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)与 [Fortify 的功能选择](https://laravel.com/php/docs/fortify)。复用默认应用 Guard、宿主 Provider、配置和已有 WebAuthn 夹具。两项按实际入口区分包已编译、宿主已接管及策略允许。没有新增密码或身份实现。

- ADM-ADAPTER.01。隔离清单初始默认特性为 `admin`，空 SQLite 迁移、`admin:user 1` 授权。未发布宿主时会话无宿主地址，内置密码可用。真实 `fortify:install` 后按宿主 User 开启邮件验证、关闭内置视图，编译后执行 `migrate --force`。宿主 `/login` 生效，后台原密码入口 404。当前会话停权后 `me` 返回 403，注册和双因素管理消失。原有登录挑战在恢复前拒绝访问，恢复码重放 422。设备管理和成员撤权另见[成员会话](#member-revocation)。
- ADM-ADAPTER.02。移除 `fortify.features` 中的 `passkeys` 并重编，登录和注册选项不出现，通行密钥登录 404，双因素仍可用。恢复后 Chromium 虚拟 CTAP2 验证器实测错误密码确认 422、注册、登录、独立审计与停权。已认证仍须后台授权。未使用真实硬件密钥。
- 站点进程停止后运行 `uninstall:fortify --offline`，要求明确返回 `admin → admin-api → fortify` 且清单逐字不变。`uninstall:admin --offline` 后按默认清单重编，原站 `/up` 200，后台、会话、凭据选项 404。使用 `install:admin` 和相同数据库原位重装，重编、迁移、重新登录并复验授权，原 User、配置、通行密钥记录不变。未跨进程保存虚拟设备的私钥，未复验同一硬件凭据在重装后签名。
- 失败与修复。`cycle289a.log` 中移除后台时全目标预检报 E0433，通行密钥迁移在另一个 crate 中重复编译，找不到 `crate::app`。`quick289c.log` 表明硬引入模型会在未发布时留下未使用导入。迁移与批任务集成测试改为 `app::testing::migrations()`，返回应用启动时的同一份静态清单。公开消费者仍单独声明宏，按宿主真实路径导入模型。`cycle289d.log` 在重装时发现 `auth_models` 把额外发布的 Provider 编入独立测试。现在只加载被测的 `AppServiceProvider`，真实 Fortify Provider 在宿主流程中验证。未删改已发布迁移，也没有跳过全目标预检。
- 在设好 `ADMIN_PLAYWRIGHT_TEST` 和 `ADMIN_PLAYWRIGHT_MODULE` 的隔离源码执行 `cargo test --manifest-path tests/acceptance/Cargo.toml --locked --features admin-spa,admin-excel --test admin_install -- authentication::fortify_round_trip --exact --nocapture`，再分别选 `variants::passkeys` 和 `variants::browser_fortify`。三项均通过，见 `cycle289e.log`、`down289a{2,3}.log`。使用本机 Docker Mailpit 与 SQLite。覆盖本机浏览器，未验 Windows、Linux 或外部身份提供商。
- 默认应用 `cargo test --locked -p openrust --test migrations -- migration_registry_matches_discovered_files_in_order --exact`。SQLite、MySQL、PostgreSQL 分别运行同目标 `artisan_migrations_use_a_real_<driver>_ledger` 和 `--test job_batches -- dispatches_and_tracks_batches_on_<driver> --exact`。另跑 `--features inertia --test upstream -- upstream_application_and_routes --exact`。见 `db289a{0..7}.log`。认证模型另跑 `--test auth_models` 及 `custom_auth_models_on_mysql`、`custom_auth_models_on_postgres`，见 `authreg289e{0..2}.log`。服务器数据库均使用 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 包裹对应命令，独占临时库。未在这两库重跑完整后台停用重装。
- `quick289b.log` 的完整后台 Clippy 识别消息模板的渠道匹配为常量分支。保留站内信、邮件、短信各自的特性条件，使用布尔判断，`quick289d.log` 定向严格检查通过。另验 `cargo clippy --locked -p openrust-admin --no-default-features --lib -- -D warnings` 与追加 `--features settings` 的组合，见 `channels289.log` 和 `channels289settings.log`。独立清单 `--test admin_links -- message_templates_keep_published_content_across_replicas --exact` 与 `--test admin_sms -- delivery --exact` 通过，见 `down289a{0,1}.log`。没有发付费短信。全仓 `--final-checks`、独立清单格式与 29 目标严格 Clippy 通过，见 `strict289.log`、`nested-merged289.log`。三语根路径和 `/docs/` 各 7,287 个链接、390 和 1440 宽度五章导航通过（`docs289b.log`）。以上成功命令退出码均为 0。R7 现场与发布另验。

## 2026-12-21 R6 独立编辑页跨进程联调 {#independent-editor}

ADM-API5.05。macOS ARM，`76fecda3b` 加本批。对照 [openapi-fetch](https://openapi-ts.dev/openapi-fetch/) 与浏览器 [import map](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/script/type/importmap)，沿用独立工具目录的 openapi-typescript 7.13.0、openapi-fetch 0.17.0 和 TypeScript 5.9.3。纯 API 宿主启动两个进程，浏览器加载自行编译的模块，未引入新的应用依赖。入口见[测试说明](../../../tests/README.md#admin-关系编辑器与外部客户端)。

- `admin-forum-final`，`target/tmp/admin-relations/host143`。用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_relations -- independent::browser --exact --test-threads=1 --nocapture`。为控制临时占用，先用 `--no-run --message-format json` 构建并保留此测试制品，预热应用库后在守卫执行测试二进制。应用在隔离副本按体积优化，保留断言，执行 `cargo build --locked --bin main --no-default-features --features blog,forum`，不启用内置 UI。
- SQLite、MySQL、PostgreSQL 各创建独立站点，包发现并重跑迁移，确认 /admin 及内置 JS 均 404。由第二个账号担任编辑，站长授予两种资源的查看和创建权。用 `admin:openapi` 输出生成类型，严格编译，宿主公共目录提供页面、脚本和依赖。Chromium 390 宽登录，读回本人权限和两项菜单。空标题 422，展示具体错误并保留正文，文章创建 201 并读回。退出 204，原会话读取本人 401。1280 宽重登后创建论坛主题 201，读回正文。未加载内置界面资源或请求界面 Schema。
- 另一进程分别以作者和站长读取列表，各仅返回本人记录。站长按作者记录 ID 查询 404。移除作者角色后旧页面提交 403，页面移除菜单、隐藏并清空输入。两表中作者各一条，内容未被覆盖。初次漏引入 Session，`prepare281.log` 101。修正后首次把站长的个人列表当成作者列表，`live281b.log` 101。改为两种身份各自核验后 `live281c.log` 0。
- 附加无令牌测试在浏览器同源写入 201，与测试假定的 403 不同（`live281d.log` 101）。对照 `PreventRequestForgery::allowed_without_token` 与 [CSRF 约定](../../../docs/zh-Hans/the-basics/csrf.md)，保持原防护。用同会话、缺少来源信息与令牌的请求验证 403 和 `X-CSRF-Error: token-mismatch`。同源无令牌传空标题进入业务校验 422，正常表单请求逐个核对令牌。最终 `prepare281c.log`、`build281b.log`、`live281e.log` 退出 0，三库各 1/1。
- 共用类型生成入口再跑同一验收包 `--features admin-spa,admin-client --test admin_roles -- --test-threads=1 --nocapture`，5/5 退出 0，含两项夹具保护。三库各验通知、审计、字典、组织、设置、角色和成员客户端，见 `roles281.log`。与前批[关联互读](#typed-morph)、[媒体](#typed-media)、[后台任务](#typed-jobs)和[设置](#settings-contract)共同构成独立客户端证据。未覆盖所有第三方前端、真实移动设备、跨站部署或 R7 发布矩阵。
- 恢复仓库 Cargo 配置后，嵌套格式及 27 目标严格 Clippy、根 `--final-checks`、`admin-modules-docs` 三语内容、站点构建及浏览器检查退出 0，`nested-merged281.log`、`strict281.log`、`docs281.log`。保留大分块提示，根与 /docs/ 各 7263 个锚点和 390/1440 两种宽度下三语 5 章通过。

## 2026-12-21 R6 会话与令牌契约变更比对 {#contract-diff}

ADM-API5.04。macOS ARM，`64885e656` 加本批回归，隔离目录 `target/tmp/admin-relations/host143`，日志在上级目录，工作流 `admin-forum-final`、`admin-modules-docs`。沿用 Admin 的 `admin:openapi` 导出与既有 Sanctum 消费者。固定上游不承担本仓 Admin 业务契约。使用 [oasdiff 1.46.0](https://github.com/oasdiff/oasdiff/releases/tag/v1.46.0) 的[破坏性变更检查](https://www.oasdiff.com/docs/commands/breaking)和完整差异，未引入应用依赖。macOS 归档 SHA-256 为 `a3e21a4d715f4b53ab2cef7cc5c8ec3da5916eefb60c318bf34a829ec0ab05ec`。

- 为核对升级，隔离快照分别使用 `16fdfd568`、`64885e656` 的 Admin 源码与测试。各在 `tests/access/token.rs` 的 `application_with_tokens()` 里用 `app.artisan(["admin:openapi"])` 和追加 `--bearer` 的命令导出 JSON。临时写文件的测试未进入仓库。运行 `cargo test --locked -p openrust-admin --features sanctum --test access -- export_pair --test-threads=1 --nocapture` 1/1，再在新版去掉过滤，33 通过，1 手工预览忽略。两轮退出 0，见 `before280.log`、`after280.log`。最终源码同命令无过滤，`stable280.log` 33 通过，1 手工预览忽略，退出 0。新增回归检查不同应用启动及交换认证方式导出顺序后，各自字节一致，服务前缀与读写权限正确。
- 执行[两条命令](../../../docs/zh-Hans/packages/admin.md#openapi-diff)，报告按 breaking / diff 退出码记录。会话 121 → 122 路径，只有新增 `/settings`，0 / 1。反向移除为 1 / 1。令牌两个路径前后相同，两方向均 0 / 0。两份候选分别删除 `POST /notes`、增加必填查询参数，均 1 / 1。只修改列表 `x-ability`、`servers`，均 0 / 1。会话的文章排队导出额外要求一项 `x-required-abilities` 同为 0 / 1，完整报告定位到具体操作和新增权限。破坏性检查通过无法证明权限兼容。见 `compare280.log`、`oas280/`。文档守卫忙时首次命令未取得锁，结束后逐语提取命令，两个模式的 12 次结果与报告一致，`reports280b.log` 退出 0。
- 全仓 `--final-checks` 及 `cargo clippy --locked -p openrust-admin --features sanctum --test access -- -D warnings` 退出 0，见 `strict280.log`、`regfinal280.log`。三语内容、VitePress、`check_scope.mjs` 和 `modules139.mjs` 退出 0，根和 /docs/ 各 7260 个锚点，390/1440 视口各 5 章，保留大分块提示，见 `docs280.log`。未验证用户自建客户端、其他差异工具及生产环境。独立客户端综合验收另列。

## 2026-12-21 R6 设置契约、授权和客户端 {#settings-contract}

基线 `16fdfd568` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- 对照 [OpenAPI 3.1](https://spec.openapis.org/oas/v3.1.0.html) 和 [openapi-typescript](https://github.com/openapi-ts/openapi-typescript)，复用现有契约、操作和客户端生成器。设置组注册时绑定具体导出函数。只有会话文档包含已登记设置组，不读取配置、默认值或加密字段。本地文档和调试清单同时检查主权限与所有 `x-required-abilities`。服务端仍逐次授权。
- `cargo build --locked --bin main --no-default-features --features blog,forum` 及 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-client --test admin_roles -- --test-threads=1 --nocapture`（`ADMIN_CLIENT_DIR` 指向隔离工具目录 `target/tmp/admin-resource-hooks/client`）。`build277c.log`、`roles277c.log` 退出 0。5/5 包含夹具误用拦截 2 项、SQLite、独立 MySQL 和 PostgreSQL 各 1 项。每库通过 package:discover、两轮迁移、Artisan admin:openapi、独立纯 API 进程和生成的 TypeScript 客户端（openapi-typescript 7.13.0、tsc --strict、openapi-fetch）。
- API3.03。组织与同名部门、岗位、默认组织、负责人、第二任职和调岗。拒绝跨部门同名岗位、陈旧写入，复验另一副本的任职与清理结果。
- API3.07、.09。管理员从设置组发现 website 和上传开关，空站点名 422，更新 204，过期快照 409，恢复站点名 204。核对修订号、其他字段、覆盖状态、更新审计、数据库健康和耗时，普通成员查审计及健康 403。受限账号单有更新权无文档、读取和写入权限，补足后契约与 CLI 相同，撤去更新权后只可读，原值不变。另启动的进程读回默认值。检查命令契约不受角色变动污染。首轮在 testing 进程授权本地开发权限被拒（`roles277.log`），保留 403 断言并由 local 实例授权。重编触发 32 GB 停线（`build277b.log`，75），守卫持锁回收 4864749568 字节后复跑。
- API2.05。沿用[三库两种模式实测](#module-r4)的 `f1c9d7f23` 加该批用例，`modes249c.log` 退出 0。复查 admin_modes.rs 对双端同一作者过滤、跨作者拒绝、撤权、版本冲突和恢复的断言。此次重跑纯 API 授权与客户端，完整模式见[扩展与开关](#extension-switches)，未重新遍历全部组合。
- API2.04、API5.03。复核[真实签发与回环 HTTP](#resource-token)及[双进程业务令牌隔离](#blog-token)，补充同一个应用对照两份 `admin:openapi` 的前缀、会话入口、设置组、CSRF 请求头与安全定义。过期和撤销拒绝，混用 Cookie 拒绝，令牌入口不下发会话 Cookie。此处为本机临时 SQLite、框架请求和回环 HTTP，未用外部身份服务。
- 访问控制全套初次发现条件字段用例使用的 deliveries 与消息投递保留路径冲突（`access277.log`，101）。只改测试资源路径，保留原表、联动与整批回调断言，增加保留名拒绝测试。首次更换泛型夹具时关联常量推断失败（`access277b.log`，101），改为显式类型别名。去除只在关闭 activitylog 才出现的测试 unused_mut。最终 `cargo test --locked -p openrust-admin --features sanctum --test access --test session` 32 + 38 通过、3 手工预览忽略。加 `--no-default-features` 单跑 access 28 通过、1 手工预览忽略（`access277d.log`，均退出 0）。
- 嵌套验收格式及 26 目标 Clippy -D warnings、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 退出 0，见 `nested-merged277d.log`、`strict277d.log`、`regfinal277d.log`。文档工作流 `admin-modules-docs` 同[上一批](#extension-switches)命令，三语构建、导航链接、两种部署前缀及 390/1440 视口通过（`docs277.log`，0）。未将单个版本的权限差异检查计为跨版本规范比对，完整独立前端联验与 44 个扩展适配仍单列。

## 2026-12-21 R6 扩展清单与运行时开关 {#extension-switches}

基线 `846aa4033` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- 参考 [Composer show](https://github.com/composer/composer/blob/main/src/Composer/Command/ShowCommand.php) 区分本地清单与实际可用包、[Pennant](https://github.com/laravel/pennant/blob/1.x/src/FeatureManager.php) 的显式登记、[Spatie Health](https://github.com/spatie/laravel-health) 的独立探测。继续使用本仓安装器、设置与健康检查。未引入额外开关存储或第三方运行依赖。
- 三库各执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_links package_catalog_matches_artisan_and_does_not_activate_features -- --exact --nocapture`，SQLite 直接运行，MySQL、PostgreSQL 分别由 `scripts/fixtures/{mysql,postgres}_acceptance.py` 隔离。各 1/1，退出 0，见 `packages276c{,-mysql,-postgres}.log`。含 Artisan 迁移、授权、配置缓存、两个应用进程与 Chromium 390/1280。
- T06.01–02。管理员比对 `install:list` 每个条目。Blog 已生效，CMS 待编译，Forum 仍加载。缺清单时选中状态与依赖未知，损坏清单 503。核对 CMS 安装与停用预览、界面筛选与依赖，操作前后清单逐字节一致。无权成员 403，只授清单权限看不到系统检查，管理员能分辨可用与未配置。默认无 Admin 配置组，另启进程读取宿主缓存的配置组名称，标记值未泄露。
- T07.01–02。成员未授权 403，只读无写按钮，直接更新与恢复均 403。管理员仅看到四个上传布尔项，未登记字段 422，取消不改变修订。关闭 PDF 后另一进程策略立即变化且实传 422，过期写入 409。反向筛选、恢复默认、跨进程上传 201 和下载 200，核对覆盖标记、全部原值及更新与恢复审计。
- 初跑误把自带可发布配置当成宿主加载，健康状态断言漏计耗时，表格计入测量行。按真实值分别补齐双配置断言、耗时匹配和四个业务字段的逐项断言。未实测巨型清单、符号链接、外部供应商有效性或跨主机，44 个适配项仍分别验收。
- `cargo test --locked -p openrust-admin --test session` 38 通过、2 手工预览忽略。Admin TypeScript 与 Vite、嵌套验收清单格式及 26 目标严格 Clippy、根 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0，见 `ui276.log`、`session276.log`、`nested-merged276.log`、`strict276.log`、`regfinal276.log`。文档工作流 `admin-modules-docs` 执行 `node docs/tests/check_content.mjs`、`npm --prefix docs run build`、在 docs 运行 `node tests/check_scope.mjs`、`node tests/modules139.mjs`，根与 `/docs/` 各 7251 链接和三语 390/1440 五个章节通过，退出 0。Vite 大块提示仍在。

## 2026-12-21 R6 路由、文档与调试 {#developer-tools}

基线 `148de8c8a` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

ADM-T03.01、T03.02、T04.01、T04.02、T05.01、T05.02。对照[固定框架路由快照](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/table.rs)、[路由清单](https://github.com/laravel/framework/blob/12.x/src/Illuminate/Foundation/Console/RouteListCommand.php)、[Scramble 访问控制](https://github.com/dedoc/scramble/blob/main/src/Http/Middleware/RestrictedDocsAccess.php)和 [Swagger UI 配置](https://swagger.io/docs/open-source-tools/swagger-ui/usage/configuration/)。复用路由注册后的名称、Admin OpenAPI 导出器和会话请求客户端，无额外依赖。框架 RouteInfo 增加非序列化的可选名称。安装清单与编译开关不变。

- 完整链接曾两次退出 75，守卫持锁回收 5616746496、5152374784 字节。其后仅给该隔离源码设置 dev/test codegen-units=2，debug=0，保留调试断言，dev 去符号，关闭本批增量。`profile273.toml` 中 13 个大包仅在该快照的 dev 下按体积优化，验收完成已移除临时配置。其余检查使用上一批的四单元设置，未修改仓库构建配置。
- `cargo build --locked --bin main --no-default-features --features admin,blog,forum`、`npm --prefix vendor/openrust-admin/resources/js run build`（`build274.log`、`ui274.log`）成功。设置 `ADMIN_PLAYWRIGHT_MODULE` 和 `ADMIN_CLIENT_DIR`（已安装前端依赖的隔离客户端），`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_links route_metadata_and_api_documentation_follow_developer_permissions -- --exact --nocapture`。SQLite 直跑，MySQL 及 PostgreSQL 各由 `python3 -B scripts/fixtures/mysql_acceptance.py --` 和 `postgres_acceptance.py --` 包裹。每库 1/1，退出 0（`developer274b{,-mysql,-postgres}.log`）。先前仅 T03/T04 的三库 1/1 见 `developer273b{,-mysql,-postgres}.log`。
- T03。每库运行迁移与管理员授权。生产仅有 URI 与方法。本地双副本，受限成员无处理器和中间件详情，管理员在 Chromium 390/1280 按 GET、admin、dashboard/routes 查询，复制 URI，按方法与路径跳转。
- T04。CLI `admin:openapi` 与页面接口核对五个端点及错误；受限成员先 403，再授只读权限，允许路由契约，排除系统、角色及无引用的成员结构。实点抽屉与下载，下载 JSON 和实际响应逐项相等。openapi-typescript 7.13.0 生成类型，严格编译并运行消费路由键与 403 的 TypeScript 文件。
- T05。生产文档与调试清单均 404。本地受限成员无调试权 403，补授权后无角色端点。初次误用需菜单管理权的目录别名，浏览器显示拒绝访问（`developer274debug.log`），保留拒绝断言后使用实际面板入口。GET 实际成功，另一副本撤权后重试未再发出业务请求。两种宽度下分别验证写请求非法覆盖和取消均零写入，剪贴板无输入值，确认后创建角色仅一次，HTTP 201，另一实例读回 ID 与名称，显示响应及耗时。未覆盖任意第三方扩展的自定义契约、文件上传调试、其他浏览器和跨主机部署。
- `cargo test --locked -p openrust-framework --test route_metadata --test route_conflicts --test route_group_extensions` 4/4，退出 0。`cargo test --locked -p openrust-admin --test session` 首轮 37 通过、1 失败、2 手动预览忽略。原用例按 `72b168899` 只检查状态和模块，未同步风险事件分类及登录关联号。对照 `audit.rs` 和 `audit/risks.rs` 补齐四条完整属性的精确比对，额外验证 32 位关联号不同于登录凭据并贯穿同一会话，未调整运行逻辑。重跑 38 通过、2 手动预览忽略，退出 0（`target274.log`、`session274.log`）。
- 三语内容、VitePress、根路径和 /docs/ 下各 7248 处导航章节锚点、390/1440 五章浏览、验收工程格式及 26 目标严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0（`docs274.log`、`nested-merged274.log`、`strict274.log`、`regfinal274.log`）。VitePress 提示部分资源超过 500 kB。为控制磁盘占用，阶段切换持 Cargo 锁回收本工作流已用完的构建产物，实测分别释放 1749004288、537432064、4730580992、4221599744 字节，保留证据与源码。

## 2026-12-21 R6 结构浏览与生成器联动 {#schema-generator}

基线 `e22f260ca` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

ADM-T02.01、ADM-T02.02。应用与全仓检查基于 `4b5acac0d` 加本批。随后合入的 `e22f260ca` 只改交接，增加生产断言后重新执行三库与验收工程检查。参考 [Filament 资源生成](https://github.com/filamentphp/filament/blob/4.x/packages/panels/src/Commands/MakeResourceCommand.php)及[数据库结构查看](https://laravel.com/docs/12.x/database#inspecting-your-databases)。复用框架 Schema 和现有生成器，不执行用户 SQL，不读取业务行。只在本地接受宿主登记的别名，默认空清单，生成器另验权限。

- 经守卫构建 `cargo build --locked --bin main --no-default-features --features admin,blog,forum`，指定 `ADMIN_PLAYWRIGHT_MODULE`，执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links registered_schema_is_local_read_only_and_reports_foreign_keys -- --exact --nocapture`。SQLite 直接运行，MySQL 和 PostgreSQL 分别由 `python3 -B scripts/fixtures/mysql_acceptance.py --` 和 `postgres_acceptance.py --` 隔离。三库各 1/1，退出 0（`build272b.log`、`schema272b{,-mysql,-postgres}.log`）。管理员查看博客表字段、默认值、复合索引和外键，隐藏未登记外键目标与约束名。普通成员 403，未知别名 404，注入查询参数 422，错误配置 503。Chromium 390/1280 验证搜索及带入 Blog 的 Article，未自动提交生成请求。生产实例的表目录、结构详情及生成请求全部 404。
- `npm --prefix vendor/openrust-admin/resources/js run build`、三语检查与站点构建、根路径和 /docs/ 下 390/1440 导航、验收工程格式和 26 个目标严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0（`ui272.log`、`docs272.log`、`nested-merged272b.log`、`strict272.log`、`regfinal272.log`）。
- 保留 32 GB 守卫。构建及追加生成器回归曾因空间退出 75，持锁回收 5806964736、5560389632、5310070784、5150453760 字节。本次开发和测试 profile 采用 4 个 codegen units，debug=0，保留 debug assertions，开发二进制去符号，关闭本批增量。追加回归前持锁释放本工作流已用完的检查缓存 1774551040 字节。新版生产拒绝断言归入三库的结构浏览用例。额外尝试 `--features admin-spa,admin-client --test admin_generate article_resources` 的多模式生成器全流程在编译阶段触及停线，未完成重跑（`gen272{.75,}.log`），保留原用例和[上批证据](#generator-delivery)，不另计通过。未验跨主机和大规模表目录。

## 2026-12-21 R6 生成器复制、下载与生产隔离 {#generator-delivery}

复核基线 `c52af6107`，macOS ARM，原实测环境和日志如下。

ADM-T01.02、ADM-T01.03。复核 [Rust 验收迁移第 74 批](testing-rust.md) 的 `fedec6b0f` 和 `target/tmp/testrs20/p3/admin-generator/test3`。原守卫工作流 `testrs-tools20`，隔离源码 `target/tmp/testrs20/src17`，Rust 1.99，SQLite、Chromium 与独立 TypeScript 消费者。复跑时提供 `ADMIN_PLAYWRIGHT_MODULE` 与 `ADMIN_CLIENT_DIR`，守卫内执行 `cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_generate -- --test-threads=1 --nocapture`。原记录 3/3，退出 0，含两项数据库夹具拒绝测试。此前失败的 test 和 test2 不计通过。

- `article_resources` 在隔离应用真实生成文章资源，定制前后分别重编内置 UI 和纯 API。管理员在本地预览，撤权后拒绝，恢复后 Chromium 验证复制的生成命令含排除字段与搜索列，下载文件名为 `article_resource.rs` 且内容等于预览，390 宽度无横向溢出。生产环境入口未连接，预览 POST 返回 404。请求前后逐文件核对应用源码未改写。
- 本轮只更正进度。对比 `fedec6b0f` 至 `c52af6107`，生成器前后端、`inspection.rs` 的本地环境判断及预览处理、Rust 测试与浏览器断言均未变化，原日志四种组合及退出码复核通过。三语说明见 [生成管理资源](../../../docs/zh-Hans/packages/admin.md#generate)。没有在本批重跑原二进制，不含后续结构页带入及跨库联验。

## 2026-12-21 R6 服务健康与授权监控 {#service-health}

基线 `d5177694e` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

ADM-M08.01、ADM-M08.02。对照 [Spatie Health](https://spatie.be/docs/laravel-health/v1/available-checks/cache) 与本仓监控扩展的授权入口。复用框架数据库、缓存读取、队列连接及现有授权检查。缓存探测不写入，未启用独立队列不虚报在线。采样来自当前页面的主动刷新，仅保留一小时内最近 60 组，不新增监控表或外部依赖。

- 延续上一批磁盘压力下的四项局部构建设置，守卫和并发不变。监控组合及严格检查曾分别退出 75，持锁清理 8520093696、8841670656 字节，可用空间恢复至 40336433152、40494813184 字节后重跑。
- `cargo build --locked --bin main --no-default-features --features admin,blog,forum` 后指定 `ADMIN_PLAYWRIGHT_MODULE`，执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links service_probes_distinguish_failed_and_unconfigured_queues -- --exact --nocapture`。SQLite 直接运行，MySQL、PostgreSQL 分别经 `python3 -B scripts/fixtures/mysql_acceptance.py --` 和 `postgres_acceptance.py --`。每库 1/1，退出 0（`build271.log`、`health271{,-mysql,-postgres}.log`）。Artisan 实际迁移、授权和导出系统、包、路由的 OpenAPI。同步队列显示未配置，正常实例与队列表缺失实例并行返回 ok、error，隐藏物理表名。受限成员 403。Chromium 390/1280 刷新前后三行变六行，状态、服务筛选及五分钟选择、延迟指示器和无授权链接通过。
- `cargo test --locked -p openrust-admin --features horizon,pulse,telescope --test session monitoring_links_follow_extension_authorization -- --nocapture` 1/1，退出 0（`links271.log`）。携带真实应用会话请求，拒绝、授权、撤权三阶段核对首页和健康报告。授权阶段分别请求三条返回链接，均成功。
- TypeScript/Vite、三语内容与构建、两种路径和宽度下导航、26 个验收目标格式及严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0（`ui271.log`、`docs271.log`、`nested-merged271.log`、`strict271.log`、`regfinal271.log`）。未注入超时、跨一小时边界、真实跨主机故障和其他浏览器。

## 2026-12-21 R6 缓存范围与系统诊断 {#cache-scopes}

基线 `4d26f7b9c` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

ADM-M06.01、ADM-M06.02、ADM-M07.01、ADM-M07.02，并补 M05 任务筛选。参照 [Cache 单键移除](https://laravel.com/docs/12.x/cache#removing-items-from-the-cache)、[AboutCommand](https://github.com/laravel/framework/blob/12.x/src/Illuminate/Foundation/Console/AboutCommand.php) 和本仓 `about`、`Cache::forget`、`Lock::is_locked`。不引入额外依赖。应用源码基于 `e2066d11c` 加本批，测试前同步 `4d26f7b9c` 的 Webhook 夹具更新。仅本轮因两个隔离构建反复触及 32 GB 停线使用 `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols CARGO_PROFILE_DEV_CODEGEN_UNITS=16 CARGO_PROFILE_TEST_CODEGEN_UNITS=16`。保留守卫停线和正常并发。严格检查时另一次持锁清理释放 8839008256 字节，可用 40834068480 字节，随后重跑。守卫清理后曾恢复到 41285160960 字节可用，退出 75 的中断不计通过。让出并行构建后守卫再次持锁清理 8412459008 字节，恢复到 40776196096 字节。重编后再次复验三库。

- 守卫内 `cargo build --locked --bin main --no-default-features --features admin,blog,forum`。指定 `ADMIN_PLAYWRIGHT_MODULE` 后运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links cache_invalidation_respects_registered_scopes_and_application_prefixes -- --exact --nocapture`，SQLite、`python3 -B scripts/fixtures/mysql_acceptance.py --` 及 `postgres_acceptance.py --` 各 1/1，退出 0（`build270.log`、`cache270{,-mysql,-postgres}.log`）。每库真实应用、配置缓存、双实例 Chromium 390/1280、Artisan 迁移与 OpenAPI。
- 默认空登记，缓存与锁同名配置冲突拒绝 503。原先空查询串被解析为空数组，改按实际 URI 判断额外查询参数。无操作权 403，未登记、误用锁别名 404，正文或查询串传键 422；管理员确认后和重复失效均 204。数据库缓存验证目标消失，邻接键、另一前缀和锁持有者及期限保留，审计只记录别名。实测命中率缺失、读锁双态、配置缓存前后、版本号与自定义环境脱敏、不授权扩展细节和两种视口真实剪贴板字段白名单。未测外部 Redis、跨主机和非 Chromium 浏览器。
- 同前 `ADMIN_SCHEDULE_MATRIX=1` 执行 `manual_schedule_enforces_locks_and_records_the_last_result_on_both_replicas`，三库每库 1/1，退出 0（`matrix270.log`），含按名称及上次结果筛选、切换筛选后打开目标历史、互斥与实际触发。
- TypeScript 和 Vite、三语内容与构建、两种部署路径和设备宽度下的导航、26 个验收目标格式及严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0（`ui270.log`、`site270.log`、`nested-merged270.log`、`strict270.log`、`regfinal270.log`）。

## 2026-12-21 R6 调度历史与互斥触发 {#schedule-locks}

基线 `db8789c12` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

ADM-M05.01、ADM-M05.02。三库实测基线 `4470c1abf` 加本批，随后合入 `db8789c12` 的 Webhook 测试变更，未改应用或调度代码，已复查 26 个验收目标（`nested-sync269.log`）。核对 [调度防重叠](https://laravel.com/docs/12.x/scheduling#preventing-task-overlaps) 与 [CacheEventMutex](https://github.com/laravel/framework/blob/12.x/src/Illuminate/Console/Scheduling/CacheEventMutex.php)，沿用框架 `allow_manual_run`、事件互斥和 `schedule:run`。历史和最新结果都按 30 天窗口过滤，按每组至多 200 个任务查询最新记录，消除逐任务读表。公开会话 API 的权限与游标见 `console/openapi/jobs.rs`。

- 守卫内设置 `ADMIN_PLAYWRIGHT_MODULE` 指向本机 Playwright，`ADMIN_SCHEDULE_MATRIX=1 cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links manual_schedule_enforces_locks_and_records_the_last_result_on_both_replicas -- --exact --nocapture`。SQLite 及 `db::isolated` 启动的 MySQL、PostgreSQL 复用同一份 `admin,blog,forum` 制品，三次各 1/1，退出 0（`matrix269.log`）。定制任务只写入临时源码，未启用骨架调度示例。
- 每库迁移、授权、两个 HTTP 实例，Chromium 390/1280。只读角色可查看历史，无触发按钮且 POST 返回 403。拒绝命令正文和负游标 422、自动专用和未知任务 404、环境冲突 409。最初把 `has_mutex` 误读成防重叠配置，按框架 `mutex.exists` 改验执行前无锁、回调等待期间另一实例可见锁且重复触发 409、结束后释放。核对跳过原因、翻页、手动成功两条、无输出泄漏。独立 `artisan schedule:run` 后另一副本显示近期心跳及调度结果。真实 `admin:openapi` 核对权限和响应，老化记录后列表及历史均不可见。
- 26 个验收目标格式和严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features`、三语内容和 VitePress、根与子路径桌面及移动导航均退出 0（`nested-merged269.log`、`strict269.log`、`regfinal269.log`、`docs269.log`）。磁盘保护中断的构建不计入通过结果。使用同机共享文件缓存，未验跨主机及 Redis，任务名与状态筛选另验。

## 2026-12-21 R6 队列目标与失败任务筛选 {#queue-destinations}

基线 `fbd34965a` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-M02.02、ADM-M03.01。延续 [Horizon](https://laravel.com/docs/12.x/horizon) 队列运维对照，复用框架失败任务驱动、批次仓储、现有授权和分页。队列监控跳转携带连接和队列。数据库仓储在分页前应用绑定参数；批次未显式指定目标时使用当前配置的默认值。按声明目标归类，不能还原历史配置或链中单个成员改用的目标。其他失败存储的默认实现按原存储顺序在内存筛选，未在本批实测其数据规模。
- 守卫空间回收后 `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols cargo build --locked --bin main --no-default-features --features admin,blog,forum`。实际执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links queue_filters_apply_before_pagination_and_links_preserve_destination -- --exact --nocapture`，SQLite 直接运行，MySQL 和 PostgreSQL 分别以 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 隔离运行。每库 1/1，退出 0，见 `build268.log`、`filters268.log`、`filters268-{mysql,postgres}.log`。
- 每库 54 个批次和 54 个失败任务，两个 HTTP 进程。390 管理员从监控页进入并保留选择，默认队列仅 2 条且均落在全局第一页以外。验证显式和隐式目标、按连接、队列、区分大小写的作业名、UTC 时间区间、前后页 50+2、详情脱敏及重置，非法条件 422，未知连接 404。1280 观察员仅有监控权，未显示任务入口且查询 403。实际 `admin:openapi` 验证参数，两个表各保留 54 行。SQLite 重跑异常、队列轮询与批次导入 3/3（`reg{264,266,267}-268.log`）。
- TypeScript 和 Vite、三语内容、站点构建、根与子路径桌面及移动导航、验收工程 26 个目标格式与严格 Clippy、全仓 `--final-checks` 和 `cargo check --locked -p openrust-admin --no-default-features` 均退出 0，见 `ui268.log`、`docs268.log`、`nested-merged268.log`、`strict268.log`、`regfinal268.log`。本轮未验跨主机、MariaDB 及外部队列。

## 2026-12-21 R6 批次成功数、翻页与导入联验 {#batch-progress}

基线 `c819838cd` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-M04.01、ADM-M04.03。参考[任务批次](https://laravel.com/docs/12.x/queues#job-batching)，复用框架数据库批次仓储，`DatabaseBatchRepository::succeeded_job_counts` 每 100 项分组，后台只为本页至多 50 条查询一次成员成功数。未跟踪不查询，不以处理数推算成功数。单批次方法共用相同逻辑。查询次数依据代码，未单独采集数据库追踪或性能压测。
- 使用 `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols`、`cargo build --locked --bin main --no-default-features --features admin,blog,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links batch_progress_pages_distinguish_success_skips_and_unknown_counts -- --exact --nocapture`。SQLite 直接运行，MySQL 和 PostgreSQL 经 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 隔离运行，每库 1/1、退出 0（`build267.log`、`progress267.log`、`progress267-{mysql,postgres}.log`）。
- 两进程、390/1280 Chromium、52 个同时间批次按游标 50+2 翻页，详情、返回、页尾、无重复或遗漏。已成功 2/3 显示 67%，跳过的 1/3 已处理但成功 0，未跟踪成功数为 null。无权限 403、非法游标 422。首次页面定位同时匹配 52 与 5，改精确定位。实测仅有后台访问权限时任务中心 403，另设有导入权限的其他成员验证列表为空。
- 实际上传一行博客 CSV，另一进程任务中心与提交回执的批次编号相同。独立 `artisan queue:work database --once --memory=256` 消费，个人任务完成、批次进度 100%、成功数 1、博客落库 1 篇。未覆盖多主机和其他消息中间件。三语内容、构建、桌面与移动根及子路径，26 个验收目标格式与严格 Clippy，全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0，见 `docs267.log`、`nested-merged267.log`、`strict267.log`、`regfinal267.log`。
- 追加根应用 `cargo test --locked -p openrust --test job_batches dispatches_and_tracks_batches_on_{sqlite,mysql,postgres} -- --exact --nocapture`。分别使用相应隔离夹具，三库各 1/1，三次退出 0，见 `root267.log`。

## 2026-12-21 R6 队列轮询与失败作业逐项审计 {#worker-polls}

基线 `94e67c4c5` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-M02.01、ADM-M03.04。核对 [Horizon](https://laravel.com/docs/12.x/horizon) 和[失败任务控制器](https://github.com/laravel/horizon/blob/5.x/src/Http/Controllers/FailedJobsController.php)。沿用本仓队列事件、文件缓存、数据库队列和审计，无需引入新的队列后端。仅新增运行回归，原有公开行为与三语教程不变。
- `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols`。沿用成员设备批次同一应用制品。执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links monitor_separates_empty_queues_from_worker_presence_and_audits_each_result -- --exact --nocapture`，SQLite 直接运行，MySQL、PostgreSQL 分别用 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 包装，每库 1/1 退出 0，见 `queue266.log`、`queue266-{mysql,postgres}.log`。
- 390 管理员、1280 观察员分别登录两个进程，监控页显示无活动及积压栏，观察员无暂停按钮，暂停和删除均 403。未知队列 404，非法窗口 422。独立 `artisan queue:work database --queue=reports --stop-when-empty --memory=256` 轮询后该队列心跳 recent 且积压 0，趋势 60 点，默认队列仍 unknown。暂停默认队列并插入 90 秒前的未领取任务，独立 Worker 同时监听两个队列，默认队列 recent、积压 1、等待至少 90 秒，不含正文。清除该夹具并恢复后积压 0、最老等待为空。
- 失败记录隐藏载荷及异常凭据，重复编号 422。管理员混合删除存在与不存在两项，另一进程的审计含操作者和逐条 deleted、missing，记录清零。验收工程 26 个目标格式与严格 Clippy、全仓 `--final-checks`、关闭 Admin 默认能力构建检查退出 0（`nested-merged266.log`、`strict266.log`、`regfinal266.log`）。未验跨主机、其他连接、按队列筛选及批次联动。

## 2026-12-21 R6 成员会话筛选与逐台和批量强退 {#member-revocation}

基线 `e4829be1b` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-M01.01～02。参考 [Jetstream 会话管理](https://jetstream.laravel.com/features/browser-sessions.html) 和[确认交互](https://github.com/laravel/jetstream/blob/5.x/src/Http/Livewire/LogoutOtherBrowserSessionsForm.php)，复用成员管理与数据库会话、Guard、密码复核、操作审计。成员页按近期活动筛选，批量操作只提交当前列表前 100 个具备操作权限的句柄。会话有效和近期活动都不能证明用户仍在线。
- 沿用守卫精简配置 `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols`，`cargo build --locked --bin main --no-default-features --features admin,blog,forum`。执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links member_sessions_end_on_the_other_replica_after_one_or_bulk_revocation -- --exact --nocapture`，SQLite 直接运行，MySQL、PostgreSQL 分别经 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 隔离执行，每库 1/1，退出 0。见 `build265.log`、`member265.log`、`member265-{mysql,postgres}.log`。
- Chromium 390 管理员、1280 成员、两台独立客户端，两个 HTTP 进程。三设备返回 IP、时间和不透明句柄，越权与管理员本人路径 403，重复标识和错误口令 422。仅浏览器时钟前移 10 分钟，5 分钟筛选后无批量按钮，15 分钟恢复三条。页面撤销 Alpha 后该设备 401、Beta 200，再批量撤销两台，Beta 与成员页面旧会话均 401，刷新为空。审计正确显示 2、1 且不泄露句柄。实际 `admin:openapi` 核对两组权限、去重、100 上限和口令只写。未对 101 台设备、其他会话驱动或跨主机部署做本轮实测。
- TypeScript、Vite、三语内容与构建、根及子路径桌面和移动导航、验收项目 26 个目标格式与严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0，见 `ui265.log`、`docs265.log`、`nested-merged265.log`、`strict265.log`、`regfinal265.log`。

## 2026-12-21 R5 异常聚合、堆栈授权与处理 {#exception-groups}

基线 `28f7967ca` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-J04.01～02。复用本仓 Telescope 数据库仓储、异常族和处理标记，参考 [Telescope Exception Watcher](https://laravel.com/docs/12.x/telescope#exception-watcher) 和 [控制器](https://github.com/laravel/telescope/blob/5.x/src/Http/Controllers/ExceptionController.php)。不增加表、依赖和自动采集。按异常族聚合后批量读取样本，用最新序号翻页，先应用时间、类型、模块条件，异常消息和参数不投影。只处理当前最新样本。
- 守卫空间保护 75 清理后使用 `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols`。构建 `cargo build --locked --bin main --no-default-features --features admin,blog,forum`。初次在 `b675f32b4` 加本批通过 SQLite。合入并行 Webhook 验收支持文件后再执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links exception_groups_hide_secrets_and_only_resolve_current_samples -- --exact --nocapture`。MySQL 和 PostgreSQL 分别用 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 包装，SQLite 直接运行。三库各 1/1，退出 0，见 `build264.log`、`exception264.log`、`exception264-{mysql,postgres}.log`。
- 真实 HTTP，390 运维与 1280 只读用户跨副本。隔离 Telescope 表中两条同组博客异常、一条论坛异常、同名普通日志。验证类型、模块、时间筛选及非法条件 422，博客 2 次、首末时间、请求号与环境准确。只读用户无操作按钮且接口均 403。授权堆栈只返回文件名、函数与行号，不带目录、参数、消息和源码。普通日志 404，旧样本 409，处理后跨副本可见且保留原内容，重试 409。关闭采集的第三进程仅返回停用状态，详情和处理 404。撤权后返回 403。未验线上采集、第三方存储、跨主机或真实移动设备。
- TypeScript 与 Vite、三语内容、站点构建、导航锚点、桌面和移动视口的根及子路径通过（`ui264.log`、`docs264.log`）。
- `cargo test --locked -p openrust-telescope --test storage --test entries` 12/12，真实入库验证同批异常聚合和游标不重复旧样本。验收工程 26 个目标格式与严格 Clippy、全仓 `--final-checks`、关闭默认能力 `cargo check --locked -p openrust-admin --no-default-features` 均退出 0。见 `repo264.log`、`nested-merged264.log`、`strict264.log`、`regfinal264.log`。R5 的独立操作 84/84，发布现场门槛仍单列。

## 2026-12-21 R5 安全事件关联与追加处置 {#risk-review}

基线 `99397a365` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-J03.01～02。参考 [Spatie 活动对象关联](https://spatie.be/docs/laravel-activitylog/v4/basic-usage/logging-activity) 与 [Sentry 处置流程](https://docs.sentry.io/product/issues/states-triage/)。复用 Activitylog 的原始事件、目标关联和同一日志组，不另建事件表。筛选先于分页，批量读取每个目标最近的确认和处置。只读和处置授权分开。已处置优先于晚到的确认。记录处置不自动撤销账号会话。
- `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols` 只用于空间受限的本批。守卫退出 75 后清理并复跑。隔离源 `cargo build --locked --bin main --no-default-features --features admin,blog,forum`，执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links security_events_keep_originals_and_require_a_response_grant -- --exact --nocapture`。SQLite 直接运行，MySQL 和 PostgreSQL 用 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 包裹。各 1/1 退出 0，见 `build262.log`、`risks262.log`、`risks262-{mysql,postgres}.log`。
- 采用数据库会话、双副本与三名用户。只读人员越权创建角色为 403，拒绝事件可查，处置返回 403。实测授权、强退一台设备后失效会话 401、重置密码、等级和类型筛选，非法筛选与处置值 422、未知事件 404、越过确认或重复处理 409。390 手机确认、标记风险已控制，1280 桌面跨副本查询各状态，原始事件不变，核对两条追加记录和操作人。未验证并发相同处置去重、自定义非数字目标列或跨机器运行。
- SQLite 重跑会话关联与导出 1/1（`cross262.log`）。`cargo test --locked -p openrust-activitylog --test activitylog` 14/14 退出 0，覆盖不同日志组、事件名、不同主体、反向筛选、游标、空列表和非法主体。见 `repo262.log`。前端 TypeScript、Vite、三语内容、站点构建、导航锚点、桌面和手机根路径与子路径通过（`ui262.log`、`docs262.log`）。
- 与消息模板试发参数修正一起复跑全仓 `--final-checks` 和 `cargo check --locked -p openrust-admin --no-default-features`，退出 0。验收工程格式和 26 个测试目标严格 Clippy 通过。见 `strict262.log`、`regfinal262.log` 和 `nested-merged262.log`。消息试发单独交付。

## 2026-12-21 R5 消息模板试发的最小构建 {#trial-feature}

`46e0028bb` 加本批，macOS ARM 隔离源码 `target/tmp/admin-relations/host143`，守卫 `admin-forum-final`。关闭 Settings 后只允许站内试发，私有函数和调用点同步移除不用的 Request 参数。开启时保留邮件和短信原有授权检查及收件人限定。基于 `99397a365` 与安全事件候选一起验收、独立交付。

- 实际应用 `cargo build --locked --bin main --no-default-features --features admin,blog,forum`，`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- message_templates_keep_published_content_across_replicas delivery_workers_keep_the_audience_and_version_and_retry_only_failures --test-threads=1 --exact --nocapture`。SQLite 双副本验证预览、本人试发、版本发布、启停和跨账号隔离及派发 Worker 2/2。未调用真实短信或邮件服务。
- `cargo check --locked -p openrust-admin --no-default-features` 首次发现派发页调用点仍传入请求，补齐后无未使用参数警告。全仓 `--final-checks` 通过。退出均为 0，见上述隔离源码的上级目录 `build263.log`、`trial263.log`、`regfinal262.log`、`strict262.log`。受磁盘压力影响，仅上述验收使用 `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_STRIP=symbols`。

## 2026-12-21 R5 登录关联、脱敏差异和授权导出 {#session-audit}

基线 `45fe49126` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-J01.01～03、J02.01～03。参考 [Spatie Activitylog](https://spatie.be/docs/laravel-activitylog/v4/basic-usage/logging-activity)，复用本仓 Activitylog 的请求号、操作者、属性差异、日志分组和清理命令，复用现有 CSV 实现。关联号与会话凭据独立，按登录轮换。对外只投影允许的字段，记录版本和删除状态的变化及脱敏字段名，不保留表单正文。
- `CARGO_INCREMENTAL=0` 仅用于磁盘空间受限的本批构建。隔离源 `cargo build --locked --bin main --no-default-features --features admin,blog,forum` 退出 0。执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links audit_links_one_session_without_credentials_or_cross_account_disclosure -- --exact --nocapture`，MySQL 和 PostgreSQL 各用 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 包装。三库各 1/1，退出 0。见 `build260.log`、`audit260.log`、`audit260-{mysql,postgres}.log`。
- 双副本，1280 桌面与 390 手机。同账号失败登录不关联凭据，两次成功登录关联号不同。博客创建、带请求号修改、过期写入 409 和退出可在另一副本串联。验证目标、修订 1 → 2、字段名、失败无差异、个人动态不可反查、非法参数 422。浏览器下载本页 CSV，不含会话关联号和原文。撤销导出后 403，读取 200。实际 `activitylog:clean admin --days=0 --force` 拒绝并保留记录，30 天策略只清除指定组过期行。
- 宿主登录使用 `ADMIN_PLAYWRIGHT_TEST` 指向隔离的 Playwright，运行同一验收清单下 `--features admin-spa --test admin_socialite -- --nocapture`。SQLite 内层 `socialite::admin_browser_socialite` 与外层 `admin_oauth` 均 1/1，退出 0。Fortify + 本地 OAuth 授权登录两次，渠道为 Socialite，关联号不同，无凭据。未授权用户无后台成功登录记录。见 `host260.log`。未调用第三方服务，未实测硬件密钥或跨机器部署。
- `ui260.log` TypeScript 与 Vite、`docs260.log` 三语站点和两档视口在根路径及子路径通过。验收工程 26 个测试目标格式与严格 Clippy、全仓 `--final-checks`、`cargo check --locked -p openrust-admin --no-default-features` 均退出 0。见 `nested-merged260.log`、`strict260.log`、`regfinal260.log`。最后一项保留此前 `send_trial` 在 settings 关闭时未使用 request 的警告。磁盘保护退出 75 后，守卫清理并在隔离源重跑。
- `admin_links -- account_preferences_and_activity_follow_the_signed_in_member login_restores_only_authorized_pages_without_replaying_writes --test-threads=1 --exact --nocapture` 在 SQLite 2/2，退出 0。个人动态、登录变化与通知隔离、深链、撤权和登录恢复不重放写入通过。见 `personal260.log`。

## 2026-12-21 R5 后台导出与任务中心 {#queued-exports}

基线 `bd1765bd7` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-S15.11～13。参考 [Filament 导出](https://filamentphp.com/docs/4.x/actions/export)和 [Laravel Excel 多机队列](https://docs.laravel-excel.com/3.1/exports/queued.html)的队列与共享文件做法。复用本仓 Queue、Bus、私有盘、资源列表投影和原导入回执，未新增依赖和表。按发布前基线修改原迁移。导出同样最多 1000 行。多机须共享私有存储和应用密钥。
- 在隔离源运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- queued_exports_recheck_permissions_and_projection_before_download delivery_workers_keep_the_audience_and_version_and_retry_only_failures --exact --test-threads=1 --nocapture`。SQLite 一次运行两例，MySQL 与 PostgreSQL 分别逐例用 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 包裹，SQLite 直接运行。初次 HTTP 内置队列运行器抢先消费。夹具用 `APP_DISABLED_RUNNERS=queue,schedule` 禁止后台抢跑，两次迁移后使用双 HTTP 副本与独立数据库 Worker。三库每库 2/2，退出 0。首次合用临时 MySQL 数据库触发测试账号冲突，改为每例单独夹具。见 `finalsmall259.log`、`{export,dispatch}259-{mysql,postgres}.log`。
- 1280 桌面新增 Alpha、Beta，筛选导出 CSV。390 手机跨副本按方向、资源、状态、时间查本人记录，排队中 409，取消论坛 XLSX 后仍有两条待领取任务。独立 Worker 清空队列，只生成 Alpha 一条。撤销导出权限后下载 403 且跨资源历史不再显示，恢复后能下载原件，文章变化后 409。执行前撤权转失败，恢复授权后重试，重复重试 409。手机取得 XLSX 工作表。过期 410，`admin:transfers:prune` 清除两份文件，三条回执保留。核对实际 `admin:openapi` 的路由、权限与筛选，检查非法参数 422。未验跨主机、对象存储及真实供应商。
- 在上述源码补加同角色另一管理员对照后，三库分别重跑导出用例，历史空列表、下载、取消、重试均拒绝跨账号访问（404）。见 `owners259*.log`。SQLite `--test admin_reviews -- --nocapture` 的导入、重试与回执回归 1/1。上述命令退出 0。
- 前端构建 `ui259.log`，三语文档与两档视口、根路径与子路径导航及各 7239 个链接 `docs259.log`。嵌套验收工程格式与严格 Clippy `nested-merged259.log`、全仓 `--final-checks` `strict259.log`、关闭默认能力 `cargo check --locked -p openrust-admin --no-default-features` `regfinal259.log` 均退出 0。磁盘守卫曾退出 75，自动清理后重跑。`CARGO_INCREMENTAL=0` 用于空间受限的整套菜单回归、预构建及合入遥测测试后的定向复验。`admin_links` 的 `resource_links_respect_identity_and_current_permissions` 两档视口各 50 页、深链接和 18 种登录语言通过（`links259.log`）。上述回归在 `470eb15bf` 加本批执行。并行 `bd1765bd7` 仅修改独立验收清单和遥测相关文件，刷新源码后复跑 MySQL、PostgreSQL 导出与 26 个验收目标的格式和严格 Clippy，退出 0（`verify259-{mysql,postgres}.log`、`nested-telemetry259.log`）。

## 2026-12-21 R5 消息派发和投递记录 {#message-delivery}

基线 `fff14b946` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- 参考 [Laravel Rust 队列](https://laravel.com/rust/docs/queues)、[Novu 的触发与去重边界](https://docs.novu.co/api-reference/events/trigger-event)及[批次取消](https://laravel.com/php/docs/12.x/queues#cancelling-batches)。复用框架 Queue 延迟任务和 Worker、Crypt、Gate、Notification、既有 SMTP 和短信扩展。批次与投递行存放确认和回执，队列只带批次、行和尝试编号。每一张确认单的唯一键与逐条出站前条件更新负责防重。同一内容新建确认单是独立操作。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links <名称> -- --exact --nocapture`。SQLite、MySQL、PostgreSQL 各自隔离执行 `announcements_migrate_and_describe_scoped_operations`、`delivery_workers_keep_the_audience_and_version_and_retry_only_failures`。外部库用 `scripts/fixtures/{mysql,postgres}_acceptance.py --` 每例单独启动。六次均退出 0，见 `contract258*.log`、`deliver258*.log`。实测八个接口权限、逆序回滚、迁移重跑和原账号保留。
- 三库双副本桌面与手机，站长选择账号、角色、部门去重为两人，空集与伪造票据 422、普通账号 403，成员变化 409。仅向本人试发，已预约整批撤销后将延迟任务提前置为可见，独立 `queue:work database --once` 不再出站。两副本并发确认同一张预览单、第三次重放均为同一批次，检查数据库仅一项立即任务和一项已取消任务，载荷无地址和参数明文。发布第二版后 Worker 仍按第一版投递。撤掉一人的角色，只有另一人收到；恢复后只重试失败项，重复请求及成功项 409，回执尝试次数分别为 1 和 2，队列与失败列表均空。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_sms -- --test-threads=1 --nocapture` 4/4，`trial258.log` 退出 0。SQLite 数据库队列上的独立进程连接本机 Telnyx 协议夹具一次、SMTP 夹具一次。核对正文与目标、SMTP 未确认状态、短信末两位和邮箱掩码、无正文及凭据、拒绝重复提交。仅明确出站前失败的行可重试，进程在出站和回写之间终止会停在提交中，需要核对供应商；未验真实外部服务、跨主机、强杀或 Redis 队列。
- `links258.log` 的 admin_links 深链接、模板和团队任务 3/3，三种布局、1440 与 390 像素各 49 个暗色页面，18 个登录语言，博客与论坛快捷创建及撤权。前端类型与打包 `ui258.log`，三语内容、站点、根路径及子路径桌面手机导航 `docs258.log`，验收工程格式与严格 Clippy `nested-merged258.log`，全仓 `--final-checks` 与 `cargo check --locked -p openrust-admin --no-default-features` 对应 `strict258.log` 和 `regfinal258.log`，最终退出 0。空间守卫曾退出 75，持锁清理后重跑。未重跑历史 Python 安装脚本。

## 2026-12-21 R5 消息模板和本人试发 {#message-templates}

基线 `93ca7614a` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- 参考 [Novu 通知事件](https://docs.novu.co/platform/concepts/notification-event) 的事件与呈现分离和 [Filament 站内通知](https://filamentphp.com/docs/4.x/notifications/database-notifications)。沿用框架 Notification、后台邮件与短信设置，不增加平台依赖。按作者、模板键、语言及渠道唯一。发布在事务中锁定系列、追加版本，启停保留历史，后续派发引用发布版本。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links <用例> -- --exact --nocapture`，MySQL、PostgreSQL 分别经 `scripts/fixtures/{mysql,postgres}_acceptance.py --` 独立建库。三库的 `announcements_migrate_and_describe_scoped_operations` 和 `message_templates_keep_published_content_across_replicas` 均通过，退出 0，见 `contract257*.log`、`templates257b.log`、`templates257-*.log`。
- 管理员桌面建英文草稿、移动副本核对中文及渠道筛选、单次纯文本替换、只允许本人收信、三次后限流 429、两版历史、旧修订 409 和停启。另一运营账号读改 404、无邮件设置权限试发 403，数据库仅本人一封，已发正文不随修改变化。首轮原始变量前导换行因 TrimStrings 被移除，模板局部改读有界 JSON，原例及漏传、多传、空值均 422。核验六个 OpenAPI 能力和限流声明、两张表回滚、迁移重跑和既有账号。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_sms -- --test-threads=1 --nocapture` 4/4。仅本地 SMTP 和短信 HTTP 夹具，核对收件人、标题和短信正文，拒绝传入目标，保留邮箱拒收和三种缓存并发回归。首轮邮件测试变量覆盖路径，改名消除类型冲突。两次遇空间守卫退出 75，均待持锁回收后按原开关冷建，`cold257.log`、`reb257.log` 退出 0。
- `56fb6b6fa` 加本批的 `ui257.log` 前端类型与打包、`docs257.log` 三语构建及根路径/子路径两档视口、`nested-merged257.log` 独立验收工程格式与严格 Clippy、`strict257.log` 全仓格式和严格 Clippy、`regfinal257.log` 无默认功能检查均通过。并入 `58cf482bf` 的测试夹具改动，保留头像文件名参数，复跑 SQLite 上述两个 admin_links 用例、admin_sms 4 项及含 admin_databases 的验收工程严格检查，见 `templates257merged.log`、`contract257merged.log`、`trial257merged.log`、`nested-peer257.log`，退出 0。随后同步独立 Web3 CLI 测试提交 `93ca7614a`，`contract257cli.log` SQLite 契约复验退出 0。未重跑外部库的纯测试夹具合入版本、整套旧安装脚本及真实商业投递。

## 2026-12-21 R5 部门与全站公告 {#targeted-announcements}

基线 `87efb9d34` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- 设计复核参照[固定上游通知](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/notifications.md)、[Filament 工作台读取](https://filamentphp.com/docs/4.x/notifications/database-notifications)和本仓 `AdminRecipient`、个人通知、团队派发。公告要求有效期、撤回和当前任职复核，不能把正文复制进可长期读取的个人收件箱。公告表保存发布历史，接收关联表只保存发布时的用户编号，复用角色、任职、停用名单、查询构建器、管理菜单和工作台。未引入新依赖。
- 复跑同[字典与媒体](#media-dictionaries)的三库 `admin_links` 入口。ADM-S10.01～03 执行 `announcements_preserve_audience_and_history_across_replicas`，SQLite、MySQL 和 PostgreSQL 各 1/1，退出 0（`ann256c*.log`）。站长从 S10 进入，受限主管从实际菜单路径进入，普通成员不能管理。两个真实 HTTP 进程与 1280/390 Chromium 独立会话验证草稿新增、修改、预览、同部门多任职去重、越权 403、其他作者 404、旧修订 409、无效时间及额外字段 422。预览后增加接收人，旧人数发布 409，工作台无正文，重新预览后仅 2、3、4 落库。发布后加入不补收，调离后不可见。
- 正文以文本呈现，置顶、定时开始、截止、筛选、全站接收、撤回和工作台手动刷新均实际验证。重复发布和重复撤回 409。数据库核实撤回后仍为三条接收关联，公告修订为 4。人数相同的人员变化以发布时名单为准。没有用定时任务派发公告，未测后台标签页休眠时的浏览器轮询延迟，独立消息投递与实时推送仍需另验。
- 三库分别执行 `announcements_migrate_and_describe_scoped_operations`（`contract256*.log`）各 1/1，退出 0。Artisan 实际导出 5 个管理操作与 1 个成员操作，核对权限键及成员响应无人数。两项迁移逆序指定路径回滚、迁移和重跑，空表可查询，保留原账号。
- `npm --prefix vendor/openrust-admin/resources/js run build`（`ui256.log`），三语 `node docs/tests/check_content.mjs`、`npm --prefix docs run build`、docs 下 `node tests/check_scope.mjs` 与 `node tests/modules139.mjs`（`docs256.log`），均退出 0。根路径及 /docs/ 下三语五章 390、1440 浏览器回归。站点构建仍有分块体积提示。
- 复核工作台 `admin_links` 的 `resource_links_respect_identity_and_current_permissions` 和 `team_tasks_follow_the_current_assignee_only` 2/2（`links256.log`）。Chromium 1440、390 各 46 个暗色菜单，18 种登录语言、博客与论坛深链、快速创建、分页、权限、任职和任务隔离通过。另跑 `cargo test --locked -p openrust-admin --test session team_tasks` 1/1（`reg256.log`）。上述联验后收紧多范围默认选择和未授权直达，修正无审计构建的动作名绑定，重新构建前端。未重跑整套历史 Python 安装脚本。
- 复验先遇 32 GB 守卫停止（`ann256d.log`，退出 75），持锁清理 34660200448 字节后冷建通过。SQLite 两项同次运行通过（`ann256e.log`），MySQL 将两个用例放在同一个夹具时第二次建站触发账号唯一键（`ann256e-mysql.log`）。外部库改按用例分别启动隔离夹具，保留唯一性和既有账号断言。最终三库各 2 项通过（`ann256e.log`、`ann256f-*.log`、`contract256f-*.log`），站长多个范围不默认选择全站，空部门禁止发布，普通账号直达与别名均被拒绝。
- 最终前端 `uifinal256.log`，验收工程格式与严格 Clippy `nested-merged256final.log`，全仓 `--final-checks` 及 `cargo check --locked -p openrust-admin --no-default-features` 对应 `strict256final.log`、`regfinal256.log`，均退出 0。

## 2026-12-21 R5 论坛字典和媒体管理 {#media-dictionaries}

基线 `89cb4315d` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- 复跑时将 `ADMIN_PLAYWRIGHT_MODULE` 设为 Playwright 模块目录。守卫后运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links <用例> -- --exact --nocapture`。SQLite 直接运行，MySQL、PostgreSQL 分别前置 `python3 -B scripts/fixtures/mysql_acceptance.py --` 和 `python3 -B scripts/fixtures/postgres_acceptance.py --`。每次都用独立库，两次迁移、授予管理员、两个 HTTP 进程，浏览器登录同一账号，最后直接查库。
- ADM-S07.02～04、S08.02～03，`dictionary_order_and_history_follow_current_revision` 三库各 1/1，退出 0（`ui-test255b*.log`）。1280 端核对论坛绑定、禁删、筛选禁拖、清除后拖动排序，另一进程重复键、删除及旧修订写入均 409，携带只读 ID 的回传为 422。第二端重命名、改色、停用 question，刷新后第一端字典与表单 schema 更新，直接读库无需重启或清缓存。历史主题仍可筛选及单改标题，新发禁选值 422，390 端实看禁选与可选项。
- ADM-S09.01～03、06，`media_folders_preserve_referenced_files_across_replicas` 三库各 1/1，退出 0（`media255f*.log`）。1440 端拖入一张 PNG 和两份 PDF，三次 201 与三条上传回执，第二进程读取原图逐字节一致。筛选变更清除单选，创建目录，校验非法名称、重复目录和无效批次，移动三项后禁止删除非空目录。第二端设置站点 Logo，第一端禁用整批删除，直调 409，混入缺失 ID 返回 404，原三项不变。解除引用后确认框逐名复核再删除，第二端原址均 404，删除空目录，文件、目录、引用与清理表均为空。
- 独立验收工程格式和严格 Clippy（`nested-merged255.log`）、全仓 `--final-checks`（`strict255.log`）退出 0。双进程共享本地私有盘，未模拟跨主机文件同步或外部对象服务。本批只增回归，没有变更产品接口。

## 2026-12-21 R5 存储切换与消息试发 {#channels-r5}

基线 `9aa452d5d` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-S04.01～03。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_storage -- --test-threads=1 --nocapture`，3/3 退出 0（含两项隔离保护，`storage254.log`）。SQLite、私有 SeaweedFS 与三个真实 HTTP 进程。站长对未保存目录做本地写入、读回和删除，确认没有探测文件。随后用已有普通文件占住同名目录，预检和保存均 503，文件内容、另一个进程所见配置不变。验证 S3 缺桶拒绝、匿名读取 403、切盘读回、回滚保护、引用与清理重试。密钥、桶和端点仅由宿主配置，检查设置、媒体、策略和审计响应均未泄漏。
- ADM-S05.01～03。将上述目标换为 `--test admin_sms`，首次撤权检查被已触发的每分钟 3 次限制先拒绝（`mail254.log`）。保留同缓存节点 429，另起独立缓存节点检查 403。重跑 4/4 退出 0（含两项隔离保护，`mail254b.log`）。真实 SMTP 客户端连接回环夹具，核对信封和主题，只能试发给本人。禁用和旧修订 409，传收件人 422，非法宿主 URL 503，最终 250 对应 204、550 对应 502。未回显私有错误或地址，关闭后跨节点读回。Telnyx 本地协议夹具复验成功、失败、限流、重复号码拒绝和撤权。文件、数据库及独立 Redis 缓存分别验证登录依赖与渠道并发互斥。
- 独立验收包格式和严格 Clippy（`nested-merged254.log`）、全仓 `--final-checks`（`strict254.log`）退出 0。沿用[开发文档](../../../docs/zh-Hans/packages/admin.md#media-disks)的宿主配置边界。未调用商业 S3、真实邮件和短信服务，未重跑外部网络、真实凭据或收件箱到达率。

## 2026-12-21 R5 登录策略、维护与参数 {#security-r5}

基线 `d245bf76f` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志位于上级目录。

- ADM-S03.01、03。执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_identifiers -- --test-threads=1 --nocapture`，初次连续请求触发路由每分钟 10 次限制，三库返回 429（`ident253.log`，退出 101）。保留原限制，每个策略在独立站点目录中重新建立会话，常驻副本同时读取策略变化。三库分别用邮箱、用户名、手机号七种非空组合，逐次验证三个实际登录请求，开启 200，关闭 401。原有双进程成员创建、移动端过期表单、重复标识及唯一约束保留。SQLite、隔离 MySQL 和 PostgreSQL 外加两个隔离保护共 5/5，退出 0（`ident253b.log`）。
- 同一验收包 `--features admin-spa --test admin_links security_settings_preserve_access_and_reject_stale_changes -- --exact --nocapture`，SQLite Chromium 1/1，退出 0（`ui-test253b.log`）。站长取消最后一种标识，页面报错。空模式、未支持的手机模式、关闭唯一密码入口返回 422。未启用宿主注册时切换开关不会创建注册路由。另核对[已验收的 Fortify 注册策略](testing-rust.md)测试提交 `b30feb316` 到本次基线，`admin_socialite` 用例、宿主夹具、Fortify、设置和安全策略相关源码无差异。沿用其 SQLite 及本地 OAuth 对公开表单、API、首次建号和已关联身份的实测，本轮未重跑外部登录路径。
- ADM-S03.02。策略 5 和 33 被拒绝，默认 6 与自定义 32 逐一验证真实成员建号。少一字符 422 且查无新增用户，正好达到下限 201 且仅落一行。另验会话期限及预览、重载和读回。
- ADM-S03.04。页面提供 Artisan 恢复指引，口令不符 422，错误票据与过期操作编号 409。进入维护后访客 503，操作人刷新后可正常解除，访客再次访问受保护接口为 401，撤权后无法准备维护。未演练生产环境停站。
- ADM-S06.01～03。未知组及未知重置键 404，未登记字段及错误类型 422。同值覆盖仍改变修订，旧快照保存和重置均 409。按分组、关键词和覆盖状态筛选，修改并还原单项，核对生效值和覆盖标识，撤权后更新与重置 403。独立验收包格式、严格 Clippy 及全仓 `--final-checks` 退出 0（`nested-merged253.log`、`strict253.log`）。无生产代码和公开契约变化。

## 2026-12-21 R5 工作台、数据概览、网站与后台品牌 {#workbench-r5}

基线 `540f81031` 加本批，macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志均在上级目录。参考 [Filament 组件](https://filamentphp.com/docs/4.x/widgets/overview)、[筛选状态](https://github.com/filamentphp/filament/blob/4.x/packages/panels/src/Pages/Dashboard/Concerns/HasFilters.php)与 [Ant Design Alert](https://ant.design/components/alert/)，保留本仓 React、Ant Design、Gate、Activitylog、组织目录与通知客户端，无新运行依赖。

- ADM-W01.01～02。内置工作台及独立 API 均对管理员和同角色作者返回本人实际可见的文章数量 3 和 1。`admin.system.view` 决定版本字段，最近登录来自本人日志。欢迎栏仅保留刷新，快捷入口来自有权菜单。
- ADM-W01.03～05。Chromium 从工作台创建、完成、重开、删除个人待办，同角色他人不能读写。未读指标链接带筛选，标读后核对数据库。仅首个媒体统计请求模拟 503，单卡重试后共请求两次，计数、组织、待办、本人活动和审计请求数不变。新站入口指向网站设置和成员管理，关闭后刷新仍隐藏，撤权后复查。团队派发另验改派和原受派人隔离。
- ADM-W02.01～04。按浏览器本地日历取首日零点至末日次日零点，API 用秒，明细用毫秒。两个进程验证部门与个人、来源的交集及解绑后的空集。Chromium 在 21 条新待办后查更早的登录，核对下一页、来源分布和每日趋势下钻、更新时间及时区、空部门与空日期、反向区间警告、390px 重置无横向溢出。展示已加载范围，每页 20 条，不外推全库。无组织管理权返回 403，个人接口传任职、未知部门和非法时间区间返回 422。过大范围直接拒绝，未进行大组织性能压测。
- `npm --prefix vendor/openrust-admin/resources/js run build` 退出 0，见 `ui251-app.log`。独立验收包用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml`。追加 `--features admin-spa --test admin_links personal_tasks_remain_private_across_browser_and_api -- --exact --nocapture` 通过 1/1（`ui-test251.log`）。追加 `--features admin-spa --test admin_links --test admin_navigation -- sidebar_and_tabs team_tasks_follow_the_current_assignee_only --test-threads=1 --nocapture` 通过 2/2，含 1440 和 390 像素各 45 个页面（`nav251.log`）。追加 `--test admin_modes -- --skip modes --test-threads=1 --nocapture` 通过 5/5（`cross251.log`），含两个夹具保护、SQLite、隔离 MySQL 8.4、PostgreSQL 18，双进程实测并核对 `admin:openapi` 的可选版本字段与筛选参数。本批未重复 R4 的 19 步安装检查。
- ADM-S01.01～03、S02.01～03。独立验收包追加 `--features admin-spa --test admin_links website_and_brand_share_only_published_media -- --exact --nocapture`，1/1 退出 0（`ui-test252.log`）。SQLite 站长实传 PNG，验证备案、时区、语言、关键词等保存后读回，登录 HTML 转义，联系信息和备案不外泄，非法路径、时区、语言和未知字段 422，旧快照 409。品牌布局、水印、登录背景、个人覆盖及明暗预览矫正比值至少 4.5。两组恢复默认后访客图片从 200 变 404，授权原图仍 200，撤权后重置 403，保留原值。未验证外部站点使用 SEO 字段、真实屏幕视觉及第三方 CDN 清理。
- 首次测试误把应用特性写作 `openrust/admin`，与依赖别名冲突，解析退出 101（`activity251.log`）。使用 `cargo test --locked -p openrust-activitylog -p openrust --features admin,blog,forum --test activitylog -- --nocapture`，13/13 退出 0，实测数字身份集合、多组交集、空集、非法身份和 1001 项拒绝（`activity251b.log`）。独立验收包格式及严格 Clippy（`nested-merged252.log`）、全仓 `--final-checks`（`strict252.log`）均退出 0。
- `admin-modules-docs` 工作流执行 `node docs/tests/check_content.mjs`、`npm --prefix docs run build`、文档目录 `node tests/check_scope.mjs` 及隔离脚本 `modules139.mjs`（`docs251.log`）。根路径与 `/docs/` 各 7227 个导航锚点，三语五章各 390、1440px，退出 0。公告、队列摘要、宿主 Widget 接入和真实设备仍独立验收。

## 2026-12-21 R4 业务模块联验 {#module-r4}

以 `f1c9d7f23` 加本批验收用例为基准，macOS ARM。接续 [Blog 57 项](blog.md#items)和 [Forum 49 项](forum.md#items)，本次只计阶段联验。CMS 参与组合，未替代其余内容管理功能的验收。守卫工作流 `admin-forum-final`，日志目录 `target/tmp/admin-relations/`。

- `host143` 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_modes -- --test-threads=1 --nocapture`。首次触发 32 GB 停线，守卫退出 75 并清理产物。第二次运行发现 CMS 单开时网站默认关闭，原用例错误地要求 200。修正为逐次检查未设置 `CMS_WEB` 时 `/cms` 返回 404，再显式设置 `CMS_WEB=true` 验证网站。未修改应用默认值。最终 6/6，退出 0，见 `modes249c.log`。默认骨架、纯 API、Blog/CMS/Forum 非空子集 7 组、内置界面含空集 8 组，共 17 种。另在三模块同一 SQLite 站点全部停用业务模块再重新启用，合计 19 步。每步重编并核对 module:list、迁移重跑、菜单、表、业务数据和修订记录。显式打开 CMS 网站后，各前台首页随所属模块启用时 200 且不泄露草稿，未授权的后台资源返回 401，停用后两者均 404。
- 同一目标用 SQLite、隔离 MySQL 8.4 和 PostgreSQL 18 分别运行 Blog + Forum 内置界面与纯 API 两个进程，核实跨端更新、跨作者拒绝、过期版本冲突、撤权、恢复、历史与 Schema 一致。外部库未穷举全部装配组合。
- 在 `ext249` 首轮 Blog 停用预检触发 32 GB 停线，退出 75。守卫清理后，从 `74bee5289` 重新导出独立源码 `ext249b` 运行 `python3 -B tests/extensions/extension_management_acceptance.py --feature blog --feature forum --feature cms`，核对逐模块安装、追加重跑、真实 HTTP、停用、重编、重装、授权、迁移账本、配置、业务文件与数据保留。3/3 退出 0，见 `ext249b.log` 和 `extension-management-{blog,forum,cms}.log`。不操作真实业务库和外部服务。
- 独立验收包格式与严格 Clippy、全仓 `--final-checks` 均退出 0，见 `nested-merged249c.log` 和 `strict249b.log`。第一次全仓 Clippy 触发 32 GB 停线（`strict249.log`，退出 75），守卫持锁回收 38,454,829,056 字节，随后重新执行完整检查。19 步验收完成后，在守卫清理锁和 Cargo 三把锁下核对本轮日志中的文件长度、路径、类型、链接数和进程占用，回收已用完的 14 个临时应用二进制，合计 8,289,735,984 字节。`74bee5289` 添加独立宿主升级回归和测试说明，无业务源码重叠。本批未新增运行依赖，不包含 R7 现场、异机及发布验收。

## 2026-12-21 FORUM-05 并发、审核恢复与整站还原 {#forum-recovery}

基线 `9af918a77` 加本批，macOS ARM。三库运行源自 `600fa1b0c` 加本批。合入 `9af918a77` 客户端字段契约及关系编辑器验收后，复跑相同命令过滤 `-- sqlite --exact --test-threads=1 --nocapture` 和全部静态检查，未在此基线上重复两个外部库。依据 [Discourse 站点备份](https://meta.discourse.org/t/create-download-and-restore-a-backup-of-your-discourse-database/122710)覆盖关联库和文件。使用 [SQLite VACUUM INTO](https://www.sqlite.org/lang_vacuum.html)、[mysqldump](https://dev.mysql.com/doc/refman/8.4/en/mysqldump.html)、[pg_dump](https://www.postgresql.org/docs/18/app-pgdump.html) 原生整站工具，避免论坛单独序列化共享的账号、权限、媒体和通知。队列按本仓 `openrust-admin/src/resources/actions/queued.rs`、`openrust-framework/src/queue/worker.rs` 和 [保留期说明](https://laravel.com/docs/12.x/queues#job-expiration) 验证。没有新增运行时依赖。

- 在 `target/tmp/admin-relations/host143` 用守卫 `admin-forum-final` 跑 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、临时 MySQL 8.4、PostgreSQL 18 的同一论坛场景，含私信、关闭 Chat 及夹具保护共 9/9。独立包和全仓格式与严格 Clippy 通过。三语内容、站点构建、两种基址、三种语言与两种宽度下五章浏览器检查退出 0。日志 `target/tmp/admin-relations/{matrix248b,matrix248c,nested-merged248c,strict-merged248c,docs248}.log`。
- 05.01，`forum/capacity.rs` 用 8 个账号共 4 轮同时向两个节点的一个主题发出 32 条请求，跨越 30 条分页边界。首轮共用之前的登录缓存触发 429，改用独立站点的共享文件缓存，保留每分钟 10 次登录上限。每次要求在夹具 10 秒超时前返回 201，楼层连续，正文无损，两个节点游标一致，跨节点重放返回 200 且总计仍为 32。下列数字仅反映本机短时写入窗口，未做持续负载或跨主机容量承诺。

| 驱动 | 请求/秒 | P95 | 最慢 |
| --- | ---: | ---: | ---: |
| MySQL | 32.19 | 272.26 ms | 300.72 ms |
| PostgreSQL | 58.98 | 161.99 ms | 171.83 ms |
| SQLite | 51.61 | 151.03 ms | 181.09 ms |

- 05.02，`forum/review_queue.rs` 与本地测试 Provider 使用 `Queue::before` 确认实际批次与首次领取，结束独立 `queue:work database` 进程，核对保留标记、未生效和 pending。3 秒租约过期后新 Worker 将单次审核标失败。按原编号 `queue:retry-batch` 后原决定生效，重叠反向决定因版本变化失败，业务版本只递增一次，队列空且同一批次仅一份回执。未模拟业务提交和确认之间的中断。
- 05.03，两个节点均已读取公开列表，再切换为成员可见，两个节点访客立即 404，会员仍 200。恢复后结果相同。响应带 no-store，可见性按库内现状判断，未添加论坛页面缓存。额度、屏蔽和版块权限分开核对。
- 05.04～05，`forum/continuity.rs` 在无业务写入且待执行队列为空时分别备份完整数据库和本地私有媒体。首轮 MySQL 和 PostgreSQL 还原后的 HTTP 返回 500，查明站点夹具设置的空 `DATABASE_URL` 遮蔽了恢复库的连接配置。复用隔离数据库配置后显式指定恢复库，比对迁移、主题、回复、媒体引用、处分及通知六表行数。SQLite 验证完整性。恢复到独立空库及新文件目录，缺文件校验失败，补齐后比对所有媒体字节。启动同版应用，读取原楼层和迁版合并的附件，访客拒绝，登录成员可下载，内容与备份一致。仅在恢复站写第 33 层，关停恢复站后原站末页仍为 31～32 楼，文件仍一致。未验证对象存储、异地恢复、在线增量同步或带新写入的无损回切。

## 2026-12-21 FORUM-04.05～07 私信与屏蔽、实时私有频道和重连 {#forum-direct}

基线 `11069c42b` 加本批。参考 [Discourse 的忽略关系](https://github.com/discourse/discourse/blob/main/app/models/ignored_user.rb)和 [Pusher 私有频道授权](https://pusher.com/docs/channels/using_channels/private-channels/)。Forum 按命名路由发现可选 Chat，沿用 Chat 身份、消息历史、频道授权和 Reverb。无需论坛私信表或独立推送服务。屏蔽仅限制双方新私信，历史可读，公共发言和版块处分独立。

- 隔离源码 `target/tmp/admin-relations/host143`，守卫 `admin-forum-final` 执行 `cargo build --locked -p openrust --features admin,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL、PostgreSQL 各运行 `direct::` 私信和原论坛用例，另有两项夹具保护。最初把未显式指定 Chat 误认为停用，实际三库均看到两条作者链接。核实 `admin-api` 全功能契约，保留预设，三库验证作者本人及访客无链接，其他成员看到对应作者的主题和回复入口。另用 `direct::without_chat` 在隔离宿主精简预设，SQLite 重新构建后主题可见，聊天室表、链接和路由均不存在。进入子进程时按完整测试名筛选，核对三次私信通过输出及数据库断言。
- 04.05，浏览器从 390px 主题页打开其他作者私信，首次发现请求容器借用冲突，修正后又发现 HTML 被当作纯文本，补验 200、HTML 类型、禁止存储和交互。未安装时主题没有入口。屏蔽后刷新仍生效，两个方向跨节点发送均 404，旧消息可见，解禁后恢复。访客 401，缺 CSRF 403，自己屏蔽自己 404，非法参数 400，第三个账号看不到双方历史。
- 04.06，本人频道 200，冒用他人频道 403，第二节点投递，第一节点的真实私有 WebSocket 收到同一编号且事件不含正文。04.07，先断开连接，两个节点并发提交同一请求标识并在离线期间再写一条，重连后恢复历史。相同请求返回原编号，换正文或收件人返回 409。浏览器及对端各看到四条有序消息，数据库四行、四个不同请求标识，解禁后屏蔽表为空。
- 三库组合 9/9，`cargo test --locked -p openrust-chat` 的频道开关、公告持久化、所有内置语言渲染 3/3。修正两个迁移错误信息的冗余类型转换，守卫全仓格式和严格 Clippy、独立验收包格式和严格 Clippy、三语内容及站点构建、两种部署路径下五章宽窄屏检查均退出 0。日志 `target/tmp/admin-relations/{matrix247b,chat247,nested-merged247,strict-merged247,docs247b}.log`。未测跨主机、真实移动设备、跨页长时间离线或第三方广播服务。

## 2026-12-21 FORUM-04.01～04 提及、关注、收藏和未读通知 {#forum-inbox}

基线 `91b0098aa` 加本批。对照 Discourse 的[个人收藏](https://github.com/discourse/discourse/blob/main/app/models/bookmark.rb)和[主题通知级别](https://github.com/discourse/discourse/blob/main/app/models/topic_user.rb)。本批仅按主题区分收藏及关注，采用唯一关系和反向索引。与 Blog 共用框架通知和 AdminRecipient，提醒与发布在同一事务内保存，提交后可见，不在事务内向外部发送。关注者分批读取，每次最多 100 人。接收者多时仍有逐人写入成本，热点容量另验。

- 通过守卫 `admin-forum-final` 在 `target/tmp/admin-relations/host143` 执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL、PostgreSQL 分别运行两个应用节点。首次 SQLite 回滚断言发现新增用例遗留审核开关。经真实 PATCH 还原该测试版块并确认关闭，保留原回滚断言，三库重跑 5/5 退出 0。用真实 Artisan 执行 Forum 迁移、空表回滚、重建，存在收藏时拒绝回滚且记录仍在。
- 04.02、03，浏览器实测两节点重复收藏、关注按钮、分别取消、个人隔离、21 条游标分页。关闭祖先版块或封禁后不返回标题，恢复版块后原收藏可见。连续两次合并仅保留目标一份关注和收藏。访客读私有列表 401，草稿和未知类型 404，错误参数 422。
- 04.01、04，发帖正文重复提及、自己和不存在的账号、关注与提及重叠、审核前后请求重放。仅在首次通过后送达。后台与论坛分别标为已读，两端同步。其他人冒读及隐藏楼层旧链接 404。数据库复核接收者 1、1、3，已读两条，未在通知里复制正文。
- 全仓及验收工作区格式和严格 Clippy、三语内容和站点、两种部署路径五章宽窄屏检查均通过。日志 `target/tmp/admin-relations/{dev246,nested-merged246,strict-merged246,matrix246,docs246b}.log`。未验真实移动设备、跨主机，以及后续私信、屏蔽和实时投递。

## 2026-12-21 B06 按在任版主筛选 {#forum-board-filter}

基线 `89beba4c2` 加本批。Admin 复用多对多候选、查询和字段权限，`RelationSelect::filter_only()` 只允许筛选，不参与普通资源写入和删除解绑。Forum 以独立动作校验版主任免。B06 的树查询保留整棵授权范围内的目录，另取一次符合条件的主键，供客户端定位匹配项。横向联验不增加独立子项。

- 在 `target/tmp/admin-relations/host143` 通过 `admin-forum-final` 守卫执行 `npm --prefix vendor/openrust-admin/resources/js run build`、`cargo build --locked -p openrust --features admin,blog,cms,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL、PostgreSQL 两进程实测。OpenAPI 列出 related 条件，新增表单无该属性。管理员可选在任 alice，未任命用户无候选。按编号筛选列表与树的直接命中相同，390px 浏览器从 URL 打开只看到目标版块，没有横向溢出。非筛选候选请求、缺字段权的候选和普通编辑提交任命均 403，隐藏筛选和零编号 422。后续版主仍能处理案件。
- 同组 `admin_links` 30/30（含暗色 45 页双视口和登录 18 种语言）、`admin_navigation sidebar_and_tabs`、`cargo test --locked -p openrust-admin` 68 项通过、3 项手工用例未跑、嵌套测试格式及严格 Clippy、全仓 `--final-checks`，以及独立文档工作流的三语五章、根与子路径桌面和窄屏核对退出 0。日志 `target/tmp/admin-relations/{ui245,dev245,matrix245,links245,nav245,admin245,nested-merged245,strict-merged245,docs245}.log`。未验真机触控和跨物理主机部署。

## 2026-12-21 FORUM-03.04～08 版块处分与申诉 {#forum-appeals}

基线 `181d94074` 加本批。参考 [Discourse 成员管理](https://meta.discourse.org/t/discourse-moderation-guide-part-2-managing-users/406265)的禁言及暂停使用区分。OpenRust 的权限按实际版块分配，处分不继承到子版，保留独立申诉入口。复用已结案的举报、Admin 资源动作、版本和事务，020015 按案件保存期限、复核和解除记录。成员是否受限在请求时计算，不依赖缓存或定时器。

- 在 `target/tmp/admin-relations/host143` 由 `admin-forum-final` 守卫执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 和两项隔离保护全部通过。步骤在 `modules/forum/tests/sanctions.mjs` 和 `tests/acceptance/tests/forum_moderation.rs`。
- 03.04 和 03.08，管理员举报两条主题。当前版主接案、转办及锁帖后，两副本并发禁言同一份举报，仅一个成功。无版块授权、无效期限、旧版本、另一份举报叠加处分均被拒绝。原作者仍能阅读，本版发帖、回复和编辑均 403，另一版发帖成功。
- 03.07，成员通过浏览器提交私密申诉，保留原文且转义脚本。空材料、他人代交、重复提交、原版主自行复核和撤权后复核均被拒绝。另一位版主复权后从 B10 查看材料并维持原决定，旧版解除 409。03.06，提前解除后成员看到复核与解除说明并可编辑。另将封禁的隔离截止值置于过去，下一次请求从 404 恢复到 201，未运行到期任务。
- 03.05，封禁后本版主题、搜索、楼层、发帖和回帖不可用，其他版块及本人申诉入口可用。公开版块退出登录仍可访问。已有案件时撤销处分或举报迁移均失败，记录保留。仅清理新增测试数据后复验原有回滚。
- 全仓及验收工作区格式、严格 Clippy、`admin_navigation sidebar_and_tabs`、三语内容和站点、两种部署路径与五章宽窄屏通过，日志 `target/tmp/admin-relations/{dev244,strict-merged244,nested-merged244,matrix244,nav244,docs244}.log`。未验跨物理主机和真实移动设备。

## 2026-12-21 FORUM-03.03 待发布文本审核 {#forum-screening}

基线 `fd4d00c9d` 加本批，连同[版主批次任务](#forum-review-queue)核验。参考 [Discourse 待审帖子](https://github.com/discourse/discourse/blob/main/app/models/reviewable_queued_post.rb)区分待审资料和最终决定。沿用本仓 `Moderation::text`、`Assessment::decision`、Artisan、Admin 和论坛已有版本。显式执行 `artisan forum:screen topic 记录编号 版本` 或 `reply`。正文在事务外送审，驱动返回后只条件更新建议，版主操作独立核对当前授权、清除建议并递增版本。并发调用可能产生多笔外部费用，数据库只接受当前待审版本的第一条建议。

- 通过 `admin-forum-final` 守卫在 `target/tmp/admin-relations/host143` 执行 `cargo tree --locked --no-default-features -e normal -p 包名`。独立 `module-forum` 默认无内容审核，单开同名能力后引入。根应用默认无两包，单开内容审核不拉入 Forum。根应用 `forum` 经 `admin-api` 已带内容审核，最初预期命令不存在不成立。改验缺驱动拒绝，普通发帖及人工审核仍可用。
- `cargo build --locked -p openrust --features admin,blog,cms,forum,content-moderation`，`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 及两项隔离保护共五项通过。020013、020014 空表撤销、重新迁移与重跑通过。
- `tests/acceptance/tests/forum/{screening,screening_provider,review_queue}.rs` 在隔离宿主挂载本地文本驱动，实际 Artisan 与 HTTP 双进程同步。校验标题、正文和回复的精确输入。覆盖不全的放行结果被拒绝。版主先拒绝的主题和已改版回复收到迟到结果，命令均非零，后台无旧建议。已保存建议不能被重复提交替换。建议拒绝的新回复由版主批次通过，独立 Worker 执行，访客看到新正文。
- 全仓 `--final-checks`、嵌套验收格式和严格 Clippy、三语内容、VitePress、根和子路径各 7209 条章内链接及五章桌面和移动视口退出 0。日志 `target/tmp/admin-relations/{dev243,trees243,nested-merged243,strict-merged243,matrix243,docs243}.log`。本地驱动覆盖文本异步结果，不代表真实供应商、附件机审、回调签名或计费验收。没有发送付费请求。

## 2026-12-21 FORUM-03.03 版主异步决定 {#forum-review-queue}

基线 `0c19f8bc0` 加本批。主题和回复复用 Admin 的 `BULK_ACTIONS`、`QUEUED_ACTIONS`、队列批次与版本锁。只登记 `approve`、`reject`，不重复实现任务队列。异步执行版主的决定与供应商异步结果分开核对。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。执行 `cargo build --locked -p openrust --features admin,blog,cms,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 和两项夹具保护通过。三库 `artisan vendor:publish --tag=forum-config` 后比对配置原文。
- `tests/acceptance/tests/forum/review_queue.rs` 复用真实版主会话。同步连接 503，数据库队列返回 202。单独执行 `artisan queue:work database --queue=default --stop-when-empty --tries=1 --memory=256`。第二条先被人工拒绝后，整批通过任务失败，第一条仍待审。相反决定重复入队只有首份生效。原回复先人工通过再编辑，旧任务失败且未公开新版，新版入队通过后前台回读更新内容。撤掉版主后旧任务失败，复权后仍待审。日志中这些 FAIL 逐条检查了批次状态、正文和版本。
- 嵌套验收格式及严格 Clippy、全仓 `--final-checks`、三语内容、VitePress 构建、根和子路径的锚点和五章宽窄屏退出 0。日志 `target/tmp/admin-relations/{dev242,matrix242,nested-merged242,strict-merged242,docs242}.log`。本批未接触供应商、未验 Redis 队列和跨主机。

## 2026-12-21 FORUM-03.01、03.02 发帖限流和反垃圾 {#forum-posting}

基线 `3d9dc7ad3` 加本批。参考 [Discourse 链接阈值和关键词送审](https://meta.discourse.org/t/approving-a-new-user-posts-that-contains-links/314597)，复用 `RateLimiter::reserve` 和待审状态。默认每账号每分钟 60 次，超过 8 个 HTTP(S) 链接送审，关键词默认空。按站点调整，不是吞吐量承诺。

- 守卫 `admin-forum-final`，源码 `target/tmp/admin-relations/host143`，执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 与两项夹具保护共 5 项通过。非法负限额在 Artisan 启动时拒绝。
- `modules/forum/tests/posting.mjs` 复用浏览器会话，在同一站点加两个共享文件缓存的 HTTP 进程，限额 3 次，允许一个链接。第一楼可见，跨进程重试返回 200，第二楼两个链接进入待审。两个含关键词主题竞争最后一次，200 的主题转审，429 的主题保留草稿。再次回复或修改已有楼层返回 429，原请求仍可幂等重放。访客只见原第一楼，版主确认只有两楼。
- 嵌套验收格式和严格 Clippy、全仓 `--final-checks`、三语内容与 VitePress、根与子路径的锚点和五章宽窄屏通过，退出码 0。日志 `target/tmp/admin-relations/{dev241,matrix241,nested-merged241,strict-merged241,docs241}.log`。未验跨主机、计数过期、远程缓存故障、第三方服务和真实设备。

## 2026-12-21 FORUM-02.06、02.09 主题和楼层审核 {#forum-review}

基线 `3c5ced784` 加本批。参考 [Discourse 帖子复核](https://github.com/discourse/discourse/blob/main/app/models/reviewable_queued_post.rb) 的审核决定。使用现有版主授权、Admin 单行动作、版本锁、状态约束、审计和可读范围。版块的 `review_required` 默认关闭，只在本版生效。启用后新增主题和回复、改变正文的编辑先审核，拒绝与隐藏分开，禁止自审。升级用 `./artisan module:migrate Forum --force`。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。执行 `cargo build --locked -p openrust --features admin,blog,cms,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 双进程与两条夹具保护共 5 项通过。空表迁移回滚后两次重跑成功。启用审核后回滚被拒，开关和账本保留。
- Chromium `modules/forum/tests/reviews.mjs` 在新建版块试投，待审主题前台 404、搜索为空、发回复 409。作者查到拒绝状态，待审项不能通过锁帖或恢复显示放行。跨版审核 404，自审 403，旧版决定 409。待审楼层原请求重试不多占楼，不能被引用。版主详情显示审核入口。编辑后正文和附件在前台暂不可见，关掉先审后发不自动公开，两个进程对同一版本一批一拒，返回 200、409 各一次，复读与胜出决定一致。关闭审核版块仍按原有发帖和楼层流程通过。
- 全仓 `--final-checks`、嵌套验收清单格式与严格 Clippy、三语内容、VitePress 构建、根与子路径锚点及五章宽窄屏均退出 0。日志 `target/tmp/admin-relations/{dev240,matrix240,nested-merged240,strict-merged240,docs240}.log`。异步供应商和人工冲突另见 FORUM-03.03，实体设备和跨主机不在本批。

## 2026-12-21 FORUM-02.11 附件与迁版鉴权 {#forum-files}

基线 `cc7ae1a9d` 加本批。Admin 通用回归基线 `c9bc9f086`，合入并行验收夹具后重跑论坛三库和严格检查。参考 [Discourse Secure Uploads](https://meta.discourse.org/t/secure-uploads/140017) 的帖子授权边界。本仓复用 Admin 私有媒体、表单选择器和引用表，不引入文件表或上传器。按页批量取文件名，原主题合并为楼层时保持原引用，下载要经当前可读主题、祖先、可见楼层、原作者和文件引用校验。已公开的其他副本不随论坛撤权。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。执行 `cargo build --locked -p openrust --features admin,blog,cms,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 双进程与两条夹具保护共 5 项通过。新增测试在 `modules/forum/tests/attachments.mjs`。
- Chromium 会话上传三个真实 PNG。草稿不可下载，越权选取 403、他人文件及重复编号 422，失败未占楼，原集合重试 200、换文件 409。在用文件删除 409。楼层 JSON 仅列编号和文件名。访客读取公开附件，核对原始字节、下载头、禁止缓存和嗅探，串楼和隐藏 404。恢复后可读，移到会员版后原链接对访客 404、会员 200。合并后原链接 404，新主题前两楼各自读回对应文件，仍受会员限制，库内正好两条论坛引用。
- `cargo test --locked -p openrust-admin` 68 项通过、3 项人工预览忽略，同一验收清单 `--test admin_links` 30 项通过（44 个页面暗色宽窄屏）、嵌套工作区格式及严格 Clippy、全仓 `--final-checks`、三语内容和站点构建、根及子路径锚点及五章宽窄屏通过，退出码 0。日志 `target/tmp/admin-relations/{dev239,matrix239,nested-merged239,strict-merged239,admin239,links239,docs239}.log`。未验远程对象存储、实体移动设备或跨主机下载。

## 2026-12-21 FORUM-02.10 回复编辑与历史 {#forum-edits}

基线 `eeb45152b` 加本批。参考 [Discourse 历史记录和展示上限](https://github.com/discourse/discourse/blob/main/app/models/post_revision.rb)。复用会话、CSRF、回复写事务、当前版块鉴权和 Admin 时间线。执行 `./artisan module:migrate Forum --force` 创建 `forum_reply_revisions`，每次实际编辑保留旧正文，版主详情展示最近十条。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 双进程与两条夹具保护共 5 项通过。空表回滚后重跑两次成功。
- Chromium 作者页面回填原文，保存并定位楼层，正文标签转义。越权 404、空白 422、锁定 409、隐藏后 404。原提交重试 200 且保留编辑，使用新正文重放原请求标识 409。两个进程同时提交同一版本只有一个 303，另一个 409。访客只读当前正文，版主详情时间线按倒序核对两条原文，迁版后旧版主 404，新版主仍可核对。
- 嵌套验收工作区格式、严格 Clippy、守卫 `--final-checks`、三语内容、VitePress 及站点根路径和子路径锚点、五章宽窄屏通过。日志 `target/tmp/admin-relations/{dev238,matrix238,nested-merged238,strict-merged238,docs238}.log`。未验十条以上的历史、实体手机及跨机器。

## 2026-12-21 FORUM-02.04、05 合并与楼层统计 {#forum-merge}

基线 `5bfff41bf` 加本批。参考 [Discourse 移帖合并和原入口](https://meta.discourse.org/t/is-it-possible-to-join-merge-topics/132445/2)。复用 Admin 单条动作事务、来源版本、版主权限和原有楼层索引。新映射只在主题表添加目标及起始楼层，升级执行 `./artisan module:migrate Forum --force`。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 各两个 HTTP 进程，另两条夹具保护共 5 项通过。空映射可回滚并重跑，真实合并后回滚失败，确认迁移标识和两条映射均保留。
- 04 版主缺少目标授权 404、自合并 422、旧目标版本和锁定目标 409。公开主题移入会员主题，原作者、回复主键、引用从 1 调整到 3、隐藏状态均核对。旧网页访客 404、会员 302 指向新楼层且 no-store，原入口不能再写。连续合并后旧链接直达最终主题。请求标识冲突返回 409，两边版本和记录不变。
- 05 32 层包含隐藏楼层，统计初值为零，重建后确认楼层和时间，再运行仍正确。合并后 5 层，新回复为第 6 层，再次合并共 7 层。搜索来源标题只返回目标。索引使用关系库当前数据，无单独异步副本。
- 嵌套验收包格式和严格 Clippy、全仓 `--final-checks`、三语内容、VitePress、根及子路径锚点与模块页桌面和窄屏均退出 0。日志 `target/tmp/admin-relations/{dev237,matrix237,nested-merged237,strict-merged237,docs237}.log`。未验真实跨机、超大主题、反向并发合并及附件迁移。原网页跳转定位来源正文，旧楼层片段不能自动换算，操作前须核对目标版块受众。

## 2026-12-21 FORUM-02.01、02、12 置顶、精华与搜索 {#forum-highlights}

基线 `02e0f903c` 加本批。对照 [Flarum Sticky 注册](https://github.com/flarum/sticky/blob/master/extend.php)与 [Discourse 主题查询](https://github.com/discourse/discourse/blob/main/lib/topic_query.rb)，复用 Admin 版主动作与批量版本检查、Forum 当前用户可读范围和 Blog 的字面子串转义规则。更新执行 `./artisan module:migrate Forum --force`，新增置顶与精华标志和版块排序索引。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各两个 HTTP 进程，另两条夹具保护，5 项通过。三库回滚列和索引后保留标题，重新安装两标志默认关闭。
- 01 其他版主操作 404、作者 403。本版版主批量置顶 20 条较早主题，按置顶和编号倒序取首页，第二页仍出现编号更新的普通主题。02 加精华、前后台组合筛选和主题标记可见，重复启用或旧版请求 409，取消置顶、精华后精华列表为空。12 Chromium 搜索“中文检索 & Rust”跨页保留条件，未公开草稿、其他版块、会员版访客及隐藏楼层均隔离。字面 `%_!`、可见回复和标题检索通过，超长输入和非法精华参数 422。
- 嵌套验收包格式和严格 Clippy、守卫 `--final-checks`、三语内容、VitePress、根及子路径锚点与模块页桌面和窄屏均退出 0。日志 `target/tmp/admin-relations/{dev236,matrix236,nested-merged236,strict-merged236,docs236}.log`。检索范围仅限当前版块，无额外索引服务。未验大规模耗时、并发改变置顶排序时的快照一致性、真实跨机与实体设备。

## 2026-12-21 FORUM-01.12～15 论坛举报与结案 {#forum-reports}

基线 `b7f46c11d` 加本批，保留 `fedec6b0f` 的会话前缀。参考 [Discourse 版主举报审核](https://meta.discourse.org/t/understanding-post-flags-in-discourse/275)与本仓 Blog 举报。复用会话、CSRF、Blade、Admin 资源、动作授权、审计及版本控制。版块和正文快照保留在 `forum_reports`，升级执行 `./artisan module:migrate Forum --force`。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 双 HTTP 进程，另两条夹具保护，5 项全过。三库均核对四条案件结果、回滚本批迁移、重跑迁移。首次夹具反复登录触发 429，保留限流并让同一账号的请求复用登录会话。
- 12 访客 401，作者自报、缺失或隐藏楼层 404，空白及 501 字理由 422。两个进程对同一目标并发同理由只生成一份，改理由 409。Chromium 390 像素会员展开楼层举报，提交并收到回执。13 非本版不可读，列表不含正文快照，版主窄屏详情可见受理动作，旧版本 409，待受理直接驳回成功。14 受理后移版，原版主详情和转处置均 404，新版主可以继续办理，原作者即使获授权也不可处理本案。
- 15 SQLite 触发器拒绝案件写入时返回 500，锁帖和案件版本同时回滚。三库均确认锁帖成功，两个进程同时隐藏同一楼层仅一个 200，另一请求 409。核对处理人、快照、时间和前台隐藏，恢复后另一份旧举报结案 409，驳回后楼层仍可见。这里验证内容处置，账户禁言、封禁和申诉仍归 B10。
- 桌面与窄屏各 44 个实际导航入口含举报处理页。另验 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_navigation sidebar_and_tabs -- --exact --nocapture`、嵌套验收包格式和严格 Clippy、全仓 `--final-checks`，三语内容、VitePress、两种站点路径锚点和桌面及窄屏五章，均退出 0。同步 `b30feb316` 的独立 OAuth 验收清单后复跑两套格式和严格检查（日志后缀 `235peer`）。日志 `target/tmp/admin-relations/{dev235,matrix235,nav235,nested-merged235,strict-merged235,docs235}.log`。尚未覆盖跨机、实体手机、真实站点和发布验收。

## 2026-12-21 FORUM-01.01、03、04、16 版块层级与主题阅读 {#forum-directory}

基线 `0c33cd1c7` 加本批。参考 [Discourse 分区读写权限](https://meta.discourse.org/t/understanding-groups-and-category-permissions/87678)和 [Flarum 上级权限](https://github.com/flarum/tags/blob/master/src/Access/TagPolicy.php)。复用 Admin 树、版本和动作，Forum 按主库中的当前路径逐级验证可见性，只在实际版块检查版主资格与发帖锁。升级执行 `./artisan module:migrate Forum --force`。未新增依赖。

- 在隔离源码 `target/tmp/admin-relations/host143` 用守卫 `admin-forum-final` 执行 `cargo build --locked -p openrust --features admin,blog,cms,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各启两个 HTTP 进程，另有两条夹具保护，共 5 通过，退出 0。三库均实跑 Artisan 迁移、OpenAPI、回滚锁定列、检查已有记录、重跑两次，既有版块默认未锁定。
- 01、03 管理员新建会员分区和两级公开子版，成环修改 422。访客直达子版、主题、回复 404，会员能读。移动到公开分区后访客可读，关闭上级后会员也不可读。两名版主跨版移动、撤权、批量锁帖和变更后授权按原断言复跑。04 锁版后可读，旧版本、发新帖和新回复均 409，解锁成功。首次 SQLite 根据 `locked=true` 查询返回空，Admin 精确筛选改按布尔、整数类型绑定，三库复验父版和锁定状态组合、非法值 422。
- 16 Chromium 390 像素禁用脚本访客、1280 像素会员，实际点击分区、主题、楼层。31 个可见子版、21 个主题、31 条回复分成 30+1、20+1、30+1，排除关闭版、草稿和隐藏楼层。标题及正文转义，无水平溢出，非法页码 422，页面 no-store。
- `cargo test --locked -p openrust-admin` 68 通过，3 条忽略。验收工作区格式及含 forum_moderation 的严格 Clippy、守卫 `--final-checks` 全仓格式及严格 Clippy 均退出 0。三语内容、VitePress、锚点和五章两种宽度在根路径和 /docs/ 通过。日志见 `target/tmp/admin-relations/{dev234,matrix234,admin234,nested-merged234,strict-merged234,docs234}.log`。未覆盖实体手机、跨机器、按版主筛选、附件迁版、锁定目标移入冲突专项和发布验收。

## 2026-12-21 BLOG-05.01～05 单篇备份、迁入与恢复 {#blog-archives}

基线 `f21ca4cbc` 加本批。参考 [Ghost 的数据与关联格式](https://docs.ghost.org/migration/custom)和 [WordPress 的导入流程](https://developer.wordpress.org/advanced-administration/wordpress/import/)。站长显式映射已有账号，工具不创建账号或接受源站登录凭据。Admin 的 `transfer` 复用任务身份复核、资源表单、归属、字段授权、媒体与子项写入、事务及提交钩子。Blog 使用锁文件内已有的 clap 与 Tokio。升级执行 `./artisan module:migrate Blog --force` 为文章增加可空旧短名和唯一索引。

- 守卫 `admin-forum-final`、隔离源码 `target/tmp/admin-relations/host143`。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_archives_preserve_author_media_links_and_rollback -- --exact --nocapture`，另把测试名改成 `blog_archive_migration_rolls_back`。每项再用 `scripts/fixtures/{mysql,postgres}_acceptance.py` 运行。三库全部退出 0，真实 Artisan 迁移、重跑、回滚再迁移，旁表数据保留。
- 01 来源作者 72 映射到账号 1，未显式映射及无管理权限的账号 2 失败。02 登录上传两份私有 PNG，封面和附件随草稿写入，分类、标签和参考资料可读，另一账号的图片与无效参考网址拒绝。03 `previous-post` 与配置冲突拒绝，发布前 404，由另一账号审核后双节点 301 指向新地址，撤稿后 404。
- 04 `blog:backup` 输出的草稿表单和原值相等，拒绝越权和覆盖已有文件。05 坏 JSON、超过 2 MiB、重复短名和已软删记录冲突拒绝。检查正文、修订、子表、标签映射与媒体引用数。仅在临时库永久删除原稿后用 `blog:import` 恢复到新编号，二次备份逐字节一致，另一 HTTP 进程下载两份私有图片与上传内容一致。未备份媒体文件本体，换站需准备目标关联并核对编号。范围为单篇当前内容，不含全库、历史审核及用户互动。
- SQLite `--test admin_links blog_ -- --test-threads=1` 19 项，三库 `--features admin-spa,admin-client --test blog_reviews` 5 项，`--test admin_storage` 私有 S3 夹具 1 项与两项夹具保护，Admin 包 68 项通过、3 项忽略。三语构建、两种屏宽五篇模块页、根和 /docs/ 各 7176 个锚点通过。合入测试提交 `74821f819` 后再跑 SQLite 迁入恢复（peer233-sqlite.log）、工作区 `--final-checks` 及含 admin_modules、admin_storage 的验收 crate 格式和严格 Clippy，全部退出 0。日志 `target/tmp/admin-relations/{media233-*,rollback233b-*,allBlog233-sqlite,reviews233,admin233,storage233,nested-merged233,strict-merged233,docs233}.log`。未验生产站点、跨主机及物理手机，R4 组合联验另列。

## 2026-12-21 BLOG-04.01～08 永久链接、译文与订阅源 {#blog-permalinks}

基线 `f209581cb` 加本批。按[文章结构化数据](https://developers.google.com/search/docs/appearance/structured-data/article)、[互指译文](https://developers.google.com/search/docs/specialty/international/localized-versions)、[站点地图](https://www.sitemaps.org/protocol.html)和 [RSS 2.0](https://www.rssboard.org/rss-specification)核对。使用框架 Head、具名路由和 APP_URL，沿用发布范围及主库读取。XML 转义复用锁文件已有的 quick-xml 0.42，不新增解析版本。旧短名仅接受站内编号，译文手动分组。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_permalinks_only_reference_public_translations -- --exact --nocapture`，另用 `scripts/fixtures/{mysql,postgres}_acceptance.py` 包装同一入口。SQLite、MySQL、PostgreSQL 均退出 0。实际 Artisan 迁移及双进程 HTTP，作者投稿、另一账号发布两种语言再撤稿。Chromium 关闭脚本解析 HTML、XML、JSON-LD。01/02 数字链接、未知或撤稿 404、已发布旧址 301 忽略外部目标。03/04 规范地址无查询串，标题含结束标签不会注入脚本。05/06 站点地图、RSS 仅见发布版本，摘要转义。07 译文相互引用含自身，隐藏未发布第三篇。08 私有改稿后仍显示原发布版，撤稿后两节点详情和旧短名 404，站点地图、RSS 和另一译文均移除该地址，成功读取及 301 带 no-store。
- SQLite 同入口 `blog_rejects_ambiguous_links_and_limits_sitemap_pages` 验证四组错误配置启动失败，Host 变化不改变规范地址，1001 个链接分成 1000+1，无缺失或重复，订阅源只含最近 20 篇。SQLite `blog_ -- --test-threads=1 --nocapture` 17 项，验收 crate 格式及严格 Clippy、工作区 `--final-checks`、三语站点构建、五篇模块文档两种宽度和根与 /docs/ 各 7167 个锚点通过。首次遗漏 ADMIN_CLIENT_DIR，修正环境后以 `ADMIN_CLIENT_DIR=$PWD/target/tmp/admin-resource-hooks/client` 和 `ADMIN_PLAYWRIGHT_MODULE` 运行同清单 `--features admin-spa,admin-client --test blog_reviews -- --test-threads=1 --nocapture`，三库调度、权限、回滚、OpenAPI 客户端及浏览器共 5 项退出 0（含两个夹具保护断言）。见 `target/tmp/admin-relations/{head232b-*,allBlog232-sqlite,pages232-sqlite,strict-merged232,nested-merged232,reviews232b,docs232}.log`。未验真实爬虫、CDN、跨主机及 50000 页上限，不控制外部副本。

## 2026-12-21 BLOG-03.07、03.09 文章订阅与互动通知 {#blog-inbox}

基线 `bd6cf2468` 加本批。核对 [Flarum 通知](https://docs.flarum.org/extend/notifications/)及[数据库通知](https://laravel.com/docs/12.x/notifications)。沿用 blog_reactions 按文章订阅和 P07 的数据库通知。首次审核通过的事务内，向已订阅的文章作者和直接上级评论作者投递，排除本人和重复身份，消息仅展示编号。无需新表或 Worker。

- 隔离源码 `target/tmp/admin-relations/host143`，守卫 `admin-forum-final` 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_subscriptions_deliver_once_and_share_read_state -- --exact --nocapture`，另用 `scripts/fixtures/{mysql,postgres}_acceptance.py` 包装同一命令。SQLite、MySQL、PostgreSQL 均退出 0。真实 HTTP 双副本并发审核 200/409，收件人分别 3 和 1 条。Chromium 覆盖按篇订阅与取消、恢复不重发、跨用户和类型拒绝、前台标读同步 P07，撤销后台权限后仍可访问个人前台，隐藏评论定位 404。SQLite 另注入通知失败验证事务回滚。
- 同入口 SQLite `blog_ -- --test-threads=1 --nocapture` 15 项通过，含关闭 JS 的 30+1 评论分页、双副本定位 #33。Admin 包 68 通过、3 项忽略。验收 crate 格式和严格 Clippy、工作区 `--final-checks`、三语内容、站点构建和五篇模块文档桌面与窄屏均退出 0，根及 /docs/ 各检查 7164 个锚点链接。日志 `target/tmp/admin-relations/{inbox231b-*,allBlog231-sqlite,admin231,nested-merged231,strict-merged231,docs231}.log`。未验跨主机和实体手机，订阅仅覆盖站内互动提醒。

## 2026-12-21 BLOG-03.02 举报与处置 {#blog-reports}

基线 `f437d8d18` 加本批。同步 `a680e57f5` 的验收工具后，复跑 SQLite 两个举报用例、验收 crate 格式与严格 Clippy、全仓严格检查，均退出 0。参考 [Discourse 的举报处置动作](https://github.com/discourse/discourse/blob/main/app/models/reviewable_flagged_post.rb)。使用 Admin 资源、附加动作权限、会话、记录范围、版本和审计。每个举报人对一条评论只有一个案件。举报和公开状态分开保存，采纳时检查评论隐藏权限，写入说明和分支计数共用事务。升级执行 `./artisan module:migrate Blog --force`。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links <用例> -- --exact --nocapture`，用例为 `blog_reports_migrate_and_rollback`、`blog_reports_limit_access_and_moderate_once`。MySQL 和 PostgreSQL 各用 `scripts/fixtures/{mysql,postgres}_acceptance.py` 一例一库，SQLite 同目标筛选 `blog_reports_`。三库均退出 0，真实 Artisan 回滚及两次重装、双进程 HTTP、Chromium 窄屏和桌面会话、最终 SQL 状态均核对。
- 账号 2 两端同时举报，账号 3 为评论作者，二者均不能查看该案，举报人不能自行处置。账号 4 仅有采纳权无隐藏权返回 403。自己举报自己、父项隐藏返回 404，空白与超长理由 422。账号 1 后台浏览并核对详情原文、驳回保持 2 条可见、采纳后公开数为 0、过期处置 409。另一个读者的案件再次采纳后子项隐藏上级数仍为 1。SQLite 额外注入结案写失败返回 500，独立读取仍有两条公开评论且案件版本未变。
- 同清单 SQLite `--test admin_links blog_ -- --test-threads=1` 14 项、`--test admin_navigation` 1440/390 各 43 页，验收 crate 格式与严格 Clippy、全仓 `--final-checks`、三语内容和构建、导航和模块页两种前缀和两种宽度退出 0。日志 `target/tmp/admin-relations/{reports230*,allBlog230-sqlite,nav230-sqlite,docs230,strict-merged230}.log`。未验外部审核服务、跨主机和另两库故障注入。

## 2026-12-21 BLOG-03.01、03.03、03.04 回复树与审核 {#blog-comments}

基线 `568289e75` 加本批。核对 [WordPress 评论状态与父评论](https://developer.wordpress.org/rest-api/reference/comments/)和[控制器](https://github.com/WordPress/wordpress-develop/blob/trunk/src/wp-includes/rest-api/endpoints/class-wp-rest-comments-controller.php)。复用 Admin Resource 的授权、版本锁、动作和审计。Blog 自有可见范围与 Forum 楼层不同，共用宿主会话和数据库能力，未引入额外包。执行 `./artisan module:migrate Blog --force` 创建 `blog_comments`。每条路径由主键组成，最多 16 层。隐藏上级更新分支上的隐藏祖先数，公开分页与计数共用条件。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links <用例> -- --exact --nocapture`。MySQL、PostgreSQL 依次用独立的 `scripts/fixtures/{mysql,postgres}_acceptance.py` 启动每例，三例均退出 0。曾把多个用例放入同一 MySQL 夹具导致重复用户 1062，改为一例一库。SQLite 同目标 `blog_ -- --test-threads=1` 12 项通过。三例为 `blog_comments_migrate_and_rollback`、`blog_comments_page_public_threads_without_drafts` 和 `blog_comments_preserve_tree_and_check_moderation`。
- 定向迁移回滚、两次模块重跑和旁表记录通过。两个独立应用进程、窄屏 Chromium、禁脚本访客，33 条排除待审与隐藏后 30+1 分页。账号 1 在两个会话同时提交同一内容仅落一条，改内容重放 409。访客提交 401、空白和超长 422、未公开或跨文章父项 404。自审 403、过期操作 409、前台回复、后台回复、驳回必填和理由持久化、撤权后读写 403 通过。三层分支逐级隐藏并恢复，公开计数 3→1→0→1→3，内容转义且未泄漏驳回理由。
- SQLite 另验 `modules/blog/tests/reviews.py <binary> sqlite --browser` 及 `--test admin_navigation`（1440、390 各 42 页）。验收 crate 格式与严格 Clippy、全仓 `--final-checks`、三语站点构建与根及 /docs/ 下 7155 个锚点、390/1440 模块页复验退出 0。日志 `target/tmp/admin-relations/{comments229d*,allBlog229-sqlite,nav229-sqlite,schedule229-sqlite,docs229,strict-merged229}.log`。未验 16 层边界、超大评论树、跨主机和真实移动设备，举报与订阅通知单列。

## 2026-12-21 BLOG-03.05、03.06 读者收藏与点赞 {#blog-reactions}

基线 `b900431b7` 加本批。核对 [Mastodon 收藏](https://github.com/mastodon/mastodon/blob/main/app/controllers/api/v1/statuses/bookmarks_controller.rb)和[点赞](https://github.com/mastodon/mastodon/blob/main/app/controllers/api/v1/statuses/favourites_controller.rb)的独立操作。使用应用会话、CSRF、Throttle、Blade 与主库发布范围查询。收藏可私下检索，点赞公开合计，唯一约束覆盖文章、动作、账号。显式添加或取消，写入事务重查公开状态。升级时执行 `./artisan module:migrate Blog --force` 创建 `blog_reactions`。

- 守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_reactions_ -- --test-threads=1 --nocapture`，另经 `scripts/fixtures/{mysql,postgres}_acceptance.py` 复跑。SQLite、MySQL、PostgreSQL 每库 2 项退出 0。真实 Artisan 迁移、定向回滚和两次模块迁移验证旁表记录保留，两个 HTTP 进程分别关闭和开启访客 API。
- Chromium 390/1280。账号 1 创建文章，账号 2 审核。公开前后及撤稿后写入分别 404、303、404。匿名只见点赞总数，匿名写入和私人列表 401，无 CSRF 403，非法类型或状态 422。手机收藏、取消、两副本并发重复添加，另一账号看不到收藏。两人点赞后重复取消只减一人。私有改稿不替换收藏摘要，撤稿立即不可见。永久删除另一记录后数据库仅保留原文章两条互动，分别属于不同读者。
- 同清单 `--test admin_links blog_ -- --test-threads=1` SQLite 9 项，`modules/blog/tests/reviews.py <binary> sqlite --browser` 含预约、撤权、两进程同时执行、通知、访客读与撤稿，验收 crate 格式和严格 Clippy、全仓 `--final-checks` 均退出 0。三语内容、构建、根和 /docs/ 链接导航、五篇模块页桌面和窄屏复验通过。见 `target/tmp/admin-relations/{reactions228b-*,allBlog228-sqlite,schedule228-sqlite,strict-merged228,docs228}.log`。未验跨主机、真机、热点文章压测、互动通知与订阅。

## 2026-12-21 BLOG-02.06 自动保存及冲突保稿 {#blog-autosave}

基线 `01873b2e6` 加本批。参考 [WordPress 按作者暂存](https://developer.wordpress.org/reference/functions/wp_create_post_autosave/)，使用框架 Cache 和现有版本锁。仅会话端开启 `Resource::AUTOSAVE_FIELDS`，新建要求 create，编辑要求 view、update 和行范围，均需 view_any。每次重新检查字段权限。键区分资源、用户、记录和页面随机值。浏览器会话存储仅保存定位符，缓存保留上限 24 小时，正文白名单 JSON 上限 512 KiB。正式保存、主动丢弃都会清理，暂存不产生正式版本。

- 隔离目录 `target/tmp/admin-relations/host143`，守卫 `admin-forum-final`。执行 `npm --prefix vendor/openrust-admin/resources/js run build` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_autosave_protects_unsent_text_after_conflict -- --exact --nocapture`，后者同时经 `scripts/fixtures/{mysql,postgres}_acceptance.py` 在两种隔离服务复跑。SQLite、MySQL、PostgreSQL 各 1 项退出 0。每库两轮迁移和两进程 HTTP，Chromium 1280、390。在一端只改标题，另一端保存标题和正文，前者 409、刷新核对、显式恢复后，数据库为 3 次正式修订及对端正文。新建丢弃、跨账号隔离、越权 403/404、未启用 404、非法字段与版本 422 通过。
- 首轮发现 ApiResult 会省略空数据，读取统一返回 `data.draft`。补验自定义文本组件时修正字段准入和 CSRF 参数层级，同清单 `--test admin_components` 实编文档控件、读取 `admin:openapi`，验证只提交标题及授权。修正前同清单 `--test admin_links blog_ -- --test-threads=1` 7 项、`tests/admin/relations.py` SQLite 四宽度回归通过。修正后复跑三库冲突、`cargo test --locked -p openrust-admin`（68 通过，3 手动项忽略）、验收 crate 格式及严格 Clippy、`--final-checks` 均退出 0。
- 三语内容检查、VitePress 构建、根及 /docs/ 导航与 7149 个锚点、五篇模块页 390/1440 均退出 0。日志 `target/tmp/admin-relations/{auto227b-*,comp227-sqlite,rel227-sqlite,docs227,admin227b,strict-merged227b}.log`。未实等 24 小时、未验缓存故障注入、跨主机、真实移动设备或关闭标签后恢复。缓存丢失可能导致暂存不可恢复，不承担长期存档。

## 2026-12-21 B05 标签维护、引用和合并 {#blog-tags}

基线 `21b13129d`，合入 `e0af84590` 的独立导航验收。参考 [WordPress 分类项与对象的重新关联](https://developer.wordpress.org/reference/functions/wp_delete_term/)。本仓保留标签并停用来源，沿用 Admin 动作事务、行级范围、版本锁、选择器、授权和详情区块，沿用 Blog 的文章修订与审核快照。无新运行依赖。

- BLOG-01.18。新增 `2026_12_21_010012_add_blog_tag_details`，已存在和新标签均默认启用。以带旧标签的独立库回滚该迁移、再插入标签、两次 `module:migrate Blog --force`，两条名称保留、说明和标识为空，迁移登记一条。验证同作者重名标识 409、非法标识 422、不同作者可复用，关联中禁止停用，停用不出现在选择器且写入拒绝，重新启用恢复。验证名称、状态过滤、390px 查看文章数量与引用，无文章权限不返回区块。
- BLOG-01.19。桌面触发真实合并，保留来源资料，两个标签均前进一版，已有双重引用去重、单独引用转移。已发布文章前台 API 仍显示发布时的两个标签。作者再次编辑须用新版本。自合并 422、过期和停用目标 409、跨作者 404。只有标签授权的账号既无合并入口也不能直接调用。第二篇待审时整批回滚。独立测试给中间表注入唯一约束，关联改写实际触发冲突，HTTP 409，另一进程重新读取，核对两张主表、关联及修订均未部分提交。

验证在 macOS 的 `target/tmp/admin-relations/host143`，守卫 `admin-forum-final` 和 `admin-rel-pages`。日志在 `target/tmp/admin-relations/`，以下退出 0。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links <用例> -- --exact --nocapture`。按[三库入口](../../../tests/README.md)在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 每例各用一个隔离库，逐项执行 `blog_tag_details_migrate_and_rollback`、`blog_tag_merge_is_scoped_and_atomic`、`blog_tag_merge_rolls_back_a_failed_pivot_write`。见 `mig226-*.log`、`tags226-*.log`、`final-tags226-*.log`、`fault226-*.log`。两项 HTTP 用例各启动两个独立进程。
- 论坛窄屏行内编辑的原浮层只露出约 65%，保存按钮在视口外。窄屏改用居中对话框，复用同一表单。桌面保留行内浮层。保留 `relations.py` 的 95% 可见性、保存回读和冲突保稿断言。
- `cargo test --locked -p openrust-admin` 68 通过、3 个手工预览忽略。SQLite 的 `tests/admin/relations.py <制品> --driver sqlite` 实测创建、改名、主子表和论坛表单。全仓 `--final-checks`、独立验收包格式和严格 Clippy、三语内容和站点构建、两种根路径各 7143 个锚点及五章桌面和移动视口通过。见 `admin226.log`、`relFixed226-sqlite.log`、`nested-merged226.log`、`strict-merged226.log`、`docs226.log`。未验大批量标签汇聚、同时反向合并死锁重试、移动真机。标签合并仅同步执行，不提供后台排队。

## 2026-12-21 BLOG-02.04 修订历史分页 {#blog-history-pages}

基线 `ec553d266` 加本批。参考 [WordPress 修订集合](https://developer.wordpress.org/rest-api/reference/post-revisions/)和[游标分页](https://laravel.com/docs/12.x/pagination)，使用框架 `Cursor`、`cursor_paginate_with` 与现有文章和版本联合唯一索引。Admin 的 `Resource::record_block_page` 在当前账号行级鉴权和字段投影后执行，未启用的资源继续使用 `record_blocks`，传入续读游标返回 422。OpenAPI 与内置客户端已同步。

- 隔离目录 `target/tmp/admin-relations/host143`，工作流 `admin-forum-final`。用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_ -- --nocapture` 跑 SQLite 三例。按[三库命令](../../../tests/README.md)分别在 MySQL 8.4.13、PostgreSQL 18.7 上执行 `blog_revisions_follow_authorized_cursor_across_replicas -- --exact --nocapture`。各组均两次迁移、授权、双进程、独立 Chromium 会话，退出 0。见 `hist225-{sqlite,mysql,postgres}.log`。
- 两名作者各 42 版，首屏 20 条。另一进程写入第 43 版，原游标继续读到 20 和 2 条，与首屏无重复。桌面 1280px 发现新版本后重载第一页。桌面和 390px 从新版读完 20、20、3 条，逐一核对编号和恢复来源。首次加载图标改变按钮无障碍名称，现用同一翻译设置按钮标签。历史正文与编辑人不下发。错误、越界、反向、多余键、数组和缺少区块开关的游标均 422。越权访问其他文章 404，撤销另一作者的角色后原游标返回 403。末页无续读入口。检查数据库两文仍分别为 43 和 42 版。
- `npm --prefix vendor/openrust-admin/resources/js run build`、`cargo test --locked -p openrust-admin`（68 通过、3 个手工预览忽略）、嵌套包格式和严格 Clippy、全仓 `--final-checks` 退出 0。三语内容及构建通过，根路径和子路径各 7137 个锚点以及五章桌面和移动端通过。日志同级 `ui225.log`、`admin225.log`、`nested-merged225.log`、`strict-merged225.log` 和 `docs225.log`。未验移动真机、超大历史数据集或其他第三方分页实现。

## 2026-12-21 公开检索、撤稿、私有附件与通知 {#blog-search}

基线 `d734b8b3d` 加本批。参考 [WordPress 文章检索](https://developer.wordpress.org/reference/classes/wp_query/parse_search/)，对照当前框架查询构建器和先前发布路径。网页和 JSON 列表只查主库的当前公开修订，保留原分页顺序和 `no-store`。关键词用绑定参数，在同一组中匹配标题、摘要或正文，通过显式转义统一处理字面通配符。使用框架查询编码、翻译和 Blade，无独立索引服务、缓存副本或新依赖。

- BLOG-03.08。23 条数据中含 1 篇撤稿、22 篇已发布，21 篇正文匹配。三库验证中文标题、摘要和正文，草稿正文零命中，公开列表不含正文，字面 `%`、`_`、`!` 和带空格、`&` 的检索词。关闭脚本的 390px Chromium 实测两页 20+1、不重号、前后翻页保留条件、空结果和文本转义。首次空白筛选 422，改用 `query_or`。原始 NUL 会被中间件裁掉，在列表入口先行拒绝。空白和空串清除筛选，数组、超长、NUL 均 422。
- BLOG-01.23。双进程分别关闭和开启公开 API。编辑发布后查询正文得一条，撤稿后再查总数与列表都归零，网页列表为空、原详情 404。另复验配置缓存和发布替换。未用外部索引、CDN 和真实延迟读副本，未做大数据量性能承诺。
- BLOG-02.01、02.02。作者实传 PNG，绑定封面和附件，重开详情检查缩略图和下载字节，品牌公开路径 404。三库验证媒体归属、错误类型、候选过滤、撤权 403、隐藏字段、引用保护 409、替换和清除。另验签名下载撤权、其他账号缩略图隔离。范围限后台私有媒体。
- BLOG-02.12。作者送审、编辑预约改期和取消，撤权后到期拒绝，恢复授权后两个调度进程竞争再重跑，审核版本从 5 到 6，作者的通知总数从 3 到 4。SQLite 另注入通知写入失败验证回滚。此前浏览器在送审跳转期间读取视口偶发失败，现核对提交前和有权限跳转后的页面宽度，保留原断言。

隔离源码 `target/tmp/admin-relations/host143`，macOS 上构建守卫工作流 `admin-forum-final` 和 `admin-rel-pages`。以下命令退出 0，日志位于 `target/tmp/admin-relations/`。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_ -- --nocapture`。首次 MySQL 同一空库并行迁移发生冲突，改为每次分配独立数据库。MySQL 8.4.13 和 PostgreSQL 18.7 使用 [逐用例命令](../../../tests/README.md) 中的 `--exact` 分别跑 `blog_search_pages_use_only_visible_revisions` 和 `blog_categories_move_only_visible_editable_drafts`。整合 `df2698ba9` 后复验，见 `final-search224-*.log`、`final-withdraw224-*.log`。
- `cargo build --locked --no-default-features --features admin,blog,forum --bin main`。以该制品运行 `tests/admin/install.py --binary <制品> --module blog --module forum --database-sessions --database-queue --browser`、`tests/admin/relations.py <制品> --driver sqlite`；三库分别运行 `tests/admin/databases.py --binary <制品> --driver <驱动> --require-modules --require-member-export` 与 `modules/blog/tests/reviews.py <制品> <驱动> --browser`。同步两处旧用例的准确动作项和顺序，撤权断言仍有效。见 `otp-final224.log`、`relFinal224-sqlite.log`、`db224-*.log`、`schedule224-*.log`。
- 批量移类增加了行操作。原 1280px 固定列遮住标题拖拽手柄，拉宽 100px 后仍只有 167px。限制操作列宽度并允许按钮换行，窄屏保留触控高度。`blog_categories.mjs` 额外核实手柄可命中，`relations.py` 保留原宽度、刷新、键盘和复位断言。两组浏览器并发时分别超时等待编辑页与暗色页，原超时和断言不变，按顺序复测。同步 `cd10135cb` 后重跑最终样式和 `admin_links resource_links`，见 `relFinal224-sqlite.log`、`links224.log`。
- 嵌套包格式与严格 Clippy、全仓 `--final-checks`、三语内容、VitePress 构建、根路径和子路径各 7134 个锚点以及五章桌面与移动浏览器通过。见 `nested-merged224.log`、`strict-merged224.log`、`docs224.log`。未验真机及外部消息服务。

## 2026-12-21 博客批量移动分类与访客阅读 {#blog-bulk-category}

基线 `fec16149c` 加本批，整合 `bd278f35e` 的测试夹具后复跑三库和严格检查。参考 [Filament 批量动作](https://filamentphp.com/docs/5.x/actions/overview) 和 [WordPress 文章分类](https://developer.wordpress.org/reference/functions/wp_set_post_categories/)。复用现有 Admin 同步编辑、角色范围、树选择和批次事务，无新增依赖。每个主键单独构造补丁，批量校验后写入，保留原修订回调。队列动作仍不接受编辑补丁。

- BLOG-01.03。作者通过详情深链接预览 Markdown 标题。第二个作者访问该草稿、无脚本访客直接访问未发布文章均为 404。
- BLOG-01.06。作者在列表勾选两篇草稿，逐层选择三级目标。两条版本从 1 到 2，SQL 查得同一分类和四条修订。原标签、引用和作者未变。缺目标、空目标、其他作者分类及额外字段 422，只有动作权限没有更新权 403，跨作者混选 404，版本过期、重复提交及混入待审 409。均复查之前的记录或最终修订，无部分提交。
- BLOG-01.15。浏览器搜索末级 Destination，父级 Tutorials 和祖先 Guides 仍显示，其他分支隐藏。树形模式由浏览器筛选，选项接口不返回其他作者分类。
- BLOG-01.17。删除含下级的根、被引用的叶节点及移类后的目标均返回 409。其他作者的标签不可删除，已引用的标签受保护。标签完整维护、合并和分类页其他字段未在本批计入。
- BLOG-01.21。作者无法自审（404），通过普通角色接口直接分配受保护的管理员角色被拒（403）。另设编辑角色，在另一进程发布。关闭 JavaScript 的 Chromium 390px 访客从列表进入唯一公开文章，核对标题、标签、分类、正文、视口及列表的 `no-store, private`。撤稿后刷新返回 404，另一副本列表为空。未验外部搜索索引及 CDN。

macOS 隔离源码 `target/tmp/admin-relations/host143`，构建守卫工作流 `admin-forum-final`，下列命令退出 0。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_categories -- --nocapture`。设置 `ADMIN_PLAYWRIGHT_MODULE` 指向 Playwright，SQLite 直接运行，MySQL 8.4.13 和 PostgreSQL 18.7 分别经 `scripts/fixtures/mysql_acceptance.py --`、`scripts/fixtures/postgres_acceptance.py --` 运行。真实 `migrate --force` 两次、`admin:user 1`、两个 HTTP 进程、浏览器和 SQL。日志 `target/tmp/admin-relations/category223-{sqlite,mysql,postgres}.log`。
- 同一清单 `--test admin_reviews` 的重试和回执，`cargo test --locked -p openrust-admin -p module-blog` 68 项通过、3 项手工预览未运行，嵌套验收包格式和严格 Clippy、全仓 `--final-checks`。前端 `npm run build`、文档内容检查与 VitePress 构建、根路径和子路径各 7131 个锚点及三语模块页面桌面和移动视口。日志 `{b,ui,pack,reviews,nested,strict,docs}223.log`。未验实体手机、跨主机和生产服务。

## 2026-12-21 个人待办隔离与团队派发 {#team-assignments}

基线 `f485ecf02` 加本批。参考 [Vikunja 任务与负责人](https://github.com/go-vikunja/vikunja/blob/main/pkg/models/tasks.go) 的处理边界，沿用后台能力目录、当前部门范围、框架事务和数据库通知，无新运行库。个人 `todos` 支持宿主替换，不能假定其字段；派发另用 `admin_team_tasks`，不向个人表写共享行。运行 `artisan migrate`，主管授予 `admin.tasks.dispatch` 并与成员设置共同部门。业务 API 复用后台会话、CSRF 与访问检查，写入按派发方或接收方复查记录、部门、待处理状态及版本。

- ADM-P04.05。隔离 SQLite 的主管、两位同部门作者、另一部门作者、管理员五个账号。作者私人记录可读写，主管无权 403，另一管理员访问非本人记录 404。派发记录不含私人正文。改派后原成员列表归零，旧页面提交 404。移除任职后列表及直接提交均重新检查。
- ADM-S14.01。主管只见同部门且有后台权限的可用人选，普通成员派发及跨部门、自己、不存在的目标均为 403。首轮浏览器发现空姓名筛选返回 422，界面省略空值，接口将空筛选当作未提供。复验空筛选、姓名筛选和派发人、负责人、状态、逾期筛选。
- ADM-S14.02。首次派发和催办在事务后发送通用站内提醒。检查两条通知、无任务标题、催办时间非零。旧版本完成 409，跨部门改派 403，成功改派重置催办标记。附加通知失败由框架报告，不撤销任务，未注入通知库故障。
- ADM-S14.03。新负责人提交结果，派发人按已完成查询并读到同一结果，已完成项撤销和已撤销项完成均为 409。

macOS 上的守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。以下实测均退出 0。

- `cargo test --locked -p openrust-admin --test session team_tasks` 及完整包 68 项，3 项手工预览未运行。修正派生页面目录的精确预期，保留原菜单和普通列表，新增仅有成员管理权不能看主管页和人选的 403 断言。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links team_tasks -- --nocapture`。SQLite 直接执行，MySQL 8.4.13、PostgreSQL 18.7 分别经 `scripts/fixtures/mysql_acceptance.py --` 与 `scripts/fixtures/postgres_acceptance.py --`。三库实际 `migrate --force` 两次、`admin:user 1`、两个独立 HTTP 进程。Chromium 1280px 主管派发、催办和改派，390px 旧成员提交 404，另一成员完成，主管刷新后看到结果，末尾直接查询任务和私人待办。移除测试夹具重复模块引用，整合 `83b6a8c62` 和 `7a0492a42` 后分别复跑三库。
- 独立验收包 `admin_links` 11 项（1440px、390px 各 41 个暗色菜单页面）、嵌套包格式与严格 Clippy、全仓 `--final-checks`、前端 `npm run build`、三语文档内容、站点、根路径与子路径各 7125 个锚点及模块页面浏览器复验。日志见 `target/tmp/admin-relations/{ui,filter,pack,links,nestedMerged,strictMerged,docs}222.log`、`teams222-{sqlite,mysql,postgres}.log`。未验实体移动设备、跨主机传输或真实用户现场。这里只计入四个独立子项，R4 联验与 R7 发布仍独立。

## 2026-12-21 内置登录图形验证、语音和刷新 {#image-code}

基线 `912938b5a` 加本批。ADM-L01.07 的找回入口沿用[宿主密码流程](#host-recovery)，内置密码验证和邮件、短信发码在登录限流外增加可选挑战。参照 [OWASP 验证建议](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html)保留速率限制、CSRF 和宿主二次认证。复用框架会话、缓存原子新增及容器。选用 [captcha-rs 1.1.0](https://github.com/samirdjelal/captcha-rs) 的文本、PNG、WAV 与可覆盖的 `LoginCaptcha`。保留 MIT 与内置字体 OFL。锁文件增加 35 个版本条目、18 个新包名。隔离源码 `target/tmp/admin-relations/host143` 下用守卫 `admin-forum-final` 执行以下命令。

- `cargo tree --locked -p openrust -e normal` 分别核对默认、admin-api、admin、blog、forum、cms。只有 admin 带内置渲染器。未绑定且关闭依赖时开启返回 422，原设置及登录保留。
- `cargo test --locked -p openrust-admin` 和追加 `--features captcha` 各通过 67、68 项，各保留 3 项手工预览。访客真实渲染器，图像、音频和 120 秒有效期。覆盖会话隔离、刷新、错误、过期、密码错误后重放、成功登录、关闭 404、登录后 409。测试邮件器无图拒发，正确验证只投递一次，重放 422，邮件码登录不重复答题。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links captcha_refresh -- --nocapture` 通过。隔离 SQLite、真实 Artisan 迁移和管理员授权，Chromium 核对 no-store、返回字段、图片解码、语音进度、刷新清空、旧题被拒后自动换图、关闭开关后恢复登录。
- 首次 `password_reset_http` 编译触发 32 GB 停线，守卫持锁清理 42,334,490,624 字节后复跑。`python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked -p openrust-fortify --test password_reset_http` 强制隔离 MySQL 8.4.13，6 项均通过。覆盖宿主发起找回、令牌与记住登录状态轮换、表单和 CSRF、保存失败后重试、并发领取及事件失败。这是宿主 HTTP 联验，找回页入口的浏览器证据见上文。
- `cargo build --locked --no-default-features --features admin,blog,forum --bin main` 后 `python3 -B tests/admin/install.py --binary <制品> --module blog --module forum --database-sessions --database-queue --browser` 复验原有登录和业务入口。前端 `npm run build`、Admin 启用 captcha 的严格 Clippy、独立验收包格式与严格 Clippy、全仓 `--final-checks` 和三语内容、构建、站内链接、模块页 Chromium 根路径及子路径均退出 0。整合 `eccba237c` 的独立验收清单后重跑两处格式与严格 Clippy 均退出 0，见 `{nested,strict}Merged221.log`。
- 日志 `target/tmp/admin-relations/{tree,packs,mail,browser,ui,host,otp-final,nested,strict,docs}221.log`。无真实邮件或短信供应商调用。未测实体移动设备、无障碍读屏及真人辨认率，不能据此评定自动识别抵抗力。

## 2026-12-21 页面目录同步与独立菜单编排 {#menu-pages}

- 在 `2ff4f928b` 上开发，合入安装器与模型字段测试后在 `4bb98ff77` 复跑。沿用 [Filament 导航分组](https://filamentphp.com/docs/5.x/navigation/overview)、[Ant Design Tree](https://ant.design/components/tree/) 和当前页面目录。服务端 `panel/catalog.rs::entries` 统一消费 pages.json、权限与数据范围，菜单和页面清单共用授权键。移除浏览器对同一来源的二次拆分，保留 18 种语言已配置名称、内建页面与实际请求的独立校验。无新表或依赖。
- 首次扩展默认清单导致包内 3 项精确断言失败。保留默认 `GET /menus` 的资源语义和顺序，后台显式用 `GET /menus?pages=1` 读取派生页。原断言未动，补充委派用户展开清单的精确断言。`cargo test --locked -p openrust-admin` 66 项通过，3 项手工预览忽略。与菜单专项同参数换 `--test admin_links resource_links` 退出 0。Chromium 1440/390 各 40 个暗色页面，三种布局、搜索、收藏、标签、并发失败指示、18 种语言、Blog 和 Forum 真实编辑、版本冲突、直达、撤权均通过。
- 守卫 admin-forum-final 下，隔离源码执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_menus menu_links -- --nocapture`，MySQL 和 PostgreSQL 分别经 `scripts/fixtures/{mysql,postgres}_acceptance.py --` 包裹，三库各 1 项退出 0。真实迁移、授权、缓存及同一会话 Chromium。Blog 和 Forum 资源与用户、分组、权限、组织页各出现一次。U01 单独移入六级路径，改英文显示名，U02、U03、U04 不变。页面号书签仍到达成员表。不存在的键 403，超深及路径重名 422，旧快照 409，隐藏不影响获准 API，恢复后正常。撤销用户管理后同会话保留角色页，成员和分组不再出现在清单且保存 403，成员接口 403。链接及重装回归通过。
- 默认四级，`admin.menu_depth` 允许 2 至 32，读取时保留调低前在安全上限内的路径。OpenAPI 与 UI 同步。未逐个实测所有深度、外部网站或实体手机。三语站点两种基址各 7122 个锚点、60 个页面检查通过。前端打包与类型检查、验收包格式和相关目标严格 Clippy、全仓 `--final-checks` 退出 0。日志位于 `target/tmp/admin-relations/pages220-*.log` 和 `{ui,pagesUi,packageFinal,nested,strict,docsFinal}220.log`。

## 2026-12-21 成员详情与登录标识变更 {#member-detail}

- `20bfe2633` 加本批，宿主维护用户名和手机号，沿用 `MemberDirectory` 已授权字段。编辑前显示姓名、编号和有权读取的邮箱，长邮箱断行。与 [多标识建号](#member-identifiers)、[委派范围](#member-client) 互补。
- 守卫 admin-forum-final 隔离源码运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links member_identifiers -- --nocapture`，1 项退出 0。真实 Artisan 迁移、授权、配置缓存，SQLite 独立标识唯一索引。390 CSS px Chromium 管理员建号后编辑，用户名和手机号分别冲突 409，保留输入且整行无变化。有效 PATCH 204，重载详情及数据库一致。两种旧标识均查无结果且登录 401，两种新标识均精确命中并登录到原 ID，普通成员访问目录 403。自改和打开抽屉后撤去目标最后一个角色再保存均 403，原记录不变。
- 复用隔离配置夹具后用相同参数执行 `--test admin_menus menu_links`，1 项通过。前端类型检查及打包、验收包格式和相关目标严格 Clippy、全仓守卫 `--final-checks` 退出 0。见 `target/tmp/admin-relations/{memberFinal,menuFinal,ui,nested,strict}219.log`。本批新浏览器路径未跑其他数据库或实体手机。

## 2026-12-21 资源表格密度、偏好和本人操作来源 {#table-preferences}

- 基线 `8739d5daf` 加本批。沿用 [Ant Design Table](https://ant.design/components/table/) 与已装 ProComponents 3.0.0 的受控 size 和 onSizeChange，沿用当前后台路径和账号的外观存储。独立浏览器间不承诺同步。无新依赖。
- 隔离源码，守卫 admin-forum-final 执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links account_preferences -- --nocapture`，退出 0，1 项。见 `tests/admin/preferences.mjs`。SQLite 真实迁移、授权及登录，Chromium 1440 下切换全屏、三语、主题、页签和面包屑。紧凑模式刷新后仍生效，新增博客文章 201，论坛列表共享密度。从本人操作详情返回博客列表，经表格工具栏反向改为宽松。换账号恢复标准密度、页签与独立历史，切回原账号保留宽松，恢复默认再刷新。撤销文章列表权限后 390 下仍见本人日志，不再显示来源入口，直接读列表 403。
- 同参数换 `--test admin_menus menu_links` 单测 1 项通过，退出 0。先前过滤到 0 的命令未计。前端类型检查与打包、独立验收包格式及相关目标严格 Clippy、全仓 `--final-checks` 均退出 0。三语文档两种基址各检查 7122 个锚点，三语 390/1440 共 60 页通过。日志在 `target/tmp/admin-relations/{prefFinal218,menu218fixed,ui218,nested218,strict218,docs218}.log`。未覆盖实体手机、其他浏览器及多设备同步。

## 2026-12-21 菜单拖动、命名路由与安全外链 {#menu-links}

在 `ca3c8fa65` 隔离快照上核对[Filament 导航项](https://filamentphp.com/docs/5.x/navigation/overview)、[Ant Design Tree](https://ant.design/components/tree/) 和 [OWASP 跳转目标建议](https://cheatsheetseries.owasp.org/cheatsheets/Unvalidated_Redirects_and_Forwards_Cheat_Sheet.html)。沿用本仓命名路由生成器、HTTP Uri、Gate、菜单行、目录事务和原始快照。固定上游没有要求引入新的后台菜单服务。没有新增表或依赖。

- U05.03/.04。管理员从宿主登记清单挑选命名路由与固定 HTTPS 目标，按类型筛选、预览英文译名、真实拖动顺序后重新请求核对。新标签页访问首页与本地拦截的外链，检查地址、`opener` 和 `rel`。未对示例域名发出真实外部请求。非法协议、带凭据地址、路由失效和双目标不入选，客户端篡改目标或缺少链接快照 422，未登记键 403，旧快照 409。
- U05.01 部分。删除只移除菜单行，查库只剩站内链接，原配置可重新添加。移除目标能力后同一会话不能列出或写回该链接，恢复权限可重新添加。撤销菜单管理权后拒绝编辑，撤权不删配置。仍需复验派生页独立配置与同步，现有目录四级边界未变。
- 守卫 `admin-forum-final` 下 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_menus menu_links -- --nocapture`，SQLite 临时文件和 `scripts/fixtures/{mysql,postgres}_acceptance.py --` 分别执行，全部退出 0。每库独立 Artisan 迁移、管理员授权、生成配置缓存、注入本次隔离宿主清单、真实 HTTP、Chromium 及 SQL。未替开发者实际部署外站、生产配置或现场浏览器验收。
- 前端 `npm --prefix vendor/openrust-admin/resources/js run build`、验收工程格式与严格 Clippy、根 `--final-checks` 通过。三语站点内容、VitePress、根和子路径分别 7122 个锚点、390 与 1440 像素模块页面通过。日志 `target/tmp/admin-relations/*217*.log`。
- 同一隔离源码运行 `cargo test --locked -p openrust-admin` 66 通过、3 项人工预览忽略，独立验收工程 `--features admin-spa --test admin_links` 5 通过。真实桌面及窄屏暗色 40 页、登录语言、博客与论坛详情和编辑、权限失效、个人及任职回归通过。

## 2026-12-21 组织展开、任职联动与范围预览 {#assignment-linkage}

在 `dcf079238` 的隔离快照补 `tests/admin/organization.mjs`，由 `tests/acceptance/tests/admin_links.rs` 的 `organization_tree_and_assignments_follow_current_parents` 启动真实服务。守卫 `admin-forum-final` 下运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links organization_tree -- --nocapture`。自动构建 admin、blog、forum，独立 SQLite 执行 `artisan migrate --force`、`artisan admin:user 1`。Chromium 经会话及 CSRF 登录，390×840，1 通过，退出 0。初次夹具未提供其他账号，候选接口会排除本人，已补普通成员并断言自己不出现在名单中。

- U07.04。按展开行新建 Editorial 下的 Local，继而建子部门 Field 和岗位 Editor，逐次核对预选上级及 API 返回的 ID。重复 Field 返回 409、草稿保留，重新查询只有两个部门。
- U10.01。先选 Local 与 Editor，切到 Field 后岗位清空。重新选完再切换到默认组织，下级两项清空，岗位不可选。提交显示必填，数据库无任职。重选有效组合后 PUT 204，刷新仍显示完整路径，部门与岗位主键准确，Reader 未获额外角色。跨部门错配 422 见[三库防错](#role-ownership)。
- U06.01～05。复用同一代码的[三库双进程记录](#role-ownership)，`tests/admin/databases.py` 对博客文章和论坛主题分别按 SQL 全体、本人、部门和含下级比较范围预览的实际用户 ID，未授权作者请求预览 403。指定部门的读写与同名调岗撤权覆盖列表、旧链接、仪表盘和导出，业务分组 `custom:group` 覆盖并发变更、旧快照 409 和成员变化后的实际授权。预览显示范围内所有者，最终可读记录还取决于资源策略。
- 独立验收工程格式检查、严格 Clippy 及根工作区 `--final-checks` 均退出 0。日志 `target/tmp/admin-relations/{org,nested,strict}216.log`。未覆盖实机触屏与外部组织目录。

## 2026-12-21 组织任职与撤权保护 {#role-ownership}

在 `316f6a2ce` 隔离源码加本批断言。复用守卫 `admin-forum-final` 构建的 `cargo build --locked --no-default-features --features blog,forum --bin main`，以 `admin-rel-pages --disposable` 依次跑 `python3 -B tests/admin/role_contract.py <binary> <driver>` 和 `python3 -B tests/admin/databases.py --binary <binary> --driver <driver> --require-modules --require-member-export`。独立客户端按 `ADMIN_CLIENT_DIR` 加载依赖，实机 Artisan 导出 OpenAPI，生成类型并请求另一 HTTP 进程。sqlite 用临时库，mysql、pgsql 分别通过 `scripts/fixtures/{mysql,postgres}_acceptance.py --`。六次退出均为 0，模块进度复算与同一源码全仓 `--final-checks` 格式和严格 Clippy 通过。日志在 `target/tmp/admin-relations/{repeat,db}215-{sqlite,mysql,pgsql}.log`。

- U01.03/.08/.09。沿用[组织树](#member-tree)及本轮 `otp-final210.log` 的 Chromium 条件筛选。内置管理员仅一人，本人及受限账号尝试移除其授权或删除内置角色均 403，本人停用 403，查库仍有原授权且本人可访问。以 SQL 写入被授予角色用户的博客草稿和论坛主题，撤销其唯一角色 204，另一进程原会话 403，后台成员检索归零，原账号邮箱、两条记录作者、标题和正文原样保留。这里只核对撤权效果，未用这组夹具证明前台发布。
- U02.03、U03.02/.04/.05、U04.01/.03、U05.05。独立客户端对分组非空、角色引用、过期快照验证 409，重复授权不增加记录。三库核对角色复制保留范围、权限清单同步与并发清理、直接访问及旧会话撤权，隐藏入口不收回已授能力，缺少菜单管理权不能靠页面显隐越权。越级委派另见 `session214.log` 的 `copying_roles_requires_delegable_permissions_and_preserves_scope_protection`。U04.02 复核同一界面制品的 `tests/admin/install.py` 与 `otp-final210.log`。Chromium 在复制角色后勾选 `admin.media.view`，授权与撤销筛选分别显示和排除该变更，保存 200。按角色名、能力前缀和已授权过滤矩阵，保留查看、排除删除。只同步移除一项失效授权，查库两项有效授权仍在。菜单编辑另验。
- U07.01～03、U08.01～03、U09.01～02、U10.02/.04。初装单一默认组织且无虚构任职。管理员建第二组织、同名部门与同名岗位，调整排序、增子部门、设置负责人，重复兄弟 409，自指与循环 422，存在下级删除 409。跨部门错配 422 且任职为空。主职与兼任切换默认组织仍有两条，名册去重为一人，过期主职变更 409，解除负责人任职 409，调岗、解除负责人再解除任职成功，SQL 确认未获角色。跨组织检查、停用及重启用沿用 `tests/admin/install.py` 的 `Admin HTTP PASS` 和[调岗回归](#member-transfer)。展开行就地新增和联动界面另验。

## 2026-12-21 本人资料、宿主验证与改密 {#profile-verification}

基线 `b2c1e3779` 加本批。核对[固定 Laravel Rust 邮箱验证](https://raw.githubusercontent.com/laravel/rust-framework/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/verification.md)、[OWASP 账号标识变更](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html#changing-a-users-registered-email-address)、本仓 Fortify 资料动作及用户套件。后台展示本人资料，已配置的用户名和电话仅供读取。验证状态来自宿主 `MustVerifyEmail`，仅在当前邮箱相符时投影，页面链接来自同源命名路由。没有新增验证凭据或邮件通道。

- P01.02、P02.01。macOS 隔离源码 `admin-forum-final`，`cargo test --locked -p openrust-admin --all-features --test session` 37 通过，2 个手工预览忽略。分别以用户名、电话、邮箱登录，只显示本人标识，直接修改手机返回 422。独立清单 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links personal_profile -- --nocapture` 通过。SQLite 实际迁移和授权，Chromium 390px 改名返回 204，页面、接口和落库的去空格姓名一致。未选配的标识和宿主链接不出现。当前密码错误 422，无密码回显，原会话仍可用。正确改密后原会话及原密码 401，新密码 200。内置改密沿用注销并要求重新登录的安全契约，另一个“退出其他设备”动作保留当前会话。
- P01.03。独立清单 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_profile -- --nocapture`，在临时副本装配真实 Fortify `starter_ui`、纯 API 后台、SQLite 和内存邮件。内层 `admin_profile_verification` 及外层各一项通过。注册并验证后无准入 403，授予后台角色后资料只读，宿主页 200，后台 PATCH 404。宿主确认密码后修改邮箱，读回新邮箱未验证且验证页 200。旧签名链接 403，新链接 204，再读时已验证且不再返回验证入口。宿主只读策略不允许直接变更手机或用户名，本批不提供手机号换绑。未验外部邮件传输、真实手机或自定义认证服务。
- 独立清单格式和严格 Clippy、前端 `npm run build`、全仓 `--final-checks`、三语内容与构建、根目录及子路径导航锚点和 390px、1440px 五章均退出 0。打包有组件指令及体积提示。日志 `target/tmp/admin-relations/{fmt,ui,session,host,nested,signin,strict,docs}214.log`。

## 2026-12-21 个人待办、重试与账号隔离 {#personal-tasks}

基线 `f9f465f75` 加本批回归，三项浏览器场景退出 0。复核并行安装器提交 `093f5ce6b` 后在同步源码上执行全仓检查。沿用内置 `admin_todos` 和显式登记的 `PersonalTodos`，工作台及完整编辑均消费同一套资源服务。没有修改待办协议或数据表。

- macOS 隔离应用，守卫 `admin-forum-final` 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- --nocapture --test-threads=1`。真实 `admin,blog,forum` 制品执行迁移、授权、启动 HTTP，独立 SQLite，两个同角色管理员。Chromium 工作台拒绝空标题，创建返回 201，核对归属。另一账号列表为零，详情、更新和删除均 404。本人完成和重开后经 API 和表记录回读。Markdown 预览有粗体、忽略原始标签，详情抽屉同样可读。普通和紧急、已完成和未完成、标题搜索分别核对命中与空结果。390px 清空后持久化为 NULL，删除后查表无记录且再次 GET 404。
- 首轮核对写接口，更新与删除均按资源协议返回 200。预览切换会卸载输入框，保存后页面会跳转，改为定位编辑器并用独立 GET 回读。完整套件发现工作台和论坛在错误卡片上按所有按钮定位重试会命中三个操作，改为引用具名重试按钮。复验并发进度、失败恢复、博客论坛深链、两个宽度 40 个暗色菜单、登录和待办。
- `cargo test --locked -p openrust-admin --all-features --test access personal_todos` 单项通过，显式登记拒绝伪造归属与超长内容。独立验收包格式与严格 Clippy、全仓 `--final-checks`、三语内容、站点构建与根目录和子路径桌面及手机视口检查均退出 0。日志 `target/tmp/admin-relations/{access,nested,retry,strict,docs}213.log`。未验证真机，P04.05 团队任务派发与个人范围联验仍待开发。

## 2026-12-21 登录环境提醒与成员授权 {#login-change}

基线 `54a49d904` 加本批。参考[登录历史与环境变化提醒](https://github.com/rappasoft/laravel-authentication-log)和[固定版通知](https://raw.githubusercontent.com/laravel/rust-framework/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/notifications.md)。使用现有登录审计和数据库通知，不引入设备指纹库或新表。仅在已识别本人、登录成功且本次审计已写入时发提醒。比较两次均已知的 IP 或设备平台类别，网络变化可能误报，提醒不参与认证。未覆盖同时登录的提醒条数保证、外部通知渠道或实体设备。

- L01.08。macOS 隔离源码，守卫 `admin-forum-final` 下 `cargo test --locked -p openrust-admin --all-features --test session` 37 通过，2 个手工入口忽略。首次登录、失败、同平台更新不告警，跨平台本人收到一条，消息无原始设备、邮箱或密码。独立包 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links login_restores -- --nocapture` 通过。真实 Chromium 两个会话共享同账号收件箱，SQLite 夹具把上次地址设为文档保留地址，再经本地 HTTP 登录。仅本人收到 `admin.login.changed`，正文不含地址。复验轮换、深链、拒绝重放和撤权切换。
- U01.04、06、07。上述制品启用 `admin,blog,forum`。守卫 `admin-rel-pages --disposable` 下运行 `python3 -B tests/admin/databases.py --binary <制品> --driver sqlite --require-modules --require-member-export`，MySQL 和 PostgreSQL 分别由 `scripts/fixtures/{mysql,postgres}_acceptance.py --` 包装同命令并改驱动为 `mysql`、`pgsql`。三库均退出 0，均有 `Admin member export PASS`。两个进程竞争重置只有一个成功，过期重放 409、撤权和内置账号 403，旧会话和原密码 401，新密码可登录，审计仅一次成功且无凭据。重复批量禁用与恢复、混入本人 403、缺失目标 404 且无部分恢复。成员导出需要实际授权，混入本人 403，两位停用成员下载 `members.xlsx` 核对姓名、角色、状态和邮箱不外泄。未启用导出时强制模式不得跳过。委派专员的授权、撤权与导出另见本轮 `session`。沿用本账本 2026-12-18 的 02.01 跨页批量启禁和管理员跨页导出浏览器实测（分别接续 `49d9d07f9`、`899176ee3`），本轮复测后端及权限。
- 工作区 `--final-checks`、三语内容检查、站点构建及根路径和子路径锚点、390px 和 1440px 五章浏览器回归均退出 0。日志 `target/tmp/admin-relations/{session,signin,docs,strict}212.log`、`db212-{sqlite,mysql,pgsql}.log`。

## 2026-12-21 宿主登录和找回密码入口 {#host-recovery}

基线 `d242b6ec0` 加本批改动。复核[固定版认证](https://raw.githubusercontent.com/laravel/rust-framework/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)和 `vendor/openrust-fortify/src/http/routes.rs`。沿用宿主访客命名路由、会话与限流。只展示可解析的站内 `password.request`，入口继承路由前缀。无宿主视图、内置认证和二次挑战不显示找回链接。未增加密码重置接口或账号数据。

- L01.05。macOS 守卫 `admin-forum-final` 隔离源码，`--disposable -- python3 -B tests/admin/socialite.py`，退出 0。原脚本在仓库子目录归档到空文件，改为从 Git 根归档，再替换受测包源码与资产。SQLite、390px Chromium 访问本地模拟 OAuth 服务，Google 回调 302 后按账号准入区分访问，GitHub 入口可见。关闭注册时新建账号被拒，原有绑定可继续登录。找回链接指向宿主 `/forgot-password` 且 GET 200。首次编译触发磁盘停线，守卫清理后重跑成功。没有连接真实第三方账号。
- L01.06。隔离应用 `cargo build --locked --no-default-features --features admin,fortify --bin main`，`artisan fortify:install --no-interaction` 后仅在临时配置关闭视图、启用邮箱验证，重编再运行 `python3 -B tests/admin/install.py --binary <制品> --fortify --passkey` 退出 0。Chromium 虚拟认证器注册、退出后通行密钥登录、账号停用后管理准入拒绝与认证审计。错误密码确认 422，二次校验未完成时业务入口 401，旧恢复码重放 422。关闭视图时 JSON 和登录页均无找回链接。未验实体密钥及真实邮件服务。
- `cargo test --locked -p openrust-admin --all-features --test session`、独立验收包 `admin_links login_restores`、前端 `npm run build`、守卫 `--final-checks`、三语内容和站点构建、根路径与子路径的链接及桌面/移动端浏览均退出 0。日志 `target/tmp/admin-relations/{soc,fortify,session,signin,ui,strict,docs}211.log`。L01.07 仅覆盖找回入口，图形验证及完整联验另计。

## 2026-12-21 读取故障、验证码与设备 {#read-recovery}

基线 `6cfdc8716` 加本批修改，macOS 隔离源码和 SQLite。参照[固定版错误响应](https://raw.githubusercontent.com/laravel/rust-framework/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/errors.md)和[组件库异常页](https://ant.design/components/result/)，沿用框架 `RequestId`、工作区历史及现有 Alert。浏览器不显示 5xx 正文，保留校验错误和 401 处理。下列命令从构建守卫运行，日志在 `target/tmp/admin-relations/`。

- L03.01～03。`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links login_restores -- --nocapture` 成功退出 0（`signin210.log`）。`signin.mjs` 第二个管理员打开不存在的资源，页面外壳加载，实际 schema 请求 404，显示响应中的编号、没有重试按钮，忽略外部返回参数，回到本站工作台。390px 下仅拦截论坛定义的 GET，依次注入带内部堆栈的 503、断网和 HTML 502。显示模块、状态与合法请求编号，未泄露正文，断网后无旧编号，第四次读取恢复，原工作区 DOM 仍连接。1280px 站内切页阻断菜单读取，返回上页还原论坛。网络故障和网关错误为浏览器拦截，未在生产环境停机。
- L01.02。在未改动的后端 `f2c54471b` 上，`cargo test --locked -p openrust-admin --all-features --test session` 退出 0（`session209.log`，36 通过，2 手工预览忽略）。`settings::sms_login_binds_the_code_to_the_session_and_checks_access_again` 仅短信模式屏蔽密码，隔离通知通道接收六位码，重复发码 429、跨会话和停用后提交均 401，恢复后登录并轮换令牌，旧会话重放拒绝。未发真实短信。
- L01.03、04。构建 `cargo build --locked --no-default-features --features admin,blog,forum --bin main` 后 `python3 -B tests/admin/install.py --binary "$CARGO_TARGET_DIR/debug/main" --module blog --module forum --database-sessions --database-queue --browser` 退出 0（`otp-final210.log`）。安全设置启用邮件后 390px 从密码切至邮件，实际接收本地 SMTP 六位码进入后台，核对审计不含验证码、依赖保护、仅邮件登录方式与密码恢复。单密码不显示切换见 `signin210.log`，仅短信、标识组合与操作者最后可用方式保护见 `session209.log`。未连接外部 SMTP。
- 同一安装套件实测 P01.01 裁剪私有媒体、保存头像 204、个人菜单和资料显示 PNG，品牌接口 404，移除后旧地址 404。P02.02 错密退出其他设备 422、正确凭据 204，保留本人单一会话，旧客户端 401 并有审计。P03.01 三台会话中按名称确认密码撤销一台，余两台、目标 401，混合 Guard 设备拒绝操作。U01.05 管理员确认后强退 Reader，返回撤销一台、其他变化零，列表更新，Reader 再请求 401；匿名访问设备 401。未将个人改密、找回密码或双因素流程计入上述设备项。
- `npm --prefix vendor/openrust-admin/resources/js run build`、全仓 `--final-checks` 退出 0，`ui210.log`、`strict210.log`。安装套件验证上传出错不回显 503 内容，仅重试失败文件。守卫内先编译 `blog,forum` 保存为独立 API 制品，再编译 `admin,blog,forum`，`python3 -B tests/admin/relations.py <UI制品> --driver sqlite --api-binary <API制品>` 退出 0（`joint210.log`），行展开 503 时无内部消息、无旧详情，重试恢复原关联数据。三语正文、站点、每个基址 7122 个链接与桌面和移动视口均通过（`docs210.log`）。同步 `ae063a452` 的独立 Webhook 测试后，复跑登录恢复及全仓检查仍退出 0（`rebase210.log`、`strict-final210.log`）。未重测生产代理、实体终端或多库。

## 2026-12-21 登录与撤权恢复 {#signin-recovery}

基线 `f2c54471b` 加本批改动。复核[固定版会话认证](https://raw.githubusercontent.com/laravel/rust-framework/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md)、[面板准入](https://filamentphp.com/docs/5.x/users/overview)与[认证限流](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html)。原先已登录但失去准入的用户刷新后只收到纯文本 403。现在 `panel/ui.rs` 以 403 交付公开登录页、禁止缓存，仍由服务端校验资源请求，JSON 维持 403。页面提供退出与站内首页入口。

- macOS 隔离源码、SQLite、文件会话、`admin,blog,forum`。守卫 `admin-forum-final` 执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links login_restores -- --nocapture`，退出 0。Node 使用 `ADMIN_PLAYWRIGHT_MODULE` 指向本机 Playwright 包。`tests/admin/signin.mjs` 用 390×880 Chromium 触屏视口实测 L01.01、09，错密五次 401 后正确密码亦 429，独立账号登录 200，CSRF 轮换，回到带语言和搜索参数的获准页面。
- L02.01～03 在博客标签输入草稿后清会话，保存仅一次 401，重登表单无值、表中零行。撤销标签读取权限再打开论坛，旧标签移除，博客接口 403。撤销后台角色后刷新得到 403 和 no-store，JSON 403，无业务表格，退出后换账号访问成功，`me` 返回用户 2，未重放保存。
- `npm --prefix vendor/openrust-admin/resources/js run build`、`cargo test --locked -p openrust-admin --all-features --test session`（36 通过，2 个手工预览忽略）、独立验收包 Admin 严格 Clippy、`--final-checks`、三语正文、站点构建及根目录与子路径链接、桌面和移动视口检查均退出 0。日志在 `target/tmp/admin-relations/{ui,signin,session,nested,strict,docs}209.log`。未验实体移动设备，异常登录提醒与宿主找回密码继续单列。

## 2026-12-21 插槽顺序与显式替换 {#resource-hooks}

macOS ARM，基于 `9ca1d6e37` 加本批改动，正向验证同步至 `c03230507` 的 Passport 独立测试更新。参考 [Filament 的作用域钩子](https://filamentphp.com/docs/5.x/advanced/render-hooks)，沿用 Admin 原有资源注册、插槽与授权。无额外依赖。每个应用启动时按资源路径和插槽编排，默认区块、业务追加、宿主显式替换分阶段执行，同阶段按升序优先级及名称。回调只接收账号，不能覆盖授权或写入生命周期。仅允许替换默认区块或追加项，禁止替换链。

- admin-forum-final，隔离 host143，`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_hooks --test admin_components -- --nocapture` 分目标运行。admin_hooks 四次重编，重复名称、目标不存在、循环替换、争用同一目标分别使真实 `artisan route:list` 退出 1，错误均包含资源、类型及应用源码位置。测试本身通过。
- admin_components 从三语文档核对并编译相同示例，临时 SQLite、应用配置缓存、真实 HTTP 和 Chromium 登录。博客标题区依次返回 Default、First、Second、Last、Site editor 1，确认被替换的业务内容未显示，论坛同名钩子仅输出 Forum only。两页独立渲染。撤回文章编辑权限后对应区块不出现在 Schema。回归动作和主题成功。
- Admin 全功能 access 31 通过，关闭默认功能后用 `cargo test --locked -p openrust-admin --no-default-features --test access` 验证，磁盘停线退出 75，守卫持锁释放 44,711,133,184 字节后重跑，26 通过、退出 0。验收包格式与相关严格 Clippy、根 --final-checks、三语内容和构建、根和 /docs/ 下各 7122 个章节锚点及 60 个模块页面均通过。日志见 target/tmp/admin-relations 下 reject208、hooks208、access208、api208、nested208、strict208、docs208.log。手动预览、实体设备、外部数据库不在本批范围。
- R1 14/14、R2 92/92 为逐项功能统计，R2 阶段联验。相同隔离源码用 `cargo build --locked --no-default-features --bin main` 分别启用 `blog,forum` 和 `admin,blog,forum`，以两个不同进程和独立会话执行 `python3 -B tests/admin/relations.py <Web> --driver sqlite --api-binary <API>`，日志 joint208.log。内置创建、独立端用 admin:openapi 生成的 TypeScript 客户端修改、内置读回，API 端管理页面和脚本均 404。结合[两客户端三库关系和动作](#typed-morph)、[删除恢复](#resource-trash)、[事务回滚](#transaction-jobs)、[定制保护](#fields-and-customization)和本批冲突路径，完成共用资源阶段验收。未覆盖 R3～R7 的后续业务及发布门槛，用户现场验收单列。

## 2026-12-21 单条动作跨页授权 {#action-destination}

基于 `ab374f3dc` 加本批改动，macOS ARM。参考 [Filament 的成功后导航](https://filamentphp.com/docs/5.x/actions/create)，沿用本仓 Resource、Gate、OpenAPI 与 pageUrl。仅会话单条同步动作按资源注册表和目标 view_any 决定是否附加 redirect_resource。避免提交后追加权限查询失败让客户端误判写入。目标列表仍走自身授权。

- admin-rel-pages 执行 `npm --prefix vendor/openrust-admin/resources/js run build`。admin-forum-final 在隔离源码 host143、临时 SQLite 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_components --test admin_reviews -- --nocapture`，分两次运行。Chromium 实际登录，核对 admin:openapi 动作响应、缓存配置。博客文章并发编辑后送审 409，停在原分页。重新加载后 200，保留 en 导航至审核页面并读取列表。加载后撤销审核列表权限再送另一篇，200 仅返回 id，停在原页，直访目标 403。独立 Worker 的批次重试与权限复核通过。
- Admin 全功能 access 31 通过，手工预览未运行。验收包格式与相关目标严格 Clippy、根 --final-checks、三语内容和站点构建、根路径与子路径锚点和窄屏桌面浏览通过，最终命令均退出 0。日志见 target/tmp/admin-relations 的 ui207、jump207、reviews207、access207、nested207、strict207、docs207.log。未复验物理设备、其他浏览器及外部数据库，未对第三方资源承诺导航。

## 2026-12-21 授权菜单暗色全页 {#dark-pages}

macOS ARM，基于 `968662ecc` 加本批测试。守卫 admin-forum-final，隔离 host143 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- --nocapture`。管理员在 Admin + Blog + Forum 临时 SQLite 站点实际登录、切换暗色并枚举已授权菜单。1440×900 和 390×900 各打开 40 页。逐一核对 HTTP 200、无异常子请求、主区名称和非空正文、暗色样式、加载结束、无错误面板、文档不横向溢出，未收集到浏览器异常。浅色入口见[工作区导航](#workspace-progress)。另验三种布局、18 种登录语言、抽屉、博客和论坛操作、失败重试及撤权。验收包格式及相关目标严格 Clippy、根 --final-checks 均退出 0。日志见 target/tmp/admin-relations 的 links206.log、nested206.log、strict206.log。范围仅限此组合的可见页面，未覆盖另装模块、物理设备、其他浏览器和人工视觉评审，仍须 R7 联验。

## 2026-12-21 快速创建与主题覆盖 {#quick-create}

macOS ARM，基于 `93c467b33` 和本批修改。构建守卫 admin-forum-final，隔离源码 host143，临时 SQLite、文件会话和 Chromium。命令均退出 0。

- ADM-GR.09。原有博客标签 POST 空对象只报 body，表单无法关联错误。创建时先验证必填项，再拒绝原始空对象。管理员在 1280 的博客标签和 390 的论坛版块抽屉空提交，断言 422、errors.name 和控件 aria-invalid。改正后 201，重新请求列表、详情核对 ID 和名称，URL、博客搜索条件不变，没有文档导航。撤销创建权限后无按钮，直接提交 403。空 PATCH 和未知字段仍返回 422，联动字段仍检查已保存状态。
- ADM-HK.06。宿主仅覆盖博客英文标题，内容标签及简中标签保持原值。实编文档示例，刷新配置缓存后读取标题及主色，非法颜色 422 且未落库，合法站点修改 204。比较站点、个人覆盖、移除个人覆盖后的实际 CSS 变量。复验组件及页面权限。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links --test admin_components -- --nocapture` 分目标各通过 1 项。另跑 `cargo test --locked -p openrust-admin --all-features --test access`，31 通过，手动预览入口未运行。验收包格式、相关目标严格 Clippy、根 --final-checks 通过。admin-modules-docs 的三语检查、站点构建、根与 /docs/ 各 7119 个章节锚点、两档视口共 60 个模块页面通过。日志在 target/tmp/admin-relations 下的 links205、theme205、access205、nested205、strict205、docs205.log。此批未复测服务数据库、实体手机和第三方主题。

## 2026-12-21 资源事务与失败任务恢复 {#transaction-jobs}

基于 `cb7087b36`。核对[固定版派发时机](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queues.md)、[面板事务](https://filamentphp.com/docs/5.x/panels/configuration#enabling-database-transactions)及[事务发件箱](https://microservices.io/patterns/data/transactional-outbox.html)。已有提交后事件可通知其他模块，但业务提交与事件投递之间可能中断。同库任务复用框架 `QueueManager::dispatch_in_database_transaction`，无新表或队列依赖。变更仅涉及 Admin 钩子和消费者。未发布接口 `Resource::after_write` 第二参数改为 `&mut openrust::database::Transaction`，宿主自行实现时需补参数。普通写入、树排序、行和批量动作都传实际事务。既有博客、CMS 修订逻辑不自动投递索引任务。

- ADM-HK.07。独占快照编译三语相同示例，在博客文章创建钩子登记 indexing 队列并保留原修订逻辑，Provider 注册测试处理器。管理员经 HTTP 创建，在修订不可写和队列表不可写时均返回 500。两次均无文章、修订和待处理任务。恢复表后创建 201，撤权创建 403。只留文章、修订、任务各一条，载荷无私有正文。索引表仅用于隔离夹具。
- 停止 HTTP，独立数据库 Worker `queue:work database --queue=indexing --once --tries=1` 首次落索引后模拟确认失败。核对失败库和 `queue:failed` 同一 UUID，`queue:retry <uuid>` 返回 0，第二个进程按文章键幂等处理，队列与失败记录均清空，索引、文章及修订仍各一条。回滚不派发和同步监听报错另见[资源事件](#resource-changed)。未验证跨库、外部消息中间件或主机断电。
- macOS ARM，守卫 admin-forum-final。分别直接及经 `python3 -B scripts/fixtures/{mysql,postgres}_acceptance.py --` 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_delivery -- --nocapture`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过三项（含两个夹具保护断言）。宿主源码在测试后还原。另验 admin_reviews、admin_public、Admin 全功能 access 31 项（手工预览未跑）、CMS sections 14 项、六组独立测试严格 Clippy、全仓格式和严格 Clippy，均退出 0。三语内容与构建、双基址各 7119 个链接及 60 个模块页组合通过。日志 `target/tmp/admin-relations/{jobs204-*,reg204,nested204,public204,final204,docs204}.log`。

## 2026-12-21 字段权限、查询和定制保护 {#fields-and-customization}

macOS ARM，基于 `9bfd6cc16` 加本轮公开限流。守卫 admin-rel-pages，使用隔离的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。各库均运行以下三组，最终全部退出 0。两种服务库由 scripts/fixtures 对应夹具按次提供，不连接用户库。

- ADM-API1.02。纯 API 应用 `cargo build --locked --no-default-features --features blog,forum,cms --bin main` 迁移并授予测试账号管理员角色。真实 HTTP 登录。用 `artisan admin:openapi` 导出、openapi-typescript 7.13.0 生成、tsc --strict 编译并用 Node 执行 `tests/admin/relations_client.mts`。创建伪造 author_id、更新作者编号或展示名、主键和未知字段全部 422。重新读取仍为版本 1 及原文，正文只在详情可读，列表与详情都没有作者外键。
- ADM-API1.03。两篇同前缀文章按标题降序，每页一篇，核对两个编号和总数。作者外键和摘要不在可排序枚举中。客户端使用查询序列化器发送非法列，另验零页码和零页大小，服务端均返回 422、失败标志、错误码及消息。既有范围、交并集、关联、嵌套字段错误、404、版本冲突、CSRF、删除与恢复断言继续通过。
- ADM-GN.05。复跑 `tests/admin/resource_preview.py --binary <应用> --driver <驱动>`。旧夹具在 MySQL 先被主键检查拒绝，补齐自增建表语法。定制后预览报告冲突，不回显定制内容，拒绝实际覆盖和符号链接，原文件字节与业务数据保留。另跑 `tests/admin/generator_keys.py <应用> <驱动>`，复合、非自增和字符主键仍被拒绝，普通与复合外键保留只读。参见[生成预览](#generator-preview)。
- 日志 `target/tmp/admin-relations/{typed203,preview203,keys203}-*.log`。客户端由 `tests/admin/typescript.py` 的 verify 函数运行。本次仅测独立接口和命令行，未重复浏览器互改、原生 Windows 和物理移动设备。

## 2026-12-21 公开接口开关与双进程限流 {#public-throttle}

在 `9bfd6cc16` 上复验。按[固定版限流中间件](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/rate-limiting.md)及本仓 `Throttle` 的客户端身份、命名额度和默认缓存契约，复现博客列表无额度头（before202 退出 101）。模块仅挂载中间件，无新依赖或自建计数器。

- ADM-API6.02。macOS ARM 隔离 SQLite、同一文件缓存、两个独立进程，访客轮换访问博客列表和无记录详情。两个进程均访问两个端点，首个响应额度 60、剩余 59，分别放行 31 和 30 次后第 62 次请求返回 429 及正数 Retry-After。每秒补充一次，测试不依赖固定拒绝序号。后台会话、博客网页仍为 200。再用两个进程访问未发布的 CMS 详情，首个 404 仍有全新额度，分别放行 31 和 30 次后独立限流。无版本、v2 和论坛未开放的访客 API 均 404。
- ADM-API6.03。未设置时不注册。重启分别组合 BLOG_PUBLIC_API 和 CMS_PUBLIC_API 的四种布尔值，关闭的 GET 与 POST 均 404，开启的只读路由拒绝 POST 405。管理会话始终可用。三库另验真实作者投稿、审核、定时发布、替换、网页及 JSON 投影、撤回、缓存配置与非法开关。
- 守卫 admin-forum-final 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_public -- --nocapture`，自动构建 blog,forum,cms 并迁移。admin-rel-pages 执行 `python3 -B modules/blog/tests/reviews.py <制品> sqlite|mysql|pgsql`，服务数据库使用 scripts/fixtures 下隔离夹具。模块测试（CMS 14 项）、框架 api_throttling 7 项、独立验收套件格式和严格 Clippy 均退出 0。全仓检查首次触发磁盘保护退出 75，守卫持锁清理产物，合入并行的测试依赖变更至 `85b4612dc` 后全仓格式和严格 Clippy 重跑通过。新测试依赖下复跑 admin_public 退出 0，两组各放行 30 + 30 次，第 61 次返回 429。三语站点构建、两基址各 7113 锚点、60 个模块页面组合通过。证据在 `target/tmp/admin-relations/{public202,review202-*,unit202,strict202-disk,strict202,re202,docs202}.log`。未验跨主机、代理转发身份与分布式缓存，未给论坛新增公开接口。

## 2026-12-21 宿主字段和页面组件 {#host-controls}

基于 `eae95ebc9` 开发，最终产物在 `241ef80db` 上叠加本批验证。复核[固定版验证规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/validation.md)、[Filament 字段](https://filamentphp.com/docs/5.x/forms/custom-fields)、[Ant Design 受控输入](https://ant.design/components/form/) 和 [React 19 自定义元素](https://react.dev/reference/react-dom/components#custom-html-elements)。沿用 Admin 的字段校验、同源组件模块和原生 input 事件，无新依赖。

- ADM-IN.09。应用开发者通过 `openrust_admin::Field::component("admin-headline")` 为博客标题注册宿主输入框。限定可写文本、string 规则和静态元素名，保留原校验、版本与授权。管理员取得表单 Schema 及 `artisan admin:openapi` 的组件标识与 160 字符上限，实际编辑、保存、回读。161 字符提交 422，加载模块失败时保留旧值并显示警告和普通文本框。撤销更新后无可编辑控件，直接提交 403，原文不变。另验注册时拒绝非法名称、只读字段、非字符规则、固定选项和密码。
- ADM-HK.05。编译简体中文指南的页面、区块和配置，三语核对输入控件示例。应用缓存配置后从公共目录加载同源模块，页面先注入当前用户编号再连接，浏览器读回账号 1。撤销独立页面权限后 Schema 返回 403。仅验证页面和普通资源表单，未单独运行自定义子表、第三方组件或真机。
- ADM-FD.01。论坛有效枚举创建 201、未知选项 422。CMS 页头树通过行编辑抽屉修改文字，布尔开关从关闭切到开启，检查 PATCH 真实布尔值、API 回读和重新进入抽屉。非法布尔值 422。树使用抽屉，不接受独立编辑深链。
- macOS ARM，临时 SQLite，构建守卫 `admin-forum-final`，隔离快照中配置 ADMIN_PLAYWRIGHT_MODULE 后分别执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test <name> -- --nocapture`，名称为 admin_components、admin_links、admin_spa。首次缓存配置未固定测试端口导致监听探测失败，已在缓存与 HTTP 进程使用同一回环地址。复用宿主修改守卫，测试后逐个比较应用、配置、博客源文件。各组通过，含跨子域会话与 XSRF、无组件的默认编辑。验收套件格式和三组严格 Clippy、Admin 全功能 67 项和最小构建检查、全仓格式和严格 Clippy 通过。另 3 项手工预览未跑。
- `admin-rel-pages` 执行 `npm --prefix vendor/openrust-admin/resources/js run build`。最终产物仅重发 4 个哈希分块和入口。三语内容检查、站点构建、两基址各 7113 个锚点、60 个模块页面组合均退出 0。见 `target/tmp/admin-relations/{test201,ui201b,live201b,links201b,spa201,nested201,admin201,noexcel201,strict201b,docs201}.log`。本批无迁移或数据库层修改，未宣称生产验收。

## 2026-12-20 工作区导航和加载进度 {#workspace-progress}

基于 `47d5667b2` 和本批改动。macOS ARM、临时 SQLite、真实应用 HTTP 与 Chromium。参考 [NProgress](https://github.com/rstacruz/nprogress) 的顶部提示，以 [useSyncExternalStore](https://react.dev/reference/react/useSyncExternalStore) 订阅后台已有请求集合，使用[原生不定进度条](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/progress)，不新增包。只覆盖内置请求层，独立下载、后台任务和外部组件自己的网络请求不参与统计。

- ADM-UI.01。管理员在 1440 宽依次启用混合、顶部、侧栏布局，每次重载核对两个菜单区域，再切暗色。双账号外观隔离、退出、恢复默认、本机存储不可用回归通过。初次旧夹具仅匹配以 /me 结尾的地址，语言参数导致等待超时。改为限定 API 路径并允许查询串，保留延迟返回断言。
- ADM-UI.02、03。Ctrl+K 搜索博客，上下键切换、回车进入；论坛主题和版块核对面包屑。固定版块后从博客标签关闭右侧，主题关闭、版块保留。刷新后收藏和最近访问分别保留，取消收藏与清空记录通过。作者撤权后写入、列表 403。
- ADM-UI.05。论坛列表同时挂起字段和记录请求，核对进度条的访问名称且没有伪造百分比，放行记录后仍显示，中断字段请求后消失，重试成功。另验 16 篇文章、搜索、排序和滚动 140 像素，经论坛和整页重载返回，逐项还原，关闭后不带旧筛选。1440、390 两档各覆盖 40 个可见菜单，未验所有暗色页面、真机和发布矩阵，ADM-UI.07 保持待验。
- `admin-forum-final` 隔离源码，设置 ADMIN_PLAYWRIGHT_MODULE 后运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- --nocapture`，含新增工作区脚本与原深链、撤权、字典和 Markdown 回归。`admin-rel-pages` 对同一制品跑 `python3 -B tests/admin/layout.py --binary <binary>` 和 `python3 -B tests/admin/navigation.py <binary>`。前端构建、验收工作区格式和 admin_links 严格 Clippy、Admin 全功能包 67 项通过（另有 3 项手工预览未跑）、最小模式检查、全仓格式和严格 Clippy、三语站点构建、双基址各 7110 个锚点和 60 个页面组合均退出 0。见 `target/tmp/admin-relations/{ui200,links200,layout200b,nav200b,nested200,admin200,noexcel200,strict200,docs200}.log`。

## 2026-12-20 编辑预览和字典刷新 {#editor-refresh}

应用基线 `dd741f1b1`，回归使用 `068b1655f` 加本批改动。macOS ARM，隔离源码和构建守卫 `admin-rel-pages`、`admin-forum-final`、`admin-modules-docs`。复用现有 [react-markdown](https://github.com/remarkjs/react-markdown)、[remark-gfm](https://github.com/remarkjs/remark-gfm) 和 ProTable 刷新回调，按 [React Effect 清理约定](https://react.dev/reference/react/useEffect) 丢弃过期响应。

- ADM-FD.07。管理员在 Chromium 博客 1280 和论坛 390 选中文字加粗，预览、切回、保存、详情和 API 重读。表格两格、链接新窗口和 rel、替代文字、未渲染原始 HTML、图片外部请求为零、原文和版本断言通过。撤回查看、创建和更新权限后深链不再打开抽屉，直接读写返回 403。
- ADM-IN.08。修复前已打开的论坛列表刷新只重读记录，等待 Community 超时。修复后管理员通过列表外的 API 写入字典，刷新保留 Link 筛选和新标签，创建表单禁用 Questions，提交停用值 422。阻断一次字段请求后旧表格消失，重试后恢复。仅绑定字典的列表额外重读定义，未提供实时推送。
- `npm --prefix vendor/openrust-admin/resources/js run build` 退出 0。设置 ADMIN_PLAYWRIGHT_MODULE 后执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- --nocapture`。首次撤权遇到 SQLite 写锁退出 101，测试连接等待上限调为 5 秒，保留逐行撤销断言，整组复跑退出 0。纯 API 沿用同一业务源码的 blog、forum 组合。设置 ADMIN_CLIENT_DIR 后执行 `python3 -B tests/admin/role_contract.py <binary> <driver>`，SQLite、临时 MySQL 和 PostgreSQL 均退出 0，生成独立客户端验证绑定、排序、修订、删除和撤权。
- Admin 全功能包测试 67 通过，3 个手工预览未跑。最小构建检查、全仓格式及严格 Clippy、三语内容检查和构建、两种基址各 7110 条锚点、60 个模块页面组合通过。见 `target/tmp/admin-relations/{ui199,links199b,links199c,dictionary199*-sqlite,role199-*,admin199,noexcel199,strict199,docs199}.log`。浏览器仅 SQLite，未验真机和生产发布。

## 2026-12-20 多态子表、嵌套编辑和独立客户端 {#typed-morph}

基于 `328e5b66c` 加本批改动，macOS ARM。复核[固定版多态关系](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/model-relationships.md#declaring-polymorphic-relationships)和 [Filament Repeater 排序](https://filamentphp.com/docs/5.x/forms/repeater)。保留 HasMany 的固定类型和父键、版本锁、位置列与精确文本比较，未引入通用关系存储或模块互相依赖。使用构建守卫 `admin-forum-final` 和 `admin-rel-pages`，隔离 SQLite 与 `scripts/fixtures/{mysql,postgres}_acceptance.py` 临时 MySQL 8.4.13、PostgreSQL 18.7。

- ADM-RL.12。执行 `cargo test --locked -p openrust-admin --all-features --test access polymorphic_children`，修复前别名 PARENT_TYPE 被错误接受，退出 101。按 ASCII 忽略大小写核对保留列后退出 0。NOCASE 类型值仍精确区分 article 与 Article。另在隔离博客和论坛复用文章 references 定义，将表换为 common_sources，父键 parent_id，类型列 parent_type 分别固定为 article 和 topic，唯一键包含类型、父键和 position。以 `cargo build --locked -p openrust --features admin,blog,cms,forum` 构建，三库各启两个进程。文章和主题同为 1，各有两条子项，伪造类型、父键、跨类编号或联动失败返回 422，未改版本或另一资源。重排保留编号，旧版本 409，软删恢复及永久删除均不影响另一类型。共表只用于隔离验收。
- ADM-RL.13。恢复原始模块，分别以 `--features admin,blog,forum` 和 `--features blog,forum` 重编，启动独立 Web 和 API。三库各两进程调用 `tests/admin/databases.py` 的 `check_children`、`check_child_limits` 和 `check_draft_history`。核对子项替换、清空和省略的差异、版本冲突、超限拒绝、唯一位置、外部编号回滚及并发恢复。Chromium 执行 `python3 -B tests/admin/relations.py <Web> --api-binary <API>`，四种宽度验证逐行校验和聚焦、拖动、键盘排序、重新编辑、详情翻页、草稿恢复与联动。范围为父表内一层声明式多行编辑，未开放任意递归的子表输入。
- ADM-API4.01、ADM-API4.05。三库由真实 `./artisan admin:openapi` 导出，经 `tests/admin/typescript.py` 的 verify 生成类型并严格编译运行 `relations_client.mts`。独立客户端还原草稿当前版本 422、恢复首版 200、同版本重复提交 409。摘要恢复，已解绑分类和标签保持解绑，子项编号和改名保留。浏览器创建博客和论坛记录，独立客户端调整文章分类、标签、参考资料及主题类型，浏览器读回。各库再用其他作者读写 404，重启后复核持久化，分别撤回 restore 和 update 后返回 403，无新增修订。
- 守卫 `--package openrust-admin --all-features` 通过 67 项，3 个手工预览未运行。最小模式检查、全仓 `--final-checks`、三语内容和站点构建、双基址各 7110 条锚点与三语两种宽度共 60 个模块页面组合均退出 0。日志 `target/tmp/admin-relations/{conflict198,fixed198,live198,morph198-*,buildapi198,buildweb198,nested198-*,typed198-*,restart198-*,typedUI198,admin198,noexcel198,strict198,docs198}.log`。三库均验 HTTP，浏览器组合仅 SQLite。未验真机、生产库、跨主机或最终发布候选。

## 2026-12-20 跨模块资源变更与缺依赖保护 {#resource-changed}

ADM-MODULE.06。基于 `8ff3b4f63` 加本批源码。复用[固定上游事件](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/events.md)对应的框架 Event 和事务提交回调。实现见 `vendor/openrust-admin/src/resources/write.rs`，消费者见 `tests/access/hooks.rs`（同包）。按记录顺序先执行资源本地回调，再派发带资源路径和 Change 的事件，不传请求与表单字段。

- 隔离工作流 `admin-forum-final` 的 `cargo test --locked -p openrust-admin --all-features --test access authorized_writes` 退出 0。单次和批量写入顺序正确，拒绝和回滚无通知。更新监听器返回错误时报告异常，写入仍成功。进程内监听不保证进程中断恢复，此批未验可靠任务。后续 ADM-HK.07 见[同库任务与失败重试](#transaction-jobs)。
- 隔离宿主在 Forum Provider 的 boot 注册同步 Listener，按 blog-articles 路径记录编号和用户。以 `cargo build --locked -p openrust --features admin,blog,cms,forum` 构建，SQLite 上运行 `./artisan migrate --force` 和 `./artisan admin:user 1` 退出 0。管理员 HTTP 新建、修改博客共收两条记录，论坛发帖不计入，非法输入 422、旧版本 409、撤销创建权限 403 均无额外通知。移除夹具，改为 `--features admin,blog` 重编重启，同一库仍可编辑文章，论坛 404，监听日志未增长。
- 只在临时宿主清单加入 default → forum → blog。执行 `./artisan module:disable Blog --dry-run` 和 `--offline` 都退出 1 并指出依赖链，`./artisan module:enable Absent --dry-run` 退出 1 并提示模块声明错误，均未修改清单。正式模块间不加依赖。
- 守卫 `--package openrust-admin --all-features` 通过 66 项，3 个手工预览未跑，关闭默认功能检查及 `--final-checks` 退出 0。三语站点、双基址各 7110 个章节链接、三语两种屏宽共 60 个模块页面组合通过。日志 `target/tmp/admin-relations/{conflict197,live197,admin197,noexcel197,strict197,docs197}.log`。未以该夹具复验其他数据库或设备。

## 2026-12-20 模块资源冲突 {#module-keys}

ADM-MODULE.03。基于 `24cec92cb` 加本批源码，守卫工作流 `admin-forum-final`，隔离应用及 SQLite。参照[固定路由注册](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/router.rs)、[模块命名](https://laravelmodules.com/docs/12/basic-usage/creating-a-module)及[资源授权](https://filamentphp.com/docs/5.x/resources/overview)，复用资源登记表。生成器为模块资源分配独立前缀。升级已有定制资源时若冲突，需分别修正声明及用户授权，不自动迁移权限。

- `cargo test --locked -p openrust-admin --all-features --test access modules_cannot_claim` 修复前退出 101，四个保留路径和共用权限前缀均被接收。修复后退出 0，内置路径、已占用页面和资源、不同路径同权限均拒绝，独立资源可注册。
- 隔离 Blog 和 Forum 各加同名 Report 模型，分别指向 blog_reports 和 forum_reports。执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`./artisan migrate --force` 和 `./artisan make:admin-resource Report --module=Blog --generate`，Forum 同法。先加 `--dry-run --json` 核对预览，生成后再次预览为 identical，追加定制后为 conflict 且内容保留。重新编译、`./artisan admin:user 1`、`./artisan route:list` 均退出 0。真实 HTTP 管理员读取两份 schema 成功，未指定数据范围的列表各返回 403。移除 forum.report.view_any 后论坛 schema 返回 403，博客仍能读取。
- 守卫 `--package openrust-admin --all-features` 通过 66 项，3 个手工预览未跑，关闭默认功能检查及 `--final-checks` 均退出 0。三语内容、范围、站点根路径和 /docs/ 构建、链接及 Chromium 两种宽度 60 个页面组合通过。日志在 `target/tmp/admin-relations/{conflict194b,admin195,noexcel195,strict195,live196,docs196}.log`。本项未验其他数据库、物理设备或跨进程事件。

## 2026-12-20 启动资产和翻译覆盖 {#entry-boot}

- 基线 `8fa0d9688`，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`。运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- --nocapture`，1/1，退出 0。真实 SQLite、HTTP、Chromium，先以访客核对登录界面，再验登录后的文章和主题管理与撤权。可复跑的入口断言在 `tests/admin/links.mjs` 的 `verifyEntry`。
- ADM-BOOT.07。独立核对前端两组直接依赖的固定版本、锁文件和实际安装树，`npm ls --depth=0` 和逐项比对通过。实测 `admin.js` 与 `app.css` 携带对应内容散列前 16 位 `e161c64bd91b2cf1` 和 `e4fb6455ccfe5aec`。内嵌正文与构建文件一致，版本命中有 immutable，ETag 重取 304，过期版本 200 且 no-cache。已发布的同名文件优先，URL 仍标记内置版本，本机改写 CSS 后实际返回自定义内容，没有 immutable。外部 CDN 缓存策略未验。
- ADM-BOOT.08。18 种登录按钮原文和 HTML 语言标记逐一通过，阿拉伯语 RTL，其余 LTR。工作流 `admin-rel-pages` 使用 `d8b923bb1` 的四模块制品运行 `python3 -B tests/admin/publish.py <制品>`。另将 APP_PUBLIC_PATH 设为 `dist/site`，通过 `vendor:publish --tag=admin-lang`、`admin-views`、`admin-assets` 发布，在宿主的分类译文写入各语言独立标记，Blade 用 `__('admin::categories.label')` 消费。重复发布后 HTTP 逐语言读取 18 个宿主值，定制 CSS 保留。两次均退出 0。复核三语 Admin 现有发布说明，浏览器文案随前端交付，服务端翻译覆盖仅验分类，未将其他页面全量译文或 R7 计入。
- 日志在 `target/tmp/admin-relations/` 下的 `links193`、`lock193`、`locale192-sqlite`、`pub193`、`publish192-sqlite`。

## 2026-12-20 资源详情、排序与跨页选择 {#record-grid}

基线 `3dbe94cb1` 加本批。按 [WAI 表格模式](https://www.w3.org/WAI/ARIA/apg/patterns/table/) 和[对话框焦点规则](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)复用现有按钮与抽屉。390 像素宽的文章和主题列表原先要横向滚动到约 663、702 像素才能看到查看按钮。改用窄屏前置操作后，两者的按钮左边界均约 116 像素，点击区域约 47 × 44。跨断点后原焦点按钮卸载，已按表格实例及记录编号找回。

- 守卫隔离源码 `target/tmp/admin-relations/host143`，工作流 `admin-rel-pages` 运行 `npm --prefix vendor/openrust-admin/resources/js run build`，`admin-forum-final` 运行 `cargo build --locked -p openrust --features admin,blog,cms,forum` 和 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- --nocapture`，均退出 0。后者另编译 Admin、Blog、Forum 组合，临时 SQLite，真实 Artisan 迁移和授予角色，Chromium 登录及两种资源通过 1/1。
- ADM-UI.06，管理员在 1280 宽使用 Enter、空格和双击打开同一记录，390 宽点击触摸按钮。Esc 清除记录参数，保留搜索和分页，跨断点仍聚焦该记录。撤权后伪造链接与双击不读详情，直接请求 403。四模块制品另验行内编辑与回收站双击均不弹详情。
- ADM-GR.03，ADM-GR.05，博客文章、论坛主题分别按 3、1、2 创建，按标题每页一条。三库、双进程实测正反序三页及他人作者范围为空，非法排序 422。Chromium 勾选第一、二页共两条，另一请求更新第一条，返回第一页仍带最初两个版本，批量删除 409，两个记录均可回读。改排序清空勾选。另以两进程验证冲突后提交正确版本，仅两条进入回收站。SQLite 与临时 MySQL、PostgreSQL 夹具分别退出 0。
- `node docs/tests/check_content.mjs`、`npm --prefix docs run build` 及站点浏览器检查退出 0。根路径和 `/docs/` 各 7110 个导航锚点，三语五章两种宽度共 60 页。日志在 `target/tmp/admin-relations/` 下的 `ui192`、`compile192`、`links192`、`extra192-sqlite`、`sqlgridb192-*`、`docs192`。未验证实体触屏、读屏软件及其他浏览器。无 Rust 源码变更。

## 2026-12-20 博客后台导入与重复投递 {#sheet-worker}

- S15、07.03、API.04。在 `fc4b1af1d` 隔离源码实现，复验合入的独立测试支持至 `913a84004`。保留同步接口和文件上限。借鉴[导入操作](https://filamentphp.com/docs/5.x/actions/import)的队列和进度设计，复用本仓 `Bus`、队列、私有上传盘、授权和资源事务。回执表随 Excel 迁移。源文件仅写私有盘，队列仅传账号、回执与尝试编号，执行时重读账号、角色、字段权限和文件摘要。每次重试使用原回执和新尝试号。整批一次提交，只有整批成功或失败计数，无逐行进度。
- 首版重复入队同一 UUID，草稿只写一次，但第二次确认已结算的批次会返回存储错误。给载荷批次增加显式 `track_members()`，复用类型化批次已有的成员表和 Worker 终态检查，其他批次默认行为不变。个人取消先以尝试号和状态做条件更新。全局在领取前取消时，批次结束回调对齐个人状态。业务提交点仍由回执和文章版本同一事务内的条件更新保护。
- `admin-forum-final` 经构建守卫运行 `cargo build --locked -p openrust --features admin,blog,cms,forum`。中途触及 32 GB 停线，守卫清理后重建。隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别走真实 Artisan 迁移、重跑、回滚及重建。同步队列提交返回 503，无任务和回执。数据库队列运行双 HTTP 进程和独立 `artisan queue:work database --stop-when-empty --tries=1`。无效输入 422，跨账号列表为空、取消 404。个人和全局取消无失败任务。撤销创建权限后执行失败，重试 403。恢复授权重试 202，旧尝试取消 409。替换私有源文件不写草稿，到期重试 409，`admin:transfers:prune` 清除文件。第二行唯一冲突验证整批回滚。解除冲突后复制同一队列载荷，两次消费只新增两篇草稿和两个版本，批次结清、队列为空。
- 固化 SQLite 回归在 `tests/acceptance/tests/admin_reviews/imports.rs`。从根目录设置隔离的 `ADMIN_CLIENT_DIR` 后运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_reviews -- --nocapture`。真实 `admin:openapi` 生成客户端实测四个导入接口。首次缺少测试子模块路径，补路径后改正空数组取首项的测试错误，复跑通过。独立工作区格式和严格 Clippy 通过。三库临时夹具串联执行 `cargo test --locked -p openrust --test job_batches -- --test-threads=1`，3 通过，1 个子进程入口由集成测试调用。Admin 的 access 和 session 共 63 通过、3 个手工预览未跑，另验 Sanctum 令牌隔离。
- `admin-rel-pages` 验证前端类型和构建，Chromium 1440 预检后后台执行、撤权失败、恢复权限、刷新与重试，390 取消后消费无写入。`admin-modules-docs` 三语检查、构建、根路径和子路径各 7110 条导航链接、60 个模块页面检查通过。保留前端指令及文档分块提示。未做移动真机、跨主机文件共享、后台导出和结果下载撤权。日志在 `target/tmp/admin-relations/` 下的 `ui187b`、`recompile188`、`import188-*`、`importui188-sqlite`、`sync188-*`、`reviews188c`、`resynced188`、`jobbatches188`、`docs188b`。

### 进程中断复验 {#sheet-reserve}

- 复验基线 `9bc3fe6dd`。隔离 PostgreSQL 容器，临时函数 `pg_sleep(9)` 分别挂在 `blog_articles` 的插入前和 `job_batch_jobs` 的更新前。以 `DB_QUEUE_RETRY_AFTER=4`、禁用内置队列和调度运行器启动双副本，登录账号 2 分别提交一行。启动独立 `artisan queue:work database --once --tries=1 --memory=256`，在 `pg_stat_activity` 确认对应请求处于 PgSleep、队列已领取且草稿计数符合事务阶段后，对该测试 Worker 发 SIGKILL，移除临时触发器。租约到期后启动新的 `queue:work database --stop-when-empty --tries=1`。
- 初次复现提交后中断，回执已完成但批次错误计为失败。任务现允许最多三次领取，校验错误仍由处理器立即结束。两次独立强杀后均以原回执、原尝试号 1 和原批次完成，各新增一篇。批次待处理与失败均为 0，失败队列为空。SQLite Rust 回归在两次领取过期的状态下再投递同一成员，成功结算一次。未模拟连续三次进程退出、Redis 队列、异机切换或源文件写入阶段中断。
- 最终以相同组合重编，三库分别复跑上述上传、取消、退回、人工再试、重复投递、同步队列拒绝与回滚，SQLite 复验浏览器，独立测试工作区运行 `admin_reviews`、格式及严格 Clippy，Admin 无默认功能检查、`--final-checks` 和三语文档复验。最终命令退出 0。日志为 `compile190`、`resynced190`、`import190-*`、`crash190-pgsql`、`sync190-*`、`importui190-sqlite`、`noexcel190`、`strict190` 和 `docs190`。

## 2026-12-20 预检失败清单和撤权 {#sheet-report}

- S15 同步部分。基于 `352c5c74e`，严格检查前合入独立回归至 `a30e88dd8`。参考 [Filament 5 导入操作](https://filamentphp.com/docs/5.x/actions/import)和[导出操作](https://filamentphp.com/docs/5.x/actions/export)。复用已有上传限制、字段授权、表单校验与 CSV、XLSX 编码。提交原文件到资源的 `POST /import/failures`，服务端重新检查，不接受客户端拼出的错误数据。仅导出记录号和字段，空清单只含表头。异步任务文件持久化、取消、重试与过期另验。
- 范围为工作流 `admin-forum-final` 的隔离应用 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked -p openrust-admin --test access --test session`。首次测试在已撤权分支重复插入正向断言，实际 403。移除误插的重复段，保留撤权和字段受限 403，另验 CSV 引号内换行、字段顺序、原值不回显、XLSX、格式错误 422 和不写入。63 项通过，3 项手工预览未跑。无默认功能包检查及全仓格式和严格 Clippy 通过。
- `admin-rel-pages` 下运行 `npm --prefix vendor/openrust-admin/resources/js run build`、真实 `artisan admin:openapi`、openapi-typescript、严格 tsc 及 `tests/admin/relations_client.mts`。隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的独立客户端均完成预检、错误清单、导入草稿、筛选导出与清理。SQLite Chromium 1440 下载 XLSX，390 下载 CSV，核对字节内容及无新增文章。390 宽另验预检后撤销角色导入权限，下载 403，无文件。
- `admin-modules-docs` 三语内容、构建、根路径与子路径各 7110 个导航链接和模块页面 60 次检查通过。最终命令均退出 0。保留前端构建指令提示和文档分块体积提示。未验移动真机。日志在 `target/tmp/admin-relations/` 下 `ui185`、`excel185b`、`report185-*`、`revoked185-sqlite`、`noexcel185`、`strict185`、`docs185`。

## 2026-12-20 失败任务、批次管理与取消回执 {#typed-jobs}

- R2 API.04、API.05、04.03。基于 `1491a8665`，隔离验收合入独立测试至 `b0e97b959`。对照 [Horizon 5.x 批次控制器](https://github.com/laravel/horizon/blob/5.x/src/Http/Controllers/BatchesController.php)、[openapi-fetch](https://openapi-ts.dev/openapi-fetch/api) 与本仓 `SkipIfBatchCancelled`。复用会话、CSRF、操作权限及现有六个端点，未改框架队列。失败项为字符串编号，失败次数与剩余可重试数分开。全局管理不进入个人令牌导出。
- 修复前，取消尚未领取的博客批次后，Worker 误报无效载荷，产生可重试失败项。现在仍核验批次归属，发现已取消即跳过业务并正常确认，只向原提交人写取消回执。取消不能中断已开始的事务。第一次 MySQL 取消请求返回 409，查到站点随进程启动的 Worker 已完成操作。用 `APP_DISABLED_RUNNERS=queue,schedule` 固定独立 Worker 领取时点，同时保留完成后取消 409 检查。
- 守卫 `admin-forum-final`，`cargo build --locked -p openrust --features admin,blog,cms,forum`。隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7，后两者用 `scripts/fixtures/{mysql,postgres}_acceptance.py`。两个 HTTP 实例，作者送审两篇文章，审核人提交批量退回。撤权后独立 `queue:work database --stop-when-empty --tries=1` 使任务失败且两篇仍待审。撤回重试权限后直接调用 403。恢复后 `admin:openapi` 导出，openapi-typescript 7.13.0 生成，tsc 严格检查，Node 24 执行。重复编号 422、不存在项 missing、批次游标排除原记录、取消 204、重复取消和完成后取消 409。审核重试出队后作者只收到两条通知，已取消批次失败和可重试均为零，失败表为空。三库均退出 0。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_reviews -- --nocapture` 含 CLI 和 `ADMIN_CLIENT_DIR` 两次隔离场景。测试入口见 [测试说明](../../../tests/README.md#博客批量审核与人工重试)。独立测试工作区格式和严格 Clippy、Admin access 和 session、Sanctum 资源令牌隔离、全仓 `--final-checks` 均通过。三语内容检查、构建、根和子路径各 7107 个导航链接、60 次模块页面检查通过。日志在 `target/tmp/admin-relations/` 下 `compile182`、`jobfix182-*`、`reviews182`、`strict182` 和 `docs182`。保留构建分块提示，未验外部队列和跨主机。S15 异步文件交换另验。

## 2026-12-20 博客后台审核与人工重试 {#review-retry}

- API.04、API.05、BLOG-01，基线 `6fb1d0870`。续[框架批次对照](#action-batches)，参考 [Laravel 的失败批次重试](https://laravel.com/docs/12.x/queues#retrying-failed-batch-jobs)。复用 `Bus::batch`、原失败队列、批次记录和数据库通知，不改核心队列，不新增表或依赖。仅向博客审核登记原有退回、发布、撤稿批量动作。数据库消息在审核事务内写给作者，提交人回执由批次结果回调单独处理。
- 加入博客入口后，在未改动的 Admin 上，作者送审两篇、审核人入队、执行前撤销退回权限，恢复后 `queue:retry-batch` 退出 0，Worker 仍失败，文章均保持待审。原因是原批次首次失败即取消，且最终回调不因重试成功再次执行。改为允许批次保留失败项，一个任务内仍整批事务回滚。区分用户取消和执行失败。只允许核心重投的相同失败任务重新校验身份、权限、状态和版本。按尚未恢复的失败编号判定结果。使用首次失败与成功回调，按原接收者、通知类型和批次编号更新同一回执。保留原始创建时间，成功修正重新标为未读。
- 守卫 `admin-forum-final` 在隔离源码 `cargo build --locked -p openrust --features admin,blog,cms,forum`。用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_reviews -- --nocapture` 在独立 Admin + Blog 应用复跑。空库迁移、两个真实登录会话、非提交人 404、撤权查询 403、独立 `queue:work database --stop-when-empty --tries=1 --memory=256`、人工重试及第二次重试退出 1 都符合预期。两篇文章退回、两条作者消息、原失败回执读后更新为完成且未读，未新增任务。
- `admin-rel-pages` 使用两个 HTTP 进程、独立 Worker，SQLite 临时库、`scripts/fixtures/{mysql,postgres}_acceptance.py` 隔离 MySQL 8.4.13、PostgreSQL 18.7。三库均验上述流程和同版本双发布只生效一次、批量撤稿、第二条被提前退回时整批失败，最终作者 7 条消息、审核人 5 条回执。SQLite 另验管理员取消后两篇不变，连续撤权失败后恢复成功，三种动作 OpenAPI 202/200，Chromium 1440 勾选两篇后台退回、从等待到完成与收件箱。由 `admin:openapi` 生成独立 TypeScript 客户端，严格编译后实跑发布、回执及撤稿。
- `admin-forms-final` 执行 `modules/blog/tests/reviews.py <制品> sqlite --browser --typescript`，同步审核、越权、通知故障回滚、预约、访客、浏览器及客户端通过。独立验收清单格式与严格 Clippy、Admin access/session 62 通过 3 手工忽略、`cargo test --locked -p module-blog` 退出 0（未发现包内 Rust 用例，实际覆盖见独立验收）、全仓 `--final-checks` 通过。`admin-modules-docs` 内容、构建、两基址各 7092 个链接和 60 次模块页面检查通过。前端分块提示仍在。最终验证命令退出 0。
- 日志 `target/tmp/admin-relations/` 下 `red170-sqlite`、`compile171`、`matrix171-*`、`extra171-sqlite`、`reviewsUi171-sqlite`、`typedFinal171-sqlite`、`reviews172`、`blog172`、`test172`、`strict172`、`docs172`。本批未复验 Redis 等外部队列、跨主机故障、强杀后回执补偿或第三方副作用。任务提交或重投成功不担保通知送达，回执异常需对账。

## 2026-12-20 资源详情与编辑链接 {#resource-links}

- API.03，基线 `433325d55`。本文的后台资源链接属于扩展契约。按 [URLSearchParams.getAll](https://developer.mozilla.org/en-US/docs/Web/API/URLSearchParams/getAll) 读取全部同名参数，复用 `validTarget` 和已有页面授权。一个链接只能打开一个明确的目标。保留列表筛选，验证失败不发起详情请求。
- `admin-modules-ui` 隔离源码在 `vendor/openrust-admin/resources/js` 执行 `npm ci --offline --no-audit` 与 `npm run build`，类型和发布资源构建通过。基线在两个资源上将 `record=2e0`、`record=02` 打开为 2。新增测试在旧资源上捕获到博客详情请求并退出 101。改后两个资源均拒绝科学计数法、前导零、重复编号、详情与编辑同时出现、重复编辑及超出安全整数的编号。
- `admin-forum-final` 对隔离清单 `tests/acceptance/Cargo.toml` 执行格式检查、`cargo clippy --locked --features admin-spa --all-targets -- -D warnings` 和 `cargo test --locked --features admin-spa --test admin_links -- --nocapture`。SQLite 空库实跑 `migrate --force`、`admin:user 1`、登录和真实 HTTP。Chromium 桌面 1280 的博客文章、窄屏 390 的论坛主题均能查看详情、关闭保留搜索词、编辑打开原文。撤销查看、新建、编辑后清除对应目标、按钮不可见，直接 GET 和 PATCH 均 403。
- 同工作流 `cargo build --locked -p openrust --features admin,blog,cms,forum`，`cargo test --locked -p openrust-admin --test access --test session`（62 通过，3 个手工预览忽略），`--final-checks`。组合程序在 `admin-rel-pages` 重验两组异常目标，`admin-forms-final` 运行 `tests/admin/relations.py <组合制品> --cms --api-binary <纯 API 制品>`，复用上批不带 UI 的 API。主子表、联动、拖动排序、独立客户端编辑和页面读回通过。
- `admin-modules-docs` 三语内容、VitePress 构建和浏览器验证通过，两种基址各 7089 个章节链接，390 和 1440 宽度共 60 次模块页检查。最终命令退出 0。日志位于 `target/tmp/admin-relations/` 的 `linkUI168`、`adminLinksred168`、`links169`、`compile169`、`strict169`、`forms169`、`routeAfter169-sqlite` 和 `docs169`。前端依赖弃用与分块体积提示仍存在。未覆盖真机、浏览器全矩阵、全部内置页面和现场验收。

## 2026-12-20 编辑动作复用资源写入 {#action-patch}

`Resource::action_patch` 仅在单条同步编辑动作生成更新输入，默认不提供。权限和参数校验后、事务前读取不可变来源。事务内运行更新前锁、范围和版本检查、动作前回调、复用更新保存、动作处理器及写入回调。树资源拒绝提供补丁。媒体快照由 `RelationSelect::media_ids` 读取本资源关联编号。三库双进程、撤权、处理器失败回滚、原博客恢复行为及后台 62 项回归见 [CMS 恢复](cms.md#restore)。

## 2026-12-20 关联编辑的加锁顺序 {#update-lock}

在 `cf446b0ad` 上增加默认空实现的 `Resource::before_update_lock`。单条更新在资源连接事务和 SQLite 写入预留后、目标行锁与版本检查前调用。仅接收当前身份和已验证输入，不能假定已获得目标记录。CMS 作为外部消费者只在提交 `related_id` 时在同一账号范围内协调加锁，不对没有采用该钩子的资源增加查询。三库两进程并发互指、越权、删除竞态和 62 项后台回归见 [CMS 关联](cms.md#links)。

## 2026-12-20 子表新增行的焦点保护 {#child-focus}

在 `b54866353` 及[模型规则](cms.md#rules)上验收。连续填行时 `requestAnimationFrame` 在用户移入值输入框后仍会强制聚焦首格。Chromium 在挂载瞬间移入第二格，修前从 `attributes_1_field_value` 回到 `attributes_1_handle`，修后留在第二格。普通新增、键盘焦点仍落首格。见 `target/tmp/admin-relations/focus150-sqlite.log` 与 `focus152-sqlite.log`。

`npm --prefix vendor/openrust-admin/resources/js run build` 类型检查和打包通过，保留依赖指令警告。重新编译带界面应用，`tests/admin/relations.py <带界面应用> --cms --api-binary <纯 API 应用>` 验证博客、论坛、CMS 共用的选择、主子表、排序、联动及独立客户端。保留原有首格断言并补充挂载时切换输入框的回归。见 `front152.log`、`forms152.log`，退出 0。未替代真实移动设备和用户现场验收。

## 2026-12-20 内容模型的并发与写入语言 {#cms-models}

在 `6b79c093c` 隔离源码上通过构建守卫验[CMS 模型与字段](cms.md#models)。首轮将所有主表唯一键冲突改成 409，导致 Excel 跨账号重复行用例未能收到预期 500。已改为 `Resource::insert_error` 只映射主表插入，默认保留原错误，只有 CMS 模型选择将唯一键冲突转为 409。更新、子表和其他资源不改变原有行为。未放宽授权或版本检查。三库双进程同名创建只留一条，旧版本变更无部分写入。浏览器显式指定语言时原先只有后台读取保留选择，英文表单收到中文错误。对默认配置分别用查询和 Accept-Language 复现三语 API 后，内置客户端对显式语言的写请求传 Accept-Language，保留请求 URL 和 CSRF，不改宿主路径。服务端仍按既有语言选择优先级工作，未验覆盖自定义语言头或不同 Cookie 偏好的行为。

- `npm run build`（Admin 的 `resources/js`）、组合构建和 `python3 -B tests/admin/relations.py <应用> --cms` 最终退出 0。复验菜单、跨语言 Schema、树形排序、主子表、远程关联、错误重试、回收站、版本恢复、暗色和四种宽度。CMS 另验三语错误、字段新增换位及双进程读回。前端仍有大分块及依赖指令提示。日志见 `target/tmp/admin-relations/{asset144,app145,ui145-sqlite,forms145}.log`。
- 最终版以 `--features admin,blog,cms,forum` 和 `--features blog,cms,forum` 构建两个应用。设置 `ADMIN_CLIENT_DIR` 为项目内安装 openapi-typescript、TypeScript、openapi-fetch 的隔离客户端目录，执行 `python3 -B tests/admin/relations.py <界面制品> --cms --api-binary <纯 API 制品>`。SQLite 同库跨进程复验博客、论坛、CMS，浏览器与独立客户端双向写入读回、三语、暗色、窄屏和恢复流程通过，见 `forms147.log`，退出 0。CMS 独立场景另验三库。
- `cargo test --locked -p openrust-admin --tests` 首轮触及 32 GB 停线，待其他验收释放锁后由守卫清理，重跑发现上述 Excel 响应回归。修复后原断言不变，access 27 项、session 35 项通过，另有 3 个手工预览入口被原样忽略。见 `admin145.log`、`admin146.log`、`admin147.log`，最终退出 0。

## 2026-12-20 模块化文档和内置资源语言 {#module-guides}

- [模块化开发](../../../docs/zh-Hans/packages/modules.md)接收旧模块根说明中的有效操作。三语导航的五个扩展章节顺序一致，Admin 维护通用 API 和管理能力，CMS、Blog 和 Forum 各自维护业务。博客审核、发布、访客网页与可选只读接口已分开说明，论坛只说明已有版块、主题和会话回复接口。[CMS 装配与栏目](cms.md#sections)记录独立和组合使用。旧模块根说明的历史内容可从 `b10efcfa0` 查询。保留独立包说明与生成器文件。
- 三语隔离站点在 `scripts/build_guard.py` 下执行 `node docs/tests/check_content.mjs`、`npm --prefix docs run build` 和 `docs/tests/` 下的 `check_browser.mjs`、`check_scope.mjs`。每种语言 122 个导航章节、124 个 Markdown 文件。站点在根与 `/docs/` 部署各检查 7,056 个章节锚点链接。补测五章在三个语言、两个路径、390 与 1440 像素宽度下共 60 次，核对五个导航链接、扩展标识、标题和页面宽度。首次全通过，切换树示例为实际 CMS 栏目后，繁中桌面跳转 `#artisan-translations` 一次超时。同一制品与原超时设置重跑全部浏览器和范围检查，退出 0。Vite 提示有大于 500 kB 的分块。最终补充了管理端语言说明，重复内容检查、构建和上述浏览器检查。日志见本机 `target/tmp/admin-relations/docs138.log`、`docs139.log`、`docs139-retry.log`、`docs141.log`。
- 主机基于 `9341da65b` 加 `d07f93c85` 所列模块改动，叠加本次管理界面代码；Horizon 并行工作独立交付。真实 `./artisan make:module Catalog`、`cargo tree --features catalog`、`module:enable Catalog --dry-run`、`module:install Catalog`、`module:list`、生成模型和控制器并在 `src/lib.rs` 声明子模块。增加测试表、字段及填充函数后 `migrate`、`model:show Product --module=Catalog --json` 返回 products，`module:migrate`、`module:seed`、`make:admin-resource Product --module=Catalog --generate` 通过。重编、预览及离线停用后重新检查清单，商品与填充标记表仍可读。该测试仅在隔离宿主演练第三方模块创建，未增加正式模块。见 `catalog139.log`，退出 0。
- Chromium 中 `/admin/cms-sections?locale=en` 原页面导航为英文，菜单和字段却显示中文。直接调用三语 API 均正确。内置客户端现在把框架提供的显式语言键值传给后台 GET 请求，保留已有参数，不转发无关页面参数或改变宿主请求。通过 `npm --prefix vendor/openrust-admin/resources/js run build` 做 TypeScript 检查及打包，重编 `cargo build --locked -p openrust --features admin,blog,cms,forum` 后实际登录，在默认参数、`APP_LOCALE_QUERY_PARAMETER=ui_lang` 和自动模式验证 CMS 三语标题、栏目名、菜单请求与权限标签。自定义参数用例确认无关查询串不会传给 API。仅页面的显式选择影响该逻辑，没有改写用户填写的内容。打包仍提示分块大小和第三方 use client 指令。
- `python3 -B tests/admin/relations.py <应用> --cms` 通过显式繁中论坛、英文博客菜单和 Schema、目录排序与取消、主子表联动和排序、远程选项、筛选、附件、详情 503 重试、回收站、版本恢复、深链、暗色及四种宽度。以上退出 0，见 `ui140.log`、`app140.log`、`locale140-sqlite.log`、`locale141-sqlite.log`、`forms140.log`。未做移动真机、外部站点、全语言人工验收。

## 2026-12-20 收件箱、个人活动与全局审计 {#typed-inbox}

- API.03、API.05，`98bbd91d1`。`admin:openapi` 会话契约描述收件箱、全部已读、逐条已读和未读。Activitylog 打开时增加个人活动与按账号查询审计。收件箱筛选是 UTC 日期，活动筛选用秒，返回毫秒。单条操作的路径参数统一声明，个人活动没有全局的账号条件或批量明细。
- 首轮实际导出发现参数数组越界，已将通知编号声明于公用路径。独立客户端省略全部已读的请求体时返回 422，现声明要求空 JSON 对象并使用生成类型复验。
- 构建守卫下，`cargo build --locked --features blog,forum` 和 `--features admin,blog,forum` 成功。`tests/admin/role_contract.py` 在 SQLite、MySQL 8.4 和 PostgreSQL 18 各启动两个进程，通过 `admin:openapi` 生成严格 TypeScript 客户端，验证收件人隔离、读写和撤回、全部已读不改他人记录、个人明细与全局审计对照、游标和错误区间。`tests/admin/relations.py` 双端四档宽度、`--package openrust-admin --all-features`（64 通过、3 忽略）、`--final-checks` 和三语站点构建、两前缀浏览器巡检退出 0。日志 `target/tmp/admin-relations/{pure134c,base134c,roles134c-*,dual134c,admin134c,b134c-strict,docs134}.log`。本轮无真实外部消息渠道与用户现场验证。

## 2026-12-20 业务模块验收边界与令牌隔离 {#blog-token}

- 以 `95d452003` 的宿主和资源为基线。通用场景以 Blog 和 Forum 为准。`tests/admin/relations.py`、`relations_client.mts` 已覆盖浏览器增、另一个进程读改、内置页读回、版本冲突和子项 ID。补查软删除立即 404、回收站主键、恢复后引用编号不变。原 [Shop 双端](#shop-clients) 和[令牌](#shop-token)记录保留作历史。
- 将独立服务和移动浏览器回归迁至 `tests/admin/blog_tokens.py`。在生成的临时宿主装配 `install:api`，只为已解包的文章资源设置 `BEARER`。另一个进程核对两位作者列表、拒写、角色撤销和令牌撤销。未向正式业务模块默认开放令牌。Shop 只保留第三方生成、编译与发现、定制冲突、自定义投影和动作、非标准列与多态类型、媒体约束、跨模块引用、扩展挂载和清理验证，不再重复浏览器与通用 CRUD 往返。
- 构建守卫执行 `tests/admin/modules.py <界面> --compile --typescript`、`tests/admin/relations.py <界面> --api-binary <纯 API>`（四档宽度）、`--final-checks`，均退出 0。日志 `target/tmp/admin-relations/{modules135,dual135,b135-strict}.log`。本批为 SQLite 与回环 HTTP，触屏使用 Chromium 模拟，未核对实体设备、外网 HTTPS 或实际用户现场。

## 2026-12-20 资源 CSV、导入模板与预检 {#resource-csv}

- API.04、07.03、S15，`2906fc758`。复用资源 `import` 和 `export`、字段与行授权、筛选排序、表单准备和整批事务。按 [rust-csv](https://github.com/BurntSushi/rust-csv) 处理 UTF-8、双引号、逗号与换行，`csv` 和 `csv-core` 仅随工作表功能引入。参照 [OWASP 表格公式风险说明](https://owasp.org/www-community/attacks/CSV_Injection) 在导出危险文本前加单引号。CSV 客户端重新保存可能改变内容，不承诺跨软件的公式保护或文本无损往返。精确保留文本使用 XLSX。
- `POST /{resource}/import/template` 按本次授权选择列，`POST /{resource}/import/preview` 调用创建准备与校验，失败只返回逻辑行号与字段名。各次单独核对创建和导入权限，预检不保留文件或预留记录。重新提交执行全部校验和事务内写入。博客允许导入草稿，论坛仍只开放导出。
- 构建守卫下，`0b2ec108f` 隔离候选执行 `cargo build --locked --features blog,forum` 和 `--features admin,blog,forum`。`--package openrust-admin --all-features` 64 通过、3 忽略，`cargo test --locked -p openrust-admin --no-default-features --test access export_follows_host_routes_and_resource_projections` 1 通过，`--final-checks` 格式和严格 Clippy 通过。`tests/admin/relations_client.mts` 通过真实 `admin:openapi` 生成，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 复核模板、无写入预检、隐藏错误原值、引用逗号、首版草稿、条件导出和删除。`tests/admin/relations.py` 在完整与纯 API 两进程核对博客文章和论坛主题的编辑及读回，四种宽度通过。`tests/admin/install.py --module blog --module forum --browser --create-admin --database-sessions --database-queue` 校验两个列表导出、博客 CSV 模板、预检、确认写入及版本历史。前端编译、三语内容、VitePress 和两前缀浏览器巡检通过。以上退出 0。日志 `target/tmp/admin-relations/{ui133,admin133,b133-strict,no-excel133,pure133,base133,quick133,extra133-mysql,extra133-pgsql,dual133,install133,docs133}.log`。
- 客户端以扩展名选择导入格式。文本字段保留原始字符串，空单元格按未提供处理。仅限资源同步交换，成员目录导出仍为 XLSX。异步上传、恢复、失败行下载和下载时再次授权未在此批验收。未在用户现场或各版本电子表格软件验收。

## 2026-12-20 生成模块的服务账号与触屏客户端 {#shop-token}

- API.02，`484e3118f`。在一次性宿主运行 `install:api --without-migration-prompt --no-interaction` 接入骨架用户模型，Shop 仅为商品启用个人令牌。`admin:openapi --bearer` 不含商品目录或后台角色。测试只向独立 SQLite 插入随机凭据的摘要，真实签发和过期见[个人令牌](#resource-token)。
- 通过构建守卫在干净源码执行 `tests/admin/modules.py <界面> --compile --typescript`，沿用上批两个宿主制品。隔离安装、生成、二次编译、自定义保留、商品和规格、浏览器与 TypeScript 双向读写、移动和服务账号场景通过。`--final-checks`、三语内容、VitePress 构建及桌面和手机两前缀巡检通过，退出 0。日志 `target/tmp/admin-relations/{shop130,b130-strict,docs130combo}.log`。
- 独立服务账号仅授予后台准入和商品列表，通配令牌不能新增。390 × 844 触屏 Chromium 使用另一个账号的只读令牌，浏览器请求使用 `credentials: "omit"`。两个账号各自只见本人的商品，写入均被拒绝。另一进程移除服务账号的角色即返回 403，移动浏览器仍可读取。删除凭据后两者均返回 401。通过本机回环 HTTP 验证，未验 HTTPS 代理、原生 App、实体手机、外部服务网络或 OAuth 客户端凭据。

## 2026-12-20 组织与动态字典独立客户端 {#typed-dictionaries}

- API.03、API.05、08.02，`f02b4c629`。沿用 S07～S08 的 `dashboard/dictionaries`、修订号和 `admin.dictionaries.manage`。按 [OpenAPI 3.1](https://spec.openapis.org/oas/v3.1.0.html#operation-object) 区分读写字段，DELETE 沿用 JSON 修订号，部署须保证中间层能转发请求体。个人令牌导出不含字典管理。动态表单仍按请求读取，无跨请求缓存。
- macOS 上通过 `scripts/build_guard.py` 运行 `cargo build --locked --features blog,forum` 和 `admin,blog,forum`，两制品执行 `tests/admin/relations.py <界面> --api-binary <纯 API>`，四宽度浏览器、独立客户端和双向读写通过。`role_contract.py` 在独立 SQLite、`scripts/fixtures/mysql_acceptance.py` 的 MySQL 8.4 和 `scripts/fixtures/postgres_acceptance.py` 的 PostgreSQL 18 通过。另跑 `--package openrust-admin --all-features`（严格 Clippy、64 项通过、3 项手工预览忽略）、`--final-checks`、三语内容、VitePress、桌面与手机、两前缀站内链接巡检，退出 0。日志在 `target/tmp/admin-relations/{roles131-*,admin131,b131-strict,dual131,quick131,docs131final}.log`。
- 用 `tests/admin/role_contract.py <纯 API 制品> <驱动>` 调用 `admin:openapi`，由 `openapi-typescript` 生成声明，`tsc --strict --noEmit` 核对 `dictionary_client.mts`。两个应用进程分别写入和读取。覆盖重复键 422、非空删除 409、过期写入和删除 409、清空后删除 204、固定键删除保护、颜色、多语、重排、禁用后另一进程即时更新英文表单和拒绝写入 422。界面既有证据见 2026-12-19 S07～S08。
- 同一次角色验收下额外调用 `organization_client.mts`，验证 `organization_api.rs` 的 14 个会话操作。覆盖组织切换与旧快照、同名部门、岗位启停、兼任去重、跨组织筛选、设置负责人、主岗、非法离岗和调岗、撤销和按依赖顺序清理。另一进程核对默认公司、清空部门和岗位，SQL 核对任职无残留。未测试生产代理或现场数据库。

## 2026-12-20 个人令牌访问资源 {#resource-token}

- API.02、API.05，`d96ed612a`。默认资源关闭。以 `940a902be` 隔离源码核对固定框架 `e67594d1f` 的认证入口，并参考 [Sanctum Guard](https://github.com/laravel/sanctum/blob/4.x/src/Guard.php) 的会话和令牌选择顺序。沿用框架 `auth:sanctum`、个人令牌存储和有效期。`Resource::BEARER`、`Gate::restrict_to_personal_token` 和 `admin:openapi --bearer` 是本项目扩展。令牌与会话复用资源处理器。验证宿主默认会话提供器的模型类型并复核停用状态。请求 Gate 先检查令牌能力，再检查原授权。没有更改 Web 的 CSRF 要求。
- `cargo test --locked -p openrust-admin --all-features --test access bearer_resources_enforce_owner_and_ability_bounds` 通过。`tests/access/token.rs` 使用真实签发的令牌、独立 SQLite、框架 HTTP 内核和随机回环端口。验证列表、写入、受保护字段、无准入能力、跨模型同主键、通配令牌不能突破 Gate、账号停用、过期、撤销、混用 Cookie、重复授权头、未开启资源、纯会话入口和自定义前缀契约导出。TCP 核对 200、403、401 以及响应不设会话 Cookie。
- `scripts/build_guard.py` 隔离运行 `--package openrust-admin --all-features` 通过 64 项、手工预览 3 项忽略，`--no-default-features --test access` 通过 23 项、1 项忽略。`cargo test --locked -p openrust-framework --features sanctum --test authorization --test gate_policy_discovery --test sanctum_authentication` 排除服务器库后通过 13 项。用 `scripts/fixtures/{mysql,postgres}_acceptance.py` 分别运行 `authorization` 与 `sanctum_authentication` 的 `with_mysql`、`--include-ignored with_postgres`，MySQL 8.4 和 PostgreSQL 18 各通过 2 项。后两库验证框架 Guard 和 Gate，Admin 令牌资源本批仅 SQLite。`--final-checks` 触及磁盘停线，持锁清理后重跑格式和严格 Clippy 通过。`cargo build --locked --features blog,forum` 与 `admin,blog,forum`、`tests/admin/relations.py <界面> --api-binary <纯 API>`、独立会话 TypeScript 消费者、三语内容检查和 VitePress 构建、两种部署前缀桌面和手机巡检均退出 0。
- 暂不对令牌开放队列批次或内置账号管理。队列 Worker 目前只能以账号重新授权，未保存及复核原令牌。使用宿主模型的服务账号，不等同于 OAuth 客户端凭据。未测试真实手机、独立外部服务或用户现场。日志保存在 `target/tmp/admin-relations/*128*.log`。

## 2026-12-20 分组查询范围与批量删除 {#bulk-delete}

- R2、04.02、04.03、API.04、API.05。基线 `bd4acd082`。`Resource::BULK_DELETE` 默认关闭，要求允许删除且声明版本列。博客文章和论坛主题显式开启。批量和单条删除共用事务内的范围、版本锁、关联处理、树保护、资源钩子和提交后回调；只开放普通删除，不增加批量强制删除。内置表格复用跨页勾选和确认对话框，独立客户端直接按契约提交 `ids`、`versions`。
- 真实回归：`tests/access/tree.rs` 将自定义可见范围改为两个 OR 条件后，选择范围外父节点实际返回 201，原断言要求 422。`scoped` 统一对自定义条件分组，再附加主键、版本、组织与软删条件。同一 `cargo test -p openrust-admin --all-features --locked --test access tree_uses_declared_columns_and_preserves_visibility_and_hooks` 先退出 101、后退出 0。两条硬删中后者有不可见子节点时 409，前者仍在；另选两个叶节点成功，未选父节点仍在。检查动态批量改名和静态批量删除并存。日志 `tree-{red,green}127.log`。
- 守卫隔离源码。`npm ci`、`npm run build` 通过，沿用锁文件、许可清单和延迟加载，构建仍有大块提示。`cargo build --locked --features blog,forum` 与 `--features admin,blog,forum`、`--package openrust-admin`（62 通过，3 手工预览忽略）、`--final-checks` 通过。`tests/admin/relations.py <ui> --api-binary <api>` 实测 Chromium 两条勾选、取消无变更、确认回执、四种宽度和纯 API 生成 TypeScript 客户端。`tests/admin/databases.py --binary <ui> --driver <driver> --require-modules` 在 SQLite、MySQL 8.4、PostgreSQL 18 双进程验证两种资源，撤权后入口消失且请求 403，重复、缺失、额外字段和超限 422，后条过期 409、范围外 404 均回滚；成功后重放 404，逐条版本为 2。范围修正后同组复验见 `*127b*.log`。三语构建、桌面和移动端、两种基路径各 6954 条锚点检查通过（`docs127.log`）。
- 本批只验证本机隔离夹具、受测浏览器与实际 HTTP，不覆盖生产大数据量、外部通知渠道或用户现场。全部日志在 `target/tmp/admin-relations/`。验收用的旧二进制可清理。

## 2026-12-20 用户分组客户端 {#group-client}

- API.03、API.05、02.01。`787f44666`。`admin:openapi` 导出分组及成员的九个操作，区分下拉选项与分页、提交字段与回读字段。沿用 `admin.users.manage` 和现有事务，不引入新的分组授权入口。
- 在 `062783c86` 隔离源码通过 `scripts/build_guard.py` 运行 `cargo build --locked --features blog,forum` 及 `--features admin,blog,forum`。`tests/admin/role_contract.py <api> <driver>` 在 SQLite、MySQL 和 PostgreSQL 分别起两进程，用实际导出契约编译和执行 `role_client.mts`。三库均通过新建和重名拒绝、过期修改 409、选项无分页、候选与已选分页、加入分组后仍无角色且邮箱不可见、非空组删除拒绝、冲突转移双方保留及移出后转移成功、成员筛选和删除空组。`relations.py <ui> --api-binary <api>`、生成客户端联动、`--package openrust-admin`（62 通过、3 手动预览忽略）、`--final-checks`、三语文档构建及双路径检查均退出 0。并行 `787f44666` 只调整 Settings 测试及夹具，未计入本轮运行。见 `target/tmp/admin-relations/*126*.log`。
- 这里验证默认邮箱身份和本地双进程，组织组合过滤、外部身份提供商和移动端令牌不计为本次验收。

## 2026-12-20 成员目录与前台账号 {#member-client}

- API.03、API.05、02.01。基线 `ff3dc4d6d`。通过既有成员路由导出分页、精确账号查询、创建、更新、单个和批量启停；Excel 启用时导出勾选下载。目录字段与主机配置、可分配角色和当前权限相关，未开放新的账号查询入口。
- 应用基线 `c0e85f25a`，`cargo build --locked --features blog,forum` 和 `--features admin,blog,forum` 均成功。`tests/admin/role_contract.py <api> <driver>` 经守卫在 SQLite、MySQL、PostgreSQL 两进程中实际导出、编译并执行 TypeScript。授权前及撤权后精确查询返回 0，已授权可读取邮箱，含本人整批停用返回 403 且另一人状态不变；单个与批量启停、勾选 XLSX、建号、重复邮箱、改名通过。受限账号不能管理目录，另一进程撤权后旧会话访问本人信息 403。`--package openrust-admin` 62 通过、3 手动预览忽略，`--no-default-features --test access export_follows_host_routes_and_resource_projections` 验证移除 Excel 入口。`tests/admin/relations.py <ui> --api-binary <api>`、`--final-checks` 及双路径三语站点通过。合入 `ff3dc4d6d` 的独立测试套件后复跑 `admin-spa` 专项、独立格式和严格 Clippy 通过。日志 `target/tmp/admin-relations/*125*.log`。
- 此处使用默认邮箱身份和本机隔离数据库。未代替外部身份提供商、组织权限组合、移动端令牌和用户现场验收。

## 2026-12-20 模型生成边界 {#generator-boundaries}

- 05.01。基线 `b57d773d3`。在 `vendor/openrust-admin/tests/access/generator.rs` 编译三个真实应用模型，`model:show --json` 校验具名连接、自定义软删列、租户全局作用域，`make:admin-resource` 分别运行基本生成、`--generate`、`--global` 和 `--generate --global --dry-run --json`。三类共 12 次均退出 1，提示手写 `Resource::scope`，没有创建目录或改写已有入口。原实现符合预期。
- `cargo test --locked -p openrust-admin --test access generator_rejects_models` 退出 0。构建守卫 `--package openrust-admin` 62 通过，3 手动预览忽略，`--final-checks` 格式和全仓严格 Clippy 通过。复用本批未修改的 `base122-app` 在三库隔离夹具运行 `tests/admin/generator_keys.py <ui> <driver>`，SQLite、MySQL 和 PostgreSQL 均通过复合主键、身份列、自然及复合外键、预览和冲突处理。三语双路径文档通过。日志 `target/tmp/admin-relations/*124*.log`。本批未尝试自动生成带自定义作用域的查询。

## 2026-12-20 跨子域第一方客户端 {#admin-spa}

- API.02。基线 `6e28b9e55`。固定框架 `e67594d1f` 的 `docs/csrf.md`、`crates/core/src/config/cors.rs`、`crates/http/src/http/middleware/cors.rs` 及其匹配测试，文件树未发现 Sanctum。宿主沿用本仓 `stateful_api()`、Sanctum 及 Web Session，未开放默认跨域策略。
- 独立清单见 [测试说明](../../../tests/README.md)。隔离快照 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_spa -- --nocapture` 退出 0，独立格式和全目标严格 Clippy 退出 0。先用 `blog,forum` 默认配置编译，再开启 `stateful_api()`、精确来源和凭据重编。两处宿主文件与原文逐字节比对一致。首次测试域经代理返回 502，改用 `*.admin.localhost` 和实际前端监听，拒绝用例同时要求网络层 200 且页面读不到响应。可信页面获取 CSRF Cookie 204、登录 200、本人 200、旧令牌退出 403、仍能访问 200、新令牌退出 204、再次读取 401。三语内容、构建和双路径桌面与移动检查通过，首次 `/docs/` 正文等待超时，同一生成站点复跑 `node tests/check_scope.mjs` 双路径各 6954 个章节链接通过。日志 `target/tmp/admin-relations/{spa123,spa123-fmt,docs123,scope123}.log`。
- 范围为回环地址下的同站 HTTP、临时 SQLite、Chromium、文件会话与后台直接登录。不替代生产 HTTPS、反向代理、移动端及服务令牌、其他浏览器或用户现场验收。

## 2026-12-20 独立客户端错误与整批审核 {#typed-errors}

- API.04、API.05。基线 `b6fb6b1b1`。对照 `aba84f042`，`modules/blog/tests/review_client.mts` 读取 `errors` 和 `code` 报两个 TS2339，错误类型推导成 `never`。修正导出，复用框架 `ApiResult` 失败响应，保留自定义响应体和原说明，无需改控制器。仅覆盖已声明的错误状态与默认异常渲染器。
- 构建守卫内 `cargo build --locked --features blog,forum` 及 `--features admin,blog,forum`、`tests/admin/relations.py <ui> --api-binary <api>` 和独立纯 API 的 `relations_client.mts` 均退出 0。真实 HTTP 核对 `references.0.url` 消息、404、菜单旧快照 409 及 CSRF 403。`modules/blog/tests/reviews.py <api> <driver> --typescript` 在 SQLite、MySQL、PostgreSQL 各退出 0。两位作者各送审一篇，生成客户端提交空退回原因得到 422，第二项版本不符得到 409，两篇仍待审核。批量退回成功后重放 409，另一进程逐条读详情核对审核人、原因和版本，每人只新增一条通知。首次误从列表读取仅详情可见的原因，修正夹具后完整复跑。`--package openrust-admin` 61 通过、3 个手工预览忽略，`--final-checks` 及三语双基路径文档站通过，日志 `target/tmp/admin-relations/*122*.log`。
- 另在 `aba84f042` 用该提交的源码归档和 `tests/admin/modules.py <ui> --compile --typescript` 重建 Shop，SQLite 库的商品主子表、操作、库存、跨模块标签及撤权、浏览器创建和生成客户端修改、读回都通过，退出 0，见 `target/tmp/admin-relations/shop121.log`。该次未包含本批错误类型。

## 2026-12-20 生成客户端角色与权限 {#typed-roles}

- API.03、API.05，基线 `b4355ad2e`。导出角色、可分配角色、成员与候选分页、权限清单、失效授权校对和角色写入。更新、复制复用当前角色快照，权限清理单独按名称和能力数组复核。
- 构建守卫中 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum` 退出 0。独立纯 API 进程及 `tests/admin/relations.py <ui> --api-binary <api>` 均由 Artisan 导出 OpenAPI、生成 TypeScript 并严格编译。`tests/admin/relations_client.mts` 经 HTTP 核对授权清单、创建、复制、快照更新、旧快照 409、成员分页、自授被拒绝 403 和删除 204。`--package openrust-admin` 61 通过，3 个手动预览忽略，`--final-checks` 格式与严格 Clippy、三语站点两种基路径均通过，详见 `target/tmp/admin-relations/*121*.log`。
- 另用 `tests/admin/role_contract.py <api> <driver>` 启动两进程，`tests/admin/role_client.mts` 消费新生成类型。SQLite、MySQL、PostgreSQL 三库核对旧授权快照冲突、仅清理失效能力、按类型及名称过滤、成员候选、重复授权、删除拦截和撤权。另一进程及数据库核对保留 `admin.access`、无残留成员。完整成员目录和组织配置另行验收。

## 2026-12-20 生成客户端的多级导航 {#typed-navigation}

- API.03、API.05，基线 `a29229cb8`。导出 `GET/PUT /menus` 和 `GET /dashboard/pages` 及详情，复用现有路由和位置快照。客户端只提交调整项，管理者通过页面目录核对已连接的目标。
- 构建守卫中 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum` 退出 0。独立纯 API 进程及 `tests/admin/relations.py <ui> --api-binary <api>` 均由 Artisan 导出 OpenAPI、生成 TypeScript 并严格编译。`tests/admin/relations_client.mts` 经 HTTP 核对两模块入口、单项移入三级目录、旧快照 409、还原以及 B07 列表、详情和三语标题。`--package openrust-admin` 61 通过，3 个手动预览忽略，`--final-checks` 格式与严格 Clippy、三语站点两种基路径均通过，详见 `target/tmp/admin-relations/*120*.log`。
- 未覆盖命名路由、安全外链和所有派生页面的权限组合。

## 2026-12-20 资源生成器的外键识别 {#foreign-columns}

- 05.01，基线 `c55a1bc5a`。参照[数据库结构检查](https://laravel.com/docs/12.x/database#inspecting-your-databases)，复用本仓 `Schema::get_foreign_keys`，仅在 `--generate` 读取目录一次。按本表外键列判定，保留 `_id` 命名保护。没有根据字段名推断目标表、权限或可写关联。
- 修复前的真实 Artisan 在 SQLite 为 `email` 外键生成 `.writable(...)`，断言失败。首轮共享缓存只重编根应用，未把该结果计为通过。刷新隔离快照中改动源文件的时间戳，核对 `cargo build --locked --features admin,blog,forum` 重新编译 `openrust-admin`，`tests/admin/generator_keys.py <binary> <driver>` 在 SQLite、MySQL、PostgreSQL 验普通外键、双列外键全部只读，普通字段可写，主键拒绝、搜索白名单、结构化预览、无写入和定制冲突保护均通过。`--package openrust-admin` 61 通过、3 项手动预览忽略。`--final-checks` 和三语站点两种基路径均退出 0。日志 `target/tmp/admin-relations/{keys-before119-sqlite,keys119-*,base119,admin119,b119-strict,docs119}.log`。
- 仅验证默认连接的三种驱动。无约束且无命名约定的逻辑关联仍需开发者明确指定。自定义连接、软删与全局作用域不由生成器推断。

## 2026-12-20 独立客户端私有文件 {#typed-media}

- API.05，基线 `15d07a7e5`。从 `admin:openapi` 取得私有媒体策略、列表、上传、下载、缩略图、裁剪、链接、批量删除和待清理重试。复用既有上传、授权、签名和清理事务，下载不要求泄露实际存储路径。
- 构建守卫中 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum` 退出 0。独立纯 API 进程及 `tests/admin/relations.py <ui> --api-binary <api>` 均由 Artisan 导出 OpenAPI、生成 TypeScript 并严格编译。`tests/admin/relations_client.mts` 经 HTTP 核对上传策略、multipart、筛选、下载逐字节相等、缩略图、签名链接、裁剪副本、批量删除 204、待清理列表清空和原件 404。`--package openrust-admin` 61 通过，3 个手动预览忽略，`--final-checks` 格式与严格 Clippy、三语站点两种基路径均通过，详见 `target/tmp/admin-relations/*118*.log`。
- 本轮使用独立本地磁盘，未请求外部 S3。真实故障后的重试不由类型生成证明。

## 2026-12-20 独立客户端会话与权限 {#typed-session}

- API.02、API.05，基线 `7f0a0e4dc`。参照 [OpenAPI 3.1](https://spec.openapis.org/oas/v3.1.0.html#security-scheme-object) 和 [openapi-fetch](https://openapi-ts.dev/openapi-fetch/)，复用原有导出器和测试客户端。Cookie 名跟随 `session.cookie`。访客可获取会话；宿主接管时不导出内置密码及验证码登录路径。`GET /me` 的权限清单由当前用户授权生成。
- 构建守卫在隔离源码以 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum` 重编。`tests/admin/relations.py <ui> --api-binary <api>` 本地双应用通过，`openapi-typescript`、`tsc --strict`、Node、Chromium 实测登录、读取本人授权、关联编辑冲突、CSRF 错误 403、退出 204 和退出后会话失效，不请求 UI Schema。`--package openrust-admin` 61 通过、3 个手动预览未执行。实际注册 `login.store` 时测试用例补齐 URL 配置，验证自定义 Cookie、直登入口缺席。`--final-checks` 格式与严格 Clippy 以及三语站点两种基路径均退出 0。日志 `target/tmp/admin-relations/*117*.log`。
- 只验证本地同源 Web 会话。没有发送实际短信、邮件，未覆盖跨子域、Bearer、服务凭据和外部 OAuth 服务。登录策略运行时可调整，不能据静态文档推断账号是否能登录。

## 2026-12-20 双实例并发回复与引用 {#forum-replies}

- B08、FORUM-01/02，基线 `905da28f9`。`module:migrate Forum --force` 新增 `forum_replies` 与主题回复计数、最后回复时间。楼层与请求唯一键由数据库保护。POST 使用宿主身份与 CSRF，重复匹配返回原楼层 200，首次写入 201，同键异文或锁帖拒绝 409。隐藏保留原楼层，不重排计数。仅引用本主题可见楼层号。
- `modules/forum/tests/moderation.py` 两进程和独立会话实测访客公开与会员版隔离、未登录 401、令牌错误 403、伪造作者及无效引用 422，跨进程并发创建两个不同楼层，同作者并发重试只新增一层。`after` 分页、隐藏和恢复、移动版块后撤权、锁帖后禁止新增和允许原请求重读均通过。SQLite 故障注入在回复插入后拒绝计数更新，HTTP 500，回复和统计同时回滚。未测热点大规模并发、附件及异步通知恢复。
- 构建守卫内运行 `cargo build --locked --features admin,blog,forum` 和 `blog,forum`，各以 `python3 -B modules/forum/tests/moderation.py <binary> <driver>` 实测 SQLite、MySQL、PostgreSQL 双实例，前者加 `--browser` 验 390px 版主抽屉。单开 `forum` 复验 SQLite。跨版后原版主无法隐藏回复。`modules/blog/tests/reviews.py --browser` 与 `tests/admin/databases.py --require-modules` 三库通过，`tests/admin/install.py` 双模块首装浏览器及 `tests/admin/relations.py --api-binary` 独立 TypeScript 客户端通过。全仓格式、严格 Clippy、三语文档构建均退出 0。`--package module-forum` 的 Rust 测试数为 0，行为由上述真实入口覆盖。日志位于 `target/tmp/admin-relations/*116*.log`

## 2026-12-20 版块树、版主分区与跨版移动 {#forum-moderation}

- B06、B07、FORUM-01/02。基线 `00b14577c`。参照 [Flarum 查询可见性](https://docs.flarum.org/extend/authorization/)与 [Discourse 版块授权](https://meta.discourse.org/t/understanding-groups-and-category-permissions/87678)。`module:migrate Forum --force` 增加 `forum_boards`、`forum_moderators` 和主题版块、状态及索引。复用通用 Tree 和资源动作。分配版主不能授权自己，父版权限不下传。本人草稿通过 `forum.topic.post` 发帖，已发帖禁止再走草稿改删。版主工作台独立授权，未分配目标版或源版时禁止移动，锁定状态随主题迁移。
- 构建守卫内运行 `cargo build --locked --features admin,blog,forum` 和 `blog,forum`，各以 `python3 -B modules/forum/tests/moderation.py <binary> <driver>` 实测 SQLite、MySQL、PostgreSQL 双实例，前者加 `--browser` 验 390px 版主抽屉。单开 `forum` 复验 SQLite。跨版混合批量锁帖拒绝且数据库不变，导出只含本人版块，撤权后失去访问。`modules/blog/tests/reviews.py --browser` 与 `tests/admin/databases.py --require-modules` 三库通过，`tests/admin/install.py` 双模块首装浏览器及 `tests/admin/relations.py --api-binary` 独立 TypeScript 客户端通过。全仓格式、严格 Clippy、三语文档构建均退出 0。`--package module-forum` 的 Rust 测试数为 0，行为由上述真实入口覆盖。日志位于 `target/tmp/admin-relations/*114*.log`。这里只验证 Admin 的版主工作流和会员投稿动作，未覆盖匿名浏览、楼层回复、举报申诉、通知与搜索恢复。

## 2026-12-20 审核站内信与事务回滚 {#blog-notices}

- API.04、B02。基线 `1e9768631`。`Resource::after_write` 内经 `AdminRecipient` 和框架 database 通道写入通知，与修订共用事务。只提醒送审人，不携带正文和退回意见。使用审核状态、版本检查限制重复执行，不增加投递表。
- 守卫运行 `modules/blog/tests/reviews.py <制品> sqlite|mysql|pgsql --browser`，SQLite 插入触发器拒绝通知时，返回 500、审核版本和通知数不变。三库双进程实测退回、双作者批审、原稿发布、两个调度进程竞争、重跑和撤稿，核对两位作者各自通知条数及审核人收件箱。Chromium 从手机提交到桌面预约、改期、取消、退回、作者查看，提交的 UTC 秒数与预期一致。`tests/admin/databases.py --require-modules`、安装浏览器、三语构建和两种站点基路径均通过。未验外部推送、真实输入法、生产网络及人为长期中断。

## 2026-12-20 显式启用博客访客 API {#blog-visitor}

- API.06，基线 `1e9768631`。按 `plans/admin.md` 固定前台契约。开发期试用的 `/api/blog/articles` 不再注册。默认关闭，设置 `BLOG_PUBLIC_API=true` 后按应用 API 前缀挂载 `/v1/articles`。保留公开网页、后台访问与独立授权。配置支持 `blog-config` 发布。
- 三库运行 `modules/blog/tests/reviews.py`。默认 404、非法值启动失败、`config:cache` 与清除后再开、旧路径 404、禁止 POST 与 DELETE、列表详情投影、撤稿 404、分页总数和 `Cache-Control: no-store` 均通过，含纯 API 与完整模式。SQLite 单独启用 Blog 通过，`--package module-blog`、`--final-checks`、双消费者与三语浏览器通过。未验证实际小程序和生产 CDN。

## 2026-12-20 预约、改期和到期发布 {#blog-schedule}

- B01、B02，基线 `1e9768631`。参考 [任务调度](https://laravel.com/docs/13.x/scheduling)，使用模块 Provider 的 `schedule().call_with_output` 每分钟执行 `blog.publish`。迁移 `2026_12_20_010011_schedule_blog_reviews` 在修订记录增加 UTC 预约时间、执行身份和索引，回滚时先移除此索引再回滚审核迁移。
- `openrust_admin::ScheduledAction` 只允许带版本的无参数非编辑动作。`capture` 冻结 Guard、Provider、发起账号、资源和动作归属。`execute` 复用 Worker 身份重查和资源版本事务，遇到撤权或状态变化不会发稿。发布完成即清除执行上下文。延期时上一版继续公开。撤权会报错并保留预约，恢复权限可再次执行，取消后回待审。
- 守卫下执行 `modules/blog/tests/reviews.py`，三库双副本实测 `schedule:list`、改期、取消、非法日期、过期版本、撤权拒绝和两个 `schedule:run` 抢同一到期版本。延迟以隔离 SQL 前移预约时间模拟，恢复授权后只增一个版本。完整与纯 API 三库，Blog 单开 SQLite，`tests/admin/typed.py --batches --redis` 两种真实队列三库均通过。`tests/admin/databases.py`、安装及双端浏览器、Admin 全功能和无默认组合、Blog 包、格式、严格 Clippy、三语构建与链接验证通过。没有连接生产定时器或外部媒体服务。

## 2026-12-20 送审分类与标签快照 {#blog-labels}

- B01、B02、B04、B05，基线 `1e9768631`。`module:migrate Blog --force` 补 `2026_12_20_010010_add_blog_review_labels`。在送审事务内复核关联并冻结名称，审核详情、访客 HTML 和 JSON 读取同一快照。分类、标签改名只影响重新编辑送审的新版本。
- 守卫下 `modules/blog/tests/reviews.py` 覆盖 SQLite、MySQL、PostgreSQL 的完整浏览器与纯 API 部署，独立 Blog 在 SQLite 验证。送审后改名，检查审核、发布、换版和撤稿，两副本读取一致。`tests/admin/databases.py` 三库、安装浏览器、双模式消费者、包测试、格式、严格 Clippy、三语构建与浏览器通过。未验证生产搜索索引和 CDN。

## 2026-12-20 发布、公开版本和撤稿 {#blog-publication}

- B01、B02，基线 `1e9768631`。参考 [Statamic 修订](https://statamic.dev/content-modeling/revisions)，草稿和正式版各自读取。认证和权限仍走 Admin。发布时以修订独立版本及当前状态为条件，在同一资源事务内归档旧公开版本、发布当前送审版本。公开读取只投影未软删除且已发布的文本，不暴露审核者、退回原因或私有附件。撤稿后公开详情返回 404，列表不再返回该项。已上线版本必须先撤稿再删除文章。
- 通过构建守卫执行 `modules/blog/tests/reviews.py <制品> <sqlite|mysql|pgsql> [--browser]`。三库各跑内置浏览器及独立 API 两副本，另在 SQLite 验 Blog 单开，旧公开版在新稿审核期间可读，换版后只读新版本。转义、404、撤稿和过期动作均符合预期。三库数据库脚本、安装浏览器、双消费者、包测试、全仓格式和严格 Clippy、三语构建及站点回归均通过。预约改期、关联快照、通知见本批后续验证。实际生产反代和 CDN 未验。

## 2026-12-20 双作者送审、编辑退回与重提 {#blog-submission}

- B01、B02，基线 `c83a29a12`。参考 [Statamic 内容修订](https://statamic.dev/content-modeling/revisions)、[Filament 动作](https://filamentphp.com/docs/5.x/actions/overview) 和 [Spatie 模型状态](https://github.com/spatie/laravel-model-states)。复用文章修订表、资源动作、声明式状态、范围与版本锁。博客模块为送审修订记录审核状态、原因、审核者和独立审核版本，新增有索引和回滚的迁移。未送审的修订不向编辑开放，送审者不能自审。审核中心只允许授权动作，文章处于待审状态时不接受修改、恢复或删除。
- `tests/tooling/build_guard.py` 在隔离源码编译 `admin,blog,forum`、`blog,forum` 和 `blog`，运行 `modules/blog/tests/reviews.py <制品> <sqlite|mysql|pgsql> [--browser]`。完整和纯 API 两种组合各在 SQLite、MySQL、PostgreSQL 的独立临时库跑通，生产站点和真实账号未验。单开 Blog 的 SQLite 通过。验证倒序回滚、插入旧草稿、`module:migrate Blog`、重跑、旧草稿不送审、OpenAPI 路径参数与只读详情、并发实例下拒绝自审、撤权、拒绝非法原因、批量中某条不可见或版本冲突则整批回滚。完整组合三库均实测 390 宽提交、1440 宽退回、作者读取反馈。复跑已有字段权限测试后，送审加入 `EDIT_ACTIONS`，受限角色无法通过动作提交完整正文，权限不完整返回 403 且版本不变。菜单目录仍需独立的菜单管理权限。`tests/admin/databases.py --require-modules` 三库、`tests/admin/install.py --module blog --module forum --browser --create-admin --database-sessions --database-queue`、`tests/admin/relations.py --api-binary`、`--package module-blog`、`--final-checks` 与前端构建都退出 0。三语文档和两种基路径浏览器检查通过。下批仍需验证发布、定时改期、撤稿、公开投影、关联快照、通知和审计。

## 2026-12-20 限定资源删除入口 {#deletable}

- R4 前置。基线 `be3dfd5e6`。审核与版主动作需要独立授权；此前即使没有表单，资源仍会生成 DELETE。复用 `Resource` 和统一权限目录，`DELETABLE` 默认开启，关闭时不注册删除路由和权限、不向 Schema、数据范围统计或 OpenAPI 声明删除。与 `DELETED_AT` 冲突即拒绝注册，保留删除名称保护。
- `tests/tooling/build_guard.py` 验证宿主允许 `topic.delete` 但资源仅供读取和锁帖时 DELETE 返回 405，OpenAPI、Schema、锁帖与批量回滚断言。`admin,blog,forum` 在三库运行 `tests/admin/databases.py --require-modules`，真实 `tests/admin/install.py --module blog --module forum --browser --create-admin --database-sessions --database-queue` 及与 `blog,forum` 双宿主的 `tests/admin/relations.py --api-binary` 均退出 0。Admin 全功能 62 通过、最小组合 49 通过，分别跳过 3、2 个人工预览。全仓 `--final-checks` 格式及严格 Clippy、三语两种基路径各 6948 个链接均通过。

## 2026-12-20 同名部门、兼任与旧链接 {#member-transfer}

- R3、U06。基线 `ab9f0168e`。对照 [Spatie 的团队权限](https://spatie.be/docs/laravel-permission/v6/basic-usage/teams-permissions)，复用实际组织接口、角色、`permitted_owners` 和各资源范围。任职变化不更新浏览器里的历史链接，必须由后续请求按当前数据裁决。即使部门授权包含下级，文章和主题的本人约束仍须保留。
- 在 `admin,blog,forum` 制品上通过构建守卫执行 `tests/admin/databases.py --binary <制品> --driver <sqlite|mysql|pgsql> --require-modules`。实测两公司同名部门、兼任、下级范围、按部门标识授权、调岗前后两进程旧会话、预览、记录数、详情和写入、拒绝新建、看板计数、Excel、重新授权及撤权。沿用同一候选制品，三库全部退出 0，另验证用户不能给自己分配组织任职。使用临时容器和独立 SQLite，没有读写用户库。未将真实企业账号和 SQL Server 计入本轮。

## 2026-12-20 多标识建号与登录策略变更 {#member-identifiers}

- U01。基线 `17a8fba0b`。对照 [Fortify 建号](https://github.com/laravel/fortify/blob/1.x/stubs/CreateNewUser.php)、[条件验证](https://laravel.com/docs/13.x/validation#rule-required-without-all)，复用登录标识解析、现有成员目录、Validation 和事务。服务端在建号时按当前登录策略复核，表单使用 `initial_identifiers` 联动提示。保留邮箱与初始角色约束，不给新账号自动添加不可用的登录途径。
- 使用 `tests/tooling/build_guard.py` 在隔离应用执行 `python3 -B tests/admin/identifiers.py --prepare` 后以 `admin,blog,forum` 编译，在 SQLite、MySQL 和 PostgreSQL 临时库运行 `tests/admin/identifiers.py <制品> <sqlite|mysql|pgsql>`。同库双进程、390 宽建号、重复冲突、另一进程切换登录策略、过期表单被拒、新账号密码登录、用户名或手机单独填写。三库均退出 0，登录后使用成员目录的实际地址 `/admin/roles?tab=members`。`admin,blog,forum` 在三库运行 `tests/admin/databases.py --require-modules`，真实 `tests/admin/install.py --module blog --module forum --browser --create-admin --database-sessions --database-queue` 及与 `blog,forum` 双宿主的 `tests/admin/relations.py --api-binary` 均退出 0。Admin 全功能 62 通过、最小组合 49 通过，分别跳过 3、2 个人工预览。全仓 `--final-checks` 格式及严格 Clippy、前端构建与三语两种基路径各 6948 个链接均通过。未接入真实短信或邮件。

## 2026-12-20 个人双因素认证管理 {#factor-management}

- P03、L01、06.04。初验 `bae8d23ae`，交付基线 `09316fe4f`。对照 [Fortify 认证管理](https://laravel.com/docs/13.x/fortify) 和 [Filament MFA](https://filamentphp.com/docs/5.x/users/multi-factor-authentication)，复用 Fortify 的 Web 路由、密码确认、模型、认证器和恢复码，不引入后台独立密钥、表或新依赖。宿主启用双因素及 `confirmPassword` 时新增 `GET /user/two-factor-status`，使用宿主前缀、Guard 和密码确认。返回值只含是否已启用、是否待确认。Admin 按登录人资格和同源路由返回 `host_methods.two_factor`，没有宿主时不装配。
- 真实双库暴露测试宿主问题。原基线双库回归有 30 项失败。并行修订已由 `09316fe4f` 合入，逐文件比对一致。`auth_http` 和 `two_factor_routes` 的 Host 与 `app.url` 不一致返回 400。缺少语言配置时验证器初始化报 `InvalidLocale`。测试在 boot 后才切换 Session 驱动，或用残缺配置替换默认视图，导致登录会话没写入数据库、注册与验证路由缺失。按分阶段启动在 `ServiceProvider::config` 注册配置，保留错误、密码确认、加密存储、真实会话行与旧码失效断言。使用 `tests/tooling/build_guard.py` 和 MySQL 8.4.13、PostgreSQL 18.7 临时容器串联 `cargo test --locked -p openrust-fortify --all-features --no-fail-fast`，常规 209 通过，四个需独占库的挑战与撤销用例另用 `--test starter_credentials --test starter_challenges -- --ignored` 验收。曾遇同进程中同一微秒启动的凭据测试互相覆盖 `database.json` 的风险，双库并跑时建表轮流失败，单库单跑正常；改用与 challenge 测试一致的进程内原子序号隔离临时目录，仍保持双库并发。`8d91604a0` 与 `bae8d23ae` 独占双库各四项通过。沿用并行修正的 Host、语言、会话和凭据夹具，本批只为自定义用户的三库并行夹具补充唯一序号。交付范围的 `--package openrust-admin --all-features` 和 `--no-default-features` 分别通过 62 和 49 项，跳过 3 和 2 项人工预览。`--final-checks` 的全仓格式和严格 Clippy 通过。
- `cargo build --locked --features admin,fortify`、`fortify:install --no-interaction`，仅在隔离源码关闭视图、开启邮箱验证，再次编译，执行 `tests/admin/install.py --binary <制品> --fortify --passkey`。核验 390/1440 宽度、密码错误、刷新恢复、动态码、恢复码轮换和使用、停用、被停权账号、通行密钥。内置 Admin 无 Fortify 路径用 `admin,blog,forum` 复查不展示宿主入口。密码确认曾出现 201 后紧接 423。当前页面让宿主写入等待先前请求结束，后续读取等待宿主写入完成，阻止旧会话覆盖确认时间。读取仍可并行，其他标签和进程不受该队列控制。管理和登录回归使用独立临时宿主，避免共享限流次数。实测敏感响应 `Cache-Control: no-store, private`。`fortreal103.log` 与 `fortrepeat103.log` 两轮退出 0，`bae8d23ae` 重新执行 `fortify:install` 及重编后在 `fortrealup103.log` 复验通过，含虚拟 WebAuthn。在实际交付基线上用 `release112-real.log` 复跑上述登录和管理流程通过。`tests/admin/install.py --module blog --module forum --browser --create-admin --database-sessions --database-queue`、`tests/admin/databases.py --require-modules` 的 SQLite、MySQL、PostgreSQL 与 `tests/admin/relations.py --api-binary` 的内置浏览器和独立 TypeScript 客户端均退出 0。队列心跳文案与本人活动标签同名导致 Playwright 命中两处，限定监控主区域后复验。三语文档两种基路径各 6948 个链接已验。未接入真实硬件密钥、短信和生产账号。

## 2026-12-20 消息筛选、模块跳转与重新联网补读 {#notification-filter}

- P07、07.02。基线 `1b39bccdc`，构建守卫随后更新至 `7e9f11de8`。核对 [数据库通知](https://laravel.com/php/docs/13.x/notifications)和 [Filament 收件箱](https://filamentphp.com/docs/5.x/notifications/database-notifications)。复用框架通知表、账号隔离、日期解析和面板权限，不需要新迁移。列表按 `type`、`created_from` 和 `created_through` 筛选，UTC 日期含首尾，非法日期或倒序返回 422。批次携带资源键。每页按需核对一次授权，外部网址和撤权入口均不输出。详情展示来源及正文，恢复网络后重读列表与角标。
- 隔离源码 `tests/admin_typed.py --prepare` 后构建 `admin,blog,forum`。`tests/admin_typed.py <制品> sqlite|mysql|pgsql --batches` 和 `sqlite --batches --redis` 通过，实际独立 Worker、成功与失败通知、条件过滤、权限收回、浏览器详情跳转、断网恢复和标读。SQLite 通知故障未重放已提交业务。还原生成器夹具后重编，`tests/admin_databases.py --require-modules` 三库、`tests/admin_install.py --browser --create-admin --database-sessions --database-queue --module blog --module forum` 与 `tests/admin_relations.py --api-binary` 通过。Admin 最小 49 通过 2 忽略、全功能 62 通过 3 忽略，`--final-checks`、前端类型及构建通过。文档首次浏览器检查等待导航超时，相同源码重跑两基址各 6948 个链接通过。日志 `target/tmp/admin-relations/{b102-*,queue102-*,combined102,pure102,db102-*,install102,dual102,ui102,docs102}.log`。未验移动实机、生产推送和公告派发。

## 2026-12-20 本人最近操作与多级菜单 {#personal-navigation}

- P05、U05、02.03，基线 `b1fb164cf` 开发，与 `a0e38c12a` 的构建守卫改动整合。核对 [Activitylog 的操作者条件](https://spatie.be/docs/laravel-activitylog/v4/basic-usage/logging-activity)、[菜单模型](https://github.com/z-song/laravel-admin/blob/master/src/Auth/Database/Menu.php)、[导航分组](https://filamentphp.com/docs/5.x/navigation/overview)和 [Menu](https://ant.design/components/menu/)。复用 Activitylog、后台中间件、`admin_menus.parent_id` 与前端现有组件。不新增表或依赖。迁移 `2026_12_20_000026_add_admin_menu_options` 增加可空的 `admin_menus.options`。
- `GET /me/activity` 与 `GET /audit` 共用时间、状态、事件和游标查询。前者限定登录人，拒绝 `actor`，提供按模块筛选和本人详情，不给全站审计权限。登录平台由客户端自报，日志仅存大类，未识别身份的登录失败沿用原有精简属性。菜单只接受资源键和至多四级目录路径，拒绝空名、重复和越界，上级缺失或成环返回 409；修改部分资源时保留其他路径的所有祖先。菜单图标、分语言标签、额外可见权限、隐藏与停用共用显示选项，目标接口照常鉴权。
- `cargo build --locked --features admin,blog,forum`，`tests/admin_databases.py --require-modules` 通过 SQLite、MySQL 和 PostgreSQL，核验撤权、操作人隔离、翻页、组合过滤、升级保留父子路径、重复迁移、非空选项回退拒绝、TrimStrings 规整后目录重名、旧快照、越界、局部修改和成环回滚。`tests/admin_install.py` 验证无全站审计权的成员、390 和 1440 宽度本人详情及后台菜单子目录。`tests/admin_relations.py --api-binary` 复查纯 API 与内置端。前端类型和打包、两基址文档各 6948 链接、守卫 `--package openrust-admin` 全功能 62 通过 3 忽略、最小 49 通过 2 忽略，`--final-checks` 通过。日志在 `target/tmp/admin-relations/{b101-*,combined101,pure101,db101-*,install101,dual101,ui101,docs101}.log`。未验真实设备，外链、命名路由与更多自定义节点继续跟踪。

## 2026-12-20 独立工具表单、时区与批次通知 {#tool-notices}

- 03.02、04.03、P07，基线 `4459a9b9f`。参考 [Filament 自定义页面](https://filamentphp.com/docs/5.x/navigation/custom-pages)、[表单组件](https://github.com/z-song/laravel-admin/blob/master/src/Widgets/Form.php)、[数据库通知](https://filamentphp.com/docs/5.x/notifications/database-notifications)和[框架的通知契约](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/notifications/src/notification.rs)。公开的 `Page::FORM` 复用动作的输入、校验器和页面区块。只读页面无提交接口。工具需查看及独立提交权，不建模型、表或新鉴权机制。
- 从简中文档原样提取独立工具示例。`tests/admin_typed.py --prepare` 后 `cargo build --locked --features admin,blog,forum`，`tests/admin_typed.py <制品> <驱动> --typescript` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证 390px、条件必填、输入保留、非法键、页面开启后撤权、恢复、OpenAPI 3.1、独立类型化客户端。浏览器原生 Temporal 在纽约跳时拒绝、重复时刻双偏移选择，与上海、奥克兰相同 UTC 秒往返。未提供 Temporal 的环境仍可直接输入 UTC，未测真实系统输入法。
- 修复通知后重编的制品 `--batches` 实测三库的 database 队列及 SQLite 搭配 `--redis` 隔离容器。独立 Worker 在框架批次终态回调内通知提交者，成功、失败、页面重载、收件人隔离、重复提交同一版本时拒绝过期写入、全部已读及 SQLite 插入通知失败后业务不重做。首次 PostgreSQL 消息列表报 500。`created_at` 是时间戳，`try_get::<String>` 仅接受文字列。改为经框架 `Value` 按驱动解码，三库对每条通知解析时间。只保存结果和批次编号，不发送外部消息。通知失败由框架记录，未验手动取消、强杀或主动补发。
- 还原后重新构建 UI 与纯 API，三库 `tests/admin_databases.py --require-modules`，SQLite `tests/admin_install.py` 和 `tests/admin_relations.py --api-binary`。守卫 `--package openrust-admin` 全功能 62 通过 3 忽略，最小 49 通过 2 忽略，`--final-checks`、前端类型与构建、文档两基址各 6948 链接通过。首次纯 API 构建触及 32 GB 停线，守卫持锁清理 60658855936 字节，受影响的安装、三库与纯 API 构建重新执行。日志 `target/tmp/admin-relations/{b98-*,fixture98b,retry98-*,typed98-*,combined98,pure98,db98-*,install98,dual98,ui98,docs98}.log`。

## 2026-12-20 Shop 商品与两种宿主的消费者验收 {#shop-clients}

- API.01、03～05，基线 `873d42181`，仅扩充隔离测试及实际消费示例。商品属于本次生成的 Shop 夹具，未向默认应用添加示例业务。商品和文章共享 `tests/admin_typescript.py`、`tests/fixtures/admin/session.mts`，使用 `admin:openapi`、`openapi-typescript`、严格 `tsc`、`openapi-fetch` 和 Node。设置 `ADMIN_CLIENT_DIR` 指向项目验收目录下已安装这些工具的客户端目录。
- `tests/admin_modules.py <完整制品> --compile --typescript` 在一次性 SQLite 宿主从 `make:module` 开始生成、安装、迁移、定制并重编 Shop，预览和冲突拒绝不覆盖定制。使用 `sort_key`、`removed_at`、非标准父键和销售者列，覆盖库存展示与原值、跨模块标签、图片、目录排序、规格、软删除、历史、恢复和永久删除。保留默认拒绝的审核动作，新增需要库存参数的盘点动作。浏览器创建商品及规格，另一进程生成类型化客户端修改规格与库存，页面读回；外部客户端独立验证版本冲突、参数错误、恢复前后编号和完整 CRUD。Shop 两进程均启用 UI，仅外部客户端不依赖 UI。
- `tests/admin_relations.py <完整制品> --api-binary <纯 API 制品>` 再验文章与论坛双端读写。新增 `tests/admin_consumer_modes.py <完整制品> <纯 API 制品> <驱动>` 对照文章分页、校验错误、跨账号访问、动作、撤权、冲突和操作历史。业务完成后独立比对文章与主题的可选 Schema 版本和内容。SQLite、隔离 MySQL 8.4.13、PostgreSQL 18.7 均通过。两制品分别用 `--features admin,blog,forum` 和 `--features blog,forum`。
- 首次触及 32 GB 停线，守卫持锁释放 58,146,623,488 字节。重跑发现独立编辑页跳转后无法回取浏览器响应体，保留 201 检查并从授权列表校验标题和库存后取得编号。守卫 `--final-checks` 和上述验收最终退出 0。日志 `target/tmp/admin-relations/{b95-strict,dual95,shop95,parity95-*}.log`。本批未验跨域、令牌或外部生产站点。

## 2026-12-20 记录操作历史与同级树排序 {#record-history}

- 03.01、03.03，基线 `d9ef5c43f`。复用 Activitylog 审计、Gate、资源投影、现有拖动组件与写入事务。`?blocks=1` 在记录可读且具有 `admin.audit.view` 时按资源和主键查最近 20 条关联操作。只投影编号、事件、操作者、时间、状态和动作，不回传原始参数或其他目标。202 仅表示受理。已有审计记录不回填关联。
- `Tree::new(...).sortable("position")` 使用专用顺序列，需版本列。既有博客部署执行 `./artisan module:migrate Blog --force`，新增 `2026_12_20_010008_add_blog_category_position`。同一上级最多 100 个可见节点，需整组可更新。服务端在事务内复查主键集合、对应版本和权限，按顺序更新并执行钩子。默认按顺序、编号排序；不跨父级移动。
- 守卫下 `cargo build --locked --features admin,blog,forum` 后 `tests/admin_databases.py --require-modules` 在 SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 验证历史拒绝越权、错误尝试不记入成功操作、两进程并发排序一胜一冲突、撤权、伪造键、重复、缺项、版本冲突与新增同级项。`tests/admin_typed.py --prepare` 的独立制品另跑三库常规回归及 `--batches`，独立 Worker 复核 202、失败回滚、撤权和重放。MySQL 和 PostgreSQL 使用对应 `tests/*_acceptance.py --`。
- SQLite `tests/admin_install.py` 及 `tests/admin_relations.py --api-binary` 包含重编后的内置界面、纯 API、浏览器指针拖动、刷新、按钮调整与取消、操作历史和业务时间线、TypeScript。包全功能 62 通过 3 忽略，最小 49 通过 2 忽略。首次检查发现查询可变性和 OpenAPI 字段可见性错误，修复后 `--final-checks`、前端类型与构建、三语文档两基址通过。拖动初测受弹窗进场缩放和拖动结束的合成点击保护影响。等待进场完成并模拟移至按钮后再提交，保留顺序和持久化断言。最终命令退出 0，日志 `target/tmp/admin-relations/{b94-*,fixture94,queue94-*,typed94-*,combined94,pure94,db94-*,install94,dual94,ui94,docs94}.log`。
- 未测物理触屏与大规模审计检索。未操作已有业务数据库。

## 2026-12-20 列表与详情的显示钩子 {#resource-display}

- 03.01，基线 `06cffdfa8`。参考 [Filament 列格式化](https://filamentphp.com/docs/5.x/tables/columns/text) 和 [Grid 列回调](https://github.com/z-song/laravel-admin/blob/master/src/Grid/Column.php)。`Resource::display(&Field, &serde_json::Value) -> Option<String>` 在服务器完成当前用户的列投影和关联解析之后执行。只传单个可读非空值，`None` 沿用默认格式。响应保留原值，只读 `$display` 供前端按纯文本呈现，排序、过滤、编辑和 Excel 导出继续读取原值。
- 守卫下执行 `tests/admin_typed.py --prepare`、`cargo build --locked --features admin,blog,forum`、`tests/admin_typed.py <制品> <驱动>`。SQLite 直跑，MySQL 8.4.13 和 PostgreSQL 18.7 通过 `tests/mysql_acceptance.py --` 和 `tests/postgres_acceptance.py --`。检查列表和详情的 OpenAPI、展示值与原始件数并存、提交展示字段 422、标记按文本输出、表单回填整数、零值渲染及撤权后敏感字段的展示值也不可读。
- 在移除测试资源定制后重新构建两种应用。`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 双进程与 TypeScript、`tests/admin_install.py` SQLite 安装与浏览器通过。包测试全功能 62 通过 3 忽略、最小 49 通过 2 忽略。全仓 `--final-checks`、前端类型和构建、三语文档两基址各 6945 条链接通过。最终命令退出 0，日志 `target/tmp/admin-relations/{b92-*,fixture92,typed92-*,combined92,pure92,db92-*,install92,dual92,ui92,docs92}.log`。
- 不支持返回任意 HTML。未评估第三方回调内自行访问外部服务的成本。

## 2026-12-20 受限富文本 {#rich-text}

- 03.02，基线 `2f7e8f8b4`。对照 [Quill Delta](https://quilljs.com/docs/delta)、[Quill](https://github.com/slab/quill) 与 [Tiptap 文档存储](https://tiptap.dev/docs/editor/core-concepts/persistence)。`Field::rich_text()` 选用 Quill 2.0.3 核心和四个行内格式。使用 text 列保存完整 Delta 的 JSON 字符串。禁止未知属性、增量操作、嵌入对象、空白文档和带格式的换行，最多 65,535 UTF-8 字节、1,024 个操作。仅接收纯文本粘贴，详情由 React 输出文本。
- 经守卫执行 `tests/admin_typed.py --prepare`、`cargo build --locked --features admin,blog,forum`、`tests/admin_typed.py <制品> <驱动>`。SQLite 直跑，MySQL 8.4.13、PostgreSQL 18.7 分别经 `tests/mysql_acceptance.py --` 和 `tests/postgres_acceptance.py --`。HTTP 验证 OpenAPI、正常读写、重复键、数组伪造对象、超出字节和操作数限制、非法格式返回 422 且原值不变、置空。Chromium 390 像素验证首页不加载编辑器、按钮加粗、粘贴 HTML 只插入纯文本、创建、再次编辑、详情无图片执行。首次新增写入使原测试版本号提前增加，调整用例顺序后保留原断言，三库均通过。
- 还原夹具后守卫触发 32 GB 停线，持锁释放 63,847,915,520 字节。核对源码后重跑 UI 制品和 `--features blog,forum` 独立 API。`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 双进程与 TypeScript、`tests/admin_install.py` SQLite 安装浏览器通过。包测试全功能 62 通过 3 忽略、最小 49 通过 2 忽略。全仓 `--final-checks`、前端类型与构建、三语文档两基址各 6945 条链接通过。最终命令退出 0，日志 `target/tmp/admin-relations/{b91-*,fixture91,typed91-*,combined91,pure91,db91-*,install91,dual91,npm91,ui91,docs91}.log`。
- 编辑器脚本 gzip 47.15 kB，样式 gzip 1.71 kB，许可收录于 `THIRD_PARTY_LICENSES.json`。npm 提示经 quill-delta 引入的 lodash.isequal 4.5.0 已弃用，未替换上游内部依赖。未测原生手机、系统输入法和超长文档交互性能。原文章 Markdown 字段保持原样。

## 2026-12-20 远程选择器联动 {#dependent-options}

- 04.02，基线 `5d438ea04`。参考 [Form 依赖刷新](https://ant.design/components/form/) 和 [动态表单](https://filamentphp.com/docs/5.x/forms/overview)，复用资源授权、远程选项和写事务。`RelationSelect::depends_on("category_id","parent_id")` 只允许已登记的上级单选与候选的公开整数列。OpenAPI 描述必传的 `source` 与 `x-admin-depends-on`。表单变更上级时清空下级并重建候选控件。
- 经构建守卫在隔离源码执行 `tests/admin_typed.py --prepare`、`cargo build --locked --features admin,blog,forum`、`tests/admin_typed.py <制品> <驱动> --dependent`。SQLite 直跑，MySQL 8.4.13 和 PostgreSQL 18.7 分别经 `tests/mysql_acceptance.py --` 和 `tests/postgres_acceptance.py --`。核对缺少上级、跨父级按编号查找、提交不匹配组合、单侧 PATCH 与清空下级，390 像素 Chromium 完成切换、重载与保存。三库再跑不带 `--dependent` 的表单回归。
- 还原临时夹具后重新构建 UI 与 `--features blog,forum` 纯 API。`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 双进程和 TypeScript、`tests/admin_install.py` SQLite 均通过。包测试全功能 62 通过 3 忽略，最小 49 通过 2 忽略。全仓 `--final-checks`、前端类型与构建、文档两基址各 6945 条链接通过。命令退出 0，日志 `target/tmp/admin-relations/{b90-*,fixture90,depends90-*,typed90-*,combined90,pure90,db90-*,install90,dual90,ui90,docs90}.log`。
- 当前为一级联动，下级不提供独立列表筛选。未验证多级联动、跨组织授权或原生手机浏览器。

## 2026-12-20 批量动作异步执行与回执 {#action-batches}

- 04.03，基线 `ee94a7e22`。对照固定版 [batch.rs](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/batch.rs)、[队列测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/queue_batches.rs) 和 [队列文档](https://laravel.com/rust/docs/queues)。Admin 的资源动作是本项目扩展，使用现有 `Bus::batch`、`Queue`、`Gate` 和同一资源事务。每批一个任务，最多 100 条记录，不建新表。只有具备版本列且显式登记 `QUEUED_ACTIONS` 的批量动作提供入口，不支持 `EDIT_ACTIONS`。页面保留同步入口。
- 在隔离源码运行 `tests/admin_typed.py --prepare`，以 `cargo build --locked --features admin,blog,forum` 编译文章批量标注夹具。`tests/admin_typed.py <制品> <驱动> --batches` 分别用 SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 的 database 队列及独立 `artisan queue:work database --queue=default --stop-when-empty --tries=1 --memory=256`。SQLite 另加 `redis` feature 及 `--redis`，通过一次性 Redis 容器重复 Worker 验收。同步队列拒绝 503，缺版本和无效参数 422，过期 409，其他管理员查询或提交他人记录 404。入队后撤权、停用、第二条回调否决、改动版本及同版本重复提交分别验证。预期失败的任务记录失败，整批无部分更新，同版本双提交只落一次。浏览器在三种数据库队列中实测 202、等待、失败、完成与读回，查询失败重试只读状态。
- 三库还执行不带 `--batches` 的表单与同步动作回归。还原夹具后重新构建完整 UI 与 `--features blog,forum` 纯 API，`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 双进程与 TypeScript、`tests/admin_install.py` SQLite 通过。包测试全功能 62 通过 3 忽略、最小 49 通过 2 忽略。首次格式检查发现 OpenAPI 一处换行，修正后全仓 `--final-checks`、前端类型及构建、文档两基址各 6945 条链接通过。最终命令均退出 0，日志 `target/tmp/admin-relations/{b89-*,fixture89,redis89,queue89-*,typed89-*,combined89,pure89,db89-*,install89,dual89,ui89,docs89}.log`。
- 版本保护数据库内提交，不承诺外部副作用只发生一次。未测进程强杀、网络分区、手工取消和跨集群容灾。当前为页内回执，持久通知与分批导入另验。

## 2026-12-20 列表私有缩略图 {#grid-thumbnail}

- 03.01、04.02，基线 `e58a357bf`。参考 [Filament 图片列](https://filamentphp.com/docs/5.x/tables/columns/image)和 [Ant Design Image](https://ant.design/components/image/)，`RelationSelect::media(..., MediaKind::Image, 1).thumbnail()` 复用单图或头像的私有权限、引用表和预览入口。普通列表与回收站返回可见编号，单页每列按引用、本人可见图片两步取数，无引用时省略第二步。类型不符、他人的图片或无权时省略字段。附件、树表、多选禁止登记此选项。未增加依赖或迁移。
- `tests/admin_databases.py --require-modules` 隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 实测换图、修改文件归属和类型、运行中撤权。`tests/admin_relations.py --api-binary` 验浏览器缩略图解码、详情下载字节、普通及回收站 OpenAPI、独立 TypeScript 读写。`tests/admin_profile.py --binary <UI> --probe <探针>` 使用[隔离计数方法](#page-baseline)。100 篇文章各关联不同图片，分页 1、20、100 行各六轮，列表始终 8 条 SQL，论坛始终 6 条。计数不含浏览器逐图请求。探针仅造引用和文件元数据，实际图片由前述上传测试验证。
- 两制品均经 `cargo build --locked` 分别开启 `admin,blog,forum` 和 `blog,forum`。`tests/admin_install.py` SQLite、包测试（全功能 62 通过 3 忽略、最小 49 通过 2 忽略）、全仓 `--final-checks`、前端类型与构建、三语文档两基址各 6942 条链接检查通过。退出码均 0，日志 `target/tmp/admin-relations/{b88-*,combined88,pure88,db88-*,install88,dual88,probe88,profile88,ui88,docs88}.log`。未测真实 CDN、其他浏览器和线上负载。

## 2026-12-20 创建时的固定隐藏字段 {#hidden-field}

- 03.02，基线 `e0484931d`。`Field::hidden("backoffice")` 在主表新增时由服务端写入固定的公开标记。表单仅新增时注册隐藏输入，OpenAPI 仅在新增请求中给出 `const` 和 `default`，列表与详情都不回传。拒绝冲突值及任意 PATCH 修改。元数据公开，不能用作鉴权、密钥或记录归属。`FieldControl` 穷举匹配需要补 `Hidden` 分支。
- `admin-relations` 隔离快照执行 `tests/admin_typed.py --prepare`、`cargo build --locked --features admin,blog,forum` 与 `tests/admin_typed.py <制品> <驱动>`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别验证省略时填充、篡改与同值 PATCH 拒绝。Chromium 验证实际隐藏控件、请求体、存储值，直接把记录来源改成 `external` 后编辑其他字段，查询确认保留该来源。
- 还原夹具再构建 UI 与 `--features blog,forum` 纯 API 制品。`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 双进程及 TypeScript、`tests/admin_install.py` SQLite 通过，全功能包测试 62 通过 3 忽略、最小包 49 通过 2 忽略。`--final-checks`、前端类型与构建、三语文档两基址各 6942 条链接检查通过。日志 `target/tmp/admin-relations/{b87-*,fixture87,typed87-*,combined87,pure87,db87-*,install87,dual87,ui87,docs87}.log`，上述命令退出 0。未验证其他浏览器、系统输入法和生产部署。

## 2026-12-20 只写业务密码 {#resource-password}

- 03.02，基线 `ad0a3200a`。参考 [Filament 表单](https://filamentphp.com/docs/5.x/forms/overview)与 [OWASP 密码存储指引](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)，复用后台密码策略及框架 `Hash`，限制输入为 72 字节。`Field::password()` 仅允许主表受保护的 `password` 文本字段。禁止列表、详情、操作参数、子表和表格导入，明文不进入通用钩子，OpenAPI 标记 `writeOnly`。`FieldControl` 穷举匹配需增加 `Password`。宿主用户修改密码与撤销会话仍使用专用接口。
- 守卫下隔离运行 `tests/admin_typed.py --prepare`、`cargo build --locked --features admin,blog,forum`、`tests/admin_typed.py <制品> <驱动>`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 均在真实 HTTP 与 Chromium 验证表单留空省略、显式空值及超限拒绝、同一密码不同哈希、编辑留空原哈希不变、撤权保护，并将业务表哈希写入夹具账号验证实际登录。
- 还原夹具后重编 UI 及 `--features blog,forum` 纯 API。`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 双进程及 TypeScript、`tests/admin_install.py` SQLite 会话与队列通过。包测试全功能 62 通过 3 忽略、最小 49 通过 2 忽略，全仓 `--final-checks`、前端类型及构建、三语文档两基址各 6942 条链接检查通过。日志 `target/tmp/admin-relations/{b86-*,fixture86,typed86-*,combined86,pure86,db86-*,install86,dual86,ui86,docs86}.log`，上述命令均退出 0。未验证系统密码管理器、其他浏览器、Windows 或线上部署。

## 2026-12-20 资源操作钩子、时段与授权表单 {#action-lifecycle}

- 03.02、04.03，基线 `903b4db29`。记录锁、操作状态与版本检查完成后，按主键顺序调用 `Resource::before_action`。全部允许后逐条执行处理器及事务内 `after_write`，最外层提交才派发 `after_commit`。博客恢复由原服务记录来源版本，跳过重复修订。自定义资源若已在动作内做相同处理，应按 `Operation::Action` 区分，事务外操作不能由数据库回滚。
- 对照固定版日期规则、[浏览器时间输入](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/input/time)和 [Ant Design Cascader](https://ant.design/components/cascader/)。纯时刻按同日比较，沿用秒精度格式和局部更新锁内快照。`Field::region` 限定末级代码，复用选项树，应用负责数据来源、许可和更新。未引入[停止更新的区划数据](https://github.com/modood/Administrative-divisions-of-China)。
- `Field::mobile` 沿用账号的数字长度，`Field::id_card` 校验 [GB 11643 数字与校验位](https://zjw.beijing.gov.cn/Portals/0/zhuanti/fazhan/%E8%BA%AB%E4%BB%BD%E8%AF%81GB11643-1999.pdf)。`FieldControl` 新增 `Mobile`、`IdCard`、`Region`，穷举匹配需补分支。使用合成号码检查授权表单、详情和撤权。未接入实名、号码归属、行政区划核验或自动存储加密。
- `admin-relations` 守卫在隔离快照执行 `tests/admin_typed.py --prepare`、`cargo build --locked --features admin,blog,forum` 和 `tests/admin_typed.py <制品> <驱动>`。SQLite、隔离 MySQL 8.4.13 及 PostgreSQL 18.7 实测逆序、零点、单端 PATCH、不同子行、选项父级与末级筛选、无权写入、证件日期与校验位、Chromium 新增和编辑。批量恢复第二条失败，首条修订与版本一起回滚。
- 还原业务夹具后重新构建 UI 版与 `--features blog,forum` 纯 API 版。`tests/admin_databases.py --require-modules` 三库、`tests/admin_relations.py --api-binary` 两个进程和 TypeScript、`tests/admin_install.py` SQLite 数据库会话与队列、`openrust-admin` 全功能 62 通过 3 忽略、最小模式 49 通过 2 忽略、全仓 `--final-checks`、前端类型及构建、三语文档两基址各 6942 条链接检查。首次编译的 `end_rule` 可见性错误限定在资源父模块内修正，重跑通过。日志 `target/tmp/admin-relations/{b85-*,fixture85,typed85-*,combined85,pure85,db85-*,install85,dual85,ui84,docs84}.log`。未覆盖其他浏览器、Windows 和生产部署。

## 2026-12-20 自定义分类树与本地生成预览 {#shop-generator}

- 基线 `ce0bafd7c`。04.02、05.01～02、T01。参照 [Blueprint](https://github.com/laravel-shift/blueprint) 和 [Filament 资源生成](https://filamentphp.com/docs/4.x/resources/overview)。复用模型元数据、资源 CLI 和现有模块注册机制。`APP_ENV=local` 且有 `admin.generator.view` 才可见，`POST /dashboard/generator` 只允许固定的预览命令。服务器不在线写入源码，冲突只报告首个不同的行号。下载候选文件后须审查数据范围、授权、注册和重编。
- `tests/admin_modules.py <制品> --compile` 在隔离 SQLite 编译 Shop（候选树 `8dd34487e`，包含源码、资源与测试），实测 `shop_catalog` 使用 `seller_id`、`above` 和 `collection_id`，验证分支候选、越权与循环拒绝、引用冲突及关联筛选。对照模块 CLI 和 HTTP 候选路径与正文，复跑商品、规格、跨模块标签、媒体和库存。
- `tests/admin_generator_keys.py` 在 SQLite、MySQL 和 PostgreSQL 隔离库校验结构化输出与不支持的键。`tests/admin_generate.py` 在干净应用生成并定制资源，编译 Admin、纯 API、停用三种模式，验证受限字段、无写入、撤权、生产端拒绝及独立 TypeScript 消费。第一次隔离前端构建遗漏新 `pages.json`，Chromium 显示无权访问。同步目录重编后，视口刚切换时仍读到桌面侧栏的过渡宽度，改为等待布局完成并保留宽度断言，复验字段排除、命令复制、手机宽度和下载字节。
- 守卫执行 `cargo build --locked --features admin,blog,forum`、`tests/admin_install.py`（SQLite、数据库会话及队列、浏览器）、前端构建、`openrust-admin` 全功能 62 通过 3 忽略、最小模式 49 通过 2 忽略、全仓 `--final-checks` 和三语文档构建（两基址各 6942 条链接）。重编与首次全仓严格检查分别触发 32 GB 停线，守卫持锁清理后复跑对应步骤。参见 `stop79.log`、`stopStrict79.log`。日志 `target/tmp/admin-relations/{combined79,generated79c,keys79-*,shop79,b79-*,install79,ui79,docs79}.log`。Shop 定制及浏览器只验 SQLite，未验其他浏览器和平台。

## 2026-12-20 动态文本数组 {#repeater}

- 03.02 基线 `ed54e998b`。参照 [Filament 单字段重复项](https://filamentphp.com/docs/4.x/forms/repeater) 与 [Ant Design Form](https://ant.design/components/form/)，`Field::repeater(2)` 沿用有序数组的权限、写入、JSON 列转换和展示。新增 `FieldControl::Repeater`，外部穷举匹配需补分支。每行 1 至 500 个字符。多列关联继续用 `HAS_MANY`。
- `admin-relations` 守卫在独立快照内执行 `tests/admin_typed.py --prepare` 和 `cargo build --locked --features admin,blog,forum`，`tests/admin_typed.py <制品> <驱动>`（MySQL、PostgreSQL 走各自隔离入口）在 SQLite、MySQL、PostgreSQL 均退出 0。实际 OpenAPI 和 HTTP 核对数量、类型、控制字符、空行、去空白后重复、500 字符边界及原版本不变。Chromium 手机宽度新增、键盘上移、重复提交 422 保留输入和标记、保存、重开、下移、移除与详情顺序通过。未跑其他浏览器。
- 还原业务源码后重编，`tests/admin_install.py` 实测后台、博客和论坛，SQLite 数据库会话及队列通过。前端构建、全仓 `--final-checks`、`openrust-admin` 全功能 62 通过 3 忽略、最小模式 49 通过 2 忽略、三语文档两基址各 6942 条链接通过。日志 `target/tmp/admin-relations/{prep77,fixture77,combined77,typed77-*,b77-*,install77,ui77,docs77}.log`。

## 2026-12-20 私有媒体关联、回收与释放 {#resource-media}

- 03.02、03.03、04.02 基线 `9375e6dcc`。对照 [Filament 文件字段](https://filamentphp.com/docs/4.x/forms/file-upload)、[Spatie 媒体集合](https://spatie.be/docs/laravel-medialibrary/v11/working-with-media-collections/defining-media-collections)和 [Ant Design 图片](https://ant.design/components/image/)，复用媒体库、关联选择器和引用保护。`RelationSelect::media` 以本人媒体编号工作，`Link` 新增 `Media` 变体，外部穷举匹配需补分支。上传只进私有库，关联和版本同事务。无需新增表或文章列。保留头像与品牌引用的原有含义，公开品牌入口排除全部以 `@` 开头的内部引用。
- 守卫隔离构建 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum`。`tests/admin_databases.py --binary <制品> --driver <驱动> --require-modules` 在 SQLite、MySQL、PostgreSQL 均退出 0。两进程实际验证非本人、伪造编号、重复、数量和类型拒绝，权限收回后候选和写入 403、读取隐藏。公开地址 404，冲突版本不覆盖，写历史失败整单回滚，软删及还原保留引用，永久删除只解除关联。搭配 `tests/admin_relations.py <完整制品> --api-binary <纯 API 制品>` 在 Chromium 上传、选用、重载详情、解码缩略图、下载比对原字节、验证四档布局与生成客户端。`tests/admin_install.py` 覆盖 SQLite 数据库会话和队列及两个模块。
- `tests/admin_modules.py <制品> --compile` 在隔离树 `9824365a7` 生成 Shop，SQLite 测多图、头像、跨模块标签、权限隔离、子表校验和删除保护，保留多态类型隔离。全仓 `--final-checks`、`openrust-admin` 全功能 62 通过 3 忽略、最小模式 49 通过 2 忽略，前端构建和三语文档两基址各 6942 条链接通过。日志 `target/tmp/admin-relations/{combined76,pure76,dual76,db76-*,b76-*,install76,shop76,ui76,docs76}.log`。首轮 `shop76-pressure.log` 磁盘停线退出 75，守卫持锁清理约 62.3 GB，在相同源码树重跑通过。未测外部对象存储和原生触屏，不含跨作者授权或向前台发布图片。

## 2026-12-20 详情投影与分区覆盖 {#detail-sections}

- 03.03 基线 `989b67813`。对照 [Filament 只读详情](https://filamentphp.com/docs/4.x/infolists/overview)，复用当前分区、投影与翻译规则。默认详情继承 `FORM_SECTIONS`，按可读而非可写字段裁剪。`DETAIL_SECTIONS` 可独立设置，`Some(&[])` 使用平铺布局。未分组字段、关联与主子表仍可访问，既有权限决定能读的内容。`PrivateArticles` 验证身份与状态字段受限时，移除空分区，混合分区只下发可见编号。
- `admin-relations` 在隔离源码执行 `cargo build --locked --features admin,blog,forum`、`cargo build --locked --features blog,forum`。`tests/admin_relations.py <完整制品> --api-binary <纯 API 制品>` 首轮详情断言复用了表单定位变量，后续论坛分隔线检查错误地限定在抽屉内。拆分测试变量后原断言全部通过，含窄屏详情重载、键盘展开折叠、正文保留、关联和版本、论坛表单、独立 TypeScript 客户端与真实 HTTP。`tests/admin_databases.py --binary <制品> --driver <驱动> --require-modules` 在隔离 SQLite、MySQL、PostgreSQL 全部退出 0。`tests/admin_install.py` 覆盖 SQLite、数据库队列和会话下两个业务模块的实际 HTTP 和浏览器。
- 全仓 `--final-checks`、`openrust-admin` 全功能 62 通过 3 忽略、最小模式 49 通过 2 忽略，前端构建及三语文档两基址各 6942 条链接通过。日志 `target/tmp/admin-relations/{combined75,pure75,dual75,db75-*,b75-*,install75,ui75,docs75}.log`。本批验证 Chromium 及生成客户端，未覆盖其他浏览器内核与原生触屏。

## 2026-12-20 逐列关键词组合和记录时间线 {#column-groups}

- 04.01、03.03 基线 `2f8770e10`。参考 [Filament 条件分组](https://filamentphp.com/docs/4.x/tables/filters/query-builder)与 [Ant Design Timeline](https://ant.design/components/timeline/)，沿用已有查询构造器、`record_blocks`、文章历史及授权。`match_mode=any` 将已授权的逐列关键词组合为一组 OR，其余范围仍全部生效。默认或 `all` 取交集。指定模式却没有条件、未知字段和无权字段均拒绝。新增 `Block::Timeline`，穷举匹配要补此分支。博客按当前文章所读版本倒序显示最近 20 项及恢复来源。历史内容和账号不随区块返回。
- 构建守卫 `admin-relations` 在隔离源执行 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum`。`tests/admin_databases.py --binary <制品> --driver <驱动> --require-modules` 使用 SQLite、MySQL、PostgreSQL 夹具，退出均 0，验证按列并集与交集、全局关键词、ID 区间、跨作者隔离、计数、回收站、导出及时间线恢复顺序。另以受限摘要夹具在 SQLite 跑 `--protected-summary`，验证撤权后并集也不能搜索该列。
- `tests/admin_relations.py <完整制品> --api-binary <纯 API 制品>` 初次在默认文章列表查找批量勾选超时。该资源没有批量动作，勾选断言移入真实开放批量恢复的 `tests/admin_typed.py --prepare` 隔离应用。SQLite 中改变模式后旧选择清空，批量恢复和失败回滚仍通过。标准骨架复跑退出 0，含浏览器保存及重新载入并集、返回交集、详情时间线和四宽度主子表，独立 OpenAPI 生成的 TypeScript 客户端类型检查与真实 HTTP 请求通过。`tests/admin_install.py --module blog --module forum --browser --create-admin --database-sessions --database-queue` 在 SQLite 验过恢复草稿后的版本来源和编辑。
- `openrust-admin` 全功能 62 通过 3 忽略，最小模式 49 通过 2 忽略。全仓 `--final-checks`、前端类型检查与构建、三语文档构建和两个基址各 6942 条链接通过。日志 `target/tmp/admin-relations/{b74-*,combined74,pure74,db74-*,dual74,typed74-sqlite,restricted74-sqlite,install74,ui74,docs74}.log`。仅组合逐列关键词，未开放任意查询表达式。此次没有把草稿历史等同于操作审计。

## 2026-12-20 固定树选、级联、图标与穿梭框 {#option-hierarchy}

- 03.02 基线 `90359d1f9`。按 [TreeSelect](https://ant.design/components/tree-select/)、[Cascader](https://ant.design/components/cascader/)、[Transfer](https://ant.design/components/transfer/) 和 [Select](https://ant.design/components/select/) 的交互，用现有组件和工作区图标实现。`tree_select`、`cascader` 采用子键和父键，注册拒绝不存在的节点、自指、重复父级、环和深度超过 32 的路径。允许选任一层，写入单键。`icon_picker` 按名称搜索并保存选项键，未映射图标用通用符号。`transfer` 和固定多选共用有序数组、数量及唯一性校验。`FieldControl` 增加四种变体，穷举匹配的开发者需补齐分支。
- `admin-relations` 在隔离源码跑 `tests/admin_typed.py --prepare` 后 `cargo build --locked --features admin,blog,forum`。`admin-rel-dbs` 用 SQLite 临时库、`mysql_acceptance.py` 和 `postgres_acceptance.py` 分别跑 `tests/admin_typed.py <制品> <驱动>`。首轮误点隐藏的清空按钮，改为选择可用且可见的移动按钮。复查补齐穿梭框必填的数组规则。新必填规则使安装夹具的第一篇文章返回 422，在测试助手提供可选的模块初始字段并补上合法格式，保留空数组 422 的检查。三库退出 0，含 OpenAPI、非法值 422、版本不变、390 像素 Chromium 创建与编辑、树选搜索和重开、杭州回选浙江、图标搜索和清空、穿梭框必填及上限、移出一项后回读。
- 移除隔离字段后重编 `admin,blog,forum` 和 `blog,forum`。`tests/admin_relations.py <完整制品> --api-binary <纯 API 制品>` 覆盖跨进程写入和浏览器读回、四宽度主子表以及关联回归。`tests/admin_install.py` 搭配 SQLite、数据库会话与队列、博客和论坛通过。`openrust-admin` 全功能 62 通过 3 忽略，最小模式 49 通过 2 忽略。全仓 `--final-checks`、前端类型检查和嵌入构建、三语构建和双基址各 6942 条链接通过。
- 详见 `target/tmp/admin-relations/{ui73,fixture73,typed73-*,combined73,pure73,dual73,install73,b73-*,docs73}.log`。固定树不引用动态字典，权限关联仍用 `RelationSelect`。未验系统输入法和真实手机，未增加第三方包，构建仍有大分块提示。

## 2026-12-20 分类树与标签关联筛选 {#relation-filters}

- 04.01、04.02 基线 `60c0d2c83`。对照 [Filament 关联筛选](https://filamentphp.com/docs/4.x/tables/filters/select#relationship-select-filters)、[Ant Design Select](https://ant.design/components/select/)，复用现有 `RelationSelect`、目标资源 `scope` 和 `where_in_sub`。非树表显式调用 `.filterable()`。博客可按直属分类和所含标签同时筛选，目标范围保留在 SQL 内，计数、回收站和 Excel 共用条件。业务范围先整体分组，避免 OR 第一支绕过搜索。缺少目标列表权或关联读取权时拒绝旧筛选条件，授权范围内找不到目标则为空。
- `admin-relations` 以 `cargo build --locked --features admin,blog,forum` 重编。首次触及磁盘停线，守卫清理后复跑退出 0。`admin-rel-dbs` 在隔离 SQLite、MySQL、PostgreSQL 跑 `tests/admin_databases.py --binary <制品> --driver <驱动> --require-modules`。首次发现裸加号解码为空格，框架修剪首尾空白。改用 `%2B` 断言字面加号拒绝，并单独覆盖空白。三库均退出 0，按编号恢复、非法条件、只读候选、写入 403、跨进程撤权、目标归属改变、列表／回收站与导出范围通过。
- 前端首次使用旧版组件回调，按已安装 ProComponents 3.0.0 的 `formItemRender` 修正。`tsc --noEmit`、`vp build`、`tests/admin_relations.py` 四宽度浏览器回归、OpenAPI 生成的独立 TypeScript 严格检查与 `tests/admin_relations_client.mts` HTTP 请求通过，验证三级分类和标签、刷新恢复名称、解绑后不匹配。另以 `cargo build --locked --features blog,forum` 重编纯 API，`tests/admin_relations.py <完整制品> --api-binary <纯 API 制品>` 在另一进程修改两种资源，验证旧版本拒绝、解绑一篇后仅剩另一篇匹配、内置页面读回及纯 API 资产 404。`tests/admin_install.py` 在 SQLite、数据库队列和会话模式回归通过。
- `openrust-admin` 全功能 62 通过 3 忽略，最小模式 49 通过 2 忽略。含 `list_filters_constrain_both_branches_of_a_resource_scope`。全仓 `--final-checks` 格式与严格 Clippy、三语构建和双基址各 6942 条链接通过。日志 `target/tmp/admin-relations/{combined71,db71-*,ts71,pure71,dual71,browser71,install71,ui71,docs71,b71-*}.log`。每个关联按一个目标筛选，不含后代聚合、多选并集或跨库查询。

## 2026-12-20 生成资源的搜索列 {#generated-search}

- 05.01 基线 `a8130ffc5`。对照 [Filament 从数据库列生成资源](https://filamentphp.com/docs/4.x/resources/overview#automatically-generating-forms-and-tables)、[Blueprint](https://github.com/laravel-shift/blueprint) 和本仓 Schema、`model:show`、`Resource::SEARCH`。`make:admin-resource --generate` 在最终文本字段中按 title、name 选择默认列。`--search` 重复或逗号分隔显式覆盖，`--no-search` 关闭。默认拒绝的范围和文件保护不变。定制表格删列后须同步调整 `SEARCH`。
- `admin-relations` 在隔离源码运行 `cargo build --locked -p openrust --features admin-api`。`admin-rel-dbs` 使用隔离 SQLite、MySQL、PostgreSQL 运行 `tests/admin_generator_keys.py <制品> <驱动>`，均退出 0。自增单主键、默认 name、显式列和关闭预览通过。重复、密码、主键、未知列、与排除列或关闭开关冲突均被拒绝，未创建资源目录或改宿主声明。
- `admin-relations` 在 `generator70/admin-generator-host` 设置 `ADMIN_CLIENT_DIR` 执行 `tests/admin_generate.py`。另验隐藏、未声明、外键、空列名及缺少 `--generate` 被拒绝。生成 Article、Product，实际重编纯 API 与完整界面，两种模式下验证 CRUD、列交集、默认拒绝、定制冲突、四账号和审核动作。OpenAPI 生成独立 TypeScript、严格编译及 HTTP 调用两次通过。停用后重编并确认命令及路由撤下。
- Admin 全功能 61 通过 3 忽略，最小模式 48 通过 2 忽略。全仓 `--final-checks` 格式与严格 Clippy、三语文档和双基址各 6942 条锚点通过。见 `target/tmp/admin-relations/{combined70,db70-*,generated70,b70-*,docs70}.log`。生成后重编运行使用 SQLite。未验在线生成或跨连接模型。

## 2026-12-20 逐列关键词交集 {#individual-search}

- 04.01 基线 `7e31563b8`。核对 [Filament 逐列搜索](https://filamentphp.com/docs/4.x/tables/columns/overview#searching-individually)、[Ant Design Table](https://ant.design/components/table/) 和本仓 `Resource::SEARCH`、`where_like`。非树表在有多列可搜时提供分列输入。每个 `match[列]` 必须同时满足，叠加全局搜索、范围、权限和当前回收站状态。每列最多 512 字节，非法结构、超长和不可读列均为 422。沿用 LIKE 通配语义。
- 守卫 `admin-relations` 运行 `cargo build --locked --features admin,blog,forum`，`admin-rel-dbs` 通过 `tests/admin_databases.py --binary <制品> --driver <驱动> --require-modules` 在隔离 SQLite、MySQL、PostgreSQL 上验证两进程查询、分页计数、大小写、空集、回收站、Excel 及错误。另用 Blog 隔离副本声明 `PROTECTED_FIELDS` 含 summary，SQLite `--protected-summary` 首次触及磁盘停线，守卫清理后复跑退出 0，确认另一进程撤权后旧查询拒绝、恢复授权生效。已还原副本。
- `tests/admin_relations.py` 验证组合输入、刷新和清除及四宽度回归。`admin:openapi` 生成客户端，`tests/admin_relations_client.mts` 严格类型和实际请求通过。Admin 全功能 61 通过 3 忽略，最小模式 48 通过 2 忽略。全仓 `--final-checks` 格式和严格 Clippy、前端类型和打包、三语构建及双基址各 6942 条锚点均通过。见 `target/tmp/admin-relations/{combined69,db69-*,restricted69*,browser69,ts69,ui69,docs69,b69-*}.log`。本批未重跑整站安装，见[上一批](#edit-summary)。未覆盖任意条件嵌套。

## 2026-12-20 编辑只读摘要与动作参数保护 {#edit-summary}

- 03.02、03.03、04.03 基线 `5fdc583a6`。核对 [Filament 表单](https://filamentphp.com/docs/4.x/forms/overview)、[Ant Design Descriptions](https://ant.design/components/descriptions/) 及现有 `FieldAccess`、`detail()`、`form()`、字段授权回归。编辑复用当前账号实际可读的详情字段，排除可写列，只读值不绑定表单。作者和版本不随 PATCH 回填。服务端托管列仍由创建钩子赋值。动作参数独立登记到离开保护，保存成功清除标记，失败保留输入。
- 复用[三库临时夹具](#typed-editors)，`admin-relations` 编译 `cargo build --locked --features admin,blog,forum`，`admin-rel-dbs` 执行 `tests/admin_typed.py <制品> <驱动>`。首次 SQLite 发现确认框退场期间存在两个 dialog，改为等待确认框真正销毁再断言抽屉关闭。SQLite、MySQL、PostgreSQL 全部退出 0，390px 复验关闭、重开、联动验证、保存和批量失败回滚。
- 恢复模块重编。`tests/admin_relations.py` 验证作者可见、无输入控件、可写标题不重复、提交时仅用 versions 传版本，四宽度无横向溢出。未编辑动作直接退出，已改动取消放弃后保留输入，再确认放弃不产生版本，重开后保存通过。`tests/admin_install.py` SQLite、数据库队列与会话回归通过。`--package openrust-admin` 全功能 61 通过 3 忽略、最小模式 48 通过 2 忽略，`--final-checks` 全仓格式和严格 Clippy 通过。UI 类型检查和打包、三语文档和双基址各 6942 条锚点通过。见 `target/tmp/admin-relations/{typed68-*,modal68,linked68,combined68,browser68,install68,ui68,docs68,b68-*}.log`。未验系统强制关闭或真机浏览器。

## 2026-12-20 自由标签、固定多选与有序键值 {#collection-fields}

- 03.02 基线 `670c8f101`。参照 [Filament 标签](https://filamentphp.com/docs/4.x/forms/tags-input)、[键值](https://filamentphp.com/docs/4.x/forms/key-value) 与 [Ant Design Select](https://ant.design/components/select/)，复用框架 `Rule::list`、`max_items`、自定义验证、`TrimStrings` 和 `ConvertEmptyStringsToNull`。`Field::tags`、`multi_select`、`key_value` 使用数组，键值使用二元数组以便拒绝同名键。数据库文本列和 Excel 使用紧凑 JSON，资源创建、局部更新、子行和 OpenAPI 复用原入口，无新表。关联选择继续使用 `SELECTS`。
- [隔离流程](#typed-editors)以 `cargo build --locked --features admin,blog,forum` 编译，`admin-rel-dbs` 跑 `tests/admin_typed.py <制品> <驱动>`，三库均退出 0。首次发现请求默认去除两端空白、空串转空值。保留框架行为，复验去空白后重复拒绝、空值和空数组分别读回、键名 `__proto__` 作为普通数据、越限、非法项和选项拒绝。390px Chromium 实测主表标签和有序键值、子行固定多选，创建、刷新、移除与读回，导出中文及包含逗号的标签。
- 恢复模块重编，`tests/admin_relations.py` 四宽度、`tests/admin_install.py` SQLite 安装和 HTTP 通过。`--package openrust-admin` 全功能 61 通过 3 忽略、最小模式 48 通过 2 忽略。新增 Excel 回归核对后行格式或内容错误整批无写入、正确导入再导出和工作表无公式。`--final-checks` 全仓格式和严格 Clippy、前端类型检查和构建、三语文档和两基址各 6942 条锚点通过。见 `target/tmp/admin-relations/{typed67-*,trim67,blank67,linked67,combined67,browser67,install67,ui67,docs67,b67-*}.log`。未验真实移动设备或第三方 Excel 客户端。

## 2026-12-20 主表与子行的起止区间 {#linked-periods}

- 03.02 基线 `996beca11`。对照固定上游 `e67594d1f` 的 `docs/validation.md`、`crates/http/src/validation/rules.rs` 及 [Filament 跨字段验证](https://filamentphp.com/docs/4.x/forms/validation)、[Ant Design 日期区间](https://ant.design/components/date-picker/)。`Field::after_or_equal("starts_on")` 用现有 `Rule::after_or_equal` 校验同一表单或子行的日期、UTC 时间点。保留独立列名、两端原始输入以及可空终点。终点存在则必须有起点。拒绝递归、来源缺失、类型不一致和单独授权的起点。设置项允许单独更新，不提供成对声明。
- [隔离流程](#typed-editors)在 `admin-relations` 以 `cargo build --locked --features admin,blog,forum` 编译夹具，`admin-rel-dbs` 跑 `tests/admin_typed.py <制品> <驱动>`。SQLite、MySQL、PostgreSQL 各退出 0。真实 PATCH 只传一端，复用版本检查的锁内快照校验另一端。只填终点、倒序、保留终点清空起点、第二行差一秒都返回 422。检查失败前后的子行数量、日期和修订号，相等及两端逐次清除可保存。OpenAPI 主子字段标注 `x-admin-after-or-equal`。
- 390px Chromium 覆盖纽约、上海、奥克兰，更新起点改变终点下限，原值不被覆盖。纽约夏令时跳变日按 UTC 保留到秒。初跑单一 UTC 标签定位冲突，改为各自验证两端。恢复正式模块重编，`tests/admin_relations.py` 四宽度、`tests/admin_install.py`（参数同上批）通过。`--package openrust-admin` 全功能 60 通过 3 忽略、最小模式 48 通过 2 忽略，`--final-checks` 全仓格式及严格 Clippy 通过。UI 构建、三语内容、VitePress、两基址各 6942 条锚点通过。见 `target/tmp/admin-relations/{typed66-*,utc66,linked66,combined66,browser66,install66,ui66,docs66,b66-*}.log`。无日期的时刻仍为独立控件，未覆盖跨午夜班次或按用户时区预约。

## 2026-12-20 表单选色与品牌复用 {#color-input}

- 03.02 基线 `4e52e38c3`。核对 [Filament 颜色输入](https://filamentphp.com/docs/4.x/forms/color-picker)、[Ant Design ColorPicker](https://ant.design/components/color-picker/) 和固定上游 `e67594d1f` 的 `crates/http/src/validation/{rules,text}.rs`、`tests/validation_catalog.rs` 及 `docs/validation.md`。品牌设置沿用六位 RGB 约束，`Field::color()` 复用框架字符串、长度和十六进制规则，OpenAPI 同步。保留键盘手输、混合大小写和可空字段清除。
- [三库隔离源码流程](#typed-editors)通过。`admin-relations` 编译 `cargo build --locked --features admin,blog,forum`，`admin-rel-dbs` 调用 `tests/admin_typed.py <制品> <驱动>`。初测色相和整数滑块同时匹配测试定位，限定权重容器后重跑 SQLite、MySQL、PostgreSQL 均退出 0。390px Chromium 选色、输入、刷新读回、清空，拒绝短码、透明通道、缺前缀、非法字符和数字。
- 恢复正式模块重编。`tests/admin_relations.py` 四种宽度及 `tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue` 的品牌色修改、发布与恢复通过。`--package openrust-admin` 全功能 59 通过 3 忽略、最小模式 47 通过 2 忽略，`--final-checks` 格式和全仓严格 Clippy 通过。`admin-rel-ui` 类型检查及打包、`admin-modules-docs` 内容、构建和双基址各 6942 条锚点通过。见 `target/tmp/admin-relations/{typed65-*,slider65,linked65,combined65,browser65,install65,ui65,docs65,b65-*}.log`。未验系统取色器和真实移动设备。

## 2026-12-20 版本化列表开关 {#inline-switch}

- 03.01，代码基线 `8527da3f7`，`e1a3c1030` 仅更新 R1 记录。对照 [Filament 表格开关](https://filamentphp.com/docs/4.x/tables/columns/toggle) 和 [Ant Design Switch](https://ant.design/components/switch/)。显式将 `.checkbox()` 字段加入 `Resource::INLINE_EDIT` 后复用[原有授权、局部更新与版本入口](#inline-edit)。无新增路由或写权限。
- 复用[隔离博客及三库流程](#typed-editors)。`admin-relations` 编译 `cargo build --locked --features admin,blog,forum`，`admin-rel-dbs` 执行 `tests/admin_typed.py <制品> <驱动>`。SQLite、MySQL、PostgreSQL 全部退出 0。Chromium 点击加急开关，缺摘要 422，其他会话写入后旧版本 409，均保持原值。暂挂请求确认控件禁用且显示保存值，再放行、读回，用空格关掉。两次 PATCH 均只有字段和版本，最终版本 7，摘要未改。回收站和另一个只读账号均无开关，直接更新返回 403。正式博客不加测试字段。
- 恢复隔离模块后重编。`tests/admin_relations.py` 四种宽度，`tests/admin_navigation.py` 桌面和手机各 36 个入口。`--package openrust-admin` 全功能 59 通过 3 忽略、最小模式 47 通过 2 忽略，`--final-checks` 全仓格式和严格 Clippy 通过。`admin-rel-ui` 首次类型检查发现重复索引无法缩窄布尔类型，改用局部常量后打包通过。`admin-modules-docs` 内容、构建、双基址各 6942 条锚点通过。见 `target/tmp/admin-relations/{typed64-*,linked64,combined64,browser64,nav64,ui64,docs64,b64-*}.log`。未验真实手机或非 Chromium。

## 2026-12-20 R1 骨架与首装工程复核 {#r1-start}

- 基线 `8527da3f7`（程序源码同 `43c3006be`），隔离源码 `target/tmp/admin-relations/prepare45`，`python3 -B tests/build_guard.py --workflow admin-relations --source target/tmp/admin-relations/prepare45 -- python3 -B tests/admin_modes.py`，日志 `target/tmp/admin-relations/modes63.log`。macOS ARM、临时 SQLite、开发制品，沿用本批增量目录，210.61 秒，退出 0。
- 依次 `cargo build --locked -p openrust` 及对应 `--features`。默认应用无后台路由、命令与表，后台、JS 和会话接口均 404。`admin-api`、`blog`、`forum` 三次各自启用，能认证和查询，UI 与 JS 均 404，仅启用的业务模块有菜单、路由和表。`admin` 单开可访问界面和资源。最后在同一站点 `admin,blog,forum` → `admin` → `admin,blog,forum`，核对重复迁移不新增账本，模块停用后原表与正文保留，重启用后读回相同 ID、内容及博客修订。
- [模块结构](#module-layout)、[生成模板和保护](#component-generators)、[安装、停用和原位重装四组](#admin-reinstall)、[应用发布与覆盖](#admin-publish)及[空站首登和重启](#first-restart)沿用各自登记的候选版本。[主子表批次](#typed-editors)重验资料头像和设置，[最新外观批次](#account-appearance)重验首位管理员、站点品牌、改密、待办、重启与审计，以及管理员 36 个真实菜单，未发现预览入口。R1 骨架与新站首次使用工程检查通过。未覆盖完整产品页面清单、跨平台发布制品、R7 同一候选版本终验或用户现场签收。

## 2026-12-20 批量动作的自定义说明、参数与回滚 {#batch-edit-rollback}

- 04.03。基线 `43c3006be`，仅在 `tests/admin_typed.py --prepare` 的隔离博客将已有 `restore` 声明为 `Resource::BULK_ACTIONS`。正式模块的稿件恢复维持逐篇处理，未给作者额外授权。
- `admin-relations` 守卫下 `cargo build --locked --features admin,blog,forum`，沿用[三库命令](#temporal-controls)。`admin-rel-dbs` 分别使用临时 SQLite、MySQL、PostgreSQL，`python3 -B tests/admin_typed.py <制品> <驱动>` 全部退出 0，见 `target/tmp/admin-relations/{prepare62,linked62,typed62-*}.log`。构建和测试后从主仓还原隔离副本的三个博客夹具文件。实际变更只有 Python 用例和内部记录，复用[同版本两种包模式、格式、Clippy、三语构建与页面回归](#account-appearance)。
- 两篇草稿分别在版本 3 和 2。第二篇无法恢复到自身当前版本时返回 422，第一篇先执行的恢复与两个版本均回滚。第二篇版本过期返回 409，内容和版本仍未变。Chromium 从工具栏选择两条，检查自定义说明、默认参数、所有版本及响应 ID，恢复至版本 1 后两篇分别升至版本 4 和 3，选中状态清空。只验同步原子动作，未验异步作业反馈。

## 2026-12-20 共享浏览器的个人外观偏好 {#account-appearance}

- 01.03、P06，基线 `e197ce58a`。核对 [React 状态与渲染](https://react.dev/reference/react/useState)、[React-admin 用户偏好](https://marmelab.com/react-admin/Store.html)及本仓标签固定与布局。沿用 `usePreference`，以当前后台路径和已授权 `me.id` 限定主题、强调色、侧栏样式与折叠、布局、标签栏、面包屑。未确认身份不读写个人键，不将旧全局设置转给第一个登录者。恢复默认只移除本账号的外观覆盖。未实现跨设备同步。
- `admin-fresh-ui` 运行 `python3 -B tests/admin_layout.py --binary <制品>`。在同一浏览器先后登录管理员和作者，原制品复现作者错误沿用管理员深色主题。试验期间将额外登录混在首装站点触发限流，改用独立空站，保留登录限流与作者撤权断言。新增禁用存储时还复现账号加载完成前第一次切换丢失，调整偏好入口就绪时机。最终重编嵌入资源，Chromium 实测刷新、退出、作者默认、回来恢复管理员设置、两人分别重置、保留其他路径偏好、延迟 `me` 和禁用存储时页内切换。另一个空站的作者授权、撤权、品牌、密码、重启、待办与审计复验通过。
- `target/tmp/admin-relations/prepare45` 使用 `admin-relations` 守卫 `cargo build --locked --features admin,blog,forum`。`tests/admin_relations.py <制品>` 和 `tests/admin_navigation.py <制品>` 验证暗色编辑、标签页、36 个入口的 1440 站内切换和 390 直达。`--package openrust-admin` 全功能 59 通过 3 忽略，最小模式 47 通过 2 忽略。`--final-checks` 格式及全仓严格 Clippy、`admin-rel-ui` 前端检查构建、`admin-modules-docs` 三语构建与两基址各 6942 条锚点通过。日志 `target/tmp/admin-relations/{old61,probe61,plus61-first,layout61,combined61,browser61,nav61,b61-*,ui61,docs61}.log`。未实测多设备、两个实际挂载子路径、非 Chromium 与用户现场。

## 2026-12-20 主子表输入、联动评分及动作表单初值 {#typed-editors}

- `38da0d6f2` 上的 03.01～03.03、04.03。核对[固定版校验规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/rules.rs)、`tests/validation_catalog.rs`，参考 [Filament 代码编辑器](https://filamentphp.com/docs/4.x/forms/code-editor)、[Ant Design 表单初值](https://ant.design/components/form/)、[评分](https://ant.design/components/rate/)及 [JSON 数值精度](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/JSON/parse)。`openrust_admin::Field` 新增 `json()`、`code()`、`slider(-10,10)`、`rating()`。复用框架规则、原有字段投影及 Ant Design。前两种存储原始文本，后两种存储整数。`percent` 的进度条只用于展示，提交保留精确文本。
- 守卫 `admin-relations`，隔离源码 `target/tmp/admin-relations/prepare45` 运行 `tests/admin_typed.py --prepare`，`cargo build --locked --features admin,blog,forum`。首次触及 32 GB 停线，守卫持锁清理 65,501,003,776 字节，复核源码后重编。沿用[三库命令](#temporal-controls)运行 `tests/admin_typed.py <制品> <驱动>`，SQLite、MySQL、PostgreSQL 退出 0。真实 HTTP、OpenAPI 与 Chromium 验证滑块键盘选上限、精确输入 0、五星显示必填推荐理由、清空评分同时清空理由。非法类型、越界、伪造隐藏值或缺少理由均 422，版本不前进。JSON 错误拒绝，超出安全整数的 `900719925474099312345` 原文读回，小文档缩进，含 HTML 的代码不生成元素。
- 隔离博客的恢复草稿动作临时加参数，正式博客无此改动。初次打开与取消再打开均选中站内渠道，通知为 `false`，缺失来源版本返回 422。激活的必填理由由客户端拦截，隐藏后请求传 `null`。验证实际请求体、服务端联动和恢复后版本加一，无真实通知。该例为行级编辑动作，未单测批量动作附加参数。
- 恢复隔离博客三份源码并重编。`tests/admin_relations.py <制品>` 浏览器验证主子表联动、嵌套报错、排序、四种宽度与恢复草稿。`tests/admin_layout.py --binary <制品>` 验证首登、作者与只读角色、修改密码与品牌、重启后待办与审计。`tests/admin_navigation.py <制品>` 逐项验 36 个菜单的 1440 站内切换与 390 直达。`tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue` 验首装和数据库队列。以上均退出 0。未覆盖所有规划页面、其他浏览器和真实移动设备。
- `--package openrust-admin` 全功能 59 通过 3 忽略、最小模式 47 通过 2 忽略，`--final-checks` 格式与全仓严格 Clippy 通过。`admin-rel-ui` 类型与打包、`admin-modules-docs` 三语检查、构建与两个基址各 6942 条锚点通过。现有大包警告保留。见 `target/tmp/admin-relations/{ui60,docs60,stop60,linked60,typed60-*,combined60,browser60,layout60,nav60,install60,b60-*}.log`。

## 2026-12-20 生成资源前检查实际主键 {#generator-keys}

- 基线 `e65bb1bd7`。对照[固定版 Schema](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/schema.md)、`docs/models.md`、`crates/database/src/db/schema/sqlite.rs`、`tests/database_schema.rs` 及 [Filament 生成资源](https://filamentphp.com/docs/4.x/resources/overview)。改动前以 `base55-app` 对 `PRIMARY KEY(id,tenant)` 执行 `make:admin-resource User --generate --global --dry-run` 仍返回 0。统一用 `Schema::get_columns` 核对真实主键，任一 `--generate` 或 `--global` 都要求先迁移，单个自增整数 `id` 才允许继续。无这两项仍可离线生成拒绝访问的骨架。未自动推断业务归属、其他主键或跨库关系。
- `target/tmp/admin-relations/` 下 `prepare45` 使用 `admin-relations` 守卫编译 `cargo build --locked --features admin-api`，`admin-rel-dbs` 运行 `python3 -B tests/admin_generator_keys.py <制品> <驱动>`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 隔离空库均退出 0。每库的复合键、字符串主键和非自增大整数主键各验四组参数，均返回 1，未写目录、未改模块入口。合法主键预览及生成返回 0，密码列不输出。记录见 `old57.log`、`api57.log`、`keys57-*.log`。
- 隔离 `generator57/admin-generator-host` 设置 `ADMIN_CLIENT_DIR`，由 `admin-relations` 执行 `python3 -B target/tmp/admin-relations/generator57/admin-generator-host/tests/admin_generate.py`。实际生成 Article 与 Product，复核字段排除、预览与冲突保护，重编纯 API 和完整后台，SQLite HTTP 读写及独立 TypeScript 客户端通过，关闭后命令和路由退出。`--package openrust-admin` 全功能 59 通过 3 忽略、最小模式 47 通过 2 忽略，`--final-checks` 格式及严格 Clippy 通过。三语内容、VitePress、浏览器双基址各 6936 条链接通过，见 `generated57.log`、`b57-*.log`、`docs57.log`。未验其他驱动及生产环境。

## 2026-12-20 主子表精确小数、固定币种金额与百分比 {#decimal-controls}

- 基线 `e348c32f5`。对照[固定版验证文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/validation.md)、`crates/http/src/validation/numeric.rs`、`tests/validation_decimals.rs` 与 `tests/validation_numeric.rs`，参考 [Ant Design 高精度输入](https://ant.design/components/input-number/) 和 [Filament 金额列](https://filamentphp.com/docs/4.x/tables/columns/text)。`openrust_admin::Field` 的 `decimal(5)`、`money("CNY", 2)`、`percent(2)` 基于字符串列，共用 `Rule::string`、`Rule::decimal` 和百分数的 `Rule::between`。浏览器不经过浮点数转换。未实现币种换算、财务结算或按数值排序，禁止直接开启文本排序。
- 沿用 `prepare45` 隔离副本与[日期控件三库命令](#temporal-controls)，`tests/admin_typed.py --prepare` 只在夹具中加入字段。SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别验证真实 HTTP、OpenAPI、Chromium 和 Excel，均退出 0。`900719925474099312345.60` 及 `-0.12340` 完整往返，单位不入库，清空金额为 null。子表 `0.00` 和 `100.00` 可提交，负值、超上限、JSON 数字、科学计数和小数位不符返回 422，不增加版本。
- 复现首次查询图标退场后宽度和透明度为零仍参与按钮名称，等数据加载不足以排除。复用 ProTable 搜索按钮文案作为无障碍名称，另标记忙碌状态。第一次重打包漏同步前端入口，重新比对 JS 目录源文件与构建输入后重编，保留按名称及 `aria-busy` 断言。最小模式与浏览器回归触及 32 GB 停线，守卫持锁清理 65,752,952,832 字节，剩余 97,616,384,000 字节（stopped56 日志），两项从头复跑。恢复非夹具源码并重编，`tests/admin_relations.py` 通过。`admin-relations --package openrust-admin` 全功能 59 通过 3 忽略、最小模式 47 通过 2 忽略，`--final-checks` 格式和严格 Clippy 通过。`admin-rel-ui`、`admin-modules-docs` 内容、构建和浏览器两基址各 6936 锚点通过。见 `target/tmp/admin-relations/{ui56,linked56,probe56-*,typed56-*,combined56,browser56,b56-*,docs56}.log`。非 Chromium、外部接口、用户现场未验。

## 2026-12-20 动作说明、图标与编辑页保护 {#action-display}

- 基线 `abe79ec0d`。参考 [Filament 动作确认](https://filamentphp.com/docs/4.x/actions/modals) 和 [Ant Design Popconfirm](https://ant.design/components/popconfirm/)。`openrust_admin::ActionDisplay` 与 `Resource::ACTION_DISPLAY` 复用动作、翻译、授权、参数表单和状态检查。行、详情、工具栏批量与编辑入口使用同一份授权结果。编辑入口显式开启，记录修改后禁用。`EDIT_ACTIONS` 的写权限约束独立保留。博客恢复只还原标题、摘要、正文，管理员看得到具体影响。
- 守卫在 `target/tmp/admin-relations/prepare45` 运行 `cargo build --locked --features admin,blog,forum`、`tests/admin_relations.py <binary>`。真实 Chromium 覆盖编辑页入口、历史图标、英文说明、取消无新增版本、未保存时禁用、并发更新 409 保留输入，确认后新版本 3 仍含版本 2 新增的参考资料。`tests/admin_install.py --binary <binary> --module blog --module forum --browser --create-admin --database-sessions --database-queue` 验证三语动作说明、行内恢复、登录、组织树、权限、会话和 Worker，退出 0。临时 SQLite，未在 MySQL、PostgreSQL 重跑本批界面。
- `admin-relations --package openrust-admin` 全功能 59 通过 3 忽略，最小模式 47 通过 2 忽略，含错误声明拒绝、批量授权与整批状态。`--final-checks`、`admin-rel-ui` 类型和构建、`admin-modules-docs` 内容、构建、浏览器和两基址各 6933 条锚点均退出 0。日志 `target/tmp/admin-relations/{combined55,browser55,install55,b55-*,ui55,docs55}.log`。本轮未实测定制批量弹窗、异步任务回执及现场验收。第 53 批独占的旧增量缓存核对路径和锁后释放 2,283,614,208 字节，剩余 35,064,434,688 字节。

## 2026-12-20 主子表日期、时刻、UTC 时间点与日期区间 {#temporal-controls}

- 基线 `ff88efe06`。对照[固定版本验证规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/validation.md)、`crates/http/src/validation/dates.rs`、`tests/validation_datetime.rs`、`tests/validation_time.rs` 与 [Filament 原生日期时间选择器](https://filamentphp.com/docs/4.x/forms/date-time-picker)。这是 Admin 字段协议。`openrust_admin::FieldType::{Date, Time, UtcDateTime}` 使用现有 `Rule` 校验，主子表共用输入；`UtcDateTime` 只接受精确到秒且以 Z 结尾的字符串，范围比通用日期时间规则窄。`RANGE_FILTERS` 允许可读日期列。未改业务表，实际使用者须在资源声明控件及匹配的列。
- 守卫 `admin-rel-dbs` 在 `target/tmp/admin-relations/prepare45` 隔离源码运行 `python3 -B tests/admin_typed.py --prepare`，`admin-relations` 构建 `cargo build --locked --features admin,blog,forum`，仅测试副本增加主表日期、时刻及子表核对时间。`python3 -B tests/admin_typed.py <binary> <driver>` 分别在 SQLite、MySQL 8.4.13、PostgreSQL 18.7（后两者通过项目夹具）退出 0。真实 `admin:openapi`、HTTP 与 Chromium 390/1440，分别使用纽约、上海、奥克兰时区。闰日、无效日、午夜、秒补齐、UTC 时间不受本地夏令时跳时和重复时刻影响、清空、非法格式 422 不写版本、包含两端、单端、逆序、刷新和 Excel 范围已验。初次定位查询按钮遇到加载图标改变无障碍名称，现等首批记录可见再点击。回填按实际完整秒值断言。
- 恢复未增字段的博客源码并重编。`tests/admin_relations.py <binary>` 及三库 `tests/admin_databases.py --binary <binary> --driver <driver> --require-modules` 退出 0。`admin-relations --package openrust-admin` 全特性、最小模式分别 58 通过、3 忽略、46 通过、2 忽略，`--final-checks` 格式和严格 Clippy 通过。`admin-rel-ui` 类型与打包、`admin-modules-docs` 三语内容、构建、浏览器及范围检查通过，两种基址各 6930 条锚点。日志 `target/tmp/admin-relations/{ui54,linked54,typed54-*,combined54,browser54,db54-*,b54-*,docs54}.log`。第 53 批独占预检缓存确认闲置，锁定后清理其 build、incremental，净释放 9,493,536,768 字节，剩余 44,412,866,560 字节。未验非 Chromium 原生日期面板、用户自选时区预约及外部服务。未将这些测试视为现场验收。

## 2026-12-20 管理包、博客和论坛停用与原位重装 {#admin-reinstall}

- 基线 `b456045e0` 加本批测试与三语说明。复用框架安装器及[上次往返](#module-roundtrip)，未新增命令。守卫 `admin-relations` 在 `target/tmp/admin-relations/roundtrip53` 隔离快照逐个运行 `python3 -B tests/extension_management_acceptance.py --feature <名称>`。`admin`、`admin-api`、`blog`、`forum` 的退出码均为 0。每组使用独立 SQLite，安装、构建、迁移、`admin:user 1` 授权、停用、重编、原位重装及再构建，核对实际 HTTP 和 `install:list`。界面仅完整后台可用，启用时会话端点返回 CSRF，停用重编后对应入口 404。重装后角色关联、迁移账本、夹具行以及自定义配置、路由、迁移和锁文件仍在。
- 核对 `uninstall:admin --api-only`、管理包和模块各自的停用预览不写清单，实际非交互停用及重复停用。完整后台、博客、论坛各自启用时，预览和实际停用底层 API 都返回 1，提示 `default → 当前依赖方 → admin-api`，清单逐字节未变。首轮重复传 `--no-interaction` 得到参数错误 2，移除夹具重复参数后复验，未放宽退出码。
- `admin-modules-docs` 内容、VitePress 构建、浏览器和范围检查退出 0，两种基址各 6927 条锚点。日志 `target/tmp/admin-relations/{ext53-*,extension-management-*,docs53}.log`。此前碰到空间停线，守卫在锁释放后清理约 63.88 GB 构建产物并恢复。未对业务库、生产 Worker 或外部服务操作。本轮停用矩阵仅 SQLite，不代替三库业务回归或用户现场验收。

## 2026-12-20 博客、论坛只读作者关联 {#resource-author}

- 起点 `7d8913000`。参照 [Filament 关联列](https://filamentphp.com/docs/4.x/tables/columns/overview) 和框架现有 `BelongsTo`，两模块在列表、详情和导出读取 `users.name`，当前资源和关联查询均限本人。作者仅由服务端创建时写入，提交 `author` 或 `author_id` 被拒绝，关联只返回姓名。独立接口的 `author` 是可空字符串。此项没有扩大跨作者审稿权限，也没有提供作者筛选。
- macOS，项目守卫用 `cargo build --locked --features admin,blog,forum` 及 `--features admin-api,blog,forum`。`tests/admin_databases.py --binary <界面制品> --driver <驱动> --require-modules` 在隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 复核伪造创建与局部写入 422、改名不改文章版本、列表与详情回读、导出不包含正文及作者编号、撤权后无记录、回收站与草稿恢复。初次恢复断言缺新增姓名，已保持完整对象比对并补齐。两种外部数据库分别使用 `mysql_acceptance.py` 和 `postgres_acceptance.py`。
- 三库分别运行 `tests/admin_relations.py <界面制品> --driver <驱动> --api-binary <纯 API 制品>`。验证表格姓名、真实浏览器与独立 API 进程共享记录，导出 OpenAPI、`openapi-typescript` 7.13.0、`tsc --strict --noEmit` 与 Node 请求，核对二端读回及旧版本拒绝。`tests/admin_profile.py` 沿用[隔离计数探针](#page-baseline)，SQLite 列表分别取 1、20、100 行，每档 6 次，博客和论坛各 6 条 SQL，较之前各多 1 条。带分类的文章详情从 1 个标签和 1 个子项增加到 12 个标签和 20 个子项均为 10 条。探针仅用在临时副本，已复原。
- 管理包全功能及关闭默认功能 58、46 项通过，忽略 3、2 项预览。`--final-checks` 及三语站点两种基址各 6924 个锚点检查通过。最终均退出 0，见 `target/tmp/admin-relations/{combined52,build-api52,ts52,db52-*,cross52-*,profile52,b52-*,docs52}.log`。未测生产负载。

## 2026-12-20 后台配置、翻译、视图与静态文件发布 {#admin-publish}

- 起点 `721eec011`。原本 `vendor:publish` 四个标签均退出 0 但没有可发布文件，见 `publish51before.log`。参照[包文件分组](https://laravel.com/docs/12.x/packages#publishing-file-groups)，复用框架 `ServiceProvider::publishes`、`services.views().namespace`、`services.routing().assets` 及命名空间翻译，嵌入的名称、字节通过 `Embedded::files()` 复用。应用 Blade 覆盖优先，后台外壳由框架进行转义。宿主的布局和水印作为未保存设置时的初值。
- 项目守卫下分别 `cargo build --locked --features admin,blog,forum` 和 `--features admin-api,blog,forum` 后跑 `python3 -B tests/admin_publish.py <制品>`，纯 API 追加 `--api-only`。SQLite 空宿主实测 `admin-config` 和 `admin-lang` 配置及 18 份译文。界面模式另有 `admin-views` 模板和 `admin-assets` 的 98 个文件，逐字节匹配，在 `APP_PUBLIC_PATH=frontend/dist` 修改标题栏模板、分类翻译及样式，重复发布保留定制，实际 HTTP 命中。纯 API 的会话可用、界面和样式返回 404。
- 隔离宿主按三语说明装配发布的配置，标题改为 `QA <Admin> & Team`、顶部布局和水印开启，重编后跑 `--customized`。修正夹具先缓存默认端口后申请随机端口导致的探活超时，现用随机端口生成配置缓存，验证 HTML 转义、布局及水印。未写入真实项目配置。应用外语言路径未发布，不替换浏览器内的语言包。升级仍需核对手工发布的静态文件与当前版本。
- `cargo test --locked -p openrust-framework --test package_assets` 包资源 10 项通过，管理包两种模式 58 和 46 项通过、另 3 和 2 项手动入口未跑。`tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue`、`tests/admin_relations.py <制品>`、`--final-checks`、三语文档构建和两个基址各 6924 个锚点通过。最终退出 0，见 `target/tmp/admin-relations/{combined51,build-api51,publish51,publish51api,configured51,custom51,install51,browser51,pkg51,b51-*,docs51}.log`。

## 2026-12-20 布尔和整数联动及子项必填 {#typed-conditions}

- 基线 `7c882a7b5`。复用框架验证和表单投影，OpenAPI 的 `const`、`enum`、`anyOf` 保留布尔和整数。拒绝非严格类型、歧义条件及超出浏览器安全范围的触发值。SQLite、MySQL 上声明为布尔的字段现在和 PostgreSQL 一起读成 JSON 布尔值。修复移动端勾选必填子项仍被当作字符串校验的问题。
- 经构建守卫 `npm run build`、`cargo test --locked -p openrust-admin --all-features --test access conditions::` 6 项通过。仅在 `target/tmp/` 内的隔离宿主运行 `python3 -B tests/admin_typed.py --prepare`，`cargo build --locked --features admin,blog,forum`，`python3 -B tests/admin_typed.py <制品> <sqlite|mysql|pgsql>`。后两库分别经 MySQL 和 PostgreSQL 验收夹具。三库初验使用同一脚本的临时版本，整理为仓库入口后逐字节核对三个夹具文件并复跑 SQLite。真实 HTTP 验证错误类型与隐藏值 422、锁内局部校验、多来源条件。390 宽度 Chromium 勾选加急、切换件数、填子项依据，提交 201；重开取消、归零再保存 200，读回两级隐藏值均为 null。
- 恢复原博客源码，干净重编，`python3 -B tests/admin_relations.py <制品>`、管理包 `--all-features` 通过 58 项、忽略 3 项手动预览、`--no-default-features` 通过 46 项、忽略 2 项手动预览、工作区 `--final-checks` 和三语文档构建、浏览器与两个基路径各 6921 个链接检查通过。最终退出码 0，`target/tmp/admin-relations/{typed50a,typed50-*,rerun50-sqlite,ui50,combined50base,browser50,b50-*,docs50}.log`。仅验同层触发，未覆盖跨表依赖或原生手机。

## 2026-12-20 关联表格选择器 {#relation-picker}

- 基线 `a9ff8721e`。参照 [Filament 关联表格](https://filamentphp.com/docs/4.x/forms/select) 和 [Ant Design 表格的跨页选择](https://ant.design/components/table/)，沿用已安装的 Modal、Table 与现有候选 API。单选和多选共享下拉选择器的授权、搜索和分页，树形资源的表格按全层级检索。表格有独立草稿，确认才同步，未提交主表不会写数据库。18 种界面语言有入口说明。
- 通过守卫 `npm run build`、`cargo build --locked --features admin,blog,forum`、`python3 -B tests/admin_relations.py <制品>`。真实 Chromium 登录，21 个候选跨三页，模拟首次 503 后重试，选满 12 项禁用第 13 项、取消恢复，重复查询、跨页确认、单选切换取消、390 宽度、再用下拉移除一项并提交。数据库回读的标签与分类、子项标识和顺序均符合预期。
- 工作区 `--final-checks`、三语文档构建与链接检查通过。最终退出 0，`target/tmp/admin-relations/{ui49,combined49,browser49,b49-strict,docs49}.log`。前端主分块从 1478813 增至 1481699 字节，构建仍有体积与组件库指令警告。使用 SQLite 实测选择交互，未验其他浏览器、真机输入或三库并行浏览器操作。表格仅展示与候选接口一致的名称和编号。

## 2026-12-20 跨模块选择和外键保护 {#cross-module-select}

- 基线 `03c99b414`，隔离源码树 `7777afc4b7b6de296ae26d91557e9a8e7e35d70a`（源码及测试），macOS。参照 [Laravel Modules](https://github.com/nWidart/laravel-modules) 模块边界和 [Filament 的多选关联](https://filamentphp.com/docs/4.x/forms/select)，仅公开博客的 `module_blog::TagResource`。Shop 显式依赖 Blog，复用 `RelationSelect` 及目标权限和范围，保留各自的注册、迁移和数据。
- 经构建守卫 `cargo build --locked --features admin,blog,forum`，`python3 -B tests/admin_modules.py <制品> --compile`。隔离骨架生成 Shop，安装 Admin、重编并迁移，实际 HTTP 验证标签候选隔离、拒绝伪造、商品与规格整单保护、引用中禁止删除标签、撤权和恢复、删除商品解绑且保留两位作者的标签。初次断言错误地要求空的 `related`，按服务端契约改为断言撤掉唯一可见关联后整个键缺席，保留候选和写入 403 断言。
- 修复前 SQLite、PostgreSQL 的受引用文章强删返回 500。现在仅将物理删除语句中的即时外键冲突映射到 409。`python3 -B tests/admin_databases.py --binary <制品> --driver <驱动> --require-modules`，SQLite 43.07 秒、MySQL 51.02 秒、PostgreSQL 55.33 秒，均为隔离夹具。三库均核对 409 不暴露引用表名、文章版本 8 与标签、参考资料原样保留，解除引用后原版本可重试。已有写历史失败的 500 及整单回滚仍通过。
- 管理包 `--all-features` 通过 56 项、忽略 3 项手工预览，`--no-default-features` 通过 44 项、忽略 2 项手工预览、工作区 `--final-checks`、三语构建和 6921 个锚点检查。最终退出 0，`target/tmp/admin-relations/{combined48b,shop48b,db48b-*,b48-*,docs48}.log`。冷构建前触发 32 GB 停线，守卫持锁清理后重跑。完整 Shop 只验 SQLite，其他两库单独验证关联和外键回滚。未覆盖延迟到提交才检查的约束，未改外键关闭或级联删除的行为。

## 2026-12-20 中文输入法选词保护 {#ime-edit}

- 从 `314824822` 复现。按 [Chromium 输入协议](https://chromedevtools.github.io/devtools-protocol/tot/Input/) 用 `Input.imeSetComposition` 启动中文候选输入。原行内编辑器在 `isComposing` 为真时响应 Escape 退出、Enter 提交。资源、行内及动作表单在捕获阶段隔离这两个组合按键，只阻止 Enter 的默认提交。
- 守卫隔离源码 `npm run build`、`cargo build --locked --features admin,blog,forum`、`python3 -B tests/admin_relations.py <制品>`。真实 Chromium 登录后在行内、主表分步标题和子项输入中文，观察到两次组合按键、零次提交，继续选词、输入和正常保存或取消。核对四档宽度及关联回填。`--final-checks` 和三语文档构建、6918 个锚点检查通过。
- 最终退出 0。`target/tmp/admin-relations/{ime47probe,ime47enter,ime47stable,ui47,combined47,browser47b,b47-strict,docs47}.log`。动作表单共用处理函数，未单独模拟其组合输入。未覆盖系统原生输入法、Safari 和 Windows。

## 2026-12-20 字段控件和关联整单回滚 {#choice-controls}

基于 `794bfe6e9`。复用已锁定 Ant Design 6.7.4 的[单选按钮](https://ant.design/components/radio/)和[复选框](https://ant.design/components/checkbox/)，参考 [Filament 4.x Radio](https://filamentphp.com/docs/4.x/forms/radio)。`Field::radio()` 和 `checkbox()` 共用字段的类型校验、翻译、禁用选项与权限，默认不附加控件信息。直接构造 `Field` 字面量需补 `control: None`，推荐用 `Field::new`。

- 守卫隔离 `npm run build`、`cargo build --locked --features admin,blog,forum`、`tests/admin_relations.py <制品>`。首次回读仍寻找下拉框，改为直接断言首行已选书籍，并验证键盘换选、保存中禁用、联动恢复、移动后 ID 和四种屏宽。生成的 TypeScript 客户端严格类型检查与 HTTP 回读通过。Admin 包全功能 56 通过、另 3 手动预览忽略，最小功能 44 通过、另 2 忽略；含控件错配拒绝注册、布尔值往返和原选项键验证。全仓格式、严格 Clippy 及三语双基址构建和 6918 个锚点链接通过。
- `tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules`。在每个临时库令版本历史插入失败，两个进程经真实 HTTP 验证新建与修改返回 500，四表行数、主表与版本、外键、中间表、子项及显示标签保持原值。移除夹具后正常读写。拒绝给参考资料传嵌套对象或子数组，当前只接受声明的一层子项。
- `tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue`。外观设置单选切换、键盘勾选、保存与刷新回读。首跑论坛 1024 宽度断言失败，独立重现 3 次，收起动画期间旧浮层右边界 1397，收起后为 1024。验证选项生效并等浮层收起后，保留四档宽度原断言，完整重跑 227.51 秒通过。未改变组件退出动画，动画中立即跨屏缩放仍可能短时超宽。
- 最终退出 0，`target/tmp/admin-relations/{ui46,combined46,browser46b,ts46,b46-*,db46-*,docs46,probe46b,install46b}.log`。另复现中文输入法组合时行内编辑提前提交或关闭，下一批单独处理。未验真机触控、其他浏览器和跨模块依赖。

## 2026-12-20 内置管理员密码恢复 {#admin-recovery}

基于 `3f27e24ba`。核对固定框架 `e67594d1f` 的 `docs/passwords.md`、`src/auth/passwords.rs` 和 `tests/authentication.rs`，以及 [OWASP 密码恢复建议](https://cheatsheetseries.owasp.org/cheatsheets/Forgot_Password_Cheat_Sheet.html)。上游个人邮箱重置与此处有终端权限的运维恢复分开。复用既有管理员授权、凭据版本和密码规则。同库撤销在框架的 `DatabaseTokenRepository::revoke_pending` 内实现，已经领取时拒绝重置。审计失败发生在提交之后，明确提示运维人员。

- 构建守卫隔离源码，`cargo build --locked --features admin,blog,forum` 后通过 `tests/admin_password.py <制品> --driver sqlite|mysql|pgsql`。MySQL 8.4.13 与 PostgreSQL 18.7 使用仓库临时容器。真实 PTY 验证正整数编号、隐藏输入、错误确认、弱密码、取消、拒绝相同密码、参数与管道限制、普通成员、未知账户、停用、非默认找回表和并发改密。先撤销令牌后用数据库触发器拒绝用户更新，三库均保留原令牌和密码。正常提交后两个进程旧会话均为 401，旧密码被拒，新密码可用，记住登录令牌已清空。活动日志按精确事件回读一条，其他控制台事件被拒绝。`AUTH_GUARD=external` 的 SQLite `--host` 测试拒绝恢复。在独立源码执行 `fortify:install` 后设 `views=false`、开启邮箱验证，重编后复跑 `--host`，拒绝本地改密且原哈希不变，见 `fort45-install.log`、`build-fort45.log`、`fort45-sqlite.log`。
- 首版用连接创建查询导致 SQLite 单连接超时、另两库在回滚后丢令牌。改用 `tx.table` 后在同一隔离运行中注入 MySQL、PostgreSQL、Redis 夹具，`cargo test --locked -p openrust-framework --features redis --test password_reset` 8 通过，含已领取拒绝、跨邮箱隔离、提交及回滚。审计初次按事件查询返回 422，精确允许该事件后复验。终端夹具补上 macOS EOF 处理。
- `tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue` 237.44 秒通过。Admin 包全功能 55、最小功能 43 通过，另 3 和 2 个手工预览忽略。全仓格式、严格 Clippy 和三语文档双基址验证通过。最终退出 0，日志 `target/tmp/admin-relations/{combined45e,pw45e-*,host45-sqlite,reset45b,install45,b45-*,docs45}.log`。未验 Windows 终端、外部身份服务和审计存储故障注入，未撤销其他系统的访问令牌。

## 2026-12-20 多来源联动、子表详情与移动端编辑 {#child-detail}

基于 `9c588bc38`，复用框架 `Rule::required_if_parameters`、`RuleCondition::callback`、`Rule::prohibited_unless` 及锁内投影。多条文本条件按任一命中判断。创建请求的 OpenAPI 用 `anyOf` 组合不同来源，保留同一来源多值的 `enum`。PATCH 不把数据库旧值伪装成客户端提交。子表使用[行列标题](https://www.w3.org/WAI/tutorials/tables/two-headers/)和[现有分页组件](https://ant.design/components/pagination)，详情只对已经授权并加载的行本地分页。新增时聚焦第一个可见输入。

- 构建守卫 `cargo build --locked --features admin,blog,forum`。`tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules` 用临时库和独立进程回归关联、版本、授权、回滚。另在隔离应用将博客摘要设为 `.only_when_required().writable("nullable|required_if:title,Special,Priority|required_if:content,Express|string|max:500")`，重编后恢复源文件，`tests/admin_relations.py <隔离制品> --driver sqlite|mysql|pgsql --conditional-summary` 验证来源轮换、最后条件失效、旧值清空、隐藏字段提交被拒、版本及浏览器临时输入，三库均通过。没有把试验规则加进业务模块。
- Chromium 首跑在从窄屏恢复后未按中拖动手柄，改用实际悬停并核对命中，再检查按下、移动、保存和 ID。390 像素二次回归查到表格 342 像素实际占用 344，改用边框盒后同宽。计入带 `?blocks=1` 的详情请求。`tests/admin_relations.py <制品>` 最终在 1440、1024、768、390 下验证第 11 行、长链接、键盘返回、桌面按列、手机按行，翻页无额外详情请求。业务 API、生成的 TypeScript 客户端、前端类型与打包通过。
- `--package openrust-admin --all-features` 55 通过，`--no-default-features` 43 通过，另忽略手工预览 3 和 2 项。`--final-checks`、三语构建与双基址链接通过。最终退出 0，`target/tmp/admin-relations/{db44-*,cond44-*,ui44c,combined44c,browser44c,b44c-*,ts44,docs44}.log`。数据库与条件夹具通过后调整抽屉、边框及浏览器测试，未改变服务端逻辑。纯 API 首次重编触发 32 GB 守卫停线，持锁清理后释放 65.42 GB，可用 97.32 GB。重跑 `cargo build --locked --features blog,forum`、独立 TypeScript 客户端和 `tests/admin_relations.py <UI制品> --api-binary <纯API制品> --driver sqlite|mysql|pgsql`，三库真实跨进程读写通过，详见 `build-api44b.log`、`ts-api44.log`、`cross44-*.log`。未验循环引用、跨资源条件、Windows 和真机触控。

## 2026-12-20 页面、区块和动作生成 {#component-generators}

基于 `fd7f6822f`。对照 [Filament 页面](https://filamentphp.com/docs/4.x/navigation/custom-pages)、[工作台](https://filamentphp.com/docs/4.x/widgets/overview)和[模块命令](https://laravelmodules.com/docs/12/advanced/artisan-commands)，共用现有资源生成器的源码锁、登记与冲突检查，没有第二套发现或授权机制。应用用 `register_extension!`，Shop 在本模块登记。工作台复用页面和 `DASHBOARD_ORDER`。动作需要显式绑定，默认返回 403。

- 守卫 `cargo build --locked --features admin,blog,forum`，随后 `tests/admin_modules.py <制品> --compile`，源码来自独立索引 `857ac3e9f`。真实 `make:admin-page Warehouse` 和 Shop 下的 `make:admin-page Inventory`、`make:admin-widget Restock`、`make:admin-action Approve` 均写入预定目录。核对帮助、带后缀、未知模块、越界名、内置动作名、预览无写入、冲突不泄露且重跑不覆盖。重编后在 SQLite HTTP 检查菜单、顺序、定制文本、产品动作注册、403 及原版本不变。沿用原有生成模型、模块迁移和主子表回归。
- `--package openrust-admin --all-features`、`--no-default-features` 和 `--final-checks`。两种组合分别通过 54 和 42 项，显式忽略手工预览 3 和 2 项。`tests/admin_relations.py` 真实 Chromium 四种宽度回归通过。三语内容、构建、浏览器及双基址各 6912 链接通过。上述命令均为退出 0。证据 `target/tmp/admin-relations/{combined42,quick42,shop42,b42-*,browser42,docs42}.log`。未验 Windows、在线生成、任意业务处理器和第三方宿主。

## 2026-12-20 内置页面和纯 API 双进程往返 {#two-clients}

`97e619124` 后只增加消费者回归。复用同批 `cargo build --locked --features admin,blog,forum` 和 `--features blog,forum` 两份制品。使用不同端口、独立会话和同一隔离应用目录。命令均从构建守卫传入，MySQL 和 PostgreSQL 分别由 `tests/mysql_acceptance.py --` 和 `tests/postgres_acceptance.py --` 创建临时容器。没有连接用户数据库。

- `tests/admin_databases.py --binary <界面制品> --driver sqlite|mysql|pgsql --require-modules`，两个独立进程用同一版本同时修改标题、分类、标签集合、现有子项及新增子项顺序。三库均为一次 200、一次 409。两边详情完全相同，分类、标签、顺序及原子项编号属于同一份成功提交，修订历史只有原始记录和成功版本。
- 在项目 `target/tmp/` 下准备独立的 `ADMIN_CLIENT_DIR`，安装 `openapi-fetch`、`openapi-typescript`、`typescript`。`tests/admin_relations.py <界面制品> --api-binary <纯 API 制品> --driver sqlite|mysql|pgsql`。用浏览器新建并编辑博客文章、创建论坛主题。另起仅 API 进程验证管理页面及静态包均 404，再执行 `artisan admin:openapi`、`openapi-typescript`、`tsc --strict --noEmit` 和 `node relations.mts <文章编号> <主题编号>`。独立客户端不读取 UI Schema，修改关联、保留子项键、拒绝过时的清空操作、修改主题类型及正文。原浏览器重新打开详情和编辑器，读回新分类、标签、唯一子项和新主题。
- 六次验收退出 0。见 `target/tmp/admin-relations/{db33-*,cross33-*}.log`。上一批 Admin 双预设、严格检查及文档记录见[字段格式](#field-formats)。本项未覆盖跨域、Bearer、生产并发量或移动端原生客户端。

## 2026-12-20 子表超限与换位的写入边界 {#child-limits}

基于 `5852e44c8`。隔离 SQLite 用已编译制品复现 `GET` 超额拒绝但 `PATCH []` 返回 200 并把 21 行删至 0，父键和位置唯一时换位返回 500。见 `target/tmp/admin-relations/proof41.log`。核对 [MySQL 更新与唯一约束](https://dev.mysql.com/doc/refman/8.4/en/update.html)与 [PostgreSQL 约束检查](https://www.postgresql.org/docs/current/sql-createtable.html)，复用同一事务内的锁定查询和 `increment`。读取与同步都只读到上限加一。已有行超额时不执行替换，换位时先在空闲区间临时安置会阻挡新位置的行，不删后重建。不修改业务索引和迁移。位置应为大整数，不能用立即约束把临时位置限制在编辑上限内。

- 构建守卫 `cargo build --locked --features admin,blog,forum`，`tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules`。三库临时应用各两个独立进程，21 行时 GET 及两种 PATCH 均为 409，21 行及主表版本、修订数保留。清理本测试额外插入的行并在夹具上加唯一索引，稀疏位置 0、1、4 的交换、混合增删、ID 不变、连续位置、旧版本和伪造行保护通过。
- `tests/admin_relations.py`、TypeScript 客户端、Admin 全特性及无默认特性测试、`--final-checks`、三语内容、VitePress、浏览器及两基址各 6909 链接通过。`tests/admin_modules.py <制品> --compile` 以独立索引归档的候选树 `29f367806` 编译 Shop，复验异类型同编号、大小写区分、数据隔离和回滚。初次 Shop 重编触发磁盘守卫，持锁清理后从同一候选树重跑。最终退出 0，详见 `target/tmp/admin-relations/{combined41,db41-*,browser41,shop41b,b41-*,ts41,docs41}.log`。未验额外触发器或其他业务唯一键互换。

## 2026-12-20 有序子项拖动与键盘操作 {#child-drag}

基于 `4ee109f06` 的隔离源码。复用 [Form.List](https://ant.design/components/form/) 的 `move` 和 [dnd-kit Sortable](https://docs.dndkit.com/presets/sortable)，按稳定的表单键移动整行。保留上下移动按钮。四个依赖均来自已有 Pro Components 锁文件，仅声明直接使用，版本未变。未压缩的主脚本从 1,431,167 增到 1,477,165 字节。

- 通过守卫 `npm ci --no-audit --no-fund`、`npm run build`、`cargo build --locked --features admin,blog,forum`。`tests/admin_relations.py` 的 Chromium 路径验证指针拖动、空格与方向键、上下移动、隐藏草稿、真实保存及原子项 ID 回读。键盘测试按传感器测量与换位事件同步。暂停真实 POST，核对保存中禁用标题、增加子项和排序，放行后 201。回归四种宽度、联动、展开与冲突。
- `tests/admin_navigation.py` 复验 36 个菜单目标两种宽度。Admin 全特性、无默认特性、`--final-checks`、三语内容、VitePress、浏览器及两基址各 6909 个链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{npm40,ui40c,combined40c,browser40c,navigation40c,b40c-*,docs40}.log`。未使用实体触屏和读屏器。另用隔离 SQLite 复现超额子项写入和位置唯一约束问题，归入后端写入专项。

## 2026-12-20 多值联动与局部更新 {#conditional-values}

基于 `e49aada05` 与[已有固定版验证规则核对](#linked-fields)。复用框架的参数解析、`required_if` 和 `prohibited_unless`，保留引号和逗号。`.only_when_required()` 限定同一文本来源的一条规则，拒绝重复值、多规则及受保护来源。按 [JSON Schema enum](https://json-schema.org/understanding-json-schema/reference/enum) 合并到一个条件分支，避免命中一个值却被其余条件要求清空。主表 PATCH 依然按行锁内状态校验。

- 构建守卫下 `cargo build --locked --features admin,blog,forum` 与 `--features blog,forum`，两种模式 `admin:openapi`、TypeScript 严格检查和独立客户端通过。`tests/admin_relations.py` 正常博客、论坛、主子表通过。Admin 全特性 54、无默认特性 42 通过，分别忽略 3、2 个手工预览。`conditional_display_uses_one_branch_for_all_matching_values` 实测 SQLite HTTP、带逗号的值、拒绝隐藏字段、只提交一侧、整条失败及 OpenAPI 条件分支。
- 在隔离源码将文章摘要改为 `.only_when_required().writable("nullable|required_if:title,Special,Priority|string|max:500")`，重编后恢复源码。`tests/admin_relations.py <制品> --conditional-summary --driver sqlite|mysql|pgsql` 使用真实 Chromium 与隔离数据库。两值都触发必填，切换保留草稿，失活时显式清空，局部更新补读、422 和版本检查通过。未给实际文章强加摘要约束，未单独验多值动作表单与多值子项。
- `--final-checks`、三语内容、VitePress、浏览器及两个基址各 6909 个链接通过。最终命令退出 0，详见 `target/tmp/admin-relations/{combined39,linked39,cond39b-*,browser39,ts39,ts-api39,b39-*,docs39}.log`。

## 2026-12-20 列表按行展开已授权关联 {#row-preview}

基于 `05b723359`，核对 [Ant Design Table 展开行](https://ant.design/components/table/#expandable)和 [Datagrid 展开](https://marmelab.com/react-admin/Datagrid.html#expand)。沿用 `GET /{resource}/{id}`、字段投影与详情组件，不附带扩展区块。普通资源要求 `view`，树形列表继续展开分支，回收站无入口。只保留一个展开项，收起即卸载，翻页和重新加载列表关闭预览。

- 构建守卫下 `npm run build`、`cargo build --locked --features admin,blog,forum` 和 `tests/admin_relations.py`。真实 Chromium 390 宽度加载列表未请求目标详情。首次展开模拟 503，原行重试真实 GET 核对分类、标签、两个有序子项及移动端宽度，收起再开重新读取。额外单跑 `inline_edit` 验证论坛类型、正文及另一客户端 PATCH 后重开读到新值。
- `tests/admin_navigation.py` 当前 36 入口桌面与手机宽度、Admin 全特性及无默认特性测试、`--final-checks`、三语内容、VitePress 和两基址浏览器、各 6909 链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{ui38,combined38,browser38,debug38,navigation38,b38-*,docs38}.log`。沿用 SQLite 隔离应用，未改数据库或 API，未复跑外部数据库或实体移动设备。

## 2026-12-20 其他资源标签的刷新恢复 {#tab-restoration}

以 `17b3af502` 为基线，核对 [sessionStorage](https://developer.mozilla.org/en-US/docs/Web/API/Window/sessionStorage)、[Tabs](https://ant.design/components/tabs/) 和 [React Admin 列表状态](https://marmelab.com/react-admin/List.html#storekey)。复用当前页签和列表查询，按后台路径、账号和浏览器会话隔离。只记录成功加载资源列表后的白名单参数和滚动值。按最新授权导航构造路径，忽略标签存储里的地址、详情编号、编辑、账号精确查询和非菜单键。当前页以地址栏为准，不自动打开旧记录。

- 守卫下 `npm run build`、`cargo build --locked --features admin,blog,forum`、`tests/admin_navigation.py`。Chromium 现有 1 条加 16 条测试文章，切到论坛、整页刷新、再回文章，核对 16 条结果、搜索、排序、区间及滚动 140 像素。注入失效菜单键和未列入白名单的参数，恢复时均被移除。关闭再开恢复全部记录，按隔离 API 总数核对。36 个可见侧栏入口在 1440 和 390 宽度通过。
- `tests/admin_relations.py` 回归。首次复测发现加载动画影响行内保存按钮的可访问名称，显式声明名称和忙碌状态后，独立流程连续 6 轮通过，全流程复跑通过、Admin 全特性和无默认特性测试、`--final-checks`、三语内容、VitePress 构建、浏览器及两个基址各 6909 个链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{ui37b,combined37b,navigation37b,browser37b,debug37b,b37b-*,docs37}.log`。未验证禁用浏览器存储和跨浏览器同步，不保存编辑草稿。

## 2026-12-20 单字段行内编辑 {#inline-edit}

以 `f43331e93` 的隔离源码为基线。核对 [Table 可编辑单元格](https://ant.design/components/table/) 和 [TextInputColumn](https://filamentphp.com/docs/4.x/tables/columns/text-input)。资源声明 `INLINE_EDIT`，表单、规则、授权和版本检查沿用已有 PATCH，用户显式保存。限制为带版本的非树形资源、同时出现在表格和表单的非长文本且非联动目标字段。文章声明标题，主题声明类型。回收站禁止编辑。

- 通过构建守卫执行 `npm run build`、`cargo build --locked --features admin,blog,forum` 和 `--features blog,forum`，两种制品均通过 `admin:openapi`、TypeScript 严格检查和 `tests/admin_relations_client.mts` 真实请求。`tests/admin_databases.py --driver sqlite|mysql|pgsql --binary <应用> --require-modules` 三库双进程均验证撤回查看或修改权限后隐藏入口、对应请求 403、重新授权后恢复及记录不变。
- Chromium 首轮发现空内容阻止弹层打开，补标题后再现跨行草稿串值，改为每次打开独立表单。`tests/admin_relations.py` 重验切换行、Esc、422、409 保留草稿、仅提交标题及版本、引用内容不变、390 宽度主题字典保存。`tests/admin_navigation.py` 复验当前组合 36 个入口的桌面及移动宽度。未覆盖每个字段类型、实体手机或所有角色。
- Admin 全特性 53、无默认特性 41 项通过，手动预览分别忽略 3、2 项。`--final-checks`、三语内容、VitePress 构建、浏览器和两个基址各 6909 个链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{ui36b,combined36b,browser36b,navigation36b,b36b-*,db36-*,ts36,ts-api36,docs36}.log`。

## 2026-12-20 表格列宽与本地偏好 {#column-widths}

基于 `4c420d673` 的隔离源码，核对 [Table 表头扩展](https://ant.design/components/table/)、[列宽调整](https://tanstack.com/table/latest/docs/guide/column-sizing)和浏览器[指针捕获](https://developer.mozilla.org/en-US/docs/Web/API/Element/setPointerCapture)。继续用 ProTable、已有 `usePreference` 和浏览器原生事件。拖动时只移动分隔线，松开才写宽度。偏好按后台路径、账号及资源区分。仅处理可见的资源数据列，保留操作列和选择框原有逻辑。

- 守卫 `admin-rel-ui` 和 `admin-relations` 分别执行 `npm run build`、`cargo build --locked --features admin,blog,forum`。`tests/admin_relations.py` 使用真实 Chromium，标题列拖宽 100 像素，不改变排序或查询 URL；刷新后宽度保留，方向键每次 16 像素，Delete 和双击重置。超出 80～800 的本地值不生效。主子表、条件切换、四宽度、深链和筛选保存回归通过。
- `tests/admin_navigation.py`，当前安装组合 36 个菜单目标在 1440 与 390 宽度通过。Admin 全特性 53、无默认特性 41 项通过，分别忽略手动预览 3、2 项。`--final-checks`、三语内容、VitePress 构建、浏览器及两个基址各 6909 个链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{ui35,combined35,browser35,navigation35,b35-*,docs35}.log`。未在实体触屏、屏幕阅读器或全部语言方向上逐一操作。

## 2026-12-20 可选联动显示与隐藏值处理 {#conditional-display}

`f1a710a4a` 后隔离源码。`Field::only_when_required()` 在 `required_if` 的基础上显式选择条件显示，限制为单个可写文本条件、可空目标和无初值。复用已有条件解析、`Rule::prohibited_unless_value`、版本锁和字段授权。未选用此选项的字段照常选填。OpenAPI 提供新增与完整子项的条件分支，主表 PATCH 由锁内合并后的值裁决。此功能不用于敏感字段授权，也不对网站设置开放。

- 在守卫中执行 `npm run build`、`cargo build --locked --features admin,blog,forum` 和 `--features blog,forum`。`tests/admin_relations.py` 浏览器实测新增两行参考资料，切换网页与书籍、恢复草稿、排序、保存、重新加载。只有适用行保留原链接，书籍网址为空。纯 API 与含界面的两个制品导出 `artisan admin:openapi`，生成客户端、严格 TS 和真实 HTTP 均拒绝伪造书籍网址，`tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules` 返回 422 且错误位于 `references.0.url`，父项计数不变。`--api-binary` 同库双进程操作再验 SQLite。
- 另在隔离博客将 `summary` 改为 `.only_when_required().writable("nullable|required_if:title,Special|string|max:500")`，重编后还原快照。`tests/admin_relations.py <制品> --driver sqlite|mysql|pgsql --conditional-summary` 三库验证仅修改标题或摘要、隐藏时拒绝写值、显式清空、拒绝后版本不变、切换条件复现临时输入且只提交空值。没有把该规则加入普通博客。动作参数走同一配置，未新增真实条件动作消费者。
- Admin 全特性 53、无默认特性 41 项通过，另有 3、2 项手动预览忽略。`--final-checks`、三语内容、VitePress、浏览器、两基址各 6909 链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{ui34,combined34,build-api34,db34-*,browser34,linked34*,cross34-sqlite,ts34,ts-api34,b34-*,docs34}.log`。不覆盖循环依赖、组合条件或任意脚本。

## 2026-12-20 邮箱、网址、详情链接与字段复制 {#field-formats}

基于 `0419799b8` 的隔离源码。复用 `Rule::email`、`Rule::url_schemes`、`RuleSet::append_field` 和 [Typography 的复制选项](https://ant.design/components/typography/)，应用、子表、动作和设置页共用字段约束。新类型 `FieldType::Email`、`FieldType::Url` 增加字符串和格式校验，保留开发者配置的必填、可空、长度和联动条件。`Field::copyable()` 显式启用复制。普通字符串不生成链接；网页链接只允许 HTTP、HTTPS，在新窗口打开并隔离来源。

- 守卫构建 `cargo build --locked --features admin,blog,forum`、`--features blog,forum`，后者只含管理接口。两份制品分别经 `tests/admin_modes.py` 的安装和 `check` 检查静态入口，再导出 `artisan admin:openapi`，经 `openapi-typescript`、`tsc --strict --noEmit`、`node relations.mts` 实测关联写入与网址拒绝。`tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules` 覆盖协议相对路径、脚本、数据、文件、FTP 和缺主机，子表第二行返回 `references.1.url`，父表无新增记录。
- `tests/admin_relations.py` 用真实 Chromium 检查网址输入、422 错误留存、点击标题和详情网址的复制按钮后读取浏览器剪贴板、双击详情与链接属性。`tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue` 验证邮箱输入、非法发件人、设置保存及既有安装流程。未向真实收件人投递或访问示例链接。
- Admin 全特性 53、无默认特性 41 项通过，手动预览忽略 3、2 项。`--final-checks`、前端类型及构建、三语内容、VitePress、浏览器和两基址各 6909 链接通过。最终退出 0，见 `target/tmp/admin-relations/{ui32,combined32,build-api32,db32-*,browser32,install32,ts32,ts-api32,b32-*,docs32}.log`。Windows 和真实移动设备未验。

## 2026-12-20 多级分类关联选择 {#tree-lookup}

在 `c3068a54a` 后的隔离源码复核 [Ant Design 级联加载](https://ant.design/components/cascader/)和[树选择的搜索行为](https://ant.design/components/tree-select/)。保留原有异步搜索、分页、撤权及事务写入。由目标资源的 `Tree` 提供父键，`options` 对指定父级先查当前范围，再按页批量查询可见分支。隐藏子项不产生展开标识。搜索不指定父级时跨层，传入父级则限于该层。没有新增表、前端包或硬编码业务父键。

- 构建守卫 `admin-relations`，`cargo build --locked --features admin,blog,forum`。`tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules` 双进程验证根、三级目录、单层分页与跨层搜索、作者范围、仅有不可见子项的分支、父项不存在与越权均 404、非树字段和非法参数 422。原有多选撤权及事务回滚通过。
- `npm run build` 和 `tests/admin_relations.py` 通过。Chromium 从 Library 进入 Guides，经路径退回再搜索 Reading，清空关键词恢复层级，再进入、选择、保存并经 HTTP 核对关联主键。四宽度回归覆盖已选标签和子表，未对每一宽度独立遍历全部层级。`artisan admin:openapi`、`openapi-typescript`、`tsc --strict --noEmit`、`node relations.mts` 验证无 UI Schema 的分类根节点和叶子标识。
- Admin 全特性 53、无默认特性 41 项通过，另有 3、2 项手动预览忽略。`--final-checks`、三语内容、构建、浏览器、两基址各 6909 链接通过。命令退出 0，见 `target/tmp/admin-relations/{ui31,combined31,db31-*,browser31,ts31,b31-*,docs31}.log`。跨业务包关联、多层嵌套写入不在本项覆盖内。

## 2026-12-20 整数区间和组合筛选 {#integer-ranges}

基于 `9afaa6798` 隔离源码，对照[组合过滤](https://filamentphp.com/docs/4.x/tables/filters/custom)。声明 `Resource::RANGE_FILTERS` 后，复用现有授权、`listing`、Query 和 ProTable。只接受列表可读、明确声明的整数列，不向树表和受限字段开放。博客文章开放 `id`，上下限都包含边界。前端全程用十进制文本，大小比较使用 `BigInt`，OpenAPI 标为 int64。其他客户端若需要超过安全整数范围应发送完整十进制文本，生成的 TS 客户端以普通编号验证。

- 首次 `cargo build --locked --features admin,blog,forum` 触发 32 GB 停线。构建守卫持锁清理 67,256,197,120 字节，退出 75。重跑 192.40 秒正常完成。首轮 Chromium 对倒置区间未看到输入框错误，追查到 ProTable 在搜索模式下默认忽略规则。用 `form.ignoreRules = false` 恢复校验。`npm run build` 后重新嵌入前端，完整重跑。
- `tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules` 在两进程三库实测单侧、闭区间、关键词组合、越界与非法结构、回收站和 Excel。`tests/admin_relations.py` 真实 Chromium 核对回车与按钮提交非法值无请求、订正后唯一命中、刷新和保存再加载 `9223372036854775807`、四宽度与原有关系编辑回归。`artisan admin:openapi` 导出，`openapi-typescript`、`tsc --strict --noEmit` 和 `node relations.mts` 验证关键词与双侧条件。
- 守卫 `--package openrust-admin` 全特性 53 项、无默认特性 41 项通过，分别忽略 3、2 个预览。`--final-checks`、三语内容检查、VitePress 构建、浏览器、两基址各 6909 链接通过。最终命令退出 0，见 `target/tmp/admin-relations/{combined30*,ui30,browser30*,db30b-*,ts30b,b30b-*,docs30}.log`。未覆盖日期、时区、生产大表和 Windows。

## 2026-12-20 多列搜索和子表类型归属 {#column-search}

在 `780b4cf47` 后的隔离源码（`58a1d5eee` 仅增加测试和交接）核对[多列检索设计](https://filamentphp.com/docs/4.x/tables/columns/overview)和本仓 Query 的 `where_nested`、`or_where_like`、`where_exact_text`、成员范围组合及导出消费者。未增加依赖。开发期 `Resource::SEARCH` 从可选单列改为静态文本列切片，默认空，单列写成 `&["title"]`。已更新所有仓内资源。HTTP 仍使用 `search`。树形目录限制到名称列。

- 守卫 `admin-relations` 构建 `cargo build --locked --features admin,blog,forum`，`admin-rel-dbs` 执行 `tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules`。两进程、三库分别验证仅摘要命中、标题与摘要同时命中不重复、不同作者和仅正文命中不返回、排序分页与计数、Excel、回收站、非法数组。另在隔离源码设置 `PROTECTED_FIELDS = &["summary"]` 重编，SQLite 加 `--protected-summary`，撤回摘要读取权后搜索不命中，无法通过总数和表格探知，重授后恢复。`tests/admin_relations.py` 浏览器验证合并匹配、刷新保留关键词和原有四宽度编辑。`admin:openapi` 导出后运行 `openapi-typescript`、`tsc --strict` 和 `tests/admin_relations_client.mts`，独立客户端的关联与回收站操作通过。
- 在独立索引生成的 `31882906b` 树上，`tests/admin_modules.py <制品> --compile` 用 Shop 生成、定制、重编和实际 HTTP 操作验证。SQLite `NOCASE` 列普通比较会把 `Product` 与 `product` 算成两条匹配；固定归属精确匹配只读取一条。伪造同编号其他类型的明细键返回 422，父记录不变；删除父记录后异类型的两份明细原样保留。此排序规则夹具仅验 SQLite。
- Admin 全特性 53 项、无默认特性 41 项通过，分别忽略 3、2 个手动预览。`--final-checks`、三语内容、构建、浏览器及两基址各 6909 个链接通过。以上命令均退出 0，见 `target/tmp/admin-relations/{combined29,db29-*,protected29,ts29,rel29,shop29,b29-*,docs29b}.log`。未测生产大表计划、Windows 或跨厂商 LIKE 的完全一致性。多层关联与日期区间仍需专项验证。

## 2026-12-20 空站模式、编译与关联查询基线 {#build-matrix}

`780b4cf47` 加 `tests/admin_modes.py` 和 `tests/admin_profile.py` 的本批测试。macOS ARM，项目守卫 `admin-relations`，隔离源码及 SQLite。首次运行触及 32 GB 停线，守卫持锁清理 67,714,662,400 字节后重新开始。`python3 -B tests/admin_modes.py` 在同一空 Cargo 目标目录依次执行 `cargo build --locked -p openrust` 及下列 feature 组合，共 415.30 秒（含验收）。表中只有第一行是空目标目录冷编译，均使用已有依赖下载，dev 制品含调试信息。后续行在前序缓存上测量，不代表各模式独立冷编译成本。

| 模式 | 编译秒数 | 可执行文件字节数 | 实际行为 |
| --- | ---: | ---: | --- |
| 默认 | 144.58 | 238550440 | 无后台命令、API、页面、脚本及模块表 |
| admin-api | 202.84 | 637513096 | 完整业务依赖、后台 API 可用，无内嵌页面和脚本 |
| blog | 10.25 | 642878632 | 只加载博客业务模块，后台 API 可用 |
| forum | 9.45 | 639646232 | 只加载论坛业务模块，后台 API 可用 |
| admin | 24.23 | 640367016 | 独立空站加载后台和页面，不加载业务模块 |
| admin,blog,forum | 10.27 | 647848520 | 同站新增两类稿件 |
| admin | 0.49 | 640367016 | 两模块停用，路由和菜单撤下，旧表及数据保留 |
| admin,blog,forum | 0.47 | 647848520 | 重新启用，按原编号读回草稿、正文和博客修订 |

- `admin-page-profile` 用上次[计数探针](#page-baseline)，只在隔离副本重编计数制品，恢复源码后与原文件核对。`tests/admin_profile.py --binary <正常制品> --probe <计数制品>` 在 100 篇文章、主题和 100 名其他成员基础上补分类、标签及参考资料。博客、论坛、成员、分类候选、标签候选每页 1、20、100 条各请求 6 次，分别稳定为 5、5、19、5、5 条 SQL。详情从一个标签和一份参考资料增加到 12 个标签和 20 份资料，含所属分类，两组各六次均为 9 条 SQL，已核对返回条数。
- 普通制品的五个独立 Chromium 153.0.8010.12 上下文 1440 × 900，回车至六张卡 816、818、821、817、824 ms，中位 818 ms；点击博客卡至首行 265、283、293、270、271 ms，中位 271 ms。相对上一轮中位数分别 +18 和 -2 ms。主脚本 1,421,596 字节，CSS 24,031 字节。计时含浏览器等待，和其他测试有并行时段，不能据此推断生产性能或认定差异显著。
- `admin-version-browser` 用同一普通制品执行 `tests/admin_install.py --binary <程序> --module blog --module forum --browser --create-admin --database-sessions --database-queue`，验证首位管理员、头像、成员组织树、会话、队列监控、失败任务重试、博客历史恢复、两模块并发编辑冲突和撤权。初次测试按作者笼统转移记录，把已进回收站的浏览器样本也算入。改为先断言该作者仅有指定的一条正常记录，再按编号与未删除条件变更，仍断言仅更新一行，并核对已删除样本作者、版本和删除时间不变。两次重跑在 `fixture.missing` 失败任务回放时因调试制品触及 Worker 默认 128 MiB 上限退出 12；安装夹具显式 `--memory=256`，保留内存检查，要求正常清空退出。框架默认值未改，不宣称 128 MiB 可稳定跑完整调试制品。
- `--final-checks` 和上述复验均退出 0。原始日志 `target/tmp/admin-relations/{modes28,cold28,probe28,profile28,install28*,strict28}.log`。未测 Windows、Linux 发布制品、独立冷编每个功能组合和生产吞吐。

## 2026-12-20 新增分步、编辑标签页与离开确认 {#form-flow}

`b98617b5d` 后的 macOS ARM 隔离源码，参照 [Filament Tabs](https://filamentphp.com/docs/4.x/schemas/tabs) 和 [Wizard](https://filamentphp.com/docs/4.x/schemas/wizards)，复用现有 Ant Design Form、Tabs、Steps 和 Divider。配置只改变已授权分区的显示和前进校验，不增加接口或写入阶段。编辑布局默认继承新增布局，论坛使用分隔线，生成的文章资源演示两种布局。

- 根构建守卫 `admin-relations`，`cargo build --locked --features admin,blog,forum`。用 `tests/admin_generate.py` 定制的 Article 宿主同步 `tests/access.rs` 的分区后 `cargo build -p openrust --locked --features admin`。`tests/admin_bulk_browser.py <制品> sqlite|mysql|pgsql` 逐库用 Chromium 390 新增、1440 编辑。首步空标题拦截、回车前进、返回保留正文、整表仅一次 POST；编辑时切到正文页后提交 101 字标题收到 422，回到标题页且保留正文，修正后 PATCH 并由另一客户端读回。三库的原有跨页动作与反序并发发布均通过。
- `tests/admin_navigation.py <三包制品>` 验证编辑标签抽屉按 Escape 取消、浏览器后退取消时恢复完整分页网址与未保存输入，确认后可回到控制台。桌面站内切页和手机直达各 36 项通过。`tests/admin_relations.py` 验证论坛分隔线、博客主子表及四档宽度、回收站和并发冲突。独立页面使用浏览器原生离开提示，浏览器强制关闭、断电不保证恢复，未做草稿持久化。
- `npm run build`、Admin 全特性 53 项和无默认特性 41 项、`--final-checks`、三语文档构建、浏览器及两种基址各 6906 个链接检查通过，以上命令退出 0。手工预览各忽略 3、2 项。日志 `target/tmp/admin-relations/{ui27,combined27,articles27,flow27-*,rel27,nav27,b27-*,docs27}.log`。前端构建仍提示大分块及依赖模块的客户端指令，未关闭检查。未验其他浏览器、Windows、用户现场。

## 2026-12-20 动作状态、详情操作与筛选 {#action-states}

`1d1e08e3b` 后的隔离源码，macOS ARM。参考 [Filament 动作](https://filamentphp.com/docs/4.x/actions/overview) 和 [React Admin 保存查询](https://marmelab.com/react-admin/FilteringTutorial.html)。沿用 Resource、Gate、事务、ProTable 和浏览器偏好，未加入依赖。独立客户端可从 `admin:openapi` 的单条和批量操作读取 `x-admin-action-state`；实际资格始终由服务端判断。

- 每个动作可以限定一个公开文本列和多个允许值。先验证作用域、锁定目标，按原始值逐项核对，再调用业务处理器。状态不符或目标不可见时返回 404。SQLite `NOCASE` 列中 `SHIP` 与 `ship` 未被误判为相同，第二项不符时回调次数为零，两项符合时各执行一次。全特性 53 项通过、手动预览 3 项忽略，无默认特性 41 项通过、手动预览 2 项忽略。
- 使用 `tests/admin_generate.py` 的定制宿主，重编 `cargo build -p openrust --locked --features admin`。`tests/admin_bulk_browser.py <二进制> [sqlite|mysql|pgsql]` 在三库分别实测保存筛选、重载、移除与篡改、跨页选择、批量提交、详情发布、状态按钮、删除末页及并发竞争。双进程按相反的编号顺序同时发布两条记录，只有一次 200，另一次 404。核对所有目标的实际状态。数据库为临时 SQLite、项目 MySQL 及 PostgreSQL 夹具。
- `cargo build --locked --features admin,blog,forum` 后运行 `tests/admin_navigation.py`，在内嵌资源上逐一检查当前管理员可见的 36 个侧栏链接，1440 桌面站内切换和 390 手机直达各一遍，核对标题、错误响应及横向溢出。统一首页侧栏与主内容名称。此处只计当前三包侧栏，66 项规格的业务验收另计。`tests/admin_layout.py` 首装、改密、重启、授权和审计，以及 `tests/admin_relations.py` 四宽度表单和关联编辑通过。三库 `tests/admin_databases.py` 双副本实测覆盖数值主键的[登录审计筛选](activitylog/README.md#numeric-actor)，修复见 `b5e04fab6`。下述检查及上述命令均经根构建守卫运行，退出码 0。
- `npm run build`、`--final-checks` 和三语文档内容、构建、浏览器与 6906 个链接检查通过。未验 Windows、真实站点和其他浏览器。保存筛选按账号、站点、资源及回收站区分，存于当前浏览器，不跨设备同步。只保存主动命名的查询参数，共用设备避免敏感词。

## 2026-12-20 表单布局、全屏和跨页操作 {#resource-layout}

`86aa7aa0c` 后的隔离源码，macOS ARM，构建守卫工作流 `admin-relations` 等。管理资源是本仓扩展。参考 [Filament 分区](https://filamentphp.com/docs/4.x/schemas/sections) 与 [Ant Design 表格选中项](https://ant.design/components/table/)，复用字段授权、原生折叠元素和 ProTable。`Resource::FORM_SECTIONS` 不改变写入规则和授权范围，未分组控件保留原顺序。全屏采用当前编辑页内的布局切换。

- `cargo build --locked --features admin,blog,forum`、前端 `npm run build`、`tests/admin_relations.py <应用>` 通过。Chromium 实际登录，验证博客中键盘折叠、恢复、全屏保留输入、主子表与分类标签回填、错误保留、回收站、详情地址、抽屉连续编辑及论坛创建读回。首次创建后自动跳转导致 Playwright 无法再取响应体。保留 201 断言，改用另一登录会话搜索唯一记录并取得详情，核对标题、类型及正文，再跑全流程通过。1440/1024/768/390 像素无页面横向溢出，1440 双栏，390 单栏。截图在隔离目录 `target/tmp/admin-relations/selects-*.png`。Vite 大包提醒仍在。
- `tests/admin_databases.py --binary <应用> --driver <驱动> --require-modules` 在隔离 SQLite、MySQL 和 PostgreSQL 验证双进程授权。撤销标签读取后分区只剩分类，撤销两者后整组消失。`admin:openapi` 生成的类型通过严格 TypeScript 检查，`tests/admin_relations_client.mts` 实际读写通过。
- `tests/admin_generate.py` 定制的 Article 宿主重编 `--features admin`，`tests/admin_bulk_browser.py <应用>` 验跨页回选、修改搜索后清空、批量确认、响应与逐条读回。绑定本次查询，最多 100 条，版本列取首次勾选的值。
- 测试期间触及 32 GB 停线，守卫退出 75，持锁释放 68,093,644,800 字节，复查可用 99,937,107,968 字节后重跑。守卫 `--package openrust-admin` 全特性 52 项通过、3 个手工预览忽略，无默认特性 40 项通过、2 个手工预览忽略。`--final-checks` 与三语内容、VitePress、浏览器和 6903 个链接检查均退出 0。未验 Windows、其他浏览器或用户现场。Tabs、步骤表单及可视化生成尚有缺口。

## 2026-12-20 生成预览和定制保护 {#generator-preview}

基线 `8a69827f2`。核对固定框架 `e67594d1f` 的 `docs/console.md`、`crates/console/src/console/output.rs`、`tests/console.rs` 与 [Filament 的资源生成](https://filamentphp.com/docs/4.x/resources/overview)。本仓继续由 `model:show`、Schema、`source_edit` 和资源模板装配管理资源。`--dry-run` 只读列出将登记的模块、候选源码及首个差异行，无写锁文件，无覆盖模式，也不回显定制文件。`--exclude` 须与 `--generate` 同用。可空列允许清空，短单行列注释作为标签。

- macOS ARM，隔离 `admin-relations`。同步旧时间戳导致首次测试误用了不含新选项的程序，刷新隔离生成器源文件的修改时间后重新构建并核对实际命令。`cargo build --locked --features admin,blog,forum` 与 `tests/admin_resource_preview.py --binary <应用> --driver <驱动>` 退出 0。SQLite、临时 MySQL 8.4.13 和 PostgreSQL 18.7 均验自定义列、拒绝主键与未知列、可空、敏感列跳过、同内容及冲突、软链接拒绝和原数据保存。两种服务器数据库另验列注释。
- `tests/admin_generate.py` 首次把请求中的 content 排除，导致无效请求提前 422。改成分别验证未知字段 422 和有效请求范围拒绝 403。隔离应用重跑退出 0，生成 Article、Product，验证自定义后预览不泄露源码，重编纯 API、UI、停用三种模式和独立客户端。
- `tests/admin_modules.py <应用> --compile` 在独立 Shop 模块验证排除预览不写入，原位重跑保护定制，重编及实际 CRUD。`--final-checks`、三语内容、构建、浏览器和链接检查通过。未验 Windows 或现场定制。自定义连接、非自增主键、软删模型和全局作用域仍需手写资源。此项不代表可视化生成器已完成。

## 2026-12-20 主表局部更新与联动必填 {#linked-fields}

从 `5131f11a3` 核对固定框架 `e67594d1f` 的 `docs/validation.md`、`crates/http/src/validation/rules.rs` 与 `macros/validation/src/validation/tests.rs`。表单采用 [Form.Item dependencies](https://ant.design/components/form/)。Admin 用本仓 `Rule::required_if_parameters()` 取得已解析的来源和候选值。它是本仓只读扩展，支持多个匹配值和带引号的逗号。规则声明仍由 Validator 执行。

- 同表单可写字段的 `required_if` 在现有锁定查询中补列，不增加查询。受保护字段不得参与，子表逐行处理。`PATCH` 仅验证受本次变更影响的条件，不覆盖未提交字段，不将补读值加入业务回调。创建和更新均有 `x-admin-required-if`，创建另给 `allOf`。
- macOS ARM，隔离 `admin-relations`。`cargo test --locked -p openrust-admin --all-features --test access conditions` 退出 0，覆盖创建、只改触发项、只清空目标、两个来源、多值、CSV、直接读回和回调隔离。`--package openrust-admin` 完整 52 通过 3 忽略，最小 40 通过 2 忽略，严格 Clippy 通过。
- 仅隔离应用在博客摘要声明 `nullable|required_if:title,Special|string|max:500`，`cargo build --locked --features admin,blog,forum`。`tests/admin_databases.py --require-modules --linked-summary` 用 SQLite、临时 MySQL 和 PostgreSQL 各两进程，三组退出 0。失败 422、版本不变、其他进程读回原值，补填后成功。`npm run build` 和 `tests/admin_relations.py <binary> --linked-summary` 退出 0，真实 Chromium 核对联动提示、撤销条件、子项、回收站和连续编辑。
- 移除夹具规则后，32 GB 停线中止重编，守卫持锁释放 70,086,610,944 字节。再构建及正式版 Chromium 复验成功，`admin:openapi`、类型生成、`tsc --strict` 与独立客户端 HTTP 通过。`--final-checks` 和三语内容、构建、浏览器、链接检查退出 0。未验跨表条件、跨字段自定义闭包或用户现场。

## 2026-12-20 资源回收站 {#resource-trash}

基线 `766dcf0e2`。核对固定框架 `e67594d1f` 的 `docs/models.md`、`crates/database/src/model/{query,lifecycle}.rs`、`tests/models.rs` 中删除和查询生命周期。参考 [Filament 删除权限](https://filamentphp.com/docs/4.x/resources/deleting-records) 与[模型软删除](https://laravel.com/docs/12.x/eloquent#soft-deleting)。本项为 Admin 的 Builder 资源能力，未声称上游具有同名 Admin API。

- `Resource::DELETED_AT` 限有版本的非树形资源。启用博客或论坛后分别运行 `module:migrate Blog --force`、`module:migrate Forum --force`，核对角色的 `view_trashed`、`restore_deleted`、`force_delete`。普通 DELETE 移入，`before_restore` 可拒绝恢复，永久删除才清理子项、中间表和历史。权限、版本锁、事务和提交后事件沿用资源管道。正文版本恢复和恢复删除分开。
- macOS ARM，隔离工作流 `admin-relations`，`cargo build --locked --features admin,blog,forum` 成功。`tests/admin_databases.py --require-modules` 在 SQLite、临时 MySQL 和 PostgreSQL 均退出 0。`check_trash` 验两个模块两个进程竞争，移入、恢复和永久删除各仅一次成功，越权不可见、撤权 403、旧版 409。`check_children`、`check_selects` 和 `check_draft_history` 分别核对保留与清理。三库测后只修正接口描述、界面及注释，数据库路径相同。
- 类型客户端发现 OpenAPI 漏了操作路径的 `record` 参数，修正后 `artisan admin:openapi`、`openapi-typescript`、`tsc --strict` 和 `node` 实际操作全部通过。`npm run build`、`tests/admin_relations.py` 退出 0。Chromium 验证文章移入、刷新、恢复、二次确认永久删除。`--package openrust-admin` 完整 51 通过、3 忽略，最小 39 通过、2 忽略。`--final-checks`、三语内容、构建、浏览器和链接检查通过。未验树形回收、批量永久删除、论坛专属界面和用户现场。

## 2026-12-20 详情直达与连续编辑 {#editor-navigation}

在 `4718c0fdb` 上更新资源编辑器，沿用既有增改、详情 API 与版本协议。详情使用 `record` 参数，关闭时保留原筛选。保存下拉菜单按查看、修改和新增权限生成。新建后继续编辑会重新读回服务端编号、版本、授权字段和子项，继续新增会清空上一条的输入。

- macOS ARM，隔离 `admin-rel-ui` 的 `npm run build`、`admin-relations` 的 `cargo build --locked --features admin,blog,forum` 和 `--final-checks` 退出 0。`admin-rel-ui-web` 的 `tests/admin_relations.py` 用真实 Chromium 和 SQLite 站点验证查看按钮、双击、刷新、返回带搜索条件的列表、博客独立页与标签抽屉的连续操作。并行客户端改稿后，旧表单点「保存并新增」收到 409，仍保留原输入、子项和另一端已提交的标题。覆盖 1440、1024、768、390，另验暗色 390。未覆盖真实移动设备及每种语言的逐屏交互。
- 三语 `packages/admin#editor-navigation` 内容检查、VitePress 构建、浏览器与范围检查退出 0，两个部署路径各通过 6894 个链接。全功能和最小功能 Rust 套件复用上批结果，本批无 Rust 接口或数据库改动。

## 2026-12-20 分类、标签及关联选择 {#relation-selects}

以 `20e88252f` 为基线，沿用上一批固定版关系源码。现有 `BelongsTo` 负责只读投影，写入使用资源级 `RelationSelect`。授权候选复用目标资源的列表权限、查询范围与分页，变更在父记录版本锁内同时复查新旧目标。分类采用可空外键，标签用有唯一约束的双键中间表，只增删差集。多态子项沿用 [Shop 验收](#child-rows)。已有站点先执行 `./artisan module:migrate Blog --force`，按角色授予分类和标签列表权限。恢复旧正文不回滚当前关系。

- macOS ARM 隔离 `admin-relations`，`cargo build --locked --features admin,blog,forum`、`npm run build`、`tests/admin_relations.py` 退出 0。B04/B05 定位真实菜单。实测分页、搜索、回显、移除、提交和详情，1440/1024/768/390 无页面横溢。首次展开时空搜索被转换为 null，已修复，并保留数组拒绝回归。分类固定选项新建时预选，子表默认网页，重排后书籍保持原值。18 种宿主分类翻译由包加载，分类树回归验英文和必填字段，未逐个检查其余语言的界面。
- 独立客户端从 `artisan admin:openapi` 生成类型，`tsc --strict` 及 `node` 执行 `tests/admin_relations_client.mts` 均为 0。实测创建分类、标签、搜索、关联写入、详情、清空及删除，无需请求表单描述。
- `tests/admin_databases.py --require-modules` 以同一二进制复跑 SQLite、隔离 MySQL、PostgreSQL，三组退出 0。`check_selects` 验作者范围、拒绝伪造及重复、数量上限、跨进程撤权、隐藏不可见关联、保留未提交字段、409 冲突与解除引用。非法明细和非法关联均未留下部分修改。中间轮旧程序配新测试的失败不计为通过。
- `--package openrust-admin` 的完整组合 51 通过、3 忽略，最小组合 39 通过、2 忽略。`--final-checks` 格式与全工作区严格 Clippy 均通过。三语内容、构建、浏览器、范围及链接检查通过，两种部署路径各 6891 个锚点链接。未验跨连接关联、带业务字段的中间表、完整投稿链和用户现场。

## 2026-12-20 主子表与逐行联动 {#child-rows}

在 `0407d00de` 上验收 R1/R2，macOS ARM，隔离工作流 `admin-relations`。核对固定版框架 `e67594d1f` 的 `docs/model-relationships.md`、`crates/database/src/model/relation.rs` 与 `tests/model_relations.rs`，参考 [Filament 子表](https://filamentphp.com/docs/4.x/forms/repeater) 和 [Form.List](https://ant.design/components/form/)。复用现有验证、记录授权、事务、版本与前端表单。`Resource::HAS_MANY` 只编辑有上限的完整明细，不能把分页结果当全集提交。

- `cargo build --locked --features admin,blog,forum` 后以双进程执行 `tests/admin_databases.py --require-modules`，SQLite、隔离 MySQL 和 PostgreSQL 均退出 0。`check_children` 验文章、修订与资料行同事务，异主或重复编号不改原文，旧版本 409，缺少网址定位 `references.1.url`，省略保留，空数组清空，排序保留编号，删除不影响另一篇。
- `tests/admin_modules.py <binary> --compile` 从隔离源码生成 Shop，编译后在 SQLite 用真实 HTTP 验证规格、价格、归属、库存提醒和删除。同编号不同类型的行保留，跨类型更新被拒，退出 0。商品资源拥有子表声明，提醒页面仅展示。
- `npm run build` 与 `tests/admin_relations.py` 退出 0。Chromium 在 1440、1024、768、390 检查编辑器，实测创建、联动、重排与详情。初测排序时丢失编号，已将编号注册为隐藏表单字段并复验原编号。`artisan admin:openapi` → `openapi-typescript` → `tsc --strict` → Node 执行 `tests/admin_relations_client.mts` 退出 0，客户端不依赖 UI 描述。
- `--package openrust-admin` 的 `--all-features` 51 通过、3 忽略，`--no-default-features` 39 通过、2 忽略，`--final-checks` 格式与严格 Clippy 通过。三语 `packages/admin#child-rows` 的内容、构建、浏览器、链接检查退出 0。未覆盖真实用户现场、无限明细与跨库写入。

## 2026-12-19 博客草稿修订与恢复 {#blog-history}

基线 `c4062f1bf`，macOS。`modules/blog` 新增迁移 `2026_12_19_010001_create_blog_article_revisions`，以文章编号和版本唯一定位修订。包内资源、服务和仓储复用 Admin 详情区块、写入事务、版本检查及行操作。`EDIT_ACTIONS` 要求动作权限、更新权限、两种记录范围和完整表单授权。只恢复标题、摘要、正文，当前作者保持不变。开发库需运行博客迁移并核对角色授权，不回填历史。论坛只做并发校验。

以下在隔离源码通过构建守卫，最终退出 0。除文档外日志在 `target/tmp/admin-lifecycle/`。

- `admin-lifecycle` 运行 `cargo build --locked --features admin,blog,forum`，复制为 `versions-app/history-admin`。`admin-modules-cli` 运行 `python3 -B tests/admin_modules.py <制品>` 验证定向迁移、重跑和模块隔离。`tests/admin_modes.py` 重编六组，验证未启用时没有修订表，博客单开及与论坛同装、停用与重新启用后修订内容和详情保持。见 `build18.log`、`modules18.log`、`modes18.log`。
- `admin-modules-db` 运行 `python3 -B tests/admin_databases.py --binary <制品> --driver <sqlite|mysql|pgsql> --require-modules`。使用临时 SQLite 和 `tests/{mysql,postgres}_acceptance.py --` 隔离夹具。实测迁移、重跑、回滚和双进程同版恢复，一次 200、一次 409。越范围的详情与动作返回 404，撤回更新或恢复权限后按钮从 Schema 消失，接口返回 403。指定当前版返回 422，本篇缺少来源时即使另篇有同一版本也返回 404，事务回滚且计数不变。保存到第 23 版时只列最近 20 条，最早展示的第 4 版保留来源标记，修正首轮断言后完整比对顺序。可恢复窗口外的第 2 版，删除只清理本篇修订。见 `timeline-{sqlite,mysql,pgsql}.log`。
- 在隔离副本额外声明 `PROTECTED_FIELDS = &["summary"]` 重编，`admin-summary-db` 用 SQLite 增加 `--protected-summary` 验证撤回读或写权限均不可恢复、重新授权可编辑，退出 0。恢复隔离源码后与工作区比对一致。见 `protected18.log`。
- `admin-version-browser` 运行 `tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue`。核对三语动作和参数标签、网页恢复及修订时间线、两个模块的过期编辑与删除。见 `web18.log`。
- `--final-checks`、`--package openrust-admin --all-features` 与 `--package openrust-admin --no-default-features` 分别通过全工作区格式和严格 Clippy、51 项及 39 项包测试，后两组手动入口分别跳过 3 项和 2 项。`admin-modules-docs` 三语构建及双基址浏览器和章节检查通过，各 6885 条锚点。见 `strict18.log`、`all18.log`、`min18.log` 和 `target/tmp/admin-resource-hooks/docs18.log`。

仅覆盖后台草稿。删除草稿会删除其修订。尚未交付回收站、自动保存、公开发布快照与审核流程，不据此关闭 BLOG-02 或完整后台验收。

## 2026-12-19 记录级详情区块 {#record-blocks}

基线 `fa4cab885`，macOS，隔离源码与临时 SQLite。以下检查均经构建守卫，最终退出 0。

- `admin-lifecycle` 运行 `--package openrust-admin --all-features` 和 `--package openrust-admin --no-default-features`，分别 51 项和 39 项通过，另有 3 项和 2 项手动入口未随套件运行。`--final-checks` 通过全仓格式和严格 Clippy。`PrivateArticles` 限制字段后，详情与组件同样只得到编号和可见正文。未传参数时没有 `blocks`，不存在的记录返回 404。
- `admin-modules-ui` 运行 `npm run build --prefix vendor/openrust-admin/resources/js`。启动 `cargo test --locked -p openrust-admin --all-features --test access -- --ignored --exact browser_preview --nocapture`，`tests/admin_browser.py` 在 WebKit iPhone 13、Chromium Pixel 5 与 Firefox 桌面验证目录详情中的名称、版本和原有静态区块。`tests/admin_articles.py` 通过。用 `openapi-typescript` 从预览契约生成独立客户端，`tests/admin_client.mts` 修正重复插入的断言后，`tsc --strict --noEmit` 与 Node 实际请求均通过，普通详情没有区块，显式请求未实现钩子的资源返回空数组。
- `admin-modules-docs` 运行三语 VitePress 构建、`check_browser.mjs` 和 `check_scope.mjs`，两种基址各通过 6885 条章节锚点。详见 `target/tmp/admin-lifecycle/{action17,min17,strict17,record-web,record-client}.log`、`target/tmp/admin-modules-main/ui17.log` 与 `target/tmp/admin-resource-hooks/docs17.log`。本轮验证区块契约，额外查询须由模块独立授权，尚未覆盖文章版本恢复。

## 2026-12-19 同机查询和页面基线 {#page-baseline}

基线 `1cd578d55`，macOS，本地 dev 构建，Chromium 153.0.8010.12，1440 × 900，临时 SQLite 与文件会话。`admin-page-profile` 守卫运行 `python3 -B tests/admin_profile.py --binary <普通制品> --probe <计数制品>` 退出 0，日志 `target/tmp/admin-lifecycle/profile.log`。两个制品均用隔离源码 `cargo build --locked --features admin,blog,forum`。普通制品与[首登验收](#first-site)相同。仅测试副本在 `app/http/middleware/mod.rs` 的 `default_middleware` 内使用下列代码生成计数制品，计数器只用于串行请求。测完恢复隔离源码并完成 `--final-checks`，退出 0。应用和交付制品不带探针。

```rust
    use openrust::support::facades::Db;
    Db::flush_query_log().expect("清空隔离查询记录");
    Db::enable_query_log().expect("开始记录");
    let response = next.run(request).await;
    Db::disable_query_log().expect("停止记录");
    let count = Db::get_query_log().expect("读取查询记录").len();
    response.with_header("X-Test-Sql", count.to_string())
```

各 100 篇文章、100 条主题、100 名其他成员。三个接口用每页 1、20、100 条各请求 6 次，核对响应条数和默认连接的 SQL 数。博客各 5 次，论坛各 5 次，成员各 19 次，54 个响应均未随页长增加查询。此计数限 Web 中间件包围的执行区间，未测复杂关联、任职或大表。

普通制品连同一站点，五个独立浏览器上下文，从密码框回车到六张卡出现分别为 802、800、795、800、801 ms，中位 800 ms。从点击博客统计卡到首行可见分别为 273、268、273、274、293 ms，中位 273 ms。含 Playwright 自动等待，测试账号使用低成本散列，仅用于同机回归。应用主分块 1,401,315 字节，CSS 21,781 字节，未压缩传输统计。未测生产吞吐、冷编译和多端同条件对比。

## 2026-12-19 同一新站的重启复验 {#first-restart}

基线 `2bd48e44d`。在 macOS 上沿用[新站](#first-site)编译产物和 Chromium 入口，独立临时 SQLite。`admin-fresh-ui` 再跑 `python3 -B tests/admin_layout.py --binary <versions-app/first-admin>` 退出 0。`admin-lifecycle` 守卫 `--final-checks` 退出 0，日志在 `target/tmp/admin-lifecycle/restart-{layout,strict}.log`。

- 同一管理员走 HTTP 修改站名、后台标题与 Logo，修改自己的密码后旧会话访问 `me` 返回 401。使用新密码重新登录，创建紧急待办，记录迁移账本后停止应用。
- 同一目录与数据库再次执行 `migrate --force`，迁移编号及顺序不变。换端口启动新进程，校验登录页 Logo 路径和图片字节，使用新密码登录，工作台和详情读取原待办，设置读回站名和后台标题。两个配置事件和改密事件均有 204，审计响应不包含新旧口令。
- 本例使用临时宿主自有的本地图片和预置用户，首位管理员由 `admin:user 1` 授权。交互建号另见[安装与三语切换](#module-locales)。未覆盖远程存储、机器重启或跨版本升级。

## 2026-12-19 新站和作者工作台 {#first-site}

基线 `f11fd6e52`，macOS，`admin-modules-ui` 的 `npm run build`、`admin-lifecycle` 的 `cargo build --locked --features admin,blog,forum` 退出 0。先前空站 1440 宽度的第六张卡单独换行，作者需要先进入空列表才能新增。现在按可用宽度排列六张卡。工作台只在当前计数为零、无图表字段、可创建且有独立编辑页时给出创建入口。切换资源时校验 Schema 对应资源，保留服务端授权。

- `admin-fresh-ui` 在隔离源码执行 `python3 -B tests/admin_layout.py --binary <versions-app/first-admin>` 退出 0。新建 SQLite、迁移、首位管理员授权、真实 HTTP 与 Chromium 登录。桌面 1440 六卡同行，手机 390 三行。成员目录为空时无示例账号。新增仅有博客权限的作者，菜单不含论坛与角色，直达论坛 Schema 与成员接口 403。两种宽度从首页新建入口进入编辑器，填写标题、摘要、正文，保存按钮完整可见。
- 作者降为只读后重新登录，保留列表入口、不显示新建，先前会话创建请求 403。移除角色后读取也返回 403，最终文章表为空。此项专验未提交输入和权限，实际保存及冲突见[业务编辑器](#module-versions)。八张截图在该隔离源码 `target/tmp/admin-layout/` 的 `first-login`、`empty-users`、`author-home` 和 `author-blog`。
- 按[首轮样板](#screen-review)复跑四种宽度布局与三浏览器、`--final-checks`、三语文档构建及双基址导航检查，均退出 0。日志见 `target/tmp/admin-lifecycle/home-*.log` 和 `target/tmp/admin-resource-hooks/docs14.log`。未替代全部角色组合、真实发稿或用户现场评审。

## 2026-12-19 模块语言资源 {#module-locales}

基线 `1ce2f65c4`，macOS。复查[业务表单](#member-tree)时发现英文后台仍显示简中资源名和字段名。博客与论坛各自通过 Provider 装配 `lang/{en,zh-Hans,zh-Hant}/admin.json`，`Resource::TRANSLATIONS` 指定包内分组。运行期菜单、权限说明、数据范围与 HTTP Schema 跟随请求语言，字段和枚举提交值不变。字典在默认翻译后投影，已保存菜单仍使用管理员填写的名称。

- `admin-lifecycle` 隔离源码 `cargo build --locked --features admin,blog,forum`，独立制品 `versions-app/translated-admin`。`admin-lang-browser` 用[并发编辑](#module-versions)的安装参数复验，`tests/admin_install.py` 退出 0。同一会话按英文、简中、繁中、英文顺序检查菜单、权限说明、范围、标题和论坛类型的选项与表单标签。保存自定义选项后，英文字典与真实编辑器都显示 Community discussion。两个真实编辑页再次验证并发冲突。
- 守卫 `--package openrust-admin` 组合 `--all-features` 与 `--no-default-features` 分别通过 51 与 39 项，手工入口忽略 3 与 2 项。`--final-checks` 退出 0。三语文档构建及两个基址的浏览器与导航检查退出 0，各 6885 条锚点。日志在 `target/tmp/admin-lifecycle/lang-*.log` 和 `target/tmp/admin-resource-hooks/docs13.log`。
- 本批只验三种模块语言。其余语言沿用框架回退。静态 OpenAPI、应用自定义动作文案和用户录入的数据按原文保留。

## 2026-12-19 Shop 模块二次开发 {#shop-consumer}

macOS，`admin-lifecycle` 守卫在 `58f4b5878` 归档宿主运行 `python3 -B tests/admin_modules.py <versions-app/member-admin> --compile`，入口制品含 `9f9a5eeed` 的界面。隔离 SQLite，退出 0。`target/tmp/admin-lifecycle/shop.log` 记录 Shop 与模块套件均通过。

- 实测 `make:module Shop`、安装和重跑、模板模型和控制器、填充、编译后新增迁移、`module:migrate Shop --force`。`make:admin-resource Product --module=Shop --generate` 只生成声明的字段，生成后默认拒绝。模块追加 `tests/fixtures/admin/shop.stub` 的范围、版本、标题规范化、负库存拒绝与 Page 后重跑生成命令被拒绝，逐文件比较模块源码不变。锁定重编后公开商品接口，后台源码与前端均无需修改。
- 全量迁移后运行 `admin:user 1`，真实 HTTP 会话校验商城分组、提醒顺序和列表，另一位商户的低库存商品直达返回 404，计数为 0。伪造所有者和负库存均 422。新建自动去掉标题空白，库存提醒变为 1。补货后旧版本删除 409，提醒归零。新版删除后只保留另一位商户的商品。
- `--final-checks`、三语 VitePress 构建与两组浏览器检查退出 0，双基址各 6885 条锚点。本例只验模块二开和 HTTP 消费，未实现完整电商业务，未以此替代后台版本恢复或跨库验收。

## 2026-12-19 组织树和业务模块编辑页 {#member-tree}

基线 `58f4b5878`，macOS，隔离应用 `cargo build --locked --features admin,blog,forum`。按[并发编辑](#module-versions)相同参数运行 `tests/admin_install.py`，使用 `versions-app/member-admin` 和独立 SQLite。`admin-member-browser` 退出 0。见 `target/tmp/admin-lifecycle/member-install.log`。

- U01 在组织管理授权返回组织数据后，宽屏使用现有任职目录组成左侧树，搜索保留同名部门的上级路径。搜索 Local、选中后刷新、回显深层节点均通过。切换 Publishing 后真实成员接口只返回 Reader，包含 Newsroom、Local、Desk 的完整路径。缩到 390 像素后切换任职选择器，条件保留，未放宽服务端筛选。
- `tests/admin_layout.py` 在 1440、1024、768、390 四种宽度核对工作台、用户列表和预览文章。初版发现宽屏刷新按钮单独换行，调整后检查操作同行、组织树显隐、窄屏筛选和整页无横向溢出。`tests/admin_install.py` 登录后在相同四种宽度打开真实博客草稿及论坛发帖表单，保留标题、保存按钮完整可见，检查整页宽度，继续提交并验证冲突。两组截图分别在各自隔离源码的 `target/tmp/admin-layout/`。
- 前端 `npm run build`、`tests/admin_browser.py` 的 WebKit、Chromium 与 Firefox、守卫 `--final-checks`、三语 VitePress 构建与双基址导航验收均退出 0。双基址各 6885 条锚点。英文界面仍有模块标题和字段来自简中声明，待按模块语言包修正。仍需不同角色、空站、完整编辑流程和用户现场复验。

## 2026-12-19 博客与论坛并发编辑 {#module-versions}

基线 `f6aeaaca2`，macOS，从根经过构建守卫运行。`admin-lifecycle` 隔离源码 `cargo build --locked --features admin,blog,forum`，复制本轮独立二进制到 `versions-app/serialized-admin`。博客与论坛的建表基线各加一列 `revision`，初值 1。已有开发库先按三语教程补列，未修改用户库。此列只做并发校验，不保存历史正文。

- `admin-modules-db` 运行 `tests/admin_databases.py --binary <本轮产物> --driver <sqlite|mysql|pgsql> --require-modules`。SQLite 临时文件、MySQL 8.4.13 和 PostgreSQL 18.7 隔离夹具分别退出 0。首轮 SQLite 同版本双副本提交曾返回 500。修复后先在资源所选连接内用零行更新取得 SQLite 写锁，随后查范围、校验版本并条件写入。三库两模块共六组并发各得一次 200、一次 409，回读获胜标题及版本 2。旧版本删除 409，正常更新至 3，撤权后 404。缺版本或直接改版本均 422。
- `admin-summary-db` 在独立源码将博客摘要设为受保护字段，重编后另跑 SQLite `--protected-summary`，字段授权、表格投影及跨节点撤权退出 0。`tests/admin_modes.py` 六组重编和 HTTP 检查退出 0，停用重启用后草稿及版本保留。
- `admin-version-browser` 运行 `tests/admin_install.py --binary <本轮产物> --module blog --module forum --browser --create-admin --database-sessions --database-queue`，两个编辑器均通过冲突保留输入、过期删除和刷新后操作，安装与 HTTP 退出 0。日志在 `target/tmp/admin-lifecycle/` 下的 `versions-{sqlite,mysql,pgsql}.log`、`protected-db.log`、`final-modes.log` 及 `final-install.log`。
- `admin-resource-hooks` 的 `--package openrust-admin` 分别加 `--all-features`、`--no-default-features`，通过 51 与 39 项，手工入口忽略 3 与 2 项。`--final-checks` 退出 0。三语文档构建和浏览器导航检查通过，双基址各 6885 条锚点。未覆盖离线编辑合并及历史版本恢复。

## 2026-12-19 资源页面区块 {#resource-slots}

基线 `f3f911d3f`，macOS，按[动作验收](#action-input)启动 SQLite 预览和独立客户端。`Resource::blocks` 在资源 Schema 请求通过列表授权后复用已有 `Block`。页头与工具栏可按当前账号定制。新增需要创建权限，详情需要查看权限，编辑同时需要查看和更新。只传账号，不传原始记录或未授权字段。

- `admin-resource-hooks` 通过 `--package openrust-admin --all-features`、`--package openrust-admin --no-default-features` 和 `--final-checks`，退出 0。包测试分别 51 与 39 项通过，手工入口忽略 3 与 2 项。商品目录实测撤掉查看和新增后仅返回页头和工具栏，角色未获准的区块从响应中消失。
- 前端类型检查、打包、`tests/admin_browser.py`、`tests/admin_articles.py`、独立 TypeScript 客户端和 OpenAPI 消费验证退出 0。WebKit、Chromium、Firefox 验证页头组件拿到当前账号，工具栏说明、新增及编辑提示、详情纯文本显示，标签未作为 HTML 解析。
- 三语 VitePress 构建、桌面与移动端浏览及导航检查退出 0，两个基址各 6885 条章节锚点。当前为资源级位置，未提供携带具体记录的版本时间线和任意运行脚本。

## 2026-12-19 安装器与模块生命周期 {#module-roundtrip}

macOS，通过 `python3 -B tests/build_guard.py --workflow admin-lifecycle --source target/tmp/admin-lifecycle/src -- python3 -B tests/extension_management_acceptance.py --feature admin-api --feature admin --feature blog --feature forum` 在隔离源码、临时 SQLite 上实测。重跑的后台包与 `a93a5efce` 一致，其余应用代码沿用 `036fc0da2`，不含后续资源插槽。工作流 `retry.log` 退出 0，四个 `extension-management-*.log` 记录实际命令及退出码。安装器逻辑未改动。

首次运行博客和论坛成功，两个后台模式在 `GET /api/admin/v1/session` 返回 500。原脚本仅迁移了启用前的基础表。会话入口读取安全策略，启用设置后需迁移设置及后台表。按安装文档先确认安装器未改原账本，重编后再显式 `migrate --force`，日志确认 `create_settings_table` 和 `create_admin_tables` 执行成功。用 `admin:user 1` 授予隔离账号权限，四组完整重跑均通过。

| 入口 | 启用与重装 | 停用重编 |
| --- | --- | --- |
| `install:admin --api-only` | 会话 200 含 CSRF，页面与脚本样式 404 | 会话及 UI 均 404 |
| `install:admin` | 会话与角色页面 200，核对页面禁缓存、脚本样式哈希与 ETag、版本化 URL 缓存。拒绝直接覆盖成纯 API | 会话、页面与资产均 404 |
| `install:blog` | 仅博客表，访客文章接口 401，论坛接口 404 | 两个接口均 404 |
| `install:forum` | 仅论坛表，访客话题接口 401，博客接口 404 | 两个接口均 404 |

两业务模块均核对 `module:install` 重入、`uninstall:*` 后 `module:disable` 重入、`module:enable` 重新启用。四组都检查默认特性与运行中二进制的差异，停用、重装及再次迁移后角色绑定与迁移账本逐行不变，既有业务标记、定制路由、配置、公开文件及锁文件保留。模块表指两个业务模块之间的互斥，后台依赖表另计。未覆盖跨系统安装与升级、多副本在途请求。业务草稿恢复另见[模式验收](#dashboard-extensions)。

## 2026-12-19 首轮页面布局抽查 {#screen-review}

基线 `12b6443e8`，macOS，沿用[预览入口](#dashboard-extensions)和隔离工作流。内置管理员登录独立的 SQLite 预览站点，使用测试站点品牌和主题。`python3 -B tests/admin_layout.py --port <端口>` 从 Chromium 实页生成 1440、1024、768、390 四种宽度的 12 张截图，位于验收宿主 `target/tmp/admin-layout/`。原图发现环形图样式污染图例、最近登录卡片留白和手机筛选按钮空白，修正后复跑四组均通过。

- W01 最近登录随欢迎栏展示，保留最近操作入口，环形图与图例分开布局，验证图形等宽高。
- U01 手机筛选区可以展开和收起，桌面默认展示，实测按钮可访问名称和分组控件显隐。左侧组织树、实际按部门授权和停用差异仍待核对。
- 编辑页底部保留提交与返回操作。验证新建标题、正文和提交按钮可见，来自 `articles` 资源夹具，未替代 B01 博客审核、标签、封面、历史与真实用户评审。
- `npm run build --prefix vendor/openrust-admin/resources/js`、`tests/admin_browser.py` 三浏览器、全工作区 `--final-checks`、三语 VitePress 构建与两组浏览器检查退出 0，两个基址各 6882 条章节锚点。尚缺全角色、暗色、空态与故障对照、连续录屏及现场验收。

## 2026-12-19 可选版本检查 {#record-version}

基线 `036fc0da2`，macOS 隔离源码，沿用[动作验收](#action-input)的工作流和命令。`Resource::VERSION_COLUMN` 默认关闭。开启时检查列表与详情授权投影，修改时按作用域锁定记录并将版本作为实际 SQL 写条件，更新和动作在事务内递增，创建和导入从 1 开始。`versions` 仅作协议元数据。业务处理函数与其他写入方也须遵守版本约定。

- 工作流 `admin-resource-hooks` 执行 `--package openrust-admin --all-features`、`--package openrust-admin --no-default-features`、`--final-checks`，退出码均为 0。分别 51 与 39 项通过，手工入口忽略 3 与 2 项。SQLite 商品目录验证创建、编辑、过期删除及动作、成功删除、缺少或额外版本、第二条过期时第一条的版本与内容均回滚、OpenAPI 必填项与 409。
- 前端 `npm run build --prefix vendor/openrust-admin/resources/js`、`tests/admin_articles.py`、OpenAPI 生成、严格 TypeScript 和独立 Node 客户端均通过。`tests/admin_browser.py` 首次在测试请求使用相对路径时报错。改用页面来源后，WebKit、Chromium、Firefox 三端均在打开编辑器后以第二个 HTTP 请求写入成功，旧页面保存返回 409，输入保留，重新查询为另一方的内容。实测为先后提交，未覆盖三库同时写入竞争或真实博客的历史版本恢复。
- 三语构建、桌面与移动浏览器及导航检查退出 0，两个基址各 6882 条章节锚点通过。

## 2026-12-19 行操作、批量参数与授权预检 {#action-input}

基线 `1f5b8ad6e`，macOS 隔离源码，沿用[三包验收](#module-layout)守卫。开发期 `Action` 新增 `fields`，处理函数接收查询和 `ActionInput`。现有无参数的文章与论坛示例同步使用空字段列表。单行和批量都先授权，参数检查通过后，同一事务按主键顺序锁定全部指定记录再调用处理函数。提交后的外部副作用仍由开发者安排。

- 工作流 `admin-resource-hooks` 执行 `--package openrust-admin --all-features`、`--package openrust-admin --no-default-features` 和 `--final-checks` 均退出 0，包测试分别 51、39 项通过，手工入口分别忽略 3、2 项。SQLite 论坛夹具验证权限范围外的单行和混合批次回调次数为零，空正文操作和后续行 409 时整批回滚。商品目录夹具验证 403、422、额外参数拒绝、单行及批量改名、排序和两套 OpenAPI 请求约束。
- 沿用[预览](#dashboard-extensions)启动独立 HTTP 服务，设置 `ADMIN_PREVIEW_SPEC`。实跑 `tests/admin_articles.py --port <端口>`、`openapi-typescript admin.json -o schema.d.ts`、`tsc --strict --noEmit --module nodenext --target es2022 admin_client.mts`、`node admin_client.mts` 均退出 0，包含无正文的发布请求。此处复验的是公开动作消费者，未重跑生成器完整安装。
- `npm run build --prefix vendor/openrust-admin/resources/js` 通过。WebKit、Chromium、Firefox 各跑 `tests/admin_browser.py`，表单留在原处显示必填错误，补全后提交成功并展示改名结果。再创建同级目录，勾选两项，通过批量操作表单提交，响应含两条 ID 且表格中恰好两行改名。未将测试夹具计作博客审核或论坛治理业务。
- 三语文档构建、桌面与移动浏览器、双路径导航检查均退出 0，各 6879 条章节锚点。暂未实测这组动作在 MySQL、PostgreSQL 上的并发锁竞争。

## 2026-12-19 通用树形资源 {#resource-tree}

基线 `3048c229c`，macOS 隔离源码，沿用[三包验收](#module-layout)的守卫和临时目录。内置分类与商品目录共用 `Resource::TREE`、写入事务和生命周期钩子，移除分类类型特判。开发期 Schema 用 `tree` 中的父键和标题列取代 `category_tree`，独立客户端需要同步更新。

- 工作流 `admin-resource-hooks` 执行 `--package openrust-admin --all-features`、`--package openrust-admin --no-default-features` 和 `--final-checks`，均退出 0。包测试分别 51、39 项通过，手工入口分别 3、2 项忽略。原分类移动测试和 [shelves](../../../vendor/openrust-admin/tests/access/tree.rs) 消费者用 SQLite 实测 `parent_id/name`、`above/title` 两种约定。验证标题规范化、隐藏上级拒绝、隐藏子项阻止删除、非法默认父键无法绕过校验、跨账号更新 404、循环拒绝和正常移动。Schema 未输出表名。
- `npm run build --prefix vendor/openrust-admin/resources/js` 通过，提交嵌入资产。沿用[浏览器入口](#dashboard-extensions)验证三个浏览器。WebKit 初跑时刷新打断图表请求，在刷新前显式等待图例后整套复跑退出 0。三种视口均在商品目录选择展示柜新增子类，POST 201，列表正确嵌套，页面无异常。
- 三语文档构建和两组浏览器检查退出 0，两种基址各 6879 条章节锚点。完整目录写锁只适用于小型树，本批未实测大目录、跨进程并发移动及 MySQL、PostgreSQL 的树形专用场景。商品目录是消费者夹具，博客分类、论坛版块真实业务留在专项。

## 2026-12-19 模块开关、菜单覆盖和工作台区块 {#dashboard-extensions}

macOS 隔离源码，基线 `b45e9c73d`。沿用[三包验收](#module-layout)的守卫和临时目录约束。

- 工作流 `admin-modes` 执行 `python3 -B tests/admin_modes.py` 退出 0。锁定重编 6 次，先用独立 SQLite 空宿主验证 `admin-api`、`blog`、`forum`，分别核对模块表、路由、菜单、登录和授权读写，三者均无后台页面和脚本。再用同一宿主依次运行 `admin,blog,forum`、`admin`、`admin,blog,forum`。两个业务资源停用后菜单和路由消失，表和正文保留，恢复后按原 ID 可读。每轮重跑迁移，账本不变。这里切换的是编译特性，未据此认定安装器卸载、在途任务排空或用户定制升级通过。
- 工作流 `admin-resource-hooks` 的 `--package openrust-admin --all-features`、`--package openrust-admin --no-default-features` 分别 50、38 项通过，手工入口分别忽略 3、2 项。扩展页默认分组可由宿主取消。提交菜单里的伪造区块顺序无效，撤权后直接读返回 403 且导航隐藏。初次扩充测试遗漏撤回临时菜单管理权限，已在夹具收回后保持原完整列表断言。`--final-checks` 全仓格式和严格 Clippy 通过。
- `npm run build --prefix vendor/openrust-admin/resources/js` 通过类型检查和打包。用 `ADMIN_PREVIEW_PORT=<隔离端口> cargo test --locked -p openrust-admin --all-features --test access -- --ignored --exact browser_preview --nocapture` 启动，另跑 `python3 -B tests/admin_browser.py --port <同一端口>` 退出 0。WebKit iPhone 13、Chromium Pixel 5 模拟视口和 Firefox 桌面验证真实会话、页面区块及同源组件、503 不影响工作台其余区域、图表下钻、阿拉伯语布局和撤权。发现上传按钮回退英文，改为复用现有译文并重建嵌入资产。未使用真机，未模拟组件渲染异常。
- 三语文档构建及 `check_browser.mjs` 通过，`check_scope.mjs` 首次检查第二个站点路径时超时，原样单独复跑退出 0，双路径各 6879 条章节锚点。Vite 保留包体积提示。用户现场验收、全部页面和业务闭环仍待完成。

## 2026-12-19 资源写入钩子与生成安全默认值 {#resource-hooks}

基线 `be2a82005`，验收代码树 `0f907181b`，macOS 隔离源码。以下命令沿用[三包验收](#module-layout)的守卫，工作流为 `admin-modules-main`、`admin-resource-hooks` 和 `admin-modules-docs`。

- `--package openrust-admin --all-features` 50 通过，3 个手工入口忽略。`--package openrust-admin --no-default-features` 38 通过，2 个手工入口忽略。`--final-checks` 全仓格式与严格 Clippy 通过。包内 [hooks.rs](../../../vendor/openrust-admin/tests/access/hooks.rs) 覆盖授权、越界、非法输入、写前否决、事务内失败、提交后顺序、删除和全功能下的 Excel 整批回滚。失败数据和提交后回调均未泄漏。
- `cargo build --locked --features admin,blog,forum` 后核对 `artisan help make:admin-resource` 含 `--global`。早期隔离副本沿用了旧制品，已剔除那次结果。重新跑 `tests/admin_databases.py --binary <制品> --driver sqlite|mysql|pgsql --require-modules`，三库均退出 0，MySQL 和 PostgreSQL 使用仓库临时容器。实际 HTTP 中博客标题去掉两端空格，论坛与博客分别验证读写范围。
- `ADMIN_CLIENT_DIR=<独立客户端> python3 -B <隔离宿主>/tests/admin_generate.py` 在空宿主生成 Article 和 Product。未选范围的 Product 拒绝列表和创建，显式 `--global` 的 Article 允许获授权的 CRUD。重跑拒绝覆盖，定制资源后验证四账号和批量发布，`admin-api`、`admin` 各自用导出的 OpenAPI 生成 TypeScript，严格编译和实际请求两次通过。最后关闭扩展重编时触发守卫停线，原脚本退出 75，保留宿主、数据库和日志。清理后使用同一宿主单独复跑脚本尾段 `cargo build --locked -p openrust`、`artisan list` 和 `artisan route:list`，退出 0，生成器命令和文章路由已撤下。
- `ADMIN_UPGRADE_TARGET=0f907181b1e375f916d7daf6d9740a7362629e82 python3 -B tests/admin_modules.py <制品> --compile` 退出 0。新 Shop 资源默认拒绝，未生成整表查询，重编后公开 OpenAPI 路径和模块迁移均通过。
- 三语 VitePress 构建、桌面和移动浏览器、导航范围测试通过，`/` 和 `/docs/` 各 6879 条章节锚点。未验证真实第三方服务。提交后回调不承担可靠投递，自定义动作和内置分类仍有独立写入流程。版本冲突、恢复、通用树和可配置动作留在 R2。

## 2026-12-19 三包结构、迁移发现与授权导航 {#module-layout}

基线 `main` 的 `c9300aa0b`。macOS 隔离源码，命令通过根目录 `python3 -B tests/build_guard.py --workflow admin-modules-main --source <隔离源码> --` 执行。Shop 在根目录用 `ADMIN_UPGRADE_TARGET=$(git write-tree)` 指定本批生成器和三包源代码的 Git 树。构建期间没有连接宿主业务数据库。

- `cargo build --locked --features admin,blog,forum` 通过。三包沿用单一包发现入口。Admin 按装配、路由、管理面板、资源、业务和命令拆分。博客和论坛分别持有自己的 Provider、资源与迁移。26 + 1 + 1 个迁移文件按文件名排序，`prefix` 只改变迁移器看到的宿主相对路径，应用原有无前缀调用继续工作。保留宿主通知迁移的条件分支。本批没有模拟已发布的宿主通知表升级。
- `cargo test --locked -p openrust-routing-macros --lib` 15 通过，含无效前缀和路径拒绝。`tests/optional_features.py` 通过，检查默认、两种 Admin 预设、业务特性及反向依赖。依赖树检查不代替各模式独立运行。
- `tests/admin_modules.py <制品> --compile` 通过。隔离 SQLite 宿主实跑 `make:module Shop`、重名拒绝、生成模型和控制器、`install:admin` 重跑、包发现、独立填充。空目录编译后加入迁移并生成 Product 资源，锁定重编后 `module:migrate Shop --force` 两次成功，保留博客和论坛表，未创建 Admin 角色和用户表，OpenAPI 含 `/products`。
- `tests/admin_databases.py --binary <制品> --require-modules --driver sqlite|mysql|pgsql` 全部退出 0。MySQL 8.4、PostgreSQL 18 通过 `mysql_acceptance.py` 和 `postgres_acceptance.py` 的一次性实例执行。验证重跑、按路径回滚、两进程撤权、并发更新、分组和候选范围。更新前端后用对应制品在三库复验通过。
- 在 `vendor/openrust-admin/resources/js` 执行 `npm ci` 和 `npm run build` 通过，提交配套嵌入资产。Vite 报告第三方模块指令与包体积提示。完整目录保留 56 项供管理诊断，仅将已接入且被授权的目标投影到正式导航。三语文档 `npm run build`、`check_browser.mjs`、`check_scope.mjs` 通过，根路径和 `/docs/` 各 6876 条章节锚点。
- `tests/admin_install.py --binary <制品> --module blog --module forum --browser --create-admin --database-sessions --database-queue` 退出 0。Chromium 实跑首位管理员创建、登录、菜单、设置和 Logo、队列、调度与撤权。S07 可进入字典，未接入的 S10 直接访问显示拒绝，没有预览按钮和对应链接。队列故障夹具按预期写入失败记录并完成处置。
- 构建守卫 `--final-checks` 格式、工作区所有目标严格 Clippy 退出 0。包检查改用独立工作流 `admin-resource-hooks`，恢复本批包源码后执行 `--package openrust-admin --all-features` 和 `--no-default-features`。两种严格 Clippy 通过，测试分别通过 49、37 项，手工预览分别忽略 3、2 项。两个配置的测试均退出 0。
- 此批未完成独立业务发布、论坛治理、完整客户端和所有页面。用户现场验收与 66 项终验继续单独跟踪。

## 2026-12-19 Admin 统一迁入官方扩展

从 `363862bfc` 迁移，`vendor/openrust-admin/` 是唯一交付位置，以下旧记录按当时的目录与包名保留。参考固定上游 `docs/packages.md`、`src/container/registrar.rs` 与 `tests/migrations.rs` 的包级 Provider 和迁移注册，沿用本仓 `openrust-settings` 的相邻依赖和自动发现方式。完整保留 210 个文件，26 项迁移仅更新注册路径。`modules/` 保留博客、论坛及宿主业务模块；`make:module` 使用 `../../vendor/openrust-admin`。见[升级说明](../../../vendor/openrust-admin/README.md#从旧版升级)。

macOS，构建守卫。`tests/optional_features.py` 逐项验证默认、弱引用、完整、纯 API、业务模块和反向依赖。完整预设经 `admin-api` 引入 `openrust-admin`，按根清单递归核对本地特性。`tests/admin_modules.py` 验证两种预设、模块列表与生成器。已用迁移前后 `admin,blog,forum` 两套独立制品重建包和配置缓存，沿用同一 SQLite 库及文件会话，验证迁移记录、登录身份、菜单和包清单。首次夹具在冻结端口后才动态选端口，改为先分配端口再生成配置缓存。

`tests/admin_databases.py --require-modules` 在 SQLite、MySQL、PostgreSQL 通过重复迁移、指定路径回滚、双进程权限及并发操作。`tests/admin_storage.py` 通过私有 S3、原盘清理和回滚保护。`tests/admin_install.py --browser` 在文件会话及数据库会话＋队列模式均通过。工作区格式、TypeScript、前端构建、三语正文和双挂载点各 6876 个章节锚点通过，嵌入产物与迁移前相同。触及 32 GB 停线时守卫持锁释放 29,597,806,592 字节。

`cargo test --locked -p openrust-admin --all-features` 49 通过、3 个预览忽略；工作区严格 Clippy、纯 API、`tests/admin_sms.py --redis-cache` 通过。`tests/admin_upgrade.py --from-module` 使用旧版定制宿主及新包分别编译，复用部署目录，核对迁移编号、批次、菜单、任职、已有登录会话、自定义组件和撤权。Shop 安装预检触及磁盘停线，将已停用的预检目录移出可弃置测试输出后守卫释放 28,772,384,768 字节；编译夹具改用独立目录。重跑遇到 `tests/support/webhooks/mass_pruning.rs` 事务回调类型不匹配，需合入 `8d19be52a` 后再验。

合入 `8d19be52a` 后，`tests/admin_modules.py <独立制品> --compile` 已通过。初次重编后夹具误用独立制品的文件名寻找 Cargo 输出，改用应用目标 `main`（Windows 为 `main.exe`）。验证 `install:admin` 重复安装、Shop 模块编译、包发现仅一次、路由注册、独立填充、生成资源后锁定重编及 `/products` OpenAPI 契约。

## 2026-12-19 U05 菜单树检索与并发编辑

基线 `9dd3e96ea`。对照固定上游 `docs/queries.md`、`tests/database_writes.rs` 的 `lock_for_update`，复用 `role_api::begin_access_change` 处理 SQLite 延迟事务；通过锁住内置角色串行化首次写空菜单表。沿用 Ant Design 6.7.4 Tree，搜索不改变提交范围。`PUT /menus` 允许旧客户端省略 `original`；传入时按可见子集比较顺序、名称和分组，快照冲突 409，资源键集合不符 422。

macOS `cargo test --locked -p module-admin --all-features` 49 通过、3 忽略；工作区格式、严格 Clippy、TypeScript 和嵌入构建通过。`tests/admin_databases.py --require-modules` 在 SQLite、MySQL、PostgreSQL 两个独立进程同时保存，每库一次 204 一次 409，复核胜出内容及部分快照、恢复。三语正文与双挂载点各 6876 个章节锚点通过。验收期间工作区另行合入 `cf5c8990d`，涉及框架的更新随下一批集成验收。

## 2026-12-19 S05 后台短信配置、本人试发与登录通道互斥

基线 `d66002ad4`。沿用固定上游短信及通知契约和本仓 `openrust-sms` 的 `Sms::driver`、`SmsSender::submit`、`SmsTemplate` 与 `tests/sms_manager.rs`。仅在设置服务和短信扩展均装配时注册 `ui_sms`，现有宿主非日志默认配置可继续使用。配置、登录和试发复用同一套持久化设置及投递路径。维护中的邮件、短信与登录策略共享写锁，跨主机部署须使用共享缓存。[应用说明](../../../docs/zh-Hans/packages/admin.md#sms-channel)。

macOS `cargo tree --locked -p openrust -e normal` 在默认、仅 `sms`、`admin-api` 和 `admin` 下分别验证两者均无、仅短信、二者均有。`module-admin --no-default-features --features settings,sms` 检查通过。`tests/admin_sms.py --binary … --redis-cache` 本地 Telnyx 协议服务验证原默认通道、缺密钥、拒绝日志与任意收件人、无手机号列、旧修订、跨进程限流和撤权、受理与拒收、恢复默认及审计脱敏。首次撤权限流窗口已用完，改用独立缓存窗口验证 403，另保留跨进程 429。双进程并发关闭邮件与启用邮件验证码在 file、SQLite database 和隔离 Redis 8 三种缓存下均只允许一个成功。SQLite、MySQL、PostgreSQL 双进程回归通过。格式、TypeScript、嵌入构建、三语正文与双挂载点各 6876 个章节锚点通过。未做外部付费短信投递。

模块全特性 49 通过、3 忽略；纯 API、数据库会话＋队列、文件会话两套 Chromium、工作区严格 Clippy 通过。补验重复绑定手机号拒绝试发。18889／18890 定制宿主副本在 390px 验证 S05 保存、草稿禁试发、受理与 502 拒收提示、S06 参数页、跨节点验证码登录、仅短信登录时禁止停用和恢复、并发关闭通道与开启登录仅一次成功。18888 已切换 `app-DY-Pi5p-.js`，备份 `before-sms5s.sqlite` 和 `demo-before-sms5s`。80 张表原数据逐表比对一致，仅为用户 1 独占的管理员角色 3 新增两项短信设置权限，原 94 项保留，仍使用密码登录。两次触及停线，守卫持锁清理约 28.56 GB、25.02 GB 后分别重跑测试和 Clippy；核对闲置旧定制二进制与回滚副本逐字节一致后移除 8 份重复文件，实测释放 4.38 GB、余 60.23 GB。

## 2026-12-19 W01 欢迎栏仅保留刷新

基线 `351eeb6a9`。`overview.tsx` 移除跟随统计资源变化的新增入口。TypeScript 和嵌入构建通过。定制宿主副本 Chromium 在 1280px 和 390px 等待文章统计加载完成，确认欢迎栏仅有刷新按钮，点击后 `/dashboard` 返回 200 且未出现新增链接。文章管理列表点击新增后 `edit=new` 正文编辑器可用。18888 备份 `before-greet.sqlite`、`demo-before-greet`，核对 80 张表数据及入口 `app-DJWXsN_E.js`。

## 2026-12-19 S03／U04 密码长度与后台界面精简

基线 `18ecae785`。后台新密码默认至少 6 个字符，可配置下限 6～32，继续使用 `PasswordRule` 和 72 字节上限。模块全特性 49 通过、3 个手工预览忽略，包括 5 个汉字拒绝、6 个汉字改密、强组合 6 字符建号及重新登录。格式、严格 Clippy、纯 API、TypeScript、嵌入构建与三语正文、双挂载点各 6873 个章节锚点通过。定制站副本验证简体中文通用权限无重复产品名、字典管理标签和按能力键检索，桌面及 390px 抽屉无底部产品名，安全策略和数据权限表单无常驻刷新链接。18888 更新至 `app-B1zMDASz.js`，迁移前备份 `before-sixs.sqlite`、`demo-before-sixs`，核对 80 张表原列与账号、权限及媒体记录。

`tests/admin_install.py` 使用匹配制品的隔离副本，博客、论坛下数据库会话＋队列＋交互建号和文件会话两套 Chromium 全程通过，含 6 字符创建管理员、成员重置、严格策略拒绝和恢复默认值、权限矩阵及表单布局。

## 2026-12-19 S04／S09 私有磁盘切换与跨盘清理

基线 `e5a36c982`。核对固定 Laravel Rust `e67594d1` 的存储文档、`crates/http/src/storage.rs::disk`、`tests/storage_s3.rs` 以及本仓 `Storage::disk`、`Settings::refresh` 和 [S04、S09 规格](../plans/admin-product.md#framework-coverage)。`000025_add_admin_media_disk` 给媒体和清理任务补 `local` 默认值，回滚前先检查两张表是否仍有非本地记录。[切换说明](../../../docs/zh-Hans/packages/admin.md#media-disks)列出宿主私有桶前提；不通过页面接收端点或密钥。

macOS 模块全特性 49 通过、3 个手工预览忽略，含原盘不可用时不读删同路径本地文件。`tests/admin_databases.py --require-modules` 在 SQLite、MySQL、PostgreSQL 双进程验证迁移、回滚、无权访问、拒绝公开盘、跨节点立即调整和恢复格式。`tests/admin_storage.py --binary …` 使用独立 SQLite、三个应用进程和本机 Docker SeaweedFS，验证草稿探测、无桶保存失败、跨进程切盘、匿名读 403、原盘下载与缩略图、头像、裁剪写回当前盘、混合删除 202、恢复重试及两种回滚保护。未验证外部云账户或公网 TLS。格式、严格 Clippy、TypeScript、嵌入构建、纯 API、三语正文及双挂载点各 6873 个章节锚点通过。18889 定制宿主 `app-B598SzCi.js` 迁移保留 80 张表的原列数据，390px 切换到未配置的 S3 测试返回 503，重载后仍为本地盘且测试成功。

数据库会话＋队列 Chromium 通过。文件会话首次进入 U02 超时，使用相同二进制和相配的嵌入资产，补充页面异常及 HTTP 失败诊断后重跑全程通过，未复现原超时。18888 随下一项界面变更同步，原媒体记录标为 `local`，迁移已登记。

## 2026-12-19 U02／U06 按任职选择分组成员与解除下线资源引用

基线 `d96e6481b`。沿用[组织与授权方案](../plans/admin-product.md#benchmarks)、U01 的 `organization_api::filter_members` 和 [Laravel Rust 固定版本查询锁](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queries.md)（`crates/database/src/db/builder.rs::lock_for_update`、`tests/database_writes.rs`）。分组的[成员与候选](../../../docs/zh-Hans/packages/admin.md#group-assignments)按组织、部门树或岗位筛选，沿用分页、增减与迁移接口。原先角色有范围就禁止删除，但资源下线后目录不再显示这条引用；现在可从[数据权限](../../../docs/zh-Hans/packages/admin.md#retired-scopes)查看和显式解除。节点注册表只能反映当前部署，临时停用模块应保留规则。

macOS 模块全特性 48 通过、3 个手工预览忽略，含 SQLite 删除范围时故障注入回滚部门引用、内置角色保护及重复清理拒绝。`tests/admin_databases.py --require-modules` 在 SQLite、MySQL、PostgreSQL 双进程通过：分组候选与成员互斥、任职变更立即生效、有用户权限但无组织权限时筛选返回 403；下线引用的角色成员保护、原路径大小写、部门快照、并发一次 204 一次 409、审计和解除后删除。格式、工作区严格 Clippy、TypeScript、嵌入构建、三语正文和双挂载点各 6870 个章节锚点通过。

纯 API 通过。首次完整浏览器回归中，分组抽屉的定位器覆盖同名部门名册 URL，导致测试末尾无法发送撤权请求。区分两者后，数据库会话＋队列和文件会话两套 Chromium 全程通过，覆盖 21 人候选跨页选第 1、21 人、清除筛选、迁移、解除下线规则、删除空角色与撤权。18889 定制宿主隔离副本 `app-BJva_oMF.js` 验证 390px 组织筛选和解除指定部门引用、登录、消息、独立资源及维护恢复。开发站随下一次界面升级统一同步。

## 2026-12-19 U04／U06 能力同步、失效授权清理与资源字段读写

基线 `e6d6e488e`。对照固定 Laravel Rust `e67594d1` 的 `docs/authorization.md`、`crates/http/src/auth/policy.rs` `Authorizable::can`／`authorize` 和 `tests/authorization.rs` 的拒绝用例。沿用本仓请求 Gate、资源注册表及[权限矩阵](../plans/admin-product.md#benchmarks)，`GET /permissions` 按当前进程和操作者投影，刷新不授予新能力。内置管理员显式清理普通角色的未登记授权时，核对其余授权可委派、角色锁、原始完整能力集合及服务端重新计算的未登记集合。停用和永久删除模块对单节点的注册表表现相同，清理须先核对全部部署。见[同步目录](../../../docs/zh-Hans/packages/admin.md#permission-sync)。

`Resource::PROTECTED_FIELDS` 默认为空，显式启用后使用[字段级授权](../../../docs/zh-Hans/packages/admin.md#field-access)；权限与资源操作、记录范围取交集。macOS 模块全特性 47 通过、3 个手工预览忽略；工作区格式、严格 Clippy 和三语正文通过。测试覆盖内置管理员与不可委派角色保护、旧快照、只写不读拒绝、必填字段无权时拒绝创建、隐藏检索排序筛选与关联、同一记录按字段更新、OpenAPI 标识及 Excel 导入拒绝和导出投影。

在独立 `admin,blog,forum` 副本为博客 `Articles` 声明 `PROTECTED_FIELDS = &["summary"]`，用 `tests/admin_databases.py --require-modules --protected-summary` 完成 SQLite、MySQL、PostgreSQL 双进程实测：并发清理一次 200、一次 409，保留合法授权，审计不含原始授权集合；跨节点撤读写后旧会话的列表、详情、Excel 均省略摘要，手工提交 403，其他字段仍可修改，再授权后可编辑。`tests/admin_install.py --browser` 数据库会话＋队列副本验证矩阵同步、差异筛选、隐藏与恢复表单字段并保存；默认博客和论坛的文件会话及纯 API 也通过。TypeScript、嵌入界面和三语站点双挂载点桌面、手机通过，每处 6864 个章节锚点。

18889 定制宿主副本验证 390px 下作者角色的未登记授权预览与清理；18888 升级 `app-DObSbcH4.js`，备份 `before-permissions.sqlite`、`demo-before-permissions`，80 表原数据逐表比对一致。实际宿主资源仍按其显式声明决定是否启用字段权限。

## 2026-12-19 U03／U04／U06 角色标识、授权差异及数据范围复制

基线 `1f00af337`。固定 Laravel Rust `e67594d1` 的 `docs/migrations.md`、`docs/schema.md`、`crates/database/src/db/schema/blueprint.rs`、`tests/database_schema.rs` 和 `tests/database_query_aggregates.rs`：可空唯一列、按角色分组统计。本仓沿用岗位标识迁移与 `valid_code`，使用现有可回滚迁移和 `Builder::insert_using`，在同一事务锁定来源、复核能力及快照后复制，不复制成员。复用[列表与授权方案](../plans/admin-product.md#benchmarks)，[角色维护](../../../docs/zh-Hans/packages/admin.md#role-details)按名称、标识和内置状态过滤，编辑显示授予和撤销差异。原删除逻辑在角色无人时会顺带删除其数据范围，现有成员或范围引用均拒绝。带数据范围的角色仅允许内置管理员复制。

macOS `cargo test --locked -p module-admin --all-features` 44 通过、3 个手工预览忽略，验证内置角色、委派边界、范围写入故障后整笔回滚。格式、TypeScript、嵌入界面构建和三语正文通过。能力同步及字段权限另验。

SQLite、MySQL、PostgreSQL `tests/admin_databases.py --require-modules` 双进程通过：同快照修改一次 200、一次 409；相同标识大小写并发复制一次 201、一次 409；保留指定部门读范围和分组写策略，成员数为零；过期请求、伪造能力、只恢复一项范围时删除均拒绝。撤销媒体查看后原会话 403，恢复后可读；旧客户端未传说明和标识时保留原值。复制审计含源角色和目标编号。三语站点、桌面和手机、`/` 与 `/docs/` 各 6858 个导航章节锚点通过。

工作区严格 Clippy、纯 API HTTP、SQLite 旧角色及权限迁移、回滚再升级通过。浏览器复现新建角色后立刻搜索会取消 ProTable 的防抖刷新，导致下一次保存按钮一直忙碌；改为写操作结束即释放保存状态。18889 定制宿主 390px 中文验证旧角色、名称和内置状态筛选、复制后能力相同、成员数为零及页面宽度。18888 备份 `before-role-details.sqlite`、`demo-before-role-details`，执行 `000024`，80 表旧列数据核对通过；再次比对用户、密码、权限、组织任职、分组、数据范围与媒体引用均保留，入口 `app-BSGjnb-z.js`。

修复后 `tests/admin_install.py --module blog --module forum --browser` 文件会话和 `--database-sessions --database-queue --create-admin` 两套完整 Chromium 通过：新建后立即按标识检索、复制、重载、编辑并核对权限变化、按角色和授权状态筛选矩阵、清理测试角色。两套均保持列表无重复标题、无「全部菜单」入口。

## 2026-12-19 P01／U01／S09 个人头像与私有媒体引用

基线 `ef6c35b2e`。固定 Laravel Rust `e67594d1` [文件存储](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/filesystem.md) 区分公开和私有磁盘；对照 `crates/http/src/storage/disk.rs` 的 `get` 与 `tests/storage_http.rs` 私有文件访问及 `private, no-store` 断言。后台成员照片选用私有存储，沿用媒体库上传、裁剪、解码限制和引用保护。`@avatar` 不能注册为公开设置组，品牌图片查询排除该引用。个人资料、顶栏、分页成员目录和详情共用[头像接口](../../../docs/zh-Hans/packages/admin.md#avatar)，头像只读端点按本人或用户管理权限验证，更新只允许本人选择自己的文件。解除引用不删除原件。

macOS `cargo test --locked -p module-admin --all-features` 43 通过，3 个手工预览忽略。`tests/session/media.rs` 用真实 PNG 和仅有文件头的坏图验证内容校验、禁止将他人文件设为头像、宿主接管、用户管理员只能查看缩略图、撤销文件权限仍可解除自己的引用。`tests/admin_databases.py --require-modules` 在 SQLite、MySQL、PostgreSQL 双进程验证同一快照仅一次 204、另一请求 409，越权 403、跨用户文件 404、私有 PNG 响应、公开地址 404、在用禁止删除、清空后旧链接失效、审计及撤权。格式、前端构建和三语正文检查通过。

工作区严格 Clippy、`admin-api` 的 `--api-only` HTTP 通过，覆盖同一图片兼作公开图标和头像、取消最后一个公开引用、384×128 图片替换为 192×64 缩略图、旧链接和过期快照拒绝。定制宿主 18889 用独立存储与数据库副本，390px 中文 Chromium 从个人资料上传、保存、重载、移除，另一账号设置后验证用户目录和抽屉实际图片，移除后原 URL 404。上传的两份文件均落在副本目录。

18888 同步 `app-B7QNknOp.js`，备份 `before-avatar.sqlite`、`demo-before-avatar`。迁移检查 80 表一致，再次对照原账号、凭据、权限、任职和媒体引用均一致。

`tests/admin_install.py --module blog --module forum --browser` 文件会话和 `--database-sessions --database-queue --create-admin` 两套 Chromium 验证选择图片、另存裁剪副本、保存、顶栏刷新、重新加载和解除头像。三语站点构建、桌面和手机、`/` 与 `/docs/` 各 6855 个导航章节锚点通过。

## 2026-12-19 U01 成员密码重置与旧会话失效

基线 `b7f8d0d94`。核对固定 Laravel Rust `e67594d1` [认证测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/authentication.rs) 的 `changing_a_password_logs_out_every_other_session_and_remember_cookie`、`a_password_changed_elsewhere_logs_the_session_out`。沿用本仓 `auth.session`、`current_password`、密码规则、哈希、成员锁和审计。[成员重置](../../../docs/zh-Hans/packages/admin.md#member-password)仅开放给可分配目标全部角色、持有成员管理和独立重置权限的内置管理员。版本凭据绑定当前会话、双方账号和密码版本。成功后清空记住凭据；独立 API 令牌不在本入口撤销范围内。

macOS `admin,blog,forum`，`tests/admin_databases.py --require-modules` 经 SQLite、MySQL、PostgreSQL 双进程通过。加密数据库会话验证跨会话冲突、错误密码、确认不符、弱密码、跨节点收紧策略、撤权、目标升为管理员、并发 204／409、旧会话 401、旧密码拒绝、新密码登录、共享复核限流及审计脱敏。回滚验收另开进程内缓存隔离已耗尽的访客登录配额。`tests/admin_install.py --module blog --module forum --browser` 文件会话和 `--database-sessions --database-queue --create-admin` 两套 Chromium 均完成抽屉提交，文件会话另验旧凭据与重新登录。首次模块断言缺少新增 `can_reset_password` 字段，已更新精确断言。构建守卫触发停线自动清理，复查可用约 70 GiB 后复验，开发站和独立制品保留。

`cargo test --locked -p module-admin --all-features` 43 通过、3 忽略，包括宿主接管时 GET／PUT 均 404、非内置管理员及不可授出目标全部权限时 403。工作区格式、严格 Clippy、UI 构建、纯 API 安装 HTTP 和三语正文通过。18889 使用定制宿主及 18888 数据副本，390px 中文抽屉重置 7 号密码，另一浏览器旧会话 401，新密码重登成功。18888 部署 `app-DwkirKux.js`，备份 `before-member-reset.sqlite`、`demo-before-member-reset`。80 表迁移比对一致；只向用户 1 独占的角色 3 追加 `admin.users.reset_password`，复核用户、密码、角色、任职与原登录入口。

三语站点构建、桌面及手机浏览器、`/` 与 `/docs/` 各 6852 个导航章节锚点通过。

## 2026-12-19 S03 网站维护、浏览器通行验证与命令行恢复

基线 `9ee404f7d`。固定 Laravel Rust `e67594d1` 未找到对应的 Web 维护控制入口。补查 Laravel Framework `1449bf24` 的 [PreventRequestsDuringMaintenance](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Http/Middleware/PreventRequestsDuringMaintenance.php)、[MaintenanceModeBypassCookie](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Http/MaintenanceModeBypassCookie.php)。复用本仓[维护中间件](06-04/maintenance-http.md)、12 小时通行 Cookie、`MaintenanceMode` 驱动与启停事件。[后台维护模式](../../../docs/zh-Hans/packages/admin.md#maintenance-mode)额外要求安全设置读写权限及 `admin.maintenance.control`，先通过共享限流和本人密码复核，再凭原会话、60 秒票据和实际带回的 Cookie 启用。关闭时核对当前维护编号，不接管 Artisan 发起的维护。

框架 `maintenance_bypass`、`maintenance_facade`、`maintenance_prerender`、`testing_request_cookies` 共 12 通过。实测 Web 加密层外签发、后续请求及另一维护窗口隔离。启动期探针测试先复现两例失败：内核尚未完成引导时只有默认中间件，现从应用读取已登记的健康路径，启动等待、启动失败后的维护页和恢复均通过。

macOS `tests/admin_databases.py --require-modules` SQLite、MySQL、PostgreSQL 均通过文件和数据库缓存，SQLite 另加 `--redis-cache` 通过隔离 Redis。双进程实测错误密码、跨会话、缺 Cookie、撤权、重复票据、旧编号、并发启用仅一个成功、另一浏览器 503、跨进程退出、独立 `artisan up` 恢复及审计字段检查。进程内存储只读。多台物理主机及 CLI 与浏览器同时切换未验。

`module-admin --all-features` 43 通过、3 忽略；工作区格式、严格 Clippy、TypeScript 与 UI 构建、纯 API 安装 HTTP 通过。18889 使用 18888 的数据库副本、独立 `APP_STORAGE_PATH` 和定制宿主，390px 浏览器输入密码启用、刷新后关闭、其他浏览器 `/admin` 503→200；维护期间另验 18888 登录入口仍可访问。三语正文检查通过。

`tests/admin_install.py` 数据库会话及队列、文件会话及同步队列的完整 Chromium 通过。修复旧提示误判设置已保存的测试竞态，直接等待对应 PATCH 204 后刷新。三语站点桌面、手机和双挂载点各 6849 个章节锚点通过。18888 部署 `app-Dh4Sb8k-.js`，备份 `before-maintenance.sqlite`、`demo-before-maintenance`。迁移前后 80 表一致，仅向用户 1 独占的角色 3 追加 `admin.maintenance.control`；复核账号、密码、任职、角色和登录入口。未在 18888 发起维护。

## 2026-12-19 S03 公开注册开关与第三方首次建号

基线 `cb8cf1fd6`。固定 Laravel Rust `e67594d1` 的 `docs/authorization.md` Guests、`tests/authorization.rs` 以可选用户校验访客；本仓使用 `GateRegistry::define_guest` 和 `Gate::for_user(None)`。复核 `openrust-fortify` 的 `http/routes.rs`、`starter/client.rs`、`starter/socialite/registration.rs` 和 `tests/starter_ui/preflight.rs`，沿用部署功能、注册 Action 和 [Fortify](../../../docs/zh-Hans/packages/fortify.md) 的身份绑定顺序。运行时只收紧[公开注册](../../../docs/zh-Hans/packages/admin.md#public-registration)，不在后台另建认证入口。宿主自定义注册控制器或已覆盖同名 Gate 时须自行接入。

macOS SQLite：`tests/admin_socialite.py` 隔离装配 Settings、Activitylog、Admin 及用户套件，真实浏览器和 Google 协议模拟通过。已打开的注册表单、页面和用户套件 API 在关闭后均为 403，登录页隐藏链接；新第三方身份未写用户和绑定，已绑定账号仍可登录，撤销覆盖后 API 建号 201 且不增加后台成员。核对 409 及操作人、字段审计。`USER_KIT_DATABASE=sqlite cargo test --locked -p openrust-fortify --features socialite --test starter_ui registration` 5 通过，含无 Gate、策略读取失败时登录可访问而注册失败、部署关闭和恢复。三库 `tests/admin_databases.py --require-modules` 已验跨进程关闭、旧修订拒绝和单项恢复。纯 API、模块全特性 43 通过 3 忽略、工作区格式、严格 Clippy 和前端生产构建通过。

`tests/admin_install.py` 数据库会话与队列、文件会话与同步队列的 Chromium 均通过，含更新权限撤销 403、非法值、开关重载、未发布入口提示。三语正文、站点桌面手机、双挂载点各 6840 个锚点通过。18889 定制站副本验证关闭注册后仍可登录、`/register` 仍为 404。18888 同步 `app-vhJ3dOh2.js`，80 表数据一致，备份 `before-registration.sqlite`、`demo-before-registration`。

## 2026-12-19 S03 内置登录最长会话时间

基线 `940680233`。沿用 [P03](#2026-12-19-p03-逐台退出本人登录设备) 的会话与 Guard 调研，固定上游 `e67594d1` 的 `src/session/database.rs` 以存储时间判定空闲过期；[后台绝对期限](../../../docs/zh-Hans/packages/admin.md#login-methods) 独立使用框架 Date、Session、`logout_current_device` 与 Settings 刷新。值为 0 或 5–1440 分钟，宿主接管登录时不介入。到期触发 `admin.api.session.expired`，当前设备默认 Guard 退出，保留其他 Guard 和设备，并刷新 CSRF。

macOS：`cargo test --locked -p module-admin --all-features` 43 通过、3 忽略，时间旅行验证 299 秒成功、300 秒拒绝、旧起点、独立设备和重登。`admin,blog,forum` 三库双进程 `tests/admin_databases.py --require-modules` 验证缩短期限后跨进程写入 401 且未落库、第二 Guard 保留、单项恢复和审计。`tests/admin_install.py` 纯 API、文件会话 Chromium 和数据库会话＋队列 Chromium 通过；后者追加 390px 邮件验证码登录、修改隔离会话起点、队列刷新 401、工作区关闭和密码重登通过。格式、工作区严格 Clippy、前端构建、文档三语正文、桌面手机双挂载点及各 6834 个锚点通过。

18889 副本已验中文影响提示、保存 5 分钟、重载和单项恢复。18888 同步 `app-CeTbRq_3.js`，80 表数据一致，保留默认 0，备份 `before-absolute-session.sqlite`、`demo-before-absolute-session`。会话到期由下次后台请求判定，无独立定时器。

## 2026-12-19 U01 成员设备查询与逐台、批量强退

基线 `b230ad7ca`。复用本页 [P03 调研](#2026-12-19-p03-逐台退出本人登录设备)、框架 SessionManager、默认 Guard Provider、凭据指纹、条件删除和密码复核限流。[成员设备](../../../docs/zh-Hans/packages/admin.md#member-devices) 除用户管理外分开授权 `admin.sessions.view` 和 `admin.sessions.revoke`，禁止本人及内置管理员目标。管理人员确认自己的密码，只删除本次提交的有效会话，单批至多 100 个。审计仅附目标和结果计数。针对原生数据库驱动和内置认证；M01 全局在线用户查询另验。

macOS、`admin,blog,forum`：[三库双进程](../../../tests/admin_databases.py) `--require-modules` 验证加密会话、只读无句柄、撤权和目标提权后 403、错误密码 422、跨会话拒绝、并发一次 200 一次 404、另一进程旧 Cookie 401、批量退出两端但保留后登录设备、重复标识拒绝、与本人入口共用 429、成功数及审计脱敏。[完整安装](../../../tests/admin_install.py) 数据库会话及队列 Chromium 从用户管理强退 Reader 成功。文件会话 Chromium 首轮发现同步队列误要求暂停按钮，按驱动验证无按钮且直接控制返回 409 后通过。数据库队列仍验暂停、恢复。纯 API、模块全特性 42 通过 3 忽略、工作区格式与严格 Clippy、前端、三语正文、站点桌面手机和两个挂载点各 6834 个锚点通过。

18889 副本发现直接执行 `admin:user 1` 还会补齐 12 个运维权限，因此开发站仅为角色 3 追加两项会话能力，副本重验本人保护、文件驱动提示、定制资源和登录通过。18888 同步 `app-D8inxT8b.js`，80 表原数据保留，仅两项新增授权，5 个账号、4 条任职未变。回滚备份 `before-team-devices.sqlite`、`demo-before-team-devices`。

## 2026-12-19 U02／U06 分组与主职交叉核验

基线 `cab7fb6ef`。沿用 [U06 所有者预览](../../../docs/zh-Hans/packages/admin.md#organization)、U02 启用分组查询、U10 任职和 [Laravel Rust v0.3.0 查询指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queries.md)。`group_id` 要求 `admin.users.manage`，`primary=1` 与组织和直属部门在同一条任职上求交。筛选只影响预览名单，不改变实际数据权限和记录统计。列表响应禁止缓存。

macOS、`admin,blog,forum`：[三库双进程](../../../tests/admin_databases.py) `--require-modules` 的 SQLite、MySQL、PostgreSQL 均通过。核对博客和论坛共享分组、移出分组、按编号筛选、跨组织兼任、主职调岗后原部门消失和新部门出现、停用分组后名单清空。[安装验证](../../../tests/admin_install.py) 文件会话及 `--database-sessions --database-queue --browser --module blog --module forum --create-admin` 通过。Chromium 选择分组和仅主职，验证旧结果清空、指定主职后重新预览；非法参数 422，撤权后同一请求 403。前端构建、全特性模块 42 通过 3 忽略、格式、三语正文和站点、桌面手机、`/` 和 `/docs/` 各 6831 个锚点通过。

隔离暂存树 `0a2aef466d05721ae114d68fa795bf162a1bae30` 复验 `admin-api --api-only` 和工作区严格 Clippy 通过。18889 定制宿主副本给 7、9 号加同一分组，7 号指定主职并调岗后，浏览器预览仅返回 7 号；停用分组后清空。18888 同步 `app-B-NON4Nr.js`，80 表数据一致，备份 `before-owner-filter.sqlite`、`demo-before-owner-filter`。

## 2026-12-19 U01／U10 主职与兼任、组织树筛选

基线 `0562fbea6`。核对 Laravel Rust v0.3.0 [迁移指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/migrations.md)、[索引与可空列](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/schema/blueprint.rs)和[模式回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/database_schema.rs)。`000023` 用 `(user_id,is_primary)` 唯一索引，主职写 1，其余为 NULL；旧站不推断主职。沿用用户行锁、任职组合键、原值比较和操作审计。调岗保留标记，取消主职不撤销岗位，所有任职仍参与部门范围计算。[主职和名册接口](../../../docs/zh-Hans/packages/admin.md#organization)复用 U01 组织树筛选。

macOS、Rust 1.100.0：[三库](../../../tests/admin_databases.py) `--require-modules` 在 SQLite、MySQL 和 PostgreSQL 验证不同进程抢设主职一次 204 一次 409、切换、调岗、旧原值拒绝和取消。[纯 API 及完整安装](../../../tests/admin_install.py) `--api-only` 旧组织回滚重迁、重复迁移和共享岗位保留通过；`admin,blog,forum` 配 `--database-sessions --database-queue --browser --module blog --module forum --create-admin` 首次发现查询表单折叠隐藏组织树，改为默认展开后通过。覆盖本人和越权 403、未任职和过期原值 409、审计、组织下级及岗位组合查询、Chromium 指定主职和刷新后跨页回读。模块全特性 42 通过、3 忽略，工作区格式和严格 Clippy、前端构建、三语站点构建、桌面和手机、两挂载点各 6831 个锚点通过。

[版本升级](../../../tests/admin_upgrade.py) 从 `a431df246` 升至暂存树 `90fe96f2b1eac351de29af8d651096fc88cba365`，原任职、会话、定制与菜单均保留。18889 副本升级后旧任职全部未指定，显式设为主职后跨部门调岗仍保留标记，390px 刷新与共享岗位检查通过。18888 同步 `app-DrdMcre5.js`，80 表旧列数据一致，5 个用户和原 4 条任职保留，主职列全部为 NULL。回滚备份 `before-job-primary.sqlite`、`demo-before-job-primary`。

## 2026-12-19 U01／U10 调岗与部门权限重新计算

基线 `4a777a2c3`。沿用下节事务锁基线，按原组织、部门、岗位、成员锁定，同类按编号升序。用原任职组合键条件更新，在同一事务内校验变更后的组织和部门负责人资格，失败整体回滚。[调岗与审计协议](../../../docs/zh-Hans/packages/admin.md#organization)由用户管理和成员任职共用。原任职已撤销和目标已兼任返回 409，组合键不区分撤销后又重新创建的相同任职。

macOS、Rust 1.100.0：[三库双进程](../../../tests/admin_databases.py) `--require-modules` 验证并发调同一岗位一次 204 一次 409、部门名册更新、错配 422、越权 403、跨组织转移与负责人交接前拒绝、重复目标无部分写入。[安装回归](../../../tests/admin_install.py) 的 `admin-api --api-only` 含 `000022` 旧组织回滚重迁、共享岗位与通知保留；`admin,blog,forum` 的文件会话及 `--database-sessions --database-queue --browser --module blog --module forum --create-admin` 通过。含本人拒绝、同部门负责人换岗、审计、Chromium 阅读确认并往返调岗、博客论坛指定部门核验名单随调岗移除和恢复。模块全特性 42 通过、3 忽略，工作区格式与严格 Clippy、前端构建、三语站点构建、桌面和手机、两挂载点各 6831 个锚点通过。

18889 副本从成员任职将 7 号从内容中心专栏作者调至技术部主编，两个岗位均为旧版共享岗位，调岗后目录和 API 一致。18888 同步 `app-j_e6n5Mj.js`，80 表核对一致，5 个账号和原 4 条任职保留。备份 `before-job-transfer.sqlite`、`demo-before-job-transfer`。

## 2026-12-19 U07 组织名册、负责人交接与最后任职保护

基线 `e0f70ef2e`。核对 Laravel Rust v0.3.0 的[事务锁语义](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queries.md#pessimistic-locking)、[构建器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder.rs#L606)和[数据库写入回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/database_writes.rs)。复用部门负责人、授权、审计、分页及 `begin_access_change`。迁移 `000022` 不把旧的部门负责人提升为组织负责人。[组织名册与交接协议](../../../docs/zh-Hans/packages/admin.md#organization)按组织汇总多层部门去重，部门名册仍限定直属任职，任命不授权。

macOS、Rust 1.100.0、`admin,blog,forum`：[三库独立双进程](../../../tests/admin_databases.py) `--require-modules` 通过。SQLite、MySQL 和 PostgreSQL 上同时任命同一人、同时撤销两部门不同岗位均一次 204 一次 409，另有外部组织任职仍保护本组织最后一岗。覆盖迁移回滚、越权 403、跨组织候选 422、名册及持久化。[安装回归](../../../tests/admin_install.py) `--database-sessions --database-queue --browser --module blog --module forum --create-admin` 通过，含禁用、过期快照、无角色自动添加、审计、Chromium 任命、刷新、解除及撤权。模块全特性 42 通过、3 忽略；工作区格式和严格 Clippy、前端构建、三语站点构建、桌面及手机、两挂载点各 6831 个锚点通过。

18889 副本升级：4 条任职统计为 3 人，7 号交接给 10 号、390px 刷新和解除、过期交接与撤销最后一岗 409，定制资源与文件会话通过。18888 同步 `app-BGdk0tIu.js`，原 80 表逐列数据核对一致，5 个账号、3 部门、3 岗位、4 任职，现任编号 0，备份 `before-company-lead.sqlite`、`demo-before-company-lead`。旧版共享岗位单独回滚重迁断言随下一轮纯 API 验收。

## 2026-12-19 S03／S06 新密码字符要求、策略跨进程生效与防自锁

基线 `6d5531c21`。按 Laravel Rust v0.3.0 [密码策略](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/passwords.rs)、[验证文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/validation.md)和[请求回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/validation.rs)核对。复用框架 `PasswordRule`、`Settings::refresh()`、Guard Provider 与写入审计。[管理页和独立客户端](../../../docs/zh-Hans/packages/admin.md#login-methods)支持四档字符要求；新建成员、个人改密和 `admin:user --create` 共用规则。保存、整组和单项恢复须保留本人可唯一匹配的密码标识或验证码收件地址。此检查不试登，不阻止宿主后来变更用户或部署配置。

首轮 SQLite 双进程读到旧密码策略，改为管理页显式读写、内置登录及密码写入、后台邮件读取持久快照。文件驱动验收另暴露新建成员共用本人密码复核限额，已拆分前缀，三个本人密码入口仍共用每分钟 5 次。macOS、Rust 1.100.0、构建守卫：`cargo test -p module-admin --all-features --locked` 42 通过、3 项预览忽略；[安全设置回归](../../../modules/admin/tests/session/settings.rs)覆盖空标识、同列及跨列重复、恢复冲突、可用替代项、新旧密码与 Artisan。工作区格式与严格 Clippy、前端生产构建、三语站点构建、桌面和手机浏览器及两挂载点各 6831 个导航锚点通过。

`admin,blog,forum` 制品：[三库双进程](../../../tests/admin_databases.py) `--require-modules` 在 SQLite、MySQL、PostgreSQL 上验证另一进程立即拒绝弱密码、无残留账号、旧快照 409、恢复后直接建号。[安装回归](../../../tests/admin_install.py) 文件会话及 `--database-sessions --database-queue --browser --module blog --module forum --create-admin` 通过，含 Chromium 策略预览、刷新、弱密码 422、SMTP 验证码、审计与撤权。18889 原站副本移除管理员手机号后仅手机号保存 422，加入用户名并收紧字符要求后旧密码重登、390px 回读、文件会话设备和定制资源通过。18888 同步 `app-oEXzI6c8.js`，80 表数据一致，5 个账号、4 条任职保留，备份 `before-security03.sqlite`、`demo-before-security03`。注册开关、会话期限和维护模式仍待单独验收。

## 2026-12-19 P03 逐台退出本人登录设备

对照 Laravel Rust v0.3.0 [退出其他设备](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md#logging-out-other-devices)、[数据库处理器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/session/database.rs)及[回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/session_database.rs)。逐台撤销是本仓扩展。[个人中心](../../../docs/zh-Hans/packages/admin.md#profile)沿用宿主 Guard、密码确认、限流和审计；[条件删除](../../../docs/zh-Hans/the-basics/session.md#conditional-session-removal)复核原生数据库会话正文、用户索引和有效期。保留其他 Guard 共用的会话。文件驱动仅可查看本机和批量退出，独立令牌与宿主记住登录凭据另管。

macOS、Rust 1.100.0、`13b61e7db` 加本批修改：`cargo test --locked -p openrust-framework --test session_devices` 4 通过，含明文、加密、过期及并发迟到写回。`admin,blog,forum` 的 [三库 HTTP](../../../tests/admin_databases.py) `--require-modules` 验证加密会话、两进程同一选择一次 204 一次 404、旧 Cookie 401、其余两端存活、错误密码 422、跨会话句柄拒绝与审计脱敏。[完整安装](../../../tests/admin_install.py) `--database-sessions --database-queue --browser --module blog --module forum` Chromium 三端撤销、共享 Guard、索引误归属及撤权通过。前端生产构建通过。

合入 `df150eaa9` 后的 `569b41647` 加本批修改，工作区 `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。三语指南构建、两个挂载点桌面和手机、每个挂载点 6828 个锚点链接通过。开发站使用文件驱动，逐台撤销以隔离数据库会话实测为准。

## 2026-12-19 U09 岗位编码与按编码分配任职

基线 `900c9949e`。岗位使用全站唯一的可空自定义编码，沿用字典标识规则，保留 `pos-` 命名空间给按原主键生成的编码。列表和任职选择同时支持名称与编码。复用 `admin.organization.manage`、任职检查和审计，改码不改岗位编号；省略保留，传 null 恢复自动编码。`000021` 回滚删除编码列，文档提示备份；同级部门索引专项改为按路径回滚，核对保留岗位自定义编码。

macOS、Rust 1.100.0、构建守卫、隔离 `codes-check`：`admin,blog,forum` 的 `tests/admin_databases.py --require-modules` 三库通过，覆盖重复迁移与回滚、无权 403、格式 422、跨部门同名、大小写冲突 409、编辑回读、恢复自动编码、调动冲突保留岗位与任职、审计。`tests/admin_install.py --database-sessions --database-queue --browser --module blog --module forum` Chromium 实测表单校验、编辑、刷新后按编码搜索、名册和任职。模块全特性测试 38 通过、3 项预览忽略；工作区格式、严格 Clippy、前端生产构建、三语文档构建、浏览器和锚点两种挂载路径通过。

18889 在原站副本验证三个旧岗位自动编码、改码搜索及定制业务入口后部署 18888。按原列核对 80 表数据，仅追加迁移；5 个账号、3 个岗位、4 条任职保留。回滚备份 `before-positioncodes.sqlite`、`demo-before-positioncodes`，入口 `app-BmCYxbjH.js`。

## 2026-12-19 U08 同级部门唯一与跨组织授权保护

从 `2094a361e` 接续[逐页规格](../plans/admin-product.md)。按组织、上级编号和名称建立唯一索引，先建后删；根节点按组织判重。复用框架 `KeySelector::Columns`、`DatabaseError::is_unique_violation` 和后台权限变更事务。跨组织移动核对下级、任职与指定部门数据范围；成功创建、更新、移动在原审计事件中附动作和部门编号。搜索与名册使用完整路径。首轮浏览器打开名册后删除空部门出现 SQLite 500，组织写入统一在读快照前取得写锁；MySQL 夹具显式使用 UTF-8 查询中文记录。

macOS、Rust 1.100.0、构建守卫、隔离源码 `siblings-check`，`admin,blog,forum`：`tests/admin_databases.py --require-modules` 三库验证同名分支、同级新增/改名/移动冲突、403、范围引用阻止跨组织、解除后移动、审计、双进程创建 201/409 和删除 204/404、回滚冲突保留记录与唯一约束、消重后回滚及重迁。`tests/admin_install.py --database-sessions --database-queue --browser --module blog --module forum` 复测同级冲突保留输入、跨分支创建、搜索、名册和删除通过。`cargo test --locked -p module-admin --all-features` 38 通过、3 项手工预览忽略，含同名分支调岗后旧记录 404。工作区格式、严格 Clippy、前端生产构建、三语内容和站点构建、`check_browser.mjs`、`check_scope.mjs` 两个挂载点通过。大树性能另验。定制站构建中磁盘触线，守卫持锁清理，32.30 GB → 94.24 GB，释放 61.94 GB，保留源码和业务库。

18889 旧站副本迁移，登录、定制业务资源、两分支同名部门、同级拒绝和搜索完整路径通过。同步 18888，原 80 表数据一致，仅追加迁移，5 个用户、4 条任职保留；备份 `before-siblings.sqlite` 和 `demo-before-siblings`，入口 `app-S_cxnsb8.js`。

## 2026-12-19 Admin 单模块和完整开发预设

用户确认后台和开发框架只保留 `modules/admin`。沿用[产品基线](../plans/admin-product.md)的声明式资源、包发现与官方扩展，合并为 Cargo 包 `module-admin`、Rust 库 `openrust_admin` 和单个 `AdminServiceProvider`。新模块、博客、论坛都依赖同一个包。完整预设包含框架驱动和官方扩展；纯 API 只省略后台 UI，独立打包与业务包另选。空应用的普通依赖树不含 Admin。收件箱自动登记，优先复用宿主迁移，回滚保留共享通知表。实测 Telescope 默认记录会在业务队列留下诊断任务，后台预设改为显式开启采集，应用配置优先。

macOS、构建守卫：`tests/admin_modules.py --compile` 隔离安装、重复安装、生成 Shop、包发现、填充、资源和 OpenAPI 通过；追加核对两种 `--dry-run` 计划覆盖 46／45 项特性。纯 API HTTP 通过，`admin,blog,forum` 数据库会话和队列 Chromium 实测铃铛、标为已读、后台登录、邮件、分组、范围和 Excel 下载通过。`tests/admin_databases.py --require-modules` 在 SQLite、MySQL、PostgreSQL 上验证迁移、回滚、通知记录保留、双进程访问及撤权。`tests/admin_upgrade.py` 从 `a431df246` 升级保留应用定制、账号会话、任职、菜单和撤权；使用独立旧模型宏构建指纹避免缓存混用。模块全特性 38 通过、3 忽略，应用骨架 2 通过，工作区严格 Clippy、格式和三语检查通过。未重跑 `install:full` 全套外部服务验收；编译扩展不代表每个扩展的可视化管理已完成。

开发站按新模块结构在 `target/tmp/admin-demo/one-host` 编译，使用旧站原有应用定制。18889 副本实测登录、收件箱、定制页面、文章、博客、论坛、分组和权限后切换 18888。原 38 张表记录保留，仅追加迁移记录及 42 张表，备份 `before-adminone.sqlite`、`demo-before-adminone`，入口 `app-BZto4pWz.js`。

## 2026-12-19 S03 仅验证码登录的操作者绑定检查

设置保存和恢复增加默认空实现的 `SettingsPage::validate_actor`。内置登录关闭密码时，使用验证码认证本身的地址格式、唯一账号、Provider、停用和 Gate 检查，至少一个启用渠道须匹配当前操作者。检查不发送消息，不能替代真实投递测试。宿主登录仍由宿主接管。

macOS SQLite：全特性模块 38 通过、3 忽略，验证空手机号、非国际格式、重复绑定、日志驱动均返回 422，配置不变，唯一号码可保存。纯 API、`admin,admin-excel,blog,forum` 数据库会话与队列 Chromium 通过，SMTP 收码后验证仅邮件登录及恢复密码，覆盖警告文案。前端、双包严格 Clippy、格式、三语通过。18889 副本未绑定号码拒绝切到仅短信，补绑后同一表单重试成功，官方 Telnyx 本地模拟移动端登录通过。18888 `app-KIdpSao9.js`，`before-otpguard.sqlite` 核对 38 表一致。未验证公网短信及外部邮件投递。

## 2026-12-19 U06 博客与论坛按读取范围导出 Excel

两模块声明 `Resource::EXPORT`，复用资源列表、查询筛选、作者隔离、读取范围、独立导出能力和审计。`admin,admin-excel,blog,forum` 的 `tests/admin_databases.py --require-modules` 在 SQLite、独立 MySQL、PostgreSQL 的双 HTTP 进程上检查两个真实工作簿：仅有列表权限 403、关键字过滤、移出分组后原记录消失、恢复成员后重新可见、正文及作者编号未导出、审计 200／403。`tests/admin_install.py --database-sessions --database-queue --browser --module blog --module forum` 在启用和关闭 `admin-excel` 两种构建通过，Chromium 创建后下载并解包核对，关闭时隐藏入口。四包严格 Clippy、工作区格式和三语内容检查通过。

18889 宿主副本新增两个独立模块并执行迁移和 `admin:user 1`，浏览器创建、下载、核对正文排除后同步至 18888。`before-scopexlsx.sqlite`、`demo-before-scopexlsx`、`before-scopexlsx-src` 可回滚。原 36 张表记录无删除或修改，仅增加 2 条迁移、12 项 administrator 权限，新增 `blog_articles`、`forum_topics` 两表；开发站现有 38 张业务及框架表。博客和论坛仍为首批作者资源，未完成全部内容业务。

## 2026-12-19 U02／U06 双进程并发编辑和真实记录撤权

复现 SQLite 两个进程基于同一 `original` 编辑分组时返回 200、500，原因是延迟事务先读再升级写锁。分组变更与数据范围写入在 SQLite 上先用零行更新取得写锁，再读取快照；MySQL、PostgreSQL 仍使用行锁。读取范围不占用额外写锁。

macOS，`admin,admin-excel,blog,forum` 制品运行 `tests/admin_databases.py --binary <制品> --driver sqlite --require-modules`，再经 `tests/mysql_acceptance.py --` 和 `tests/postgres_acceptance.py --` 换用 `mysql`、`pgsql`，三库均通过。每库两个独立 HTTP 进程、两个管理员会话同步提交，分组及两种业务资源数据范围均为一次成功、一次 409。验证成员权限 403、分组不授予角色、迁移冲突整批回滚与审计、组合搜索；移出分组后另一进程博客和论坛列表为空，旧链接详情、更新、删除 404，读写有效计数均为零，恢复成员后原内容保留。含重复迁移、回滚、重装及用户 Excel 导出；未测业务资源 Excel 数据范围或长时间高负载。

纯 API、完整制品数据库会话与队列 Chromium、模块全特性 38 通过 3 忽略、双包严格 Clippy、工作区格式、三语检查通过。18889 隔离副本 Chromium 登录、U02 同快照并发 200／409 后同步开发站，`before-accessrace.sqlite` 和 `demo-before-accessrace` 可回滚；18888 原 36 表一致，仍开放三种密码标识。

## 2026-12-19 L01 Socialite 浏览器回调与准入审计

`python3 -B tests/admin_socialite.py` 在隔离归档中装入后台模块与 Activitylog，复用 Fortify 用户套件的 SQLite 迁移、Google 协议模拟端点和 Socialite PKCE。390px Chromium 从后台点击 Google，完成授权、回调和会话轮换；首次无准入时 `/me` 403 且无成功登录审计，授予 `admin.access` 后全新浏览器再次通过同一身份登录，`/me` 200、账号 ID 1，数据库保持一条绑定及一条成功审计，未写入授权码或 state。GitHub 仅验链接，未连接公网。回跳服从宿主配置。`module-admin --all-features` 38 通过、3 忽略，双包严格 Clippy、格式与三语检查通过。18889 回归密码和模拟短信登录后同步 18888，`before-sociallogin.sqlite` 36 表核对一致；开发站未启用第三方提供方。

## 2026-12-19 L01 宿主通行密钥注册、登录与认证审计

隔离源码运行 `fortify:install`，关闭宿主视图，开启 `email-verification`，重编译 `admin,fortify`，执行 `tests/admin_install.py --binary <制品> --fortify --passkey`。macOS SQLite、localhost、Chromium CTAP2 虚拟认证器通过：错误密码拒绝，头像菜单密码页确认后注册，退出后使用可发现凭据登录，会话令牌轮换，核对密码、注册和通行密钥登录审计；停用后同一凭据仅能登录宿主，后台返回 403 且不展示注册入口。原 Fortify 双因素挑战和恢复码重放拒绝通过。修正宿主接管时可写入无效备用登录标识的缺口。宿主审计标头只用于区分客户端，不作为授权依据。

官方客户端按需加载并随制品保留许可。`module-admin --all-features` 38 通过、3 忽略；双包严格 Clippy、工作区格式、前端与三语内容检查通过。Socialite 仅验宿主命名路由前缀、提供方过滤和缺失路由隐藏，第三方回调联调、实体认证器和通行密钥列表及删除待验。18889 旧宿主副本回归密码及 Telnyx 模拟短信登录；18888 更新 `app-Cu20rQZj.js`，`before-hostkeys.sqlite` 与 36 表核对一致，未安装 Fortify 的开发站仍仅显示已配置密码方式。

## 2026-12-19 L01／S03／S05 密码、短信和邮件验证码

密码标识与独立免密通道分离。复用本仓 Fortify 两步认证的 Guard 登录与会话轮换、`RateLimiter::reserve`、Cache 原子占位、现有后台 SMTP 和官方短信通知通道。短信 `log` 不可作为凭据来源。`POST /login/code` 仅向唯一绑定且有后台准入的账号投递；`POST /login` 复核会话、绑定、Gate、停用状态、有效期和消费标记。缓存使用应用密钥签名，不保存明文验证码。默认关闭免密方式，保留宿主登录接管边界。

macOS SQLite：`admin-api --api-only`、`admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，390px 实收本地 SMTP 邮件进入工作区，含审计、邮件配置保护、无可用方式、无驱动与阈值拒绝。模块全特性 37 通过、3 忽略，覆盖短信仅登录、跨会话、发送限流、停用复核和会话轮换。两包严格 Clippy、格式、前端与三语检查通过。18889 隔离启用官方 `sms`，Telnyx 驱动请求本地 `/v2/messages`，核对发件人、收件人、认证头、幂等键和接收回执；390px 收码登录及仅短信隐藏密码和切换项通过。18888 `app-Dyg-1I1v.js`，36 表核对一致，仍为密码登录，未开启未配置的短信或邮件。未实发公网短信或外部邮件，未验跨节点并发、真实供应商模板和过期计时。第三方、Passkey、图形验证码、异常提醒及完整多因素策略仍待验。

## 2026-12-19 S03／S06 登录方式自由组合

按用户要求取代先前的邮箱必选限制。参考 [django-allauth 的 LOGIN_METHODS 集合](https://github.com/pennersr/django-allauth/blob/main/allauth/account/app_settings.py) 和 [authentik 的多字段识别](https://github.com/goauthentik/authentik/blob/main/authentik/stages/identification/models.py)，设置和参数页共用复选框，登录时使用单一输入框和宿主 Guard。显式 `admin.login_fields` 不再自动追加邮箱，旧站若仍需邮箱登录须在列表中列出。选择与部署取交集，空交集拒绝保存；后续部署移除所有选项时拒绝登录，不回退到邮箱。账号邮箱仍作内部账号键，保留冲突检查和共享限流。

macOS SQLite：纯 API 和完整 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含空选、部署限制、刷新、修订冲突、撤权及审计。单夹具超过真实登录限流后按含邮箱与不含邮箱分开验证，模块全特性 36 通过、3 忽略，含单标识、两两组合、旧邮箱字段拒绝和宿主接管。两包严格 Clippy、格式、前端、三语检查通过。18889 副本 1440px／390px 交替验证七种组合保存、刷新、登录标签，实登仅用户名、仅手机、用户名或手机和三者全开。18888 `app-BdJxk0aA.js`，36 表核对通过，当前跟随部署开放三项。未验外部认证服务或短信验证码。

## 2026-12-19 U06 选择核验用户

`GET /roles/scopes/users` 复用 `authorized` 和 `user_page`，只返回编号和姓名，包含本人和无后台准入的核验对象。按姓名或编号分页检索，保留直接输入编号；切换对象清除上次结果。名单读取遵循普通 GET 策略，核验记录数仍走已审计的 `scopes.effective`，不切换身份。

macOS SQLite：`admin-api --api-only` 和 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含访客 401、缺管理能力或内置管理员身份 403、空查询 422、分页、选择 Reader、核验并切换到本人。模块全特性 35 通过 3 忽略、包严格 Clippy、格式、前端及三语检查通过。18889 副本 1440px／390px 搜索用户 7 并预览成功，18888 `app-R14A71A4.js`、36 表核对通过。未验跨库及大用户目录性能。

## 2026-12-19 S03／S06 内置登录方式

旧宿主与主仓宏版本不同，改用独占 `admin-demo-host` 构建目录。18889 副本 1440px 限制仅邮箱后用户名被拒、邮箱成功，390px 恢复部署配置后用户名登录成功；18888 `app-BTLZcUwm.js`、36 表核对通过。

沿用 S03 的 Settings、Guard、限流与审计链。参考 [Fortify 的登录管线](https://github.com/laravel/fortify/blob/1.x/src/Http/Controllers/AuthenticatedSessionController.php)，宿主接管仍关闭独立密码入口。`login_mode` 只能缩小 `admin.login_fields`，保留邮箱，默认跟随部署。`SettingsPage::context()` 仅提供只读环境说明，设置页预览有效标识，参数页共用选项；保存和恢复回传修订。

macOS SQLite：`admin-api --api-only`、`admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含保存刷新、过期修订、非法模式、撤权与审计。`module-admin --all-features` 35 通过 3 忽略，含用户名、手机号、仅邮箱正反登录、恢复、部署收窄和 Fortify 配置接管 404。两包全特性严格 Clippy、格式、前端及三语检查通过。本轮未重新安装完整 Fortify 双因素宿主，注册、验证码、会话期限与维护模式仍待验。

## 2026-12-19 U07／U08／U09／U10 真实默认组织

采纳默认组织方案后，迁移 `000018_default_admin_organization` 取代仅显示缺省名称的方案。新装初始化一个启用组织，无示例部门和岗位。已有未归属部门时使用独立组织，名称冲突自动加序号。历史共用岗位记录所属组织，不改任职或拆分岗位。单组织自动选择，多组织可切换；`PUT /organization/companies/{record}/default` 要求组织管理权限，按编号加锁、校验旧默认编号并审计。禁止停用或删除当前默认组织，切换不搬迁成员或扩大角色范围。

macOS SQLite：`admin-api --api-only` 通过，含新装、旧版同名组织、共享岗位、单步回滚、重迁、重复迁移、跨组织任职拒绝、默认保护、切换冲突、审计及撤权。`admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，覆盖切换、刷新、恢复、成员任职与原数据范围。长会话测试在启动夹具阶段出现线程栈溢出，将启动夹具置于堆上后默认测试栈全特性 34 通过 3 忽略，包严格 Clippy、格式、前端及三语检查通过。未验跨库并发及原生 Windows。

开发站同步：18889 旧站副本迁移、重复迁移、1440px 简中和英文、390px 简繁中文通过；验证单组织隐藏选择、编辑任职可选共享岗位、默认组织改名后新增部门自动归属。首次发布因 SQLite 只读核对连接无法打开而自动回退，36 表核对一致；改用允许创建 WAL 辅助文件的连接并开启 `query_only` 后重发通过。18888 入口 `app-B9UcUz77.js`，组织 ID 1，3 个部门、3 个共享岗位归入默认组织，4 条任职未改动，36 表按预期差异核对通过。

## 2026-12-19 未指定组织时的显示名称

18 种语言的组织缺省名称调整为“默认组织”，仅更改显示，不写入组织或调整授权。开发站副本含 0 个组织、3 个部门、3 个岗位、4 条任职，2 个岗位跨部门共用。18889 Chromium 验证 1440px 简中、英文及 390px 简繁中文的部门、岗位、用户任职和数据权限树，窄屏从用户抽屉核对。正式前端构建及三语检查通过。18888 部署 `app-CPdWm66q.js`，36 表与备份一致。真实默认组织及旧岗位迁移仍属后续设计。

## 2026-12-19 U06 直属部门核对

`GET /roles/scopes/preview/{user}` 新增 `department_id`，按直属任职筛选已获准的所有者，可与组织和姓名组合，不包含下级。复用原管理员校验、权限查询、任职表和分页。组织和部门必须匹配同一条任职；切换组织清空部门选择。只读筛选不写入角色策略。

macOS SQLite：纯 API 安装验收通过；完整 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，实测直属与下级区分、组织不匹配、非法编号、兼职、收紧权限及浏览器部门树。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端、三语检查通过。18889 副本 1440px 和 390px 组合筛选只命中指定成员，18888 已部署 `app-BXRZ1L6y.js`，36 表核对一致。未验跨库及大规模任职性能。

## 2026-12-19 现场回归：头像下拉菜单对齐

按现场反馈将 18px 图标列与 12px 间距收紧为 16px 列与 6px 间距，文字向图标靠近 8px。18889 上述五组视口与语言复测七项间距均为 6px，垂直居中，行高 40px；18888 已核对 CSS 与 36 表备份。自动化改读布局坐标，排除入场缩放动画影响。

旧版副本实测待办、最近操作和设备文字横坐标为 1171，其余为 1179。头像菜单单独使用双列布局，模块与内置图标统一 16px，文字间距 12px，触控粗指针行高至少 44px，长用户名截断。正式完整制品浏览器验收通过，加入所有行图标、文字起点及间距回归。18889 Chromium 实测 1440px 简中浅色和英文深色、390px 简中深色、阿拉伯语 RTL 和德语浅色，七行均对齐，无横向溢出，点击偏好保持工作区。18888 部署 `app-BDD9_M40.js`，36 表与备份一致。未做真机触控验收。

## 2026-12-19 U07／U09 组织、岗位启停与任职保护

迁移 `000017_add_admin_organization_position_status` 默认启用旧组织与岗位。复用 `PUT /organization/{kind}/{record}/status`、组织授权和行锁。仍有部门的组织、仍有任职的岗位不能停用；停用后禁止新增或迁入部门、分配任职。管理页按状态筛选，任职选择器排除已停用项，审计区分组织与岗位。

macOS SQLite：纯 API 及 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含冲突、非法字段、撤权、恢复、审计、筛选、刷新及原菜单无整页重载回归。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端及三语检查通过。18889 副本 1440px／390px、重复迁移、回滚与重迁通过。18888 已备份部署 `app-CnolcZ-Y.js`，36 表原字段按行及重复次数比对一致，仅新增迁移记录。岗位旧列查询改用覆盖索引，未排序结果顺序不同。未验跨库并发。

## 2026-12-19 现场回归：父菜单标题消失与切页闪屏

开发站隔离副本实测：深色侧栏选中父标题为黑字，连续点击用户分组、用户管理、角色管理、权限管理触发 4 次 document 请求。Ant Design 将叶项前景色复用于深底父标题，菜单分组又截断了 Layout 的冒泡处理。改由 Menu 接管普通激活并单独指定父标题颜色，保留原生修饰键链接及独立编辑页离开确认。

正式 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 验收通过，新增标题颜色、文字和整行切换、前进后退、工作区节点不变及零文档请求断言。18889 副本 1440px／390px 深浅主题与两种侧栏组合验证，含键盘 Enter 和移动抽屉，切页 0 次 document 请求，深底父标题为白色。18888 备份部署 `app-Uc2Appqt.js`，36 表逐行一致。

## 2026-12-19 U08／U06 部门启停、任职与指定范围保护

迁移 `000016_add_admin_department_status` 默认启用历史部门。`PUT /organization/departments/{record}/status` 复用组织授权、部门行锁和启停审计。存在下级、负责人、任职或指定范围引用时拒绝停用；停用后保留原岗位，不允许新增下级、绑定岗位、增加任职或保存为指定部门。部门管理支持按状态筛选并显示完整路径。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含下级与任职冲突、停用后写入拒绝、指定范围双向保护、恢复启用、撤权和审计。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端及三语检查通过。18889 副本 1440px／390px 启停、刷新、状态筛选、重复迁移、单步回滚及重迁通过。18888 备份部署 `app-C-f-JacL.js`，36 表原字段逐行一致，新增一条迁移记录，原部门全部启用。未验跨库并发和超大组织树。

## 2026-12-19 U08 部门负责人交接和排序

新增迁移 `000015_add_admin_department_management`。部门按排序值、名称、编号稳定排列。通过直属名册指定或解除负责人，`PUT /organization/departments/{record}/leader` 要求 `admin.organization.manage` 和原负责人快照。与调岗共用部门行锁，禁止撤销负责人最后一个直属岗位。交接审计记录部门与人员编号，不授予角色或额外数据范围。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含非直属拒绝、多岗移除、最后岗位保护、撤权、冲突、排序边界、浏览器设置和解除、刷新与审计。module-admin 全特性 34 通过 3 忽略，关闭默认特性部门范围专项 1 通过，包严格 Clippy、格式、前端及三语检查通过。18889 副本 1440px／390px 交接、重复迁移、单步回滚与重迁通过。18888 备份部署 `app-DAt0YBxF.js`，36 表原字段逐行核对，新增一条迁移记录，历史部门两列均为 0。未验跨库并发及外部用户删除。

## 2026-12-19 U07～U09 目录筛选和直属任职名册

组织、部门和岗位支持名称检索，部门和岗位可限定组织，岗位可再按部门筛选；匹配的子部门展示完整路径。`GET /organization` 按部门、岗位聚合实际任职用户，点击人数通过 `/organization/{kind}/{record}/members` 查询只读名册，沿用 `admin.organization.manage`、姓名或编号查找和用户分页。直属部门不累计下级，多岗按人去重；任职增减沿用原接口与审计。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 及 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含一人多岗、上级零直属、撤销任职、未知节点、拒绝访问、部门路径和两类名册。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端及三语检查通过。18889 副本 1440px／390px 验证两岗一人、部门岗位筛选、名单和受限账号 403。18888 备份部署 `app-DuPYexd0.js`，36 表逐行一致。未验跨库聚合与大树性能；负责人、排序和启停另验。

## 2026-12-19 U02 分组组合查询、分页与编辑冲突

`roles/groups` 在数据库按名称或标识、启停、成员组合筛选，复用资源分页参数并仅汇总当前页人数；未传分页参数保留原列表契约。表单提交四字段 `original`，沿用分组事务行锁比对，拒绝覆盖其他人的修改。实测发现宿主将空说明转为 null，已统一还原为空字符串。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 及 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过。验证字面通配符、空页、组合条件、总人数、无效参数、旧快照 409 与审计、另一客户端编辑后 Chromium 保留草稿。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端及三语检查通过。18889 副本 25 组，1440px／390px 翻页、检索、筛选和受限账号 403 通过。18888 备份部署 `app-dJQBHiXj.js`，36 表逐行一致。未验跨库排序规则和高并发写入。

## 2026-12-19 U01 用户创建日期筛选

用户目录和精确标识查询接受 `created_from`、`created_through`，按库中日期从起日零时至止日次日零时之前过滤，保留原角色及组织等条件。无创建列时隐藏控件并拒绝筛选；历史空时间不补写。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 通过，含闰日末尾、非法日期、反向区间、分组与状态组合、空集刷新和清空。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端及三语检查通过。18889 独立副本注入日期，1440px／390px 筛选刷新及受限账号 403 通过。18888 备份部署 `app-BoUnhAHo.js`，36 表逐行一致。未验跨库时间戳转换及大表性能。

## 2026-12-19 个人登录设备与退出其他设备

内置改密账号从头像菜单进入，`GET /me/devices` 以当前身份读取原生数据库会话，逐条检查守卫和凭据指纹，不返回会话编号。文件驱动明确只显示当前请求。批量退出沿用 `Auth::logout_other_devices`、密码确认、限流与写操作审计。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only --database-sessions`、`admin,blog,forum --database-sessions --database-queue --browser --module blog --module forum` 和文件会话 HTTP 通过。验证另一用户索引误归属、匿名及撤权拒绝、双端登录、错误密码、退出后旧端 401、本端保留与审计。module-admin 全特性 34 通过 3 忽略，两包严格 Clippy、格式、前端及三语检查通过。18889 独立存储及数据库副本 1440px／390px 验证头像入口、文件驱动提示、退出其他设备与其他账号保留。18888 备份部署 `app-C4EkZQpx.js`，36 表逐行一致。未验加密会话和跨库；M01 团队在线用户及逐台撤销另验。

## 2026-12-19 J01／J02 日期和 HTTP 状态筛选

Activitylog 查询支持整秒时间边界及一级 JSON 属性包含条件，沿用框架查询构造器。后台审计按操作人、事件、HTTP 状态和时间组合查询，先筛选再按编号游标取页。前端按浏览器本地起止日期计算左闭右开时间段，切换页面重置筛选与游标。个人最近操作沿用本人编号。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 及 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过，含登录 429、秒级边界、非法日期与状态、204 跨页和浏览器清空条件。Activitylog `--test activitylog` 12 通过，module-admin 全特性 34 通过 3 忽略，三包严格 Clippy、格式、前端与三语检查通过。18889 副本 1440px／390px 状态 200、日期空集、重置和受限账号 403 通过。18888 备份部署 `app-DUDmUYg1.js`，36 表逐行一致。未验其他数据库 JSON 条件及大日志查询耗时。

## 2026-12-19 U01／J01 登录时间、来源 IP 与账号历史

内置登录由 `Request::get_client_ip()` 读取可信代理处理后的地址，失败记录不关联提交的用户。登录日志、工作台和用户详情使用既有审计。用户目录另查 `admin.audit.view`，通过 Activitylog `latest_per_causer` 在当前页批量取最近记录，不逐人查询。登录历史沿用审计游标。旧记录缺少地址展示为未知。宿主或 Fortify 接管的登录不在此范围。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 及 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。实际两账号登录、匿名失败与 429 不覆盖成功历史、IP、受限账号拒绝、用户抽屉及撤权回归通过。Activitylog 独立测试夹具补齐 BCP 47 语言配置后 `--test activitylog` 11 通过；module-admin 全特性 34 通过 3 忽略，关闭默认特性的角色会话专项 1 通过。三包严格 Clippy、格式、前端及三语检查通过。18889 副本 1440px／390px 实测新旧登录记录和作者 403。18888 备份部署 `app-CkfKquCC.js`，36 表逐行一致。未验反向代理、跨库、大量日志性能及全工作区 Clippy。

## 2026-12-19 U01／U07～U10 组织树筛选及用户任职维护

用户目录与标识查询增加 `assignment=companies:1`、`departments:5` 或 `positions:7`，部门包含同组织下级，按任职子查询限制后再分页，批量读取当页全部任职。另查 `admin.organization.manage`，无权时不返回组织数据或用户任职，传筛选条件直接 403。用户编辑和成员任职共用任职表单、接口和审计，列表显示组织及部门完整路径。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。覆盖多岗位不重复、分组和任职交集、分支筛选、非法节点、跨组织空集、移出后重查、Chromium 任职与刷新、审计。module-admin 全特性 34 通过 3 忽略，含仅用户管理权限的账号不可查看任职或按其筛选。包严格 Clippy、格式、前端和三语检查通过。18889 副本 1440px 分配岗位、390px 组织筛选后移除、角色保持及受限作者 403 通过。18888 备份部署 `app-DA2111bh.js`，36 表逐行一致。未验大树参数上限、跨库及并发调岗。

## 2026-12-19 U01／U02 用户目录分组联动

用户管理及精确标识查询支持 `group_id`，0 表示无任何分组，停用组仍计入。先限制范围再统计、分页，批量读取当前页的成员关系。用户抽屉复用分组增减接口、`admin.users.manage` 和原审计，明确提示共享分组策略影响；不授予角色。切换筛选清空跨页勾选，刷新保留分组条件。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。覆盖多组、停用组、未分组、非法编号、姓名与状态组合、迁移后名单、Chromium 移出再加入及审计。module-admin 全特性 34 通过 3 忽略，含受限账号读取、写入 403。包严格 Clippy、格式、前端和三语检查通过。18889 副本 1440px 移出、390px 加入、刷新后筛选、角色关系不变及作者 403 通过。18888 备份部署 `app-CYd2_XFA.js`，36 表逐行一致。未验大规模分组、跨库及精确标识与分组联查专项。

## 2026-12-19 U06 按任职组织和所有者筛选预览名单

`GET /roles/scopes/preview/{user}` 在 `permitted_owners` 结果上按 `organization_id` 限制任职范围，再复用 `user_page` 按姓名或编号检索、计数和分页。多岗不重复。只读筛选不写入策略，不改变实际记录统计或原保存、核验审计。

macOS SQLite：`tests/admin_install.py` 以 `admin-api,blog,forum --api-only` 和 `admin,blog,forum --database-queue --browser` 均带 `--module blog --module forum` 通过。含无效组织、跨组织空集、多岗计数、同部门规则收紧后检索不可见、撤销任职及 Chromium 组合查询。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端和三语检查通过。18889 副本在 1440px、390px 按组织和编号查询双岗用户仅返回一人，受限作者 403。18888 备份部署 `app-C7DDicij.js`，36 表逐行一致。未验跨库、大规模组织或并发任职变更。

## 2026-12-19 S09 受限缩略图和裁剪副本

`module-admin` 启用框架 `image`，`cargo tree --locked -p openrust -e normal` 默认不含 `image`，启用 `admin-api` 后包含。`GET /media/{record}/thumbnail` 经原附件授权后按需生成 192 像素以内等比 PNG；列表和共享选择器使用小图。`POST /media/{record}/crop` 另查上传权限和 PNG 策略，按摆正后的像素选区生成当前用户私有副本，沿用上传持久化、失败清理和审计。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 及 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。384×128 输入生成 192×64 小图，192×128 裁剪不改变原件，含非法选区、禁用 PNG、范围外、撤权、删除后访问、审计编号及 Chromium 操作。module-admin 全特性 34 通过 3 忽略，包严格 Clippy、格式、前端与三语检查通过。定制宿主构建触及 32 GB 停线，守卫持锁清理后重建成功。18889 副本 1440px 拖选、390px 数字输入，下载 100 像素宽副本检查首像素为右侧绿色，受限作者无法读取缩略图。18888 备份部署 `app-d0w4ekMd.js`，36 表逐行一致。未验大图并发、动态 WebP、EXIF 样本、自定义驱动、外部盘或全工作区 Clippy。

## 2026-12-19 S09 上传时间、日期筛选及图片尺寸

迁移 `2026_12_19_000014_add_admin_media_metadata` 保存新上传时间和像素尺寸。复用 `openrust::image::encoded_dimensions` 读取文件头，不解码像素。旧附件未知值保留 NULL。列表按浏览器本地起止日换算 Unix 秒，后端在授权范围内应用 `uploaded_from`（含）、`uploaded_before`（不含）后统计和分页。移动目录保留上传时间，沿用上传审计。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。含 PNG 1×1、PDF 无尺寸、秒级边界、非法区间、撤权与浏览器同日起止筛选。module-admin 全特性 34 通过 3 忽略，严格 Clippy、格式、前端和三语检查通过。18889 副本重复迁移、旧记录空值、1440px 与 390px 上传日期筛选及作者隔离通过。18888 备份部署 `app-DX1oH7eS.js`，36 表逐行核对，仅新增迁移记录及附件三个空字段。未验跨库、夏令时切换、全部图片格式及 EXIF 方向；尚待图片裁剪、缩略图和外部盘。

## 2026-12-19 S09 批量上传、批删与磁盘清理重试

选择或拖放 1～20 个文件后逐个复用上传接口，显示逐项结果并只重试失败文件。`DELETE /media` 复用 `bulk_ids`，逐项检查范围并按编号加锁，缺失、越权或仍有引用时整批保留。迁移 `2026_12_19_000013_create_admin_media_cleanup` 支持单删和批删在同一事务内移除附件并登记清理，提交后删除原件。磁盘清理失败返回 202，`GET/POST /media/cleanup` 仅按授权编号查询或重试，不向客户端返回路径。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。数据库触发器拒绝删除时两个原件及记录保留；实测磁盘路径被目录占用时仅失败项待清理，恢复后重试成功。Chromium 模拟首项 503，重试后两文件均仅一份，批量确认删除三件后临时链接 404。module-admin 全特性 34 通过 3 忽略，含混入他人附件、清理记录隔离及撤权。严格 Clippy、格式、前端、三语检查通过。18889 副本迁移两次，1440px 多选上传，390px 批删、刷新后重试清理和作者隔离通过。18888 备份部署 `app-DCYVeRTm.js`，原 35 表逐行核对，仅新增迁移记录及空清理表。尚未验跨库并发、进程中断、外部盘及网络响应丢失时的上传去重。

## 2026-12-19 S09 登录后临时下载

`POST /media/{record}/link` 仅接受 1～60 分钟，复用 `Url::temporary_signed_route` 和 `signed:relative`。签发受审计，不写入链接。下载再次检查当前账号准入、`admin.media.view` 及附件所有权范围。前端显示到期时间，可复制或下载。链接不会授予他人访问权限。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。含匿名 401、缺签名或追加参数 403、撤权 403、范围外或删除 404、目录移动后下载、返回期限与审计。module-admin 全特性 34 通过 3 忽略，严格 Clippy、格式、前端和三语检查通过。18889 副本 1440px／390px 生成一分钟链接、下载 PDF、拒绝更改参数与受限作者。18888 备份部署 `app-CDXbfEpQ.js`，35 表逐行一致。

补充执行 `cargo test --locked -p openrust-framework --test request_signature_tutorial` 为 5 通过 1 失败。过期签名 403 用例通过；`native_signatures_share_wire_query_rules_and_typed_failures_over_http` 第 239 行重复 `tag` 的原生处理器 URL 未包含 `a%20b`，待框架单独核对。本次媒体路由只传数字编号，未修改框架。未实测媒体链接自然过期或反向代理前缀。

## 2026-12-19 S09 媒体目录与单选、批量移动

迁移 `2026_12_19_000012_create_admin_media_folders` 建立按所有者隔离的单层逻辑目录，旧附件 `folder_id=0`。支持建立、改名、删除空目录、筛选、直接上传至本人目录和单选或批量移动。复用媒体权限、`bulk_ids`、事务行锁和审计。移动只改归类，目标目录必须和附件同属一人，移回未归档仍检查每项权限。审计含目标目录和附件编号。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过，覆盖同名冲突、无效输入、重复与缺失编号、非空保护、批量移动、已发布图片及下载不变、浏览器创建移动和重载。module-admin 全特性 34 通过 3 忽略，含跨所有者整批拒绝及撤权；严格 Clippy、格式、前端和三语检查通过。18889 副本迁移两次，1440px 建目录、上传和改名，390px 移出和删除空目录，受限账号隔离。18888 备份部署 `app-DEm1SGfX.js`，核对原 34 表，仅新增迁移记录、原附件列默认 0 和空目录表。未验 MySQL、PostgreSQL 和跨进程竞态；仍缺上传时间及尺寸、裁剪、临时链接、批删与外部盘。

## 2026-12-19 S09 媒体组合筛选与单文件拖放

媒体库按文件名、图片或 PDF、上传者及后台引用状态组合查询。先应用原文件权限范围再筛选、统计及分页。仅管理全部媒体的用户显示上传者筛选。引用查询使用 `admin_media_references` 中登记的媒体编号，多处引用只计一次。拖放单文件复用原上传、类型与大小限制、持久化及操作审计。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。含非法筛选 422、撤销管理全部权限后指定他人编号仍为零、撤销查看权限 403、多处引用及最后解除、Chromium 拖入 PDF 和组合检索。module-admin 全特性 34 通过 3 忽略，严格 Clippy、格式、前端及三语检查通过。18889 副本实测上传、1440px／390px 文件名与未引用筛选、受限作者隔离。18888 备份后部署 `app-DNLIuBVU.js`，34 张表逐行相同。尚缺目录、时间及尺寸、裁剪、移动、临时链接和批量操作；未实测 MySQL、PostgreSQL。

## 2026-12-19 S02 默认布局、账号水印与对比度

`ui_brand` 增加 `layout`（side、top、mixed）与布尔 `watermark`，旧配置默认左侧菜单、关闭水印。沿用设置授权、快照、重置、参数及审计。工作区通过 Ant Design Watermark 显示账号编号；桌面个人布局按浏览器、后台路径和账号覆盖，选择跟随全站可清除。外观草稿对照浅色、暗色面板计算文字对比度，页签文字低于 4.5:1 时调整。宿主另有设置组时 S02 默认选中后台外观。

macOS SQLite：`admin-api --api-only`、`admin,blog,forum --database-queue --browser --module blog --module forum` 经 `tests/admin_install.py` 通过，覆盖非法值、快照冲突、审计、HTML、对比度、顶部导航、个人覆盖重载及恢复。module-admin 全特性 34 通过 3 忽略，严格 Clippy、格式、前端及三语检查通过。18889 副本验证暗色混合菜单、390px 抽屉、水印不拦截操作、作者 403。18888 部署 `app-Bdhzt6Kq.js`，34 表逐行一致。未验所有控件与任意配色组合、RTL 及多浏览器；水印不提供防截屏能力。

## 2026-12-19 S05 后台 SMTP 发件人与试发

`ui_mail` 使用 Settings 管理后台邮件启停、发件地址和名称，可按组或参数恢复。`module_admin::send_admin_mail` 与试发共用宿主命名 `smtp` 邮件器。主机和凭据由部署环境管理。试发要求查看和修改权限，仅接受已保存版本，收件人来自当前身份，复用框架限流及操作审计。未交付短信、模板、签名和多服务商配置，未验外部 SMTP、TLS 及实际收件箱送达。

macOS SQLite：`admin,blog,forum` 配合 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，回环 SMTP 收到一封邮件，核对发件地址、名称、主题和收件人；覆盖未保存草稿、禁止指定收件人、撤权、限流、恢复和审计。`admin-api --api-only` 验证禁用返回 409、SMTP 421 返回 502、无投递。module-admin 全特性 34 通过 3 忽略，严格 Clippy、格式、前端和三语检查通过。18889 副本 1440px 保存、390px 试发与恢复、作者 403。18888 备份后部署 `app-BaVbFd_0.js`，核对 34 表仅角色 3 新增邮件查看和更新两项权限。

## 2026-12-19 U06 自定义所有者策略与启用分组

`Resource::OWNER_SCOPES` 声明 `OwnerScope` 的稳定标识、标签及用户编号子查询。仅接受该资源已登记的策略，保存或替换自定义策略必须提交原快照。已下线的规则不匹配任何人，不自动回退为继承。通过原 `permitted_owners` 查询复用多角色并集、资源范围交集及创建限制；操作日志增加资源和策略标识。博客与论坛显式登记 `custom:group`，共享启用分组不解除作者隔离。

macOS SQLite：`tests/admin_install.py` 在 `admin-api,blog,forum --api-only` 和 `admin,blog,forum --database-queue --browser` 均带 `--module blog --module forum` 通过。含浏览器切换和刷新、未知及下线模式、缺失或旧快照、停用与重新启用、移出成员、读写与创建限制、工作台统计及审计。四包全特性 34 通过 3 忽略，严格 Clippy、格式、前端构建及三语检查通过。18889 隔离副本中编辑角色选择共享分组，文章 1 从 404 到 200，非同组文章 2 仍 404，移出成员后文章 1 再次 404；1440px／390px 预览核验与真实列表一致，作者配置入口 403。18888 备份部署 `app-hWew-aj8.js`，34 张表逐行一致。未验多数据库并发、复杂自定义查询性能和 Excel 专项。

## 2026-12-19 U06 已保存范围与资源操作核验

`POST /roles/scopes/effective/{user}` 由内置管理员在已有所有者预览之后主动触发。通过会话 Guard 的用户提供器和 `Gate::for_user` 读取目标准入、停用状态与操作权限，复用资源真实查询和角色数据范围计算列表、详情、更新和删除各自的匹配总数。操作者也须有资源列表和对应操作权限。只返回统计，审计操作者、目标及资源。未覆盖创建、动作、额外写入校验、自定义数据策略及跨库并发，核验结果不能替代实际请求鉴权。

macOS SQLite：`admin,blog,forum` 运行 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，含无任职、同部门、全部仍受作者限制、仅列表授权、目标停用、操作者撤权、审计和会话身份不变。两包全特性 34 通过 3 忽略，严格 Clippy、格式、前端和三语检查通过。18889 副本 1440px 与 390px 的列表核验数均与实际文章接口总数一致，受限账号 403。18888 备份后部署 `app-AB4stfsg.js`，34 张表逐行一致。

## 2026-12-19 S06 参数配置

设置组沿用原查看与更新权限，按组、键名、标签和覆盖状态筛选。通过 `SettingsPage::PARAMETER_SCOPE` 显式公开登记字段的默认值、范围、覆盖与锁定状态。Settings 直接读取加载时的默认值、持久化快照及版本，不按值是否相等猜测覆盖。单项恢复同时要求 `RESETTABLE`，复用原设置校验、存储预检、媒体引用事务和审计。未启用元数据的宿主组可查看和编辑原登记字段，不展开默认值。无版本的自定义仓储无法识别同值回写。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。覆盖同值覆盖、版本冲突 409、未登记键 404、缺版本 422、撤权 403、单独解除 Logo 引用、审计、浏览器搜索和编辑、实际密码下限 12→18→12。三个包全特性 68 通过 4 忽略，追加宿主字段保密及未启用恢复端点回归通过；严格 Clippy、格式、前端构建与三语检查通过。18889 隔离副本 1440px 修改、390px 单项恢复、作者 403 通过。18888 备份部署 `app-CvZaUYlT.js`，34 张表逐行一致。

## 2026-12-19 U02 按成员筛选与批量迁移

分组列表支持按成员编号筛选；成员抽屉可迁移到其他启用组。`POST /roles/groups/{record}/transfer/{destination}` 沿用 `admin.users.manage` 与批量编号校验，按编号顺序锁定两组，在事务内更新成员关系。停用组可迁出，成员缺失或重复时整批回滚。审计投影增加目标编号。

macOS SQLite：`admin,blog,forum` 制品运行 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，覆盖同组拒绝、目标停用、批量冲突回滚、原组删除、角色不变、审计、撤权及 Chromium 筛选后迁移。两包全特性 34 通过 3 忽略，严格 Clippy、格式、前端构建和三语内容检查通过。18889 副本 1440px 建组加人、390px 迁移后刷新及受限账号 403 通过。18888 备份部署 `app-CaqLLPJo.js`，34 张表逐行一致。其他数据库的反向并发迁移尚未实测。

## 2026-12-19 S04 私有盘上传策略

`ui_uploads` 管理 `local` 私有目录、1～5120 KiB 上限和 JPEG、PNG、WebP、PDF 开关。设置页可显式测试，保存及恢复前复用同一写入、内容回读和删除检查。媒体库与选图器使用 `GET /media/policy`，上传仍由服务端验证内容和扩展名。历史附件沿用已存路径。未覆盖 S3、多磁盘切换、凭据管理及外部驱动故障。

macOS SQLite：`tests/admin_install.py` 的 `admin-api --api-only` 和 `admin,blog,forum --database-queue --browser --module blog --module forum` 通过。覆盖非法目录、无可用格式、目录被文件占用时测试和保存 503 且原配置不变、探针清理、旧快照 409、停用 PNG 和超限 422、新目录实际写入、恢复后下载、审计、撤权 403。两包全特性 34 通过 3 忽略，严格 Clippy、格式、前端构建和三语内容检查通过。18889 独立数据库与私有盘 1440px 测试及保存、390px 恢复、作者 403 通过。18888 备份部署 `app-BT27StHK.js`，33 张表逐行一致，权限表只为管理员增加两项 `ui_uploads` 权限。

## 2026-12-19 S03 后台密码与内置登录限流

`ui_security` 独立查看、更新授权，保存前展示影响，支持原值冲突检查、重置和审计。密码最少 12～32 字符，上限仍为 72 字节；用于后台创建成员、个人内置改密和 Artisan 新建管理员，不修改现有密码。内置 Guard 按账号和 IP 限制 60～900 秒内 2～5 次失败，保留原路由限流和宿主接管。尚未覆盖前台注册、验证码、登录标识动态变更、会话期限、维护模式和跨主机限流。

macOS SQLite：`tests/admin_install.py` 完整制品 `--database-queue --browser --module blog --module forum`、`--create-admin --module blog --module forum` 均通过。实测非法阈值、短密码创建和改密 422、两次失败后第三次 429、刷新、恢复、撤权和审计。隔离源码安装 Fortify 并重编 `admin-api,fortify`，`--api-only --fortify` 通过，含直登 404、双因素挑战、恢复码重用拒绝。两包全特性 34 通过 3 忽略，严格 Clippy、格式、前端构建和三语检查通过。18889 副本 1440px 保存、390px 恢复及作者 403 通过；18888 备份部署后入口 `app-C_dWUh2U.js`，33 张表逐行一致，权限表只为内置管理员增加两项 `ui_security` 权限。

## 2026-12-19 S01／S02／S09 品牌媒体引用

网站 Logo、图标及后台 Logo、登录背景接入共享图片选择器和上传，可按名称检索。保存 `media:编号` 时在同一事务中写入设置和引用，校验附件权限、所属人及图片类型。访客仅能读取仍有引用的图片；媒体列表展示引用，删除引用中的图片返回 409。后台 Logo 留空时沿用网站 Logo。引用由管理设置 API 维护，直接写入宿主 Settings 的场景、存储故障补偿、跨库并发、图片解码与裁剪、外部磁盘、完整媒体目录尚待验收。

macOS SQLite：`admin-api --api-only` 及 `admin,blog,forum --database-queue --browser --module blog --module forum` 均通过 `tests/admin_install.py`。覆盖未授权、他人图片、无效编号整组拒绝、公开图片字节及响应头、多处引用、重置和清空后 404、删除、浏览器选择与刷新。两包全特性 34 通过 3 忽略，严格 Clippy、格式、前端构建与三语检查通过。18889 独立数据库和附件根目录验证重复迁移、1440px 上传、访客登录页标志、390px 侧栏与恢复后删除、作者 403。18888 备份后部署 `app-CCJN6iOA.js`，原 32 张非迁移表逐行一致，引用表为空。

## 2026-12-19 S01／S02 默认值恢复

网站设置和后台外观启用 `SettingsPage::RESETTABLE`，宿主自定义组默认关闭。POST 只接受原始快照，复用 Settings 的逐字段 reset 和单次保存，仅恢复页面字段。编辑器分开撤销草稿与恢复持久化配置，后台名称和颜色可即时预览。尚待媒体选图、登录背景、水印、默认布局、暗色检查以及锁定字段专项。

macOS SQLite：`admin,blog,forum` 制品 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，覆盖输入 422、旧值 409、只读 403、恢复审计、HTML 回读、草稿撤销、网站整组恢复与刷新。两包全特性 34 通过 3 忽略，严格 Clippy、格式、前端构建和三语检查通过。18889 副本 1440px 保存、390px 恢复站点和品牌、旧宿主 site 未启用恢复、作者 403 通过。18888 备份后部署 `app-B0F5A0AC.js`，32 张表逐行一致，权限表仅内置管理员新增 `ui_brand` 查看、更新两项。

## 2026-12-19 U06 含下级与显式全部

新增 `department_tree` 与 `all`，原同部门和指定部门仍只匹配直接任职。按当前任职在资源查询内递归，同组织向下去重；显式全部仍与资源业务条件取交集。指定部门改用组织树，保存携带原模式与部门集合，旧快照返回 409。兼容未传 `original` 的直接写入。SQL Server 不支持子查询内递归，入口按驱动关闭，已有该规则时该分支不匹配。尚未验收 MySQL、PostgreSQL、并发压测、业务自定义范围和最终授权预览。

macOS SQLite：`admin,blog,forum` 制品 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，覆盖无任职、三级展开、分支移出及移回、撤职、旧快照冲突、作者隔离、审计。两包全特性测试 34 通过 3 忽略，严格 Clippy、格式、前端与三语检查通过。18889 副本实测树选择和策略保存，移出分支后原文章 GET/PATCH 从 200 变为 404，直接任职记录仍可读；1440px、390px、作者 403 通过。18888 备份部署后 33 张表逐行一致，入口 `app-Bs_gNAf9.js`。

## 2026-12-19 U08 多级部门

组织下可新增子部门、改上级或移回顶级。树展开到岗位，任职和岗位选择器显示完整路径。沿用组织内名称唯一，部门写入按编号锁定拓扑并校验祖先，拒绝自环、后代、跨组织和未知上级，保护有子部门的删除与跨组织移动。旧部门 `parent_id=0`；原未归类部门先编辑所属组织再新增下级。U06 同部门仍限直接任职，含下级需另设显式策略；负责人、排序、启停、跨库并发与大树性能待验。

macOS SQLite：`admin,blog,forum` 制品 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，含三层展开、移动回读、改名保留上级、非法移动、删除保护及审计。模块全特性 34 通过 3 忽略，严格 Clippy、全仓格式、前端构建与三语检查通过。18889 副本重复迁移、1440px 创建子部门、390px 刷新展开及作者 403 通过。18888 备份后部署 `app-DR4oOi-0.js`，原 32 张非迁移表原列逐行一致。

## 2026-12-19 S07～S08 动态字典

`admin.dictionaries.manage` 管理字典类型与有序项目，按修订号防止旧页面覆盖。`Resource::DICTIONARIES` 已接入默认待办优先级和论坛主题类型，保留固定枚举上限。Schema 按请求回读，停用键可显示、可筛选、不可新写；绑定保护按当前登记字段判断。单类型上限 500 项，管理页整组读取，尚未验证大规模字典、停用业务包后的引用、跨库与 Excel 专项。

macOS SQLite：`tests/admin_install.py` 分别通过 `admin-api --api-only` 与 `admin,blog,forum --database-queue --browser --module blog --module forum` 制品验收，覆盖重复、引用保护、旧版本 409、禁用值写入 422、旧记录筛选与局部更新、审计、撤权和浏览器下拉禁选。三包全特性测试、严格 Clippy、前端构建和三语检查通过。18889 副本重复迁移与同步授权，1440px 创建、拖动、停用、390px 刷新、Schema 与普通账号 403 通过；18888 备份后部署 `app-B69SIsR-.js`，除迁移及权限表外原 30 张表逐行一致，仅管理员新增字典权限。

## 2026-12-19 S01 网站设置第一批

`website` 与宿主 `site` 分组共存。站名、描述、公开图片路径、时区、语言、版权、联系方式、备案和关键词共 11 项，复用 Settings 保存、授权、审计与冲突检查；处理空字符串经输入中间件变为 null 的快照冲突。宿主读 `Settings<module_admin::Website>`，后台 HTML 应用站名和图标。当前按公开路径填图，尚待媒体选图、默认值恢复和业务站点消费；语言与时区为站点资料，不修改进程配置。

生产构建、格式、两包全特性严格 Clippy、34 测试通过 3 忽略、三语检查及 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，含非法图片与时区、旧快照 409、空值清除、HTML 转义、跨请求回读和撤权。18889 副本 `admin:user 1` 重复同步、1440px 保存与 390px 刷新、作者 403 通过；备份后更新 18888，入口 `app-DTvnJERt.js`，31 张表逐行一致，权限表仅内置管理员增加 `website.view/update` 两项。下一轮对照 S02～S06，优先检查设置消费者与真实生效路径，推进数据字典；U06 下级部门须先补齐部门树。

## 2026-12-19 U06 角色数据范围第一批

内置管理员凭 `admin.roles.manage` 维护普通角色的资源读写限制。资源声明 `OWNER_COLUMN` 后按本人、同部门、指定部门过滤或清除限制，多个匹配策略取并集，与业务 `scope` 取交集。复用查询构造器原 `group_predicates` 为复合条件加括号，公开该入口供扩展使用。博客与论坛均已声明作者列。预览仅为角色策略允许的所有者，不代表最终授权。未覆盖下级部门树、并发冲突提示、独立关联资源、MySQL/PostgreSQL、导出及批量专项实测。

`admin,blog,forum` 制品 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过：非法资源、无任职、指定部门、兼任查询、调岗后旧地址、统计、搜索、详情、增改删和作者隔离。四包全特性测试 34 通过、3 忽略；严格 Clippy、格式、前端构建及三语检查通过。18889 定制站副本迁移两次，桌面保存刷新、390px 预览和作者 403 通过；18888 备份后迁移，原 29 张非迁移表逐行一致，入口 `app-CONDEE_W.js`。下一项 S01 复用 Settings 及已有冲突检查。

## 2026-12-19 U02 用户分组

`/admin/roles?tab=groups` 和 U02 已接入 `admin.users.manage`，分组独立于授权。迁移、分组维护与启停、分页搜索成员和候选人、批量加入移出、非空删除保护、审计及三语说明已落地。`admin,blog,forum` 制品执行 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过，含重复标识、错误成员整批回滚、停用、角色不变、审计目标、撤权拒绝、页面创建与刷新。模块全特性测试 34 通过、3 忽略，模块严格 Clippy、前端构建、三语正文检查通过。18889 副本两次迁移、桌面创建并批量加入两人、390px 查看、作者 API 403 通过。18888 备份并迁移，原 27 张非迁移表逐行相同，入口 `app-bznpODnX.js`。仅实测 SQLite，MySQL、PostgreSQL、并发及回滚迁移待验。下一项 U06：先核对资源的 `Resource::scope`、角色与任职，策略叠加不得放宽资源原有范围，覆盖列表及写入等全部消费者。

## 2026-12-19 标准页面框架与工作台首批填充

56 项共用页面清单，已接入项保留业务地址，未接入项按编号进入禁用操作的独立框架。工作台按审计权限显示本人最近成功登录，数据概览按全部或本人最近 20 条审计记录统计事件，可展开同一批明细。未覆盖全历史、组织筛选和日期对比；框架字段、动作仍为简体中文。

格式、严格 Clippy、前端构建、`module-admin --all-features`（34 通过、3 忽略）、`admin,blog,forum` 制品的 `tests/admin_install.py --database-queue --browser --module blog --module forum` 通过。检查目录和单页、未知编号、撤权、U02 刷新及 W02 统计。18889 定制站副本 Chromium 1440/390 验证 M05 框架、W02 跳转、作者不可见。18888 沿用旧后端，同步 UI `app-BHKOknUd.js`，U02 返回 200，28 张表逐行一致；新目录 API 仅在新版产品验证。

## 2026-12-19 完整菜单预览

菜单管理权限开启「全部菜单」与侧栏标准目录，实际链接从当前授权导航绑定，未接入项只读预览。`admin,blog,forum` 生产制品通过 `tests/admin_install.py --database-queue --browser --module blog --module forum`，Chromium 检查 7 个一级菜单、21 个目录、56 个标准入口，检索 M02 后进入队列监控。18889 定制站副本实测 1440px 和 390px，检索未接入的 M05、查看说明、跳转用户管理，普通作者无完整目录。备份后替换 18888 定制站，`/admin?menu=all` 返回 200，入口资源 `app-CH2VypS2.js`，28 张表逐行一致。定制站沿用原后端，目录数量不代表全部业务功能已上线。

## 2026-12-18 移除表格工具栏左上角标题

主仓 UI 类型检查、生产构建通过。18888 定制站基于原 `74c71783f` 前端单独应用标题调整。构建守卫触线后持锁清理，释放 67,619,438,592 字节，可用 99,491,041,280 字节，重跑成功。18889 SQLite 副本用 Chromium 在 1440px、390px 分别验证用户、角色、文章和分类：表格可见、无工具栏标题、页面无横向溢出。备份后切换 18888，入口 HTTP 200，核对新资源 `app-BelwS6qO.js` 及 28 张表内容一致。

## 2026-12-18 M02～M06 队列、失败作业、批次、调度历史和系统指标

- 在 `3b44309b4` 上接续。队列从默认值、`admin.queues` 及共享缓存中最多 256 组最近轮询发现，按进程实例和监听范围展示；15/60 分钟曲线记录 `JobProcessed`、`JobFailed`，前者包含释放或丢弃的处理事件。Worker 重启沿用框架全连接退出信号，重新拉起依赖进程管理器。失败次数来自实际失败事件，缓存有效期 30 天；未采到时为空。批次仅对跟踪成员的记录提供精确成功数。
- 手动执行要求 `allow_manual_run()`，复用调度执行链和防重叠锁，拒绝未知、重复和未授权标识。自动执行、手动执行及后台完成结果进入 `admin_schedule_runs`，保留 30 天，响应不含命令、参数、原始输出和原始调度异常。手动执行不更新常规定时轮询心跳。新增 Worker、失败、批次、调度的独立权限及逐项审计。系统页采样 CPU、内存、应用存储挂载盘，探测数据库、缓存和默认队列。
- macOS，守卫工作流 `admin-core` 构建 `admin,blog,forum`，`admin-mweb` 运行 `python3 -B tests/admin_install.py --binary target/tmp/admin-core/cargo-target/debug/main --database-queue --browser --module blog --module forum` 通过。隔离 SQLite、文件缓存、独立 Worker：其它队列自动发现、未登记队列拒绝、双层暂停、多项重试与同一 ID 并发重试只入队一次、失败回写、次数和趋势、清理、撤权、审计结果、重试批次失败项并取消后跳过、重启信号、系统探测。Chromium 核对各页数据、暂停恢复、自动刷新及博客论坛创建。首次实测发现不同写操作共享限流计数，改用专属前缀后通过。
- `cargo test -q --locked -p module-admin --all-features` 34 通过、3 忽略，包含手动成功和失败、拒绝命令输入、历史脱敏和心跳隔离。产品全特性全目标严格 Clippy、工作区格式、前端生产构建及三语内容检查通过。磁盘未触线，清理本轮闲置 Clippy 工作流的四个框架增量目录时取得三把 profile 锁，保留锁 inode；可用空间从 32,502,296 增至 37,271,228 KiB。
- 边界：失败与批次搜索限当页；未验证外部驱动、跨主机 Worker 进程管理、重试后成功的完整业务副作用和各平台系统采样。原 18888 站只读复核 HTTP 200，未部署本批制品，用户现场验收仍待进行。

- 框架提交 `40b604112` 后进一步归并：手动触发只改变 `schedule:run` 选取条件和重复次数，删除独立手动执行路径，复用原调度循环、作用域、信号、锁和生命周期。`queue:retry`、`queue:retry-batch` 及后台共用 `QueueManager::retry_selection`，按驱动的 `find_for_retry` 流惰性读取并用真实存储键重投。Horizon、Pulse、Telescope 沿用已有授权入口。
- 归并后 `schedule_clock` 15 通过、1 忽略，`failed_job_collections` 1 通过、1 忽略，后台手动执行 HTTP 复验通过。`admin-module-upgrade` 构建 `admin-api`，`admin-mapi` 运行 `tests/admin_install.py --binary target/tmp/admin-module-upgrade/cargo-target/debug/main --database-queue --api-only` 通过。受磁盘压力影响，在该升级工作流闲置时持三把 profile 锁回收两份旧特性增量目录，32,490,716 → 35,786,132 KiB。

- `typed_queue_job::typed_batch_retry_revives_members_and_prune_removes_them` 通过，验证修复失败条件后用共用重试路径恢复批次成员，Worker 执行至终态；归并后重新构建 `admin,blog,forum`，隔离 HTTP 和 Chromium 组合再次通过。

## 2026-12-18 M02、M05 轮询、暂停范围及调度运行记录

- `module-admin` 订阅 `Looping`、`CommandFinished`，按连接及队列记录最近轮询，按应用记录 `schedule:run` 最近完成时间、退出码、耗时。默认缓存保留一天；近期窗口分别为 60、150 秒，区分未采集、过期、时钟偏差和读取失败。无任务到期也记录调度完成。未公开命令输出、参数及任务载荷。
- `QueueManager::pause_flags` 分开读取全局和局部标记，`paused` 仍为有效状态。恢复操作只复核局部标记。新增最早待领取任务年龄、15 秒可选自动刷新。对照 Horizon 的等待和运行指标，任务年龄不等于预估排队时长，近期轮询不保证进程在线。
- macOS，经守卫运行 `tests/admin_install.py --binary <main> --database-queue`，分别加 `--api-only` 或 `--browser --module blog --module forum`。隔离 SQLite 和文件缓存，显式停用内置 Runner，独立启动其他队列和多队列 Worker、调度命令。实测其他队列不污染默认队列、双层暂停互不覆盖、暂停期间任务仍为 0 次尝试且未领取、积压年龄可见、空队列年龄为空。Chromium 推进页面时钟确认自动刷新读到外部全局暂停和恢复，控制按钮仍对应局部标记。两组通过。
- `module-admin --all-features` 原 32 项通过、忽略 3；追加调度过期、未来时间、输出脱敏测试单独通过。工作区及产品全特性严格 Clippy、格式、前端生产构建和三语内容检查通过。尚缺吞吐曲线、失败重试、批次及逐任务历史。未更新 18888。

## 2026-12-18 Admin 产品与开发框架分层

- 源码对照：Filament [HasPlugins](https://github.com/filamentphp/filament/blob/c2fdc72ffdc371ec3ae6439b515b3cf1be485129/packages/panels/src/Panel/Concerns/HasPlugins.php) 的面板注册与标识、Laravel Modules [创建命令](https://github.com/nWidart/laravel-modules/blob/f155eb3b326c93723b528e764bec7ce822a0263f/src/Commands/Make/ModuleMakeCommand.php)和[启用命令](https://github.com/nWidart/laravel-modules/blob/f155eb3b326c93723b528e764bec7ce822a0263f/src/Commands/Actions/EnableCommand.php)。OpenRust 沿用 `make:*`、Cargo 特性与 PackageManifest；清单选中和当前二进制编译状态分开显示。
- `cargo test --locked -p module-admin --all-features` 通过 32、忽略 3；该组合严格全目标 Clippy 通过。六组普通依赖树核对默认无后台、纯 API、完整、博客、论坛及三模块共装通过。

- [产品入口](../../../modules/admin/README.md)：六个迁移保留原名，管理路由、品牌、前端源码与嵌入资产、产品测试迁入 `module-admin`。只由产品包发现装配两个 Provider；`openrust-admin` 保留 Resource、Page、会话授权、注册宏、生成器和 API 协议。博客和论坛不直接依赖产品包。
- macOS，`CARGO_PROFILE_DEV_DEBUG=0`，从仓库根经构建守卫运行。`cargo fmt --all --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings` 和三语 `node docs/tests/check_content.mjs` 均通过。构建期间守卫触发停线，持锁清理后重新编译。
- `admin,blog,forum` 制品运行 `tests/admin_install.py --binary <main> --module blog --module forum --database-queue --browser`，隔离 SQLite、实际 Chromium 验证三模块共装、登录、品牌、审计、资源读写及运维控制。`admin-api` 制品运行同脚本 `--api-only`，验证 API 可用、UI 与制品路由 404。均通过。
- `tests/admin_upgrade.py`：从 `a431df246` 升级隔离应用，旧资产目录移除后重新编译。原会话、定制页面与组件、角色及撤权、菜单、部门岗位、品牌配置和新资源内容通过。未修改 18888。
- `tests/admin_modules.py <三模块制品> --compile`：隔离宿主生成 Shop，拒绝重名、保留名称、越界路径和非模块特性。验证单模块迁移范围和重复执行。将生成的模型和控制器声明进新包，注册默认填充器，编译后执行 `module:seed Shop` 并核对实际建表；`make:admin-resource Product --module=Shop` 后再编译并核对 OpenAPI `/products` 通过。
- 在无真实密钥的隔离源码、SQLite、文件缓存及同步队列中实际执行 `migrate --force`、`install:admin --api-only`、`install:admin`、`install:blog`、`module:enable Forum`、`module:disable Blog --offline`。逐次经过安装器隔离编译预检，默认特性最终为 `admin-api,admin,forum`，停用博客保留其他选择。
- 边界：模块启停为编译期选择，需重编译和重启。未验收热插拔、跨平台及多数据库升级。博客、论坛业务完整度和 ADMIN-10 沿用原计划继续核对。

## 2026-12-18 恢复开发：品牌与审计、队列与调度、业务模块

用户要求恢复开发，开发者安装 Admin 后只需写业务模块；博客与论坛放入 `modules/`。三者以[固定 GitHub 源码对照及验收门槛](../plans/admin-product.md#benchmarks)为准。首轮核对 Ant Design Pro、Filament、Horizon、Ghost、WordPress、Discourse、Flarum。开发定时任务保持删除，以下调度均为宿主应用的 Artisan 调度。

- R1：应用 `admin-api`、`admin` 均装配设置及活动日志；`ui_brand` 分组负责公开标题及主色，组件地址仍由宿主决定。验证非法颜色 422、过期表单 409、标题转义、写入者和状态审计。默认无 Admin 的普通依赖树不包含这三个包。
- M02、M05：系统监控可查看默认队列指标、调度列表、下次时间、互斥及暂停例外，可分别暂停和恢复默认队列或整个调度器。读写权限分离。框架新增 `schedule:list --status-json`，保留原 `--json`，修正自动任务名可能泄露命令参数和回调路径的问题。
- BLOG-01、FORUM-01 起步：[模块指南](../../../docs/zh-Hans/packages/modules.md)。两个独立可选包提供迁移、作者范围、资源和管理 API，复用同一套界面。不存在业务专用 React 或手写 CRUD 路由。实际验证创建、编辑、读取、类型校验、伪造归属拒绝、转属后详情 404 与列表计数归零。
- macOS，经构建守卫 `admin-core`，`CARGO_PROFILE_DEV_DEBUG=0`，`cargo test --locked -p openrust-admin --features settings,activitylog` 通过 30、忽略 3；`cargo test --locked -p openrust-framework --test schedule_clock` 通过 14、忽略 1。`cargo fmt --all --check`、严格工作区 Clippy、前端 `npm run build` 和三语内容检查通过。前端构建有 Ant Design 指令及大块体积提示。
- 隔离 SQLite、文件缓存，分别编译 `admin`、`admin-api`、`blog`、`admin,forum`、`admin,blog,forum`，运行 `tests/admin_install.py`。共装另加 `--module blog --module forum --database-queue --browser`；Chromium 重新登录、队列和调度暂停与恢复、两个模块表单创建并由独立 HTTP 会话读取和删除均通过。独立 Artisan 读取暂停状态、撤销控制权后只读及拒绝写入均通过。未写入 18888。
- 未验收：命名队列、心跳、吞吐等待、失败重试、批次、调度历史与单任务触发；博客公开发布与版本、论坛版块权限与审核等专项完整流程；新功能全语种、三库、多系统和升级验收。以上是阶段证据，不标记完整交付。

## 2026-12-18 范围追加：管理后台覆盖整个 OpenRust 框架

用户要求将框架完整能力纳入后台。已将[框架能力与扩展接入矩阵](../plans/admin-product.md#framework-coverage)加入产品规格和 R7 退出条件。`admin-coverage` 守卫下读取应用与框架 Cargo 清单、`vendor/openrust-*/Cargo.toml` 和框架 `src/lib.rs`，逐集合检查：应用 47 个 feature、框架 15 个 feature、36 个包、58 个去重顶层公开模块均有规划归属。统计口径有交叉，不能相加或当作功能完成率。

本次只核对名称与规划覆盖。各模块的子能力、公开接口、管理页面、角色授权、独立客户端、停用恢复与实际消费者尚需逐项验收。原 66 页不含新增扩展专页；功能开发及定时任务仍暂停。

## 2026-12-18 范围确认：完整通用后台

用户明确要求「需要完整的管理后台功能」。将默认完整交付从建议调整为产品要求，补充[六组空站必验操作](../plans/admin-product.md#默认安装的必验操作)。此记录只确认目标，不代表 66 个页面已交付。内容起步包的装配、单叶导航及多角色范围仍待评审。未恢复开发或定时任务。

## 2026-12-18 重新规划记录：七项产品设计（待评审）

用户要求由助手梳理完整功能与默认安装、三级菜单、整体界面、逐页功能、开发者框架、技术架构与接口、开发阶段及验收标准。基于 `c6b9c12b9` 的分析，核对根 feature、Admin 路由、Resource、角色与检查工具、安装指南、原始对话索引及既有证据，形成[产品规格与交付计划](../plans/admin-product.md)。主计划、设计原稿和承诺核对表已建立对应入口。原有持续开发任务已删除，功能开发仍暂停。

- 书面范围：完整安装拟有 46 个业务菜单叶页；内容宿主可增加 10 个；另有 3 个登录/异常入口及 7 个个人入口。安装范围与菜单可见权限分别定义。逐页登记显示和输入、查询或分区、按钮、失败约束；附角色对照、三组文字线框、共用组件、接口差异、R0～R7 退出条件及原 13 项终验入口。
- 一致性检查：通过构建守卫 `admin-review-spec` 解析菜单代码块和逐页表，7 个一级、21 个二级、56 个三级入口与 10 个非侧栏入口对应 66 条唯一规格，无缺号、重复或孤立页面。七节、八阶段、表格列数和相关文档链接与锚点检查通过。
- 本次只更新内部开发记录。未重跑安装、编译、浏览器或业务验收，不改变任何交付勾选。下一次评审从[四项取舍](../plans/admin-product.md#acceptance)开始，再对照全新安装和三组页面设计；需要确认后才安排实现。

## 2026-12-18 08.01、10.03 组织管理与多级分类

- `tests/admin_databases.py` 在 SQLite、MySQL、PostgreSQL 完成安装、重复迁移、回滚、重装及双进程验收。两公司同名部门、按部门任职、错配 422、删除上级与移动在任岗位 409、受限角色 403。旧未归类记录保留。跨父节点重名后的降级需预先消除冲突，尚未验证此类降级。
- 分类为内容宿主登记的 `openrust_admin::Categories`，不默认占用业务表。`tests/access.rs` SQLite 验证三级移动、叶节点删除、自身、后代、不存在和负数上级、非叶保护。`tree=1` 完整目录用于组树。大目录、并发互移、MySQL/PostgreSQL 分类写入及文章关联待验。
- Chromium 18889 隔离副本实操组织、部门、岗位创建、展开、上级预选、成员任职，三级分类新增、展开收起、移动分支、搜索保留祖先，作者访问两项 API 返回 403。18888 升级前备份 `before-tree.sqlite`；14 张业务表原字段保留，3 个原分类为顶级。390px 中英阿页面宽度检查通过，未完成全语言及多浏览器终验。
- 完整/纯 API 包测试 31/30 通过，各忽略 3 项预览；双模式与工作区严格 Clippy、格式、前端构建、三语正文、构建、浏览器与链接检查通过。

## 2026-12-18 01、07 默认个人待办与列表标题

完整及纯 API 空宿主 `tests/admin_install.py` 均验证自动迁移、用户授权、菜单标记、空统计、创建、完成、正文保留、重新打开和撤权。`tests/admin_databases.py` 在 SQLite、MySQL 和 PostgreSQL 复跑迁移、回滚和重装。宿主显式宏优先，`18889` 副本验证工作台添加、失败保留输入、详情、完成和重新打开；390px 中英阿语无页面横向溢出。`18888` 升级比对 12 张表旧数据保留。默认消息、团队派发和通知联动仍待开发。

删除统一重复标题，保留一个 main 区域。Chromium 在验收站验证用户、角色、权限、文件、消息、待办、文章、分类、标签九页标题，另验用户列表英文、繁中、阿语，1440/1024/768/390px 检查表头与页面宽度。双模式 Rust 测试 30/29 通过，各忽略 3 项预览；双模式与工作区严格 Clippy、格式、前端、三语正文/构建/浏览器与链接通过。

## 2026-12-18 07.01～02 待办正文、统计下钻与用户管理命名

从 `4bf97f887` 接续。磁盘守卫清理后恢复 `18888`。新增可登记资源 `PersonalTodos`，验收宿主沿用 `todos` 并追加可空 `content`。首次回归清空正文收到 422，核实空串被全局中间件转成 null，修正可空规则的写入与 OpenAPI 类型。回归覆盖仅标题建单、超长和篡改归属拒绝、他人读取与更新 404、清空和详情。完整/纯 API 各 30/29 项通过，各忽略 3 项预览；双模式和工作区严格 Clippy、格式、前端构建、三语内容、构建、浏览器与链接通过。

在 `18889` SQLite 副本使用 Chromium 从右上角进入待办，新增、预览 Markdown 清单、详情查看、390px 编辑、重新打开、清空正文及作者跨账号 404 通过。用户管理的侧栏、标签、面包屑、列表与搜索已核对。升级前备份 `before-todo-content.sqlite`，原站复核 12 张表原字段与 5 条旧待办保留。原站与副本分别验证管理员 30 篇文章、20 篇草稿，作者 12 篇、8 篇；切换待办优先级/状态、图形偏好、筛选下钻、总数清除旧筛选、未读筛选、模拟两类读取失败独立恢复。副本验证标已读写入失败不扣计数，重试成功扣一。1440/1024/768/390px 与阿语窄屏测页面宽度。`tests/admin_browser.py --port 18765 --members` 在 WebKit iPhone 13、Chromium Pixel 5、Firefox 桌面通过，含新增工作台回归。未验本轮三库、实体设备、全量语言及空宿主自动建表。

## 2026-12-18 06.04 本人入口与持续交付目标

基于 `e2c33766d`，更新主计划、对话核对表和设计修订，持续开发以完整操作路径和现场证据为准。macOS Chromium 在 `18889` 副本和升级后的 `18888` 实测 1440px 侧栏、顶部、混合布局及 390px 抽屉。管理员在头像菜单进入最近操作，实查请求 `audit?actor=1`；个人待办进入宿主 `todos` 列表，铃铛打开收件箱。业务导航不重复展示；作者有待办但没有审计入口。升级备份比对 12 张表旧数据保留。仅验证入口位置，宿主仍负责待办数据范围，未交付通用待办。

完整和纯 API 模式分别 29、28 项通过，各忽略 3 项；含 `admin.personal_pages` 对已登记资源、保留名称和未知名称的回归。双模式及工作区严格 Clippy、格式、前端构建、三语正文、构建与范围检查通过。文档浏览器检查两次在不同页面触发 7 秒超时，临时将等待放宽至 30 秒后两种挂载路径、三语桌面和手机共 12 组通过，未改仓库测试。未重跑三库、多平台及实体设备。</n+
## 2026-12-18 01.03 高频导航与完整体验复核

从 `b0c613752` 对照 14 份历史记录与当前源码，主计划补七条业务路径。macOS Chromium 在 `18889` 副本与 `18888` 验收站登录管理员，筛选已准入、每页 1 条、第 2 页、滚动 143px，经过文章、部门和任职返回，页码和位置恢复。实测方向键、收藏、取消、最近访问清空、固定文章、关闭右侧、局部刷新、全屏进出、隐藏标签与面包屑、刷新和恢复默认。副本另验收藏置于快捷入口首位、390px 阿语 RTL 搜索与撤销成员管理权限后收藏和标签消失。原站比对 12 张业务表旧记录保留。

实测带版本号入口被异步块反向导入，导致两次会话初始化和两个快捷键弹窗。Vite 保留独立入口后反向导入为零。原测试以入口字节数限制后续错误响应，拆包后触发 LengthLimitError，恢复测试框架默认上限并保留资产逐字节比较。`tests/admin_browser.py` 的导航回归由隔离脚本在 Chromium、Firefox 桌面及 WebKit 390px 执行，核验单入口、单弹窗、前进后退和登录页未闪现。完整/纯 API 测试 29/28 通过，各忽略 3 个预览；双模式与工作区严格 Clippy、格式、前端构建、三语正文/构建及两项浏览器文档检查通过。未验实体设备、全部语言、跨机同步和整站刷新后的其他标签状态，未跑完整终验。

## 2026-12-18 成员任职查询标签截断

`0af822930` 的 `/admin/organization?tab=assignments` 在 Chromium 1320px 复现：标签容器 80px，中文文字 98px，末字被裁。改用 ProTable 自动标签宽度和响应式栅格。前端构建及验收宿主重编译通过。`18888` 复测中文标签 112px，输入框 296px；简中、繁中、英文和阿语在 1320、1024、768、390px 均完整且无页面横向溢出。按编号 7 查询一条，重置恢复四条。

## 2026-12-18 02.01 管理员跨页导出

接续 `899176ee3`。`POST /roles/members/export` 同时检查成员管理和导出权限，复用目录可见角色、状态和资源 Excel 写入。macOS 三库 `tests/admin_databases.py` 下载并检查禁用成员工作簿，混入本人 403。SQLite 专员回归验证授权前后、撤权、隐藏角色、内置管理员、重复与缺失编号、公式样式姓名按文本输出。首次扩展回归发现完整目录断言缺少新增 `can_export`，补入按 feature 判断的断言。默认应用依赖树无后台，`admin-api` 不引入 Excel 读写库。工作区格式和严格 Clippy、前端构建、三语内容、构建与两项文档浏览器检查通过。

Chromium 在 `18889` 副本和 `18888` 原站，按准入筛选每页一条，跨页勾选 9、10，在 1440px 与 390px 均下载到 `members.xlsx`，核对四列及两行，未含邮箱。副本审计属性仅有动作、编号和状态码。`admin:user 1` 同步后核对 12 张表旧数据保留，权限表只增加内置管理员的 `admin.users.export`。未复跑其他操作系统、实体设备或独立客户端。

修正断言后完整、带 Excel 的纯 API、最小纯 API 三组测试分别通过 29、28、25 项，忽略手工预览 3、3、2 项，三组严格 Clippy 均通过。原站作者直接调用导出返回 403。

## 2026-12-18 01 菜单切页闪屏

接续 `3963c7ffa`。原菜单整页跳转，会话检查前已挂载登录页。改为保留后台布局、按页面切换内容，独立编辑页仍走浏览器离开确认。`tests/admin_browser.py` 新增菜单、前进后退、顶栏节点连续性和登录页挂载监测。macOS 的 `18889` 与 `18888` 均通过 Chromium、Firefox 桌面及 WebKit 390px 实测，另验搜索跳文章与可见标签切换。Chromium 延迟文章响应到切回管理员后再释放，地址仍为成员目录；已登录刷新未挂载登录页。前端生产构建、完整模式 29 项通过，3 个预览忽略。升级保留 11 张业务表旧记录。未验实体手机及所有自定义布局。

## 2026-12-18 02.01 跨页批量启禁

接续 `49d9d07f9`。复用资源请求的 1～100 个唯一正整数校验。单人及批量操作在同一事务内顺序锁定目标并检查内置管理员。SQLite 测试混入本人、其他内置管理员、不存在账号、重复 ID、委派成员专员及触发器拒写。macOS 三库 `tests/admin_databases.py` 实测重复禁用和恢复、失败不部分解除、另一进程旧会话拒绝及恢复。完整/纯 API 29/28 项通过，各忽略 3 个预览；工作区与双模式严格 Clippy、格式、前端构建、三语内容及文档构建和浏览器两项检查通过。

Chromium `18889` 在已授权筛选每页一条时跨第二和第三页选中 9、10，确认后剩一人回到首页，390px 已禁用列表全选恢复，刷新后为空，无横向溢出。审计记录动作、编号与结果。未复跑其他操作系统及实体手机。

## 2026-12-18 02.01 管理员精确账号查询

接续 `b920089d2`。管理员管理切换到邮箱/用户名/手机号，`POST /roles/members/lookup` 仅匹配可维护成员，未授角色、本人和内置管理员不计入总数。委派专员 403。macOS SQLite、MySQL、PostgreSQL `tests/admin_databases.py` 实测邮箱、角色状态组合、非法请求和撤销最后角色后查无结果。SQLite 包测试另验中文用户名、国际区号、关闭字段、旧号码及通配符。完整/纯 API 28/27 项通过，各忽略 3 个预览。工作区及双模式严格 Clippy、格式、前端生产构建、三语内容和构建、浏览器与章节检查通过。

Chromium 在 `18889` 副本和 `18888` 实测三种标识、普通访客和本人查无记录、重置、刷新清空标识、390px 无横向溢出。副本 6 条查询审计属性仅含状态码，升级保留 11 张业务表旧记录。未复跑 Windows、Linux、实体设备或 MySQL/PostgreSQL 可选用户名和手机号列。

## 2026-12-18 02.01 管理员目录分页

接续 `dbb6a2531`。成员、角色候选和任职用户查询复用资源分页校验。macOS 三库 `tests/admin_databases.py` 通过：按创建时间排序后第二页、筛选后总数、非法大小和偏移溢出。扩展完整/纯 API 测试 28/27 项通过，各忽略 3 个手工预览，双模式和工作区严格 Clippy、格式、前端构建、三语内容/构建及浏览器和章节检查通过。

Chromium `18889` 以 25 条数据切换每页 10 条，刷新第三页显示 21～25，访问第 90 页回到第三页，中文检索回首页共 21 条。发现移动端默认隐藏条数选择器，改为单行后实测 390px 可从 10 切回 20、页面无横向溢出。`18888` 原账号复验共 4 条，升级前后 11 张业务表旧数据保留。未验实体设备、其他系统与实际末页撤权。

## 2026-12-18 第二次对话范围复核

对照 `bcf9cb0a2`、留存的 2750～2882 十份设计和 2993、3086、3237、3272 四份后续记录，按最新用户修订归并到[主计划](../plans/admin.md#当前交付清单)。[遗漏对照](../plans/admin-contract.md#容易被合并遗漏的要求)保留消息及章节。复核发现 `roles.tsx` 和 `role_api.rs` 固定每页 20 条，原稿另有批量、导出；`resource.rs` 的基础字段与只读关联未覆盖组件清单；`openapi.rs` 导出登记资源不代表所有内置模块。更正八组导航旧说法，分开历史原型和最终 13 项复验。这次整理不新增功能通过结论。

## 2026-12-18 06.04 本人退出其他设备

从 `2c29cca8b` 接续。内置改密页使用 Pro Components `ModalForm`、`ProFormText.Password`，`DELETE /me/other-sessions` 调用 `Auth::logout_other_devices`，后台页面、会话查询、授权 API 接入 `auth.session`。仅允许本人当前密码，拒绝指定目标账号，宿主 Fortify 接管时返回 404。默认骨架通过 `with_auth` 登录时建立指纹，定制宿主未建立指纹的旧会话不在保证内。

macOS `tests/admin_databases.py` SQLite、MySQL、PostgreSQL 双进程均通过：错误密码保留两端；成功后当前会话可用，另一进程已访问及仅登录的旧会话均 401，同一密码可重新登录。扩展完整及纯 API（`excel,settings,activitylog`）28、27 项通过，各忽略 3 项预览。格式、工作区与双模式严格 Clippy、前端生产构建、三语正文、站点构建及两项文档浏览器检查通过。

Chromium 隔离站 390px 实测弹窗，错误密码 422、正确密码 204，双浏览器上下文 `/me` 分别 200、401，再开弹窗密码为空。审计属性仅有状态码。`18888` 更新后只打开弹窗，11 张业务表旧记录均保留。未验 Windows、Linux、实体设备及定制 Guard。02.01 管理员重置其他成员密码和强退仍待实现。

## 2026-12-18 02.01 成员创建时间与排序

从 `de5e7b9ea` 接续。后台和 `admin:user --create` 在建号事务之前读取宿主列，按存在的时间戳列写数据库当前时间。目录支持 `sort=created_at`、`sort=-created_at`，空值最后，同值按编号，缺列宿主拒绝时间排序。原站旧账号无时间时显示“—”，不回填推测值。

macOS 下 `tests/admin_databases.py` 首次 PostgreSQL 排序返回 500，隔离库复现不排序也失败，定位 `created_at` 按文本列解码失败。改用驱动原生 `Value` 后 SQLite、MySQL、PostgreSQL 均通过新建时间、空值排序、非法排序和跨进程回归。工作区格式及严格 Clippy，扩展 `excel,settings,activitylog` 完整与纯 API 严格 Clippy 和测试（27、26 项通过，各忽略 3 个预览），前端生产构建、三语正文、站点构建、浏览器和章节检查通过。

`18889` 独立 SQLite 夹具含 2024 年记录、新建成员及空时间。Chromium 点击表头升降序、刷新、390px 抽屉读取时间均通过。更新 `18888` 后使用原账号核对表头及旧记录空值，11 张业务表旧记录保留。未复跑 Windows 和 Linux。下一项继续 02.01 密码重置与设备会话撤销。

## 2026-12-18 01.03、02.01 官方菜单间距与管理员列表

从 `f2c1f9ae0` 接续。核对 Ant Design Pro 6.0.3 仓库的 MIT 许可、`config/defaultSettings.ts` 和 `src/pages/table-list/index.tsx`。官方示例使用 Umi Max，当前 Vite 宿主直接用已锁定 Pro Components 3.0.0 的 ProTable；侧栏按该版本 `layout/components/SiderMenu/style/menu.js` 的 `token.marginXS` 配置 Ant Design Menu。尚未整体切换 ProLayout。

Chromium 隔离站与 `18888` 复验简中和阿语，1400px 桌面及 390px 抽屉均实测 16px 图标、8px 间距，父子标题起点一致。管理员管理筛选已授权和作者，刷新恢复；隔离站禁用成员后移出结果、切换已禁用可见，列设置可打开。初测发现重置按钮无文字，改用 18 语标签后复测重置、未授权过滤、窄屏宽度 390/390。原站升级比对 11 张业务表旧记录均保留。

macOS SQLite、MySQL、PostgreSQL `tests/admin_databases.py` 验证分页前组合过滤、禁用优先、恢复、无效状态与不可分配角色 422。角色授权状态不推断宿主 Gate。工作区格式与严格 Clippy、扩展完整和纯 API 严格 Clippy 及测试（27、26 项通过，各忽略 3 项）、前端构建、三语正文和文档构建、浏览器和章节检查通过。未复跑其他操作系统和实体手机。

## 2026-12-18 02.01 成员登录标识维护

从 `be87077ac` 接续。`admin.member_fields` 和 `admin.login_fields` 同时启用的 `username`、`phone` 才可由内置管理员新增和更新。省略保留原值，邮箱不可改；委派专员目录不暴露标识。新增回归发现 PCRE2 默认按字节匹配导致中文用户名被拒绝，改为 Unicode 模式后通过。

macOS 前端生产构建、工作区格式和严格 Clippy、三语正文、站点构建、浏览器与章节检查通过。隔离宿主 `openrust-admin` 启用 `excel,settings,activitylog` 完整及纯 API 测试分别 27、26 项通过，各忽略 3 个预览，两组严格 Clippy 通过。`tests/admin_databases.py` 在 SQLite、MySQL、PostgreSQL 复跑默认邮箱建号和授权通过。多标识写入仅在 SQLite 复验，未复跑 Windows 和 Linux。

隔离站 `18889` Chromium 新增成员并切至 390px 编辑中文用户名及带国际区号的手机号，邮箱及两个新标识均可登录，旧标识各 401；重复用户名 409，原记录不变。审计属性仅含状态码和目标编号。升级 `18888` 后用原账号确认表单，11 张业务表原记录均保留。下一项为准入状态、账号列表及筛选。

## 2026-12-18 02.01 管理员建号和姓名编辑

从 `e6d61cdaa` 接续。标准宿主的内置管理员通过“管理员管理 → 新增”或 `POST /roles/members` 同时创建用户与分配普通准入角色。`PATCH /roles/members/{user}` 只更新成员姓名。禁止委派专员建号、授予内置角色、篡改邮箱及修改自己和内置管理员。授予角色失败时用户写入回滚。宿主接管凭据和资料更新流程时关闭直接维护。

macOS 前端生产构建、`cargo fmt --all --check`、工作区严格 Clippy 通过；隔离宿主 `openrust-admin` 携带 `excel,settings,activitylog` 完整及纯 API 严格 Clippy 通过，测试分别 26、25 项通过，各忽略 3 个预览。`tests/admin_databases.py` 根应用制品在 SQLite、MySQL、PostgreSQL 均通过建号、重复邮箱 409、第二进程登录、改名、撤权后旧会话 403。三语正文、文档生产构建、浏览器和章节范围检查通过。

`18889` 独立库 Chromium 确认密码不符 422 并显示字段错误，建号 201 后按 ID 显示新用户及作者角色。首次切换视口立即断言宽度失败，待响应式布局生效后复验宽度 390/390，改名 204，新成员可登录且成员目录返回 403。建号审计属性仅含状态码。`18888` 原站仅打开新增表单，升级前后核对 11 张业务表无旧记录丢失。未覆盖最新 Windows、Linux、定制用户表和实体手机。下一项补账号标识与状态、密码重置及会话撤销。

## 2026-12-18 对话复核与 02.01 后台访问启禁

`72a0e597f` 补入[对话承诺核对表](../plans/admin-contract.md)。此前记录仅覆盖部分界面和技术路径，尤其不能用宿主资源、CLI 建号和框架独立能力代替产品操作。下一项为成员建号、编辑和账号列表，继续按核对表逐项交付。

管理员管理 → 编辑 → 禁用后台访问或恢复后台访问。`PUT/DELETE /roles/members/{user}/suspension` 仅限持有成员管理权限的内置管理员，保护自己及内置管理员。`admin_suspensions` 独立于宿主用户和角色；暂停期间拒绝旧会话，恢复后原有授权重新生效，不等于设备注销。升级需迁移。

macOS 下前端生产构建、工作区格式和严格 Clippy、隔离宿主 `openrust-admin` 携带 `excel,settings,activitylog` 完整与纯 API 严格 Clippy、测试分别 25 和 24 项通过（各忽略 3 个预览）。根应用 `admin,activitylog,settings,admin-excel` 制品运行 `tests/admin_databases.py`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 均通过空库迁移、重跑、回滚重建、双进程启禁和撤权。三语正文、站点构建、浏览器与章节范围检查通过。

Chromium 在 `18889` SQLite 副本分别登录管理员和作者，禁用后作者原会话访问 `/admin`、`/me`、文章列表均为 403，新登录 403，恢复后三个入口均为 200。`18888` 升级后使用原账号打开编辑抽屉，逐表核对用户、角色、关系、任职、文章、分类、标签、待办、媒体、消息无旧记录丢失，禁用表为空。未复跑 Windows、Linux 或宿主自定义身份组合。

## 2026-12-18 默认跟随系统与菜单间距

登录页与右上角共用语言菜单。跟随系统移除显式语言参数，保留筛选与其他查询；若有持久偏好，使用受 Web CSRF 保护的 `DELETE /session/locale` 调用 `SetLocale::store_preference` 清除宿主语言 Cookie。隔离站 Chromium 用繁中浏览器切换简中再恢复，另用宿主表单保存日语后恢复繁中。验收站复测搜索保留、简中和阿语下桌面 1400px 与移动 390px 图标宽 17px、文字间距 18px。实际应用浏览器打开 `/admin` 显示“跟随系统 · 简体中文”。前端生产构建、格式、工作区及双组合严格 Clippy 通过，macOS SQLite 完整模式 25 项、纯 API 24 项通过，各忽略三项手工预览。

## 2026-12-18 个人资料与修改密码

从 `05d150874` 接续。账号菜单拆分个人资料与修改密码。`GET /session` 的 `password_update` 给出改密入口；后台默认 `PUT /me/password` 经 Web 会话、CSRF、后台准入和限流，复用当前密码规则与 Hash，按本人编号和旧哈希条件更新，清除记住登录令牌并注销当前会话。若有宿主 `user-password.update` 则沿用同源路由，Fortify 或宿主登录管线下禁止直接改密。

macOS SQLite 隔离宿主中，完整组合 25 项、纯 API 24 项通过，各忽略三项手工预览。覆盖访客、错密、确认不符、附带他人编号、旧会话和旧密码失效、新密码登录及 Fortify 禁止直接写入。工作区格式、工作区及扩展双模式严格 Clippy、前端生产构建、三语正文、站点构建、浏览器和章节范围检查通过。

在 `18889` 独立 SQLite 副本用 Chromium 先打开个人资料，切到 390px 修改密码。错密和确认不符分别返回 422，成功 204 后回到登录页；旧密码 401，新密码 200。三条改密审计属性仅含状态码。更新 `18888` 后用原密码登录，验证四项账号菜单及两个独立页面，未在原站改密。未实测宿主自定义更新路由、其他设备会话及跨平台数据库组合。

## 2026-12-18 个人中心入口调整

按用户意见将个人中心和界面偏好移入右上角账号下拉菜单，保留原网址、标签及菜单搜索。生产构建通过。Chromium 在 1400px 和 390px 分别从头像进入资料页和偏好页，桌面侧栏及移动抽屉均无个人中心分组。更新 `18888` 后复验右上角三个菜单项及资料页跳转。

## 2026-12-18 现场整改第三轮：恢复原稿、菜单树和运行信息

从 `b82cbc955` 接续，恢复[原始功能树及线框](../plans/admin-design.md)。复用 Ant Design Tree、ProTable 和运行时 `Application::routes()`、`package_manifest()`。`dashboard/system`、`dashboard/routes`、`dashboard/packages` 独立检查 Gate。受限管理账号三项均返回 403，路由响应没有处理器和中间件。菜单树保存仍使用 `PUT /menus` 的一级分组契约，派生页面和检查工具由前端根据能力生成。

macOS SQLite 隔离宿主：前端生产构建、`cargo fmt --all --check`、工作区及后台双组合严格 Clippy 通过。同步扩展源码、资产及测试后运行 `cargo test --locked -p openrust-admin --features excel,settings,activitylog` 通过 24 项、追加 `--no-default-features` 通过 23 项，各忽略三项手工预览。三语正文、`npm --prefix docs run build`、`check_browser.mjs` 和 `check_scope.mjs` 通过，浏览器模块来自 Python Playwright 的 `driver/package`。

磁盘可用从 31,857,052 KiB 下降触及停线，守卫持锁释放 81,341,444,096 字节（约 75.76 GiB），清理后 113.24 GB（105.47 GiB）。原站与业务库保留。重新构建并复跑被中断的工作区检查和浏览器夹具。`ADMIN_PREVIEW_PORT=18765` 的 `browser_preview` 配合 `python3 -B tests/admin_browser.py --port 18765 --members` 通过 WebKit 26.6 模拟 iPhone 13、Chromium 153 模拟 Pixel 5 和 Firefox 155 桌面，覆盖撤权、RTL、Markdown 预览、离开编辑页、桌面尺寸与搜索刷新。浏览器验收后主动终止手工服务，Cargo 报 SIGTERM。

在 `18889` 数据副本上验收待办、分类和标签增改删、作者越权 404、浅色侧栏、三种布局、双击详情、固定标签及关闭其他、工作台模拟空响应及 503 重试。菜单改名、箭头排序后刷新；发现拖到组标题上半区可能进入前一组，修正后以最终本地产物覆盖副本站静态资源，实测将分类拖到系统管理并保存，再拖回内容管理并保存，两次重新打开的面包屑均匹配。整组拖动验证了树中顺序。最后这项拖动修复仅复验 Chromium。

`18888` 原站以 SQLite 备份逐表对比，用户、文章、角色及关系、任职、附件、设置、消息无旧记录丢失。管理员、作者、编辑分别可见 30、12、30 篇；文章、菜单、角色、分类、标签、待办在 1400 和 390 像素无整页横向溢出。待办、分类、标签仅由验收宿主注册，未随扩展默认安装。未复验最新跨平台、三库及安装升级矩阵。原稿未完项见[逐组清单](../plans/admin.md#现场验收整改)。

## 2026-12-18 现场整改第二轮：成员目录与旧页面撤权

以 `2e1ca8542` 为起点，沿用计划中的 Ant Design 表格、抽屉和确认交互。`GET /roles/members` 复用成员候选分页和 `assignable-roles` 的权限范围，当前页一次批量读取角色关系。`/admin/roles?tab=members` 沿用角色菜单分组，不占用宿主的 `members` 资源路径。逐项分配与移除仍走原有角色锁和事务。回归覆盖本人排除、分页和无效页、无权访问、隐藏管理员和越权角色、旧抽屉的角色升级后授权与撤权均被拒绝，原有两项授权保持不变。

macOS SQLite 隔离宿主同步本轮扩展源码、资产和测试。`cargo test --locked -p openrust-admin --features excel,settings,activitylog` 通过 23 项，追加 `--no-default-features` 通过 22 项，各跳过 3 次手工预览。格式、工作区及组合严格 Clippy、前端生产构建、三语正文通过。`ADMIN_PREVIEW_PORT=18765` 的全新 `browser_preview` 上运行 `python3 -B tests/admin_browser.py --port 18765 --members`，WebKit 模拟 iPhone 13、Chromium 模拟 Pixel 5 和 Firefox 桌面通过。Chromium 另以两个独立浏览器会话在 390 像素宽度检查无结果、搜索编号、添加和移除编辑角色，旧文章页发布收到 403，恢复授权后编辑读取仍是草稿。第一次尝试用管理员核对草稿返回 404，确认夹具按作者范围隔离；改用授权编辑核对。Firefox 曾出现正文预览为空，单独复验和增加切换前输入值断言后的整组均通过，原因未定位。

原站 `18888` 只读复验：管理员从工作台进入成员管理，浏览器拦截目录请求模拟 503，解除拦截后点重试恢复 4 人，按姓名查到编号 10 的编辑，抽屉展示作者可添加、编辑可移除。作者无入口且直接访问显示无权限。未在原站写入角色变更。此次未复验 MySQL、PostgreSQL、跨平台制品及升级。

## 2026-12-18 现场整改第一轮：导航、工作台与内容编辑

以 `be6dcd258` 为起点，复用隔离宿主并同步本轮扩展源码、测试和预构建资源，保留编辑部定制和 SQLite 数据。在 `18889` 数据副本上检查管理员、作者、编辑分别可见 30、12、30 篇，状态图显示草稿 20、8、20 篇，点击进入带 `filter[status]=draft` 的列表。角色抽屉显示文章、编辑简报、网站设置等权限分组和发布动作；登录日志按事件筛选，附件缩略图加载到原宽 1200 像素的图片。修正工具栏换行后，390 像素视口的文章页文档宽从 446 降至 390，工作台、编辑、菜单、角色、审计、组织、消息、附件、设置、简报也无整页横向溢出。

验收站 `18888` 复测折叠后刷新、移动抽屉、个人资料、深色偏好和阿语方向。最后一次更新后用 Chromium 从用户名登录，经 Ctrl+K 搜索回车进入文章、切到 390 像素、新增并预览 Markdown 标题，未提交文章。`browser_preview` 配合 `python3 -B tests/admin_browser.py --port 18765` 在 WebKit 26.6 模拟 iPhone 13、Chromium 153 模拟 Pixel 5、Firefox 155 桌面通过，覆盖搜索焦点与 Escape、角色必填、RTL、Excel 提示、Markdown 往返及退出编辑。已停止临时预览。

根目录构建守卫下执行前端 `npm run build`、`cargo fmt --all --check`、工作区及扩展严格 Clippy、三语 `node docs/tests/check_content.mjs` 通过。`cargo test --locked -p openrust-admin --features excel,settings,activitylog` 通过 22 项，追加 `--no-default-features` 通过 21 项，各跳过 3 个手工预览。此次 Rust 行为验证限 macOS SQLite。尚需补成员管理入口和按用户核对授权、旧页面撤权、空数据与错误恢复、业务发布通知、安装升级和跨平台复验。浏览器自动检查不代表用户视觉验收。

## ADMIN-01 多标识登录复验

`cargo test -q --locked -p openrust-admin --test session --features excel,settings,activitylog` 与追加 `--no-default-features` 各通过 13 项，跳过 2 项手工预览。新增回归覆盖默认邮箱、配置白名单、错误密码、普通用户、三种标识映射到同一账号，以及一个账号的手机号与另一个账号的用户名冲突时返回 401。扩展组合严格 Clippy 通过。

验收站宿主为 `users` 添加独立且唯一的 `username`、`phone` 文本列，设置 `admin.login_fields`。macOS SQLite 上运行完整后台，使用 Playwright Chromium 对同一管理员逐次以用户名、手机号、邮箱登录，另验作者用户名、编辑手机号，均返回 200 并显示退出入口。独立客户端按原 `email` 字段登录后退出，`me` 返回 401；无准入角色的用户名登录返回 403，再查 `me` 仍为 401。在独立文件缓存和临时数据库中轮换三种标识共输错五次密码，再用原邮箱字段及正确密码返回 429。未把可修改的显示名作为账号。三语正文、前端生产构建和工作区格式检查通过。

## ADMIN-10 首版验收结论

2026-12-18 按专项计划的退出条件复核。ADMIN-00 的 11 项原型检查、ADMIN-01～02 的安装与准入、ADMIN-03～05 的生成资源与客户端、ADMIN-06～07 的可选模块与数据范围、ADMIN-08～09 的组织范围与应用定制均有下文实测。ADMIN-10 汇总三平台双模式、三库、升级、文档、性能与浏览器证据。Windows 和 Linux 验证 `7bd47413a`，后续列表和翻译的嵌入制品在 macOS 重编复验。没有发布远程版本。

博客文章联调发现生成器无法推断作者范围和发布权限。生成后由应用补充关联范围及动作，四账号和独立客户端验证发布、越权拒绝及撤权。长正文改用独立页面，保留列表位置。论坛夹具验证跨版批量锁帖必须整批回滚，撤销版主身份后重新查询当前版块授权。完整访客站点、撤稿缓存、论坛回复与举报按 BLOG-01 和 FORUM-01 单独排期。以上反馈来自开发夹具，未收集生产用户反馈。

### 内置页面翻译与浏览器回归

在 `1b2df3c44` 基础上补齐角色、组织、资料、菜单、设置、附件、审计、消息与客户端提示的 18 语文案。应用名称和业务字段保留，服务端消息取决于宿主。前端生产构建、三语正文通过。`cargo test -q --locked -p openrust-admin --features excel,settings,activitylog` 通过 21 项，跳过 3 项手动预览。新入口脚本 1118770 字节。旧宿主逐字节比对失败，重编后 `admin-api` 和 `admin` 独立制品均通过 `tests/admin_install.py`，分别为 253050584 和 255255656 字节。

设置 `ADMIN_PREVIEW_PORT=18778`，上述 Cargo 命令追加 `--test access browser_preview -- --ignored --nocapture`，另一工作流运行 `python3 -B tests/admin_browser.py --port 18778`。Playwright 1.63.0 的 WebKit 26.6（iPhone 13）、Chromium 153.0.8010.12（Pixel 5）和 Firefox 155.0（桌面）均通过。验证逐键输入、Tab、Enter、Escape、角色抽屉必填错误、阿语任职和附件及菜单、Excel 导入上限与字段方向、独立文章表单和返回。移动配置另查触屏点击、侧栏收起和页面宽度。测试等到接口返回并读取 JSON 后再切页，避免 WebKit 在卸载页面时取消请求。验收后主动停止预览。手机采用浏览器设备模拟，未测实体手机或物理键盘，翻译未做母语审校。

## ADMIN-00 文章原型

对照固定上游授权测试、本仓 `authorization.rs`、`package_assets.rs`、Settings 和 Pulse 的包发现及 Provider。使用 `register_services` 的 `routing().api(...)` 继承 API 路由组和宿主前缀，使用 `routing().assets(...)` 提供嵌入资产。API 通过 Web 会话和 CSRF 中间件，准入和单个能力通过 Gate，应用按操作提供限定范围的查询。框架尚需扩展的部分包括业务资源登记、字段与动作映射、后台角色分配、管理页面及生成工具。

| 实测入口 | 结果 |
| --- | --- |
| `cargo tree --locked -p openrust -e normal` 及分别启用 `admin-api`、`admin`，用 `-e features -i openrust-admin` 复核 | 默认无后台依赖。纯 API 未启用 `ui`，完整模式启用。 |
| `cargo run -q --locked -p openrust --features admin -- artisan route:list --path=admin`，替换为 `admin-api` 复跑 | 初始宿主发现 `admin.home`、`admin.resource` 和 `admin.api.me`，纯 API 只发现身份接口。文章仅在测试应用注册。 |
| `cargo test --locked -p openrust-admin --test access` 及追加 `--no-default-features` | 两种模式各通过 3 项。含自定义 API 前缀、访客 401、普通用户 403、页面和资产开关、SQLite 写入回读、跨作者 404、受限分页、非法排序、CSRF 403、发布动作和撤权。身份由隔离请求守卫提供。 |
| `npm --prefix vendor/openrust-admin/resources/js run build` | Node 24.20.0、React 19.3.0、Ant Design 6.7.4、Pro Components 3.0.0。类型检查及 Vite 构建通过。首轮入口约 891 KB，gzip 后约 283 KB。记录了分包大小及 `use client` 指令警告。 |
| `cargo run -q --locked -p openrust -- artisan install:admin --api-only --dry-run` | 返回将启用 `admin-api`。 |

设置 `ADMIN_PREVIEW_PORT=18745`，手动运行 `cargo test -p openrust-admin --locked --test access browser_preview -- --ignored --nocapture`。浏览器打开 `http://127.0.0.1:18745/admin/articles`，显示种子记录。空标题被拒绝并保留正文，补齐标题后创建成功。独立 HTTP 客户端读取 `/service/admin/v1/articles/2`，PATCH 修改标题后浏览器刷新可见，控制台无错误。预览服务由本次操作手动停止，SIGTERM 只表示结束监听。发现 Pro Components 3 的查询字段需用 `search` 控制，已修正并重建。该手动夹具使用临时 SQLite 和固定身份，仅监听回环地址。

## 宿主会话和授权

在原型提交 `56d439596` 之后接入 `session`、`login` 和 `logout`。处理器直接操作请求上的 Session，解决可变请求被门面重复借用导致的 HTTP 500。`cargo test --locked -p openrust-admin` 和追加 `--no-default-features` 各通过 4 项，手动预览各跳过 1 项。`tests/session.rs` 使用 SQLite、数据库用户提供器和 bcrypt，验证重复迁移、重复授予、登录轮换 CSRF、旧 Cookie 拒绝、撤权后 403、退出后 401、回滚和重新迁移。工作区格式与严格 Clippy 通过。

从仓库根经守卫用 `cargo build --locked -p openrust --features admin` 构建，再以独立工作流运行 `python3 -B tests/admin_install.py --binary target/tmp/admin-core/cargo-target/debug/main --preview 18746`。程序复制到临时目录，工作目录、应用根及 PATH 指向该目录。使用宿主 Eloquent 用户、文件缓存和文件会话。浏览器登录 `/admin`、刷新保留工作台、退出回到登录页，控制台无错误。构建改为 `admin-api`，脚本将预览选项替换为 `--api-only`，实际 HTTP 验收通过，页面、脚本及样式均为 404。

继续验证 Fortify 双因素登录、资产更新、重装、三库、浏览器筛选及更多类型。限制 PATH 仅验证运行时不依赖 Node，干净主机从源码安装另验。当前原型使用整数主键、标量字段和应用提供的查询，尚未冻结公开接口。

## 资源菜单与角色能力

`c63118808` 的完整后台和纯 API 独立程序均完成上述 HTTP 验收。随后 `/me` 增加 `abilities`，`/menus` 按 `view_any` 过滤应用登记的资源，侧栏读取同一接口。资源在 Provider 启动后登记，因此在登记路由时装配每个资源的默认 Gate，已有 Gate 优先。同一请求按用户缓存数据库权限，下一次请求重新读取。

两种 feature 组合各通过 4 项自动化测试，手工预览各跳过 1 项。文章夹具撤销 Gate 后菜单为空，列表返回 403。真实会话中 `admin:user` 给已有用户授予 `reports` 能力，删除 `report.view_any` 后同一 Cookie 再次请求菜单为空。前端构建、工作区格式和严格 Clippy 通过。菜单排序和层级偏好尚待接入。

## 角色管理及成员分配

在 `87c55d51d` 后增加 `roles` 列表、创建、更新、删除和 `roles/{role}/users` 成员查询。`PUT` 和 `DELETE roles/{role}/users/{user}` 分配和移除已有用户。内置管理员由命令管理。普通角色只能分配操作者持有的已注册能力，有成员时删除返回 409。

完整和纯 API 包测试各通过 5 项，手工预览各跳过 1 项。`role_changes_apply_to_live_sessions_and_protect_administrators` 使用两个 SQLite 会话，覆盖未授权能力、内置角色保护、自行分配、跨账号授权、成员投影、权限变更、撤销和删除。工作区格式、严格 Clippy 及前端生产构建通过。使用 `tests/admin_install.py --preview 18747`，浏览器从工作台进入角色管理，创建仅有后台准入权限的审稿员，添加用户 2 并确认移除，表格刷新为空，控制台未报告错误。菜单分组、三库事务和并发冲突另验。

## 菜单偏好

在 `52b87177d` 后，`GET /menus` 同时返回资源和内置管理入口，`PUT /menus` 根据 `admin.menus.manage` 及各入口的查看权限写入名称、一级分组和顺序。部分更新保留其他入口。删除失效空组、批量重建选中入口在同一个事务中执行。前端通过相同接口生成工作台和侧栏。

两种包测试各 5 项通过，手工预览各跳过 1 项。重复资源返回 422，越权改动返回 403，原布局保留。单项移出分组后对应空组清理，另一组及排序保留。前端构建、工作区格式及严格 Clippy 通过。使用 `tests/admin_install.py --preview 18748` 打开 `/admin/menus`，登录后将角色入口改为权限管理、移到首位，两个入口放入系统设置分组，刷新后核对名称、顺序和分组一致。

## 文章真实会话与资源导出

`3d2c86453` 加入三语安装和会话指南。文档站生产构建通过，每种语言 118 个导航章节，生成页都有 `installation` 锚点和管理员命令。隔离安装验收首次触发停线，守卫持锁清理后从约 32.26 GB（30.05 GiB）恢复至 137.72 GB（128.26 GiB），释放 105.46 GB（98.21 GiB），保留隔离源码及日志。

完整模式及 `--no-default-features` 下 `cargo test --locked -p openrust-admin` 各通过 6 项、跳过手动预览 1 项。`grid()`、`form()`、`detail()` 共享字段定义，文章列表不查正文，详情返回正文，表单只接收标题和正文。测试覆盖默认编号排序、拒绝未开放的显式编号排序、非法筛选及分页边界。`admin:openapi` 从实际命名路由得到 `/service/admin/v1`，输出登记业务资源的 OpenAPI 3.1 数据接口，目前不含内置会话、菜单和角色接口。

通过守卫在不同工作流运行 `cargo test --locked -p openrust-admin --test access browser_preview -- --ignored --nocapture`，完整模式设置 `ADMIN_PREVIEW_PORT=18752`，纯 API 在 `--test` 前加 `--no-default-features`，端口 18753。使用 `localhost` 匹配测试宿主。预览运行 300 秒，先执行 `python3 -B tests/admin_articles.py --port 18752`，再在另一个实例用 18753 复跑。两次均返回 `Admin article HTTP PASS`。管理员通过 API 新建角色、分配两位作者和一位编辑，独立客户端验证 422 字段错误、跨用户列表总数和读写隔离、搜索筛选排序分页、发布、撤权后旧会话 403、重新读取草稿状态不变、删除及退出后 401。在完整模式用 `editor@example.test`、`admin-session-fixture` 登录 `/admin/articles`，查看第 1 条正文并确认发布，列表自动更新，刷新后仍为 `published`。

预览设置 `ADMIN_PREVIEW_SPEC` 为 `target/tmp/admin-client/admin.json` 的绝对路径。在此隔离目录安装 `openapi-typescript@7.13.0`、`openapi-fetch@0.17.0` 和 `typescript@5.9.3`，复制 `tests/admin_client.mts`。用 `openapi-typescript admin.json -o schema.d.ts` 生成类型，`tsc --strict --noEmit --module nodenext --target es2022 admin_client.mts` 通过。运行 `node admin_client.mts` 在已分配角色的纯 API 实例验证创建、查询、修改、作者发布被拒、编辑发布和删除，返回 `Admin TypeScript PASS`。两种客户端都不调用 UI Schema。

## 原型基线与交互授权

`8e98efe5c`，macOS arm64，Rust 1.100.0。`cargo tree --locked -p openrust -e normal --prefix none --format '{p}'` 去除重复标记后按包标识去重。复用 `admin-install` 缓存，顺序运行 `cargo build --locked -p openrust --bin main`，后两次追加对应 `--features`。下表为单次增量构建实耗和带调试信息的 `debug/main`，不能推算冷编或发布制品大小。

| 模式 | 普通依赖树包数（含根） | 秒 | 字节 |
| --- | ---: | ---: | ---: |
| 默认 | 441 | 7.45 | 237903688 |
| admin-api | 442 | 7.73 | 251324872 |
| admin | 442 | 8.71 | 253393416 |

两种模式只增加 `openrust-admin`。预构建目录含许可共 1976037 字节。手写 `Articles` 及其资源实现占 `tests/access.rs` 第 16～74 行，共 59 行 Rust，另有一处路由登记，无文章专用前端。暂定保留 `grid()`、`form()`、`detail()` 和独立 `Action`，字段类型、关联及范围接口仍需用生成器验证。纯 API 预览、SQLite 一条文章、作者会话，`tests/admin_articles.py` 的 `Client.call` 经本机 HTTP 预热一次再连续测 30 次。列表 `articles?per_page=20` 的中位数和第 95 百分位为 3.12、3.53 毫秒，详情 `articles/1` 为 2.77、3.40 毫秒。包含客户端与会话开销，未测并发吞吐。

`admin:user` 不带编号时通过 `CommandIo` 询问编号并确认，显式编号可用于非交互部署。实测宿主 `artisan admin:user --help` 和空注册表 `artisan admin:openapi`。完整、纯 API 分别 7 项通过、手动预览各跳过 1 项，覆盖非交互缺参、无效编号、拒绝确认后未授权、两次确认后只有一条关联。工作区格式及严格 Clippy 通过。三语文档中同一段客户端示例通过生成类型的严格检查。

## ADMIN-00 宿主共存和重装

`7264e529c` 隔离快照和包含 `8e98efe5c` 资源改动的快照分别执行 `tests/extension_management_acceptance.py --feature admin --feature admin-api`，两轮两种模式通过。第二轮通过 `install:admin --api-only` 安装，检查完整模式拒绝直接切换时清单不变。启用、停用重编、原位重装各阶段核对 `/admin/roles`、脚本、样式、会话接口。页面引用当前文件 SHA-256 前 16 位，ETag 一致，匹配版本为 immutable，过期版本返回当前文件和 no-cache。原配置、路由、锁文件、业务数据和迁移账本保留。未验证已打开旧标签页跨部署加载被删除的动态分块。

独立程序运行时 PATH 限于隔离目录。只带程序的完整模式可访问后台，宿主 Blade 首页还需 `resources/views/welcome.blade.html`，实测缺少时首页 500，补入后 200。`tests/admin_install.py` 在完整及纯 API 二进制上复跑，先验后台再补模板，浏览器核对欢迎页与后台登录页。另在 `ca042ee21` 隔离源码执行 `npm ci`、`npm --prefix resources/js ci`、`npm run types:inertia` 和 `npm run build:inertia`，配合 `--features admin,inertia` 二进制和脚本参数 `--inertia-build target/tmp/admin-inertia/source/public/build --preview 18755`，验证首屏 HTML、真实 Vite 资源、X-Inertia 请求返回 Welcome、浏览器首页与角色管理并存，退出和撤权检查通过。已验证无 Node 运行，安装构建机本身有 Node。

## ADMIN-02 成员选择

`GET /roles/{role}/candidates` 和成员列表共用 `admin.users.manage` 与分页投影。SQLite 双会话回归核对按姓名和编号搜索、第二页总数、排除自身、已加入用户、邮箱不参与搜索以及无权用户 403。完整与纯 API 各 7 项通过、跳过预览各 1 项，工作区格式、严格 Clippy、前端构建通过。18755 浏览器验证 `search=Reader`，发现抽屉浮层确认未发出写请求，改用独立对话框。18756 浏览器创建审稿员，确认添加用户 2 后 PUT 返回 204，候选列表为空，已有成员显示 Reader。确认移除后 DELETE 返回 204，列表回读为空，候选重新显示 Reader。

## ADMIN-02 个人中心

在 `1920b6908` 后增加 `GET /me/profile` 和 `PATCH /me/profile`。默认 `users` 会话只更新本人姓名。两个账号验证角色投影、非法字段 422、无效姓名的字段错误、改名后另一账号不变、撤权后写入 403。配置 Fortify 后读取 `editable=false`，直接写入返回 404。两种模式各通过 8 项，手动预览各跳过 1 项。格式、工作区严格 Clippy 和前端生产构建通过。`tests/admin_install.py --preview 18757` 在真实应用的用户模型下登录，将 Fixture 改为林编辑，刷新后重新打开个人中心，姓名仍为林编辑。

## ADMIN-02 Fortify 双因素登录

从 `e58f9b778` 导出隔离宿主，启用 `admin,fortify` 后运行 `fortify:install --no-interaction`，设置 `views=false`、增加 `email-verification`，保留 Passkeys 并使用 HTTP localhost。同步新版后台资产并重编后运行 `tests/admin_install.py --binary target/tmp/admin-install/cargo-target/debug/main --fortify` 通过。密码直登入口返回 404，宿主登录后资料只读。用动态验证码确认启用双因素，退出再登录时挑战完成前访问管理数据返回 401。错误验证码与恢复码重用分别触发对应字段 422，使用未用恢复码返回 204 并轮换 CSRF，撤权后 403，退出后 401。

浏览器在 18759 显示验证码错误，切换恢复码时清空旧输入。脚本与浏览器共用账号触发 429，限流期过后原页面重试进入工作台。首次复制保留旧时间戳导致增量程序返回旧脚本，刷新快照文件时间后重编，脚本新增 JS 和 CSS 字节比对。前端生产构建、完整模式 8 项测试和三语内容检查通过。未覆盖动态验证码直接完成登录和 Passkeys 登录。

## ADMIN-01～02 创建首位管理员与委派成员管理

`dcd98ce57` 后新增 `admin:user --create`。在 macOS 使用 `tests/admin_install.py --binary target/tmp/admin-core/cargo-target/debug/main --create-admin` 通过真实 POSIX 终端创建首位管理员，核对隐藏输入、授权后终端属性恢复、账号登录、撤权与退出。SQLite 回归覆盖非交互拒绝、邮箱校验、密码长度与确认、取消、重复邮箱、角色写入失败时用户创建回滚。尚未验证 Windows 终端。

`GET /assignable-roles` 只列出操作者可分配的角色，成员与候选查询按相同角色权限检查。三账号覆盖独立成员入口、角色详情权限隔离、超范围与内置角色拒绝、允许分配和撤权后旧会话 403。两种模式各 10 项通过，手动预览各跳过 1 项。前端生产构建、格式和三语正文检查通过。

## ADMIN-03～05 模型生成器与资源登记

从 `ae82f21a2` 导出隔离源码，补入本轮扩展和验收脚本。复跑时将待验提交导出至全新的 `target/tmp/admin-generate/admin-generator-host`，从项目根运行 `python3 -B tests/build_guard.py --workflow admin-generate -- python3 -B target/tmp/admin-generate/admin-generator-host/tests/admin_generate.py`。脚本在该快照中创建文章模型和 SQLite 数据库，运行 `make:admin-resource Article --generate`，重编 `admin-api`、`admin` 和默认应用。

首轮两种模式均通过 OpenAPI、登录、创建、列表、详情、修改、删除和删除后 404。拒绝缺表、路径穿越、重复生成和直接提交状态，检查原文件不变，排除隐藏字段、密钥和未声明列。默认模式重编后无生成命令和文章路由。真实 `User` 模型生成编号、姓名和邮箱，未包含密码和记住登录令牌。两种模式各 11 项测试通过、手动预览各跳过 1 项，空表单未登记新增和更新能力。工作区格式、严格 Clippy 和三语内容检查通过。普通依赖树默认 441，两种模式各 442，新增仅后台包。

第二轮新快照复跑通过，`VARCHAR(100)` 自动生成 `max:100`，OpenAPI 写入字段带 `maxLength: 100`，两种模式提交 101 个汉字均返回 422 和标题错误，后续正常创建时列表总数为 1。

## ADMIN-03～05 批量动作

在 `366f6118d` 之后为 `Resource::BULK_ACTIONS` 登记批量发布。`ADMIN_PREVIEW_PORT=18752` 的完整后台预览导出 OpenAPI，`tests/admin_articles.py --port 18752` 返回 `Admin article HTTP PASS`。验证作者拒绝、编辑发布、缺失记录回滚，以及撤权后的旧会话 403。浏览器勾选 2、3，确认发布后自动清空选择，独立客户端读回 1 为 draft、2 和 3 为 published。重新生成类型，将 `tests/admin_client.mts` 的隔离副本端口替换为 18752，严格类型检查和运行均通过，覆盖两条记录的批量发布与回读。前端生产构建和三语正文检查通过。

## ADMIN-03～05 关联字段和生成资源联调

`1437009ea` 后在 macOS、SQLite 的生成器快照中设置 `ADMIN_CLIENT_DIR` 指向上文装好三项依赖的 `target/tmp/admin-client`，复跑 `tests/admin_generate.py`。先验收原始生成文件，再复用文章夹具中的授权范围、关联和动作。完整后台和纯 API 各通过四账号 HTTP 和导出类型的 TypeScript 严格检查、实际调用，最后默认模式重编通过。共用文件缓存时四轮登录在一分钟内触发 429，改用每个服务进程独立的数组缓存，保留登录限流。未覆盖跨副本缓存。

包测试验证两名作者仅查询一次用户表，关联不可见或删除时文章保留且姓名为 `null`，独立客户端验证列表和详情作者姓名。两种模式各通过 11 项，手动预览各跳过 1 项。工作区格式、严格 Clippy 和三语正文通过。生成器的文章审核需要开发者补入业务规则，默认生成文件不含该策略。

`cc36954dd` 的生成器快照重新启用 `admin`，复用快照数据库。编辑在浏览器直接进入 `/admin/articles`，看到作者 `author` 和编号 1 的草稿。管理员通过角色接口移除 `article.publish`，旧页面确认发布返回 403，作者通过 HTTP 回读仍为草稿。恢复权限后同一页面再次发布返回 200，列表刷新为 `published`。

## ADMIN-03～05 版块范围与批量锁帖

`vendor/openrust-admin/tests/access/forum.rs` 使用独立 SQLite 夹具，按版主授权子查询限制列表、筛选、详情和批量锁帖。两个版主分别可见 2 和 1 条，跨版混合提交 404 后三条都开放，同版两条锁定，撤销版主授权后再提交 404。两种模式各通过 12 项，手动预览各跳过 1 项。工作区格式和严格 Clippy 通过。完整论坛应用、跨版移动、审计与通知留待相应阶段验收。

## ADMIN 工作台导航和主题

`19b322fe5` 后在内置后台预览验证文章和角色页签、关闭当前页回退、刷新和深色主题持久化。390 × 844 浏览器内嵌视口中侧栏收起，文档宽度 390，开关与页头按钮不重叠。编辑角色移除 `article.view_any` 后刷新工作台，文章菜单、页签和该账号存储的文章键均消失。浏览器工具的方向键事件缺少 `code`，补发带 `code` 的合成事件确认左方向键和回车可切换到工作台。尚未实测物理键盘和移动设备。前端生产构建和四账号 HTTP 通过。

## ADMIN-10 部署与构建复测

Windows 11 ARM64 虚拟机使用 Rust 1.99.0 MSVC、VS Build Tools ARM64 Clang 和 CMake，按下述 Linux 快照及模式顺序重编。测试进程使用独立进程组和 `CTRL_BREAK_EVENT`，首次 HTTP 成功后清理 SQLite 报 WinError 32。改用 `closing` 在每次事务结束后关闭 Python 连接，更新两份测试脚本后，完整后台和纯 API 各通过 `tests/admin_install.py` 与 `tests/admin_databases.py --driver sqlite`，包括临时目录回收、双进程共享会话和撤权。退出后恢复虚拟机挂起。macOS 复跑修正后的 SQLite 双进程脚本通过。

`7bd47413a` 快照含本轮平台测试脚本。在 Linux ARM64 `rust:1.99.0-bookworm` 容器独立目录解包，`CARGO_PROFILE_DEV_DEBUG=0`，依次执行 `cargo build --locked -p openrust --features admin` 和 `admin-api`，每次构建后执行 `python3 -B tests/admin_install.py --binary <程序>`，纯 API 增加 `--api-only`。两次均输出 `Admin HTTP PASS`。此前并行构建触及 32 GB 停线，macOS 守卫持锁清理 98838298624 字节，复查剩余 122 GiB 后重跑。

`1b2df3c44` 对应的 macOS ARM64 工作区使用同一 `admin-core` 缓存，依次对默认应用、`admin-api`、`admin` 执行 `cargo build -q --locked -p openrust --bin main` 并传入对应功能。首轮用时 11.31、8.52、11.10 秒，同顺序无改动复跑为 0.26、0.58、0.33 秒。首轮已缓存部分依赖，不能当作冷构建。普通依赖去重后分别为 441、442、442 个包。调试制品分别为 237853784、253050584、255239144 字节。完整后台比纯 API 增加 2188560 字节。完整制品另通过 `tests/admin_databases.py --driver sqlite` 双进程验收。

## ADMIN-03～05 列表网址和独立编辑页

`7bd47413a` 后用 `ADMIN_PREVIEW_PORT=18777` 启动完整后台的 `browser_preview`，运行 `python3 -B tests/admin_articles.py --port 18777 --benchmark --pagination`。浏览器以作者身份打开 `?locale=en&search=Page&filter[status]=draft&sort=-title&page=2&per_page=10`，共 12 条，第 2 页显示 `Page 01` 和 `Page 00`。编号 3 的长文本在独立页面编辑，保存后查询、排序、语言及页码保留，API 读回修改。打开其他作者的编号 14 显示 Not Found，页面无正文框。在已打开的编号 3 页面撤销 `article.update` 后保存被拒，原正文保持。主动结束预览。生产构建与三语正文通过。

另用静态测试数据对照桌面和 390 × 844 内嵌浏览器视口。短表单在桌面显示抽屉，在窄屏跳转到独立页面。窄屏侧栏宽度为 0，列表和长文本表单的页面宽度均为 390 像素。取消编辑回到原第 2 页，重置清除网址筛选并回到第 1 页。未使用实体手机。

同机 macOS SQLite 纯 API 预览在 `18773` 运行相同脚本，先通过四账号联调，再用作者会话预热并各请求 30 次，最后才插入分页数据。列表中位数 3.65 毫秒、第 95 百分位 4.01 毫秒，详情分别为 3.47、3.84 毫秒。原型中位数为 3.12、2.77 毫秒。完整后台同轮为 8.16、11.22 和 7.66、11.50 毫秒。测试期间还有虚拟机与其他编译任务，未隔离负载，无法据此归因于界面功能。

## ADMIN-10 请求语言与后台布局

`1225f3f5f` 后，macOS 上以 `excel,settings,activitylog` 运行完整后台 21 项、纯 API 20 项，各跳过 3 个手工预览。`page_uses_request_language_and_direction` 轮流传入 18 种语言再切回英文，并检查显式语言参数。预构建脚本从 972894 字节变为 1097830 字节，超过测试客户端默认 1 MiB。资源测试按实际文件长度设置捕获上限并逐字节比较。生产构建、格式、组合严格 Clippy 及三语正文通过。

浏览器逐项打开 `/admin?locale=…`，18 种语言的登录按钮与表单方向符合预期。阿拉伯语下右侧导航与 1308 像素视口右边缘对齐。将附件菜单改为 `Editorial files` 后，默认角色等菜单使用阿拉伯语，自定义名称、文章与简报名称保留。点击文章只保留 `?locale=ar`，无关参数不传播。资源列表和新增抽屉按 RTL 显示，保存按钮为 `حفظ`。随后补齐 Excel 提示，部分内置管理模块仍待翻译，未做母语审校。

## ADMIN-09 升级后保留应用定制

从 `a431df246` 升至 `1225f3f5f`，在 macOS ARM64、Rust 1.100.0 和 SQLite 上以独占工作流 `admin-page` 运行 `python3 -B tests/admin_upgrade.py`。首次构建从简中指南提取应用页面、同源组件和主题，独立目录执行 `route:list`、迁移与管理员授权。通过 HTTP 创建角色、任职和分组菜单。替换两份 Cargo 清单及相关扩展源码后重编，用新文件原子替换独立程序，复跑路由和迁移。新旧脚本内容不同，均与各自源码中的制品一致。应用四份定制文件逐字节保留，旧会话可读简报和自定义菜单，角色撤销后简报返回 403。测试覆盖预发布修订间升级，此区间没有新增迁移。

Horizon 默认拒绝与 Pulse 退出后复验各通过一项。Pulse 编译期间触及 32 GB 停线，守卫持锁清理 98979606528 字节后可用 130960916480 字节，复查 117 GiB 后继续。

## ADMIN-09 监控入口

`a431df246` 后在 macOS SQLite 运行 `cargo test -q --locked -p openrust-admin --features horizon,pulse,telescope --test session monitoring_links`，使用真实 Provider 和同一会话。初始拒绝时没有入口，授权后 Horizon、Pulse、Telescope 三条链接均返回 200，撤权后清空。工作区与监控组合严格 Clippy、格式、前端构建、三语检查通过。普通依赖默认 441，两种后台各 442，同时启用三个监控包和后台为 458。分别单独启用监控扩展均未带入后台。未验跨域仪表盘和监控服务的实际工作负载。

## ADMIN-09 自定义页面、组件和主题

`ac479a313` 后在 macOS SQLite 启用 `excel,settings,activitylog`，完整和纯 API 模式各通过 20 项，跳过 3 个手工预览。`page_scope_and_menu_follow_permission_changes` 覆盖访客、授权、撤权、菜单过滤和按账号统计。前端生产构建、工作区格式及三语正文通过。重编期间触及磁盘停线，守卫持锁清理后可用 131636482048 字节，复查 `df` 为 123 GiB。

使用 `ADMIN_PREVIEW_PORT=18768` 的 `browser_preview` 打开 `/admin/briefing`。登录按钮计算色为 `rgb(0, 121, 107)`，标题中的 `<内测>` 和正文中的 `<em>` 按文本显示。同源组件 `admin-editor` 收到编号 1 并渲染。运行 `tests/admin_articles.py --port 18768` 后作者访问简报返回 403，授予 `admin.pages.briefing.view` 后原会话收到编号 7、文章数 1，与列表一致。撤销后同一会话返回 403，菜单移除。主动结束预览。

隔离快照位于 `target/tmp/` 的独占子目录，目录名 `admin-page-host`。从仓库根通过守卫运行 `python3 -B <快照>/tests/admin_page.py`，抽取简中指南的页面模块与主题配置。两种制品均通过 `config:cache`、迁移、管理员授权、HTTP 读取和实时撤权。纯 API 页面路径返回 404，完整后台保留标题与主色。组合严格 Clippy 通过，跨版本升级待验。

## ADMIN-08 字段字典

`41cf66bc5` 后在 macOS SQLite 启用 `excel,settings,activitylog`，完整与纯 API 各通过 19 项，跳过 3 项预览。`dictionary_validates_writes_and_preserves_stored_keys` 验证 OpenAPI 枚举与标签、带逗号的键、空值、数字、显示名、未知键、局部更新及原值回读。文章资源验证 Schema、非法筛选和只读状态。运行 `browser_preview` 和 `tests/admin_articles.py --port 18766`，作者列表显示草稿，键盘选中已发布并查询，实际请求 `filter[status]=published` 返回 200。设置页复用同一选项校验，非法布局返回 422，`settings_preview` 浏览器将列表改成网格，保存后刷新保持网格。验收后主动结束预览。

## ADMIN-08 部门岗位

`b3c2f327c` 后在 macOS 启用 `excel,settings,activitylog`，完整与纯 API 包测试各通过 18 项，跳过 3 个预览。`department_scope_follows_live_memberships` 验证未任职时无记录、自行分配被拒、多岗位无重复、调岗后原会话访问旧部门详情和删除均返回 404。工作区与包组合严格 Clippy、格式和前端构建通过。

按下节三库脚本复验八张表迁移、回滚重装，新增部门和岗位、重名冲突、改名、姓名搜索、重复分配、在用删除 409 和解除后删除均通过。用 `tests/admin_install.py --activitylog --preview 18765` 指向同一制品，在 `/admin/organization` 创建编辑部、校对岗位，为 Reader 添加和解除任职，PUT 和 DELETE 均为 204。业务报表范围在 SQLite 验证，尚未覆盖并发重名写入和跨库业务报表。

## ADMIN-07 独立 Worker 与 ADMIN-10 三库双进程

macOS 上通过守卫运行 `tests/admin_worker.py`，调用守卫前指定当前 `RUSTUP_TOOLCHAIN`。脚本导出 HEAD 隔离源码，登记 `register_notifications!()` 和消息命令，构建 `admin-api`，生成通知迁移并重编。SQLite 的首个独立数据库 Worker 遇到写入故障，记录 RETRYING 且作业尝试数为 1，解除故障后第二个 Worker 记录 DONE。队列和失败作业均为空，消息表仅一条，HTTP 列表和已读回写通过。未验进程崩溃后的重复投递。

宿主启用 `admin,admin-excel,settings,activitylog`，按 `tests/admin_databases.py --binary target/tmp/admin-core/cargo-target/debug/main --driver sqlite` 运行。另两轮分别用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 在 `--` 后调用相同脚本，驱动为 `mysql` 和 `pgsql`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 全部通过。核实空库、重复迁移、回滚后五张后台表消失及重装。两个独立进程使用同一文件会话，第二进程识别用户，首进程撤销附件权限再移除角色，第二进程的原会话分别在附件和身份接口收到 403。管理员上传、列表、删除附件与回查空表通过。未验跨主机文件同步、三库 Excel 与三库队列。

## ADMIN-07 Excel

`4b559bbe3` 后在 macOS、SQLite 启用 `excel,settings,activitylog`，`cargo test -q --locked -p openrust-admin` 的完整与纯 API 组合各通过 17 项，手工预览各跳过 3 项。`excel_honors_grid_scope_create_rules_and_atomicity` 验证范围、列表投影与关联、筛选和排序，公式单元格与只读字段拒绝，文本 `=1+1` 导出不执行，超过 100 行导入或 1000 行导出返回 422。第二行违反唯一约束时第一行回滚，撤销新增或列表权限后返回 403。组合严格 Clippy、工作区格式、前端构建和三语正文通过。

使用 `ADMIN_PREVIEW_PORT=18764` 和 `ADMIN_PREVIEW_SPEC` 运行 `browser_preview`，依次运行 `tests/admin_articles.py --port 18764` 和 `tests/admin_excel.py --port 18764`。`openpyxl` 3.1.5 生成两行并回读导出，其他作者的同条件结果只有表头，撤权后 403。浏览器下载 `articles.xlsx` 后，通过文件控件导入独立生成的工作表，确认后 201 并刷新两行。`openapi-typescript` 7.13.0 生成类型，严格 TypeScript 编译后使用 `openapi-fetch` 的 `parseAs: 'arrayBuffer'` 按标题下载 5541 字节，文件头 PK。验收后主动结束预览。普通依赖默认与仅 `admin-excel` 均为 441 个包，后台两种模式各 442，加 Excel 各 456。未实测桌面 Excel。

构建守卫触及 32 GB 停线后持锁清理，可用空间由 31.95 GB（29.75 GiB）增至 132.07 GB（123.00 GiB），净释放 100125257728 字节。复查 `df` 为 123 GiB 后恢复构建。

## ADMIN-06 工作台统计

`ecebd7877` 后在 macOS SQLite 运行 `cargo test -q --locked -p openrust-admin --features settings,activitylog` 及追加 `--no-default-features`，各通过 16 项，跳过 3 项手工预览。两位作者各见 1 条，编辑见 2 条。撤销 `view_any` 后在未建文章表的应用中返回空统计。`browser_preview` 配合 `tests/admin_articles.py --port 18763` 通过四账号 HTTP。第二位作者新增后自己的统计为 1，浏览器中编辑刷新卡片从 1 变为 2，点击进入列表有 2 行。验收后主动结束预览。格式、工作区和组合严格 Clippy、前端构建、三语正文通过。未测大表计数性能。

## ADMIN-06 消息中心

`6fb785be2` 后在 macOS SQLite 运行 `cargo test -q --locked -p openrust-admin --features settings,activitylog` 及追加 `--no-default-features`，各通过 16 项，各跳过 3 项手工预览。`notifications_are_opt_in_and_scoped_to_the_recipient` 验证未登记 404、其他接收者与同编号不同类型 404、隐藏属性排除、重复标记和未读总数。框架数据库渠道首次写入由 SQLite 触发器拒绝，解除故障后同一队列载荷重投成功，收件箱只显示一条。另验 `AdminRecipient(2).notify`。未验独立 Worker 重启重试和跨库投递。

`inbox_preview` 浏览器访问 `/admin/notifications`，仅看未读时标为已读移出列表，刷新后恢复未读成功。验收后主动结束预览。格式、工作区严格 Clippy、前端生产构建和三语正文通过。

## ADMIN-06 私有附件

`b11afb7ef` 后在 macOS SQLite 运行 `cargo test -q --locked -p openrust-admin --features settings,activitylog` 和追加 `--no-default-features`，各通过 15 项，跳过 2 项预览。纯 API 首轮复用了隔离快照的旧包，守卫内 `cargo clean -p openrust-admin --locked` 后重编通过。`private_media_checks_content_ownership_and_revocation` 覆盖重复迁移、伪造类型、后缀不匹配、跨账号 404、下载内容和缓存头、撤权、删除和插入失败后的磁盘清理。

浏览器使用 `settings_preview` 的 `/admin/media`，通过文件控件提交画布生成的 `网站.png`，下载同名 1572 字节文件，确认删除后列表移除且原地址 404。验收后主动结束预览。前端生产构建、三语正文、格式和组合严格 Clippy 通过。尚未覆盖三库迁移回滚、多副本共享磁盘、删除文件后数据库故障的恢复。

## ADMIN-06 应用设置

在 `3b419a9e4` 后，macOS SQLite 的 `openrust-admin` 启用 `settings,activitylog` 及追加 `--no-default-features` 各通过 14 项，各跳过 2 项预览。验证隐藏字段、错误字段、只读、仅更新权限及过期提交。浏览器双页编辑先后返回 204 和 409，旧页保留输入，重新加载后两页一致，日志未返回设置值。默认普通依赖 441，单开设置 442，同时开启后台和设置 443。前端构建、组合严格 Clippy、格式和三语正文通过。

把源码导出到 `target/tmp/admin-core/<独占目录>/admin-settings-host`，在根目录由守卫运行 `python3 -B <快照>/tests/admin_settings.py`，从简中指南提取设置组和登记宏，完整后台与纯 API 制品均通过迁移、授权、保存、重复提交 409 和回读。多副本与其他数据库待验。

## ADMIN-06 操作日志

在 `1f40929d8` 后使用 macOS 和独立 SQLite，按 `admin,activitylog` 构建宿主。`tests/admin_install.py --binary target/tmp/admin-core/cargo-target/debug/main --activitylog --preview 18759` 验证迁移和直接登录。浏览器进入 `/admin/audit`，配合独立 HTTP 客户端产生 24 条记录，分页 20 和 4 条，末页下一页禁用。纯 `admin-api` 制品通过 `--api-only` 验收，审计接口 404，无审计迁移。

`cargo test -q --locked -p openrust-admin --features activitylog` 及追加 `--no-default-features` 各通过 13 项，手动预览各跳过 1 项。验证匿名失败、登录和退出身份、拒绝写入的状态码、分页、其他日志组隔离、敏感字段排除和撤权 403。删除测试日志表后仍可更新并回读资料。操作日志在业务响应生成后写入，存储故障交由异常报告器处理。未验 MySQL、PostgreSQL 和缓冲落盘。普通依赖默认 441，单开后台或审计各 442，同时启用 443。工作区格式、严格 Clippy、审计组合严格 Clippy、前端生产构建和三语正文通过。

## 2026-12-20 发布修订的媒体引用

在 `57f535270` 上扩展 `openrust_admin::RelationSelect` 的文件快照、线上引用和下载。调用方锁定记录、决定可见范围，框架核验原主、文件和引用并复用私有磁盘。Admin access 与 session 62 项通过，手工预览 3 项保留。见 [CMS 实际消费者及三库验证](cms.md#downloads)。

## 2026-12-20 独立图库与下载权限

`7e8738eea` 基线。图像字段经 `RelationSelect::published_image::<R>` 复用私有媒体校验与图片处理。原件下载仅匹配文件字段。Admin 自动化 62 项通过，3 项手工预览未执行。[CMS 产品与案例](cms.md#catalog)覆盖双实例、三库、缩图、跨字段拒绝和撤稿。

## 2026-12-20 首轮四模块拆分 {#module-tracking}

以 `af5b6aa8c` 为基线。[进度总览](../todo.md#module-progress)按 520 个独立操作核算，首轮 180 项具备所列范围的实测依据。Admin 121/364、Blog 22/57、Forum 12/49、CMS 25/50。44 个扩展接入点分别核对后台消费，不因包已存在而勾选。66 页规格按 56 个通用页、5 个博客页、5 个论坛页划分，页面和 R7 复验不加入分母。现场验收未通过，尚无同一发布候选版本下的完整联验。

在 `admin-modules-docs` 的隔离清单运行 `python3 -B scripts/audit/module_progress.py` 退出 0。另查新增索引的相对链接、基线提交和开发前置图。逐一模拟错勾、缺少 CMS 任务、前置成环、博客重号、论坛缺项、证据断链和原型联验重复，七次均拒绝，恢复后复算通过。仅查历史证据归属，不将其视为本次重跑。日志见 `target/tmp/admin-relations/neg190.log`。

## 独立操作验收索引 {#items}

[子项及联验条件](../plans/admin.md#items) · [四模块进度](../todo.md#module-progress)。版本列指向对应批次的验收记录，可能是验证基线。原记录保留命令、夹具、结果与未验范围。仅认领记录明确覆盖的操作，不把单项通过外推到整页。新增结果记录源码版本、角色和输入、命令与退出码、拒绝结果、持久化及跨进程证据，未验项不能勾选。

复跑从仓库根用 `./scripts/check --workflow admin-acceptance --source target/tmp/admin-acceptance/src --` 加具体命令。先在隔离源码 `cargo build --locked --features admin,blog,forum`，纯 API 用 `blog,forum`。主要入口为 `cargo test --locked -p openrust-admin --test access --test session`、`cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_reviews` 和 `python3 -B tests/admin/relations.py <应用>`。三库分别用隔离 SQLite 与 `scripts/fixtures/` 的 MySQL、PostgreSQL 临时容器。附加选项、环境和历史测试路径按证据链接核对。功能通过只摘录已有成功记录，本次索引校验没有重跑全部历史功能。

### [BOOT 01.01 · 空站安装与恢复](../plans/admin.md#adm-boot-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-BOOT.01 | 默认应用无后台依赖 | 功能通过 | [`780b4cf47` 实测](#build-matrix) |
| ADM-BOOT.02 | 完整与纯API构建 | 功能通过 | [`780b4cf47` 实测](#build-matrix) |
| ADM-BOOT.03 | 首位管理员与重启 | 功能通过 | [`8527da3f7` 实测](#r1-start) |
| ADM-BOOT.04 | 发布保留定制 | 功能通过 | [`721eec011` 实测](#admin-publish) |
| ADM-BOOT.05 | 卸载原位恢复 | 功能通过 | [`b456045e0` 实测](#admin-reinstall) |
| ADM-BOOT.06 | 命令行管理员密码恢复 | 功能通过 | [`3f27e24ba` 实测](#admin-recovery) |
| ADM-BOOT.07 | 资产版本锁定 | 功能通过 | [`8fa0d9688` 实测](#entry-boot) |
| ADM-BOOT.08 | 多语言与翻译覆盖 | 功能通过 | [`8fa0d9688` 实测](#entry-boot) |

### [UI 01.03 管理外壳](../plans/admin.md#adm-ui-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-UI.01 | 三布局与主题 | 功能通过 | [`47d5667b2` 实测](#workspace-progress) |
| ADM-UI.02 | 菜单搜索及面包屑 | 功能通过 | [`47d5667b2` 实测](#workspace-progress) |
| ADM-UI.03 | 关闭右侧标签与最近收藏 | 功能通过 | [`47d5667b2` 实测](#workspace-progress) |
| ADM-UI.04 | 刷新恢复标签 | 功能通过 | [`17b3af502` 实测](#tab-restoration) |
| ADM-UI.05 | 页面进度及滚动还原 | 功能通过 | [`47d5667b2` 实测](#workspace-progress) |
| ADM-UI.06 | 键盘与触屏详情 | 功能通过 | [`3dbe94cb1` 实测](#record-grid) |
| ADM-UI.07 | 移动端与暗色全页 | 功能通过 | [`968662ecc` 实测](#dark-pages) |

### [FD 03.01 基础字段](../plans/admin.md#adm-fd-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-FD.01 | 文本枚举与开关 | 功能通过 | [`241ef80db` 实测](#host-controls) |
| ADM-FD.02 | 数值边界 | 功能通过 | [`9afaa6798` 实测](#integer-ranges) |
| ADM-FD.03 | 精确小数 | 功能通过 | [`e348c32f5` 实测](#decimal-controls) |
| ADM-FD.04 | 邮箱链接与复制 | 功能通过 | [`0419799b8` 实测](#field-formats) |
| ADM-FD.05 | 密码不回显 | 功能通过 | [`ad0a3200a` 实测](#resource-password) |
| ADM-FD.06 | 富文本过滤 | 功能通过 | [`2f7e8f8b4` 实测](#rich-text) |
| ADM-FD.07 | Markdown预览 | 功能通过 | [`068b1655f` 实测](#editor-refresh) |
| ADM-FD.08 | 颜色输入 | 功能通过 | [`4e52e38c3` 实测](#color-input) |
| ADM-FD.09 | 日期时区 | 功能通过 | [`ff88efe06` 实测](#temporal-controls) |

### [IN 03.02 高级输入](../plans/admin.md#adm-in-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-IN.01 | 地区手机号证件 | 功能通过 | [`903b4db29` 实测](#action-lifecycle) |
| ADM-IN.02 | 同日时段联动 | 功能通过 | [`903b4db29` 实测](#action-lifecycle) |
| ADM-IN.03 | 日期与UTC联动校验 | 功能通过 | [`996beca11` 实测](#linked-periods) |
| ADM-IN.04 | 单多选 | 功能通过 | [`794bfe6e9` 实测](#choice-controls) |
| ADM-IN.05 | 远程选项与撤权 | 功能通过 | [`a9ff8721e` 实测](#relation-picker) |
| ADM-IN.06 | 图片附件选择 | 功能通过 | [`9375e6dcc` 实测](#resource-media) |
| ADM-IN.07 | 集合字段 | 功能通过 | [`670c8f101` 实测](#collection-fields) |
| ADM-IN.08 | 字典选项刷新 | 功能通过 | [`068b1655f` 实测](#editor-refresh) |
| ADM-IN.09 | 自定义字段注册 | 功能通过 | [`241ef80db` 实测](#host-controls) |

### [FM 03.03 表单与详情](../plans/admin.md#adm-fm-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-FM.01 | 分区布局与全屏 | 功能通过 | [`86aa7aa0c` 实测](#resource-layout) |
| ADM-FM.02 | 条件显隐 | 功能通过 | [`f1a710a4a` 实测](#conditional-display) |
| ADM-FM.03 | 固定隐藏值保护 | 功能通过 | [`e0484931d` 实测](#hidden-field) |
| ADM-FM.04 | 联动选项 | 功能通过 | [`5d438ea04` 实测](#dependent-options) |
| ADM-FM.05 | 分步错误定位 | 功能通过 | [`b98617b5d` 实测](#form-flow) |
| ADM-FM.06 | 中文输入法 | 功能通过 | [`314824822` 实测](#ime-edit) |
| ADM-FM.07 | 详情分区 | 功能通过 | [`989b67813` 实测](#detail-sections) |
| ADM-FM.08 | 详情关联区块 | 功能通过 | [`fa4cab885` 实测](#record-blocks) |
| ADM-FM.09 | 编辑摘要 | 功能通过 | [`5fdc583a6` 实测](#edit-summary) |

### [GR 04.01 列表查询](../plans/admin.md#adm-gr-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-GR.01 | 逐列条件组合 | 功能通过 | [`2f8770e10` 实测](#column-groups) |
| ADM-GR.02 | 宽度保存 | 功能通过 | [`4c420d673` 实测](#column-widths) |
| ADM-GR.03 | 可排序列与分页 | 功能通过 | [`3dbe94cb1` 实测](#record-grid) |
| ADM-GR.04 | 独立列检索 | 功能通过 | [`7e31563b8` 实测](#individual-search) |
| ADM-GR.05 | 跨页选择 | 功能通过 | [`3dbe94cb1` 实测](#record-grid) |
| ADM-GR.06 | 行内修改 | 功能通过 | [`f43331e93` 实测](#inline-edit) |
| ADM-GR.07 | 缩略图 | 功能通过 | [`e58a357bf` 实测](#grid-thumbnail) |
| ADM-GR.08 | 软删恢复及彻底删除 | 功能通过 | [`766dcf0e2` 实测](#resource-trash) |
| ADM-GR.09 | 快速创建与局部刷新 | 功能通过 | [`93c467b33` 实测](#quick-create) |

### [RL 04.02 关联](../plans/admin.md#adm-rl-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-RL.01 | 单选关联 | 功能通过 | [`20e88252f` 实测](#relation-selects) |
| ADM-RL.02 | 多对多写入 | 功能通过 | [`20e88252f` 实测](#relation-selects) |
| ADM-RL.03 | 主子表整单写入 | 功能通过 | [`0407d00de` 实测](#child-rows) |
| ADM-RL.04 | 子项数量与删除保护 | 功能通过 | [`5852e44c8` 实测](#child-limits) |
| ADM-RL.05 | 子行拖动排序 | 功能通过 | [`4ee109f06` 实测](#child-drag) |
| ADM-RL.06 | 子表错误聚焦 | 功能通过 | [`b54866353` 实测](#child-focus) |
| ADM-RL.07 | 子项详情 | 功能通过 | [`9c588bc38` 实测](#child-detail) |
| ADM-RL.08 | 跨模块选择 | 功能通过 | [`03c99b414` 实测](#cross-module-select) |
| ADM-RL.09 | 关联筛选 | 功能通过 | [`60c0d2c83` 实测](#relation-filters) |
| ADM-RL.10 | 树形防环 | 功能通过 | [`3048c229c` 实测](#resource-tree) |
| ADM-RL.11 | 乐观并发冲突 | 功能通过 | [`cf446b0ad` 实测](#update-lock) |
| ADM-RL.12 | 多态关联 | 功能通过 | [`328e5b66c` 实测](#typed-morph) |
| ADM-RL.13 | 嵌套关系管理 | 功能通过 | [`328e5b66c` 实测](#typed-morph) |

### [AC 04.03 业务动作](../plans/admin.md#adm-ac-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-AC.01 | 动作可用条件 | 功能通过 | [`1d1e08e3b` 实测](#action-states) |
| ADM-AC.02 | 位置与确认 | 功能通过 | [`abe79ec0d` 实测](#action-display) |
| ADM-AC.03 | 参数校验 | 功能通过 | [`1f5b8ad6e` 实测](#action-input) |
| ADM-AC.04 | 编辑动作补丁 | 功能通过 | [`9623178e3` 实测](#action-patch) |
| ADM-AC.05 | 批量回滚 | 功能通过 | [`43c3006be` 实测](#batch-edit-rollback) |
| ADM-AC.06 | 后台动作回执 | 功能通过 | [`ee94a7e22` 实测](#action-batches) |
| ADM-AC.07 | 动作生命周期 | 功能通过 | [`903b4db29` 实测](#action-lifecycle) |
| ADM-AC.08 | 跨页面跳转 | 功能通过 | [`ab374f3dc` 实测](#action-destination) |

### [GN 05.01 资源生成](../plans/admin.md#adm-gn-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-GN.01 | 模型生成和敏感列 | 功能通过 | [`b57d773d3` 实测](#generator-boundaries) |
| ADM-GN.02 | 非标准键 | 功能通过 | [`e65bb1bd7` 实测](#generator-keys) |
| ADM-GN.03 | 生成预览 | 功能通过 | [`8a69827f2` 实测](#generator-preview) |
| ADM-GN.04 | 可搜索字段 | 功能通过 | [`a8130ffc5` 实测](#generated-search) |
| ADM-GN.05 | 宿主定制保护 | 功能通过 | [`9bfd6cc16` 实测](#fields-and-customization) |

### [EX 05.02 组件生成](../plans/admin.md#adm-ex-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-EX.01 | 页面生成 | 功能通过 | [`fd7f6822f` 实测](#component-generators) |
| ADM-EX.02 | 区块生成 | 功能通过 | [`fd7f6822f` 实测](#component-generators) |
| ADM-EX.03 | 动作生成 | 功能通过 | [`fd7f6822f` 实测](#component-generators) |
| ADM-EX.04 | 第三方资源生成保护 | 功能通过 | [`58f4b5878` 实测](#shop-consumer) |

### [HK 09.01 生命周期](../plans/admin.md#adm-hk-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-HK.01 | 资源生命周期与中止 | 功能通过 | [`be2a82005` 实测](#resource-hooks) |
| ADM-HK.02 | 五处资源插槽 | 功能通过 | [`f3f911d3f` 实测](#resource-slots) |
| ADM-HK.03 | 面板分组与工作台扩展 | 功能通过 | [`b45e9c73d` 实测](#dashboard-extensions) |
| ADM-HK.04 | 扩展覆盖顺序 | 功能通过 | [`c03230507` 实测](#resource-hooks) |
| ADM-HK.05 | 自定义页面组件 | 功能通过 | [`241ef80db` 实测](#host-controls) |
| ADM-HK.06 | 主题和翻译覆盖 | 功能通过 | [`93c467b33` 实测](#quick-create) |
| ADM-HK.07 | 提交后副作用失败 | 功能通过 | [`cb7087b36` 实测](#transaction-jobs) |

### [API1 API.01 资源协议](../plans/admin.md#adm-api1-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-API1.01 | 免Schema双端互读 | 功能通过 | [`97e619124` 实测](#two-clients) |
| ADM-API1.02 | 字段读写白名单 | 功能通过 | [`9bfd6cc16` 实测](#fields-and-customization) |
| ADM-API1.03 | 列表查询与错误契约 | 功能通过 | [`9bfd6cc16` 实测](#fields-and-customization) |
| ADM-API1.04 | 版本冲突 | 功能通过 | [`036fc0da2` 实测](#record-version) |

### [API2 API.02 认证协议](../plans/admin.md#adm-api2-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-API2.01 | 同源会话 | 功能通过 | [`7f0a0e4dc` 实测](#typed-session) |
| ADM-API2.02 | 跨子域可信来源 | 功能通过 | [`6e28b9e55` 实测](#admin-spa) |
| ADM-API2.03 | 令牌资源隔离 | 功能通过 | [`d96ed612a` 实测](#resource-token) |
| ADM-API2.04 | 令牌过期撤销 | 功能通过 | [`16fdfd568` 实测](#settings-contract) |
| ADM-API2.05 | 完整和纯API共用授权 | 功能通过 | [`16fdfd568` 实测](#settings-contract) |

### [API3 API.03 管理客户端](../plans/admin.md#adm-api3-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-API3.01 | 成员目录 | 功能通过 | [`ff3dc4d6d` 实测](#member-client) |
| ADM-API3.02 | 角色与授权目录 | 功能通过 | [`b4355ad2e` 实测](#typed-roles) |
| ADM-API3.03 | 组织任职 | 功能通过 | [`16fdfd568` 实测](#settings-contract) |
| ADM-API3.04 | 导航目录 | 功能通过 | [`a29229cb8` 实测](#typed-navigation) |
| ADM-API3.05 | 媒体操作 | 功能通过 | [`15d07a7e5` 实测](#typed-media) |
| ADM-API3.06 | 字典读写 | 功能通过 | [`f02b4c629` 实测](#typed-dictionaries) |
| ADM-API3.07 | 站点设置 | 功能通过 | [`16fdfd568` 实测](#settings-contract) |
| ADM-API3.08 | 消息中心 | 功能通过 | [`98bbd91d1` 实测](#typed-inbox) |
| ADM-API3.09 | 日志与监控 | 功能通过 | [`16fdfd568` 实测](#settings-contract) |

### [API4 API.04 业务客户端](../plans/admin.md#adm-api4-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-API4.01 | 单行动作 | 功能通过 | [`328e5b66c` 实测](#typed-morph) |
| ADM-API4.02 | 批量删除 | 功能通过 | [`bd4acd082` 实测](#bulk-delete) |
| ADM-API4.03 | 拒审错误结构 | 功能通过 | [`b6fb6b1b1` 实测](#typed-errors) |
| ADM-API4.04 | 资源链接与撤权 | 功能通过 | [`433325d55` 实测](#resource-links) |
| ADM-API4.05 | 关联编辑与子表 | 功能通过 | [`328e5b66c` 实测](#typed-morph) |

### [API5 API.05 接口生成](../plans/admin.md#adm-api5-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-API5.01 | 会话类型生成 | 功能通过 | [`7f0a0e4dc` 实测](#typed-session) |
| ADM-API5.02 | 批次与失败任务 | 功能通过 | [`1491a8665` 实测](#typed-jobs) |
| ADM-API5.03 | Cookie与令牌分离 | 功能通过 | [`16fdfd568` 实测](#settings-contract) |
| ADM-API5.04 | 规范变更比对 | 功能通过 | [`64885e656` 实测](#contract-diff) |
| ADM-API5.05 | 独立前端完整联调 | 功能通过 | [`76fecda3b` 实测](#independent-editor) |

### [API6 API.06 前台边界](../plans/admin.md#adm-api6-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-API6.01 | 公开与管理端字段隔离 | 功能通过 | [`1e9768631` 实测](#blog-visitor) |
| ADM-API6.02 | 独立限流和接口版本 | 功能通过 | [`9bfd6cc16` 实测](#public-throttle) |
| ADM-API6.03 | 公开路由开关组合 | 功能通过 | [`9bfd6cc16` 实测](#public-throttle) |

### [MODULE 09.01 模块集成](../plans/admin.md#adm-module-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-MODULE.01 | 目录约定与Provider | 功能通过 | [`c9300aa0b` 实测](#module-layout) |
| ADM-MODULE.02 | 模块独立和组合 | 功能通过 | [`a93a5efce` 实测](#module-roundtrip) |
| ADM-MODULE.03 | 跨模块接口冲突 | 功能通过 | [`24cec92cb` 实测](#module-keys) |
| ADM-MODULE.04 | 多语言资源 | 功能通过 | [`1ce2f65c4` 实测](#module-locales) |
| ADM-MODULE.05 | 第三方范围与规范化钩子 | 功能通过 | [`58f4b5878` 实测](#shop-consumer) |
| ADM-MODULE.06 | 跨模块事件及缺依赖保护 | 功能通过 | [`8ff3b4f63` 实测](#resource-changed) |

### [L01 01.02 · 登录验证](../plans/admin.md#adm-l01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-L01.01 | 密码与限流 | 功能通过 | [`f2c54471b` 实测](#signin-recovery) |
| ADM-L01.02 | 短信验证码 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-L01.03 | 邮箱验证码 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-L01.04 | 登录方式组合与单选隐藏 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-L01.05 | 宿主第三方登录 | 功能通过 | [`d242b6ec0` 实测](#host-recovery) |
| ADM-L01.06 | 通行密钥与二次挑战隔离 | 功能通过 | [`d242b6ec0` 实测](#host-recovery) |
| ADM-L01.07 | 忘记密码与图形验证 | 功能通过 | [`912938b5a` 实测](#image-code) |
| ADM-L01.08 | 会话轮换与异常提醒 | 功能通过 | [`54a49d904` 实测](#login-change) |
| ADM-L01.09 | 获准深链回跳 | 功能通过 | [`f2c54471b` 实测](#signin-recovery) |

### [L02 01.02 · 失效与拒绝](../plans/admin.md#adm-l02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-L02.01 | 会话失效后重新登录 | 功能通过 | [`f2c54471b` 实测](#signin-recovery) |
| ADM-L02.02 | 禁止访问后切换账号 | 功能通过 | [`f2c54471b` 实测](#signin-recovery) |
| ADM-L02.03 | 撤权清标签且不重放写入 | 功能通过 | [`f2c54471b` 实测](#signin-recovery) |

### [L03 01.03 · 异常恢复](../plans/admin.md#adm-l03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-L03.01 | 404与安全返回 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-L03.02 | 故障编号及堆栈隐藏 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-L03.03 | 断网后局部重试 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |

### [W01 07.01 · 控制台](../plans/admin.md#adm-w01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-W01.01 | 本人指标与团队范围 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W01.02 | 欢迎区快捷入口 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W01.03 | 任务办理和标读下钻 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W01.04 | 组件独立重试 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W01.05 | 新站引导 | 功能通过 | [`540f81031` 实测](#workbench-r5) |

### [W02 07.01 · 数据概览](../plans/admin.md#adm-w02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-W02.01 | 日期与组织筛选 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W02.02 | 图形比较与明细条件 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W02.03 | 更新时间及时区 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-W02.04 | 空数据与重置 | 功能通过 | [`540f81031` 实测](#workbench-r5) |

### [P01 06.04 · 个人资料](../plans/admin.md#adm-p01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P01.01 | 头像裁剪 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-P01.02 | 资料保存与宿主只读 | 功能通过 | [`b2c1e3779` 实测](#profile-verification) |
| ADM-P01.03 | 修改标识后重新验证 | 功能通过 | [`b2c1e3779` 实测](#profile-verification) |

### [P02 06.04 · 修改密码](../plans/admin.md#adm-p02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P02.01 | 校验当前密码与更新 | 功能通过 | [`b2c1e3779` 实测](#profile-verification) |
| ADM-P02.02 | 保留本会话退出其他设备 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |

### [P03 06.04 · 设备与安全](../plans/admin.md#adm-p03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P03.01 | 本人设备逐台撤销 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-P03.02 | 二次验证启停 | 功能通过 | [`bae8d23ae` 实测](#factor-management) |
| ADM-P03.03 | 恢复码轮换 | 功能通过 | [`bae8d23ae` 实测](#factor-management) |

### [P04 07.02 · 个人待办](../plans/admin.md#adm-p04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P04.01 | 个人事项创建与预览 | 功能通过 | [`f9f465f75` 实测](#personal-tasks) |
| ADM-P04.02 | 编辑清空及删除 | 功能通过 | [`f9f465f75` 实测](#personal-tasks) |
| ADM-P04.03 | 完成与重开 | 功能通过 | [`f9f465f75` 实测](#personal-tasks) |
| ADM-P04.04 | 优先级与状态筛选 | 功能通过 | [`f9f465f75` 实测](#personal-tasks) |
| ADM-P04.05 | 私人和派发隔离 | 功能通过 | [`f485ecf02` 实测](#team-assignments) |

### [P05 06.04 · 本人最近操作](../plans/admin.md#adm-p05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P05.01 | 本人活动查询 | 功能通过 | [`b1fb164cf` 实测](#personal-navigation) |
| ADM-P05.02 | 详情和来源跳转 | 功能通过 | [`8739d5daf` 实测](#table-preferences) |

### [P06 01.03 · 界面偏好](../plans/admin.md#adm-p06-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P06.01 | 外观按账号保存 | 功能通过 | [`e197ce58a` 实测](#account-appearance) |
| ADM-P06.02 | 即时预览与恢复 | 功能通过 | [`8739d5daf` 实测](#table-preferences) |
| ADM-P06.03 | 导航和表格偏好 | 功能通过 | [`8739d5daf` 实测](#table-preferences) |

### [P07 07.02 · 个人收件箱](../plans/admin.md#adm-p07-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-P07.01 | 个人消息筛选 | 功能通过 | [`1b39bccdc` 实测](#notification-filter) |
| ADM-P07.02 | 标读与未读切换 | 功能通过 | [`98bbd91d1` 实测](#typed-inbox) |
| ADM-P07.03 | 批量标读 | 功能通过 | [`98bbd91d1` 实测](#typed-inbox) |
| ADM-P07.04 | 业务跳转二次鉴权 | 功能通过 | [`1b39bccdc` 实测](#notification-filter) |
| ADM-P07.05 | 断线补齐 | 功能通过 | [`1b39bccdc` 实测](#notification-filter) |

### [U01 02.01 · 用户管理](../plans/admin.md#adm-u01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U01.01 | 建号初始授权 | 功能通过 | [`17a8fba0b` 实测](#member-identifiers) |
| ADM-U01.02 | 详情和标识维护 | 功能通过 | [`20bfe2633` 实测](#member-detail) |
| ADM-U01.03 | 组织树与多条件查询 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U01.04 | 重置密码 | 功能通过 | [`54a49d904` 实测](#login-change) |
| ADM-U01.05 | 设备与强退 | 功能通过 | [`6cfdc8716` 实测](#read-recovery) |
| ADM-U01.06 | 跨页启禁 | 功能通过 | [`54a49d904` 实测](#login-change) |
| ADM-U01.07 | 授权导出 | 功能通过 | [`54a49d904` 实测](#login-change) |
| ADM-U01.08 | 撤销后台身份保留内容 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U01.09 | 本人及末位管理员保护 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U02 02.01 · 用户分组](../plans/admin.md#adm-u02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U02.01 | 分组维护 | 功能通过 | [`787f44666` 实测](#group-client) |
| ADM-U02.02 | 批量移入移出 | 功能通过 | [`787f44666` 实测](#group-client) |
| ADM-U02.03 | 在用组删除保护 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U03 02.02 · 角色管理](../plans/admin.md#adm-u03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U03.01 | 角色增改删 | 功能通过 | [`b4355ad2e` 实测](#typed-roles) |
| ADM-U03.02 | 复制及防越级委派 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U03.03 | 成员分页与禁止自授 | 功能通过 | [`b4355ad2e` 实测](#typed-roles) |
| ADM-U03.04 | 授权成员分配 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U03.05 | 内置和被引用保护 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U04 02.02 · 权限管理](../plans/admin.md#adm-u04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U04.01 | 代码能力同步 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U04.02 | 权限矩阵与差异预览 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U04.03 | 保存并在旧会话撤权 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U05 02.03 · 菜单管理](../plans/admin.md#adm-u05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U05.01 | 菜单同步与维护 | 功能通过 | [`4bb98ff77` 实测](#menu-pages) |
| ADM-U05.02 | 目录防环与权限 | 功能通过 | [`b1fb164cf` 实测](#personal-navigation) |
| ADM-U05.03 | 菜单拖动排序 | 功能通过 | [`ca3c8fa65` 实测](#menu-links) |
| ADM-U05.04 | 多语预览与安全外链 | 功能通过 | [`ca3c8fa65` 实测](#menu-links) |
| ADM-U05.05 | 显隐不改变授权 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U06 08.01 · 数据权限](../plans/admin.md#adm-u06-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U06.01 | 全部与本人 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |
| ADM-U06.02 | 部门与下级 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |
| ADM-U06.03 | 指定部门 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |
| ADM-U06.04 | 自定义业务范围 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |
| ADM-U06.05 | 用户范围预览 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |
| ADM-U06.06 | 调岗后旧链接收权 | 功能通过 | [`ab9f0168e` 实测](#member-transfer) |

### [U07 08.01 · 组织管理](../plans/admin.md#adm-u07-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U07.01 | 默认组织初始化 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U07.02 | 多组织切换与任职隔离 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U07.03 | 维护及下级删除保护 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U07.04 | 展开与就地新增 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |

### [U08 08.01 · 部门管理](../plans/admin.md#adm-u08-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U08.01 | 子部门和同名保护 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U08.02 | 移动防环与跨组织检查 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U08.03 | 排序停用与删除 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U09 08.01 · 岗位管理](../plans/admin.md#adm-u09-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U09.01 | 岗位维护与跨部门同名 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U09.02 | 任职查询及角色隔离 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [U10 08.01 · 成员任职](../plans/admin.md#adm-u10-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-U10.01 | 任职联动防错配 | 功能通过 | [`dcf079238` 实测](#assignment-linkage) |
| ADM-U10.02 | 分配主职与兼任 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |
| ADM-U10.03 | 原子调岗 | 功能通过 | [`ab9f0168e` 实测](#member-transfer) |
| ADM-U10.04 | 解除及禁止提权 | 功能通过 | [`316f6a2ce` 实测](#role-ownership) |

### [S01 06.01 · 网站设置](../plans/admin.md#adm-s01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S01.01 | 网站信息及地区备案 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-S01.02 | Logo图标与搜索元信息 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-S01.03 | 恢复默认和公开投影 | 功能通过 | [`540f81031` 实测](#workbench-r5) |

### [S02 06.01 · 后台外观](../plans/admin.md#adm-s02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S02.01 | 品牌预览与发布 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-S02.02 | 还原及个人覆盖 | 功能通过 | [`540f81031` 实测](#workbench-r5) |
| ADM-S02.03 | 登录与暗色对比 | 功能通过 | [`540f81031` 实测](#workbench-r5) |

### [S03 06.01 · 注册与安全](../plans/admin.md#adm-s03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S03.01 | 注册和登录标识组合 | 功能通过 | [`d245bf76f` 实测](#security-r5) |
| ADM-S03.02 | 密码长度边界 | 功能通过 | [`d245bf76f` 实测](#security-r5) |
| ADM-S03.03 | 最后登录方式保护 | 功能通过 | [`d245bf76f` 实测](#security-r5) |
| ADM-S03.04 | 维护预览与安全退出 | 功能通过 | [`d245bf76f` 实测](#security-r5) |

### [S04 06.01 · 上传与存储](../plans/admin.md#adm-s04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S04.01 | 本地盘读写检测 | 功能通过 | [`9aa452d5d` 实测](#channels-r5) |
| ADM-S04.02 | S3配置与凭据遮罩 | 功能通过 | [`9aa452d5d` 实测](#channels-r5) |
| ADM-S04.03 | 切盘失败保留历史读取 | 功能通过 | [`9aa452d5d` 实测](#channels-r5) |

### [S05 06.01 · 邮件与短信](../plans/admin.md#adm-s05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S05.01 | 邮件试发与限流 | 功能通过 | [`9aa452d5d` 实测](#channels-r5) |
| ADM-S05.02 | 短信试发与限流 | 功能通过 | [`9aa452d5d` 实测](#channels-r5) |
| ADM-S05.03 | 渠道启停和密钥保护 | 功能通过 | [`9aa452d5d` 实测](#channels-r5) |

### [S06 06.01 · 参数配置](../plans/admin.md#adm-s06-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S06.01 | 分组键类型限制 | 功能通过 | [`d245bf76f` 实测](#security-r5) |
| ADM-S06.02 | 保存冲突 | 功能通过 | [`d245bf76f` 实测](#security-r5) |
| ADM-S06.03 | 差异与重置 | 功能通过 | [`d245bf76f` 实测](#security-r5) |

### [S07 08.02 · 字典类型](../plans/admin.md#adm-s07-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S07.01 | 类型维护 | 功能通过 | [`f02b4c629` 实测](#typed-dictionaries) |
| ADM-S07.02 | 唯一键冲突 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |
| ADM-S07.03 | 引用保护 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |
| ADM-S07.04 | 缓存刷新 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |

### [S08 08.02 · 字典项目](../plans/admin.md#adm-s08-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S08.01 | 条目维护与启停 | 功能通过 | [`f02b4c629` 实测](#typed-dictionaries) |
| ADM-S08.02 | 字典条目拖动排序 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |
| ADM-S08.03 | 历史值与表单禁选 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |

### [S09 06.02 · 媒体库](../plans/admin.md#adm-s09-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S09.01 | 文件夹与移动 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |
| ADM-S09.02 | 搜索与单多选 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |
| ADM-S09.03 | 拖放批传 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |
| ADM-S09.04 | 预览缩略与裁剪 | 功能通过 | [`15d07a7e5` 实测](#typed-media) |
| ADM-S09.05 | 授权下载及临时链接 | 功能通过 | [`15d07a7e5` 实测](#typed-media) |
| ADM-S09.06 | 引用保护与批量删除 | 功能通过 | [`89cb4315d` 实测](#media-dictionaries) |

### [S10 07.02 · 系统公告](../plans/admin.md#adm-s10-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S10.01 | 公告草稿与受众预览 | 功能通过 | [`87efb9d34` 实测](#targeted-announcements) |
| ADM-S10.02 | 定向发布 | 功能通过 | [`87efb9d34` 实测](#targeted-announcements) |
| ADM-S10.03 | 撤回及保留历史 | 功能通过 | [`87efb9d34` 实测](#targeted-announcements) |

### [S11 07.02 · 消息模板](../plans/admin.md#adm-s11-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S11.01 | 多语言模板维护 | 功能通过 | [`93ca7614a` 实测](#message-templates) |
| ADM-S11.02 | 声明变量预览 | 功能通过 | [`93ca7614a` 实测](#message-templates) |
| ADM-S11.03 | 渠道试发 | 功能通过 | [`93ca7614a` 实测](#message-templates) |
| ADM-S11.04 | 模板版本发布 | 功能通过 | [`93ca7614a` 实测](#message-templates) |

### [S12 07.02 · 发送消息](../plans/admin.md#adm-s12-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S12.01 | 受众去重与空集拒绝 | 功能通过 | [`fff14b946` 实测](#message-delivery) |
| ADM-S12.02 | 确认发送与去重 | 功能通过 | [`fff14b946` 实测](#message-delivery) |
| ADM-S12.03 | 计划取消 | 功能通过 | [`fff14b946` 实测](#message-delivery) |

### [S13 07.02 · 发送记录](../plans/admin.md#adm-s13-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S13.01 | 投递明细与脱敏 | 功能通过 | [`fff14b946` 实测](#message-delivery) |
| ADM-S13.02 | 仅重试失败项 | 功能通过 | [`fff14b946` 实测](#message-delivery) |

### [S14 07.02 · 团队待办](../plans/admin.md#adm-s14-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S14.01 | 团队任务派发 | 功能通过 | [`f485ecf02` 实测](#team-assignments) |
| ADM-S14.02 | 改派催办 | 功能通过 | [`f485ecf02` 实测](#team-assignments) |
| ADM-S14.03 | 撤销和查看结果 | 功能通过 | [`f485ecf02` 实测](#team-assignments) |

### [S15 07.03 · 导入导出任务](../plans/admin.md#adm-s15-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-S15.01 | 模板下载 | 功能通过 | [`2906fc758` 实测](#resource-csv) |
| ADM-S15.02 | CSV与工作簿预检 | 功能通过 | [`2906fc758` 实测](#resource-csv) |
| ADM-S15.03 | 同步事务导入 | 功能通过 | [`2906fc758` 实测](#resource-csv) |
| ADM-S15.04 | 同步筛选导出 | 功能通过 | [`2906fc758` 实测](#resource-csv) |
| ADM-S15.05 | 错误清单与撤权 | 功能通过 | [`352c5c74e` 实测](#sheet-report) |
| ADM-S15.06 | 后台导入与权限复核 | 功能通过 | [`fc4b1af1d` 实测](#sheet-worker) |
| ADM-S15.07 | 个人记录和取消 | 功能通过 | [`fc4b1af1d` 实测](#sheet-worker) |
| ADM-S15.08 | 保留文件重试及过期 | 功能通过 | [`fc4b1af1d` 实测](#sheet-worker) |
| ADM-S15.09 | 重复投递保护 | 功能通过 | [`fc4b1af1d` 实测](#sheet-worker) |
| ADM-S15.10 | 数据库队列中断后恢复 | 功能通过 | [`9bc3fe6dd` 实测](#sheet-reserve) |
| ADM-S15.11 | 后台导出 | 功能通过 | [`bd1765bd7` 实测](#queued-exports) |
| ADM-S15.12 | 结果下载与撤权 | 功能通过 | [`bd1765bd7` 实测](#queued-exports) |
| ADM-S15.13 | 全局记录筛选 | 功能通过 | [`bd1765bd7` 实测](#queued-exports) |

### [J01 06.03 · 登录日志](../plans/admin.md#adm-j01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-J01.01 | 后台登录记录 | 功能通过 | [`45fe49126` 实测](#session-audit) |
| ADM-J01.02 | 宿主登录脱敏 | 功能通过 | [`45fe49126` 实测](#session-audit) |
| ADM-J01.03 | 会话关联 | 功能通过 | [`45fe49126` 实测](#session-audit) |

### [J02 06.03 · 操作日志](../plans/admin.md#adm-j02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-J02.01 | 写入结果与目标 | 功能通过 | [`45fe49126` 实测](#session-audit) |
| ADM-J02.02 | 脱敏差异 | 功能通过 | [`45fe49126` 实测](#session-audit) |
| ADM-J02.03 | 授权导出及保留周期 | 功能通过 | [`45fe49126` 实测](#session-audit) |

### [J03 06.03 · 安全事件](../plans/admin.md#adm-j03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-J03.01 | 风险事件关联 | 功能通过 | [`99397a365` 实测](#risk-review) |
| ADM-J03.02 | 确认与追加处置 | 功能通过 | [`99397a365` 实测](#risk-review) |

### [J04 06.03 · 异常日志](../plans/admin.md#adm-j04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-J04.01 | 异常聚合与脱敏 | 功能通过 | [`28f7967ca` 实测](#exception-groups) |
| ADM-J04.02 | 独立堆栈权限及处理标记 | 功能通过 | [`28f7967ca` 实测](#exception-groups) |

### [M01 09.02 · 在线用户](../plans/admin.md#adm-m01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M01.01 | 在线账号与设备 | 功能通过 | [`e4829be1b` 实测](#member-revocation) |
| ADM-M01.02 | 单台及全部强退 | 功能通过 | [`e4829be1b` 实测](#member-revocation) |

### [M02 09.02 · 队列监控](../plans/admin.md#adm-m02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M02.01 | 心跳与空积压区分 | 功能通过 | [`94e67c4c5` 实测](#worker-polls) |
| ADM-M02.02 | 按队列查看失败和批次 | 功能通过 | [`fbd34965a` 实测](#queue-destinations) |

### [M03 09.02 · 失败任务](../plans/admin.md#adm-m03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M03.01 | 失败项查询 | 功能通过 | [`fbd34965a` 实测](#queue-destinations) |
| ADM-M03.02 | 重试与重复保护 | 功能通过 | [`1491a8665` 实测](#typed-jobs) |
| ADM-M03.03 | 删除与缺失反馈 | 功能通过 | [`1491a8665` 实测](#typed-jobs) |
| ADM-M03.04 | 操作审计 | 功能通过 | [`94e67c4c5` 实测](#worker-polls) |

### [M04 09.02 · 批次管理](../plans/admin.md#adm-m04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M04.01 | 批次游标和进度 | 功能通过 | [`c819838cd` 实测](#batch-progress) |
| ADM-M04.02 | 取消与重试 | 功能通过 | [`1491a8665` 实测](#typed-jobs) |
| ADM-M04.03 | 关联导入记录 | 功能通过 | [`c819838cd` 实测](#batch-progress) |

### [M05 09.02 · 定时任务](../plans/admin.md#adm-m05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M05.01 | 调度历史 | 功能通过 | [`db8789c12` 实测](#schedule-locks) |
| ADM-M05.02 | 白名单互斥触发 | 功能通过 | [`db8789c12` 实测](#schedule-locks) |

### [M06 09.02 · 缓存状态](../plans/admin.md#adm-m06-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M06.01 | 缓存检测与缺指标 | 功能通过 | [`4d26f7b9c` 实测](#cache-scopes) |
| ADM-M06.02 | 登记范围失效 | 功能通过 | [`4d26f7b9c` 实测](#cache-scopes) |

### [M07 09.02 · 系统信息](../plans/admin.md#adm-m07-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M07.01 | 版本及环境诊断 | 功能通过 | [`4d26f7b9c` 实测](#cache-scopes) |
| ADM-M07.02 | 脱敏复制 | 功能通过 | [`4d26f7b9c` 实测](#cache-scopes) |

### [M08 09.02 · 服务状态](../plans/admin.md#adm-m08-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-M08.01 | 服务连通与离线 | 功能通过 | [`d5177694e` 实测](#service-health) |
| ADM-M08.02 | 扩展授权跳转 | 功能通过 | [`d5177694e` 实测](#service-health) |

### [T01 05.01 · CRUD 生成器](../plans/admin.md#adm-t01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T01.01 | 本地受权预览 | 功能通过 | [`ce0bafd7c` 实测](#shop-generator) |
| ADM-T01.02 | CLI复制与下载 | 功能通过 | [`fedec6b0f` 实测](#generator-delivery) |
| ADM-T01.03 | 生产禁止在线写源码 | 功能通过 | [`fedec6b0f` 实测](#generator-delivery) |

### [T02 09.02 · 数据表结构](../plans/admin.md#adm-t02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T02.01 | 白名单结构浏览 | 功能通过 | [`e22f260ca` 实测](#schema-generator) |
| ADM-T02.02 | 生成器带入 | 功能通过 | [`e22f260ca` 实测](#schema-generator) |

### [T03 09.02 · 路由查看](../plans/admin.md#adm-t03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T03.01 | 路由查询与过滤 | 功能通过 | [`148de8c8a` 实测](#developer-tools) |
| ADM-T03.02 | 复制与接口跳转 | 功能通过 | [`148de8c8a` 实测](#developer-tools) |

### [T04 05.02 · 接口文档](../plans/admin.md#adm-t04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T04.01 | 仅导出启用契约 | 功能通过 | [`148de8c8a` 实测](#developer-tools) |
| ADM-T04.02 | 页面查看与下载 | 功能通过 | [`148de8c8a` 实测](#developer-tools) |

### [T05 09.02 · 接口调试](../plans/admin.md#adm-t05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T05.01 | 请求校验与脱敏复制 | 功能通过 | [`148de8c8a` 实测](#developer-tools) |
| ADM-T05.02 | 写调试生产限制 | 功能通过 | [`148de8c8a` 实测](#developer-tools) |

### [T06 09.03 · 扩展清单](../plans/admin.md#adm-t06-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T06.01 | 扩展清单 | 功能通过 | [`846aa4033` 实测](#extension-switches) |
| ADM-T06.02 | 配置检测和安装说明 | 功能通过 | [`846aa4033` 实测](#extension-switches) |

### [T07 09.03 · 功能开关](../plans/admin.md#adm-t07-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-T07.01 | 登记开关预览 | 功能通过 | [`846aa4033` 实测](#extension-switches) |
| ADM-T07.02 | 切换恢复与审计 | 功能通过 | [`846aa4033` 实测](#extension-switches) |

### [09.03 T06 · 官方能力接入](../plans/admin.md#adm-adapter-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| ADM-ADAPTER.01 | fortify 后台接入 | 功能通过 | [Fortify 接管、双因素和停用重装](#fortify-cycle)。 |
| ADM-ADAPTER.02 | passkeys 后台接入 | 功能通过 | [通行密钥开关、注册与撤权](#fortify-cycle)。 |
| ADM-ADAPTER.03 | socialite 后台接入 | 功能通过 | [第三方登录停用回调与恢复](#socialite-cycle)。 |
| ADM-ADAPTER.04 | oidc 后台接入 | 功能通过 | [OIDC 固定路由、绑定、授权与审计](#oidc-cycle)。 |
| ADM-ADAPTER.05 | sanctum 后台接入 | 功能通过 | [个人令牌签发、范围、过期与撤销](#sanctum-cycle)。 |
| ADM-ADAPTER.06 | passport 后台接入 | 功能通过 | [授权码客户端、许可范围、有效期与撤销](#passport-clients)。 |
| ADM-ADAPTER.07 | dynamodb 后台接入 | 功能通过 | [DynamoDB Local 读取、权限与单键失效](#storage-cache)。 |
| ADM-ADAPTER.08 | s3 后台接入 | 功能通过 | [本地与 S3 私有桶的受限转换和原件保护](#storage-cache)。 |
| ADM-ADAPTER.09 | image 后台接入 | 功能通过 | [图片权限、非法内容与格式转换](#storage-cache)。 |
| ADM-ADAPTER.10 | avif 后台接入 | 功能通过 | [AVIF 开关、下载和浏览器解码](#storage-cache)。 |
| ADM-ADAPTER.11 | settings 后台接入 | 功能通过 | [站点设置影响预览、应用与恢复](#personal-switches)。 |
| ADM-ADAPTER.12 | pennant 后台接入 | 功能通过 | [按本人模型试用和恢复布尔特性](#personal-switches)。 |
| ADM-ADAPTER.13 | localization-database 后台接入 | 功能通过 | [语言协商、跨进程覆盖与恢复](#translation-management)。 |
| ADM-ADAPTER.14 | translate 后台接入 | 功能通过 | [本地翻译驱动、预览及人工发布](#translation-management)。 |
| ADM-ADAPTER.15 | sms 后台接入 | 功能通过 | [短信试发、队列 Worker、失败与重试](#mail-adapters)。 |
| ADM-ADAPTER.16 | ses 后台接入 | 功能通过 | [宿主 SES 邮件器和账号试发](#mail-adapters)。 |
| ADM-ADAPTER.17 | sesv2 后台接入 | 功能通过 | [宿主 SESv2 邮件器和账号试发](#mail-adapters)。 |
| ADM-ADAPTER.18 | reverb 后台接入 | 功能通过 | [签名查询订阅连接数、断线和撤权](#realtime-chat)。 |
| ADM-ADAPTER.19 | chat 后台接入 | 功能通过 | [工作台聊天入口、私聊隔离和重连恢复](#realtime-chat)。 |
| ADM-ADAPTER.20 | sqs 后台接入 | 功能通过 | [SQS 原队列重试、暂停、恢复和独立 Worker](#queue-drivers)。 |
| ADM-ADAPTER.21 | horizon 后台接入 | 功能通过 | [Horizon 主进程、实际重试与撤权](#queue-drivers)。 |
| ADM-ADAPTER.22 | redis 后台接入 | 功能通过 | [Redis 独立缓存、锁状态与精确失效](#queue-drivers)。 |
| ADM-ADAPTER.23 | search 后台接入 | 功能通过 | [框架搜索索引、真实 Meilisearch、成员批次和重试](#search-audit)。 |
| ADM-ADAPTER.24 | scout 后台接入 | 功能通过 | [Scout 索引、人工触发重建及可索引记录筛选](#search-audit)。 |
| ADM-ADAPTER.25 | activitylog 后台接入 | 功能通过 | [Activitylog 请求关联、撤权、脱敏与保留范围](#search-audit)。 |
| ADM-ADAPTER.26 | pail 后台接入 | 功能通过 | [独立 Pail 进程、摘要、过滤和请求编号](#runtime-diagnostics)。 |
| ADM-ADAPTER.27 | pulse 后台接入 | 功能通过 | [Pulse 实际指标、授权入口及窄屏浏览器](#runtime-diagnostics)。 |
| ADM-ADAPTER.28 | telescope 后台接入 | 功能通过 | [Telescope 异常及堆栈脱敏、独立进程撤权与关闭](#runtime-diagnostics)。 |
| ADM-ADAPTER.29 | opentelemetry 后台接入 | 功能通过 | [OpenTelemetry 真实 OTLP 追踪、后台请求关联及关闭](#telemetry-status)。 |
| ADM-ADAPTER.30 | new-relic 后台接入 | 功能通过 | [New Relic 出口计数、实际指标及收集失败](#telemetry-status)。 |
| ADM-ADAPTER.31 | ai 后台接入 | 功能通过 | [宿主具名 AI 模型、权限及实际调用](#ai-operations)。 |
| ADM-ADAPTER.32 | ai-gateway 后台接入 | 功能通过 | [实际网关路由、用量、限制、结算和错误](#ai-operations)。 |
| ADM-ADAPTER.33 | bedrock 后台接入 | 功能通过 | [Bedrock Converse、本机协议与真实 Token 字段](#ai-operations)。 |
| ADM-ADAPTER.34 | content-moderation 后台接入 | 功能通过 | [论坛后台文本审核、竞态、撤权和独立 Worker](#forum-screening-current)。 |
| ADM-ADAPTER.35 | webhook-client 后台接入 | 功能通过 | [已验证接收记录、处理尝试、恢复与重复拒绝](#webhook-operations)。 |
| ADM-ADAPTER.36 | webhook-server 后台接入 | 功能通过 | [端点修订、失败复核、独立调度派发和 Worker](#webhook-operations)。 |
| ADM-ADAPTER.37 | pay 后台接入 | 功能通过 | [商户、订单对账、预授权退款与金额核对](#billing-operations)。 |
| ADM-ADAPTER.38 | cashier 后台接入 | 功能通过 | [计费账户、订阅同步、账单归属及回调去重](#billing-operations)。 |
| ADM-ADAPTER.39 | web3 后台接入 | 功能通过 | [Docker Anvil、具名连接、链 ID 不符及响应超时](#network-probes)。 |
| ADM-ADAPTER.40 | evm-wallet-vanity 后台接入 | 功能通过 | [EVM 地址工具的真实注册状态及页面权限](#network-probes)。 |
| ADM-ADAPTER.41 | grpc 后台接入 | 功能通过 | [标准 gRPC 健康 RPC、具名客户端及拦截器鉴权](#network-probes)。 |
| ADM-ADAPTER.42 | inertia 后台接入 | 功能通过 | [Blade 与 Inertia 站点、真实构建资产、独立制品深链](#rendering-modes)。 |
| ADM-ADAPTER.43 | minijinja 后台接入 | 功能通过 | [MiniJinja 正常输出、错误模板、独立制品深链](#rendering-modes)。 |
| ADM-ADAPTER.44 | tinker 后台接入 | 功能通过 | [Tinker 命令发现、固定探针和跨进程撤权](#network-probes)。 |

### 横向与发布联验

- [ ] R7-10.01 待验。同一候选版本在 SQLite、MySQL、PostgreSQL 及三平台跑空站、纯 API、完整安装、重装、独立制品和定制保护，核对版本锁和迁移账本。
- [ ] R7-10.02 待验。按 66 个页面和六组空站操作复验桌面、窄屏、键盘、暗色、多语言、跨进程撤权、异常、审计、性能及安全。此前现场验收未通过。
- [x] R7-10.03 本机联验通过。已有双作者、编辑、访客和多版主流程及 ADMIN-00 的 13 个用户故事。Windows 三库通过双端、公开聚合、停用与恢复复验。最终候选完整装配按 R7-10.01。[三库证据](admin-r7-pages.md#r7-windows-module-consumers)

原型 ADMIN-00 来源沿用原编号。原型通过只指当时的验收，候选版独立复跑。

00.01 → MODULE、HK。00.02 → MODULE。00.03 → BOOT。00.04 → FD、AC。00.05 → GR、API1。00.06 → API2、B01、B02。00.07 → UI。00.08 → FM、B01。00.09 → API1。00.10 → BOOT。00.11 → BOOT、R7-10.01。

- [ ] R7-STORY-01 待验。默认应用依赖树无后台专属依赖（00.03）。
- [ ] R7-STORY-02 待验。启用后真实 HTTP 可访问后台（00.02）。
- [ ] R7-STORY-03 待验。纯 API 既不编入前端资产也不注册页面（00.03）。
- [ ] R7-STORY-04 待验。管理员登录、退出，旧会话被拒绝（00.06）。
- [ ] R7-STORY-05 待验。创建、查看、编辑、删除文章并核对持久化（00.05、08）。
- [ ] R7-STORY-06 待验。搜索、筛选、排序、分页及授权后总数一致（00.05）。
- [ ] R7-STORY-07 待验。校验失败返回字段错误并保留正文（00.05、08）。
- [ ] R7-STORY-08 待验。作者不能修改他人草稿（00.06）。
- [ ] R7-STORY-09 待验。编辑通过独立动作审核发布（00.04、08）。
- [ ] R7-STORY-10 待验。撤权后旧页面和已登录客户端均不能继续执行（00.06）。
- [ ] R7-STORY-11 待验。官方后台和独立客户端互读修改结果（00.09）。
- [ ] R7-STORY-12 待验。无 Node 宿主可使用预构建后台（00.10）。
- [ ] R7-STORY-13 待验。独立制品搬迁后可启动、登录和访问深层页面（00.10、11）。

- [ ] R7-SITE-01 待验。开站与个人工作（L、W、P）。重登后设置和正文可读，工作台数字随操作更新，另一账号读不到私人数据。
- [ ] R7-SITE-02 待验。团队管理（U01～U10）。前台分组不授予后台身份。受限成员的列表、详情、导出及旧会话均遵守最新权限。
- [ ] R7-SITE-03 待验。设置与媒体（S01～S09）。重启后仍生效。旧表单不能覆盖新值，引用中文件不能被静默删除。
- [ ] R7-SITE-04 待验。通知与任务（S10～S15）。无第三方账号也能站内送达。非接收者不可见，重试不重复发送，失败行可定位。
- [ ] R7-SITE-05 待验。审计与运维（J、M）。可从请求或任务编号查到处理人和结果。区分服务未配置、故障和零数据，基础操作无需外部控制台。
- [ ] R7-SITE-06 待验。开发与接入（T、A）。同一账号两端读写一致。纯 API 不编入 UI，常规操作无需额外编写 CRUD。
