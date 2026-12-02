# LR-01 应用服务注册

从本地 `master` 的 `5875e96fa` 接续，在 Windows x64、Rust 1.95.0 核对应用注册对 Provider 绑定的覆盖，以及 HTTP 和 Artisan 的解析结果。

固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `ApplicationBuilder::with_services` 通过 `Registrar` 在 Provider 注册结束后添加应用绑定，同类型绑定后者生效。OpenRust 使用 `ApplicationBuilder::registered` 和 `app.container()` 在非延迟 Provider 的注册与启动之间执行应用注册。容器的 `instance`、`bind`、`singleton` 及相应异步工厂承担注册和解析。沿用本地入口，覆盖行为与上游对应。独立 Facade 缓存及 Rust 编译期发现契约单列核对。[上游构建器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/mod.rs#L504) · [上游 Registrar](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/container/registrar.rs#L452)

根应用 `container_lifecycle` 五项通过。新增用例确认应用回调先看到 Provider 的原绑定，替换后 HTTP 处理器和 Artisan 命令均收到应用实现。原有 TCP 与 CLI 用例覆盖应用隔离，失败用例验证 Provider 注册失败阻止启动并保留错误来源。TCP 夹具显式设置 BCP 47 语言，错误断言按现行启动诊断核对。框架 `alignment_services` 的构建器用例通过，覆盖 transient、singleton、scoped 工厂和回调顺序。三语容器文档已同步。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust --test container_lifecycle --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test alignment_services --jobs 3 builder_bindings_and_hooks_follow_provider_lifecycle_and_scopes
node docs/tests/check_content.mjs
```

日志为 `target/tmp/lr-01/container-lifecycle.log` 和 `target/tmp/lr-01/container-builder.log`。
