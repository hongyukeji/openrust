# 品牌与托管环境复核

## 2026-12-27 Rust 验收夹具复核 {#rust-fixture-branding}

从 `98b64ea9e` 接续。全仓品牌检查报告 27 处。自有名称均由同一测试制品或其临时应用启动器写入和读取，修改范围不涉及发布配置或持久数据。

| 位置及原值 | 改动与理由 |
| --- | --- |
| `tests/support/database_session.rs` 及 Admin、CMS 相关子进程，`OPENRUST_FIXTURE_CASE` 共 10 处 | 改为 `DATABASE_SESSION_FIXTURE_CASE`，父进程和子进程按同一键选择夹具。 |
| `tests/acceptance/tests/artisan_dev/windows.rs`，`OPENRUST_DEV_HELPER`、`OPENRUST_DEV_TARGET`、`OPENRUST_DEV_EVENT` 共 8 处 | 改为 `DEV_TEST_SUBPROCESS`、`DEV_TEST_TARGET_PID`、`DEV_TEST_CONSOLE_EVENT`，同步更新生成的批处理内容。 |
| `tests/acceptance/tests/cms_performance.rs` 与 `tests/acceptance/tests/cms/publish_worker.fixture`，`OPENRUST_CMS_WORKER_MARKER` 共 3 处 | 改为 `CMS_PUBLISH_TEST_MARKER`，对应正常 Worker、移除标记后的 Worker 及夹具代码。 |
| `tests/acceptance/tests/install_full/process.rs`，`OPENRUST_TEST_INSTALL_TREE` 1 处 | 改为 `INSTALL_TEST_STAGE_TREE`，安装子进程继续由测试内命令传递。 |
| 三语 Eloquent 工厂文档的 `country_code()` 样本说明，共 3 处 | 按实际调用说明内置 Faker 的国家和地区代码目录，保留与 Provider 样本、所有权和去重的区别。 |
| `tests/README.md` 和 `tests/acceptance/tests/reverb_tls.rs` 的 `laravel-echo`，共 2 处 | 保留真实 npm 坐标、固定版本和打包脚本路径，并登记完整行。 |

全仓 `scripts/audit/check_branding.py` 通过，核对 83 行来源、许可及外部契约。脚本回归 16 项、受影响 Rust 文件格式、三语正文和差异检查通过。旧标识及文本基线见 `target/tmp/todo-development-docs/fixture-brand-baseline.log`，结果见同目录 `fixture-brand-verified.log`。

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 使用独立 `tests/acceptance/Cargo.toml`、`admin-spa,admin-client,admin-excel` 功能组合编译 10 个受影响目标，全部通过严格 Clippy。实际执行 `install_full` 的 `process::timeout_preserves_output_and_stops_descendants`，以及 `artisan_dev` 的 `terminal::supervision` 和 `mysql_guest_report`。Windows 进程树、命令行助手、隔离 MySQL 夹具和真实 Artisan 均通过。品牌改动的 CMS 发布 Worker、Admin 浏览器和 Reverb TLS 运行随集中验收复验。日志为 `target/tmp/artisan-db-sqlsrv/fixture-brand-consumers.log`。

## 2026-12-16 品牌和托管环境复核

基线为 `918dcb312`。按[品牌表述](../conventions.md#品牌表述)复核原检查的 90 个文件、137 项提示（128 行未裁决内容、8 个文件名、1 个退役标识）。[当前裁决清单](brand-retentions.json)单独记录具体文件、行、次数和用途，历史快照只作证据。

| 原提示 | 决策 | 验证依据 |
|---|---|---|
| 98 项来源和外部契约 | 88 行原样保留，8 个路径单独保留，2 行 Vite 导入只改本地变量，保留真实包名 | 分发许可、源码出处、导航基线、固定消费者、前端依赖和平台变量。对照固定消费者入口及两套前端构建 |
| 30 项自有表述 | 6 处文档首页和命令说明、2 处 Vite 调用、2 处命令注释、11 处私有托管环境标识、9 处 Inertia 说明和样本按职责改写 | 同步根 README。插件、外部键、公开 API 和错误断言保留 |
| 8 项派生包维护信息 | 两个包的仓库、文档、社区与安全报告指引改指本项目，另列原始仓库 | 原始包名、版本、来源、MIT 许可和第三方声明随包保留 |
| 1 项构建互斥标识 | 验收输出锁改为 `.test-artifacts.lock`，创建和清理复用同一常量 | 同一目录二次获取被拒绝，释放后复用相同文件，未登记非空目录仍拒绝接管 |

## 检查边界

- 通过 Git 枚举已跟踪和未忽略的新文件。只在 Git 依赖目录规则中补齐前端单独安装生成的 `resources/js/node_modules/`，已跟踪文件、两份包清单和锁文件仍受检。第一次带依赖扫描暴露此遗漏，保留已安装依赖复验。
- 不再合并四份历史快照作为许可。仅按相对路径和完整规范化行计数，换行位置和缩进不影响裁决。文件名不授权正文。重复、改写、缺失、无理由及过期登记报错。退役标识检查独立于清单，也检查文件名。
- 其他工作区升级时，先停止使用该临时目录，在清理协调锁和输出锁下将 test-output 中的 `.openrust-test-artifacts.lock` 原位改名为 `.test-artifacts.lock`，保留内容。无法确认归属或锁仍在使用时改用新的独占工作流，不删除已有输出。本机另用两进程实测 macOS 原位改名保持 inode 及排他性，持锁时新版守卫拒绝进入，释放后可复用。在清理协调锁下对本机 80 个工作流标记逐一验证文件身份，含 3 个持有中的标记，未中断任务或重建锁。

## 托管环境

固定框架 [env.rs](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/env.rs) 的 `unquote`、`is_blank` 和 `boolean` 同时服务于同目录的 app 与 database。原 HTTP 只认 `1` 和 `true`，数据库只认 `true`。现统一读取平台变量 `LARAVEL_CLOUD`，无值默认关闭，非法值报配置错误。HTTP 默认信任边界随开关变化，显式策略优先。数据库只转换目标驱动默认连接 URL 凭据中的裸加号，保留编码加号、库名、查询串与独立写连接。

## 隔离验收

从仓库根经 `tests/build_guard.py` 使用独占工作流，源码基于上述提交叠加本次变更。未使用用户数据库或外部托管平台。

- `cargo test --locked -p openrust --test trusted_proxies` 通过 11 项，含 TCP 请求的多种真值、假值、主机及显式代理策略。框架 `config_section_replacement` 的 `typed_database_normalizes_only_cloud_url_credentials` 覆盖五种 URL scheme、大小写、引号、空值与非法值。
- SQLite 的 `typed_database_endpoint_environment_drives_http_and_artisan` 通过。通过 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 分别启动 MySQL 8.4、PostgreSQL 18 临时实例，创建 `fixture+cloud` 数据库、含空格的用户名和含加号及空格的随机密码。设置 `REQUIRE_DATABASE_CLOUD=1` 和夹具 URL，运行同一测试目标的 `typed_database_cloud_url_authenticates_over_http`，默认及原生驱动均验证启用后连接成功、关闭时拒绝错误凭据。未连接真实 MariaDB 或 SQL Server。
- `cargo test --locked -p openrust-inertia -p openrust-inertia-macros` 通过 119 项（含 32 项文档测试）。根与 `resources/js` 分别安装锁定依赖，`types:check`、`build`、`types:inertia`、`build:inertia` 通过。文档站 `npm run build` 通过 3 项脚本测试、每语种 117 个导航章节和 119 个 Markdown 文件检查及静态渲染，仍有大于 500 kB 的分块提示。
- `cargo test --locked -p openrust --features inertia --test laravel_rust` 的固定应用和路由消费者通过。用同批构建的应用入口分别设置 `1`、`0`，独立 SQLite 文件各执行三项迁移，HTTP `GET /up` 均为 200，`artisan list` 均退出 0。首次用空内存库无法提供独立队列所需的表，改用已迁移文件后保留队列运行。`bogus` 启动失败，退出 1 并指出开关必须为布尔值。
- `python3 -B .agents/project/tools/test_check_branding.py` 通过 6 项。`python3 -B tests/build_guard_test.py` 通过 25 项，macOS 跳过 Windows Job 专项。`python3 -B .agents/project/tools/check_branding.py` 核对 8 个路径、151 行（含此前已裁决内容与新增测试），无未裁决项。
- 隔离源码的 `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。磁盘接近停线时主动暂停本批首次 Clippy，持锁清理本工作流的增量构建产物后完整重跑。共享工作区另复跑品牌检查和两组 Python 回归。

## 第二轮保留项和包内许可核验

以 `3754e9efd` 为起点。前文为当时验收记录，旧测试入口已更名。现行入口为 `cargo test --locked -p openrust --features inertia --test upstream`。

- P0。先前 24 处同目录找不到许可的短引用涉及框架 20 处、宏包 4 处。现由[框架索引](../../../vendor/openrust-framework/THIRD_PARTY_NOTICES.md)和[宏包索引](../../../vendor/openrust-routing-macros/THIRD_PARTY_NOTICES.md)分别覆盖 33 和 7 份源码。两包各附完整 MIT 正文。原有控制台、工作流、SQL 模板、重定向和邮件文件内的许可及版权均保留。5 处工作流源码原本直接指向同目录完整许可，继续逐条检查。
- P1。7 份消费者文件原样迁至 `tests/upstream/`，重定向许可原样改名为 `LICENSE.redirect`。固定应用骨架 `fbfe53349` 的示例字段和断言不变。三语文档的导航基线集中见[固定版本](../plans/laravel-rebuild-baseline.md)的框架 `e67594d1`。搜索样本只改无关正文，保留真实查询、排序与分页断言。SQS 和容器注释改述行为。SQLite 适配说明保留原依赖、修订及版本，原参照为固定 Rust 框架的 rusqlite 0.43.0。
- P2。移植来源分别采用原记录的 v0.1.3、跨度修订 `fd92a5b7` 和 v0.3.0。数据库绑定宏原注释未列版本，查引入提交 `f22baccc9` 时的固定基线为 `7837d40d8`。不将旧移植统一归为最新版。
- 品牌文件名 8 → 0，正文 151 → 108。净减少 43 行，包括原 42 行来源说明改由 8 行索引来源和随包版权承担，另减少 3 行导航注释、2 行 Cargo 入口和 4 行测试说明或样本。外部变量、前端依赖、对照夹具和原始许可未改名。
- 检查脚本核对索引、包内路径、提交短号与完整地址、双向引用和固定 MIT 全文。正文比较仅统一换行及首尾空白。12 个 Python 回归覆盖缺失、越界、重复、残缺许可、错误提交与有效直接引用等。使用 `cargo package --list --locked` 的实际文件清单调用同一核验逻辑，框架和宏包均通过。只核对分发清单，不发布包。
- 三语文档站 `npm run build` 通过 3 项脚本测试、每语 117 个导航章节和 119 个 Markdown 文件的内容检查及静态渲染，保留已有大分块提示。
- 在 macOS、Rust 1.100.0 的隔离源码中通过构建守卫复验。新测试目标的 `upstream_application_and_routes` 通过 1 项，`cargo test --locked -p openrust-framework --test unit` 分别用 `contextual::` 和 `extensions::` 过滤，通过 12 和 17 项。经 `tests/mysql_acceptance.py` 提供 MySQL 8.4 一次性实例，以 `TEST_SEARCH_MYSQL_URL=$TEST_MYSQL_URL`、`REQUIRE_SEARCH_MYSQL=1` 运行 `cargo test --locked -p openrust-framework --test search mysql_indexes_queries_pages_updates_and_deletes_searchable_rows -- --exact`，通过 1 项。未使用现有业务数据库。
- `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。并行编译期间空间接近停线，暂停本工作流，在持锁释放本批增量产物后仅对框架测试、搜索和严格检查设置 `CARGO_INCREMENTAL=0`，未改项目设置。宏包补充本项目仓库地址后，两份 Cargo 清单复验通过。提交前主分支并入 `4472e44b7`，仅涉及默认调度示例，叠加到隔离源码后再次通过全仓严格 Clippy 与固定消费者。共享工作区另通过品牌检查、12 个脚本回归及三语内容检查。未运行全部功能组合、真实外部云服务或 Windows 测试。

## 第三轮开发者文案和测试输入

基线 `2b123d660`，macOS、Rust 1.100.0，使用构建守卫及隔离源码。品牌路径保持 0 个，保留行由 108 减至 96。两处框架 README 内部链接改为面向使用者的入口，三语 Fortify 和 Precognition 删去 6 处重复包名，保留导入语句及客户端版本。两个集成测试各自声明一次平台键，减少 4 处重复，仍独立于生产常量。数据库章节链接到请求章节的托管平台和可信代理限制。未改运行时代码、第三方包、许可证或外部字段。

- 品牌扫描与 12 项检查脚本回归通过。三语文档站 `npm run build` 通过，仍有已有的大分块提示。浏览器脚本 `check_fortify.mjs` 首次因预期 11 个章节失败，基线三语正文均已有 14 个章节。改为严格核对 14 个章节及 Passkeys 和三个事务章节的顺序与锚点，保留原有内容、链接和页面错误检查。与 `check_precognition.mjs` 一起通过三语及 `/`、`/docs/` 两种部署路径。另核对 README 的 12 个链接、三语渲染后的客户端导入、版本、托管变量及跨页锚点。
- `cargo test --locked -p openrust --test trusted_proxies` 通过 11 项。框架 `config_section_replacement` 的 URL 解析和 SQLite HTTP／Artisan 测试通过。复用首轮 MySQL 8.4 与 PostgreSQL 18 独立夹具，强制执行 `typed_database_cloud_url_authenticates_over_http`，两种数据库均通过。未使用真实云平台或用户数据库。
- `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。受并行构建的磁盘压力影响，仅本轮 Rust 测试与 Clippy 使用 `CARGO_INCREMENTAL=0`。

## 第四轮支持说明、示例和检查规则

基线 `4e2ec6ef5`，macOS、Rust 1.100.0。用构建守卫在独占源码快照中验证，排除并行的安装管理与队列修改。未修改运行时代码。核对改动的 102 个三语 Markdown 文件，标题与围栏代码块保持不变。

- P0 修正每语 14 页的通用安装提示。区分编程助手、可选 AI SDK 和已连接客户端上的 MCP 工具，说明启动回调配置准备与异步服务启动的先后。修正分组翻译、缓存首项写入、迁移、Faker 等残句。三语的 SDK、MCP 和配置说明依据现有源码核对，未调用付费服务。
- P1 两份 Inertia README 将来源链接并入原包名，保留版本、许可证、仓库与安全报告入口。控制台测试共用结果初始化，保留上游字段及原始对照数据。MySQL 搜索与字符串转换样本同步替换输入及期望值，保持搜索、排序、分页、更新、删除及字符边界断言。
- P2 运行 `python3 -B .agents/project/tools/test_check_branding.py` 通过 15 项。来源变体同时检查路径和正文，文档与样本规则按用途检查已识别的过时声明及机械替换，不能自动判定所有语义。首次扫描进一步发现缓存助手残句和字符串样本，修正后隔离快照与工作区均为 0 个来源品牌路径、93 行登记内容，原许可校验保持启用。
- 文档站在 `docs/` 运行 `npm ci`、`npm run build`、`node tests/check_browser.mjs` 和 `node tests/check_scope.mjs`。3 项脚本测试、每语 117 个导航章节和 119 份 Markdown 通过。Chromium 在根路径与 `/docs/` 完成三语桌面及移动检查，逐页渲染导航，每语 21 页支持说明，每种挂载核对 6699 个章节锚点链接。仍有原有的前端分块大小提示。
- `cargo test --locked -p openrust-framework --test strings --test console_error_style` 分别通过 9 项和 7 项，另有 7 个由父测试调度的驱动入口标记为忽略。通过 `tests/mysql_acceptance.py` 隔离 MySQL 8.4.13，将 `TEST_SEARCH_MYSQL_URL` 指向夹具并设置 `REQUIRE_SEARCH_MYSQL=1`，执行框架 `search` 的 `mysql_indexes_queries_pages_updates_and_deletes_searchable_rows` 精确测试通过。未使用用户库，未扩展到其他数据库或 Windows。
- `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。首次检查后追加字符串样本复验期间触及 32 GB 停线，构建守卫持锁回收 29,046,677,504 字节后，从隔离源码重跑格式、上述 Rust 测试及全仓严格 Clippy。未运行整个工作区的全部测试。

## 第五轮托管平台说明、集成指引与邮件样本

基线 `4a895d010`，在 macOS、Rust 1.100.0 的隔离源码快照中经构建守卫验收。三语共 42 页调整托管平台、部署及集成文案。数据库章节通过原有链接引用托管平台变量，继续说明凭据中 `+` 和 `%2B` 的处理。十二个集成章节按各自用途给出操作说明。三语标题、锚点和链接目标保持原样。

- 品牌检查及 16 项回归通过，保留清单从 93 行减至 90 行，品牌文件名仍为 0。新增规则识别重复的通用安装提示和测试中的邮件品牌主题。运行时回退值、版权、许可、来源和外部契约保持原样。
- 邮件 Rust 测试和 SMTP 验收共修改 12 处主题及对应断言。框架 `mail_notifications` 测试报告 32 项通过、3 项标为忽略，未配置部分外部服务分支。使用构建得到的测试程序执行 `tests/smtp_acceptance.py`，隔离 Mailpit 通过 12 个 SMTP 场景。STARTTLS 和 SMTPS 的原始收件主题均为 `Order receipt`，认证、证书和收件人拒绝路径通过。未发送外部邮件。
- `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。未运行全仓全部测试，也未连接真实托管平台。
- `npm run build`、`node tests/check_browser.mjs` 和 `node tests/check_scope.mjs` 通过。根路径与 `/docs/` 均验证三语桌面和移动视图，每种挂载核对 6699 个章节锚点链接。逐语确认渲染后的数据库链接可跳转到包含 `LARAVEL_CLOUD=1` 的请求章节。构建保留原有分块大小提示。

## 第六轮固定上游复核与邮件验收

固定骨架为 `laravel/rust@fbfe53349`，框架为 `laravel/rust-framework@e67594d1f`。先前在本轮工作区试行了投递时重新读取 `app.name`、统一空白回退和 GitHub 非法请求头回退。方案实现先于上游核对，未遵循项目的先核对再选型规则。复核后撤回试行改动。

- [骨架环境模板](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/.env.example) 默认使用 `MAIL_FROM_ADDRESS=hello@example.com`、`MAIL_FROM_NAME="${APP_NAME}"` 和日志传输。[框架邮件配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/mail.rs) 在读取配置时按 `MAIL_FROM_NAME`、`APP_NAME`、默认应用名的顺序确定显示名。发送时仅在邮件未显式指定发件人时使用该配置。模板保留显示名表达式，默认地址改回上游值。应用与框架共用发件人解析，按上游规则去掉成对引号，将空串和空值字面量视为未配置。消息组装仍使用启动阶段确定的发件人。
- [上游邮件视图](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/resources/views/mail/message.html) 使用应用名称渲染页眉页脚。OpenRust 既有通知署名和 Markdown 渲染保持原样。[上游 GitHub 驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/auth/social/providers.rs) 使用应用名称，空串时使用框架客户端标识。OpenRust 保留自己的标识，Socialite 保留独立标识。OpenRust 通用 `with_user_agent` 仍有既有的首尾 ASCII 字符处理差异，本次未改通用客户端。
- 侧对话历史复核覆盖控制台重构 `918dcb312`、品牌与托管开关 `3754e9efd`，以及后续来源、样本和文档清理提交。控制台的命令和调度入口采用注册属性，但 `4472e44b7` 停用了固定骨架默认每小时运行的 `inspire`。托管开关同时影响代理信任和数据库 URL，属于运行行为变更。品牌清单通过不能证明其启动错误时点与固定版一致。后续两轮去品牌化没有新增框架运行逻辑。本次未合入旧批次的调度、托管环境或邮件模块 API 全量对齐。
- 实测基线 `81f2088bf`，macOS、Rust 1.100.0。邮件测试 33 项通过，3 个夹具入口标记忽略。Mailpit 隔离验收 14 个场景通过，核对实际收件中的应用名、`MAIL_FROM_NAME` 和邮件显式发件人，以及认证、证书和拒收路径。内置 GitHub 经回环 HTTP 完成授权回调，确认已配置名称、空串和缺键时用户资料及邮箱请求实际发送的标识。Socialite 的 8 项 GitHub 回归通过。未向外部邮箱或 GitHub 生产 API 发请求。
- 品牌检查的 16 项回归通过，仍保留 90 行。三语文档构建、桌面及移动浏览和全导航检查通过，根路径与 `/docs/` 各核对 6699 个章节锚点链接。
- `cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。严格检查发现测试的多余借用，修正后复跑内置 GitHub 用例通过。磁盘停线中断的严格检查在守卫完成清理后从隔离源码重跑通过。

## 第七轮固定版纠偏

基于 `fa48483ff`，核对固定骨架 `fbfe53349` 与固定框架 `e67594d1f`。只处理本对话涉及的控制台和托管环境偏差，邮件保留第六轮已验收的上游做法。

- 固定骨架的 [inspire 命令](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/src/console/inspire.rs) 是注入 `Inspiring` 的无返回值异步函数，输出一行原始引语。[调度定义](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/src/console/mod.rs) 默认每小时运行。恢复命令签名、输出和默认调度，保持工程现有的 `app/console/commands` 目录及注册机制。框架 `Inspiring` 使用固定版引语集合和随机索引实现，保留历史 PHP 来源许可及新增的固定版来源引用。
- 固定框架在[配置装配](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs)阶段解析平台开关，代理装配使用已解析的 `app.laravel_cloud`，未显式指定代理时才信任直连负载均衡器。[默认主机校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/hosts.rs) 独立于该开关。将原有环境布尔解析提前到配置装配，HTTP 读取配置值，删去托管模式允许未匹配直接主机名的分支。保留显式主机与代理策略、默认连接凭据的已有解析及配置缓存机制。新增用于对齐的配置键纳入品牌保留清单。
- API 与调用方核查覆盖命令属性、`Inject<Inspiring>`、`#[schedule::tasks]` 与 `Schedule`，以及 HTTP 代理和有效主机检查。没有将现有项目目录、安装器、其他代理配置 API 或全仓上游差异列为本批完成。
- macOS、Rust 1.100.0。构建守卫隔离源码实测 `console`（9）、`feature`（15）、`trusted_proxies`（12）、`config_section_replacement`（6），共 42 项通过。实际 Artisan 命令验证只有一条每小时任务，强制 ANSI 时引语仍为一行无样式文本。HTTP 覆盖非法托管值在构造阶段报错、有效主机及代理优先级。用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 建立独立 MySQL 8.4.13 与 PostgreSQL 18.7 夹具，设置 `REQUIRE_DATABASE_CLOUD=1` 并使用带唯一临时凭据的 `TEST_DATABASE_CLOUD_URL`，实测 `typed_database_cloud_url_authenticates_over_http` 两种数据库均通过。未连接真实托管平台。
- 格式、全仓严格 Clippy、品牌检查及 16 项脚本回归通过。三语文档构建及桌面、移动浏览器通过，根路径与 `/docs/` 每处核对 6699 个章节锚点链接。新增固定上游配置键后保留 91 行来源与契约内容，品牌文件名仍为 0。

## 第八轮按截图恢复默认调度设置

按用户指定的应用骨架，`inspire` 用 `console.line` 直接输出引语。调度函数保留 `schedule` 参数和已注释的每小时示例，默认不登记该任务。只调整命令说明和默认调度设置，同步三语说明和回归。引语集合、第三方许可、托管环境、主机和代理规则保持原样。

在 `7cc966113` 的隔离快照实测应用集成测试 15 项通过。真实 Artisan 进程在启用和关闭 ANSI 时均只输出一行引语，默认调度清单不包含 `inspire`。截图版的品牌检查与三语文档内容检查通过。
Rust 格式检查和全仓严格 Clippy 在同一截图版本通过。

## 托管平台模式的配置名与优先级

以 `4a21124f1` 为基线。按用户指定用 `MANAGED_CLOUD` 和 `app.managed_cloud` 表达托管平台模式。保留固定版的平台注入变量 `LARAVEL_CLOUD`，只在主变量未设置时读取。显式 `0` 或空值关闭，已设置的非法值按实际键报错。HTTP 延用已解析配置和显式代理策略，数据库沿用原凭据解析规则。完整安装预检透传两个环境变量。配置缓存记录构建时的配置，变更后用 `config:cache` 重建并重启常驻进程。

- macOS 隔离源码经构建守卫运行 `cargo test --locked -p openrust -p openrust-framework --test config_cache --test trusted_proxies --test config_section_replacement`。配置缓存 4 项、代理 12 项、框架配置 6 项通过。真实 Artisan 进程验证 `config:cache`、`config:show app.managed_cloud` 和重建前后的值。HTTP 回归覆盖新旧值冲突、空值、非法值及显式代理策略。
- 经 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 启动 MySQL 8.4.13、PostgreSQL 18.7 独立实例。设置 `REQUIRE_DATABASE_CLOUD=1` 和临时凭据 URL，分别执行 `typed_database_cloud_url_authenticates_over_http`，默认和原生驱动均覆盖显式启用、显式关闭、平台变量回退及两者均未设置。启用时用含空格及加号的夹具凭据连接成功，关闭时该 URL 的凭据被拒绝。未访问用户数据库或真实托管平台。
- 三语文档站构建通过。各语种检查 117 个导航章节及 119 份 Markdown，保留已有的分块大小提示。品牌检查通过，品牌文件名为 0，正文保留 91 行，16 项检查脚本回归通过。
- 格式检查及全仓 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过，格式修正后复跑上述 22 项 Rust 测试及严格 Clippy 均通过。

## 退役托管平台变量回退

以 `29acc7eac` 为基线。按用户指定，托管平台模式只解析 `MANAGED_CLOUD`，未设置或显式为 `0` 时关闭。保留 `app.managed_cloud`、原布尔解析及缓存流程。固定 Laravel Rust v0.3.0 的平台变量契约与此前的回退行为记录在前文。完整安装预检同步移除旧变量，三语文档改用现行配置。

- macOS、Rust 1.100.0，使用隔离源码和构建守卫。以 `LARAVEL_CLOUD=1` 作为外部进程输入运行 `cargo test --locked -p openrust -p openrust-framework --test trusted_proxies --test config_cache --test config_section_replacement`。代理 12 项、配置缓存 4 项、框架配置 6 项通过。独立的真实 Artisan 和 HTTP 进程覆盖主变量未设置、`1`、`0` 三种情况，缓存值依次为 false、true、false。请求带不匹配的转发主机时，分别返回 200、400、200。
- 经 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 启动 MySQL 8.4.13、PostgreSQL 18.7 临时实例，使用独立库和包含空格及加号的凭据。保留进程中的旧变量并要求实库测试，`typed_database_cloud_url_authenticates_over_http` 在两库均通过。只开启主变量时认证成功，显式关闭和缺省时均拒绝该 URL 中未经转换的凭据。每库覆盖默认及显式原生驱动。未访问用户数据库或真实托管平台。
- 三语文档站构建、品牌检查及 16 项脚本回归通过。品牌保留清单删除七条已失效裁决，现余 84 行、0 个文件名。旧变量的文档和源码命中仅存在于项目历史验收记录。文档构建仍有原有分块大小提示。
- `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。

## 托管门面布尔解析与品牌样例复核

以 `e19dcc43a` 为基线。固定 Laravel Rust v0.3.0 的启动配置使用布尔字段，数据库也读取布尔值。本项目按已裁决的 `MANAGED_CLOUD` 配置名，将 `Cloud::hosted()` 接入 `Environment::managed_cloud()`。门面继续读取应用环境快照，后台 Provider 随同一布尔结果装配。队列驱动的独立判断和 `CloudResult<bool>` 保持原样，解析错误保留原始来源。启动仍只读取现行变量。

三语文件读取、HTTP 客户端、Blade、视图共享变量和属性转换示例改用职责明确的演示值。测试专用 MIME、证书主题和双因素发行方同步调整用例和对应断言。真实供应商包坐标、固定上游夹具、许可和品牌裁决清单保持原样。

| 默认值 | 核对结果 |
| --- | --- |
| 应用与骨架 | `.env.example` 保留 `APP_NAME=OpenRust`，未配置的根应用名称来自 Cargo 包名。Blade 和 Inertia 首页使用 `app.name`，缺失时保留原品牌回退。 |
| GitHub Socialite | 出站 User-Agent 使用非空 `app.name`，空值或缺失时沿用 `OpenRust`。保留网络请求的现有行为。 |
| 邮件与通知 | 发件人名称按 `MAIL_FROM_NAME`、`APP_NAME`、`OpenRust` 解析，默认地址仍为 `hello@example.com`。模板、通知署名保留各自的 `app.name` 回退。 |
| 健康页与日志 | HTML 健康页保留应用名和原回退，JSON 继续只输出状态。OpenTelemetry 默认服务名也保留应用名和原回退，照常用于已有监控。 |

- macOS 隔离源码用 `sqs,grpc,redis` 运行 12 个定向测试目标，共 111 项通过。托管门面与启动配置逐项对照 `1`、`true`、`on`、`YES`、`(true)`、`0`、`off`、空值和未设置，实测队列连接按同一结果装配。另验 Artisan 配置缓存、真实 HTTP 代理与健康页、GitHub 头部、邮件附件、Fortify 双因素和 gRPC 双向 TLS。4 个辅助入口带跳过标记，其中独立 SMTP 夹具未在本批运行。见 `target/tmp/cloud-hosted-neutral/rust.log`。
- 品牌检查与 16 项脚本回归通过，仍是 84 行来源及契约登记、0 个来源品牌文件名。三语文档站构建成功，核对 18 个生成页面。见 `target/tmp/cloud-hosted-neutral/branding-tests.log`、`target/tmp/cloud-hosted-docs/docs.log`。
- 隔离 Redis 8 三主节点通过 `sh tests/redis_cluster_tls.sh` 的两轮真实访问，覆盖不受信证书拒绝、可信证书及重定向，临时容器已回收。见 `target/tmp/cloud-hosted-neutral/redis-tls.log`。
- Rust 1.100.0 的全仓格式检查和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 均通过。首轮定向测试通过后，Clippy 阶段触及 32 GB 停线，构建守卫释放 57.12 GB，清理后在同一源码快照重跑全仓检查成功。见 `target/tmp/cloud-hosted-neutral/workspace-final.log`。
