# LR-01 P2 macOS 默认骨架验收

## 注册器迁移与测试库构建标识 {#rel-v01-registrar-migrations}

依据固定版[迁移组](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/migrations.rs)及[扩展注册器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/container/registrar.rs)，用 `db::Migrations::add` 组合编译期切片并交给 `Registrar::migrations`。`application_resolve` 中普通扩展与应用同名时，启动和 `migrate --force` 均保留迁移名及 Provider 来源，命令返回 1。该检查发生在连接数据库前。

`database_migrations` 新回归对照 `Migrator::application_entries`。可发布包声明允许覆盖时，按包路径只执行已编译的同名应用迁移，原包表未出现。`migrate:status` 区分待运行的应用迁移与第一批已运行的覆盖项。随后连续执行两次迁移仍只有两行，按批次及别名回滚后对应表消失、账本为空。仅在夹具表全部不存在时开始。

`testing_{sqlite,mysql,postgres}_slots` 原有复用和重建用例继续使用同一测试库，从 Builder 改为注册器后保持构建标识，填充次数不增加。只改变注册器迁移的构建标识后增加一次，再次启动保持不变。SQLite 计数为 5、6、6，MySQL 和 PostgreSQL 均为 3、4、4。`migration-final-build.log` 编译五个测试目标，`migration-final-execute.log` 七阶段通过，SQLite 及一次性 Docker MySQL 8.4.13、PostgreSQL 18.7，外库由仓库夹具要求实际连接。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`migration-resolve-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 扩展路由与中间件的冷启动和缓存装配 {#rel-v01-registrar-http}

对照固定 Laravel Rust 的 [Registrar](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/container/registrar.rs)、[应用装配](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs) 与 [路由文件](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/routing/files.rs)。既有 main 上 `with_middleware` 在同步构造时写入共用栈，后执行的扩展会重新加回应用移除的项。`registrar-http-all.log` 复现命令缺失和 403。仅修复命令、频道时 `registrar-command-all.log` 显示命令和授权路由已恢复，真实 `/v3/one` 仍为 403。

保留非 Send 回调在构造线程只执行一次。复用中间件的编辑记录，装配时先应用扩展，再回放应用的全局及 Web/API 栈、分组、别名、位置与优先级声明。回调执行时无法枚举稍后注册的成员。`routing().commands` 和 `channels` 是本仓兼容入口，沿用单文件设置语义，应用显式配置优先，纯命令模式在跳过 HTTP 路由前选择命令。独立扩展命令沿用 `registrar.commands()`。三语中间件与路由章节同步说明。

`health_routing` 新增四项。两个扩展在 API 上声明路由，应用覆盖前缀和探活路径，提前创建的内核在首次启动与新应用读取 `route:cache` 后都经 TCP 核对执行顺序、别名覆盖、移除全局和 API 拒绝项、静态资源、旧地址 404、探活旁路。另验最后扩展默认值、同路径冲突拒绝、`route:list --json`、广播授权入口存在、扩展命令、应用覆盖与纯命令模式。`registrar-probe-all.log` 定向 9 项通过。

扩围首轮 `registrar-check-all.log` 触及 32 GB 停线，各工作流停止后守卫在持锁清理中合计释放 33,320,738,816 字节，本工作流复核余量 74,092,404,736 字节。将隔离快照的 Rust 与正文基线更新为 `1dd407919`，复核改动文件一致。`registrar-repeat-all.log` 通过三语正文检查，每语种 122 个导航章节和 124 个 Markdown 文件。两个包的 26 个测试目标通过 187 项，忽略 2 个由父测试另起进程运行的入口。覆盖配置缓存、捕获 Rc 的同步构造、启动生命周期、注册器、Prelude、HTTP 及命令内核、应用路由、广播、资源、Locale 和中间件。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`registrar-fixed-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。首轮 Clippy 检出测试手动切前缀，改用 `strip_prefix`，`registrar-fixed-all.log` 复验 9 项通过。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## HTTP 请求中的静态命令与 Artisan 启动隔离 {#rel-v01-command-http-discovery}

`deferred_lifecycle` 的测试扩展在 Provider 注册阶段仅调用 `Registrar::commands().discover`。实际 TCP 请求在正常和延迟服务会启动失败的两个应用里都能读取静态命令名，延迟服务调用轨迹为空。`console_observation` 同时验证 HTTP 内核和直接启动都拒绝同一 crate 两条同名定义。

`console_artisan_starting` 首先读取清单，确认未触发启动监听器。最初把两个命令并发调用，首条失败时另一条已重试成功，无法观察失败瞬间。改为一次独立请求触发首次失败并核对 500、一次启动和动态定义不可见。随后两次并发调用均成功，动态命令和配置命令可见，启动次数保持为 2。正常路径只启动 1 次。

双参数回调读取最终语言配置，覆盖、去重和 `Commands::add` 见[发现顺序](#rel-v01-command-discovery-failure)，动态生成模板和结构体注入见[命令定义](#rel-v01-console-definition-scopes)。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`provider-suite-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。`provider-suite-all.log` 依次通过 13、18、4、5、2、7 项，3 个忽略入口由父用例启动。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 命令定义副本、嵌套调用及生成命令 {#rel-v01-console-definition-scopes}

`console_observation` 在启动后的应用作用域读取 `console::commands()`，修改副本未影响下次读取。手写 `console::Command` 从嵌套调用返回 23。外层结构体宏注入另一个应用，在那里程序名为 `app` 且看不到外层命令，返回后恢复 `artisan`。失败分支保留错误消息并返回 1。`Application::for_executable` 的命令内读取到 `report-tool`。动态命令仅在 Artisan 初始化后出现在清单中。

在守卫的可弃置目录中用实际主程序执行 `make:command`、`stub:publish` 及自定义模板。默认嵌套命令通过 crate 发现运行，覆盖 `console.rs.stub` 后生成的动态 `ArtisanCommand` 用 `with_artisan_commands` 注册，输出来自模板替换后的函数名并返回 17。直接选取缓存 rlib 的首次编译未能解析框架，改在隔离源码的框架包内用 Cargo 发现和执行临时测试，完成后删除临时测试与样例。

2027-01-02 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`console-suite-final.log` 全仓 880 个 Cargo 目标格式与严格 Clippy 通过。`console-clean-all.log` 的 `console_observation` 7 项、`console_artisan_nested_call` 5 项和 `console_artisan_exit_codes` 4 项通过，另有 2 个由父用例启动的夹具。`command-verified.log` 的 Cargo 生成消费者通过 1 项。清理前首次 Cargo 尝试因 32 GB 停线中断，守卫持锁释放 34,452,103,168 字节，核对残留后恢复。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 周期任务分组及 Artisan 非交互参数 {#rel-v01-ticks-global-options}

`task_api` 单独验证组内重名及抖动等于间隔。两个组各自有效，合并后在应用启动阶段因同名拒绝。注入缺失先通过组内校验，启动错误含任务与服务名称。零间隔也明确指向任务名。

`console` 对嵌套命令逐个验证 quiet、verbose 和 no-interaction 的 ID、长短选项与别名冲突，错误后同名父命令可以注册。另验两种重复命令别名。隔离临时目录设为生产模式，`migrate`、`db:seed`、`key:generate` 在真实应用进程分别执行前后置 `-n`，另由 `Artisan::call_named` 传入 `--no-interaction`。前两者返回 1 并写标准输出，已有密钥时后者返回 0 并写标准错误。均显示取消，环境文件保持原样，SQLite 文件未创建。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`eleven2-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`eleven2-all.log` 的 `console`、`task_api` 和 `console_artisan_call_arguments` 分别通过 13、6、3 项，1 个专用子进程入口忽略。未执行 Unix 专属进程用例。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## Artisan 发现顺序及失败缓存 {#rel-v01-command-discovery-failure}

对照[固定框架的命令发现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/console/src/console/mod.rs#L347)。应用 `console` 在 `app` 和当前测试 crate 两次发现之间显式注册 `OverrideQuote`，四种顺序实际执行 `inspire`。重复发现保留显式输出，另一 crate 首次发现则输出注入的引语。初版用帮助文字标点区分实现不足，已改为断言实际执行结果。

框架 `console_observation` 用两个宏函数声明同一个命令，启动返回 `CommandRegistrationFailed`，包含命令和两个函数名。动态注册先加可执行命令再加入重复长参数的 Clap 定义。同一内核连续处理两个入口均返回 1，诊断指向错误定义和冲突选项，回调只执行一次，未运行部分注册的命令。该结论限于当前内核。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`ten3-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`ten3-all.log` 的 `console` 11 项和 `console_observation` 5 项全部通过。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## Provider 注册、自动发现和显式事件监听器 {#rel-v01-registrar-typed-event-order}

`app::app_discovery_runs_between_providers_and_builder_hooks_once_per_application` 按默认 `app` crate 名启动两个应用。Provider 的 register 先通过 `Application::register_services` 和 `Registrar::events` 注册，再向当前 Dispatcher 注册。连续两次显式发现 app 后，Provider 在 boot 开头发出事件。容器中的记录依次为 registrar、provider register、discovered app 和两次按声明顺序调用的 `with_events`，自动监听器只出现一次。

消费启动记录后再请求 `/event-discovery`，顺序保持一致，并在最后多出 boot 中随后注册的监听器。第二个应用独立复现。队列监听器的事件与连接时机由[三库独立 Worker](../06-04/lr-04-workflows.md#rel-v01-queued-dispatch-commit)覆盖，另有 `typed_event_macro_discovers_crate_once_and_derives_dispatch` 和 `typed_event_queued_macro_discovers_and_runs_in_independent_worker` 的实际发现与队列执行记录。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`six-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`six-registrar.log` 和 `registrar-cargo.log` 分别由测试程序及 Cargo 执行同一项，均通过。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## Artisan 脚本信号与 Windows 控制台投递 {#windows-artisan-os-signals}

2027-01-01，Windows x64 MSVC，Rust 1.99.0，守卫 `rel-v01-api`，沿用[启动回归](#rel-v01-startup-callbacks-windows)的源码与锁文件。与 `1375e96de` 比较，本批命令入口及信号用例无源码差异。按固定框架 `e67594d1` 的 Console 入口与此前 `7837d40d8` 的 `console/signals.rs` 对照记录复验。

- `cargo test --locked --offline -p openrust --test application_prelude` 通过两项。验证脚本提示、重复 Interrupt 仅通知一次、克隆的 `trap_shutdown()` 句柄可等待且原句柄报告关停。
- `cargo test --locked --offline -p openrust-framework --test console_artisan_signals --test console_observation --test console_artisan_starting --test console_input_mutation --test console_artisan_nested_call -- --nocapture` 通过 17 项。四个标记 ignored 的子进程入口由父用例显式调用，未另计通过数。真实 CLI 和 HTTP 各在独立控制台发出 Ctrl+C 和 Ctrl+Break，验证嵌套监听、替换、退出及错误后的清理。另验断管、启动事件动态注册、注册失败重试、配置覆盖、输入编辑和嵌套输出。
- Unix SIGTERM、取消及恢复默认终止行为复用[macOS 实测](#2026-12-17-日志刷新与命令断管)。本次未在 Unix 运行。Windows 日志在 `target/tmp/lr06-view/continuation-prelude.log` 和 `continuation-signals.log`。

## Windows 默认应用启动与配置缓存联验 {#rel-v01-startup-callbacks-windows}

2027-01-01，Windows x64 MSVC，`9ef85a75a` 的应用和框架源码。按[固定基线](../../plans/laravel-rebuild-baseline.md)的框架 `e67594d1` 与骨架 `fbfe5334`，沿用[同步启动裁决](../rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth)。本轮 GitHub 原文访问受限，复用既有对照，未重新核对全部上游接口。

隔离源码 `target/tmp/lr06-view/src`，守卫 `rel-v01-api`。Rust 和 Cargo 1.99.0，锁文件 SHA-256 `1ef462d4fd246cdc3e8273878dfffe7d6fa00e939ae2974912184dd175477a9e`。执行 `cargo test --locked --offline -p openrust --test local_startup_callbacks --test config_cache --test deferred_lifecycle --test startup`，依次通过 3、7、18、27 项，零失败、零忽略、零过滤。日志为 `target/tmp/lr06-view/continuation-startup.log`。

- 同步认证、路由和中间件回调捕获 `Rc`，构造完成后换线程启动及执行 Artisan。Provider 配置错误提前中止。延迟工厂、环境选择和缓存值在独立进程核实。
- 验证缓存冻结、清除、自定义路径、损坏缓存保护和无效驱动拒绝发布。真实 HTTP 验证按需启动、跨应用隔离和失败脱敏。独立 Artisan 验证生成、命令退出码及错误传播。
- 只计默认预设的开发构建。完整预设与最终生产制品仍依赖 P0-00 的目标组合和 P0-08 的冻结提交。

## 2026-12-31 Windows 维护状态的并发更新 {#rel-v01-windows-maintenance-file}

Windows x64、Rust 1.99.0。在 `8f6709137` 基线，两个处于同一存储根的应用同时覆盖 `storage/framework/down`，其中一个 `activate` 返回 Windows `PermissionDenied`。32 组并发回归复现。原子文件操作探针也确认只提前关闭临时文件句柄仍会竞争。Windows 现在对暂时的拒绝访问或共享冲突在 100 毫秒内重试同一次原子替换，持续失败继续返回 I/O 错误，旧的完整状态留在原路径。 [原子移动接口](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw) · [Laravel 文件维护模式契约](https://laravel.com/php/docs/13.x/configuration#maintenance-mode)

原生守卫的 11 个定向 Cargo 测试目标直接通过 66 项，包含两个应用并发写入、占用文件时保留原状态、解除占用后再次更新、HTTP 与维护响应、预渲染及缓存驱动。另由独立子进程实际调用 `Application::handle_command`，跑 12 对同时执行的 Artisan `down`，各对均成功且只读到完整 502 或 503 状态。独立 `up` 清除了维护标记。工作区 879 个 Cargo 目标格式和全目标严格 Clippy 通过。

证据为 `target/tmp/lr06-contracts/maintenance-{baseline,strategies,artisan}.log` 与 `target/tmp/lr06-view/maintenance-{fixed-contracts,final-checks}.log`。已冻结制品保留原 SHA。含修复的 Windows 制品需重新冻结并复验。 [三语配置验收](../laravel-rust-navigation.md#lr06-configuration-and-handler-urls)

## 968058847 完整制品的启动错误传播 {#rel-v01-968058847-full-startup-classification}

用冻结候选的原生 Windows x64 完整 ZIP 和 Linux x86_64 完整 Release 镜像实测。两种制品在设备管理启用时拒绝不受支持的会话驱动，错误指出 `UserServiceProvider` 及原生数据库／Redis 会话要求。对显式关闭设备管理的应用，继续验证框架拒绝未知会话驱动和不合法的会话表名。其余拒绝覆盖未知广播队列连接、邮件传输、哈希驱动与 bcrypt 轮数。

每个平台以真实服务器、`route:list --json` 及 `config:cache` 各运行七条拒绝路径，共 42 次。均退出 1，标准输出为空，且未写配置快照。修正后同一安装成功缓存 `database` 驱动与 `main.test_sessions`，再从缓存读取命名首页。Windows 应用 PATH 只含 System32，Linux 夹具禁用网络。守卫 `rel-v01-full-startup` 两项用时 1.55 秒和 6.91 秒，退出 0。日志为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-full-startup-final.log`。 [轻量制品对照](#rel-v01-968058847-startup-classification)

## 968058847 轻量制品的启动错误传播 {#rel-v01-968058847-startup-classification}

原生 Windows x64 轻量程序和 Docker Desktop 的 Linux x86_64 轻量 OCI 都使用 Rust 1.99.0 构建。实际服务入口、`artisan route:list --json` 和 `artisan config:cache` 分别拒绝无效会话驱动、会话表名、广播队列、默认邮件器、密码哈希驱动与 bcrypt 轮数。两个平台各执行 18 条失败路径，均退出 1，标准错误保留相应配置段，未发布配置缓存。

在同一带空格的 Windows 安装目录和同一 Linux 容器内修正配置，两边都成功生成配置缓存。混合大小写的 `DaTaBaSe` 落为 `database`，保留有效的限定表名 `main.test_sessions`。随后用 `route:list --json` 从该缓存读到命名首页路由。Windows 测试以 System32 为应用 PATH，Linux 夹具禁用网络并使用临时挂载。日志在 `target/tmp/artisan-db-sqlsrv/rc-968058847/{windows,linux}-startup-classification.log`。 [Windows 制品](../extension-release-licenses.md#rel-v01-968058847-windows-default-zip) · [Linux 制品](../08-04/docker.md#rel-v01-968058847-linux-default)

## 默认密码哈希驱动的启动校验 {#hashing-default-driver-startup}

2026-12-27 从 `d3e03997c` 接续。固定 Laravel Rust 的密码哈希配置使用 bcrypt。OpenRust 同时公开具名内置与自定义驱动，旧版应用以未注册的默认名称仍能通过 HTTP 启动。现在应用在 `booted` 后确认 `hashing.driver` 是内置或已登记的名称，并沿用 bcrypt 轮数校验。自定义工厂在驱动首次使用时执行。旧版复现日志为 `target/tmp/artisan-db-sqlsrv/hashing-startup-driver-baseline.log`。 [固定哈希配置文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/hashing.md#configuration)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust -p openrust-framework --features pail --test hashing --test config_cache`。哈希 11 项与配置缓存 7 项通过。HTTP 和 `route:list` 拒绝未知名称与布尔值，实际路由验证在 `booted` 登记的驱动、首次使用及真实哈希生成与校验。骨架制品的 `config:cache` 核对无效的 `HASH_DRIVER` 退出 1 且无缓存文件，移除无效配置后生成缓存。应用与框架库、两个测试目标严格 Clippy、范围格式、三语正文、全仓品牌与差异检查通过。结果见 `target/tmp/artisan-db-sqlsrv/hashing-startup-driver-final.log` 和 `target/tmp/todo-development-docs/hashing-startup-driver-docs.log`。

## 会话配置段的输入形状 {#session-config-object}

2026-12-27 从 `98b64ea9e` 接续。固定 Laravel Rust 将会话定义为具名配置段。OpenRust 的会话管理器原先把空数组读成配置默认值，HTTP 内核实际完成启动。现在已提供的配置须使用对象，缺省值和原有显式 `null` 可继续使用。实际 HTTP 内核和 `route:list` 都拒绝空数组及位置参数数组，并保留会话启动错误分类。 [固定会话配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/session.rs#L10-L26)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --no-default-features --test session_http --test session_database`。两个目标分别报告 25 项与 4 项通过，涉及真实外库的用例另以隔离夹具实测。MySQL 8.4.13 和 PostgreSQL 18.7 各通过实际 HTTP 与 Artisan 过期清理，以及数据库会话存储往返。内置 Redis 复用既有证据。框架库及两个目标严格 Clippy、范围格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/session-config-shape-{baseline,verified}.log`。

## 安装与停用命令识别会话驱动名 {#session-driver-case-installation}

2026-12-27 从 `de0b8bcbd` 接续。旧版 `install:init --dry-run` 在进入连接预检前拒绝 `SESSION_DRIVER=ReDiS`。已有配置缓存含 `session.driver=ReDiS` 时，旧版 `uninstall:redis --dry-run` 却返回 0。新增的两个 Artisan 回归均在同期生产基线上重现，见 `target/tmp/artisan-db-sqlsrv/session-driver-case-installer-baseline.log`。

初始化安装对其支持的会话驱动采用与运行时相同的 ASCII 名称比较，Redis 会话参与扩展选择和指定连接的预检。停用官方扩展时，仍在使用的会话驱动按同一规则检查。实际 Artisan 验证 `install:init` 可以生成计划，指定不存在的会话 Redis 连接时拒绝应用变更。`uninstall:redis` 对默认数据库会话生成停用计划，对程序化混合大小写配置返回驱动仍在使用。失败路径均核对项目文件与缓存的实际状态。

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline -p openrust --features redis --test init --test config_cache`，32 项安装及扩展管理和 7 项配置缓存回归均通过。应用和框架库及两个定向目标通过严格 Clippy。改动范围格式、三语内容与 Git 差异检查通过。日志见 `target/tmp/artisan-db-sqlsrv/session-driver-case-installer-final.log`。

## 会话驱动名的大小写 {#session-driver-name-case}

2026-12-27 从 `623fda018` 接续。基线的实际 Artisan 对 `SESSION_DRIVER=database` 能生成配置缓存，使用 `DATABASE` 和 `FiLe` 时退出 1。记录见 `target/tmp/artisan-db-sqlsrv/session-driver-name-probe-3e7afd55/`。固定 Laravel Rust 在选择内置及已注册驱动前将 ASCII 字母转成小写。OpenRust 将应用环境值以同样规则写入配置缓存，框架解析程序化配置时也应用该规则。`SessionManager::get_session_config()` 保留交给框架的原始配置值。后台设备列表与注销按同一规则识别数据库会话。 [固定版驱动名解析](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/session.rs#L119-L132)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust -p openrust-framework --test config_cache --test session_http`，报告 31 项通过。真实 Artisan 核对 `DATABASE` 和 `FiLe` 的配置缓存，以及缺少构建支持时 `ReDiS` 仍给出 feature 错误。真实 TCP 核对 `MeMoRy` 的加密会话跨请求、Cookie 续读和闪存生命周期。SQLite 通过程序化 `DaTaBaSe` 复验配置快照、HTTP 续读与 Artisan 过期清理。日志见 `session-driver-case-second.log`。

`cargo +1.99.0 test --locked --offline -p openrust-admin --test session` 通过 41 项，两项手工页面预览沿用原有忽略标记。该包的测试启动时开启登录指纹后，两个独立登录会话经后台 HTTP 列出当前和其他设备，注销其他设备返回 204，原设备随后仍可使用，被注销设备返回 401。旧媒体夹具在默认测试线程栈上溢出，整组复跑采用 `RUST_MIN_STACK=16777216`。日志见 `session-driver-case-final.log`。

应用与框架添加 `--features redis` 和 `REQUIRE_SESSION_REDIS=1` 后复跑两个目标，报告 33 项通过。真实 Redis 8.12.0 通过程序化 `ReDiS` 核对指定连接和键前缀、会话续读、轮换与过期。隔离 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 HTTP 会话及 Artisan 过期清理和数据库存储往返两项。应用、框架及后台受影响的库和测试目标通过严格 Clippy，改动范围格式、三语内容及 Git 差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/session-driver-case-final.log`。

## Redis 会话驱动启动校验 {#redis-session-driver-startup}

2026-12-27 从 `bd9f4d0e6` 接续。固定 Laravel Rust 允许应用登记的自定义会话驱动覆盖内置驱动，使用内置 Redis 时检查必需的 Cargo feature。OpenRust 沿用该启动错误分类，并保留通过同名自定义缓存驱动提供 Redis 会话存储的能力。启动校验只检查 Redis 支持与工厂注册。 [固定版会话驱动注册](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/session/drivers.rs#L82-L121)

默认构建基线的 `config:cache` 在 `SESSION_DRIVER=redis` 时退出 0，仍写出配置快照。新测试在基线上复现，见 `target/tmp/artisan-db-sqlsrv/redis-session-startup-baseline.log`。

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline -p openrust -p openrust-framework --test config_cache --test session_http --test cache_extensions`，默认组合通过 53 项。实际 Artisan 在缺少 Redis 支持时退出 1，不写配置快照，改用 `array` 后恢复。自定义会话驱动的 HTTP 读取和写入继续通过。自定义缓存测试以 `Redis` 注册工厂，启动时调用次数为 0，两次 HTTP 请求共享一次构造且能续读会话。初轮夹具的字符串存储拒绝会话二进制载荷，改用支持二进制值的数组存储后复跑通过。

以 `--features redis` 和 `REQUIRE_SESSION_REDIS=1` 复跑，报告 55 项通过。Artisan 在启动时可生成有效的 Redis 会话配置，随后用 Redis 8.12.0 通过实际 HTTP 核对独立连接、键前缀、续读、会话轮换和过期。集成测试以框架公开的 `REDIS_ENABLED` 常量区分两种构建能力。启用 Redis 的应用库、框架库及三个定向目标通过严格 Clippy，改动范围格式、三语内容和 Git 差异检查通过。最终日志为 `target/tmp/artisan-db-sqlsrv/redis-session-startup-final.log`。

另在本机复现内置驱动名的大小写差异。`database` 成功生成配置缓存，`DATABASE` 和 `FiLe` 被拒绝，固定 Laravel Rust 的 `Driver::from_str` 会先转为 ASCII 小写。证据见 `target/tmp/artisan-db-sqlsrv/session-driver-name-probe-3e7afd55/`。 [固定版驱动名解析](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/session.rs#L119-L132)

## 数据库会话表名启动校验 {#database-session-table-startup}

2026-12-27 从 `2ad3afb7a` 接续。固定 Laravel Rust 的数据库会话在启动校验 `table`，支持一个 ASCII 标识符或两段式 `schema.table`。OpenRust 启动时对内置数据库会话应用同样的规则，队列复用同一规则。直接创建数据库会话处理器的公开参数照旧。同名自定义驱动使用自身的配置解释方式。已使用不符规则的表名时，应用需在升级前通过迁移重命名，并更新 `SESSION_TABLE`。 [固定版会话校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/session/database.rs#L37-L47) · [固定版标识符规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/identifier.rs#L88-L95)

在基线首次执行新增的实际 Artisan 回归时，数据库会话的 `SESSION_TABLE=session-table` 生成了缓存并退出 0。日志为 `target/tmp/artisan-db-sqlsrv/session-table-startup-baseline.log`。

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline -p openrust -p openrust-framework --test config_cache --test session_http --test session_database --test queue_boot`，默认组合报告 36 项通过。实际 `config:cache` 拒绝含连字符、数字开头、空段和三段式命名，退出 1 且不生成缓存。合法限定名和数组驱动配置可正常缓存。同名自定义驱动通过 HTTP 持久化两次请求的计数。SQLite 用 `main.clock_sessions` 完成 HTTP 读取和 Artisan 过期清理。

沿用两库容器夹具，将各自生成的连接地址传入 `TEST_SESSION_MYSQL_URL` 或 `TEST_SESSION_POSTGRES_URL`，执行 `replayed_cookie_and_collection_observe_the_application_clock` 与对应的 `database_session_storage_round_trips_in_*`。MySQL 8.4.13 和 PostgreSQL 18.7 各通过 2 项。PostgreSQL 使用 `public.clock_sessions` 实测带限定符的会话写入、读回与清理。应用和框架库、四个测试目标通过严格 Clippy。改动范围格式、三语内容与 Git 差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/session-table-startup-verified.log`。

## 广播校验使用最终启动配置 {#broadcast-final-startup-configuration}

2026-12-27 从 `d17355c5c` 接续。固定 Laravel Rust 校验默认广播连接与队列引用，失败归入 `StartupError::Broadcast`。OpenRust 将检查移到 `booted` 完成后，并要求已提供的 `broadcasting` 和 `broadcasting.connections` 为对象。连接仍由现有工厂在首次解析时创建。 [固定版广播校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/events/src/broadcast.rs#L268)

基线实测 `booted` 写入无效配置后仍能启动，另一个应用在回调更改同名连接后仍使用早期缓存的 `null` 驱动。其 HTTP 路由返回成功状态，接收端实际没有事件。反例见 `target/tmp/artisan-db-sqlsrv/broadcast-final-settings-baseline.log`。

Windows x64、Rust 1.99.0 经构建守卫执行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-reverb --features openrust-framework/redis --test broadcasting --test publish_batches --test client_options --test commands`。框架 16 项及 Reverb 4 项通过。HTTP 核对同名连接换用自定义驱动和延后注册两种启动路径，并核对实际频道、事件名和投递次数。`boot()` 与 `queue:work --once --sleep=0` 拒绝两类非对象配置，及未定义的默认连接、驱动和队列配置，Worker 退出 1。Reverb 回环请求复验默认驱动注册、分批投递与重试。

默认应用运行 `cargo +1.99.0 test --locked --offline -p openrust --test config_cache`，实际带子进程的 5 项配置缓存测试通过。无效广播队列阻止生成缓存，修正后可重新生成。框架、Reverb 和四个定向测试目标通过严格 Clippy，改动范围格式、三语内容及 Git 差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/broadcast-final-settings-verified.log`。

## 邮件校验使用最终启动配置 {#mail-final-startup-configuration}

2026-12-27 从 `a9daa4853` 接续。固定 Laravel Rust 在登记邮件驱动时检查具名邮件器、组合引用与队列，失败归入 `StartupError::Mail`。OpenRust 将同一检查移到 `booted` 完成后，并拒绝非对象的 `mail` 配置段。检查仍使用现有邮件和队列管理器，无需创建传输或连接供应商。 [固定版驱动校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/notifications/src/mail/drivers.rs#L109)

将回归单独放入基线后，`booted` 尚未修正的默认邮件器让应用提前退出，另一个应用却在回调将 `mail` 改为布尔值后成功启动。两项失败均经实际入口复现，见 `target/tmp/artisan-db-sqlsrv/mail-final-settings-baseline.log`。

Windows x64、Rust 1.99.0 经构建守卫执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --features redis --test mail_notifications --test cache_extensions --test workflow_config`，分别通过 44、23 和 6 项。`boot()` 和 `queue:work --once --sleep=0` 拒绝布尔值、`null`、未定义邮件器与未定义队列连接，Artisan 退出 1 并保留配置诊断。另一个应用在 `booted` 修复配置并注册传输，首个 HTTP 请求收到自定义回执且只写入一条发送记录。外部 SMTP、MySQL 与 Redis 联合投递路径不计入本次新增验收。

默认应用另运行 `cargo +1.99.0 test --locked --offline -p openrust --test application_resolve`，12 项启动及 TCP 探活回归全部通过。框架库与三个定向目标通过严格 Clippy，改动范围格式、三语内容及 Git 差异检查通过。两种功能组合的结果见 `target/tmp/artisan-db-sqlsrv/mail-final-settings-verified.log`。

## 服务提供者的迁移错误分类 {#provider-migration-classification}

2026-12-27 从 `75dcc3972` 接续。固定 Laravel Rust 在应用与扩展完成迁移登记后，以 `StartupError::Migrations` 报告重复项。OpenRust 的应用迁移预检已采用此变体，实际 Provider 登记同名迁移时，旧版将其包装为 `ProviderRegistrationFailed`。框架现保留迁移错误分类，并在诊断中包含提供者和重复迁移名。三语文档根据公开签名修正了 `try_create()` 和 `create()` 的失败行为。 [固定版数据库注册](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L1138-L1144)

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust -p openrust-framework --test application_resolve --test container_registrar --test deferred_lifecycle --test local_startup_callbacks --test cache_extensions`，五个测试目标共 60 项通过。应用和 Provider 从不同目录登记同名迁移，`boot()` 返回迁移错误。Artisan `migrate --force` 退出 1，标准错误包括提供者和迁移名。同步复验普通提供者错误、异步启动和容器注册。日志为 `target/tmp/artisan-db-sqlsrv/provider-migration-classification-{baseline,verified}.log`。

2027-01-01 复用 Windows x64、Rust 1.99.0 的共享框架 `redis` 制品运行独立 `TestApp` 消费者。两次调用 `with_migrations`，再由可选 Provider 追加包迁移。SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各一项通过。实际 Artisan 执行 `migrate:install`、`migrate:status --pending=17`、按包目录预演、按文件迁移、按目录迁移及完整迁移。通过真实表目录和迁移账本核对预演无写入、路径影响范围、命令返回码与三组迁移各应用一次。日志 `target/tmp/lr03-connection-lifecycle/migration-multiple-groups.log`，零失败、零忽略。

框架与应用库及五个测试目标严格 Clippy 通过。修改文件格式、三语正文与差异检查通过。

## 缓存配置段的对象校验 {#cache-configuration-object}

2026-12-27 从 `0fb58dccd` 接续。固定 Laravel Rust 将缓存设置作为类型化 `Cache` 交给驱动注册流程。OpenRust 的启动检查原来逐个读取缓存子键，`booted` 写入 `cache=false` 后仍报告启动成功，实际 TCP 探活返回 200。现在已提供的最终 `cache` 配置段须为对象，错误由原有 `StartupError::Cache` 报告。 [固定缓存配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/cache.rs#L21-L52) · [固定缓存驱动注册](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L1082-L1089)

Windows x64、Rust 1.99.0 经构建守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust -p openrust-framework --test application_resolve --test cache_extensions --test cache_facade --test workflow_config`，四个目标共 50 项通过，单列的追踪夹具由父用例以独立进程实际执行。探活返回 503，响应隐藏缓存诊断。布尔、数组、字符串及显式 null 返回缓存启动错误，Artisan `queue:work --once --sleep=0` 退出 1 并报告字段。启动回调仍可用对象修正配置，`config:show cache` 实际读取修正后的 `memory` 存储。日志为 `target/tmp/artisan-db-sqlsrv/cache-configuration-shape-reproduced.log` 和 `target/tmp/artisan-db-sqlsrv/cache-configuration-shape-verified.log`。

应用库、框架库与四个测试目标严格 Clippy 通过。修改文件格式、三语正文和差异检查通过。

## Artisan 启动回调诊断 {#artisan-startup-diagnostics}

2026-12-27 从 `9eeff870d` 接续。固定 Laravel Rust 将启动钩子 panic 的原因与源码位置写入诊断文本。OpenRust 已保存原始错误，但实际 Artisan `list` 在旧版只输出通用的生命周期回调失败说明，随后退出 1。现在生命周期启动错误的显示内容含原始原因，控制台和启动日志沿用现有错误输出渠道。 [固定启动错误处理](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/boot.rs#L51-L79) · [固定源码位置回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/boot.rs#L82-L99)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test health_routing --test bootstrap_locale_config --test alignment_services`，共 24 项通过。Artisan 控制台内核在异步启动回调 panic 后退出 1，标准错误含原因和触发位置。真实 TCP 监听器的探活请求返回 503，普通请求返回 500，两者的响应正文均无启动原因及源码。框架库和三个测试目标严格 Clippy、修改文件格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/artisan-startup-diagnostic-{baseline,final}.log`。

## 启动钩子的 panic 诊断 {#startup-hook-panic-diagnostics}

2026-12-27 从 `e9fab6662` 接续。固定 Laravel Rust 捕获启动钩子的 panic，在启动错误中保留源码位置，Provider 错误另带名称。旧版 OpenRust 在 `booted` 和 Provider 注册阶段均复现 panic 直接退出 `boot()`。现在启动回调和立即注册的 Provider 共用框架的 panic 捕获，保留对应的错误分类、Provider 名称、消息和源码位置。源码位置通过 `BootstrapError` 的错误来源读取。HTTP 使用已有启动失败响应。[固定启动流程](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/boot.rs) · [固定诊断回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/boot.rs)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust --features webhook-client,webhook-server,redis,s3 --test application_resolve --test local_startup_callbacks --test deferred_lifecycle --test configuration_cache --test maintenance_http`，共 36 项通过。覆盖异步回调在等待后发生 panic、Provider 注册和启动在返回 Future 前发生 panic、再次启动拒绝，以及实际 TCP 的健康请求 503 和业务请求 500，响应均不暴露诊断。证据见 `target/tmp/artisan-db-sqlsrv/boot-panic-{baseline,fixed}.log`。

框架和应用库、五个测试目标的严格 Clippy、改动文件格式、三语正文和差异空白检查通过。

## 取消等待后的应用启动接续 {#explicit-boot-cancellation}

2026-12-27 从 `38c9af31e` 接续。固定 Laravel Rust 保留已开始的启动 Future，调用方停止等待后由下一次调用继续。OpenRust 显式 `Application::boot()` 的 Future 原先附着在当前调用上。取消等待后状态停在失败门禁，实际 TCP 健康请求复现 HTTP 503。现在由应用句柄持有可接续的启动 Future，继续使用同一配置、作用域和回调。应用释放后，挂起的启动 Future 随之释放。[固定启动流程](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/boot.rs) · [固定取消回归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/boot.rs)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv`，使用 `cargo +1.99.0 test --locked --offline -p openrust --features webhook-client,webhook-server,redis,s3` 运行 `application_resolve`、`application_skeleton`、`configuration_cache`、`deferred_lifecycle`、`local_startup_callbacks` 和 `maintenance_http`，共 36 项通过。真实 TCP 监听器返回健康检查 200，钩子只执行一次。另用实际容器解析应用句柄并在钩子中保留它，验证释放外部应用后挂起资源也释放。配置缓存、按需提供者、非 Send 装配及维护模式消费者同批复验。证据见 `target/tmp/artisan-db-sqlsrv/explicit-boot-cancellation-{baseline,fixed,extra}.log`。

框架与应用库和六个测试目标严格 Clippy 通过。改动文件格式、三语正文和差异空白检查通过。

## 搜索配置段的对象校验 {#search-configuration-object}

2026-12-27 从 `f2c93f171` 接续。固定 Laravel Rust 的搜索段由类型化 `Search` 装配。OpenRust 通过仓储加载配置时只检查各个子键，导致非对象配置缺失全部子键后使用默认引擎。旧版应用启动回归复现 `booted` 写入 `search=false` 仍启动成功。现在已提供的整个搜索配置段必须是对象，沿用搜索启动错误分类和有效对象的可选字段规则。 [固定 Laravel Rust 搜索配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/search/src/search/config.rs#L40-L82)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test workflow_config --test search --test queue_boot`。应用实际启动拒绝布尔值、数组和字符串，并报告 `StartupError::Search`。三个目标分别通过 6、17、4 项，包含有效 `booted` 配置、HTTP 模型搜索和队列启动回归。框架库和三个测试目标严格 Clippy、全仓格式及三语正文检查通过。

## 搜索与工作流校验使用最终启动配置 {#search-workflow-booted-settings}

2026-12-26 从 `edc3eb885` 接续。固定 Laravel Rust 先完成扩展和应用服务注册，再检查搜索、队列与工作流配置。OpenRust 三语文档承诺在 `booted` 后检查这三项，旧实现仅将队列放在该阶段。从实际 HTTP 应用复现搜索提前拒绝能在 `booted` 修正的设置。搜索和工作流现在与队列读取同一阶段的最终配置，继续按服务分类报告错误。 [固定 Laravel Rust 应用注册及驱动校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L1046-L1105)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test workflow_config --test queue_boot --test bootstrap_locale_config --test alignment_services`，共 28 项通过。实际 HTTP 路由读取最终搜索设置并解析工作流存储，Artisan 读取最终 `memory` 默认值。分别在回调中引入无效搜索或工作流设置，应用返回对应错误类型，`queue:work --once` 启动退出 1 并报告对应配置问题。框架库与四个测试目标严格 Clippy、全仓格式及三语正文通过。

P0-02 在 Windows x64 MSVC 从 `7e1cb266f145604b3f9cf570d59d634074ff88b0` 的独立 Git 归档，以 Rust 1.99.0 运行 `cargo test --locked --config profile.dev.debug=0 -p openrust --test configuration_cache --test local_startup_callbacks --test deferred_lifecycle --jobs 4`。Cargo.lock SHA-256 为 `d47dc4340acc95a9c40a3bf6ffe745338e7397045d32a93401a3f6b294fe4c8d`。配置缓存 2 项、启动回调 3 项、延迟 Provider 18 项全部通过。覆盖真实 Artisan 和 HTTP 的缓存快照、显式环境覆盖与清除、非 Send 回调、按需工厂、并发解析、启动失败与取消、不同应用隔离以及 HTTP 错误脱敏。守卫 `rel-win-p0-02-7e1cb266f`，日志位于 `target/tmp/rel-win-p0-02-7e1cb266f/test.log`。完整预设与最终候选仍按发布矩阵复验。

Windows x64 `803ba3d61` ZIP 与 WSL2 x86_64 `e8f3ca6ba` Bookworm tar.gz 的默认独立应用均通过 Artisan 退出码复验。`help migrate --format=md` 返回 0，未知命令返回 1，未知选项及非交互命令缺少必填参数均返回 2。扩展后的 `tests/release_app_smoke.py` 在两平台完整退出 0，日志为对应归档目录中的 `cli-status.log`。

## 2026-12-17 日志刷新与命令断管

`6fb8ae301` 后 macOS 经守卫运行 `config_cache` 4 项、`environment_lifecycle` 3 项、`local_startup_callbacks` 3 项和 `testing_environment_builder` 3 项。显式覆盖在 `try_create` 加载一次，普通 `boot` 复用配置，Artisan 指定 `--env=staging` 后第二次加载读取 `.env.staging`。`queues` 的自定义驱动两项验证 Provider 注册后才校验、未注册时 `BootstrapError::Queue` 指明连接和驱动、不同应用隔离及 HTTP 派发。

`testing_refresh_database` 默认运行 24 项，含 SQLite 和生产环境拒绝。外部数据库分支另将可执行文件分别交给 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py`，用 `mysql` 或 `postgres` 加 `refresh_waits_for_provider_boot_migrations_before_baseline_seeding` 筛选。MySQL 8.4.13 通过 5 项，PostgreSQL 18.7 通过 4 项，覆盖自动创建与清理、启动或填充失败后清理及 Provider 迁移顺序。

`1d5c0ff27` 后，macOS 经守卫运行 `cargo test --locked -p openrust --test container_process --test container_registrar`。22 组独立进程与 4 项注册回归通过。相同命令分别经 TestApp 和 `run_application` 返回 i32 最小值、-1、0、255、256 和 i32 最大值。原始状态均保留，进程和测试退出码依次为 1、1、0、255、1、1，stdout 与 stderr 分别逐字节一致。`cargo test --locked -p openrust-ai-gateway --test http storage_profiles_gate_runtime_before_querying_disabled_tables` 在 SQLite 验证密钥、账单和批次清理命令退出码。

`fc425961f` 后在 macOS 复现类型化必填提示按回车未使用默认值。单行 `Question` 保留提交行尾，类型化入口现仅去掉一个 LF 或 CRLF。`console_questions_tutorial` 11 项和 `application_prelude` 2 项通过，覆盖空白必填拒绝、密码空格、多行末尾换行、非法 UTF-8 的 `PromptError::Io`、配置冲突、无效选择、非交互和取消。`console_style_questions` 3 项通过。下述 `artisan_style_questions.py` 现执行 5 组，类型化用例将 stdin 和 stderr 接入终端，连续回车取得三个默认值，校验器返回含密码的错误时只显示脱敏提示，取消返回 130，五组均恢复终端属性。

`0f3c0208c` 后经守卫运行 `cargo test --locked -p openrust-ai --test model_selection` 两项通过。交互选择第二个连接，拒绝保存时文件字节不变，确认后只更新所选模型和默认连接。仅用本地配置。`console_questions_tutorial` 10 项通过，含旧 JSON 入口和输入流筛选。大小写不同的筛选词保留原编号，隐藏项、单选输入多个编号和重复多选均被拒绝，多选按声明顺序返回并保留自定义校验原因。非交互与类型化脚本结果见 `application_prelude`。

macOS 经守卫运行 `console_artisan_signals` 和 `console_progress_tutorial`，分别通过 3 和 11 项。`tests/artisan_progress_terminal.py <console_progress_tutorial 可执行文件>` 扩至 10 组全部通过。覆盖真彩、256 色、ANSI、NO_COLOR、嵌套颜色与转义、控制字符过滤、状态行与空行、静默、终端和重定向输入、跨命令位置累计的三级诊断。`pipe:write` 首次以标记或普通行写入断管均退出 141，stderr 仍可用，显式取错后第二次检查成功。捕获及旧样式入口见 `application_prelude` 和 `console_io_tutorial`。

`c965cf3a6` 固定英文样例的应用语言，`console_question_components`、`console_question_helpers`、`console_questions_tutorial`、`console_style_questions` 共通过 25 项。`tests/artisan_style_questions.py --binary <console_style_questions 可执行文件> --report target/tmp/cli-pty-dec/style-results.json` 验证隐藏密码、校验重试、默认确认、Ctrl+C 取消和终端属性恢复，退出 0 和 130。`application_prelude` 验证 `-q` 消费脚本、`-qn` 记录默认问题、`--no-interaction` 保留未使用应答且诊断不含应答值。

`ed00000a9` 后核对命令错误与事件。`console_io_tutorial` 13 项、`console_artisan_exit_codes` 4 项、`console_artisan_events` 3 项通过。保留 PHP 固定事件样例，在比较时显式区分 OpenRust 缺少必填参数的退出码 2 和命令执行失败的退出码 1。实际 `-qv` 返回 2，输出冲突诊断。根包 `feature` 的未知选项、帮助两种形式、三语帮助和错误、列表格式四项通过。`application_prelude` 和 `console` 覆盖静默帮助和跨层冲突。`node docs/tests/check_content.mjs` 三语各 117 个导航章节和 119 个 Markdown 文件通过。

`2fe8c67ce` 的 `application_prelude` 验证进度取消与异步失败保留原始错误类型、第二项失败即停止、诊断只写 stderr、静默时不输出。macOS 经守卫运行 `cargo test --locked -p openrust-framework --test console_progress_tutorial --test console_tables_tutorial`，11 项和 7 项通过，包含动态表格及模型投影。将前者可执行路径传给 `python3 -B tests/artisan_progress_terminal.py <binary>`，24 列和 80 列终端分别验证自动换行和原行、中文与显式换行、动画写 stderr、`-q` 静默、`-n` 纯文本，四组均恢复终端属性。`cargo test --locked -p openrust-framework --doc 'console::table::'` 通过 3 项编译拒绝，含错误列数。

macOS 在 `e515cfc81` 后复跑 `console_artisan_signals`，3 个父测试通过，3 个驱动由子进程执行。两个订阅者并发收到 SIGTERM，取消其一后另一订阅仍收到通知，重新订阅有效，最后释放后由父进程核对标记和 SIGTERM 终止状态。嵌套命令以含重复编号的切片调用 `trap`，原信号顺序断言通过。根包 `application_prelude` 验证重复编号数组、空数组、不可捕获信号和克隆关停句柄。

构建守卫运行 `cargo test --locked -p openrust-framework --test queue_worker --no-run`，SQLite、`tests/mysql_acceptance.py` 的 MySQL 8.4.13、`tests/postgres_acceptance.py` 的 PostgreSQL 18.7 分别执行 `artisan_worker_finishes_a_{database,mysql,postgres}_claim_during_shutdown`。另启用 `--features redis`，向独立 Redis 8.12.2 容器传入 `TEST_REDIS_PORT` 和 `REQUIRE_REDIS=1`，执行 `artisan_worker_finishes_a_redis_claim_during_shutdown`。四组各由原 Worker、竞争 Worker 和重启 Worker 完成三个不同 UUID，均只尝试一次，无待领和保留项。Redis 另验阻塞通知恢复。Horizon 同机进程验收见[故障及接管记录](../horizon/README.md#2026-12-17-失败投递清理与进程接管)。

根包 `cargo test --locked -p openrust --test console` 10 项通过。`nested_verbosity_counts_each_level_and_stops_at_the_separator` 经 Artisan 内核验证三层 `-v` 合计为 Debug，组合 `-nv` 和末层 `--verbose` 合计为 VeryVerbose。两个方向的跨层 `-q` 与 `-v` 冲突均返回失败并列出两个选项。`--` 后两个标志原样保留，级别为 Normal。框架 `console_input_mutation` 6 项验证输入修改和重新解析。

`schedule_clock` 的 `artisan_and_scheduled_tasks_expose_span_names_and_results` 在独立进程补验嵌套调用。子命令跨异步等待后拥有独立跨度，返回 23 并标记错误。常驻命令禁用跨度，两次返回后均恢复父命令原始标识。父命令退出 0，未继承子命令错误。格式与严格 Clippy 通过。

macOS 经 `tests/build_guard.py` 运行 `cargo test --locked -p openrust-framework`，按下列 `--test` 目标分组执行。工作区格式与严格 Clippy 通过。

- `logging` 16 项、`log_context` 13 项、`log_listeners` 7 项、`native_logger` 3 项、`logging_tutorial` 和 `log_lifecycle_tutorial` 各 2 项通过。双应用 TCP 请求逐条核对请求头、响应头和日志的 `request_id`。两层栈的叶通道切换后，保留句柄仍写旧文件，独立通道复用原实例。`log_tracing_refresh` 在独立测试程序中安装全局订阅器，同一调用点依次验证过滤放宽、收紧和默认通道切换，两个文件各收到一条预期记录。
- `console_artisan_signals` 的两个父测试通过，独立进程验证直接和缓冲断管退出 141、命令及子进程错误退出 1、主动处理退出 0，独立 stderr 仍可读。`console_observation`、`console_input_mutation`、`console_artisan_nested_call`、`console_nested_styles` 合计 20 项通过。`schedule_clock` 14 项通过，包含独立订阅器对命令上下文恢复、调度和常驻命令的验证。根包 `application_prelude` 两项通过，含中文多行表格、静默进度和脚本信号。

## 2026-12-17 macOS 可选扩展依赖边界

`35751ce13` 后经守卫执行 `python3 -B tests/optional_driver_runtime.py`，在同一次 Cargo 构建中启用 `redis,s3,sqs,ses,sesv2,dynamodb,grpc,avif,search,scout`，其中 `avif` 启用 `image`。共通过 75 项，包含配置与缓存 6 项、Redis 6 项、DynamoDB 3 项、S3 7 项、SQS 及相关协议 5 项、gRPC 5 项、图片 32 项、邮件 3 项、Search 与 Scout 8 项。gRPC 子进程入口由父测试启动。使用本地容器和回环服务，发布平台和托管服务另验。

单开 `redis` 时，将应用 `cache` 测试程序绝对路径传给 `tests/redis_cache_acceptance.py`，两个独立 Redis 实例通过 6 项。覆盖同实例别名拒绝清锁、独立实例清锁、旧持有者释放、缓存标签、并发名额和回调释放。默认与组合构建的 `config_cache` 各通过 5 项。会话驱动、广播队列、邮件器和 bcrypt 轮数配置错误时，`config:cache` 在标准错误标明配置类别，标准输出为空，退出 1，未生成缓存。移除错误配置后重跑成功。

框架 `search` 和 `search_write_sync`、Scout `integration` 定向通过 SQLite 8 项、MySQL 8.4.13 共 7 项、PostgreSQL 18.7 共 10 项。将 `python3 -B tests/search_database_acceptance.py <mysql 或 pgsql> <search> <search_write_sync> <integration>` 交给对应独立数据库夹具，三个测试程序使用绝对路径。覆盖 HTTP 排序分页、索引、模型写入、事务回滚、软删除与队列重载。PostgreSQL 原生驱动曾无法读取 `tsvector`，修复后逐行与 `tsvectorsend()` 比对，并验证 SQL NULL。

单开 `sqs` 时，`tests/sqs_acceptance.py` 接收 `queues` 测试程序的绝对路径，在独立 ElasticMQ 1.6.15 上通过 HTTP 派发、Worker 重试窗口和批次过期测试。`cloud` 与 `queue_worker` 按 `sqs` 筛选另通过 3 和 1 项，覆盖协议、部分拒绝和关停交接。单开 `image` 的 `image_limits` 通过 4 项，启用 `avif` 的 `images` 通过 28 项。

`f4fcc7bdf` 后使用 `cargo test --locked -p openrust-framework --features s3 --test filesystem_s3 --no-run` 生成独立测试程序。经守卫执行 `python3 -B tests/s3_acceptance.py <可执行文件>`，SeaweedFS 上的 7 项全部通过。每次启动独立服务，随机凭据和独立桶覆盖上传路径、流式读写、失败清理、允许和禁止 ACL、时间参数、预签名 URL 及临时来源的路径和版本。

在 `b9c7e360e` 上验证 `openrust-framework` 的 `optional_drivers` 和 `mail_notifications`。默认配置未启用 S3、Redis、SQS、DynamoDB 时，直接解析返回不支持的驱动或操作，显式注册 DynamoDB 存储时启动返回 `BootstrapError::Cache`。回环监听器未收到连接。`ses_transports_resolve` 在默认、`ses`、`sesv2` 和 `ses,sesv2` 四个组合通过。单开各自通过一项回环投递，两者同时启用通过两项投递。SESv2 原始 MIME 发件人用 `lettre` 核对唯一头、显示名称与邮箱地址，接受带引号的显示名称。

`e87dee5d3` 后通过守卫运行 `cargo test --locked -p openrust --features grpc --test grpc`，5 项通过，子进程入口由父测试调用。覆盖安装注册、端口冲突、关停释放端口、HTTP 和 Artisan 具名客户端、双向 TLS 与拦截器。

单开 DynamoDB 运行 `cargo test --locked -p openrust --features dynamodb --test cache --no-run`，再将测试可执行文件绝对路径传给 `python3 -B tests/dynamodb_acceptance.py`。隔离 DynamoDB Local 内存表通过默认及自定义字段 2 项，包含批量读写、过期、计数器、锁和 Artisan 清理。回环端点另通过 1 项，核对部分失败只重试未处理键，持续限流的写入共请求七次。未访问托管 AWS 服务。

基于 `25dc190bb` 经构建守卫运行 `python3 -B tests/optional_features.py`，55 组普通依赖树和 20 组反向树通过。通过 Cargo 的 `{f}` 核对框架 `search` 功能，单开 Search 和 Scout 均启用，默认关闭。新增对五个 AWS 驱动各自 SDK 与共用 `aws-config` 的反查，并核对 Redis、Tonic、Image、ravif 和 Scout 的依赖路径。运行时服务连接与完整组合验收另记。

## Windows x64 可选扩展依赖边界

以 `62f69982c` 的隔离快照叠加本批测试更新，使用 Rust 1.99.0 和构建守卫 `rel-v01-features-62f69982c` 执行 `tests/optional_features.py`。55 组应用普通依赖树及 5 组反向树全部通过。覆盖 28 个根应用可选扩展包，确认默认构建均未引入，单开及组合符合声明，Vanity 扩展按设计依赖 Web3。向隔离清单的默认 feature 注入 Settings 后，脚本以退出码 1 报告意外引入 `openrust-settings`。原清单已恢复。日志 `target/tmp/rel-v01-features-62f69982c/{features-final,features-negative}.log`。运行时包发现及外部服务继续按专项验收。

## 2026-12-17 · 延迟 Provider 启动配置

对照 [Laravel Rust v0.3.0 的 read_config](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L963-L975)，应用回调读取所有已登记 Provider 的最终配置。OpenRust 保留服务延迟加载，工厂式 Provider 通过 `DeferredProvider::with_config` 分开声明启动配置和服务工厂。常规与延迟配置钩子按注册顺序执行，命中缓存时使用已有快照。

Windows x64，`e19dcc43a` 隔离快照叠加 Windows 编译修复及本批 Rust 文件，Rust 1.99.0，守卫 `rel-v01-e19`，`cargo test --locked --config profile.dev.debug=0 -p openrust --test local_startup_callbacks --test deferred_lifecycle` 共 21 项通过。验证混合注册顺序、回调读最终配置、工厂首次解析才构造、真实 HTTP 与 Artisan、失败及并发加载。最终候选及完整预设复验继续由 REL-V01 跟踪。

已推送快照 `a6b83d8ef` 在 Windows x64 使用 Rust 1.99.0 及同一守卫运行 `cargo test --locked --config profile.dev.debug=0 -p openrust --test configuration_cache --test local_startup_callbacks`，5 项通过。真实 Artisan 与 HTTP 共用缓存快照，覆盖更新、显式环境和缓存路径、损坏缓存错误，以及延迟 Provider 的启动配置顺序与按需构造。


主线 `70d06b87a` 在 x86_64 WSL2 以 Rust 1.99.0 和锁定依赖复验默认组合，`Cargo.lock` SHA-256 为 `d47dc4340acc95a9c40a3bf6ffe745338e7397045d32a93401a3f6b294fe4c8d`。守卫 `rel-v01-startup-lifecycle` 运行 `cargo test --locked -p openrust --test configuration_cache --test local_startup_callbacks --test deferred_lifecycle --test artisan_entry --jobs 4`，共 26 项通过。覆盖可捕获 `Rc` 的同步回调、常规和延迟 Provider 配置顺序、并发解析与失败传播、Artisan 环境及退出码、缓存快照与真实 HTTP 一致性，以及监听端口占用和连接排空。日志 `target/tmp/rel-v01-linux-tools/startup-lifecycle.log`。完整预设及最终平台矩阵继续由 REL-V01 跟踪。

## 2026-12-17 · LR-01-E 配置缓存与延迟服务

macOS 默认构建运行 `local_startup_callbacks` 与 `configuration_cache`。隔离目录中由 `main artisan config:cache` 写入原应用名。独立测试进程显式覆盖环境时跳过缓存，普通构造仍读取原应用名，执行 `config:clear` 后重新加载环境及 Provider 配置。未缓存时 `DeferredProvider::with_config` 按注册顺序在后续常规 Provider 之前运行。缓存命中时跳过两者的配置钩子。两条路径均在首次解析服务时才调用工厂。该测试使用根应用生成缓存，另以测试 Provider 验证读取行为。

## 2026-12-16 · LR-01-E 同步配置与应用启动回调

基于 `4e54a30e0`，对照 Laravel Rust v0.3.0 框架 `e67594d1f` 的 `src/foundation/mod.rs` 和骨架 `fbfe53349` 的 `src/app.rs`。以 macOS arm64、Rust 1.100.0 验收。

| 对齐标准 | 实现与证据 |
|---|---|
| 公开名称与导入 | `Application::configure()`、`ApplicationBuilder`、`with_auth`、`with_routing` 和 `with_middleware` 继续由骨架与官方示例消费者使用。 |
| 签名和约束 | `create()`、`try_create()` 保持同步。三个配置回调均接受 `FnOnce + 'static`，无 Send 或 Sync 约束。OpenRust 保留配置仓储接口及 BootstrapError 类型。 |
| 默认骨架 | 真实入口前置解析 Artisan 的 `--env`，配置缓存生成使用同一环境选择并读未缓存配置。应用骨架调用方式与默认路由、频道、中间件及 Inertia 开关保留。 |
| 生命周期 | Provider 的默认配置移入同步 `ServiceProvider::config`，应用配置覆盖包默认值。三个回调依次读到同一份最终启动配置并只运行一次。Rc 在构造时消费，应用可跨线程启动。异步 `register`、`boot` 初始化运行期服务，配置阶段错误由 `try_create` 和进程入口传播。 |
| 官方示例 | `--features inertia,sms --test laravel_rust` 通过固定骨架消费者，覆盖 HTTP 路由、Inertia 响应、404 和私有频道。独立 `local_startup_callbacks` 消费者验证非 Send 捕获、配置优先级、失败路径、从另一线程启动及 Artisan 调用。 |

- 默认构建首轮 84 项通过。Inertia、SMS 启用后 30 项通过。独立快照复跑配置缓存、容器、扩展配置、安装和本地回调 36 项通过。全仓严格 Clippy、三语文档命令门禁、章节内容检查及站点构建通过。
- 后续核对发现 `serve --env` 的开发服务器子进程和队列独立执行器也须在构造前选择环境。HTTP 子进程读取监督进程传入的位置参数，队列子进程先读取保留任务请求，再创建应用并执行原任务。修正后 `artisan_entry`、`configuration_cache`、`local_startup_callbacks` 共 7 项通过，包括环境选择、真实占用端口失败、自动改用可用端口及配置改动重载。首次运行中的端口夹具使用未定义的默认队列，出错发生在绑定端口以前。改用已注册的同步连接后复验实际端口断言。
- 补验框架的 `health_routing`、`middleware_functions` 和 `broadcasting` 共 19 项，覆盖同步 Provider 配置、Web 路由及私有频道。框架库和健康路由的严格 Clippy 通过。本地回调两项复验覆盖启动配置失败和不同系统线程上的应用启动及 Artisan 退出码。为留出复验空间，持锁回收闲置增量产物，盘面可用空间净增约 20.5 GB。
- 子进程修正后的干净源码通过 `tests/mysql_acceptance.py -- python3 -B tests/init_full_acceptance.py`。隔离 MySQL 8.4.13、Redis 8 上复验完整预设、重编、单机登录、双副本共享会话、Redis Worker 强杀恢复、迁移竞争退出 12、调度去重、幂等重跑及关闭默认特性构建。以 `--env=worker-acceptance` 启动 Worker，独立执行器在原任务和恢复任务中均取得该环境的应用名称。安装进程未调用 Docker 或 Compose，夹具从进程外准备及回收服务。
- 日志位于 `target/tmp/lr01-p0/`。品牌检查的已有来源提示未命中本批文件。

上游所有 Provider 参加启动配置。OpenRust 的同步配置钩子由常规 Provider 执行，延迟 Provider 的工厂继续按需运行，参与启动回调所需的配置应由常规 Provider 提供。无启动回调或显式环境要求的独立构造仍允许按需读取配置。Linux、Windows 和最低支持工具链的发布矩阵本批未重跑。

## 2026-12-16 · 主分支开发规范复核

基于 `897e882a7`，使用 macOS arm64、Rust 1.100.0 及项目内隔离源码。全仓扫描应用正式源码和 `vendor/openrust-*/src`，核对按 feature 分支、内嵌测试、安装命令、扩展装配和公开入口。

- 归位 44 个测试文件，覆盖 36 个模块和 8 处散落测试。私有行为仍通过原模块的 `#[cfg(test)]` 入口访问。扫描应用源码未发现按 Cargo feature 分支，在项目自有 crate 生产源码中未发现剩余内嵌 `#[test]` 或 `#[tokio::test]`。
- 九个受影响 crate 的默认单元测试通过 120 项，框架已有 1 项忽略。另复跑默认应用 `cargo test --locked -p openrust --test init --test application_skeleton` 通过 26 项。三语文档命令门禁、内容检查及构建通过。
- 安装器的数据库、Redis 与 SMTP 预检使用简体中文说明，保留错误来源，输出不含数据库 URL 或凭据。更新测试中的原有英文提示断言。
- 隔离 PostgreSQL `tests/postgres_tls_smoke.py --toolchain stable` 通过 2 项，覆盖四种模式的实际 TLS 状态及双向认证。隔离 MySQL `tests/mysql_tls_smoke.py --toolchain stable` 通过 1 项，覆盖服务端身份、CA-only 和错误 CA。专项在普通运行中标记忽略，显式运行时缺少连接即失败。未复验 MySQL 双向认证或两库快照恢复。
- 普通依赖树通过 55 组解析及 5 组反向检查，涉及默认、单独扩展、Fortify／AI 与图片驱动组合及全部特性组合。依赖解析结果单独记录。
- 最终源码的全仓格式检查和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。启用 Redis 的 Reverb 补验 1 项通过。
- `tests/init_full_acceptance.py` 使用隔离 MySQL 8.4.13 和 Redis 8，通过预检拒连与凭据保护、重编译、单机注册登录、双副本共享会话、Worker 强杀恢复、迁移互斥、调度去重、失败恢复及幂等重跑。安装后关闭全部默认功能仍可编译。过程中守卫触及磁盘停线，停掉自有构建与检查进程，持锁清理约 43.4 GB 构建产物后重新验收。
- RustRover 2026.2.4 使用独立快照和索引完成全仓检查，本批修改的 Rust 文件无错误级诊断。其余 Rust 路径 26 条，包括框架宏与 Rust 类型或值的命名空间误报 8 条，第三方 rav1e 推导提示 2 条、crypto-glue 签名类型提示 7 条、SQLx SQLite 格式化 SQL 的 IDE 解析提示 9 条。本轮未更改公开 API 或第三方源码来规避这些提示。未复验 Linux 与原生 Windows。
- 尚未收口的公开契约见 [LR-01 待办](../../todo.md#p0-lr-01-骨架和可选能力)。固定 Laravel Rust v0.3.0 在同步构建阶段执行注册回调，OpenRust 仍需从异步 Provider 获取最终配置，并通过可跨线程的 Application 消费回调。SMS 仍通过框架 feature 接入，拆包要同时迁移通道消息、投递状态、安装发现和 Worker 注册。两项未记为验收通过。

## 2026-12-16 · v0.3.0 启动契约复核

应用取 fbfe53349 的 src/app.rs、routes 和 welcome，框架取 e67594d1f 的 src/foundation/mod.rs、crates/http/src/routing/files.rs、router.rs、table.rs。消费者命令为 `cargo test --locked -p openrust --features inertia --lib --test laravel_rust`。应用库 6 项和独立消费者 1 项通过。

| 维度 | 实测和界限 |
|---|---|
| 名称及导入 | 根 Application、foundation::ApplicationBuilder、db::migrations! 和 schema! 由消费者直接导入，bootstrap/app.rs 直接声明 migrations 函数。旧 create_application 和 with_routing_config 已移除。 |
| 签名 | 默认 web、api、channels 路由函数公开且返回 ()。get、post 可直接 name，fallback 可直接接收异步闭包。三个配置回调允许一次性捕获且无需 Sync。OpenRust 配置为 Repository 接口，回调和路由文件有 Send 约束，上游允许非 Send，尚未等同。 |
| 骨架调用 | bootstrap/mod.rs 提供应用目录的默认装配。默认 Blade/API，Inertia 按需，应用使用 default_middleware 和 default-channel。上游 example-channel 只在消费者中沿用。 |
| 生命周期 | OpenRust 在注册后应用认证配置，异步 Provider 引导后组装路由，首次需要时生成中间件。health_routing.rs 直接依赖 Provider 在 boot 写入 api.prefix。上游 try_create 同步装配。提前执行会读错配置，未将这项计为完成。 |
| 官方示例 | tests/laravel_rust 独立测试目标保留上游应用和路由调用，仅替换包名和模块路径。测试宿主链接应用库并提供示例名、用户模型和 Vite 夹具。覆盖 /api/version、Inertia 版本不符 409 和匹配 200、HTML 及 Inertia 缺页、私有频道访客拒绝。 |

实际应用进程的默认和开启 Inertia 两组均跑过首页、API、健康页、根静态文件和 /storage。Artisan list、route:list、channel:list、SQLite migrate 两次退出 0，未知命令退出 1。框架路由、广播、资源、Vite 及中间件一组 70 项通过，含登录后授权及旧名拒绝。Fortify 安装、UI、动作与响应 139 项通过。AI 文本及图片 33 项，Bedrock 文本及计数 49 项，使用协议夹具。完整安装见[安装账本](../00-03/init-full.md)。

### 2026-12-16 · 启动文件与测试入口分离

`bootstrap/app.rs` 只负责应用装配。迁移清单测试复用 `tests/migrations.rs` 已加载的应用注册表，避免在库内重复编译迁移文件。Seeder 的常量和运行时访问仍由 `tests/unit/database_registries.rs` 验证。应用迁移函数保持私有。

- 调整测试归属前，默认应用库及 startup、welcome、api_info、application_skeleton、starter_testing、init 共 104 项通过。开启 Inertia 的 laravel_rust、startup、welcome 共 66 项通过。
- 调整后复跑 `cargo test --locked -p openrust --lib` 通过 4 项。`cargo test --locked -p openrust --test migrations -- migration_registry_matches_discovered_files_in_order artisan_migrations_use_a_real_sqlite_ledger` 通过 2 项，包含真实应用进程和隔离 SQLite 账本。全工作区格式及严格 Clippy 通过。该轮未复扫 RustRover。

### 安装器修正后验证

- 隔离应用 `cargo test --locked -p openrust --lib --test router_on --test router_groups --test startup --test extension_configuration --test grpc --test welcome --test api_info --test init --test configuration_cache --test storage_paths --test configuration --test storage --test rebinding_lifecycle --test application_skeleton --test starter_testing` 默认 135 项，加 `--features inertia` 138 项。两种应用进程均重新验证了 HTTP 和 Artisan。开启后首页响应为带 X-Inertia 标头的 Welcome JSON，默认首页为 Blade HTML。独立消费者另跑 1 项。Fortify install 再跑 16 项。
- 框架 routing_shortcuts、route_conflicts、routing_methods、routing_resolution、starter_source_installation、package_assets、test_app、vite_facade、filesystem_local、middleware_functions、broadcasting 复跑 70 项通过。test_app 有单独子进程入口。
- 框架 `--features ses,sesv2,sqs,s3,dynamodb,redis,sms,avif,search` 的 filesystem_s3、filesystem_local、mail_notifications、images、image_limits、validation_http、error_conversions、cloud、cloud_events、cloud_failed_jobs、search、sms_manager、sms_vonage、sms_providers 共 207 项通过，顶层 4 项忽略，包含专用 SMTP 服务和由父测试启动的夹具。环境可选的外部服务不计实测。邮件分段预览不再读取投递信封和普通附件，保留 build 入口，恢复包资源预览断言。定制器附件顺序、数据库队列退避与三次尝试、短信重试沿用投递 ID 及已受理重放均通过。无 Redis 的短信应用另用 SQLite 队列和文件缓存运行 tests/sms_worker.py。
- `cargo fmt --all --check` 通过。Sanctum 的 API 路由测试已引用安装模板的 routes。SQLite HTTP、`tests/mysql_acceptance.py` 提供的 MySQL 8.4.13 及 `tests/postgres_acceptance.py` 提供的 PostgreSQL 18.7 独占实例上分别通过 Bearer 和 SPA 测试。Cashier 的原生 Artisan 隔离 SQLite 迁移、发布、行保留、配置缓存与回滚通过。支付、内容审核驱动夹具从同一测试 crate 共享队列迁移模块。
- RustRover 2026.2.4 使用 Project Default、新系统目录及独立快照，日志覆盖 4,137 / 4,137 个 Rust 文件。首扫 27 条错误，按文件、检查和描述比对旧 48 条，新增通知模块 1 条。改用显式投递类型后，重新创建索引复查 notifications 的 54 个 Rust 文件，错误 0。数据库队列加文件缓存的独立 Worker、短信管理器与协议用例 14 项通过。其余 26 条沿用全扫结果，其中 8 条为框架 once、Event、Section、Json 的宏与值或类型同名，9 条为 sqlx-sqlite 插值 SQL 的解析，7 条为 crypto-glue 类型推断，2 条为 rav1e 派生 Default。未调整第三方源码或检查设置。此次未核对实时 IDE 窗口，未实测 Linux 生产部署和 Windows。
- 严格检查包含 `cargo clippy --workspace --all-targets --locked -- -D warnings`，以及 Reverb 和 Telescope 的 Redis 组合。应用与框架的全功能检查曾因磁盘守卫中断。最终 `cargo clippy -p openrust -p openrust-framework --all-targets --all-features --keep-going --locked --message-format short -- -D warnings` 单独重跑退出 0。

## 2026-12-16 · 扩展依赖复验

隔离应用普通依赖树 55 组通过，覆盖默认、逐功能、组合及完整预设。统计 17 个重型依赖包。Fortify 单开不引入图片处理，配合 Sanctum 或 Socialite 后头像处理启用基础图片驱动。AI 和网关读取格式与尺寸，单开不引入像素编解码或 AWS SDK。Bedrock 由独立的 `bedrock` 开关装配。显式 `avif` 启用 ravif、rav1e 与 imgalifier-avif。AI 图片测试额外使用 ImageManager 解码断言，该开发依赖不进入应用普通依赖树。Horizon 的 Redis 属于运行前提。工作区成员与测试依赖不计入默认应用。

## 2026-12-16 · 普通依赖和安装边界

隔离源码执行 `python3 -B tests/optional_features.py`，19 组 `cargo tree --locked -p openrust -e normal` 均通过。默认、SMS、Search、Scout、单机 Reverb、独立 Telescope 均未引入所查 15 项重型依赖。Horizon 引入 Redis，Reverb 和 Telescope 随 Redis 切换。S3、SQS、SES、SESv2、DynamoDB 分别只带所选的服务 SDK 及共享配置。image 引入 image 与 jixel，avif 另含 ravif、rav1e 与 imgalifier-avif。gRPC 引入 tonic，Inertia 引入适配器及宏包。全功能组覆盖全部受检依赖。工作区成员和开发依赖单独核算。

应用 `sms,redis,search` 的全部测试目标编译通过。默认应用与框架全部目标也已编译，首次发现两个测试专用符号和两项依赖仍需按功能隔离。后续以严格检查及实际运行结果为准。[完整安装](../00-03/init-full.md) 单列验收快照。

## 2026-12-16 · 默认骨架与 Web 挂载复验

- 对照 Laravel Rust v0.3.0 骨架 `fbfe5334` 的 `src/app.rs`、`src/routes/channels.rs` 以及框架 `e67594d1` 的 foundation、routing、broadcast。应用入口改用根 `Application::configure()`、`foundation::ApplicationBuilder`、会话用户、可变路由和双参数中间件回调。显式目录用 `configure_at`，进程入口通过 `try_create` 传递装配错误。应用保留配置加载、服务发现、Provider、Seeder、命令和异常策略。
- 默认中间件名为 `default_middleware`。按用户要求将上游 `example-channel` 改为 `default-channel`。应用与 `install:broadcasting` 使用同一内容，私有频道仍要求认证，不保留旧名别名。
- 对照框架 `crates/http/src/routing/table.rs`、`storage/web.rs`、`tests/{base_path,storage_http}.rs`。应用路由不再挂载磁盘，移除 `web` 磁盘和对应环境变量。业务路由优先，其次是匹配的存储挂载、网站根、包资源、兜底。挂载命中后缺失或拒绝都不回退。默认 `/storage` 对应 `storage/app/public`，私有目录需有效签名。保留 `APP_PUBLIC_PATH` 和优先级更高的 `use_public_path()`。
- 使用项目独占目标和隔离源码，`cargo test --locked -p openrust --lib --test router_on --test router_groups --test startup --test welcome --test api_info --test init --test configuration_cache --test storage_paths --test configuration --test storage --test rebinding_lifecycle --test application_skeleton --test starter_testing` 默认 130 通过，追加 `--features inertia` 后 133 通过。覆盖默认、相对与绝对路径、代码覆盖、空白错误、跨工作目录缓存重建、文件与业务同名、挂载冲突、私有签名与越界、GET/HEAD/Range、子路径和 404/405。无语言配置的独立宿主不因包内翻译隐式开启协商。
- 默认应用普通依赖树没有 Inertia，启用后包含适配器与宏包，首页返回带 X-Inertia 的 Welcome JSON。实际 main 进程首页 Blade、API、健康端点、网站及存储探针均 200。Artisan list、channel:list、route:list 与两次 SQLite migrate 均退出 0，未知命令退出 1。频道列表仅 `default-channel`。
- 对照框架 `crates/http/src/routing/{router,table}.rs`。默认 Web/API 的 `routes(&mut Router)` 返回 `()`。直接调用标准方法、`on`、重定向及 `fallback` 返回 `&mut Route`，`any` 使用上游七个方法。Web 末尾显式 `route.fallback(async || openrust::abort(404));`，Inertia 不追加兜底。无效注册在装配时失败，错误声明不进入路由表，不修改前一条路由。OpenRust 另有 `try_on`、`try_group`、`query` 和作用域内的门面 API。
- 框架 `broadcasting` 测试通过实际 TCP 服务向 `/broadcasting/auth` 发 POST。使用测试认证驱动和本地广播夹具，`private-default-channel` 访客 403、认证用户 200，旧名 `private-example-channel` 对同一用户返回 403。另验自定义频道，不连接外部广播服务。
- 前端从空目录用 Node 24.20.0 执行 `npm ci`、`npm run types:check` 和 `npm run build`，默认只打包 CSS。独立执行 `npm --prefix resources/js ci`、`npm run types:inertia`、`npm run build:ssr` 通过。启动 bootstrap/ssr/app.js，127.0.0.1:13714 的 health 和 render 均 200，响应含 Welcome 的探针标题。@inertiajs/vite 的 SSR 转换未生成对应 sourcemap，影响调试行号，未关闭警告。
- 框架路由、广播、静态存储、模板、Vite、包资源和中间件 11 个目标共 69 项。邮件预览构建信封，删除测试中错误的 unreachable 覆盖，保留模板上下文断言，包资源 7 项复跑通过。Fortify 安装 16 项通过，另验邮件验证策略按用户类型和应用隔离、SQLite 时间精度、应用库消费者。
- 边界：默认首页采用 Blade，Inertia 由框架按功能自动装配。上游示例所用的配置类型、回调线程约束与本项目仍有差异。测试中的独立 configure 调用使用应用的配置加载器和测试环境，不能据此认定完整上游应用无修改运行。以上统计仅对应骨架测试批次，未覆盖后续扩展清单变更或全部驱动。

LR-01 续接分通道 writer：命名栈发布时同时记录成员，forget_channel 逐层失效引用栈并在锁外释放旧句柄。logging.rs 增加两层栈切换文件、旧句柄与独立缓存用例，未运行。

LR-01 对照 7837d40d8 console/mod.rs：新增 command_span(&Context)，按应用上下文身份隔离并随 CapturedScope 恢复，with_ticks 自动走常驻命令路径。schedule_clock 中 span:pass、span:fail、span:daemon 新增断言，未运行。

LR-01 对照 7837d40d8 console/output.rs 与 foundation/console.rs：OutputClosed 标记仅限控制台断管。新增 pipe:write 直接、缓冲、命令失败、子进程错误及主动处理路径，尚未执行。

LR-01 对照 7837d40d8 console/arguments.rs：取消前置选项重排，逐层统计 Count，解析后检测 quiet 冲突；增加 is_global_option。prelude:verbosity 扩展前置与组合选项，嵌套命令与应用入口待集中验收。

LR-01 Unix 信号恢复续接：按 7837d40d8 引入 signal-hook 条件默认行为，按编号跨运行时计数。Artisan、应用关停、dev/test、Worker、Horizon 与框架模式钱包工具已迁移；独立 Tokio 监听器不在计数范围。尚待 Unix 实测。

LR-01 对照 7837d40d8 console/signals.rs：trap 改用 Into<Signals>、FnMut 和 io::Result，ConsoleError 接收 I/O 错误；保留 trap_many、Raw 与嵌套注册倒序。Unix number 直接取值，RunningProcess::signal 仍按发送语义校验。prelude:signal 增加空集合、重复编号和不可捕获信号场景，尚未运行。

LR-01 对照 7837d40d8 console/signals.rs：trap_stop 和 trap_shutdown 复用命令作用域；shutdown 在捕获模式保持挂起。prelude:signal 新增克隆句柄等待，实测待执行；Unix 默认信号处理恢复尚未对齐。

LR-01 对照 7837d40d8 console/progress.rs：接入 spinner、progress、spin、progress_each 和 progress_group，非终端走现有 stderr 诊断通道。依赖解析 cliclack 0.5.8；tests/application_prelude.rs 新增顺序、进度上限、释放取消和静默消费者，未编译或运行。

LR-01 对照 7837d40d8 console/output.rs:626：接入 comfy-table 和固定列数组，保留 table_dynamic；Rust 1.95 经 build_guard 的 cargo tree -p comfy-table --depth 1 解析 7.2.2。tests/application_prelude.rs 补捕获用例，未运行。

LR-01 对照 7837d40d8 console/output.rs:511：line、markup、状态与诊断输出记录首错，ensure_written 取走错误，未取走时命令返回失败。应用命令用例补原样文本和空行，既有样式调用迁至 line_with/new_lines。未运行。

LR-01 对照 7837d40d8 console/markup.rs、color.rs、tests/console_presentation.rs：复用固定版本标记解析与调色板，原始输出路径避免二次解析。tests/application_prelude.rs 增补捕获和静默用例，未运行。

LR-01 对照 7837d40d8 console/output.rs:431：状态消息写标准错误且不决定退出码，-q 保留 error。tests/application_prelude.rs 补普通、-q、--silent 捕获；console_io_tutorial 和 console_progress_async 改用显式样式入口。未运行。

LR-01 对照 7837d40d8 tests/console_verbosity.rs:205：参数解析失败与命令失败分离，静默帮助和冲突选项用例见 tests/application_prelude.rs，进程断言见 tests/feature/main.rs。未运行。

LR-01 对照 7837d40d8 console/output.rs:305：新增 Console::is_interactive、Verbosity 和三级标准错误诊断；tests/application_prelude.rs 增补五档捕获用例，未运行。

LR-01 对照 7837d40d8 console/prompt.rs:23：类型化提示统一返回 PromptError，保留 ConsoleError 来源链。tests/application_prelude.rs 补缺省输入、配置冲突、重复菜单值、密码脱敏和显式取消传播，未运行；终端中断待单独验证。

LR-01 对照 7837d40d8 console/prompt.rs 的 answer 和 tests/console_verbosity.rs:174：显式非交互先于脚本应答，保留问题记录和剩余预期检查。tests/application_prelude.rs 补 -q、-qn、--no-interaction，未运行。

LR-01 对照 7837d40d8 console/prompt.rs：新增 Prompt、PasswordPrompt、Suggest，复用 Question 和脚本队列；tests/application_prelude.rs 增补默认值、脚本顺序和密码脱敏，未运行。

LR-01 对照 7837d40d8 console/prompt/menu.rs：新增 Choice、ChoicePrompt、MultiselectPrompt，测试脚本支持原始枚举值，终端沿用编号输入，搜索使用筛选提示。tests/application_prelude.rs 补菜单类型化消费，AI select_model 调用类型化单选，未运行。

LR-01 对照 7837d40d8 src/testing/console.rs:302：TestCommandResult::exit_code 和 assert_exit_code 采用 u8，断言诊断包含两个标准流。tests/container_registrar.rs 增补命令别名、255 与无效参数路径，AI 网关显式 i32 断言已迁移，均待运行。

## 多组迁移与启动检查

续接 7837d40d8 crates/client/src/http/client/error.rs：在 reqwest 错误转换前提取 timeout、connection_refused、tls、dns 分类，响应保留发送 span 供 json() 标记 decode，录制快照不持有该引用。通知范围收集 Resend／Telnyx 拒绝状态，最终失败时写入摘要。未编译、未实测重试、故障转移及导出。

对照 7837d40d8 crates/core/src/config/opentelemetry.rs 失败分类：HTTP 服务端与客户端状态码、Redis 错误前缀、缓存 JSON 读取、队列错误链、命令退出码和调度信号已写入摘要；未知错误保守使用固定描述。DNS／TLS、延迟解码、邮件及短信分类未闭合。未编译、未验收。

对照 7837d40d8 crates/database/src/db/{sanitize,query}.rs：begin_sql 记录移除注释与字面量的查询文本；SQLite 双引号保守遮盖，嵌套块注释或不支持驱动省略文本。普通、事务、类型化和游标失败路径提取驱动码或 _OTHER，不导出错误原文。三库、占位符、畸形 SQL 及错误链未编译、未验收。

对照 7837d40d8 crates/queue/src/queue/{payload,worker}.rs：Payload::new 和 for_dispatch 捕获 W3C 父上下文，独立 trace 字段不覆盖扩展 trace_context。Queue::fire 恢复父链路、记录消息标识、队列及驱动，SQS 映射 aws_sqs。源码追踪同步队列、普通 Worker 与 isolated_job 子进程均复用此入口；未编译、未实测派发、重试或扩展组合。

对照 7837d40d8 foundation/kernel.rs、foundation/opentelemetry.rs、core/foundation/telemetry.rs 与 client/http/client/sending.rs：复用 HTTP 请求与单次发送 span，接入 W3C 提取及注入、健康检查抑制、方法与路由命名、URL 去凭据和查询值遮盖。框架事件过滤正文及原始错误，暂用静态事件名，尚缺上游安全摘要与脱敏 SQL。未编译、未验收。

续接 7837d40d8 crates/core/src/config/opentelemetry.rs 和 src/foundation/opentelemetry.rs：应用配置段接入 OTEL 端点优先级、禁用、请求头及资源属性解码、六种采样策略，未显式注册提供器时构建 OTLP HTTP protobuf 批量导出器。cargo tree -p openrust-framework --features opentelemetry --depth 0 完成依赖解析。配置缓存含请求头；未编译、未实测缓存或导出。

对照 7837d40d8 src/foundation/{logging,opentelemetry}.rs、tests/opentelemetry.rs，应用和框架新增默认关闭的 opentelemetry 功能。LogLayers::tracer_provider 最后注册生效，LogGuard 显式刷新及关闭提供器，先排除 SDK 递归、框架及依赖事件原文。cargo tree -p openrust-framework --features opentelemetry --depth 0 解析 tracing-opentelemetry 0.34.0，共用现有 SDK 0.33.1。自动导出、框架字段白名单、跨服务传播和组合验收未闭合，未编译、未验收。

续接 7837d40d8 分通道 writer：文件和标准流改为各输出独立惰性队列，堆叠复用相同处理器，队列满继续分发后再报告错误。set_default_driver 和 forget_channel 触发过滤快照刷新，保留不变规则的动态状态，新规则跟踪新建 span。重配已缓存子通道时还需清除引用栈。未编译、未验收。

对照 7837d40d8 src/foundation/logging.rs 的 NonBlocking 和 WorkerGuard，tracing 文本输出按管理器共用有界后台队列，保留现有文件锁、轮转日期和通道格式化；后台错误由下次 flush 返回，标准入口在 ApplicationTerminating 后排空。与上游按通道独立线程不同，慢输出会影响同管理器其他输出。直接通道保持同步。未编译、未验收。

对照 7837d40d8 src/foundation/logging.rs，改为沿默认通道展开活动输出并独立匹配，取消前述共同上限，单次转发给已匹配输出。LogManager::flush、LogGuard::flush 与 Drop 同步刷新缓存通道文件、轮转及标准流，不触发未达阈值的告警缓冲。上游后台 writer 排空、运行中切换配置仍待补。未编译、未验收。

后续在注册时收集 logging.channels 中不同的动态指令，跟踪 span 生命周期、字段更新和进入退出；桥接放行后单次转发，输出按已匹配的规则集合写入。不同于上游并列独立层，当前默认桥接为堆叠输出共同上限，尚待核对默认层外事件、通道运行期重配。未编译、未验收。

续接 7837d40d8 的 EnvFilter：LogLevel::filter 返回 EnvFilter，默认桥接以 with_filter 监听动态选择器，LogRecord 内部携带已匹配指令，同指令输出无需第二次静态匹配。直接通道调用与其他不同指令的输出只匹配静态部分，独立动态输出仍待补。cargo tree -p openrust-framework --depth 0 已解析 matchers 0.2.0；未编译、未验收。

对照 7837d40d8 crates/core/src/config/logging.rs：新增 config::LogLevel、InvalidLogLevel，应用加载 LOG_LEVEL 校验，默认桥接及各输出支持静态 Targets 指令、syslog 别名和 off。TRACE 通过 DEBUG 与 tracing.level 保留来源。尚未覆盖上游 EnvFilter 动态 span 选择器；未编译、未验收。

后续补入 log 门面转发，沿用上游 LogBridge 仅探测级别、实际记录触发过滤的顺序，保留宿主已有 logger。cargo tree -p openrust-framework --depth 0 解析 tracing-log 0.2.0，未编译、未验收。

续接 7837d40d8 src/foundation/logging.rs：标准入口在可解析 LogManager 时自动接入默认通道，无自定义层时让宿主全局订阅器优先。桥接层弱引用管理器，转发 DEBUG 及以上事件、结构化字段和根至叶 span，支持后录字段，略过上游列举的遥测字段。复用同步通道，未实现上游独立异步 writer、目标指令和 log 门面转换。未编译、未验收。

对照 7837d40d8 src/foundation/logging.rs 和 src/container/registrar.rs，Registrar::logging 与 with_logging 依次登记 LogLayers，run_application 在注册后、Provider 启动前安装自定义层，嵌入式应用可显式 init_logging。未注册层时不自动占用进程全局订阅器。cargo tree -p openrust-framework --depth 0 已解析 tracing-subscriber 0.3.23、thread_local 1.1.10、sharded-slab 0.1.7。配置通道桥接、文件刷新、OpenTelemetry 仍待核对。未编译、未验收。

对照 7837d40d8 src/container/registrar.rs 与 http/src/routing/files.rs，Registrar::routing 使用可变 PackageRouting 适配现有消费式 Routing，合并文件及资源后统一解析前缀和健康路径；Registrar::middleware 在应用回调前生效。HTTP 内核推迟到 boot 后读取配置。Windows x64 的实际 HTTP、Artisan 路由缓存及多扩展装配已通过，见[装配实测](#rel-v01-registrar-http)。

对照 7837d40d8 crates/database/src/db/migrations.rs 和 src/container/registrar.rs，db::Migrations::add 支持集合和现有静态迁移切片，Builder 与 Registrar 共用文件名检查。扩展追加前检查已注册组，成功后由 Migrator::application_entries 统一提供给 files、测试库构建标识和 Pennant。保留原有可发布包迁移的覆盖机制。已通过[三库命令、包覆盖和测试库复用](#rel-v01-registrar-migrations)。

对照 7837d40d8 src/container/registrar.rs::events 和 src/foundation/mod.rs::with_events，Registrar 与 Builder 均直接使用应用分发器。完整发现和显式 events().discover 共用 mark_typed_discovery。with_events 从 Provider 启动后前移到应用发现后、Provider 启动前，回调不应依赖 boot 期间才创建的资源。待实测启动事件顺序、重复发现、队列和应用隔离。未编译、未验收。

对照 7837d40d8 cache/src/cache/lock.rs::between_attempts，延迟锁句柄保存显式间隔，首次 block 时交给底层锁或使用通用等待循环。新增 Store::prepare_tags 默认钩子与 Repository、Cache::tags_async，记忆缓存转发准备步骤，Artisan cache:clear 的标签分支改走异步入口。同步 tags 仍要求后端已初始化。未编译、未验收。

对照 7837d40d8 cache/src/cache/drivers.rs，Registrar::cache 通过 CacheManager::extend 注册大小写不敏感的异步工厂，StoreDefinition 提供名称和类型化设置。首次异步操作使用 OnceCell 初始化，任务内按应用与存储名检查递归依赖。现阶段沿用本地 Store 契约；同步标签和锁重试间隔依赖底层实例已创建。待实测并发、失败重试、循环、故障转移和锁恢复。未编译、未验收。

对照 7837d40d8 http/src/session/store.rs::MemoryStore，公开 SessionStore 实现并与 ArraySessionHandler 共用记录。按应用时钟计算年龄，超过有效期才过期，条件更新在锁内完成。memory 采用用户标识排除当前会话，array 保留正文匹配。待实测克隆与独立实例、时间推进、并发注销和加密路径。未编译、未验收。

对照 7837d40d8 http/src/session/{drivers,store}.rs：Registrar::sessions 登记按应用延迟初始化的 SessionStore，沿用 SessionManager 与 StartSession，按请求传递身份、有效期和 Write 模式。保留同步 SessionHandler 工厂。待实测 HTTP 跨请求复用、登录与退出身份、加密、注销竞态、工厂失败后重试和回收。未编译、未验收。

### Registrar 会话工厂与 MemoryStore 的实际请求 {#rel-v01-registrar-session-store}

2027-01-01 用 `6cc46be7d` 的默认框架及 Windows x64、Rust 1.99.0，经 `ApplicationBuilder::with_services` 登记 `Registrar::sessions`。启动时工厂未执行，前两次请求分别注入工厂错误和 panic，第三次初始化成功，两条并发请求共享该实例，后续用 Cookie 读回。存储收到加密负载、IP、User-Agent、60 秒期限及准确的 `Write::New` 和 `Write::Existing`。

实际 HTTP 让旧请求先读到原值而暂停，再在第二条请求注销同一会话。旧请求随后成功返回并尝试条件写入，原记录仍缺失，重新提交旧 Cookie 读不到数据。克隆共享记录、独立实例隔离。前移应用时钟 61 秒后拒绝已过期 Cookie，垃圾回收后即使恢复时钟也无法读回原记录。实际类型化登录写入复合身份 `[1,7]`，退出后身份为空且会话 ID 更新。日志为 `target/tmp/lr06-contracts/session-store-complete.log`。三语 Session 正文沿用既有例证，目标平台和后台组合随发布矩阵。 [三语会话示例](../laravel-rust-navigation.md#lr06-response-and-session-followup)

对照 7837d40d8 notifications/src/mail/drivers.rs，Registrar::mail 接受异步工厂，MailerDefinition 读取命名邮件器的 settings。复用 MailManager 注册表、现有 Transport 及隔离作用域，OnceCell 仅保留成功结果。保留现有 Message 与对象安全 Transport 签名、JSON 反序列化设置，尚非完整上游 Email 契约。已通过[直连、组合、Worker、失败重试与回环传输](../06-06/README.md#rel-v01-registrar-mail-factory)。

LR-01 接口裁决：按 7837d40d8 crates/console/src/console/mod.rs:166，console::Command 供 Clap 类型实现消费 self 的 handle，返回框架 Result<u8>。原对象安全的动态命令改为 console::ArtisanCommand，保持 definition、隔离、交互及运行时派发；现有外部命令实现与生成模板需同步修改导入。此前未发布的 TypedCommand 不保留别名。

对照 7837d40d8 crates/console/src/console/mod.rs::Running 和 CommandResult：命令派发期间按容器绑定普通 artisan 或单命令工具名，其他应用作用域使用 app。结构体宏通过 CommandResult 归一化 ()、u8 和对应框架 Result，函数命令沿用原有错误适配。见[嵌套恢复、跨应用隔离和错误传播](#rel-v01-console-definition-scopes)。

对照 7837d40d8 crates/console/src/console/mod.rs::commands：应用作用域内构造独立 Clap 定义，优先自定义 Artisan 和当前应用缓存，否则复用内置注册函数与静态命令。动态注册在 Artisan 初始化后可见。[程序名、作用域、手写命令及生成模板](#rel-v01-console-definition-scopes)已实测。

LR-01 接口裁决：依据 7837d40d8 foundation/mod.rs:691，with_commands 改为注册阶段的 FnOnce(&mut Commands, &dyn Repository)，使用本项目配置仓库和生命周期线程约束。既有单参数回调依赖动态 Artisan、ConsoleError、调度作用域和生成清单，改用 with_artisan_commands，保留执行时点。同步迁移 bootstrap/app.rs、框架及扩展测试和三语示例，外部单参数调用也须更名。[本机注册与清单复验](#rel-v01-command-http-discovery)。

续对照 7837d40d8 的 macros/core/src/command.rs::expand_impl 和 Commands::add：新增 TypedCommand 适配现有对象安全 Command，在每次派发解析 Clap 参数并调用消费 self 的异步 handle，支持依赖、Console、退出码和 long_running／with_ticks。通过 Registrar::commands 注册。后续以 `Command` 表示消费 self 的结构体契约，动态命令为 `ArtisanCommand`，见[实测](#rel-v01-console-definition-scopes)。

对照 7837d40d8 的 container/registrar.rs::commands 与 console/mod.rs::Commands::discover，增加应用级静态命令集合。Registrar 可单独发现命令，完整发现共用同一去重集合；应用 boot 最终阶段检查静态定义，Artisan 初始化复用定义并另行检查动态回调。不在 HTTP 启动时触发 ArtisanStarting 或加载全部延迟 Provider。[扩展、HTTP 和 Artisan 已验](#rel-v01-command-http-discovery)。

续对照 7837d40d8 的 console/src/console/mod.rs::Commands::discover 与 CommandsInternals::validate：隐藏宏注册项由直接注册改为构造命令，由发现器按 crate 和实际命令名判重并报告两个函数。应用命令回调在发现后执行，可显式替换同名命令。Kernel 缓存前检查单条及完整 Clap 定义。宏与框架需同步构建。[Windows 实测](#rel-v01-command-discovery-failure)区分静态命令的应用启动校验和动态命令的内核初始化。

对照 7837d40d8 的 core/src/task/ticks.rs、console/src/console/{mod,arguments}.rs：Ticks::validate 与启动注册表共用任务定义检查，启动再检查依赖。Artisan::add 递归拒绝 quiet、verbose、no-interaction 对应 ID、长短选项和别名，拒绝同一命令内重名别名。扩展须移除重复声明，内置迁移、填充、密钥生成已改为继承全局 -n。见[周期任务与全局参数](#rel-v01-ticks-global-options)及[命令发现和失败缓存](#rel-v01-command-discovery-failure)。

对照 7837d40d8 的 notifications/src/sms.rs::validate、core/src/config/sms.rs 和 core/src/hash/mod.rs::valid_rounds：骨架优先 SMS_SENDER，未设沿用 SMS_DRIVER，缺省 log。SmsManager 启动检查默认配置和驱动，复用入队配置解析；HashManager 与 bcrypt 生成、验证共用 hash::valid_rounds，保留运行时执行预算。待实测精简应用、缓存配置、自定义驱动、错误连接、Worker、轮数 3/4/31/32（高轮数只检查配置）和预算拒绝。未编译、未验收。

对照 7837d40d8 的 events/src/broadcast.rs::validate 和 core/src/config/broadcasting.rs，骨架接入 BROADCAST_QUEUE_CONNECTION 与 BROADCAST_QUEUE，启动解析默认连接并检查队列配置，两类事件共用 Dispatcher::broadcast_options。待实测自定义驱动、错误配置、分别覆盖、事务提交、立即广播及独立 Worker。未编译、未验收。

对照 7837d40d8 的 notifications/src/mail/{drivers,pending}.rs 和 core/src/config/mail.rs：MailManager 在启动时检查默认邮件器、传输、组合引用和队列连接，Mailer 入队按字段回退到 mail.queue_connection 和 mail.queue。Pennant 通过 Migrator::application_entries 读取所有应用迁移组，类型化存储初始化错误归入 StartupError::Features。待实测组合链、自定义传输、显式路由、独立 Worker、后续组功能表与重复声明、未注册存储。未编译、未验收。

对照 7837d40d8 cache/src/cache/drivers.rs 和 http/src/session/drivers.rs，启动后检查缓存和会话驱动注册及故障转移链，不调用自定义工厂。保留隐式 null 缓存；会话 memory 复用 array。自定义驱动名按 ASCII 小写匹配，原先只靠大小写区分的驱动需要改名。待实测共享后备、循环和空列表、未知驱动、应用扩展、会话读写与清理。未编译、未验收。

对照 7837d40d8 foundation/mod.rs 注册完成后校验驱动的顺序。静态注册冲突及队列配置错误通过内置 Provider 传递启动错误；搜索、工作流驱动检查与队列驱动检查统一在 booted 回调后执行。搜索配置类型和防抖时长不再等到首次派发时检查。未编译；待验证静态冲突、合法与缺失驱动、延迟注册、配置缓存、独立 Artisan 和 Worker。

对照 7837d40d8 foundation/mod.rs 的 Env、RefreshDatabase 和 Queue。try_create 在显式环境或数据库刷新时复用现有配置快照，继承环境保留 Artisan 选环境时机。create 保持延迟加载；boot 复核实际刷新环境，队列驱动校验错误从 ProviderBootFailed 改为 Queue。尚未编译；待实测环境覆盖、配置缓存、加载次数、Artisan --env、生产环境拒绝、三库测试隔离和自定义队列驱动注册。

对照 7837d40d8 src/foundation/mod.rs 和 tests/migrations.rs 的 two_migrations_with_the_same_name_stop_the_application。with_migrations 从覆盖改为追加，原先依赖覆盖的调用方应仅传最终组。根骨架使用 try_create，新增 BootstrapError::Migrations，StartupError 为其类型别名，create 仍返回 Result。MigrationRegistry 的公开单组构造保持不变，Migrator 合并附加组。服务注册及路由仍在异步 boot 阶段检查，完整启动错误分类未关闭。待三库 Artisan 实测重名、跨目录执行、路径筛选、扩展覆盖与 Schema 清理保护。未编译、未验收。

固定对照为 Laravel Rust 应用 `d72b9cec3a1ee5917950983e35148fff3f471321` 与框架 `7837d40d8508957fd0e48a25d0087c851095fcc9`。应用快照使用 `911071d86` 干净归档，叠加与 `e42f580af` 一致的容器源码及本批源码。验收平台为 macOS ARM64、Rust 1.95.0。

### 短信启动错误分类 {#sms-startup-error}

以 `d0d303d7d` 为本地基线。固定 v0.3.0 为缺失的默认发送配置或队列连接返回 `StartupError::Sms`。OpenRust 的短信扩展复用已有验证和应用的启动错误传递，未配置的默认发送方、未注册驱动及非法队列配置由同一变体报告。错误包含默认发送配置名或无效队列设置。 [固定版启动错误](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L1376-L1379) · [固定版短信校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/notifications/src/sms.rs#L39-L57)

Windows x64、Rust 1.99.0。修复前，`startup_classifies_invalid_sms_configuration` 在启用扩展且缺失默认发送配置的应用中得到 `ProviderBootFailed`。隔离守卫的正常测试运行以 101 退出，复现类型差异。

修复后以 `cargo test --locked --offline -p openrust-sms` 跑过 15 项。新用例从真实应用的 `boot()` 检查缺默认配置、未注册驱动、未知队列连接与非法队列名，验证扩展关闭的应用可启动，启用扩展及有效同步队列也可启动。回归使用本机模拟供应商和独立 Worker，Worker 夹具由父测试启动。Cargo 依赖图验证默认关闭和单独启用。框架库、短信库和三个短信测试目标的严格 Clippy 通过，全仓格式和三语内容检查通过。

### 播种器启动错误分类 {#seeders-startup-error}

以 `8091539e8` 为本地基线。固定 Laravel Rust v0.3.0 用 `StartupError::Seeders` 报告同名函数或多个默认播种函数。OpenRust 延用同一变体，并纳入既有类条目与函数的冲突。预先发现的冲突由 `try_create()` 返回，按最终配置发现的冲突由 `boot()` 返回。回调显式返回的 `BootstrapError` 保留具体变体，普通回调错误仍带原始错误和生命周期上下文。 [固定版启动装配](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L1156-L1157) · [固定版播种器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/seeders.rs)

Windows x64、Rust 1.99.0。隔离基线的两个用例分别复现默认函数冲突返回 `LifecycleFailed`、函数与类同名在创建时返回 `ServiceDiscoveryFailed`。同次运行的既有 Artisan 和回滚用例通过。

修复后以 `cargo test --locked --offline -p openrust-framework --test seeder_startup` 执行 2 项，覆盖重复默认项诊断及普通回调错误传播。以 `cargo test --locked --offline -p openrust-framework --test testing_refresh_database -- seeder` 执行 5 项，覆盖创建与启动时同名、最终配置发现、SQLite 的 Artisan 播种与回滚、HTTP 测试事务。框架库和两个测试目标的严格 Clippy、全仓格式与三语内容检查通过。

### 已声明调度的启动校验 {#schedule-startup-validation}

以 `79962cb16` 为本地基线。固定 Laravel Rust v0.3.0 在启动中检查计划任务、目标命令和注入依赖，并返回 `StartupError::Schedule`。OpenRust 在启动回调完成后通过同一份任务校验检查 Provider、发现器和 Builder 已登记的任务。命令名存在性依赖 Artisan 的最终命令表，在静态和动态命令登记后检查。延迟的 `with_schedule_fallible` 仍在 Artisan 收集任务时执行。 [固定版启动检查](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L1273-L1279) · [固定版调度校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/mod.rs#L111-L143)

Windows x64、Rust 1.99.0。隔离基线的两个用例实际复现畸形命令和缺少注入服务时 `boot()` 均返回成功。

修复后以 `cargo test --locked --offline -p openrust-framework --test schedule_clock --test scheduling` 通过 35 项，另有 3 个夹具由父测试进程调用。应用启动覆盖畸形命令、禁止调用内置调度命令、缺少依赖和 `booted` 回调补齐依赖；实际 Artisan 覆盖已登记动态命令的正常列举和未登记命令的退出失败。框架库和两个测试目标的严格 Clippy、全仓格式与三语内容检查通过。

## Inertia 骨架静态检查

- 修复及验收提交 `83450badf7f9c5b2e631e508f04072c69a164db6` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `324d39fa98b1eb50d2c3b78f167700f67eaa976c`。骨架检查允许首页控制器、HTTP 中间件和 Web 路由现有的 `cfg(feature = "inertia")`。根 Provider 和业务目录仍检查独立扩展 crate 引用及直接的 feature 条件装配。隔离副本在允许 Inertia 的文件中分别加入带空白的 Settings `cfg` 与 `cfg_attr`，两次均被拒绝。
- WSL2 Linux x86_64、Rust 1.95.0 经构建守卫执行 `cargo test --locked --offline --no-default-features -p openrust --test application_skeleton --test starter_testing`，5 项通过。增加 `--features inertia --test welcome` 后 45 项通过。实际 HTTP 核对了 `INERTIA_HOME=false` 的 Blade 首页，以及 `true` 时使用当前资源版本访问 Welcome、Web 404 的 Error 组件和 API JSON 404。日志前缀为 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/inertia-skeleton-guard-`。macOS 和 REL-V01 矩阵待复验。

## 通过 Axum 承载应用

- 实现及验收提交 `f343c362b92b0a3973ebaabdb41b2b2777ef7751` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `88f0aac136b333e85be94a936c1c3376900dc446`。新增 `Application::into_router()`，返回可交给调用方监听器的 `axum::Router`。首个请求通过既有 HTTP 内核启动，所有并发请求共享启动结果。成功后沿用现有传输、路由和中间件。启动错误在日志中记录，HTTP 返回不带诊断详情的 500。自建服务器负责连接、监听和进程关闭。旧版只有内部路由组装入口。 [固定上游方法](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L329-L335) · [固定上游启动测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/boot.rs#L31-L62)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust --test application_resolve --test starter_testing --test application_skeleton`，11 项通过。实际 Axum 监听器接收并发健康和业务请求，验证应用只启动一次、启动与请求作用域及请求 ID。配置的启动钩子失败时，两次 TCP 请求均返回 500，钩子仅执行一次。默认骨架的 HTTP 和独立 Artisan 迁移也通过。三语站点构建和两种部署前缀的 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/application-axum-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/application-axum-v030-docs.log`。最终平台组合待复验。

### Axum 探活的启动失败响应

- 实现与验收提交 `f1dbbf9713b5ef8cd96498d6cdcfdd70752e4c79` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `ea63a9991c6d1374b5fed42633291ba9e5aeb7ee`。初始实现把探活与业务请求的启动失败响应都设为 500。现按固定上游为已声明探活路径的 GET／HEAD 返回 503，GET 使用通用故障页面。其他请求沿用 500，诊断写到服务器日志。显式探活路径在创建应用时可读，`with_routing_config` 声明的路径在配置闭包执行后可读。 [固定框架探活实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/kernel.rs#L748-L773) · [固定框架 TCP 契约测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/server.rs#L41-L53)

- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test application_resolve --test health --test health_routing --test encryption`，16 项通过。真实 TCP 覆盖显式及闭包声明的探活、早期注册和后期启动失败、GET 请求带查询串、HEAD 无正文、503 响应请求 ID、业务失败 500、诊断脱敏与启动只执行一次。三语站点构建和两种部署前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/axum-health-tests.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/axum-health-v030-docs.log`。

## 应用加密器

- 实现与验收提交 `ea63a9991c6d1374b5fed42633291ba9e5aeb7ee` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `9bd33c8839546aaa87cbff9ac2fbedfe71ae3bc7`。增加 `Application::encrypter()`，解析容器现有的加密器单例，与请求及 `Crypt` 共用当前密钥和历史密钥配置。OpenRust 在启动阶段配置并注册加密服务，访问器返回 `Result<Arc<Encrypter>, EncryptException>`。固定上游在构建时解析密钥，返回 `Result<&Encrypter, KeyError>`。启动前访问及上游错误枚举细分继续跟踪。 [固定上游方法](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L321-L327) · [固定上游配置测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/config.rs#L200-L236)

- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test encryption --test application_resolve --test starter_testing`，14 项通过。真实 TCP 处理器比较请求、应用及门面返回的加密器实例，覆盖密钥轮换、跨应用隔离及无密钥 HTTP 行为。Artisan 内核运行实际命令并使用同一加密器完成加解密，独立应用验证未启动、缺密钥、无效密钥和不支持的算法。三语站点构建及两种部署前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/application-encrypter-tests.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/application-encrypter-v030-docs.log`。

### 加密密钥配置错误

- 实现及验收提交 `44da7e5c4d34955da59ebdd21b460e033db43ae9` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `ada5943bf462891af2dacbaebc7d564ca6574c57`。`Application::encrypter()` 现在返回 `Result<Arc<Encrypter>, KeyError>`。匹配错误的应用代码须迁移为 `openrust::encryption::KeyError`。与上游对齐缺少密钥、无效 Base64、密钥长度、历史密钥位置和不支持的算法。OpenRust 的动态配置及容器解析仍须表达配置值类型错误和服务解析失败。现有 `Crypt::encrypt*`、低级加密构造器和加密操作继续暴露 `EncryptException`。 [固定上游错误类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/crypt/mod.rs#L525-L561)
- 配置密钥使用标准 Base64 校验，覆盖含多余字符的原本有效密钥，错误只提供类别、长度或历史密钥位置。升级指南说明如何保留已有数据使用的密钥字节。启动前访问仍开放。OpenRust 在启动时选择 `--env`、测试环境和配置缓存，并执行应用的配置与 Provider 回调，启动前与实际入口应使用一致的配置规则。
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test encryption --test application_resolve --test starter_testing`，14 项通过。独立 Artisan 进程生成密钥并保护选定的环境文件。Artisan 内核和真实 TCP 分别核对容器共享加密器、历史密钥轮换与多个应用的密钥隔离。三语站点构建、两种部署前缀下的加密指南及升级指南共 12 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/encryption-key-errors-tests.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/encryption-key-errors-v030-docs.log`。

### 启动前访问应用加密器

- 实现及验收提交 `a09e6739cdabcf4bb1e4faf6f66c6f6f7eaba8e1` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `1977fbe068c38e466c876a8f63e2ae780a1c7ef5`。创建应用后可在启动前读取初始配置并解析密钥，按与启动一致的配置缓存、环境覆盖和编译配置段规则读取。普通启动复用成功加载的配置，Artisan 显式 `--env`、忽略缓存的配置命令及测试环境切换重新选择输入。OpenRust 保留 `Arc<Encrypter>` 以便调用方持有加密器，启动后由容器解析实际服务并反映 Provider 装配。上游的构建期借用见固定方法与配置测试。 [固定框架配置测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/config.rs#L200-L236)
- WSL2 Linux x86_64、Rust 1.95.0，由构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test encryption --test config_cache --test environment_lifecycle --test testing_environment_builder --test application_resolve`，21 项通过。验证损坏缓存修复、缓存密钥、生成的测试密钥、Artisan 环境切换、无效密钥后由 Provider 配置、真实 HTTP 与独立 Artisan。首轮环境生命周期的 HTTP 夹具缺少 `app.locale`，补齐后全部通过。三语站点构建及两种部署前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/early-encrypter-tests-verified.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/early-encrypter-v030-docs.log`。

## HTTP 与 Artisan 共用路由

先用 Prelude 消费者复现，实际 HTTP 请求已能命中 `/hello`，随后同一应用的 `route:list --json` 退出 0 并返回空数组。原因为 HTTP Kernel 转移了应用中的路由表，Artisan 仍从转移前的位置读取。现在由应用持有待装配或活动的路由表，HTTP 内核复用活动表。中间件配置成功后再切换；失败保留待装配表供既有错误路径处理。

`route_catalog_lifecycle` 经真实 HTTP 与 Artisan 内核验收。HTTP 启动前后 `route:list --json -vv` 的内容一致，第二个 HTTP Kernel 可引导同一应用。随后 `route:cache` 实际写入索引，`route:clear` 删除索引。原始反例为 `target/tmp/lr01-p2-skeleton/application.log`，修正验收为 `application-v3.log`。三语路由指南说明从集成测试调用的方式。

## 骨架公开入口

| 固定参考 | 本地骨架及裁决 | 实际证据 |
| --- | --- | --- |
| 应用装配、Provider、配置 | 应用根由源码或独立制品确定，`APP_BASE_PATH` 可显式指定。骨架配置、Provider、包清单在原装配顺序加载。 | 默认安装与幂等重跑见 [P0](lr-01-health-routing.md#p0-macos-初装与实际进程入口)。本批验证应用名称在缓存期间保持，清缓存后读取新环境。 |
| Web、API、频道与探活 | Web 和 API 都通过路由配置闭包装配，默认首页为 Blade，API 直接可用。频道注册由应用选择，根骨架没有默认订阅范例。上游 Inertia 默认前端与本地 Blade 骨架分开跟踪。 | 制品实际 GET `/`、`/api`、GET／HEAD `/up`，在缓存前、加载缓存和清缓存后三次通过。 |
| Prelude 和测试 Prelude | 新增应用和测试常用导入，默认 Web、API 路由实际使用。保留本地 `HttpError`、`RedirectResponse`、`ResponseOutput`、`TestApp` 名称与调用方式。 | 应用 Prelude 定义请求处理器，测试 Prelude 调用 HTTP Kernel、`json!` 和 Artisan。三语页面已接入文档站。 |
| 迁移和 Schema | 迁移与 Seeder 使用编译生成清单。本地 Schema dump 可由迁移从运行时目录加载，上游构建器的 `with_schema(schema!(...))` 使用嵌入式快照。 | 真实 `migrate --force` 创建 SQLite 用户、任务和账本表，`migrate:rollback --force` 回滚用户和任务表。两个编译注册表回归通过。 |
| 套件安装与发布 | 默认根骨架只注册 AppServiceProvider，扩展按 Cargo feature 或编译清单选择。保留显式 Provider 与编译发现两个入口。 | 根应用 `package:discover` 导出空清单。独立宿主启用及 `--no-default-features` 均通过，覆盖 HTTP、命令、发布保护、清单和 SQLite 回滚。 |
| 默认运行与 Artisan | 继续使用 `./main`、`./artisan` 和 `main artisan`。固定上游裸命令和 Tokio／dotenv 初始化顺序差异保留 [P0 裁决](lr-01-health-routing.md#p0-macos-初装与实际进程入口)。 | P0 与应用惰性解析批验证源码和独立制品的退出码和停止信号；本批装载缓存的三个实际服务器均以 0 退出。 |

从 `4cfa59353882aef8bf3a67c9a597de26b88a19d3` 接续，按固定应用骨架的 `HandleInertiaRequests::share` 共享 `APP_NAME` 和会话字符串 `status`，页面读取不到有效字符串时接收 `null`。Rust 1.95.0／WSL2 `starter_testing` 启用 `inertia` 4 项、关闭可选特性 3 项通过。实际应用请求覆盖首页 200、错误页 404、配置应用名及已设置、缺失和非字符串三种状态。三语文档站点构建和六项浏览器检查通过。验收脚本位于 `target/tmp/rel-v01-wsl/lr01-inertia-share/`。

从 `25f6bf3b2637785fec7922f6f1e4f91fbbc0dc80` 接续，按固定骨架接入可选的 Inertia `Error` 组件和 Web 后备路由。后备路由先查找公开资源，已有业务路由继续优先匹配。Rust 1.95.0／WSL2 启用及关闭 `inertia` 的 `welcome` 和 `route_catalog_lifecycle` 各 42 项通过，框架 `package_assets` 2 项通过。路由目录测试首轮漏计已有工作流恢复路由，修正后复验。实际浏览器和协议请求验证 404 状态、本地语言、前端资源加载、API JSON 和已有路由的 405，独立 Node 渲染进程返回含 404 标题的 HTML。TypeScript 检查、客户端及 SSR 构建、三语文档构建和六项浏览器检查通过。验收脚本位于 `target/tmp/rel-v01-wsl/lr01-inertia-error/`。

从 `1014e3ec74ff5f7767956ca670a1df4c185c1f9b` 接续，补齐固定骨架的 `npm run build:ssr` 和 `npm run ssr`。Node 24.15.0 下 TypeScript 检查及客户端与 SSR 构建通过，Inertia 插件报告 SSR sourcemap 警告。WSL2 实际 `main` 与独立 Node 渲染进程验证首屏 HTML 和停止渲染进程后的客户端回退。Vite 开发服务器提供 `/__inertia_ssr`，浏览器验证 CSS 热更新且页面状态保留。文件监听忽略路径限于当前项目，WSL2 挂载盘测试使用 `CHOKIDAR_USEPOLLING=1`。三语站点构建和六项浏览器检查通过。脚本位于 `target/tmp/rel-v01-wsl/lr01-inertia-skeleton/`，原生 macOS 和 REL-V01 最终组合待验。

从 `f576c256acb6b8707b1a72e74cfcaba7db0f39c1` 接续，参考固定骨架 v0.1.2 的 React、Vite、Inertia 中间件与根视图装配。采用显式 `INERTIA_HOME=true` 和 Cargo `inertia` feature 激活新首页，保留 Blade 为默认应用契约。锁定依赖 `npm ci`、TypeScript 检查及 Vite 构建通过。Rust 1.95.0／WSL2 `cargo test --locked --offline -p openrust --no-default-features --features inertia --test welcome` 38 项通过。实际进程运行已构建资源并在浏览器呈现三语首页，验证 `X-Inertia-Version` 请求返回协议 JSON，关闭首页开关实测返回 Blade。三语文档站点构建及双前缀六项浏览器检查通过。脚本位于 `target/tmp/rel-v01-wsl/lr01-inertia-skeleton/`。

从 `1d114058661189cf398a1666659ea98b72b5d8cd` 接续，按固定 Rust 基线将 `Routing::channels` 的默认授权路由注册为 Web POST，启用请求伪造防护、作用域模型绑定及授权响应 `Cache-Control: no-store, private`，保留既有 `with_broadcasting` 公开消费者的 GET／POST 契约。Rust 1.95.0／WSL2 框架 `broadcasting` 关闭可选特性 14 项、启用 Inertia 16 项及 Reverb `transport` 6 项通过，真实 TCP 回归方法拒绝、CSRF 拒绝、有效会话、授权响应缓存头与失败状态，三语站点构建和六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-web/`。

从 `81d52a9f97e3388e9249f50bc6fea20443ca7863` 接续，`Channels` 可直接注册为 HTTP 路由处理器，复用现有驱动连接及应用中间件。独立授权请求采用应用和任务作用域的频道注册表，保持与默认注册入口隔离。Rust 1.95.0／WSL2 `broadcasting` 关闭可选特性 14 项、启用 Inertia 16 项及 Reverb `transport` 6 项通过，真实 TCP 验证自定义 Web POST 匹配、拒绝、有效 CSRF 会话及默认路由并发隔离，独立应用无默认频道注册时亦通过。三语站点构建和六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-route/`。默认授权路由的 HTTP 方法、CSRF 和缓存头差异待按固定基线裁决。

从 `f384b40141ee4aa6e92e1a0a361a085e3d2a44b6` 接续，补齐 `EmailVerification<U>` 与 `Inertia` 的频道消费者。Rust 1.95.0／WSL2 关闭可选特性 `broadcasting` 13 项、启用 Inertia 15 项通过，真实 TCP 使用认证守卫派生用户及已验证邮箱发送入口，并验证实际 Inertia 中间件的版本与请求句柄。访客均拒绝。三语站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-special/`。继续核对 `Channels` 直接注册到自定义 HTTP 路由的固定 Rust 契约。

从 `8c94d2b99478caec7de5d90eed74fcc5f120218f` 接续，频道授权借用原生路由参数及模型查找作用域，支持 `Bound<T>`、`Request::model` 共享查询结果、任意原生 `FromRequest` 正文抽取器及最多 16 参数，并在授权成功或失败后恢复外层路由状态。Rust 1.95.0／WSL2 框架 `broadcasting` 关闭可选特性 13 项、启用 Inertia 15 项及 Reverb `transport` 6 项通过。实际 TCP 验证模型键、记录缺失、正文抽取、16 参数、共享模型查找和外层路由恢复。三语站点构建及六项浏览器检查通过。Inertia 组合首轮因项目内 ext4 验收镜像空间耗尽失败，持 Cargo 锁清理闲置框架编译产物 5.9 GiB 后复验通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-model/`。EmailVerification 与 Inertia 专用抽取器已接入普通路由解析，尚缺频道专项消费者。

从 `2659da6449d8c223b195c65c0be85defb742706c` 接续，类型化频道处理器复用原生路由依赖抽取及请求容器作用域，新增 `Session`、`Authenticated<U>`、`Auth<U>`、`Query<T>` 和应用自定义 `FromRequestParts` 抽取。Rust 1.95.0／WSL2 `broadcasting` 13 项和 Reverb `transport` 6 项通过，实际 HTTP 覆盖 Cookie 跨请求会话保存与读取、有无会话、已认证身份、访客拒绝、请求标头及查询与 JSON 正文组合。三语站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-context/`。原生自定义正文抽取器、模型查找和组合上限仍待核对。

从 `04aafe5356cb70452de7d2e4afd01bd33717d5c3` 接续，类型化频道处理器支持末尾 `Request` 或 `Json<T>` 正文抽取器。请求保留标头及频道参数和已解析模型，沿用原有守卫和原生正文解析。首轮 HTTP 无效频道参数返回 500，修正应用 `Error` 对嵌入 HTTP 异常的状态码读取后复验通过。Rust 1.95.0／WSL2 `broadcasting` 13 项、`native_errors_registration` 4 项、Reverb `transport` 6 项通过，真实 TCP 覆盖 200、403、404、415，真实 WebSocket 及 Artisan 原有验收通过；三语文档构建和六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-request/`。其余请求抽取器和型别化的任意原生抽取器组合仍待核对。

从 `0aaaef54ac48258502d66b33ba8bd6b8653367bb` 接续，类型化频道处理器支持 `Section<T>` 配置抽取，复用应用容器依赖解析，与 `Params<T>` 和 `Inject<T>` 组合。Rust 1.95.0／WSL2 `cargo test --locked --offline -p openrust-framework --no-default-features --test broadcasting` 13 项通过，实际 HTTP 验证配置与服务组合的授权 200 和拒绝 403。三语站点构建和根路径、子路径全部六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-section/`。其余请求抽取器及失败路径仍待核对。

从 `eb604e731b02ddd8c1dfc3208cbea62500de57f0` 接续，类型化频道处理器支持从当前应用容器异步解析 `Inject<T>`，并支持与 `Params<T>` 等参数组合。Rust 1.95.0／WSL2 `broadcasting` 13 项通过，真实 HTTP 覆盖独立服务注入、组合参数的许可与拒绝及无效路径参数。三语站点构建和六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-inject/`。其他请求抽取器及其失败路径继续核对。

从 `248e9f27795302362e4a68e021132a4a9661f767` 接续，类型化频道注册按照固定上游校验完整点分隔段、参数名称及同类型重复模式。参数匹配采用有序捕获并保留现有显式模型绑定与旧门面注册。Rust 1.95.0／WSL2 `broadcasting` 13 项通过，包括无效注册、数字名称参数、真实 HTTP 许可和拒绝。三语站点构建与六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-pattern/`。

从 `1caf1ee236d3a879c7994825c0239ef57728e20c` 接续，类型化私有与在线频道按频道类型和模式分别注册，驱动根据实际频道类型解析授权规则。Rust 1.95.0／WSL2 框架 `broadcasting` 12 项和 Reverb `transport` 6 项通过，实际 HTTP 验证同名模式分别授权和拒绝，原有门面规则及真实 WebSocket 回归通过。三语构建和六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-kind/`。

从 `7af193fceecc46c9b647a70e3c6e686f041cbd54` 接续，新增 `Channels::via` 连接选择并复用广播管理器。Rust 1.95.0／WSL2 的 `--test broadcasting` 12 项通过，真实 TCP 在默认连接为 null 时仍通过明确配置的 probe 连接执行授权，原有默认连接消费者一并通过。三语文档构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-via/`。

从 `ad6ee1dffe4748f46ca41b2fc4875c460c5371f8` 接续，新增 `Channels::presence`、`Member::new`、无参及 Params 异步处理器的 Option<Member> 和 Result 返回，沿用现有认证守卫并要求成员 ID 与认证标识一致。Reverb 驱动消费原生成员并保留既有签名协议。Rust 1.95.0／WSL2 框架 `broadcasting` 12 项及 Reverb `transport` 6 项通过，涵盖真实 TCP 授权、访客拒绝、成员不匹配、真实 WebSocket 订阅和 Artisan 投递。Reverb 首轮失败源于独立夹具缺少 app.locale，补齐后复验通过。三语站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-presence/`。频道类型的同名模式隔离、请求抽取和连接选择继续核对。

从 `4195ad141b70132b9cd672e210978a9afaa92596` 接续，支持固定上游私有频道处理器返回 `bool` 或 `openrust::Result<bool>`，沿现有应用异常管线保留 HTTP 状态。Rust 1.95.0／WSL2 `--test broadcasting` 12 项通过，实际 TCP 覆盖 Result 成功、拒绝 403、应用错误 422 和 500。三语文档构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-result/`。

从 `76217157b90c65a9613b87995cd4700ff52c2cb4` 接续，固定上游 `Channels::private` 的异步无参和 `Params<T>` 入口已接入 `Routing::channels`，安装模板迁移到显式 `&mut Channels` 注册。旧门面注册使用 `with_broadcasting`。Rust 1.95.0／WSL2 的 `--test broadcasting` 共 12 项通过，真实 TCP 验证示例授权、访客拒绝、参数按模式顺序解析、拒绝 403 和无效类型 404，真实 Artisan 列出新注册模式。三语文档构建及六项浏览器检查通过。后续核对 Result 返回、其他请求抽取、presence 及连接选择。脚本 `target/tmp/rel-v01-wsl/lr01-typed-channels/`。

从 `2fb98142b38bb61785b55891cc4ef3c31e317ccb` 接续，核对固定骨架 `src/routes/channels.rs` 的私有频道 `example-channel`。在项目现有可选频道安装器生成模板中加入同名示例，使用当前 Broadcast 注册和默认认证守卫。Rust 1.95.0／WSL2 复制实际模板作为测试应用模块，`--test broadcasting` 共 11 项通过，实际 HTTP 验证已认证订阅 200、访客 403，真实 Artisan `channel:list` 列出该名称。三语站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-channel-example/`。固定上游 Channels 类型化注册入口仍待核对。

上游 Prelude 同时导入 `Json`、`Query`、`Params`、`Valid`、`Authenticated`、路由／重定向／视图宏、模型／日期／字符串等 trait 与派生。这些仍随 HTTP、验证、模型和视图各章节核对。此批只承诺文档列出的 Rust 导入，未把本地同名类型当作其余上游契约。参考 [固定骨架装配](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/app.rs)、[固定 Prelude 指南](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/prelude.md) 和 [固定 Prelude 声明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/prelude.rs)。

实际独立制品使用隔离根目录、环回端口、有效的测试应用密钥、内存会话与同步队列。首轮未提供测试密钥，探活与 API 返回 200、加密 Web 路由返回 500。补齐安装后的必要配置后，用新的 SQLite 文件完成全部正例。原始失败及最终日志均保留。套件独立宿主以 `911071d86` 归档构建，没有装载生产数据或访问外部数据库。

验收证据位于 `target/tmp/lr01-p2-skeleton/`。应用测试为 `application-v3.log` 和 `prelude-final.log`，制品为 `skeleton-runtime-final.log`，包开关为 `package.log`，三语构建与浏览器为 `docs-v2.log`。定向 Clippy 沿用已复现的三个基线 lint 排除，没有新增源码豁免。Linux 64 位生产与 Windows 发布矩阵留待 REL-V01。

## LR-01 Prelude 原生视图数据

- 从 `d39f183a530234a1e5a3f89f5f79e0dc0419cc7a` 接续，核对固定上游 Prelude 与视图 data 宏，新增 `data!`、`View::with_data`，使用现有 ViewValue 的原生转换，支持简写、字符串键、嵌套和缺省空数据。沿用现有单参数 view 公开入口；上游任意 Serialize 输入和延迟序列化错误仍待对齐。补充 Prelude 的 ModelList 与测试 Prelude 的 Job 导入，其专项消费者继续接续。
- WSL2／Linux x86_64、Rust 1.95.0，`--test blade_facade` 6 项通过，实际 HTTP 视图覆盖组合数据、重复键覆盖、原始标识符及视图断言。三语文档构建和六项浏览器检查通过。日志 `target/tmp/rel-v01-wsl/lr01-prelude-data/`。

## LR-01 Prelude 模型列表与任务消费者

- 从 `538f907a8e7c2dfc2de46e71ebf71966eb3b3c1a` 接续。独立测试模块仅导入 testing::prelude，实际 SQLite 查询模型并调用 ModelList::keys，再通过 Job::dispatch_sync 执行已注册的任务。
- Rust 1.95.0／WSL2，`--test typed_queue_job prelude_consumer::testing_prelude_supplies_model_list_and_job_methods` 1 项通过。日志 `target/tmp/rel-v01-wsl/lr01-prelude-consumers/`。沿用上一批三语文档契约。

## LR-01 序列化视图数据

- 从 `468b65420bbced4cb5845db85e0e9b4c2266f171` 接续，核对固定上游 IntoViewData。新增序列化结构体／映射及空值转换和 View::with_serialized_data，保留已有原生 ViewData 直接绑定入口，序列化或者顶层形状失败沿既有创建错误机制在渲染阶段返回。
- Rust 1.95.0／WSL2，`--test blade_facade` 7 项通过，覆盖实际 HTTP 渲染成功、结构体属性、序列化错误和非映射输入的 500、空值和独立渲染失败。三语文档构建及六项浏览器检查通过。日志 `target/tmp/rel-v01-wsl/lr01-serialized-view/`。
- 从 `e413ca5cd2d581b448443cb46cd26b9e788176a1` 接续，核对固定上游 `crates/http/src/view/mod.rs` 的 data 宏。宏借用输入，支持原生值、非 Clone 的 Serialize 结构体、数组、嵌套数据和渲染阶段的错误。宏返回携带错误的 `ViewBindings`，既有 `ViewData` 映射仍可传入 `View::with_data`。固定上游双参数视图函数签名继续核对。
- Rust 1.95.0／WSL2，`--test blade_facade` 7 项通过。HTTP 响应验证混合数据、数组、嵌套结构和失败 500，独立渲染验证序列化错误，原生非有限数仍为 Number。三语文档构建及根路径和子路径共六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr01-data-mixed/`。
- 从 `49f4b1eecc62be4de486d7797884e5bb9fe14a1d` 接续，对齐固定上游 `view(name, data)` 公开函数。开发期已有单参数消费者统一迁移为 `view(name, ())`，同步应用骨架、Inertia、组件生成器、测试及三语示例。结构体、映射、data 宏或空值作为第二参数，保留原生 Blade 对象和非有限数的 `with_data` 入口，二者的底层 JSON 与原生值转换边界在 Prelude 文档声明。
- Rust 1.95.0／WSL2，`--test blade_facade --test view_finder --test view_native_values` 共 18 项通过，覆盖 HTTP 序列化与失败响应、模板定位、并发请求隔离、原生值和 JSON 边界。三语站点构建及六项浏览器检查通过。脚本 `target/tmp/rel-v01-wsl/lr01-view-signature/`。
- 默认应用 `-p openrust --no-default-features --test welcome` 38 项通过，覆盖首页渲染、真实 TCP 内的会话及 CSRF、多语言视图和错误路径。首轮因验收镜像内部仅余 431 MiB 而编译失败，确认构建退出后由 Cargo 回收框架编译产物 6.4 GiB，镜像内部可用 6.8 GiB，重新执行通过。应用、框架之外的全部验收组合仍随专项接续。

## Prelude 的类型化查询

- 实现及验收提交 `999d9f7fd78e39a80a2955b75c172cbe9c74990a` 已推送，远端 `refs/heads/master` 已核实。

- WSL2 Linux x86_64、Rust 1.95.0，由构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test application_prelude --test typed_query --test routing_extractors`，7 项通过。真实 HTTP 验证 `http::Query` 与 Prelude 类型一致、哈希和默认值行为、严格输入拒绝禁用字段，以及查询抽取后正文和其他提取器可用。三语站点构建和 6 项浏览器检查通过。首轮 WSL 镜像空间不足，构建终止后锁定目录并回收 8 个已验收的闲置测试程序，释放 1,694,179,328 字节，复验通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/query-prelude-tests-verified.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/query-prelude-v030-docs.log`。

- 基点 `f69105a171b54c92d3cd75431f7bd676e2a9be04`。`http::Query<T>` 与 Prelude 共同导出原有类型化提取器，对齐上游的条件 `Clone`、`Copy`、`Default`、比较及 `Hash`。原始查询键值读取和类型化 `query_as` 分别承担既有入参契约。旧版 `origin/v0.x:vendor/openrust/framework/src/http/extract.rs` 只有基于反序列化的提取器，当前复用验证感知的 `QueryInput` 实现。条件编译禁用字段同时移除默认值恢复元数据，严格结构继续拒绝被禁用的参数。恢复循环每次重试都删除至少一个当前字段，遵循上游直到无法继续恢复的行为。 [固定框架 Query](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/query.rs#L51-L107) · [固定框架查询恢复](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/request.rs#L212-L282)

## Prelude 的处理器重定向

- 实现及验收提交 `47fd4cd2ff25d9a68f6e70217dc00bdad9c58c0c` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `83945925bc4ce7821d7da1a9f25ad572d80d6ccf`。`http::redirect!` 与 Prelude 导出同一宏，可按具名或位置参数生成重定向。`http::Redirect` 复用框架响应头验证，支持 `with_header` 和 `with_headers`，同名值以后写入者为准。类型化 `with_fragment` 按固定上游仅消化开头的 `#`，编码片段中的空格和非 ASCII 字符，并保留片段内的 `#`。PHP 适配的 `RedirectResponse` 继续支持从带前缀的值提取片段。旧版 `origin/v0.x` 对照为 `support/uri.rs` 的 URI 片段方法。 [固定框架重定向](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/redirect.rs)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test application_prelude --test handler_urls --test typed_redirect_navigation --test urls`，15 项通过。真实 TCP 验证宏的具名参数、响应头覆盖与非法头的 500 响应，以及 `Location` 和 HTML 回退链接使用相同的片段编码。原有回跳、预期目的地、会话闪存及 Artisan 生成链接通过复验。旧 URL 测试夹具起初被默认主机策略拦截，随后显式允许夹具使用的主机并通过复验。三语站点构建及两种路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/redirect-prelude-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/redirect-prelude-v030-docs.log`。

## Prelude 的路由参数集合

- 实现及验收提交 `3b66aa8f740b51ec33e1030a5be4a9dce2ea719a` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `b36be6cac10850ae7223336c81d52725a7130837`。单个参数表达式直接交给 `RouteParams`，所以 `route!` 和 `redirect!` 共用单值、元组和具名集合的解析路径。已有的位置参数序列、具名参数语法和无参调用继续走各自分支。`url::route!` 与 Prelude 同时提供路由宏。旧分支 `origin/v0.x` 未找到同名处理器宏或参数 trait。 [固定框架路由宏](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/url.rs#L10-L63)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework -p openrust --test handler_urls --test application_prelude --test implicit_route_model`，10 项通过。真实 HTTP 验证单个元组、模型参数切片与重定向参数数组，Artisan 使用借用向量及末尾逗号生成链接。既有位置参数、具名值与路由模型消费者通过复验。三语站点构建及两种路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/route-param-bag-tests.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/route-param-bag-v030-docs.log`。

## Prelude 的 Axum 请求提取

- 实现及验收提交 `127224e0e26f9df26dad8291f3759126f9305c22` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `449ef0c6e66b4bbdfaf65a7674189465257bc940`。`Authenticated<U>` 支持 Axum 的 `FromRequestParts`，复用请求用户解析和类型检查。与 `Query<T>` 共用可取消的请求部件借用，保留后续抽取器的输入。`Valid<T>` 支持 Axum 的 `FromRequest`，复用授权、解码与验证。在应用作用域使用当前工厂，独立 Axum 使用与查询相同的默认工厂。旧版 `origin/v0.x` 对照见 `http/extract.rs` 的 `Validated<Json<T>>`。 [固定框架认证提取](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/auth/guard.rs#L287-L306) · [固定框架验证提取](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/mod.rs#L2737-L2769)
- WSL2 Linux x86_64、Rust 1.95.0，由构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework -p openrust --test native_request_guard --test application_prelude --test typed_query --test routing_extractors`，9 项通过。独立 Axum 测试走真实 TCP，覆盖 200 成功、访客 401、错误身份类型 500、验证失败 422 JSON，以及认证之后的请求头和正文抽取。OpenRust 原生守卫、多应用隔离、查询取消和 Artisan 消费者通过复验。三语站点构建及两种路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/axum-extractors-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/axum-extractors-v030-docs.log`。

## 测试 Prelude 的 Artisan 调用

- 实现及验收提交 `b71d9c18c481de97ef626594afdd81607ba3ebb8` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `f7a23dcee6b3b0a63b15ae9f0ba4d974543ce37e`。`testing::prelude` 导入 `MakesConsoleRequests`，给 `Application` 提供 `command` 和 `command_args`。复用 Artisan 内核和既有 `TestCommand` 结果，公开的异步调用取得退出状态、标准输出和标准错误。字符串入口拆分引号和转义，逐项入口保留 `OsString`。上游的可配置命令构建器、交互提示和信号脚本继续核对。 [固定框架测试命令](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/console.rs#L52-L107)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test application_prelude --test test_app --test console_artisan_call_arguments`。16 项通过，2 个进程夹具由父测试调用。测试 Prelude 的消费者通过实际 Artisan 核心验证引号、空格、字面变量、原样参数及错误状态。旧的真实 TCP 夹具缺少 `app.locale`，在进入 Artisan 参数断言前返回 500。给夹具提供语言后，HTTP 参数成功及 422 均通过。三语站点构建及两种部署前缀共 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/console-testing-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/console-testing-v030-docs.log`。

## 测试 Prelude 的数据库断言

- 实现及验收提交 `1f53b2c9e266b8d2192f0b4b1ded450677205161` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `aa5a1e485431b50f47b8c54bcf3554e643435843`。在 `testing::prelude` 导出 `InteractsWithDatabase`，应用级断言覆盖行存在性、行数、空表及模型主键。断言可指定连接并从写库读取，列值匹配支持空值、布尔值、定点小数和 JSON。模型主键复用现有数据库参数绑定和模型的连接。测试播种复用应用的现有测试事务和播种去重，本地固有方法继续返回 `Result`，trait 入口在失败时使测试失败。旧分支 `origin/v0.x` 固定于 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf`，对应测试模块没有应用级断言，复用当前主线 TestApp 查询构建器与播种实现。 [固定上游数据库测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/database.rs#L71-L179)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test application_prelude --test testing_refresh_database`，24 项通过。定向消费者通过 SQLite、本机 Docker MySQL 与 PostgreSQL 核对测试事务可见性、具名连接、空值、布尔值、数值、JSON、未知列失败及最近匹配行的诊断。SQLite 同时验证模型主键、测试播种与 HTTP 结果，三库套件覆盖实际迁移、Artisan 和测试库回收。三语站点构建和两种部署前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/database-assertions-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/database-assertions-v030-docs.log`。

## Artisan 交互测试

- 实现及验收提交 `d9375973399869c4d08a0dd33e8b3f8836c42f4b` 已推送，远端 `refs/heads/master` 已核实。

- 基点 `2d590e8d8489b8213c8876559b87c2165c84aee9`。`MakesConsoleRequests` 返回可等待的 `TestCommand`，加入文本、确认、隐藏输入、单选、多选以及命令信号脚本，结果类型迁移为 `TestCommandResult`。OpenRust 菜单接收 `Into<serde_json::Value>`，测试选项沿用正式菜单的数据类型。脚本复用正式 Artisan 内核与问答校验，模拟信号通过命令订阅作用域投递。旧分支 `origin/v0.x` 未找到对应测试构建器，复用当前主线问答与信号实现。 [上游构建器与结果](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/console.rs#L52-L456)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust -p openrust-framework --test application_prelude --test test_app --test console_artisan_signals --test console_style_questions`，18 项通过，4 个隔离夹具由父测试调用。应用消费者覆盖五种应答、未提供必填应答、隐藏输入错误脱敏、信号投递及未处理信号。原生信号与问答回归覆盖独立 Artisan 进程、真实 HTTP、终端及嵌套信号。HTTP 问答夹具显式配置语言。三语站点构建及 12 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/scripted-console-tests-verified.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/scripted-console-v030-docs.log`。
