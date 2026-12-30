# Artisan 完整初始化验收

## 968058847 原生 Windows 完整首装与原位重装 {#rel-v01-968058847-windows-install-reinstall}

从冻结候选 `968058847b995da88062e842cf2fd66313906ec8` 的干净归档，使用 Windows x64、Rust 1.99.0、隔离 MySQL 8.4.13 和 Redis 8.12.0 执行 `install_full` 的 `installation`。守卫 `rel-v01-api` 先执行 `cargo build --locked --offline --bin main --no-default-features`，397.78 秒退出 0。再执行 `cargo test --locked --offline --manifest-path tests/acceptance/Cargo.toml --test install_full -- --exact installation --test-threads=1 --nocapture`，1 项通过、5 项未选入，1,580.38 秒退出 0。测试只在临时副本加入验收命令和路由定制标记。

完整安装计划和五条实际拒绝路径通过。首装实际发布资源、重编、迁移并启动应用。通过 HTTP 双副本会话、头像队列清理及双因素流程，实际 Redis Worker 完成自检。模拟 Cargo 不可用、迁移锁竞争及 Worker 强制退出后，原位重装成功，原环境文件、定制路由、清单和迁移文件集合保持一致。生成应用随后通过关闭默认 feature 的锁定检查。

从重装完成后的临时应用核对 44 项默认 feature。生成的 `Cargo.toml` SHA-256 为 `79889182489e3293f411a479dd7d3f543aa4ac80aeef254de01538941c067e5d`，与冻结发布投影一致。根 `Cargo.lock` 的 SHA-256 为 `1ef462d4fd246cdc3e8273878dfffe7d6fa00e939ae2974912184dd175477a9e`，安装前后及发布投影一致。原始证据为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-windows-install-reinstall.log` 和 `exact-windows-install-reinstall-locks.json`。 [冻结完整 ZIP](../extension-release-licenses.md#rel-v01-968058847-windows-full-zip) · [完整制品双副本](#rel-v01-968058847-windows-full-accounts)

## 968058847 原生 Windows 完整制品双副本认证 {#rel-v01-968058847-windows-full-accounts}

核对原生 Windows x64 完整 ZIP 与解包程序的 SHA-256，分别为 `47215561eb54143bfbe47c99303e224f3bc73e6e489b00053e20c2432773d6cd` 与 `1f80b2576ccb33d57388212818650b7eeb72a56db3f26ea3d805ca4af611b69a`。在隔离 MySQL 8.4.13 和 Redis 8.12.0 上执行 `package:discover`、`migrate`，由两个实际应用进程提供 HTTP 服务。以相互独立的 Cookie 容器核对双账号隔离、跨副本注销和登录。副本一改密返回 200，另一个旧会话在副本二返回 401，旧密码返回 422，新密码可重新登录，另一账号保持有效。

头像验过非法输入拒绝、上传和跨副本读取，删除返回 202，实际数据库 Worker 消费作业后文件消失且 HTTP 返回 404。独立 Redis Worker 也完成初始化自检作业。双因素流程验证未确认密码返回 423、错误动态口令返回 422、正确口令通过。八个恢复码唯一，成功消费后被替换，其余七个保持一致。另一会话在另一副本重用旧恢复码返回 422，仍无法访问资料。关闭双因素后恢复码列表清空。

本机探针复用 `install_full` 的 HTTP、进程及 Docker 夹具，并从完整 ZIP 直接启动冻结程序。守卫 `rel-v01-8e97c` 运行 `cargo test --locked --offline --manifest-path tests/acceptance/Cargo.toml --features delivery --test install_full -- --exact frozen_windows_full_accounts --nocapture`，定向一项通过，退出 0，用时 79.00 秒。前次探针复用同一账号触发共享登录限流，最终改用独立改密账号并保留限流。日志为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-windows-full-auth-final.log`。 [冻结完整 ZIP](../extension-release-licenses.md#rel-v01-968058847-windows-full-zip)

## 968058847 的原生 Windows 安装预检 {#rel-v01-968058847-windows-install-plan}

将 `968058847` 的 Git 归档解包到隔离的带空格路径，用冻结候选的原生 Windows x64 轻量程序启动 Artisan。`list` 与 `install:full --help` 声明完整安装及 `--dry-run`。只读计划列出 MySQL、用户网页、Webhook、数据库翻译与 Inertia 等实际完整预设项目。

预检实测拒绝非 MySQL 连接、未确认的生产迁移、缺少现有数据库配置，以及实际回环 TCP 拒连。四次均退出 1，未生成 `.env` 或 OAuth 私钥。全部 8,129 个源码文件在只读计划和四次拒绝后逐个通过 SHA-256 核对。守卫用时 35.23 秒，证据在 `target/tmp/artisan-db-sqlsrv/rc-968058847/windows-full-preflight.log`。完整首装、真实 Redis 拒连和原位重装沿用下面的安装证据；对当前完整投影运行的制品验收单独记账。 [候选轻量程序](../extension-release-licenses.md#rel-v01-968058847-windows-default-zip)

<a id="rel-v01-8e97c-windows-install"></a>

## REL-V01 候选的 Windows x64 完整安装与重装

2026-12-23 从与远程 `main` 一致的 `8e97ccf109618dffea9d497e25602836d0b75e40` 导出干净源码。在原生 Windows x64 MSVC 使用 Rust 1.99.0、锁定依赖、隔离 Docker MySQL 8.4.13 和 Redis 8。先构建关闭默认 feature 的根应用，再用守卫 `rel-v01-8e97c` 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test install_full -- --exact installation --test-threads=1 --nocapture`。Cargo 发现 6 项，本批覆盖预检和完整安装的 `installation` 通过，1 项执行、5 项未选入，守卫用时 1,439.94 秒，退出 0。

- 命令预览和五条拒绝路径通过。数据库类型冲突、生产迁移未确认、缺少 MySQL 配置，以及 MySQL／Redis 实际拒连均退出 1。清单、启动入口及已有路由保持原字节，未生成环境文件。Redis 拒连同时核对实际子进程和安装器的诊断。
- 实际 Artisan 首装完成资源发布、重编和 MySQL 迁移。HTTP、Artisan 和 Redis Worker 自检通过。生成清单的 44 个默认 feature 与当前测试中的预设逐项相符。安装前后根 `Cargo.lock` 的 SHA-256 均为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。安装后 `Cargo.toml` 的 SHA-256 为 `4bdb7ff83b9ff229884365f3844a2e4d78345f65a962083697e1836b36d05907`。
- 实际 HTTP 验证双副本会话、注册和重新登录、头像异步清理及双因素挑战。模拟缺少 Cargo 时保留环境配置和定制路由。迁移持锁时重装拒绝继续，释放后迁移成功。Redis Worker 强制退出后由新进程完成同一任务，连续调度只执行一次。原位重装成功，环境文件、定制路由、清单及迁移文件清单保持一致。生成应用关闭默认 feature 后的锁定编译通过。

实际日志为 `target/tmp/rel-v01-8e97c/installation.log`，同目录保存源码 SHA、锁文件摘要及安装结果清单。完整预设制品保留安装生成的 69 份变化文件，去除测试专用路由回调和定制标记。R7 四模块三库联验复用对应证据。[Windows x64 完整制品](../extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [Windows 四模块实测](../admin-r7-pages.md#r7-windows-module-consumers)

P0-07 在 Windows x64 使用 `e91fb9f81` 的 Rust 1.99.0 默认程序，从干净 Git 归档运行 `artisan install:full --no-interaction`。不匹配的数据库驱动、未获确认的生产迁移、缺少 MySQL 配置、缺少 Redis 配置以及 MySQL 拒连均按预期退出 1。每个用例后，81 个受检文件的 SHA-256 与基线一致，`.env` 和 OAuth 密钥均未生成。拒连用例的输出未包含夹具凭据。生产确认用例显式提供形式有效的 MySQL 与 Redis 配置，以到达确认检查。守卫 `rel-win-full-failure-e91`，日志 `target/tmp/rel-win-p0-04-e91fb9f81/full-failures-retry.log`。

P0-06／P0-07 在 Windows x64 使用 `e91fb9f81` 的 Rust 1.99.0 默认程序，经守卫 `rel-win-full-plan-e91` 执行 `artisan install:list` 和 `artisan install:full --dry-run`。默认清单的 43 个官方扩展均报告未启用。完整预览列出 48 个入口，覆盖官方清单，其中 Sanctum 由 `api` 入口装配。预览确认 MySQL 与 Redis 后端选择。命令退出 0，复核 `Cargo.toml`、`Cargo.lock`、启动入口和路由等六个文件与 Git 归档字节一致，环境文件和 OAuth 密钥均未生成。证据位于 `target/tmp/rel-win-p0-04-e91fb9f81/{full-list,full-plan,full-plan-verification}.log`。最终候选的实际安装与重编译继续按发布矩阵验收。

P0-07 在 Windows x64 用 `05a6858e4` 和 `803ba3d61` 的 Rust 1.99.0 默认独立 ZIP 验证待执行迁移和备份恢复。旧程序通过 Artisan 将隔离 SQLite 回退至前两条迁移，然后写入测试用户并备份。新程序执行 `migrate --force` 创建 `jobs`、`job_batches` 和 `failed_jobs`，迁移账本增至三条，重跑不增加记录，数据库 Worker 正常退出。恢复备份后，旧程序再次成功启动，账本恢复为两条，队列表随备份状态移除。各阶段测试用户和 `.env` 字节相同，HTTP 与 Ctrl+C 关停均通过。基线和恢复阶段使用同步队列。两个制品包含相同的迁移源码，本次覆盖已有待执行迁移及备份恢复。守卫 `rel-win-x64-schema-05a6-to-803`，证据位于 `target/tmp/rel-win-x64-803ba3d61/{verify_schema_upgrade.py,schema-upgrade.log}`。

P0-07 在 Windows x64 用 Rust 1.99.0 默认独立 ZIP 验证 `05a6858e4` 升级至 `803ba3d61` 并回退。两个快照的骨架迁移一致。守卫 `rel-win-x64-upgrade-05a6-to-803` 校验两个程序摘要，使用同一带空格的部署目录、独立工作目录和 SQLite 数据库。基线、升级、回退三轮均通过配置及路由缓存清除、迁移重跑、路由清单比较、HTTP 首页与健康检查、未知 API JSON 404、静态文件和 Ctrl+C 关停。三轮的测试用户、三条迁移记录和 `.env` 字节均与基线一致。探针及日志位于 `target/tmp/rel-win-x64-803ba3d61/{verify_upgrade.py,upgrade-rollback.log}`。涉及 Schema 变化、完整预设及最终候选的升级路径继续单独验收。

macOS 从 `3272b4d08` 导出干净源码，使用 Rust 1.99.0、MySQL 8.4.13 和独立 Redis 运行 `tests/init_full_acceptance.py`。完整预设的 43 项功能、可选包覆盖、生成源码检查及 `--no-default-features` 编译通过。单机注册登录、同机双副本共享 Redis 会话、Worker 强杀恢复、迁移互斥、调度去重和幂等重跑通过。三语安装指南均已核对按需选择、完整安装前提和自检说明。最终制品安装归 P0-07。

Windows x64 使用 `05a6858e4` 的 Rust 1.99.0 独立 Release 制品，经守卫 `rel-v01-win-x64-init-terminal` 运行 `tests/init_windows_terminal.ps1`。真实 ConPTY 验证密码输入不回显、连接失败后取消、原配置字节保持一致及未生成 API 路由。夹具退出 0，日志位于 `target/tmp/rel-win-x64-05a6858e4/init-terminal/`。

macOS 使用 Rust 1.99.0、独立 MySQL 8.4.13 和 `INIT_TEST_INTERACTIVE=1` 经 `tests/mysql_acceptance.py` 执行 `tests/init_acceptance.py`。API 首装、补装广播与 gRPC、交互重跑、迁移失败保护、选择环境均通过。`cargo run` 启动后，`/api/user` 与 `/api/admin/user` 匿名请求返回 401，认证请求返回 200。三语首页及 `/up` 通过。`tests/support/installed_sources.py` 在生成应用上通过，并用跨行条件属性、`cfg_attr` 和 `cfg!` 反例检查拒绝路径。完整预设接入共享检查，本次未重新执行 `install:full`。

macOS 在 `0d3a1648c` 后通过守卫运行根包 `init` 31 项和三语内容检查，每种语言 117 个导航章节、119 个 Markdown 文件。`python3 -B tests/init_cancel.py <默认应用可执行文件>` 通过伪终端选择 gRPC、修改应用名并在确认时取消。命令退出 1，环境文件、清单和源码与原始字节一致，无新增路由，允许应用写入取消日志。

同一 `d74cfa885` 验收完整退出 0。迁移持锁期间 `install:full` 退出 1 并报告已有迁移运行，释放锁后 `migrate --isolated=12` 成功。领取任务的 Redis Worker 被强制结束，重启后完成原任务。调度连续运行两次只写入一次执行标记。最终 `install:full` 重跑退出 0，隔离环境配置、Cargo 清单、定制路由和迁移文件列表均通过一致性检查。生成应用以 Rust 1.99.0 执行 `cargo check --locked -p openrust --no-default-features`，5 分 42 秒通过。构建、MySQL、Redis 容器与专用网络已回收。日志位于 `target/tmp/rel-v01-full-d74cfa885/`。

清理后的干净快照 `d74cfa885` 在 Docker Desktop 的 Linux x86_64 运行器用 Rust 1.99.0 通过锁定编译和五条失败预检。`install:full` 首装退出 0，实际启用预期的 43 个 feature，覆盖 28 个官方可选依赖，`Cargo.lock` 摘要与冻结快照一致。隔离 MySQL 迁移、HTTP、Artisan、Redis Worker 自检及翻译入口通过。测试继续通过双副本共享会话、跨副本任务消费、头像清理和双因素认证，随后验证构建工具缺失时配置和定制路由仍可用。迁移持锁期间 `migrate --isolated=12` 按预期退出 12。完整安装重跑、Worker 强杀恢复和关闭默认 feature 后的编译仍待本轮结果。日志位于 `target/tmp/rel-v01-full-d74cfa885/`。

在 `d74cfa885` 的 Linux x86_64 默认应用上，经守卫 `rel-v01-ext-list-d74cfa885` 核对 EXT-02。实际 `artisan install:list` 将 43 个官方扩展全部列为未启用。在隔离副本的清单中仅选中 Redis 后，同一默认二进制将 Redis 列为待重编译。两次调用均通过清单字节比较及 `.env` 未生成的检查。日志见 `target/tmp/rel-v01-full-d74cfa885/extension-list.log`。

清理后在 `d74cfa885` 复跑 `tests/build_guard_test.py`。Windows x64 的 28 项中 19 项通过、9 项按平台跳过。Docker Desktop 的 Linux x86_64 运行器中 26 项通过、2 项按平台跳过。两组均退出 0，覆盖停线停止与持锁清理。日志 `target/tmp/rel-v01-full-d74cfa885/build-guard-regression.log` 和 `build-guard-regression-linux.log`。

干净快照 `f790f5dde` 在 Docker Desktop 的 Linux x86_64 运行器使用 Rust 1.99.0 与锁定依赖通过默认应用构建、命令预览及五条失败预检。正式首装在隔离快照生成配置并启用 43 个默认 feature。重编触及 32 GB 停线，验收退出 75。构建守卫持锁清理后释放 74,783,621,120 字节，D 盘恢复至 106,631,532,544 字节。已回收本批 MySQL、Redis 和构建容器及专用网络。从干净主线 `d74cfa885` 启动重验。日志见 `target/tmp/rel-v01-full-f790f5dde/` 与 `target/tmp/rel-v01-full-d74cfa885/`。

同一 `b75e3c968` Linux 验收在迁移持锁期间复跑 `install:full`，命令退出 1 并报告迁移仍在运行。释放锁后 `migrate --isolated=12` 退出 0。Redis Worker 领取任务后由夹具强制终止，重启后成功完成原任务。连续两次 `schedule:run` 均成功，调度标记仅写入一次。最终重跑 `install:full` 退出 0，确认无待执行迁移，环境配置、Cargo 清单、定制路由和迁移文件列表保持一致。生成应用执行 `cargo check --locked -p openrust --no-default-features`，用时 8 分 44 秒，通过。整个验收进程退出 0，隔离构建、MySQL 和 Redis 容器均已回收。

干净快照 `b75e3c968` 在 Windows x64 的 Docker Desktop Linux 容器中使用 Rust 1.99.0 和锁定依赖，经守卫 `rel-v01-full-docker-b75e3c968` 及容器内守卫 `rel-v01-full-runner` 运行 `tests/init_full_acceptance.py --install-timeout 5400`。隔离 MySQL 8.4 和 Redis 8 就绪后，默认应用构建及五条预检拒绝路径通过。`install:full` 首装退出 0，生成 43 项默认 feature，完成重编译、MySQL 迁移及 HTTP、Artisan、Redis Worker 自检。后续通过双副本注册登录和会话共享、头像清理、双因素认证，以及模拟构建工具缺失后的配置和定制保留。持锁期间 `migrate --isolated=12` 返回 12。日志 `target/tmp/rel-v01-full-docker-b75e3c968/{full,init-full-commands}.log`。

`3c90b3fed` 在同一 Windows x64 快照和构建守卫目录复用默认应用、Redis 预检及安装器的 Cargo 中间产物。起始可用空间约 39.95 GB，Rust 1.99.0 锁定构建默认应用耗时 7 分 10 秒，五项拒绝路径再次通过。完整预设进入重编后仍触及 32 GB 停线，守卫退出 75，持锁清理 7,801,380,864 字节，恢复至约 39.78 GB。隔离 MySQL 与 Redis 容器已清除。连续首装尚待具备更多构建空间的 Windows x64 环境，现有条件下单靠复用中间产物无法完成。日志 `target/tmp/rel-win-full-3c90b3fed/{bootstrap,full,init-full-commands}.log`。

主线 `d8f2d9b28` 的干净快照在 Windows x64 使用 Rust 1.99.0、锁定依赖、守卫 `rel-win-full-d8f2d9b28` 及隔离 MySQL 8.4、Redis 8，运行 `tests/init_full_acceptance.py --install-timeout 5400`。命令注册、帮助、预览和五条预检拒绝路径均通过。安装器随后写入隔离应用配置并进入重编，磁盘触及 32 GB 停线，守卫退出 75，持锁清理 7,953,199,104 字节，恢复至约 39.95 GB。两个临时容器已清除。待 D 盘具备足以完成完整预设重编并保留 32 GB 阈值的空间后，从干净快照重跑首装、实际迁移及故障恢复。日志 `target/tmp/rel-win-full-d8f2d9b28/{full,init-full-commands}.log`。

主线 `882f85b8f` 的干净快照在 WSL2 x86_64 使用 Rust 1.99.0、锁定依赖和守卫 `rel-v01-clean-full` 连续通过 `tests/init_full_acceptance.py --install-timeout 5400`。构建目录位于项目内的 12 GiB tmpfs。隔离 MySQL 8.4.13 和 Redis 8 上完成完整预设首装、资源发布与重编、迁移、注册、双副本会话、Redis Worker 强制退出后的任务恢复、迁移互斥、调度去重、模拟构建失败后的定制保留及安装重跑。生成应用的 `cargo check --locked --no-default-features` 同轮通过。日志位于 `target/tmp/rel-v01-linux-tools/clean-full-882f85.log` 和 `target/tmp/full-install-3tnfRZ/init-full-commands.log`。

从主线 `41d5ecaf6` 接续，使用 WSL2、Rust 1.99.0 和守卫 `rel-v01-generated-full-rerun`，对上一轮完整预设已生成的应用执行真实 `artisan install:full --no-interaction`。在新建隔离 MySQL 8.4.13 和 Redis 8 中先完成迁移、注册和双副本访问，再执行安装重跑。安装器报告自检通过、无待执行迁移，`.env`、Cargo 清单与锁文件和路由文件的字节比较全部通过。重跑后同一会话仍可访问资料页。日志 `target/tmp/rel-v01-linux-tools/generated-full-rerun.log`。最新干净快照的一次性完整安装及故障恢复矩阵继续验收。

WSL2 在 `230670050` 的中断快照上，以 Rust 1.99.0 和锁定依赖完成分段恢复。守卫 `rel-v01-generated-full-build` 用 `cargo build --locked --offline -p openrust --bin main --jobs 2` 完成完整预设链接，耗时 8 分 55 秒。首轮运行通过迁移与重跑，网页注册返回 404。核对到中断时尚未执行资源安装，随后用真实 Artisan 执行 `install:resources --extensions=full --no-interaction`，重新构建并清理配置缓存。守卫 `rel-v01-generated-full-smoke` 用新建隔离 MySQL 8.4.13 和 Redis 8 通过空库迁移及幂等重跑、双副本注册与资料访问、独立 Redis Worker 及翻译入口。日志位于 `target/tmp/rel-v01-linux-tools/` 的 `build-generated-full.log` 和 `smoke-generated-full-resources.log`。最新干净快照的一次性完整安装与安装命令重跑继续验收。

基于 `a6d6f9ae6` 修正应用环境模板的本地公开地址。WSL2 使用真实 Artisan 在无 `.env` 的隔离快照运行 `install:init --extensions=passkeys --dry-run`。旧模板随监听地址展开为 `http://127.0.0.1:8000`，预览被拒绝。新模板使用 `localhost` 并保留端口变量，预览通过且没有生成 `.env`。三语配置指南已同步。

WSL2 在完整安装中断后，使用 Rust 1.99.0、原锁文件及守卫 `rel-v01-generated-full-check`，直接对安装器已生成的隔离应用运行 `cargo check --locked --offline -p openrust --bin main --features standalone --jobs 4`。生成清单默认启用 43 项预设，保留安装验收的 Artisan 探针。编译检查耗时 4 分 08 秒并通过。生成后的链接、实际迁移、双副本及重跑仍待验证。日志位于 `target/tmp/rel-v01-linux-tools/check-generated-full.log`。

在 `2c7d71089` 的站点构建上补验完整安装小节。Windows x64 经守卫 `rel-v01-install-origin-browser` 使用 Edge，在 `/`、`/docs/` 两个挂载路径及 375、1440 像素下访问三语安装指南，12 组均能打开 `#complete-initialization`，定位来源设置和 `install:full --dry-run` 命令。探针位于 `target/tmp/rel-v01-install-origin-docs/check-install-origin-browser.cjs`。

基于 `62bcd52b3` 补齐三语安装指南的 Passkeys 来源要求。WSL2 的实际 Artisan 预览接受 `http://localhost:8000` 和 `https://example.test`，拒绝 `http://127.0.0.1:8000`，全程未生成 `.env`。Windows x64 经构建守卫通过 VitePress 构建、4 项文档入口与版本测试，以及三语内容检查。

在 `03fc6f742` 基础上将安装超时验证纳入 `tests/build_guard_test.py`。验收命令启动实际子进程和孙进程，核对超时后保留先前输出，并验证孙进程未写入延迟标记。经构建守卫运行，Windows x64 通过 18 项、按平台跳过 9 项，WSL2 通过 25 项、按平台跳过 2 项。

基于 `230670050` 的 WSL2 完整安装在 Rust 1.99.0、锁定依赖、隔离 MySQL 8.4.13 和 Redis 8 下通过预检并进入正式重编。原夹具在 900 秒超时，构建镜像可用空间降至 0，宿主 D 盘仍有 35.46 GB。已按快照路径核对并结束遗留 Cargo 进程。夹具将完整安装时限设为可配置的 3600 秒，超时后使用构建守卫的进程树收尾并记录脱敏输出。原生 Windows x64 及 WSL2 均实测正常与超时输出，构建守卫测试通过各自适用项。首装、迁移和重跑尚待同一轮验证。日志位于 `target/tmp/rel-v01-linux-tools/init-full-run.log`。

主线 `8085bfcdc` 的干净源码在 WSL2 使用 Rust 1.99.0、锁定依赖和守卫 `rel-v01-install-default`，连续两次执行 `artisan install:init --extensions=broadcasting --no-interaction` 成功。广播为本次选定的轻量组合，SQLite 同时承载会话、缓存与队列。首轮重编应用并执行 3 个迁移，重跑报告无待执行迁移，`.env` 与 Cargo 清单的 SHA-256 均一致。真实 Artisan 迁移状态及 SQLite 只读查询确认 3 条迁移与 `users`、`sessions`、`jobs`、`cache` 表。此前省略扩展参数会选中含 Passkeys 的标准组合，在快照默认 APP_URL 上按预期拒绝。日志 `target/tmp/rel-v01-linux-tools/install-default.log`。

WSL2、Rust 1.99.0、锁定依赖，基于 `5c069e921` 使用守卫 `rel-v01-init-regression` 运行 `cargo test --locked -p openrust --test init --jobs 4`。初轮 30 项通过，停用保护用例因缺少 `sqlite3` 命令而失败。改用框架原生 SQLite 连接准备和查询隔离数据后，31 项全通过，真实 Artisan 确认扩展停用会保留自定义队列、延迟与已领取任务、可重试失败任务和未完成工作流，并保护清单和环境文件。日志 `target/tmp/rel-v01-linux-tools/init-regression-retry.log`。

## 2026-12-17 · WSL2 完整安装预检

从 `43bfd6722` 导出干净源码，WSL2 使用 Rust 1.99.0、锁定依赖、隔离 MySQL 8.4.13 和 Redis 8，经守卫 `rel-v01-init-full-preflight` 运行 `tests/init_full_acceptance.py --preflight-only`，退出码 0。真实 Artisan 验证命令注册、帮助和预览，并拒绝错误数据库驱动、未确认的生产迁移、缺失 MySQL 参数及不可达的 MySQL 和 Redis。预览和每项失败均验证应用启动入口、路由和 Cargo 清单无变更，也未生成 `.env`。Redis 预检经过安装器实际启动的 Redis feature 子进程。首次导出路径多嵌套一级，被隔离源码断言拒绝。改为 `target/tmp/<批次>/app` 后复跑通过。命令日志 `target/tmp/full-preflight-BXL9BC/init-full-commands.log`。完整安装、重编译及最终候选继续验收。

## 2026-12-17 · Windows x64 完整安装验收

干净源码交互首装于 `b3b24b799` 补验。启动二进制来自 `927d63f36`，至本快照仅变更验收文档。Windows x64、Rust 1.99.0、守卫 `rel-v01-e19` 和 pywinpty 3.0.2，原生终端完成 `artisan install:init` 的扩展选择、中文应用名、SQLite 及数据库队列和缓存配置。确认前没有环境文件，退出码为 0，生成了应用密钥及安装后二进制。只读 SQLite 查询核实 3 条迁移以及 `users`、`jobs`、`cache` 表。日志位于 `target/tmp/rel-v01-conpty/install-init-conpty.log`，最终候选制品仍待复验。

在 `927d63f36` 已安装隔离应用上补验 Windows 原生 ConPTY。使用同一 Rust 1.99.0 应用制品、构建守卫 `rel-v01-e19` 和隔离安装的 pywinpty 3.0.2，通过 `target/tmp/rel-v01-conpty/install.py` 启动真实 `artisan install:init`。输入广播扩展、中文应用名、SQLite 和数据库队列与缓存并确认。命令退出 0，环境文件保存了选项并保留原密钥，独立只读查询确认 SQLite 生成迁移和业务表。终端日志位于 `target/tmp/rel-full-735/install-init-conpty.log`。干净快照交互首装及最终制品留待发布复验。

快照 `927d63f36` 在 Windows x64 使用 Rust 1.99.0、锁定依赖、构建守卫 `rel-v01-e19`、独占 MySQL 8.4 和 Redis 8。Cargo.lock SHA256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。干净源码先构建默认 `main`，再运行 `tests/init_full_acceptance.py`，全程退出 0。覆盖 43 项完整预设重编译、空库迁移、注册登录、双副本共享会话、头像异步清理、双因素恢复码及动态口令、构建工具缺失、迁移互斥、Worker 强杀恢复、调度去重及幂等重跑。生成应用关闭默认 feature 后的 `cargo check --locked --no-default-features` 通过。命令日志位于 `target/tmp/rel-full-735/init-full-commands.log`，专用容器已停止。交互式安装、最终候选制品和其他目标平台按各自验收范围跟踪。

远端 `c3125f58e` 干净快照在 Windows x64 使用 Rust 1.99.0、锁定依赖、守卫 `rel-v01-e19` 和独占 MySQL 8.4、Redis 8，完成空库 `install:full`、扩展重编和迁移、双副本 HTTP 与认证检查、Redis Worker 及头像物理清理。首次验收到重跑阶段时仍调用默认二进制，Redis 队列配置使其在构建前提前失败。修复夹具后，在同一已安装应用和重新迁移的空库中分段验证了缺少 Cargo 时的真实构建失败、迁移互斥、Worker 恢复、调度去重和幂等重跑。配置、清单及定制路由的字节比较通过。最终快照仍需连续运行完整脚本及关闭默认功能的编译检查。命令日志位于 `target/tmp/rel-full-735/init-full-commands.log`。

基于 `19ea3ac70` 的隔离源码复核资源发布失败。框架安装 API 时生成的 Sanctum 路由同时包含公开信息端点和 `/user`，Fortify 原先仅识别两者各自独立的模板。框架生成器和 Fortify 现在共用该 Sanctum 模板。Windows x64、Rust 1.99.0、守卫 `rel-v01-e19` 执行 `cargo test --locked --config profile.dev.debug=0 -p openrust-fortify --test install`，16 项通过，包括通过 `install:resources` 升级该路由及现有源码保护测试。空库完整安装与重跑仍待复验。

干净快照 `4d36df10c` 使用 Rust 1.99.0、`--locked`、独占 MySQL 8.4 和 Redis 8 运行完整验收。Redis 预检通过，写入 Redis 配置后旧二进制执行 `config:clear` 因缺少 Redis 队列驱动而启动失败。本批在写入环境文件时生成缺失的应用密钥，并复用配置缓存清理逻辑。叠加修复后复跑，确认写入有效格式的 `APP_KEY`，选定扩展完成首次编译并进入资源发布。Fortify 随后拒绝替换其判定为已定制的 `routes` 函数，完整安装及迁移待继续验证。日志位于 `target/tmp/rel-full-735/init-full-commands.log`。

干净的 `064ac3f7d` 快照复现 Redis 预检的 Cargo 无法替换正在执行的 `main.exe`（Windows 错误 5）。Redis 预检现与安装后重编译复用 Windows 独立目标目录选择。隔离快照叠加本批两份源码后，在 Windows x64 使用 Rust 1.99.0、`--locked`、构建守卫 `rel-v01-e19`、独占 MySQL 8.4 和 Redis 8 完成默认应用构建及 `tests/init_full_acceptance.py --preflight-only`，全部预检和拒绝路径通过。完整预设安装与重跑待复验。

第二次运行沿用了中断后已注入测试命令的快照。重复注入导致 Redis 预检子进程编译报 E0428/E0252。验收脚本现于变更文件或连接服务之前拒绝这类快照。用原失败快照通过构建守卫实测退出码为 1，启动文件 SHA256 保持一致。完整安装须重新导出干净源码运行。

基于远端快照 `735aeb67d`，通过构建守卫 `rel-v01-e19` 在隔离源码用 Rust 1.99.0 执行 `cargo build --locked --config profile.dev.debug=0 -p openrust --bin main`，默认应用构建通过。用独占 MySQL 8.4 和 Redis 8 运行 `tests/init_full_acceptance.py`，命令发现、帮助、预览、非法驱动、生产确认、缺少数据库和数据库拒连检查已走过。Redis 拒连预检尚未返回时，构建守卫在可用空间 31,998,881,792 字节处停止验收并持锁清理，释放 29,530,243,072 字节。应用未生成 `.env`，完整预设尚未写入。日志为 `target/tmp/rel-full-735/init-full-commands.log` 与 `target/tmp/build-guard-events.jsonl`。专用容器已停止。下一次使用清理后的构建目录和空库，从干净快照连续复跑。


## 2026-12-16 · 官方扩展管理本地回归

基于 `f4ce53842` 叠加工作区扩展管理候选代码，macOS arm64、Rust 1.100.0。以下是本地证据，专项仍按 [EXT-01 至 EXT-10](../../todo.md#官方扩展追加安装)追踪。

- 默认构建的 `tests/init.rs` 30 项通过。对 43 个应用扩展特性核对核心命令发现、帮助、安装预览及停用预览。另验列表的清单状态、编译预检失败保留源码、清单内传递反向依赖、实际 Cargo 解析图中的跨包依赖诊断、未完成持久工作流和拒绝 `--purge`。
- SMS 在独立源码上运行 `tests/extension_management_acceptance.py --feature sms`，通过真实追加安装、重编译、停用和原位重装。核对旧二进制的待重编和仍包含状态、重复操作及 HTTP，保留现有环境文件、路由、锁文件、业务数据和迁移账本。真实数据库 Worker 在自定义队列领取验收任务，未消费与已领取时停用均退出 1 且清单未改变，任务完成后停用退出 0。
- Inertia 在同一隔离流程完成追加安装、停用及原位重装。启动真实 HTTP 进程，在启用时以版本匹配的 X-Inertia 请求取得 Welcome JSON，停用重编后同一路径返回 Blade HTML，重装后再次返回 Inertia 响应。应用配置和业务数据保持原样。
- AI Gateway 在同一隔离流程完成追加安装、停用及原位重装。实测 HTTP 健康检查、包发现和原有业务数据。AI Gateway 启用时停用 AI 会退出 1，并输出 `default → ai-gateway → ai`。应用直接引用网关包时，候选应用隔离编译失败，清单保持原样。
- gRPC、Scout 和 AI 在同一流程完成追加安装、停用和原位重装。gRPC 核对监听端口随编译状态开启与关闭、已有路由保留，Scout 与 AI 核对包发现随编译状态变化。并行合入 `918dcb312` 后，候选核心的 `init`、`startup` 和 `grpc` 默认构建合计 58 项通过，包含故意注入 gRPC 候选编译错误后校验清单及路由字节未改变。
- 将 gRPC 的安装命令纳入核心扩展注册器后，`cargo test --locked --features grpc --test init --test grpc --test startup` 63 项通过。另有 1 个由父测试启动的 gRPC 子进程夹具带 `#[ignore]`。真实协议回归覆盖客户端状态码、双端口释放、命名客户端和双向 TLS。见 `target/tmp/extension-core-latest/core.log`。
- 补分生产目标和全目标预检后，同一命令 64 项通过。新增回归复现开发依赖补开所需特性导致全目标检查通过的情况，停用在独立生产目标检查失败时保留原清单。见 `target/tmp/extension-core-latest/core-final.log`。该调整前，`918dcb312` 上的 gRPC 与 SMS 安装往返也已复验。SMS 的任务 ID 1 在等待和已领取阶段均被保护，重装后空队列 Worker 未重复执行。见 `target/tmp/extension-management-current/extension-management-sms.log`。
- 全量逐特性夹具首个通过项为 Activitylog，使用分开的生产目标与全目标预检，完成追加安装、实际 HTTP 与包发现、停用和原位重装，并逐字比较应用定制、配置、资源与迁移文件，核对业务行和迁移账本。见 `target/tmp/extension-core-latest/extension-management-activitylog.log`。
- gRPC 写入失败对照在独立源码中将引导目录设为只读。实际安装命令预检成功，在应用引导文件写入失败后恢复此前写入的路由，清单、模块和引导文件保持原字节。见 `target/tmp/extension-core-latest/grpc-write-failure.log`。
- Redis 8 独占实例运行 `tests/extension_queue_redis.py`。非默认队列中的未消费记录、延迟记录和已保留记录均阻止停用。分别检查任务键未变，清空夹具中的任务后进入隔离编译预检，通知令牌仍在。数据库失败重试行由另一个隔离 SQLite 测试验证。
- 使用项目 MySQL、PostgreSQL 隔离夹具和实际 Artisan 分别复测 MySQL 8.4.13、PostgreSQL 18.7。创建默认迁移表后，待消费、未来延迟和已领取的自定义队列任务均阻止停用。队列行 ID、领取时间、可用时间及原清单保持不变。各自排空后进入 Cargo 预检。脚本与结果见 `target/tmp/extension-sql-guard/check.py`、`verified.log`。
- 实际 Artisan 另外验证了显式选入 Beanstalkd 或未配置的队列连接均会拒绝停用，应用清单保持原样。见 `target/tmp/extension-core-latest/unsupported-queue.log`。
- 最新主分支候选还运行了 SMS 公开接口的独立 Worker 业务夹具。在 Redis 不可用的条件下，SQLite 队列和文件缓存完成四种投递配置，覆盖领取与强杀后的恢复、结果不明时拒绝重发，以及人工重放保护。仅使用本地模拟供应商。见 `target/tmp/extension-sms-business/results.log`。
- 三语文档命令门禁、章节内容及站点构建通过。未验证 Redis 集群全节点或其他无法完整核对的队列驱动，所选后端无法确认时停用失败。多机停机由部署方执行并明确确认。

日志位于 `target/tmp/lr01-extension-draft/`，包括 `ext-redis-scan.log`、`more-extensions-results.log` 及各特性的 `extension-management-<扩展>.log`。并行合入后的核心与文档见 `target/tmp/extension-management-current/final-core.log` 和 `docs-final.log`。

隔离 MySQL 8.4.13 与 Redis 8 的首次重跑发现迁移竞争夹具只持锁 180 秒，慢构建期间锁过期。夹具调整为覆盖命令的 900 秒超时后，从空库全程复验通过。核对 43 个默认特性、单机注册登录、双副本共享会话、头像任务、动态口令、Redis Worker 强杀恢复、迁移互斥、调度去重、幂等重跑及关闭全部默认特性的构建。应用环境文件、定制路由、清单和迁移文件均通过比对。见 `target/tmp/extension-init-full/preflight.log`、`first-commands.log` 和 `full-rerun.log`。

`install:init` 在 Rust 1.99.0 与隔离 MySQL 8.4.13 上通过。安装默认 API 骨架时保留 API 首页，追加受 Sanctum 保护的当前用户路由。验收覆盖非交互初装、重跑、实际终端交互、独立环境文件、匿名拒绝及 Bearer 令牌成功访问。采用当前 `ApiResult` 响应字段验证用户 ID，应用密钥和迁移文件在重跑中保持不变。见 `target/tmp/extension-init-interactive-retry/final-results.log`、`api-stock-regression-final.log`。

以 `2b123d660` 为基线的最新隔离候选通过默认构建下 `cargo test --locked --test grpc --test init --test startup` 的 59 项测试，包含 gRPC 写入失败回滚、生产目标依赖检查和初始化后的默认 API 接线。全工作区严格 Clippy 和格式检查通过。见 `target/tmp/extension-final-matrix/current-release-check.log`、`current-workspace-clippy.log`。三语内容门禁与站点构建见 `target/tmp/extension-management-current/docs-delivery-final.log`。

主分支合入请求读取与创查修正后，以 `7cc966113` 加本批扩展管理源码重新取隔离快照。默认构建的 `grpc`、`init` 和 `startup` 再次通过 59 项，`cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 均退出 0。见 `target/tmp/extension-delivery-tip/verify-tip.log`。

三语文档重新构建后，逐页核对 Artisan 和扩展管理页面中的安装清单、停用预览、离线确认及具名队列连接参数，共 6 个生成页面。命令退出 0。见 `target/tmp/extension-final-docs/vitepress.log`。

同一候选的 AI Gateway 安装往返通过。启用网关时拒绝停用 AI。将 AI 加入显式默认特性后，停用并重新编译网关只移除网关包，AI 继续出现在安装状态和包发现中。应用直接引用网关包时仍能拒绝停用，移除对照引用后可重装并启动。见 `target/tmp/extension-final-matrix/extension-management-ai-gateway.log`。

同一候选的 Inertia 安装往返也通过。三次实际首页请求分别验证 Inertia JSON、Blade HTML、恢复后的 Inertia JSON。旧二进制状态、定制文件、SQLite 业务数据和迁移账本均通过比对。见 `target/tmp/extension-final-matrix/extension-management-inertia.log`。

同一候选的 AVIF 和 Bedrock 安装往返通过，含实际预检、重编译、停用与重装，期间保留原配置、定制文件及业务数据。Bedrock 运行验收使用本地应用入口，无 AWS 凭据或供应商调用。见 `target/tmp/extension-final-matrix/extension-management-avif.log` 和 `extension-management-bedrock.log`。

首轮余项在 DynamoDB 重装的最后一次构建达到 32 GB 磁盘停线，守卫退出 75 并保留验收日志。已确认清单恢复到原字节，随后用两个独立目录分别继续各自的特性集。DynamoDB 从首次安装重跑，见 `target/tmp/extension-final-matrix/dynamodb-before-storage-stop.log` 和 `remaining-resumed.log`。另一组使用 `4e2ec6ef5` 的快照，见 `target/tmp/extension-matrix-b/remaining.log`。只有完整安装、停用和重装的通过记录才进入下表。

逐特性回归使用独立 Cargo 验收目标 `extension_management`。工作流、隔离源码和特性选择见[官方扩展生命周期](../../../../tests/README.md#官方扩展生命周期)。默认使用临时 SQLite 和本地服务。

### 逐特性安装、停用与重装

下表记录迁移前的 macOS arm64、Rust 1.100.0 实测。当时逐项在构建守卫提供的隔离源码中执行旧 Python 验收入口。通过项的脚本退出码为 0，完成追加安装、真实应用启动与 HTTP、停用重编、原位重装和保留数据检查。带包发现声明的扩展另核对 Provider 所属包。各目录位于 `target/tmp/`，每项明细文件名为 `extension-management-<特性>.log`。

| 特性 | 结果 | 源码基线 | 日志目录 |
| --- | --- | --- | --- |
| `activitylog` | 通过 | `918dcb312` | `extension-core-latest` |
| `ai` | 通过 | `f4ce53842` | `lr01-extension-draft` |
| `ai-gateway` | 通过 | `2b123d660` | `extension-final-matrix` |
| `avif` | 通过 | `2b123d660` | `extension-final-matrix` |
| `bedrock` | 通过 | `2b123d660` | `extension-final-matrix` |
| `cashier` | 通过 | `2b123d660` | `extension-final-matrix` |
| `chat` | 通过 | `2b123d660` | `extension-final-matrix` |
| `content-moderation` | 通过 | `2b123d660` | `extension-final-matrix` |
| `dynamodb` | 通过 | `2b123d660` | `extension-final-matrix` |
| `evm-wallet-vanity` | 通过 | `2b123d660` | `extension-final-matrix` |
| `fortify` | 通过 | `2b123d660` | `extension-final-matrix` |
| `grpc` | 通过 | `918dcb312` | `extension-management-current` |
| `horizon` | 通过 | `2b123d660` | `extension-final-matrix` |
| `image` | 通过 | `2b123d660` | `extension-final-matrix` |
| `inertia` | 通过 | `2b123d660` | `extension-final-matrix` |
| `localization-database` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `minijinja` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `new-relic` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `oidc` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `opentelemetry` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `pail` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `passport` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `pay` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `pennant` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `pulse` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `redis` | 通过 | `2b123d660` | `extension-final-matrix` |
| `reverb` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `s3` | 通过 | `2b123d660` | `extension-final-matrix` |
| `sanctum` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `scout` | 通过 | `f4ce53842` | `lr01-extension-draft` |
| `search` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `ses` | 通过 | `2b123d660` | `extension-final-matrix` |
| `sesv2` | 通过 | `2b123d660` | `extension-final-matrix` |
| `settings` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `sms` | 通过 | `918dcb312` | `extension-management-current` |
| `socialite` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `sqs` | 通过 | `2b123d660` | `extension-final-matrix` |
| `telescope` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `tinker` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `translate` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `web3` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `webhook-client` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |
| `webhook-server` | 通过 | `4e2ec6ef5` | `extension-matrix-b` |

### EXT-01 至 EXT-10 验收结果

以根 `Cargo.toml` 的官方特性清单核对上表，43 项全部通过。磁盘停线后的重跑日志为 `extension-final-matrix/aws-delivery.log` 和 `extension-matrix-b/delivery.log`，两个批次都退出 0。源码、现有数据和配置由各夹具在成功前后逐项核对。

| 编号 | 已完成的验收 |
| --- | --- |
| EXT-01 | 框架核心统一注册 43 组安装和停用命令及 `install:list`，默认构建即能在 Artisan 发现管理入口。 |
| EXT-02 | 用新旧二进制验证追加和停用两个方向的过渡状态，以及重编后的实际运行状态。 |
| EXT-03／EXT-04 | 真实追加安装只调整目标和必要依赖，预览保持文件与数据不变，非交互操作、重复执行和拒绝 `--purge` 均通过。 |
| EXT-05 | 直接和传递反向依赖拒绝停用。AI Gateway 阻止停用 AI。显式启用的共享依赖在停用后仍可用。 |
| EXT-06 | 分别执行普通构建和全目标的隔离编译预检，业务引用冲突、候选编译失败与 gRPC 写入故障均保留原文件。 |
| EXT-07 | 真实 Worker、数据库队列和单实例 Redis 复验未消费、延迟、已领取和失败重试保护。部署方确认 Worker 与生产者已停止。无法确认队列状态的驱动按失败处理。 |
| EXT-08／EXT-09 | 43 项逐个验证停用重编和原位重装。真实 HTTP 和适用的包发现、Worker 及协议入口通过，保留自定义文件、配置和数据。 |
| EXT-10 | 交互式 `install:init`、完整 `install:full`、重跑、单机与双副本回归通过，三语文档及工作区严格检查通过。 |

第三方付费服务未发起实际请求。Redis 集群全节点检查与无法核对的队列驱动按保守拒绝处理。Linux、Windows 的最终发布场景继续按 REL-V01 验收。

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

## 2026-12-21 · Cargo 安装验收

[完整安装测试](../../../../tests/acceptance/tests/install_full.rs)和[复跑说明](../../../../tests/README.md)接替历史 Python 命令。原 `--preflight-only` 对应 `preflight`，原 `--install-timeout` 对应 `TEST_INSTALL_FULL_TIMEOUT`。第 93 批的 Admin 安装验收复用 [Rust 动态口令夹具](../../../../tests/support/otp.rs)。

macOS arm64、Rust 1.99.0、锁定依赖。旧入口基于 `316f6a2ce` 通过独立预检和完整流程。Rust 基于 `ca3c8fa65` 加本批改动，分别运行预检与完整安装。在不同空库与 Redis 实例上验证 44 项预设（含 Admin）、所有可选包依赖覆盖、应用条件编译检查、错误连接与生产拒绝保护。预检区分 Redis 子命令返回的连接错误和外层 Cargo 启动失败。用实际 `./artisan` 安装，重编后验证翻译、注册、跨进程登录与退出、共享会话、文件上传与异步清理、跨副本双因素验证、队列消费、迁移锁竞争退出 12、Worker 强杀重领和调度去重。缺少 Cargo 时中断，恢复后重跑保留应用定制、配置、清单和迁移，最后检查关闭默认功能。超时测试验证进程树退出且标准输出可读。未复验 Windows Job、Linux 或真实外部付费服务。
