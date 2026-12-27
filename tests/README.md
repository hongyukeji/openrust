# 应用测试

从仓库根运行。macOS、Linux 使用 `./scripts/check`，原生 Windows 使用 `.\scripts\check.bat`。两个入口都调用 [构建守卫](../scripts/build_guard.py)。同一任务复用独占工作流，修改项目的安装和生成测试需要隔离源码。

```sh
./scripts/check --workflow layout -- python3 -B scripts/build_guard_test.py
./scripts/check --workflow layout -- python3 -B scripts/rust_naming.py
./scripts/check --workflow app-http -- cargo test --locked -p openrust --test welcome
./scripts/check --workflow app-http -- cargo test --locked -p openrust --test feature
```

运行默认应用测试套件或单独运行 `--test passport_install` 前，请启动 Docker 并准备本地 `mysql:8.4` 镜像。Passport 安装测试通过 [MySQL 夹具](../scripts/fixtures/mysql_acceptance.py) 启动临时实例，在独立源码中安装、重编译并验证 Passport 和 Sanctum。已由该夹具启动时复用当次实例。缺少 Docker 或镜像时测试会报错，不会跳过或转用开发库。

## 隔离验收

需要再次构建应用或生成示例消费者的测试使用 [独立清单](acceptance/Cargo.toml)。该清单独立锁定测试所需的 JSON、SQLite 和系统调用依赖，避免普通应用测试重复安装或重编不同特性。先准备当前候选源码的干净快照，包含三语文档，不含 `.git`、`.env`、构建缓存和业务数据。下面以 `target/tmp/test-matrix/src` 为例。同一工作流串行执行，保留守卫分配的缓存目录。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked -p openrust --test optional_features --test localization_resources --test maintenance_http
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test environment -- --test-threads=1
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo fmt --manifest-path tests/acceptance/Cargo.toml --check
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo clippy --locked --manifest-path tests/acceptance/Cargo.toml --all-targets -- -D warnings
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo build --locked -p openrust-horizon --example horizon-acceptance
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml -- --test-threads=1
```

`optional_features` 检查未安装扩展时的根依赖图。独立套件中 `--test webhook_features` 实际构建四种组合并执行 Artisan，`--test tutorials` 从三语正文提取示例并交给应用或框架编译运行。请求教程中的数据库规则要求隔离 MySQL。上述命令通过既有 Docker 夹具注入独立实例，缺少该夹具会报错。两个清单都要检查。

### 官方扩展生命周期

[`extension_management`](acceptance/tests/extension_management.rs) 从真实 Artisan `install:list` 核对完整清单。默认逐项验证 48 个可独立安装的扩展，涵盖追加安装、停用、重装、适用的依赖拒绝与包发现、真实 HTTP、配置及业务数据保留。SMS 还会运行数据库 Worker。设置逗号分隔的 `TEST_EXTENSIONS` 可复跑指定扩展，例如 `TEST_EXTENSIONS=sms,inertia`。

在构建守卫测试输出目录之外准备固定、独占且无 `.env` 的隔离源码。安装器在源码快照内复用 Cargo 预检缓存，每项使用独立的临时 SQLite 和运行目录。守卫的 `--disposable` 管理运行目录。测试只连接本地应用与夹具。

```sh
RUSTUP_TOOLCHAIN=1.99.0 ./scripts/check --workflow extension-lifecycle --source target/tmp/extension-lifecycle/src --disposable -- \
  cargo test --locked --manifest-path tests/acceptance/Cargo.toml \
  --test extension_management -- --exact lifecycle --test-threads=1 --nocapture
```

原生 Windows 使用 `.\scripts\check.bat`，并在启动守卫前设置 `RUSTUP_TOOLCHAIN`。若 MSVC 链接器处理隔离源码的扩展路径时报 `LNK1181`，在当前 PowerShell 会话为验收指定 Rust 自带的链接器。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.99.0'
$sysroot = rustc --print sysroot
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = Join-Path $sysroot 'lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe'
```

### CMS 性能基线

`cms_performance` 在干净快照构建无后台界面的 CMS 发布应用，使用独立 SQLite 和 Docker 中的 MySQL、PostgreSQL。准备本地 `mysql:8.4` 与 `postgres:18` 镜像，在没有其他重型构建或浏览器验收时串行测量。用例自动调度两个本机应用进程和独立 Worker，临时修改快照中的宿主来采集 SQL 和模拟任务领取后进程中断。详细数据与回归预算见 [CMS 验收账本](../.agents/project/audits/cms.md#performance-baseline)。

```sh
./scripts/check --workflow cms-performance --source target/tmp/cms-performance/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test cms_performance -- --test-threads=1 --nocapture
```

### 博客批量审核与人工重试

`admin_reviews` 构建 Admin 与博客，在临时 SQLite 中启动 HTTP 和独立数据库 Worker。作者送审两篇文章，管理员提交批量退回，入队后撤权，恢复权限后通过 Artisan 重试。核对失败回滚、原回执更新、作者消息和重复重试。无需浏览器。

夹具通过 `APP_DISABLED_RUNNERS=queue,schedule` 让独立 Worker 控制领取时点，同时验证未执行时取消、重复取消、失败项游标、权限变化和完成后的冲突。取消不得产生失败任务或作者审核通知。

另验生成客户端时，将 `ADMIN_CLIENT_DIR` 指向根 `target/tmp/` 内已安装 `openapi-typescript`、`openapi-fetch`、`typescript` 的独立目录，使用支持原生 TypeScript 的 Node。相同命令会额外启动一套全新数据库与进程，执行 `admin:openapi`、严格类型检查和 `fixtures/admin/jobs.mts`，通过管理接口取消和重试。

```sh
./scripts/check --workflow admin-reviews --source target/tmp/admin-reviews/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_reviews -- --nocapture
```

### Admin 第一方跨子域登录

在独占的干净源码快照中单独执行。需要 Node.js 24 与已安装 Chromium 的 Playwright。Node 无法直接解析 `playwright` 时，可将 `ADMIN_PLAYWRIGHT_MODULE` 指向本机 Playwright 包的绝对路径。沿用前面的独占工作流，将快照路径替换为本次路径。

```sh
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- cargo fmt --manifest-path tests/acceptance/Cargo.toml --check
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- cargo clippy --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --all-targets -- -D warnings
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_spa -- --nocapture
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links --test admin_menus -- --nocapture
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_components --test admin_hooks -- --nocapture
```

`admin_links` 使用博客文章和论坛主题，核对有效详情与编辑链接、歧义编号、筛选保留及撤权后的页面与直接 API。同一组合制品另验登录与失效恢复、工作台和个人待办。每个测试使用独立的临时 SQLite，两个同角色管理员核对本人待办的编辑、预览和跨账号拒绝。另验 390px 个人资料保存、本人改密和重新登录。

`admin_links` 的 `team_tasks_follow_the_current_assignee_only`、`blog_categories_move_only_visible_editable_drafts` 和 `blog_search_pages_use_only_visible_revisions` 分别验证团队任务改派、博客移类及发布撤稿、中文检索与翻页。每例启动两个独立应用进程。SQLite 直接用上面的命令。MySQL 和 PostgreSQL 的容器各自只有一个临时数据库，每次仅对一个用例运行夹具，勿在同一夹具内并发迁移。设置 `ADMIN_PLAYWRIGHT_MODULE` 指向本机 Playwright 包。以下示例替换末尾用例名可复跑其余路径。

```sh
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_search_pages_use_only_visible_revisions -- --exact --nocapture
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- python3 -B scripts/fixtures/postgres_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links blog_categories_move_only_visible_editable_drafts -- --exact --nocapture
```

`admin_menus` 在独立站点执行迁移、授权和配置缓存，使用真实浏览器调整菜单并在本地应答外链。默认使用临时 SQLite。将 `python3 -B scripts/fixtures/mysql_acceptance.py --` 或 `python3 -B scripts/fixtures/postgres_acceptance.py --` 放在守卫与 Cargo 之间，单独运行 `--test admin_menus` 可复验两种服务器数据库。测试检查菜单排序、移除、重新添加、旧快照和当前会话撤权。

单独运行 `--test admin_menus` 并使用测试参数 `-- catalog_bookmarks_require_visible_authorized_pages --exact`，可定向验证未知编号、有效书签和撤权后的浏览器提示及 API 403。该用例固定使用独立 SQLite。

`admin_profile` 使用独立源码副本临时装配 Fortify 的用户套件和纯 API 后台，验证未授权、宿主只读、修改邮箱和重新验证。测试复用套件的 SQLite、实际 HTTP 与内存邮件，`admin/profile.fixture.rs` 只追加到该副本的 `starter_ui`，不改变宿主依赖。先准备好依赖缓存，再执行以下命令。

```sh
./scripts/check --workflow admin-spa --source target/tmp/admin-spa/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_profile -- --nocapture
```

`admin_components` 从三语文档提取页面、同源组件、表单和插槽示例，重编临时应用，验证浏览器、宿主定制、字段权限、送审跳转与撤权。`admin_hooks` 逐次重编错误配置并用 Artisan 验证启动失败。两个目标都会修改隔离源码，按上面的命令依次运行。

`admin_spa` 先构建应用默认跨域策略，再在快照中修改宿主中间件和 CORS 配置并重编，还原两处源码。两次均使用独立 SQLite、临时会话与真实的无界面后台。`tests/admin/spa.mjs` 使用 `*.admin.localhost` 访问回环地址。核对默认拒绝、其他来源拒绝、可信来源登录、令牌轮换及退出。不要同时运行其他改写同一快照或使用同一构建目录的任务。

## 放置位置

| 目录 | 职责 |
|---|---|
| `unit/`、`feature/` | 应用单测和功能测试，保留生成器使用的入口 |
| `foundation/`、`configuration/`、`installation/` | 骨架、容器、配置、环境及安装 |
| `console/`、`generators/` | Artisan 和代码生成 |
| `http/`、`auth/`、`frontend/` | 请求、路由、身份、模板与前端 |
| `database/`、`cache/`、`queues/`、`storage/` | 数据库夹具、迁移、缓存、队列、存储 |
| `broadcasting/`、`notifications/`、`logging/`、`localization/` | 广播、通知、日志、翻译 |
| `admin/`、`moderation/`、`webhooks/`、`extensions/` | 后台、审核、Webhook、其他扩展及组合验证 |
| `support/`、`fixtures/` | 共享助手、宿主和静态夹具 |
| `upstream/` | 固定上游契约 |

## 新增与迁移

新增行为回归采用 Rust。通用工程脚本放在根 [scripts/](../scripts/)，守卫及交付检查的自测与脚本放在一起。包内部测试归所属 crate。分目录的应用测试在根 [Cargo.toml](../Cargo.toml) 注册 `[[test]]`。独立宿主和安装验收由 [验收包](acceptance/Cargo.toml) 发现，也可在该清单为单项测试指定依赖的 Cargo 功能。用 `cargo test --test <名称>` 选择目标，用 `-- --list` 核对其中的实际用例。应用现有的 `unit/main.rs`、`feature/main.rs` 和库内 `unit/mod.rs` 保留各自的入口。

历史账本中的命令对应当时提交。当前的进程和数据库工程夹具位于 [scripts/fixtures/](../scripts/fixtures/)，Rust 验收共用的宿主、数据库与 HTTP 辅助代码位于 [tests/support/](support/)。后台个人资料验收使用 Cargo 目标 `admin_profile`。

### Settings

分别运行应用测试的开关模式。三语教程从当前候选快照提取，默认使用 SQLite。将下面的 `mysql` 换成 `pgsql` 或 `sqlite` 可切换数据库，`--redis` 按需添加。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked -p openrust --test settings_install
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked -p openrust --test settings_install --features settings
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- python3 -B scripts/fixtures/settings_coordination.py --driver mysql --redis -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test tutorials settings -- --nocapture
```

### 数据库夹具的生命周期

独立套件中的 `database_fixtures` 使用本机 Docker 的 `mysql:8.4`、`postgres:18`、`redis:8` 镜像，分别启动两组互相隔离的进程。检查临时挂载、成功、失败、取消、退出码、标签回收及另一实例的存活状态。完整运行独立套件时也需准备这三个镜像。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test database_fixtures -- --test-threads=1
```

### 日志、表单请求和规则

日志验收在应用中启用 Pail，直接运行三语示例。生成器验收需要 Rust 1.99.0 的 rustfmt，实际调用快照的 Artisan，记录每条命令和每份生成源码的 SHA-256，编译后通过 HTTP 检查行为。报告位于快照的 `target/tmp/*-generator-commands-*.json`。完整运行独立套件也需要这一组件。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test tutorials logging -- --exact --nocapture
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test tutorials generated_form_requests_and_rules -- --exact --nocapture
```

### Blade 的真实应用与原生块

在上述隔离源码中串行运行。算术用例由应用编译 [HTTP 验收夹具](fixtures/blade-arithmetic/http.rs)，在测试专用目录运行二进制副本，使 Artisan 启动脚本可在 Windows 替换 Cargo 目标目录中的程序。原生块使用 [独立包和模板](fixtures/blade-native)，需要已安装 Rust 1.99.0 且 Cargo 本机已有锁定依赖。构建与部署日志保留在快照的 `target/tmp/blade-native-<pid>/`，一次性消费者和部署目录在退出后删除。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test blade -- --test-threads=1 --nocapture
```

### Artisan 真实终端

在 Unix 主机的独立伪终端中检查树形输出、进度动画、分区编辑器、样式、动态接口和标准错误流。每个测试通过当前测试二进制启动原有 Artisan 子进程，保留固定样本及取消后的终端属性检查。加 `--nocapture` 可在守卫日志中读取逐例 JSON。Windows 控制台仍按原生专项验收。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked -p openrust-framework --test console_tree_helpers --test console_progress_tutorial --test console_section_editors --test console_style_questions --test console_style_interface --test console_error_style --no-fail-fast -- --nocapture
```

在 Unix 上，应用自身的 `artisan_entry` 还会启动真实二进制，修改安装选项后取消并对照完整文件快照，检查邮件和通知生成、18 种语言的帮助及错误、两个语言目录的发布保护。使用守卫的临时应用目录，不读写开发数据库。应用和框架共用 [PTY 支持](support/pty.rs)。`libc`、`rustix` 仅作为应用的 Unix 测试依赖。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked -p openrust --test artisan_entry --test localization_resources --no-fail-fast
```

### Search 和 Scout

独立套件中的 `search_database` 从同一锁文件编译框架和 Scout，依次启动临时 MySQL 8.4 和 PostgreSQL 18。无需再手动查找三个测试二进制。缺少本地镜像、独立容器标识或回环数据库地址会失败。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test search_database -- --nocapture
```

每库核对框架搜索、模型写入及 Scout 的实际通过数，分别为 3、1、3 项和 6、1、3 项。Scout 串行执行，避免共享表的生命周期相互干扰。

框架的 Meilisearch、Typesense 和 Turbopuffer 测试目标需要 `search` feature。运行 Meilisearch 的真实 Hugging Face 用例前，使用独占 Meilisearch 1.15.2 实例，给该实例提供 `sentence-transformers/all-MiniLM-L6-v2` 模型文件或网络访问。将 `TEST_MEILISEARCH_URL` 和 `TEST_MEILISEARCH_KEY` 指向该实例。测试经 Artisan 建立索引和导入数据，验证真实向量、HTTP 语义排名与索引删除。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked -p openrust-framework --no-default-features --features search --test search_meilisearch -- --include-ignored --exact managed_hugging_face_embeds_documents_and_ranks_http_results
```

### Horizon 进程验收

在同一工作流中先构建真实应用再运行独立清单。需要本地 Docker 的 `redis:8`，每个场景使用独立的临时实例和应用目录。只改测试时可复用同一源码对应的应用二进制。完整独立套件也要先构建这个示例。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src --batch -- cargo build --locked -p openrust-horizon --example horizon-acceptance --next cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test horizon -- --test-threads=1 --nocapture
```

安装与定制保护、命令处理器和输出回调使用真实子进程。监控循环、Worker 信号和孤儿清理依赖 Unix 进程语义。Windows 进程验收保留包内 PowerShell 入口。

`horizon` 还包含普通和快速 Master 重启、轮询及阻塞领取时的所有权变更、Redis 和文件命令队列、Supervisor 控制与扩缩容。可在测试命令的 `--` 后追加 `master::`、`ownership::`、`custom::` 或 `supervisor::` 分组筛选。Master 进程树、暂停接管与自定义队列使用 Unix 信号。独立清单的 Redis 客户端和 UUID 仅用于测试。

默认由启动器分配实例。在无 Docker 套接字的 Linux 隔离网络中，可为单个场景提供专用的一次性 Redis 8，将 `HORIZON_REQUIRE_REDIS=1`、`HORIZON_ACCEPTANCE_REDIS_DIRECT=1` 与 `HORIZON_TEST_REDIS_URL` 一起传给该场景。每次只运行一个场景，结束后由外层夹具回收实例。禁止传入业务或开发用 Redis。

`promotion::` 四个场景会另外创建隔离的 Docker 网络和主从节点，不使用外部 Redis。测试通过 TCP 代理切断已有连接，覆盖原令牌恢复、令牌丢失或替换及长时间故障。`process::lifecycle` 在 Unix 上启动实际仪表盘和进程树，验证一分钟重启冷却，最后停止本组 Redis。直连此场景时只允许可丢弃且关闭持久化的独立实例，验收会发送 `SHUTDOWN NOSAVE`。完整浏览器验收需使用 Node.js、Playwright 和 Chromium，将 `HORIZON_TEST_BROWSER=1` 传给上述命令。可用 `DOCS_PLAYWRIGHT_MODULE` 和 `DOCS_BROWSER_PATH` 指定本地路径。

### Pulse 与 Telescope

同一份干净源码、同一个工作流先构建示例，再运行独立清单。需要本机 Docker 中的 Redis 8、MySQL 8.4 和 [Mailpit 固定镜像](support/docker_service.rs)，以及 curl、Node、Playwright 和 Chrome。按 Horizon 浏览器验收设置 `DOCS_PLAYWRIGHT_MODULE`、`DOCS_BROWSER_PATH`。测试不读取应用的开发数据库。MySQL 由仓库的临时夹具启动，不要传入自己的数据库地址。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src --batch -- cargo build --locked -p openrust-pulse -p openrust-telescope --features openrust-telescope/redis --example pulse-acceptance --example telescope-acceptance --example telescope-sensitive --next cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test pulse --test telescope -- --test-threads=1 --nocapture
```

单独复跑时选 `--test pulse` 或 `--test telescope`。后者用 `worker::` 过滤四组真实 Worker 回归，覆盖 SQLite、MySQL 与 database、Redis 队列的交叉组合。服务和 Worker 日志保存在该快照的 `target/tmp/telescope/`。

### Redis 恢复与 Sentinel

守卫中使用隔离源码。先在本机 Docker 准备 `redis:8` 及 [恢复测试的固定镜像](acceptance/tests/redis_topology.rs)。以下入口一次构建两个框架测试目标，创建临时容器，在回环端口实测读写恢复、单哨兵切换和三哨兵多数派。无需开发 Redis 的地址或密码。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test redis_topology -- --test-threads=1 --nocapture
```

### 队列监听器、防抖恢复和 Redis 断连

使用隔离源码、本机 Docker 的 `redis:8` 和守卫工作流。下列入口生成事件和监听器并以严格警告编译外部消费者，使用临时 SQLite 和文件缓存运行两种队列恢复流程，再用独占容器验证 Redis 断连后的两种退出策略。测试自行构建所需的应用和测试目标，按 Cargo 报告选择同一批次的可执行文件和依赖。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test queue -- --test-threads=1 --nocapture
```

### Artisan 三语示例

在隔离源码中执行，需安装 Rust 1.99.0 的 rustfmt 组件。每种语言读取 85 个示例并在根应用运行 85 项消费者测试。[断言模板](acceptance/tests/tutorials/artisan/)按章节划分，`// snippet` 后依次是文档锚点和当前章节内从零开始的 Rust 代码块序号。非交互复验时不设置 `FORMAL_PROMPT_TTY`、`FORMAL_QUESTIONS_TTY` 和 `FORMAL_CHOICES_TTY`。这三个变量用于单独验证终端输入。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test tutorials -- artisan --exact --nocapture
```

### Redis 集群写入确认

使用本机 Docker 中的 `redis:8`。先运行 Rust 代理的分段收发测试，再用同一缓存构建代理并执行 7 项集群测试。脚本创建独占网络、临时容器和两个相互独立的集群，只发布回环端口。每个过滤器必须命中且通过一项测试。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --bin redis-cluster-proxy
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- sh tests/cache/redis_cluster.sh
```

### 独立包宿主

[宿主验收](../vendor/openrust-framework/tests/fixtures/package/verify.rs)在隔离源码中从根锁文件初始化独立工作区。已有独立锁文件时仅按锁定版本构建。使用本地 `mysql:8.4` 验证 MySQL 和 SQLite，不能连接开发库。先运行宿主验收，再运行工作区的包别名与应用隔离测试。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- python3 -B scripts/fixtures/mysql_acceptance.py -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test package_probe
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo +1.99.0 test --locked --offline --workspace --features package-probe-app/package --manifest-path vendor/openrust-framework/tests/fixtures/package/Cargo.toml
```

默认和启用 `package` 两种宿主均由测试构建。还可通过 `PACKAGE_PROBE_EXCLUDED` 传入其他关闭模式的宿主，使用平台 PATH 分隔符。每个关闭模式都要检查残留包清单下路由、命令和资源不可用，再核对重新发现结果为空。

### 数据库 TLS 与快照

[database_tls](acceptance/tests/database_tls.rs) 共用同一个框架测试程序，使用本地 Docker 的 `mysql:8.4` 和 `postgres:18`，分别启动回环端口及独占内存数据目录。在隔离源码中执行，两个变量换成包含 MySQL 8.4 的 mysql、mysqldump 和 PostgreSQL 18 的 pg_dump、pg_restore、psql 的目录。MySQL 需要支持 `--ssl-mode` 的原生客户端。

```sh
TEST_MYSQL_CLIENT_BIN=/path/to/mysql/bin TEST_POSTGRES_CLIENT_BIN=/path/to/postgresql/bin \
  ./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test database_tls -- --test-threads=1 --nocapture
```

按需在 `--` 后追加 `mysql` 或 `postgres` 单独筛选。完整检查应有五个实际通过的框架用例。未指定客户端目录时仅验 MySQL 证书链与服务器身份、PostgreSQL 传输模式和双向 TLS。完整模式另验 MySQL 双向 TLS 与 Artisan 快照、PostgreSQL 的 SQL 和归档恢复。拒连端点用于验证失败和切换行为，预期失败的转储不能留下快照文件。

### 数据库主备切换

[database_promotion](acceptance/tests/database_promotion.rs) 自动构建默认应用，使用 Docker 中的 `mysql:8.4` 与 `postgres:18` 创建独占网络、临时主备库和回环代理。分别核对 GTID 与 WAL 重放后停止旧主，在同一地址接入新主。验证原进程、原会话、探针数据和 Artisan 迁移账本。每次仅清理本轮标记的资源。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test database_promotion -- --test-threads=1 --nocapture
```

可在 `--` 后追加 `mysql` 或 `postgres`。与 Horizon 共用[连接切换代理](support/backend_gate.rs)。

### 数据库词条与文本翻译

[localization](acceptance/tests/localization.rs) 一次选择两个消费者并在独立应用目录运行。要求本地 Docker 的 `mysql:8.4` 和 `postgres:18`。测试自行调用数据库夹具，用随机回环地址启动 HTTP，显式设置对应的 APP_URL。词条覆盖 SQLite、MySQL、PostgreSQL 三库，文本翻译使用本地驱动和 SQLite。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test localization -- --test-threads=1 --nocapture
```

可按 `sqlite`、`mysql`、`postgres`、`translate` 过滤。完整验收须包含 HTTP 刷新失败及恢复、文件回退、配置缓存、独立 Artisan 和真实数据库队列 Worker 回执。

追加过滤器 `protocol::` 可单跑[翻译协议](acceptance/tests/localization/protocol/mod.rs)三组测试，无需外部凭据或数据库服务。Artisan 连接临时回环服务器，逐次检查七家请求、签名或凭据、语言映射、限流、超时、禁止重定向与重复发送、错误脱敏和事件顺序。Google 还检查同一进程内令牌复用及到期前刷新。该专项不访问付费服务。

### 自定义驱动与扩展停用

在隔离快照中依次运行[存储与短信](acceptance/tests/custom_providers.rs)、[队列保护](acceptance/tests/extension_queue.rs)和[独立 Worker](acceptance/tests/provider_workers.rs)。三个入口都用 `sms,redis`，由 Cargo 返回本次宿主的实际路径。需要本机 Docker 的 `redis:8`、`mysql:8.4` 和 `postgres:18`。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test custom_providers --test extension_queue --test provider_workers -- --test-threads=1 --nocapture
```

- 缓存前后分别走 Artisan 和 HTTP，核对存储计数、URL、供应商真实请求和收据。缓存后故意设置无效端点。
- 非默认 Redis 队列分别放入待消费、延迟和在途任务，检查停用失败后键值、清单、环境配置及业务数据。仅剩唤醒令牌时应进入编译预检。
- Worker 覆盖 SQLite 文件缓存、MySQL Redis 缓存和 PostgreSQL 数据库缓存，每种均使用 database 与 Redis 队列。只访问本机回环短信夹具。可用 `--test provider_workers -- sqlite` 单跑 SQLite 组合，仍需 Redis。

### Webhook 交付许可

独立套件使用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features delivery --bin webhook-licenses` 验证固定依赖、许可和 ZIP 正反例。通过守卫指定隔离源码运行，交付前还需[核对实际镜像或归档](../scripts/README.md#webhook-制品许可)。

### 生成模型和安装器

[模型分层测试](acceptance/tests/model_layering.rs)使用 [框架测试的语法分析器](../vendor/openrust-framework/tests/model_layering_parser/syntax.rs)。单跑规则时，可在第一条测试命令末尾加上 `contract::`，无需数据库。完整流程需要本地 Docker 的 `mysql:8.4`、Rust 1.99 和带 rustfmt、Clippy 的 stable 工具链。以空白快照为输入，使用同一独占缓存。

```sh
./scripts/check --workflow model-layering --source target/tmp/model-layering/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test model_layering -- --test-threads=1 --nocapture
./scripts/check --workflow model-layering --source target/tmp/model-layering/src -- cargo +1.99.0 test --locked -p openrust-framework --test model_layering_parser
```

- 检查默认模型、表字段生成、应用模板覆盖和已有定制。Sanctum、Passport 和 Fortify 各做首装、重跑和修改范围核对。无效元数据和语法错误必须在写文件前被拒绝。
- 实测真实 HTTP、Artisan、匿名访问拒绝、邮箱验证、敏感字段序列化正反例、数据库迁移与回滚，生成应用执行格式化和严格 Clippy。在 Unix 另验 SIGINT 后正常退出。
- 仅诊断已安装副本时可将 `MODEL_LAYERING_INSTALLED` 指向快照同一工作目录下、含测试标记的 `generated` 目录。测试仍会复制到独占临时目录，复验结果不能替代首装。

### Linux 镜像中的语言资源

[localization_image](acceptance/tests/localization_image.rs) 需要 Docker 和 curl。先在同一份干净快照上构建运行镜像，`LOCALE_DOCKER_BASE` 可指定已构建的本地镜像。测试会创建独立资源镜像，仅向回环地址发布端口，完成后移除测试容器和资源镜像，保留输入镜像。

```sh
./scripts/check --workflow locale-image --source target/tmp/locale-image/src -- docker build --pull=false -f docker/Dockerfile -t openrust:localization-18-final .
./scripts/check --workflow locale-image --source target/tmp/locale-image/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test localization_image -- --nocapture
```

验证未挂载语言目录时的 18 语首页、响应头、帮助链接，以及独立应用根执行 `lang:publish` 后的文件清单和内容。两份镜像的 ID 记录在快照内的 `target/tmp/localization-18-locales/docker/images.json`。

### 可选驱动组合

[driver_runtime](acceptance/tests/driver_runtime.rs) 一次构建应用、框架和 Scout 的测试目标，按原入口运行 16 组共 76 项。另由 `smtp::smtp_delivery` 使用 OpenSSL 和固定镜像的 Mailpit 在本机验证 14 个 TLS、认证、拒收与收件箱场景，无需对外投递。日志、邮件原文和结果清单保存在隔离源码的 `target/tmp/smtp-*/` 下。需要本地 Docker 的 Redis、DynamoDB Local、ElasticMQ 和 SeaweedFS 固定镜像及支持 AWS SigV4 的 curl。无需云账号。SeaweedFS 也可通过 `TEST_WEBHOOK_SEAWEEDFS_BINARY` 指定本机可执行文件。

```sh
./scripts/check --workflow drivers --source target/tmp/drivers/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test driver_runtime -- --test-threads=1 --nocapture
```

- 可用过滤器 `redis_cache`、`dynamodb_local`、`dynamodb_partial_failures`、`seaweedfs` 和 `sqs` 单独检查双 Redis、真实本地表、部分批次退避、S3 和队列重投。DynamoDB 失败夹具另查重试顺序、次数和耗尽。
- `driver_contracts` 验证配置和缓存、gRPC、图片、邮件、队列、搜索与 Scout。gRPC 由进程测试启动唯一的 `process::grpc_entry_fixture`。驱动组合固定为 `redis,s3,sqs,ses,sesv2,dynamodb,grpc,avif,search,scout`。

## Artisan 开发终端与 Pail

Unix 在隔离源码中使用同一份启用 Pail 的应用二进制，运行伪终端交互、生产模式访客异常与恢复、开发进程树和日志转发。需有 curl、ps、可用伪终端及本地 MySQL 8.4 Docker 夹具。SQLite 与 MySQL 分别验证终端和 HTTP，MySQL 另验默认的三个开发进程。

```sh
./scripts/check --workflow artisan-dev --source target/tmp/artisan-dev/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test artisan_dev -- --test-threads=1 --nocapture
```

Windows 原生运行同一目标，要求 Windows 控制台、curl、Python 3 启动器（用于隔离数据库）及 Docker Desktop 的 Linux 容器。实际创建独立控制台测试 Ctrl+C、Ctrl+Break、Job 后代进程回收和禁止重启。暂停命令和 Worker 共用临时 SQLite 数据库缓存。Pail 在 SQLite、MySQL 下验证访客异常与页面恢复，在 MySQL 上再验证开发进程树、日志转发和关停。Unix 的伪终端用例单独保留。

```bat
.\scripts\check.bat --workflow artisan-dev --source target\tmp\artisan-dev\src -- cargo +1.99.0 test --locked --manifest-path tests\acceptance\Cargo.toml --test artisan_dev -- --test-threads=1 --nocapture
```

## 外部支付与内容审核驱动

[external_drivers](acceptance/tests/external_drivers.rs) 共用 driver_extensions_app 消费者。使用本地 SQLite 和独立的 MySQL、PostgreSQL 容器，验证发布与缓存、真实 HTTP 回调、独立 Artisan 和数据库 Worker。支付夹具还在两种服务端数据库上强杀接收进程并协调两个节点竞争同一订单。仅使用本地合成请求，无需云端凭据。

```sh
./scripts/check --workflow external-drivers --source target/tmp/external-drivers/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test external_drivers -- --test-threads=1 --nocapture
```

只复跑某组可在 `--test external_drivers` 后、参数分隔符前加 `pay::` 或 `moderation::`。完整验收还包括下列恢复与审核场景。

同一目标的 `recovery::` 覆盖审核任务恢复，在三种数据库上分别使用数据库队列和临时 Redis 8。运行前还需本地 `redis:8` 镜像。测试只在独占夹具中删除待处理消息、推进租约与重放载荷，保留实际调度器与独立 Worker。完整运行时不加过滤器。

`reviews::` 分别在三种数据库中验证父审核和复合审核。用独占数据库的临时触发器、约束和外键模拟写入失败，实测回滚、并发幂等、人工裁决、版本撤回和清理保护。完整运行时还会执行数据库夹具拒绝非法写入与结构变更的回归。

### 内容审核协议

在不含开发环境配置的隔离源码中执行。文本测试使用回环供应商，检查真实 Artisan、HTTP、配置与路由缓存、密钥轮换、语言、文本长度、标签、错误和日志隐私。无需供应商账号。首次编译后同一进程复用应用，发送次数由夹具逐项核对。

```sh
./scripts/check --workflow moderation-protocol --source target/tmp/moderation-protocol/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test moderation_protocol -- --test-threads=1 --nocapture
```

同一目标的 `media::` 测试使用 curl、Docker 和驱动回归固定的 SeaweedFS 镜像（或 `TEST_WEBHOOK_SEAWEEDFS_BINARY`），检查私有对象版本、带签名 URL、multipart、GIF 取样和 OCR。素材固定为原夹具生成的 64×64 PNG 和双帧 GIF。

可单独为 Hive 视觉或 Sightengine 图片设置 `TEST_MODERATION_MEDIA_CA`、`AWS_ENDPOINT`、`AWS_BUCKET`、`AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY`，仅使用独占临时验收桶，每次运行使用空桶。HTTPS 代理使用 `moderation-media.fixture.invalid` 证书，将请求原样转发到签名时的存储 Host。如代理绑定本机动态端口，设置 `TEST_MODERATION_MEDIA_HTTPS_PORT` 将 TLS 连接指向回环端口，仍校验证书和主机名。分别用 `media::hive::`、`media::sightengine::` 筛选目标。OCR 使用独立临时桶。

阿里云与腾讯云文本和图片同样通过 `moderation_protocol` 运行，核对 ACS3 或 TC3 签名、临时令牌及响应契约。图片私有 CA 模式使用相同的独占临时桶要求，筛选 `media::aliyun::` 或 `media::ims::`。

点播用 `media::video::` 运行腾讯云及阿里云协议，需 FFmpeg 与 ffprobe 生成和核对有声与无声 MP4。也可设置 `TEST_MODERATION_VIDEO_DIR` 指向预先核对过的 `video-with-audio.mp4`、`video-visual-only.mp4`。私有 CA 入口与图片相同，每次只筛选一个供应商并使用独立空桶。该目标实际执行 HTTP、Artisan 和 SQLite 队列 Worker。

`callback::` 使用独占 SQLite、MySQL 和 PostgreSQL，从账户验签、配置缓存、旧密钥退役到实际 Webhook Worker 处理，逐库核对签名重复、跨账户、请求体上限、队列去重与日志隐私。

`media::video::review::rate::` 在 SQLite、MySQL 和 PostgreSQL 上用真实 HTTP、Artisan 和独立 Worker 争用同一审核账户，检查并发、账户隔离、可用时间和额度回滚。需要 Docker 和 FFmpeg。三库均只写临时夹具，注入速率表不可用与写入失败后验证恢复。

`media::video::review::speech::` 在三库分别运行短视频和长视频分段。需要 Docker、FFmpeg 和 ffprobe。短视频使用有声、无声和双音轨版本，长视频生成 70 秒源文件和两个重叠片段。核对实际签名下载、Worker 投递、撤销竞争、原片时间线、发布权限及拒绝危险回滚。单独运行分段可筛选 `speech::segments::`。

`media::video::review::remote::submit::` 在三库分别启动真实进程，验证提交与查单租约、进程强杀、配置更换、迟到回执、查询预算和 `Retry-After`。只运行在途更换配置，可在筛选名后加 `replace_`。

`media::video::review::remote::cancel::` 在 SQLite、MySQL 和 PostgreSQL 验证取消和查单并发、迟到响应、进程中断及账户在途限制。单独运行限制场景可筛选 `cancel::slots_`。使用 Docker、FFmpeg 和独立 Worker，按每次请求核对调用顺序。

`media::video::review::remote::direct::` 覆盖环境凭据和文件挂载两种方式。使用独立 SQLite、私有对象、真实 HTTP、Artisan 和队列，核对查询、停止、凭据轮换及排队时绑定的修订。支持单项使用 `TEST_MODERATION_MEDIA_CA` 的 HTTPS 夹具。

`media::video::review::hive::` 在三库核对 Hive 视频、OCR 和语音的送审与分页查单、查单配置修订和 Worker 落库。使用 FFmpeg、Docker 和私有桶，可在单个数据库场景额外设置 `TEST_MODERATION_MEDIA_CA` 验证 HTTPS。

`media::video::review::hive::hint::` 用三库分别运行 9 个场景，包含过期、重号、墓碑和写入闸门。默认使用回环 HTTP。可设置 `TEST_MODERATION_CALLBACK_NGINX` 指向测试用 Nginx，`TEST_MODERATION_CALLBACK_CERTS` 指向临时证书目录（`ca.pem`、`server.pem` 和 `server.key`，服务名 `callback.example.test`）复跑 HTTPS。测试只监听回环端口，先核对不信任私有 CA 时的失败。筛选 `hint::default_hint::` 可单独执行三库的正常、错误输入和限流路径。

`media::video::review::remote::association::` 检查签名回调与在途查单竞争、取消后的迟到通知及清理后的延迟消费。可加 `during_query::`、`late_notice::` 或 `purged::`。可用上述 Nginx 夹具；如需用本机 SQL 客户端访问本次隔离容器，设置 `TEST_ACCEPTANCE_MYSQL` 或 `TEST_ACCEPTANCE_PSQL` 为客户端可执行文件。仍要求守卫创建的回环地址、临时卷和验收标签。

`media::video::review::remote::association::early::` 逐库运行 20 种提前回调场景，三家供应商共 60 项。覆盖自动唤醒、Redis 恢复、本地退避和进度通知中断的全部有效开关组合。支持筛选 `sightengine_redis::`、`tencent_fragment::`、`aliyun_auto::` 等。Redis 队列由临时 Redis 8 提供，也可设置 `TEST_MODERATION_REDIS_SERVER` 为 Redis 8 可执行文件启动无持久化的临时服务。默认数据库队列不启动 Redis。回调可选上面的私有 CA 入口，所有测试均使用本机供应商夹具。

独立套件 `webhook_protocol` 用真实 Webhook Client 与 Server 应用验证重复发布、原始字节验签、配置缓存和密钥轮换。筛选 `worker_` 运行三库独立签名任务，`receiver::` 验证原始请求头、请求大小边界、存储中断、作用域、异常记录和队列消费。MySQL 与 PostgreSQL 仅使用独立的 Docker 临时库。

在 `webhook_protocol` 中筛选 `verified::` 运行多进程共享配额、队列限流及互斥锁验收。`verified::database::` 和 `verified::redis::` 分别使用数据库和独立 Redis 8 缓存，各含 SQLite、MySQL、PostgreSQL 数据库队列。

`webhook_protocol` 的 `peer::` 默认在两种独立临时数据库上启动生产与接管进程，使用 Redis 8 和私有 S3 桶。分主机时仅对专用空库和私有测试桶设置 `TEST_WEBHOOK_DISPOSABLE=1`、`DB_CONNECTION`（`mysql` 或 `pgsql`）、`DB_URL`、`REDIS_URL`、`APP_KEY`、`AWS_ENDPOINT`、`AWS_BUCKET`、`AWS_DEFAULT_REGION`、`AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY`，路径样式默认开启。两端设置同一 `WEBHOOK_PEER_ID`（全新 UUID），在不同机器上依次以 `WEBHOOK_PEER_PHASE=produce` 和 `WEBHOOK_PEER_PHASE=takeover` 运行 `--test webhook_protocol -- --exact peer::handoff`。对象存储须使用 HTTPS 根地址，HTTP 只允许 127.0.0.1。

独立套件 `webhook_backlog` 在三库上分别验证只启用发送和同时启用收发的真实应用，核对积压、检查和预演命令、具名连接以及默认库未被修改。

[Tinker 真实引擎验收](../vendor/openrust-tinker/tests/README.md) 通过独立 Cargo 目标 `tinker_runtime` 执行。设置 `TEST_TINKER_ENGINE` 指向固定补丁的引擎，使用独立快照并串行执行。

`passport_install` 使用空白应用副本和 MySQL 独占夹具，验证密钥权限与覆盖、迁移发布、重编与配置缓存、回滚重建、实际 HTTP 及默认关闭和按需启用模式。涉及密钥的验收仅使用临时生成的材料。

[Passport 重定向参考](../vendor/openrust-passport/tests/reference/redirect/README.md) 使用独立清单的 `passport-redirect` 工具准备固定 PHP 参考源。生成过程在断网 Docker 容器内运行，普通 Cargo 测试只读仓库中的固定结果。

`extension_configuration` 从独立清单验证关闭与开启 OIDC、Reverb、Settings 和 Pay 的发现、配置缓存、发布及重复发布。认证用例在独立副本安装 Fortify 并重编，以无效环境值验证 Fortify、Passkeys 和 Passport 读取已有缓存。也可将 `TEST_EXTENSION_AUTHENTICATION_ROOT` 指向同一隔离目录下已安装 Fortify 的干净源码副本。

`webhook_install` 在 SQLite、MySQL 和 PostgreSQL 的临时库中实跑接收端、发送端、联合发布迁移和安装后双协议收发。每组使用独立源码，串行复用编译目录。`-- --test-threads=1 --nocapture` 跑完整矩阵，`-- --exact roundtrip_install::mysql` 单跑一组。需有 Rustfmt，最低工具链未安装该组件时可通过 `RUSTFMT` 指定稳定版可执行文件。

`install_init` 在 Unix 伪终端和独立 MySQL 夹具上实跑引导安装。`api` 从单独 API 开始，`integrations` 同时验证 Redis、交互输入、SMTP 仅连接及 Reverb 握手。真实 `cargo run` 验证多语言、默认与自定义 API 前缀、匿名拒绝和令牌访问。

`install_full` 在未初始化的隔离源码中启动完整安装验收。先准备 Docker 本地 `mysql:8.4` 和 `redis:8` 镜像、`curl` 与最低工具链，数据库和缓存由测试夹具独立创建。安装器使用夹具提供的连接，不能调用 Docker Compose。测试不可直接运行在已安装的应用里。

```sh
./scripts/check --workflow full-install --source target/tmp/full-install/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test install_full -- --test-threads=1 --nocapture
```

只检查预检失败和文件保护时，在 `--test install_full` 后加 `preflight` 过滤。单独运行 `installation` 会先做预检，再验证安装、重编译、双副本、故障恢复及重跑。单次完整安装默认超时 3600 秒，可用正整数环境变量 `TEST_INSTALL_FULL_TIMEOUT` 调整。测试共用守卫缓存，同一时间不要在该目录运行其他 Cargo 命令。

`model_fields` 在独立应用中运行 `make:model` 和 `model:fields`，用 Rust 1.99.0 编译生成代码和反例，再由真实消费者查询。运行三库需要 Docker 的 MySQL、PostgreSQL 夹具。只跑本地文件库可在命令末尾添加 `sqlite`。

```sh
./scripts/check --workflow model-fields --source target/tmp/model-fields/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test model_fields -- --test-threads=1
```

### Fortify 和 Passkeys 安装

`auth_install` 在 Unix 的隔离应用中验证 Fortify 首装、通行密钥、自定义模型及 `install:init` 认证组合。MySQL、PostgreSQL 和 Mailpit 均由夹具通过 Docker 启动。测试使用真实 HTTP、邮件、Artisan 与关停信号，运行前准备 `curl` 和最低 Rust 工具链。

`install:init` 需要验收临时目录支持 Unix 文件权限。WSL 上的 Windows 卷需为验收临时目录启用 DrvFs `metadata`，以便 Passport 按照生成的私钥 `0600`、公钥 `0660` 读取凭据。

通行密钥用例需要 Node、支持虚拟认证器的 Chromium 和 Playwright。用 `PLAYWRIGHT_MODULE` 指定 Playwright 模块，`BROWSER_PATH` 指定 Chromium，`PASSKEYS_CLIENT_BUNDLE` 指定导出 `Passkeys` 的浏览器模块。固定客户端版本见[迁移账本](../.agents/project/audits/testing-rust.md#testing-rust-batch-94)。

```sh
./scripts/check --workflow auth-install --source target/tmp/auth-install/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test auth_install -- --test-threads=1 --nocapture
```

首次构建耗时超过夹具时限时，用同一工作流和隔离源码分别预编译 `cargo +1.99.0 build --locked --no-default-features --bin main` 与加上 `--features fortify` 的组合，再执行验收。

### Reverb 多进程和 TLS

在 Unix 上运行 `reverb_runtime`，用隔离 MySQL 8.4、Redis 8 及本机回环端口实测独立、内嵌和集群模式。不要指向开发站点。Redis 重启用例自行分配本次专用的映射端口。保留单侧网络中断、进程强杀、关停和订阅恢复检查。`lifecycle` 还会延迟专用 Redis 的响应，核对在线订阅的确认、超时和重试。复验已构建的制品时，将 `REVERB_TEST_BINARY` 设为同一隔离目录中已启用 Reverb 和 Redis 的应用程序绝对路径。完整预设使用测试专用的 `APP_KEY`，应用夹具使用 `http://localhost` 和匹配的 Host 请求头。

`reverb_tls` 需要 Docker Desktop、OpenSSL、Node、Playwright 和 Chromium。提前拉取测试中固定摘要的 Nginx 镜像。在守卫的临时目录安装 `laravel-echo@2.2.6` 和 `pusher-js@8.6.0`，设置 `REVERB_ECHO_MODULES` 为其 node_modules 绝对路径；自备浏览器时通过 `DOCS_PLAYWRIGHT_MODULE`、`DOCS_BROWSER_PATH` 指定模块和可执行文件。两轮实际运行同一 transport 测试，分别用 Rust TLS 代理和 Nginx。证书只在临时目录中生成，系统信任不变。

```sh
./scripts/check --workflow reverb --source target/tmp/reverb/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test reverb_runtime --test reverb_tls -- --test-threads=1 --nocapture
```

### Admin 资源发布与生成器

在未初始化的独占快照中运行。发布用例在纯 API、带 UI 和自定义宿主间切换，自动生成临时应用和配置缓存，检查资源目录、语言与视图覆盖、重复发布和真实 HTTP 响应。只在隔离快照中临时装配已发布的配置，退出用例时恢复。生成器用例自动分配 SQLite、MySQL、PostgreSQL 空库，逐一验证键约束、字段筛选、预览、冲突和保留应用代码。

```sh
./scripts/check --workflow admin-publish --source target/tmp/admin-publish/src -- cargo +1.99.0 test --manifest-path tests/acceptance/Cargo.toml --locked --test admin_generator_keys --test admin_publish -- --test-threads=1 --nocapture
```

## Admin 安装、Worker 与浏览器

`admin_install` 在未初始化的隔离源码中验证纯 API、内置界面、队列和会话、Inertia、Blog／Forum 权限、通知 Worker、Fortify 和通行密钥。页面与设置指南分别用纯 API 和完整界面编译成实际宿主。交互建号使用 Unix 伪终端。

只验 Fortify 接管和恢复时，在下面的测试命令中把 `-- --test-threads=1 --nocapture` 换成 `-- authentication::fortify_round_trip --exact --nocapture`。使用本机 Docker Mailpit、隔离 SQLite 和 Chromium 虚拟认证器。它先验证未配置的后台，再发布宿主登录、切换通行密钥、撤权，检查反向依赖拒绝和整套后台停用、重编、重装。安装器会另建临时预检目标目录，首次编译需预留空间。

准备 Docker、Mailpit 镜像、Node、与 Playwright 版本匹配的 Chromium，并将 `ADMIN_PLAYWRIGHT_TEST` 指向已安装的 Playwright 测试模块。在隔离源码中执行 `npm ci`、`npm --prefix resources/js ci` 和 `npm run build:inertia`，将 `TEST_ADMIN_INERTIA_BUILD` 指向生成的 `public/build` 绝对路径。

```sh
./scripts/check --workflow admin-install --source target/tmp/admin-install/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_install -- --test-threads=1 --nocapture
```

手动预览时设置 `TEST_ADMIN_PREVIEW_PORT` 为本机空闲端口，仅运行 `variants::bundled_ui`。测试输出隔离宿主的后台网址，停留 180 秒后继续核对撤权。

R7 逐页复验沿用同一隔离源码。运行以下命令核对 56 个目录编号、七个个人入口、访客和限制权限，以及待办所有权、登录、异常响应和开关写入。将 `ADMIN_PLAYWRIGHT_MODULE` 指向匹配 Chromium 的 Playwright 包。逐页业务操作的对应测试见 [R7 逐页账本](../.agents/project/audits/admin-r7-pages.md)。

```sh
./scripts/check --workflow admin-install --source target/tmp/admin-install/src --disposable -- \
  cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client \
  --test admin_install -- --exact --test-threads=1 --nocapture \
  variants::complete_page_catalog page_checks::page_authorization_matrix
```

## Admin 凭据恢复

Unix 伪终端检查隐藏输入、确认与取消、退出后完整的终端属性和并发重置。使用独立 SQLite、MySQL 和 PostgreSQL，在撤销令牌后注入密码更新失败，再用两个 HTTP 实例核对会话失效、密码替换和审计。另验外部认证接管。

```sh
./scripts/check --workflow admin-password --source target/tmp/admin-password/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_password -- --test-threads=1
```

## Admin 多标识登录

在隔离源码中给宿主配置邮箱、用户名与手机字段，使用三库、双实例和移动端 Chromium。Rust 在两个实例间切换登录规则，并在提交旧表单前后核对实际入库数、HTTP 422 字段错误和登录身份。使用与浏览器匹配的 Playwright，必要时将 `ADMIN_PLAYWRIGHT_MODULE` 指向已安装的 Node 模块。

```sh
./scripts/check --workflow admin-identifiers --source target/tmp/admin-identifiers/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_identifiers -- --test-threads=1
```

## Admin 私有媒体与存储切换

复用私有 SeaweedFS、SQLite 和三个真实应用进程，其中一个节点缺少存储桶配置。通过实际上传、无签名读取、头像及品牌引用、跨盘裁剪、迁移回滚和清理重试验证对象归属。使用 Docker 和支持 AWS 签名的 curl，所有凭据临时生成。

```sh
./scripts/check --workflow admin-storage --source target/tmp/admin-storage/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_storage -- --test-threads=1
```

## Admin 请求查询与浏览器耗时

隔离 SQLite 写入 100 行样本。普通应用在 Chromium 登录并切换列表 5 次。仅在隔离源码编译带计数探针的应用，串行请求 5 个列表的 3 种页长和 2 组关联明细，每组 6 次。检查查询数大于零、预热后稳定，页长和关联行数增加时保持不变。运行时保留 Pulse，计数只覆盖当前请求。浏览器时间只用于同机观察。使用匹配的 Node Playwright，可通过 `ADMIN_PLAYWRIGHT_MODULE` 指定。

```sh
./scripts/check --workflow admin-profile --source target/tmp/admin-profile/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_query_profile -- --test-threads=1 --nocapture
```

## Admin 授权与生成客户端

在根 `target/tmp/` 内的独立目录准备 `openapi-typescript@7.13.0`、`openapi-fetch@0.17.0`、`typescript@5.9.3`，将 `ADMIN_CLIENT_DIR` 指向该目录。使用支持直接执行 TypeScript 的 Node。Rust 在 SQLite、MySQL、PostgreSQL 上分别启动双实例，导出实际 OpenAPI，并为收件箱、字典、组织、角色四个消费者进行严格类型检查与真实 HTTP 调用。审核任务复用同一工具链。

```sh
./scripts/check --workflow admin-roles --source target/tmp/admin-roles/src -- cargo +1.99.0 test --manifest-path tests/acceptance/Cargo.toml --locked --features admin-client --test admin_roles --test admin_reviews -- --test-threads=1
```

## Admin 侧栏与标签恢复

使用与其他 Admin 浏览器验收相同的 Playwright 模块和 Chromium，设置 `ADMIN_PLAYWRIGHT_MODULE` 指向 Node 可以加载的 Playwright 包。Rust 在隔离 SQLite 启动真实后台，浏览器发现当前侧栏全部链接，在 1440 和 390 像素宽度分别验证站内切换与直接访问，同时检查未保存表单、标签页过滤、滚动恢复及关闭行为。

```sh
./scripts/check --workflow admin-navigation --source target/tmp/admin-navigation/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_navigation -- --nocapture
```

## Admin 模块组合

在同一隔离源码和缓存内实测默认应用、纯 API、管理界面与 Blog、CMS、Forum 的独立或组合装配。每次重编后先检查 CMS 默认不开放网站，再设置 `CMS_WEB=true`，以访客读取三个模块的前台首页和后台资源，检查公开页面不含草稿正文，后台要求身份认证，停用的模块两个入口均返回 404。全量业务模块的站点先关闭模块再恢复，检查原始数据、权限、表和版本记录仍在。另用 SQLite、MySQL、PostgreSQL 对照纯 API 与内置界面的两个应用进程。该目标在切换功能组合时会重新链接，运行前核对磁盘余量。

```sh
./scripts/check --workflow admin-modes --source target/tmp/admin-modes/src -- cargo +1.99.0 test --manifest-path tests/acceptance/Cargo.toml --locked --test admin_modes -- --test-threads=1 --nocapture
```

## Forum 双节点审核

准备 Docker、curl、Playwright 和 Chromium。独立验收包的 `admin-excel` 用于读取真实 XLSX，`admin-spa` 验证窄屏版主界面。三库各启动两个共享数据的应用，验证回复并发、重试、引用、隐藏和跨版授权。SQLite 额外用触发器验证统计失败时回滚。三库各用 8 个账号向两个节点并发写入 32 条回复，验证游标与撤权。领取审核任务后结束 Worker，等待租约到期并按原批次重试。使用同一隔离数据库容器内的原生工具或 SQLite 副本恢复到空库，核对附件、权限与切回原站。另以自带 Chat 的 `admin,forum` 组合分别启动两个节点，验证论坛私信入口、双向屏蔽、跨节点重放、私有频道授权和 WebSocket 重连补拉。另外在临时移除 Chat 的隔离宿主确认主题可读且无私信表、路由或链接。只测私信时在 `--test forum_moderation` 后添加 `direct::`。

```sh
./scripts/check --workflow forum-moderation --source target/tmp/forum-moderation/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture
```

## Admin 文章生成器

复用角色验收的 `ADMIN_CLIENT_DIR` 和导航验收的 `ADMIN_PLAYWRIGHT_MODULE`。在独立宿主创建 Article、Product 模型，根据实际 SQLite 表结构生成资源，重编纯 API 与内置界面，覆盖预览、定制、授权、浏览器下载、TypeScript 消费与最终关闭。

```sh
./scripts/check --workflow admin-generate --source target/tmp/admin-generate/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_generate -- --nocapture
```

## Admin 表单与跨页发布

使用导航验收的 Playwright 模块和 Chromium。Rust 在独立宿主生成定制的文章资源，三种数据库共用一份编译结果。验证跨页选择、保存和篡改筛选、移动端分步表单、服务端校验与两进程反序并发发布，需要 Docker 运行独立 MySQL、PostgreSQL 夹具。

```sh
./scripts/check --workflow admin-bulk --source target/tmp/admin-bulk/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_bulk -- --nocapture
```

## Blog 审核与发布

在三库隔离宿主上分别运行两份应用进程。包含审核与预约迁移回滚和补跑、关停和缓存公开 API、通知故障、撤权、两个调度器竞争、访客 HTML 与 JSON、独立客户端与浏览器。沿用 `ADMIN_CLIENT_DIR`、`ADMIN_PLAYWRIGHT_MODULE` 和 Docker 数据库夹具。

```sh
./scripts/check --workflow blog-reviews --source target/tmp/blog-reviews/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test blog_reviews -- --test-threads=1 --nocapture
```

## Shop 模块生成与访问控制

使用 `ADMIN_CLIENT_DIR`、`ADMIN_PLAYWRIGHT_MODULE` 及离线可用的完整依赖缓存。在独立源码中生成 Shop，验证安装计划、重复安装、模块迁移和种子、资源和组件、作用域、媒体归属及软删除。用两个应用进程、生成的客户端、独立服务和触屏浏览器验证文章令牌。仅隔离快照主动开放文章令牌。

```sh
./scripts/check --workflow admin-modules --source target/tmp/admin-modules/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_modules -- --nocapture
```

## Admin 文章预览与表格互通

设置 `ADMIN_PLAYWRIGHT_MODULE` 与 `ADMIN_PLAYWRIGHT_TEST`，分别指向匹配已安装 Chromium、Firefox、WebKit 的 Playwright 模块和带 `expect` 的测试入口（实测 Playwright 1.63.0）。验收独立编译并启动 Admin 的 `browser_preview`，在 `/service` 下验证审核、分页、计时和文章导入导出。固定 XLSX 样本由 openpyxl 3.1.5 生成，执行时无需 Python Excel 库。浏览器另起预览服务检查移动端、桌面端和成员权限。

```sh
./scripts/check --workflow admin-preview --source target/tmp/admin-preview/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_preview -- --nocapture
```

## Admin 短信设置

`./scripts/check --workflow admin-sms --source target/tmp/admin-sms/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_sms`。使用独立 SQLite 和本地 Telnyx 协议夹具，不需要真实密钥。双进程分别用文件、数据库与隔离 Docker Redis 验证跨组并发。

## Admin OAuth

沿用文章预览的 `ADMIN_PLAYWRIGHT_TEST`，通过 `./scripts/check --workflow admin-oauth --source target/tmp/admin-oauth/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_socialite` 运行。仅在临时 Fortify 宿主加入后台 Provider 和测试依赖，使用本地 OAuth 协议服务和 Chromium 检查不同授权与关闭注册后的身份关联。独立的第二个宿主验证提供方停用时拒绝回调、恢复后拒绝旧回调、重新登录复用绑定与撤权。默认使用 SQLite。将命令中的 `cargo +1.99.0` 分别替换为 `python3 -B scripts/fixtures/mysql_acceptance.py -- cargo +1.99.0` 和 `python3 -B scripts/fixtures/postgres_acceptance.py -- cargo +1.99.0` 可在两种隔离数据库上复验。 同一宿主夹具还在独立的完整用户套件中运行后台迁移及重跑，实测个人菜单、密码确认、签发、限定能力和撤销。令牌读取与撤权使用不带浏览器 Cookie 的独立客户端。

使用同一个 Chromium 环境运行 `./scripts/check --workflow admin-oidc --source target/tmp/admin-oidc/src --disposable -- python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_oidc -- bound_admin --exact --nocapture`。隔离副本复用 OIDC 协议和已绑定账号夹具，检查两个副本竞争回调、后台准入与停权、浏览器入口和审计。测试不会连接外部身份服务。

使用同一个 Chromium 环境运行 `./scripts/check --workflow admin-passport --source target/tmp/admin-passport/src --disposable -- python3 -B scripts/fixtures/mysql_acceptance.py -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_passport -- owned_clients --exact --nocapture`。复用 Passport 授权码夹具，使用自定义登录标识和 390 宽度的浏览器验证本人客户端、回调白名单、越权、撤销及 PKCE。

使用同一个 Chromium 环境，执行 `./scripts/check --workflow admin-flags --source target/tmp/admin-flags/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client,admin-excel --test admin_databases -- pennant::personal_switches --exact --nocapture` 验证登录模型范围与恢复规则。将测试目标和筛选项换为 `--test admin_links -- package_catalog_matches_artisan_and_does_not_activate_features --exact --nocapture` 联验站点开关和安装清单。每条用例使用独立的空库，跨库时在 Cargo 前分别加 `python3 -B scripts/fixtures/mysql_acceptance.py --` 或 `python3 -B scripts/fixtures/postgres_acceptance.py --`。

执行 `./scripts/check --workflow admin-ses --source target/tmp/admin-ses/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_ses -- --nocapture`，实测后台使用宿主指定的 SES 和 SESv2 邮件器、发送至当前账号邮箱，以及邮件器无效和撤权时拒绝试发。两种传输都使用回环 HTTP 夹具。

`./scripts/check --workflow admin-indexes --source target/tmp/admin-indexes/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_indexes -- index_batches_follow_publication_and_authorization --exact --nocapture` 使用本机固定版 Meilisearch、独立 Worker 和 Chromium。测试框架 Search 与 Scout 的模型范围、操作权限、撤权后重试和批次计数。

`./scripts/check --workflow admin-observability --source target/tmp/admin-observability/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_observability -- diagnostics_use_runtime_data_and_respect_permissions --exact --nocapture` 使用真实 Pail 采集进程、Pulse 指标和 Telescope 异常，核对请求编号、后台脱敏及跨进程撤权。Chromium 检查窄屏日志和 Pulse 入口，MySQL 和 PostgreSQL 可分别通过对应隔离夹具复跑。

`./scripts/check --workflow admin-queue-drivers --source target/tmp/admin-queue-drivers/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_queue_drivers -- --test-threads=1 --nocapture` 使用独立 ElasticMQ 和 Redis。实测原队列重试、暂停与恢复、Worker 失败回写、Horizon 授权和精确键失效。

`./scripts/check --workflow admin-realtime --source target/tmp/admin-realtime/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_realtime -- reports_reverb_connections_and_opens_chat --exact --nocapture` 启动真实 Reverb、WebSocket、HTTP 和 Chromium。核对有订阅连接数、断线、授权、Chat 入口和历史恢复。

同一测试目标将筛选改为 `language_lines::publish_and_preview`，执行三库的应用语言协商、译文覆盖、跨进程读取、陈旧编辑、恢复和授权。Chromium 完成预览、人工发布与恢复，翻译走夹具驱动。

使用相同的 Chromium 环境，准备 Docker 的 DynamoDB Local 与 SeaweedFS 镜像。以下命令只连接隔离的本机服务，分别核对缓存探测与权限、私有盘及媒体转换、双副本浏览器的缓存与附件操作。

```sh
./scripts/check --workflow admin-drivers --source target/tmp/admin-drivers/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_databases -- dynamodb::cache_panel --exact
./scripts/check --workflow admin-drivers --source target/tmp/admin-drivers/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_storage
./scripts/check --workflow admin-drivers --source target/tmp/admin-drivers/src --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_links -- media_folders_preserve_referenced_files_across_replicas cache_invalidation_respects_registered_scopes_and_application_prefixes --exact --test-threads=1
```

## Admin 布局

`admin_preview` 的 `layout::dashboard` 使用与文章预览相同的 Playwright 配置。预览覆盖 1440、390、1024、768 四种宽度，两个独立安装的 SQLite 宿主分别验收切换账号的外观隔离、作者菜单与撤权、改密及品牌和审计的重启读取。

## Admin 数据类型与批量队列

沿用文章预览的 `ADMIN_PLAYWRIGHT_TEST` 和角色测试的 `ADMIN_CLIENT_DIR`。在隔离应用副本注入文档示例和测试列，同一构建运行三套独立数据库。需要 Chromium、独占临时 MySQL、PostgreSQL 与 Redis 镜像。包含级联关联、工具页真实 TypeScript 消费、非同步批处理、通知故障、三时区表单、导出及权限撤销。

```sh
./scripts/check --workflow admin-typed --source target/tmp/admin-typed/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client,admin-excel --test admin_typed -- --test-threads=1 --nocapture
```

## Admin 关系编辑器与外部客户端

设置 `ADMIN_PLAYWRIGHT_TEST` 与 `ADMIN_CLIENT_DIR`，使用 Chromium、TypeScript、openapi-typescript 和三库夹具。运行 `./scripts/check --workflow admin-relations --source target/tmp/admin-relations/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_relations -- --test-threads=1 --nocapture`。按需追加单个用例名。标准表单、联动必填、条件摘要与独立客户端分别验收。最后一组从纯 API 进程导出 OpenAPI，生成 Blog、Forum 和 CMS 客户端后跨进程读写，浏览器回读结果。

独立浏览器使用同一目标的 `independent::browser`。将 `ADMIN_CLIENT_DIR` 指向上文的独立工具目录，`ADMIN_PLAYWRIGHT_MODULE` 指向已装 Chromium 的 Playwright 模块绝对路径。纯 API 进程使用 `blog,forum`，从 `admin:openapi` 生成类型，在临时站点的公共目录加载 `tests/fixtures/admin/standalone.{html,mts}` 编译结果。检查作者在两种宽度的登录、菜单、校验、写入和退出，另一进程读回、核对作者范围并撤权。SQLite、MySQL、PostgreSQL 复用同一份制品。

```sh
./scripts/check --workflow admin-relations --source target/tmp/admin-relations/src -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-client --test admin_relations -- independent::browser --exact --nocapture
```

## Admin 独立宿主升级

在保留 Git 历史的仓库中，通过 `./scripts/check --workflow admin-upgrade --source target/tmp/admin-upgrade/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_upgrade -- --nocapture` 验证从历史页面和模块宿主升级到当前提交。可通过 `ADMIN_UPGRADE_TARGET` 指定其他已提交的目标版本。需要 Git 和 tar。只在临时目录替换依赖，沿用应用源码、SQLite、文件会话和公开组件。

## Admin 三库与跨进程授权

在隔离源码上通过 `./scripts/check --workflow admin-databases --source target/tmp/admin-databases/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_databases -- --test-threads=1 --nocapture` 验证 SQLite、MySQL 与 PostgreSQL。需要 Docker 和三库夹具。可选用例为 `core`、`complete`（含 Redis 维护模式）、`linked_summary` 和 `protected_summary`。使用两套 HTTP 进程验证并发更新、角色权限和部门调动，额外核对成员导出、约束冲突、回滚和审计记录。

## 钱包命令行

`./scripts/check --workflow wallet-cli --source target/tmp/wallet-cli/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test wallet_cli`。真实应用 Artisan 与独立工具分别用临时目录、SQLite 和一次性测试账号验证。需要已拉取的 Foundry 1.5.1 镜像（摘要见测试常量），Cast 在禁用网络且不挂载宿主目录的容器中独立核对导出字段。

## 短信投递与故障恢复

`sms_delivery` 使用短信 Artisan 夹具、独立 Worker 和本机供应商协议服务。准备隔离 MySQL、PostgreSQL 和 Redis 8 镜像。单独选择 `no_redis` 可验证 SQLite 与文件缓存不访问 Redis。故障用例会终止自身启动的 Worker，清空操作仅限本用例新建的 Redis 副本。

```sh
./scripts/check --workflow sms-delivery --source target/tmp/sms-delivery/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test sms_delivery -- --test-threads=1 --nocapture
```

## 遥测导出与凭据隔离

在独立应用源码中运行 `telemetry`。准备隔离三库、Redis 8、ElasticMQ 以及 `TEST_BEANSTALKD` 指定的本机 Beanstalkd 程序。测试使用本地 OTLP 收集器，不需要供应商账号。

```sh
./scripts/check --workflow telemetry --source target/tmp/telemetry/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test telemetry -- --test-threads=1 --nocapture
```

TLS 专项使用独立的 Linux 容器，配备 Rust 1.99、OpenSSL 和离线 Cargo 依赖。在守卫下用 `--network none` 启动，容器内把 `otlp.nr-data.net`、`otlp.eu01.nr-data.net`、`otlp.jp.nr-data.net`、`gov-otlp.nr-data.net`、`otlp-collector.fixture.test` 和 `wrong-name.fixture.test` 全部映射到 127.0.0.1。将隔离源码挂载在容器内的 `target/tmp/src`，将 `CARGO_TARGET_DIR` 和 `TMPDIR` 分别设为同一容器内 `target/tmp/` 下的独立目录。Docker Desktop 共享目录出现 E0463 时，使用容器内的 Linux 文件系统保存编译产物。离线依赖需包含锁文件中的 Git 依赖。从容器内应用根执行 `sh scripts/fixtures/telemetry_tls.sh`。该脚本只为本次用例生成两套临时信任根及一张服务端证书，不改宿主机信任设置。

## Webhook 跨进程拓扑

通过 `./scripts/check --workflow webhook-topology --source target/tmp/webhook-topology/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol -- topology::sqlite --exact --nocapture` 验收单节点，另用 `TEST_WEBHOOK_TOPOLOGY_FILE_CACHE=1` 验证文件缓存。将过滤名换为 `topology::mysql` 或 `topology::postgres`，在隔离 Docker 夹具上运行多节点。以 `TEST_WEBHOOK_TOPOLOGY_` 为前缀，分别给 `S3`、`SCALING`、`OUTAGE`、`OWNERSHIP` 赋值 1 验证对象存储、扩缩容、分区和所有权。再叠加 `REDIS=1` 和 `FAILOVER=1` 验证主从切换。每个开关都必须带完整前缀。

## Webhook 出站

使用三库隔离夹具、Docker Redis 8、支持 IPv6 的回环网卡及支持 `-not_before` 和 `-not_after` 的 OpenSSL。执行 `./scripts/check --workflow webhook-send --source target/tmp/webhook-send/src -- cargo +1.99.0 test --manifest-path tests/acceptance/Cargo.toml --locked --features webhook-tls --test webhook_protocol -- send:: --test-threads=1 --nocapture`。如只验证单个后端，将过滤参数改为 `send::sqlite`、`send::mysql` 或 `send::postgres`。TLS 用例仅使用自建临时证书和本地代理，不修改本机信任设置。

默认运行所选构建包含的全部场景。定位问题时用 `TEST_WEBHOOK_SEND` 选 `core`、`history`、`key_expiry`、`key_bindings`、`retention`、`diagnostics`、`fanout`、`concurrency`、`concurrency_redis`、`limits`、`endpoints`、`replay`、`schedule`、`schedule_redis` 或 `tls`。完整验收启用 `webhook-tls`，取消场景过滤。

## Webhook 入站

在隔离源码运行 `./scripts/check --workflow webhook-routes --source target/tmp/webhook-routes/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol --features webhook-tls -- routes:: --test-threads=1`。三库使用独立进程验证 HTTP、Artisan、Worker、签名审计、附件事务、处理租约、数据库派发恢复和人工重放。另设置 `WEBHOOK_ROUTES_SUITE=recovery` 重跑 Redis 8 派发恢复。仅查单提示设置 `WEBHOOK_HINTS_ONLY=1`，仅模型批量清理设置 `WEBHOOK_ROUTES_SUITE=mass-pruning`。各模式使用各自的全新临时库。
