# REL-V01 Windows x64 托管与 Docker 后端

<a id="rel-v01-p0-10-windows-docker"></a>

## Windows x64 Docker Desktop 的 WSL2 后端

2026-12-24 快进同步主线 `7a32545b69e4fc424aa6f58d57312ce5dff16e4b`。Dockerfile、Compose 和 Nginx 配置与 P0-09 镜像源码 `206398544` 一致。复用该轮默认 `linux/amd64` 镜像 `openrust-rel-v01-local:206398544`，索引摘要为 `sha256:0cd0bd9b122313572714ad246ae6fe75b7abe54022caf4c8fbc8dcd081a03269`。两套 Windows ZIP 和 P0-11 文档按各自候选复用。[P0-09 默认镜像](08-04/docker.md#rel-v01-p0-09-linux-default) · [Windows ZIP](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [P0-11 Rustdoc 与三语站点](laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

- **后端与构建器**。Windows 11 专业版 x64，系统构建 26300。原生 Docker CLI 为 `windows/amd64`，Docker Desktop 4.102.0 的 Engine 29.10.1 为 `linux/amd64`，内核为 `6.18.58.1-microsoft-standard-WSL2`。`default` 与 `desktop-linux` 两个 context 返回同一 Engine ID。Compose 5.8.1 成功解析并部署五个服务，Buildx 0.39.0 使用 `desktop-linux` 构建器及 BuildKit 0.35.1，`docker buildx build --check --platform linux/amd64,linux/arm64` 无警告。
- **自动拉起与任务接续**。用正式 Compose 的 `unless-stopped` 策略部署应用。确认五服务健康、PostgreSQL 18.7 的三项迁移和实际独立数据库 Worker 后，终止隔离容器内的应用进程。Docker 事件记录退出码 137。原容器 ID 保持不变，重启计数增加 1，Nginx 健康端点恢复 HTTP 200。解除队列暂停后，新常驻 Worker 完成真实待处理任务并清空队列。[Docker 重启策略](https://docs.docker.com/engine/containers/start-containers-automatically/)
- **显式关停与恢复**。锁住 PostgreSQL 缓存行，确认常驻 Worker 已领取作业后发 SIGTERM。释放锁后作业完成且应用退出 0。Nginx 转为 `unhealthy`，代理最终返回 502。首轮请求在后端转换期间发生客户端超时，复验在有界等待内捕获真实 502。显式停止期间容器未自动拉起。`compose up` 恢复应用和代理，Worker 完成停机期间入队的作业。迁移账本及挂载标记保留，失败任务为零，两个探针项目的容器和网络均已回收。

构建守卫 `rel-v01-win-service` 的 Buildx 和部署阶段均退出 0。证据在 `target/tmp/rel-v01-win-service/` 的 `backend.log`、`docker.log`，部署运行 `verify-docker.py openrust-rel-v01-local:206398544 pgsql default`。Docker Desktop 的 Hyper-V Linux 和 Windows 容器后端需要获准的隔离目标机及管理员权限。当前 `com.docker.service` 处于停止状态，Windows Engine 命名管道的版本查询返回 500。现有 WSL2 Engine 继续服务其他本地夹具。[Docker Desktop 的 Windows 权限](https://docs.docker.com/desktop/setup/install/windows-permission-requirements/)
