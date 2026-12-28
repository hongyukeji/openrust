# REL-V01 Windows x64 托管与 Docker 后端

## 968058847 Windows x64 完整 ZIP 的登录会话托管 {#rel-v01-968058847-windows-full-hosting}

从含空格目录解包并运行原生完整 ZIP，连接隔离 MySQL 8.4.13 和 Redis 8.12.0。包发现、Passport 密钥、安装配置验证、两次迁移、配置及路由缓存、实际 HTTP 和 Artisan 均通过。迁移账本保留 94 条记录及原批次。 [制品与随附许可](extension-release-licenses.md#rel-v01-968058847-windows-full-zip)

计划任务以当前会话的受限交互令牌定时启动，应用故障后自动更换 PID 并接续 Redis 作业。两次 `CTRL_C_EVENT` 均使应用与任务退出 0，显式关停保持停止，手动恢复后处理了停机期间保留的作业。托管阶段用时 75.05 秒，退出 0，计划任务与隔离服务均已回收。原始记录在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `windows-full-delivery-current.log` 和 `windows-full-hosting/`。 [目标环境与权限](#rel-v01-p0-10-windows-external)

## 968058847 Windows x64 轻量 ZIP 的登录会话托管 {#rel-v01-968058847-windows-default-hosting}

原生轻量 ZIP 从含空格目录解包。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 均通过三条迁移及空重跑、实际 HTTP、Artisan、独立 Worker 和正常关停。Windows ConPTY 实测安装向导密码隐藏、连接失败取消及已存在配置保留。 [制品与随附许可](extension-release-licenses.md#rel-v01-968058847-windows-default-zip)

首轮运行的探针输出目录预先存在，托管探针在创建目录时退出。改用独占输出目录后复验，Windows 计划任务用当前会话的受限交互令牌定时启动。应用故障后替换 PID 并接续队列，正常停止保持停止，手动恢复 HTTP 与 Worker，两次 `CTRL_C_EVENT` 均使调度任务退出 0。托管探针耗时 55.88 秒，退出 0，计划任务和隔离资源按本次名称回收。记录位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `windows-default-delivery-current.log`、`windows-default-hosting-resume.log` 和 `windows-default-hosting/`。 [目标环境与权限](#rel-v01-p0-10-windows-external)

## 968058847 在 Docker Desktop WSL2 的自动恢复 {#rel-v01-968058847-wsl2-hosting}

在 Windows x64 的 Docker Desktop WSL2 后端复用候选 `968058847` 的轻量 OCI 镜像，索引 SHA-256 为 `8bf8a28d19025e6656d224c17a2afce83190bfa58ff6b9c30d347592374c4d54`。隔离 Compose 使用 PostgreSQL 18.7 和 Redis 8.12.0。实际 HTTP、三条迁移及空重跑、Artisan、独立与常驻 Worker 均通过。 [镜像与三库](08-04/docker.md#rel-v01-968058847-linux-default)

首轮探针按宿主时钟取 Docker 事件，退出码检查失败。Docker 后续事件查询证实同一容器确实以 `137` 退出并自动启动。探针改用 Docker 为同一容器报告的两次启动时间查询事件，保留退出码、容器 ID、重启计数、健康状态与业务恢复检查。复验确认 `/app/main` 被强制结束后同一容器只重启一次，HTTP 恢复并消费一条待处理作业。SIGTERM 等待另一个在途 PostgreSQL 作业完成，Compose 显式停止后保持停止，人工启动后从 502 恢复到 200。守卫用时 111.77 秒，退出 0。

同一源码的 `docker buildx build --check --platform linux/amd64,linux/arm64` 无警告。原始记录位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `docker-default-hosting.log`、`docker-default-hosting-retry.log` 和 `docker-buildx-check-current.log`。Windows 原生候选 ZIP 与 ARM64 实机按对应入口验收。

## fa485da85 Windows x64 完整 ZIP 的登录会话托管 {#rel-v01-fa485da85-windows-full-hosting}

完整 ZIP 从含空格路径解包并启动。Windows 原生程序连接隔离 MySQL 8.4.13 与 Redis 8.12.0，包发现、Passport 密钥、配置及路由缓存、真实 HTTP 与 Artisan 均通过。两次迁移检查确认 94 条记录与原批次一致。 [程序、归档与许可](extension-release-licenses.md#rel-v01-fa485da85-windows-full-zip) · [同候选轻量托管](#rel-v01-fa485da85-windows-default-hosting)

计划任务用当前登录会话的受限交互令牌定时启动。第一次应用故障后，监视进程自动替换应用 PID，新进程接续原 Redis 作业。两次 `CTRL_C_EVENT` 均使应用和计划任务退出 0。正常停止后应用保持停止，手动启动后 HTTP 和 Worker 恢复，实际处理了停机期间入队的任务。托管阶段耗时 79.27 秒，退出 0，计划任务和专属容器已回收。原始记录位于候选目录的 `windows-full-delivery-current.log` 与 `windows-full-probes/`。 [外部环境和权限](#rel-v01-p0-10-windows-external)

## fa485da85 在 Docker Desktop WSL2 的自动恢复 {#rel-v01-fa485da85-wsl2-hosting}

使用候选轻量 OCI 镜像、同一快照的 Compose 配置和隔离 PostgreSQL 18.7、Redis 8.12.0。五个服务健康，三条迁移重跑保持不变，实际首页、健康端点、静态资源和 API 404 均通过。隔离应用被强制终止后，`unless-stopped` 只重启原容器一次，HTTP 与在途队列作业恢复。

发出 SIGTERM 后，持锁的 PostgreSQL 作业完成再退出。显式停止后代理返回 502，应用保持停止。重启服务后返回 200 并处理停机期间入队的作业，保留原迁移、数据和挂载标记。首次误用了关闭自动重启的轻量部署探针配置，校验在检查策略时退出。复验换用原托管夹具，让应用继承同候选 Compose 的 `unless-stopped`。守卫在 107.27 秒退出 0，回收了隔离服务。Buildx 另执行同一 Dockerfile 的 `linux/amd64,linux/arm64` 静态检查，无警告。

原始记录为 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/` 的 `docker-default-hosting-retry.log` 和 `docker-buildx-check-current.log`。 [两套 Linux 制品](08-04/docker.md#rel-v01-fa485da85-linux) · [其他 Docker 后端条件](#rel-v01-p0-10-windows-external)

## fa485da85 Windows x64 轻量 ZIP 的登录会话托管 {#rel-v01-fa485da85-windows-default-hosting}

原生 Windows x64 从含空格路径解包该冻结候选的轻量 ZIP，使用仅含 System32 的应用 PATH 启动。SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 通过三条迁移及空重跑、Artisan、HTTP 和独立数据库 Worker。SQLite 另验配置、缓存恢复和维护模式。ConPTY 的安装向导验证密码隐藏、连接失败后取消和已有配置保留。 [归档、许可及 PE 摘要](extension-release-licenses.md#rel-v01-fa485da85-windows-default-zip)

受限交互令牌的 Windows 计划任务定时启动应用，由监视进程替换受控退出的应用 PID，替代进程处理此前待办的作业。两次 `CTRL_C_EVENT` 均使应用和计划任务正常退出，正常停止后保持停止。手动恢复 HTTP 和实际 Worker，并处理停机时入队的任务，三条迁移及其批次保持不变。托管阶段在守卫下 54.72 秒退出 0，任务与夹具已回收。原始记录位于候选目录的 `windows-default-delivery-current.log` 与 `windows-default-probes/`。 [目标环境与权限](#rel-v01-p0-10-windows-external)

## 16b3311bd 的两套 Windows x64 登录会话托管 {#rel-v01-16b3311bd-windows-hosting}

同一冻结候选的两套 ZIP 分别在含空格路径解包，从空工作目录以仅含 System32 的应用 PATH 启动。轻量版连接隔离 SQLite，完整版连接 Docker Desktop WSL2 的专属 MySQL 8.4.13 与 Redis 8.12.0。包发现、Passport 密钥及 MySQL／Redis 生效配置由完整版验证。两套预设均通过 HTTP、Artisan、迁移重复执行和 Worker。轻量与完整版本分别保持三条和 94 条迁移记录及对应批次。 [轻量 ZIP](extension-release-licenses.md#rel-v01-16b3311bd-windows-default-zip) · [完整 ZIP](extension-release-licenses.md#rel-v01-16b3311bd-windows-full-zip)

任务计划用当前登录用户的交互 Limited 令牌定时启动，应用异常退出后由同一监视进程自动替换。替代进程接续失败前的待处理作业。每套制品均经两次 `CTRL_C_EVENT` 退出 0，验证正常关停后保持停止、手动启动后消费停机期间的作业，并清理专属任务和服务。

轻量和完整托管分别耗时 58.06 秒和 80.31 秒。日志和进程历史位于 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/` 的 `windows-{default,full}-delivery-current.log` 和 `windows-{default,full}-probes/`。系统级 SCM、开机启动、独立无工具链环境、ARM64 和其他目标 Docker 后端继续按[外部条件](#rel-v01-p0-10-windows-external)验收。

<a id="rel-v01-5af36abe7-full-hosting"></a>

## 冻结候选 5af36abe7 的 Windows x64 完整托管

从完整 ZIP 解包后以空工作目录和仅含 System32 的应用 PATH 启动。隔离 MySQL 8.4.13 和 Redis 8.12.0 通过包发现、Passport 密钥、94 条迁移及重复迁移账本一致性、配置和路由缓存。实际 HTTP 验证首页、健康、API 404 和启用的认证入口。 [完整 Windows ZIP](extension-release-licenses.md#rel-v01-5af36abe7-windows-full-zip)

原生任务计划使用交互式 Limited 令牌定时启动。原进程退出 42 后只被替换一次。实际 Redis Worker 恢复并完成待处理作业。两次 `CTRL_C_EVENT` 都正常退出 0，第一次关停后保持停止。手动启动后处理停机期间入队的作业，再次关停后移除任务和专属服务。守卫 `rel-v01-windows-full-check` 托管阶段耗时 74.58 秒，退出 0。

实际进程记录见 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/windows-full-probes/native-full-history.jsonl`。系统级 SCM、开机启动、独立无工具链环境、ARM64 和其他目标 Docker 后端继续按[外部条件](#rel-v01-p0-10-windows-external)验收。

<a id="rel-v01-5af36abe7-default-hosting"></a>

## 冻结候选 5af36abe7 的 Windows x64 轻量托管

原生 Windows x64 用冻结候选 `5af36abe7` 的轻量 ZIP 复验任务计划托管。解包后的程序 SHA-256 与构建清单一致。任务使用当前登录用户的交互令牌和 `Limited` 权限，定时从独立工作目录启动。受控退出 42 后，原监视进程只拉起一次，替代进程的 HTTP 和独立 Worker 恢复。两次 `CTRL_C_EVENT` 均正常退出 0，第一次停止后超过重启延迟仍保持停止。手动启动后的新进程处理停机期间入队的作业，三条迁移与批次保持一致。任务已删除，守卫 58.64 秒退出 0。 [Windows ZIP](extension-release-licenses.md#rel-v01-5af36abe7-windows-default-zip)

Docker Desktop WSL2 用同一候选的轻量 OCI 及隔离 PostgreSQL 18.7、Redis 8.12.0 复验 `unless-stopped`。受控终止应用进程后，原容器自动重启一次，代理和 Worker 恢复并完成已有任务。发 SIGTERM 时独立验证持锁在途作业先完成。显式 Compose 停止后，代理由转换期间的暂时超时转为实际 502，容器保持停止。重新启动后实际 HTTP 200 与停机期间的作业均恢复，迁移账本保持一致。容器和网络按本轮项目回收，守卫 95.19 秒退出 0。 [Linux 默认镜像](08-04/docker.md#rel-v01-5af36abe7-linux-default)

日志在 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `windows-default-hosting.log`、`windows-default-probes/` 和 `docker-default-hosting.log`。系统级 SCM、正式身份、独立无工具链环境、ARM64 与其他目标 Docker 后端继续按[外部条件](#rel-v01-p0-10-windows-external)验收。

<a id="rel-v01-p0-10-windows-docker"></a>

## Windows x64 Docker Desktop 的 WSL2 后端

2026-12-24 快进同步主线 `7a32545b69e4fc424aa6f58d57312ce5dff16e4b`。Dockerfile、Compose 和 Nginx 配置与 P0-09 镜像源码 `206398544` 一致。复用该轮默认 `linux/amd64` 镜像 `openrust-rel-v01-local:206398544`，索引摘要为 `sha256:0cd0bd9b122313572714ad246ae6fe75b7abe54022caf4c8fbc8dcd081a03269`。两套 Windows ZIP 和 P0-11 文档按各自候选复用。[P0-09 默认镜像](08-04/docker.md#rel-v01-p0-09-linux-default) · [Windows ZIP](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [P0-11 Rustdoc 与三语站点](laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

- **后端与构建器**。Windows 11 专业版 x64，系统构建 26300。原生 Docker CLI 为 `windows/amd64`，Docker Desktop 4.102.0 的 Engine 29.10.1 为 `linux/amd64`，内核为 `6.18.58.1-microsoft-standard-WSL2`。`default` 与 `desktop-linux` 两个 context 返回同一 Engine ID。Compose 5.8.1 成功解析并部署五个服务，Buildx 0.39.0 使用 `desktop-linux` 构建器及 BuildKit 0.35.1，`docker buildx build --check --platform linux/amd64,linux/arm64` 无警告。
- **自动拉起与任务接续**。用正式 Compose 的 `unless-stopped` 策略部署应用。确认五服务健康、PostgreSQL 18.7 的三项迁移和实际独立数据库 Worker 后，终止隔离容器内的应用进程。Docker 事件记录退出码 137。原容器 ID 保持不变，重启计数增加 1，Nginx 健康端点恢复 HTTP 200。解除队列暂停后，新常驻 Worker 完成真实待处理任务并清空队列。[Docker 重启策略](https://docs.docker.com/engine/containers/start-containers-automatically/)
- **显式关停与恢复**。锁住 PostgreSQL 缓存行，确认常驻 Worker 已领取作业后发 SIGTERM。释放锁后作业完成且应用退出 0。Nginx 转为 `unhealthy`，代理最终返回 502。首轮请求在后端转换期间发生客户端超时，复验在有界等待内捕获真实 502。显式停止期间容器未自动拉起。`compose up` 恢复应用和代理，Worker 完成停机期间入队的作业。迁移账本及挂载标记保留，失败任务为零，两个探针项目的容器和网络均已回收。

构建守卫 `rel-v01-win-service` 的 Buildx 和部署阶段均退出 0。证据在 `target/tmp/rel-v01-win-service/` 的 `backend.log`、`docker.log`，部署运行 `verify-docker.py openrust-rel-v01-local:206398544 pgsql default`。Docker Desktop 的 Hyper-V Linux 和 Windows 容器后端需要获准的隔离目标机及管理员权限。当前 `com.docker.service` 处于停止状态，Windows Engine 命名管道的版本查询返回 500。现有 WSL2 Engine 继续服务其他本地夹具。[Docker Desktop 的 Windows 权限](https://docs.docker.com/desktop/setup/install/windows-permission-requirements/)

<a id="rel-v01-p0-10-windows-task-host"></a>

## Windows x64 登录会话托管

使用 Windows 11 26H2 专业版 x64（26300.9974），复用 `8e97ccf10` 的两套标准 ZIP。分别核对 ZIP 和 `main.exe` 的 SHA-256，在带中文和空格的目录解包，以仅含 System32 的应用进程 PATH 从独立空目录启动。默认预设使用隔离 SQLite 和数据库队列。完整预设的 Windows `main.exe` 连接本机 Docker Desktop WSL2 后端上只发布回环端口的隔离 MySQL 8.4.13、Redis 8.12.0。安装、归档和许可沿用既有记录。[候选轻量 ZIP](extension-release-licenses.md#rel-v01-8e97c-windows-default-zip) · [候选完整 ZIP](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip)

- **定时启动与自动拉起**。Windows 任务计划使用当前登录用户的交互令牌和 `Limited` 权限，定时启动隔离监视进程。首轮直接依赖任务计划的 `RestartOnFailure`，任务记录应用退出码 42，但两套均在 105 秒内未重新启动。复验由同一个监视进程读取应用退出状态，在实际程序异常退出 42 后延迟约 2 秒，仅拉起一次新应用 PID。两套均验证应用 HTTP 恢复，解除暂停后新 Worker 完成原待处理任务。[任务计划交互令牌](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskfolder-registertaskdefinition) · [RestartOnFailure 协议边界](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tsch/2ff4aa5a-7bc4-449f-bbb1-27475645867f)
- **优雅关停与手动恢复**。隔离宿主向真实 Windows 应用控制台发送 `CTRL_C_EVENT`。两套预设各通过两次应用与任务退出 0，首次正常停止后保持无监听，并越过监视进程的重启等待时长。手动启动已登记任务后，新的宿主和应用 PID 恢复 HTTP 与常驻 Worker，实际处理停机期间入队的任务。SQLite 缓存删除和 Redis 自检标记均验证了业务副作用。
- **Artisan、HTTP 与数据保留**。默认预设实测三项 SQLite 迁移，完整预设实测包发现、Passport 密钥、MySQL 与 Redis 生效配置检查及 91 项迁移。重复迁移和两次关停后账本内容及批次一致，两套失败任务均为零。配置和路由缓存、首页、健康端点及未知 API 的 GET、POST JSON 404 通过，完整预设另验 Fortify `/register`。本轮临时任务、Docker 数据库容器和挂载夹具已清理。

两套实测经同一构建守卫运行 `verify-native.py default` 与 `verify-native.py full`，分别退出 0。日志 `target/tmp/rel-v01-win-service/native-{default,full}.log` 和相应 `-history.jsonl` 记录实际 PID、退出状态和控制台信号。原生权限探针记录在 `target/tmp/rel-v01-win-service/probe.log`。

<a id="rel-v01-p0-10-windows-external"></a>

## 外部条件与恢复入口

| 待验范围 | 本机观察与恢复条件 |
| --- | --- |
| 系统级 Windows SCM、开机拉起与服务账户 | `OpenSCManagerW` 允许 `SC_MANAGER_CONNECT`。请求 `SC_MANAGER_CREATE_SERVICE` 返回 Win32 5。需要目标机管理员授权或获准的现成隔离服务，以及正式服务账户。参考已有 WinSW 接入，用两套制品复验安装、开机拉起、失败动作、停止及卸载。 |
| Windows ARM64 与独立无工具链环境 | 本机为 x64，未发现 Windows Sandbox 可执行文件或包，Hyper-V 虚拟机枚举返回权限不足。需要 Windows ARM64 实机和获准的无 Rust/MSVC 工具链 Windows 环境，按目标架构验证运行库、首装和服务生命周期。 |
| Docker 的其他目标后端 | 现有 WSL2 Engine 已验。Hyper-V Linux 和原生 Windows 容器需获准的后端切换或独立主机。现有两套 Debian 镜像可用于 Linux 容器模式。若正式交付纳入 Windows 容器，需要先明确对应制品与验收范围。 |

[Windows SCM 权限](https://learn.microsoft.com/en-us/windows/desktop/Services/service-security-and-access-rights) · [历史 WinSW 实测](horizon/README.md#windows-服务管理器排空与故障恢复) · [REL-V01 发布矩阵](../todo.md#rel-v01-candidate-matrix)
