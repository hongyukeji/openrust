# 应用测试

从仓库根运行。macOS、Linux 使用 `./check`，原生 Windows 使用 `.\check.bat`。两个入口都调用 [构建守卫](tooling/build_guard.py)。同一任务复用独占工作流，修改项目的安装和生成测试需要隔离源码。

```sh
./check --workflow layout -- python3 -B tests/tooling/build_guard_test.py
./check --workflow layout -- python3 -B tests/tooling/rust_naming.py
./check --workflow app-http -- cargo test --locked -p openrust --test welcome
./check --workflow app-http -- cargo test --locked -p openrust --test feature
```

运行默认应用测试套件或单独运行 `--test passport_install` 前，请启动 Docker 并准备本地 `mysql:8.4` 镜像。Passport 安装测试通过 [MySQL 夹具](database/mysql_acceptance.py) 启动临时实例，在独立源码中安装、重编译并验证 Passport 和 Sanctum。已由该夹具启动时复用当次实例。缺少 Docker 或镜像时测试会报错，不会跳过或转用开发库。

## 放置位置

| 目录 | 职责 |
|---|---|
| `unit/`、`feature/` | 应用单测和功能测试，保留生成器使用的入口 |
| `foundation/`、`configuration/`、`installation/` | 骨架、容器、配置、环境及安装 |
| `console/`、`generators/`、`tooling/` | Artisan、代码生成、构建守卫和交付工具 |
| `http/`、`auth/`、`frontend/` | 请求、路由、身份、模板与前端 |
| `database/`、`cache/`、`queues/`、`storage/` | 数据库夹具、迁移、缓存、队列、存储 |
| `broadcasting/`、`notifications/`、`logging/`、`localization/` | 广播、通知、日志、翻译 |
| `admin/`、`moderation/`、`webhooks/`、`extensions/` | 后台、审核、Webhook、其他扩展及组合验证 |
| `support/`、`fixtures/` | 共享助手、宿主和静态夹具 |
| `upstream/` | 固定上游契约 |

## 新增与迁移

同一功能的不同语言脚本就近放置。包内部测试归所属 crate。功能目录下的独立 Rust 测试在根 [Cargo.toml](../Cargo.toml) 注册 `[[test]]`，以文件名去掉 `.rs` 为目标名，沿用 `cargo test --test <名称>`。上面的 `rust_naming.py` 会核对 Cargo 是否发现了这些目标及其路径。不要把独立测试直接并入一个进程。自动发现的 `unit/main.rs` 和 `feature/main.rs`、库内 `unit/mod.rs` 分别保留原入口。

历史账本中的命令对应当时提交。当前版本将 `tests/build_guard.py` 换成 `tests/tooling/build_guard.py`，数据库夹具放在 `tests/database/`。`admin_*`、`moderation_*`、`webhooks_*` 分别移入对应目录并去掉前缀。后台个人资料脚本为 `admin/account_profile.py`。
