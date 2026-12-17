# Artisan 历史占位命令去留方案

2026-12-17 已实现 7 项。剩余 14 项继续保留占位，供 Agent 核对并提出逐项建议，由开发者决定保留、实现或移除。

## 基线与建议

- 以[固定 Laravel Rust 框架和应用骨架](laravel-rebuild-baseline.md#laravel-rust-主基线)为主。上一轮在该基线未发现 21 项同名应用命令。Laravel PHP 13.40.0 及它使用的 Symfony Console 用于补充行为。命令来源和实际运行记录见[历史占位裁决账本](../audits/00-03/README.md#历史占位命令裁决)。
- 以 `f2f8914d1` 的命令表与 `9198b5a8d` 的验收为历史起点，当时默认列表有 21 个 `Planned` 主命令和 5 个别名。Pail、Tinker、AI 的实际命令由对应 feature 注册。
- `a7e852b95` 完成 [应用摘要与数据库检查](../audits/00-03/README.md#应用摘要与数据库检查)，`ef14f10a0` 完成[会话清理与中间件生成](../audits/00-03/README.md#会话清理与中间件生成)。Shell 补全和数据库监控通过后剩余 1 项按需评估，另有 13 项已有替代入口。这 13 项均来自 Laravel PHP，在开发者逐项决定前保留命令及别名。接手时按[对齐审计规范](../conventions.md#对齐审计与缺口闭环)核对最新源码、使用者和主线回归测试，并确认默认骨架、独立制品、应用命令与扩展边界。

## 逐项建议

| 命令 | 建议 | OpenRust 接手依据 |
| --- | --- | --- |
| `about` | 已验收 | 汇总应用版本、环境、缓存状态和驱动名称，无需连接外部服务。 |
| `db:show` | 已验收 | 复用 Schema 检查，按连接展示数据库类型、表和视图。 |
| `db:table` | 已验收 | 复用 Schema API 展示列、索引和外键。 |
| `session:garbage-collect` | 已验收 | 清理当前配置存储中的过期会话。自行过期的驱动返回明确结果。 |
| `make:middleware` | 已验收 | 复用生成器模板并添加模块声明。应用决定挂载位置。 |
| `completion` | 已验收 | 按当前应用的命令、公开别名和选项生成 Bash、Zsh、Fish、PowerShell 补全脚本。 |
| `db:monitor` | 已实现 | 通过写连接读取服务端统计，达到阈值时派发 DatabaseBusy。SQL Server 待实测。 |
| `model:show` | 暂留，待 LR-03 | 物理表信息由 `db:table` 负责。待类型化元数据稳定，再评估模型字段、关系、转换和作用域的公开查询。 |
| `db` | 有替代，待开发者决策 | 使用 `psql`、`mysql` 或 `sqlite3`。 |
| `docs` | 有替代，待开发者决策 | 直接访问开发者文档站。 |
| `config:publish` | 有替代，待开发者决策 | 套件使用 `vendor:publish --tag=…`，应用配置在 `config/` 维护。 |
| `make:cast` | 有替代，待开发者决策 | 用 Rust 类型和转换实现。需要普通类型骨架时用 `make:class`。 |
| `make:channel` | 有替代，待开发者决策 | 在 `routes/channels.rs` 声明频道和授权处理器，未装配广播路由时用 `install:broadcasting`。 |
| `make:config` | 有替代，暂留别名 `config:make` | 在 `config/` 新增模块并在 `config/mod.rs` 登记。 |
| `make:exception` | 有替代，待开发者决策 | 用 `make:class` 生成基础类型，再按用途实现错误行为。 |
| `make:queue-batches-table` | 有替代，暂留别名 `queue:batches-table` | 默认作业迁移已建 `job_batches`。 |
| `make:queue-failed-table` | 有替代，暂留别名 `queue:failed-table` | 默认作业迁移已建 `failed_jobs`。 |
| `make:queue-table` | 有替代，暂留别名 `queue:table` | 默认作业迁移已建 `jobs`。 |
| `make:scope` | 有替代，待开发者决策 | 在模型声明查询作用域，业务查询按分层规范落入 Repository。 |
| `make:session-table` | 有替代，暂留别名 `session:table` | 默认用户迁移已建 `sessions`。 |
| `make:view` | 有替代，待开发者决策 | 直接创建 Blade 模板，需要组件时用 `make:component`。 |

默认表的证据见[作业迁移](../../../database/migrations/0001_01_01_000002_create_jobs_table.rs)和[用户与会话迁移](../../../database/migrations/0001_01_01_000000_create_users_table.rs)。缺少默认表或需要自定义结构的应用继续用[通用迁移生成器](../../../docs/zh-Hans/database/migrations.md)。数据库诊断和会话维护优先复用[Schema 门面](../../../vendor/openrust-framework/src/database/schema/facade.rs)及[会话管理器](../../../vendor/openrust-framework/src/session/session_manager.rs)。

## 建议开发与验收顺序

1. **先分析并提交开发者决策。** 验证现有消费者是否通过列表、帮助、别名或自定义同名命令依赖这些入口，记录替代行为是否等价及变更影响。等待决策期间保留现状。开发者明确决定移除的条目才调整占位、对应别名和三语说明。实测源码与独立制品的 `artisan list`、JSON 列表、同名应用命令、未知命令帮助和退出码。Pail、Tinker 和 AI 验证 feature 关闭时不列出、开启时可执行。占位清理无需修改包发现或应用的命令注册能力。
2. **回填裁决和证据。** 三个按需项记录触发条件及归属批次。每批更新三语教程、[验收账本](../audits/00-03/README.md)和[待办](../todo.md)，保存实际 CLI 输出、退出码和相关组合，按[项目验收清单](../conventions.md#验收清单)检查后交付。
