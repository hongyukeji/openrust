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

## 2026-12-16 函数命令与定时任务

以 `f4ce53842` 的独立源码为起点，macOS arm64、Rust 1.100.0。上文保留旧版历史。当前以 [应用骨架 v0.3.0](https://github.com/laravel/rust/tree/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/src/console) 和 [框架 v0.3.0](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L697) 为准。

- 导入与签名沿用 `console::{Console, command}`、`container::Inject`、`foundation::Inspiring` 和 `schedule::{self, Schedule}`。命令宏支持异步参数 `&mut Console`，调度宏允许函数与参数同名。`with_commands`、`with_schedule` 接受 `FnOnce(&mut Commands, &Config)` 或 `FnOnce(&mut Schedule, &Config)`，返回 Builder，回调可以捕获 Rc。
- 应用保留自己的目录布局。移除控制台路由文件和构建期 COMMAND 常量扫描。生成器维护嵌套模块声明。应用自动发现函数命令和每小时的 inspire 任务，保留原有引语署名及 ANSI 样式。应用仍可显式装配动态命令。
- 同步构造期按顺序执行回调，配置来自启动配置阶段。Provider 注册及自动发现后按原顺序安装声明。测试覆盖显式同名覆盖、跨线程类型约束、重复调用与自定义引语注入。`tests/console.rs` 中 official 模块直接消费只换包名的骨架命令，`app/console/mod.rs` 使用官方调度函数。
- 初测复现 E0726 和 E0618，已修复。无效选项按标准参数错误精确检查退出码 2。实际执行 `./artisan inspire`、`schedule:test --name=inspire`，`schedule:list --json` 仅一条 inspire，表达式 `0 * * * *`。独立项目生成 SendReport、Reports/ArchiveReport（指定 reports:archive）、Type 并重编译，三个命令的帮助与调用通过，拒绝重复覆盖及无效参数。完整安装夹具注入后重编译，命令和任务均列出。
- 从仓库根使用 `python3 -B tests/build_guard.py --workflow console-align --` 执行以下命令。生成相关操作只在独立源码内运行。

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --locked -p openrust
cargo test --locked -p openrust --test console --test feature --test startup --test container_registrar --no-fail-fast
cargo test --locked -p openrust-framework --test schedule_clock --test console_observation --no-fail-fast
cargo test --locked -p openrust-framework --test typed_queue_job scheduled_typed_jobs
node docs/tests/check_content.mjs
```

共 74 项通过（应用 9+16+27+4，框架 14+3+1），无失败。调度追踪夹具由父测试通过 --ignored --exact 启动，类型化队列只选定调度用例。三语各 117 个导航章节、119 个 Markdown 文件通过内容检查。独立基线与本次源码运行 check_branding.py 均有 137 条存量问题，按文件、原文与原因比对无增减，该检查未通过。未重跑完整安装、模型分层及 Webhook 的全流程，未验 Linux、Windows 和 IDE。日志位于 `target/tmp/console-align/` 下的 reg3.log、clippy.log、verify.log、framework2.log。
