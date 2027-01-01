# 06-05 任务调度

## 任务组环境和跨进程选举 {#rel-v01-redis-runner-compatibility}

对照固定框架的[每分钟选举](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/schedule.rs#L316)。`scheduling::artisan_schedule_groups_inherit_and_restore_attributes` 保留 `testing` 继承、嵌套、维护模式和暂停覆盖，新增对 `production` 借用切片及空 `Vec<String>` 的验证。正常运行时，环境不匹配的任务未输出，空列表与组外任务都运行。

`artisan_instances_coordinate_overlap_election_and_interrupt_on_redis` 以同一任务、相同应用目录与缓存启动独立 `schedule:run`。`on_one_server` 先占本分钟，`on_one_runner` 竞争时收到 Skipped，持有者结束后同一分钟仍未运行。下一分钟新入口成功，回执文件恰有两行。只验证同一宿主上的独立进程。

2027-01-01，Windows x64、Rust 1.99.0。`rel-v01-api` 下默认 `scheduling` 通过 19 项，启用 Redis 的构建在独立 Redis 8.12.0 上实际通过 22 项，2 个子进程夹具由父测试调用。另覆盖 Redis 续租、清锁及中断。日志见 `target/tmp/lr06-view/fifth-scheduling.log`、`six-build.log`、`six-scheduling.log`，同批调度源码全仓检查见 `typed-sched-final.log` 的严格 Clippy 和 `six-final.log` 的格式阶段。其他队列测试的时间精度问题独立跟进。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 类型化调度事件与后台完成命令 {#rel-v01-typed-schedule-events}

2027-01-01，Windows x64 MSVC、Rust 1.99.0。对照固定框架的[调度事件](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/events.rs)与[命令执行顺序](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/commands.rs#L339)。`typed_schedule_events_distinguish_lock_and_listener_failures` 通过 `with_events` 订阅 `openrust::schedule::events` 下四种类型，走实际 Artisan 命令。

- `schedule:run` 在冻结时钟下按顺序记录事件。过滤只发 Skipped，锁目录指向普通文件时只发 Failed，退出码为空。命令返回 7 时依次收到 Starting、Finished 和携带退出码的 Failed。Starting 监听器返回错误后，当前任务主体和下一任务都执行并完成。
- 用同一计划的 `schedule_id` 构造交接参数，直接调用 `schedule:finish`。未知键被拒绝且无事件，正确键执行任务并返回 7，只发一次 Finished 和一次 Failed。这里模拟父进程交接，Windows 后台进程与管道关闭另由 `scheduler_windows_background` 覆盖。

构建守卫 `rel-v01-api` 下 `cargo test --locked --offline -p openrust-framework --test schedule_clock` 通过 20 项，独立进程夹具由父测试调用。`schedule_clock` 在启用 Redis 的同批构建也通过 20 项。调度文件的全仓严格 Clippy 和 879 个目标格式检查均通过。日志位于 `target/tmp/lr06-view/`，见 `background-sched-tests.log`、`six-schedule_clock.log`、`typed-sched-final.log` 和 `six-final.log` 的格式阶段。`background-sched-final.log` 的第二次 Clippy 被磁盘停线中断，不作为通过证据。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 调度命令的别名、完整名称与秒级锁 {#rel-v01-scheduler-command-names}

2027-01-01，Windows x64 MSVC、Rust 1.99.0，基于 `1375e96de`。复查固定框架[命令别名示例](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/schedule.rs#L1073)和[秒级锁字段](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/task.rs#L533)。本仓沿用 clap 派生参数、`#[openrust::console::command]` 处理器、`with_commands` 注册和 `with_schedule` 声明。

`scheduled_commands_require_exact_names_and_keep_second_intervals_separate` 在固定时间通过 Artisan 的 `schedule:run` 分别执行自定义 `schedule:report` 和别名 `report-alias`。两次调用都保留了带空格的单个参数。完整名称和别名的缩写都在 `schedule:list --json` 被拒绝，错误指向完整名称或别名。原有回归另检查内置 `schedule:run` 不能作为调度任务。用公开 `schedule_id` 比较相同命令、参数、五段 cron 和防重叠设置，5 秒与 10 秒不同，同为 5 秒的两个独立计划一致。未据此推断双主机选举结果。

守卫 `rel-v01-api`。定向输出见 `target/tmp/lr06-view/rerun-schedule_clock.log`。

`cargo test --locked --offline -p openrust-framework --test schedule_clock --test scheduler_windows_background` 分别通过 19 项和 2 项。三个子进程夹具由父测试启动。覆盖时区、手动触发、秒级时钟、挂钩错误和后台管道关闭，见 `third-schedule.log`。另用已编译框架库执行默认 `scheduling`，19 项通过，2 个外部进程入口由父测试调用。验证任务组、文件与 SQLite 互斥、传统事件监听器失败隔离，见 `check-next-scheduling.log`。`console::events` 与 `schedule::events` 是不同类型，本批结果不核销后者。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## LR-04 命令注册与锁身份

对照 7837d40d8 crates/schedule/src/schedule/task.rs 的 check 和 mutex_name。command 只按完整名称或别名解析；本地 command_args 保留进程内延迟查找，两者均拒绝内置调度命令，允许同前缀业务命令。锁摘要采用固定 64 位长度并计入秒级频率，影响选举、重叠锁、清锁及后台交接，切换前须停止旧运行器并排空任务。[实测命令与任务指纹](#rel-v01-scheduler-command-names)。共享 Redis 多进程竞争单独核对。

## LR-04 类型化调度事件

公开 schedule::Task 指向调度 Event，命令和进程直接返回该类型的可变引用，回调和队列任务保留 CallbackEvent 并通过 DerefMut 传入共享配置函数。待独立消费者验证。

对照 7837d40d8 crates/schedule/src/schedule/events.rs 与 commands.rs:320。原 console::events 保持独立，新增 schedule::events 的 Starting/Skipped 携带 TaskInfo、Finished/Failed 携带 TaskResult。执行完成后合入钩子和解锁错误，准入异常仅发 Failed；后台启动成功后由 schedule:finish 发送完成结果。[实际 Artisan 订阅与完成命令](#rel-v01-typed-schedule-events)已通过。

## LR-04 运行器选举和环境筛选

对照 7837d40d8 crates/schedule/src/schedule/task.rs:192、260。Event 和 Schedule 共享 on_one_runner 选举标记，on_one_server 委托新入口，锁键不变。environments 使用 AsRef<str> 以同时接收数组、字符串迭代器和旧借用切片，与上游 Into<String> 的自定义类型约束不同。[任务组和运行器兼容验收](#rel-v01-redis-runner-compatibility)已通过。

<a id="overlap-before-runner-election"></a>

## LR-04 重叠锁与分钟选举

- 对照固定 Laravel Rust 的 `admit`，依次检查任务过滤器和已有重叠锁，随后竞争当前分钟的运行器名额，最后原子获取重叠锁。OpenRust 复用现有缓存锁的只读检查，旧驱动明确不支持检查时沿用短时取锁探测。 [上游实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/commands.rs#L408)
- 将测试单独放入 `b5e5b92fd` 的调度源码，在 Windows x64 的 Redis 8.12.0 上复现。旧进程持锁跨分钟，第二个进程跳过却占用了新分钟的名额，旧进程释放后，第三个进程在同一分钟仍被跳过。反例日志保存在 `target/tmp/artisan-db-sqlsrv/scheduler-election-reproduced.log`。
- Windows x64 使用 Rust 1.99.0，经构建守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --features redis --test scheduling --test schedule_clock --test scheduler_windows_background`，通过 42 项，5 项子进程夹具由父用例启动。文件、SQLite 和 Redis 8.12.0 的独立 Artisan 进程验证跨分钟持锁时跳过、释放后同一分钟成功执行一次、随后同一时段的运行器仍跳过。
- 现有 MySQL 和 PostgreSQL 夹具分别复跑 `artisan_overlap_leaves_the_next_minute_election_open_on_database_cache`。MySQL 8.4.13、PostgreSQL 18.7 各通过 1 项，均先经 Artisan 运行框架缓存迁移，再用各自的共享数据库完成同一组断言。初轮 SQLite 夹具缺少迁移注释需要的语言配置，为数据库 fixture 补上 `en` 后通过。完整日志保存在 `target/tmp/artisan-db-sqlsrv/scheduler-election-verified.log`。
- 同一 feature 组合的框架库和三个测试目标通过严格 Clippy。改动范围格式、三语内容和 Git 差异检查通过。最终候选的全仓和平台矩阵按 REL-V01 集中复验。

<a id="synchronous-skip-order"></a>

## LR-04 同步跳过条件的执行顺序

- 固定 Laravel Rust 依次检查时间窗口、准入条件和跳过条件。OpenRust 的扩展入口 `skip_app` 对任务与任务组使用已有跳过队列，使同步和异步条件遵循同一阶段顺序，组内继承也沿用该顺序。 [上游条件执行](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/task.rs#L569)
- 在 `dbb4c5a1c` 的调度源码用实际 `schedule:run` 复现。同步跳过提早执行时，任务没有报告后续异步准入条件的错误，另一组已应被准入条件排除的任务却执行了跳过条件并报告 panic。反例为 `target/tmp/artisan-db-sqlsrv/scheduler-sync-filters-reproduced.log`。
- Windows x64、Rust 1.99.0 使用 `cargo +1.99.0 test --locked --offline -p openrust-framework --features redis --test schedule_clock --test scheduling`。实际 Artisan 验证异步准入错误优先报告、被拒绝的任务组不调用同步跳过、准入后的同步跳过可排除任务，返回 `false` 时后续任务继续运行。首次联跑在既有 Redis 跨进程用例的客户端连接阶段超时。该用例按相同配置独立复跑通过，随后两套测试联跑通过 40 项，3 个子进程夹具由父测试调用。日志保存在 `target/tmp/artisan-db-sqlsrv/scheduler-sync-filters-{verified,retest}.log`。
- 同一 feature 组合的框架库和两个测试目标通过严格 Clippy。改动范围格式、三语内容及 Git 差异检查通过。

## 既有实现与历史验收

依赖 03-06 Redis 与共享缓存锁、06-03 Queue，均已提交。应用在控制台路由注册作用域配置 Schedule。Kernel 为每次 Artisan 应用装配独立调度表，支持回调、Artisan、外部程序和队列任务。命令和参数独立传入。队列任务重用 QueueManager，每次产生新的任务 ID。

对照 Laravel v13.40.0 的 [Schedule](https://github.com/laravel/framework/blob/v13.40.0/src/Illuminate/Console/Scheduling/Schedule.php)、[ScheduleRunCommand](https://github.com/laravel/framework/blob/v13.40.0/src/Illuminate/Console/Scheduling/ScheduleRunCommand.php)、[CacheEventMutex](https://github.com/laravel/framework/blob/v13.40.0/src/Illuminate/Console/Scheduling/CacheEventMutex.php) 与 [CacheSchedulingMutex](https://github.com/laravel/framework/blob/v13.40.0/src/Illuminate/Console/Scheduling/CacheSchedulingMutex.php)。核对 `openrust-v0.x` 的 `schedule.rs`、`schedule_calendar.rs`、`schedule_coordination.rs`，沿用 UTC 时点转换到任务时区及跨进程竞争用例。当前用 Croner 解析五字段 cron，支持日期与星期的 OR 语义。调度只评估本分钟，互斥由共享缓存实现。

默认重叠锁为 1,440 分钟，成功与失败均按持有者释放。单实例选举按事件与 UTC 分钟原子添加键，缓存保留一小时。子分钟任务沿用已取得的本分钟选举结果。`schedule:interrupt` 发布当前分钟的缓存标记。`schedule:work` 在同一进程中逐轮执行，并在收到信号后等待当前任务结束。

## 验收

- Rust 1.94.0 隔离候选工作区，锁定依赖测试 477 项通过。两个子进程 fixture 由集成测试启动。严格 Clippy 和格式检查通过。
- 实际 Artisan 进程验证应用与事件时区、日期与星期 OR、环境及条件过滤、命令参数、失败报告、继续执行、退出码和队列任务 ID 更新。实测根应用 `./artisan schedule:run`、`schedule:list` 和 `inspire`。
- Redis 8 实际跨进程验收。重叠时竞争者跳过，失败后能重新取得锁。同一分钟仅一台运行，下一分钟可重新选举。子分钟任务收到共享中断后停止。Unix SIGTERM 下常驻进程完成当前任务并退出。
- 三语文档构建通过。通用浏览器检查 12 项，调度页面在两个部署路径共 6 项。三语共同 Rust 示例已编译，并通过实际 `schedule:list` 验证表达式和时区。

本单元已交付 `schedule:run/list/work/interrupt`，并完成暂停和恢复、输出邮件、清锁及手工测试。后续计划为 06-06 Mail 与 Notifications。 [暂停和恢复验收](scheduler-pause.md) · [输出与调度命令验收](scheduler-output-background.md)

## 调度读取应用测试时钟

- 固定 Laravel 用 `Date::now` 确定调度起点和事件到期时间。旧版 `schedule.rs` 的 UTC 与任务时区换算继续沿用。接入现有 T-04 应用时钟，未冻结时使用系统时间，显式 `Schedule::useClock` 优先。分钟内重复任务继续通过单调时钟度量实际经过时长。 [固定 Laravel ScheduleRunCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/ScheduleRunCommand.php#L84) · [固定 Laravel Event](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/Event.php#L266)
- 以 `a0d879c5f` 的干净归档验证两个并行应用的 `schedule:run` 彼此隔离，`schedule:list` 用应用时区显示下一次运行，临时冻结结束后恢复外层时间。覆盖 Unix 纪元之前、显式时钟优先，以及距分钟末 100 毫秒时的子分钟任务停止。
- `schedule:list` 在生效的重复分钟内显示下一次秒级触发。PHP 8.5.12 与 Carbon 3.8.4 直接运行固定 Laravel 的秒级舍入表达式，验证小数秒、整秒和跨分钟三个结果，与实际 Artisan 列表一致。 [固定 Laravel ScheduleListCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/ScheduleListCommand.php#L264)
- Redis 8.10.3 与真实子进程复验互斥、选举、中断、清锁及关停。调度与三语示例定向共 21 项通过，1 项子进程夹具忽略。根应用的独立 `./artisan schedule:list`、`schedule:run --whisper` 和 `inspire` 通过。全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。隔离 Redis、编译和站点产物已回收，项目盘可用 100.02 GB（93.15 GiB），提交前周额度剩余 36%。日志保留于 `/private/tmp/openrust-schedule-clock.dBi58tl9`。

## 调度列表的环境筛选、排序与展示时区

- 固定 Laravel v13.40.0 的 `schedule:list` 支持重复指定 `--environment`，按任一环境匹配并保留未限制环境的任务。`--next` 按下次触发时间稳定排序，`--timezone` 指定显示时间的时区，默认读取 `app.timezone`。核对 `openrust-v0.x` 的 `schedule.rs`，旧 `schedule list` 仅显示登记项，继续沿用旧版以 UTC 时点计算的调度机制。本批在现有 Rust 调度列表接入三个选项，解析 IANA 时区，继续显示原 cron 表达式及 RFC 3339 时间。`--json`、cron 表达式的时区转换和详细终端输出仍待后续对齐。 [固定 Laravel ScheduleListCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/ScheduleListCommand.php#L23) · [固定上游测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Integration/Console/Scheduling/ScheduleListCommandTest.php#L160)
- 以 `312befbc4` 的干净归档，通过独立 Artisan 进程验证默认登记顺序、单一及多个环境、无限制任务、同一触发时刻的排序稳定性、东京和 UTC 调度到 Kolkata 展示、无效时区失败。PHP 8.5 的日期转换给出相同的三个时刻。根应用实际执行三语共同示例。
- 锁定依赖的调度回归 19 项通过、1 项子进程夹具忽略。真实 Redis 8.10.3 跨进程互斥、选举和中断通过。Rust 1.94.0 全仓格式、严格 Clippy、三语站点构建及 18 项浏览器检查通过。临时 Redis、隔离 Cargo 和文档产物已回收，提交前磁盘可用 99.84 GB（92.98 GiB），周额度剩余 36%。核心账本维持 66/66。日志保留于 `/private/tmp/openrust-schedule-list-options.lAgivy32`。

## 调度列表的 JSON 与 cron 展示时区

- 对照固定 Laravel v13.40.0 的 `ScheduleListCommand`、`CronExpressionTimezoneConverter` 和集成测试。旧版 `schedule list` 仅展示登记项，本批沿用原调度执行和 UTC 时点，只在列表中转换 cron。取下次 cron 触发时的时区偏移，按跨日进位拆行。涉及不可保留的日历语义时整条回退，原调度表达式与触发不变。 [固定转换源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/CronExpressionTimezoneConverter.php) · [固定上游测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Integration/Console/Scheduling/ScheduleListCommandTest.php#L270)
- `schedule:list --json` 输出 Laravel 对应字段及空数组。从编译后的登记信息取得回调文件和行号，Artisan 命令名使用 `./artisan`，互斥状态复用实际缓存锁。终端相对时间样式、详细模式和 ANSI 排版继续跟踪。
- 基于 `6071c403a` 的隔离快照，通过独立 Artisan 二进制比较固定上游的 62 个表达式用例。定向测试覆盖 DST 偏移、日历边界和回退、子分钟间隔与环境元数据。真实 Redis 8.10.3 子进程验证锁持有及清除后的字段变化。PHP 8.5 与 Carbon 3.8.4 对照月底、DST、亚秒及整周的相对时间边界。根应用实跑共同 JSON 示例。 [固定 JSON 契约](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/ScheduleListCommand.php#L83)
- 调度回归 21 项通过、1 项子进程夹具忽略。Rust 1.94.0 全仓格式、严格 Clippy、三语站点构建及 18 项浏览器检查通过。临时 Redis、隔离 Cargo 和文档产物已回收，提交前磁盘可用 98.72 GB（91.94 GiB），周额度剩余 35%。核心账本维持 66/66。日志保留于 `/private/tmp/openrust-schedule-list-json.eZ4cbngQ`。

## 调度列表的终端排版与详细模式

- 对照固定 Laravel v13.40.0 的普通与详细列表、重复秒数、列宽、持锁标记和命令参数样式。复核旧版 `schedule list`，旧命令直接输出登记项。OpenRust 的终端和 JSON 列表共用同一组调度行及缓存锁状态。默认显示相对时间，`-v` 显示带偏移的绝对时间和描述。详细模式用当前 Rust 二进制及 `artisan` 表示调用入口。复用项目的 `console` 依赖获取终端列宽和计算显示宽度，并沿用 Artisan 的 ANSI 开关。 [固定 Laravel 终端实现](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/ScheduleListCommand.php#L120) · [固定上游终端用例](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Integration/Console/Scheduling/ScheduleListCommandTest.php#L500)
- 基于 `f1dda9e2b` 的隔离快照，独立 Artisan 二进制通过 80 列管道、96 列 macOS 伪终端、自动颜色、相对时间、重复秒数、详细命令描述和纯 JSON 验收。真实 Redis 8.10.3 验证锁持有、清除后终端与 JSON 的标记变化。根应用实跑三语共同示例。
- 调度回归 22 项通过、1 项子进程夹具忽略。Rust 1.94.0 全仓格式、严格 Clippy、三语站点构建和 18 项浏览器检查通过。临时 Redis、隔离 Cargo 和文档产物已回收。提交前磁盘可用 98.00 GB（91.27 GiB），周额度剩余 35%。核心账本维持 66/66。日志保留于 `/private/tmp/openrust-schedule-list-text.rgoaYf4V`。
