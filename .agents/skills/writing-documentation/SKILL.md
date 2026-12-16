---
name: writing-documentation
description: 编写 OpenRust 开发者教程、API 示例、三语导航，或整理开发规范、验收账本与交接时使用。
---

# 三语开发文档与验收记录

1. 先分清读者。[开发者文档](../../../docs/zh-Hans/README.md)写实际可用的操作、前提与限制。项目规范维护长期规则，技能只给任务判断和入口；待办、当前交接及验收证据按[项目指引](../../project/README.md)分开维护。
2. 用户可见契约变更同步 `docs/en/`、`docs/zh-Hans/` 和 `docs/zh-Hant/` 的对应章节。核对导航、显式锚点和交叉引用。用实际消费者验证公开导入、示例、选项与输出，区分默认功能和可选依赖。
3. 按[文档站指南](../../project/guides/documentation.md)选择内容检查、站点构建和浏览器验证。正文检查从根运行 `node docs/tests/check_content.mjs`。仅改内部规则时，核对引用、脚本、技能元数据、规则覆盖和差异即可。
4. 账本记录可复跑证据与未验边界。其他入口链接到对应记录；不要把历史进展复制进技能或应用教程。
