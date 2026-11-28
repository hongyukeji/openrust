# Windows 数据库与测试品牌复查

基线为 `c0dd8f5cd` 和 `18b8a5b6a`。两项均已包含在当前分支历史中。

| 位置 | 发现 | 处理与兼容影响 |
| --- | --- | --- |
| `vendor/openrust-framework/tests/{database_sql,database_schema,eloquent_encrypted_casts,eloquent_json_codec,urls}.rs` | `openrust-sql-`、`openrust-schema-`、`openrust-schema-cancel-`、`openrust-encrypted-`、`openrust-json-codec-`、`openrust-signed-files-` | 按用途命名测试临时路径。路径由各自测试创建、读取和清理，无应用或外部消费者。 |
| `docs/{en,zh-Hans,zh-Hant}/database/getting-started.md`、`eloquent/relationships.md` | TLS 条件、多态别名要求、关联识别规则中的品牌主体 | 三语直接说明行为，保留技术条件和示例。 |
| `vendor/openrust-framework/src/database/{events.rs,migrations/mod.rs,connectors/connection_factory.rs}` | 命名空间事件字符串、`vendor/openrust-*` 路径、PostgreSQL 未配置时的 `openrust` 库名 | 事件字符串由事件监听器订阅，迁移路径引用实际包目录，库名属于现有连接配置默认值。按公开契约和包身份保留。 |
| Eloquent 测试和示例、根配置和生成骨架、数据库验收脚本 | `openrust::` 导入、`APP_NAME=OpenRust`、从应用名派生的库名、已中性化的测试库前缀 | 保留包身份和应用可配置行为。 |
| 三语数据库入门文档的 Docker 示例 | `openrust/mysql57-ecdhe` 本地构建标签 | 候选标签为 `mysql57-ecdhe`。Docker Hub 的 `auth.docker.io` 连接超时，无法获取固定 MySQL 5.7 基础镜像。示例沿用原标签，待可取得镜像后实测构建并同步修改三语。日志为 `target/tmp/branding-docs-windows/mysql57-ecdhe.log`。 |

品牌检查通过，工具记录 51 处必要的运行或分发标识。VitePress 构建通过，3 项文档测试及三语各 116 个导航章节和 118 份 Markdown 内容检查通过。核对生成的 6 个页面包含更新后的连接条件及关系行为描述。日志为 `target/tmp/branding-docs-windows/docs-build.log`。Rustfmt 和 Git 差异检查通过。

Windows 首轮复验中四项测试删除 SQLite 文件时遇到错误 32。测试先断开连接，只对 Windows 文件共享冲突限时重试删除。Rust 1.95.0 默认环境复验中 `database_schema`、`database_sql`、`eloquent_encrypted_casts`、`eloquent_json_codec`、`urls` 分别报告 82、32、2、2、7 项通过。外部数据库环境变量未配置，依赖这些变量的测试分支未执行。日志为 `target/tmp/moderation-win-02f9871d9/branding-fixtures-final.log`。
