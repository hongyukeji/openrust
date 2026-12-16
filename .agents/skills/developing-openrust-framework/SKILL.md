---
name: developing-openrust-framework
description: 修改 OpenRust 核心、宏、容器、启动次序或审计 Laravel Rust 公开 API 差异时使用。
---

# 框架公开契约与启动生命周期

1. 在[固定基线](../../project/plans/laravel-rebuild-baseline.md)区分骨架调用点、框架定义与后续修复。对照[验收标准](../../project/conventions.md#对齐审计与缺口闭环)，逐个类型列出上游示例、本仓公开路径、当前调用方及差异。
2. 从[框架入口](../../../vendor/openrust-framework/src/lib.rs)检查重导出、宏展开路径及可见性。启动变更沿 [main](../../../main.rs)、[应用配置](../../../bootstrap/app.rs)、Provider 注册与引导追踪到 HTTP 和 Artisan，区分进程级状态与请求作用域。
3. 修改生成逻辑时同步模板、安装器与消费方。保留最小可见性，复查模块导航与编译；禁止靠手改生成文件、放宽权限或关闭检查消除提示。
4. 从应用或独立消费者编译固定版示例，只替换包名及必要路径。若需适配器或额外配置，登记差异。覆盖重复启动、注册失败、清理和退出码等受影响分支，按类型更新对应账本。
