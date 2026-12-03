# OpenRust 项目指引

## 开发要点

- OpenRust 提供 Rust 应用骨架和框架源码。两部分均优先对齐官方 Laravel Rust，Laravel PHP 用于补充 Rust 上游未覆盖或未明确定义的能力与行为。对齐以固定版本的源码、文档和测试为依据。 [固定上游版本](plans/laravel-rebuild-baseline.md) · [项目规范](conventions.md#上游参考)
- 对齐审计按所属类型与公开入口逐项核对；扫描只提供线索，绕行暴露的缺口须同步处理，未完成逐项裁决和验收不得宣称模块完整对齐。见[对齐审计与缺口闭环](conventions.md#对齐审计与缺口闭环)。
- 每个功能簇实现前，先检查 `openrust-v0.x` 的对应实现和测试，提取符合当前契约的代码和回归用例。见[旧版实现复用](conventions.md#旧版实现复用)。
- 先按正式版确定目录、命名空间、公开名称、Artisan 契约和文档入口，再按交付计划的依赖顺序实现。分别记录骨架定稿、实现完成和验收通过。见[骨架与开发顺序](conventions.md#骨架与开发顺序)。
- 默认应用 Provider 不提前接入可选扩展或示例业务；包服务与迁移归所属包 Provider，经已有包发现启用。见[默认应用与扩展装配](conventions.md#默认应用与扩展装配)。
- 应用代码放在根应用的对应目录，框架源码放在 `vendor/openrust-framework/`。测试代码单独放在所属应用或 crate 的 `tests/` 目录。见[代码与测试目录](conventions.md#代码与测试目录)。
- 数据库访问、模型与业务服务各司其职，保留 Active Record 公开契约；实现与复核遵循[分层规范](conventions.md#模型数据库访问与业务服务分层)，不将具体查询或整套业务流程堆入模型文件。
- `docs/` 面向应用开发者，保留用法和实际支持限制；计划、进度、代理交接与验收证据归入本目录对应主题。见[文档规范](conventions.md#文档规范)与[文档站维护指南](guides/documentation.md)。

- Rust 标识符按原生命名统一，机制与行为仍按固定基线验收；旧大小写保留要求已被替代。迁移范围、顺序与验收边界见[命名统一计划](plans/archive/rust-naming-unification.md)。

- 日常开发和测试使用较新的稳定版 Rust，代码和依赖兼容 `rust-version`，发布前使用最低支持版本实际构建和测试。见[验收清单](conventions.md#验收清单)。
- 已授权任务完成并通过相关测试／检查后默认单独本地提交，不推送；当次任务的明确例外优先。见[Git 操作](conventions.md#git-操作)。

## 阅读路径

[项目进度](progress.md)记录最近交付与验收停点，[当前交接](current.md)说明接手条件，[待办](todo.md)维护未完成任务及验收标准。历史验收按对应的源码组合追溯。

- [项目规范](conventions.md)提供完整的开发、文档与验收规则。
- [Laravel Rust 对齐方案](plans/laravel-rust-alignment.md)列出当前功能簇、依赖顺序和验收条件。[项目计划](plan.md)保留仍有效的专项和旧版复用路径，[旧分批交付归档](plans/archive/laravel-php-delivery.md)保留历史编号和验收入口。
- [已完成计划归档](plans/archive/README.md)保留原方案、验收入口和后续发布边界。
- [当前交接](current.md)记录验收结果、开发停点和恢复条件。
- [项目上下文](context.md)保存 AI 代理跨对话接续所需的背景、已确认决定和待确认事项。
