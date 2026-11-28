# AI SDK 与网关标识核对

以 `c0dd8f5cd` 和 `18b8a5b6a` 为基线，复查两个 AI 包的生产源码、包配置、生成资源、协议测试与三语 AI 文档。项目尚未发布，本轮无需迁移旧数据。

| 位置 | 原标识及处理 | 影响 |
| --- | --- | --- |
| 网关 `gateway.rs`、`usage.rs` 和 HTTP 测试 | 三处 `openrust.ai-gateway.*` 改用 `ai-gateway.*` | 作用域与会话归属摘要更新，写入方、读取方、断言同步 |
| SDK `media_queue.rs` | `openrust.ai.generate-media` 改为 `ai.media.generate` | 队列载荷与处理器同步 |
| SDK `events.rs`、`events/tool.rs` 和 `events/step.rs` | 自有事件名使用 `ai.agent.*`、`ai.tool.*` 和 `ai.step.*` | 类型和 `NAME` 调用入口沿用，类型化监听器使用新名称 |
| 网关 HTTP 测试 | `openrust-fixture` 改为 `image-edit-fixture` | 仅用于 multipart 边界 |
| 包清单、配置、迁移发布和三语文档 | 保留正式包名、Rust 导入路径、迁移发布包身份及上游协议来源 | 三语文档的事件示例引用类型或 `NAME`，自动获得更新后的标识 |

品牌检查通过。Windows SDK 工具测试 12 项、网关回退测试 6 项、网关 HTTP 测试 21 项通过。HTTP 套件有 3 个按定义忽略的条目，PostgreSQL 和 MySQL 的图片任务归属各通过一项定向验收。媒体任务的载荷构造和处理器注册共用同一个常量，独立队列工作进程的收发仍待补验。日志为 `target/tmp/moderation-win-02f9871d9/ai-branding-*.log`。
