# LR-01 套件发现与资源发布

从本地 `master` 的 `da26e51e6` 在 Windows x64 接续。固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 要求应用显式注册 Provider。OpenRust 支持显式注册，也允许套件在 Cargo 元数据中选择编译期发现。应用用 `build.rs` 生成清单，经 `with_packages` 加载 Provider，套件可用性由实际链接的 crate 和 feature 决定。运行时 `package:discover` 导出当前编译清单。[上游套件开发](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/packages.md#installing-a-package)

Rust 1.95.0 编译独立套件宿主，分别采用默认启用的 `package` feature 和 `--no-default-features`。用空 PATH 从 crate 外按真实 TCP 和 Artisan 验收。启用时验证重命名依赖的 Provider 和 Rust 别名、HTTP 路由、配置覆盖、视图和翻译、命令、SQLite 迁移及回滚、清单导出和清理。`vendor:publish --tag=probe-assets` 发布嵌入文件，重复运行保留应用文件，`--force` 恢复套件内容。关闭时验证旧清单无法恢复路由或命令、发布目标不生成、重新导出的清单为空。测试夹具补齐 BCP 47 配置，兼容 Windows 管道并在清理前关闭 SQLite 连接。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.95.0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:PYTHONUTF8 = '1'
$fixture = 'vendor/openrust-framework/tests/fixtures/package'
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo build --offline --locked --manifest-path "$fixture/app/Cargo.toml" --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- cargo build --offline --locked --no-default-features --manifest-path "$fixture/app/Cargo.toml" --jobs 3
py -3 -B tests/build_guard.py --workflow lr-01-health -- py -3 -B "$fixture/verify.py" target/tmp/lr-01/package-enabled.exe target/tmp/lr-01/package-disabled.exe
node docs/tests/check_content.mjs
```

首次运行可复制根 `Cargo.lock` 至夹具后用 `--offline` 生成夹具锁文件。两次构建后分别保存 `package-probe-app.exe`，再运行消费者脚本。日志位于 `target/tmp/lr-01/` 的 `package-enabled-recheck.log`、`package-disabled.log` 和 `package-consumer.log`。本轮数据库证据限于 SQLite，目标扩展组合和其他驱动继续按 LR-05 与 REL-V01 验证。
