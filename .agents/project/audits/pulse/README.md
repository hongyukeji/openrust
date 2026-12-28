# Pulse

## 数据库批大小的数字文本 {#pulse-database-chunk-values}

2026-12-28 从 `e70f8eebf` 接续。固定 Pulse `33cc6fc68cd3052aa06227e88e8d933dd3d70a51` 在 PHP 8.6.1／SQLite 上对三条指标实测批大小 `2`、`"2"`、`" 2 "`、`"2.0"`、`"2e0"`、`2.0` 均分为两次写入，`"1e0"` 分为三次。OpenRust 基线在同一实际 HTTP 请求改成数字文本后返回 500。数据库批大小现复用缓冲区的非负整数配置解析，保留正值和平台范围检查。 [固定存储实现](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Storage/DatabaseStorage.php)

Windows x64、Rust 1.99.0 在 `artisan-db-sqlsrv` 守卫运行 `cargo test --locked --offline -p openrust-pulse --test provider --test worker`，默认 SQLite Provider 47 项、Worker 3 项通过。MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `database_storage_reads_current_chunk_and_retention_in_one_request`。三库用实际 HTTP、查询事件和仓储值核对批分割，零、负数、小数、溢出及非数字文本均在写入前拒绝。缓冲区数字文本回归、库及两个测试目标严格 Clippy、范围格式和三语正文通过。日志位于 `target/tmp/pulse-db-chunk-values/`。

## 测试环境的迁移停用开关 {#pulse-migration-switch}

2026-12-28 从 `982c92f5a` 接续。固定 Pulse `33cc6fc68cd3052aa06227e88e8d933dd3d70a51` 的 PHP 8.6.1 九种配置对照确认，受支持的存储连接始终可以迁移，测试环境仅在采集关闭时跳过不受支持的连接。OpenRust 基线在实际 `migrate --force` 中对 `pulse.enabled=0` 退出 1。两条 Pulse 迁移现读取所属迁移应用的配置，按 PHP 真值处理采集开关。 [固定 PulseMigration](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Support/PulseMigration.php)

Windows x64、Rust 1.99.0。守卫 `artisan-db-sqlsrv` 运行 `cargo test --locked --offline -p openrust-pulse --test provider --test worker`，默认 SQLite 分别通过 47 项和 3 项。MySQL 8.4.13、PostgreSQL 18.7、MariaDB 11.8.10 各通过 `pulse_migrations_skip_disabled_unsupported_storage_only_in_testing`。四库分别作为实际迁移账本和受支持的存储端，同一个应用另配置具名 SQL Server 连接验证测试模式跳过和生产模式拒绝。`migrate:status` 显示跳过，账本维持零条。恢复受支持的默认连接后，两条迁移均完成。MariaDB 首轮缺少夹具预期标签，复验在隔离夹具中直接指定本机同版本的已核对镜像 ID。严格 Clippy、所涉 Rust 格式及三语正文通过。日志在 `target/tmp/pulse-migration-switch/`。

## 数据库存储读取当前批大小和保留期 {#pulse-database-runtime-settings}

2026-12-28 从 `71006f3a9` 接续。固定 Pulse 每次入库读取批大小，每次清理读取保留期。固定代码在 PHP 8.6.1 和 SQLite 上验证，一批三条指标从批大小 2 调为 1 后，写入语句数从 2 变为 3。保留期从七天调为一小时后，六条指标只留下三条新指标。显式设 null 回退为七天，六条均保留。原生基线对同一请求的配置变更仍产生两次写入，并保留六条指标。修复后 Provider 装配的数据库仓储每次操作读取当前配置，在写入开始前拒绝无效批大小。单独构造仓储时仍可传入明确的批大小、保留期和测试时钟。 [固定存储实现](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Storage/DatabaseStorage.php)

Windows x64、Rust 1.99.0，通过 `artisan-db-sqlsrv` 守卫载入相同测试制品。SQLite 的 Provider 46 项、Worker 3 项通过。MySQL 8.4.13、PostgreSQL 18.7 各通过 `database_storage_reads_current_chunk_and_retention_in_one_request`。三库经 Artisan 迁移后通过 HTTP 与实际 SQL 事件核对批分割、零批大小拒绝后没有写入、当前保留期和 null 回退。普通依赖图分别核对默认关闭、Pulse 单开和 Telescope 组合启用。库与两个目标通过 `cargo clippy --locked --offline -p openrust-pulse --test provider --test worker -- -D warnings`，所涉 Rust 格式、三语正文及差异检查通过。日志在 `target/tmp/pulse-storage-runtime/`。

<a id="livewire-browser-request-oracle"></a>

## 当前浏览器的 Livewire 请求归因

2026-12-27 在隔离 SQLite 应用中运行固定 Pulse `33cc6fc68cd3052aa06227e88e8d933dd3d70a51`。固定 Laravel 13.40.0 的新鲜安装被 Composer 的安全检查拦截，本次补充实测使用 Laravel 13.49.0、Livewire 4.4.13、PHP 8.6.1 和真实 Chrome。固定 Pulse 代码保持原样，Laravel 13.40.0 与 Livewire 3.8.12、4.4.10 的卡片、轮询和持久中间件证据仍见下文。 [固定 Pulse 请求记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowRequests.php) · [固定 Pulse 用户请求记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/UserRequests.php)

真实浏览器从普通页面和忽略规则内的页面触发两次 Livewire POST，均返回 200。浏览器抓到的首个组件快照指向原页面。SQLite 只留下普通页面的 GET 和 POST 慢请求记录，POST 条目的来源为实际 Livewire 更新路由。同一认证用户有两条普通请求和两条慢用户请求记录。官方面板的访客、登录及退出状态依次返回 403、200 和 403。登录态实测切换至六小时周期、选择慢请求用量并接收自动轮询的 200 响应。

OpenRust 对应入口见本账本的[请求终止采样](#request-termination-sampling)及[首屏卡片延迟加载及隔离](#首屏卡片的延迟加载与隔离)中的原生 HTTP、浏览器及三库结果。本批补充上游浏览器对照。守卫 `artisan-db-sqlsrv` 的 `oracle-dashboard-retry.log` 退出 0，耗时 10.42 秒。证据和锁文件摘要在 `target/tmp/artisan-db-sqlsrv/pulse-livewire-baseline/receipt.json`，收据 SHA-256 为 `fcb8c5b40faaa9261abee6f6111f0dffb38763864bef846f599449c68fd415f7`。

## 单个记录器的采集开关 {#individual-recorder-switch-values}

2026-12-27 从 `7c8351d6c` 接续。固定 Pulse 依 PHP 真值检查记录器 `enabled`，空配置项回退到开启。SQLite 实际 HTTP 对照中，`SlowRequests.enabled=0` 时仍注册记录器，`Servers.enabled="0"` 时实测 `pulse:check --once` 仍入库。默认注册、请求期间的采样判定和服务器采样现在复用同一判定。 [固定 Pulse 记录器注册](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L99-L118)

Windows x64、Rust 1.99.0。SQLite 的 Concerns 5 项、Provider 45 项及 Worker 3 项通过，Artisan 心跳实测停用与恢复。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `recorder_options_control_startup_registration_and_current_request_recording`。三库核对应用启动注册、运行时停用、实际 HTTP 与仓储记录。库及三个测试目标通过严格 Clippy，改动范围通过格式、三语正文与品牌检查。日志为 `target/tmp/artisan-db-sqlsrv/pulse-recorder-switch-{baseline,final}.log`。

## 缓冲上限的数字文本配置 {#numeric-ingest-buffer}

2026-12-27 从 `a10bf5242` 接续。固定 Pulse 在每次检查时把当前配置同已缓冲数量比较。SQLite 实际 HTTP 基线在上限从默认值换成 `"1e0"` 或 `"0"` 后仍保留记录，最终只能显式刷入。配置仓储现在接受可表示的非负整数及数字文本。严格超过上限才自动写入，负值和溢出按配置错误处理，已接收的内容仍可显式入库。 [固定 Pulse 缓冲检查](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L324-L346)

Windows x64、Rust 1.99.0。SQLite 的 Concerns 5 项、Provider 44 项及 Worker 3 项通过。MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `ingest_reads_the_current_buffer_limit_in_the_same_http_request`，核对同一请求内的数值和数字文本、等于与超过上限、零、默认回落和两个无效配置。库与三个测试目标严格 Clippy、改动范围格式及三语正文通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-numeric-buffer-{baseline,final}.log`。

## 慢查询长度上限的数字文本配置 {#numeric-query-length}

2026-12-27 从 `4723ae0f3` 接续。固定 Pulse 先按完整 SQL 检查忽略规则，再限制写入键的长度。SQLite 实际 HTTP 基线收到字符串 `"9"`、`"9e0"` 后只产生一条预期的截断记录。修复复用框架的数字文本解析，接受可表示为长度的正整数。零继续保留完整 SQL。 [固定慢查询记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowQueries.php#L45-L56)

Windows x64、Rust 1.99.0。SQLite 的 Concerns 5 项、Provider 44 项及 Worker 3 项通过。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `slow_query_filter_matches_full_sql_before_limiting_the_stored_key`，实测完整 SQL 的忽略匹配、整数和数字文本截断，以及零值保留原文。Pulse 库与三个测试目标严格 Clippy、格式及三语正文通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-query-length-{baseline,final}.log`。

## 慢操作阈值的数字文本配置 {#numeric-thresholds}

2026-12-27 从 `bec5b8633` 接续。固定 Pulse 从直接阈值或首条匹配的规则取得毫秒值，空匹配回退到 `default`。原生 SQLite HTTP 对照把直接阈值 `"0"` 当作无效规则，漏掉一条慢请求。直接阈值、匹配规则和默认值现共用已验证的数值文本转换，保持有序匹配与既有空值回退。 [固定 Pulse Thresholds](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/Thresholds.php#L18-L33)

Windows x64、Rust 1.99.0，SQLite 的 Concerns 5 项、Provider 44 项及 Worker 3 项通过。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `numeric_text_thresholds_apply_to_scalar_rules_and_defaults`。三库核对实际 HTTP 响应、低值和高值阈值、科学计数法、首条空匹配的回退和仓储数量。Pulse 库与三个测试目标严格 Clippy、文件格式和三语正文通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-numeric-threshold-{baseline,final}.log`。

## 采样率的数字文本配置 {#numeric-sampling-rates}

2026-12-27 从 `447e925f4` 接续。固定 Pulse 将采样率交给 Laravel Lottery 或确定性采样比较。原生 SQLite HTTP 基线以字符串 `"0"` 配置时仍写入一条慢请求。记录器和授权指标端点现共用框架的数值文本解析。普通数字、数字文本和科学计数法解析为相同的采样率，既有范围检查继续用于采集。 [固定 Pulse Sampling](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/Sampling.php#L12-L26)

Windows x64、Rust 1.99.0。SQLite 的 Provider 43 项和 Worker 3 项通过。独立 MySQL 8.4.13、PostgreSQL 18.7 各通过 `numeric_text_sample_rates_control_request_recording_and_dashboard_values`，核对实际 HTTP 样本、三种边界输入、动态变更及面板返回值。Pulse 库和两个测试目标严格 Clippy、改动文件格式、三语正文通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-numeric-sampling-{confirmed-baseline,final}.log`。

## 应用配置的采集开关 {#provider-recording-enabled}

2026-12-27 从 `4ad1b573f` 接续。固定 Pulse 在服务提供者启动时按 PHP 真值判断 `pulse.enabled`。旧版 SQLite 实际 HTTP 对照在配置为 `null` 时仍启用实例采集及默认请求 Recorder。OpenRust 改用框架已有的真值判断，使实例采集和默认 Recorder 登记读取同一个设置。配置关闭后，已获授权的指标入口仍读取既有记录。 [固定 Pulse 服务提供者](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/PulseServiceProvider.php#L65-L85)

Windows x64、Rust 1.99.0。经构建守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite 分别通过 42 项和 3 项。独立 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `provider_applies_the_recording_switch_to_manual_and_automatic_recorders`，核对七种配置、直接记录、默认请求 Recorder 和历史指标读回。相关库和测试目标严格 Clippy、修改文件格式、三语正文及品牌检查通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-recording-enabled-{baseline,final}.log`。

## 指标查询选项的值类型 {#pulse-query-option-types}

2026-12-27 从 `b246a4b9d` 接续。固定 Pulse 将周期、用量和卡片排序声明为字符串属性。OpenRust 原生指标端点在 SQLite 的实际 HTTP 基线中，把五种结构化值当作参数缺省并返回 200，包括周期数组、周期对象、用量数组、异常排序数组和慢查询排序对象。现在已选择的指标查询选项统一拒绝非字符串值并返回 400。未请求的卡片仍忽略自身选项，字符串形式的未识别排序值继续使用卡片默认排序。 [固定周期属性](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Concerns/HasPeriod.php#L9-L26) · [固定用量属性](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Usage.php#L26-L47) · [固定卡片组件](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider`，SQLite 41 项通过。隔离 MySQL 8.4.13 与 PostgreSQL 18.7 复用同一制品各通过 `dashboard_selected_cards_skip_unrequested_queries_and_keep_the_complete_response`，核对选择卡片、结构化用量参数拒绝、未选卡片的参数隔离及完整响应。Pulse 库与 Provider 严格 Clippy、范围格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-query-options-{baseline,final}.log`。

## 请求终止阶段的用户归因 {#termination-remembered-user}

2026-12-27 从 `4c8ac1375` 接续。固定 Pulse 在请求生命周期结束时运行慢请求和用户请求记录器，并从认证状态或已记住的身份归因。OpenRust 基线从 HTTP 内核复现延后工作调用 `remember_user` 后，`user_request` 与 `slow_user_request` 均缺失。首轮回归进一步确认，第一个记录器入库时会清空备用身份，第二个记录器因此漏记。现在两个记录器共用一次请求终止时的身份快照，优先使用已解析的认证身份，然后使用同一 Pulse 实例上更新后的备用身份，也保留响应前已记住的身份以跨越正常的缓冲清理。 `flush` 和 `ingest` 的清理契约沿用原实现。 [固定慢请求 Recorder](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowRequests.php#L34-L70) · [固定用户请求 Recorder](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/UserRequests.php#L34-L62) · [固定入库与清理](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L246-L301)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite Provider 41 项、Worker 3 项通过。独立 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `request_recorders_read_a_user_remembered_by_deferred_work` 与 `dashboard_rechecks_a_browser_session_after_sign_out`。应用 HTTP 内核和仓储核对低缓冲触发入库、延后身份、已有认证、后续匿名隔离及实际会话登出。Pulse 库与两个测试目标严格 Clippy、范围格式、三语正文和差异检查通过。日志 `target/tmp/artisan-db-sqlsrv/pulse-late-user-{confirmed-baseline,regressions,shared-regressions,mysql,pgsql}.log`。此次 Livewire 使用原生 HTTP 快照，PHP 客户端的完整更新链继续按原专项跟踪。

## 慢查询与异常位置开关 {#recorder-location-values}

2026-12-27 从 `7b259fe8a` 接续。固定 Pulse 直接按 PHP 真值判断 `SlowQueries.location` 与 `Exceptions.location`。旧版 OpenRust 只有显式布尔 `false` 才关掉位置采集。SQLite 上的应用 HTTP 基线中，使用 `null`、`0` 或 `"0"` 后，慢查询和异常条目仍各写入三条位置。两个记录器改用框架已有的 PHP 真值判断。省略 `location` 时仍使用原生默认设置。 [固定慢查询记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowQueries.php#L35-L60) · [固定异常记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Exceptions.php#L43-L61)

Windows x64、Rust 1.99.0 经构建守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-pulse --test provider --test worker`，SQLite 的 Provider 40 项和 Worker 3 项通过。独立 MySQL 8.4.13 和 PostgreSQL 18.7 用同一 Provider 制品各通过 `slow_queries_use_the_query_event_source_and_respect_the_location_switch` 与 `exceptions_keep_concrete_types_and_the_captured_origin_through_reporting`。三库从 HTTP 响应和实际仓储核对显式关闭、当前配置与来源保留。普通依赖图验证默认关闭、显式 `pulse` 启用。日志为 `target/tmp/artisan-db-sqlsrv/pulse-recorder-location-values-{baseline,verified,mysql,pgsql,clippy}.log`。

Pulse 库及 Provider、Worker 测试目标严格 Clippy 通过。改动文件格式、三语正文及差异检查通过。

## 入库时读取当前缓冲和清理配置 {#dynamic-ingest-config}

2026-12-27 从 `4eff9d8b5` 接续。固定 Pulse 在缓冲检查和非空批次入库时分别读取当前配置。旧版 OpenRust 在真实 HTTP 请求中复现两项差异。修改缓冲上限后，四条记录仍等到显式入库。打开清理抽样或回落到旧键后，过期记录仍保留。现在 Provider 从当前配置读取上限和清理赔率，保留缓冲空值的默认上限、嵌套配置优先及空值回落。运行时的无效清理配置报告一次错误，已接收的指标仍然入库。 [固定 Pulse 入库与缓冲检查](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L274-L344)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite Provider 40 项、Worker 3 项通过。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 使用同一测试程序执行 `ingest_reads_the_current_ --nocapture`，各通过 2 项。三库均通过真实 HTTP 响应与仓储记录核对动态上限、零上限、默认上限、清理禁用、旧键回落、无效赔率和有效期内记录。Pulse 库及两个测试目标严格 Clippy、修改文件格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/pulse-buffer-limit-baseline.log`、`pulse-trim-lottery-baseline.log` 和 `pulse-ingest-config-{final,mysql,pgsql,clippy}.log`。

## 组合队列记录器的配置错误隔离 {#combined-queue-recorder-errors}

2026-12-27 从 `b9770c213` 接续。固定 Pulse 为 `Queues` 和 `UserJobs` 分别注册监听和延迟采集。应用通过 OpenRust 的公开 `Recorders` 接口组合注册时，两者在同一个延迟回调中处理入队事件。SQLite 的实际 HTTP 入队基线复现无效的 `Queues.sample_rate` 使已认证用户的 `user_job` 缺少一条。现在各记录器独立报告检查错误，同一任务的另一项指标继续采集。 [固定队列记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Queues.php#L46-L91) · [固定用户任务记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/UserJobs.php)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite Provider 38 项与 Worker 3 项通过。独立 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `combined_queue_recorders_isolate_configuration_errors`。三库分别使 `Queues` 或 `UserJobs` 的采样率无效，经认证 HTTP 入队、报告一次错误、保存健康的用户任务条目或队列桶，再由实际 Artisan Worker 消费并清空队列。Pulse 库及两个测试目标严格 Clippy、修改文件的格式和三语正文检查通过。

## 组合请求记录器的配置错误隔离 {#combined-request-recorder-errors}

2026-12-27 从 `c65852a7b` 接续。固定 Pulse 为慢请求和用户请求分别注册生命周期回调，各自通过 `Pulse::rescue` 报告错误。OpenRust 的默认 Provider 也分别注册记录器。应用通过公开 `Recorders` 接口组合注册时，两个记录器共享请求处理，SQLite HTTP 基线复现无效的 `SlowRequests.ignore` 使健康的 `user_request` 缺少一条。现在采样率、忽略规则和阈值的失败交给现有错误处理器，其他记录器继续处理同一请求，请求结束后仍会写入缓冲指标。 [固定 Pulse 回调注册](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L99-L132) · [固定慢请求记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowRequests.php#L34-L55) · [固定用户请求记录器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/UserRequests.php#L34-L62)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite Provider 37 项与 Worker 3 项通过。独立 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `combined_request_recorders_isolate_configuration_errors`。应用以公开接口注册组合记录器，通过实际认证 HTTP 请求分别触发无效慢请求忽略规则和无效用户请求采样率。两种请求均成功，各报告一次错误，仓储分别确认 `user_request` 或 `slow_request` 和 `slow_user_request` 正常入库。Pulse 库和两个测试目标的严格 Clippy、修改文件的格式及三语正文检查通过。

## Livewire 页面路径的类型处理 {#livewire-memo-path-values}

2026-12-27 从 `44a7789f9` 接续。固定 Pulse 从已解码快照中读取非 null 的 `memo.path`，再通过 Laravel 的字符串前缀处理。PHP 8.2.9 的本机探针确认数字和布尔值按字符串处理，数组和对象触发类型错误。OpenRust 改用框架的字符串前缀及 PHP 浮点转换，结构值沿用采集错误边界。路径缺失或为 null 时按更新路由采集。探针保存在 `target/tmp/artisan-db-sqlsrv/pulse-livewire-memo-path.php`。[固定 Pulse 路由解析](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/LivewireRoutes.php#L14-L29) · [固定 Laravel 字符串前缀](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php#L1402-L1425)

Windows x64、Rust 1.99.0 的 SQLite 旧版经实际 HTTP 复现 14 条慢请求记录，预期 12 条。修复后经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，分别通过 36、3 项。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 使用同一制品各通过 `request_recorders_attribute_named_livewire_updates_to_the_decoded_page`。核对整数、浮点数、两种布尔值、null 回退、两种结构值拒绝、认证用户计数和 HTTP 响应。普通依赖图确认 Pulse 默认关闭并可显式启用。日志为 `target/tmp/artisan-db-sqlsrv/pulse-livewire-memo-path-{baseline,fixed,mysql,pgsql}.log`。

Pulse 库、Provider 和 Worker 目标严格 Clippy 通过。改动文件格式、三语正文和差异空白检查通过。

## Livewire 快照类型校验 {#livewire-snapshot-input-shape}

2026-12-27 从 `a93ff7c25` 接续。固定 Pulse 将有值的首个 Livewire 快照作为 JSON 字符串解析。PHP 8.2.9 探针确认非空对象、非空数组会触发类型错误，空对象和空数组沿用更新路由。OpenRust 过去把所有非字符串都当作缺失快照。SQLite HTTP 回归送入两种非空结构后多出两条慢请求。现在保留快照类型直到对应 Recorder 实际采样，有效 JSON 仍归入 `memo.path`，空结构走更新路由，非空结构走原有的采集错误处理。 [固定 Livewire 路由解析](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/LivewireRoutes.php#L15-L30)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 复用同一制品。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `request_recorders_attribute_named_livewire_updates_to_the_decoded_page`。真实 HTTP 保持原响应，仓储核对慢请求、两种用户计数、空快照回退和普通路由隔离。默认 `provider` 与 `worker` 目标分别通过 36 项、3 项，Cargo 普通依赖图确认默认应用关闭 Pulse，显式 `pulse` 才接入。Pulse 库及两个测试目标严格 Clippy、全仓格式和三语正文检查通过。

## 会话登出请求的用户归因 {#logout-request-attribution}

2026-12-26 从 `eddd073ee` 接续。固定 Laravel Pulse 监听会话守卫的 `Logout` 事件，将用户身份留到请求结束。OpenRust 在退出后从守卫读到空身份，两个请求 Recorder 因此漏记实际执行登出的用户。启用的 Pulse Provider 通过原生同步事件订阅把用户交给现有请求作用域内的 `Pulse::remember_user`。请求结束时优先使用仍然有效的认证身份，登出时按已保留的身份归因。 [固定 Laravel Pulse Provider](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/PulseServiceProvider.php#L115-L132)

Windows x64、Rust 1.99.0 在隔离源码通过实际 HTTP 内核、认证会话 Cookie 与 Pulse 入库复现。旧版 SQLite 的普通请求条目为零，预期一条。修复后用户 `42` 的 `user_request`、`slow_user_request` 各一条，同 Cookie 的后续访客请求继续被看板拒绝，访客再次登出仅产生慢请求通用条目。守卫 `artisan-db-sqlsrv` 内运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite 通过 36 个 Provider 和 3 个 Worker 用例。

同一制品通过 `PULSE_TEST_DRIVER=mysql` 和 `PULSE_TEST_DRIVER=pgsql` 分别使用 `scripts/fixtures/mysql_acceptance.py` 及 `scripts/fixtures/postgres_acceptance.py`。MySQL 8.4.13 与 PostgreSQL 18.7 均通过 `dashboard_rechecks_a_browser_session_after_sign_out`。测试沿用现有 HTTP 会话回归，覆盖看板和卡片请求的授权与撤销；最终独立部署及浏览器矩阵仍按专项验收执行。

Pulse 库、Provider 和 Worker 测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式、三语正文和差异空白检查通过。

## 独立注册出站与异常采集器 {#independent-service-recorders}

2026-12-26 从 `1e9be2d63` 接续。固定 Pulse 在注册事件监听器之外，还调用 Recorder 的服务接入入口。OpenRust 的 `Pulse::register` 原先只注册事件，默认 Provider 另为出站请求和原生异常安装回调。现通过同一注册流程调用可选的 `Recorder::register(&Application)`，由这两个 Recorder 使用框架容器扩展机制接入首次解析或已解析的服务，沿用各自的配置仓储。实际采集根据当前应用的 Pulse 注册表确认归属，避免共享服务在另一应用作用域内使用错误的设置。[固定 Pulse::register](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L99-L132) · [固定出站采集器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowOutgoingRequests.php) · [固定异常采集器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Exceptions.php)

Windows x64、Rust 1.99.0 的旧版隔离源码中，显式注册后进入实际 Artisan 初始化的应用、回环 HTTP 和异常报告入口。SQLite 的出站请求及异常条目数均为零，预期各一条。默认应用的普通依赖树不包含 Pulse，显式启用 `pulse` 时接入扩展。

修复后经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider --test worker`，SQLite 的 36 项 Provider 和 3 项 Worker 通过。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 从同一测试制品分别通过 `explicitly_registered_recorders_attach_to_http_and_exception_services`。测试覆盖禁用的对照应用、客户端延迟解析、已解析异常处理器和两个应用共享客户端，实际核对每个启用应用各有一条出站请求及异常记录。Pulse 库和两个测试目标的严格 Clippy、全仓 878 个 Cargo 目标格式、三语正文及差异空白检查通过。

## 2026-12-26 请求终止时的采样配置 {#request-termination-sampling}

从 `61da768c6` 接续。固定 Pulse 在 HTTP 内核完成终止流程后才调用 `SlowRequests` 和 `UserRequests` 的 Recorder。此前 OpenRust 在准备响应时决定是否采样，终止或延后回调内更新配置后，采集仍沿用旧值。现继续在请求处理中捕获路由、认证身份和已解析的首个组件快照，于原有终止回调中读取当前配置并按采样结果做页面归因。[固定 SlowRequests](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowRequests.php) · [固定 UserRequests](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/UserRequests.php)

实际 HTTP 用例发送两个具名 Livewire 更新，延后回调依次把两个 Recorder 的采样率由 0 改为 1、由 1 改为 0。旧实现采集了应抑制的页面。修复后首个请求写入正确页面的慢请求条目，以及认证用户的普通和慢请求条目，第二个请求不增加条目。用例使用原生 HTTP 的 Livewire 快照结构。

Windows x64、Rust 1.99.0 的隔离源码经 `artisan-db-sqlsrv` 守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider`，SQLite 的 35 项通过。使用 `PULSE_TEST_DRIVER=mysql` 或 `pgsql` 搭配两个隔离数据库夹具，MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `request_recorders_read_livewire_sampling_options_after_deferred_work`。Pulse 库和 Provider 目标的严格 Clippy、工作区格式及三语内容通过。

## 2026-12-26 Windows 磁盘路径采样 {#windows-volume-sampling}

固定 Laravel Pulse 在 Unix 约定下以冒号分隔目录。OpenRust 的包默认配置和已发布的 Rust 模板共用 `std::env::split_paths`，Unix 沿用冒号，Windows 使用分号并保留盘符。Windows 的 `canonicalize` 会生成扩展路径，采样时以相同形式处理卷挂载点，继续选择最具体的挂载位置。 [固定 Pulse 配置](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/config/pulse.php) · [Rust 路径列表](https://doc.rust-lang.org/std/env/fn.split_paths.html) · [Rust 路径规范化](https://doc.rust-lang.org/std/fs/fn.canonicalize.html)

以 `c22cd582b` 为开发基线，在 Windows x64、Rust 1.99.0 的隔离源码由真实 `pulse:check --once` 采集 SQLite `system` 指标。修复前没有任何磁盘条目，修复后按配置顺序记录两个绝对路径，其中一个含空格，忽略不存在的目录，容量与用量有效。守卫内运行 `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider`，34 项通过。三语配置说明已更新，其他平台和最终制品随集中验收复验。

## 2026-12-17 多组件更新的请求归因

对照[固定 LivewireRoutes](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/LivewireRoutes.php)，在原生 HTTP 内核中颠倒两个组件的顺序。首个页面为 `orders/terminal` 时，422 响应记录一条慢请求及 `via /api/updates`。首个页面为 `ignored` 时不增加请求计数。SQLite 记录的耗时包括终止中间件和两层延后任务，至少 115 毫秒。macOS `cargo test --locked -p openrust-pulse --test provider` 33 项通过，补传路由命名错误后单独复跑生命周期测试通过。工作区格式、严格 Clippy 通过。这里使用原生路由接收组件快照，未启动 PHP Livewire 客户端。

## 2026-12-17 异步采集取消

`a2546bf0e` 修复采集取消后丢失尚未开始的回调。macOS 使用构建守卫执行 `cargo test --locked -p openrust-pulse --test provider --test worker`，默认 Provider 33 项和 Worker 3 项通过。取消前两条待执行回调加上等待期间新排入的一条，修复前仅写入一条，修复后按顺序写入三条。已开始的回调不重放，`flush()` 后取消也不会恢复旧批次。回调返回错误时按固定上游停止当前批次。

HTTP 验证已匹配的 API 回退路由与未匹配请求、延迟渲染 Blade 失败时的原始模板和异常类。Worker 核对六次显式上报和一次终态失败，普通重试只写日志。工作区格式和严格 Clippy 通过。

## 调研与范围

2026-11-21联网读取GitHub官方仓库API，laravel/pulse为活跃MIT项目（1733 stars，仅作当次背景，不作为采用依据）；web搜索／网页解析未返回正文，实际使用GitHub API与固定源码归档。固定来源[laravel/pulse](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51)，完整归档位于tmp/openrust-ecosystem-20261121/upstream/laravel-pulse。归档未含tests，另从raw.githubusercontent.com取得固定DatabaseStorageTest.php，存于tmp/openrust-pennant-20261121/pulse-storage-upstream-tests.php。旧版v0.x未发现独立Pulse包。

采用官方Entry／Value、数据库四种bucket、预聚合与tail组合、Storage／Redis／Null ingest、Recorder和命令职责；复用原生数据库／Redis／事件／缓存／生命周期及授权，不另建通用监控内核。许可证随包保留。PHP Livewire需转换为原生授权HTTP界面，静态类型注册代替动态类扫描，差异与验收分别记录。

## 当前进度

本节为实现期保存点，最终验收见文末。首先完成Entry／Value与三库SQL聚合存储，再实现ingest、记录器／生命周期、命令与授权面板，最后三语文档、浏览器及全组合验收。尚未验收通过，不计作交付。用户要求独立执行，不联系其他对话，问题与结果直接维护本目录及交付账本。

## 实现与验证保存点（2026-11-21）

已接入原生三表迁移、四种bucket、Storage／Null／Redis ingest、HTTP／队列／缓存／异常／慢SQL／外部HTTP记录器、服务器采样、四条Artisan命令及授权面板。默认应用保持可选包发现，配置／迁移／视图归包；发布视图通过原生Factory覆盖，已解析路径缓存遵循原生ViewFinder语义。Facade提供常用静态入口，ResolvesUsers可替换；默认用户详情复用原生认证Provider，读取不到记录时显示ID。

- 系统采样复用[sysinfo 0.38.4](https://github.com/GuillaumeGomez/sysinfo/tree/v0.38.4)，MIT，MSRV1.88；仅启用system／disk，原生OS调用替换上游shell管道。CPU／内存支持应用内替换检测器，SharedBeat按实例15秒节流，异步入口使用spawn_blocking。
- 慢查询早期实现使用 [backtrace 0.3.76](https://github.com/rust-lang/backtrace-rs/tree/775f6a1ba62e7d35a1fac76e64c61d9d4687b5f2)。当前使用数据库事件提供的编译期调用位置，并按实际 Cargo 包目录区分框架、Pulse 和第三方来源。无合格位置写空字符串，关闭位置记录写 `null`。发布构建与 Cargo 路径重映射验收见[扩展对齐账本](../extension-parity.md#pulse-slowqueries-数据库调用来源)。Rust Error 不保证携带调用栈，异常位置可以经 report／ExceptionReported 显式提供。
- Redis批量写入复用redis-rs原生Pipeline，核心Connection仅公开既有批处理执行入口与类型。流持久化成功后XDEL；存储失败／无效载荷保持条目便于恢复。不声称跨消费者或数据库成功后Redis删除失败的严格一次语义，上游同样不使用consumer group。
- PG NUMERIC之前由f64按错误wire类型绑定，真实PG返回insufficient data left in message。核心复用已有BigDecimal依赖与SQLx NUMERIC编解码，保留精确十进制文本，拒绝无效数字。服务端允许保留尾零，测试按十进制值与长小数精度验收，不改变字段scale。
- 原生RouteMetadata向诊断事件保留规范路由URI／domain／action；Kernel在请求入口清理旧匹配信息，避免提前拒绝的请求继承旧路由。

当前实际通过：Rust1.94包9项测试（含真实Worker），SQLite聚合窗口／并发／回滚，Redis批量／失败重试／保留，面板Gate拒绝与授权／原生模板覆盖，服务器命令；MySQL8.4.13两项最终存储测试通过。固定PHP8.5.12隔离容器运行未修改上游预聚合方法，125组数据生成fixture；124组可持久化组合逐项对照，全部null聚合按上游NOT NULL约束验证失败与事务回滚。容器sha256:1ff5b45922ab30f418447c6089dbe2eba5f01e0b2742863d0327ac349305d70f。PHP最小Collection／时钟适配不代表完整PHPUnit环境。

PG18.7扩展测试首次复验因1.2500与1.25文本断言不同失败，精度本身保持；已修正验收比较，待完整重跑。严格Clippy、根应用feature开关／配置缓存、三库原生入口、缓存驱动、浏览器、三语文档及最终组合仍待闭合，不能计作O05交付。

PHP关联数组的首次匹配顺序在Rust配置中用`[[pattern,value],...]`明确表达；对象形式仍支持，但顺序遵循JSON对象的既有排序，不全局开启serde_json preserve_order以免改变其他包。Entry／Value按Rust值所有权传递，返回Entry的聚合标志与buffer共享；其他公开数据字段的复制后修改不回写已缓冲快照。

## 原生集成与公开接口补验（2026-11-21）

新增真实TCP外部HTTP、原生SQL／缓存／带类型异常日志及已认证／访客连续请求测试，发现并修复生命周期结束后Pulse记录自身入库SQL：延迟回调持有旧scoped实例，而原生事件在新scope解析服务。忽略状态现在同时保留于当前异步任务并按应用Options身份隔离，Listener在解析新Pulse前检查；取消／嵌套忽略恢复及延迟回调失败已有回归。该保存点默认错误通过原生日志报告，最终按固定上游改为静默，可替换回调；用户解析保留原生认证错误来源。

按固定上游补齐公开Recorder契约、十类命名Recorder与register／recorders；编译型类型和显式事件名称替代PHP反射，禁用配置在启动时阻止注册，自定义原生事件与双应用隔离通过。CSS路径／可信HTML追加去重、缺文件错误与发布模板覆盖通过；css getter与withCss setter表达Rust不能重载的上游css，js返回原生面板脚本。面板保留自定义模板资源注入标记，不加载Livewire。

MySQL8.4.13别名模式最初因value列歧义失败，已按固定上游分别限定目标表与laravel_upsert_alias；核心Connection新增getConfig读取构造时解析配置。最终别名存储2项与PG18.7存储2项均通过。file、独立Redis8及database缓存SQLite／PG18.7／MySQL8.4.13均通过服务器按实例15秒节流、共享重启信号和锁竞争；独立Redis流失败重试／trim亦通过。Redis未清库，仅删除测试专有键并回收专属无卷容器。

启用Telescope的包测试14项通过，包括长期pulse:check在退出前逐轮存储Telescope条目、收到共享cache重启信号退出。默认LogWatcher只记录error，测试按真实默认级别修正探针，未降低产品默认。组合通过可选依赖，在仅启用Pulse时不装配Telescope。VAPOR_SSM_PATH的一次检查行为已接入，仍待独立验收。包与Telescope当前快照严格Clippy通过；后续源码补充仍须最终复验。

实际原生HTTP／生产Gate面板桌面与375px手机检查通过：10卡片、CPU／内存／磁盘进度条、队列SVG、四种period、刷新、访客403／无效period400、恶意文本无HTML执行。截图已人工检查，发现手机表头／数字折行并进行针对性样式调整，待最终浏览器复验。三语正文已补齐并通过内容检查，独立站点构建／浏览器仍待。

根原生配置／feature启用与默认骨架共3项通过，缓存命中后无效PULSE_ENABLED／APP_DEBUG不影响配置；关闭feature、三库根入口、最终相关核心回归与组合API尚待。磁盘停线后全部target已按授权安全清空（保留六锁inode与全部数据卷），接下来需要重建；既有通过证据保留，不将已删产物当作仍可运行。O05仍在验收，不记全部完成。

## O05单包最终验收（2026-11-21）

本节覆盖上方历史保存点的待重跑状态。Rust1.94最终包组合16项通过（含9项Provider、真实Worker、Telescope长期命令逐轮存储、缓存／Redis／聚合）。新增公开rescue成功／失败回调、只读用户解析器明确拒绝字段覆盖、legacy users批量解析与应用隔离、三语指标示例实际HTTP入口；report改为原生ExceptionReported派发，默认错误回调按固定上游静默。用户fields回调仍可自定义，错误source保留原生链。

存储在PostgreSQL18.7与MySQL8.4.13别名模式最终各2项通过；SQLite包含在包套件。缓存file、独立Redis8及database的SQLite／PG18.7／MySQL8.4.13通过节流、锁及重启信号；隔离Redis流重试／trim通过。根应用Pulse＋Telescope的配置与骨架3项、关闭feature3项、PG／MySQL原生配置入口各1项通过。三库根入口实际执行迁移、发布保留定制和配置缓存后无效环境变量隔离。

原生HTTP生产Gate桌面／375px手机重新验收通过，已人工查看手机长截图确认表头／数字不再逐字符折行。10卡片、资源进度、队列SVG、四个period、刷新、403／400及恶意内容纯文本均通过。VAPOR_SSM_PATH运行pulse:check不带--once，在10秒超时约束内正常退出。相关核心http_observation4项＋extension_core_contracts3项通过。包全部targets含Telescope严格Clippy、当时完整快照fmt通过；依赖自身rav1e／imgalifier／sqlx-sqlite既有警告不计自身lint通过。三语内容／独立站点构建、12项Pulse＋12项通用＋6项全部导航浏览器通过，实际支持状态页20篇，按正文动态计算。

证据位于tmp/openrust-pulse-20261121/：tests-final.log、storage-postgres-final.log、storage-mysql-alias.log、cache-*-final.log、configuration-final-combined.log、configuration-off.log、configuration-{postgres,mysql}.log、browser-final.log、clippy-final.log、fmt-final.log、core-regressions.log、docs-build-final.log及docs-*-final.log。Cargo.lock与隔离快照包集合和依赖内容一致，未替换其他协作者锁文件。

O05单包验收关闭，接续O06。语言适配明确保留：原生HTML／JS替换PHP Livewire；显式Recorder注册替代反射；css重载用withCss；aggregateTotal切片统一返回按类型结果；带类型异常由class／location表达并异步派发；用户默认通用认证Provider逐ID查询，自定义ResolvesUsers可批量；legacy users用ID映射；应用作用域自动选择容器，无setContainer变更操作。错误与取消不保证持久入库。最终全扩展／API组合及完整上游差异继续单列，不能计为整个路线图完成。

## 扩展审计修复（2026-11-21）

参考生成器固定 Entry／DatabaseStorage 原文件与来源，原聚合 fixture 复现并逐个拒绝篡改；Livewire／原生视图取舍补候选比较，未改生产功能。 统一命令、环境、结果和边界见[全量扩展修复记录](../extension-design-review.md#修复验收与交付边界)。

## CacheInteractions 缓存事件对照

PHP 8.5.12 使用固定 Laravel 的缓存 Repository、ArrayStore、固定 Pulse Recorder 和 Ingest 消费者验证命中与未命中。两种事件分别入库，值为空，时间戳取自事件发生时。多个分组规则命中时使用首个规则，忽略规则过滤原始键。事件进入延迟队列后将采样率设为零，实际消费时丢弃该条。证据为 `target/tmp/observability-parity/pulse-cache-interactions-upstream.log`。 [固定 CacheInteractions](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/CacheInteractions.php)

固定 PHP 探针将采集时间推后一秒后，命中和未命中仍保留事件发生时的秒级时间戳。Rust 通过应用 HTTP 路由访问实际缓存，并跨到下一秒后结束请求。通过数据库查询确认两条记录按未命中、命中排序，键均为首条匹配规则生成的 `feature:*`，值为空，时间戳均属于缓存操作期间。忽略键和采集前降为零的采样率均未增加条目，公开计数聚合对两类记录分别返回 1。

macOS 将 file、database、Redis 8.10.3 缓存与 SQLite、PostgreSQL 18.7、MySQL 8.4.13 存储逐一组合，九组均通过，同批完整缓存测试目标 3 项通过。固定 PHP 和 macOS 证据为 `target/tmp/observability-parity/pulse-cache-interaction-{source-time-upstream,matrix-macos}.log`。

Linux 7.0.14 ARM64 和 Windows 11 ARM64 使用相同源码复验 SQLite 上的 file、database、Redis 8.10.3 三种缓存。Pulse 库和缓存测试目标通过严格 Clippy，隔离快照全仓格式通过。本批的 PostgreSQL 和 MySQL 矩阵在 macOS 执行。平台证据为 `target/tmp/observability-parity/pulse-cache-interaction-{linux,windows,redis-linux,redis-windows}.log`。

## Recorder 模式修饰符与分隔符

PHP 8.5.12 与 PCRE2 10.44 的 12 组匹配与替换验证选项组合、Unicode 字符类、重复捕获名、ASCII 大小写折叠边界和分组替换。另有 13 组核对分隔符配对、转义、前置与后置空白、未转义内部分隔符及 `u` 对 `\C` 的限制。固定扩展的 `S`、`X` 保留默认行为。证据为 `target/tmp/observability-parity/pulse-pcre-options-matrix-upstream.log` 和 `target/tmp/observability-parity/pulse-pcre-delimiters-upstream.log`。 [固定 PHP PCRE 实现](https://github.com/php/php-src/blob/php-8.5.12/ext/pcre/php_pcre.c#L580)

Rust 直接设置 PCRE2 编译选项并按固定分隔符规则解析。真实 HTTP 文件缓存消费者核对 Unicode 与锚定忽略规则、首个匹配分组和延迟采样，SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 各通过。Rust 模式专项覆盖阈值。macOS 的 PCRE2 库 24 项、三个扩展默认 96 项、全仓格式、严格 Clippy、三语文档和 12 组浏览器检查通过。

Linux 7.0.14 ARM64 与 Windows 11 ARM64 使用相同源码通过模式专测及实际 HTTP 消费者。Linux 的 SQLite 专项确认动态链接系统 PCRE2 10.42，并核对该版本对 `r` 返回配置错误。同平台的静态 PCRE2 10.45 探针验证该选项的匹配行为。使用 `r` 需要 PCRE2 10.43 或更新版本。证据为 `target/tmp/observability-parity/pulse-php-pcre-{accepted,accepted-linux,bundled-linux-final,system-linkage,docs}.log` 和 `target/tmp/observability-windows/pulse-php-pcre-accepted-arm64.log`。 [PCRE2 版本记录](https://github.com/PCRE2Project/pcre2/blob/pcre2-10.43/NEWS)

### 分组的零宽匹配与替换转义

Rust 分组在零宽匹配后先在同一位置锚定重试非空匹配。重试失败时，`u` 修饰符按 UTF-8 码点推进，字节模式按字节推进，末尾零宽匹配只替换一次。PHP 8.5.12 探针核对 `/(?=a)|a/` 得到 `XX`、`/a*?/` 得到 `XXX`，以及多字节字符、CRLF、重试时的捕获组和替换转义。反斜杠转义的美元符号保留字面意义，花括号引用采用 `${1}` 形式。修复前后对照与新增用例的上游证据为 `target/tmp/observability-parity/pulse-pcre-zero-width-{upstream,native,oracle}.log`。 [固定 PHP 替换循环](https://github.com/php/php-src/blob/php-8.5.12/ext/pcre/php_pcre.c#L1757-L1819)

macOS 隔离快照通过 PCRE2 库 24 项、三扩展默认 97 项、快照全仓格式和框架及三扩展选定目标严格 Clippy。真实 HTTP 文件缓存消费者在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 均保存分组键 `zero-width:XX`，原命中、未命中与动态采样行为同时通过。证据为 `target/tmp/observability-parity/pulse-pcre-zero-width-macos-verified.log`。

同源码在 Linux 7.0.14 ARM64 和 Windows 11 ARM64 各通过 Pulse 模式 4 项和 Provider 15 项，覆盖 SQLite 上的真实文件缓存行为。Linux 同批通过 Telescope Provider 15 项，按条件跳过 1 项。证据为 `target/tmp/observability-parity/pulse-pcre-zero-width-{linux,windows}-verified.log`。

分组键原先仅使用 UTF-8 文本。PHP 字节模式可在 UTF-8 码点中间插入替换内容。仅写 `(*UTF)` 而未用 `u` 修饰符时，PHP 的替换循环也按字节推进。实际固定 Pulse 缓存 Recorder 及 SQLite 存储保留两种模式产生的非 UTF-8 字节键，正常聚合并按原始字节计算哈希。同输入经 Rust 公开分组函数在字节模式返回文本转换错误，在仅写 `(*UTF)` 时返回 PCRE2 起始偏移错误。这两种输入的 Rust 字节键表示、持久化及面板序列化仍待对账。证据为 `target/tmp/observability-parity/pulse-pcre-zero-width-{oracle,storage-oracle,inline-native}.log`。

固定 PHP 8.5.12 的真实 CacheInteractions、Pulse 迁移与 DatabaseStorage 补验了 PostgreSQL 18.7 和 MySQL 8.4.13。两条分组规则产生的非法序列分别为 `58c358a958` 和 `59c359a959`。UTF-8 PostgreSQL 拒绝两条写入（SQLSTATE `22021`），严格 `utf8mb4` MySQL 返回 `HY000/1366`。混合合法与非法条目的批次也报错，预先存入的一条事件与四条聚合完整保留，混合批次的新条目和聚合均未留下。MySQL 显式关闭严格模式时，同样两个输入截断为 `X` 和 `Y` 并成功入库。以上是数据库实际处理分组原始字节的结果。修复前 Rust 的文本分组路径在存储前拒绝此输入，SQLite、非严格 MySQL、错误阶段及面板均有差距。证据为 `target/tmp/observability-parity/pulse-pcre-invalid-text-database-upstream.log`。

固定 PHP、Predis 2.4.0 和实际 Redis 8.10.3 补验。同一 Recorder 通过上游 RedisIngest 将两个分组键按原始字节写入 Stream。用一次受控存储失败确认两条仍留在 Stream，再用固定 SQLite DatabaseStorage 重试，成功保存后两条均被移除。SQLite 的 `typeof(key)` 为 `text`。固定聚合按原始键分别返回一次 miss，Cache Blade 模板的实际键插值经固定框架编译后显示 `X�X�X` 和 `Y�Y�Y`。探针覆盖实际插值，整个 Livewire 请求和快照序列化继续验证。证据为 `target/tmp/observability-parity/pulse-pcre-invalid-text-redis-display-upstream.log`。 [固定 RedisIngest](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Ingests/RedisIngest.php)

Rust 的真实文件缓存 HTTP 路由复现了缺口。两个请求均完成，但触发 Pulse 错误回调并丢弃观测条目，只有同一消费者的合法键对照入库。错误分别是文本转换失败及 PCRE2 非法 UTF 偏移。固定 PHP 多次匹配会跳过 UTF 检查。PCRE2 对可用起始偏移仍有前置条件，兼容方案需单独验证，避免从码点内部用未经验证的偏移调用底层匹配器。证据为 `target/tmp/observability-parity/pulse-pcre-invalid-text-native-baseline.log`。 [固定 PHP 替换循环](https://github.com/php/php-src/blob/php-8.5.12/ext/pcre/php_pcre.c#L1757-L1819) [PCRE2 API](https://www.pcre.org/current/doc/html/pcre2api.html)

原生 Rust 三库夹具验证了后续存储改动可使用的参数语义。SQLite 将二进制参数显式转换为 TEXT 后保持原字节及 TEXT 类型。PostgreSQL 的 `convert_from` 将字节转换为 UTF-8，数据库返回同一 `22021`。MySQL 将二进制参数直接赋给文本列时，严格模式报错而非严格模式截断，PHP PDO 的对照表明显式 `convert` 会改变严格模式的错误类型，需保留直接赋值。后续需在批量写入和 upsert 使用这些候选绑定并复验完整路径，Redis 的兼容编码与面板按字节区分聚合行也继续验证。证据为 `target/tmp/observability-parity/pulse-byte-key-{parameter-drivers,native-binding}.log`。

#### 缓存分组字节键进入原生消费者

CacheInteractions 的 PCRE 字节模式现在基于原始字节创建 Entry。有效 UTF-8 继续使用文本字段与既有 JSON 形式。原始字节可经 `Entry::key_bytes()` 读取，编辑后与原显示值不同的公开 `key` 按编辑值持久化。Redis Stream 仅将非 UTF-8 键编码为字节数组，旧读端无法将其解码为字符串并保留待消费项。旧文本条目可由新读端读取。数据库批量插入与 upsert 实际绑定原始字节。SQLite 转换成 TEXT 并按原字节生成哈希，读取非法 TEXT 时保留字节。PostgreSQL 在执行中按 UTF-8 转换，MySQL 按连接的严格模式决定拒绝或截断。原生 Cache 指标在展示边界替换无法显示的字节，两个显示相同的原始键仍保留独立计数。

macOS 真实 HTTP 文件缓存、SQLite、PostgreSQL 18.7 及 MySQL 8.4.13 专项通过。严格模式两库在存储触发错误回调，跨写入批次的合法项一并回滚。非严格 MySQL 的两组键按数据库行为截断并合并计数。独占 Redis 8.10.3 验证失败保留、重试、裁剪、旧文本载荷和原字节往返。另用实际 HTTP 缓存、原生 Redis ingest、SQLite 与面板 API 验证完整链路。Pulse 和 Telescope 默认 78 项通过、两项按环境跳过，Redis ingest 跳过项单独实跑通过。框架两个数据库目标、隔离快照格式、相关严格 Clippy、三语文档构建及桌面／移动检查通过。证据位于 `target/tmp/observability-parity/pulse-byte-key-{storage-macos,framework-regressions,storage-docs,storage-docs-chapter}.log`。

Linux 7.0.14 ARM64 使用 Rust 1.94.0 与相同源码通过 SQLite、真实 Redis 8.10.3 写入后再消费及独立失败保留／重试三项。证据为 `target/tmp/observability-parity/pulse-byte-key-storage-linux.log`。

仅写 `(*UTF)` 的零宽分组存在明确的匹配边界。固定 PHP 8.5.12 与 PCRE2 10.44 对 `é` 按字节推进，返回 `58c358a958`。该步骤会在 UTF-8 码点中间继续匹配。PCRE2 的受检接口要求偏移落在码点首字节或字符串末尾。Rust 保留该检查，遇到码点内偏移时返回配置错误。ASCII、消耗完整多字节字符的模式及显式 `u` 按对应规则工作。PHP 和 Rust 均对带 `u` 的用例得到 `XéX`。macOS 的五项规则测试、相关严格 Clippy、全仓格式、三语站点构建和六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-inline-utf-boundary-{upstream,macos,docs}.log`。 [固定 PHP 替换循环](https://github.com/php/php-src/blob/php-8.5.12/ext/pcre/php_pcre.c#L1757-L1819) [PCRE2 受检起始偏移](https://www.pcre.org/current/doc/html/pcre2api.html#SEC25)

固定 PHP 8.5.12、Laravel 13.40.0、Pulse 和真实 Livewire 3.8.12／4.4.10 的 Cache 卡片均完成浏览器延迟加载及下一次实际轮询。四个 SQLite 字节键保持四行，其中两个显示为相同的 `same�`，仍分别显示四次命中及五次未命中。原生应用通过真实授权 Chrome 在 375px 和 1440px 验证四行、轮询和采样率 0.5 的估算显示，原始计数可见于数字提示。原生浏览器使用按实际存储形状准备的隔离 SQLite，上文的原生 HTTP Recorder／Redis ingest 已独立验证原始键持久化。证据为 `target/tmp/observability-parity/pulse-livewire-byte-reference/{browser-verified,native-browser-replay}.log`。目标平台 Release 继续验收。

#### 含字节键的通用 Graph 与 Value

固定 PHP 8.5.12、Redis 8.10.3 与 SQLite 通过实际 Ingest 和 DatabaseStorage 核对。Graph 把两个原始字节键各保留为独立序列，均包含 60 个桶和一次计数。直接序列化 Graph 到 JSON 报 `JSON_ERROR_UTF8`。Value 的同键覆盖按提交顺序保留最后一项，即使其时间戳更小，按原始字节键查询也能命中。证据为 `target/tmp/observability-parity/pulse-byte-key-graph-values-upstream.log`。Rust 的文本 Graph API 维持 UTF-8 键契约。新增公开 `Pulse::graph_bytes`、Facade 和存储入口，复用原有按键排序、补齐及聚合查询，按原始字节独立返回各序列。自定义文本 Storage 的默认实现可转为字节；内置 DatabaseStorage 直接读取 SQLite 的原始字节。macOS 真实缓存 HTTP 后从另一个路由调用 Facade，确认两个原始键和合法文本对照在各自序列内都有 60 桶及一次计数，并按字节顺序返回。缓存、存储、快照格式、相关严格 Clippy 与三语文档构建和桌面／移动验证通过。证据为 `target/tmp/observability-parity/pulse-byte-key-graph-{macos,docs}.log`。

字节键仪表值已接通 `ByteValue`、`Pulse::set_bytes`、`Pulse::values_bytes`、Facade 与内置数据库存储。SQLite 保留原始字节与 TEXT 类型，原始键各自可查，即使显示相同。有效 UTF-8 字节键和同内容的文本键在批次内合并，同键保留最后提交的值。PostgreSQL 18.7 与严格 MySQL 8.4.13 拒绝非法 UTF-8，并回滚已经写入的前一批。非严格 MySQL 8.4.13 按库端规则截断。原文本 `Value` 保持既有结构与 Redis 编码，`Item::ByteValue` 使用新的 Redis 编码，须先更新消费者再开始发送。

macOS 的 SQLite HTTP Facade、三库严格性矩阵、Redis 8.10.3 到 SQLite 的 HTTP 写入和消费链路、独立 Redis 失败保留与重试、隔离快照格式及相关严格 Clippy 通过。Pulse 与 Telescope 默认 89 项通过，两项按环境跳过。三语文档构建和六组桌面／移动检查通过。Windows 11 ARM64 的文件缓存、字节 Graph 及 Value 各经 SQLite 和 Redis 8.10.3 通过，独立 Redis 失败保留、重试和裁剪通过。时间裁剪的测试使用固定历史消息 ID，避免跨主机时钟差影响结果。证据为 `target/tmp/observability-parity/pulse-byte-value-{macos,docs}.log` 和 `target/tmp/observability-windows/pulse-byte-value-arm64.log`。Linux 7.0.14 ARM64 同源码通过缓存分组、字节 Graph 和 Value 的 SQLite 及 Redis 8.10.3 路径，并补验独立 Redis 失败保留、重试与裁剪。证据为 `target/tmp/observability-parity/pulse-byte-value-linux.log`。本批 Release 继续验收。

同一固定 PHP 探针发现 `collapseValues` 的下一项差异。单批内 `01` 与 `1`、`1e0` 与 `1.0` 作为类型或键时按 PHP 宽松比较只保留较后提交的等值项。大小写有差异的文本、空文本与 `0`、相邻的大整数及同向溢出的整数字符串仍可独立保存。Rust 在写库前倒序处理同批仪表值，复用框架固定 PHP 字符串比较函数。普通键按字节分组，数字候选再按 PHP 语义比较，只与已保留的项对比。负零、指数和大数边界通过，跨批次仍由数据库精确 upsert。macOS 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 严格及非严格模式、独占 Redis 8.10.3 重试与裁剪、Pulse 和 Telescope 默认 90 项、快照格式和相关严格 Clippy 均通过。当前批次 Release 及其他目标平台继续验收。证据为 `target/tmp/observability-parity/pulse-value-numeric-keys-macos-verified.log` 和 `target/tmp/observability-parity/pulse-value-numeric-keys-upstream.log`。 [固定 DatabaseStorage](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Storage/DatabaseStorage.php)

## 面板慢操作、异常与用量排序

固定 Pulse 的四个慢操作组件以 `max` 降序为默认，接受各自 URL 参数上的 `count`。异常以 `count` 降序为默认，`exceptions=latest` 改按最大时间戳。Usage 可选请求、慢请求或任务，并在解析用户信息前把查询限制在前十名。 [固定 Pulse 面板组件](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire)

原生面板过去对四张慢操作卡一律按次数查询，且用量读取最多 101 项。Rust 现通过授权的指标端点查询正确的顺序和上限，在浏览器中提供独立排序和用量选择。页面 URL 保留选项，刷新继续使用当前选项。保留原生单独的任务用量卡。修复前真实请求在慢请求卡错误地将高频项排在最长耗时项之前，证据为 `target/tmp/observability-parity/pulse-dashboard-order-baseline.log`。

固定 PHP 8.5.12 与 SQLite 执行五张卡片及 Usage 的实际 `render` 方法和数据库查询，验证排序与三种用量的前十名。夹具提供 Livewire 基类、即时查询和视图数据捕获，完整 Livewire 请求生命周期继续验收。macOS 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均经真实授权端点通过相同排序及人数断言，非法用量参数返回 400。Pulse Provider 默认 18 项通过。生产 Gate 的真实桌面与移动浏览器验证排序、用量选项及重新加载，保留授权、图表和转义检查。隔离快照格式、相关严格 Clippy、三语构建与六组正文检查通过。其他平台 Release 继续验收。证据为 `target/tmp/observability-parity/pulse-dashboard-order-{upstream-final,macos-final,docs}.log`。

### 明细卡片的展示上限 {#dashboard-table-row-limit}

从 `1200b42e4` 接续。固定 Pulse 的四类慢操作、异常及缓存 Blade 卡片查询至多 101 项，展示前 100 项，并在存在第 101 项时提示截断。OpenRust 的指标端点已有这一查询边界，旧版实际应用中的异常卡片却显示了第 101 行。表格渲染现共用 100 行上限和截断提示，六类卡片采用同一规则。 [固定卡片模板](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire)

以隔离源码在 Docker Desktop Linux x86_64、Rust 1.99.0 构建 `openrust-pulse` 的 `pulse-acceptance` 示例，使用 SQLite 启动真实应用，经任务专用的回环中继让 Windows Chrome 运行 `vendor/openrust-pulse/tests/browser.mjs`。基线通过原有授权、实际指标、趋势、刷新及触控检查，随后在 101 行边界失败。修复制品重跑整组通过，六张卡分别核对 100／101 项和 1440／375 像素视口。表格边界使用受控指标响应，原有浏览器流程实际读取 SQLite。首次增量输出仍是旧资产，刷新隔离资产时间并重编 Pulse 后核对制品摘要变化。两个 JavaScript 文件语法、三语构建和 12 项文档浏览器检查通过。日志位于 `target/tmp/artisan-db-sqlsrv/pulse-card-limit/`。

### 卡片筛选恢复默认后的链接

PHP 8.5.12 与固定 Pulse 在实际 Livewire 3.8.12、4.4.10 页面更新慢查询排序、异常排序和用量类型。两版均用当前历史项替换 URL，保留无关参数。首次进入时缺少的筛选参数在恢复默认后被移除，初始显式参数仍保留。两版各通过 12 次真实 Livewire 更新。证据为 `target/tmp/observability-parity/pulse-livewire-filter-history-{3.8.12-final,4.4.10-ready}.log`。 [Livewire 3.8.12 URL 历史](https://github.com/livewire/livewire/blob/v3.8.12/js/plugins/history/index.js) [Livewire 4.4.10 URL 历史](https://github.com/livewire/livewire/blob/v4.4.10/js/plugins/history/index.js)

原生前态在实际授权页面恢复默认慢查询顺序后仍保留 `slow-queries=slowest`。修复后每个周期历史项沿用进入时的筛选参数，卡片修改替换当前历史项，前进和后退恢复该历史项的参数和选择。macOS 390px 和 1440px 的真实原生面板验证三种卡片选择、返回默认、保留显式参数、周期前进后退和真实指标请求。包浏览器回归覆盖桌面和移动页面、鉴权、延迟加载、刷新、轮询、键盘和触控。三语文档构建与六组桌面／移动页面验证通过。证据为 `target/tmp/observability-parity/pulse-native-filter-{history-macos-baseline,history-macos-final,browser-regression-final,history-docs}.log`。

### 用量卡片的用户资料

固定 `Users::find` 与 `LegacyUsers::find` 的 PHP 8.5.12 对照确认，未找到用户时返回 ID、空补充信息和 Gravatar 占位地址。原生认证资料的空邮箱和文本 `0` 使用占位地址，有效邮箱按 PHP 的 ASCII 小写和默认 `trim` 计算 SHA-256。显式头像包括空字符串，按原值返回。固定用量模板在用户名下显示补充信息，并按需加载头像。证据为 `target/tmp/observability-parity/pulse-user-display-upstream.log`。 [固定 Users](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Users.php) [固定用量卡片](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/components/user-card.blade.php)

Rust 前态的授权 HTTP 返回空补充信息为 JSON `null`，改为与固定上游一致的空字符串并得到正确头像。真实认证 Provider 与用量聚合通过 SQLite、PostgreSQL 18.7、MySQL 8.4.13 七组资料。移动和桌面 Chrome 验证头像可解码、按需加载、补充资料作为文本渲染，原有筛选与轮询仍通过。头像占位请求由浏览器内合成响应返回，使用假资料。Pulse Provider 28 项、Telescope Provider 33 项、相关格式、Pulse 全目标严格 Clippy 和三语文档的 6 个视口通过。日志为 `target/tmp/observability-parity/pulse-user-display-{baseline,macos-retry,docs}.log`。

固定 PHP 从 Eloquent Provider 用 `findMany` 在一条 SQLite 查询中读取多个模型。真实原生授权 HTTP 的旧实现为四个指标键执行四条用户查询，现经 Eloquent Provider 的模型主键查询合并为一条。SQLite、PostgreSQL 18.7、MySQL 8.4.13 验证 `1` 和 `01` 返回同一用户、未知用户显示 ID。通用 Provider 继续逐个按 ID 读取。框架认证与扩展契约合计 11 项、Pulse Provider 29 项、Telescope Provider 33 项、快照格式、相关严格 Clippy 和三语文档桌面及移动检查通过。证据为 `target/tmp/observability-parity/pulse-eloquent-users-{upstream,baseline,verified-retry,docs}.log`。

旧版 `Pulse::users` 回调现在可用 `User::from_profile` 分开提供邮箱、补充信息和头像，并与默认认证资料复用格式转换。固定 PHP 验证仅邮箱、补充信息覆盖、空值覆盖、文本零邮箱及未找到用户五组。Rust 的实际授权 HTTP 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 得到相同结果。直接返回的原生 `User` 字段仍由回调决定。Pulse Provider 30 项、Telescope Provider 33 项、快照格式、严格 Clippy 和三语文档桌面及移动 6 组通过。证据为 `target/tmp/observability-parity/pulse-legacy-user-profile-{upstream,macos,docs}.log`。

### 首屏卡片的延迟加载与隔离

固定 Pulse 的九类指标卡片声明 `#[Lazy]`。支持范围内的 Livewire 3.6.4 与 4.0.0 会为默认惰性组件生成占位框，在进入可视范围时启动加载，首轮使用独立更新。常规轮询更新可合并。 [固定 Pulse 组件](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire) [Livewire 3.6.4](https://github.com/livewire/livewire/blob/v3.6.4/src/Features/SupportLazyLoading/SupportLazyLoading.php) [Livewire 4.0.0](https://github.com/livewire/livewire/blob/v4.0.0/src/Features/SupportLazyLoading/SupportLazyLoading.php)

Chrome 前态的首个全量指标请求挂起时卡片容器为空，返回 500 后整页面无卡片。原生面板现在先生成占位框，进入可视范围后独立请求卡片。已加载的卡片可合并轮询，首轮仍在等待的卡片不会阻塞其他轮询。失败可在卡片内显示，合并请求失败时按卡片复验，支持自动刷新和手动恢复。授权指标入口接受 `cards` 选择卡片，独立复用卡片缓存，保留不带选择参数的完整指标快照。

SQLite、PostgreSQL 18.7、MySQL 8.4.13、具名 Redis 8.10.3 的授权 HTTP 验证卡片选择、无效值、未选查询的隔离和完整 JSON。真实 SQLite 看板及 Chrome 桌面、手机验证独立加载、延迟与错误隔离、恢复、周期、手动和定时刷新、焦点与触控，未授权的部分响应返回 403。首轮浏览器检查发现卡片节点替换时滚动目标失效，保留卡片容器后复验通过。Pulse Provider 27 项、Telescope Provider 30 项、快照格式、Pulse 严格 Clippy、三语文档与六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-card-lazy-{browser-baseline-retry,macos,macos-browser-retry,docs}.log`。

在固定 Pulse、Laravel Framework 13.40.0 及 PHP 8.5.12 的隔离 SQLite 应用中，分别运行支持 Laravel 13 的 Livewire 3.8.12 和 4.4.10。Chrome 通过实际 Pulse 页面验证九个初始占位框、滚动进入视口后独立的 Cache 请求、回显真实缓存键、五秒合并轮询，以及点击六小时后保留原页面路径并重新加载卡片。Livewire 3 的轮询更新携带空命令，Livewire 4 发送 `$refresh`，两者的加载、合并请求和界面结果一致。原生对应行为已有上述公开 HTTP 与浏览器证据。证据为 `target/tmp/observability-parity/pulse-livewire-{3.8.12,4.4.10}/browser-retry.log`。 [Livewire 3.8.12](https://github.com/livewire/livewire/tree/v3.8.12) [Livewire 4.4.10](https://github.com/livewire/livewire/tree/v4.4.10)

固定 PHP 使用带参数的应用中间件，Chrome 在两个实际 Livewire 版本确认授权后的下一次更新仍执行该中间件，撤回权限时返回 403。原生组在页面及部分指标请求应用同一条绑定的类型化中间件。SQLite、PostgreSQL 18.7、MySQL 8.4.13 的公开入口按拒绝、授权、局部授权、撤回、恢复的顺序通过。Pulse Provider 31 项、Telescope Provider 35 项、快照格式和严格 Clippy 通过。证据为 `target/tmp/observability-parity/pulse-livewire-{3.8.12,4.4.10}/middleware-browser.log` 和 `target/tmp/observability-parity/pulse-persistent-middleware-macos.log`。 [固定 Pulse 持久中间件注册](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/PulseServiceProvider.php)

固定 PHP 的两个 Livewire 版本又经真实数据库用户、Web 会话和 Chrome 验证登录后加载，退出认证后已打开页面的下一次更新和页面访问均为 403。参考夹具退出时保留 CSRF token，使刷新请求到达持久授权中间件。原生应用通过实际 SessionGuard 登录，使用响应 Cookie 访问生产 Gate 下的页面与部分指标，退出后用原 Cookie 访问两个入口均被拒绝。SQLite、PostgreSQL 18.7、MySQL 8.4.13、Pulse Provider 32 项、Telescope Provider 35 项、快照格式及严格 Clippy 通过。证据为 `target/tmp/observability-parity/pulse-livewire-{3.8.12,4.4.10}/session-browser.log` 与 `target/tmp/observability-parity/pulse-persistent-session-macos.log`。

### 后台、离线和页面移除的轮询

按固定 Pulse 模板的五秒轮询配置，直接执行 Livewire 3.6.4 与 4.0.0 的指令源码，确认后台抽样值 0.94 跳过、0.95 请求，离线暂停、恢复在线后继续，组件移除后结束轮询。原生面板按同一阈值处理后台自动请求，并在离线和面板移除时停止相应轮询。 [Livewire 3.6.4 轮询](https://github.com/livewire/livewire/blob/v3.6.4/js/directives/wire-poll.js) [Livewire 4.0.0 轮询](https://github.com/livewire/livewire/blob/v4.0.0/js/directives/wire-poll.js)

受控 Chrome 复现后台仍发请求，修复后通过可控时钟和采样值验证两侧边界。真实 SQLite 看板在 Chrome 测试客户端离线、恢复和移除容器时的 HTTP 请求数，并通过已有桌面、手机、定时刷新及图表焦点回归。三语构建和六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-poll-pauses-{upstream,browser-baseline,browser,macos,docs}.log`。

两个固定 Livewire 版本还验证了同一时钟下分别采样每个组件。原生前态对整个批次只抽样一次，导致两张卡片一起跳过。修复后每张已加载卡片独立抽样，选中的卡片共用一次 HTTP 请求。受控页面和真实 Chrome 中各用 0.94 和 0.95 验证只请求其中一张卡，公开指标、轮询、授权、桌面与移动回归及三语文档均通过。证据为 `target/tmp/observability-parity/pulse-poll-card-samples-{upstream,baseline,browser,macos-retry,docs}.log`。

### 慢操作、异常和用量的采样计数

固定 PHP 8.5.12 使用实际 Blade 编译器渲染四类慢操作、异常和用量计数。采样率 0.4 时原始计数 3 显示为 `~8`，提示包含采样率与原始值。全量计数按千位分隔。用量的请求、慢请求、任务分别读 UserRequests、SlowRequests、UserJobs。Rust 的 `sample_rates` 随当前配置返回，卡片原始行及五秒缓存仍保留数据库计数。面板识别数据库返回的数值和数字文本。采样率为零时保留历史原始计数。 [固定卡片模板](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire)

原生前态的 JSON 缺少采样率。SQLite、PostgreSQL 18.7、MySQL 8.4.13 和具名 Redis 8.10.3 通过实际授权 HTTP，验证各 Recorder 的采样率、三种用量及缓存命中时的配置刷新。真实 SQLite 看板在桌面和移动浏览器验证估算、提示、零采样率和排序切换。Pulse Provider 26 项、Telescope Provider 30 项、隔离快照格式、Pulse 全目标严格 Clippy、三语文档和六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-card-counts-{upstream,macos-baseline,macos-verified,docs}.log`。

### 周期链接和浏览器历史

固定 PHP 8.5.12 的 `HasPeriod` 以 `1_hour`、`6_hours`、`24_hours`、`7_days` 选择四个周期。实际 Blade 中选择最近一小时会清除 URL 的 `period`，其他周期写入固定名称，并保留其余查询参数。原生前态打开 `?period=6_hours` 仍请求最近一小时。修复后面板接受固定链接及已有短写，切换周期保留浏览器前进和后退记录；JSON 指标接口把两种写法归到同一查询周期和缓存项。 [固定周期选择器](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire/period-selector.blade.php) [固定周期区间](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Concerns/HasPeriod.php)

受控 Chrome 桌面和移动视口核对有效及无效链接、旧链接、默认值、其他参数及连续前进后退。SQLite、PostgreSQL 18.7、MySQL 8.4.13 和具名 Redis 8.10.3 配置分别经授权 HTTP 验证不同写法共用已缓存的曲线。真实 SQLite 应用的桌面与手机浏览器验证四种链接及指标请求，并通过原有授权、排序和定时刷新回归。Pulse Provider 25 项、Telescope Provider 30 项、隔离快照格式、Pulse 全目标严格 Clippy、三语文档与六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-period-route-{upstream,browser-baseline,browser,macos,docs}.log`。

### 慢操作与异常卡片的五秒缓存

固定 Pulse 的 `RemembersQueries::remember` 在配置的缓存仓储中按组件类、查询键和周期保存结果。PHP 8.5.12 使用实际 ArrayStore 核对，四秒时保留原查询结果、耗时和执行时间，第五秒重新查询。变更排序、周期或组件类会选取独立缓存项。证据为 `target/tmp/observability-parity/pulse-card-query-cache-upstream.log`。 [固定 RemembersQueries](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Concerns/RemembersQueries.php)

Rust 前态在每次授权指标请求中查询四类慢操作及异常。当前通过框架 Cache 的 `remember` 在 `pulse.cache` 指定仓储中按卡片、实际排序和周期缓存汇总行五秒。真实 HTTP 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 上确认短时复用、独立排序与周期、到期读取最新数据。同一用例在独占 Redis 8.10.3 证明选择了配置的具名仓储。Pulse Provider 22 项、Telescope Provider 20 项、快照全仓格式、相关严格 Clippy、三语构建和六组浏览器检查通过。独占 Telescope Redis 用例沿用环境条件。证据为 `target/tmp/observability-parity/pulse-card-query-cache-{macos-baseline,macos-final,docs}.log`。其余卡片和查询时间的验收见下文。

### 用量、缓存与队列卡片的查询缓存

固定用量卡片在五秒内共用同一类型及周期的计数与已解析用户，缓存卡片分别记忆总计和逐键查询，队列卡片按周期缓存历史。Rust 在已授权指标入口复用同一 Cache 记忆路径。用量按指标类型分键，缓存总计与明细分键，采样率继续随配置读取。 [固定 Usage](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Usage.php) [固定 Cache](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Cache.php) [固定 Queues](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Queues.php)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 及 Redis 8.10.3 的授权 HTTP 通过复用、切换周期和到期刷新回归。默认空总计读入缓存后，短时保留空结果，切换周期验证 102 个命中键的总计及 101 行明细上限。Pulse Provider 23 项、Telescope Provider 20 项通过，独占 Telescope Redis 用例按环境条件跳过。隔离快照格式、相关严格 Clippy、三语站点构建和六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-activity-card-cache-{macos-baseline,macos-final,macos-retry,docs}.log`。服务器卡片见下节。

### 队列峰值、采样率和连接名

固定 Queues 通过 PHP 8.5.12、真实 SQLite 聚合及 Blade 峰值表达式确认，采样率 0.4 时原始峰值 3 显示为 `~8`。只有一种连接时隐藏连接前缀，出现多个连接时显示完整名称，队列名内部的冒号保留。原生指标响应保留原始曲线，同时返回当前采样率。面板据此显示峰值估算及原始值提示，零采样率显示已有计数。SVG 省略相邻两个零值之间的线段。 [固定队列面板](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire/queues.blade.php)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 及具名 Redis 8.10.3 通过真实 HTTP，验证缓存曲线和查询时间保持一致时可应用新的采样率。真实 Pulse 应用的 Chrome 桌面与手机版面验证峰值、标签和图形；受控指标响应另测单双连接切换及零采样率。Pulse 缓存 6 项、Provider 24 项、Telescope Provider 27 项通过，独占 Telescope Redis 用例沿用测试条件。全目标 Pulse 严格 Clippy、隔离快照格式、三语文档及六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-queue-card-{upstream,macos-retry,browser-baseline,browser,docs}.log`。

### 队列采样点读数与刷新

固定队列图的提示回调显示选中时点的采样计数。按固定 Blade 中的回调核对，采样率 0.4 时原始计数 3 和 1 分别显示为 `~7.5` 和 `~2.5`。原生图显示本地时间及该时间点各队列事件的读数，支持鼠标、触摸和键盘，五秒刷新后保留仍在图中的时间点及键盘焦点。 [固定队列面板](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire/queues.blade.php)

Chrome 在受控指标数据上验证估算值、键盘、触摸与定时刷新，在真实 SQLite 应用上回归指标请求、服务器图及队列图交互。三语站点构建和六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-queue-trend-{upstream,macos,docs,docs-retry}.log`。

### 面板刷新与请求采集

固定 PHP 8.5.12 以具名 Livewire 路由和实际请求快照调用 `LivewireRoutes::resolveRoutePath`，刷新请求归入 `/operations/pulse`，原路由保存在 `via` 中。固定 SlowRequests 和 UserRequests 的默认规则过滤此面板路径，保留 `/operations/pulse-report`。原生面板使用独立具名指标入口，将该请求按已注册面板路径交给相同过滤逻辑，继续支持应用清空忽略规则后采集该请求并显示其来源。 [固定路径解析](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/LivewireRoutes.php) [固定配置](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/config/pulse.php)

修复前两次面板刷新均产生慢请求记录。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的真实授权 HTTP 验证冷、热刷新均按配置过滤，普通业务路径继续计入慢请求与用户请求。清空忽略规则后两类采集均恢复，慢请求附带指标入口来源。Pulse Provider 25 项、隔离快照格式和全目标严格 Clippy 通过。证据为 `target/tmp/observability-parity/pulse-dashboard-request-{upstream,macos-baseline,macos-verified}.log`。

### 服务器卡片的心跳与历史缓存

固定 Servers 在同一次五秒缓存查询中读取系统当前值、指标曲线并判断最近上报。Rust 将心跳状态和 CPU／内存历史保存在同一缓存项，按周期及已加载的服务器配置分区，使配置改动可立即选择新结果。忽略期限的输入校验在读缓存前完成。 [固定 Servers::render](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Servers.php)

真实 HTTP 前态会立即读到新增的第二台服务器。修复后，SQLite、PostgreSQL 18.7、MySQL 8.4.13 及具名 Redis 8.10.3 验证五秒内心跳和曲线一致、切换周期独立读取、到期后旧心跳变为失效且新节点与相应曲线出现，以及相同周期可立即采用改变后的服务器排序。Pulse Provider 24 项、Telescope Provider 20 项通过，独占 Telescope Redis 用例按环境条件跳过。首轮验收守卫在磁盘清理期间发现仍活跃的构建，恢复空间后重试。隔离快照全仓格式、相关严格 Clippy、三语站点构建及六组浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-server-card-cache-{macos-baseline,macos-final,macos-retry,docs}.log`。

### 查询耗时和执行时间

卡片缓存同时保存查询数据、单调计时器测得的毫秒耗时，以及应用时钟在查询开始时给出的 UTC 时间。五秒内重用同一次查询的数据与时间。已授权的指标响应在 `query_timing` 中提供这些值。原生面板将执行时间转换为浏览器所在时区，在标题提示中显示，缓存总计与逐键明细分别显示，服务器主机名使用服务器卡片的同一次查询时间。新缓存键与旧格式隔离，切换版本时旧条目按原五秒期限自然到期。 [固定模板与时间呈现](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources)

实际 HTTP 前态缺少时间字段。修复后在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 和具名 Redis 8.10.3 验证首次执行时间精确到秒、缓存命中沿用原时间与结果、到期后更新。缓存已热时仍验证生产模式拒绝未授权的指标访问。Pulse Provider 24 项和 Telescope Provider 20 项通过，另一个 Telescope 测试沿用独占 Redis 验收条件。实际 Chrome 以受控指标响应验证原生脚本在 375 和 1440 像素宽度渲染各类时间提示，包括切换排序。格式、严格 Clippy、三语构建及六组文档浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-query-timing-{macos-baseline,macos-final,browser-baseline,browser,docs}.log`。

### 卡片缓存的自采集隔离

固定 PHP 8.5.12 调用 `Pulse::defaultVendorCacheKeys`，确认默认模式 `/^laravel:pulse:/` 排除卡片查询的缓存键。原生组合在自定义 CacheInteractions 分组下发现查询缓存的冷请求写入了额外的应用缓存计数。原生卡片通过已有的 `Pulse::ignore` 执行内部缓存操作，冷热请求均保持原有查询快照和缓存仓储，避免自有诊断计入用户的缓存 Recorder。 [固定缓存键](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Concerns/RemembersQueries.php)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 的严格与非严格模式及独占 Redis 8.10.3 Ingest 验证真实缓存键、冷热请求和指标稳定。专用 Redis 消费入口确认两次面板查询未产生待消费计数。基于干净 `8df774457` 加本批两个源码／测试文件，三扩展默认测试 138 项通过，25 项使用独立环境。全仓格式与 Pulse 严格 Clippy 通过。证据为 `target/tmp/observability-parity/observability-release-candidate-macos.log` 及 `target/tmp/observability-parity/pulse-card-cache-suppression-{upstream,macos}.log`。

### 缓存汇总和采样展示

固定 PHP 8.5.12 与 SQLite 执行 Cache 的实际 `render` 和数据库聚合。102 个命中键加一次未命中得到全量汇总 102 与 1，明细查询 101 项，Blade 取前 100 项。用固定模板实际表达式核对采样率 0.5、一次命中及两次未命中显示 `~2`、`~4` 和 `33.33%`。证据为 `target/tmp/observability-parity/pulse-dashboard-cache-upstream.log`。 [固定 Cache 组件](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Cache.php)

Rust 指标入口保留 `cache` 明细，新增 `cache_totals` 提供独立聚合的原始计数和采样率。前端按相同规则显示全局及逐键命中率，明细展示最多 100 项。采样率为零时显示已有原始计数。修复前 HTTP 的汇总字段缺失，证据为 `target/tmp/observability-parity/pulse-dashboard-cache-baseline.log`。

macOS 三库的实际授权 HTTP 验证空汇总、超过明细上限的键及采样率。桌面与移动浏览器验证估算值、全局和逐键原始值提示、截断后的全局与逐键命中率。Pulse Provider 19 项、Pulse 缓存和存储 8 项、Telescope 存储 7 项、相关严格 Clippy、隔离快照格式、三语构建和六组正文检查通过。平台 Release 与完整 Livewire 请求仍待验收。证据为 `target/tmp/observability-parity/pulse-dashboard-cache-{macos-final,regressions,docs}.log`。

### Servers 历史曲线与最近上报

固定 PHP 8.5.12 的 Servers `render` 与真实 SQLite 将主机快照关联到 CPU、内存的平均历史序列。样本 13／33 和 256／512 生成 23 和 384；31 秒前的主机标为未最近上报。默认按主机名升序，`ignoreAfter=15` 可隐藏过期快照。证据为 `target/tmp/observability-parity/pulse-dashboard-servers-upstream.log`。 [固定 Servers 组件](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Livewire/Servers.php)

同样数据经原生真实 HTTP 返回最近的主机快照。CPU 历史断言因缺少序列而失败，最近上报状态、排序及按时限过滤一并保留为接续对齐项。原生复现为 `target/tmp/observability-parity/pulse-dashboard-servers-baseline.log`。

Rust 指标接口保留快照原有字段，增加 `recently_reported`，并通过 `server_graphs` 返回可见主机的 CPU／内存平均历史。默认按主机名升序，保留旧快照。可在 `pulse.dashboard.servers` 配置标量排序字段、方向和过期时限。原生面板保留瞬时读数和磁盘用量，显示两类历史及上报状态，历史缺采样处断开。

同一 macOS 隔离快照的真实 HTTP 通过 SQLite、PostgreSQL 18.7、MySQL 8.4.13，验证平均值、稀疏序列、新旧状态、排序覆盖及数字／时长过期配置。Pulse 与 Telescope Provider 共 37 项通过，独立 Redis 的 Telescope 用例按环境跳过。实际授权页面通过手机和桌面 Chrome 检查，涵盖历史曲线、上报状态、四种时段、仪表、刷新和文字转义。全仓格式、相关严格 Clippy、三语文档构建及六组正文检查通过。证据为 `target/tmp/observability-parity/pulse-dashboard-servers-{verified,docs}.log`。

固定面板的 Servers、Cache、Queues、Usage、Exceptions 及四类慢操作模板均声明五秒轮询。原生面板由每十秒改为每五秒统一请求，保留请求尚未结束时跳过该轮的规则。真实 Chrome 使用可控浏览器时钟验证首次加载、五秒前未请求及五秒时响应成功，桌面和移动功能回归同时通过。证据为 `target/tmp/observability-parity/pulse-dashboard-polling-verified.log`。 [固定面板模板](https://github.com/laravel/pulse/tree/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire)

固定历史曲线以最近的采样点显示本地时间和数值。原生 SVG 为每个实际采样点提供覆盖最近区域的提示，显示本地日期、时间、时区和 CPU 百分比或内存 MiB。Chrome 在两个视口检查命中区域、时间和数值。证据为 `target/tmp/observability-parity/pulse-dashboard-server-tooltip-verified.log`。 [固定 Servers 视图](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/resources/views/livewire/servers.blade.php)

实际 Chrome 页面确认触摸点选、键盘切换读数和 Escape 关闭提示。用可控浏览器时钟触发真实五秒请求，重新渲染后同一历史采样点和键盘焦点均保留。移动用例使用 Chrome 触控模拟。证据为 `target/tmp/observability-parity/pulse-dashboard-server-input-verified.log`。

固定 PHP 8.5.12 的 Carbon 相对时间探针验证逗号和 `and` 连接、正负分量、`ago`、周／月／年、相对日期、毫秒和微秒，也复验 `addSeconds` 的实际时间偏移。Rust 通过框架相对区间解析器处理 `ignore_after`，单位换算沿用 Carbon 默认规则，期限比较保留微秒。既有 `Request::interval` 的 ISO／紧凑语法和 Pulse 保留期限配置沿用各自入口。固定上游探针为 `target/tmp/observability-parity/pulse-dashboard-server-interval-upstream.log`。

框架区间 12 项通过，包含既有固定 PHP 样本及本批复合区间回归。实际指标 HTTP 在 SQLite、PostgreSQL 和 MySQL 验证复合时限、月单位、负时限及隐藏主机的历史清理。Pulse 与 Telescope Provider 共 37 项通过，独立 Redis 用例按环境跳过。桌面和移动浏览器、三语站点构建及六组正文检查通过。证据为 `target/tmp/observability-parity/pulse-dashboard-server-interval-{verified,docs}.log`。

服务器当前内存和磁盘读数按固定视图以 1024 换算 MB、GB、TB，内存最多一位小数，磁盘取整数。原生仪表用原始读数计算使用率。实际 Chrome 桌面和移动视口验证内存 `2GB / 8GB` 与 25%、磁盘 `100MB / 200MB` 与 50%。证据为 `target/tmp/observability-parity/pulse-dashboard-server-size-verified.log`。

固定 PHP 的实际 `render` 确认数值主机名按数值比较，`cpu`、`memory`、`storage` 可作为集合排序字段，`storage.0.used` 支持嵌套取值。未知字段保留原始存储顺序。Rust 复用框架路径读取与 PHP 数值解析，按这些字段排序并保留等值记录的读取顺序。真实 HTTP 前态将 10 排在 2 之前。相同数据在固定 PHP、SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证数值主机名、CPU 历史、磁盘集合、嵌套字段和未知字段。Pulse 与 Telescope Provider 共 38 项通过，独立 Redis 用例按环境跳过。全仓格式、相关严格 Clippy、桌面和移动 Chrome、三语站点及六组正文检查通过。证据为 `target/tmp/observability-parity/pulse-dashboard-server-sort-{exact-upstream,baseline,verified,docs}.log`。

混合数字和文本主机名可产生循环比较。固定 Pulse `Servers::render` 通过 Laravel `Collection::sortBy` 调用 PHP 稳定排序。实际 PHP 8.5.12 与 SQLite 验证三项的六种顺序及八项、二十四项的重复键场景。Rust 前态的降序在三项时已出现差异。现在复用框架用于固定 Zend 排序的索引实现，比较结果相同时保留存储读取顺序，升序与降序分别应用上游比较顺序。独立 Rust 排序与 PHP 770 组数值和文本矩阵完全一致，覆盖 16／17 及 1023／1024／1025 阈值，最大输入为 4096 项。 [固定 Collection::sortBy](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Collections/Collection.php#L1611-L1640) [PHP 8.5.12 排序实现](https://github.com/php/php-src/blob/php-8.5.12/Zend/zend_sort.c#L241-L298)

macOS 的真实 HTTP 指标在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证相同循环比较。框架集合 8 项、Pulse Provider 33 项、快照格式和相关严格 Clippy 通过。固定参考和实施证据为 `target/tmp/observability-parity/pulse-server-cyclic-sort-{upstream,macos-baseline}.log`、`pulse-server-sort-reference-{php,rust}.tsv` 和 `pulse-server-sort-telescope-updates-macos-verified.log`。

PHP 相对时间语法的其余边界、Livewire 更新事件和缓存包装仍需消费者验收。目标平台与发布组合继续验收。

## 采集暂停回调中的显式状态切换

固定 Pulse 的 `ignore` 进入时暂停采集，回调可用 `startRecording` 临时恢复，退出时恢复入口状态。PHP 8.5.12 通过实际 `record` 和 `wantsIngesting` 确认原先开启／关闭、嵌套回调与异常退出。证据为 `target/tmp/observability-parity/pulse-ignore-control-upstream.log`。原生前态的真实 HTTP 回归在回调结束后仍保持错误的采集状态，见 `pulse-ignore-control-macos-baseline.log`。 [固定 Pulse](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Pulse.php#L225-L263)

原生回调在当前应用任务和同一 Pulse 实例内临时切换采集。嵌套回调结束或取消后恢复之前状态，其他容器实例仍沿用内部遥测抑制。真实 HTTP 和自定义 Recorder 验证默认暂停、主动恢复、嵌套切换、取消和应用隔离，实际写入 SQLite、PostgreSQL 18.7、MySQL 8.4.13。Pulse Provider 27 项、隔离快照格式、Pulse 库和 Provider 严格 Clippy、三语文档构建及桌面和移动视口通过。证据为 `target/tmp/observability-parity/observability-host-and-{pulse-ignore-macos,ignore-docs}.log`。最终 Release 部署组合继续验收。

## pulse:check 的心跳实例与 Vapor

固定 `CheckCommand::handle` 通过 `Env::get` 判断 Vapor，使用 `Str::random()` 的默认 16 个字母数字字符作为一次命令运行的 `SharedBeat.instance`。PHP 8.5.12 的命令探针接入真实事件 Dispatcher 和 ArrayStore，替换数据写入及 Telescope 收集边界。空值、`0`、大小写混合的 `false`、`(false)`、`(null)`、`EMPTY` 和带成对引号的 `0` 使用普通实例。带成对引号的字符串 `false` 和参数路径启用 Vapor，只检查一次并派发 `vapor`。证据为 `target/tmp/observability-parity/pulse-check-instance-fixed-command.log`。 [固定 CheckCommand](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Commands/CheckCommand.php) [固定 Env](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Env.php#L252-L276)

前态的真实 Artisan 普通心跳给出 32 位十六进制标识，且把非空环境保留字误判为启用。Rust 复用框架 `Str::random(16)`，按固定环境规则转换保留字和成对引号。实际 Artisan 用独立应用环境文件捕获公开的 SharedBeat，按八个环境值检查实例形状，并在 Vapor 用例省略 `--once` 验证自动结束。首轮编译因宿主磁盘停线退出，空间恢复后重跑。macOS 的 cache 6 项、Provider 21 项、隔离快照格式、相关目标严格 Clippy、三语站点构建及六组桌面／移动页面通过。Docker Redis 首次出现缓存后端错误。同一测试二进制使用官方 8.10.3 源码编译的独占本机 Redis 后，通过心跳命令及既有命名缓存、锁和重启回归。随后使用项目提供的认证容器夹具复跑，两项也通过，记录于 `target/tmp/observability-parity/pulse-check-instance-macos-redis-retry.log`。证据为 `target/tmp/observability-parity/pulse-check-instance-{macos-baseline,macos-baseline-retry,macos-final,macos-lint,macos-native-redis,docs}.log`。其他平台及发布组合另行验收。

## SlowJobs 任务尝试计时

固定代码在 `JobProcessing` 开始计时，遇到 `JobProcessed`、`JobFailed` 或 `JobReleasedAfterException` 后计入首个终止事件。PHP 8.5.12 经真实事件分派和上游 Ingest 消费者核对，跨秒的失败尝试为 75 毫秒，释放为 134 毫秒，成功为 49 毫秒。随后的第二个终止事件、`JobAttempted` 与 `sync` 连接均不增加慢任务记录。证据为 `target/tmp/observability-parity/pulse-slow-job-lifecycle-upstream.log`。 [固定 SlowJobs Recorder](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowJobs.php)

修复前只读取 `JobAttempted.duration`，遗漏处理前监听器和队列结算耗时。Rust 已改为按连接、队列、保留任务标识和尝试次数记录开始时间，以第一个终止事件当时的时间戳计算毫秒耗时，再进入原有采样、过滤和聚合。`JobAttempted` 仅清理未产生对应终止事件的尝试。

macOS 上真实 Artisan SQLite Worker 经过 40 毫秒的处理前监听器，执行四次成功、一次终态失败和一次因异常释放。原实现入库的六条慢任务均未达到 40 毫秒，修复后的六条全部达到，并核对队列处理及释放计数。相同源码通过 Worker 和 Provider 共 18 项、涉及文件格式及 Pulse 库和两个测试目标的严格 Clippy。三语文档构建、渲染正文和 12 组三语桌面／移动浏览器检查通过。证据为 `target/tmp/observability-parity/pulse-slow-job-lifecycle-{baseline,restored,docs}.log`。

固定 PHP 在会退出的超时路径结束进程。Rust 的嵌入式 Artisan 可以只返回退出码，使应用及 Recorder 实例继续运行。前态保留了这类尚未结算尝试，测试向同一个 Recorder 重放超时事件所携带的尝试标识，错误地产生一条慢任务记录。

Rust 将时间戳清理挂到所属 Worker 尝试已有的延迟回调集合。集合执行或丢弃时清理该代标记，保留首个正常终止事件的计时。相同标识的新尝试拥有独立标记。真实 SQLite、PostgreSQL 18.7、MySQL 8.4.13 上分别验证退出型超时保留队列任务并清除时间戳，以及可重试超时正确记录释放和后续成功两次。两个 Worker 回归、默认 Provider、隔离快照格式及所涉严格 Clippy 通过。证据为 `target/tmp/observability-parity/pulse-worker-timeout-{baseline,final}.log`。 [固定 Laravel Worker](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Worker.php#L326-L368)

同一原生 Artisan 入口另外使用独占 Redis 8.10.3 队列及 SQLite 指标存储，两个 Worker 用例均通过。验收通过当前驱动的队列大小确认超时保留和正常清空。三种数据库队列组合同时重跑通过。证据为 `target/tmp/observability-parity/pulse-worker-timeout-queue-matrix.log`。其他目标平台与外部队列驱动继续验收。

## Windows Release 的 Recorder 与 Vapor 验收

Windows x64 MSVC、Rust 1.95.0 以 `97c136144` 隔离源码叠加本批测试，使用 `cargo test --locked --release -p openrust-pulse --features telescope --test provider --test telescope -- --test-threads=1`。编译保留 vendor 和 Cargo 缓存路径重映射。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的 Provider 各通过 33 项，包含慢查询调用位置及关闭位置选项。跨库夹具为每个应用分配独立表前缀，PostgreSQL 同时隔离索引名。首次合跑暴露的共享表数据污染已在独立容器中复验通过。

SQLite 的两项 Telescope 联动用例通过。写入应用自己的 `.env.testing` 后，`pulse:check` 无需 `--once` 即成功退出，仅发出一次 `vapor` 心跳，并在退出前写入 Telescope 仓储。常驻检查依旧通过共享缓存重启信号退出。日志位于 `target/tmp/telescope-release-win-97c136144/pulse-release-final-*.log`。Linux 优化构建仍待复验。 [固定 CheckCommand](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Commands/CheckCommand.php)

同一 Windows Release 快照的 `--test cache` 通过六项默认 SQLite 测试。使用 `PULSE_TEST_CACHE=database` 时，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过六项，覆盖心跳节律、共享重启、缓存事件和字节键持久化。夹具为每个应用独立建表，并在数据库缓存场景建 `cache` 和 `cache_locks`。复验日志为同目录的 `pulse-cache-release-final-*.log`。

同一快照使用独占 Redis 容器，设置 `PULSE_TEST_CACHE=redis` 和 `PULSE_TEST_INGEST_REDIS=1`，三库各通过六项。严格 PostgreSQL 和 MySQL 的首批非 UTF-8 分组键在连续两次消费中均被数据库拒绝，明细和聚合表保持为空。SQLite 继续验证字节键的消费、展示和流清空。日志为同目录的 `pulse-cache-release-strict-*.log`。

同一 Redis 组合另以 `PULSE_TEST_MYSQL_NON_STRICT=1` 在 MySQL 8.4.13 通过六项。夹具按实际提交的键数核对流消费，SQLite 另有两条键隔离探针。此配置实测截断、同键覆盖和消费后流清空，日志为 `pulse-cache-release-non-strict-mysql-redis.log`。

## Windows Worker 队列复验

在 Windows x64 MSVC 和 Rust 1.95.0 上构建固定源码 `ddf6b905cd64d063ada5339a3b2df9b1e4427f93` 的 Pulse `worker` 测试目标。SQLite、PostgreSQL 18.7、MySQL 8.4.13 的数据库队列各通过两项，SQLite 加独占 Redis 8.12.0 队列也通过两项。验收覆盖嵌入式 Worker 超时清除未结算慢任务、失败尝试记录和每次作用域缓冲提交。

磁盘停线后持锁清理释放 57717112832 字节，Cargo 锁文件保留。Redis 首轮漏设 `OPENRUST_REQUIRE_REDIS=1`，补齐后使用新实例复验并正常回收。日志为 `target/tmp/telescope-win/pulse-slow-worker-windows-retry.log` 与 `target/tmp/telescope-win/pulse-worker-windows-*.log`。

同一 Windows 二进制补验 Redis 8.12.0 队列搭配 PostgreSQL 18.7 和 MySQL 8.4.13 的指标存储。两组各以独立 Redis 容器和独立数据库运行，超时清理与尝试记录两项均通过。六组累计十二项。日志为 `target/tmp/telescope-win/pulse-worker-windows-redis-postgres.log` 与 `pulse-worker-windows-redis-mysql.log`。

## 慢操作阈值的空配置回退

固定 Pulse 在首个匹配规则值为 `null` 时使用 `default`，缺省或空的 `default` 回退至 1000 毫秒。原生 Recorder 阈值解析已对齐。Windows x64 上使用 Rust 1.95.0，通过包含生产阈值解析源码与仓库测试入口的隔离夹具复测。修复前新增断言复现配置错误，修复后五项通过，覆盖首条空规则、默认值、缺省值及非法非空值。日志见 `target/tmp/pulse-threshold-null/{baseline,fixed}.log`。 [固定 Thresholds](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/Concerns/Thresholds.php)

在 `f65248bec` 的隔离快照上叠加 HTTP 回归，用 Windows x64 和 Rust 1.95.0 运行实际 `openrust-pulse` 包。阈值解析测试五项通过，HTTP Recorder 定向测试一项通过。实际应用执行迁移后处理请求，首条匹配规则值为 `null`，后续规则阈值高于本次耗时。Recorder 采用 100 毫秒的默认值，将含终止中间件和嵌套延迟回调的慢请求写入 SQLite。日志为 `target/tmp/pulse-threshold-null/isolated-package.log` 和 `http-recorder.log`。前轮构建触及磁盘停线，相关进程退出后持锁清理释放 39826714624 字节，Cargo 锁文件保留。

HTTP 回归复用已有数据库夹具后，同一 Windows x64 测试制品在 SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上各通过一项。三库均通过实际应用迁移、HTTP 响应与慢请求持久化断言。日志位于同目录的 `http-recorder-matrix-{sqlite,pgsql,mysql}.log`。

复用该 Windows x64、Rust 1.95.0 测试制品，以 `--test-threads=1` 重跑完整 Provider 套件。默认 SQLite 运行、PostgreSQL 18.7 夹具运行和 MySQL 8.4.13 夹具运行各通过 33 项。支持切换数据库的用例沿用各运行配置，其余用例使用各自的 SQLite 夹具。覆盖新阈值回退、HTTP 与队列 Recorder、异常上报、用户解析、仪表板授权和缓存。日志为同目录的 `provider-full-{sqlite,pgsql,mysql}.log`。

同一 Windows x64 快照补验 Redis 8.12.0 缓存和摄取。首轮三个数据库组合均有四项测试在迁移阶段失败，错误源指向测试应用的 BCP 47 语言配置。夹具显式设置语言和回退语言为 `en` 后，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过六项。另用独占 Redis 通过一项流摄取测试，验证存储失败时条目保留、重试消费和保留期裁剪。日志为同目录的 `redis-cache-{sqlite,pgsql,mysql}.log` 和 `redis-ingest.log`。

同一 Windows x64、Rust 1.95.0 快照再以数据库缓存和数据库存储分别运行完整测试目标。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过六项缓存测试和三项存储测试，覆盖心跳和重启信号、聚合和时间窗口、失败回滚、保留期及 PHP 兼容的批次键比较。存储夹具首轮在迁移初始化时报错，显式设置 `en` 语言和回退语言后通过。日志为同目录的 `database-cache-{sqlite,pgsql,mysql}.log` 和 `database-storage-fixed-{sqlite,pgsql,mysql}.log`。

复用该 Windows x64、Rust 1.95.0 隔离快照，启用 Pulse 的 `telescope` feature 重跑 SQLite 联动测试。测试应用显式设置 `en` 语言和回退语言后，原先在迁移阶段失败的两项均通过。Vapor 模式的 `pulse:check` 只发一次心跳并在退出前写入 Telescope 日志。常驻模式在收到共享缓存重启信号前已写入日志，收到信号后正常退出。日志为同目录的 `telescope-link-baseline.log` 和 `telescope-link-fixed.log`。

同一 Windows 构建扩展联动夹具后，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过两项，均核对 Vapor 的单次心跳与常驻模式的日志写入及重启信号。PostgreSQL 以表和索引前缀隔离两个应用。MySQL 首轮两个应用共用一个数据库时出现迁移冲突，复验为每个用例启动独立数据库，两项均通过。日志为同目录的 `telescope-matrix-sqlite.log`、`telescope-matrix-pgsql.log` 和 `telescope-matrix-mysql-*.log`。

在隔离 MySQL 8.4.13 上复现两个命名边界。两个表使用相同的 Telescope 外键名时返回 1826。给 61 字符的 Pulse 聚合索引名加长前缀时返回 1059。两个联动夹具改用不同的两字符表前缀，同时启用 `prefix_indexes`。同一进程内的两项测试在共享一套 MySQL 数据库时均通过，SQLite 与 PostgreSQL 18.7 各复验两项通过。该批只调整夹具，日志为同目录的 `mysql-shared-ddl.log` 和 `telescope-shared-{sqlite,pgsql,mysql}.log`。

## SlowQueries SQL 过滤与长度限制

固定上游先按完整 SQL 匹配忽略规则，再应用 `max_query_length`。Windows x64 与 Rust 1.95.0 的真实 HTTP 路由执行同一条查询三次，核对命中忽略规则时无记录、长度设为 9 时只存一条 `select 42...`、设为 0 时只存一条完整 SQL。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过该测试和已有查询位置开关测试，共 6 项。隔离源码以 `caa28451d` 为基线，Pulse 源码与当次 HEAD 一致，另叠加已验证的框架日期解析改动及本用例。日志见 `target/tmp/validation-date-width/pulse-slow-query-limit*.log`。[固定 SlowQueries](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Recorders/SlowQueries.php#L45)

以冻结提交 `f61af25af243027b38dd4648fef491e9c71eda87` 在 Windows x64 Docker Desktop 的 Debian Bookworm Linux AMD64 容器中，用 Rust 1.95.0 运行 `cargo test --locked --release -p openrust-pulse --features telescope --test telescope -- --test-threads=1`。SQLite 联动两项通过。Vapor 模式只发一次 `vapor` 心跳并在退出前写入 Telescope。常驻模式逐轮写入，收到共享缓存重启信号后正常退出。首轮离线索引缺少 `zip`，允许 Cargo 获取锁定依赖后重新构建通过。日志见 `target/tmp/pulse-telescope-linux-release/release.log` 和 `release-online.log`。本批证据来自优化构建的集成测试进程，最终应用制品矩阵继续按交付计划验收。

同一 Linux AMD64 Release 测试程序在隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上各通过两项。测试容器共享各自数据库夹具的网络命名空间，夹具复用应用独立表前缀。两库验证 Vapor 单次心跳、退出前写入 Telescope，以及常驻逐轮写入与共享缓存重启。测试程序 SHA-256 为 `d27331a34c5aa9560ab9f9b2d27b2ead852a6df8d153ed8aba012cd7a8dd9243`。日志见 `target/tmp/pulse-telescope-linux-release/release-pgsql.log` 和 `release-mysql.log`。

固定源码 `f61af25af` 在 Debian Bookworm Linux AMD64 容器中以 Rust 1.95.0 构建 `standalone,pulse,telescope` 的应用 Release。独立 Artisan 进程在同一 SQLite 应用上执行迁移、Vapor 模式 `pulse:check`、常驻 `pulse:check` 和 `pulse:restart`。Vapor 持久化一份 CPU 样本并退出 0。常驻模式累计写入样本，由第二个进程通过共享文件缓存发出重启信号后退出 0。SQLite 中有两次成功检查的 Telescope 命令条目。首轮探针查询了明细表，CPU Recorder 只写聚合桶，改按最短周期的桶计数后同一制品通过。制品 SHA-256 为 `4a1c9600fb966c6f5524705cd567e7b858dd098b2160e03240dac5299115c88e`。证据见 `target/tmp/pulse-telescope-linux-release/release-app-*.log`。

复用同一 Linux AMD64 Release 应用，以 SQLite 存储观测记录、隔离 Redis 8.12.0 作为共享缓存。Vapor 模式写入一份 CPU 样本及一条成功的 Telescope 命令记录。常驻进程写入自身样本后，另一个 Artisan 进程发出不同缓存前缀的 `pulse:restart`，常驻进程继续运行。相同前缀的重启信号使其退出 0，SQLite 保留两次成功检查，Redis 实际存在两个前缀的重启键。首轮探针在 30 秒内等待三份累计样本而超时，复验以常驻进程已写入第一份样本作为就绪条件。日志见 `target/tmp/pulse-telescope-linux-release/release-app-redis.log` 和 `release-app-redis-retry.log`。

同一 Linux AMD64 Release 应用在隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上完成独立 Artisan 验收。两个空库各执行六项迁移，Vapor 模式各写入一份 Pulse CPU 样本和一条成功的 Telescope 命令记录。常驻模式写入额外样本，并响应另一个进程通过共享文件缓存发出的 `pulse:restart`，退出码为 0。两库记录的应用二进制 SHA-256 一致。日志见 `target/tmp/pulse-telescope-linux-release/release-app-pgsql.log` 和 `release-app-mysql.log`。

同一 Linux AMD64 Release 应用在 Debian Bookworm 容器和 SQLite 上通过配置缓存验收。`config:cache` 后由独立 Artisan 运行 Vapor 和常驻 `pulse:check`。Vapor 进程仍读取缓存中的 Pulse 服务器名称和 Telescope 启用状态，并写入聚合样本与命令记录。常驻进程响应 `pulse:restart` 后正常退出。`config:clear` 后，运行时环境指定的新服务器名称出现在 Pulse，关闭 Telescope 的设置也生效。日志见 `target/tmp/pulse-telescope-linux-release/release-app-config-cache.log`。

同一 Linux AMD64 Release 在 Debian Bookworm 容器和 SQLite 上通过浏览器入口的 HTTP 检查。实际 `pulse:check --once` 写入服务器采样。`route:cache` 前后，`local` 环境的 Pulse 和 Telescope 页面、Pulse 服务器指标 JSON 及 Telescope 监控标签接口均返回 200，Pulse JSON 包含该制品写入的服务器数据。未配置生产授权时四个入口均返回 403。无效 Pulse 周期在本地返回 400，生产请求同样受到授权限制。证据见 `target/tmp/pulse-telescope-linux-release/release-dashboards.log`。

### WSL2 用户级 systemd 的退出与重启

复用 `f61af25af` 的 Linux AMD64 Release，在 Windows x64 的 Ubuntu 24.04 WSL2 下直接执行 ELF。用户级 systemd 255 以临时服务和 `Restart=always` 管理 `artisan pulse:check`，使用独立 SQLite 和文件缓存。首次运行写入一个 CPU 样本。独立 `pulse:restart` 发出共享信号后，systemd 启动新 PID 并写入第二个样本。向新主进程发送 SIGKILL 后，日志记录 `status=9/KILL`，systemd 再次启动新 PID 并写入第三个样本。显式停止后服务无活动 PID，日志恰有两次自动重启，SQLite 完整性检查通过，并保留成功的 `pulse:check` 与 `pulse:restart` Telescope 记录。首轮断言使用了当前日志级别未输出的状态消息，改为核对停止记录、活动 PID 和重启次数后整轮通过。脚本与日志见 `target/tmp/pulse-telescope-linux-release/wsl-systemd/`。独立 Linux 主机的系统级服务和 Windows SCM 继续按目标环境验收。

## 2026-12-03 框架队列摄取

固定 PHP Pulse 使用 Redis Stream 写入、读取和确认。OpenRust 的异步摄取由框架 QueueManager 投递，使用标准 Worker 的领取、重试及确认。应用分别选择队列连接和缓存仓储。直接存储仍为默认配置，原 Redis Stream 摄取入口已移除。 [固定 Pulse RedisIngest](https://github.com/laravel/pulse/blob/33cc6fc68cd3052aa06227e88e8d933dd3d70a51/src/Ingests/RedisIngest.php) · [固定 Laravel Rust 队列接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queues.md)

配套的 `pulse_ingest_batches` 按作业 UUID 记录已处理批次，与明细、仪表值和累加聚合在同一事务提交。过期任务不再写入。队列批次按采样率清理到期超过一天的凭据。Pulse 自有作业的队列和慢任务事件从采集范围排除，避免再次派发。批次表单独迁移，原三张指标表和迁移标识保持原样。

macOS ARM64、Rust 1.95.0 隔离源码中，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的 database 队列通过实际 Artisan 迁移和消费；SQLite 存储搭配 Redis 8.10.3 队列也通过。测试先核对采集只派发队列消息，再重复投递同一 UUID 和投递已到期批次，清空队列后明细与聚合仅包含有效的两个批次。Pulse 与 Webhook Server 两包合计 65 项通过，见 `target/tmp/pulse-webhook-refactor/acceptance-build.log`，驱动补验见同目录 `pulse-matrix-1.95.log`。三语文档及两种挂载路径的桌面／移动浏览器检查见 `docs-final.log`。构建守卫触及磁盘停线后持锁清理本项目编译产物，释放 39.43 GB 后恢复验收，日志、数据库和数据卷保留。本次未在 Linux x86_64、Windows 或实际 SQS 上复跑。
