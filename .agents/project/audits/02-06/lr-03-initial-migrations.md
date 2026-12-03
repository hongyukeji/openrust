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

## 框架、骨架与生成器

- 应用骨架和 `make:cache-table` 复用框架的表定义。默认任务表由队列模块提供。默认用户迁移及 `make:migration` 使用异步迁移函数和编译期注册。生成器根据创建或修改命名判断目标表，保留已有文件保护。创建模板提供明确的撤销操作，其他模板可按需要添加。
- PostgreSQL、SQLite、SQL Server 的迁移和账本在同一连接的事务中执行。维持 MySQL/MariaDB 隐式提交及具名跨库的实际限制。需要 SQLite 专用重建会话的 Fortify 密码列迁移显式选择该路径。迁移和生成器注册仍沿用现有构建发现；未启用运行时源码扫描。
- macOS arm64、Rust 1.95.0，SQLite 运行迁移套件 15 项，MySQL 8.4.13 与 PostgreSQL 18.7 分别运行真实 Artisan 账本用例。SQLite 和 PostgreSQL 用数据库触发器拒绝账本的 INSERT 或 DELETE，确认结构与账本同时保留原状态，并可在解除故障后重跑。
- 三语静态检查、VitePress 构建、12 组浏览器入口与 6 组三语导航检查通过。
- `./artisan init:full` 使用干净源码、独立 MySQL 8.4.13 与 Redis 8。首次安装、单机注册登录、双副本共享会话、Worker 强杀恢复、迁移互斥与调度去重通过。幂等重跑保持应用密钥、定制路由、清单及迁移文件。首次构建触及磁盘停线，经守卫持锁清理产物后复跑通过。
- 全工作区格式及 Git 差异检查通过。全工作区严格 Clippy 报告 7 条本批未改动的诊断，位于 `auth_manager.rs`、`container/discovery.rs`、`foundation/application.rs` 和 `validation/validator.rs`。详见本批 `clippy.log`。
- Fortify 在隔离的 SQLite 上通过 Socialite 登录回归，实际检查密码列重建后可空、具名迁移账本和身份表。使用初始应用模型编译夹具，避免 `init:full` 验收生成的模型与测试自带实现重复。

## 前向迁移默认行为

- 沿用 `4f8e79c8a` 的异步入口、编译期注册和账本事务。按固定 Laravel Rust v0.1.3，将内置 `make:migration` 建表模板也改为只生成前向迁移。已有显式回滚继续可用，新迁移可自行注册撤销操作。
- 回滚、重置和刷新先核对本次选中的迁移。若选中前向迁移，开始撤销前报告具体文件名，保留同批表、数据和账本。用 `--path` 单独选中可逆迁移仍可执行。
- macOS arm64、Rust 1.95.0 上编译了实际生成的模板。SQLite 的 16 项迁移测试通过，MySQL 8.4.13 和 PostgreSQL 18.7 复验混合批次的回滚、重置、刷新、数据和账本保留，以及按路径回滚。PostgreSQL 再次通过账本写入和删除故障注入。
- 日志位于 `target/tmp/migration-refactor/forward-*.log`。
