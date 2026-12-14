# LR-04 队列状态计数

开发中，未编译或验收。对照固定框架 7837d40d8 的 crates/queue/src/queue.rs、queue/driver.rs、database.rs 和 redis.rs。新增 queue::manager、QueueManager 的 default_connection、connection_names 和 sizes、QueueSizes::total。仓内配置仓储动态读取默认名称，返回拥有所有权的 String。分项不全时返回 None，SQS 标记估算。

数据库以 Worker 领取条件统计到期和过期租约，取首个可领取 ID 的创建时间。Redis 用服务端时钟和 ZCOUNT 统计可领取任务，不移动任务，最早时间沿用就绪列表首项。

待集中验收：三库和 Redis 的延迟边界、租约回收前后、独立 Worker 与 queue:monitor JSON、HTTP 类型化读取、SQS 估算、同步与空驱动、自定义驱动只有总数、未知连接和三语示例。
