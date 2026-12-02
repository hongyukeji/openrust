# Laravel Rust 主基线与 Laravel PHP 补充基线

## Laravel Rust 主基线

2026-12-02 固定 Laravel 官方 Rust 框架与应用骨架的以下版本，用于优先核对 OpenRust 的应用骨架和框架源码，包括公开契约及运行行为。官方文档将当前版本标为 beta，核对具体接口时以对应固定源码和测试为依据。 [官方发布介绍](https://laravel.com/blog/introducing-laravel-for-rust) · [官方 Rust 文档](https://laravel.com/rust/docs)

| 用途 | 固定版本 | 提交 |
|---|---|---|
| 框架接口、运行机制与测试 | Laravel Rust Framework v0.1.3 | [`7837d40d8508957fd0e48a25d0087c851095fcc9`](https://github.com/laravel/rust-framework/tree/7837d40d8508957fd0e48a25d0087c851095fcc9) |
| 应用目录、启动入口与装配 | Laravel Rust 应用骨架 v0.1.2 | [`d72b9cec3a1ee5917950983e35148fff3f471321`](https://github.com/laravel/rust/tree/d72b9cec3a1ee5917950983e35148fff3f471321) |

## Laravel PHP 补充基线

核对日期为 2026 年 11 月 10 日。用固定源码和测试补充 Laravel Rust 未覆盖或未定义的应用结构与可观察行为。PHP 文档快照用于追溯原导航和补充上游契约。

| 用途 | 固定版本 | 提交 |
|---|---|---|
| 框架行为、默认值和测试 | [Laravel Framework v13.40.0](https://github.com/laravel/framework/releases/tag/v13.40.0) | [`1449bf241017087fbd38c118ecaabef3f6797fdc`](https://github.com/laravel/framework/tree/1449bf241017087fbd38c118ecaabef3f6797fdc) |
| 应用目录、配置和启动入口 | [Laravel 应用骨架 v13.11.0](https://github.com/laravel/laravel/releases/tag/v13.11.0) | [`06d016a364a37430eec9cbc52209adce3d7667ce`](https://github.com/laravel/laravel/tree/06d016a364a37430eec9cbc52209adce3d7667ce) |
| 历史文档导航 | Laravel 13.x 固定文档快照 | [`960eedf0911155ad16326ade49c0ea5d18eda0b8`](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/documentation.md) |

应用骨架独立发布。官方仓库没有应用骨架 `v13.40.0` 标签，现用 `v13.11.0` 的框架依赖约束为 `^13.17`，覆盖框架 `v13.40.0`。 [应用骨架依赖清单](https://github.com/laravel/laravel/blob/06d016a364a37430eec9cbc52209adce3d7667ce/composer.json)

## 框架 v13.39.0 至 v13.40.0

官方比较包含 47 个提交、105 个变更文件，其中 47 个位于 `tests/`。框架 `config/` 没有文件变化。下列差异用于补充核对 Laravel Rust 未覆盖或未定义的行为。 [官方版本比较](https://github.com/laravel/framework/compare/v13.39.0...v13.40.0)

| 范围 | 应核对的行为 |
|---|---|
| 并发进程 | 子进程任务的普通输出不能冒充结果。验收应覆盖伪造结果、校验失败和任务异常传播。 [上游安全修复](https://github.com/laravel/framework/pull/62297) |
| 数据库 | 核对嵌套事务的并发错误回滚到保存点、事务中丢失连接后的重连、`BelongsToMany::createOrFirst` 使用写连接，以及各数据库的查询和 Schema 差异。 [保存点修复](https://github.com/laravel/framework/pull/62248) · [重连修复](https://github.com/laravel/framework/pull/62211) · [写连接修复](https://github.com/laravel/framework/pull/62223) |
| HTTP 中间件 | 核对 `replace` 支持多个替换项，以及 `insertBefore`、`insertAfter` 的插入位置和执行顺序。 [替换接口](https://github.com/laravel/framework/pull/62230) · [插入接口](https://github.com/laravel/framework/pull/62261) |
| 队列与调度 | 核对任务运行时间超过设定阈值时的回调，以及定时任务已在其他节点执行时的跳过事件。 [队列时长回调](https://github.com/laravel/framework/pull/62141) · [调度时长回调](https://github.com/laravel/framework/pull/62233) · [调度跳过事件](https://github.com/laravel/framework/pull/62256) |
| 其他回归 | 随功能核对分页契约、Redis 标签缓存清除、图像验证默认规则、请求数据严格读取和加密广播频道。 [完整发布记录](https://github.com/laravel/framework/releases/tag/v13.40.0) |

## 文档导航核对

三语开发者文档以 Laravel Rust v0.1.3 固定章节的分组、顺序和术语为主。每章核对 OpenRust 的实际入口和支持范围。现有页面链接可复用。项目扩展及暂无上游对应的现有内容保留入口。 [官方 Rust 文档](https://laravel.com/rust/docs) · [固定 Rust 章节索引](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/documentation.md)

PHP 13.x 的历史章节索引固定在上表所列提交。它与 `59da4453c4a39816246a7450c93aef1f645abf66` 的索引相同。 [历史版本比较](https://github.com/laravel/docs/compare/960eedf0911155ad16326ade49c0ea5d18eda0b8...59da4453c4a39816246a7450c93aef1f645abf66)
