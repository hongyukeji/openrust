# 2026-12-20 框架与官方扩展回归

## 口径

以 `bae8d23ae` 为起点，macOS arm64，Rust 1.99.0，沿用仓库 `Cargo.lock`。按 Cargo 元数据选择 36 个 `openrust-*` 包（含框架和过程宏）及两个 `module-*` 模块。默认应用和第三方包的独立测试不计入本表。

| 范围 | 结果 |
| --- | --- |
| 默认依赖组合 | 38 个库目标、713 个集成目标。首轮 61 个目标非零退出，标准报告中 139 项失败，另有栈溢出。修复并复跑受影响目标后，按各目标最近一次默认结果汇总，框架 3,463 项、其余 1,121 项通过，187 项标为忽略，失败 0。自定义入口按进程退出码另验。 |
| 文档测试 | 83 项通过，含预期编译失败的契约示例。 |
| 扩展专项 | Telescope 打开 `redis` 的 `provider` 38 项通过，含独占 Redis 的录制验证。EVM 独立二进制的测试入口无内置用例，另以 `standalone` 编译实际二进制并执行 `--help`，`matcher` 两项通过。 |
| 功能组合 | 补齐 `cloud`、`cloud_events`、`cloud_failed_jobs`、`filesystem_s3`、`image_limits`、`images` 六个显式门控目标。另按测试源码的 feature 条件复验 Sanctum、Fortify、Admin、Inertia、邮件、队列、存储等。默认和组合累计覆盖 719 个集成目标，重复执行不累加成用例总数。 |

## 复跑与判定

从仓库根使用 [构建守卫](../conventions.md#构建产物管理) 和独占工作流。以 `cargo +1.99.0 metadata --locked --no-deps --format-version 1` 枚举测试目标。按包和目标分批执行 `cargo test --locked -p 'openrust-*' -p 'module-*'` 的 `--lib`、`--test <名称>` 和 `--doc`。大批次以 `--no-run --message-format=json-render-diagnostics` 取出 Cargo 生成的测试程序，在所属包根运行，检查构建状态、实际用例数和进程退出码。首次扫描后按受影响目标复跑，未在最终代码上重新冷编每个已通过目标。

- 启用功能时保留相同的包选择，显式使用包名限定的 `--features`。图片组合至少带 `openrust-framework/image,openrust-framework/avif,openrust-framework/s3`。认证组合带 `openrust-framework/sanctum,openrust-fortify/sanctum,openrust-fortify/socialite`。按需补齐其余驱动，单独关闭驱动验证默认路径。
- 使用 SQLite 临时文件和 [MySQL](../../../scripts/fixtures/mysql_acceptance.py) 8.4.13、[PostgreSQL](../../../scripts/fixtures/postgres_acceptance.py) 18.7 夹具。每个涉及写入的集成程序独占临时库，Worker、类型化连接和迁移创建专项分配独立目标。复验无符号数、时间戳边界、原生参数类型、SQLite 语句重编译、连接失效和并行建库。PostgreSQL 空闲连接复用前增加有时限的探测，尚未量化额外往返的吞吐影响。
- 另以 `-p openrust-framework --test optional_drivers` 验证关闭驱动时无连接，单独执行框架 `--lib -- --include-ignored` 61 项通过。后者需要一次性 PostgreSQL 容器、可建库角色及对应的 `TEST_POSTGRES_CREATION_PORT` 和 `TEST_POSTGRES_CREATION_PASSWORD`。使用 [PostgreSQL TLS](../../../tests/acceptance/tests/database_tls.rs) 与 [MySQL TLS](../../../tests/acceptance/tests/database_tls.rs) 当时的 `--client-bin` 参数指定原生工具目录（[当前复跑命令](../../../tests/README.md#数据库-tls-与快照)），双向 TLS 和 Artisan 快照往返均通过。MariaDB 13 的同名 `mysqldump` 不接受 MySQL 的 `--ssl-mode`，复验使用隔离的 MySQL 8.4.13 客户端，未关闭证书检查。
- Redis 8.12.2 使用独立临时实例。缓存时钟测试指定 `CACHE_FACADE_DRIVER=redis`。复用 [恢复](../../../tests/acceptance/tests/redis_topology.rs)、[Sentinel](../../../tests/acceptance/tests/redis_topology.rs)、[Cluster](../../../tests/cache/redis_cluster.sh) 和 [Settings](../../../scripts/fixtures/settings_coordination.py) 的隔离环境，验证回执丢失、主从切换、Horizon 分片和断连恢复。Web3 RPC 指向临时 Docker Anvil，链 ID 31337。
- 复验 Artisan 环境选择、Provider 生命周期、HTTP 路由模板脱敏和日志、异常隔离、邮件表前缀与 Worker。Chrome 和 Playwright 实跑 OIDC 及 Passport 授权。Passport `authorization_code` 56 项含 3 项浏览器测试。启用 Sanctum 时由头像迁移建列，Fortify `starter_ui` 112 项、三库自定义用户及凭据测试通过。Admin 的授权、会话、菜单与撤权共用原登录态，`session` 36 项通过，两个手工预览保留。图片和限制合计 32 项，上传校验 25 项，错误转换 29 项通过。

## 边界

Rust 1.100.0 使用 `--final-checks`。磁盘触及 32 GB 停线时守卫停止了首次严格检查和 Telescope 组合构建，持锁清理后重跑，两项均正常退出。最终 `cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets --locked -- -D warnings` 均通过。

忽略计数包含父测试另行启动的子进程入口及单独运行的隔离专项。未无条件运行全部 `--ignored`。手工联调页面、外部官方签名和公共 HTTPS 图片等依赖外部输入的用例未计为通过。协议夹具不证明真实云账号或付费服务可用。本轮未穷举所有 feature 排列，未执行 Windows、Linux 发布验收。
