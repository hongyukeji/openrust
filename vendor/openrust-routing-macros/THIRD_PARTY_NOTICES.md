# 第三方源码与许可

下列文件移植或参考了 Laravel Rust Framework。版本按各文件的移植记录列出，升级应用不会改变原始出处。

- [`7837d40d8`](https://github.com/laravel/rust-framework/tree/7837d40d8508957fd0e48a25d0087c851095fcc9) v0.1.3

| 包内文件 | 上游提交 | 对应实现或用途 | 版权与完整许可 |
|---|---|---|---|
| [`src/database_binding.rs`](src/database_binding.rs) | `7837d40d8` | JSON 派生的独立序列化／反序列化约束参考上游 | [MIT](LICENSE.sql-template) |
| [`src/database_row.rs`](src/database_row.rs) | `7837d40d8` | 行映射派生移植自上游 | [MIT](LICENSE.sql-template) |
| [`src/mailable.rs`](src/mailable.rs) | `7837d40d8` | 邮件派生宏 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/notification.rs`](src/notification.rs) | `7837d40d8` | 通知派生宏 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/queueable.rs`](src/queueable.rs) | `7837d40d8` | 队列任务派生宏 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/slack_markdown.rs`](src/slack_markdown.rs) | `7837d40d8` | Slack Markdown 宏 | [MIT](LICENSE-UPSTREAM.md) |
| [`src/sql_template.rs`](src/sql_template.rs) | `7837d40d8` | SQL 模板解析与展开移植自上游 | [MIT](LICENSE.sql-template) |
