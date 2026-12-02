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
