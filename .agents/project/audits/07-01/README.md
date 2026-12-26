# 07-01 Helpers 与 Strings

依赖 02-08。按固定版 [Laravel Helpers](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/helpers.md) 和 [Strings](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/strings.md) 核对数据路径、数组查询和字符串函数。检查 v0.x 的 Support 数据路径、字符串实现、测试与 PHP 8.5 夹具。数据写入沿用当前 Fluent 的有界实现，转写复用旧版 portable-ascii 2.0.2 数据、来源清单和许可证。

| 函数族 | Rust 契约 |
| --- | --- |
| 数据路径 | 区分显式 JSON 空值与缺失路径。通配读取保持遍历顺序，存在性检查按字面路径。写入验证深度，失败保留原值。 |
| 数组与集合 | Arr 接收 JSON 数组与对象，完整键优先。类型化数组用切片和迭代器，集合流水线沿用 Collection 与 LazyCollection。 |
| 字符串 | 切片借用输入，长度和负索引以 Unicode 标量为单位。保留 Stringable 链式操作。Base64 解码严格校验并返回字节。 |
| 应用服务 | 通过应用的类型化接口和 Facade 获取。URI 和概率判定沿用 Uri 与 Lottery。 |

初批覆盖数据路径、基础 Arr、字符串匹配、截取、转换和默认转写。后续批次与整单元验收见下文。

## 验收

- Rust 1.94.0 锁定离线构建。格式、严格 Clippy 和并行工作区测试通过，495 项通过，3 个忽略项为集成测试启动的子进程入口。并行回归包含 Redis 限流及调度验收。
- 新增 5 项定向测试，覆盖通配与首末路径、显式空值、稀疏数组、深度失败不修改数据、Unicode 负边界和旧版 PHP 转写夹具。
- 六份三语文档 Rust 示例实际编译运行。三语站点构建通过，12 项通用浏览器检查及 6 项 Helpers 至 Strings 导航通过。

## LR-04 应用级概率抽样

- 从 `c7f8c1b1ca1afa5c43733c7f2d31e677d4309455` 接续。固定上游的 `Lottery` 提供常量构造、布尔 `draw`、应用级固定序列及恢复随机抽样。补齐原生 `openrust::lottery::Lottery`，应用容器在创建时装配独立抽样状态，会话清理消费该状态。现有回调型 `support::Lottery` 在没有显式回调替身时也使用同一应用状态。 [固定 Rust 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/lottery.rs) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/lottery.rs)
- WSL2 x86_64／Rust 1.95.0，`cargo test --locked --offline -p openrust-framework --features inertia --test lottery` 六项通过。HTTP 应用验证会话先抽样、两种 Lottery 入口消费固定序列、并行的应用互不干扰、序列耗尽和重置恢复正常抽样。三语 VitePress 构建及两种部署前缀六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-lottery/`。
- 从 `a83e451c3a2fff13f5fa0e0a600dbd315b4b94bd` 接续固定上游的 `#[flag]` 消费者。使用 `cargo test --locked --offline -p openrust-pennant --features openrust/inertia --test features application_lottery_decides_new_feature_scopes_and_persists_the_result -- --exact`，在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过一次。新作用域消费固定序列，重复读取和后续应用作用域保持数据库值，清除特性后重新按抽样结果解析。三语 Pennant 教程构建及两种部署前缀六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-lottery-flag/`。macOS 本机复验仍开放。

## LR-04 原生 UTC 时钟

- 从 `1fcc97da9cf62755d38db6bd2d598ed2be7a195d` 接续。固定框架 `now()` 返回当前应用 UTC 时间，`time::today()` 返回 UTC 日历日期。新增两入口复用现有 TestClock 和应用上下文，导出当前锁定 Jiff 0.2.46 的时间类型及 trait。上游使用新版类型名 `ZonedDateTime` 等，本仓通过原生别名提供相同导入路径。Prelude 接入 `ToSpan`。 [固定时钟](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/clock.rs) · [固定类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/time.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test time_travel`，四项全部通过。实际 HTTP 入口覆盖两个应用冻结时间不同、旧时区配置下 UTC 日期、Jiff 月末计算和恢复系统时钟。既有 Artisan、模型时间及作用域回归通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-time/`。继续核对 `Dates`、`ExactDuration`、`Moment`、应用自身的时间位移入口、模板过滤器和 macOS 本机验收。

### 原生 Dates 日期扩展

- 从 `dba74c5b7f9f76e14b8932cb0d8654645462e24e` 接续，补齐 `Dates` 在 `ZonedDateTime`、`Timestamp` 和 `civil::Date` 的日期判断、运算、差值、格式化及相对时间展示，纳入 Prelude。复用 Jiff 0.2.46 与现有应用 UTC 时钟。 [固定 Dates 契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/time/dates.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test time_travel`，五项通过。HTTP 验证 UTC 与本地日历日期、包含边界、夏令时跨日的 23 小时、相对时间和格式化，另验证月末运算、负差值和失败格式。三语站点构建与两个部署前缀的六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-dates/`。

### 原生精确时长与时间点

- 从 `db3ee82fb64bb22da626d888cd147aea7e5ceb60` 接续。添加 `ExactDuration` 的标准库时长兼容、日历区间转换、比较、运算及序列化，并提供 `Moment` 的相对和绝对时间转换。现有队列延迟 `Delay` 支持显式从 `Moment` 转换。 [固定时长](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/time/exact.rs) · [固定时间点](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/time/moment.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test time_travel`，六项通过。HTTP 验证应用 UTC 时钟下的一月末、精确时长和相对／绝对时间点对应。消费者另验证标准时长序列化、负值归零、过期时间点及两种队列延迟转换。三语 VitePress 构建与六项定向浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-duration/`。队列实际持久派发、签名链接等上游时间参数的接入与应用原生时间位移仍待继续核对。

### 日期与时长的取值边界

- 从 `8b53ce42d502ad4997f7741ec79aa41756eee6d7` 接续 Laravel Rust v0.3.0。两端的 `ToSpan` 都是 Jiff 的原生 trait，Prelude 已导出。带时区时间的相对格式化沿用上游在差值计算失败时返回空字符串的行为。普通日期直接做日历差值，覆盖 Jiff 的 `civil::Date` 范围。项目锁定的 Jiff 0.2.46 无法将 `Date::MIN` 的 UTC 午夜转换为 `Timestamp`，该输入在旧实现会 panic。 [固定 Dates 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/time/dates.rs#L413-L455)
- `ExactDuration::from(Span)` 按固定 `clock::exact_duration` 的实际行为处理边界。正常的负区间为零，日历加法失败时饱和为 `Duration::MAX`，包括超出范围的负区间。固定上游 `ExactDuration` 的文字说明概括为负区间归零，此处以实际转换结果为准。`Moment::from(Span)` 复用同一转换。 [固定时长转换](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/clock.rs#L48-L55)

- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline --no-default-features --no-fail-fast -p openrust-framework -p openrust --test time_travel --test application_prelude --test request_date_clock`，14 项通过。实际 HTTP 覆盖普通日期上下限、芝加哥时区下无法表示的差值、时长的正负越界及 `Moment` 转换。已有 Blade、Artisan、队列延迟转换和请求时钟消费者通过回归。三语站点构建及两种部署前缀的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/date-range-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/date-range-v030-docs.log`。macOS 本机与 REL-V01 复验保持开放。

- 2026-12-14，交付提交 `1fa0798a435def0ad688066c3f624b4302fcfc58` 已推送，`git ls-remote --exit-code origin refs/heads/master` 返回同一提交。

### 应用原生时间位移

- 从 `4c3a3944445d4725464e1890f5e2b836d78eba65` 接续。`Application` 接入 `travel`、`travel_to`、`freeze_time`、`freeze_second` 和 `travel_back`，应用创建时初始化共享时钟，TestApp 获取同一实例。原生入口在 UTC 计算日历位移并检查固定上游的时间范围。 [固定应用接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/testing.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test time_travel`，七项通过。真实 HTTP 验证启动前冻结、跨应用隔离、月末和整秒、Unix epoch、恢复系统时钟。另验证无效时间拒绝及既有日期、Artisan 与模型时间消费者。三语测试文档构建与六项定向浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-application-clock/`。

### 队列原生时间参数

- 从 `661ecc44083979db0608e303870df613179ba442` 接续。固定队列教程的延迟参数支持日历区间、时间戳和带时区日期。提供对应的 `Delay` 转换及 `DispatchOptions::delay`，保留数据库队列的相对与绝对存储契约。 [固定队列教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queues.md)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test queues database_queue_over_http_on_sqlite -- --exact`，SQLite 通过，对应 MySQL 8.4.13 和 PostgreSQL 18.7 测试均实际运行通过。派发消费者核对相对延迟、绝对时间戳、带时区时间、未到期领取以及真实 HTTP、事务与既有队列回归。三语队列教程构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-queue-delay/`。

### 任务链原生时间参数

- 从 `d629eb0949958e28bd862a60f9e5d28171c12525` 接续。固定 Rust 的链构建器接受原生相对区间和绝对时间点。OpenRust 的 `PendingChain::delay` 与既有 `Payload::delay` 统一使用 `Into<Delay>`，复用已发布队列延迟转换和首任务覆盖逻辑。 [固定任务链契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/chain.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test queues` 的 `database_queue_over_http_on_sqlite`、`database_queue_over_http_on_mysql`、`database_queue_over_http_on_postgres`（分别 `--exact`），三项通过。实际 HTTP 派发和 Artisan `queue:work --once` 确认首任务相对延迟、绝对时间覆盖、零延迟覆盖及后继任务从上一项完成后计算延迟，三种后端均不可提前领取。MySQL 8.4.13、PostgreSQL 18.7 实际运行。三语 VitePress 构建及两个部署前缀的六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-chain-delay/`。

### 队列任务释放原生时间参数

- 从 `a3e6a288e31b172fbf3ec747e1a045e6eaafb063` 接续。固定 Rust 的运行中任务接受原生时间区间请求释放。OpenRust 的 `JobContext::release` 接收 `Into<ExactDuration>` 并复用现有 Worker 与后端释放链。 [固定任务尝试契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/attempt.rs)
- Rust 1.95.0／WSL2 的 `cargo test --locked --offline -p openrust-framework --no-default-features --test queues` 三库 HTTP 消费者各 `--exact` 实测通过。实际 Artisan Worker 验证任务释放后保留原尝试次数、五分钟后方可领取且后继任务未派发。MySQL 8.4.13、PostgreSQL 18.7 实际运行。三语站点构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-queue-release/`。

### 队列任务原生超时及退避参数

- 从 `74e4deae4f8503fd253ae9b5e7c5d4c3188e8f05` 接续。固定 Rust 的任务选项支持原生区间构造执行时限及逐次退避。OpenRust 的 `JobOptions::timeout` 和 `JobOptions::backoff` 复用 `ExactDuration`，沿用已发布的序列化字段与 Worker 调度。 [固定任务契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/job.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test queues` 的三库 HTTP 消费者各 `--exact` 实测通过。实际 Artisan Worker 读取持久化原生超时、自定义失败后的五分钟退避及保留尝试次数，后继任务未提前执行。MySQL 8.4.13、PostgreSQL 18.7 实际运行。三语站点构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-job-options/`。

### 队列相对重试期限

- 固定 Rust `JobOptions::retry_for` 从实际派发记录的 `Payload::dispatched_at` 计算期限，启用时取代尝试次数上限。Worker 在释放时预判下一次尝试是否超过期限，超过时直接进入终态失败。 [固定任务选项](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/job.rs) · [固定载荷](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/payload.rs) · [固定 Worker](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/worker.rs)
- 核对本地 `7ae88c415674a9f36a43f2320083cb654a11e642`。现有 `retry_until` 是持久化绝对期限，`worker::exceeds_attempts` 在领取和结算时检查期限，普通异常分支随后才决定退避。显式失败重试通过 `QueueManager::retry_failed_result` 与 `JobHandler::retry_until` 刷新绝对期限。相对期限仍缺少派发时点及释放前预判。
- 实施需覆盖单次派发、事务提交后的派发、批量派发、链后继任务及显式失败重试。数据库与 Redis 使用 `Payload::encode`，SQS 与 Beanstalkd 有直接序列化入口，失败仓储也调用 `Payload::encode`。派发时间应在入队边界初始化并随重投递保留，避免失败仓储编码时重新计算。保留现有绝对期限和外部驱动公开契约。实际验收应覆盖期限取代尝试次数、延迟超过剩余期限、同一预约重新交付和显式重试的期限处理。

- 从 `399a499628c1313f4cba540e233518ea49a17f80` 接续实现原生 `JobOptions::retry_for`，在派发边界记录起点，经过序列化保留，显式重试重新初始化。Worker 计算相对期限并在释放前判断是否到期。保留既有绝对期限。Rust 1.95.0／WSL2 的 `cargo test --locked --offline -p openrust-framework --no-default-features --test queues` 三库 HTTP 消费者各 `--exact` 实测通过，覆盖原生期限取代尝试次数及超期主动释放进入终态。三语站点构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-deadline/`。Redis 8.10.3 已通过实际 HTTP、Artisan Worker 和直接 Redis 预约重新交付验收，核对期限取代尝试次数、超期释放立即失败、两次预约保留派发时间。执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test queues redis_queue_over_http_and_blocking_reservation -- --exact`，日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-redis/redis-verification.log`。Beanstalkd 1.12（Ubuntu 1.12-2）已通过独立回环服务、实际 HTTP、Artisan Worker 和直接预约重投递，使用同一契约测试核对退避、超期失败及两次预约保留派发时间。Redis 8.10.3 回归通过。日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-beanstalk/`。SQS 兼容服务 ElasticMQ 1.6.15 的独立回环实例（OpenJDK 21）通过实际 HTTP、Artisan Worker 和预约重投递，确认 SQS 释放后消息处于不可见状态、超期失败和再次领取保留派发时间。首次验收误将不可见状态视为延时队列，修正断言后 SQS、Redis、Beanstalkd 三项均通过。日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-sqs/`。显式失败重试已通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的实际 HTTP 与 Artisan，核对持久化失败载荷保留原始派发时间、`queue:retry` 更新派发起点、保留相对期限并重新开始尝试计数，消费后原失败记录已移除。日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-explicit/`。数据库批量派发通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的实际 HTTP 与 Artisan Worker 验收，核对相对期限取代尝试次数、超期主动释放进入失败状态及允许失败的批次计数。既有租期和延时领取断言在独立数据库复验中各出现一次瞬时空结果，改为三秒有限等待后，三库全部通过。日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-batch/` 的 `sqlite-bounded.log` 和 `database-bounded.log`。共用批量 HTTP 派发和 Artisan Worker 消费者已通过 Redis 8.10.3、Beanstalkd 1.12 和 ElasticMQ 1.6.15（SQS 兼容服务），批次总数、失败计数、允许失败状态、延时或不可见预约均符合相同契约。SQLite、MySQL 和 PostgreSQL 回归通过。日志见 `target/tmp/rel-v01-wsl/lr04-relative-retry-external-batch/`。托管 AWS 仍待专项复验。

### 模板日期辅助入口

- 从 `bd3153e525faf4bc238ba06fd82ea2f37998c47e` 接续。固定上游模板的 `date`、`for_humans`、`compact_for_humans` 在本框架使用 Blade 的已有辅助函数调用语法实现。支持 UTC 默认格式、显式时区、日期与时间戳字符串、Unix 整数秒、空值及应用相对时间。 [固定模板日期实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/view/jinja/dates.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test time_travel`，八项通过。实际 HTTP 响应经过 Blade 渲染，核对冻结时钟、格式、时区、短相对时间、纯日期、整数秒、空值和渲染失败。三语 Blade 教程构建及六项定向浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-date-template/`。

### 缓存原生时间参数

- 从 `1eeaeb2d347e44b0831c0d273acb684cb8727920` 接续。对照固定缓存教程及门面，支持 `Span`、`SignedDuration`、`ExactDuration` 和标准库 `Duration`。现有可选 TTL 与秒级存储契约保留，具名仓储可显式转换为 `Ttl`，正亚秒时长向上取整。 [固定缓存教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/cache.md) · [固定缓存入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/cache/mod.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test cache_facade` 八项通过。实际 HTTP 消费者在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过一次，覆盖原生时间区间写入、批量写入、条件写入、回调缓存、弹性缓存、更新期限、非正时长及实际过期。数据库整数秒的向上取整导致初次过期断言提前，按现有存储精度修订等待后全部复验通过。三语 VitePress 构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-cache-ttl/`。缓存锁的原生时长参数仍待核对。

### 缓存锁原生时间参数

- 从 `717723c320ef18905231019fcb5fa12a5cb1a179` 接续。固定 Rust 锁的租期、阻塞等待、重试间隔与显式续期接入 `ExactDuration`，直接传入的租期必须为正数。既有可选 `Duration` 与对象安全的 `Lock`／`LockProvider` 保持兼容，通过 `block_for`、`block_with`、`between_attempts`、`refresh_for` 接收原生时长。旧版缓存主文件及子模块未找到可复用对应入口。 [固定锁实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/cache/src/cache/lock.rs) · [固定缓存测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/cache.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test cache_facade` 八项通过。同一 HTTP 消费者在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 各实测通过一次，覆盖非正租期拒绝、恢复句柄续期、超过原租期后仍持有、竞争超时、非所有者续期失败、回调执行和释放。三语站点构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-cache-lock/`。上游应用时钟控制缓存值和锁过期的行为仍需专项核对。

### 应用时钟控制缓存过期

- 从 `c8558acb5093f22f242abbcd4d39ba2540ed5e78` 接续。数组、文件和数据库缓存的绝对期限计算、值过期、锁租期、限流计数时间及弹性缓存创建时间复用应用时钟。文件阻塞线程继承调用方冻结时间，锁等待仍以单调时间计量。固定 Rust 的 Redis 实现使用服务端相对 TTL。 [固定缓存测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/cache.rs) · [固定内存实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/cache/src/cache/memory.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test cache_facade` 九项通过。实际 HTTP 时钟测试在数组、SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过一次，覆盖精确过期边界、绝对时间、永久值、更新期限、弹性缓存、锁续期和限流窗口。三语 VitePress 构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-cache-clock/`。会话、存储型缓存及其余外部驱动专项行为和 macOS 本机复验仍开放。
- 从 `19f735c1117990c8681020d91339053b87fc5eea` 接续，实际启动独立 Redis 8.10.3。`cache_facade` 的 `redis_cache_expiry_uses_server_clock_across_application_time_travel`（`--exact --ignored`）和 `facade_reads_writes_locks_and_memo_follow_backend_changes`（`--exact`）均通过。HTTP 消费者在应用时钟前移后再次确认缓存值和锁仍存在，服务端期限到达后确认实际过期，同时验证永久值、绝对时间转换、原生租期及真实锁竞争。日志见 `target/tmp/rel-v01-wsl/lr04-cache-redis-clock/`。 [固定 Redis 测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/cache_redis.rs)

### HTTP 中间件时间参数

- 从 `8facd0f7073fa6246e5a3b9b4ce8c5b80584b8cb` 接续。固定 Rust 的 `Timeout::after` 原生区间已由现有入口实现。新增 `CacheHeaders` 类型化构造，支持原生时长、秒级截断、最后一次配置优先、处理器既有策略优先，以及固定上游的 1 MiB 条件响应和 SHA-256 验证器。既有 `cache.headers` 字符串入口保留其 Laravel PHP 兼容行为。 [固定 CacheHeaders](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/middleware/cache.rs)
- Rust 1.95.0／WSL2 执行 `request_input` 的 `native_cache_headers_accept_spans_and_preserve_handler_policy`、`real_http_removes_headers_and_applies_cache_validators` 及 `request_timeout` 套件，三项实际 TCP HTTP 测试通过。覆盖原生区间、策略覆盖、亚秒舍入、HEAD 304、流式及部分响应、旧入口兼容、超时优先级和取消行为。三语文档构建与两页面十二项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-cache-headers/`。
- 从 `beadefec34f7e1267b3af67ce4b292dde931e999` 接续。类型化 CacheHeaders 对待渲染 Inertia 页面延后生成 ETag，由实际 Inertia 层渲染完成后应用条件响应，保留语言选择的私有缓存策略。Rust 1.95.0／WSL2 的 `inertia_http` 八项通过，覆盖实际 JSON 内容摘要、同页面 304、变更页面 200、资源版本冲突 409 及 HTML 页面。两项既有 TCP 缓存中间件回归、三语站点构建及六项浏览器检查通过。内层验收卷空间不足时持有 Cargo 锁清理七个旧测试可执行文件，共回收 1424117760 字节，复验通过。日志见 `target/tmp/rel-v01-wsl/lr04-inertia-cache-headers/`。 [固定 Inertia 缓存消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/cache_headers.rs)
- 对固定本地源码 `89dda627d7cdf5510966f2efe43b9fb2ca4098bc` 复验默认关闭组合。Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test request_input` 的原生 CacheHeaders 与既有缓存验证器两个定向 TCP 测试，均通过。`cargo tree --locked --offline -p openrust-framework --no-default-features --edges normal` 确认默认框架依赖图没有 Inertia。日志见 `target/tmp/rel-v01-wsl/lr04-cache-headers-default/`。

### 进程原生超时参数

- 从 `f6c6827613bd4335729d769adfbe29575ff5f185` 接续。`PendingProcess::timeout`、`idle_timeout` 接收原生精确时长和日历区间，非正时长关闭对应时限。`RecordedProcess` 提供可选精确时长的同名读取入口，用于测试断言。旧版未找到对应的独立 Process 实现。 [固定进程实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/schedule/src/process/mod.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test processes`，18 项全部通过。实际 Unix 子进程验证总超时、空闲超时和进程组回收，替身记录验证分钟、秒、零值及负值。三语 VitePress 构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-process-time/`。

- 从 `167f913d0c98f73c6c8b515d68c6bd140219792e` 接续。固定 Rust 的运行中进程 `stop` 接受原生时间宽限值。OpenRust 的 `InvokedProcess::stop` 与进程池停止入口统一使用已有 `ExactDuration`，进程池只解析一次宽限时间并并发停止成员。Rust 1.95.0／WSL2 的 `cargo test --locked --offline -p openrust-framework --no-default-features --test processes` 共 19 项通过。实际 Unix 子进程及双成员进程池通过原生区间正常终止，既有标准时长、进程组、取消及 Artisan 替身回归通过。三语站点构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-process-stop/`。 [固定停止入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/schedule/src/process/running.rs)

### 邮件与通知原生延迟参数

- 从 `581b014e01aa80e84c56d3b8954ef0eea8ee243e` 接续。固定 Rust 邮件和通知的原生时间区间在本框架由已验收的 `DispatchOptions::delay` 统一承接。核对 `PendingMail::queue`、`Notification::queue_options`、事务提交与 Worker 投递调用链，无需重复建设延迟转换入口。 [固定邮件教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/mail.md) · [固定通知教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/notifications.md)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test mail_notifications artisan_worker_delivers_mail_and_notification_after_commit -- --exact`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各实际运行通过。事务回滚不产生可投递任务，提交后三项任务进入延迟队列，到期后由独立 Artisan Worker 完成投递并检查通知持久化。三语站点构建和邮件／通知两页面十二项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-mail-notification-delay/`。
- 固定本地源码 `f58da78df83179246b7bcb7f07108ddeaaba364d` 的 `artisan_worker_uses_real_smtp_mysql_and_redis`（`--exact`）通过。使用独立 MySQL 8.4.13、Redis 8.10.3 和 Mailpit 1.34.1 实际投递，检查延迟队列及通知持久化、SMTP 接收的 HTML 与纯文本内容。日志见 `target/tmp/rel-v01-wsl/lr04-mail-notification-services/`。

### Redis 原生过期参数

- 从 `94473efc39fd1062402ff7a60a4c35c2e6a91e6c` 接续。为默认模块入口、Redis Facade 和具名 Connection 提供 `set_ex`、`expire` 与 `ttl`，沿用原有键前缀和连接执行链。原生时间区间按固定 Rust 契约向上取整至 Redis 整数秒，零及负值交由 Redis 的命令语义处理。 [固定 Redis 命令](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/redis/src/redis/commands.rs)
- Rust 1.95.0／WSL2 使用独立 Redis 8.10.3，`cargo test --locked --offline -p openrust-framework --no-default-features --test cache_facade` 的 `redis_native_time_commands_expire_keys_across_http_entrypoints`（`--exact --ignored`）及既有后端消费者（`--exact`）均通过。HTTP 消费者核对写入、亚秒舍入、续期、永久值、零值删除、无效时长和实际到期。三语站点构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-redis-time/`。

### 调度任务原生互斥租期

- 从 `ba39f7264b2f7f0107b7ffc9e984e4ca1f550c61` 接续。`Event` 与 `Schedule` 的 `without_overlapping_for` 支持原生时长，同时保留整数分钟和非正租期错误契约。原生租期直接进入现有调度缓存互斥实现。 [固定任务实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/schedule/src/schedule/task.rs)
- Rust 1.95.0／WSL2 使用独立 Redis 8.10.3，`cargo test --locked --offline -p openrust-framework --no-default-features --test scheduling` 的 `artisan_instances_coordinate_overlap_election_and_interrupt_on_redis` 和 `artisan_schedule_groups_inherit_and_restore_attributes` 分别实测通过。实际 Artisan 进程检查 Redis 90 秒租期、并行互斥、释放及任务组继承。任务组断言兼容测试运行器首行前缀。三语站点构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-schedule-overlap/`。

### 调度 UTC 时间窗口

- 从 `314f847d60ccf69d6e12ecfb198ceb6c7abba23b` 接续。固定 Rust 支持 `between` 与 `unless_between`，包含 UTC 起止分钟、跨午夜及调度开始分钟快照。OpenRust 补齐 Event 与调度组入口，沿用条件及跳过事件执行链，无效时间在 Artisan 注册阶段返回错误。 [固定任务契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/schedule/src/schedule/task.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test scheduling` 的 `artisan_schedule_time_windows_use_the_starting_utc_minute` 及既有普通和子分钟调度组两个测试，均通过。首次快照夹具使用既有东京调度默认时区，显式设置 UTC 后复验通过。三语文档构建及两个部署前缀的六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-windows/`。

### 调度分钟、小时与星期频率

- 从 `b3a3dd22199f69fcbf4762a265334bf0a5d95f59` 接续，按固定 Rust `frequencies.rs` 补齐常用分钟、小时、工作日、周末及逐星期的链式入口，复用五字段表达式、现有调度组属性和验证链。星期约束保留子分钟重复周期，具体频率覆盖继承的执行周期。 [固定频率契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/schedule/src/schedule/frequencies.rs)
- Rust 1.95.0／WSL2 的 `scheduling` 套件运行频率与星期组合、两项既有调度组及 UTC 窗口，共四项通过。实际 `schedule:list --json` 与 `schedule:run` 验证表达式、继承覆盖、到期运行及无效分钟注册失败。三语文档构建与两个部署前缀六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-frequency/`。固定上游剩余月、季、年及类型化多星期入口和 `twice_daily` 签名见续批。

### 调度日历频率

- 从 `d069f87875c5c51de9c22453e18f0d3bb1d439ca` 接续，补齐 `at`、`days`、周、月、季度、年和月末频率及调度组入口。`twice_daily(first, second)` 与 `twice_daily_at(first, second, minute)` 对齐固定上游，仓内无原零参数调用，原默认时段可用 `twice_daily(1, 13)`。保留本地任务配置时区和 `daily_at` 的 Result 入口。 [固定频率契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/schedule/src/schedule/frequencies.rs)
- Rust 1.95.0／WSL2 的 `scheduling` 中 `artisan_schedule` 筛选的七项测试全部通过，实际 `schedule:list --json` 核对十四个日历表达式，`schedule:run` 验证月末、闰日、多星期、季度及无效月份。首轮既有列表测试受单线程运行器前缀影响，统一 JSON 夹具解析后复验通过。三语文档构建及两个部署前缀六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-schedule-calendar/`。

### SSE 保活原生时间参数

- 从 `b2ec35e2c008a168d933ae3a320e94df01060279` 接续。固定 Rust 的 `EventStream::keep_alive` 按应用 UTC 时钟计算日历区间。现有原生区间公开入口改用共享时钟，应用外使用系统时钟。 [固定 SSE 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/http/sse.rs)
- Rust 1.95.0／WSL2 的 `cargo test --locked --offline -p openrust-framework --no-default-features --test native_event_stream` 三项通过。HTTP 流式响应核对原生 25 毫秒保活先于事件到达，冻结应用 UTC 二月时计算一月区间为 28 日，原有结束事件和视图渲染回归通过。三语站点构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-sse-time/`。

### 文件系统临时链接原生时间参数

- 从 `cfa2711eec584f85d37572f97aab59cec6ebfcb7` 接续。`Storage` 及 `FilesystemAdapter` 临时上传、下载与请求构造入口接收 `Moment`，原生区间依应用时钟计算，绝对 `SystemTime` 保留原有精度和范围。自定义 URL 回调及 S3 后端仍接收解析后的绝对时间。 [固定存储契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/storage.rs)
- Rust 1.95.0／WSL2 执行 `--no-default-features` 的 `urls::serves_private_local_files_only_with_the_matching_temporary_method`、`time_travel` 及 `filesystem_custom`，共 13 项通过。真实本地 HTTP 上传下载验证相对和绝对有效期、应用时钟推进后的失效，以及自定义存储和队列时间回归。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-storage-time/`。SeaweedFS 4.53（4ab66fb76da83700739f5839e62fcaf15fb7d02a，Linux amd64）独立真实服务通过 Rust 1.95.0／WSL2 的 `--no-default-features --test filesystem_s3 native_time_parameters_presign_s3_upload_and_download -- --exact`，使用原生相对区间签发上传链接、绝对 Timestamp 签发下载链接并通过实际 HTTP 往返验证对象内容及有效期。日志见 `target/tmp/rel-v01-wsl/lr04-native-storage-s3/verification.log`。托管 AWS S3 环境待专项验收。

## Markdown 与英语词形变化

- 固定 Laravel 的 `Str::markdown` 使用 GFM，行内入口省略段落包装。Rust 沿用现有 pulldown-cmark，提供表格、删除线、任务列表及类型化 HTML 和链接策略。默认转义 HTML 并过滤链接协议。Rust 行内入口以已解析 Markdown 省略常用块包装，PHP InlinesOnly 解析器和扩展对象作为适配差异。与邮件共用链接过滤，并拒绝控制字符和反斜线。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php)
- `plural`、`singular`、`pluralStudly`、`pluralPascal` 和 `counted` 使用现有 Rust 英语词形库。核对负一、零、不可数词、尾部标点、驼峰及数字分组。八语言规则及显式 locale 见下文的多语言词形变化。旧版 Support Strings 已复用转写数据与夹具，未发现可复用的 Markdown 或词形实现。 [固定 Pluralizer](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Pluralizer.php)
- 字符串套件 4 项通过，定向严格 Clippy 和格式检查通过。三语同一示例由实际 Artisan 命令执行。实际回环 HTTP 核对 Unicode 行内输出、恶意协议过滤、HTML 转义和计数结果。三语站点构建通过。

## 链式 URI 与查询串

- 按固定 URI 文档核对组件、查询变更、应用路由生成和重定向。移植旧版 URI 的不可变组件修改和查询规则。复用有界的括号参数解析和 RFC 3986 编码。URI 解析保留字面加号和带点键，普通 HTTP 查询保留表单解析契约。Rust 查询使用 JSON 值，URI 通过显式 `redirect` 生成响应。 [固定 URI 文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/helpers.md#uri)
- 10 项锁定离线用例通过，其中 HTTP 查询和 URL 组覆盖既有请求解析、签名和重定向。定向严格 Clippy 通过。实际 Artisan 从三语示例生成相对 URI，并用 `APP_URL` 生成命名路由。实际回环 HTTP 跟随运行时命名路由重定向，核对 Unicode 字符、加号、参数顺序和片段。三语 VitePress 构建通过。

## Unicode 与字面量编辑

- 对照固定 Str 的边界剪除和替换、位置查找、掩码、截取、指定字符去重和空白折叠。复用现有 Unicode 标量切片与旧版迁移的 trim 字符表。Rust 用 `Option` 表示未找到或偏移越界，用字符切片明确去重对象。静态入口和 `Stringable` 链式入口共用实现。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php)
- 5 项字符串测试和定向严格 Clippy 通过。实跑三语示例的 Artisan 命令，回环 HTTP 核对中文和 emoji 的负偏移索引、循环掩码和空白折叠。三语 VitePress 构建通过。

## Arr 类型读取与编码

- 核对固定 Arr 的类型读取、缺失与 null、精确键优先、`add`、`forget`、`pull`、`wrap` 及 RFC 3986 查询编码。复用 Rust 数据路径、旧版迁移的精确键规则和 URI 编码器。通过同一移除入口修复 URI 按字面量带点键删除。类型读取以明确的 `Result` 表达异常，调用方可选择缺失时的默认值。 [固定 Arr](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Collections/Arr.php)
- 定向数据、URI、请求查询与字符串回归共 12 项通过，定向严格 Clippy 通过。实际 Artisan 编译并运行三语示例，实际回环 HTTP 验证布尔值读取、删除和 Unicode 查询编码。三语 VitePress 构建通过。

## 随机字符串与标识符

- 对照固定 Str 的随机字母数字、密码字符池、UUID v4／v7、ULID 和格式检查。随机字符使用锁定依赖的系统熵种子生成器，UUID v4 使用现有 AWS-LC 随机源并设置版本和变体位。复用项目既有 UUID／ULID 依赖。Rust 采用类型化返回值和显式字符池。PHP 全局生成器替换、可传入时间、COMB orderedUuid 和字符串版本别名仍有差异。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php)
- 6 项字符串定向测试和严格 Clippy 通过。实际 Artisan 执行三语示例，回环 HTTP 核对 UUID 版本、ULID 格式和密码长度。验收响应只返回布尔结果和长度。三语 VitePress 构建、五个新章节锚点及 12 项浏览器检查通过。

## 正则与文本排版

- 固定 Laravel Str 和 PHP 8.5.12 实测首捕获、可选捕获为空、替换次数、汉字和 emoji 的展示宽度、整词截断以及多字节换行。Rust 复用锁定的 regex，引入类型化无效模式错误和 Rust 回调。模式及替换采用 Rust 语法，PCRE 分隔符、后向查找和模式内反向引用属于语法差异。旧版字符串代码没有对应实现。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php)
- 宽度数据由 PHP 8.5.12 的 `mb_strwidth` 对每个有效 Unicode 标量枚举，连续双宽标量合并为区间。换行使用标量长度和空格分隔，保留整词时处理基本 HTML 标签。 [PHP 宽度数据](https://github.com/php/php-src/blob/php-8.5.12/ext/mbstring/libmbfl/mbfl/eaw_table.h)
- 8 项 Strings 定向测试、严格 Clippy 和三语 VitePress 构建通过。实际 Artisan 运行三语示例。实际回环 HTTP 核对可选捕获、CJK 截断和多字节换行。


## Slug 与严格转写

- 对照固定 Str 的 ASCII 映射、反向分隔符、按序字典替换和 Unicode 字符过滤。沿用旧版默认转写及其 portable-ascii 2.0.2 许可证，补入该固定版本的 locale 映射、覆盖表和多字序列长度。静态与 Stringable 共用实现。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php)
- 严格路径使用 Rust ICU4X 0.7 的 CLDR 文字转换，依次执行 NFKC、非间距组合符清理、NFKC、按 Unicode 文字分段做拉丁转写、Latin-ASCII 与 portable-ascii 回退。ICU4C 的 Any-Latin 分段及 CLDR 规则版本可能产生不同输出。 [ICU4X](https://docs.rs/icu_experimental/0.7.0/icu_experimental/transliterate/index.html)
- 固定 Laravel 的 slug 由 PHP 8.5.12 对照，严格模式规则由 ICU 77.1 对照。锁定离线测试及定向严格 Clippy 通过。实际 Artisan 执行三语示例，实际回环 HTTP 验收默认 slug、德国映射和混合文字转写。三语 VitePress 构建通过。

## Number

- 核对固定 Number 的小数精度优先级、负零、本地化解析、百分比、货币、拼读与序数、文件大小和数量缩写。复用旧版类型保留的 clamp 规则及整数边界回归。采用 ICU4X 的 CLDR 格式和 Rust RBNF 拼读数据。locale 与 currency 通过实例及回调作用域传递，整数及浮点区间分别使用 `pairs` 和 `pairsFloat`。 [固定 Number](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Number.php)
- 拼读覆盖范围见下文的多语言数字拼读。数字解析的 CLDR 数据版本和 Intl 宽容规则存在差异。
- PHP 8.5.12 与 ICU 76.1 实跑固定 Laravel Number，核对 21 项输出。7 项 Rust 定向测试及严格 Clippy 通过。实际 Artisan 运行三语示例，实际回环 HTTP 核对德语小数、USD 金额、英文序数和 i64 上界。三语 VitePress 构建通过。

## 计时工具

- 对照固定 Benchmark、Sleep、Timebox 及其错误和提前返回行为。核对 v0.x 的 Support 实现及测试，未找到可复用的对应计时模块。Benchmark 使用单调时钟返回毫秒均值和回调结果。Sleep 采用显式 await、类型化 Duration 和实例级替身，Timebox 给异步回调的返回值或错误补足剩余时间。 [固定 Benchmark](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Benchmark.php) [固定 Sleep](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Sleep.php) [固定 Timebox](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Timebox.php)
- 条件重复使用等长间隔，零时长时让出调度。Rust 计时差异包括显式等待、Duration 单位、局部替身和 Future 取消语义。PHP 析构等待映射为显式 await，计时替身由调用者传入。Benchmark 返回值和耗时供调用者输出及决定进程退出。
- PHP 8.5.12 对照 Benchmark 返回值和 Timebox 的异常等待及提前返回状态。22 项锁定离线定向回归、严格 Clippy 和三语 VitePress 构建通过。实际 Artisan 运行三语示例，实际回环 HTTP 验证错误返回达到最短时限、替身记录和回调结果。

### 绝对等待复用应用时钟 {#absolute-sleep-clock}

2026-12-27 对照固定 Laravel Rust 的 `Moment` 与应用时钟及固定 Laravel PHP 的 `Sleep::until`。在冻结应用时间的实际 HTTP 请求中，旧版读系统时钟，把仍剩 250 毫秒的期限判为已过期。现在 `Sleep::until(SystemTime)` 复用 `Moment` 计算剩余时间，应用作用域外沿用系统时间。 [固定时间点](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/time/moment.rs#L30-L45) · [固定应用时钟](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/clock.rs#L31-L43) · [固定 Sleep](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Sleep.php#L95-L108)

以 `5591fe023` 接续提交。Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test time_travel --test support_timing --test support_misc_helpers`，分别通过 9、5、2 项。两个不同冻结时间的应用并发经过 HTTP 内核，得到同一期限的 250 毫秒和零等待，两个应用的相对等待均为 100 毫秒。既有系统时间、计时替身、Blade、Artisan 和模型时间回归通过。框架库和三个测试目标的严格 Clippy、修改文件格式、三语正文与差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/absolute-sleep-clock-{baseline,final}.log`。

## Arr 变换与筛选

- 核对固定 Arr 的集合变换、选择、过滤、随机抽样、排序与 CSS 表达。Rust 使用有序 JSON、类型化回调和键投影，复用数据路径的有序合并。保键筛选与重新编号的 `take` 分别验收。动态 PHP 对象转换、松散比较和混合类型排序使用 Rust JSON 契约。 [固定 Arr](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Collections/Arr.php)
- 固定 Laravel 在 PHP 8.5.12 通过七组对照。Rust 1.94.0 锁定离线定向测试、严格 Clippy、真实 Artisan 与回环 HTTP 和三语 VitePress 构建通过。旧版具有数据路径基础，未发现可直接移植的 Arr 变换模块。

## 日期与区间

- 对照固定 Laravel 的 `now`、`today`、`Carbon::plus/minus` 和八种区间单位，并核对旧版 Carbon 请求日期及区间回归。沿用历法分量与应用时区分开的契约，复用现有 Chrono 和 IANA 时区数据。月份支持溢出或月末截断。日期分量按当地历法，小时以下按经过时间计算。Rust 日期不可变，返回新值并显式处理范围错误。 [固定 Carbon 扩展](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Carbon.php)
- PHP 8.5.12 配 Carbon 3.8.4（Laravel 声明的最低版本）对照闰月、月份倒退及夏令时。6 项 Rust 定向测试、严格 Clippy、真实 Artisan、回环 HTTP 和三语 VitePress 构建通过。自定义 Carbon 工厂及任意 PHP 日期字符串仍属适配范围。

## Pipeline

- 对照固定 Pipeline 的阶段替换与追加、进入和退出顺序、短路、目的回调、原输入清理和事务。类型化 Rust 阶段接收一次性 `Next`，选择显式调用或提前返回。事务复用现有连接及回滚机制，阶段通过 `next.context()` 借用同一事务。服务与方法通过类型化回调显式绑定，PHP 类名字符串及方法反射属适配差异。旧版未找到通用 Pipeline 实现。 [固定 Pipeline](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Pipeline/Pipeline.php)
- 固定 PHP 对照嵌套顺序、短路和原输入清理。Rust 1.94.0 锁定离线定向测试与严格 Clippy 通过。真实 Artisan 和回环 HTTP 各验证一个 SQLite 提交与回滚，事务结束后只剩已提交行。三语示例实际运行，VitePress 构建通过。

## 多语言词形变化

- 按固定 Laravel Pluralizer 和其声明兼容的 Doctrine Inflector 2.1.0 核对词形规则。规则数据保留原顺序、不可变项及不规则替换，附 MIT 许可。通过 `InflectionLanguage` 逐次显式选用语言，默认英语。Rust 使用 Unicode 正则，英语 regatta 的后向例外按后缀判断。旧版未发现多语言规则实现。 [固定 Pluralizer](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Pluralizer.php) [Doctrine 2.1.0 规则](https://github.com/doctrine/inflector/tree/2.1.0/src/Rules)
- PHP 8.5.12 运行固定 Laravel 的八语言 46 词矩阵，核对复数、回转单数和计数边界。10 项 Rust 定向测试及严格 Clippy 通过。真实 Artisan、回环 HTTP 和三语 VitePress 构建通过。

## COMB orderedUuid

- 固定 Laravel `Str::orderedUuid` 使用 Ramsey TimestampFirstCombCodec。Rust 复用既有 UUID v4 随机源和版本、变体位编码，把 Unix 10 微秒刻度写入前 48 位。`orderedUuidAt` 接收显式时间，用类型化错误报告范围或随机源问题。同一刻度内的随机顺序与 PHP 一致。旧版未发现对应生成器。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php) [Ramsey 4.7.6 编码器](https://github.com/ramsey/uuid/blob/4.7.6/src/Codec/TimestampFirstCombCodec.php)
- PHP 8.5.12 实跑固定 Laravel 与兼容的 Ramsey 4.7.6，核对实时时钟前缀、二进制与文本一致以及版本。20 项 Rust 锁定离线定向回归、严格 Clippy、真实 Artisan、回环 HTTP 和三语 VitePress 构建通过。验收临时副本、PHP 对照夹具、站点产物和测试 SQLite 文件按批清理，共享 Cargo 缓存保留。

## 标题、字面量编辑与链式入口

- 固定 Strings 方法表逐项补齐静态标题、首字母、填充、搜换、摘要、子串替换、单词计数和 URL 判断，复用已有 Unicode 切片、URL 解析器、正则和 Crypt。链式入口补齐对应操作、断言、条件回调及显式字符串转换。HTML 标签移除支持允许标签列表，与整词截断共用基本 HTML 匹配。URL 端口和主机验证采用 Rust URL 解析器的语义。 [固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php) [固定 Stringable](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Stringable.php)
- PHP 8.5.12 固定 Laravel 运行 12 个对照样例。32 项 Rust 1.94.0 锁定离线回归、定向严格 Clippy、真实 Artisan 与回环 HTTP、三语 VitePress 构建通过。字符串格式扫描及额外 Helpers 入口见后续复核。

## 空值、重试和摘要

- 对照固定 Helpers 的空字符串、null、数字、布尔值和空数组规则。Rust 将 JSON 对象作为键值容器。`Retry` 使用一基尝试序号、固定间隔或退避表及错误谓词，复用异步 Sleep。PHP 任意回调延时属于额外适配边界。`Stringable::hash<D>` 以 Rust Digest 类型提供摘要，保留小写十六进制返回值。核对 v0.x 的同名工具，未找到对应通用实现。 [固定 Helpers](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/helpers.php)
- PHP 8.5.12 固定 Laravel 通过四组对照。15 项 Rust 锁定离线定向回归和严格 Clippy 通过。实际 Artisan 与回环 HTTP 验证三次尝试及成功返回。三语 VitePress 构建通过。独占验收目录清理，共享 Cargo 缓存保留。

## Stringable 格式扫描

- 固定 Laravel `Stringable::scan` 将 PHP `sscanf` 的结果包装为集合。Rust 对照 PHP 8.5.12 的格式验证及字节扫描，支持位置、宽度、跳过赋值、扫描集合、进制、科学计数、文字和 `%n`。首个转换前的输入不足产生空集合，部分匹配保留空槽。格式错误返回 `ScanError`。UTF-8 被宽度切断时保留原始字节，非有限浮点遵循既有集合序列化边界。旧版仅有日期词法扫描器，契约不同。 [固定 Stringable](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Stringable.php) [PHP 8.5.12 扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/standard/scanf.c)
- PHP 8.5.12 矩阵覆盖 48 组正常及异常格式。12 项 Rust 锁定离线回归、严格 Clippy、真实 Artisan 和回环 HTTP 及三语站点构建通过。

## 多语言数字拼读

- 固定 Laravel `Number::spell` 和 `spellOrdinal` 采用 ICU 的区域数据、默认规则与公开序数规则。Rust 内置 ICU 76.1／CLDR 46 的 102 套规则资源与 869 个区域条目，支持逐位拼读、分母规则、数词复数、区域回退及本地化数字输出。沿用实例作用域和含端点的 `after`／`until`。v0.x 的 Number 实现和金标覆盖类型保留的 clamp，已在初批复用。 [固定 Number](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Number.php) [规则数据来源](../../../../vendor/openrust-framework/src/support/number/spellout/README.md)
- 实跑 PHP 8.5.12／ICU 76.1 的固定 Laravel，核对 13,913 组有限数拼读和序数。另与 ICU 76.1 比对 2,607 组无穷大与 NaN。范围覆盖区域变体、小数前导零、负数、两种端点、64 位整数边界和缺省序数规则。在超出有符号 64 位范围的浮点值触发数字回退时，Rust 保留可往返转换的十进制表示。英文 `1e40` 的数字回退已验证。PHP／ICU 在该范围内的转换溢出结果属于运行时差异。
- Rust 1.94.0 锁定离线执行 Number、Strings 和 Stringable 扫描的 18 项定向测试。工作区全目标严格 Clippy 与变更文件格式通过。工作区格式检查仍报告基线中的 Sanctum 测试排版。真实 Artisan 执行三语共用示例，回环 HTTP 200 核对德语、俄语、台湾繁体中文小数拼读。三语 VitePress 构建、拼读章节锚点及 12 项桌面和移动浏览器检查通过。验收路由和命令仅用于隔离副本。

## 整单元验收

- 前置 [02-08](../02-08/README.md#整单元验收) 已闭合。按固定 Helpers 和 Strings 的函数族复核数据路径、Arr、集合、日期、URI、服务辅助、计时和流水线，以及 Stringable 链式契约。最后完成格式扫描和多语言数字拼读。各批记录包含实际应用入口、三语示例与边界用例。
- 07-01 核心契约闭合。Rust 的类型化输入、错误、回调及实例作用域，以及 PCRE、Carbon、PHP 全局状态和浮点溢出的运行时差异，见相应验收章节。

## LR-04 Rust 原生字符串

- 从 `2d41c2ea48864ede3c6263e250e95d196c6e5c5b` 接续，核对固定上游 `src/str.rs` 与 `crates/core/src/str/{mod,case,inflect,text,random}.rs`。44 个 trait 方法与五个生成函数均接入 `openrust::str`，并导出 Prelude。复用既有同契约辅助函数及随机源，Rust 上游与 PHP 的字符计数、Unicode Slug 和词形规则存在差异时采用原生入口的规则，原有 support 入口继续提供 PHP 契约。
- WSL2／Linux x86_64、Rust 1.95.0，`--test strings --test string_editing --test string_inflection --test string_slug` 15 项通过，实际 HTTP 处理器调用完整 44 个方法和生成函数，既有 PHP 对照夹具通过。三语文档构建与六项浏览器检查通过。日志 `target/tmp/rel-v01-wsl/lr04-native-str/`。macOS 与最终组合待复验。

## LR-04 原生 Decimal

- 从 `582c2725216c1f385f1ada6dd2d6db4a92fd79be` 接续。核对固定上游 `src/numeric.rs` 与 `crates/core/src/numeric.rs`，两种公开类型与九个 Decimal 方法、算术及转换 trait 已具备。补齐 Serde f32 访问入口、语法优先校验及 must_use 注解。既有原文数字解码和三库映射沿用此前验收。
- Rust 1.95.0／WSL2，`--test decimal_validation --test typed_numeric_rules` 6 项通过，覆盖实际 TCP HTTP、JSON 数字、定点运算、浮点访问及失败路径。三语文档构建与六项浏览器检查通过。日志 `target/tmp/rel-v01-wsl/lr04-decimal-contract/`。macOS 与最终组合复验待执行。
