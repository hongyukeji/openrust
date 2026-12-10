# Laravel Rust 主基线与 Laravel PHP 补充基线

## Laravel Rust 主基线

2026-12-10 更新固定发布基线。应用骨架、框架公开契约和运行行为以固定源码、文档与测试为依据。发布后的修复使用独立固定提交逐项追踪。 [框架升级指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/upgrade.md) · [差异验收账本](../audits/laravel-rust-v030-delta.md)

| 用途 | 固定版本 | 提交 |
|---|---|---|
| 框架接口、运行机制与测试 | Laravel Rust Framework v0.3.0 | [`e67594d1f2f941b69cd873c1f20aee96cce907c7`](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7) |
| 应用目录、启动入口与装配 | Laravel Rust 应用骨架 v0.3.0 | [`fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2`](https://github.com/laravel/rust/tree/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2) |
| 框架发布后修复 | 0.x 固定追踪点 | [`f5c6c9edf0805ebd09134b2e3dacf2d9d16ebab8`](https://github.com/laravel/rust-framework/tree/f5c6c9edf0805ebd09134b2e3dacf2d9d16ebab8) |

2026-12-02 的框架 v0.1.3 和骨架 v0.1.2 仍用于追溯各自验收，旧文档索引含 67 章。更新基线后按受影响契约补验。 [历史框架](https://github.com/laravel/rust-framework/tree/7837d40d8508957fd0e48a25d0087c851095fcc9) · [历史骨架](https://github.com/laravel/rust/tree/d72b9cec3a1ee5917950983e35148fff3f471321)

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

三语开发者文档以 Laravel Rust v0.3.0 的 68 个固定章节为基准。新增的 Upgrading 使用实际迁移证据更新三语入口。每章核对 OpenRust 的实际入口与支持范围。 [官方 Rust 文档](https://laravel.com/rust/docs) · [固定 Rust 章节索引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/documentation.md)

PHP 13.x 的历史章节索引固定在上表所列提交。它与 `59da4453c4a39816246a7450c93aef1f645abf66` 的索引相同。 [历史版本比较](https://github.com/laravel/docs/compare/960eedf0911155ad16326ade49c0ea5d18eda0b8...59da4453c4a39816246a7450c93aef1f645abf66)
