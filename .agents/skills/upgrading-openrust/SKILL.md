---
name: upgrading-openrust
description: 将已有 OpenRust 应用骨架及随附框架源码升级到指定修订，评估定制差异并验证迁移与部署。
---

# 升级 OpenRust 应用

1. 核对起始和目标提交、`Cargo.lock`、已选功能与应用定制。根应用使用本地 `vendor/openrust-framework`，不同源码修订可能共享版本号，以提交定位实际实现。
2. 在项目内隔离源码快照准备目标修订。从目标根运行 `node .agents/skills/upgrading-openrust/scripts/docs-path.mjs`，用[定位脚本](scripts/docs-path.mjs)确认框架和文档对应。阅读返回目录下的 [升级指南](../../../docs/zh-Hans/prologue/upgrade.md)及目标修订的 [CHANGELOG](../../../CHANGELOG.md)，按版本顺序核对适用变化。
3. 逐项合入路由、Provider、环境配置、迁移、测试与扩展的必要变化，保留业务定制和对应锁文件。在隔离的数据库和存储副本验证持久化变化，避免直接操作部署数据。
4. 按[验收清单](../../project/conventions.md#验收清单)验证目标功能组合、格式、Clippy 和应用测试。检查 `./artisan route:list`、受影响的 HTTP 与 Worker。独立部署另从产物目录运行 `./main artisan route:list`。
5. 报告起止提交、已应用变更、实测范围、未验项及部署环境仍需执行的步骤。
