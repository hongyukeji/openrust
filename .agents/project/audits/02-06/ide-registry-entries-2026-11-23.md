# 注册清单入口的 IDE 可见性

## 2026-12-15 迁移宏接入后复核

基线 `e738c08bd`。迁移清单已从早期的 `include!` 改为过程宏。宏解析可见性并生成 `pub(crate) const fn entries()`，`application.rs` 在同一 crate 声明 `bootstrap` 与 `database`。修改前，同级模块以常量及运行时方式调用的测试和工作区检查均通过。用户在 `bootstrap/app.rs:23` 看到的 E0603 属于编辑器诊断。隔离扫描未在该行复现，无法把成因唯一归到宏展开或本地索引。

按[项目规范](../../conventions.md#代码与测试目录)，在 [database/migrations/mod.rs](../../../../database/migrations/mod.rs) 直接声明同签名入口，由私有的 `discovered()` 提供宏发现、排序的迁移清单。未改变调用方或对外可见性。当前 RustRover 窗口中 `app.rs` 显示绿色检查，从 `entries` 跳转到该模块第 6 行。未改 IDE 配置或清理索引。

### 项目模型及验证

- RustRover 2026.2.4 与 Cargo 均使用根清单的 33 个成员，stable Rust/Cargo 1.100.0，macOS `aarch64-apple-darwin`。IDE 运行配置为 `run -p openrust --bin main`，应用库入口为 `application.rs`。导入元数据使用的 `--all-features` 与检查参数分开核对。IDE 的 Cargo Check 即时分析为关闭状态。
- 按 IDE 日志重跑 `cargo check --locked --workspace --all-targets --features openrust-blade-compiler/build,openrust-evm-wallet-vanity/default,openrust-evm-wallet-vanity/framework,openrust-framework/inertia,openrust-web3/default,openrust-web3/framework --keep-going`，使用 Cargo 自身的编译器调用，不加载 IDE 的 wrapper。修改前后均通过，覆盖 823 个目标。此组合另有 `Cargo.toml:115` 的可选依赖 `openrust-evm-wallet-vanity` 未使用提示，与访问权限无关。
- 补查默认应用库与 `main`、应用的 `localization-database,new-relic,translate,webhook-client,webhook-server` 组合以及 `openrust-evm-wallet-vanity` 的 `standalone` 二进制。四组检查按 Cargo 元数据中的目标源码路径去重，覆盖 828 / 828 个目标。`database_registries` 两项通过，`artisan_migrations_use_a_real_sqlite_ledger` 通过。三语文档构建、全仓格式检查及 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。
- 使用 [RustRover 命令行检查](https://www.jetbrains.com/help/rust/command-line-code-inspector.html) 在隔离副本中运行 `RsReferenceIsNotPublic`。改动前后均逐路径对上 Git 跟踪的 4,297 个 Rust 文件。另设一个仅存在于隔离副本中的私有函数越权调用，两轮均检出，该对照不计入下表。

| 检查范围 | E0603 | E0616 | E0624 |
| --- | ---: | ---: | ---: |
| 15 个测试及测试辅助文件 | 51 | 47 | 5 |
| 5 个 Fortify 模板文件 | 13 | 0 | 0 |

两轮 116 处位置相同。E0603 涉及 `User` 51 处、迁移 `entries` 12 处、`new` 1 处。迁移提示位于 `tests/database_registries.rs`、`tests/job_batches.rs`、`tests/migrations.rs`、`tests/schema_comments.rs`、`tests/support/sms/worker_app.rs`。这些测试用 `#[path]` 将应用源码纳入各自的 crate。Fortify 测试还用 `include!` 在同一模块引入私有字段。编译器依赖文件可追到全部 20 个文件，所验组合没有对应编译错误。保留这些诊断供后续 IDE 版本复核，不扩大权限或关闭检查。

本机日志和逐行清单在 `target/tmp/rr-*.log`、`target/tmp/rr-remaining.tsv`。文件遍历不代表覆盖全部条件编译分支、所有模板安装后的项目、其他平台或全部 IDE 检查项。

## 2026-11-23 问题与修复

用户截图中，RustRover 将 `database::migrations::entries()` 标为私有，但生成文件已声明 `pub(crate)`。现场复现该红线；原生成入口在 Rust 编译器下可以跨同级模块调用，问题出在 IDE 对 `include!` 生成函数的可见性解析。

迁移和 Seeder 的 `pub(crate) const fn entries()` 固定声明在各自正式 `mod.rs` 中；`build.rs` 继续生成原模块声明，清单数据分别放入 `migration_entries.rs` 与 `seeder_entries.rs`，由入口按表达式包含。模块层级、导入路径、const 调用、清单内容与排序均沿用现有机制。没有扩大为 `pub`，没有关闭检查或编辑 target 中的生成文件。

参考 [Cargo 构建脚本代码生成](https://doc.rust-lang.org/cargo/reference/build-script-examples.html#code-generation)和 [`include!` 表达式／条目规则](https://doc.rust-lang.org/std/macro.include.html)。沿用现有 OUT_DIR 机制，未引入新依赖或额外注册流程。

### 2026-11-23 验收

隔离源码与日志：`target/tmp/database-registry-ide-20261123/`；构建缓存复用 `target/tmp/model-fields-sync-20261123/cargo-target`。所有 Cargo 命令使用 Rust 1.94.0，经 `tests/build_guard.py` 设置项目内 TMPDIR 和独占目标目录。

- `build-main.log`：真实主应用 `cargo build --bin main` 成功。
- `test-final.log`：2项消费者测试通过，从同级模块在 const 和运行时上下文调用两个入口，核对迁移文件和注册内容。
- `discovery-add.log`、`discovery-remove.log`：只在隔离源码添加、删除探测迁移，两轮各2项通过；生成清单随文件变化更新，无需手工注册。两轮生成内容分别保留为 `discovery-add-generated.rs`、`discovery-remove-generated.rs`。
- `list-final.log`、`migration-help-final.log`：真实二进制执行 `artisan list --raw` 与 `artisan help migrate`，均以0退出。未执行数据库迁移或Seeder，不触碰现有数据库。
- RustRover现场确认启动文件由红色1项错误变为绿色检查；跳转直接定位到正式 `database/migrations/mod.rs` 中的函数声明。截图为 `rustrover-bootstrap.jpeg`。未关闭检查、清空IDE缓存或重启IDE。
- `accepted-inputs.json`：4份本批Rust源码／测试与验收快照一致；Rustfmt及差异检查通过。

探索性测试曾额外要求 const 引用与运行时引用的指针身份相同；新旧实现均未满足此断言，见 `test.log`、`baseline-pointer-check.log`。指针身份不是原接口承诺，最终测试核对可见性、const签名、清单内容与文件发现行为；未将探索性失败计为通过。原实现的编译成功也确认此问题不是缺少Rust访问权限。

生成文件的“不要编辑”黄色提示属于正常提示，不需要移除。以后修改生成逻辑应修改 `build.rs`；装配入口的可见性固定在正式源码。对应原则已补入项目规范的“代码与测试目录”。

此前验收结束时未暂存、提交或推送；用户随后授权单独本地提交本批修复，未授权推送。没有启动服务或临时Docker资源；隔离探测文件已直接删除，保留源码快照、验收记录及可复用缓存。结束可用空间约72.3 GiB。未扩展到Windows／Linux原生IDE或生产数据库验收。
