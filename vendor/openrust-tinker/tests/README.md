# Tinker 验收

按[补丁说明](../patches/README.md)构建 Evcxr，使用与应用一致的 Rust 工具链。准备不含 `.env`、`.git` 和构建产物的独占源码快照，先准备好离线依赖。在仓库根执行以下命令，替换快照及引擎路径。

```sh
export TEST_TINKER_ENGINE=/absolute/path/to/evcxr
./scripts/check --workflow tinker --source target/tmp/tinker/src -- cargo +1.99.0 test --locked --manifest-path tests/acceptance/Cargo.toml --test tinker_runtime -- --test-threads=1 --nocapture
```

原生 Windows 在 PowerShell 设置 `$env:TEST_TINKER_ENGINE` 为引擎的绝对路径，使用 `.\scripts\check.bat`。测试从快照构建带 `tinker` 的应用，自动清理临时工作区。输出和错误日志在守卫分配的 Cargo 目录旁的 `tinker-evidence/` 下。

- `engine_execute` 和 `artisan_execute` 各检查十组求值、错误退出和副作用。
- `workspace` 检查本地依赖、预载、两次会话的历史和启动失败后的目录清理。
- Unix 下 `terminal::interrupt_and_continue` 用伪终端中断长求值，再检查后续输入、退出和历史。
- `model::model_transaction` 在一次性应用副本内替换库入口，跨多次求值检查单例、命令白名单和事务，再以只读连接核对 SQLite 完整性、模型数据和触发器。同时核对求值依赖版本和未修改的应用锁文件。Windows 将 `rlib` 链入求值 DLL，其他平台共用应用动态库。保留验收数据库，自动删除应用副本。

Evcxr 会对求值工作区单独解析依赖。请提前准备离线依赖，包含当前 Rust 工具链的目标库。若本地已用同一快照和工具链单独构建启用 `tinker` 的应用，可设置 `TEST_TINKER_ARTISAN` 为本项目 `target/tmp/` 下的 `debug/main` 或 `release/main` 绝对路径，复用制品。Windows 文件名带 `.exe`。直接运行编译后的测试目标也须经过守卫，并使用与构建时一致的 Rust 工具链。
