# 00-03 Artisan 基线与发布目录

## 数据库客户端

2026-12-17 macOS 默认应用 `artisan list --format=json` 共 222 项，全部标记为已实现。根 `--test feature artisan_lists_supported` 与 `--test migrations artisan_db_selects` 验证帮助、PostgreSQL 直连与池端点、角色选择、口令不出现在参数中、客户端退出码 17、缺少客户端和 SQLite 文件不存在。工作区格式、严格 Clippy 和三语内容检查通过。

通过标准输入向实际客户端发送查询，SQLite 文件读取和错误退出码 1、PostgreSQL 18.7、MariaDB 11.8.10 与 MySQL 8.4.13 通过。后三库使用项目隔离数据库脚本。宿主机 `mysql` 为 MariaDB 兼容程序，拒绝 MySQL 的 TLS 参数。复测使用 MySQL 容器内的原生客户端，转发时校验映射端口并改为容器内 3306，密码经环境传入。该批未测原生 Windows 或 SQL Server。

<a id="sqlsrv-client"></a>

2026-12-25 开发基准 `4f307f7a6`。Laravel Rust v0.3.0 未定义 SQL Server 客户端，沿用固定 Laravel PHP 的 `db sqlsrv` 与 `sqlcmd` 入口。本地命令通过连接角色解析实际端点，启动 Go 版 `sqlcmd`，通过子进程环境传递密码并强制加密与证书校验。自定义 `ssl_ca` 及缺少 SQL 登录用户名时提前拒绝启动。Windows x64、Rust 1.99.0 经守卫运行 `cargo test --locked --offline -p openrust-framework --lib sql_server_client_command`，两项通过，覆盖默认写端点、IPv6 读端点、密码传递及拒绝分支。正式验收使用隔离 SQL Server 核对登录、输入输出、错误与平台行为。[固定 Rust 数据库文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/database.md) · [固定 PHP DbCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Console/DbCommand.php) · [sqlcmd 参数](https://learn.microsoft.com/en-us/sql/tools/sqlcmd/sqlcmd-utility)

2026-12-27 冻结候选的 Linux x86_64 轻量制品通过真实 Go 版 `sqlcmd`、IPv6 TLS、标准输入 SQL 与实际服务器回显。配置错误 CA 时证书验证拒绝连接。Windows x64 原生查询与迁移另通过三种 IPv6 配置。 [SQL Server 候选验收](../rel-v01-msrv.md#rel-v01-5af36abe7-sqlsrv-tls)

## 配置发布

2026-12-17 macOS 上运行框架 `test_app` 的 `artisan_publishes_registered_package_assets_and_migrations`，验证列出、未知名称拒绝、按名称发布、批量保留和显式覆盖，样式与迁移未被发布。`cargo test --locked -p openrust --features pulse --test pulse_configuration` 验证实际提供者、本地配置、二次发布及缓存。工作区格式与严格 Clippy 通过。

## 文档查询

2026-12-17 macOS 上 `cargo test --locked -p openrust --test feature -- artisan_docs artisan_completion artisan_lists_supported` 三项通过。逐项调用 `artisan docs` 检查每种语言 117 个导航目标，核对输出路径及本地文件，共 351 项。验证同一目标多次出现时去重、重名候选提示、缺少导航时的完整路径、语言与锚点。命令输出 GitHub 链接，未启动浏览器或请求远端页面。工作区格式、严格 Clippy 和三语内容检查通过。

## 频道生成器

2026-12-17 macOS 运行 `startup` 的 `artisan_generates_rust_types` 和框架 `broadcasting` 的 `typed_channel_routes_register`、`actual_channel_requests_use_guard` 通过。隔离副本编译实际生成的 `OrderChannel`，注册 `generated` 后核对 `channel:list`，携带 Cookie 和 CSRF 令牌向 `/broadcasting/auth` 发送 POST，身份 42、99 和访客均得到 403。已有授权规则的成功与拒绝分支通过。工作区格式与严格 Clippy 通过。

## 模型属性转换与作用域生成器

2026-12-17 macOS 上 `cargo test --locked -p openrust --test startup artisan_generates_rust_types` 通过，覆盖默认与仅写入转换、作用域目录回退和嵌套路径。独立 Rust 程序编译实际生成的 `Money`、`Token` 和 `Active`，验证缺失属性返回空值、整数读取和单列写入。工作区格式与严格 Clippy 通过。

## 异常生成器

2026-12-17 对照固定 PHP `ExceptionMakeCommand`，macOS 运行 `cargo test --locked -p openrust --test startup artisan_generates_rust_types` 通过。覆盖四种报告与渲染组合、嵌套路径、显式覆盖与重复失败。独立 Rust 消费者编译生成的 `Billing/PaymentFailed`，向 `Exceptions` 注册两个方法并检查错误消息和 `ReportDecision::Continue`。工作区格式与严格 Clippy 通过。

## 配置生成器

2026-12-17 macOS 上 `cargo test --locked -p openrust --test extension_configuration` 五项通过。实测 `config:make` 创建模块并注册，重复生成、保留字、非法路径、已有配置键和无法识别的加载器均失败且保留原配置。隔离消费者使用 `run_application` 编译生成的 `billing_rules` 配置并读取环境变量，`config:cache` 后 `config:show` 保留旧值，`config:clear` 后读取新值。JSON 列表、主命令与别名帮助、四种 Shell 补全、工作区格式和严格 Clippy、三语文档检查通过。

## 独立队列和会话迁移生成器

2026-12-17 在 macOS 通过构建守卫运行 `cargo test --locked -p openrust --test migrations -- artisan_generates_independent independent_table_migrations_rollback artisan_migrations_use_a_real_sqlite`。四个主命令与别名均能显示帮助。用别名生成四个迁移并以 `rustc` 编译，主命令再次运行返回 1 且保留原文件。默认应用的合并迁移也能阻止重复创建，注释里的示例不阻止生成。根应用 JSON 列表剩八项占位，Bash、Zsh、Fish 和 PowerShell 补全均包含四个主命令及其别名。

SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证默认应用迁移记录及独立迁移逐步回滚。后两库使用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 分别运行对应 `artisan_migrations_use_a_real_*_ledger` 和 `independent_table_migrations_rollback_only_their_own_tables`。独立测试使用带前缀的表，核对实际驱动，逐步检查四组五张表，批次表和明细表一起删除。工作区格式、严格 Clippy 及三语内容检查通过。

## 视图生成

2026-12-17 对照固定 [ViewMakeCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/ViewMakeCommand.php)，采用本仓视图查找器支持的 `blade.html` 和 `html` 后缀。macOS 通过构建守卫运行 `cargo test --locked -p openrust-framework --test routing_shortcuts` 三项通过。实测 `make:view` 生成嵌套页面、重复失败保留原文件、显式覆盖、非法路径和符号链接拒绝、发布及覆盖 `stubs/view.stub`，以及路由缓存前后的 HTTP 渲染。

## 会话清理与中间件生成

两条命令从占位进入正式注册。固定 Laravel PHP 的[会话清理命令](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Session/Console/SessionGarbageCollectCommand.php)委托已配置的会话处理器执行过期清理，[中间件生成器](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Routing/Console/MiddlewareMakeCommand.php)使用可覆盖的模板。生成结果遵循本项目的 Rust Middleware 接口，应用可按[Laravel Rust 中间件的注册方式](https://laravel.com/rust/docs/middleware)自行挂载。旧 OpenRust 未查到可复用的同名入口。

- `session:garbage-collect` 使用当前会话配置的有效期、连接、表或文件目录。Redis 等后端继续自行处理过期。自定义会话驱动的工厂需要 HTTP 请求，独立命令会对这类配置返回错误，避免误用同名内置存储。
- `make:middleware` 使用可通过 `stub:publish` 发布并自定义的模板，支持嵌套名称并登记 Rust 文件模块。默认保留现有源文件，`--force` 可替换目标文件，遇到同名自定义模块声明时报错。应用自行选择全局、路由组或单路由挂载。

2026-12-03 在 macOS arm64、Rust 1.95.0 上用隔离应用实测。Artisan 帮助、JSON 列表及退出码通过，应用 Artisan feature 测试 15 项通过，默认目录剩余 16 个占位。

| 验收项 | 结果 |
| --- | --- |
| 会话清理 | SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证已配置会话表仅删除过期记录，保留未过期记录及其他表，重跑删除数为零，缺表返回退出码 1。文件驱动和 `native` 别名保留未过期会话及无关文件。Redis、Cookie、array、null 返回明确的无需手动清理结果，未知驱动返回退出码 1。 |
| 生成及挂载 | 实测嵌套生成、模块声明、重复生成保护、`--force` 覆盖、补齐缺失声明、拒绝路径穿越及同名内联模块、发布和覆盖模板。将生成类型挂到隔离应用并编译。在同一 API 路由实测下游响应为 HTTP 200 且带中间件写入的响应头，拒绝分支直接返回 HTTP 403。 |
| 文档 | 英文、简体中文、繁体中文均已补充用法。内容检查、VitePress 构建、两种部署路径的桌面和移动浏览器检查、文档导航和新增锚点均通过。 |
| 静态检查 | 全仓格式检查、品牌检查和本批差异检查通过。严格 Clippy 仍在未改动的认证、容器发现、应用和验证模块报告 7 项错误。 |

## 应用摘要与数据库检查

`about`、`db:show`、`db:table` 从兼容占位进入实际命令注册。固定 Laravel Rust 使用 [Schema 检查接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/schema/inspect.rs)提供数据库元数据，固定 PHP 提供 [应用摘要](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/AboutCommand.php)、[数据库概要](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Console/ShowCommand.php)和[单表检查](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Console/TableCommand.php)。旧版未查到可直接复用的同名命令。

- `about` 从配置仓储读取固定字段，区分应用和框架版本，反映已加载的配置快照。命令本身不探测数据库或其他服务。
- `db:show` 复用连接和 Schema Builder，列出应用可见的表与视图。直接使用元数据，无需逐表查询数据行。
- `db:table` 延续 Schema API 的前缀和限定表名规则，读取列、索引和外键。缺表和连接错误走现有 Console 错误出口。
- 三条命令均支持 `--json`。数据库命令支持 `--database`。其余 18 个占位与现有别名保留待决。

2026-12-03 在 macOS arm64、Rust 1.95.0 上，以干净基线加本批改动构建并验收。

| 验收项 | 结果 |
| --- | --- |
| Artisan 命令目录 | 应用 feature 测试通过，实测 `list --format=json` 和三条命令的帮助。另通过 `./artisan` 验证 `about --json` 和两条数据库命令的帮助。三条命令均显示已实现，目录仍有 18 个占位。 |
| `about` | 文本及 JSON 均成功。在数据库不可达的设置下仍可读取配置。分别验证配置缓存前后、应用版本与框架版本，并检查输出未包含测试凭据。 |
| SQLite | 应用内置 SQLite 3.54.1。用独立文件验证表、视图、列、索引、外键，支持前缀与 `main` 限定名。错误返回 1，原文件字节不变，缺失的数据库文件未被创建。 |
| MySQL 和 PostgreSQL | 独立容器 MySQL 8.4.13、PostgreSQL 18.7 均通过。验证默认和指定连接、表与视图、列与索引和外键、逻辑表名与限定名、文本及 JSON 输出、缺表和连接名不存在时的退出码 1，以及原有数据保持原样。 |
| 文档 | 英文、简体中文、繁体中文已同步。VitePress 构建通过，浏览器在 `/` 和 `/docs/` 下检查三语桌面、移动版及导航页面通过。 |
| 静态检查 | 本批 Rust 文件格式、品牌检查和差异检查通过。全仓格式检查仍报告 35 个其他文件。严格 Clippy 在未改动的认证、容器发现、应用和验证模块报告 7 项错误。 |

本轮覆盖以上三种数据库及 macOS Artisan 入口。Linux、原生 Windows 和其他数据库驱动留待相应验收。

## 历史占位命令裁决

Linux x86_64 Docker 运行器从 `f790f5dde` 使用 Rust 1.99.0 和锁定依赖构建默认应用。通过实际程序的 `artisan list --format=json` 核对 222 个注册命令均已实现，逐项运行 21 个历史占位命令的 `artisan help` 均成功。默认注册表未加载 Pail、Tinker 和 AI 生成器命令。测试与日志位于 `target/tmp/rel-v01-full-f790f5dde/（probe-artisan-catalog.py、artisan-catalog.log）`。

Windows x64 通过守卫 `rel-win-artisan-completion` 使用 `c4e8a82c3` 的原生独立制品生成 PowerShell 补全脚本。加载脚本后，`TabExpansion2` 为 `./artisan.bat route:l` 返回 `route:list`，为 `./artisan.bat route:list --ex` 返回 `--except-vendor`。日志 `target/tmp/rel-win-x64-05a6858e4/artisan-completion.log`。

2026-12-17 `model:show` 通过 `cargo test --locked -p openrust-framework --test model_show`，覆盖嵌套模型的具名关系和未配置连接的传统字段模型。根 `--test feature` 的模型检查、补全与列表三项通过，独立 `artisan model:show User` 核对表名、主键、字段、隐藏属性与转换。注册仅包含模型块和声明式模型。工作区全目标严格 Clippy、格式与三语内容检查通过。

2026-12-17 `db:monitor` 对照 [Laravel MonitorCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Console/MonitorCommand.php)。`cargo test --locked -p openrust-framework --test database_monitor` 通过 SQLite 与无效参数拒绝测试。分别用 `tests/mysql_acceptance.py`、同脚本 `--mariadb` 和 `tests/postgres_acceptance.py` 执行测试程序的 `--ignored`，在 MySQL 8.4.13、MariaDB 11.8.10、PostgreSQL 18.7 通过默认连接采样、无阈值不告警、重复连接只派发一次 DatabaseBusy 和事件载荷核对。SQL Server 查询未实测。

2026-12-17 `completion` 从 Artisan 注册表生成静态脚本。macOS 默认应用经构建守卫运行 `cargo test --locked -p openrust --test feature -- artisan_completion_uses_the_active_registry artisan_lists_supported_commands_and_retained_placeholders` 两项通过。Bash 3.2 检查拆分冒号后的 COMPREPLY，Zsh 加载后捕获传给 compadd 的候选，Debian 容器内 Fish 使用 `complete -C`，PowerShell 使用 `TabExpansion2`，均验证 `route:list` 和 `--except-vendor`。PowerShell 使用 Linux 可执行入口，未在原生 Windows 上验证批处理入口。格式、工作区全目标严格 Clippy 与三语内容检查通过。

本节记录初次清理后的 21 项兼容占位及其来源。按[固定 Laravel Rust 框架与骨架](../../plans/laravel-rebuild-baseline.md#laravel-rust-主基线)核对，固定 Rust 基线未提供同名命令。核对源码为 [Laravel PHP v13.40.0](https://github.com/laravel/framework/tree/1449bf241017087fbd38c118ecaabef3f6797fdc)。`completion` 由 Laravel 的 Symfony Console 基类注册，见 [Symfony Console 默认命令](https://github.com/symfony/console/blob/7.4/Application.php)。

| 命令 | 保留依据与 Rust 侧对应 |
| --- | --- |
| `about` | PHP 应用与环境摘要。Rust 可从配置与应用读取所需信息。 |
| `completion` | Symfony Console 的 Shell 补全入口。固定 Rust 应用未提供对应命令。 |
| `db` | PHP 通过命令打开数据库客户端。Rust 可直接使用数据库驱动对应的客户端。 |
| `db:monitor` | PHP 数据库连接量检查。固定 Rust 应用未提供对应 CLI。 |
| `db:show` | PHP 数据库概要。Rust 的 Schema 检查 API 可列出表。 |
| `db:table` | PHP 表概要。Rust 的 Schema 检查 API 可读取列与索引。 |
| `docs` | PHP 文档快捷入口。Rust 官方文档可直接查阅。 |
| `config:publish` | PHP 框架配置发布。Rust 包通过代码声明配置，OpenRust 现有 `vendor:publish` 继续提供套件发布。 |
| `make:cast` | PHP 模型属性转换生成器。Rust 模型使用类型与转换实现。 |
| `make:channel` | PHP 广播频道生成器。Rust 直接声明频道及其处理器。 |
| `make:config` | PHP 配置文件生成器。Rust 直接编写配置段。别名 `config:make` 保留。 |
| `make:exception` | PHP 异常类型生成器。Rust 直接定义错误类型。 |
| `make:middleware` | PHP 中间件生成器。Rust 直接定义和注册中间件。 |
| `make:queue-batches-table` | PHP 批作业迁移生成器。Rust 提供通用 `make:migration`，保留 `queue:batches-table`。 |
| `make:queue-failed-table` | PHP 失败作业迁移生成器。Rust 提供通用 `make:migration`，保留 `queue:failed-table`。 |
| `make:queue-table` | PHP 作业表迁移生成器。Rust 提供通用 `make:migration`，保留 `queue:table`。 |
| `make:scope` | PHP 模型作用域生成器。Rust 直接声明查询约束。 |
| `make:session-table` | PHP 会话表迁移生成器。Rust 提供通用 `make:migration`，保留 `session:table`。 |
| `make:view` | PHP 视图文件生成器。Rust 直接编写模板。 |
| `model:show` | PHP 模型概要。Rust 以类型化定义和 Schema API 核对模型及列。 |
| `session:garbage-collect` | PHP 手动会话清理。Rust 的 Session 中间件按配置概率触发过期清理。 |

从默认表移除起初由旧参考引入的 `build`、`jwt:secret`、`make:agent`、`make:filter`、`make:package`、`make:tool`、`package:install`、`package:uninstall` 八个占位。构建使用 Cargo。AI 扩展自己的 `make:agent` 与 `make:tool` 仍由该扩展注册。Pail、Tinker 仅在对应 feature 启用时注册实际命令。默认列表与帮助均不提供这两个入口。

以 `cff76f948` 的隔离源码叠加本批改动，在 macOS ARM64、Rust 1.95.0 运行 `cargo run --offline --locked --bin main -- artisan list --format=json`，确认默认列表保留上表 21 个占位及 5 个别名，八个旧占位和未启用的 Pail、Tinker 均未列出。默认应用的进程回归 `cargo test --offline --locked --test feature artisan_lists_supported_commands_and_retained_placeholders` 通过，含已移除命令、可选命令及保留占位的帮助。首次组合构建因 32 GB 磁盘停线中断。空间恢复后，用独占构建目录运行同一测试并加 `--features pail,tinker,ai`，回归通过。最终二进制实际输出的列表和命令帮助确认 Pail、Tinker、`make:agent`、`make:tool` 均可用，六个无扩展实现的旧名称仍缺席，兼容占位与别名数量保持 21 和 5。默认与组合的原始列表分别为 `final-default-list.json` 和 `final-extensions-list.json`，组合重跑记录为 `final-feature-retry.log`。

三语内容、站点构建、两个挂载路径的 12 个浏览器组合和全部导航页通过，改动范围格式与 Git 差异检查通过。全仓格式仍报告 35 个与基线一致的文件，严格 Clippy 报告未修改文件的 7 条诊断。日志位于 `target/tmp/artisan-planned-catalog/`。

## 初始交付记录

本批复现脚本、清单和结果可在 Git 提交 `67d28aab` 的 `.agents/project/audits/00-03/` 下查阅。复现命令使用独立的历史检出。

2026-11-11 按本单元条件验收通过。代码基线为 `197e7a0e`，依赖 00-01 和 00-02 候选。未暂存、提交或推送。

## 对照与实现

- [固定 Laravel artisan 入口](https://github.com/laravel/laravel/blob/06d016a364a37430eec9cbc52209adce3d7667ce/artisan)调用 Application::handleCommand 并退出。[固定 Application::handleCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Application.php)依次调用 Console Kernel handle、terminate 并返回状态。当前 OpenRust 保留同名职责和顺序。
- [固定 console.php](https://github.com/laravel/laravel/blob/06d016a364a37430eec9cbc52209adce3d7667ce/routes/console.php)通过 Artisan 门面注册 inspire 并设置 purpose。现有 console.rs 保留同样结构，Rust 用 register() 和 Result 装配。
- OpenRust 保留已确认的单二进制入口，由框架分流 HTTP/Artisan，应用 main.rs 只负责 Tokio 与 bootstrap 接线。
- 核对旧版 `6d1a8192:tools/cli/tests/unit/artisan_entry.rs`。提取参数原样传递、空格及 Unicode 路径、工作目录、exec 同进程和退出码回归思路；未带回旧版部署分流和品牌环境变量。
- 文档对应固定 `960eedf0911155ad16326ade49c0ea5d18eda0b8` 的 artisan#introduction、artisan#registering-commands 与 deployment。

本批不改动入口实现。补充 Unix 脚本回归，纳入已有 7 项 CLI 进程回归；补齐三语源码/发布入口及部署说明。

## 差异与边界

PHP 的独立 HTTP 和 Artisan 入口在 Rust 中共享 main 二进制；源码脚本负责调用 Cargo，独立发布运行 main artisan，不携带 Cargo。无模式参数启动 HTTP，artisan 模式执行命令，其他模式返回外层用法与退出码 2。Artisan 参数或分派失败返回 1，成功返回 0。

命令清单中的 Planned 与 implemented 字段为骨架状态说明，不能视为对应命令已实现。帮助排版使用 Rust Clap，非 Symfony 控制台的逐字输出；完整命令 I/O 与本地化归入 06-08。Windows artisan.bat 仅保留既有静态审查，未做 Windows 实机验收。未将可选安装器、gRPC 或广播接线纳入最小候选。

## 文件范围与复现

本批 8 文件 tree（`changed-tree.txt`）包含 2 个回归入口与三语的 artisan/deployment 共 6 页。加上前序必要运行配套，共 415 个候选文件（`commit-tree.txt`）。清单（`commit-files.txt`）、校验值（`candidate-sha256.json`）及下文固定提交保留可复现边界，当时工作区其他 WIP 未被移除。候选的 Artisan 页面排除了可选路由安装器段落，当时工作区保留该段。临时排除补丁已清理，见[清理复核](../worktree-inventory.md#历史补丁清理)。

```sh
git worktree add --detach /tmp/openrust-00-03-evidence 67d28aab1629ffc7364f0a8f8ebbe018cf14eecc
python3 /tmp/openrust-00-03-evidence/.agents/project/audits/00-03/prepare_candidate.py /tmp/openrust-00-03-review
cd /tmp/openrust-00-03-review
cargo +1.94.0 fmt --all --check
cargo +1.94.0 test --workspace --locked --offline
cargo +1.94.0 clippy --workspace --all-targets --locked --offline -- -D warnings
cargo +1.94.0 build --locked --offline --release --features standalone
```

另一副本重新构造后，415 个选定文件 SHA-256 一致。macOS ARM64、Rust 1.94.0 下隔离 24 项测试、格式检查、严格 Clippy 和 release 构建通过。工作区 43 项测试与严格 Clippy 通过。

在根目录运行真实进程验收：

```sh
python3 /tmp/openrust-00-03-evidence/.agents/project/audits/00-03/verify_runtime.py /tmp/openrust-00-03-review
```

40 次进程结果（`runtime-results.json`）全部满足预期状态，覆盖源码版、异地发布版、无命令等同 list、两种 help、inspire 普通/ANSI、文本/JSON/XML/Markdown 列表、未知命令、非法选项和参数、Planned 拒绝、错误模式先于应用创建、源码脚本与 Cargo 入口。HTTP 端口无效时仍可执行 Artisan。发布二进制位于包含空格的目录，从外部工作目录启动。

三语文档构建与根路径、/docs/、三语桌面及移动的 12 项浏览器检查通过。HTTP 与磁盘的真实请求沿用前序 00-02 的 58 项验收，本批没有修改运行框架。

目录清单复核补充：另有 1 个必要删除路径（`deleted-files.txt`），即 `bootstrap/cache/.gitignore`。构造工具显式移除基线归档中的该文件及空目录；先前运行验收时文件仍在副本中，但不参与编译或启动。选定文件内容及 SHA-256 未变，删除后重新构造核对通过。

## 本地提交

按用户 2026-11-11 新授权，已提交本地 Git：`29f18d628d38b0a2aa6d282632180c9d3c0a2e8c`。本地提交范围为 8 个变更路径；前述“未提交”描述为验收完成时的历史状态。未推送。工作区中候选排除的其他模块内容保留。

## 2026-11-12 遗漏回归补交

并行应用 Facade 隔离、注册错误传播、CLI 与程序化命令参数一致，3 项。 与同文件其他单元按测试项拆分。隔离副本用 Rust 1.94.0 锁定离线运行当前分块测试及严格 Clippy，均通过。三语正文沿用原提交。

## Provider 注册与 stub 发布的整合回归

- 在 `59d12d0ea` 的干净归档复验。固定 Laravel 的 `make:provider` 生成服务提供者后追加到 bootstrap 注册文件，`stub:publish` 按其模板清单发布并支持 `--existing`、`--force`。OpenRust 延续旧版生成后更新编译模块与注册列表的方式，沿用现有源码锁和替换机制，补齐标准 Provider 列表的单行形式。保留现有顺序，自定义布局无法识别时提示手动注册。 [固定 Laravel ProviderMakeCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/ProviderMakeCommand.php#L39) · [固定 Laravel StubPublishCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/StubPublishCommand.php#L31)
- 启动集成测试 26 项通过。两个实际进程并发生成同名 Provider 时仅一个成功，注册顺序、重试补注册及自定义 stub 均通过。并发发布的文件名和内容与独立发布的 32 个模板比对，保留用户文件的检查通过。强制重发后所有文件与独立发布字节一致。
- 在隔离源码中以 `./artisan make:provider Reports/ReportServiceProvider` 生成 Provider，重新编译成功。临时在生成的 `boot` 钩子输出标记，独立 `./artisan inspire` 和运行中的 HTTP 服务均执行了该钩子，`GET /up` 返回 200，服务收到 SIGINT 后退出 0。
- Rust 1.94.0 全仓格式和严格 Clippy、三语站点构建、12 项通用及 6 项 Provider 文档浏览器检查通过。整仓测试剩余的事件替身回滚断言单独跟踪。临时编译和站点产物已回收，项目卷可用空间净增 7.90 GB（7.35 GiB），清理后为 100.52 GB（93.61 GiB），提交前周额度剩余 37%。日志在 `/private/tmp/openrust-artisan-generators.z0sp1W8I`。

## Windows ARM64 源码启动器复验

从质检快照 `baac80470` 的干净归档，用此前 Sanctum 的 CMD 和 PowerShell 验收方式复查。含空格的应用目录之外启动 `artisan.bat`，CMD 的 `inspire`、PowerShell 的 `help inspire --format=json` 退出 0。未知命令和无效格式返回 1。已有可执行文件继续支持独立的 `main.exe artisan` 入口。 [原安装验收](../sanctum-03/README.md) · [发布复验](../08-04/README.md#windows-arm64-文件锁与-artisan-源码入口复验) · [固定 Laravel Artisan](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/artisan.md#introduction)
