# LR-01 配置驱动的 Artisan 命令注册

从本地 `master` 的 `8f66ceb55` 接续，目标环境为 Windows x64、Rust 1.95.0。承接范围为 ApplicationBuilder 的命令注册与 Artisan 实际调用链。

固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `with_commands` 接收命令表和配置，在 Provider 注册后执行。应用命令覆盖同名套件命令。[上游 ApplicationBuilder](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/mod.rs#L691)

OpenRust 既有 `with_commands` 接收单参数函数，根骨架和扩展消费者都使用此签名。新增 `with_commands_config`，复用同一注册位置，向回调提供应用的配置 Repository，继续由命令表处理同名覆盖和别名冲突。两种构建器方法都设置同一个注册器，最后一次设置生效，现有消费者无需迁移。回调支持读取配置后的输出来选择和构造命令，也可向 Artisan 返回注册错误。回调须满足 `Fn + Send + Sync`，以适应尚未成功建立命令表时的重试。

Artisan 消费者回归覆盖 Provider 写入配置、应用命令覆盖同名套件命令、注册错误到 stderr 和非零退出码，以及既有显式注册函数和命令事件。三语 Artisan 文档同步说明配置入口和优先级。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo test --locked --offline -p openrust-framework --test console_observation --jobs 3
node docs/tests/check_content.mjs
```

测试日志为 `target/tmp/lr-01/commands-config.log`。
