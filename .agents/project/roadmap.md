# 项目路线图

按[Laravel Rust 对齐方案](plans/laravel-rust-alignment.md)实施。这里保留跨批依赖，当前停点见[项目进度](progress.md)，剩余事项和通过标准见[待办](todo.md)。

| 里程碑 | 前置依赖 |
| --- | --- |
| 应用装配与公开入口（LR-01） | 默认骨架、容器、包发现、HTTP 与 Artisan 为后续真实消费者提供装配入口。 |
| HTTP 与数据契约（LR-02、LR-03） | 依赖 LR-01。认证、路由模型与持久化的共同契约由两批合验。 |
| 核心服务与可选扩展（LR-04、LR-05） | 依赖各服务对应的 HTTP、容器、数据库与运行时契约。先验可复用接口，再验相关扩展组合。 |
| 三语文档与最终验收（LR-06、REL-V01） | 文档随实现验证。固定源码、依赖、feature 与目标平台后，验收实际交付组合。 |

前置契约稳定的独立工作可以并行。暂缓的多平台打包方案见[项目计划](plan.md#多平台二进制打包工作流暂缓)。

[旧阶段路线图](plans/archive/legacy-roadmap.md)保留原阶段号和交付单元的映射。原依赖、范围和验收入口见[旧分批交付归档](plans/archive/laravel-php-delivery.md)与[核心闭合账本](audits/core-closure-ledger.md)。
