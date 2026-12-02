# LR-01 健康检查路由

2026-12-02 从 `master` 的 `bd980e1c4ae0c2959503fa99fcdcca0121b6491c` 接续 LR-01。Windows x64 工作区起始干净，远端主分支已同步。SDK、网关与其他已有专项沿各自交接范围推进。

| 契约 | 裁决 |
| --- | --- |
| 健康路径与业务路由冲突 | 固定上游在组装路由表时拒绝同路径的 GET、HEAD 和 ANY。OpenRust 的 GET 自动登记 HEAD，路由后注册者可替换同方法和路径，导致健康检查被覆盖。应用现在在 Web、API、包和签名存储路由注册后检查冲突，再登记健康检查路由。启动失败通过 `BootstrapError::RoutingFailed` 返回 `RoutingError::ConflictingHealthRoute`。同路径 POST 可继续注册。 |
| 健康检查响应和调度顺序 | 本批只处理路径冲突。上游在中间件前分派探活，并为启动失败返回 503。现有 OpenRust 响应、诊断事件与维护模式已发布文档，本批保留这些契约，随后单列兼容裁决。 |
| 启动装配 | 固定 Rust 骨架通过配置闭包声明路由，框架在 Provider 注册之后向闭包提供配置。OpenRust 保留公开的 `with_routing(Routing)`，在 Provider 启动后装配路由与解析 API 前缀。下一批核对配置闭包的生命周期及既有 Console、广播、健康路径回归。 |

固定上游：[骨架启动](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/app.rs) · [路由冲突检查](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/routing/table.rs) · [健康检查分派](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/kernel.rs)

## 验收入口

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked -p openrust-framework --test health_routing --jobs 3
node docs/tests/check_content.mjs
```

Windows x64、Rust 1.95.0 下两项集成测试通过。应用 GET 和扩展 HEAD 分别触发结构化启动错误。真实 HTTP Kernel 对同路径 GET、HEAD 和 POST 均返回 200，POST 正文来自应用处理器。三语各 116 个导航章节和 118 份 Markdown 的内容检查通过。`git diff --check` 通过。构建和测试日志位于 `target/tmp/lr-01/health.log`。

## 路由配置闭包

固定 Laravel Rust 的 `ApplicationBuilder::with_routing` 在服务提供者注册后向闭包提供最终配置，并让闭包填充可变路由配置。OpenRust 通过 `ApplicationBuilder::with_routing_config` 在服务提供者启动后调用闭包一次。闭包读取配置仓储并返回 `Routing`，沿用现有按值链式 API。静态 `with_routing(Routing)` 调用和独立广播入口继续可用。根应用骨架已使用闭包入口。

Windows x64、Rust 1.95.0 下，`health_routing` 三项测试通过，覆盖 Provider 提供的 API 前缀、扩展路由、实际 Artisan 路由命令和维护模式下的动态健康路径。单独构建 `main` 的 `standalone` 组合后，实际运行 `artisan route:list --json` 核对 `/up`，通过本机 TCP 请求读取到 200 与 `{"status":"up"}`。TCP 夹具直接终止子进程。三语文档内容检查通过。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test health_routing --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo build --locked --offline --bin main --features standalone --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B target/tmp/lr-01/routing-smoke.py
node docs/tests/check_content.mjs
```

日志位于 `target/tmp/lr-01/` 的 `routing-config.log`、`routing-skeleton.log`、`routing-smoke.log` 和 `routing-server.log`。健康检查分派顺序、启动失败返回 503、正式关停仍按 LR-01 和 REL-V01 分项验证。

## 健康检查分派

固定 Laravel Rust 为健康路径的 GET 和 HEAD 单独分派，避免业务中间件拦截负载均衡探活。OpenRust 在既有请求路径、代理来源与可信主机校验后直接调用健康处理器，跳过业务中间件及其终止阶段。保留诊断事件、HTML／JSON 协商及预渲染维护状态中的健康路径配置。同路径 POST 和其他路径沿用常规处理链。可信主机校验是与固定上游的兼容差异。

Windows x64、Rust 1.95.0 的 `health_routing` 四项集成测试通过。固定的全局拦截中间件拒绝同路径 POST 与其他路径 GET，探活 GET 和 HEAD 仍返回 200。测试同时核对参数化业务路由不能抢占探活、HEAD 无正文，以及启动发生路由冲突后直接调用 HTTP Kernel 得到 503。根骨架 `health` 测试也通过，覆盖内容协商、HEAD 空正文和两个独立应用的隔离。独立进程启动失败仍由现有启动流程退出，该测试只覆盖直接调用内核的契约。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test health_routing --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust --test health --jobs 3
node docs/tests/check_content.mjs
```

日志为 `target/tmp/lr-01/health-lifecycle.log` 和 `target/tmp/lr-01/health-skeleton.log`。固定源码与用例见 [Laravel Rust Kernel](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/kernel.rs) 与 [服务器测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/server.rs)。

## 独立进程启动与关停

基于 OpenRust `d376fe512` 的 `master` 在 Windows x64 接续。固定上游 `Application::serve` 先检查认证页面并等待应用引导，再绑定 TCP。上游 `an_app_that_cant_boot_is_down` 直接对 `into_router()` 发请求并验证 503。前次将该 503 视为独立进程待对齐项的判断已更正。OpenRust 的常规独立启动和直接调用未就绪 HTTP Kernel 分别遵循这两条链路。预渲染维护页面沿用独立启动分支。[上游 Console 入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/console.rs#L192) · [上游测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/server.rs#L42)

Rust 1.95.0 构建的 standalone 制品实测无效 `APP_LOCALE` 和 `APP_PORT` 均显示配置诊断并以 1 退出。有效配置下通过环回 TCP 发送 GET `/up` 得到 200 和 `{"status":"up"}`，HEAD 得到 200 和空正文。发送 Windows `CTRL_BREAK_EVENT` 后，进程以 0 退出，原端口拒绝连接。此证据覆盖 Windows 下的基本关停，运行中任务排空和各平台发布关停仍按 REL-V01 验收。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo build --locked --offline --bin main --features standalone --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B target/tmp/lr-01/startup-boundary.py
node docs/tests/check_content.mjs
```

本地脚本及 `startup-boundary-build.log`、`startup-boundary.log`、`startup-boundary-server.log` 位于 `target/tmp/lr-01/`。

## 根应用独立制品回归

在 `master` 的 `0de5ae936` 上用 Windows x64、Rust 1.95.0 和 `standalone` feature 复验。根应用制品的 `init` 用例 19 项通过，覆盖帮助、初始化预检、配置写入保护与可选扩展选择。`configuration_cache` 两项通过，覆盖 Artisan 与 HTTP 读取同一缓存、显式环境和自定义缓存路径。用同一制品执行启动脚本，验证无效配置退出码 1、真实 TCP GET／HEAD 探活和收到 Windows 关停信号后退出码 0。完整 `init:full` 安装、迁移及最终组合验收仍分别推进。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust --features standalone --test init --test configuration_cache --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B target/tmp/lr-01/startup-boundary.py
```

日志为 `target/tmp/lr-01/standalone-init-cache.log` 和 `target/tmp/lr-01/standalone-init-startup.log`。

## 根应用三库迁移

在 `2955684d9` 对应的 Windows x64 源码上，用 Rust 1.95.0 和 `standalone` feature 运行根应用 Artisan。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的真实迁移账本均通过，覆盖预览、正式迁移、状态和回滚。SQLite 另通过缺失库文件创建保护及 Schema 导出恢复，共 5 项。服务端数据库由项目验收脚本提供独立容器。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust --features standalone --test migrations --jobs 3 sqlite
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B tests/mysql_acceptance.py -- cargo test --locked --offline -p openrust --features standalone --test migrations --jobs 3 artisan_migrations_use_a_real_mysql_ledger
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B tests/postgres_acceptance.py -- cargo test --locked --offline -p openrust --features standalone --test migrations --jobs 3 artisan_migrations_use_a_real_postgres_ledger
```

日志位于 `target/tmp/lr-01/` 的 `standalone-sqlite.log`、`standalone-mysql.log` 和 `standalone-postgres.log`。完整 `init:full` 安装和发布组合仍待实测。

## P0 macOS 初装与实际进程入口

在 OpenRust `3b3db70bb512c7b8873962a5f91bae683da82985` 的独立干净源码上，以 macOS ARM64、Rust／Cargo 1.95.0 验收。Linux 64 位生产制品矩阵与 Windows 发布复验留在各自验收范围。

- 隔离 MySQL 8.4.13 和 Redis 8.10.3 的 `init:full` 首次安装与幂等重跑均通过。实际覆盖帮助、预览、不接 Docker 的应用安装器、失败预检、单机注册登录、两个副本共享 Redis 会话、Worker 强杀恢复、迁移互斥和调度去重。缺失或错误配置的预检退出 1，竞争中的 `migrate --isolated=12` 返回 12，释放锁后迁移及重跑返回 0。两批服务夹具均已退出且无该批标签的容器残留。
- 另一份未注入测试命令的干净源码通过 `./artisan list --format=json`、`help route:list` 和 `route:list --json`。以 `standalone` 构建并复制的 `main` 也从不同工作目录通过 `main artisan` 的同一组命令。两者对不存在的 Artisan 命令都退出 1。无效 `APP_PORT` 和 `APP_LOCALE` 都产生明确诊断并退出 1。
- 默认无参数启动经环回 TCP 实测，源码和独立制品的 JSON GET `/up` 均返回 200 和 `{"status":"up"}`，HEAD 返回 200 和空正文。源码进程收到 SIGINT、独立制品收到 SIGTERM 后均以 0 退出，端口随即拒绝连接。本批用 SQLite 配置及 `sync` 队列隔离 HTTP 启停，Redis Worker 与调度由上面的初始化夹具覆盖。

构建与初始化由 `python3 -B tests/build_guard.py --workflow lr01-p0-macos --target-dir <项目内独占目录> -- sh <批次>/run-init.sh <干净源码>` 执行。进程入口用同一构建缓存和守卫执行 `python3 -B <批次>/process-check/verify.py all`。源码构建与独立制品构建均使用 Rust 1.95.0，独立制品采用 `cargo build --locked --offline --bin main --features standalone` 的 dev profile。原始证据见 `target/tmp/lr01-p0-macos/` 的 `init-full.log`、`init-full-commands.log`、`process-check/verification.log` 和 `process-check/commands.log`。进程脚本前两轮对诊断的大小写和配置键预期不符，失败日志保留，修正后全组重跑通过。

固定 Rust 骨架由同步 `main` 调用 `Application::run`。上游在创建多线程 Tokio runtime 前向进程环境导出 dotenv，空参数进入内建 `serve`，并直接接收 `route:list` 等命令。本地由 Tokio 入口交给 `run_application`，空参数进入应用 Runner，公开 CLI 使用显式 `artisan`；实测直接传 `route:list` 或未知模式仍以 2 返回用法。P0 记录该兼容边界。后续若接入上游运行入口，须保留已验的 Artisan 调用及相应退出语义，另核对 dotenv 的进程级传播、日志初始化时序和任务排空。[固定骨架入口](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/main.rs) · [固定框架 Console 入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/console.rs)

### 组合复验与用户套件安装修复

在 macOS ARM64、Rust 1.95.0 从 `59a57047306e99a6740da88dd06c6781b2f6b8b1` 独立归档。源码和独立制品的 HTTP／Artisan 退出码通过。19 项容器、启动及骨架实际消费者通过。独立制品的配置及路由缓存、SQLite 迁移与回滚、三语站点构建与浏览器检查通过。证据为 `target/tmp/lr01-combined-59a570473/{consumers,process,skeleton,docs}.log`。

同一提交的干净源码 `init:full` 首装进入 `init:resources` 后退出 1，报“生成函数 user 不存在或不唯一”。用户套件按源码精确匹配标准 API 路由，Prelude 改动后的默认导入未被识别。安装器现接受两种标准导入，并保留完整源码内容的比较及既有自定义用户处理器保护。默认 API 信息路由仍保留，套件按原流程添加受保护的用户接口。回归测试直接读取根骨架，也验证旧模板。初次失败日志为 `target/tmp/lr01-combined-59a570473/init.log`。

在同提交的新归档叠加此修复，通过构建守卫运行 `cargo test --offline --locked -p openrust-fortify --test install`，16 项通过。隔离 MySQL 8.4.13、Redis 8.10.3 验证 `init:full` 首装和幂等重跑，保留失败预检、双副本会话、Worker 强杀恢复、迁移互斥与调度去重。两批容器标签均检查无残留。证据为 `target/tmp/lr01-init-prelude/{fortify,init,init-full-commands}.log`。
