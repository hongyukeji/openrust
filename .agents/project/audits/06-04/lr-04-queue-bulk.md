# LR-04 独立任务批量派发

开发中，尚未编译和验收。对照固定框架 7837d40d8 的 crates/queue/src/queue.rs、queue/dispatch.rs 和 queue/driver.rs，新增 bulk、PendingBulk 和驱动默认 bulk。复用 IntoJobs，按输入顺序返回 JobId，提交后按连续目标分组。同步、防抖和唯一任务走单条路径；数据库多行写入、Redis 脚本合并通知，需逐条事件时回退，SQS 复用 send_batch。自定义驱动默认依次 push。

待集中验收：HTTP、QueueFake、三库、Redis 与独立 Artisan Worker、SQS 回环、元组与迭代器、空输入、拒绝批次、事务回滚、队列覆盖、ID 与发送顺序、事件、上下文与加密、防抖、部分失败、三语文档。
