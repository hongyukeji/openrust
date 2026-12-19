# Windows 数据库与测试品牌复查

基线为 `c0dd8f5cd` 和 `18b8a5b6a`。两项均已包含在当前分支历史中。

## 启动、搜索与 Webhook 验收变量

2026-12-19，Windows x64，基于 `86f9d8640` 归档及 `e4e67dbb3` 的工作流修复，Rust 1.99.0 使用原锁文件。以下均为内部测试入口，不影响应用配置、安装模板、数据库结构或用户数据。

- `tests/local_startup_callbacks.rs` 与 `vendor/openrust-framework/tests/search_write_sync.rs` 分别使用 `TEST_STARTUP_CACHE_CHILD`、`TEST_SEARCH_WORKER_FIXTURE`，父子进程共用同一个常量。
- `tests/webhooks_topology_acceptance.py` 只接受 `TEST_WEBHOOK_TOPOLOGY_*`。从历史命令移除额外前缀后再运行。遇到带前缀的变量时明确报错，避免悄悄跳过指定场景。七个开关分别验证缺省、0、1、空值、2、带前缀、两种写法混用，共 49 项。实际命令另验旧前缀、非法值和缺少依赖的 FAILOVER 均以状态 1 退出。
- 通过 `tests/build_guard.py` 执行 `cargo test --locked -p openrust --features webhook-client,webhook-server --test webhooks_app --no-run`，将同一测试程序传给上述拓扑脚本。SQLite 单节点通过，隔离 MySQL 8.4.13 开启 FILE_CACHE 后双 Artisan 仅入队一次，隔离 PostgreSQL 18.7 开启 OUTAGE 和 SCALING 后主库断连拒绝写入、恢复和 2→3→1 节点交接通过。三组均运行 HTTP、Artisan 和独立 Worker。未复验跨主机、托管存储或 Redis 故障切换。
- 稳定版 1.100.0 严格 Clippy 覆盖整个工作区的全部目标。按 edition 分批执行 `rustfmt --check`，42 个成员、863 个目标入口通过。`.agents/project/tools/check_branding.py` 通过，保留 65 行来源、许可与外部契约。

- `cargo test --locked --offline -p openrust -p openrust-framework --test local_startup_callbacks --test search_write_sync` 通过启动 3 项、搜索 6 项实际用例，包含延迟配置缓存子进程和共享 SQLite 的两次独立搜索 Worker。默认环境中另有两个数据库入口提前返回。分别在 `tests/mysql_acceptance.py` 与 `tests/postgres_acceptance.py` 里映射 `TEST_SEARCH_{MYSQL,POSTGRES}_URL` 并开启对应的 `REQUIRE_SEARCH_*`，单独执行 `mysql_model_write_sync` 与 `postgres_model_write_sync`，各通过 1 项。隔离容器已回收。

日志位于 `target/tmp/rel-win-flow-86f9/`，见 `brand-recheck.log`、`topology-flags.log`、`wh-*.log`、`test-brand.log`、`search-*.log`、`clippy-brand.log`、`fmt-brand.log`。

## 早期数据库与文档复查

| 位置 | 发现 | 处理与兼容影响 |
| --- | --- | --- |
| `vendor/openrust-framework/tests/{database_sql,database_schema,eloquent_encrypted_casts,eloquent_json_codec,urls}.rs` | `openrust-sql-`、`openrust-schema-`、`openrust-schema-cancel-`、`openrust-encrypted-`、`openrust-json-codec-`、`openrust-signed-files-` | 按用途命名测试临时路径。路径由各自测试创建、读取和清理，无应用或外部消费者。 |
| `docs/{en,zh-Hans,zh-Hant}/database/getting-started.md`、`eloquent/relationships.md` | TLS 条件、多态别名要求、关联识别规则中的品牌主体 | 三语直接说明行为，保留技术条件和示例。 |
| `vendor/openrust-framework/src/database/{events.rs,migrations/mod.rs,connectors/connection_factory.rs}` | 命名空间事件字符串、`vendor/openrust-*` 路径、PostgreSQL 未配置时的 `openrust` 库名 | 事件字符串由事件监听器订阅，迁移路径引用实际包目录，库名属于现有连接配置默认值。按公开契约和包身份保留。 |
| Eloquent 测试和示例、根配置和生成骨架、数据库验收脚本 | `openrust::` 导入、`APP_NAME=OpenRust`、从应用名派生的库名、已中性化的测试库前缀 | 保留包身份和应用可配置行为。 |
| 三语数据库入门文档的 Docker 示例 | `openrust/mysql57-ecdhe` 本地构建标签 | 候选标签为 `mysql57-ecdhe`。Docker Hub 的 `auth.docker.io` 连接超时，无法获取固定 MySQL 5.7 基础镜像。示例沿用原标签，待可取得镜像后实测构建并同步修改三语。日志为 `target/tmp/branding-docs-windows/mysql57-ecdhe.log`。 |

品牌检查通过，工具记录 51 处必要的运行或分发标识。VitePress 构建通过，3 项文档测试及三语各 116 个导航章节和 118 份 Markdown 内容检查通过。核对生成的 6 个页面包含更新后的连接条件及关系行为描述。日志为 `target/tmp/branding-docs-windows/docs-build.log`。Rustfmt 和 Git 差异检查通过。

Windows 首轮复验中四项测试删除 SQLite 文件时遇到错误 32。测试先断开连接，只对 Windows 文件共享冲突限时重试删除。Rust 1.95.0 默认环境复验中 `database_schema`、`database_sql`、`eloquent_encrypted_casts`、`eloquent_json_codec`、`urls` 分别报告 82、32、2、2、7 项通过。外部数据库环境变量未配置，依赖这些变量的测试分支未执行。日志为 `target/tmp/moderation-win-02f9871d9/branding-fixtures-final.log`。
