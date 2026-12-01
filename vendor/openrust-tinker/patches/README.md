# Evcxr 兼容补丁

`evcxr-0.21.1.patch` 基于 Evcxr v0.21.1 的提交 `ace31b6c59c8b1280148424c4e3ee72eb5a71b72`，包含 `:quit` 的历史保存修正和 `--execute` 的求值退出码。上游源码按 MIT 或 Apache-2.0 许可提供。 [固定 Evcxr 源码](https://github.com/evcxr/evcxr/tree/ace31b6c59c8b1280148424c4e3ee72eb5a71b72)

在该提交的源码目录执行以下命令。将补丁路径替换为实际路径。

```sh
git apply --check /path/to/evcxr-0.21.1.patch
git apply /path/to/evcxr-0.21.1.patch
cargo build --locked --release -p evcxr_repl --bin evcxr
```

用 `artisan tinker --engine <可执行文件路径> --execute '21 * 2'` 指定构建结果。Windows 的可执行文件为 `target/release/evcxr.exe`，其他平台为 `target/release/evcxr`。

在项目根目录用 Python 3.9 或更新版本复跑单次求值验收。将 `ENGINE_PATH` 替换为兼容引擎路径。附加 `--artisan ARTISAN_PATH` 可经默认应用的真实 Artisan 入口运行。脚本为每个用例保留标准输出和错误输出。

```sh
python -B vendor/openrust-tinker/tests/execute_acceptance.py ENGINE_PATH target/tmp/tinker-execute-acceptance
```
