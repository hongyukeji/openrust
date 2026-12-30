# REL-V01 最低工具链

## 968058847 建库超时与重跑 {#rel-v01-968058847-database-creation-deadline}

Windows x64 使用 `968058847` 轻量 ZIP 的实际程序。隔离 MySQL 8.4.13 持有全局读锁，隔离 PostgreSQL 18.7 持有数据库目录的共享锁。两库均确认目标库初始不存在。指定 `acquire_timeout=2` 后执行 `artisan migrate --force --no-interaction`，两条路径均在 2.06 秒退出 1，诊断指向建库操作且未显示夹具凭据。锁仍持有时目录中没有目标库。

释放锁后，两台数据库均完成此前提交的建库请求。重跑 Artisan 成功写入三条迁移，待执行检查返回空。部署端收到建库超时后应先核对服务器目录，再重跑迁移。守卫 `rel-v01-db-create` 用时 16.72 秒，退出 0。日志为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-create-timeout.log`。

## 968058847 数据库 TLS、快照及主备切换 {#rel-v01-968058847-database-consumers}

Windows x64／Rust 1.99.0 对冻结源码执行 `cargo test --locked --offline --no-fail-fast --manifest-path tests/acceptance/Cargo.toml --test database_tls -- --test-threads=1 --nocapture`。两个 Rust 入口调用五项框架用例，均通过。隔离 MySQL 8.4.13 实测证书链和服务器身份的区分、双向 TLS 查询、两种 Artisan 建库配置以及 SQL 快照擦除与恢复。隔离 PostgreSQL 18.7 实测传输模式、客户端身份、启动参数、建库，以及 SQL 与归档快照恢复。错误证书和拒连按预期失败，失败转储无遗留文件。Windows 客户端复用此前核验的 MySQL 8.4.13 和 PostgreSQL 18.7。守卫 `rel-v01-api` 用时 695.66 秒，退出 0。

以 `database_promotion` 夹具启动已核对摘要的 `968058847` 原生 Windows x64 轻量程序，分别在隔离 MySQL 8.4.13 和 PostgreSQL 18.7 搭建主备。主节点停止、备节点实际提升后，原应用进程通过同一地址恢复，迁移状态及探针数据一致，同一 Cookie 延续原数据库会话。两库均真实撤销并重跑最后一条迁移，应用进程保持运行。守卫 `rel-v01-8e97c` 两项通过，用时 41.52 秒，退出 0。

Docker Desktop 的 Linux x86_64 轻量镜像通过原生 MySQL Unix 套接字。两容器共享临时套接字，网络被禁用，MySQL 报告 `skip_networking=1`，应用 TCP 配置指向回环端口 1。三条迁移、幂等重跑、首页和健康页通过，错误套接字与在套接字上强制 TLS 均退出 1。守卫 `rel-v01-unix-socket` 用时 18.19 秒，退出 0。

隔离 MariaDB 11.8.10 复用冻结框架的两个 Rust 用例，验证首选 TLS 仅在不可用时回退、强制 TLS 拒绝明文及快照冲突只重试外层事务。用同候选 Windows 轻量程序执行三条迁移，重跑无待执行项。明文夹具显式设置 `ssl-mode=disabled`。守卫 `rel-v01-api` 用时 8.25 秒，退出 0。

同一冻结源码执行 `cargo test --locked --offline -p openrust-framework --test database_pool_health -- --test-threads=1 --nocapture`，对真实 MySQL 8.4.13、PostgreSQL 18.7 和 SQLite 共通过 11 项。验证服务端空闲连接卡死时并发换出、连接寿命与过期回收、连接初始化共享获取期限，以及 SQLite 会话复用和文件池重开。守卫 `rel-v01-api` 用时 101.67 秒，退出 0。

原始记录在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `exact-database-tls.log`、`exact-database-promotion.log`、`exact-linux-unix-socket.log`、`exact-mariadb-retry.log`、`exact-database-pool.log`。服务端数据库均为本机隔离 Docker 夹具。 [目标平台与部署条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 968058847 的冻结候选与预检 {#rel-v01-968058847-workspace}

冻结 `968058847b995da88062e842cf2fd66313906ec8`。Git 归档的 SHA-256 为 `5e59a7b46fe378202f8bc79bb864927aff3c75d4c34b2bc4ae7b1151884d9e22`，文件清单与该提交的 8,129 个普通文件一致。两套锁文件与 `fa485da85` 相同；完整安装投影核对 69 个生成文件和 44 个默认 feature。Windows 和 Linux 的轻量、完整预设共八组普通与构建依赖检查通过，包版本和许可字段与 `fa485da85` 一致。

Windows x64 的 Rust 1.99.0 通过守卫的 879 个工作区目标和 93 个独立验收清单目标的格式检查。`cargo clippy --workspace --all-targets --locked -- -D warnings` 用时 1,097.03 秒，独立清单的 `cargo clippy --locked --offline --manifest-path tests/acceptance/Cargo.toml --all-targets -- -D warnings` 用时 53.52 秒，均退出 0。Cargo 发现 42 个工作区包的 816 个测试目标及独立验收清单的 86 个测试目标。候选源码中受 Git 跟踪的 Python 测试为零。独立 Git 索引的品牌检查通过 83 行来源、许可及外部契约，四模块台账复算 520/520。42 个包继承命名策略，实际 Rust 消费者通过三项拒绝及常规命名编译。

三语普通站点在锁定 npm 依赖下构建成功。Chromium 实测根路径和 `/docs/` 下各三语、桌面与移动端 API 导航，覆盖未接入 Rustdoc 时的菜单与链接状态。原始证据位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `snapshot.json`、`full-projection.json`、`candidate-graphs-discovery.log`、`brand-and-module-current.log`、`windows-workspace-final.log`、`windows-independent-{format,final}.log`、`docs-ordinary.log` 和 `docs-ordinary-browser.log`。制品与 Rustdoc 集成分别记录实际结果。

继续验收两套完整制品和 Rustdoc 时触及 32 GB 停线，三个守卫均以 75 退出。守卫持锁回收 36,180,471,808 字节，可用空间恢复至约 81.12 GB。复核后，候选源码归档、已验 Windows 轻量 ZIP 的 SHA-256 和 Linux 轻量 OCI 索引都与停线前相符。按顺序恢复后续构建。停线记录和复核结果保存在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的三个 `*-disk-stop.log` 和 `disk-stop-preservation.json`。

## fa485da85 的冻结源码与格式检查 {#rel-v01-fa485da85-workspace}

冻结 `fa485da8519744adf507c3b5217795a43a602a3a`，归档 SHA-256 为 `74d71c2c22026c75a4496bb1890046e0fd55adef2e54fa707059fbfa7b4fff2a`。核对 8,129 个普通文件和 69 项完整安装投影。两套锁文件与 `16b3311bd` 相同，Windows 与 Linux 的八组普通及构建依赖名称、版本和许可声明一致。

Windows x64 Rust 1.99.0 经守卫分批检查工作区 879 个目标和独立验收清单 93 个目标的格式。Cargo 发现工作区 816 个测试目标及独立清单 86 个测试目标，冻结提交中的 `tests/` 和包测试目录无跟踪的 Python 测试。同一冻结源码的 `--final-checks` 运行 `cargo clippy --workspace --all-targets --locked -- -D warnings`，在 865.50 秒退出 0。日志位于候选目录的 `windows-workspace-final.log`。 [Reverb 开发回归](08-02/README.md#redis-configured-timeout) · [Linux 制品实测](08-04/docker.md#rel-v01-fa485da85-linux)

使用独立 Git 索引核对同一归档的正式品牌表述，83 行来源、许可及外部契约记录通过。四模块台账复算 520 项，42 个工作区包均通过命名与测试入口核对。实际编译器拒绝三种错误命名，正常命名的独立消费者通过。原始记录为 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/brand-and-module-current.log`。

同一冻结源码的独立清单执行 `cargo clippy --locked --offline --manifest-path tests/acceptance/Cargo.toml --all-targets -- -D warnings`，在 Windows x64 的守卫中 40.20 秒退出 0。另定向运行 `openrust-reverb` 启用 `redis` 的诊断队列单元测试，1 项通过。原始记录为候选目录的 `windows-independent-final.log`。 [实际输出压力回归](08-02/README.md#rel-v01-fa485da85-backpressure)

## 2026-12-28 候选 16b3311bd 的工作区门禁 {#rel-v01-16b3311bd-workspace}

固定 `16b3311bd211037020c4fd1ffbbf6c87b1531d33`。Git 归档 SHA-256 为 `18818ddda0ab444f24aacf4d1288be020aaa3b3c102385527f331c89e1af5104`，构建与文档隔离源码各有 8,128 个普通文件逐字节匹配。根和独立验收锁文件的 SHA-256 分别为 `1ef462d4fd246cdc3e8273878dfffe7d6fa00e939ae2974912184dd175477a9e` 与 `d356a0e742077b58e8e4eec1801a8d2ecbd9697fde647989e316f67925557270`。

原生 Windows x64 MSVC、Rust 1.99.0，经 `artisan-db-sqlsrv --final-checks` 验证 879 个 Cargo 目标的格式。锁定依赖的全工作区、全目标严格 Clippy 退出 0。以独立 Git 索引核查品牌、许可及外部契约登记 83 行。按候选归档复算四模块台账 520 项，并核对各测试目录的文件清单。

运行回归和站点首轮并行时触及 32 GB 停线。守卫安全停止任务，持锁回收 48,315,162,624 字节后报告可用空间 92,361,216,000 字节。源码与归档的逐字节核查再次通过。站点复用已完成的独立 Rustdoc 顺序恢复。证据位于 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/` 的 `snapshot.json`、`workspace-final.log`、`brand-and-module.log`、`windows-consumers.log`、`rustdoc-site.log` 及 `source-after-disk-stop.log`。 [站点验收](laravel-rust-navigation.md#rel-v01-16b3311bd-docs)

### Windows x64 应用与三库消费者 {#rel-v01-16b3311bd-windows-consumers}

同一候选在 32 GB 停线清理后顺序执行 Windows x64、Rust 1.99.0 的回归。默认组合的 14 个 Cargo 目标报告 318 项通过。实际消费者包括 27 项启动、7 项配置缓存、38 项首页和视图，以及查询、中间件、会话、类型化填充、Pulse 和 Telescope。具名数据库的适用分支由独立真实服务复验。

集中复验发现两处夹具前提。MySQL 中 Telescope 域名和路径用例串跑时共用诊断表，路径测试读到了上个用例留下的三条事件。两组改用按应用分配的独立前缀。PostgreSQL 的 `in_order_of` 测试沿用了 `?` 断言。现在核对 PostgreSQL 的第二个绑定 `$2`，SQLite 和 MySQL 继续核对 `?`，同时验证实际排序、参数顺序和游标约束。

隔离 SQLite 复跑排序入口和两扩展 Provider 95 项。真实 MySQL 8.4.13 通过 7 项，PostgreSQL 18.7 通过 16 项。覆盖类型化排序、会话截止秒与 Artisan 清理、HTTP 验证填充、Pulse 批次与保留期、Telescope 域名、路径和慢查询，以及 PostgreSQL 的预备语句复用、失效、事务和类型绑定。日志位于候选目录的 `windows-consumers-resume.log`、`windows-consumers-isolated.log` 和 `windows-consumers-dialects.log`。两处后续改动限测试夹具。

同一源码的默认 Windows x64 应用通过 `scripts/release_app_smoke.py` 的真实进程验收。两次 SQLite 迁移、状态查询、Artisan 正常与错误退出、数据库 Worker 暂停和跨进程恢复、数据库缓存清除及调度均通过。首页及 `/up` 返回 200，未知 API 的 GET 和 POST 返回 JSON 404。程序使用 Rust 1.99.0 的开发构建，日志在 `windows-consumers-dialects.log` 的应用阶段。

独立 Blade 的算术与原生块消费者均通过。Artisan 三语教程的 255 个示例，以及表单请求与验证规则的生成、发布和实际 HTTP 消费者通过。 [独立 Blade](testing-rust.md#windows-rust-naming-encoding) · [三语教程](testing-rust.md#windows-artisan-tutorials)

<a id="rel-v01-5af36abe7-sqlsrv-tls"></a>

## 2026-12-27 冻结候选的 SQL Server IPv6 TLS

使用 SQL Server 2022 CU28 GDR1 Developer 隔离容器，实际服务版本 `16.0.4335.5`。微软已用 GDR1 替换此前 Linux CU28 镜像。分段从官方注册表取回并逐一验证清单、配置和三层的摘要。运行镜像清单为 `sha256:aa8b3d8c1fcfbc2613c30c9f47df4cdb83cca7d1af3793809be23d9268dc8aff`，SQL Server 查询确认本地地址 `::1`、`encrypt_option=TRUE`。证书和测试数据库使用当轮隔离材料。 [SQL Server CU28 更新说明](https://support.microsoft.com/en-us/servicing/sql/sql-server-2022/cumulative-update/kb5125472-cu28)

冻结候选 `5af36abe7` 的 Windows x64 轻量 EXE 通过裸 IPv6 地址、方括号地址和连接 URL，使用独立 CA 验证 TLS，执行三条实际迁移。两种设置重跑均无待迁移项。错误 CA、错误证书地址及错误登录全部返回非零且诊断隐藏凭据，正确设置仍能读取原账本。Windows 的 `artisan db` 对只配置连接私有 CA 的场景给出预期提示。

同一候选的 Linux x86_64 轻量制品调用经发布摘要校验的 Go 版 `sqlcmd` v1.11.0。通过 `artisan db sqlsrv` 从标准输入提交 SQL，经 IPv6 得到实际回显和服务器加密状态。替换信任 CA 后连接被拒绝。SQL Server 的库和临时材料随夹具回收，Windows 原生客户端通过系统信任库登录的组合及 SQL Server 驱动的查询和事务细项按各自范围跟踪。 [Go sqlcmd 固定发布](https://github.com/microsoft/go-sqlcmd/releases/tag/v1.11.0) · [Artisan 客户端开发记录](00-03/README.md#sqlsrv-client)

构建守卫 `sqlsrv-tls-runtime-5af36` 退出 0，耗时 25.55 秒。日志、镜像验证记录和收据位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/sqlsrv-tls/`。收据 SHA-256 为 `922eabf0b50ed2fcc7d0818fd91982be5d9aec449999c43de63ea4dee9db8299`。

后续同源复验经 Linux x86_64 轻量镜像的原生 SQL Server 驱动和 `artisan migrate:status`，使用 IPv6 TLS 读取 Windows 制品写入的同一三条迁移。替换私有 CA 后返回非零，原生驱动隐藏连接详情。两平台原生入口、Linux 的 Go 客户端及拒绝分支同轮通过，守卫耗时 28.73 秒。原始结果在同目录的 `runtime-linux-native.log` 和 `receipt-linux-native.json`，收据 SHA-256 为 `37e6d6841f73aeb8b322bfd3ed9099956a0e552bbc2e88d8975b01c035319cc2`。

<a id="rel-v01-5af36abe7-startup-auth"></a>

## 候选 5af36abe7 的同步启动与认证邮件

Windows x64 MSVC、Rust 1.99.0，在冻结源码上经 `artisan-db-sqlsrv` 执行以下两个测试目标。

- `cargo test --locked --offline -p openrust --test local_startup_callbacks` 的 3 项通过。实际捕获 `Rc` 的认证、路由和中间件回调在同步构建阶段执行一次。应用交给新线程后正常启动，Artisan `list` 返回 0。Provider 配置失败时回调未执行，独立进程验证环境覆盖、缓存、Provider 顺序和延迟工厂。
- `cargo test --locked --offline -p openrust --test password_reset_http -- --test-threads=1` 的 4 项通过。为 SQLite、MySQL 8.4.13 与真实 SMTP 使用隔离夹具。实际 HTTP 验证未知邮箱、重复申请限流、重置令牌仅消费一次、默认和自定义邮件。SQLite 与 MySQL 均验证邮箱变更后旧链接拒绝、并发验证仅发一次事件及验证后的身份。Mailpit 从实际 SMTP 收件提供重置和验证链接供回访，夹具要求 `REQUIRE_VERIFY_MYSQL=1` 与 `REQUIRE_MAILPIT=1`。

运行日志位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `local-consumers-Startup.log` 和 `local-consumers-AuthMail.log`。两份夹具均随本轮回收。其他正式身份、邮件供应商和生产组合按各自范围验收。

<a id="rel-v01-5af36abe7-http"></a>

## 候选 5af36abe7 的 Windows 启动与 HTTP 回归

原生 Windows x64 MSVC 与 Rust 1.99.0，经 `artisan-db-sqlsrv` 在冻结源码上执行以下测试。实际运行 19 个 Cargo 目标，108 项通过，0 项失败或忽略。守卫 506.53 秒正常退出。

```sh
cargo test --locked --offline --no-fail-fast \
  -p openrust-framework -p openrust --no-default-features \
  --test typed_conditional_rules --test typed_query --test typed_nested_validation \
  --test typed_json --test validation_json_projection --test validation_password_input \
  --test typed_input_transforms --test decimal_validation --test test_response_metadata \
  --test handler_urls --test native_request_guard --test native_user_provider \
  --test native_verification_mail_view --test native_composite_identity \
  --test typed_auth_configuration --test startup --test config_cache \
  --test testing_service_swap --test middleware_lifecycle
```

- `startup` 和 `config_cache` 分别运行 27 项和 7 项，覆盖 Provider 顺序、启动失败、配置缓存生成和恢复、实际 HTTP、Artisan 与生成模板。服务替换用例验证 TestApp HTTP、跨应用隔离、延迟 Provider 和移除替身后的错误恢复。
- HTTP 验证覆盖 JSON、表单、查询、稀疏位置、类型化金额、严格 JSON 成员、动态确认和密码旧输入脱敏。处理器签名重定向验证重复 `signature` 拒绝、应用时钟到期、相对 Location 以及查询参数顺序，真实 TCP 和 Artisan 验证处理器生成链接。
- 类型化认证验证原生 Axum 提取、跨请求隔离、复合租户标识、邮件视图、读取主库的新密码、当前设备保留及其他设备回收。CORS 验证单来源、预检、错误和结束中间件的流式顺序。

日志为 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/local-consumers-Http.log`。可选扩展、平台和其余交付组合按专项账本继续核对。

<a id="rel-v01-5af36abe7-database-tls"></a>

## 候选 5af36abe7 的 Windows 数据库 TLS 与快照

原生 Windows x64 MSVC 与 Rust 1.99.0，在冻结候选 `5af36abe7` 的隔离源码上经守卫 `artisan-db-sqlsrv` 执行 `cargo test --locked --offline --no-fail-fast --manifest-path tests/acceptance/Cargo.toml --test database_tls -- --test-threads=1 --nocapture`。两个 Rust 入口实际执行五项框架用例，全部通过。守卫 464.67 秒正常退出。项目临时目录中的 Oracle 8.4.13.1 ZIP 提供 MySQL 8.4.13，EnterpriseDB 18.7-4 ZIP 提供 PostgreSQL 18.7。Oracle ZIP 核对发布摘要与固定公钥指纹的签名，EDB ZIP 核对官方 SHA-256，且三个 PostgreSQL 可执行文件的 Authenticode 验证通过。 [MySQL 官方归档](https://dev.mysql.com/downloads/file/?id=561917) · [MySQL 签名](https://dev.mysql.com/doc/refman/8.4/en/checking-gpg-signature.html) · [PostgreSQL 官方摘要](https://get.enterprisedb.com/postgresql/postgresql-18.7-4-windows-x64-binaries.zip.sha256)

- MySQL 8.4.13 通过证书链与服务器身份区别、真实双向 TLS 查询、Artisan 两种配置的建库和 SQL 快照擦除恢复。
- PostgreSQL 18.7 通过真实传输模式、客户端身份和启动参数、Artisan 建库以及 SQL 和包含探针数据的归档恢复。拒连和证书错误按预期拒绝，失败的转储未留下快照。

两个服务使用独立临时 Docker 夹具。日志为 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/local-consumers-DatabaseTls.log`。Unix 套接字、MariaDB 和主备切换分别沿用已有验收记录，目标平台和生产拓扑继续按发布矩阵验证。 [复跑方式](../../../tests/README.md#数据库-tls-与快照)

<a id="rel-v01-5af36abe7-windows"></a>

## 候选 5af36abe7 的 Windows x64 门禁

固定 `5af36abe76733f0b9448770d2e0fbc41e2f03be9`。三份隔离源码各核对 Git 归档的 8,128 个普通文件，全部逐字节一致。归档 SHA-256 为 `3320cb02e0baf9a95f965cf40c4ecd861dd2f6cc2bc7a97ad0272fc4f22c1343`。根锁文件与独立验收锁文件的 SHA-256 分别为 `1ef462d4fd246cdc3e8273878dfffe7d6fa00e939ae2974912184dd175477a9e` 和 `d356a0e742077b58e8e4eec1801a8d2ecbd9697fde647989e316f67925557270`。

原生 Windows x64 MSVC 使用 Rust 1.99.0，经 `artisan-db-sqlsrv --final-checks` 核对 879 个 Cargo 目标格式，锁定工作区默认 feature 的全目标严格 Clippy 通过。Tinker 标准 Release 通过真实 Artisan、公开应用模型、Evcxr 的 4 个用例和原生终端。框架 SQLite 改动另有隔离三库的 145 项消费者证据。Windows 和 Linux 的默认与完整预设，对普通及构建依赖共八组锁定包名、版本和许可声明逐项对照，与 `c0f3ffe41` 一致。 [Tinker](../plans/tinker-native-repl.md#windows-standard-release-lockfile) · [三库回归](02-04/README.md#sqlite-native-connection-owner)

冻结清单、工作区门禁、Tinker 与依赖对照原始记录在 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `snapshot.json`、`workspace-final.log`、`tinker-windows-release.log` 和 `release-graph.log`。默认和完整发布预设按各自制品账本记录。

## 候选 c0f3ffe41 的 Windows x64 本地回归 {#rel-v01-c0f3ffe41-windows}

固定 `c0f3ffe41a51f23111d307c2f3e6b73cc9910adc`，原生 Windows x64、Rust 1.99.0。Git 归档 SHA-256 为 `03925be8808b8508d21ecf7ba78877a6a9c8dc693289415aca4c9ac85bc6f460`。根与独立验收锁文件 SHA-256 分别为 `1ef462d4fd246cdc3e8273878dfffe7d6fa00e939ae2974912184dd175477a9e` 和 `d356a0e742077b58e8e4eec1801a8d2ecbd9697fde647989e316f67925557270`。复用工作路径和缓存，两份隔离源码逐字节匹配 Git 归档的 8,128 个文件。

守卫 `artisan-db-sqlsrv --final-checks` 核对 879 个 Cargo 目标格式，锁定工作区默认 feature 的全目标严格 Clippy 退出 0。`startup` 的 27 项通过。隔离实际应用实测三条 SQLite 迁移及重跑、Artisan 成功和未知命令、数据库 Worker 暂停与重启、缓存清理、调度、HTTP 200 和 404。`549901997` 的应用实现相同，`welcome` 38 项与 `router_groups` 10 项通过。`artisan_entry` 在 Windows 因 Unix 条件发现 0 项，平台适用性按原测试定义。 [全特性 Rustdoc 与三语站点](laravel-rust-navigation.md#rel-v01-c0f3ffe41-docs)

原生框架 `database_raw_expression`、`http_client`、`queue_worker`、`workflow_store` 汇总 105 项通过，五个供父测试调用的独立进程夹具沿用原有标记。另设必验数据库开关后定向重跑 `database_raw_expression`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 合计五项全部通过，两个服务端临时库均已回收。本轮的队列与工作流回归使用默认配置，其他驱动组合按原账本和候选矩阵跟踪。

原始记录在 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/{working-source,workspace-final,app-consumers,framework-consumers,raw-databases}.log` 及 `rc-549901997/app-entrypoints.log`。既有 Windows 发布 ZIP 与 Docker Compose 验收继续沿用其构建提交，最新组合制品和其他平台随发布矩阵复验。

<a id="rel-v01-8e97c-windows"></a>

## 候选 8e97ccf10 的 Windows x64 核对

原生 Windows x64 MSVC 在 `8e97ccf109618dffea9d497e25602836d0b75e40` 上以 Rust 1.99.0 和锁定依赖跑完完整安装及两套预设的独立 Release。两套预设的根锁文件 SHA-256 均为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。守卫 `rel-v01-8e97c` 执行 `cargo tree --locked --offline --target x86_64-pc-windows-msvc --edges normal,build --features standalone` 查看实际依赖图。轻量和完整预设分别有 471 和 871 个唯一节点，均有许可证声明。实际许可证随附和运行结果见[轻量制品验收](extension-release-licenses.md#rel-v01-8e97c-windows-default-zip)及[完整制品验收](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip)。

同一候选用稳定版 Rust 1.100.0 复核格式。Windows 命令长度限制返回 206 后，按锁定 Cargo 元数据及 Rust edition 分批运行 `rustfmt --check`，42 个成员的 876 个 edition／目标路径组合通过。独立验收包的 `cargo fmt --manifest-path tests/acceptance/Cargo.toml --check` 也通过。日志位于 `target/tmp/rel-v01-8e97c/` 的 `dependency-graph-*.log`、`fmt-root-batched.log` 和 `fmt-acceptance.log`。

在同一候选及稳定版 Rust 1.100.0 上，经守卫执行 `cargo clippy --workspace --all-targets --locked -- -D warnings`。全工作区检查用时 710.52 秒，退出 0，日志为 `target/tmp/rel-v01-8e97c/clippy.log`。普通三语站点源码相对已验提交 `0445beef8` 无变动，沿用双部署前缀的浏览器及导航结果。独立 Rustdoc 发布快照和最终托管地址由 P0-11 跟踪。[三语导航证据](laravel-rust-navigation.md#2026-12-22-main-docs)

Windows x64 `803ba3d61` ZIP 与 WSL2 x86_64 `cc91033ef` tar.gz 均通过独立制品的配置缓存损坏恢复回归。写入无效缓存后，`artisan route:list --json` 退出 1 并报告缓存无效，诊断未输出缓存内容。夹具仅删除该缓存文件，经 `artisan config:cache` 重建后，路由清单与基线相同，两平台完整冒烟均通过。守卫 `rel-win-archive-config-recovery` 和 `rel-linux-archive-config-recovery`，日志为对应归档目录的 `config-recovery.log`。

P0-09／P0-10 的独立归档冒烟新增维护模式切换。Windows x64 使用 `803ba3d61` ZIP，WSL2 x86_64 使用 `cc91033ef` Bookworm tar.gz。两边均在搬迁后生成配置与路由缓存，随后由独立 Artisan 进程执行 `down --retry=60`。原服务的首页返回 503 并携带 `Retry-After: 60`，`/up` 仍返回 200。执行 `artisan up` 后，同一进程的首页恢复 200，后续优雅关停与完整冒烟均通过。守卫 `rel-win-archive-maintenance` 与 `rel-linux-archive-maintenance`，证据为对应归档目录的 `maintenance.log`。

P0-09／P0-12 从 `cc91033ef` 的 Rust 1.99.0 Bookworm x86_64 默认镜像提取 `standalone` 程序，生成独立 tar.gz。归档 SHA-256 为 `61c19431333f7c4333ad8c6f6568383bf2ac4fa8a0e0db8cda9d63d0db18b54f`，ELF SHA-256 为 `cba429791d3dfefdde584958fa9a87f2c83eb16fa5673e2a7b05384ddc500d20`。17 个条目与 8 项字节校验通过，ELF 引用的最高 glibc 符号版本为 `GLIBC_2.34`。从同一归档解包，在 Docker Desktop 的 Debian Bookworm glibc 2.36 无 Cargo 环境通过迁移与重跑、Artisan、数据库 Worker、HTTP 和两轮 SIGTERM。WSL2 另通过带空格路径搬迁、启动与命令失败路径，以及 SQLite 队列配文件缓存。日志位于 `target/tmp/rel-v01-docker-cc91033ef/{archive,abi,archive-smoke,bookworm-smoke}.log`。原生生产主机与最终候选继续按发布矩阵验收。

P0-00／P0-04 的默认轻量组合追加 SQLite 队列与文件缓存的制品回归。Windows x64 使用 `803ba3d61` ZIP，WSL2 x86_64 使用 `e8f3ca6ba` Bookworm tar.gz。两份 Rust 1.99.0 独立归档经守卫解包后，保留原数据库缓存测试，再以 `CACHE_STORE=file` 和 `QUEUE_CONNECTION=database` 启动独立 Worker。验证暂停、重启信号、恢复、文件记录清理、SQLite 缓存表为空、数据库 Worker 可再次启动并正常退出，以及迁移账本保持三条。初次探针只检查缓存根目录，改为检查实际子目录后两平台完整冒烟均退出 0。守卫 `rel-win-x64-file-cache-803` 与 `rel-linux-x64-file-cache-e8`，日志为各归档目录的 `file-cache-retry.log`。最终候选与原生 Linux 继续按矩阵验收。

P0-02 在 Windows x64 `803ba3d61` ZIP 与 WSL2 x86_64 `e8f3ca6ba` Bookworm tar.gz 上，从各自的 Rust 1.99.0 默认独立归档执行扩展后的 `tests/release_app_smoke.py --zip`／`--tar.gz`。注入无效 `APP_LOCALE` 和未定义 `QUEUE_CONNECTION`，四种配置与入口组合均退出 1，标准错误分别指出配置项或连接名。清除进程级覆盖后，同一解包目录通过 SQLite 迁移重跑、Artisan、Worker、缓存、HTTP、目录搬迁与两次关停。守卫分别为 `rel-win-x64-startup-failures-803` 和 `rel-linux-x64-startup-failures-e8`，日志为对应归档目录中的 `startup-failures.log`。完整预设与最终候选继续在对应平台复验。

P0-01／P0-10 在 Windows x64 MSVC 从 `803ba3d61a0a794c8f3256b441f70c6e235c3c6b` 的 Git 归档，以 Rust 1.99.0 执行 `cargo build --locked --release --features standalone --bin main`，16 分 22 秒通过。Cargo.lock SHA-256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`，`main.exe` SHA-256 为 `A6E66F209E56349C70D5CE943380E38026356EFB890EE16203F2EDC95E8DA1D9`。守卫内运行 `tests/release_app_smoke.py --standalone` 和 `tests/init_windows_terminal.ps1`，均退出 0。冒烟覆盖 SQLite 迁移重跑、Artisan 成功及错误退出码、独立 Worker 重启、调度、HTTP、带空格路径搬迁、缓存生成及清除和两次优雅关停。ConPTY 通过安装向导密码输入不回显、数据库连接失败后取消及保留原配置。日志位于 `target/tmp/rel-win-x64-803ba3d61/{build,smoke,terminal-run}.log`。最终候选、Windows 服务管理器、无工具链主机和 ARM64 仍待验收。

同一 `764b46fd3` Windows x64 Rust 1.99.0 测试程序补验 MySQL 8.4.13 和 SQLite，各通过 7 项。MySQL 使用隔离数据库验证索引、HTTP 搜索、写入同步和 Scout。SQLite 验证索引作用域、文本主键解码、写入同步及 Scout，并确认查询构建器的全文搜索表达式返回不支持错误。SQLite 首轮误选需要服务端数据库 URL 的 HTTP 用例，换用 SQLite 适用用例后通过。日志位于 `target/tmp/rel-v01-search-764b46fd3/` 的 `mysql-search.log` 和 `sqlite-search-retry.log`。

Windows x64 MSVC 从 `764b46fd3a2a2931efe6398880c7c53eaabb04a2` 的 Git 归档，以 Rust 1.99.0 和锁定依赖构建框架 `search`、`search_write_sync` 及 Scout `integration` 测试程序。经守卫 `rel-v01-search-764b46fd3`，使用 `tests/postgres_acceptance.py` 提供独立 PostgreSQL 并运行 `tests/search_database_acceptance.py pgsql`。三组分别通过 6、1 和 3 项，覆盖原生 `tsvector` 解码与空值、GIN、HTTP 搜索、事务和模型写入同步、Scout 排序分页及队列重载。日志 `target/tmp/rel-v01-search-764b46fd3/postgres-search.log`。

P0-08 在 Windows x64 MSVC 使用 Rust 1.100.0 对 `84b9b74338834f04d6d37779483860062eacb2d9` 的隔离快照执行默认功能下的工作区全目标严格 Clippy。`rel-v01-clippy-84b9b7433` 守卫内运行 `cargo +stable clippy --workspace --all-targets --locked --jobs 4 -- -D warnings`，14 分 22 秒退出 0。日志 `target/tmp/rel-v01-clippy-84b9b7433/clippy.log`。最终候选和完整预设仍按发布矩阵复验。

P0-08 在 Windows x64 从 `84b9b74338834f04d6d37779483860062eacb2d9` 的 Git 归档复核格式。Rust 1.100.0 经守卫 `rel-v01-fmt-84b9b7433` 按 edition 分批运行 `rustfmt --check`，38 个工作区成员的 847 个 edition／目标路径组合通过。锁文件摘要为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。日志 `target/tmp/rel-v01-clippy-84b9b7433/fmt.log`。

从 `e8f3ca6ba` 的 Debian Bookworm amd64 Release 镜像提取 `standalone` 程序，与同一源码快照的运行资源和许可组成独立 tar.gz。归档 SHA-256 为 `957c5d621034a16c0333af9ad583340f6848a7b99cc13f29156d686f486d3781`，ELF SHA-256 为 `3d9ba722b8e8ee364d077c3839783e940debfedbbc41ac9bb6782db4c3d7359c`。Debian Bookworm 的无 Cargo 容器使用 glibc 2.36 执行归档解出的程序，通过 SQLite 迁移重跑、Artisan、数据库 Worker、缓存、HTTP 和两轮 SIGTERM。WSL2 Ubuntu 24.04 的归档冒烟另验带空格路径搬迁。Debian 夹具首次因临时挂载不可执行而退出，显式使用可执行挂载后通过。归档及日志位于 `target/tmp/rel-v01-docker-e8f3ca6ba/`。最终候选和原生 Linux 主机仍按 P0-09 复验。

经守卫 `rel-v01-linux-abi` 从 `f06bdb65d` 的默认 tar.gz 读取与账本摘要一致的 ELF。程序依赖 x86_64 动态加载器、`libpcre2-8.so.0`、`libgcc_s.so.1`、`libm.so.6` 和 `libc.so.6`。Debian Bookworm 的 glibc 2.36 加载该程序时退出 1，报告缺少强版本 `GLIBC_2.38` 和弱版本 `GLIBC_2.39`。同一归档已在 WSL2 Ubuntu 24.04 通过运行。P0-09 最终制品按目标系统重新构建并核对 ABI。日志位于 `target/tmp/rel-v01-full-d74cfa885/` 下的 `linux-abi.log` 和 `linux-debian-runtime.log`。

32 GB 停线清理后，复核 `f06bdb65d` 的默认 Linux x86_64 tar.gz 摘要一致。WSL2 Ubuntu 24.04 用 Python 3.12.3 经守卫 `rel-v01-linux-post-cleanup-wsl` 解包并通过 SQLite 迁移、Worker、HTTP 和搬迁重启。Debian 容器内 Python 3.11.2 缺少 `tarfile.data_filter`，验收脚本在解包前报出该环境要求。日志 `target/tmp/rel-v01-full-d74cfa885/post-cleanup-wsl-smoke.log` 和 `post-cleanup-archive-unsupported.log`。

Windows x64 MSVC 使用 `05a6858e4dc1e282080b0fce231ff38202733e85` 的 Git 归档，以 Rust 1.99.0 经守卫 `rel-win-x64-05a6858e4` 运行 `cargo build --locked --release --features standalone --bin main --jobs 4`。复用依赖缓存，11 分 24 秒成功。Cargo.lock SHA-256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`，`main.exe` SHA-256 为 `0E0B7ED45D13C63DD2BBD5B690404D5CE5C18D12038E8AB81396EA940CCA1285`。守卫 `rel-win-x64-smoke-05a6858e4` 的 `tests/release_app_smoke.py --standalone` 退出 0，覆盖 SQLite 迁移与重跑、Artisan、Worker 重启、配置及路由缓存、HTTP、带空格的目录搬迁和两次 Ctrl+C 关停。日志见 `target/tmp/rel-win-x64-05a6858e4/{build,smoke}.log`。独立无工具链主机、SCM、ARM64 和最终候选仍按发布矩阵验收。

Windows x64 主线 `05a6858e4` 使用稳定版 Rust 1.100.0 验证工作区格式。直接运行 `cargo fmt --all --check` 遇到 Windows 命令行长度上限（错误 206）。经守卫 `rel-win-x64-fmt-batches-05a6858e4`，根据锁定的 Cargo 元数据按 edition 对目标路径分批运行 `rustfmt --check`，38 个成员的 845 个不同 edition／目标路径组合全部通过。日志 `target/tmp/rel-win-x64-05a6858e4/fmt-batches.log`。

Windows x64 MSVC 用 `c4e8a82c3ba1f5c213c57d4ea0191e187d024fc3` 的 Git 归档、Rust 1.99.0 和 `--locked --release --features standalone --bin main` 构建默认独立程序，用时 15 分 35 秒。Cargo.lock SHA-256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`，`main.exe` SHA-256 为 `A00703FE4B1155B1466684B78A783ED23E0B31554BF2684C19C3FB8DBF70B41A`。构建守卫 `rel-win-x64-smoke-c4e8a82c3` 的实际程序冒烟退出 0，覆盖 SQLite 迁移与重跑、Artisan、独立 Worker 重启、数据库缓存清理，以及两轮 HTTP 请求和关停。配置、路由缓存生成后重启并复查，最终清除缓存。日志 `target/tmp/rel-win-x64-c4e8a82c3/{build,smoke}.log`。最终归档、独立无工具链主机、服务管理器及 ARM64 继续验收。

以 `f06bdb65d` 已核对的 WSL2 x86_64 Release 二进制及对应源码资源，构建本地 `openrust-0.0.0-linux-x86_64.tar.gz`。归档包含环境样例、空存储目录、许可证、运行说明和构建清单。SHA-256 `d16b2c0c02863876d12b7735fa2f0f0ec6ed5b6c11189f83f55147e8f99748d9`。守卫 `rel-v01-linux-archive-f06bdb65d` 下的 `tests/release_app_smoke.py --tar.gz` 从归档解包后完成 SQLite 幂等迁移、Artisan、Worker 重启、缓存与真实 HTTP，含两轮正常关停。日志 `target/tmp/rel-v01-linux-archive-f06bdb65d.log`。原生主机及最终候选按发布矩阵复验。

WSL2 Ubuntu 24.04 x86_64 从 `f06bdb65d5c603f91d5e9329593ccc0a944e6e5b` 的 Git 归档构建默认独立应用。Cargo.lock SHA-256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。Rust 1.99.0 经守卫 `rel-v01-linux-release-f06bdb65d` 执行 `cargo build --locked --release --features standalone --bin main --jobs 4`，用时 27 分 31 秒。动态链接的 x86-64 ELF SHA-256 为 `0eb01d694a105d70207316b63464bb0fa6e5cdb5afa4cf211265574e943d8bfc`。

守卫 `rel-v01-linux-smoke-f06bdb65d` 执行 `python3 -B tests/release_app_smoke.py --standalone <main>`，退出码 0。程序从空工作目录和仅有 `/usr/bin:/bin` 的 PATH 运行。密钥生成、SQLite 两次迁移后保留 3 条迁移记录、Artisan 正常和失败退出码、数据库 Worker 重启、数据库缓存清除和调度命令通过。首次启动及生成配置和路由缓存后的重启均通过首页与 `/up` 的 200、未知 API GET 和 POST 的 JSON 404、优雅关停。随后清除两项缓存并复核路由与迁移账本。日志 `target/tmp/rel-v01-linux-release-f06bdb65d/acceptance.log`。原生 Linux 主机、完整预设和最终候选继续按发布矩阵验收。

主线 `a1e70f939b0101448620dda9b0c2a26099cf71b9` 在 Windows x64 MSVC 通过干净源码默认应用验收。以 Rust 1.99.0 和锁文件运行 `python -B -X utf8 tests/build_guard.py --workflow rel-win-source-a1e70f939 -- python -B -X utf8 tests/release_app_smoke.py --fresh`，确认应用未启用可选 feature。重新构建用时 8 分 19 秒。生成密钥、Artisan 未知命令退出 1、SQLite 两次迁移后共 3 条记录、数据库 Worker 重启和缓存清理均通过。真实 HTTP 首页和 `/up` 返回 200，未知 API 的 GET 和 POST 返回 JSON 404。首轮触及 32 GB 停线，守卫持锁释放 8,112,648,192 字节，恢复至约 40.11 GB 后重跑通过。日志 `target/tmp/rel-win-source-a1e70f939/{smoke,smoke-rerun}.log`。完整预设和最终候选沿各自矩阵复验。

Windows x64 MSVC 默认独立制品基于干净主线 `b29e4c2e6a24e13550021fd0fa1da0299477c9d6`。守卫 `rel-win-b29e4c2e6` 使用 Rust 1.99.0 和锁文件执行 `cargo build --locked --release --features standalone --bin main --jobs 4`，15m59s 成功。Cargo.lock SHA-256 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`，main.exe SHA-256 `2DE0C8B54E80E69B47B41FA960FA96AD534FB2C0154CBCE70AA131D64DCA40AA`。

守卫 `rel-win-b29e4c2e6-smoke` 执行 `tests/release_app_smoke.py --standalone <main.exe>`。首次以 `127.0.0.1` 作为 HTTP Host，因默认 `APP_URL` 已改用 `localhost`，`/up` 返回 400。修正测试 Host 后，从空工作目录、仅含 System32 的进程 PATH 复验同一制品，生成密钥、SQLite 迁移及重跑、Artisan 退出码、独立 Worker 重启、数据库缓存清理均通过。首页与 `/up` 返回 200，未知 API 的 GET、POST 均返回 JSON 404。日志 `target/tmp/rel-win-b29e4c2e6/{release,smoke,smoke-rerun}.log`。源码安装模式的夹具改用同一主机名，仍需单独复验。管理员 SCM、独立无工具链主机、ARM64 及最终候选仍待验收。

基于主线 `88eed94a0` 的隔离快照及本批三处测试代码修订，Windows x64 MSVC 使用稳定版 Rust 1.100.0、Cargo.lock SHA-256 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D` 和默认功能。经守卫 `rel-v01-strict-clippy` 执行 `cargo +stable clippy --workspace --all-targets --locked --jobs 4 -- -D warnings`，退出码 0。修复 MySQL Unix 套接字测试的导入、队列 Unix 后台测试的事件声明，以及 Windows 调度测试对后台进程环境参数的调用。日志 `target/tmp/rel-v01-strict-clippy/clippy-final-rerun.log`。待在冻结候选按交付组合复验。

同一 Windows 快照执行 `cargo +stable test -p openrust-framework --test scheduler_windows_background --locked -j 4`。首次触及 32 GB 停线，守卫持锁释放 8,381,743,104 字节。重编后发现子进程有时超过五秒才写入启动标记。将夹具等待子进程标记的窗口调整为 15 秒，保留父进程输出管道须在五秒内关闭的断言。恢复原生产代码后连续三次通过两项实际进程测试，首次耗时 10.91 秒。两个 `ignored` 项是由测试主动启动的父、子进程夹具。日志 `target/tmp/rel-v01-strict-clippy/scheduler-windows-verified-{1,2,3}.log`。

主线 `fc81b11ac` 在 Windows x64 以稳定版 Rust 1.100.0 验证工作区格式。整仓 `cargo fmt --all --check` 及单包框架命令均触及 Windows 进程命令行长度上限（系统错误 206）。用 `cargo metadata --no-deps` 枚举工作区成员，并按实际 edition 分批执行 `rustfmt --check`，38 个成员的 843 个目标入口全部通过。守卫 `rel-v01-workspace-fmt`。最终候选的严格 Clippy 和原生平台制品验收仍待执行。

2026-12-17，主线 `74ee7dda1` 的干净源码在 x86_64 WSL2 使用 Rust 1.99.0 通过完整预设加 `standalone` 的离线编译检查。守卫 `rel-v01-full-feature-check` 运行 `cargo check --locked --offline -p openrust --bin main --features <43 项完整预设>,standalone --jobs 4`，用时 5 分 41 秒。预设取自安装验收脚本。启动前持有 Cargo 锁，从专用镜像回收 4,244,577,475 字节可重建的旧编译产物。日志位于 `target/tmp/rel-v01-linux-tools/full-feature-check.log`。安装器生成后的应用构建、链接、首装、迁移及重跑继续验收。

2026-12-17，主线 `786e09fdb` 的干净源码在 WSL2 使用 Rust 1.99.0、锁定依赖和守卫 `rel-v01-full-feature-preflight` 解析 Linux x86_64 应用依赖。运行 `cargo tree --locked --target x86_64-unknown-linux-gnu -p openrust --edges normal,build`，默认组合为 461 个去重节点。从安装验收脚本提取 43 个预设 feature 并追加 `standalone` 后为 817 个节点，43 项覆盖清单中所有官方可选依赖。完整图包含 AI、网关、Fortify、Redis、SQS 和 Tonic，默认图未引入这些包。日志 `target/tmp/rel-v01-linux-tools/full-feature-preflight.log`，原始依赖树位于 `target/tmp/full-graph-Vumv2W/`。完整安装重编与 Linux 实际制品继续验收。

2026-12-17，主线 `f7894eab5` 在 x86_64 WSL2 用 Rust 1.99.0 和锁定依赖，经守卫 `rel-v01-ai-msrv-retry` 运行 `cargo test --locked -p openrust-ai --test conversations --test tools --jobs 4`。`conversations` 3 项与 `tools` 36 项通过，覆盖 HTTP 消费者替换会话存储、会话归属与分页、工具协议和失败处理。本批供应商响应来自测试夹具。首轮 WSL 构建镜像空间耗尽，停止后在构建守卫内清理 3,524,978,240 字节旧测试可执行文件，重跑退出码 0。日志 `target/tmp/rel-v01-linux-tools/ai-msrv-retry.log`。

2026-12-17，基于 `db166fdea`，WSL2、Rust 1.99.0 及锁定依赖通过连接配置快照与写库版本回归。守卫 `rel-v01-database-snapshot` 共 5 项通过。SQLite 实测运行时替换默认连接后，新句柄读取新配置，旧句柄仍持有原快照。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 分别实测读端不可用时普通查询报错，`server_version()` 仍返回与显式写连接一致的版本。三库的类型化查询入口也通过。日志 `target/tmp/rel-v01-linux-tools/database-snapshot.log`。

2026-12-17，基于 `5f5d24324`，WSL2 使用 Rust 1.99.0、锁定依赖和隔离 Docker MySQL 8.4.13 双节点通过主从提升。旧主写入迁移、数据库会话及探针记录后，备库确认追平 GTID。停止旧主、解除备库只读并切换原写端地址后，同一 HTTP 进程使用原 Cookie 更新了同一会话行，Artisan 迁移状态、回滚和重跑均通过，复制的探针数据保留。构建守卫内先运行 `cargo build --locked -p openrust --bin main --jobs 4`，再运行 `python3 -B tests/postgres_promotion_acceptance.py --backend mysql`。同一脚本默认 PostgreSQL 18.7 路径也通过。日志位于 `target/tmp/rel-v01-linux-tools/` 下的 `mysql-promotion.log` 和 `postgres-promotion.log`。

2026-12-17，基于 `0035c34e5` 扩展 PostgreSQL 主备切换验收。WSL2、Rust 1.99.0、锁定依赖及隔离 PostgreSQL 18.7 双节点通过。默认应用进程在旧主库建立数据库会话，经 WAL 重放核对备库已有同一会话 ID。停旧主、提升备库并切换原写端地址后，向同一 HTTP 进程发送原 Cookie，收到 302 并查到新主库更新了原会话 ID 对应的 User-Agent。Artisan 迁移状态、回滚和重跑也通过。日志 `target/tmp/rel-v01-linux-tools/postgres-promotion-http.log`。MySQL 主从提升仍待验收。

2026-12-17，基于 `8c367374c`，WSL2、Rust 1.99.0 和锁定依赖通过 PostgreSQL 18.7 实际主备切换。用同一个构建守卫运行 `cargo build --locked -p openrust --bin main --jobs 4` 和 `python3 -B tests/postgres_promotion_acceptance.py`。专用 Docker 网络内用基础备份建立热备，核对备库重放备份后产生的 WAL，再停止旧主库并提升备库。回环转发器将原写端地址切到新主库，真实 Artisan 读取三项迁移的状态、回滚最近一项并重新迁移，且保留复制的数据。日志 `target/tmp/rel-v01-linux-tools/postgres-promotion.log`。此批覆盖运维切换后的新 Artisan 进程，常驻应用所持连接的主备切换和 MySQL 主从提升仍待验。

2026-12-17，基于 `9b2172612` 增加 PostgreSQL 原生连接断连回归。在 x86_64 WSL2 使用 Rust 1.99.0 和锁定依赖，经守卫 `rel-v01-postgres-reconnect` 和 `tests/postgres_acceptance.py` 启动隔离 PostgreSQL 18.7。两轮各 1 项通过。空闲会话被服务端关闭后，框架下一次查询取得新会话。事务写入后关闭其会话，事务内查询返回错误，后续查询使用新会话并确认未提交写入已回滚。复跑在验收夹具内将 `TEST_POSTGRES_URL` 传入 `TEST_POSTGRES_RECONNECT_URL`，设置 `REQUIRE_POSTGRES_RECONNECT=1`，运行 `cargo test --locked -p openrust-framework --test database_sql postgres_recovers_after_a_server_disconnect`。日志 `target/tmp/rel-v01-linux-tools/postgres-reconnect.log`。真实主从切换继续待验。

2026-12-17，主线 `401eae927` 在 x86_64 WSL2 以 Rust 1.99.0、锁定依赖及默认测试线程栈运行守卫 `rel-v01-database-reconnect`，4 项通过。框架公共消费者覆盖 SQLite 的 `close`、`disconnect`、`purge`、管理器 `shutdown`、旧连接租约和按需连接。隔离 Docker MySQL 8.4.13 验证服务端断开会话后恢复读写路由，以及仍有事务在用时重连并更换读写会话。日志 `target/tmp/rel-v01-linux-tools/database-reconnect.log`。PostgreSQL 断连和真实主从切换仍待验收。

2026-12-17，基于 `eeccc9f53` 修复 `native_user_provider` 调试测试的默认线程栈溢出。单独将整个测试 future 装箱仍能重现溢出，改为在测试夹具内逐次装箱 HTTP 分发 future 后，经守卫 `rel-v01-native-user-provider` 在 WSL2、Rust 1.99.0、锁定依赖和默认线程栈下完成 SQLite、隔离 Docker MySQL 8.4.13、PostgreSQL 18.7 三库复验。沿用原有生命周期断言。日志 `target/tmp/rel-v01-linux-tools/native-user-provider-default.log`。

2026-12-17，基于 `97d553fcf` 在 WSL2 Ubuntu 24.04、Rust 1.99.0 与锁定依赖下运行 `cargo test --locked -p openrust-framework --test native_user_provider`。SQLite 首轮在调试测试线程默认栈上溢出。诊断复验仅对测试进程设置 `RUST_MIN_STACK=16777216`，经守卫 `rel-v01-native-user-provider` 分别在 SQLite、隔离 Docker MySQL 8.4.13 和 PostgreSQL 18.7 通过，覆盖类型化会话守卫、改密后用户不可用及恢复后旧会话仍失效。默认测试线程栈的失败继续排查。日志 `target/tmp/rel-v01-linux-tools/native-user-provider{,-retry}.log`。

2026-12-17，`4483afbbf` 加本批回归，使用 WSL2 Ubuntu 24.04、Rust 1.99.0 和锁定依赖。守卫 `rel-v01-linux-session-redis` 启动隔离 Docker Redis 8，执行 `cargo test --locked -p openrust --features redis --test router_groups -- --include-ignored`，11 项通过。客户端在中间件借用 Redis 会话后断开真实 TCP 连接，服务端释放请求。使用原 Cookie 的后续请求读到断连前的持久值，写入新值并在下一次请求中读回。默认 feature 的同一测试目标也通过 10 项。Redis 容器已回收。日志 `target/tmp/rel-v01-linux-tools/{router-redis,router-disconnect}.log`。

2026-12-17，`acb0bb260` 加本批回归，守卫 `rel-v01-linux-router-groups` 在 WSL2 Ubuntu 24.04、Rust 1.99.0 与锁定依赖下运行 `cargo test --locked -p openrust --test router_groups`，10 项通过。新增 SQLite 数据库会话使用隔离文件及会话表，复用真实 TCP 断连流程。服务端释放断开的请求，原 Cookie 在随后请求中读到先前持久值，写入的新值也能在下一请求读回。日志 `target/tmp/rel-v01-linux-tools/router-disconnect.log`。Redis 会话仍待复验。

2026-12-17，`8f6edb0b9` 加本批回归，WSL2 Ubuntu 24.04，Rust 1.99.0 与锁定依赖。守卫 `rel-v01-linux-router-groups` 运行 `cargo test --locked -p openrust --test router_groups`，9 项通过。新增用例由真实 TCP 客户端发起请求，等中间件借用文件会话并写入后断开连接。服务端确认请求已释放，使用原 Cookie 的新请求读到原持久值，再写入并由下一次请求读回。数据库和 Redis 会话驱动的连接中断复验仍待补齐。日志 `target/tmp/rel-v01-linux-tools/router-disconnect.log`。

2026-12-17，`756552949` 加本批回归，WSL2 Ubuntu 24.04、Rust 1.99.0、锁定依赖。经守卫 `rel-v01-linux-router-groups` 运行 `cargo test --locked -p openrust --test router_groups`，8 项通过。中间件主动取消正在借用请求的 `Request::with_container` future，验证旧上下文失效，同一请求重新借用后仍能写入会话，最终响应保存原数据与取消后的写入。此次使用应用 HTTP 测试入口和数组会话驱动，真实连接断开和其他会话驱动复验仍待补齐。日志 `target/tmp/rel-v01-linux-tools/router-groups.log`。

2026-12-17，同一 Windows x64 完整预设独立归档经守卫 `rel-win-full-password`，使用隔离 MySQL 8.4.13 和 Redis 8 补验 P0-05。一个账号在独立 Cookie 容器中登录两次，其中一个会话通过副本一修改密码，返回 200。修改前建立的另一会话随后从副本二读取资料返回 401。副本二拒绝旧密码并返回 422，使用新密码登录后可从副本一读取该账号资料。双账号隔离、头像清理和双因素场景同时通过。日志 `target/tmp/rel-win-full-fea/smoke-password.log`。

2026-12-17，Windows x64 完整预设独立归档经守卫 `rel-win-full-isolation` 使用隔离 MySQL 8.4.13、Redis 8 和两个实际应用进程，补验 P0-05 的用户会话隔离。两个独立 Cookie 容器分别注册账号，交换应用副本后资料页仍只显示对应账号的邮箱。第二个账号在副本一注销，随后从副本二获取资料返回 401，第一个账号仍可在副本一读取自己的资料。头像清理和双因素回归同时通过。日志 `target/tmp/rel-win-full-fea/smoke-isolation.log`。

2026-12-17，Windows x64 MSVC 以 Rust 1.99.0 从 `fea962455` 源码及已验收安装器生成的正式配置构建完整预设。移除验收专用命令，保留安装器生成的迁移和资源。使用锁定依赖、`--release --features standalone --bin main --jobs 2`，用时 73m15s。main.exe SHA256 为 `9D7C59E4F52D6F78FAA951352D010EC8AB1BC01DA415BDDA8443B40F594AF74A`。隔离 MySQL 8.4.13 与 Redis 8 上，按部署要求配置 `APP_KEY` 和本机 `APP_URL=http://localhost`，通过 MySQL 迁移与幂等重跑、双副本 Redis 会话、注册与登录、头像异步删除和双因素恢复码及挑战。首两轮分别在空密钥和不适用的通行密钥来源处阻断，配置修正后复验退出 0。日志 `target/tmp/rel-win-full-fea/{build-retry,smoke-configured}.log`。Windows 服务管理器、无工具链主机、ARM64 和最终快照继续验收。

2026-12-17，基于 `762368c24`，Windows x64 Docker Desktop Linux 容器模式、Compose v5.8.1、Buildx v0.39.0。守卫 `rel-win-compose` 在隔离目录运行主线 Compose，使用测试项目名、独立容器名和 tmpfs，省去宿主端口映射。执行 `docker compose config --quiet` 与 `up -d --wait postgres mysql redis`，PostgreSQL 18、MySQL 8.4、Redis 8 均达到 healthy。原生客户端返回 `1`、`1` 和 `PONG`，`down -v --remove-orphans` 成功且按项目标签核对容器和卷均已移除。Buildx 的 `desktop-linux` 节点为 running，本次范围为后端服务。默认 x64 制品的 PE 导入表确认包含 `VCRUNTIME140.dll`，与部署文档中的运行库要求一致。日志 `target/tmp/rel-win-full-fea/compose-preflight.log`。应用镜像构建和目标平台仍按候选矩阵继续。

默认 Windows x64 独立制品 `0B311F1685F3CEE7FFAD8F1FC0868270A660A777C548BF6E4C2950C74886C9BF` 经守卫 `rel-win-default-native-console` 补验真实控制台。复制到隔离应用根，使用空工作目录和 System32 PATH。应用在两个独立 Windows 控制台先后启动，每次 `/up` 返回 200，发出 Ctrl+C 后退出码均为 0，第二次复用原数据库和端口。测试进程在派生子进程前清除继承的 Ctrl+C 忽略标志，信号复用 `tests/artisan_dev_windows.py` 的发送入口。日志 `target/tmp/rel-win-full-fea/default-native-console-retry/native-{1,2}.log`。Windows 服务管理器仍待验收。

2026-12-17，Windows x64 MSVC，源码 `c4d72d5f0b29d325a1feb3f030d5f71edbdd3ab8`，Cargo.lock SHA256 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。守卫 `rel-win-x64-c4d72` 执行 `cargo +1.99.0 build --locked --release --features standalone --bin main`，12m16s 完成。main.exe SHA256 `0B311F1685F3CEE7FFAD8F1FC0868270A660A777C548BF6E4C2950C74886C9BF`。守卫 `rel-win-x64-smoke` 执行 `tests/release_app_smoke.py --standalone <main.exe>`。程序从空工作目录运行，通过可执行文件所在目录加载配置和资源。子进程 PATH 仅含 Windows System32。生产环境密钥生成、SQLite 空库迁移及重跑、Artisan、数据库 Worker 重启、缓存清理、首页与健康路由 200、未知 API GET 与 POST 的 JSON 404 均通过。日志 `target/tmp/{rel-win-x64-c4d72,rel-win-x64-smoke}.log`。独立无工具链主机、服务管理器、ARM64 和最终候选仍待验收。

2026-12-17，`4324bfb5c` 加本批回归，WSL2 Ubuntu 24.04，Rust 1.99.0。守卫 `rel-v01-linux-worker-multi` 通过 `cargo test --locked -p openrust-framework --features redis --test queue_worker` 构建定向验收目标。SQLite、Unix 套接字 MySQL 8.4.13、隔离 Docker PostgreSQL 18.7 和 Redis 8 各通过 1 项。先让独立 Artisan Worker 在领取后暂停并发送 SIGTERM，第二个进程在第一个仍暂停时完成另一项。放行第一个进程后，它完成原任务并退出。新启动的进程完成剩余任务。检查三个 UUID 各成功删除一次、每个任务尝试一次、最终队列与预留计数均为零。跨主机与最终 Release 仍待验收。

2026-12-17，基于 `8a8fdf511` 的等同 Rust 源码，WSL2 Ubuntu 24.04，Rust 1.99.0，守卫 `rel-v01-linux-redis-worker`。独立 Docker Redis 8 使用临时数据目录。执行 `cargo test --locked -p openrust-framework --features redis --test queue_worker -- artisan_worker_finishes_a_redis_claim_during_shutdown --exact`，1 项通过。独立 Artisan Worker 收到 SIGTERM 后完成本次保留任务并退出，后续任务保留且预留计数为零。日志 `target/tmp/rel-v01-linux-tools/worker-redis-retry.log`。多节点与最终制品继续验收。

同日，WSL2 Ubuntu 24.04，Rust 1.99.0，锁定依赖。守卫 `rel-v01-linux-postgres-worker` 通过 `tests/postgres_acceptance.py` 启动隔离 Docker PostgreSQL 18.7，运行 `artisan_worker_finishes_a_postgres_claim_during_shutdown`，定向 1 项通过。守卫 `rel-v01-linux-app-smoke` 使用 `4a5e456f9` 构建的默认应用执行 `tests/release_app_smoke.py`，SQLite 迁移重跑、Artisan、数据库 Worker 重启与缓存清理通过。实际 HTTP 的 `/up` 和首页返回 200，未知 API GET 与 POST 返回 JSON 404。日志 `target/tmp/rel-v01-linux-tools/{worker-postgres,app-smoke}.log`。应用使用开发构建。

2026-12-17，`7416398a5` 加本批测试修正，WSL2 Ubuntu 24.04、Rust 1.99.0、锁定依赖、框架默认 feature。守卫 `rel-v01-linux-managed-socket` 指向禁用 TCP 和 TLS 的隔离 MySQL 8.4.13，`testing_refresh_database::automatic_refresh_creates_and_removes_its_own_mysql_schema` 通过。验证独立建库、种子数据、HTTP 查询、Artisan 迁移状态、退出删库和源库目录状态。首次运行的生产环境断言仍期待启动阶段拒绝，已同步为 `try_create` 的类型化错误。SQLite 文件保护用例也通过。日志 `target/tmp/rel-v01-linux-tools/managed-socket-retry.log`。

同一平台和工具链通过 `queue_worker` 的 `artisan_worker_finishes_a_database_claim_during_shutdown` 与 `artisan_worker_finishes_a_mysql_claim_during_shutdown`。独立 Artisan Worker 在领取期间收到 SIGTERM，释放测试门闩后完成已领取任务，正常退出，下一项保留在队列中且预留计数为零。MySQL 实例仅通过 Unix 套接字连接。日志 `target/tmp/rel-v01-linux-tools/{worker-sqlite,worker-mysql}.log`。Redis、PostgreSQL、多节点和最终制品仍待 Unix 验收。

2026-12-17，基于 `4a5e456f9`，Cargo.lock SHA256 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。WSL2 Ubuntu 24.04，Rust 1.99.0，默认应用 feature，守卫 `rel-v01-linux-app` 执行 `cargo build --locked -p openrust --bin main`，随后经守卫 `rel-v01-linux-artisan-socket` 在独立应用根运行 `main artisan`。隔离 MySQL 8.4.13 关闭 TCP 监听及 TLS，应用用 `DB_SOCKET` 和 `DATABASE_URL` 的 `ssl-mode=disabled` 连接。空库 `migrate --no-interaction` 返回 1 并保持数据库不存在，加 `--force` 后成功建库并执行 3 份迁移，重跑无待执行迁移。MySQL 8.4 客户端执行 `schema:dump` 和恢复路径，`db:wipe` 后确认无表，随后 `migrate` 还原全部 3 条迁移账本并重建样本表，样本表业务行保持为零。日志 `target/tmp/rel-v01-linux-tools/{app-build,artisan-socket}.log`。原生 Linux Release 继续验收。

2026-12-17，基于 `6006f322b`，Cargo.lock SHA256 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。Windows 主机上的 WSL2 Ubuntu 24.04，`x86_64-unknown-linux-gnu` Rust 1.99.0，框架默认 feature，守卫 `rel-v01-linux-mysql-run`。在隔离 MySQL 8.4.13 实例上用 `--tls-version=` 关闭 TLS，以 `cargo test --locked -p openrust-framework --test database_sql -- <名称> --exact` 分别运行 `mysql_typed_tls_preference_falls_back_only_when_tls_is_unavailable` 和 `mysql_socket_driver_respects_transport_and_tls`，两项通过。第一项设置 `REQUIRE_MYSQL_TYPED_PLAIN=1`、`TEST_MYSQL_TYPED_PLAIN_URL` 和 `TEST_MYSQL_TYPED_SOCKET`。查询经真实 Unix 套接字成功，配置中的 TCP 端口为 1。TCP 明文查询与 TLS 首选回退成功，强制 TLS 连接失败。第二项核对套接字与 TLS 及原生驱动开关不兼容时的配置错误。日志 `target/tmp/rel-v01-linux-tools/mysql-retry.log`。Unix 的受管库、Artisan 建库、迁移和快照以及原生 Linux Release 继续验收。

2026-12-17，基于 `e19dcc43a` 的隔离快照加本批两处 Rust 修复，Cargo.lock SHA256 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。Windows x64，`RUSTUP_TOOLCHAIN=1.99.0`，构建守卫 `rel-v01-e19`。默认应用 `cargo check --locked --config profile.dev.debug=0 -p openrust --all-targets` 初次因本地化邮件测试的 Send 类型求解触及默认递归限制失败。测试采用与应用相同的上限，并修正 PostgreSQL 客户端路径导入的 Unix 条件后复验通过。相同参数运行 `cargo test --test localization_resources`，4 项通过，覆盖 18 种语言的资源、校验、通知邮件及语言恢复。完整预设、稳定版严格 Clippy 与平台 Release 仍待验证。

c82b43e0d + 本批，移除不在锁文件和补丁表内的 vendor/sqlx-mysql、vendor/sqlx-postgres，历史证据固定到删除前提交。Windows x64 rel-p0-1990，cargo +1.99.0 tree --locked --workspace --all-features --invert sqlx 仅经 openrust-evm-wallet-vanity 引入。REQUIRE_MYSQL=1、REQUIRE_POSTGRES=1 和 TEST_TYPED_MYSQL_URL、TEST_TYPED_POSTGRES_URL 指向专用 Docker MySQL 8.4、PostgreSQL 18，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_typed_query -- --test-threads=1：7 通过、1 独立进程夹具忽略。覆盖 SQLite 事务与 sticky、MySQL 二进制、PostgreSQL 数组与游标。未覆盖 Unix。

00763c50a + 本批测试，Windows x64 复用上轮 Rust 1.99 安装应用，新 MySQL 8.4 TLS 库 artisan migrate 44 项，Redis 8。独立运行 tests/init_full_acceptance.py 的 verify_two_factor 通过：临时账号绑定 TOTP，新 Cookie 会话凭密码获得挑战，副本二提交无效格式返回 422，副本一资料 JSON 401。下一时间窗有效口令返回 200，副本一资料页 200；随后停用并确认恢复码为空。本批未重跑其余安装步骤。

2026-12-16，ece14febe + 本批测试，Cargo.lock SHA256 04828BD5D276875ABE9CF6377A5B94E039F1B2EBEFF6BE09886EFF3FE23D1C49，Windows x64 Rust 1.99.0 --locked dev debug=0，守卫 rel-p0-1990，MySQL 8.4 TLS + Redis 8。干净快照 tests/init_full_acceptance.py 连续退出 0：空库 init:full、双副本会话、头像、双因素开关和恢复码、跨进程消费、强杀恢复、迁移互斥、调度去重、重跑保持定制。头像删除 202 后文件仍在，queue:work database --queue=user-resources --once 执行清理后原文件消失，第二副本 GET 404。日志 target/tmp/ifdad/{bootstrapEce,init-full-commands}.log。非最终 Release 快照。

5820a137f 后 Windows 安装应用双副本实测：默认 USER_TWO_FACTOR=false，POST 404 符合配置。显式 true 时独立执行 tests/init_full_acceptance.py 的 verify_two_factor，启用成功，跨副本读恢复码先返回 423，重新确认密码后获得 8 个不同恢复码，停用后返回空数组，MySQL 核对 secret、recovery_codes 两列均 NULL。未覆盖动态口令挑战和从空库连续执行。

93db47c3c + Windows 头像修复，Rust 1.99.0 --locked，rel-p0-1990。空库 init:full 后用双 HTTP 副本复现公开本地盘逐文件 Public 导致 500，改为继承已验证公开盘权限。重编安装应用后独立运行 tests/init_full_acceptance.py 的头像检查：伪造图片 422、未确认 423、确认后上传 200、第二副本资料页和 PNG 字节一致、删除 202 返回 pending 凭据且第一副本资料移除头像。未证明异步物理删除；双因素 POST /user/two-factor-authentication 返回 404，待定位。

37913a646 + 本批，Windows x64 Rust 1.99.0 --locked dev debug=0，rel-p0-1990，MySQL 8.4 TLS + Redis 8。空库 init:full 注册曾返回 500：数据库 credential_version 为 0，声明式 User 投影漏列。Fortify 安装按迁移补齐双因素、凭据版本和头像列，跳过序列化，不改变已有字段或动态模型。tests/init_full_acceptance.py 从干净应用通过预检、安装、注册 201、双副本资料与设备会话、退出重登、跨进程消费、构建失败保留定制。Windows 持锁进程占用 main.exe 导致重建失败，改用独立可执行副本；同一应用以 resume_coord.py 续跑 verify_coordination 通过迁移互斥、Worker 强杀恢复、调度去重，init:full 重跑后模型、环境、清单、路由和迁移列表不变。见 target/tmp/ifdad/{bootstrap379-2,init-full-commands}.log。分段实测，不替代最终快照连续验收。

Windows x64，基于 dad5f46b9，守卫 rel-p0-1990，Rust 1.99.0 --locked，dev debug=0，MySQL 8.4 强制 TLS 和 Redis 8。默认 main 冷编译通过。完整预设启用 21 个 feature，先后在 Fortify 头像上传和应用 User 处理器的布局计算触及深度 130。两 crate 编译递归限制与框架对齐到 256 后，在已中断的隔离安装目录重跑 init:full 两次，HTTP、Artisan、Redis Worker 自检均通过，.env 和 Cargo.toml 哈希不变，if_migrations 均为 44 条。日志 target/tmp/ifdad/{bootstrap,init-full-commands,retry3,retry4,retry5}.log。未代替从空库全流程、多副本故障恢复和头像行为验收。

Windows x64，de8e15d65，隔离源码 target/tmp/ifde8/app，Rust 1.99.0，MySQL 8.4 强制 TLS 与 Redis 8。init_full_acceptance.py 完整流程在启用 21 个 feature 后重编译触及 32 GB 停线，首次清理发现 PID 38468，未删除；退出后重新持锁清理释放 25491730432 字节，可用 63295840256 字节。日志 target/tmp/ifde8/init-full-commands.log。未通过完整安装。守卫新增停线后短时复查，python -B -X utf8 tests/build_guard_test.py 16 项通过、9 项跳过，覆盖短暂占用退出、持续占用拒绝及 Windows Job 子进程回收。

Windows x64，隔离源码 3d2dfe779 加本批验收脚本，沿用 36cb7c1b0 的 Rust 1.99.0 --locked 默认应用（两提交之间仅验收脚本与账本变更）。rel-p0-1990 守卫下运行 target/tmp/if3d/app/tests/init_full_acceptance.py --preflight-only，独立 Docker MySQL 8.4 强制 TLS 与 Redis 8。实际 Artisan 预览通过，驱动冲突、生产环境未授权、缺少 MySQL 配置、MySQL 和 Redis 拒连均返回 1 且匹配对应错误；未生成 .env，清单、bootstrap/app.rs 及已有路由不变。日志 target/tmp/if3d/init-full-commands.log。未执行完整安装与多副本恢复。

Windows x64，源码 36cb7c1b00eb620f06cbc61142b9a0360de4fdef，Cargo.lock SHA256 04828bd5d276875abe9cf6377a5b94e039f1b2ebeff6be09886eff3fe23d1c49。rel-p0-1990 守卫，干净索引导出 target/tmp/new36，cargo +1.99.0 build --locked --config profile.dev.debug=0 --manifest-path target/tmp/new36/Cargo.toml 通过。根应用 features=[]，框架仍按骨架启用 inertia。首次跨目录复用程序写入了临时编译目录的 .env，验收脚本改用 APP_BASE_PATH 指向隔离运行目录。release_app_smoke.py 的 export_snapshot + verify(fresh=True) 以及已有程序入口均通过：生成密钥、inspire、路由、无效命令、两次 SQLite migrate 后三条记录、暂停和重启 Worker、清缓存、空队列退出、调度、GET / 与 /up 200、GET/POST /api/unknown JSON 404。日志 target/tmp/new36-{build,2-smoke,reuse}.log。仅默认源码安装，不覆盖 init:full、独立安装器或最终 Release。

基于已推送 88d6079db，Windows x64，守卫 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_sql -- mysql_handshake_cancellation_releases_socket_and_pool_slot refused_database_connections_report_the_endpoint_before_pool_timeout --exact 两项通过（target/tmp/rel-p0-handshake-88d.log）。通过公开查询接口连接不发送问候包的 TCP 监听端，单连接池依次主动取消、超时、再次取消。每次对端均读到 EOF，超时确认为 PoolError::TimedOut；另验拒连错误与凭据脱敏。不代替 TLS 建连成功路径。

基于已推送 eff9abef8，Windows x64，rel-p0-1990，独立包宿主 cargo +1.99.0 build --offline --locked --config profile.dev.debug=0，默认关闭与 --features package。原 migrate 与 migrate:install 均复现退出 3221225725，拒连端口正常返回 1。Windows 将新建 MySQL 连接握手放入取消时中止的 Tokio 任务，未调整栈及 TLS 策略。Docker MySQL 8.4 require_secure_transport=1，空库 migrate --force 成功，服务端日志确认建表和写入迁移账本，migrate:rollback 后仅 migrations 空表；拒连正常返回 1。PROBE_MYSQL_URL 下 verify.py 两版宿主全过（含 HTTP、包发现、发布、SQLite、MySQL，target/tmp/rel-p0-1990/package-b774/eff-full.log）。未验握手中途取消及最终 Release。

基于 b774ee931，Windows x64 Rust 1.99.0，守卫 rel-p0-1990，独立 tests/fixtures/package 工作区按 README 从主锁离线解析，--locked --config profile.dev.debug=0。默认无扩展、--features package 两版宿主，verify.py 在空 PATH 下实测 HTTP、Artisan、资源覆盖和发布、损坏与过期缓存、SQLite 迁移回滚通过；--workspace --features package-probe-app/package 的服务隔离和别名测试通过。修复事件派发和 404 渲染在默认主线程栈溢出，未调大栈。日志 target/tmp/rel-p0-1990/package-b774/{local6,tests7}.log。另加 PROBE_MYSQL_URL 时独立 MySQL 8.4 强制 TLS migrate --force 退出 3221225725（verify6.log），未建表，P0 未闭合。该夹具不代替安装器全新安装。

基于已推送 131eaf3aa，Windows x64，Rust 1.99.0 --locked，Docker PostgreSQL 18。python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/postgres_tls_smoke.py --client-bin target/tmp/rel-p0-client/pgsql/bin 两项通过（target/tmp/rel-p0-postgres-131-1.log）。保持未监听回环端口直至验收结束；仅该写端时 Artisan schema:dump 返回 1 且无残留文件，混合拒连端与双向 TLS 正常端时迁移、导出、清库、SQL 和归档恢复通过。候选随机排序，未断言每次均先访问故障端。

基于已推送 3ebc5ca20，Windows x64，rel-p0-1990，Rust 1.99.0 --locked，database_sql 默认 feature。守卫内运行 tests/mysql_tls_smoke.py --client-bin target/tmp/rel-p0-client/mysql-8.4.8-winx64/bin 和 tests/postgres_tls_smoke.py --client-bin target/tmp/rel-p0-client/pgsql/bin。Docker MySQL 8.4 双向 TLS 通过；PostgreSQL 18 首轮 migrate:install 报 database connect failed，底层原因未确认。测试移除快照专用 400ms 连接限制，改用默认值；原建库两组缓存均为零，现分别设 8、0 并查 pg_prepared_statements 验证。重建隔离实例连续两轮各 2 项通过，覆盖双向 TLS、建库、缺身份拒绝导出、SQL 和 PostgreSQL 归档恢复。日志 target/tmp/rel-p0-mysql-3eb-1.log、rel-p0-postgres-3eb-{1,2,3}.log。未覆盖多端点拒连及 Unix 套接字。

源码 27eff64c16ff23a331beca94145c71ca58ed5598（已推送），Cargo.lock SHA256 04828bd5d276875abe9cf6377a5b94e039f1b2ebeff6be09886eff3fe23d1c49，Windows x64，守卫 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test queue_worker，默认 feature。

- REQUIRE_QUEUE_REDIS=1，Docker Redis 8.12.0 单机与 SQLite：artisan_worker_{redis,database}_retries_failures_and_hydrates_context 两项通过（81.39s）。HTTP 派发、真实 Artisan 子进程、预约失效、重试及上下文恢复；代理中断 BLPOP，验证上报、默认 lost_connection 零任务退出及覆盖后继续处理一个任务。日志 target/tmp/rel-p0-redis-27e.log。
- REQUIRE_REDIS_CLUSTER=1，独立三主节点覆盖 16384 槽，artisan_worker_rate_limits_use_real_redis_cluster 通过（1.56s，target/tmp/rel-p0-cluster-27e.log）。仅验集群限流，不代替故障切换、Unix 领取期间关停或 Release 验收。

基于已推送 6a4d82f68，Windows x64，rel-p0-1990，Docker MySQL 8.4 强制 TLS，REQUIRE_WORKER_MYSQL=1。cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test queue_worker -- artisan_worker_mysql_retries_failures_and_hydrates_context --exact 通过（81.93s，target/tmp/rel-p0-worker-6a4-4.log）。真实 Artisan 子进程两次 KILL CONNECTION，各报告一次原生错误；默认退出后新 Worker 排空，覆盖策略继续消费。普通重试不重复上报，主动释放为 released。框架 cargo tree --locked 普通、构建及开发依赖均无 SQLx。三语内容检查通过；Redis、独立包运行另验。

基于已推送 65f192236，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_testing --test testing_refresh_database -- --test-threads=1。MySQL 8.4 强制 TLS、PostgreSQL 18 独占实例和 SQLite，16 + 24 项全过。迁移管理会话后修复默认线程栈溢出、SQLite 文件占用和重复播种污染，实测 HTTP、Artisan、保存点、异常回收与原库隔离。未调大线程栈。最终日志 target/tmp/rel-p0-manage-65f1-7.log。

基于已推送 d22f2c363，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test testing_mysql_slots --test testing_postgres_slots -- --test-threads=1。MySQL 8.4 强制 TLS 5 项，PostgreSQL 18 6 项，TEST_MYSQL_URL、TEST_POSTGRES_URL 和 REQUIRE 开关，均通过。独立原生连接验证当前库、占用避让、异常退出回滚释放、所有权变化拒绝及重建。日志 target/tmp/rel-p0-slots-d22f.log。仅测试消费者变化，无公开接口变更。

基于已推送 4a1ca7fcc，Windows x64 rel-p0-1990，cargo +1.99.0 build --locked --config profile.dev.debug=0 -p openrust-framework --lib 通过；cargo +1.99.0 tree --locked -p openrust-framework --edges normal,build --prefix none 仅见三库原生驱动，不含 SQLx。相同工具链和锁文件 test，database_sql、database_query_template、database_typed_cursor_observation、database_typed_query 串行定向 25 项通过。SQLite、MySQL 8.4 TLS、PostgreSQL 18，覆盖 HTTP / Artisan 事务游标、可空参数、数组、二进制结果、断连与缓存失效。日志 target/tmp/rel-p0-row-{build,tree,test}-4a1.log。三语内容、rustfmt --check、git diff --check 通过。范围限框架默认生产依赖；测试和扩展依赖另验。

LR-03 迁移影响（4a1ca7fcc）：框架运行时移除 SQLx 行和驱动错误识别，使用原生行、DatabaseError 和 ServerError；外部 SQLx 错误不再由框架检测断连。测试管理连接暂留开发依赖。

基于已推送 28df448b0，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework，database_sql、database_query_template、database_typed_cursor_observation、database_typed_query 定向 25 项。SQLite、MySQL 8.4 强制 TLS、PostgreSQL 18，覆盖 HTTP / Artisan 事务游标、提前释放、重试、类型化数组与二进制、模板缓存失效和可空参数。首轮端点切换连接失败一次，串行发现零行更新错误切写库与旧 SQLite 错误断言，修复后串行和并行各 25 项通过。日志 target/tmp/rel-p0-physical-28df{,-2,-3,-4}.log。三语内容、rustfmt --check、git diff --check 通过；首次切换失败未稳定复现。行解码及错误适配仍有 SQLx 引用。

LR-03 迁移影响（28df448b0）：移除不可构造的 SQLx 物理租约、事务控制和类型化查询执行分支。框架消费者沿用 Query、Row、QueryResult、ResultSet，使用原生驱动和中立绑定；SQLx 专用查询结果转换不再提供。

基于已推送 28234e0a1，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --lib 和受影响的 10 个集成测试目标，--include-ignored 定向 14 项通过。MySQL 8.4 强制 TLS、PostgreSQL 18，含 TEST_DATABASE_ENDPOINT_URL、TEST_ELOQUENT_MYSQL_URL 和 REQUIRE 开关。覆盖连接拒绝与脱敏、旧配置拒绝、快照账本、过期、满载、故障切换、跨库回滚、二进制结果集、模型时间精度。首次触线持锁清理 30801772544 字节后重编；以补齐环境的 target/tmp/rel-p0-pool-int-2823-3.log 为准。三语内容、rustfmt --check 和 git diff --check 通过。未验 MariaDB、Unix socket、全套 TLS；旧物理租约变体仍有 dead_code 警告。

LR-03 迁移影响（28234e0a1）：MySQL、MariaDB、PostgreSQL 顶层 native_driver=false 在解析连接时拒绝，取消 SQLx 普通连接池。移除该选项，使用 mysql_async 或 tokio-postgres；原双驱动验收迁移至原生查询、缓存、连接寿命和失败路径。底层 SQLx 类型和依赖另行清理。

基于已推送 a4ecf0618，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_migrations --test database_query_writes -- --include-ignored legacy_snapshot_rejection mysql_qualifies_subqueries compiled_schema_is_resolved。MySQL 8.4 强制 TLS，TEST_MYSQL_URL、REQUIRE_MYSQL=1。首次 Windows 嵌入快照显示路径混用分隔符，修正后 3 项通过：SQLite 应用嵌入快照优先、旧写池拒绝且保留空迁移表、跨库查询和事务回滚及混用拒绝。日志 target/tmp/rel-p0-schema-a4ec{,-2}.log。三语内容、rustfmt --check 和 git diff --check 通过。未实测服务端快照外部客户端。

LR-03 迁移影响（a4ecf0618）：Schema 快照导入导出要求原生写连接，MySQL 跨连接子查询仅比较原生端点；移除连接顶层 native_driver=false。恢复前必须先拒绝不支持的写端，保留原有迁移表。

基于已推送 1d9d1e74d，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --lib --test database_sql --test database_migrations -- --include-ignored creation_prompts_before_migrating missing_database_rejects_legacy postgres_missing_database_selects postgres_creation_requires_confirmation。MySQL 8.4 强制 TLS、PostgreSQL 18 独占 Docker 实例，5 项通过（旧写池拒绝、直连选择、确认重试、两库 Artisan 建库迁移）。database_sql 仅编译，类型化双向 TLS 和 MariaDB 实例未验。日志 target/tmp/rel-p0-create-1d9d.log。三语内容、rustfmt、git diff --check 通过。

LR-03 迁移影响（1d9d1e74d）：仅原生写连接可在迁移时自动创建缺失的服务端数据库。旧 SQLx 写池不再推导维护凭据；移除顶层 native_driver=false。已有库普通查询的旧池尚待移除。

基于已推送 95efdfd9d，Windows x64 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --lib --test database_sql -- endpoint_candidates native_mysql_queries_and_transactions postgres_missing_database_selects`。TEST_MYSQL_NATIVE_URL 与 REQUIRE_MYSQL_NATIVE=1，MySQL 8.4 TLS 事务与结果集、候选拒绝、PostgreSQL 模拟缺库直连选择 3 项通过。首轮故障切换缺变量不计，另用 TEST_DATABASE_ENDPOINT_URL 与 REQUIRE_DATABASE_ENDPOINT=1 复跑 server_endpoint_candidates 通过，共 4 项。日志 target/tmp/rel-p0-endpoint-95ef{,-2}.log。三语内容、rustfmt、git diff --check 通过。

LR-03 迁移影响（95efdfd9d）：MySQL、MariaDB、PostgreSQL 的 read、write 和 PostgreSQL direct 覆盖项不再接受 native_driver=false，所有随机候选必须通过解析。移除覆盖项中的旧开关；顶层 SQLx 分支另行处理。

基于已推送 6db520d8b，Windows x64 rel-p0-1990，cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework，database_query_template、database_typed_cursor_observation、config_section_replacement 定向共 6 项通过。MySQL 8.4 强制 TLS 与 PostgreSQL 18，TEST_TYPED_*_URL、TEST_DATABASE_CLOUD_URL 和对应 REQUIRE 开关。首次原生 INSERT RETURNING 提前释放游标后事务中断，修复后同事务读回两行；另验预备语句、数组、MySQL 游标、云凭据规范化和 PostgreSQL HTTP 认证成败。日志 target/tmp/rel-p0-url-6db5-2.log、rel-p0-cloud-6db5.log。未验 MariaDB 实例。

LR-03 迁移影响（6db520d8b）：MySQL、MariaDB 与 PostgreSQL 连接 URL 不再接受 native_driver=false，删除此参数并使用原生绑定。迁移数组、游标和云凭据消费者。结构化连接配置的旧驱动分支仍需单独清理。

基于已推送 e3436c9bb，Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust --test configuration --test migrations -- --test-threads=1 application_database_ artisan_migrations_use_a_real sqlite_artisan_creates_only`，MySQL 8.4 强制 TLS 配 TEST_MYSQL_URL 与 REQUIRE_MYSQL=1，配置 2 项、SQLite 2 项、MySQL 1 项。首轮 PostgreSQL 未配置提前返回，不计入；独占 PostgreSQL 18 配 TEST_POSTGRES_URL 与 REQUIRE_POSTGRES=1 复跑 artisan_migrations_use_a_real_postgres 通过。共 6 项，日志 target/tmp/rel-p0-cfg-{,pg-}e343.log。MariaDB 仅验连接工厂选择，未连接服务器。三语内容、rustfmt、git diff --check 通过。

LR-03 迁移影响（e3436c9bb）：应用骨架移除 DB_MYSQL_NATIVE_DRIVER，MySQL/MariaDB 默认遵循原生驱动；移除迁移夹具中无效的 DB_SQLITE_NATIVE_DRIVER。框架级显式 native_driver=false TCP 入口另行清理。

基于已推送 68209882d，Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test testing_mysql_slots --test testing_postgres_slots -- --test-threads=1`。独占 Docker MySQL 8.4 强制 TLS、PostgreSQL 18，TEST_MYSQL_URL、TEST_POSTGRES_URL 和两项 REQUIRE 开关。原生槽位 MySQL 5/5、PostgreSQL 6/6，零过滤零忽略，包括 HTTP、进程强杀回滚、并发占用、身份变更、基线重建及 PostgreSQL 失效计划与游标恢复。日志 target/tmp/rel-p0-slots-682.log。测试中的独立观察连接仍用 SQLx。

基于已推送 44b9dfe5c，Windows x64 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_migrations --test database_sql -- --include-ignored artisan_mysql_creation unix_socket_requires mysql_socket_driver`。Docker MySQL 8.4 强制安全传输，Artisan 建库与 Windows 拒绝套接字 2/2 通过，日志 target/tmp/rel-p0-sock-44b9.log。Unix 专用 mysql_socket_driver 未命中，待 Unix 实机验证。三语内容、rustfmt、git diff --check 通过。

LR-03 迁移影响（44b9dfe5c）：MySQL/MariaDB 普通连接取消 Unix 套接字的 SQLx 回退，建库统一原生。套接字需 Unix UTF-8 路径、显式 ssl_mode=disabled 和原生驱动；需要 TLS 时改用 TCP。显式 SQLx TCP 业务查询另行迁移。

基于已推送 0286c8e9d，Windows x64 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_testing --test testing_refresh_database -- --test-threads=1 managed_mysql mysql_recovers_a_fixture automatic_mysql automatic_refresh_creates_and_removes_its_own_mysql mysql_test_transaction_shares compiled_artisan_seeding_uses`，REQUIRE_MYSQL=1 与 TEST_MYSQL_URL。恢复误删的 owns_admin 后，Docker MySQL 8.4.13 强制安全传输，8/8 通过：旧配置拒绝、并发隔离、进程强杀恢复、HTTP 与 Artisan 事务、保存点、失败清理及基线。结束时两个 test_db_ 库均无会话锁及活动连接，随独占容器回收。日志 target/tmp/rel-p0-my-owner-0286-2.log。三语内容、rustfmt、git diff --check 通过；未验 Unix 套接字。

LR-03 迁移影响（0286c8e9d）：受管 MySQL 测试库、refresh_database 及恢复回执仅使用 mysql_async。移除 native_driver=false，原生不支持的套接字配置改用 TCP；普通应用连接另行迁移。

基于已推送 2c3369f0e，Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test testing_refresh_database -- automatic_refresh_isolates_postgres automatic_postgres_`，Docker PostgreSQL 18，TEST_POSTGRES_URL、REQUIRE_POSTGRES=1。3/3 通过：启动拒绝 SQLx，HTTP /records、migrate:status 及重连时驱动、库名、所有权标记校验，基线播种失败清理。psql 复核 test_db_ 前缀库为 0。日志 target/tmp/rel-p0-pg-owner-2c33-2.log。三语内容、rustfmt、git diff --check 通过。独立 SQLx 观察连接仍在测试中使用。

LR-03 迁移影响（2c3369f0e）：PostgreSQL 自动测试库统一使用 tokio-postgres，refresh_database 配置及受管库重连禁止 native_driver=false，使用方删除此设置。非受管直连 SQLx 路径另行迁移。

基于已推送 de65412c1，Windows x64 守卫 rel-p0-1990，Rust 1.99.0 --locked，profile.dev.debug=0。构建 -p openrust --bin main，通过 Windows PTY 执行 main.exe artisan migrate，发现库名晚于询问显示，修复后目标库和连接先显示。MySQL 8.4.13 强制安全传输，no 退出 1 且 SHOW DATABASES 无目标库；重新执行按回车退出 0，users、cache、jobs 完成，查询 test_tty_creation.migrations 共 3 行。另以独占 MySQL 和 PostgreSQL 18 执行 -p openrust-framework --test database_migrations -- --include-ignored creation_prompts_before_migrating，原生两库 2/2 通过（-n、拒绝、确认、强制）；环境 TEST_{MYSQL,POSTGRES}_CREATION_{PORT,PASSWORD}。构建与测试日志 target/tmp/rel-p0-{main,create}-de65-2.log。非 Release。

基于已推送 585e0f738，Windows x64 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --lib --test database_migrations -- --include-ignored database_creation artisan_postgres_creation`，3 项单元与 1 项 Artisan 内核测试通过，日志 target/tmp/rel-p0-create-585.log。独占 PostgreSQL 18，使用上项端口及密码变量。migrate -n 失败并提示 --force，脚本拒绝退出 1，确认与另库 -n --force 成功；psql 独立核实两库 artisan_history 均为空表。本批未验真实终端按键及 MySQL。三语内容、rustfmt 和差异检查通过。

基于已推送的 c73ff0f9e，Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --lib -- --include-ignored database_creation postgres_schema`，命中 database_creation 3 项全部通过（未命中独立 Schema 测试），日志 target/tmp/rel-p0-unit-c73-2.log。使用一次性 PostgreSQL 18 空实例，TEST_POSTGRES_CREATION_PORT 和 TEST_POSTGRES_CREATION_PASSWORD 指向本机独占容器。迁移器拒绝建库后仍为 3D000，允许后创建并重试迁移仓库，psql 复核 migration_history 为 0 行。原生连接模拟启动错误排除 28P01、42501、08006，核对直连端点及 SQLite 并发建库。未覆盖 Artisan 交互提示。

守卫 rel-p0-1990 冷启动 `cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework`，默认 feature，8 个 database_* 集成目标单线程定向 23/23 通过，日志 target/tmp/rel-p0-emulate-7f8-4.log。Docker PostgreSQL 18 与 PgBouncer 单后端事务池，要求真实连接。模型写入 2、标识符 2、查询绑定 6、模板及事务池 7、原生表达式 2、事务游标 1、时间边界 1、关联预加载 2，含 3 项 Artisan。rustfmt、node docs/tests/check_content.mjs、git diff --check 通过。仅 Windows x64 测试构建，非最终 Release。

Windows x64，master 7f8ca4ee2 加本批差异，Cargo.lock SHA-256 4f56acffce04a323be915d25d39f5bb0c5cf69376c019191d86b4bc2ca72d827。PostgreSQL 对无效时间 25:00:00 返回 SQLSTATE 22008，改验真实错误和连接复用；SQLx 零缓存仍产生具名语句，池化端点拒绝 native_driver=false（含 direct 导致的自动池化）。前两次日志 target/tmp/rel-p0-emulate-7f8{,-2}.log。第三次触及 32 GB 停线，守卫停止构建并持锁清理，释放 24,819,990,528 字节，剩余 64,211,759,104 字节。

LR-03 迁移影响（7f8ca4ee2）：按 e67594d1 docs/database.md，移除 PostgreSQL 客户端模拟预备语句。原 emulate_prepares=true 改为原生 statement_cache_capacity=0；false 删除即可。保留显式 SQLx 预备语句以待单独迁移。

Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust-framework --test database_query_template -- postgres_native_clients_share postgres_url_preparation_options postgres_native_caches_by_parameter_type postgres_template_numbering postgres_template_encodes_contextual`，TEST_TYPED_POSTGRES_URL、TEST_SINGLE_BACKEND_PGBOUNCER_URL 和两项 REQUIRE 开关。Docker PostgreSQL 18 + PgBouncer 1.25.2（transaction，default_pool_size=1，max_prepared_statements=0）5 项通过。显式与默认原生客户端交替绑定 4 轮，后端 PID 相同，具名语句数均为 0。另验直连显式容量、类型缓存淘汰、数组、事务及上下文参数。日志 target/tmp/rel-p0-bouncer-58744.log。

LR-03 迁移影响（587444702）：固定 e67594d1 docs/database.md 的事务池无名语句建议。显式 native_driver=true 与缺省原生驱动统一，池化 PostgreSQL 未设置容量时使用 0；需要具名语句的应用须设置正数 statement_cache_capacity 并确认事务池支持。非池化和显式 SQLx 配置不变。

8c1ab194a，Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust --no-default-features --test queue_hard_timeout`。TEST_WORKER_BACKEND 依次为 sqlite、pgsql、mysql、redis，后三轮分别指定 TEST_WORKER_POSTGRES_URL、TEST_WORKER_MYSQL_URL、TEST_REDIS_PORT，独立 Docker PostgreSQL 18、MySQL 8.4、Redis 8。四轮退出 0，日志 target/tmp/rel-p0-worker-recovery-{1,2,3,4}.log。

实测 Artisan 与应用托管 Worker：硬超时后租约内不可重领、到期重试成功、超时终止时无延迟副作用、失败记录与预留标识一致；关停期间等待当前任务完成，下一任务保留到新进程处理。Redis 另验唯一任务。未覆盖 Unix 专属分支、跨主机故障及最终 Release；不能由此推断任意任务恰好执行一次。

Windows x64，源码 2395e2d336f5632c2034d2d8c4795b9405d0e7f3，Cargo.lock SHA-256 4F56ACFFCE04A323BE915D25D39F5BB0C5CF69376C019191D86B4BC2CA72D827。守卫 rel-p0-1990 下 `python -B -X utf8 tests/release_app_smoke.py --fresh`：git archive 隔离源码，Cargo 1.99.0 tree 根 feature []，build --locked --bin main --config profile.dev.debug=0 成功，使用 .env.example 生成密钥、inspire、路由、未知命令失败、重复 migrate 后 3 条记录、状态、缓存清理、空队列、调度、真实 HTTP / 与 /up 200、GET/POST 未知 API JSON 404 通过。见 target/tmp/rel-p0-fresh-2395.log。

复用上述二进制执行增强后的 `python -B -X utf8 tests/release_app_smoke.py target/tmp/rel-p0-1990/cargo-target/debug/main.exe`，隔离 APP_BASE_PATH，数据库 Worker 报 paused 后跨进程 queue:restart，退出码 0、原因为 restart_signal，恢复队列后 cache:clear 清空非空 SQLite 缓存表，新 Worker 空队列退出；HTTP 复测通过。见 target/tmp/rel-p0-worker-2395.log。非 Release，不含在途任务、init:full 或独立制品验证。

LR-03（dd3629a18 后）：Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0 -p openrust --no-default-features --test init`，REQUIRE_INIT_SERVERS=1，TEST_INIT_MYSQL_URL、TEST_INIT_POSTGRES_URL 指向本机独立 Docker MySQL 8.4 和 PostgreSQL 18，23 项通过（target/tmp/rel-p0-init-native-10.log）。SQLite 新建嵌套文件，两库同驱动 DB_URL 和 DB_WRITE_URL 互换可用与不可用地址，只有写库可用才到达预设的 Redis 失败点，未改写环境或路由。未覆盖 init:full、真实 TLS 和完整安装。

LR-03（76d9373f7 后）：Windows x64 守卫 rel-p0-1990，`cargo +1.99.0 test --locked --config profile.dev.debug=0` 追加 `-p openrust-framework --test sqlite_time_compatibility --test database_pool_health --test testing_sqlite_slots -- --skip mysql --skip postgres` 通过 12 项；追加 `-p openrust --no-default-features --test init` 通过 22 项（target/tmp/rel-p0-init-native-{4,7}.log）。校正空闲池配置、NULL 解码与未编入 Reverb 时的启动错误断言。覆盖原生时间、空闲回收、隔离恢复、真实 Artisan 预检和失败保护，未验 Reverb 启用、独立安装成功全流程。三语内容检查通过。

首次构建触发硬停线，确认 PID 15772 已退出后由守卫持锁清理，31.985 GB（29.79 GiB）至 64.187 GB（59.78 GiB），净释放 32.201 GB。冷构建编入 rusqlite，无 sqlx-sqlite；可选钱包扩展仍依赖后者，保留工作区补丁和锁文件。

LR-03（aac197d07 后）：原生 SQLite/MySQL 位置参数不再使用 sqlx::Sqlite，移除 SQLx SQLite 行、命令结果与错误转换。Windows x64 守卫 rel-p0-1990，Rust 1.99.0，Docker PostgreSQL 18、MySQL 8.4 与 SQLite，`cargo +1.99.0 test -p openrust-framework --test database_query_template --test database_raw_expression --test database_pool_health --test database_sql --locked --config profile.dev.debug=0 -- sqlite compiled_select_captures sql_models_ postgres_template_numbering mysql_template_preserves raw_templates_compose postgres_raw_keeps initialization managed_query_failures` 通过 37 项（含独立 SQLx 池测试），见 target/tmp/rel-p0-sqlstr-7.log。修复语句缓存类型约束及查询位置包装后的错误断言。覆盖模型保存、事务、模板、真实 HTTP 和 Artisan；SQL Server 仅验不支持模板的错误路径。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0`：追加 `--test database_sql --test database_pool_health --test database_seeding -- sqlite` 通过 24 项（含 1 项独立 SQLx 池测试，其他覆盖 HTTP、Artisan、事务、游标和池寿命）；追加 `--test testing_refresh_database --test testing_sqlite_slots -- --skip mysql --skip postgres` 通过 22 项。首次编译修复测试事务枚举引用，Windows 删除测试目录前显式关闭保留连接后通过。见 target/tmp/rel-p0-sqlitepool-{2,4}.log。三语内容、rustfmt 和差异检查通过。旧 value::sqlite 未使用警告随类型化解码清理。

LR-03 迁移影响（2d96e4655）：固定框架 e67594d1 的 database-sqlite 采用 rusqlite。移除 SQLite SQLx 连接池与 DB_SQLITE_NATIVE_DRIVER 开关，应用、URL、读写连接和测试统一走原生池；删除 SQLite 的 native_driver 配置，旧 false 不再选择 SQLx。MySQL、PostgreSQL 独立处理。

Windows x64，守卫 rel-p0-1990：`cargo +1.99.0 test -p openrust-framework --test database_query_template --test database_raw_expression --test database_pool_health --test database_sql --locked --config profile.dev.debug=0 -- sqlite_template_uses_bound postgres_template_numbering mysql_template_preserves raw_templates_compose postgres_raw_keeps initialization managed_query_failures`。独立 Docker PostgreSQL 18、MySQL 8.4 与本地 SQLite，默认和 DB_SQLITE_NATIVE_DRIVER=true 两轮各 10 项通过（target/tmp/rel-p0-sqlstr-{5,6}.log）。第 2 轮 SQLite 初始化连接失败未复现，继续观察；第 3、4 轮暴露已过时的事务 get 拒绝断言及复用库污染，改验事务内可见 17、回滚恢复 9，并逐轮新建库。三语内容和变更文件 rustfmt 通过。

LR-03 迁移影响（279d5b273）：按 e67594d1 crates/core/src/db/sql.rs，查询、事务、连接初始化、escape 和原样表达式使用框架 SqlSafeStr、SqlStr 与 AssertSqlSafe。原 sqlx::AssertSqlSafe 调用方改从 openrust::db 导入，参数仍须绑定。

Windows x64 守卫 rel-p0-1990：`cargo +1.99.0 test -p openrust-framework --test database_sql --locked --config profile.dev.debug=0 -- unix_socket_requires server_endpoint_candidates`。设置 REQUIRE_DATABASE_ENDPOINT=1、TEST_DATABASE_ENDPOINT_URL 分别指向 Docker PostgreSQL 18 和 MySQL 8.4，两轮各 2 项通过（target/tmp/rel-p0-socket-{2,3}.log）。验证三种配置的原生和兼容池均拒绝非空 Unix 路径、空路径可用及真实 TCP 端点切换。三语内容检查通过。Ubuntu-24.04 WSL 未找到 Cargo；LR-03 在具备 Rust 1.99 的 Unix 环境补验，mysql_async rustls_io.rs 对 Socket 跳过 TLS，故加密套接字仍须保留 SQLx。

LR-03 迁移影响（2c7259b4e）：非 Unix 平台上的非空 unix_socket 在连接构造时统一返回 InvalidConfiguration，覆盖 MySQL、MariaDB 和 PostgreSQL 的原生及兼容池。Windows 应改用 TCP，不再等到首次查询才报告驱动不支持套接字。

LR-03，基于 826abac21，Windows x64、Rust 1.99.0 --locked。PostgreSQL 缺库维护连接统一使用 tokio-postgres，兼容池按选定写端延迟加载 TLS 配置。守卫 `python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/postgres_tls_smoke.py --client-bin target/tmp/rel-p0-client/pgsql/bin` 首轮已有快照库 migrate:install 连接失败，原因未确认；相同参数重建隔离实例连续两轮各 2 项通过（target/tmp/rel-p0-mtls-826a-{1,2,3}.log）。强制双向 TLS，Artisan migrate --force --no-interaction 分别创建原生池和兼容池缺失库并确认迁移表，验证无身份拒绝导出、SQL 与归档恢复。未重验 Unix 套接字。

LR-03，基于 68c5aac87，Windows x64，Rust 1.99.0 --locked。迁移创建缺失 MySQL 库时按端点能力选驱动，两种业务池的 TCP 建库均用 mysql_async。守卫 `python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/mysql_tls_smoke.py --client-bin target/tmp/rel-p0-client/mysql-8.4.8-winx64/bin` 通过 1 项，同守卫 `tests/postgres_tls_smoke.py --client-bin target/tmp/rel-p0-client/pgsql/bin` 通过 2 项（target/tmp/rel-p0-mtls-68c5-{1,2}.log）。Docker 双向 TLS 覆盖客户端身份缺失拒绝、MySQL 双配置 Artisan 建库、两库快照导出与擦除恢复、PostgreSQL 归档恢复。未覆盖 Unix 套接字，原生无法满足套接字加密要求时仍保留 SQLx。

Windows x64，基于 c57232466，守卫 rel-p0-1990：`cargo +1.99.0 test -p openrust-framework --test database_sql --locked --config profile.dev.debug=0 -- mysql_tls_distinguishes native_mysql_queries_and_transactions`。本机 Docker 强制安全传输，证书 SAN 仅 127.0.0.1，设置 TEST_MYSQL_TLS_URL、TEST_MYSQL_TLS_WRONG_CA 和 TEST_MYSQL_NATIVE_URL。MySQL 8.4.13 两项通过，MariaDB 11.8.10 追加 TEST_MARIADB_SNAPSHOT_URL 与 mariadb_snapshot_conflict 三项通过（target/tmp/rel-p0-tls-1.log、rel-p0-tls-3.log）。验证匹配证书、localhost 名称拒绝、verify_ca、错误 CA 拒绝及事务；MariaDB 首轮断言未解开查询位置包装，改读 original() 后双驱动均确认 1020、旧事务不可复用、回滚回调一次和仅外层重试。未覆盖双向 TLS 或真实主从切换。

Windows x64 守卫 rel-p0-1990：`cargo +1.99.0 test --locked --config profile.dev.debug=0` 分包运行，target/tmp/rel-p0-driver-{1,2,3,4}.log。框架 8 个目标 11 项通过（三库约束、MySQL 8.4 超时/断连/锁冲突、PostgreSQL 18 语句缓存与事务恢复等）；PostgreSQL 上 Pulse cache 2 项、Telescope provider 和 watchers 3 项通过。三语内容检查通过。独立 TLS 证书错误及 MariaDB 未重跑；SQLx 仍用于内部执行。

LR-03 迁移影响（c39173376）：对照 e67594d1 db/driver/error.rs，Driver.source 从公开 sqlx::Error 改为标准装箱错误，I/O 改匹配 DatabaseError::Io。框架、Pulse、Telescope 读取 as_server_error()，不再拆解 SQLx 服务端错误；保留原始原因与连接拒绝的端点诊断。

Windows x64 守卫 rel-p0-1990：`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0 --test database_neutral_json --test database_scalar_derives --test database_query_template --test database_typed_eager -- scalar_derives neutral_json typed_eager sqlite_template_uses_bound_values` 14 项通过（target/tmp/rel-p0-encode-8.log）。SQLite、MySQL 8.4 和 PostgreSQL 18 实测 JSON 编码失败无额外写入、枚举与列解码、模型预加载，含 HTTP 及 Artisan 子进程。拆分大型测试 Future，Artisan 通过 task::spawn 继承作用域并等待，默认栈通过。三语内容检查通过；PgBouncer 和独立 TLS 未覆盖。

LR-03 迁移影响（056948819）：按 e67594d1 db/driver/error.rs 的 Encode 和解码错误分类拆出 DatabaseError::Encode、Decode。原 Driver.source 中 SQLx Encode/Decode 模式改匹配框架变体，保留操作、诊断及原始错误链，ColumnDecode 仍携带列名。

Windows x64 守卫 rel-p0-1990：`cargo +1.99.0 test -p openrust-framework --test database_sql --test database_query_template --locked --config profile.dev.debug=0 -- postgres_read_only_writer real_mysql_transactions_retry mysql_read_write_routing_recovers mysql_retries_a_nested_deadlock transaction_retries_stop constraint_errors_are_distinct` 6 项通过（target/tmp/rel-p0-tx-3.log）。PostgreSQL 18 双驱动函数抛出 25006，序列验证默认一次、显式重试再执行两次、最终只写一行。SQLite 实锁验证保存点和提交后不重放；MySQL 8.4 验证嵌套死锁、锁超时及断连恢复。三语内容检查通过，未实测真实主从切换和 MariaDB。

LR-03 行为影响（6fb2eb66b）：固定 e67594d1 db/query.rs 中 Query 初始 replay=false。原生 Query 转换时遗失此开关，PostgreSQL 序列实测默认执行两次（rel-p0-tx-2.log）。改为默认仅淘汰连接；可安全重复的查询显式 retry_on_lost_connection。保留普通 Connection 原有策略。

Windows x64 守卫 rel-p0-1990：修复首轮 E0063（MySQL 管理连接漏填 server），复测 `cargo +1.99.0 test -p openrust-framework --lib --test database_sql --locked --config profile.dev.debug=0 -- database_creation managed_query_failures constraint_errors_are_distinct` 4 项通过（target/tmp/rel-p0-server-2.log）。覆盖 SQLite 并发建库、PostgreSQL 缺库直连写端选择、三库双驱动约束诊断（SQLite 1555、MySQL 8.4 1062/23000、PostgreSQL 18 23505 和约束名、例程）。三语内容检查通过，未实测 MySQL 缺库自动创建及全部断连分类。

LR-03 迁移影响（c1bf0631d）：按 e67594d1 crates/database/src/db/driver/error.rs 增加 ServerError、ErrorKind 和 DatabaseError::as_server_error。Driver、Postgres、Mysql、Sqlite 变体增加 server 字段，外部模式使用 ..，服务端诊断改读统一字段。先迁移缺库判定和约束分类，保留 source 错误链，后续清理驱动专属模式。

LR-03（基于 3cc9663c7）：对齐 e67594d1 crates/database/src/db/{diagnostics,driver/error}.rs 的三类约束判断。Windows x64 守卫 rel-p0-1990 下 `cargo +1.99.0 test -p openrust-framework --test database_sql --locked --config profile.dev.debug=0 -- managed_query_failures constraint_errors_are_distinct` 2 项通过（target/tmp/rel-p0-constraint-1.log）。SQLite、Docker MySQL 8.4 和 PostgreSQL 18 各跑原生及 SQLx，验证重复主键、无效外键、删除被引用行、CHECK、未知列在转为应用错误后的分类。三语内容检查通过。未覆盖 MariaDB；SQL Server 547 不区分外键与 CHECK，不据此猜测类型。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0`，定向运行 10 个测试目标，默认栈连续两轮各 22 项通过（target/tmp/rel-p0-typed-8.log、rel-p0-typed-9.log）。SQLite、MySQL 8.4、PostgreSQL 18 覆盖查询、宏、游标、模型和测试库复用。修正 PostgreSQL 失效计划用例的默认栈溢出和 MySQL 探针表残留；16 MiB 栈仅用于诊断。三语内容检查通过，未重跑独立 mTLS 和 Unix 套接字场景。

LR-03 迁移影响（05db1836d）：对齐 e67594d1 crates/database/src/db/connection.rs 的单一 Connection 接口，删除 TypedConnection、Connection::typed 和 SQLx 池类型转换。调用方直接用 Connection；在双驱动过渡期通过与 Query 分派共用的 uses_native_driver() 核对实际池选择。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0`，定向 database_pool_health、database_sql、database_query_template、database_seeding、database_testing，10 通过（target/tmp/rel-p0-acq-2.log）。SQLite、PostgreSQL 18、MySQL 8.4 覆盖关停、事务隔离、网络池饱和、拒绝连接、空闲连接故障恢复和端点切换。TEST_DATABASE_ENDPOINT_URL 从 PostgreSQL 切为 MySQL 后复测 server_endpoint_candidates，1 通过（rel-p0-acq-3.log）。三语内容检查通过。

LR-03 迁移影响（33507d4c5）：按 e67594d1 crates/database/src/db/connection.rs 的 query、begin、close、disconnect 契约移除 TypedConnection::acquire。占用会话使用托管事务，独立读取用 Connection::outside_transaction；池饱和、关闭、拒绝连接与故障恢复均通过公开入口复验。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0 --test database_pool_health --test database_query_template --test database_seeding --test database_testing`，按 target/tmp/rel-p0-pool-1.log 中的用例名定向运行，7 通过。PostgreSQL 18 与 MySQL 8.4 均实测空闲连接失去响应后的恢复，另验 MySQL 会话过期、事务保护、PostgreSQL 隔离、SQLite 游标和关闭重连、管理器关停。三语内容检查通过。

LR-03 迁移影响（bc2595841）：按 e67594d1 crates/database/src/db/connection.rs:291、299 移除 TypedConnection::native_pool，所有句柄通过 Connection::close 关闭、disconnect 重建。故障夹具等待单连接归还，不再取得完整驱动池。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0 --test database_sql --test database_testing --test database_seeding --test database_typed_query`，定向过滤 5 项（target/tmp/rel-p0-lease-4.log）。修正 Db::scalar 值类型和错误上下文断言后全部通过。SQLite 验证活动游标拒绝并恢复，PostgreSQL 18 验证独立连接隔离、日志、回滚、特殊参数及原生 HTTP/Artisan，MySQL 8.4 验证 HTTP、Artisan 与嵌套写入回滚。三语内容检查通过。

LR-03 迁移影响（da1733c03）：按 e67594d1 crates/database/src/db/transaction.rs:188 统一通过 Transaction::query 访问同一会话。删除 Transaction::native、NativeConnection 和 TransactionNativeActive，驱动专用参数改为框架绑定或显式 SQL 投影；查询重新纳入监听与事务保护，游标占用仍立即报错。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_typed_query --test database_typed_cursor_observation --test database_query_template --locked --config profile.dev.debug=0`，REQUIRE_MYSQL、REQUIRE_POSTGRES 均为 1。SQLite、MySQL 8.4、PostgreSQL 18，测试报告 7+9+20 通过，1 独立追踪夹具忽略（target/tmp/rel-p0-query-1.log）。普通查询和宏显式声明 Query，验证 PostgreSQL 缓存切换 integer、bigint、text[]。未提供专用环境的条件返回不计实测，包括 MariaDB 向量与 PgBouncer。三语内容检查通过。

LR-03 迁移影响（b4f297bdf）：按 e67594d1 crates/database/src/db/connection.rs:310 和 query.rs:341，连接查询及 query! 均返回 Query，撤下 TypedQuery、TypedQueryBackend 导出及 SQLx 泛型参数入口，改用 QueryParameter。TypedConnection 仅保留底层租约用途；标签使用 PgTextArray，专用类型回读仍由事务租约验证。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0`，先加 `--test database_typed_query --test database_typed_cursor_observation`（SQLite、MySQL 8.4、PostgreSQL 18，REQUIRE_MYSQL/REQUIRE_POSTGRES=1，16 通过、1 独立夹具忽略），再加 `--test database_sql postgres_transaction_cursor_runs_through_http_and_artisan`（TEST_POSTGRES_URL 指向同一临时实例，1 通过）。覆盖事务查询错误、提前释放游标、专用类型回读和 HTTP/Artisan，日志 target/tmp/rel-p0-tx-{1,2}.log。三语内容检查通过。

LR-03 迁移影响（750e9712d）：按 e67594d1 crates/database/src/db/transaction.rs:188 删除 Transaction::typed_query::<DB>，改用 Transaction::query 与 QueryParameter。迁移 SQLite、PostgreSQL 事务、游标、HTTP 与 Artisan 调用，文本数组用 PgTextArray，特殊类型用显式 SQL 转换。上批合入远程 8149c1200 后触发守卫清理，重建复验 7 通过、1 独立夹具忽略（rel-p0-array-4.log），已推送。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_typed_query --locked --config profile.dev.debug=0`，REQUIRE_MYSQL、REQUIRE_POSTGRES 均为 1。初版与 JSON 列表绑定冲突，改为显式 PgTextArray 后 7 通过、1 独立追踪夹具忽略（target/tmp/rel-p0-array-2.log）。PostgreSQL 18 双驱动实测 read_tags、JSON 共存、事务 RETURNING、重叠查询、特殊字符、空数组及带类型 NULL；SQLite、MySQL 8.4 验证拒绝。三语内容检查通过。

LR-03 迁移影响（4bd0fe1e0）：沿用 e67594d1 Query::bind 入口承接本仓 PostgreSQL text[] 参数；标签读取与事务写入不再要求 TypedConnection<Postgres>。非 PostgreSQL 连接拒绝该参数。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_typed_query --locked --config profile.dev.debug=0`，REQUIRE_MYSQL、REQUIRE_POSTGRES 均为 1。修正测试驱动租约的错误处理后，SQLite、MySQL 8.4、PostgreSQL 18 上仅实现 QueryDecode 的 ProbeId 均可读取，SQLite 另验 NULL、无行、多列和类型错误。7 通过，1 独立追踪夹具忽略（target/tmp/rel-p0-scalar-2.log）。三语内容检查通过。

LR-03 迁移影响（415d41d54）：按 e67594d1 crates/database/src/db/query.rs:498，将 TypedQuery::scalar 的 SQLx Decode、Type 和 ColumnIndex 约束替换为 QueryDecode，复用单列 FromRow。仅实现 SQLx Decode 的 PostgreSQL 特殊类型通过 SQL 投影读取，原值回读检查留在显式驱动租约。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test <目标> --locked --config profile.dev.debug=0`，REQUIRE_MYSQL 和 REQUIRE_POSTGRES 均为 1。SQLite、MySQL 8.4、PostgreSQL 18：database_typed_query 7 通过、1 独立追踪夹具忽略；database_typed_cursor_observation 9 通过。首次误断言带来源读取为游标创建行，第二次误断言迟发错误为失败行；按 extension-parity.md 的消费位置契约分别断言普通读取的创建位置和首次触发 SQL 的消费位置。另设 TEST_DATABASE_PRECISION_URL 实测 PostgreSQL 第 1001 行失败，1 通过。日志 target/tmp/rel-p0-ret-1.log、rel-p0-observe-1 至 4.log。三语内容检查通过。

LR-03 迁移影响（cb5396cdd）：对照 e67594d1 crates/database/src/db/query.rs:562、688、755、791 和 tests/database_neutral.rs，TypedQuery 的六个 RETURNING 方法、each 与 cursor 统一使用框架 Row。驱动专属 interval、range、可空整数数组不再通过驱动行读取，消费者改用显式 SQL 投影；SQLx 绑定与 scalar 原类型回读另验。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_typed_query --locked --config profile.dev.debug=0`。首次编译发现 Vec<String> 缺 QueryDecode，修复后以 REQUIRE_MYSQL=1、REQUIRE_POSTGRES=1 连接临时 MySQL 8.4 和 PostgreSQL 18，7 通过、1 独立追踪夹具忽略（target/tmp/rel-p0-rows-2.log）。覆盖 SQLite 按名和位置读列、缺列及空结果，MySQL 二进制，PostgreSQL 原生及 SQLx 文本数组、空数组、NULL 列和 NULL 元素。三语 check_content.mjs 通过。RETURNING、游标和绑定仍待迁移。

LR-03 迁移影响（f4e499d7c）：TypedQuery::select、select_one 的行从 SQLx DB::Row 改为框架 Row，列读取使用 try_get::<T>(name)?，标量仍在适配器内部解码；不改变事务与游标持有期。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_typed_query --locked --config profile.dev.debug=0`，TEST_TYPED_MYSQL_URL、TEST_TYPED_POSTGRES_URL 指向临时 MySQL 8.4、PostgreSQL 18，REQUIRE_MYSQL 和 REQUIRE_POSTGRES 均为 1。7 通过、1 子进程追踪夹具忽略（target/tmp/rel-p0-write-result-2.log）。覆盖 SQLite、MySQL 插入 ID、PostgreSQL 无 ID、两种 PostgreSQL 驱动事务内普通和空结果集。

LR-03 迁移影响（368b4d66e）：TypedQuery 的 statement、insert、unprepared 改返回框架 QueryResult，移除 TypedQueryBackend 隐藏的 last_insert_id 钩子。SQLite 的 last_insert_rowid 和 MySQL 的无符号 ID 改用 last_insert_id()?，PostgreSQL 仍通过 RETURNING 读取生成值。

Windows x64，守卫 rel-p0-1990，cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0，database_sql 过滤 sqlite_native_query、database_typed_query 过滤 mysql_typed_queries 通过（target/tmp/rel-p0-resultset-{1,2}.log）。TEST_TYPED_MYSQL_URL 指向独立 MySQL 8.4，REQUIRE_MYSQL=1；原生与 SQLx 调用同一存储过程，统一读取二进制、整数、末尾空集和影响行数。三语升级说明内容检查通过，PostgreSQL 待复测。

LR-03 公开契约迁移（81d3001a5）：移除 TypedResultSet<DB> 和 TypedQuery::select_result_sets。框架测试及下游使用 Connection::query 或 Transaction::query 的 select_result_sets，返回 Vec<ResultSet>，用 Row::try_get 和 QueryResult 读取。SQLx 适配器内部直接聚合统一结果。

Windows x64，c00f2d17a 加本批测试，Rust 1.99.0 --locked，Docker MySQL 8.4、Windows 客户端 8.4.8。`python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/mysql_tls_smoke.py --client-bin target/tmp/rel-p0-client/mysql-8.4.8-winx64/bin` 通过（target/tmp/rel-p0-mysql-snapshot-2.log）。原生与 SQLx 实测双向 TLS、字符集、预备语句缓存、Artisan 建库；缺身份导出失败无文件。原生 schema:dump、db:wipe、migrate 恢复表结构和 1 条迁移记录，业务行 0。未覆盖 Unix 套接字或 MariaDB 快照。

Windows x64，守卫 rel-p0-1990，cargo +1.99.0 test -p openrust-framework --locked --config profile.dev.debug=0，database_sql 过滤 mysql_socket_driver、native_mysql_queries、mysql_typed_tls_preference、refused_database_connections，database_testing 过滤 managed_mysql_test_schemas，5 项通过。临时 Docker MySQL 8.4、MariaDB 11.8.10 禁用 TLS，验证原生事务、混合读写、明文回退与拒绝连接、测试库隔离和 Artisan 迁移（target/tmp/rel-p0-mysql-endpoint-{1,2}.log）。未验 MySQL Schema 客户端导出、Unix 套接字。

LR-03（2311edc61）：MySQL 原生连接、测试建库和迁移使用不含凭据的内部端点参数；Schema 与跨库比较使用同一端点，旧 SQLx 在适配分支转换。不改变公开配置或默认值。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_sql refused_database_connections --locked --config profile.dev.debug=0` 通过（5.04s，target/tmp/rel-p0-refused-2.log）。绑定未监听的 IPv4 端口，原生 PostgreSQL、MySQL 查询与两个 SQLx 类型化连接均在 8 秒内返回端点、保留错误来源、识别断连且消息不含密码。三语内容及格式检查通过；未覆盖 Unix 套接字与 IPv6。

LR-03 迁移影响（0032162e6）：原生 PostgreSQL、MySQL 和旧适配器带端点的拒绝连接错误改为 DatabaseError::ConnectionRefused；消费者从 error.original() 读取 endpoint，通过 Error::source 获取原始驱动错误。保留断连识别、查询位置及凭据保护。

Windows x64，a71b62a1f 加本批脚本，Rust 1.99.0 --locked，临时 PostgreSQL 18、Windows 客户端 18.3。`python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/postgres_tls_smoke.py --client-bin target/tmp/rel-p0-client/pgsql/bin` 两轮通过（target/tmp/rel-p0-snapshot-{1,2}.log）。双向认证下执行 Artisan migrate:install、schema:dump、db:wipe、migrate；缺少客户端身份时导出返回 1、不留文件。SQL 恢复表结构与单条迁移记录，不恢复业务行；自定义归档恢复探针值 42。仅临时库，未验最终 Release 制品。

Windows x64，14f86dbc7 加本批测试，`python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/postgres_tls_smoke.py` 通过（target/tmp/rel-p0-mtls-3.log）。Rust 1.99.0 --locked，临时 PostgreSQL 18 强制客户端证书。原生与 SQLx 连接的 verify-full、启动选项和 pg_stat_ssl 身份通过；无客户端身份、缺私钥、错误主机名均失败。原生 disable 返回 SQLSTATE 28000，allow 重试后 ssl=true、client_dn=/CN=typed-client。未覆盖 Artisan 快照恢复。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_sql postgres_tls_modes --locked --config profile.dev.debug=0` 通过。首次验证缺失 CA、错误来源和路径保护，设置 TEST_POSTGRES_DUAL_TLS_URL 后再连接允许明文和 TLS 的临时 PostgreSQL 18，pg_stat_ssl 实测 allow/disable 为 false，prefer/require 为 true。日志 target/tmp/rel-p0-pg-mode-{1,2}.log。三语内容检查通过。未覆盖拒绝明文后的二次握手及双向认证。

LR-03 迁移影响（9685244eb）：SslMode 新增 PostgreSQL Allow，原先解析 allow 得 Prefer 的调用方如需优先加密须显式传 prefer；穷举匹配须处理 Allow。MySQL 类型化转换保留原先 Prefer 语义。原生 PostgreSQL TLS 配置失败改用 DatabaseError::TlsConfiguration，底层错误通过 Error::source 读取。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_sql sqlite_ --locked --config profile.dev.debug=0` 首轮 17/18，修正 DatabaseError 的 Debug 暴露 SQL 且保留 query_error 后 18/18（target/tmp/rel-p0-sqlite-target-2.log）。覆盖 URL、文件只读、命名内存、非法参数、事务、重连、真实 HTTP 和 Artisan；未覆盖自定义 VFS 及跨平台。SQLx 显式旧驱动仍在。

LR-03 迁移影响（7d9fc5f82）：SQLite 原生分支直接构造 rusqlite 打开参数，移除仅本仓工厂调用的 SQLx 隐藏补丁 native_connection_settings。保留配置键、显式旧驱动入口及 URL 参数校验，覆盖普通、只读、命名内存和测试库入口。

Windows x64，守卫 rel-p0-1990，`cargo +1.99.0 test -p openrust-framework --test database_pool_health --test database_seeding --test database_typed_cursor_observation --locked --config profile.dev.debug=0 -- initialization sqlite_native_access query_guards_run` 5 项通过。DB_SQLITE_NATIVE_DRIVER=true，TEST_TYPED_MYSQL_URL、TEST_TYPED_POSTGRES_URL 指向独立 Docker MySQL 8.4、PostgreSQL 18，REQUIRE_MYSQL=1、REQUIRE_POSTGRES=1。三库初始化、超时、SQLite 关闭及重取、查询守卫与调用位置通过（target/tmp/rel-p0-pool-2.log）。三语内容检查通过。未覆盖 SQL Server 真机、并发换代及建库超时。

LR-03 公开契约迁移（7afbb4faf）：原生池不再构造 SQLx 的 PoolClosed、PoolTimedOut；旧 SQLx 适配器在框架边界转换。匹配 DatabaseError::Driver.source 的应用改匹配 error.original() 的 DatabaseError::Pool { reason: PoolError::Closed 或 PoolError::TimedOut, .. }。迁移连接换代重试、池健康、类型化游标和关闭后重取连接消费者；保留操作名及查询诊断。

Windows x64，守卫 rel-p0-1990，cargo +1.99.0 test -p openrust-framework --test database_sql --locked --config profile.dev.debug=0 分别过滤 mysql_socket_driver 和 mysql_typed_tls_preference，均通过。后者设置 TEST_MYSQL_TYPED_PLAIN_URL 和 REQUIRE_MYSQL_TYPED_PLAIN=1，使用临时 MariaDB 11.8.10 --skip-ssl，TCP 查询成功且强制 TLS 拒绝明文。日志 rel-p0-mysql-socket-1.log、rel-p0-mysql-tcp.log。node docs/tests/check_content.mjs 三语通过。Windows 仅覆盖非 Unix 驱动选择；LR-03 后续须在 Unix 配置 TEST_MYSQL_TYPED_SOCKET 和上述明文测试库，复跑两项确认真实套接字，当前 WSL 默认环境未找到 Cargo。

LR-03 迁移影响（24c1ee6b2）：Unix 上 MySQL/MariaDB 的 UTF-8 套接字路径且明确关闭 TLS 时，默认连接、测试建库和迁移建库改用 mysql_async；直接 TypedConnection<MySql> 使用者需迁移到框架查询或显式选择 native_driver=false。mysql_async 的 rustls_io 跳过 socket 加密，故 TLS 模式不能切换至该路径。

Windows x64 MSVC，源码 5426bb6e2cdc79bbdce35800e5bf880e5adc9cab，锁文件同下。复跑入口 `python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- python -B -X utf8 tests/release_app_smoke.py --fresh`。本轮分段：git archive 干净源码，cargo +1.99.0 build --locked --bin main --config profile.dev.debug=0 成功（8m01s，复用依赖缓存）。首次 cargo tree 输出附带分组标题导致测试误报，限定 normal 边后在原路径重新导出同 SHA、复用上述二进制，根 feature 为空。未注入 APP_BASE_PATH、密钥或驱动，复制 .env.example、创建 database/database.sqlite，key:generate 写入密钥，inspire、路由、两次 migrate（3 条记录）、缓存清理、空队列、调度通过；未知命令退出 1，首页和 /up 200，未知 API GET/POST 返回 JSON 404。日志 target/tmp/rel-p0-fresh-{1,2}.log。旧二进制模式回归通过。待最终快照整条命令复跑；不覆盖 init:full、独立发布包或其他平台，SQLx 三库仍参与编译。

Windows x64 MSVC，47dfd2b9d 加本批测试修改，默认功能、锁文件及守卫命令同下。独占临时 Docker 库，TEST_WORKER_MYSQL_URL、TEST_WORKER_POSTGRES_URL、TEST_REDIS_PORT 指向各自回环端口（会重建 jobs 和 failed_jobs）。TEST_WORKER_BACKEND 分别取 pgsql、redis、mysql，PostgreSQL 18、Redis 8、MySQL 8.4 退出码均为 0，日志依次为 target/tmp/rel-p0-worker-{9,10,11}.log。Redis 首轮短命令被控制台中断，改为无窗口捕获输出后通过，长运行进程仍验证真实 Ctrl+C。覆盖唯一任务、硬超时、重试、关停排空、内存策略、真实 main 默认和显式关闭；Redis 队列使用 SQLite 存失败记录。临时容器已清除。未证明 SQLx 已移除或跨平台 Release 通过。

Windows x64 MSVC，8ef3fef3c 加本批测试修订，锁文件同下，默认功能。执行 `python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- cargo +1.99.0 test --test queue_hard_timeout --locked --config profile.dev.debug=0` 退出 0（target/tmp/rel-p0-worker-7.log）。测试入口与 Artisan 子进程使用主程序同等栈，启动独立控制台前恢复 Ctrl+C 接收。SQLite 实测缺失模型、失败回调保留原始错误、空队列连接拒绝启动、硬超时、重试、在途任务排空、独立和托管 Worker 内存策略、默认 main 和禁用运行器通过。未覆盖 MySQL、Redis、其他平台或 Release。

Windows x64 MSVC，542a22529，锁文件与下条相同。python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- cargo +1.99.0 build --bin main --locked --config profile.dev.debug=0 默认功能链接成功（10m11s，target/tmp/rel-p0-main.log）。python -B -X utf8 tests/release_app_smoke.py target/tmp/rel-p0-1990/cargo-target/debug/main.exe 通过。隔离 APP_BASE_PATH 提供视图及语言资源，route:list --json 含 home，未知命令退出 1，SQLite 两次 migrate 后 3 条记录，migrate:status、cache:clear、空数据库队列退出及空调度成功。真实 TCP /、/up 为 200，GET 和 POST /api/unknown 为 JSON 404。预探测空目录不带资源时首页 500，不能把普通二进制当作 standalone 制品。未覆盖 Release、独立安装、任务执行、优雅关停与恢复。

Windows x64 MSVC，源码 e738c08bde74d6d328d2a7afef1b2f4fb44e9e1e，Cargo.lock SHA-256 BADC4F9F8547FC9AF31AB7EFF59BD9B1337E1F17FD5F30E230AED5A4FFE32F61。保留主线 5ef7735f2 修复，移除本地重复试验后执行 python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- cargo +1.99.0 check --locked，默认功能框架和应用均通过（36.01s，target/tmp/rel-p0-1.99.0-6.log）。SQLx 和 tokio-postgres 依赖仍有警告。本次不覆盖链接、测试目标和独立安装。

Windows x86_64-pc-windows-msvc，3a2f72492 加本地修复，非冻结快照。已安装并核实 rustc 1.99.0 (b940084d7)、cargo 1.99.0 (5f94df478)。执行 python -B -X utf8 tests/build_guard.py --workflow rel-p0-1990 -- cargo +1.99.0 check --locked，默认功能，失败，日志 target/tmp/rel-p0-1.99.0-1.log。框架 8 错误、3 警告：控制台调度 2、嵌套任务 1、foundation/console 4 均为 Send 推导，另有 image::store_as 类型布局查询超限。应用及运行时验收未通过。先处理 Artisan 分发和图片存储，再复跑。

Laravel Rust v0.3.0 框架 e67594d1f2f941b69cd873c1f20aee96cce907c7、骨架 fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2：最低 Rust 1.99。原 1.95 记录保留，不计本轮验收。

## 历史基线

Windows x86_64-pc-windows-msvc，master 907cb3f65e5e0307b9be1c1fa65fbd1ac6b18018，Cargo.lock SHA-256 BADC4F9F8547FC9AF31AB7EFF59BD9B1337E1F17FD5F30E230AED5A4FFE32F61。切换前用 tests/build_guard.py --workflow rel-p0 执行 cargo +1.95.0 check --locked --message-format short，默认功能，框架 92 错误、2 警告，日志 target/tmp/rel-p0-first.log。涉及路由参数、公开可见性、查询构造器、InsertInput 和 Send 约束等。三库原生驱动与 SQLx 仍同时存在。

最低版本声明调整后，守卫下 cargo +stable metadata --locked --format-version 1 --no-deps 确认 33 个工作区包均声明 1.99。python -B -X utf8 tests/build_guard_test.py：14 通过、9 跳过。当时尚未进行 1.99.0 实编及各平台功能组合实测。

## 2026-12-15 macOS arm64 工作区复验

从 `9e9fad624` 开始，依赖锁文件摘要与上文相同。实现修复见 `5ef7735f2`，纯格式调整见 `2402b86a3`。编译与运行使用项目内隔离源码、独占 Cargo 目录及 `tests/build_guard.py`。开发和测试配置使用 `line-tables-only` 调试信息，正式回归使用默认线程栈。

- Rust 1.99.0 通过 `cargo check --locked`、`cargo check --workspace --locked` 和 `cargo check -p openrust-framework --no-default-features --locked`。修正查询写入返回类型、路由与认证接口、命令作用域和扩展调用。图片保存及 AI 结构化对话的异步类型布局在此版本需要 130 层查询，两个包的编译递归上限设为 256。
- Rust 1.100.0 通过 `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings`。工作区之外的随附 SQLx 仍有一处弃用和两处未使用警告。
- Rust 1.100.0 定向测试去重后 93 项通过。应用骨架、缓存、控制台、路由组、入门测试和欢迎页选跑 76 项。文件锁子进程夹具由父测试启动。同步队列嵌套调用 Artisan 及 HTTP 渲染曾在默认栈溢出，已在作用域和调度边界减少按值移动的大型 Future，相关测试复验通过。
- 补跑 6 项，覆盖实际应用模板、类型化链接、Inertia 异常页、默认语言检测、缺少语言配置报错和类型化输入。真实 TCP 对照 `/api/owned/4` 和 `/api/borrow/4`，完整及选字段预验证分别验证 204、422，业务处理器断言不会收到预验证请求。
- 数据库与缓存隔离选跑 11 项，其中 3 项与上面的应用测试重复。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 覆盖缓存事务与 JSON 条件，PostgreSQL 验证两种预处理模式。SQLite 和 MySQL 另测查询构造器，MySQL 原生驱动的参数数量不匹配现映射为 `InvalidBindings`。Redis 8.12.2 实测共享值及锁所有者校验。服务端使用临时容器，未复用开发库。
- 扩展选跑 3 项，覆盖 AI 网关实时断开后的转发文本与累计音频、支付通知的事务回滚与取消恢复、Reverb 订阅长度检查。未调用付费上游。
- 独立进程实测 `/up` 和 `/` 返回 200，缺失路径返回 404。Artisan 列表、帮助、inspire 返回 0，未知命令返回 1，非法选项返回 2。默认列表不含 pail、tinker。三语站点构建、导航与 Artisan 浏览器验收见[导航账本](laravel-rust-navigation.md)。

本轮未执行全量测试套件、全部可选功能组合、Linux 64 位和 Windows 发布实机验收。锁定检查不计作跨平台发布构建，其他专项按[项目待办](../todo.md)继续。
