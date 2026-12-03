# LR-03 初始迁移重构

2026-12-03。基于 `eed22fbe2` 的隔离应用源码验收。固定 [Laravel Rust Framework v0.1.3](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/migrations.md) 对照迁移函数、内置驱动表、编译注册和账本事务。按 [v1.0.0 前版本兼容规范](../../conventions.md#版本兼容) 把开发期间的增量结构并入初始迁移。

## 扩展初始结构

| 扩展 | 原文件数 | 当前文件数 |
| --- | ---: | ---: |
| 内容审核 | 19 | 9 |
| Webhook Client | 11 | 8 |
| Webhook Server | 17 | 8 |
| AI Gateway | 5 | 21 |

- 按表比较重构前后的 Blueprint 声明。四个扩展共 46 张表，字段类型、默认值、索引及外键声明一致。内容审核移除只为旧任务升级服务的预检，现行 Worker 的远端租约和实际回滚保护继续工作。Webhook 接收和发送的初始表包含重试、留存、附件、并发及诊断字段。Gateway 各表使用独立迁移，受理密钥、用量和 AI SDK 会话仍使用各自的具名连接。
- SQLite、实际 MySQL 8.4.13、PostgreSQL 18.7 通过内容审核的新库安装、重跑及迁移发布、HTTP 幂等、独立 Worker 和回滚保护。Gateway 三库通过发布 21 份迁移、同名应用覆盖、具名连接、安装两次、回滚和重新安装。
- Webhook 三库通过出站 HTTP、Worker、重试、崩溃恢复、留存及幂等到期。每种数据库另完成 148 个接收端 HTTP 请求、89 次独立 Worker，并验证附件、处理恢复及回滚保护。
- 日志位于 `target/tmp/migration-refactor/`。外部服务使用隔离数据库和本地模拟接收端。
