# 第三方源码与许可

下列文件移植或参考了 Laravel Rust Framework。版本按各文件的移植记录列出，升级应用不会改变原始出处。

- [`7837d40d8`](https://github.com/laravel/rust-framework/tree/7837d40d8508957fd0e48a25d0087c851095fcc9) v0.1.3
- [`fd92a5b7`](https://github.com/laravel/rust-framework/tree/fd92a5b76dab25a47380cf17b54190d990d608be) 跨度命名修订
- [`e67594d1`](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7) v0.3.0

| 包内文件 | 上游提交 | 对应实现或用途 | 版权与完整许可 |
|---|---|---|---|
| [`src/cache/memory.rs`](src/cache/memory.rs) | `7837d40d8` | 内存缓存存储 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/cache/string_store.rs`](src/cache/string_store.rs) | `7837d40d8` | 字符串缓存存储 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/console/markup/mod.rs`](src/console/markup/mod.rs) | `7837d40d8` | 对齐上游的控制台标记语法 | [MIT](src/console/markup/LICENSE-UPSTREAM.md) |
| [`src/console/progress.rs`](src/console/progress.rs) | `7837d40d8` | 改编自上游 console/progress.rs | [MIT](src/console/markup/LICENSE-UPSTREAM.md) |
| [`src/console/progress/update.rs`](src/console/progress/update.rs) | `7837d40d8` | 改编自上游 console/progress/update.rs | [MIT](src/console/markup/LICENSE-UPSTREAM.md) |
| [`src/console/unix.rs`](src/console/unix.rs) | `7837d40d8` | 订阅计数改编自上游 console/signals.rs | [MIT](src/console/markup/LICENSE-UPSTREAM.md) |
| [`src/database/server_error.rs`](src/database/server_error.rs) | `e67594d1` | 错误码与代理返回的固定消息对应上游 db/driver/error.rs | [MIT](LICENSE-UPSTREAM.md) |
| [`src/database/typed_query/template/json.rs`](src/database/typed_query/template/json.rs) | `7837d40d8` | JSON 集合元素的约束参考上游 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/database/typed_query/template/row/sqlite_temporal.rs`](src/database/typed_query/template/row/sqlite_temporal.rs) | `7837d40d8` | 改编自上游 db/neutral/temporal.rs | [MIT](LICENSE-UPSTREAM.md) |
| [`src/foundation/inspiring.rs`](src/foundation/inspiring.rs) | `e67594d1` | 默认引语集合与随机选择 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/foundation/observability/sql_sanitize.rs`](src/foundation/observability/sql_sanitize.rs) | `7837d40d8` | SQL 跨度内容清理 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/foundation/observability/sql_target.rs`](src/foundation/observability/sql_target.rs) | `fd92a5b7` | SQL 跨度操作与表名提取 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/http/client/fake.rs`](src/http/client/fake.rs) | `7837d40d8` | 基于上游的 HTTP 模拟器 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/http/client/native.rs`](src/http/client/native.rs) | `7837d40d8` | 原生请求构造及参数转换 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/http/client/request.rs`](src/http/client/request.rs) | `7837d40d8` | HTTP 请求构建 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/http/client/stream.rs`](src/http/client/stream.rs) | `7837d40d8` | 事件解析源自上游 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/http/download.rs`](src/http/download.rs) | `7837d40d8` | 原生响应沿用上游的文件名编码 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/mail/text.rs`](src/mail/text.rs) | `7837d40d8` | notifications/src/mail/text.rs + core/src/html.rs | [MIT](LICENSE-UPSTREAM.md) |
| [`src/mail/typed_fake.rs`](src/mail/typed_fake.rs) | `7837d40d8` | 类型化邮件测试替身 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notification/dispatch.rs`](src/notification/dispatch.rs) | `7837d40d8` | 通知派发 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notification/fake.rs`](src/notification/fake.rs) | `7837d40d8` | 通知测试替身 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notifications/slack/check.rs`](src/notifications/slack/check.rs) | `7837d40d8` | Slack 消息校验 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notifications/slack/interaction.rs`](src/notifications/slack/interaction.rs) | `7837d40d8` | Slack 交互数据 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notifications/slack/message.rs`](src/notifications/slack/message.rs) | `7837d40d8` | Slack 消息 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notifications/slack/route.rs`](src/notifications/slack/route.rs) | `7837d40d8` | Slack 投递路由 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notifications/slack/text.rs`](src/notifications/slack/text.rs) | `7837d40d8` | Slack 文本 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notifications/slack/typed_blocks.rs`](src/notifications/slack/typed_blocks.rs) | `7837d40d8` | Slack 类型化区块 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/queue/queueable.rs`](src/queue/queueable.rs) | `7837d40d8` | 队列任务持久化和模型恢复 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/queue/typed_middleware.rs`](src/queue/typed_middleware.rs) | `7837d40d8` | 类型化队列中间件 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/routing/redirect_target.rs`](src/routing/redirect_target.rs) | `7837d40d8` | 模板解析及检查基于上游的 routing/redirect.rs | [MIT](src/routing/LICENSE.redirect) |
| [`src/testing/workflow.rs`](src/testing/workflow.rs) | `7837d40d8` | 工作流测试支持 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/workflow/drivers/lazy.rs`](src/workflow/drivers/lazy.rs) | `7837d40d8` | 工作流驱动延迟初始化 | [MIT](src/workflow/LICENSE-UPSTREAM.md) |
| [`src/workflow/store.rs`](src/workflow/store.rs) | `7837d40d8` | 工作流存储接口 | [MIT](src/workflow/LICENSE-UPSTREAM.md) |
| [`src/workflow/store/memory.rs`](src/workflow/store/memory.rs) | `7837d40d8` | 工作流内存存储 | [MIT](src/workflow/LICENSE-UPSTREAM.md) |
