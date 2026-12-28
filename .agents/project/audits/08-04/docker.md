# Docker 开发与部署

## 968058847 的四后端 Worker 竞争 {#rel-v01-968058847-worker-contention}

使用 `968058847` 的 Linux x86_64 实际 Release 制品。在同一 Docker 主机用两个独立 Worker 容器分别访问隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 和 Redis 8.12.0。每组投递一条真实作业，均只有一次成功执行和一次尝试，队列最终清空。SQLite 和 Redis 的两个容器先到同一起跑点，再同时领取。MySQL 与 PostgreSQL 用持有行锁的夹具暂缓已领取的作业，另一个 Worker 在锁释放前退出，释放后由原 Worker 消费。首轮 Windows Compose 附着命令在容器退出后仍存活，复验改用 Docker 容器状态和退出码证实进程退出。

同批复验 SQLite、MySQL 与 PostgreSQL 的迁移和真实 HTTP，以及完整预设 Redis Worker 关停恢复，全部退出 0，隔离容器已回收。MySQL、PostgreSQL、SQLite、Redis 四轮分别耗时 69.47、71.02、25.56、99.56 秒。日志位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `linux-worker-compete-two-databases.log`、`linux-sqlite-worker-compete.log` 和 `linux-redis-worker-compete.log`。独立物理主机及托管 SQS 按目标环境继续验收。

## 968058847 Linux x86_64 完整候选 {#rel-v01-968058847-linux-full}

守卫恢复后复核了冻结归档包含的 8,129 个文件共 147,289,363 字节。完整镜像用同一候选和 69 项安装投影，在 Rust 1.99.0 下以 `--locked`、`standalone` 构建，1,370.45 秒退出 0。OCI 索引 SHA-256 为 `534146df63da8fc29367ec390d4accb285d4cda2150a9f487412d664d40a0a32`，`/app/main` SHA-256 为 `d291aa4b10d55a2176fcf1941a2bcc205ab4892f40a268d99b2f35c2c97ab526`。镜像中的 Pulse 看板脚本与冻结源码逐字节相同，轻量程序保留可选扩展的默认关闭行为。

隔离 Compose 在 MySQL 8.4.13 与 Redis 8.12.0 上通过 94 条迁移与幂等重跑、包发现、Passport 密钥、Artisan 安装配置验证、真实 HTTP、独立与常驻 Worker、SIGTERM 和重启。代理由 502 恢复至 200，容器重建保留业务数据和迁移账本。实际 Reverb 制品通过三个监听器的 Redis 集群、故障隔离和三类过期结果复验。 [Reverb 实测](../08-02/README.md#rel-v01-968058847-reverb)

核对 11 份镜像内声明、106 个 Debian 二进制包的版权、75 个对应源码版本及 241 个源文件映射。完整许可包 1,681 个条目、831 个普通依赖和八份 MPL 源码均通过，SHA-256 为 `7b569b24cac3babe62fdcc91dab728dad397859136847cccb86f721dd1d58112`。原始记录位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `source-after-disk-stop.log`、`linux-full-release.log`、`linux-full.metadata.json`、`linux-full-runtime.log`、`linux-full-pulse-asset.log`、`linux-reverb-recovery.log`、`linux-full-license.log` 及对应摘要。 [同候选轻量制品](#rel-v01-968058847-linux-default)

## 968058847 Linux x86_64 轻量候选 {#rel-v01-968058847-linux-default}

冻结源码 `968058847b995da88062e842cf2fd66313906ec8` 经守卫 `rel-v01-linux` 使用仓内 Dockerfile、Rust 1.99.0、`--locked` 和 `standalone` 构建，790.94 秒退出 0。镜像标签和 Buildx 证明中的版本与源码一致。OCI 索引 SHA-256 为 `8bf8a28d19025e6656d224c17a2afce83190bfa58ff6b9c30d347592374c4d54`，`/app/main` SHA-256 为 `980fbf78d8bd4956668d5a4a59e601e9763cf939a543e51f457ae28a6b84cb0e`。运行层实测 `linux/amd64`、UID 10001、SIGTERM、无 Rust 工具链，随附三份许可与声明逐字节相符。

SQLite 独立容器及 PostgreSQL 18.7、MySQL 8.4.13 的 Compose 均通过三条迁移及幂等重跑、实际 HTTP、Artisan、缓存、独立与常驻 Worker、SIGTERM 和恢复。SQLite 通过两次正常关停，PostgreSQL 在有数据库锁的运行作业中收到 SIGTERM，释放锁后由原 Worker 完成作业。两个 Compose 后端均通过代理 502 恢复至 200，未知 API 的 GET 与 POST 返回 404。

Debian 运行层的 106 个二进制包和版权逐项与随附材料相符，匹配 75 个源码版本。已缓存的 241 个对应源码文件逐份通过大小和 SHA-256 校验。轻量许可包包含 987 项归档内容、440 个普通依赖和 4 份 MPL 对应源码，SHA-256 为 `4caf80ba93219081ca9e752d0d45e72323f962c98852bfe1effb1c92125e9d6a`。原始记录在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `linux-default-release.log`、`linux-default-runtime.log`、`linux-default.metadata.json`、`debian-input-preflight.log` 和 `SHA256SUMS.linux-licenses`。

## fa485da85 Linux x86_64 轻量与完整候选 {#rel-v01-fa485da85-linux}

冻结候选 `fa485da8519744adf507c3b5217795a43a602a3a` 的 8,129 个源码文件与归档逐项核对。完整构建另复用 69 个已验安装结果与 44 项显式默认 feature。Docker Desktop 的 Linux x86_64 构建使用 Rust 1.99.0、锁定依赖和 `standalone`。显式设置候选版本并用 `BUILDX_GIT_INFO=0` 禁止采集上层工作树的 Git 信息。32 GB 停线恢复后顺序执行，轻量 572.64 秒、完整 1,424.53 秒，均退出 0。

| 预设 | OCI 索引 SHA-256 | `/app/main` SHA-256 |
| --- | --- | --- |
| 轻量 | `676ab69c6a78f858ac844e59bcf93f4c6075cb31bce1b96edfb2b8b6619f517a` | `0a7a0123c7e3e1587e01d42ff3b6c29dc3da22888146812e5bcc4fad6465d2b9` |
| 完整 | `bae813b150343cdae06ccc99317332f7ad49598dc9f9bf2d97dcfe9333a427ed` | `b23174a83465563fe37c5839557eb57b02d5692d67292bc48eba438076c1a` |

- 轻量完成 SQLite 独立容器及两个 Compose 后端（PostgreSQL 18.7 与 MySQL 8.4.13）的三条迁移和空重跑，覆盖实际 HTTP、Artisan、文件缓存、独立与常驻 Worker、SIGTERM 和重启恢复。
- 完整通过 94 条 MySQL 迁移与空重跑、Artisan 包发现、Passport 密钥、HTTP 与注册页、Redis 8.12.0 独立及常驻 Worker、代理 502 至 200 恢复，以及保留迁移与业务数据的容器重建。同一完整镜像的三个 Reverb 进程复验 Redis 延迟确认、超时后无残留成员、同连接重试、真实发布与用户终止，均退出 0。 [Redis 开发回归](../08-02/README.md#redis-configured-timeout)
- 从完整镜像取出 `/app/main`，以同一冻结候选的 Rust 消费者通过 Reverb 生命周期与三节点集群。两项守卫分别在 42.82、51.51 秒退出 0。另从完整镜像 `16b3311bd` 升级至当前候选并切回，确认 94 条迁移、既有数据及 Redis 作业保留。 [升级与回滚](../rel-v01-distribution.md#rel-v01-fa485da85-rollback)
- 两个实际运行镜像均核对 `linux/amd64`、UID 10001、SIGTERM、无 Rust 工具链，以及 106 个 Debian 运行包的版权和 75 个对应源码版本。轻量和完整许可包分别核对 440／831 个普通依赖和 4／8 份 MPL 对应源码，SHA-256 分别为 `0a70f8d27bfff5423ebb576e7814b975d3b85b37d42fefe2077d831deac32b4b`、`7dd707418eab7d67b0ba2b33662031493b557673d379b50a7efb8cc744cba959`。

与旧轻量镜像和已验修复的完整开发镜像分别比较，运行配置、Debian 包清单及 `/app` 布局一致，两份新程序分别以各自的摘要验收。原始证据位于 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/` 的 `linux-{default,full}-release-resume.log`、`linux-runtime-reuse.json`、`linux-{default,full}-runtime.log`、OCI 元数据与许可摘要。原生 Linux 主机及正式部署权限继续按发布矩阵验收。

## 16b3311bd Linux x86_64 轻量与完整候选 {#rel-v01-16b3311bd-linux}

冻结源码为 `16b3311bd211037020c4fd1ffbbf6c87b1531d33`。轻量构建目录的 8,128 个文件与 Git 归档相同。完整构建的 8,117 个源码文件与归档匹配，另核对 69 个已实际安装的生成文件和 44 个默认 feature。两套均沿用冻结的 `Cargo.lock`，使用 Docker Desktop Linux 29.10.1、Rust 1.99.0、Bookworm 构建和运行基础镜像。 [安装来源](../00-03/init-full.md#rel-v01-8e97c-windows-install) · [候选锁文件](../rel-v01-msrv.md#rel-v01-16b3311bd-workspace)

Buildx 首次导出从归档所在的上层工作树读取了 Git 版本。复验先核对归档文件并显式写入候选版本，再用 `BUILDX_GIT_INFO=0` 和 `BUILDX_GIT_LABELS=0` 重新导出。构建证明保留显式候选版本，运行层和运行配置逐项与初次制品相同。实际编译和验收经 `rel-v01-linux` 守卫串行执行。 [Buildx 的 Git 来源配置](https://docs.docker.com/build/building/variables/#buildx_git_info)

轻量镜像的最终 OCI 索引为 `sha256:3d87fa80e9141e320b0ad43134a7ef1cbfaa6bc2754a01c1c57c2b60f2c6230c`，`/app/main` 的 SHA-256 为 `289d6cc5cf032b7a0db1150dbb802447f655728999563f07c0bb794d927c7b9a`。SQLite 独立容器和 PostgreSQL 18.7、MySQL 8.4.13 的 Compose 部署复验了迁移重跑、配置和路由缓存、真实 HTTP、独立和常驻 Worker、SIGTERM 及重启。PostgreSQL 对仍在处理的队列作业发出 SIGTERM，释放数据库锁后由原 Worker 完成作业。三份许可文件与冻结源码和构建工具链逐字节相同。

完整镜像的最终 OCI 索引为 `sha256:c82481467fe9634058bfe4b131c2cc8fd45248bfd9fef823e6b01d39c02de6e4`，`/app/main` 的 SHA-256 为 `219ba1a896c966ae9a3939c523208e314023c07ee0604eddf383757bf7bbdf4a`。初次部署的夹具沿用了较早的 91 条迁移预期，复验使用上一轮已验证的 94 条迁移和三个具名 Webhook 迁移断言。实际通过 MySQL 8.4.13 迁移与重跑、Artisan 包发现和密钥生成、Redis 8.12.0 独立和常驻 Worker、实际 HTTP 和注册页、SIGTERM 排空、代理 502 至 200 的恢复，以及保留数据的容器重建。十一份许可与声明逐字节相同。

两套均核对 `linux/amd64`、UID 10001、SIGTERM、无 Rust 工具链以及 106 个 Debian 二进制包与 75 个对应源码版本。记录位于 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/` 的 `linux-context-verification.log`、`linux-{default,full}-reexport.log`、`linux-{default,full}-runtime-comparison.log` 和最终 OCI 元数据。原生 Linux 主机与正式部署配置继续在发布矩阵验收。

<a id="rel-v01-5af36abe7-linux-full"></a>

## 5af36abe7 Linux x86_64 完整镜像与 Compose

在冻结提交 `5af36abe76733f0b9448770d2e0fbc41e2f03be9` 的 Git 归档中复用 `8e97ccf10` 已经实际安装并验收的 69 项产出。核对两提交之间与产出的交集只有 `Cargo.toml`，只合入已验安装器生成的默认 feature 行，保留冻结源码的其余清单和锁文件。生成清单包含 44 个默认 feature，SHA-256 为 `79889182489e3293f411a479dd7d3f543aa4ac80aeef254de01538941c067e5d`。 [完整安装](../00-03/init-full.md#rel-v01-8e97c-windows-install)

经守卫 `rel-v01-linux` 使用 Docker Desktop 与项目 Dockerfile 构建 `linux/amd64`，Rust 1.99.0 使用锁定依赖及 `standalone`。构建守卫计时 1867.45 秒，正常退出。OCI 索引为 `sha256:2c2a7bf39b6479e0c46643fe6c615825ea9fb919c5f00f4de9ddaff41e06d53a`，`/app/main` SHA-256 为 `0c71bad58fff3534db2027f038507c57eb8382e96fbaa5ea1df5c990fdaa725a`。实际运行层通过 `x86_64`、UID 10001、SIGTERM、无 Rust 工具链和 11 份许可与声明的逐字节核对。

五服务 Compose 使用隔离 MySQL 8.4.13 和 Redis 8.12.0。实际 Artisan 验证包发现、Passport 密钥、生效配置和 94 条迁移，包含 Webhook 终态重放来源、发布副本审计及投递查询键三条新增迁移。重复迁移后账本及批次一致。独立与常驻 Redis Worker 消费实际作业，HTTP 通过首页、健康、静态文件、JSON 404 与 Fortify 注册页。SIGTERM、代理 502 后恢复 200、停机期间作业接续，以及保留存储和迁移账本的容器重建均通过。部署探针 80.55 秒正常退出，容器及网络按本轮项目名回收。

源码投影、OCI 元数据和执行日志位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `full-projection.json`、`linux-full.metadata.json` 和 `linux-full.log`。 [完整镜像的匹配许可](../rel-v01-distribution.md#rel-v01-5af36abe7-linux-full-license)

<a id="rel-v01-5af36abe7-linux-default"></a>

## 5af36abe7 Linux x86_64 轻量镜像与 Compose

从 `5af36abe76733f0b9448770d2e0fbc41e2f03be9` 的隔离源码，经守卫 `rel-v01-linux` 使用原 Dockerfile 执行 `docker buildx build --load --platform linux/amd64`。Docker Desktop 的 Linux 引擎为 29.10.1，构建使用 Rust 1.99.0、锁定依赖及 `standalone`，559.70 秒退出 0。Rust Bookworm 与 Debian Bookworm Slim 的基础镜像摘要与此前轻量候选一致。

本机 OCI 索引为 `sha256:20c276d5541e2e59c3cafe4111ef49f803b8d593bbb58f9e5c579964fb3cf61b`，`/app/main` 的 SHA-256 为 `ca5cbe9bc76f8ef89c7e2e86912c43bfd42e2c09e723da8b6aa3909616afd545`。运行层实测为 x86_64、UID 10001、SIGTERM 和无 Rust 工具链，三份发行许可和声明与构建输入逐字节一致。

- SQLite 独立容器通过三条迁移、空重跑、独立 Worker 的真实作业、文件缓存、HTTP 和两次 SIGTERM 关停。
- PostgreSQL 18.7、MySQL 8.4.13 分别与 Redis 8.12.0 经五服务 Compose 部署通过。三条迁移在重跑后保持原批次，验证独立及常驻 Worker、真实作业、配置与路由缓存、HTTP 200 和 JSON 404。代理在后端关停后实际返回 502，重启恢复 200。PostgreSQL 另验证持锁的在途作业在 SIGTERM 后完成并正常退出。

两个 Compose 夹具均按各自项目名清理。原始日志、探针和镜像元数据位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/`。完整安装及目标生产主机按各自候选范围记录。

## c0f3ffe41 Linux x86_64 轻量镜像与 Compose {#rel-v01-c0f3ffe41-linux-default}

从 `c0f3ffe41a51f23111d307c2f3e6b73cc9910adc` 的冻结源码，经 Windows Docker Desktop Linux 引擎 29.10.1、Compose 5.8.1、Buildx 0.39.0 使用项目 Dockerfile 构建 `linux/amd64` 轻量镜像。Rust 1.99.0 按根锁文件构建 `standalone` Release。Rust Bookworm 与 Debian Bookworm Slim 基础镜像摘要沿用已验版本。首次运行在 32 GB 停线后由守卫停止，持锁回收完成后复用 Docker 缓存重跑，构建 649.89 秒退出 0。

本机 OCI 索引为 `sha256:8e8e2cab877e3468e07aebc1ef3f10402bde56936eaf3908788b2f0fd2ba84ef`，`/app/main` 的 SHA-256 为 `34a6e8766a35138af8005e8c125405767c4caaa58bc962f8b36e74e469a84d8e`。核对实际 x86_64、UID 10001、SIGTERM 配置、运行层工具链状态及三份发行许可原件。

SQLite 独立容器、PostgreSQL 18.7 和 MySQL 8.4.13 的 Compose 均通过三条迁移、幂等重跑及无待执行项、Artisan、真实 HTTP、独立与常驻 Worker、SIGTERM 和启动恢复。Compose 使用隔离 Redis 8.12.0 核对代理暂时返回 502、后续恢复 200。PostgreSQL 的在途任务完成后应用才退出。测试容器已回收。运行日志为 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/linux-default-{build,retry}.log`。完整镜像和生产部署按原证据与外部条件跟踪。 [当前镜像许可](../rel-v01-distribution.md#rel-v01-c0f3ffe41-linux-licenses)

<a id="rel-v01-p0-09-linux-default"></a>

## REL-V01 Linux x86_64 默认镜像与 Compose

2026-12-24 从主线 Git 归档固定源码 `2063985449eebc660b84011acf166208ba6279b0`。Cargo.lock SHA-256 为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。Windows Docker Desktop 的 Linux 引擎 29.10.1、Compose 5.8.1 与 Buildx 0.39.0 使用原仓库 Dockerfile 构建 `linux/amd64`。构建阶段为 Rust 与 Cargo 1.99.0，执行 `cargo build --locked --release --jobs 4 --bin main --target x86_64-unknown-linux-gnu --features standalone`。Rust Bookworm 基础镜像摘要为 `sha256:114c7a4425406451c2866b6aafe69fe29b1b298832db1277d411ac73c82d04d6`，Debian Bookworm Slim 为 `sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e`。

本地镜像 `openrust-rel-v01-local:206398544` 的索引摘要为 `sha256:0cd0bd9b122313572714ad246ae6fe75b7abe54022caf4c8fbc8dcd081a03269`，`/app/main` 的 SHA-256 为 `94bfa8bc80f505f6e684b6e9d2df1f33c9011350fc766f905862de756961551a`。镜像默认以 `10001:10001` 运行，入口为 `/app/main`，停止信号为 SIGTERM，运行层没有 Rust 工具链。三份许可和声明文件均与源码或实际构建工具链逐字节一致。

- **SQLite 独立容器**。通过三项迁移、幂等重跑及账本一致性，Artisan 配置与路由缓存，数据库队列独立 Worker 的实际缓存删除，以及常驻 Worker 重启后消费待处理任务。首页与 `/up` 返回 200，未知 API 的 GET、POST 返回结构化 JSON 404。另验文件缓存与数据库队列的暂停、恢复和清理。两次 SIGTERM 均退出 0，迁移账本保留，队列无剩余任务与失败记录。
- **PostgreSQL 18.7 和 MySQL 8.4.13 的 Compose 部署**。两轮均使用同一 Git 归档的 Compose 和 Nginx 配置。应用、Nginx、PostgreSQL、MySQL、Redis 8.12.0 均达到 `healthy`，Redis 返回 `PONG`。应用和代理分别验证首页、`/up`、静态字节和未知 API GET、POST JSON 404。每个活动数据库通过三项迁移及重跑、Artisan 配置与路由缓存、路由表和独立 Worker。通过真实 `cache:forget` 的数据库副作用验证 Worker。停止应用时 Nginx 转为 `unhealthy`，代理请求返回 502。应用重启后代理恢复 200，常驻 Worker 消费关停期间入队的任务，两次停止均退出 0。迁移账本、挂载存储标记及零失败任务状态保留。
- **在途关停**。在 PostgreSQL 事务中锁住真实缓存行，观察常驻 Worker 领取任务后发送 SIGTERM。确认应用仍在运行且目标行仍存在，提交事务释放锁后再观察 Worker 完成缓存删除、应用退出 0。重启后另验待处理任务及 HTTP 恢复。

构建守卫 `rel-v01-linux` 调用 `docker buildx build --platform linux/amd64 --pull=false --load -f docker/Dockerfile`，指定本地候选标签与 OCI 源码 SHA。使用 `pwsh -NoProfile -File target/tmp/rel-v01-linux/run-deployment.ps1 -Preset default` 复验，四个阶段均退出 0。日志在 `target/tmp/rel-v01-linux/{toolchain,build-default,verify-default-all}.log`。首轮夹具以明文缓存键探测删除，已改为正式存储格式后全量重跑。数据库及 Redis 使用临时存储，应用端口只绑定回环地址，已核查回收本轮容器和网络。

<a id="rel-v01-p0-09-linux-full"></a>

## REL-V01 Linux x86_64 完整镜像与 Compose

2026-12-24 使用 `2063985449eebc660b84011acf166208ba6279b0` 的 Git 归档，复用 `8e97ccf10` 隔离完整安装生成并已验的 69 份文件，含此前补齐的 `bootstrap/providers.rs`。核对生成文件与基线差异无交集，安装后清单保留 44 个默认 feature，Dockerfile 追加 `standalone`。安装后 Cargo.toml SHA-256 为 `4bdb7ff83b9ff229884365f3844a2e4d78345f65a962083697e1836b36d05907`，根锁文件摘要与默认预设一致。本机 Linux 使用该安装结果构建与部署，完整首装和原位重装沿用 Windows x64 的实测。[安装证据](../00-03/init-full.md#rel-v01-8e97c-windows-install)

同一 Docker Desktop 引擎、基础镜像及 Rust／Cargo 1.99.0 执行锁定优化构建，Cargo 用时 30 分 35 秒。本地镜像 `openrust-rel-v01-local:206398544-full` 的索引摘要为 `sha256:f5ee116fa5208d91f75e1c84d4e17fca3b1693e501b368ac06f682d6d2f6d855`，`/app/main` 的 SHA-256 为 `e232518414ecf19078348007e3fa45b3777c2de5607ef1583fbf3e6654b4ba28`。只读容器确认 `x86_64`、UID 10001 及运行层无 Rust 工具链。共 11 份许可与声明逐字节匹配，含 Webhook 客户端和服务端各自的声明及许可证。

- **MySQL 8.4.13 与 Artisan**。五个 Compose 服务健康。通过包发现、Passport 密钥生成、MySQL 和 Redis 生效配置自检、91 项迁移和幂等重跑、配置与路由缓存及 JSON 路由表。直接查询迁移记录和批次一致，无待迁移和失败任务。
- **HTTP 与关停恢复**。应用与 Nginx 分别通过首页、`/up`、静态资源字节和 GET、POST 未知 API JSON 404。经代理访问 Fortify `/register` 返回 200。三轮 SIGTERM 均退出 0。首次关停后代理返回 502，应用重启后恢复 200。最后移除本轮已停止的应用容器并新建应用实例，通过代理复验 `/up` 和 `/register`，直接确认原 91 条迁移记录和挂载存储标记保留。
- **Redis 8.12.0 Worker**。在独立 Worker 消费前，`install:verify check` 返回预期的未完成诊断和退出码 1。运行 `queue:work redis --once --tries=1` 后，自检成功并清除标记。应用关停期间另入队一个自检任务，确认尚未处理，重启后由常驻 Worker 完成。两次任务均由实际 Artisan 入队，Redis、服务和数据库夹具均已回收。

使用构建守卫 `rel-v01-linux` 从安装后隔离快照运行 `docker buildx build --platform linux/amd64 --pull=false --load -f docker/Dockerfile`。使用 `pwsh -NoProfile -File target/tmp/rel-v01-linux/run-deployment.ps1 -Preset full` 复验，镜像和部署阶段均退出 0。清单、镜像元数据和日志分别见 `target/tmp/rel-v01-linux/installed-source.json`、`image-full.metadata.json` 和 `{build-full,verify-full-all}.log`。默认镜像另执行 `-Preset default -Case image` 复核架构、UID 和运行层工具链，退出 0。两份镜像保留在本机 Docker。

## 外部验收条件

- **原生 Linux x86_64**。需要获准的目标隔离主机、登录方式及非交互 Docker 权限。条件具备后，用正式部署配置复验两套制品的安装、迁移、HTTP、Artisan、Worker 与系统关停恢复。[发布矩阵](../../todo.md#rel-v01-candidate-matrix)
- **生产部署及分发**。目标域名、生产 TLS、正式发布版本和分发权限继续在发布矩阵跟踪。Windows 本机独立制品与 P0-11 本机文档集成复用已有验收。[Windows 轻量制品](../extension-release-licenses.md#rel-v01-8e97c-windows-default-zip) · [Windows 完整制品](../extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [P0-11 三语站点](../laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

## 历史镜像与部署证据

P0-03／P0-09 使用 `cc91033ef` 的 Linux x86_64 默认镜像，在 Docker Desktop 复验隔离 MySQL 和 PostgreSQL 断连恢复。MySQL 启用 `offline_mode`，PostgreSQL 禁止目标库的新连接并终止现有会话。两组依赖数据库会话的首页均返回 HTTP 500，恢复数据库连接后同一应用 PID 的首页返回 200。两库仍各有三条迁移记录，Docker 关停状态为 0。守卫 `rel-cc910-mysql-outage` 与 `rel-cc910-postgres-outage` 均退出 0，日志位于 `target/tmp/rel-v01-docker-cc91033ef/{mysql,postgres}-outage.log`。

P0-09 使用 `cc91033ef` Linux x86_64 默认镜像及同一 Git 归档的 Compose 配置，在 Docker Desktop 通过五服务部署及恢复验收。PostgreSQL、MySQL、Redis、应用和 Nginx 均达到 `healthy`，Redis 返回 `PONG`。通过回环随机端口向 Nginx 发送带公开 Host 的请求，`/up` 返回 200。停止应用后 Nginx 健康检查转为 `unhealthy`，应用重启后恢复健康，代理再次返回 200，PostgreSQL 仍保留三条迁移记录。隔离容器、网络和卷已清查回收。守卫 `rel-cc910-compose`，日志 `target/tmp/rel-v01-docker-cc91033ef/compose.log`。

P0-09 使用 `cc91033ef` Linux x86_64 默认镜像连接隔离 PostgreSQL 18。设置 `APP_URL=https://release.example.test:8443/app` 后，经镜像默认入口首次启动及 `docker start` 重启均通过镜像健康检查。携带公开 Host 的首页请求两次返回 200，数据库始终保留三条迁移记录，两次 `docker stop` 均退出 0。构建守卫 `rel-cc910-default-entrypoint`，日志 `target/tmp/rel-v01-docker-cc91033ef/default-entrypoint.log`。本次覆盖 Docker Desktop 上的默认部署路径。

P0-01／P0-09 在 Docker Desktop 从 `cc91033ef` 的 Git 归档构建 Linux x86_64 默认 `standalone` Release。Rust 1.99.0 Bookworm 构建阶段执行锁定构建，用时 9 分 45 秒，Cargo.lock SHA-256 为 `d47dc4340acc95a9c40a3bf6ffe745338e7397045d32a93401a3f6b294fe4c8d`。镜像索引摘要为 `sha256:4d6cc5e09306d2506ea2d190e7812cceb67498b0b97d78621765e7470371a31b`。SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 均通过三条迁移及重跑、数据库 Worker、缓存清理、首页与健康检查、未知 API JSON 404 和两轮 SIGTERM 关停。构建守卫 `rel-v01-docker-cc91033ef`，冒烟守卫 `rel-v01-cc910-sqlite` 和 `rel-v01-cc910-db`。日志位于 `target/tmp/rel-v01-docker-cc91033ef/`。原生 Linux 和完整预设仍需按最终候选验收。

P0-03 使用 `e8f3ca6ba` 的 Linux x86_64 Bookworm 独立归档，在 Docker Desktop 配合隔离 MariaDB 11.8.10 及同版客户端验证 Schema 导出和恢复。解包并复制 `.env.example` 后生成密钥，运行 Artisan 迁移，建立带业务行的探针表与视图。`schema:dump --database=mariadb` 导出成功，`db:wipe --database=mariadb --drop-views --force` 擦除隔离库后，`migrate --force` 从快照恢复三条迁移记录和视图，业务探针行计数为零，数据库 Worker 正常退出。首轮探针漏复制环境文件，补齐后退出 0。守卫 `rel-mariadb-release-schema`，日志见 `target/tmp/rel-v01-docker-e8f3ca6ba/mariadb-schema-release-retry.log`。

P0-03 使用 `e8f3ca6ba` 的 Linux x86_64 默认独立镜像，在 Docker Desktop 对隔离 MySQL 8.4.13 验证双向 TLS。服务端强制安全传输，并对应用账户配置 `REQUIRE X509`。Artisan 通过 `DB_URL` 与 `verify_identity` 实际连接，缺少客户端证书、服务端主机名不匹配和 CA 不受信任时均退出 1。首轮探针错误地要求缺证书时出现 MySQL 1045，实际日志显示 TLS 请求客户端证书而客户端无可用身份。按该诊断复验通过。使用正确证书与私钥后，迁移及幂等重跑、数据库 Worker、缓存清理、HTTP 和两轮 SIGTERM 关停均通过，账本保留三条记录。守卫 `rel-v01-docker-e8-mysql-mtls`，日志 `target/tmp/rel-v01-docker-e8f3ca6ba/mysql-release-mtls-retry.log`。原生 Linux、完整预设与最终候选继续按发布矩阵验收。

P0-03 使用 `e8f3ca6ba` 的 Linux x86_64 默认独立镜像，在 Docker Desktop 对隔离 PostgreSQL 18 验证双向 TLS。服务端拒绝明文并要求客户端证书。实际 Artisan 通过 `DB_URL` 和 `sslmode=verify-full` 连接，缺少客户端身份、服务端主机名不匹配及 CA 不受信任时均退出 1，输出证书或 TLS 诊断且未输出夹具密码。匹配双方证书后，迁移及重跑、数据库 Worker、缓存清理、首页、健康检查、未知 API JSON 404 和两轮 SIGTERM 关停均通过。直接查询账本保留三条记录。守卫 `rel-v01-docker-e8-pg-mtls`，日志 `target/tmp/rel-v01-docker-e8f3ca6ba/postgres-release-tls.log`。原生 Linux 和最终候选继续按发布矩阵验收。

P0-03 使用 `e8f3ca6ba` 的 Linux x86_64 默认独立镜像，在 Docker Desktop 对隔离 MySQL 8.4.13 的 TCP TLS 进行验收。服务端强制安全传输。以同一服务的错误 DNS 别名连接，或以不受信任的 CA 连接时，实际 Artisan 迁移均退出 1 且输出证书或 TLS 诊断。匹配证书主机名与 CA 后，迁移和幂等重跑、数据库 Worker、缓存清理、首页、健康检查、未知 API JSON 404 和两轮 SIGTERM 关停均通过。数据库账本保留三条迁移记录。守卫 `rel-v01-docker-e8-mysql-tls`，日志见 `target/tmp/rel-v01-docker-e8f3ca6ba/mysql-release-tls.log`。最终候选的双向 TLS 继续按发布矩阵验收。

P0-03 在 Docker Desktop 用 `e8f3ca6ba` amd64 默认独立镜像补验 IPv6。MySQL 8.4.13 和 PostgreSQL 18.7 分别使用无宿主端口映射的临时存储，应用通过 IPv6 专用网络连接两库的字面 IPv6 地址。两库均通过迁移及幂等重跑，直接查询各保留三条迁移记录。数据库 Worker、缓存清理、依赖数据库会话的首页、健康检查、未知 API JSON 404 和两次 SIGTERM 关停均通过。初次使用 Windows PowerShell 5.1 时 MySQL 客户端警告中断夹具，切换 PowerShell 7 后整轮退出 0。容器和专用网络已回收。守卫 `rel-v01-docker-e8-ipv6`，日志位于 `target/tmp/rel-v01-docker-e8f3ca6ba/{mysql-ipv6,pgsql-ipv6}.log`。最终候选与原生 Linux 继续按发布矩阵验收。

`e8f3ca6ba` amd64 镜像经守卫 `rel-v01-docker-e8f3-my-outage` 验证 MySQL 8.4.13 断连恢复。隔离数据库启用 `offline_mode` 后，使用数据库会话的首页返回 HTTP 500。恢复连接后，同一应用 PID 的首页返回 200，三条迁移记录保留，`docker stop` 退出 0。首轮夹具误用 PostgreSQL 就绪命令，修正后整轮通过。日志见 `target/tmp/rel-v01-docker-e8f3ca6ba/mysql-outage-retry.log`。

`e8f3ca6ba` amd64 镜像经守卫 `rel-v01-docker-e8f3-pg-outage` 验证常驻 HTTP 进程从数据库断连恢复。在隔离 PostgreSQL 18 中暂停目标库的新连接并终止现有连接，依赖数据库的首页返回 HTTP 500。恢复数据库连接后，同一应用 PID 的首页返回 200，迁移账本仍有三条记录，随后 `docker stop` 退出 0。日志见 `target/tmp/rel-v01-docker-e8f3ca6ba/postgres-outage.log`。

`e8f3ca6ba` 的 amd64 镜像与同一快照的 Compose 文件经守卫 `rel-v01-docker-e8f3-compose` 通过五服务验收。隔离项目使用临时存储，仅在回环地址随机发布 Nginx 端口。PostgreSQL、MySQL、Redis、应用和 Nginx 均达到 `healthy`，Redis 返回 `PONG`。以带端口和路径的 HTTPS `APP_URL` 配置公开 Host，通过 Nginx 请求 `/up` 返回 200。应用停止后 Nginx 探针转为 `unhealthy`，应用重启后探针和代理请求均恢复。PostgreSQL 迁移重跑和应用重启后仍保留三条迁移记录。容器和网络已回收。日志见 `target/tmp/rel-v01-docker-e8f3ca6ba/compose-fixture.log`。

`e8f3ca6ba` amd64 镜像经守卫 `rel-v01-docker-e8f3-entrypoint` 使用默认入口连接隔离 PostgreSQL 18。将 `APP_URL` 配置为含 HTTPS、端口和路径的 `https://release.example.test:8443/app`。首次启动及 `docker start` 重启均通过镜像内置健康检查，携带公开 Host 请求首页均返回 200，迁移账本各保留三条记录。两轮 `docker stop` 的应用退出码均为 0，未触发 OOM。临时容器与网络已回收。日志见 `target/tmp/rel-v01-docker-e8f3ca6ba/default-entrypoint.log`。

同一 `e8f3ca6ba` amd64 镜像经守卫 `rel-v01-docker-e8f3-db` 在 Docker Desktop 复验 MySQL 8.4.13 和 PostgreSQL 18.7。应用以 UID 10001 在只读容器中运行，数据库位于专用网络的临时存储。两库各完成三项迁移和幂等重跑，直接查询各确认三条迁移记录。数据库 Worker、缓存清理、首页和健康端点的 HTTP 200、未知 API 的 GET 与 POST JSON 404、两轮 SIGTERM 关停均通过。本批容器和网络已回收。日志位于 `target/tmp/rel-v01-docker-e8f3ca6ba/` 的 `mysql-smoke.log` 与 `pgsql-smoke.log`。

以 `e8f3ca6ba2903a965cde3517c41f895d7b3ef8c3` 的 Git 归档，在 Docker Desktop 上使用 Rust 1.99.0 构建 Debian Bookworm amd64 默认镜像。`standalone` Release 锁定构建耗时 9 分 03 秒，Cargo.lock SHA-256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`，本地镜像索引摘要为 `sha256:dabaf9555061ab4187de4cc957441d30577221ebbaf3185413df35c4edabad9d`。以 UID 10001 在只读容器和临时 SQLite 存储中验证三项迁移、幂等重跑、数据库 Worker、缓存清理、HTTP 200 和 JSON 404，以及两次 SIGTERM 正常关停。三个随附许可文件逐字节比对通过。日志位于 `target/tmp/rel-v01-docker-e8f3ca6ba/` 的 `build.log`、`sqlite-smoke.log` 和 `licenses.log`。最终候选仍需按原生平台矩阵验收。

使用本地 `db25d219e` amd64 镜像复核既有 Debian Bookworm 制品。经守卫 `rel-v01-bookworm-abi` 在隔离的只读容器中运行 glibc 加载器及 `artisan --version`，退出 0。运行环境为 glibc 2.36，镜像内 ELF 所引用的最高 glibc 符号版本为 `GLIBC_2.34`。程序 SHA-256 为 `0936ff23ae5c67719987e166e5cdc4ab3c5b790955d5093522b651e5a5be8968`。日志见 `target/tmp/rel-v01-full-d74cfa885/bookworm-release-abi.log`。最终候选的独立归档继续按目标发行版复验。

以 `d1bce39b38310d7c2d460426041fa0297720ce10` 的 Git 归档，在 Windows x64 Docker Desktop 以 Rust 1.99.0、锁定依赖及 `standalone` 交叉构建 Linux ARM64 默认镜像。首次拉取 Debian 基础镜像令牌超时，单独拉取 ARM64 基础镜像后复跑通过。Release 编译用时 22 分 18 秒，镜像摘要为 `sha256:c75fb209e206c965a654ce3b8cb2a0fc76f74a88122fcea9ea1cf23772c2f52a`。经 `rel-v01-docker-arm64-smoke` 在 Docker Desktop 的 ARM64 模拟环境运行，SQLite 迁移与重跑、数据库 Worker、缓存清理、首页和 `/up`、未知 API JSON 404 以及两轮 SIGTERM 正常退出均通过。日志 `target/tmp/rel-v01-docker-arm64-d1bce39b3/{build-retry,smoke}.log`。原生 ARM64 和最终候选仍待验。

同一镜像以守卫 `rel-v01-docker-arm64-startup-d1bce` 启动五个独立的禁用网络容器，补验 P0-02。无效 `APP_LOCALE` 和未定义 `QUEUE_CONNECTION` 经容器默认入口及 `artisan route:list --json` 各退出 1，并在标准错误给出对应配置项或连接名。使用有效配置的对照容器退出 0，Artisan 返回 `home` 路由。日志与探针分别位于 `target/tmp/rel-v01-docker-arm64-d1bce39b3/startup-failures.log` 和 `verify_startup.py`。

默认 `db25d219e` amd64 镜像经守卫 `rel-v01-docker-mariadb-db25d219e`，使用 `DB_CONNECTION=mariadb` 连接 tmpfs 中的隔离 MariaDB 11.8.10。镜像默认入口通过 3 项迁移及幂等重跑、首页 200、容器健康检查、数据库 Worker 和两轮 Docker 关停。验收容器及网络已回收。日志 `target/tmp/rel-v01-docker-db25d219e/mariadb.log`。

默认 `db25d219e` amd64 镜像经守卫 `rel-v01-docker-sqlite-db25d219e`，以 UID 10001 复验独立 SQLite。三份迁移和幂等重跑通过，数据库 Worker、缓存清除、首页与健康端点、GET 和 POST 未知 API 的 JSON 404，以及两轮 SIGTERM 退出码 0 均通过。日志 `target/tmp/rel-v01-docker-db25d219e/sqlite.log`。

在 Windows x64 Docker Desktop 使用 `7f6a5446b` 的 Compose、`db25d219e` 的默认应用镜像及隔离项目名，经守卫 `rel-v01-compose-five` 运行五服务验收。覆盖层为各服务分配独立名称，使用 tmpfs 存储并仅发布 Nginx 随机回环端口。PostgreSQL、MySQL、Redis、应用及 Nginx 均达到 `healthy`。应用经 PostgreSQL 完成三项迁移及幂等重跑，Redis PING 返回 `PONG`。使用带端口和路径的公开 HTTPS `APP_URL`，外部请求经 Nginx 到 `/up` 返回 200。应用两次正常退出，Nginx 最先检出上游失效，应用重启后探针均恢复健康。已核对测试容器和网络均已回收。日志 `target/tmp/rel-v01-compose-five.log`。

在 Windows x64 Docker Desktop 的隔离网络中，用 `db25d219e` 的应用镜像和 `nginx:stable-alpine` 复验 Compose 的 Nginx 探针。公开 HTTPS `APP_URL` 带端口和路径时，旧探针令 Nginx 报 `unhealthy`，带公开 Host 的代理请求返回 200。修正后用 `docker compose run --no-deps` 启动 Nginx 服务，确认容器达到 `healthy`、代理 `/up` 返回 200、应用停止后探针变为 `unhealthy`。覆盖文件只指定隔离网络和缩短探测间隔。验收结束后回收两个容器和网络。守卫 `rel-v01-nginx-compose`，日志 `target/tmp/rel-v01-nginx-compose.log`。

复用 `db25d219e` 的同一 amd64 镜像与守卫 `rel-v01-docker-mysql-db25d219e`，切换至 tmpfs 中的隔离 MySQL 8.4.13。以镜像默认入口和 `http://localhost:8000` 验证 3 项迁移、幂等重跑、首页、容器健康检查、数据库 Worker 和两轮 Docker 关停。均通过，验收容器及网络已回收。日志 `target/tmp/rel-v01-docker-db25d219e/mysql.log`。

使用 `db25d219e84f0e94f25d5f2ab761f51292c15e0e` 的完整 Git 归档，在 Windows x64 Docker Desktop 再构建默认 `linux/amd64` 镜像。Rust 1.99.0 的 `standalone` Release 编译用时 10 分 06 秒，Cargo.lock SHA-256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`，本地镜像索引摘要为 `sha256:da9c8b51c50c90d9379df4f28a9c3aa12a1d5545928afcf164f11611ebeac386`。使用带端口和路径的公开 HTTPS `APP_URL`、隔离 PostgreSQL 18 和镜像默认入口，迁移重跑、健康检查、HTTP 首页、数据库 Worker 和两次 Docker 关停均通过。已回收该批容器及网络。日志 `target/tmp/rel-v01-docker-db25d219e/{build,entrypoint}.log`。

在 Windows x64 Docker Desktop 的 `desktop-linux` 构建器，基于 `446939875` 和本批 Dockerfile 修补，以镜像内 Rust 1.99.0 和锁定依赖实际构建默认 `linux/amd64` Release。原镜像从隔离 SQLite 完成迁移、Worker、缓存清除、HTTP 和关停复验。使用独立 PostgreSQL 18 以镜像默认入口启动时，原探针发送 `Host: 127.0.0.1` 并收到 400，使用 `localhost` 请求同一端点返回 200。

使用守卫 `rel-v01-docker-health-rebuild` 重新构建原 Dockerfile，镜像摘要 `sha256:73710707348202b2d2b4fb5066a5627fd6ddaa20b62b7e55d915c0b10bf6f2a4`。守卫 `rel-v01-health-{default,localhost,public}` 各使用隔离 PostgreSQL 18，覆盖未设置 `APP_URL`、`http://localhost:8000` 和带显式端口及路径的公开 HTTPS URL。三组均确认迁移重跑后保留 3 条记录、Docker 健康状态为 `healthy`、首页返回 200、数据库 Worker 命令成功和两次 `docker stop` 退出 0。日志 `target/tmp/rel-v01-docker-446939875/{build-fixed,smoke-retry,entrypoint,health-default,health-localhost,health-public}.log`。原生 Linux、ARM64 运行及最终组合待验。

主线 `446939875` 的隔离源码在 Windows x64 Docker Desktop 的 `desktop-linux` 构建器通过 `docker buildx build --check`。第一次指定 `linux/amd64,linux/arm64`，随后单独指定 `linux/arm64`，两次均通过且无警告。Rust 1.99.0 Bookworm 和 Debian Bookworm Slim 基础镜像已通过构建守卫成功拉取，Docker Hub 匿名令牌超时未再出现。日志 `target/tmp/rel-v01-docker-446939875/buildx-check{,-arm64}.log`。实际镜像构建及运行按 REL-V01 继续验收。

主线 `b29e4c2e6` 在 Windows x64 Docker Desktop（Linux 容器后端）、Compose 5.8.1、Buildx 0.39.0 复验。守卫 `rel-win-b29-compose` 启动隔离 MySQL 8.4、PostgreSQL 18 和 Redis 8，三项健康检查通过，容器内客户端返回 `1`、`1` 和 `PONG`。临时容器、网络和卷已核对清理。守卫 `rel-win-b29-buildx` 对该提交的隔离源码执行 `docker buildx build --check --platform linux/amd64,linux/arm64`。BuildKit 读取 Dockerfile 后，在访问 `auth.docker.io` 获取 Rust 和 Debian 镜像的匿名令牌时超时，退出码 1。恢复条件为 Docker Desktop 构建器重新能访问令牌与镜像分发端点。日志 `target/tmp/rel-win-b29e4c2e6/{compose,buildx}.log`。

主线 `3f35d6b2b` 在 Windows x64 Docker Desktop 经守卫 `rel-v01-compose-retry` 复验隔离 Compose。MySQL 8.4、PostgreSQL 18 和 Redis 8 均达健康状态，容器内原生客户端分别返回 `1`、`1` 和 `PONG`。退出后容器和网络已删除，未留下该批次的卷。守卫 `rel-v01-buildx-retry` 的 amd64 与 arm64 Dockerfile 检查仍在读取 Rust 和 Debian 基础镜像时因 Docker Hub 匿名令牌连接超时退出。

2026-12-17，在 Windows x64 Docker Desktop 的 `desktop-linux` 构建器，用守卫 `rel-win-docker-buildx-check` 对 `3cf067b84` 执行 `docker buildx build --check --platform linux/amd64,linux/arm64 -f docker/Dockerfile .`。BuildKit 已读取 Dockerfile。解析 `rust:1.99.0-bookworm` 与 `debian:bookworm-slim` 的基础镜像元数据时，获取 Docker Hub 匿名令牌的连接超时。本机 IPv4 请求同一令牌端点也超时。日志 `target/tmp/rel-win-full-fea/buildx-check.log`。恢复条件是构建器可访问 Docker Hub 的基础镜像和令牌端点，随后复跑两架构检查。

现行用法见[Docker指南](../../guides/docker.md)及本文末尾[当前核对](#当前配置与关联资料核对2026-11-21)。下列各批结果对应当时提交和配置，不作为旧项目名、profile、端口与环境变量的现行指引。

在 `991ab3ada` 的隔离源码上叠加本批 [Dockerfile](../../../../docker/Dockerfile)、[Compose](../../../../docker/docker-compose.yml) 和当时的公共目录覆盖（现已合并入唯一Compose配置）。沿用 v0.x 的独立发行和非特权运行。使用当前 `main` 与 `standalone` 契约。运行镜像随附视图和公共资源，环境在启动时提供，数据使用主机相对目录。开发可只启动 MySQL 和 Redis，集群可使用外部共享服务。迁移由同一镜像的 Artisan 一次性执行。

| 范围 | 实测结果 |
| --- | --- |
| 平台 | macOS ARM64 上的 Docker Desktop 29.9.3、Compose 5.7.0、Buildx 0.38.1。实际构建并运行 `linux/arm64` 与 `linux/amd64` 的发行镜像。AMD64 交叉构建，在 Docker Desktop 兼容环境中运行。 |
| Compose 与生产迁移 | 两个架构均在独立 MySQL 8.4.13 和 Redis 8 中通过。实测 Artisan 生成密钥、`migrate --force` 执行 12 项迁移、重复执行为空、首页和 `/up` 返回 200。 |
| 应用运行 | 核对运行 UID 10001，运行镜像无 Cargo 和环境文件。只读 public 映射文件可访问，storage 相对映射可写。主进程管理的 Redis Worker 消费排队邮件，并在日志中核对对应主题和零失败记录。 |
| 集群和重建 | 每个架构启动两个独立 Compose 应用，共用 MySQL 和 Redis。第二个应用正常服务并读取同一迁移账本。SIGTERM 退出为 0，重建应用保留存储和迁移记录。独立重建 MySQL／Redis 后，从宿主机测试 MySQL 8.4 握手和 Redis PING，迁移账本 12 行保留。 |
| TLS 与文档 | AMD64 镜像经本地 HTTPS 反向代理和验证过的自签证书访问 `/up` 成功。三语文档构建与根路径／子路径 12 项通用浏览器验收通过。 |

Windows PowerShell 启动步骤已记录，Windows 路径使用 Docker Desktop 的 Linux 容器模式。正式环境证书继续按发布矩阵验收。

BuildKit 直连镜像分发和 crates.io 时遇到网络失败，隔离 builder 和构建的代理由本次验收环境提供，项目交付文件未写入代理地址。两轮失败的 builder 和最终 builder 均已清理，临时应用镜像、容器、Compose 网络和隔离文档构建产物均已移除。保留验收日志和挂载数据库数据。清理前后宿主可用空间实测由 106.96 GB 增至 113.15 GB，净增 6.19 GB。

## Windows 本机模拟验收

在 Parallels Windows 11 ARM64 的原生 PowerShell 5.1.26100.9457 运行 Docker Compose v5.7.1 官方 ARM64 可执行文件，核对发布摘要后执行。实际从包含空格的 Windows 目录复制环境模板并解析 Compose，默认和带空格的自定义相对挂载路径、只读 public 覆盖、镜像和宿主端口覆盖、local profile 和外部服务模式均通过。验证使用 Windows Compose 客户端的配置命令，Linux 容器运行证据来自上面的 macOS Docker Desktop 和 Linux 验收。Windows Docker Desktop 后端及其文件挂载仍待可运行 WSL2 的 Windows 宿主验证。已移除测试 exe 和 Windows 夹具，并恢复虚拟机原先的停止状态。

<a id="rel-v01-preflight"></a>

## REL-V01 配置与依赖预检

对照源码 `a9641d861e39a6f6789191fbd934f96049519039`，`Cargo.lock` SHA-256 为 `5e7d634553aa2c2927a26b5725d5d328b25e95628a60f85fde77118d78599a26`。这是当前预检快照。最终交付仍需按已关闭的 LR 批次、目标硬件和实际启用的功能另行冻结。

在隔离目录使用 Compose 5.8.1 的 `docker compose --env-file .env -f docker/docker-compose.yml config --format json`。PostgreSQL 示例、MySQL 与历史九扩展组合、外部后端地址三组通过。验证五个服务、端口和容器地址区分、Redis 自定义监听端口及探活、PostgreSQL 18 数据目录、public 只读挂载、健康依赖、init 和 60 秒关停设置。分别缺失数据库名、用户名、密码时，Compose 均明确拒绝解析。验收只使用夹具环境值。顺带校正 Docker 指引，当前 Nginx 限制为 16 MiB，应用普通正文与 multipart 的默认限制分别为 2 MiB 和 16 MiB。 [部署文档](../../../../docs/zh-Hans/getting-started/deployment.md#docker-deployment)

Rust 1.95.0 运行 `cargo tree --locked -p openrust --target x86_64-unknown-linux-gnu --edges normal,build`，分别指定 `standalone` 和历史九扩展加 `standalone`。项目内的独占 Cargo 下载缓存准备后，用 `--offline` 重跑两组，输出逐字节一致。用同目标的 `cargo metadata --locked --filter-platform x86_64-unknown-linux-gnu` 复核这两份图中的包元数据。默认图有 561 个包版本，另一个有 599 个。默认图未启用九个扩展中的任何一个。组合图包含指定九包，内容审核的 `webhooks` 已实际启用。两组依赖声明均未发现高于 1.95.0 的最低版本，且每个包均有许可字段或许可文件声明。实际链接、打包许可和工具链编译仍按目标制品核对。 [历史九扩展及制品证据](../extension-release-licenses.md)

当前 Windows 会话实测 Ubuntu WSL2 为 Linux x86_64，工作区可访问，未安装 Linux Rust 工具链且无 Docker 套接字。Windows Docker Desktop 引擎连接失败，原生 x86_64 隔离主机及非交互 Docker 权限尚待提供。平台验收接续负责冻结最终 feature、数据库、缓存和镜像摘要，待目标主机可用后从 Release 构建、迁移、HTTP、独立 Worker 和多节点故障恢复接续。上述配置解析和 Cargo 声明图在当前 Windows 会话完成。证据、隔离配置和工具输出为 `target/tmp/rel-v01-preflight/`。

### REL-V01 严格 Clippy 框架复验

从 `ec14832b3` 接续，在 WSL2 Linux x86_64／Rust 1.95.0 修正短信发送方选择、周期任务条件、时间戳转换和工作流存储缓存的四项诊断。`cargo test --locked --offline -p openrust-framework --test sms_manager --test task_api` 通过 19 项，`cargo test --locked --offline -p openrust-framework --test time_travel --test workflow_store` 通过 25 项。覆盖短信模板请求与独立 Worker、HTTP／命令周期任务、应用时钟和工作流存储初始化及独立 Worker 恢复。工作区格式和差异检查通过。

`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 越过框架库。首次因 WSL2 项目构建卷耗尽退出，取得独占 Cargo 锁后回收本批已验编译产物再跑。复验在 `openrust-ai-gateway` 的 Live 请求读取 `Content-Type` 时报错，确认当前分支的消费者仍调用旧的 `Request::header` 返回签名。记录见 `target/tmp/rel-v01-wsl/lr02-route-stack/framework-lints-*.log`。

基于 `9729abf37` 将网关 Live 的 `Content-Type` 读取迁到 `Request::try_header`，保留无效编码的请求错误。`cargo test --locked --offline -p openrust-ai-gateway --test live` 在 WSL2／Rust 1.95.0 通过 1 项，覆盖本地 HTTP 供应商夹具的拒绝分类和调用结算。首次编译受 WSL2 构建卷容量限制，锁定后回收闲置的快照默认 Cargo 目录库产物，复验成功。全仓严格 Clippy 已通过网关库，停在 Scout 集成测试的 14 项 `needless_borrows_for_generic_args`。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/gateway-live-*.log`。

基于 `851bbbf22` 移除 Scout、Chat 和 Reverb 测试对泛型 JSON 断言的 16 处多余借用。WSL2／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-scout -p openrust-chat -p openrust-reverb --test integration --test chat_boot --test user_auth_contract`，三个目标分别报告 22、3、1 项通过。实际覆盖 SQLite 搜索与原始分页、聊天公告持久化及 Reverb 认证会话回传。Scout 依赖向量数据库、Meilisearch、Typesense 和 PostgreSQL trigram 的测试按夹具条件跳过外部服务。全工作区格式检查通过。`cargo clippy --workspace --all-targets --keep-going --locked --offline -- -D warnings` 已越过这三个测试目标，仍报告 Pennant、根应用及框架测试诊断。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/scout-chat-reverb-*.log`。

基于 `f6a5d2dc6` 按 Rust 1.95.0 的全仓诊断清理 238 处泛型 JSON 断言借用及 6 处其他测试诊断。WSL2 Linux x86_64 隔离候选的 `cargo clippy --workspace --all-targets --keep-going --locked --offline -- -D warnings` 通过。定向执行 `cargo test --locked --offline -p openrust-framework --test testing_request_builder --test test_response_auth --test request_languages --test sms_manager`，33 项通过，覆盖 HTTP 请求方法和正文、认证会话与 TCP 回访、语言协商和独立短信 Worker。证据见 `target/tmp/rel-v01-wsl/lr02-route-stack/full-assertions-*.log`。最终交付组合与平台验收仍归 REL-V01。

## 原生 Ubuntu x86_64 实机

在 Ubuntu 24.04.3 LTS x86_64 主机上，以 `57bab2532` 的隔离源码和同一批 Docker 配置运行验收。Docker Engine 29.9.3、Compose 5.7.1、Buildx 0.39.0。Rust 1.94.0 原生 release 构建和 `linux/amd64` 运行镜像通过。

- 在隔离 MySQL 8.4.13 和 Redis 上验证宿主机开发端口、Artisan 密钥生成、生产 12 项迁移和重复迁移。实际访问首页和 `/up`，核对非 root 运行、只读 public、storage 相对挂载读写，以及 Redis Worker 处理排队邮件。
- 两个独立应用实例共享 MySQL 和 Redis。SIGTERM 正常退出，重建应用保留存储，使用同一宿主目录重建数据库和 Redis 后，迁移账本仍有 12 条记录。用本地测试证书验证 HTTPS 反向代理请求；正式环境证书待发布验收。
- 容器、镜像、BuildKit 缓存和移交源码包已清理。验收通过后，BuildKit 资源自动移除，sudo 启动的 Docker 客户端留下的 root 属主登记目录按精确路径补清。复核 Docker 临时资源与 BuildKit 缓存均为 0。本地保留验收日志；远端的 MySQL／Redis 绑定数据保存到私有持久目录。宿主可用由 105.41 GB 增至 111.98 GB，实测净增约 6.57 GB。

## 原生 Ubuntu x86_64 发布复验

复用历史验收的 Ubuntu 24.04.3 LTS x86_64 主机，现有 SSH 登录和免交互 Docker 权限可用。使用 `07307c6e159b8f8b97e999d4439fe9ea6dd091e3` 的 Git 归档，Docker Engine 29.9.3、Compose 5.7.1 和 Buildx 0.39.0 在原生 x86_64 上完成 Rust 1.94.0 锁定 release 构建。使用该提交的 Dockerfile 和 Compose 文件启动独立部署。初轮隔离夹具的解包掩码导致镜像内视图权限不足。复验按 Git 归档的原始文件模式解包。

- MySQL 8.4.13 和 Redis 8.10.3 的宿主回环端口可用。真实 Artisan `key:generate --show`、`migrate --force`、幂等重跑、`migrate:status` 和 `inspire` 通过，迁移账本共 12 条。首页、`/up` 和挂载的公共文件均返回 200，UID 为 10001，公共目录只读，存储目录可写。
- 默认 Runner 和独立 Artisan `queue:work redis --once` 分别处理隔离的 Redis 邮件任务。独立 Worker 返回当前任务的成功事件，两条队列均消费完成且失败账本为空。
- 两个 Compose 应用实例共用 MySQL 与 Redis，两个实例的首页及健康路由均通过。SIGTERM 退出码为 0。重建应用后存储仍可读，重建 MySQL／Redis 后迁移账本仍有 12 条记录。通过本地测试证书访问 HTTPS 代理的 `/up`。
- 本批 Compose 容器、专用 Buildx 构建器和缓存、应用镜像、临时源码与站点已清理。复查 Docker 卷清单无变化，MySQL 和 Redis 绑定数据保留在远端私有目录。远端可用空间清理后为 103.31 GiB，比构建器清理前增加 7.05 GiB。三语站点构建、12 项通用导航和 6 项发布矩阵浏览器检查通过。

## 原生 Linux 完整镜像包清单复验

- 在原生 Ubuntu 24.04.3 x86_64 用 `12fe39579` 的干净归档和仓库 Dockerfile 构建 `linux/amd64` 完整发布镜像。Rust 1.94.0 锁定 release 构建通过。核对镜像 UID/GID 为 10001，运行镜像无 Cargo 和应用环境文件。 [Laravel 部署目录权限](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/deployment.md#directory-permissions)
- 用仓库 Compose 及只读根文件系统覆盖启动完整镜像，按部署文档将挂载的 storage 目录交给 UID/GID 10001。实际 Artisan 强制旧路径时因文件系统只读失败。镜像默认路径可生成 JSON、自定义路径可以单独生成和清理、应用容器重建后默认清单仍可读。后续两次独立 `clear-compiled` 成功并保留相邻存储文件，`inspire` 正常。
- 隔离 MySQL 8.4.13 与 Redis 8 的回环端口通过握手。真实 Artisan 生成密钥、执行 13 项迁移和幂等重跑。两套 Compose 应用共享服务，首页、`/up`、只读 public 文件和迁移状态通过。受管 Redis Worker 与独立 `queue:work redis --once` 各完成实际邮件任务，失败表为空。实际 SIGTERM 退出 0，重建应用保留存储和迁移账本。本地 HTTPS 反向代理使用受信任的测试证书返回 200。
- 复验当前提交的三语部署站点、根路径和 `/docs/` 共 18 项浏览器检查。相同源码的全仓格式和严格 Clippy 见 [包清单权限修复](README.md#docker-非特权运行的包清单路径)。本次实测架构为原生 amd64。Windows Docker Desktop、生产 TLS 和托管 SQS 仍见 [环境与权限](README.md#剩余实机环境复查)。
- 本批独立容器、镜像、构建器、构建缓存及站点产物已回收，远端卷清单一致，隔离数据库文件保存在远端私有目录。远端可用 110.70 GB（103.09 GiB），项目盘可用 52.42 GB（48.82 GiB），提交前周额度剩余 19%，第二窗口无读数，按用户授权继续。日志保留于 `/private/tmp/openrust-linux-package-cache.GJmKruxl`。

## ARM64 完整镜像包清单复验

- 用 `c901caf09` 的干净归档和原始 Dockerfile 在 Ubuntu x86_64 交叉构建 `linux/arm64` 完整发布镜像，Rust 1.94.0 锁定 release 构建通过。构建交叉编译应用，BuildKit 模拟 ARM64 运行镜像的系统包安装。导出镜像通过 SSH 传回并校验 SHA-256，在 Apple Silicon 的 Docker Desktop 原生运行。镜像平台为 `linux/arm64`、应用容器内 `uname -m` 为 `aarch64`，UID/GID 为 10001。 [Docker 多平台构建](https://docs.docker.com/build/building/multi-platform/) · [Laravel 部署目录权限](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/deployment.md#directory-permissions)
- 用只读应用根文件系统及共享 storage 实测 Artisan。旧路径因只读失败，默认路径和自定义路径分别可以生成清单，自定义清理保留默认清单。应用容器重建后默认清单仍在，两次独立 `clear-compiled` 成功并保留相邻存储文件，`inspire` 正常。
- 隔离 MySQL 8.4.13、Redis 8.10.3 及宿主机回环端口通过。真实 Artisan 生成密钥、执行 13 项迁移且重跑无待执行项。两套 Compose 应用共享服务，首页、`/up`、只读 public 文件和迁移状态通过。受管 Redis Worker 和独立 `queue:work redis --once` 各消费一项任务，失败表为空。SIGTERM 退出 0，重建应用保留存储和迁移账本。本地 HTTPS 代理使用受信任的测试证书返回 200。
- 框架源码、Docker 配置和三语站点与 [amd64 复验](#原生-linux-完整镜像包清单复验) 相同，三语构建与 18 项浏览器结果沿用该次证据。发布镜像和本次容器已回收，远端专用构建器及缓存已清理。两端 Docker 卷清单一致，宿主既有容器保留，隔离数据库文件保存在私有目录。项目盘可用 52.33 GB（48.74 GiB），提交前周额度剩余 19%，第二窗口无读数，按用户授权继续。验收日志位于 `/private/tmp/openrust-arm64-package-cache.Hy1tobKR`。

## 单一Compose与根环境文件（2026-11-21）

按用户要求只保留docker/docker-compose.yml，删除dev/public覆盖文件及docker/.env.example。唯一Compose采用现有开发项目名openrust-dev，保留运行中的PostgreSQL18／MySQL8.4／Redis8回环端口与docker/data/dev数据路径；应用使用app profile，默认只启动依赖，可显式指定app或启用profile。静态资源只读挂载根public，可用OPENRUST_PUBLIC_PATH覆盖。插值命令从根目录显式传--env-file .env，应用env_file固定为../.env，不修改用户根.env及已有数据。

参考Docker Compose官方环境插值、服务env_file和profiles机制，复用现有配置而不新增启动包装器。Docker Compose v5.7.1实际config解析通过：根.env供给四服务，默认仅三项依赖；app/profile及public只读路径正确；独立项目tmp夹具验证根.env同时提供插值与应用环境，三项数据库凭据分别缺失均明确拒绝。核对现有三容器的挂载与新配置逐项相同，ps仍为running/healthy；未执行up/down、容器重建、迁移或数据库写入，未重新构建Rust镜像。

三语部署正文、根.env.example、开发服务指引和项目规范同步。项目tmp/compose-unification-20261121/source/docs隔离构建通过（保留现有大chunk提示），通用浏览器12组及部署页专项12组通过，覆盖三语／桌面手机／根及docs子路径；git diff --check通过。未暂存、提交或推送。

## 本地数据库root账号统一（2026-11-21）

按用户当次要求将根.env的DB_USERNAME／DB_PASSWORD改为root，.env.example示例与三语部署说明同步。MySQL改用MYSQL_ROOT_PASSWORD、MYSQL_ROOT_HOST与root健康检查，删除MYSQL_USER／MYSQL_PASSWORD及随机root密码初始化。PostgreSQL继续使用POSTGRES_USER／POSTGRES_PASSWORD读取根配置。

已有两数据库通过实际SQL创建／更新root登录，不删除原应用用户与任何数据；随后仅重建postgres／mysql容器更新环境与健康检查，保留原bind mount。两个数据库均通过host.docker.internal对应宿主映射端口验证root/root登录，错误密码明确拒绝；重建前后数据挂载一致，容器均healthy。Redis未变。未提交推送。

## 可选Docker环境覆盖（2026-11-21）

用户调整环境规则：根.env提供默认值，docker/.env为可选覆盖，后者优先。唯一Compose保持不变；app的env_file采用长格式，依次required根文件与required:false的docker文件（Compose2.24+），不新增环境模板或启动包装器。Compose插值仍使用原生CLI：存在覆盖文件时依次--env-file .env --env-file docker/.env，不存在时仅根文件；服务environment和shell插值优先级保持原生行为。禁止将服务env_file误写成插值来源。

Docker Compose v5.7.1在项目tmp/compose-env-overrides-20261121独立夹具验证六项：覆盖文件缺失、多个字段覆盖、部分字段覆盖、空文件回退、显式空密码拒绝和实际根配置解析，均通过；应用环境、两库凭据和宿主端口按相同文件顺序验证。原用户根.env及数据库实际账号未修改，未重建容器、未访问或删除数据。规范、根环境模板注释、三语部署正文及本机服务指引同步；三语隔离构建、部署页12组与通用12组浏览器验收记录保存在同批tmp目录。未提交推送。

## 当前配置与关联资料核对（2026-11-21）

用户要求保持原生Docker Compose直接启动，不引入Python或启动包装器；曾尝试的版本读取入口及对应专属测试已撤掉。镜像使用`${APP_NAME:-openrust}:${APP_VERSION:-latest}`，不提供单独镜像覆盖变量；Compose不读取Cargo，显式APP_VERSION指定发布标签，否则使用latest。应用自身版本保持既有Cargo默认逻辑。默认五服务（含Nginx），app等待依赖healthy；Redis统一监听／映射／健康检查／应用连接。docker/.env只保存容器连接差异。

核对范围包括Compose、Dockerfile及专属排除文件、根环境模板、README、三语配置和部署、Docker指南、项目规范、上下文、交接和全仓引用。旧审计保留其版本边界；临时夹具前缀和源码历史盘点不作为现行配置。Docker使用Dockerfile.dockerignore，不误报缺少根.dockerignore。

沿用原生Compose多环境文件及service_healthy。在线官方页面检索未返回正文，以本机Compose解析及真实服务验收为准。

本轮实际结果：

- 原生Compose配置矩阵通过：默认latest、显式版本、可选覆盖、Shell优先级、Redis自定义端口、应用固定内部端口、容器命名及健康依赖。不存在持久化Python启动入口或专属包装器测试。
- 依赖容器重建前后，PostgreSQL与MySQL完整导出的规范化结果相同，Redis启动应用前的键空间相同；保留既有数据目录、root/root账号及APP_KEY。应用执行4项待迁移（users、cache、jobs及sms_deliveries），重跑显示Nothing to migrate。
- 原生up启动五服务全部healthy；应用8000与Nginx8080的首页和/up均200，nginx -t通过。真实Redis16379隔离夹具PING与健康检查通过，夹具已回收且数据卷清单未变。
- 三语站点构建通过（仅既有包体积提示）；根路径及/docs/下的三语桌面／手机12项通用检查与12项部署流程检查通过，部署步骤顺序和页面无横向溢出已核对。

证据位于项目tmp/compose-consistency-fix-20261121/，SQL备份保持私有权限；没有删除数据库数据或数据卷，未暂存、提交或推送。本轮实际容器运行平台为本机macOS Docker Desktop；不将其扩展为Windows或远程生产环境的新验收结果。


### 镜像配置变量独立（2026-11-21）

按用户要求，现行镜像表达式改为`${APP_IMAGE_NAME:-openrust}:${APP_IMAGE_VERSION:-latest}`；APP_NAME继续用于应用名称与容器命名，APP_VERSION继续表示应用版本。环境模板、三语部署文档及现行规范同步；上节原变量名为此前验收时配置。此次仅核对配置解析，不重建服务或迁移数据。


### Docker变量前缀统一（2026-11-21）

用户要求Docker相关应用变量使用APP_前缀；存储与公共目录改为APP_STORAGE_PATH、APP_PUBLIC_PATH，Dockerfile构建并发参数改为APP_BUILD_JOBS，镜像与feature参数沿用APP_IMAGE_NAME、APP_IMAGE_VERSION及APP_BUILD_FEATURES。现行配置和三语文档同步，历史验收原变量按历史时点保留。

提交前复核：Docker相关变量统一为APP_前缀，挂载改用APP_STORAGE_PATH／APP_PUBLIC_PATH，构建并发参数改用APP_BUILD_JOBS；现行Compose、Dockerfile及三语部署正文无OPENRUST_变量。默认及自定义镜像／挂载路径配置解析通过，Dockerfile的build --check无警告；三语站点重新构建、12项通用与12项部署页浏览器检查通过。此次参数改名未重新编译完整Rust镜像；沿用此前完整构建运行证据，当前五服务healthy。提交限定Docker相关14文件，共享规范／交接仅暂存Docker段落，其余WIP保留。

## 成熟方案调研与代理边界完善（2026-11-21）

以官方源码、文档与实际行为为判断依据，不按Star数直接引入方案。OpenSpring目录只作辅助对照；本轮未修改该项目。

| 参考 | 核对版本／提交 | 采用与取舍 |
| --- | --- | --- |
| [Laravel Sail](https://github.com/laravel/sail/tree/2688e6018a6421e5aa68ec4008bdcddb607342c1) | 1.x，2688e6018a6421e5aa68ec4008bdcddb607342c1 | 核对compose.stub与MySQL／Redis模板；保留分服务、环境变量及健康检查。Sail服务面向PHP开发环境，不搬入其启动包装器、PHP/Xdebug及源码挂载运行方式。其MYSQL_USER=root设置不适用本项目root账号约定。 |
| [Laradock](https://github.com/laradock/laradock/tree/0fd82a558b314346be12bd9ad9325abae218478c) | master，0fd82a558b314346be12bd9ad9325abae218478c | 借鉴独立服务和按需选择；不复制大量可选服务及其配置层。保持用户要求的唯一Compose，部分启动按服务名选择。 |
| [serversideup/docker-php](https://github.com/serversideup/docker-php/tree/ec58b57bd546004446cb8d0bc7dd070c35f23b41)／[Laravel指南](https://serversideup.net/open-source/docker-php/docs/laravel/laravel-automations) | main，ec58b57bd546004446cb8d0bc7dd070c35f23b41 | 核对非特权运行、健康检查与显式迁移策略。Laravel自动迁移默认关闭；本项目保留单次Artisan迁移，不增加PHP／S6运行环境。未复制其代码，不新增包依赖。 |
| [Docker awesome-compose Rust示例](https://github.com/docker/awesome-compose/tree/503c0dcef31b07fb77b2d4c5556bfafdf86f4f1a/react-rust-postgres) | master，503c0dcef31b07fb77b2d4c5556bfafdf86f4f1a | 多阶段编译、精简运行镜像与当前方向一致。样例仍包含buster与PostgreSQL12，不直接复用版本及生产配置；保留本项目MSRV和PG18。 |
| [Docker Rust指南](https://docs.docker.com/guides/rust/develop/)／[启动顺序](https://docs.docker.com/compose/how-tos/startup-order/)／[日志驱动](https://docs.docker.com/engine/logging/configure/) | 2026-11-21读取 | 沿用BuildKit缓存、service_healthy和原生Compose。实查当前Docker日志驱动为local，已有轮转，不再重复增加日志配置。 |
| [Nginx核心模块](https://nginx.org/en/docs/http/ngx_http_core_module.html#client_max_body_size)／[代理模块](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_read_timeout) | 2026-11-21读取 | 请求体及空闲超时在现有配置中直接声明，不引入模板渲染或新环境变量层。 |

发现及修复：

- APP_BUILD_JOBS原来只定义于Dockerfile，Compose未传参；增加对应build.args映射，默认4，实测设置2后解析值为2。
- 1.5 MiB POST /up直连应用返回405，经原Nginx却返回413，确认代理默认上限提前拦截。显式client_max_body_size 8m，对齐framework http/request/input.rs的8 MiB输入限制。初轮以300秒代理空闲超时完成流式验收；最终配置保留Nginx默认60秒，文档说明使用心跳或按需调整，不新增固定长超时。
- 三语部署文档补齐构建参数、挂载权限、代理边界、源码／镜像更新、保留APP_KEY、单次迁移和回滚的数据兼容限制。

验收使用项目tmp/docker-review-20261121/独占夹具，不启动或迁移开发数据库：官方Nginx与已有PHP镜像仅提供隔离HTTP协议后端，不成为应用部署依赖。真实1.5 MiB请求及Host／scheme／client转发、超过8 MiB拒绝、WebSocket 101握手、首个SSE即时送达全部通过，初轮300秒配置下65秒无数据后第二事件通过（不作为最终默认60秒配置的验收结论），nginx -t通过，专属容器及网络已回收。Compose config与自定义build参数解析通过；未重编当前共享WIP Rust镜像，Dockerfile中其他协作者的许可证改动保留。本轮观察到既有app与nginx已正常退出，未擅自恢复其运行状态；代理验收结果不冒充当前开发服务已启动。

资料下载及测试日志位于项目tmp/docker-review-20261121/；三语隔离构建通过（仅既有包体积提示）；根路径与/docs/下12项通用及12项部署页浏览器检查通过，git diff --check通过。未新增启动脚本、Python运行依赖或Composer／Cargo依赖，未提交推送。

## 开发与部署统一根环境（2026-11-21）

本条覆盖此前可选docker/.env覆盖规则。按用户最终要求：根.env为唯一运行配置；Docker专用参考模板放docker/.env.example，文档说明按需合并至根.env，不能复制覆盖已有根文件或创建第二份docker/.env运行配置。普通应用模板仍在根.env.example，简短连接注释为“容器连接”。

采用Compose原生environment与嵌套插值，不新增入口脚本、运行依赖或环境加载机制。DB_HOST／DB_PORT／REDIS_HOST保留宿主连接；DOCKER_DB_HOST／DOCKER_DB_PORT／DOCKER_REDIS_HOST只覆盖容器目标，未设置或为空时复用普通字段，再回退postgres／5432／redis。MySQL填写mysql／3306；外部服务省略容器覆盖即可复用实际地址。容器监听与宿主绑定保持既有分工。

已把旧docker/.env的四项有效设置合并到根文件：DB_HOST与REDIS_HOST映射为DOCKER_DB_HOST与DOCKER_REDIS_HOST；APP_NAME及APP_URL保留此前Docker实际值，保持现有容器身份和公开地址。旧文件已移除，宿主DB_HOST和REDIS_HOST仍为127.0.0.1；对照既有应用容器环境，APP_KEY、数据库账号／密码／库名、容器名称、连接目标及URL均一致，不输出秘密或额外持久化配置副本。

10项原生配置验收通过：宿主与容器PG、MySQL及不同宿主端口、外部地址复用、空覆盖回退、缺省服务目标、Shell覆盖、自定义Redis端口一致、旧Docker环境文件不生效、根文件缺失拒绝，以及当前迁移配置保留身份和密钥。现有镜像用唯一根文件执行真实Artisan migrate:status成功，四项迁移均Ran；没有执行新迁移、建删表、重建数据库或删除数据卷。三语文档及现行规范、上下文、指南和交接同步；最终文档构建通过，根路径与/docs/下三语桌面／移动端的12项通用浏览器检查和12项Docker部署流程检查全部通过，仅有既有构建分块体积提示。

证据在项目tmp/docker-root-env-20261121/；临时测试中的Python不作为Docker启动依赖，正常启动仍为docker compose --env-file .env -f docker/docker-compose.yml up -d --wait。当前未提交推送。
