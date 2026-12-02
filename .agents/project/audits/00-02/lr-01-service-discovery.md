# LR-01 异步服务工厂发现

从本地 `master` 的 `5f163c916` 接续，在 Windows x64 和 Rust 1.95.0 验证应用 crate 的异步工厂发现。固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 通过链接清单发现服务，在 Provider 注册后、应用注册回调前装配，并报告同 crate 中的重复类型声明。[上游 Registrar](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/container/registrar.rs#L648) · [上游属性宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/core/src/service.rs#L65)

OpenRust 新增 `#[singleton]` 和 `#[bind]` 的异步函数形式。依赖以 `Arc<T>` 参数解析，trait 投影使用 `as = dyn Trait`。应用构建器通过 `discover_services` 指定 crate，根骨架传入自身 crate 名。工厂复用容器异步注册与解析，显式应用注册可覆盖发现的绑定。同一 crate 重复选择只装配一次，重复类型声明在装配前报告两个工厂。结构体属性及上游 `Inject<T>` 参数仍待独立核对。

框架集成测试通过，验证 HTTP 请求解析 trait 服务、显式应用覆盖、未选择 crate 时不注册、瞬态与共享生命周期及重复类型启动失败。三语容器文档已同步。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test service_discovery --test service_discovery_conflict --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo build --locked --offline --bin main --features standalone --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B target/tmp/lr-01/routing-smoke.py
node docs/tests/check_content.mjs
```

日志位于 `target/tmp/lr-01/` 的 `service-discovery.log`、`service-discovery-skeleton.log` 和 `service-discovery-smoke.log`。

## 结构体字段和 Inject 参数

从 `fc5623c3e` 接续。两个服务属性现可用于具名、元组和单元结构体。`#[inject]` 字段解析容器依赖，其余字段使用 `Default`。异步函数参数和结构体字段共同支持 `Arc<T>` 与 `Inject<T>`，包含 trait 对象。HTTP 用例从具名结构体读取注入字段和默认字段，容器用例覆盖元组、单元结构体、缺失依赖错误和既有生命周期，重复类型启动失败用例通过。上游的直接 HTTP 参数提取、配置段及容器值参数仍待核对。[上游字段规则](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/core/src/service.rs#L111)

Windows x64、Rust 1.95.0 复用了上方两个测试目标，共 3 项通过。日志为 `target/tmp/lr-01/service-discovery-struct.log`。
