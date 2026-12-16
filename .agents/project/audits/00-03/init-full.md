# Artisan 完整初始化验收


## 2026-12-16 · 同步启动后的完整预设复验

在 `4e54a30e0` 上叠加同步启动和 SMS 扩展交付后的修正，使用 macOS arm64、Rust 1.100.0。由外部验收夹具准备 MySQL 8.4.13 空库与独立 Redis 8。真实 Artisan 的 `install:full` 通过干净安装、重编、单机认证、双副本共享会话、头像清理、迁移竞争、调度去重及幂等重跑。安装器未调用 Docker 或 Compose。

新增 Worker 选环境回归。首个进程以 `--env=worker-acceptance` 领取任务，执行器在确认该环境的应用名称后写入就绪标记。强杀后换独立 Worker 重领并成功完成，该执行器再次验证应用名称。安装后的 `cargo check --locked -p openrust --no-default-features` 退出 0。未调用外部付费服务。日志 `target/tmp/lr01-p0/startup-final-full.log` 和 `init-full-commands.log`。本条覆盖完整预设，扩展的单独安装与停用见[专项待办](../../todo.md#官方扩展追加安装)。

## 2026-12-16 · 安装命令统一

基于 `3dbc52fc9` 的独立 macOS 源码快照，只纳入命令改名和对应测试、文档。当前使用 `install:init` 交互选择功能，`install:full` 安装非交互完整预设。内部资源和探测子命令随之调整。以下历史记录中的旧名仅用于追溯当时的运行结果。

- `cargo test --locked -p openrust --test init` 通过 24 项。真实进程 `artisan list install`、`help install:init`、`help install:full` 和 `install:init --extensions=grpc --dry-run` 均退出 0。旧入口 `init`、`init:full` 直接运行、加 `--dry-run` 或通过 help 查询均退出 1，环境文件未变化，未获取安装锁。
- 独立伪终端执行 `artisan install:init`，选择 grpc，完成 12 次提示并核对计划，在应用前取消，退出 1，未创建 .env。
- `cargo build --locked -p openrust --bin main` 后由外部夹具准备空 MySQL 8.4.13 和 Redis 8.12.2。执行 `python3 -B tests/mysql_acceptance.py -- python3 -B tests/init_full_acceptance.py` 通过。覆盖命令发现、预检失败隔离、真实 `./artisan install:full`、重新编译、单机注册登录、双副本共享会话、头像清理、动态口令、Worker 强杀恢复、迁移互斥、调度去重及幂等重跑。安装器未调用 Docker 或 Compose，未发送外部付费请求。
- 独立快照通过全仓格式检查和涉及的库及测试目标的严格 Clippy。Telescope 的 custom_storage 通过 4 项，Fortify 的 install 通过 16 项，包含逐字段核对密码、记住登录令牌及三个双因素认证字段的序列化排除规则。
- 独立快照扩大全目标检查时，Fortify 的 starter_ui.rs 第 5224 行重复加载用户模型，框架的 database_sql.rs 第 801 行触发 let_and_return。两处修正属于另批在途工作。包含该批改动的工作区快照通过 cargo clippy --workspace --all-targets --locked -- -D warnings 和 24 项安装测试，不能据此认定本次独立提交已通过全仓严格检查。
- Windows 终端脚本同步改名，未在 Windows 上重跑。未以本轮结果替代其他分支或未提交骨架的验收。

## 2026-12-16 · 43 项完整安装复验

macOS 隔离源码从默认应用开始。外置 MySQL 8.4.13 空库和独占 Redis 8，安装子进程禁止调用 Docker 和 Compose。执行 `cargo build --locked -p openrust --bin main` 和 `python3 -B tests/mysql_acceptance.py -- python3 -B tests/init_full_acceptance.py`，退出 0。核对安装后 `Cargo.toml` 的 default 列表共 43 项，含 Inertia、SMS、Bedrock、图片与 AVIF。安装后的 app、bootstrap、config、routes 未检出应用级 feature 分支。

干净安装、重新编译、单机注册及登录、两副本共享会话、头像上传和清理、动态口令、强杀 Worker 恢复、迁移互斥（竞争方退出 12）、调度去重、缺失 Cargo 后恢复、保留定制项的幂等重跑均通过。故意配置错误的 MySQL、Redis 按预期预检失败。另一轮逆向检查曾在 routes/grpc.rs、bootstrap/app.rs、routes/api.rs 和 config/reverb.rs 发现 4 个编译错误。安装器现在用框架的 register_extension! 隔离 gRPC 的模块及启动调用、Fortify 用户路由、Passport、用户、OIDC 和 Reverb 发布配置。Horizon 和 Telescope 安装器也复用可选配置注册。修正后重新取干净源码，完整流程重跑通过。脚本新增安装后 `cargo check --locked -p openrust --no-default-features`，本轮成功。未在关闭后重新启动已配置为 Redis 的生产实例，切换驱动时仍需同步调整环境变量。未调用外部付费服务，未验跨主机和 Windows。

## 2026-12-16 · 按需驱动拆分后的 macOS 安装

在 `3dbc52fc9` 基础的隔离源码中构建默认应用，运行 `tests/mysql_acceptance.py -- python3 -B tests/init_full_acceptance.py`。夹具在命令外提供空 MySQL 8.4.13 和独占 Redis 8。安装进程调用 Docker 或 Compose 会使验收失败。失败预检检查源码与环境文件不变，Redis 预检使用带驱动的子进程，连接参数通过标准输入传递。

`init:full` 写入 42 项功能。安装、重编译、单机注册登录、双副本共享会话、头像读写与清理、双因素、强杀 Worker 后恢复、迁移互斥、调度去重、缺失 Cargo 后恢复及幂等重跑全部通过。重跑保留定制路由、环境、功能与迁移清单。未发送真实付费请求。此轮快照早于 Reverb 的 Redis 拆分，安装产物仍含认证相关条件编译，最终快照须另验。

交付契约见[完整初始化计划](../../plans/archive/init-full.md)。该入口复用 OpenRust 的源码安装器、包发现、原生迁移和 Redis 锁。独立 HTTP、Artisan 与 Worker 子进程使用最终应用产物验证基础链路。安装步骤延续[历史初始化验收](init.md)中的配置优先级、资源发布、失败重跑和迁移隔离契约。

`--dry-run` 的只读边界从 Artisan 运行开始。源码入口 `./artisan` 使用既有 `cargo run` 启动命令，首次运行可能生成 CLI 编译产物。预览自身不写应用配置或脚手架，也不连接外部服务。

## 功能清单

| 能力 | 安装及启用条件 | 后续使用入口 |
| --- | --- | --- |
| API／Sanctum、广播频道及 gRPC | 复用单项安装器发布应用注册。 | 应用 API、广播频道及 gRPC 服务注册。 |
| Passport、Fortify、Passkeys、用户套件 | 安装 Passport 配置、迁移及密钥；用户套件选用 `full`，发布 Fortify 接线、REST 资源、页面和语言文件。浏览器设备页读取原生 Redis 会话，设备索引沿用 MySQL。 | `/register`、`/login`、`/user/profile`、`/user/sessions`、OAuth 客户端命令。外部 WebAuthn 使用 HTTPS 和匹配的 Origin。 |
| Reverb、Socialite、OIDC／SSO、Precognition | Reverb 和 OIDC 发布各自配置；Socialite 由特性装配，Precognition 使用核心中间件。 | 广播监听随环境启用；OAuth／OIDC 提供商、回调和本地账号绑定由应用配置；路由自行应用 `precognitive`。 |
| Webhook 接收和发送 | 分别构建两个特性，通过包发现注册 Provider、默认配置与编译迁移。 | 业务添加回调、处理任务和签名配置，配置发送目标及消费者。 |
| Activitylog、Cashier、Horizon、New Relic、Pail、Pay、Pennant、Pulse、Scout、Settings、Telescope | Cargo 特性、已有 Provider 和包默认配置；有编译迁移的包随原生迁移执行。 | 应用按业务使用对应门面、命令、队列及仪表盘；支付、APM 和外部索引按实际环境设置。 |
| Inertia、AI、AI Gateway、Chat、Content Moderation、EVM Wallet Vanity、Tinker、Web3、MiniJinja、OpenTelemetry | 完整预设启用对应特性，依赖关系沿用 Cargo 清单。普通应用默认使用 Blade 和 API。 | 选择 Inertia 欢迎页时配置 `INERTIA_HOME=true`。外部模型、区块链节点和遥测服务由应用按需配置。 |
| 数据库词条 | 启用 `localization-database` 和包提供的词条迁移发布入口。采用数据库词条时，应用显式发布迁移并注册加载器及资源分组。 | `localization-database-migrations` 发布标签、`DatabaseLoader` 和 `Lang::refresh_default_source`。 |
| 机器翻译 | 启用 `translate`，由包发现注册 Provider、默认配置及门面。 | `Translate` 门面。使用供应商前按需配置具名服务和凭据。 |
| 内置缓存、会话、队列、锁、调度和其他核心能力 | 复用框架默认装配，完整预设共享 MySQL 与 Redis。 | 应用门面、HTTP、队列 Worker、`schedule:run`。 |

SMTP、真实短信、支付、机器翻译和外部身份供应商按使用场景提供账户及凭据。测试使用两个独立的本机应用进程共享 MySQL 与 Redis；Redis Cluster、真实生产负载均衡及 TLS、原生 Windows 和 Linux 复用各自的发布验收范围。

逐项核对根应用 Cargo 清单和包发现元数据后，完整预设覆盖全部 20 个官方可选包及 Sanctum。Passkeys 由 Fortify 引入，Blade 编译器和包发现由框架及构建脚本引入。广播、gRPC、Precognition、SSO 与用户套件沿用既有核心模块和应用接线。

## 运行结果

- macOS arm64、Rust 1.94.0、MySQL 8.4.13 和 Redis 8.10.3。首轮在 `1c0dbe8b5` 上叠加本批生产改动。数据库词条扩展改名后，在含 `192ba0f8e` 的干净源码完整复验，并确认命令预览和安装清单使用 `localization-database`。服务由测试夹具在外部独立启动，公开源码入口 `./artisan init:full` 的进程路径拦截 Docker 和 Docker Compose 调用。
- 新项目的只读预览、已有驱动冲突、生产迁移未授权、缺少数据库配置及 Redis 不可用检查均通过。正式命令从干净应用完成构建、迁移和 HTTP／Artisan／Redis Worker 自检。实际浏览器路由完成注册、登录、退出及设备会话读取，两个同时运行的应用进程共享登录态。
- Redis Worker 在保留任务后被强制终止，独立 Worker 在重试窗口后完成该任务。原生迁移锁竞争返回 12，`init:full` 同时报告失败，释放后迁移正常。两个独立调度进程只留下一个 `on_one_server` 任务标记。
- 模拟 Cargo 不可用后保留 `.env`、密钥及自定义路由。锁释放后再次完整初始化成功，重跑前后的既有配置字节、应用清单和迁移文件集合一致，进程传入的数据库 URL 未输出或落盘。实际终端上的原有 `init` 向导可选择扩展及取消，取消后保持文件内容。
- 三语 VitePress 构建通过。根路径及 `/docs/` 下，三语部署指南链接在桌面和手机共 12 组浏览器校验中均打开正确的安装章节。

- `cargo fmt --all --check` 通过。Cargo 回归中原 `init` 的 16 项与原生数据库会话的 2 项通过，覆盖数据库会话加密、元数据和 Guard 归属。 Fortify 浏览器设备的 7 项回归通过，包括不受支持的驱动及同名自定义处理器拒绝。 Rust 1.94.0 的工作区全目标严格 Clippy（`--workspace --all-targets --locked -- -D warnings`）通过。

## 机器翻译纳入预设

- 在 `699ad83cd` 的干净源码叠加本批改动，通过公开 `./artisan init:full` 入口从零安装。预览包含 `translate`，安装后的 Cargo 默认特性覆盖基线清单的 20 个可选包及 Sanctum。已安装应用通过包发现解析 `Translate` 门面，未提供供应商配置时返回 `DefaultNotConfigured`，环境文件未生成默认供应商。真实供应商调用留给采用该服务的应用验收。
- macOS arm64 上的真实 MySQL 8.4.13、Redis 8.10.3 单机与同机双副本验收通过，覆盖注册登录、共享会话、Worker 恢复、迁移锁及调度去重。命令进程路径继续拦截 Docker 和 Docker Compose 调用。
- 单机和双副本场景通过后，32 GB 磁盘停线中断最后一次重跑。持锁清理之后，使用同一已安装源码在新的隔离 MySQL 和 Redis 上连续运行两次 `init:full`，第二次报告没有待执行迁移。两次均保留 `.env`、应用密钥、Cargo 清单、定制路由及迁移文件内容。
- Rust 1.94.0 格式检查、三语文档构建和 12 组浏览器检查通过。

复现时用项目内干净源码和专属 Cargo 目录。先用 Rust 1.94.0 构建 `main`，从隔离源码运行 `python3 -B tests/mysql_acceptance.py -- python3 -B tests/init_full_acceptance.py`，外部通过 `OPENRUST_TEST_REDIS_HOST` 和 `OPENRUST_TEST_REDIS_PORT` 提供隔离 Redis 服务。运行日志集中于本批 `target/tmp/init-full/`。
