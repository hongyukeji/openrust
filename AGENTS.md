# OpenRust 应用与框架

本仓同时交付 Rust 应用骨架、框架源码和官方扩展。默认应用使用 Blade 和 API，Inertia 按需启用。

## 开始工作

- 阅读[项目指引](.agents/project/README.md)、[项目规范](.agents/project/conventions.md)及改动范围内的 `AGENTS.md`。接续任务先核对[当前交接](.agents/project/current.md)、[待办](.agents/project/todo.md)及对应验收记录。修改前检查分支、工作区和暂存区，保留并行改动。
- 设计与实现前按[方案调研与复用](.agents/project/conventions.md#方案调研与复用)核对[固定版本 Laravel Rust](.agents/project/plans/laravel-rebuild-baseline.md) 和本仓 `main`，按需联网调研 GitHub 热门项目及相关生态。优先复用框架能力和经实践验证的组件，遵循本项目的命名、目录结构和使用习惯。Laravel PHP 仅作补充。
- 仅 IDE 报错时，按 [Rust 惯用写法与 IDE 诊断](.agents/project/conventions.md#rust-惯用写法与-ide-诊断)复验本仓和上游源码，避免为误报改写惯用代码。
- 只处理任务范围内的改动。按[对齐审计与缺口闭环](.agents/project/conventions.md#对齐审计与缺口闭环)逐项验证名称与导入、签名、默认调用、生命周期和官方示例。登记并处理绕行暴露的缺口，同名搜索或功能等效不足以证明对齐。

## 项目布局

- `main.rs` 启动进程，`lib.rs` 组织应用模块，`bootstrap/app.rs` 装配应用。配置在 `config/`，Web、API 和频道入口在 `routes/`。应用命令在 `app/console/commands/`，调度定义在 `app/console/mod.rs`。
- `app/http/` 按资源组织精简控制器和中间件。模型、具体查询与业务流程遵循[分层规范](.agents/project/conventions.md#模型数据库访问与业务服务分层)。迁移和填充在 `database/`，视图和前端源码在 `resources/`。
- `vendor/openrust-framework/` 提供通用机制，官方扩展位于各自的 `vendor/openrust-*/`。应用测试按[职责](tests/README.md)放在根 `tests/<功能>/`，包测试放在所属 crate 的 `tests/`。新增回归使用 Rust 和 Cargo，独立测试须核对发现结果。构建守卫、版本及交付检查放在 `scripts/`。涉及重编应用或生成测试源码时，按[测试规范](.agents/project/conventions.md#代码与测试目录)在隔离快照中验收。
- `docs/` 面向应用开发者。计划、交接和验收证据归入 `.agents/project/`。遵循[品牌表述](.agents/project/conventions.md#品牌表述)和[代码注释与提示语言](.agents/project/conventions.md#代码注释与提示语言)，注释与未国际化的人类可读提示优先使用简体中文，保留协议和机器可读契约。

## 常用命令与验收

构建及验收统一从仓库根通过[构建守卫](.agents/project/conventions.md#构建产物管理)运行。同一任务沿用稳定、独占的工作流名和缓存，用 `--source` 选择已准备好的隔离源码。新缓存默认精简开发和测试调试信息。以下示例分别用于日常包检查、交付前全仓检查和自定义命令。`./scripts/check` 转发至 `scripts/build_guard.py`。原生 Windows 用 `.\scripts\check.bat` 和 `artisan.bat`。

```sh
./scripts/check --workflow app-routes --source target/tmp/app-routes/src --package openrust --test welcome
./scripts/check --workflow app-routes --source target/tmp/app-routes/src --final-checks
./scripts/check --workflow app-routes --source target/tmp/app-routes/src -- ./artisan route:list
```

- 同一工作流的连续短命令优先用 `--batch -- 命令一 --next 命令二`，逐条执行并在首个失败时停止。新缓存默认按[构建产物管理](.agents/project/conventions.md#构建产物管理)回收超预算的冷增量目录，避免每轮另建缓存。
- 开发中定向重跑可给 `--package` 加 `--test-only`。同一制品复用到多库和浏览器验收，按功能组合集中构建。一次性副本用 `--disposable` 并在子命令的 `TMPDIR` 内创建，结束自动回收。跨步骤源码、缓存和日志放在其外。交付前仍需完整验收。
- 启动用 `cargo run --locked`，查看命令用 `./artisan list`。引导安装用 `./artisan install:init`，完整安装用 `./artisan install:full`。安装会修改应用，在隔离源码中验收。
- Rust 改动按[验收清单](.agents/project/conventions.md#验收清单)先验证受影响的包、测试及消费者，交付前在最终源码上执行全仓格式与严格 Clippy。另验真实 HTTP、Artisan 或 Worker 入口及失败路径、公开契约和相关 feature 组合，记录实测与未验范围。
- 临时目录、隔离快照、日志及构建产物限于根 `target/tmp/`。子进程继承项目内 `TMPDIR`，Cargo 使用独占 `CARGO_TARGET_DIR`。已有外部产物待安全停用后同盘迁入，禁止复制整份缓存或借外部软链继续写入。
- 保持正常并发、增量编译和缓存复用。触及 32 GB 停线时协调停止构建，核对归属与占用，取得 Cargo 锁后由守卫自动清理本项目全部构建产物和可弃置测试产物，无需另行确认。保留源码、未提交工作、日志、依赖下载、独立交付文件、业务数据库与持久卷，复查空间后继续。无需查询账户额度，不设额度百分比停线，不因额度不可读停工。

## 开发与交付

- 复用现有框架能力。按[可选扩展与驱动](.agents/project/conventions.md#可选扩展与驱动)由框架处理条件编译和自动装配，应用源码不写 feature 分支。扩展负责人直接完成必要的核心改动和验收，仅在实际冲突或外部阻塞时协调。
- 遵循[版本兼容](.agents/project/conventions.md#版本兼容)，自 v1.0.0 起维护向后兼容。按[Git 操作](.agents/project/conventions.md#git-操作)复核归属与差异，相关验收通过后默认单独本地提交，不推送。遵从当次明确的只读、暂不提交或推送等要求。

## 按任务选用技能

只读取与当前工作有关的技能。跨领域改动按实际影响组合使用。

| 任务 | 技能 |
|---|---|
| 应用路由、控制器与业务流程 | [writing-openrust-apps](.agents/skills/writing-openrust-apps/SKILL.md) |
| 框架公开契约与启动生命周期 | [developing-openrust-framework](.agents/skills/developing-openrust-framework/SKILL.md) |
| 官方扩展、驱动与安装器 | [developing-openrust-extensions](.agents/skills/developing-openrust-extensions/SKILL.md) |
| 模型、查询与数据库迁移 | [database-and-models](.agents/skills/database-and-models/SKILL.md) |
| 请求输入与验证 | [validation-and-input](.agents/skills/validation-and-input/SKILL.md) |
| 身份认证、权限与频道授权 | [authentication-and-authorization](.agents/skills/authentication-and-authorization/SKILL.md) |
| 队列、缓存、事件与调度 | [queues-and-cache](.agents/skills/queues-and-cache/SKILL.md) |
| 回归测试与实机验收 | [testing-openrust](.agents/skills/testing-openrust/SKILL.md) |
| Inertia 页面与前端构建 | [inertia-frontend](.agents/skills/inertia-frontend/SKILL.md) |
| 三语开发文档与验收记录 | [writing-documentation](.agents/skills/writing-documentation/SKILL.md) |
| 应用骨架及附带框架升级 | [upgrading-openrust](.agents/skills/upgrading-openrust/SKILL.md) |
