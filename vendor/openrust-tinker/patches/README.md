# Evcxr 兼容补丁

`evcxr-0.21.1.patch` 基于 Evcxr v0.21.1 的提交 `ace31b6c59c8b1280148424c4e3ee72eb5a71b72`，包含 `:quit` 的历史保存修正和 `--execute` 的求值退出码。同时参考 [Evcxr 的构建产物解析](https://github.com/evcxr/evcxr/blob/6ac1c87dd37603cce2e054025bbbf416c33c41e2/evcxr/src/module.rs)，按 Cargo 报告的目标名和文件名定位动态库，兼容产物不在 `debug/deps` 的工具链。上游源码按 MIT 或 Apache-2.0 许可提供。 [固定 Evcxr 源码](https://github.com/evcxr/evcxr/tree/ace31b6c59c8b1280148424c4e3ee72eb5a71b72)

Artisan 生成求值工作区并复制应用锁文件时，会将副本路径交给兼容引擎。引擎在无依赖求值及 `:dep` 临时探测完成后恢复该副本，随后由 Cargo 按实际求值依赖解析。原应用锁文件只读。

Windows 引擎将编译器实际选用的 Rust 动态标准库目录加入求值子进程的搜索路径。正常启动沿用调用者的 `PATH`。

在该提交的源码目录执行以下命令。将补丁路径替换为实际路径。

```sh
git apply --check /path/to/evcxr-0.21.1.patch
git apply /path/to/evcxr-0.21.1.patch
cargo build --locked --release -p evcxr_repl --bin evcxr
```

用 `artisan tinker --engine <可执行文件路径> --execute '21 * 2'` 指定构建结果。Windows 的可执行文件为 `target/release/evcxr.exe`，其他平台为 `target/release/evcxr`。

按[真实引擎验收](../tests/README.md)复跑独立引擎和 Artisan。若手动启动的引擎无法加载 Rust 动态标准库，可在本次进程的动态库搜索路径加入 `rustc --print target-libdir` 输出的目录。macOS 用 `DYLD_LIBRARY_PATH`，Linux 用 `LD_LIBRARY_PATH`。验收入口会自动加入该目录。
