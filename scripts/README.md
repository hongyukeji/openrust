# 工程脚本

在仓库根目录执行。macOS 和 Linux 用 `./scripts/check`，原生 Windows 使用 `.\scripts\check.bat`。两个脚本根据自身位置定位仓库，向构建守卫转发参数，返回子命令的退出码。带空格的路径请加引号。

```sh
./scripts/check --workflow app-http -- cargo test --locked -p openrust --test welcome
./scripts/check --workflow tooling -- python3 -B scripts/build_guard_test.py
./scripts/check --workflow tooling -- python3 -B scripts/delivery_dependencies_test.py
./scripts/check --workflow tooling -- python3 -B scripts/rust_naming.py
```

```powershell
.\scripts\check.bat --workflow app-http -- cargo test --locked -p openrust --test welcome
.\scripts\check.bat --workflow tooling -- py -3 -B scripts/build_guard_test.py
```

- `build_guard.py` 和 `build_guard_windows.py` 在 Cargo 启动前管理磁盘保护、进程和缓存，使用 Python 标准库。工作流隔离和 32 GB 停线要求见[项目规范](../.agents/project/conventions.md#构建产物管理)。
- `rust_naming.py` 检查命名策略、Cargo 目标和编译器正反例。`workspace_versions.py` 验证工作区统一版本与独立应用版本。
- `delivery_dependencies.py` 和 `release_app_smoke.py` 负责交付依赖和发行应用冒烟验证。

应用回归和涉及多个构建组合的验收见[测试入口](../tests/README.md)。框架与扩展的回归由对应 crate 的测试目录维护。

## 准备环境文件跨平台夹具

先按[隔离验收](../tests/README.md)准备快照。以下命令输出可独立运行的 Cargo 项目目录，省略 `--prepare-only` 会直接运行测试并清理该目录。

```sh
./scripts/check --workflow test-matrix --source target/tmp/test-matrix/src -- cargo run --locked --manifest-path tests/acceptance/Cargo.toml --bin prepare-environment-file -- --prepare-only
```

## 数据库与 Redis 隔离夹具

`fixtures/mysql_acceptance.py` 和 `fixtures/postgres_acceptance.py` 负责临时容器的创建、就绪与回收。组合 Redis 时通过 `fixtures/settings_coordination.py` 调用。实际使用见[数据库验收规范](../.agents/project/conventions.md#日常数据库与缓存验收)。`fixtures/database_probe.rs` 是测试夹具生命周期时使用的子进程，由 Cargo 自动构建。

## API 文档导出

[docs/build_api.py](docs/build_api.py) 从干净源码导出 Rustdoc 和可追溯清单。[导出流程与独立 CLI 验收](../.agents/project/guides/documentation.md#可追溯-api-快照)分别覆盖完整工作区和临时消费者。

## 固定时区数据

按[PHP 时区规则](../vendor/openrust-framework/src/support/calendar/SOURCES.md)生成历史规则、标识符和缩写，再按[IANA 数据](../vendor/openrust-framework/resources/calendar/SOURCES.md)生成 TZif。两份生成器位于 `scripts/calendar/`，仍将产物、来源及许可保留在框架内。只在更新或验证固定基线时运行。

## 审计与固定来源

`scripts/audit/` 统一放置可复用的工程审计入口。历史验收快照和当时的调用记录保留在项目账本。

```sh
./scripts/check --workflow project-audit -- python3 -B scripts/audit/test_check_branding.py
./scripts/check --workflow project-audit -- python3 -B scripts/audit/check_branding.py
./scripts/check --workflow project-audit -- python3 -B scripts/audit/audit_brand_neutrality.py --output target/tmp/project-audit/brands.json
```

- `check_branding.py` 执行强制检查，`audit_brand_neutrality.py` 只列出人工复核线索。规则、反例和逐行裁决在 `.agents/project/audits/brand-*.json` 中。
- `rust_naming_inventory.py` 借助 rust-analyzer 输出命名清单到 `target/tmp/rust-naming/`，不改写源码。日常命名门禁仍使用 `scripts/rust_naming.py`。
- `prepare_precognition.py` 接收 `target/tmp/` 下的输出目录，并按固定清单下载、核验对照文件。`extension_reference_acceptance.py` 需要额外提供固定源码、原始 PHP 对照脚本及相应的 Docker 镜像。详见其 `--help`。

## Horizon 专用 Redis

[Horizon 进程测试](../tests/README.md#horizon-进程验收)会自动调用 `fixtures/horizon_redis.rs`。单独运行包中需要独占 Redis 的测试时，在同一隔离源码与工作流中先构建启动器，再让它执行测试。启动器只使用本机已有的 `redis:8`，分配回环端口、随机凭据和临时挂载，命令退出后核对本轮容器回收结果。

```sh
./scripts/check --workflow horizon-suite --source target/tmp/horizon-suite/src -- cargo run --locked --manifest-path tests/acceptance/Cargo.toml --bin horizon-redis -- cargo test --locked -p openrust-horizon --test configuration -- --ignored
```

### Webhook 制品许可

在干净源码中运行 [webhook-licenses](webhook_licenses.rs)，不带参数时核对锁文件、依赖校验和与两个包的许可原文。需要检查本地镜像或独立部署 ZIP 时，按制品实际启用的包重复传入 `--package`。未启用的包应从制品的 `licenses/` 排除。工具不拉取镜像，不执行 ZIP 内程序。

```sh
./scripts/check --workflow delivery --source target/tmp/delivery/src -- cargo run --locked --manifest-path tests/acceptance/Cargo.toml --features delivery --bin webhook-licenses -- --image openrust:local --package webhook-client
./scripts/check --workflow delivery --source target/tmp/delivery/src -- cargo run --locked --manifest-path tests/acceptance/Cargo.toml --features delivery --bin webhook-licenses -- --zip PATH_TO_ZIP --package webhook-client --package webhook-server --rust-copyright PATH_TO_COPYRIGHT
```

路径相对隔离源码或使用绝对路径。ZIP 必须提供构建工具链对应的 `COPYRIGHT-library.html`，镜像也可用相同参数核对。镜像检查使用其默认用户和只读、无网络容器。
