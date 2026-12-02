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

## HTTP 处理器参数

从 `9fc1b9a58` 接续。固定上游以 HTTP 提取器解析 `Inject<T>`，旧版 `origin/v0.x` 在 `vendor/openrust/framework/src/http/extract.rs` 优先使用请求作用域。当前路由适配器复用 `Request::with_container`、异步容器解析和既有响应转换。声明多个服务参数时按参数顺序解析。绑定错误沿用 `HttpError` 及应用异常上报。其他提取器与 `Inject<T>` 的混合签名及上游自定义错误状态映射仍待核对。[上游提取器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/container/mod.rs#L334)

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test service_discovery --test service_discovery_conflict --test form_request_unknown_fields --jobs 3
node docs/tests/check_content.mjs
```

Windows x64、Rust 1.95.0 共 7 项通过。HTTP 用例覆盖结构体、trait、同请求重复解析及缺失绑定的 500 和异常上报；既有 Form Request 回归通过。日志为 `target/tmp/lr-01/service-discovery-http.log`。

## Form Request 与 HTTP 服务注入

在 `1b87c9b25` 的基础上，混合签名现在支持最多 16 个参数，其中一个是 `ValidatedFormRequest<F>`，其余是 `Inject<T>`。表单可在任意位置，仍先校验表单并处理 Precognition，再按签名顺序解析服务。TCP 回归覆盖两个注入参数夹住表单、同一服务的实例共享，以及缺失首个服务时的 422、204 和 500。Windows x64、Rust 1.95.0 下按下方本地命令通过 14 项，日志为 `target/tmp/lr-01/service-discovery-multiple.log`。MySQL 和 Chromium 本批未重跑。

从 `55c02853e` 接续。上游 `Valid<T>` 使用请求体提取器，`Inject<T>` 使用请求元数据提取器。OpenRust 在同一处理器中支持一个 `ValidatedFormRequest<F>` 和一个 `Inject<T>`，实参顺序不限。沿用现有 Form Request 的验证及 Precognition 短路，先验证再解析业务服务。旧版提取器定义见 `origin/v0.x:vendor/openrust/framework/src/http/extract.rs`。

Windows x64、Rust 1.95.0 的 TCP 用例覆盖有效表单和服务、无效表单 422、有效 Precognition 204 及普通请求缺失服务 500。既有 Precognition 测试夹具补齐语言配置，定向本地回归 14 项与 MySQL 8.4.13 的写入隔离用例均通过。日志分别为 `target/tmp/lr-01/service-discovery-mixed-local.log` 和 `target/tmp/lr-01/service-discovery-mixed-mysql.log`。浏览器用例沿用独立夹具。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test form_request_unknown_fields --test service_discovery --test precognition_http --jobs 3 -- --skip precognition_does_not_persist_controller_writes_on_mysql_8_4
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B tests/mysql_acceptance.py -- cargo test --locked --offline -p openrust-framework --test precognition_http --jobs 3 precognition_does_not_persist_controller_writes_on_mysql_8_4
```

## 类型化配置段

从 `3de9f3259` 接续完成独立制品的替换值缓存往返。Windows x64、Rust 1.95.0 下，用 `--no-default-features --bin config-section-probe` 构建套件夹具中的独立二进制。验收脚本运行 `config:cache` 后将环境文件中的 API 前缀由 `v2` 改为 `v3`。新进程的 Artisan 配置读取和 TCP 路由先保持 `v2`，执行 `config:clear` 后均切换到 `v3`。两次启动均验证旧前缀返回 404。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$fixture = 'vendor/openrust-framework/tests/fixtures/package'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo build --locked --offline --manifest-path "$fixture/app/Cargo.toml" --no-default-features --bin config-section-probe --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B "$fixture/verify_config_section.py" target/tmp/lr-01-health/cargo-target/debug/config-section-probe.exe
```

日志为 `target/tmp/lr-01/config-section-cache-build.log` 和 `target/tmp/lr-01/config-section-cache.log`。夹具锁文件生成方式见[套件发现验收](lr-01-package-discovery.md)。

从 `be9c59880` 接续实现配置段整段替换。固定上游按返回类型选择内建配置段，并在应用配置回调前运行。OpenRust 以显式 `key` 标识仓库段，通过 `#[openrust::config::section(key = "api")]` 在应用基线加载后、Provider 注册前替换配置。集成测试验证旧字段移除、HTTP 前缀切换和 Artisan `config:show`。Windows x64、Rust 1.95.0 经构建守卫运行 `config_section_replacement`、`config_section_env` 和 `service_discovery`，共 4 项通过。替换值的独立制品配置缓存往返仍待验证。日志为 `target/tmp/lr-01/config-section-replacement.log`。[上游替换用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/config_sections.rs#L235)

从 `68eeb5605` 接续。环境字段支持 `separator` 字符串列表、`seconds` 和 `minutes` 时长及 `with` 字段读取。列表修剪空白并跳过空项，分钟转换溢出会报告环境变量名并拒绝启动。Windows x64、Rust 1.95.0 下，构建守卫运行的 `config_section_env` 和 `service_discovery` 共 3 项通过，见 `target/tmp/lr-01/config-section-formats.log`。内建配置段替换继续核对。

从 `e6839bf9b` 接续实现标量字段环境属性。派生段支持必填、可选、默认值及按声明顺序选择环境变量。首个存在的变量类型无效时启动失败。Windows x64、Rust 1.95.0 的 `config_section_env` 验证真实应用读取临时项目的环境文件、默认值、无效值和缺失变量。服务发现相关 3 项回归也通过。测试经构建守卫运行，见 `target/tmp/lr-01/config-section-env-consumer.log` 和 `config-section-env.log`。上游的列表、时长和自定义字段读取仍待对齐。

从 `5b4603003` 接续实现配置段派生发现。OpenRust 的 `#[derive(Section)]` 使用 `#[section(key = "...", load = ...)]` 将显式环境加载函数接到现有配置仓库。应用只发现已选 crate，显式配置优先，缓存启动复用已保存的配置。上游的逐字段环境属性与内建配置段替换继续核对。Windows x64、Rust 1.95.0 的 `service_discovery` 和 `service_discovery_conflict` 共 3 项通过，验证 HTTP 读取派生段、未选择 crate 时不加载及显式覆盖。日志为 `target/tmp/lr-01/config-section-derive.log`。[上游派生实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/core/src/section.rs)

从 `8a42f4f9a` 接续。固定上游将 `Section<T>` 用于服务依赖和 HTTP 参数。OpenRust 通过 `ConfigSection::KEY` 将 Serde 类型关联到现行配置仓库。每次解析读取当前应用的配置，缺失和类型不匹配交由现有依赖错误机制处理。上游的配置段派生注册和其他消费入口继续核对。[固定上游源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/config/section.rs)

Windows x64、Rust 1.95.0 下 7 项通过。HTTP 用例同时声明配置段和依赖该配置段的服务，验证两者均得到应用值，并在配置值类型错误时返回 500。既有 Form Request 回归和三语文档检查通过。构建守卫命令为 `py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test service_discovery --test form_request_unknown_fields --jobs 3`，日志为 `target/tmp/lr-01/config-section.log`。
## 服务工厂的容器参数

从 `e978eefc9` 接续。上游工厂取得可克隆的 `Container`，OpenRust 工厂借用当前的 `&Container`。框架直接传递正在解析该工厂的容器。HTTP 内核集成用例经路由确认，工厂显式解析的作用域实例与处理器直接注入的实例相同。Windows x64、Rust 1.95.0 下，构建守卫执行 `service_discovery` 和 `service_discovery_conflict` 共 3 项通过。日志为 `target/tmp/lr-01/service-container-argument.log`。[上游容器依赖](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/container/mod.rs#L153)
## 服务工厂的 HTTP 错误

从 `4e3227203` 接续。新增 `openrust::errors::Status` 派生，默认 HTTP 渲染从错误链读取状态。显式 HTTP 错误和应用注册的渲染器优先。Windows x64、Rust 1.95.0 的 `service_discovery` 和 `exception_handler_fake` 共 15 项通过，服务工厂的枚举变体状态返回 409，处理器的枚举默认状态返回 503。通过 `--skip mysql_ --skip redis_` 排除 8 项依赖服务的 Worker 测试。日志为 `target/tmp/lr-01/derived-http-status.log`。[上游派生实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/core/src/status.rs)

从 `dbba0a3a9` 接续。工厂失败链中的显式 `HttpError` 参与默认 HTTP 渲染，异常上报仍保留工厂错误链。HTTP 用例验证 503 与 `Retry-After`，按类型注册的渲染器返回 403，未绑定服务返回 500。Windows x64、Rust 1.95.0 的 `service_discovery` 和 `exception_handler_fake` 共 23 项返回通过，其中 8 项 MySQL／Redis Worker 用例因缺少对应环境变量提前返回。验收日志为 `target/tmp/lr-01/service-http-error.log`。[上游错误状态用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/container.rs#L390)
