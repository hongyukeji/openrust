# 02-04 Query Builder 高级查询与写入

## LR-03 绑定多对多关系的本机复验 {#rel-v01-lr03-bound-many-to-many}

2027-01-02，Windows x64／Rust 1.99.0。以 `d86bfbae5` 的隔离应用和框架产物，复跑仓库 `database_typed_eager`，Rust 测试宿主列举 11 项后定向执行五个消费者。SQLite 读取写入及实际 TCP HTTP、MySQL 8.4.13、PostgreSQL 18.7 预备语句缓存启用及关闭、PostgreSQL 独立 Artisan 均通过。数据库测试数据使用守卫的临时目录和独占 Docker 实例。旧 WSL2 三库、负例和三语消费者继续作为对照。 [原读写范围](#lr-03-绑定多对多查询与中间表写入) · [终结方法与借用键](#lr-03-绑定多对多查询终结方法与借用键) · [三语关系全章](../laravel-rust-navigation.md#lr06-eloquent-relationships-guide-examples)

固定 Laravel Rust 的绑定 `attach`、`detach`、`sync`、`toggle` 和 `update_join_row` 已有三库消费者，按关系筛选验证中间表写入与未匹配成员保留。补对 WSL2 证据中借用主键、UUID／ULID、`Newtype` 和枚举的查找和写入，核对结果类型、空输入、非法键和事务回滚。关联查询的单值、分页、游标及中间表投影沿用同一批候选实测。 [固定绑定关系](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/model-relationships.md#attaching-and-syncing-join-rows)

守卫 `lr03-connection-lifecycle`，日志 `target/tmp/lr03-connection-lifecycle/bound-relationship-recovery.log`。目标平台与发布组合继续沿数据库账本。 [目标环境](#rel-v01-connection-platform-boundaries)

## 搜索配置、亚秒窗口及重复导入 {#rel-v01-search-subsecond-imports}

`search_write_sync::search_configuration_only_validates_the_selected_engine` 核对默认数据库引擎，以及仅在选择 Typesense 或 Meilisearch 时拒绝 65536 端口、嵌入器与嵌入来源冲突。配置缓存及自定义驱动由同目标 `cached_search_configuration_and_engine_registrations_are_application_local` 覆盖。

`subsecond_search_deadline_survives_the_next_update_and_repeated_imports_coalesce` 用应用时钟从第 750 毫秒起算，防抖 300 毫秒，最长等待 500 毫秒。在跨秒截止前 1 纳秒恰可替换，到期保留原任务，之后 1 纳秒可替换新任务。测试将任务可领取时间提前后通过真实 Artisan Worker 核对最终文档，再从模型和索引名称两次导入并合并更新。该方式验证合并及处理结果，未测操作系统唤醒精度。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`six-search-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`six-search-cargo.log` 和 `seven-search.log` 在 Redis 功能下分别运行同一组 11 项，均通过。筛去 2 项独立外库测试，本轮新增边界未在外库执行。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 搜索同步缩短等待窗口与派发失败恢复 {#rel-v01-search-debounce-retention}

2027-01-01，Windows x64、Rust 1.99.0，`1375e96de` 加本批回归。按[固定基线](../../plans/laravel-rebuild-baseline.md)及 `7837d40d8` 的 `queue/debounce.rs`、`search/sync.rs` 既有对照核实本仓 `search/queued.rs`。沿用新旧记录保留期取较大值、入队失败恢复原记录的实现。复查 `e67594d1` 的 `crates/search/src/search/sync.rs:565–620` 和 `crates/queue/src/queue/debounce.rs`。固定版将手动同步的延迟设为零，本仓另外保留历史任务标识以识别迟到投递。

`search_write_sync::shorter_search_windows_keep_superseded_and_restored_claims_until_delivery` 用独立 SQLite、数组缓存及记录型搜索引擎，先按 86400 秒窗口入队三个任务，再把延迟与最长等待均调为一秒。第一条记录手动替换成功，第二条用拒绝插入的触发器模拟队列表不可写。先执行立即可用的任务，再将应用时钟推进一小时并把三个旧任务调至可领取，模拟延迟投递。三次 `queue:work --once` 分别核对剩余数量和索引写入。前两个旧任务未写索引，恢复的最后一个任务只写一次。另验提交重读、回滚、重试、零等待以及文件缓存的独立进程领取。未模拟真实等待一天。

另增 `search_worker_compares_uuid_values_and_retries_unreadable_claims`。文件缓存中的大写无连字符 UUID 仍认作同一任务。损坏 UUID 或保留期非正的记录不能阻止投递，另一有效 UUID 可以阻止旧任务。破坏文件后读取失败，本次 Worker 不写索引且任务仍在队列。恢复文件后再领取，核对最终写入和空队列。对照 `typed_queue_job::typed_job_debounce_keeps_latest_per_key`，普通任务同样按 UUID 值比较，默认策略在缓存读取失败时仍可执行。两个路径都模拟队列表写入失败并验证原持有者继续生效。

守卫 `rel-v01-api`。定向日志为 `target/tmp/lr06-view/current-search_write_sync.log` 和 `current-typed_queue_job.log`。

`cargo test --locked --offline -p openrust-framework --test search_write_sync` 按连接拆分。默认 9 项及 MySQL、PostgreSQL 各 1 项 `model_write_sync` 通过。新增故障注入限于 SQLite，三库共同核对写入、回读与回滚。见 `second-six.log`、`second-{mysql,postgres}-search_write_sync.log` 及[普通任务记录](../06-04/lr-04-workflows.md#rel-v01-queued-dispatch-commit)。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 工厂预热后的种子与唯一值历史 {#rel-v01-factory-cached-seed}

2027-01-01，Windows x64 MSVC，Rust 1.99.0。以 `1375e96de` 为基线，对照[固定版工厂随机源](#faker-application-seed)，保留 `Faker::seed` 与可失败的 `Faker::seed_factory`。新增断言先在启动后的应用作用域创建模型，记录唯一布尔值，再通过 `__with_application` 注入测试名。比较冷启动和缓存命中的前两个模型值，同时验证首次显式设种、测试名变化、重放及重新设种后唯一值仍被占用。复查 `e67594d1` 的 `crates/database/src/model/faker.rs:96–116、156、300、492–511`。原生百分比以 100 为上限，普通 UUID 用 v4，ULID 用应用时钟。本仓另保留可选参数和文件名 v3。

- 守卫 `rel-v01-api` 的 `cargo test --locked --offline -p openrust --test seeding -- --exact faker_sampling_and_shuffle_follow_collection_boundaries faker_file_copies_bytes_and_preserves_upstream_catalog faker_seed_restarts_formats_without_touching_other_generators faker_unique_words_replay_beyond_the_dictionary faker_named_uniqueness_claims_results_across_threads` 通过五项。实测直接百分比和可选参数共享历史、超过 100 的截断、复制文件名 UUID v3 与普通 UUID v4、跨线程去重及固定种子重放。
- `cargo test --locked --offline -p openrust-framework --test eloquent_factories` 按连接拆分，默认运行排除 MySQL 的三项。MySQL 8.4.13 夹具显式映射 `TEST_ELOQUENT_MYSQL_URL` 与 `REQUIRE_ELOQUENT_MYSQL=1`，单独运行 `factories_make_and_persist_related_models_on_mysql`。HTTP 与 SQLite 另核对 ULID 的应用时间、模型写入读回、随机源隔离。日志在 `target/tmp/lr06-view/` 的 `continuation-seeding.log`、`second-six.log`、`second-mysql-eloquent_factories.log`。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 混合搜索排名窗口与回表次数 {#rel-v01-search-hybrid-windows}

2027-01-01，基于 `1375e96de` 及本批测试，Windows x64 MSVC、Rust 1.99.0。按[固定基线](../../plans/laravel-rebuild-baseline.md)和此前 `7837d40d8` 的 `crates/search/src/search/query.rs` 对照记录，复核本仓 `SearchBuilder::database_ranking`、`ranked_models` 与各公开终端。保持现有融合规则和 OpenRust 的 `paginate_with` 入口。复查 `e67594d1` 的 `crates/search/src/search/query.rs:394–480`、`tests/search.rs` 与 `docs/search.md`。融合主键可直接解码，分页使用完整候选集，简单分页额外读取一项。

- `cargo test --locked --offline -p openrust-framework --test search_database_vectors` 使用项目隔离夹具，本机镜像为 `pgvector/pgvector:0.8.2-pg18-bookworm` 和 `mariadb:11.8.10-noble`。PostgreSQL 18.4 创建 vector 扩展并确认 0.8.2。各库显式映射 `TEST_SEARCH_DATABASE_VECTOR_URL` 并设置 `REQUIRE_SEARCH_DATABASE_VECTOR=1`，逐库执行 `database_vectors_are_written_and_ranked_through_application_entrypoints`。SQLite 另验不支持向量时查询和导入均被拒绝。
- 实际 Artisan 导入三条可见记录，隐藏记录即使命中文本也不进入排名。查询日志核对两次候选主键读取，`keys`、空页及零总数无需回表，`first`、限量 `get` 和简易分页各增加一次回表。首尾页核对多读一条与顺序，偏移量溢出被拒绝。
- HTTP 内核请求同时给出 `rank=2&page=1`，总数回调返回 7，页长解析器据此取 2，直接读取限制 1 未截短排名窗口，返回第三条记录。另经 Worker 复验更新后重新索引。使用本地嵌入回调，未请求外部模型。日志在 `target/tmp/lr06-view/` 的 `second-pgvector-search_database_vectors.log`、`second-mariadb-search_database_vectors.log`、`early-pgvector.log` 及 `early-mariadb.log`。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 事务分页、类型化诊断与手动事务消费者 {#rel-v01-transaction-pagination-and-typed-diagnostics}

2027-01-01，Windows x64／Rust 1.99.0 使用包含 `957fc3234` 的框架库。原生 SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各两项通过，共六项，零失败、零忽略。日志 `target/tmp/lr03-connection-lifecycle/transaction-query-contracts.log`。

- 显式事务构建器的编号分页和活动作用域中的类型化编号、简易分页读取同一组未提交记录。编号分页执行计数及切页，简易分页只执行一次数据查询并用额外记录判断下一页。回滚后，分页仅返回原两条数据。
- 类型化查询触发实际缺列错误，保留 SQLite 驱动分类、MySQL 1054 与 PostgreSQL 42703。三库均核对原 SQL、创建行号、逻辑连接与活动事务归属，隐藏普通绑定值并保留显式可见值。回滚后的原连接可再次执行 `query!`。
- 交付批次的 `sqlite_template_uses_bound_values_and_captures_the_default_connection` 实际通过。手动事务异步作用域内的普通查询能看到未提交写入，回滚丢弃提交回调，关闭后登记返回 `TransactionClosed`。本轮三库 Artisan 迁移证据及 SQLite 快照回放沿用连接账本；保存点的独立 Worker 与提交事件沿用原有实际消费者。 [迁移与关停](#rel-v01-database-runtime-shutdown) · [队列 Worker](../06-04/lr-04-queue-dispatch.md#借用任务的派发时机与事务边界) · [事务事件](#transaction-control-query-diagnostics)

## 连接生命周期的本机验收与实机条件 {#rel-v01-connection-platform-boundaries}

2027-01-02 对账 LR-03 连接与事务的现有消费者。Windows x64 的 SQLite、MySQL 8.4.13 及 PostgreSQL 18.7 已通过具名连接、跨驱动配置替换、旧池和按需池关闭、在途借用、三库保存点与取消、跨批流式读取和错误诊断。回环 HTTP 与 Artisan 实际验证了进程关停和具名迁移。任务级默认连接、普通查询加入事务、首响应前取消及先前 PostgreSQL 服务端游标沿用 WSL2 实测。 [连接替换](#rel-v01-cross-driver-connection-replacement) · [关闭与恢复](#rel-v01-database-runtime-shutdown) · [保存点](#rel-v01-provider-lists-and-savepoints) · [游标](#rel-v01-ordinary-cursor-error-boundaries) · [WSL2 验收](../todo-2026-12-16.md#记录-1029)

| 实机或外部范围 | 恢复条件 |
| --- | --- |
| macOS 原生消费者 | 提供 macOS 实机及隔离数据库，复验现行原生驱动的事务、保存点、取消和流式读取。 |
| 原生连接池实际挂起与唤醒 | 使用允许挂起且可独占的主机，以当前原生驱动验证挂起前借用、唤醒后重连及池关闭。 [挂起账本](../laravel-rust-v030-delta.md#sqlx-连接池的挂起时间计算) |
| 正式数据库连接、TLS 与主备拓扑 | 选定目标环境、服务端点和授权，按 P0-03 核对正式 TLS 与故障切换。 [正式分发条件](../rel-v01-distribution.md#rel-v01-p0-12-approval) |

## 普通游标首响应与跨批错误 {#rel-v01-ordinary-cursor-error-boundaries}

2027-01-01 在 Windows x64、Rust 1.99.0 使用包含 `957fc3234` 的框架库编译并运行原样的 `database_typed_cursor_observation` 消费者。SQLite 3.54.1 三项、MySQL 8.4.13 和 PostgreSQL 18.7 各一项通过，零失败、零忽略。日志 `target/tmp/lr03-connection-lifecycle/cursor-diagnostics.log`。

- 三库通过首行、空结果和首响应前错误。核对零重复成功事件、错误中的驱动和调用位置，提前释放游标后池监听器能够完成查询。SQLite 的普通及事务游标在首行之后仍返回溢出错误，并保留一次成功日志和实际失败位置。
- PostgreSQL 的事务游标先取回 1000 行，第二批访问触发除零。错误附带原 SQL 和首批轮询位置，事件只记录一次，事务随后完成回滚。MySQL 与 MariaDB 的真实中途断连、剩余结果集清理和事务恢复复用既有专项。 [原生 MySQL 与 MariaDB 事务游标](../laravel-rust-v030-delta.md#原生-mysql-和-mariadb-的事务游标释放)

## 跨驱动连接替换与迁移配置 {#rel-v01-cross-driver-connection-replacement}

2027-01-01 从 `1375e96de` 的隔离源码接续，使用 Windows x64 和 Rust 1.99.0。固定 Laravel Rust 的注册表在同名替换时保留活动事务身份，移除再添加则分配新身份。OpenRust 基线在活动 MySQL 事务中把同名连接替换为 SQLite，查询使用新连接生成带双引号的 SQL，却在旧会话执行，MySQL 返回 1064。普通查询、预览、游标和类型化绑定现沿用事务原连接的方言、表前缀和参数设置。事务外查询仍使用自身句柄，显式 `outside_transaction()` 可以访问替换后的独立连接。 [固定注册表源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db.rs)

- 原生 SQLite 3.54.1、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各四项通过，共十二项，零失败、零忽略。并发任务在原事务挂起时替换连接。事务内分别核对 SQL 引号、绑定占位符、类型化读取、游标和更新，事务提交后用原句柄读回。新角色缓存在替换后生效，按需连接与注册表互不影响，移除再添加后与原事务隔离。复验退役池、独立池及关闭后拒绝新借用。
- 三库均运行真实 Artisan `migrate --database=reporting` 与 `migrate:rollback`。迁移通过具名连接读取配置，实际查询确认 SQLite 忙等待时限、MySQL 会话时区和 PostgreSQL 会话名称，另核对驱动专用选项、配置副本独立修改及迁移历史清理。独占测试库的占用、所有权及重建复用 `d22f2c363` 和 `68209882d` 的最低工具链证据。 [既有测试库隔离](../rel-v01-msrv.md)
- Cargo 发现 `database_query_template` 和 `database_seeding`，定向运行七项通过，覆盖原事务前缀、`query!`、显式旁路、按需池、并发具名作用域、延迟连接以及保存点。

守卫 `lr03-connection-lifecycle` 通过 879 个 Cargo 目标的格式检查和 `cargo clippy --workspace --all-targets --locked -- -D warnings`。日志为 `target/tmp/lr03-connection-lifecycle/{three-engines,cargo-build,cargo-consumers,final-checks}.log`。数据库入门三语正文补充活动事务中的连接替换语义，VitePress、内容检查和 Chrome 的两个站点前缀共六项通过。 [三语文档证据](../laravel-rust-navigation.md#lr06-database-connection-lifecycle)

## 终端与 HTTP 关停及 SQLite 快照回放 {#rel-v01-database-runtime-shutdown}

Windows x64、Rust 1.99.0 使用同一框架制品与临时 SQLite，三项通过，零失败、零忽略。日志为 `target/tmp/lr03-connection-lifecycle/terminal-and-http.log`。

- 运行 `Application::start` 并从回环 HTTP 读取实际 SQLite 数据。受控伴随服务错误触发关停。另一个伴随服务进入关闭回调时 HTTP 监听已关闭，仍可查询同一个池。回调结束后，旧连接拒绝新查询，启动入口保留触发关停的原错误。
- 真实终端入口拒绝无值的 `--env`，退出 1。监控数据库解析入口，确认这条启动前失败路径在收尾期间保持零解析。成功命令返回 0，借出的事务使关停等待配置的一秒上限，之后新借用被拒绝，原事务仍能读取、回滚及归还。默认会话服务可以在正常启动时解析管理器，启动阶段和关闭阶段的证据分别记录。
- `Connection::transaction` 回滚失败闭包，`transaction_boxed` 提交成功闭包。实际 Artisan 执行 `schema:dump`、`db:wipe` 和 `migrate`，从快照恢复表结构和一条迁移历史，业务表保持空。活动日志的事务准备和 HTTP／Artisan 消费者复用原有两项。 [活动日志回归](#interrupted-transaction-callbacks)

## 具名连接的播种、测试槽与认证消费者 {#rel-v01-named-connection-consumers}

2027-01-01 接续 `957fc3234` 核对现有实际入口。该提交的 Windows x64／Rust 1.99.0 定向 `database_seeding` 有四项通过，实际执行并发具名默认值、取消恢复、执行时解析所属应用和显式连接、事务所属异步任务以及普通查询加入保存点。播种复用 `c828f0caa` 的三库 Artisan 九项。 [定向框架证据](#rel-v01-cross-driver-connection-replacement) · [播种证据](../laravel-rust-navigation.md#lr06-seeding-guide-examples)

SQLite 复用原生测试槽的独占及恢复；MySQL、PostgreSQL 槽位复用 `68209882d` 的五项和六项，覆盖并发占用、不同测试库的独立连接、所有权变化与失败回收。Fortify 沿用 SQLite 具名迁移与真实登录，以及 MySQL、PostgreSQL 安装后真实 HTTP 与回滚。Passport 的具名 `oauth` 连接复用 MySQL 客户端工厂与 HTTP 读取，两个服务端的初始化安装也已核对 Passport 守卫。此处记录本地连接契约，真实外部 OAuth 仍由供应商验收跟踪。 [槽位证据](../rel-v01-msrv.md) · [Fortify 具名迁移](../02-06/lr-03-initial-migrations.md#框架骨架与生成器) · [认证安装](../testing-rust.md#testing-rust-batch-94) · [Passport HTTP](#faker-native-internet-fixtures)

## 连接 purge 与管理器关闭 {#rel-v01-connection-purge-and-shutdown}

2027-01-01 从 `9ef85a75a` 接续。Windows x64／Rust 1.99.0 使用原生 SQLite 3.54.1、项目独占 MySQL 8.4.13 和 PostgreSQL 18.7，三库各两项通过，零失败、零忽略。SQLite 以两个文件标记读写池，MySQL、PostgreSQL 以会话设置和服务器连接 ID 识别各池。日志为 `target/tmp/lr06-contracts/lr03-connection-pools-second.log`。

- `purge("primary")` 后重取的基础句柄在活动事务内仍使用旧会话，读到尚未提交的写入。事务提交后，新句柄使用新池，保留 sticky 写路由，旧句柄继续可用。单独关闭旧池会拒绝旧句柄查询，新池继续读回已提交的值。复用 SQLite 既有物理关闭、重连及旧池回收证据。 [既有连接测试](#2026-12-18-三库分段写入和事务故障)
- `shutdown()` 在等待前拒绝新借用，取消等待仍保持关闭。旧池和按需池已经借出的连接都可继续查询并结束事务。归还各连接后再次等待成功，重复关闭成功。关闭后的注册、按需连接和旧句柄重连均无法取得连接。其他驱动和目标部署按环境矩阵跟踪。

## 原生向量查询的绑定、空值与搜索路径 {#rel-v01-native-vector-bindings}

2027-01-01，Windows x64、Rust 1.99.0 以 `952b1fec5` 框架库复验四个独立消费者，零失败、零忽略。使用项目 Docker 夹具和本机已有的 PostgreSQL 18.4／pgvector 0.8.2、MariaDB 11.8.10、MySQL 8.4.13 镜像，另执行原生 SQLite 3.54.1。日志为 `target/tmp/lr06-contracts/native-vectors-confirmed.log`。

- PostgreSQL 缓存容量 100 与 0 逐项验证。搜索路径未包含扩展 schema 时，服务器返回 42704。切换到包含扩展的路径后，`pg_typeof($1)` 对有值和 NULL 均解析到 vector OID。类型化写入与游标读回分别保持分量和 NULL，事务回滚后再独立运行下一组合。
- MariaDB 在缓存打开和关闭时均可绑定、写入和读回向量及 NULL。NaN、正无穷和负无穷在写入前返回编码失败，实际表中仅保留两条合法记录。MySQL 与 SQLite 的向量及向量 NULL 均拒绝绑定，后续普通查询通过。

## 原生数据库日期时间边界 {#rel-v01-native-temporal-boundaries}

2027-01-01，Windows x64、Rust 1.99.0 以 `952b1fec5` 的框架库执行 `database_time_boundary.rs` 的消费者及三个补充探针。原生 SQLite 3.54.1 四项、独占 PostgreSQL 18.7 三项、MySQL 8.4.13 与 MariaDB 11.8.10 各两项，共十一项通过，零失败、零忽略。日志为 `target/tmp/lr06-contracts/temporal-four-engines-confirmed.log`。

- SQLite 核对 Jiff 负秒、儒略日、时区偏移跨日、非法日期拒绝及毫秒截断。类型化 SQL 往返保留同一 UTC 瞬时值。历史测试在两个 `native_driver` 标记下均通过，现在两者使用同一 rusqlite 适配器。
- PostgreSQL 读取同一行的无穷日期与时间戳、24 点、合法微秒和 NULL，验证非法列的失败不影响同一行其他列。原生具名缓存及零缓存测试通过，旧 `native_driver=false` 明确拒绝。SQLx 路径已随框架旧驱动移除。 [驱动迁移](../current.md)
- MySQL 与 MariaDB 实际写入全零日期和时间戳，原生二进制结果按既有契约返回 NULL，字符投影证实服务端保有全零文本。两库通过午夜和微秒、带符号跨天时长、时间类型拒绝及时间戳分数秒读取。

## 模块级异步事务与真实并发冲突重试 {#rel-v01-module-transaction-retries}

2027-01-01，Windows x64、Rust 1.99.0 以 `952b1fec5` 框架源码通过同一独立消费者。SQLite 3.54.1 的第二写连接造成 BUSY／LOCKED，MySQL 8.4.13 的第二会话持锁使首轮返回 1205，PostgreSQL 18.7 两个会话产生实际 SERIALIZABLE 写冲突。三库各通过一项，零失败、零忽略。日志为 `target/tmp/lr06-contracts/transaction-conflicts-three-drivers.log`。

`db::transaction` 中的门面查询读到同一事务未提交的行，`db::connection("locker")` 与默认连接分属两个连接池，事务报告实际方言。每库的 `db::transaction_with_attempts(2, …)` 只重试一次，仅首轮回滚回调与第二轮提交回调各执行一次，最终行值与成功的写入次数一致。零次尝试返回 `InvalidTransactionAttempts`。

后续用竞争 SQLite 数据库采集真实 BUSY 错误，SQLite 在开始钩子注入该错误后重试，确认失败计入预算、内层保存点只执行一次、提交回调失败时已写入的行仍保留且不会重跑事务。MySQL 和 PostgreSQL 事务返回同类 SQLite 错误时均只执行一次并回滚自身写入。三库定向各一项通过，日志为 `target/tmp/lr06-contracts/transaction-retry-boundaries-final.log`。 [事务边界历史设计](#transaction-control-query-diagnostics)

## 无效 JSON 键的写入和 Eloquent 主键失败 {#rel-v01-invalid-json-keys}

2027-01-01，Windows x64、Rust 1.99.0 以 `952b1fec5` 框架源码运行独立消费者。原生 SQLite 3.54.1、独占 MySQL 8.4.13 和 PostgreSQL 18.7 各通过两项，零失败、零忽略。日志为 `target/tmp/lr06-contracts/json-failure-three-drivers-final.log`。

- 位置绑定经实际查询将 `Value::json(Vec<u8>)` 解码为 JSON 数组。含元组键的 JSON 序列化失败后，写入返回类型化编码错误且表仍为空。原事务继续写入合法值，提交后再从连接读回。
- Eloquent 的整数主键列表与排除列表拒绝无效 JSON 值，批量查找在准备阶段拒绝含非法值和重复项的输入。字符串主键保留未能编码的绑定，查询预览隐藏原始消息。SQLite 和 MySQL 拒绝参数，PostgreSQL 驱动错误保留原始编码来源且查询诊断不暴露该值。两张实际表的正常主键查询随后仍通过。SQL Server、替代驱动及连接模式仍按各自矩阵记录。

## 模块级联合查询与 JSON 参数诊断 {#rel-v01-union-and-json-parameters}

2027-01-01 以 `952b1fec5` 的框架源码在 Windows x64、Rust 1.99.0 运行独立消费者。原生 SQLite 3.54.1、独占 MySQL 8.4.13 和 PostgreSQL 18.7 各通过两项，共六项，零失败、零忽略。日志为 `target/tmp/lr06-contracts/query-contract-three-engines-final.log`。

- `db::union` 去重，`db::union_all` 保留重复行。通过声明模型核对分支全局作用域和联合后的筛选。空输入构造保留错误，表查询执行返回 `Subquery`，模型查询执行返回 `RelationQuery`，两者均保留原始 `InvalidQuery`；`Db::union` 立即返回该错误。失败后同一连接仍可查询。
- 显式 `Value::json`、`Json<T>` 包装、集合和派生类型的 `QueryValue` 调试输出均隐藏自定义序列化消息。三库在类型化 `query!` 实际执行时返回 `DatabaseError::Encode`，保留原始消息和 `serde_json::Error` 来源。同一事务可继续查询并提交。 [已有 JSON 写入和 Artisan 证据](../laravel-rust-v030-delta.md#类型化数据库-json-数值)

## 三库保存点、动态排序与 Socialite 借用列表 {#rel-v01-provider-lists-and-savepoints}

2027-01-01 以 `952b1fec5` 的框架源码在 Windows x64、Rust 1.99.0 运行同一组公开接口消费者。原生 SQLite 3.54.1、项目夹具的独占 MySQL 8.4.13 和 PostgreSQL 18.7 各通过三项，共九项，零失败、零忽略。定向日志为 `target/tmp/lr06-contracts/database-todo-three-engines.log`。

- 借用保存点覆盖默认入口 `db::begin` 和具名连接入口。实际提交三级事务后由父层回滚，核对观察者结果、仅执行回滚回调和数据库零新增行。丢弃子层后父事务继续查询和提交。开始钩子分别拒绝外层与内层，随后可重试；未拒绝的嵌套钩子可在活动事务中执行 SQL。
- HTTP 排序入口将查询值解析成 `Direction`，再分别传给表查询和声明式模型可空列的 `order`。三库均检查大写升序、混合大小写降序、各方言的 NULL 顺序、并列行次序、模型可空值解码，以及非法方向返回 400。
- `&[&Provider]` 经过 `IntoList` 用于 `IN`、`NOT IN` 和空切片。自定义含单引号的供应商值只进入绑定，类型化读回保持原值。空切片的 `IN` 返回空集，`NOT IN` 返回全表，两者均无绑定。外部 OAuth 登录继续使用独立验收条件。

## Schema 会话的失败查询诊断 {#schema-session-query-errors}

2026-12-27 从 `f9a6747bd` 接续。固定 Laravel Rust 的普通查询记录执行失败的 `QueryError` 和实际应用调用点。OpenRust 的 Schema 会话沿用连接和事务的绑定表示，但此前直接返回物理驱动错误。原生 SQLite 基线复现失败读写缺少查询诊断。本批复用已有诊断，在会话的查询、写入和 PostgreSQL 独立 DDL 失败时填充 SQL、连接、读写标记、耗时、参数诊断与调用位置，保留驱动原因，默认隐藏绑定值。 [固定查询诊断](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/diagnostics.rs) · [固定普通查询入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs)

Windows x64、Rust 1.99.0 在构建守卫中构建 `database_schema` 与 `sql_server` 测试目标。原生 SQLite、MySQL 8.4.13、PostgreSQL 18.7 和 SQL Server 2022 16.0.4335.5 分别执行同一回归，实际检查缺列读取、缺表写入、调用行、绑定值脱敏及原会话继续查询。PostgreSQL 另验缺表的在线索引 DDL。SQL Server 经验证 CA 的 IPv6 TLS 执行七项真实用例，覆盖查询绑定隐藏、保留原事务错误 51017、回滚回调与后续读写。`database_schema` 默认环境报告 86 项通过，外部驱动用例的实测范围以四库定向记录为准。879 个 Cargo 目标的格式检查、两个测试目标的严格 Clippy 和三语正文检查通过。日志为 `target/tmp/schema-session-diagnostics/{baseline,consumers-retry,checks,docs}.log`。

## SQLite 跨求值库的原生连接 {#sqlite-native-connection-owner}

2026-12-27，Windows x64 的真实 Tinker 以 Rust 1.99.0 编译的 `rlib` 应用适配层复现访问冲突。独立输入开启事务后，下一条 Eloquent 写入使 Evcxr 子进程以 `0xc0000005` 退出。只读连接验证 SQLite 文件完整，模型和审计表均为空。基线日志为 `target/tmp/artisan-db-sqlsrv/rc-ab14900d3/tinker-lock-model-windows-rlib.log`。

SQLite 工作线程打开连接时绑定原生操作和中断句柄的调用入口。来自其他求值动态库的任务经这些入口读写、回滚及取消，由持有连接的模块执行原生调用。Windows 复验中，独立输入开启事务、插入、提交并读回 `draft`。真实 Artisan 和兼容 Evcxr 退出 0，只读连接核对完整性、唯一模型记录和一次触发器写入。用例耗时 345.38 秒，含隔离适配层编译。详见 `target/tmp/artisan-db-sqlsrv/rc-ab14900d3/tinker-lock-model-sqlite-owner.log` 和 [Tinker 验收计划](../../plans/tinker-native-repl.md#正式交付与验收)。

框架的八个 Cargo 目标在同一轮使用临时 SQLite、独占 MySQL 8.4.13 与 PostgreSQL 18.7，报告 145 项通过。SQLite 覆盖连接回收、绑定、查询与游标、取消、保存点、事务回滚及真实 HTTP 和 Artisan 消费者。两个 TLS 条目按原标记留给 `database_tls` 的独立证书夹具。框架库通过 `cargo clippy --locked --offline -p openrust-framework --lib -- -D warnings`。日志为 `target/tmp/artisan-db-sqlsrv/rc-ab14900d3/sqlite-owner-framework-tests.log`。

## 链式多态预加载的目标类型 {#chained-morph-target-types}

2026-12-27 从 `1a5a6bdb0` 接续。固定 Laravel Rust 的链式 `MorphEager` 在每次 `morph_with` 和 `query` 上检查目标是否为声明枚举的变体。Rust 1.99.0 的独立消费者确认 OpenRust 首次调用已有该约束，后续两种链式入口却可编译枚举之外的模型。迁移采用 `MorphEager<Model, Targets>` 保留声明枚举。声明式应用若显式标注旧返回类型，改为推断或补上枚举类型。手工登记关系沿用原单参数类型及运行时目标检查。 [固定链式构建器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/morph.rs#L751-L790)

同一独立消费者复编确认两个声明目标可链式使用。枚举之外的模型在首个 `query`、后续 `query` 和后续 `morph_with` 均返回 E0277。独立编译日志保存于 `target/tmp/artisan-db-sqlsrv/morph-chain-probes/`。

Windows x64、Rust 1.99.0。默认环境的 `database_typed_eager` 报告 11 项通过，`eloquent_relationships` 报告 9 项通过。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 分别执行对应数据库专项，三库均验证裸关系与类型化链的合并、两类所属模型及其子关系加载。Rustdoc 的编译负例通过，框架库与两个测试目标通过严格 Clippy，改动范围通过格式、三语正文及品牌检查。运行日志见 `target/tmp/artisan-db-sqlsrv/morph-chain-probes/final.log`。

## 中断事务的回调登记 {#interrupted-transaction-callbacks}

2026-12-27 从 `b45870a52` 接续。固定 Laravel Rust 的提交回调在事务不能提交时返回错误。OpenRust 已把关闭和中断分别报告为 `TransactionClosed`、`TransactionInterrupted`，但 `after_commit_at_level` 与 `after_roll_back` 使用各自的登记路径。SQLite 基线在手动事务作用域内开启连接游标后尝试回滚，游标使回滚中断事务，普通提交回调拒绝登记，父级提交与回滚入口却都返回成功。三个入口现共用活动层级和会话状态检查。父级提交回调仍在最外层确认提交后执行。 [固定事务回调](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/transaction.rs#L251-L270)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 在 `database_sql` 运行 SQLite 4 项、独占 MySQL 8.4.13 2 项、独占 PostgreSQL 18.7 1 项。三库分别使用普通连接的流式读取中断手动事务，核对三个登记入口都拒绝、关闭后仍拒绝、正常父级回调按原时机执行、未提交行未写入。SQLite 的保存点与 Schema 回滚、MySQL 的保存点回调继承同时通过。依赖锁定、相关严格 Clippy、范围格式及三语正文检查通过。日志 `target/tmp/artisan-db-sqlsrv/tx-interrupted-callback-{baseline,three-db}.log`。

活动日志消费者另通过 2 项。`openrust-activitylog` 的 `activitylog` 和 `preparation` 分别验证模型日志在最外层提交后写入、撤销保存点后不写入，以及真实 HTTP 和 Artisan 的事务准备路径。日志 `target/tmp/artisan-db-sqlsrv/tx-interrupted-callback-activitylog.log`。

## PostgreSQL 具名多态路径的缺失筛选 {#postgres-named-morph-absence}

2026-12-27 从 `bc4cef1de` 的查询实现接续。在 PostgreSQL 18.7 的 Telescope 回归中，实际 HTTP 对具名多态路径的缺失筛选返回 500。原查询把布尔表达式和整数 `0` 交给 `COALESCE`，PostgreSQL 拒绝统一两种类型。缺失筛选现在使用整数结果的 `CASE WHEN`，把条件为假或 SQL `NULL` 的记录纳入，符合原本的缺失语义。 [固定 Laravel 关联筛选](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Concerns/QueriesRelationships.php) · [PostgreSQL 条件表达式](https://www.postgresql.org/docs/18/functions-conditional.html)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 使用 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test eloquent_relationships --test watchers --test time_travel --no-run` 构建。框架默认关系套件报告 9 项通过。`postgres_named_morph_absence_includes_null_and_unmatched_subjects` 在独占 PostgreSQL 18.7 用临时表核对已匹配、空类型、悬空引用、软删除的目标和父记录，以及发现结果为空时的输出。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 Telescope HTTP 消费者同时通过嵌套具名路径回归。SQL Server 未连实库。相关严格 Clippy、修改文件格式、三语正文和差异检查通过。初始 PostgreSQL 错误见 `target/tmp/artisan-db-sqlsrv/morph-discovery-callers-pgsql.log`，修复后见 `morph-absence-eloquent-pgsql.log`、`morph-absence-watchers-{mysql,pgsql}.log` 和 `morph-absence-and-telemetry-{build,default,clippy}.log`。

## 按键分块校验回调加入的联合查询 {#keyset-callback-union}

2026-12-26 从 `9b8432655` 接续。按键分块从同一查询来源读取并追加续页条件，联合结果要求先用 `from_sub` 包装。旧回调式分块在 `before_query` 前检查联合分支，SQLite 复现回调加入联合后仍返回记录。现在回调应用后校验，沿用已公开的单一来源要求及错误类型。 [固定 Laravel Rust 键集分块](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L549-L625)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离容器运行三库 `database_query_template` 事务消费者。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 在第一条 SQL 执行前拒绝回调加入的直接联合。用 `from_sub` 包装后得到两页，包含事务内记录及另一分支的记录，并可继续使用同一事务。`database_query_template`、`database_query` 默认测试分别报告 21、52 项通过。相关目标严格 Clippy、全仓格式和三语正文通过。

## 偏移分块采用回调后的查询范围 {#offset-chunk-callback-window}

2026-12-26 从 `6b568fe9f` 接续。固定 Laravel Rust 的偏移分块使用有效排序、首个偏移量和总行数上限。本仓普通 `lazy` 曾在 `before_query` 前要求排序，模型 `lazy` 曾提前加入主键排序。SQLite 分别复现了排序拒绝和模型按主键升序返回。现在先运行查询回调，再从实际查询读取排序、偏移量与总行数上限。模型在查询无排序时补主键。 [固定 Laravel Rust 偏移分块](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L493-L529)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离容器。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的查询消费者验证回调添加降序、跳过首行并限制两行，事务回滚后拒绝继续读取已创建的类型化分块。三库的模型及实际 HTTP 分页套件另验证模型 `lazy` 按回调降序返回五行。`database_query`、`database_query_template`、`pagination` 默认测试分别报告 52、21、16 项通过。相关目标严格 Clippy、全仓格式和三语正文检查通过。

## Eloquent 偏移分页采用回调排序 {#model-offset-order-fallback}

2026-12-26 从 `70861384c` 接续。固定 Laravel Rust 的编号和简易分页在模型查询无排序时补主键顺序。OpenRust 过去在 `before_query` 前加入主键顺序，回调添加排序时排在主键之后。SQLite 复现降序编号分页第二页返回 `[3, 4]`，正确结果为 `[3, 2]`。Eloquent 读取分页数据时先应用回调，查询仍无排序时再补主键。编号分页通过同一计数入口统计总数。 [固定 Laravel Rust 模型分页](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/query.rs#L212-L265)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离容器运行 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 `pagination` 实际消费者。编号和简易分页的链式入口与 `PageOptions` 入口均读取 `[3, 2]`，两种编号分页同时核对总数 `5`。原模型默认主键、关系分页、真实 HTTP 通过。`pagination`、`eloquent_scopes` 与 `database_query` 默认测试分别报告 16、6、52 项通过。相关目标严格 Clippy、全仓格式和三语正文通过。

## Eloquent 游标分页的主键兜底顺序 {#model-cursor-order-fallback}

2026-12-26 从 `b4aa2fe6f` 接续。固定 Laravel Rust 的模型游标在查询无显式排序时补主键。OpenRust 过去在 `before_query` 前补主键。SQLite 复现回调声明同一列降序后，游标因两项排序使用同一键而拒绝查询。现由游标编译在回调后判断是否需要补主键，并在同一阶段确定联结排序投影。 [固定 Laravel Rust 模型游标入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/query.rs#L281-L301)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离容器，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 `pagination` 实际消费者用链式入口得到降序第一页 `[5, 4]`，再用显式 `CursorOptions` 读取 `[3, 2]`。同套测试覆盖默认主键、关系分页和真实 HTTP。`pagination` 默认报告 16 项通过，`eloquent_scopes` 6 项通过。相关目标严格 Clippy、全仓格式及三语正文检查通过。

## 联结同名别名的分块续页 {#qualified-chunk-key-position}

2026-12-26 从 `797d64984` 接续。固定 Laravel Rust 为联结的限定分块键记录其投影位置。OpenRust 的别名快路径先按输出名称取值。SQLite 复现联结两列使用同一别名时，续页误读另一张表的值，三条记录只返回第一条。限定键现优先按来源及投影位置查找，允许保留原有的重复别名供消费方按位置解码。 [固定 Laravel Rust 分块键位置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L300-L338)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离容器运行 `database_query` 的 `structured_join_sources_keep_bindings_and_the_outer_executor`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 用 `lazy_by_id` 按一行一批读全三条记录，当前事务另读到未提交的第四条，回滚后继续读取返回事务失效错误，普通连接查不到回滚行。`database_query`、`database_query_template` 默认测试分别报告 52、21 项通过。相关目标严格 Clippy、全仓格式、三语正文和差异空白检查通过。

## `to_sql()` 的公开类型迁移 {#native-sql-preview}

2026-12-26 从 `6ff62e40c` 接续。固定 Laravel Rust 在 `Builder::to_sql(&self)` 一次编译返回 `Sql`，`text()` 提供当前连接的占位符，`bindings()` 提供同次编译的参数。本仓已具备该类型和编译过程，当前 `to_sql()` 和 `to_sql_with_bindings()` 的调用方式分叉。按 v1.0.0 前的公开契约规则迁移底层与 Eloquent 查询入口，原字符串消费者改读 `Sql::text()`，关系约束比较保留 SQL 和参数的等值判断。检查现有查询模板测试、方言 SQL 断言、模型作用域及三语示例。公开预览借用原查询，回调在副本执行，事务预览采用其连接方言。 [固定 Laravel Rust 预览入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L1057-L1081) · [固定 Laravel Rust 返回类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/compile.rs#L17-L37)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 对 11 个相关测试目标执行 `cargo test --locked --offline --no-fail-fast`，默认测试报告 150 项通过。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 另用实际回调、事务、全局模型作用域和具名连接验证预览。三库事务回归确认重复预览各运行一次回调、无查询事件，之后实际读取仍执行回调。SQLite 和 MySQL 的 `eloquent_relationships` 定向回归验证带不同绑定值的中间表约束匹配及关系时间戳。PostgreSQL 用同一 `Sql` 对象的文本和绑定运行 `EXPLAIN`，并复验真实 HTTP 搜索。SQL Server 覆盖占位符和绑定顺序编译。严格 Clippy、全仓格式及三语正文检查通过。

## 编号分页统计回调产生的分组 {#numbered-page-callback-groups}

2026-12-26 从 `2fd4804f2` 接续。固定 Laravel Rust 的编号分页统计查询返回的匹配行或组，再读取目标页。OpenRust 原先在执行 `before_query` 前决定计数分支。SQLite 复现回调加入三个分组后，页总数错误地等于单个分组的计数 `1`。现先执行计数副本的回调，再按最终查询选择分组计数和清理分页参数。 [固定 Laravel Rust 编号分页](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/pagination/mod.rs#L750-L776)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和独立容器，在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 运行 `database_query` 的 `sole_query_requires_exactly_one_row_on_the_selected_driver`，三库均返回总数 `3` 和第三页记录。`database_query`、`pagination` 默认测试分别报告 52、16 项通过。相关目标严格 Clippy、全仓格式、三语正文与差异空白检查通过。

## 游标边界采用回调后的排序 {#cursor-callback-order}

2026-12-26 从 `c6ed9da2e` 接续。固定 Laravel Rust 用同一组排序列、方向与值生成和消费游标。本仓 `before_query` 回调还可在执行时改变排序。SQLite 复现第一页返回 `[5, 4]`，下一页错误地再次返回 `[5]`。计算游标边界前执行查询回调，后续读取用同一构建器的最终排序和绑定。 [固定 Laravel Rust 游标实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/pagination/cursor.rs#L302-L357)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和独立容器，`pagination_on_sqlite_and_http`、`pagination_on_mysql_and_http`、`pagination_on_postgres_and_http` 分别核对向前和向后翻页、回调添加排序、事务内未提交行和回滚后拒绝尚未执行的分页。默认 `pagination` 套件报告 16 项通过。框架库与分页测试目标严格 Clippy、三语正文以及全仓格式通过。

## 存在性检查与查询回调 {#exists-query-callback-order}

2026-12-26 从 `98e0fb562` 接续。固定 Laravel Rust 的 `exists()` 删除副本的排序后再生成存在性 SQL。OpenRust 的 `before_query` 还能在执行时添加排序。PostgreSQL 实测 `DISTINCT` 查询因此保留了排序中的未投影列并拒绝查询。现对回调修改完成的查询移除排序及其绑定，分组限额和行锁保留排序。 [固定 Laravel Rust 存在性入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L338-L352)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离容器在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别运行 `database_query_template` 的事务消费者与 `eloquent_scopes` 的 `model_scopes_query_replacement_and_eager_loads_follow_fixed_reference`。成功的 SQL 事件确认常规检查移除回调排序，回调设置分组限额时窗口仍使用原带绑定排序。三库还核对构建器复用、未提交行可见性和默认模型作用域。相关目标严格 Clippy、全仓格式和三语正文检查通过。

## 分页聚合的类型解码与事务边界 {#typed-paged-numeric-aggregates}

2026-12-26 从 `459892aac` 接续。Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 和独立容器运行 `database_scalar_derives` 的 `typed_numeric_aggregates_decode_aliased_pages_inside_transactions`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 分别从限定列及投影别名对事务内分页数据解码为派生整数和可选整数，并验证平均值、空结果和精确小数。带小数的聚合结果解码为整数时返回 `ColumnDecode`。回滚使未执行的聚合 Future 失效，普通连接只读到事务外的数据。

同一环境定向执行 `sqlite_scalar_derives`、`mysql_scalar_derives` 和 `postgres_scalar_derives`，覆盖原生值与派生类型的往返。MySQL 和 PostgreSQL 另验证 DECIMAL 整值 `42.00`、小数 `42.01`、超出 `i64` 的值和数值外观的字符列。默认 `database_scalar_derives` 报告 7 项通过。相关目标严格 Clippy 和全仓格式通过。

## 类型化聚合的行锁 {#typed-aggregate-row-locks}

2026-12-26 从 `2cb5aa131` 接续。固定 Laravel Rust 在支持行锁的数据库中对内层行集加锁，再做外层聚合。本仓类型化聚合以前仅切换到写库且丢弃锁，SQLite 复现带锁联合查询误返回普通聚合值。本批保留内层锁与分页，复用查询的锁参数校验。简单加锁聚合取实际聚合列，保留已有投影与实表读值之间的边界。[固定 Laravel Rust 聚合与行锁](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L1125-L1188)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 和独立容器，SQLite、MySQL 8.4.13、PostgreSQL 18.7 通过 `locked_aggregates_preserve_the_lock_and_their_source_rows` 与 `native_query_locks_skip_and_revisit_rows`。MySQL 和 PostgreSQL 双事务实测分页加锁选中的行，`SKIP LOCKED` 排除该行，`NOWAIT` 返回原生锁冲突，未锁定行可读。三库验证联合结果拒绝加锁。`database_query` 与 `database_query_writes` 默认套件报告 52、31 项通过。相关目标严格 Clippy、全仓格式及三语正文检查通过。MariaDB 与 SQL Server 既有分支的实际实例覆盖按各自矩阵处理。

## 联合查询的聚合与分页计数 {#union-count-projection}

2026-12-26 从 `64321f493` 接续。固定 Laravel Rust 的聚合流程按位置把后续联合分支的列映射到首分支输出，并统一去除派生表的重名列。本仓 `sum` 已使用该流程，`count()` 曾直接编译源查询。SQLite 复现分页排序按后续分支列名生成 SQL 而准备失败。现由两种入口共用列解析，事务查询的通配展开使用当前事务，无法从具名来源展开的原始投影保持原样。[固定 Laravel Rust 联合列解析](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L1192-L1229)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和两套隔离容器运行 `database_query` 的 `union_count_and_aggregates_resolve_later_branch_columns_and_duplicate_names`。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 均覆盖带前缀的联结重名、后续分支的限定列、排序分页、原始投影和事务内未提交记录，回滚后普通连接恢复原计数。`database_query` 与 `eloquent_scopes` 默认套件报告 52、6 项通过。相关目标严格 Clippy、879 个 Cargo 目标格式和三语正文检查通过。

## 类型化聚合与分组计数的公开契约 {#typed-grouped-aggregates}

2026-12-26 从 `a9216856f` 复核。`64321f493` 把固定 Laravel Rust 的内部聚合流程误当成公开标量入口。固定版 `count()` 统计分组结果，其 `aggregate_value` 拒绝 `min`、`max`、`sum` 和 `avg` 对含显式分组的查询执行。已恢复底层与 Eloquent 标量入口的验证，逐组结果由显式聚合投影读取。[固定 Laravel Rust 公开计数](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L355-L375) · [固定 Laravel Rust 标量入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L426-L441)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 和独立容器执行 `eloquent_scopes` 的 `typed_model_aggregates_use_scopes_and_count_grouped_rows`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证四种标量的分组拒绝、逐组聚合投影、模型作用域、空集及联结去重。`database_query_template` 默认测试覆盖事务内分组拒绝与分组计数。相关测试目标严格 Clippy、全仓格式及三语正文检查通过。

## 类型化冲突更新的 JSON 路径与借用写入 {#ordered-upsert-json-writes}

2026-12-26 从 `27bbcbfaf` 接续。固定 Laravel Rust 的 `Values` 冲突赋值按声明顺序组合同一列的 JSON 路径。本仓旧实现把 JSON 路径及限定的赋值目标当作普通标识符，SQLite 实际复现语句准备失败。类型化 `upsert` 复用有序 `update` 的赋值编译，JSON 表达式从数据库中现有的行读取原文档。旧 `Record` 和 SQL Server 的单独 `MERGE` 分支沿用原有赋值契约。[固定 Laravel Rust 编译器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/compile.rs#L1128-L1215)

SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证先写父路径再写子路径、读取 `excluded`、限定列名、原文档保留及非冲突行按原输入插入。MySQL 同时启用和关闭新行别名。三库均用同一借用构建器完成列运算增减及更新。三个方言的查询模板消费者验证事务回滚后拒绝执行先前构造的删除 Future，数据与原事务可见性保持一致。

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和独立 MySQL、PostgreSQL 夹具执行 `database_query_writes` 的 `typed_upsert_applies_json_paths_in_declared_order`、`json_paths_initialize_null_documents_and_preserve_existing_values`、`mysql_upsert_applies_mixed_assignments_with_either_insert_reference`，并分别运行三库的 `database_query_template` 事务消费者。写入套件报告 31 项通过。框架和两类测试目标的严格 Clippy、全仓格式及三语正文检查通过。MariaDB 与 SQL Server 按对应实例矩阵复验。

## 类型化插入 ID 与聊天 HTTP 写入 {#typed-insert-id-chat-http}

2026-12-26 从 `e5a24dc85` 接续。固定 Laravel Rust 的 `insert_get_id(Values, column)` 在 SQLite 和 PostgreSQL 从同一语句返回具名列，在 MySQL 家族使用该次执行的自动生成 ID。三库用不同于主键的整数列验证这一区别，覆盖普通连接、事务内读取和回滚后只保留外部记录。三语文档将 `Value::Unsigned` 返回行为明确归入旧 `insert_get_id_untyped` 入口。[固定 Laravel Rust 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L825-L859)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv`、隔离 MySQL 8.4.13 与 PostgreSQL 18.7 执行 `database_query_writes` 中 `typed_insert_id_uses_the_driver_result_inside_and_outside_transactions` 和 `inserted_ids_and_conflict_returning_follow_driver_contracts`。`cargo +1.99.0 test --locked --offline -p openrust-chat --test chat_boot` 通过 4 项。聊天通过实际应用 HTTP 内核建房、发消息和读取历史，对照返回的字符串 ID、数据库主键及发送者。无 Reverb 服务时，消息仍可从历史读取。框架和 Chat 目标的严格 Clippy、879 个 Cargo 目标格式及三语正文检查通过。

## 自定义批次的列名、绑定和模型时间戳 {#custom-insert-rows}

2026-12-26 从 `8992b330a` 接续。固定 Laravel Rust 的 `Values` 插入目标取物理列名，并按首行的列顺序匹配后续行的参数。本仓原先把限定名原样写入 `INSERT` 列清单，在实际 SQLite 上复现语句准备失败。类型化 `insert`、`insert_or_ignore`、`upsert` 和借用 `insert_values` 共用物理列编译，拒绝通配符及 JSON 路径。借用 `insert_values` 复用逐列匹配，接受顺序不同的同形数据。旧 `Record` 批次的入口和参数保留。[固定 Laravel Rust 编译器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/compile.rs#L1227-L1303)

三库的 `IntoRows` 自定义类型覆盖空批次、限定列名、乱序绑定、冲突忽略、混合 upsert、列集合不同的拒绝及旧 `Record` 的类型推断。Eloquent 自定义行批次实测缺省时间戳补齐、保留原创建时间、显式更新覆盖和空批次。Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和隔离 MySQL 8.4.13、PostgreSQL 18.7、SQLite 执行 `custom_insert_rows_use_physical_columns_and_keep_values_aligned` 与 `custom_model_upsert_rows_default_timestamps_and_keep_explicit_values`。`database_query_writes` 和 `eloquent_scopes` 默认套件分别报告 29、5 项通过。相关目标的严格 Clippy、879 个 Cargo 目标的格式及三语正文检查通过。SQL Server 的 `MERGE` 列清单使用相同归一规则，实际实例复验留在对应驱动矩阵。

## INSERT SELECT 的绑定、事务与模型来源 {#insert-using-binding-transaction}

2026-12-26 从 `86fcae8ee` 接续。固定 Laravel Rust 按值接收来源查询，在目标连接执行整个 `INSERT ... SELECT`。SQLite、MySQL 8.4.13 及 PostgreSQL 18.7 的公开查询构建器验证了来源投影和回调筛选的参数顺序、拒绝通配符和非列目标、空列清单的物理列顺序，以及同一事务内复用目标构建器执行 `upsert` 后一并回滚。[固定 Laravel Rust 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L785-L820)

三库的 Eloquent 查询提供正向消费者证据，模型来源保留全局作用域及投影绑定，旧的模型目标转发仍可用。MySQL 额外验证来源使用相同 MySQL 实例的 `information_schema`，目标连接执行查询，本身无法认证的来源连接没有出站认证。Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和两套独立容器分别执行 `database_query_writes` 的 `insert_using_preserves_source_bindings_and_target_transaction`、`mysql_qualifies_subqueries_from_another_schema_without_executing_the_inner_connection`，以及 `eloquent_scopes` 的 `model_query_forwards_insert_operations`。框架库与两个测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式及三语正文检查通过。

## 带别名查询的物理写入目标 {#aliased-prefixed-write-target}

2026-12-26 从 `bc57f88ef` 接续。固定 Laravel Rust 的 `truncate()` 使用物理表名编译删除或清空语句，与插入一样省略查询别名。OpenRust 此前遇到别名即报错。接续裁决是在共享的 SQLite、MySQL 和 PostgreSQL 路径使用实际表名，同时继续拒绝带筛选、联结和分页的查询。SQL Server 沿用本仓的别名限制。核对主线实际调用方 Pulse，其清空路径一直传入物理表名。 [固定 Laravel Rust 编译器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/compile.rs#L1422-L1454)

SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的公开 `Builder` 消费者在配置表前缀后验证了别名插入、引用已有行的 `upsert` 运算、带别名的聚合表达式、拒绝带条件的清空，以及无条件清空实际表。同名的参照表保持原值。PostgreSQL 用具名模式内的事务核对别名清空的级联与回滚。Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 和两套独立容器运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test database_query_writes truncate -- --nocapture`。默认目标报告 27 项通过，要求未配置服务的用例会提前返回。框架库和测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式及三语正文检查通过。MariaDB 使用现有 MySQL 方言路径，本批没有可用的 MariaDB 镜像或 SQL Server 实例。

## SQLite 清空表与删除触发器 {#sqlite-truncate-delete-triggers}

2026-12-26 从 `16765dc6d` 接续。固定 Laravel Rust 的 SQLite `truncate()` 先删除表内数据，再重置序列，两个操作共享事务。本仓旧顺序提前删掉 `sqlite_sequence` 记录，导致读取当前序列的删除触发器写入 NULL，清空操作失败。现已恢复先运行删除触发器、后重置序列的顺序。[固定 Laravel Rust 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L1000-L1045)

隔离 SQLite 通过数据库连接和事务公有入口复现并回归。带前缀的同名临时表、主库表和附加库表各有独立序列。无模式名的写入使用临时表，显式模式名访问特定附加表。触发器能读到删除前的序列，成功后目标表的首个新主键为 `1`，其它表的序列保持原值。外层回滚还原待删除行及触发器写入。

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test database_query_writes`，默认目标报告 26 项通过，依赖外部连接且未配置的用例会提前返回。独立临时 MySQL 8.4.13、PostgreSQL 18.7 和 SQLite 另跑 `truncate_rejects_queries_that_choose_rows_without_changing_data -- --exact` 通过。框架库和测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式及三语正文检查通过。

同一快照另通过 Pulse `cargo +1.99.0 test --locked --offline -p openrust-pulse --test provider native_server_beats_throttle_and_commands_use_configured_cache -- --exact`，实际验证 `pulse:clear` 的筛选及 `pulse:purge` 的全量清理。

## 条件插入的写库与事务 {#update-or-insert-writer}

2026-12-26 从 `0cf030678` 接续。固定 Laravel Rust 的 `update_or_insert(Values, Values)` 从写库查重，命中后按原条件更新所有匹配行，空赋值只查重。现行实现通过对应 `Builder` 消费者核对。SQLite 的读写连接使用独立文件，覆盖仅写库存在的行以及仅读库存在的行。真实 MySQL 8.4.13、PostgreSQL 18.7 和 SQLite 均通过多行匹配、空赋值、缺行插入与列默认值。事务内先插入再用含 NULL 的条件命中该行，随后回滚并确认外部写库保留原三行。[固定 Laravel Rust 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L864-L910)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 守卫及 `scripts/fixtures/mysql_acceptance.py`、`scripts/fixtures/postgres_acceptance.py` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test database_query_writes conditional_insert_reads_the_writer_and_preserves_transaction_scope -- --exact`。框架库和数据库写入测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式及三语正文检查通过。真实 MySQL 和 PostgreSQL 的物理主从故障切换沿用发布矩阵。

## 类型化国家代码与具名目录 {#faker-native-country-codes}

2026-12-26 从 `f4b1d15da` 接续。固定 Laravel Rust 的 `Faker::country_code()` 使用已锁定的 `fake` 5.1.0，生成两个字母的代码并返回 `String`。本仓旧类型化入口返回借用值，目录缺少 `BV` 和 `HM`。类型化入口改用固定 Rust 目录，原目录移至 `provider_country_code()`，供借用值和原目录的调用方使用。具名 `countryCode` 继续使用 Provider 目录和按名称去重的原有规则。两个类型化入口共用 `countryCode` 唯一值历史。 [固定 Rust 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/faker.rs#L435-L442)

Windows x64、Rust 1.99.0 的隔离源码使用 `artisan-db-sqlsrv` 守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test eloquent_factories --test faker_identity --test faker_text` 及 `cargo +1.99.0 test --locked --offline -p openrust --test seeding faker_`。127 项框架测试与 43 项根应用测试通过，条件型 MySQL 项按对应夹具另计。核对 249 个类型化样本和 247 个具名样本的穷尽、重置和历史边界。实际 TCP HTTP 返回原生代码，SQLite 模型工厂写入并回读代码。

同一批根应用回归运行 `faker_unique_words_replay_beyond_the_dictionary`、`faker_lorem_preserves_counts_byte_limits_and_unique_history` 和 `faker_named_text_and_internet_reuse_typed_generators`。覆盖固定种子重放 1024 个互异单词、重复后的编号、单次重试耗尽、文本边界及具名参数。真实 TCP HTTP 回归验证随机数、十进制取值、日期边界和保留域名。

隔离 MySQL 8.4.13 另以 `python scripts/fixtures/mysql_acceptance.py -- cargo +1.99.0 test --locked --offline -p openrust --test seeding artisan_faker_is_shared_by_application_and_locale_on_mysql -- --exact` 通过 1 项。两个应用分别执行 `db:seed`，验证模型工厂共享历史、第二次生成时报耗尽、数据库仅写入一条、应用独立及 Provider 配置隔离。框架库、三个框架测试目标与根 `seeding` 的严格 Clippy、全仓格式和三语正文通过。

## 应用工厂设种与测试隔离 {#faker-application-seed}

2026-12-26 从 `f05d48c58` 接续。固定 Laravel Rust 在锁内设置应用工厂随机源，测试名默认种子只初始化一次。OpenRust 首次显式设种时先在 `OnceLock` 安装临时随机源，随后才用请求的种子替换。共享生成器在两步之间可读取临时源。现在首次发布已完成初始化的随机源，已有随机源继续在锁内更新。应用工厂与 `fake()` 的容器绑定各自维护序列。公开签名及唯一值历史语义沿用既有约定。 [固定 Faker 状态](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/faker.rs#L91-L147)

Windows x64 和 Rust 1.99.0 的隔离源码经 `artisan-db-sqlsrv` 构建守卫执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test eloquent_factories --test faker_identity`，通过 124 个用例。两个并存应用的模型工厂验证测试名默认种子、不同测试名分流、显式种子优先、种子重放和 `fake()` 实例隔离。既有应用消费者通过实际 TCP HTTP、SQLite 写入及读回验证实例设种和工厂序列。该命令中的启用条件型 MySQL 项没有设置连接校验变量，数据库矩阵另在集中验收执行。

相关库与两个测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式、三语正文和差异空白检查通过。

<a id="redis-native-consumer-recovery"></a>

## 2026-12-27 Redis 原生命令和订阅恢复

对照固定 Laravel Rust v0.3.0 的 Redis 文档和连接实现。Windows x64、Rust 1.99.0，以冻结候选 `5af36abe7` 的框架源码单独启用 `redis` 构建消费者，实测独立 Redis 8.12.0。已有三项覆盖具名连接与逻辑库隔离、HTTP 与 Artisan 间的缓存读写、跨进程锁及断线恢复、三种类型化 TTL 返回、原有整数入口，以及应用时钟变化时继续读取 Redis 的实际租期。 [固定 Redis 文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/redis.md)

新增用例通过 Cargo 发现并执行，实际核对类型化管道、事务的连续结果及错误命令造成整组写入取消。Lua 首次执行前脚本缺失，执行后进入脚本缓存并可用新参数再次执行。独占连接阻塞时，应用共享连接成功写入并唤醒接收端。回环代理只切断本轮订阅，确认断开期间发送无接收者，重新订阅后收到恢复后发布的消息。用例采用专属 Redis 和随机键名，结束时删除主动写入的键。

模块级快捷命令经实际 TCP 请求进入应用路由，通过字符串、计数器、哈希、列表、集合、有序集合及多键存在和删除。旧门面可读到原生快捷命令写入的值，直接发送未加前缀的 GET 返回空值，核对模块级 API 与门面共享前缀。包括重复写入、空列表、缺少字段和成员、单次多键删除后查询为空等边界。

守卫 `rel-v01-8e97c` 使用 `cargo test --locked --offline --release -p openrust -p openrust-framework --no-default-features --features redis --test redis --test cache_facade --no-run`。四项均定向实际执行，通过且无失败。原始日志为 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/redis-time-feature.log`、`redis-native-retry.log` 和 `redis-shortcuts-retry.log`。集群、哨兵和正式部署组合按所属验收范围跟踪。

完成快捷命令回归后的隔离源码通过 879 个 Cargo 目标格式、Redis 目标严格 Clippy 和 `cargo clippy --locked --offline --workspace --all-targets -- -D warnings`。最终复核日志为 `target/tmp/redischeck5af/final-checks.log`，三阶段均退出 0。

## SQL Server IPv6 原生连接 {#sqlsrv-ipv6}

2026-12-26 从 `b6e54c322` 接续 P0-03。固定 Laravel Rust `e67594d1` 无对应 SQL Server 连接器。本仓的 URL 解析会去掉 IPv6 括号，Tiberius 0.13.0 的 `Config::get_addr` 再拼接地址和端口时没有补括号。原生池改用主机与端口二元组建立套接字，专用客户端与原生连接复用同一主机取值。对连接配置中的带括号 IPv6 字面地址先去括号，再交给 TDS 客户端验证证书名称。

Windows x64、Rust 1.99.0 经构建守卫执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test database_query sql_server_ipv6_configuration_reaches_the_tds_transport -- --exact`，通过 1 项。分别用连接 URL、裸主机和带括号主机连接真实 `::1` 套接字，接收 TDS 预登录首字节，并确认断连向查询调用方传播。SQL Server 实例登录、TLS 成功与候选组合继续按 P0-03 验收。

2026-12-27 冻结候选 `5af36abe7` 的 Windows x64 轻量制品在实际 SQL Server 2022 上通过三种 IPv6 配置、TLS 登录、Artisan 迁移及重跑。另验错误 CA、证书地址及登录拒绝。 [SQL Server 实例证据](../rel-v01-msrv.md#rel-v01-5af36abe7-sqlsrv-tls)

## 2026-12-19 默认事务的应用错误

基线 `b81deef77`。对照[固定版默认事务](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db.rs#L516-L550)和[派发示例](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queues.md#L437-L455)，独立消费者在 `job.dispatch().await?` 复现 E0277，见[派发记录](../06-04/lr-04-queue-dispatch.md#借用任务的派发时机与事务边界)。

迁移范围为 `db::transaction` 和 `db::transaction_with_attempts` 及其 `database` 同名入口。回调及外层结果采用 `openrust::Result<T>`，显式返回数据库错误时用 `.into()`，分支判断使用 `downcast_ref::<DatabaseError>()`。迁移模板查询、缓存锁和队列消费者。保留底层连接及手动事务的 DatabaseResult 签名，复用相同的保存点、回滚和提交路径。只有直接的数据库并发错误允许重试，已提交的回调错误及应用错误不得触发重放。数据结构不变。

### Windows x64 默认事务消费者

前批 `b81deef77` 已推送 `origin/main` 并回读一致。复用同一隔离源码与锁文件，SHA-256 `e119aa14cdd4361a004da2f48b11dca1239fbd91a36ea76d3d4d25b2d8659167`，同步本批源码并核对哈希。Windows x64 MSVC，Rust 1.99.0，开发和测试调试信息设为 0，所有命令经构建守卫执行。日志位于 `target/tmp/rel-win-flow-86f9/`。

- 独立消费代码 `async fn publish<J: openrust::queue::Job>(job: J) -> openrust::Result<()> { openrust::db::transaction(async |_| { job.dispatch().await?; Ok(()) }).await?; Ok(()) }` 通过 `rustc --edition=2024 --crate-type=lib --emit=metadata`，使用当前框架 rlib。修复前后分别见 `dispatch-probe.log` 和 `transaction-probe.log`。
- `cargo test --locked --offline -p openrust-framework --no-default-features --test database_query_template --test typed_queue_job` 定向执行 `sqlite_template_uses_bound_values_and_captures_the_default_connection`、`transaction_retries_stop_at_savepoints_and_successful_commits` 以及[派发账本](../06-04/lr-04-queue-dispatch.md#借用任务的派发时机与事务边界)十个队列用例，12 项通过。使用真实 SQLite 锁冲突取得 Busy 错误，断言默认事务第二次成功、提交后返回相同原因仅执行一次、零次尝试拒绝和嵌套保存点不重试。见 `transaction-v1.log`。
- MySQL 8.4.13、PostgreSQL 18.7 分别通过隔离夹具将连接传给 `TEST_TYPED_JOB_URL`，每个临时库以 `--exact` 运行 `typed_dispatch_only_publishes_surviving_savepoints_to_an_independent_worker`、`typed_queue_fake_preserves_models_and_transaction_boundary` 或 `typed_batch_dispatches_callbacks_and_waits_for_commit`，每库 3 项均通过。三库真实派发中的未知连接保留 QueueError 类型和连接名，同步写入与待派发任务均回滚。已提交的同步写入在提交后任务失败时只保留一条，三次尝试额度未引起重放。见 `dispatch-{mysql,postgres}-tx.log`。

- 使用同一 `database_query_template` 二进制，MySQL 通过 `mysql_template_preserves_binary_and_unsigned_bindings`、`mysql_sql_models_save_on_the_query_connection`，PostgreSQL 通过 `postgres_template_numbering_retains_native_arrays_and_joins_transactions`、`postgres_sql_models_read_and_return_with_their_connection`。分别显式传入 `TEST_TYPED_MYSQL_URL` 和 `TEST_TYPED_POSTGRES_URL` 并要求对应驱动可用。见 `dispatch-{mysql,postgres}-template.log`。
- 稳定版 1.100.0 的工作区 `cargo clippy --workspace --all-targets --locked -- -D warnings`、按 edition 分组的 `rustfmt --check`（41 个成员、863 个入口）和品牌检查通过。三语站点构建、4 个文档测试、各语言 118 个导航章节及 120 个 Markdown 文件通过，构建有分块体积提示。Edge 桌面和移动端 12 组通过，站点根和 `/docs/` 各通过 6828 个章节锚点。见 `transaction-{clippy-v1,fmt,brand}.log` 和 `{docs,browser,scope}-transaction.log`。

- 根应用以 Rust 1.99.0 执行 `cargo test --locked --offline -p openrust --features redis --test cache --no-run`，使用 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 和独占 Redis 8.12.0（INFO server 及 PING 正常），传入 `TEST_CACHE_MYSQL_URL`、`TEST_CACHE_POSTGRES_URL`、`TEST_FAILOVER_REDIS_URL` 和 `REQUIRE_TYPED_REFRESH=1`。`--exact typed_refresh_preserves_intervening_writes_and_recreated_values` 通过，覆盖三库 Artisan 迁移与重置、提交期间取消与锁归属、回滚、独立 Redis 及本地缓存刷新。测试容器已回收，见 `transaction-cache.log`、`transaction-cache-run.log`。以上仅为 Windows x64 当前源码的定向验收，不含最终发行制品及其他平台。

## 2026-12-18 三库分段写入和事务故障

补验 `database_sql` 8 项：三库保存点观察者与回调次序、SQLite／MySQL 查询前置钩子、PostgreSQL HTTP／Artisan 事务游标、MySQL 断线读写路由、在途查询重放边界、弃用游标及首次交付后的重放限制。`database_query_template::shutdown_tracks_retired_and_on_demand_connections` 另通过 SQLite 旧连接、按需连接、关闭取消、在途事务归还及重复关闭。

macOS arm64、Rust 1.100.0、SQLite、MySQL 8.4.13、PostgreSQL 18.7。`database_typed_eager` 11 项通过。声明式 `Model::upsert` 连续写入三个列集不同的行，回读默认值和显式值；通过 Schema Builder 删除末段才引用的列，确认失败后前两段的更新和插入都已回滚。`eloquent_relationships` 的 `related_upsert_on` 三库通过，含关系转发与唯一 ID。三库分别运行 `eloquent_scopes` 的 `model_scopes_query_replacement`，核对 `upsert_values` 时间戳与更新列优先级。不同 `eloquent_scopes` 用例共用固定表名，外部数据库须隔离。

`eloquent_write_variants` 对照 22 组结果，在三库复验事件、取消、回滚和冲突忽略。原断言只认通用 Driver 变体，现用 `is_unique_violation()` 核对实际唯一冲突，其他执行错误不算通过。

`database_query_template` 的 `transaction_retries_stop` 和 `database_sql` 11 项通过：SQLite 手动事务、取消、保存点、重连与事件，MySQL 锁等待、嵌套死锁、取消后连接退役、在途事务读写连接替换及回调，PostgreSQL 未知提交结果传播至保存点观察者、断线后重连且不重放事务。使用 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 隔离实例，`TEST_POSTGRES_RECONNECT_URL` 指向本轮 PostgreSQL。

LR-03 唯一生成迁移：按 7837d40d8 model/faker.rs:523-650 提供 unique() 和 model::Unique 的 12 个直接取值方法。原 unique(reset) 迁往 unique_with_reset(reset)，Result 和格式扩展能力不变，两套入口共用记录；不更改 JSON Schema 等同名 API。

LR-03：eloquent_factories 的两次 SQLite 模型创建已使用 Faker::seed，seeding、locale_bcp47、naming_data_contracts 的实例调用迁至 reseed；三语 factories 示例同步。已复验模型工厂与种子用例。 [工厂复验](#rel-v01-factory-cached-seed)

LR-03 种子迁移裁决（取代保留实例 seed 原名的旧安排）：7837d40d8 model/faker.rs:96-108、156 的 Faker::seed(u64) 设置应用工厂随机源，缺少应用上下文时 panic。实例方法迁往 reseed，保留 seed_factory 的 Result 入口；不清空唯一值历史。数据库 Seeder 的同名方法不变。

LR-03 对照 7837d40d8 model/faker.rs:550-670，默认唯一文本连续 10 次重复后从 2 开始编号，编号值也写入共享历史。显式 unique_with_retries 保留硬上限。tests/seeding.rs 新增 1024 个单词的固定种子重放与重试耗尽断言，已通过。 [工厂复验](#rel-v01-factory-cached-seed)

LR-03 Faker 文本迁移裁决：7837d40d8 model/faker.rs:196-225、592 要求 words/paragraphs 返回文本，sentence、paragraph、slug 无参。旧向量入口迁往 word_list、paragraph_list，旧参数入口迁往 sentence_in、paragraph_with_sentence_count、slug_with_word_count。动态命名格式及参数保留原义，UniqueFaker 保留可失败结果。

LR-03 声明式模型分段：对照 7837d40d8 model/write.rs:734-790，仓内 model_write.rs 的 __insert_rows、__upsert_rows 经 write_rows 进入 persistence.rs 的 write_declared_rows，按相邻记录键集合分段，单段直写，多段经 begin_transaction 和 finish_transaction 统一提交或回滚。与工厂 insert_models 的参数上限分块及模型查询 upsert_values 分开验收；此处仅源码核对，未验收。

LR-03：eloquent_scopes 的 Timed 查询补充 created_on 保留、updated_on 复制及显式覆盖用例。五处关系保留 upsert。尚未编译或运行。

LR-03 模型批次裁决修正：7837d40d8 execute.rs:677、741 是普通 Builder，模型批次经 model/write.rs:750 的 __upsert 按列分段。保留模型查询的 Vec<Attributes> upsert，表达式扩展单独命名 upsert_values，不修改关系入口。

LR-03：database_query_template 的外部 NoteBatch 仅实现 IntoRows，覆盖 insert、insert_or_ignore、upsert 的插入与更新混合批次、空批次和回读。尚未编译、运行。

LR-03 批次扩展迁移：7837d40d8 execute.rs:741 的 upsert 允许任意 IntoRows。原 IntoUpsertRows 的内置类型宏改为统一实现，类型化分支的推断标记从 K 改为 (K,)，避免与旧 Record 分支重叠。仓内没有显式指定该标记的消费者；直接使用 upsert 无需迁移。

LR-03 对照 7837d40d8 compile.rs:1411：插入目标去别名，冲突更新映射回原表，database_query_template 新增别名主键、冲突保留原值和回读。派生表聚合改用通用列遍历，包含条件、向量及搜索表达式。未实测。execute.rs:981 的 truncate 仅看表来源；本地 database_query_writes 明确拒绝别名和受限查询，暂保留保护，待核定。

LR-03：按 compile.rs:1346 处理限定目标列、空清单及非法列；database_query_template 新增事务内复制、通配符及 JSON 路径拒绝、同构建器冲突更新和回读用例。未编译运行。

LR-03 迁移裁决：7837d40d8 execute.rs:741、808 的 upsert 和 insert_using 借用目标构建器，insert_using 按值接收来源查询，保留原可变来源入口 insert_using_mut；Eloquent 原转发和跨库测试迁往该入口。

LR-03：类型化和回调式 update_or_insert 查重均指定写库。database_query_template 新增事务内覆盖同名字段、命中空赋值、更新两行及回读；未执行，读写分离及三库待验。

LR-03 条件写入迁移裁决：7837d40d8 execute.rs:879、expr.rs:2088 的 update_or_insert(&self, Values, Values) 返回 ()，查写库后更新所有匹配行；旧 Record 单行布尔入口改名 update_or_insert_untyped，保留回调入口 update_or_insert_with。两处布尔断言按旧语义迁移。

LR-03：SQLite/PostgreSQL 使用 RETURNING，MySQL/MariaDB 使用驱动生成 ID，SQL Server 沿用 scope_identity。database_query_template 增补事务内 BIGINT 主键 81 与 SQLite rowid 区分用例。chat 房间与消息生产调用已迁，未编译实测。

LR-03 主键迁移裁决：对照 7837d40d8 execute.rs:843、compile.rs:1334，Query Builder 的 insert_get_id(Values, column) 借用构建器并返回 i64。原单参数 Record 入口迁至 insert_get_id_untyped，保留 insert_get_id_for、Eloquent 和连接层签名。chat 两个写入入口迁入类型化路径，HTTP ID 保持字符串。

LR-03：insert、insert_or_ignore 和 upsert 共用 Values 行转换及 SQL 编译，database_query_template 事务消费者覆盖空批次、缺列、不同列顺序、重复键及回读；未运行。

LR-03 插入迁移：7837d40d8 execute.rs:695、762、1289 的 IntoRows 接受 Values、数组和向量，insert/insert_or_ignore 借用查询并返回 u64。既有 Eloquent、迁移及扩展的借用 Record 切片保留 insert 的布尔契约及二进制列处理。

LR-03：write_snapshot 复用事务视图，UpdateAssignments 区分 Record 与有序 Values，迁移 database_sql、database_query_writes 的增减调用。database_query_template 已补连续写入、空赋值、受限 truncate 和事务回滚后延迟删除用例；未编译运行，带联结及分页的扩展写入语义仍需单独核对。

LR-03 写入迁移裁决：按 7837d40d8 execute.rs:981、1363-1393 借用构建器执行 update、increment/decrement、delete、truncate。双参数增减接收 IntoExpr，旧三参数更新附加列迁往 increment_with/decrement_with；不改变 Eloquent、缓存同名入口。保留 Record 写入，接入 Values，空赋值拒绝；保留扩展 update_values 的空集零行约定。

LR-03 后续迁移裁决（取代前批保留 Eloquent 原名的安排）：7837d40d8 execute.rs:371-442、1105 的 Builder<M> 对模型也使用借用式 Option 聚合，distinct 包含模型表列。Eloquent 的 min/max/sum/avg 同步迁至类型化结果，旧 Value 接口加 _untyped，保留 average 和自定义 aggregate。已定位 eloquent_scopes 消费者，待集中验收。

LR-03 对照 7837d40d8 execute.rs:1169：db::union/union_all 聚合展开分支通配符，首分支输出去重；无外层联结时按位置重映射聚合、投影与排序。database_query_template 已补首分支 record_key、后续 b.id 的直接和限行求和用例，尚未执行。

LR-03 对照 7837d40d8 db/builder/execute.rs:1105、1234 和 compile.rs:653：聚合保留事务和分页行集，拒绝单值读取分组结果，avg 按驱动转换浮点。派生表复用分页探测展开联结通配符，处理同名列、别名和算术表达式。database_query_template 新增事务内复用、分页、双表同名列、空集和分组拒绝用例。未编译运行；联合查询重名投影与三库行为待核。

LR-03 聚合迁移裁决：按 7837d40d8 db/builder/execute.rs:371-442 的借用式 Option 聚合，原 Query Builder 的 Value 入口迁至 min_untyped、max_untyped、sum_untyped 和 avg_untyped。保留 Eloquent 旧接口以及自定义 aggregate，迁移仓库旧消费者。

续接事务读取：chunk、chunk_by_id、lazy_by_id、paginate、simple_paginate 与 cursor_paginate 已保留事务视图，含计数与列探测。database_query_template 已加入事务内两条未提交记录的分块、分页断言，未运行。

对照 7837d40d8 db/builder/execute.rs：事务绑定的 get/first/sole/find/cursor/value/pluck 从原事务捕获查询视图，不再调用拒绝事务的 clone_connection_query。database_query_template 覆盖未提交行、游标释放和回滚后的延迟读取。分块、分页仍需接入；尚未编译或运行。

7837d40d8 db/builder/execute.rs:343：exists 与 doesnt_exist 借用查询，普通查询与计数共用事务快照逻辑，Eloquent 从副本应用作用域。清理只读副本的排序和绑定，不影响更新路径，保留分组限额及行锁排序。database_query_template 已补事务内连续检查、计数、SQL 和绑定比较与读取；尚未编译或实测。

手动事务 scope 接入迁移执行器，after_commit 接入 Db 门面；database_query_template 补作用域内普通查询、回滚丢弃和事务关闭后拒绝登记断言。旧装箱回调迁至 scope_boxed、after_commit_boxed，尚未编译或运行。

LR-03 手动事务迁移裁决：7837d40d8 db/neutral/transaction.rs:100、113 使用 AsyncFnOnce 作用域和异步 after_commit。旧式装箱作用域改名 scope_boxed，需同步登记回调的队列、事件等调用改用 after_commit_boxed；无参任务构造器 after_commit() 不变。

连接单参数事务已接入 run_once；迁移既有装箱调用并保留原尝试次数。SQLite schema_state::dump、ActivityRepository::insert_buffered 与 activitylog 示例使用 async move 闭包，database_query_template 覆盖动态连接替换和事务回滚。待构建及实际入口验收。

LR-03 连接事务迁移裁决：7837d40d8 db/neutral.rs:273 的 Connection::transaction 接收一个 AsyncFnOnce，不要求 Clone。Rust 不支持按参数个数重载，旧 Connection::transaction(callback, attempts) 迁为 transaction_boxed(callback, attempts)，保留 FnMut、Send 与重试次数。同步迁移框架、扩展、示例、文档与测试。Db 门面、TransactionalService 和 Transaction 保存点方法保持原签名。

7837d40d8 db/backend.rs 与 db/transaction.rs:120：重试判定按当前驱动隔离，将开启失败计入尝试，保留嵌套一次和提交后错误不重试。Windows 补验 SQLite 开始失败、保存点和提交后错误，MySQL 与 PostgreSQL 复验异驱动错误隔离。各库实际并发冲突也已通过。 [三库证据](#rel-v01-module-transaction-retries)

对照 7837d40d8 db/literal.rs 与 tests/database_queries.rs，新增 db::Literal、Connection::escape，复用查询方言并扩展 SQL Server Unicode 文本和字节。Schema 二进制默认值接入同一渲染器；database_query_template.rs 已增加文本、二进制、负数、NULL 及非法输入断言。三库与实际 Schema 建表尚待验收。

### SQL 字面量与二进制默认值 {#schema-blob-default}

从 `9b5a43670` 接续，隔离源码在 `fa485da85` 的生产基线上叠加本批变更。固定 Laravel Rust v0.3.0 的 `Connection::escape` 按方言分别处理 Unicode 文本和二进制值。MySQL 8.4.13 实机以旧语句 `DEFAULT X'00275cff'` 创建 BLOB 列时报告 1101，括号内的同一字面量作为默认值表达式可建表、插入并读回 `00275CFF`。MariaDB 11.8.10 的同一隔离探针验证字面量形式。Schema 现仅对 MySQL 的 BLOB 写入表达式形式。官方 MySQL 从 8.0.13 支持这一写法，三语迁移章节记录 5.7 的可用路径。 [固定字面量入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/literal.rs) · [MySQL 8.0.13 发布说明](https://dev.mysql.com/doc/relnotes/mysql/8.0/en/news-8-0-13.html) · [MySQL 8.4 默认值语法](https://dev.mysql.com/doc/refman/8.4/en/data-type-defaults.html)

Rust 1.99.0 在 Docker Desktop Linux x86_64 用 `cargo test --locked --release --config profile.release.package.openrust-framework.opt-level=1 -p openrust-framework --features redis,s3 --test database_query_template` 构建专项制品并发现 22 项。SQLite、MySQL 8.4.13、PostgreSQL 18.7、MariaDB 11.8.10 均通过实际 Schema 建表、增加 BLOB 列、已有与新增行的默认值逐字节读回。SQLite、MySQL 和 PostgreSQL 分别复验既有查询消费者，覆盖 Unicode、引号、二进制、负值、NULL、NUL 拒绝与非有限值拒绝，共七项定向通过。Windows x64 严格 Clippy、Rust 格式、三语构建及新章节在双前缀的 12 项桌面和移动浏览器检查通过。日志位于 `target/tmp/artisan-db-sqlsrv/schema-blob-default/`。

7837d40d8 db/neutral.rs:216、db/connection.rs:444：Connection 增加 configuration、driver_name、server_version 和 close。克隆共享关闭状态，取消等待不重新借出，disconnect 允许重建但不撤销管理器关闭。use_write_connection_when_reading 返回 &Self。三库的版本查询、配置快照和 SQLite 连接关闭与重连已有实测证据。见[最低工具链账本](../rel-v01-msrv.md)。

PostgreSQL 分批读取：ordinary_cursor_observes_first_response_and_resumes_listeners 在第 1001 行触发除零并断言应用 SQL、调用行及一次通知。待以 TEST_DATABASE_PRECISION_URL 实测。

7837d40d8 db/query.rs:911：普通游标最终驱动失败、事务流以及 PostgreSQL DECLARE/FETCH/CLOSE 失败保留应用查询上下文。事务逐次计入执行耗时，排除调用方处理行的时间。database_typed_cursor_observation.rs 已补缺表首次失败与 SQLite 连接/事务首行后溢出断言，尚未运行；PostgreSQL 后续批次错误待验。

普通 SQL 在连接重试结束及事务驱动执行失败处附加 QueryError，保留 driver source；非驱动错误不改变变体。SQL Server 走 select 与事务 statement，非类型化 query()。sql_server.rs 已补绑定隐藏与错误码 51017 的事务诊断断言。尚未编译、实测。

LR-03 诊断字段迁移：对照 7837d40d8 db/diagnostics.rs 的 QueryInfo、Binding、QueryError，driver 从配置名字符串改用 db::Driver；依赖原值的调用方改读 driver.as_str()，保留 Connection::get_driver_name。SQL Server 驱动错误补 query 字段，外部模式匹配使用 ..。迁移 database_sql 和 database_typed_cursor_observation。

对照 7837d40d8 db/transaction.rs:842，显式事务和保存点成功操作在释放会话锁后通知，SQLx 按物理层级取 ANSI SQL，原生驱动返回控制语句；MySQL 嵌套回滚与释放合并为一次，SQL Server 无 SQL 的嵌套提交不通知。database_query_template 的 exercise_query_contract 已补三库顺序、层级与失败过滤断言，待编译和行为验收。

事务前置钩子迁移：按同版 db/diagnostics.rs 的管理器、连接两级 Fn(&str, usize) 契约，Connection 原异步方法改为 before_starting_transaction_with_context，Db 门面签名不变。迁移 database_sql 与 pipeline_transactions。

LR-03 查询监听迁移裁决：7837d40d8 db/diagnostics.rs:191、224、246 与 db.rs:1039 约定成功后以 QueryInfo 同步通知管理器及连接。既有 Connection::listen(Arc<dyn Listener>) 注册应用级 QueryExecuted，语义和签名均不同，迁至 listen_event；保留 Db::listen 事件门面，迁移时长处理器、数据库和队列消费者。db::listen、DatabaseManager::listen 与 Connection::listen 不依赖事件分发器。待验回调顺序、绑定隐私、游标首次响应、事务控制语句、失败与隔离。

### LR-03 事务控制与应用查询位置 {#transaction-control-query-diagnostics}

从 `827ae2d227818033bc88511db13829edcb3bc7e5` 接续，隔离源码采用 `fa485da85` 的生产基线并叠加本批改动。固定 Laravel Rust v0.3.0 的诊断契约在成功执行事务控制语句后向管理器和连接通知 `QueryInfo`。OpenRust 的 `Db::listen` 另保留 `QueryExecuted` 事件入口。 [固定诊断入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/diagnostics.rs) · [固定事务控制](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/transaction.rs)

SQLite 基线复现 `Transaction::insert` 的查询位置落在框架转发代码。连接及事务的 `insert`、`update`、`delete` 和 `scalar` 现于捕获调用者的位置创建底层 Future，保留应用文件及行号。失败的驱动执行诊断保留同一应用位置，且不会产生成功事件。新增事务消费者验证两级前置钩子的执行顺序、两级拒绝、控制语句及操作层级、普通绑定值隐藏，以及其他连接只触发管理器监听。真实数据库最终只保存已释放保存点中的数据。

在 Windows x64 的 Docker Desktop／WSL2 中，用 Rust 1.99.0 构建并执行 `cargo test --locked --release -p openrust-framework --features redis,s3 --test database_typed_cursor_observation` 对应目标。同一测试制品在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 三次运行各报告 11 项通过，驱动专属用例经各自隔离连接执行。Telescope `watchers` 目标发现 35 项。本批新增 HTTP 别名来源和已有事务助手回退两项在三库各通过，实际仓储核对八条别名 SQL 的文件及调用行。Windows x64 严格 Clippy、Rust 格式和三语文档构建通过，更新章节在 `/` 与 `/docs/` 的三语桌面／移动共 12 项浏览器检查通过。过程日志位于 `target/tmp/artisan-db-sqlsrv/transaction-diagnostics/`。

### Db 门面的延迟查询来源 {#db-facade-query-callers}

从 `9b5a43670` 接续。以 `fa485da85` 的隔离源码叠加连接别名、MySQL BLOB 与本批生产变更。`Db` 在轮询时通过当前作用域解析默认连接。SQLite 基线复现驱动错误的查询位置指向 `database/facade.rs`。先前门面将应用位置放在外层，连接转发把框架内部位置放在最近一层。门面现在除去紧随该入口的连接转发位置，让实际诊断读取应用来源。监听器启动的新查询、事务回调及游标继续使用自己的位置。

Rust 1.99.0 在 Docker Desktop Linux x86_64 使用 `cargo test --locked --release --config profile.release.package.openrust-framework.opt-level=1 -p openrust-framework -p openrust-telescope --features openrust-framework/redis,openrust-framework/s3 --test database_typed_cursor_observation --test watchers` 对应目标。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的框架套件各报告 12 项通过。新增消费者在命名连接作用域外创建 Future，再在作用域内逆序执行，核对同步监听和 `QueryExecuted` 的应用文件及行号、驱动错误和成功通知数量。MySQL 另通过真实预备语句的多结果集入口。Telescope 的实际 HTTP 与仓储在三库各复验查询别名、事务回退和最近应用来源三项。Windows x64 严格 Clippy、格式与三语文档构建通过，更新章节的 12 项浏览器检查通过。日志位于 `target/tmp/artisan-db-sqlsrv/facade-callers/`。

7837d40d8 db.rs:1065：补 db::using_connection，复用管理器作用域并透传 F::Output，保留 Db 门面的 DatabaseResult 接口。待验证嵌套切换、取消恢复、普通返回值和模型查询。

对照 7837d40d8 的 foundation/console.rs 中 close_database、finish：Application::start 在普通或预渲染 HTTP 与伴随 runner 全部返回后、run_terminal 在 terminate 后进入 finish_runtime。按首次关闭时间计算剩余预算，仅取根容器 Ready 管理器并同步停止借出，再限时等待。HTTP、伴随服务、终端前置失败与借出事务超时已实测。关闭 tick 写库、嵌套命令及预渲染组合按各自入口继续验收。 [关停证据](#rel-v01-database-runtime-shutdown)

具名连接接口已接入管理器。database_query_template 新增并发分支、嵌套缺失连接恢复、直接名称与默认名称断言，尚未执行。

LR-03 具名连接签名影响：对照 7837d40d8 的 db.rs 和 tests/database_management.rs，管理器 connection、purge、disconnect 将同时接收 &str 与 Option<&str>。泛型参数不再对 Some(&String) 做隐式解引用，迁移 Fortify、Passport、关系、播种、并行测试库和 SQL 用例到显式切片。保留 ConnectionResolverInterface、Db 门面原签名。

对照 7837d40d8 的 db.rs 和 tests/database_management.rs，purge 保留事务身份及后续句柄的读写路由状态。三库补验事务内重新解析、旧池继续可用、新池隔离和独立关闭。 [三库证据](#rel-v01-connection-purge-and-shutdown)

对照 7837d40d8 的 db.rs、tests/database_management.rs，新增 DatabaseManager::configuration(name)，读取副本不建池。配置仓库的驱动专用参数由 Source::Configured 保存，运行时注册的 ConnectionConfig 延迟至连接解析时转换。迁移器内部配置仓库入口改名 repository。三库已验配置副本、驱动设置和迁移器读取。 [三库证据](#rel-v01-cross-driver-connection-replacement)

对照 7837d40d8 的 db/pools.rs 与 tests/database_management.rs，DatabaseManager::shutdown 在调用时关闭连接池，等待时回收在用连接，登记按需、已替换及重建的连接池。SQLite、MySQL、PostgreSQL 已补验取消、归还及再次等待。 [三库证据](#rel-v01-connection-purge-and-shutdown)

对照 7837d40d8 的 db.rs、tests/database.rs，add_connection/remove_connection 使用管理器内的覆盖表，注册变更淘汰角色缓存，构建后核对版本。事务作用域以单独身份匹配，替换保留、移除重建隔离。三库已验并发替换、跨驱动事务、读写角色和旧池关闭。 [三库证据](#rel-v01-cross-driver-connection-replacement)

对照 7837d40d8 的 db.rs 和 tests/database.rs，db::manager() 从当前应用容器取得管理器，connection_names 按配置排序，connect 使用配置快照构建独立连接。三库核对按需连接互相隔离，以及运行时注册、替换、移除和关停。 [连接账本](#rel-v01-cross-driver-connection-replacement)

对照 7837d40d8 的 model/faker.rs，boolean 接受 u8 百分比并限制到 100，保留 Option<i64> 及默认 50%。tests/seeding.rs 增加直接百分比、上界及两种入参共用唯一值历史断言。已通过。 [工厂复验](#rel-v01-factory-cached-seed)

Faker 的 uuid、uuid3、ulid 已接入类型化、唯一值和具名格式化器。tests/seeding.rs 保留文件名 v3 检查并区分普通 v4，eloquent_factories 增加 HTTP 时间戳和种子重放断言。已通过。 [工厂复验](#rel-v01-factory-cached-seed)

LR-03 标识符迁移影响：7837d40d8 的 model/faker.rs 要求 uuid() 使用 v4，ulid() 使用应用时钟。原 tests/seeding.rs 断言 uuid() 为 v3，文件名、UuidExtension::uuid3 和具名格式化器也调用旧入口。保留 v3 为 uuid3() 并明确迁移文件与扩展，普通 uuid()、唯一值和具名 uuid 改用 v4。种子生成序列会改变，既有数据无需转换。

固定版工厂随机源已由 `Faker::seed` 对齐。实例方法改为 `reseed`，另支持 `Faker::seed_factory` 返回错误。实测应用测试名默认种子、已缓存的生成器和显式设种优先级。 [工厂复验](#rel-v01-factory-cached-seed)

对照 7837d40d8 的 model/faker.rs 与 tests/model_factories.rs，唯一整数最多随机尝试十次后扫描剩余范围，定长编码最多抽取千次。保留 unique(reset) 和耗尽返回错误的本地契约。eloquent_factories 补重叠区间、重置及定长断言，已通过。 [工厂复验](#rel-v01-factory-cached-seed)

对照 7837d40d8 的 model/faker.rs 与 tests/model_factories.rs，新增 FakeInteger 和 Faker::number、decimal、float、pick、alphanumeric、postal_code。复用现有种子随机源和地区邮编格式。eloquent_factories 增补 HTTP、重放和失败断言，尚未执行。

对照 7837d40d8 的 db/builder.rs、builder/compile.rs 与 tests/database_query_builder.rs，表与模型查询新增 skip_locked/no_wait，默认更新锁。MySQL 与 MariaDB 分开编译非阻塞共享锁，SQLite 省略行锁，SQL Server 使用表提示。database_query_writes 新增双事务竞争，database_query_template 新增 SQLite 省略和联合结果拒绝断言。未运行。

对照 7837d40d8 的 db/builder/compile.rs 与 execute.rs，新增 db::Sql::text/bindings，通过 to_sql_with_bindings 单次编译并复用驱动占位符转换。原 to_sql 的 String 签名涉及模型构建器及 database_query、database_query_writes 等现有消费者，暂不替换，签名差异未闭合。belongs_to_many 的约束比较已改读同一次编译的 SQL 和参数。database_query_template 增补三库占位符、绑定顺序和调试输出断言，未运行。

对照 7837d40d8 的 db/builder/expr.rs 和 tests/database_query_builder.rs，新增 Direction 解析和 order(direction)，声明模型列保留可空标志。Windows 实际 HTTP 已补验三库的排序与非法方向。 [三库证据](#rel-v01-provider-lists-and-savepoints)

对照 7837d40d8 的 db/builder.rs 和 tests/database_query_builder.rs，新增模块级 table、union、union_all 及列、表达式和派生表入口。表查询通过失败来源、模型查询通过现有失败构建器保留构造错误。Db 门面仍返回 Result。模块级联合、作用域与空输入已在三库实测。 [三库证据](#rel-v01-union-and-json-parameters)

对照 7837d40d8 的 db.rs、db/neutral.rs、db/transaction.rs，新增模块级 default_connection、connection、transaction、transaction_with_attempts、after_commit。Driver 扩展 SqlServer，原配置名不变。沿用已有嵌套层不重试约定，保留原装箱闭包入口。模块级异步事务、实际并发重试、具名连接及提交回调已在三库补验。 [三库证据](#rel-v01-module-transaction-retries)

对照 7837d40d8 的 db/neutral/transaction.rs、docs/database.md 和 tests/database.rs，补入 db::begin 与借用保存点入口。沿用 query_view 的父层下限、会话回滚及回调管理，保留原 begin_transaction、transaction_level 和 roll_back 调用。三级提交、父层回滚和丢弃后读取已在三库补验。 [三库证据](#rel-v01-provider-lists-and-savepoints)

对照 7837d40d8 的 db/neutral/row.rs 中 whole 与 __decode_enum，Row::try_get 仅对精确小数列按 i64 检查整数值，再检查目标范围。Enum 使用本仓 PostgreSQL 文本列规则，Newtype 转发内部解码选项和 SQLite 专用解码。database_scalar_derives 增补 SUM、溢出、小数和文本拒绝用例，尚未编译或运行。

Value::json、Json<T>、集合和派生类型共用 RawJson::encode。参数 Debug 隐藏错误原文，类型化绑定保留 serde_json 错误来源和原始 Display，已在三库验证。Eloquent 整数列表通过 deferred_raw 报错，批量查找在去重前拒绝失败值，字符串主键保留失败值交给驱动。Eloquent 主键和失败写入使用独立待办。 [三库证据](#rel-v01-union-and-json-parameters)

对照 7837d40d8 db/neutral/value.rs 新增 db::Value::json，沿用 RawJson 并新增隐藏 InvalidJson 分支传递序列化失败。位置绑定的字节数组解码、非法键写入、事务后续写入和模型键已实测三库。原生驱动以外的组合分别跟踪。 [三库证据](#rel-v01-invalid-json-keys)

对照 7837d40d8 db/neutral/temporal.rs guard_postgres。二进制日期及时间戳按 2000 年纪元检查加法范围，TIME 限于一天内，保留微秒。原生 PostgreSQL 混合列及旧驱动选项拒绝均已实测。 [日期时间证据](#rel-v01-native-temporal-boundaries)

对照 7837d40d8 db/neutral/temporal.rs 的 mysql_time 及原 SQLx MySqlTime。原生二进制日期全零映射 NULL，其他日期校验日历合法性。TIME 保留带符号总小时，省略小时前导零和微秒尾零。MySQL、MariaDB 已实测。 [日期时间证据](#rel-v01-native-temporal-boundaries)

对照 7837d40d8 db/neutral/temporal.rs 的 SQLite Parser。Row::try_get 经 QueryDecode::decode_sqlite_value 解码 Jiff 日期、时间、当地日期时间与时间戳，后两者接受 Unix 秒整数和儒略日实数。原生 SQLite 已实测。 [日期时间证据](#rel-v01-native-temporal-boundaries)

对照 7837d40d8 db/neutral/temporal.rs，SQLite 类型化 SQL 的时间、日期时间和瞬时值在绑定前统一文本格式。瞬时值改为 UTC +00:00，按 0/3/6/9 位输出小数。原生 SQLite 已实测非零偏移跨日、毫秒截断及类型化读回。 [日期时间证据](#rel-v01-native-temporal-boundaries)

对照 7837d40d8 db/neutral/value.rs PgVector。PostgreSQL 原生类型化 SQL 使用大端维度、保留位及 f32 字节，按查询用同一连接的无名描述解析 vector OID，再进入缓存键、游标或列描述。真实 pgvector 已通过 OID、NULL、缓存、游标和搜索路径复验。 [四库向量证据](#rel-v01-native-vector-bindings)

对照 7837d40d8 db/neutral/value.rs，Query::bind_parameter 的 NativePositional 分支在通用文本转换前处理 Vector。MariaDB 小端 f32 编码、分量校验及 NULL 已实库往返，普通 MySQL 与 SQLite 已复验绑定拒绝。 [四库向量证据](#rel-v01-native-vector-bindings)

## LR-03 混合搜索排名窗口

对照 7837d40d8 的 crates/search/src/search/query.rs:394，SearchBuilder 混合模式直接解码融合键，get/first 按限制回表，分页按排名切片，简单分页多读一条；本地 paginate_with 复用选列规则和分页校验。已在两种向量数据库核对排序、查询次数、作用域、空页、溢出和自定义总数。[排名窗口实测](#rel-v01-search-hybrid-windows)

## LR-05 Socialite 提供商查询绑定

对照 7837d40d8 src/auth/social/mod.rs:168。补齐双重借用的 Provider 到数据库 Value 的转换，供 IntoList 和 ValueOperand 使用。三库查询及自定义提供商名称已实测。 [三库证据](#rel-v01-provider-lists-and-savepoints)

## LR-05 Pennant 冲突值修复 {#pennant-concurrent-value-repair}

早期实现对照 7837d40d8 feature/src/feature/check.rs:263。首次解析遇唯一键冲突时读取原始记录，类型化入口保留有效值并修复无效 JSON 或类型不符的记录，旧门面继续报解码错误。数组、数据库及自定义驱动路径增加失效值告警。数据库竞争边界见下列复验。

2026-12-26 从 `4ea23ce02` 接续。固定 Laravel Rust v0.3.0 在首次插入冲突时采用已存的有效值。OpenRust 的数据库驱动遇到需要修复的记录时仍用无条件覆盖写回。SQLite 上，解析期间另一请求把无效 JSON `TRUE` 更新为有效的 `true`，旧实现返回 `false` 并覆盖该写入。现在使用写连接读取当前记录。写回按原始文本精确匹配，竞争失败时重新读取，采用并发写入的有效值。已有事务中的当前读使用写锁，写回保留创建时间。旧门面仍对无效 JSON 返回解码错误。注册的自定义 `FeatureStore` 继续使用固定版的 `add`／`set` 契约。 [固定 Rust 解析](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/feature/src/feature/check.rs#L257-L293)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-pennant --test features --test typed_middleware`，SQLite 通过 17 个特性测试和 6 个 HTTP 中间件测试。用三库隔离夹具运行 `cargo +1.99.0 test --locked --offline -p openrust-pennant --test features typed_database_repair -- --test-threads=1`，MySQL 8.4.13 与 PostgreSQL 18.7 各通过 2 项。实际应用消费者覆盖损坏 JSON、丰富值类型变更、首次写入冲突、单项和批量读取、旧门面报错、大小写不同的原文，以及复查后才发生的并发写入。两套带标签的临时数据库夹具已回收。

类型变化用例使用 `Option<u64>`，因为布尔特性依照现有规则将合法且不等于 `false` 的 JSON 视为启用。控制并发的特性使用独立作用域，普通路由和批量读取继续使用原测试夹具。

Pennant 库、`features` 和 `typed_middleware` 的严格 Clippy、全仓 879 个 Cargo 目标格式、三语正文和差异空白检查通过。发布组合与 SQL Server 留在集中验收范围。

### LR-03 搜索驱动参数迁移

上游 `tests/search_engines.rs` 的自定义引擎用例以一份 Search 设置原生参数和索引前缀。当前骨架的 with_config 是 JSON 加载器，采用 Registrar 的 `services.search().configure(search)` 整体替换 search 配置，工厂仅在首次使用时解析。HTTP 写入从 discard 切到类型化驱动，队列消费者读取 JSON 参数。 [当前消费者复验](#search-runtime-cached-consumers)

固定框架 `7837d40d8` 的 `crates/search/src/search/{config,engine}.rs` 通过 `DriverSettings` 保留原始参数类型，工厂借用 `settings::<T>()?`。本地原接口按 JSON 取所有权，迁至 `json_settings`；涉及根配置加载、三种内置客户端、search_write_sync 及三语教程。配置转换改为返回 Result，拒绝静默丢失进程内配置；Provider 逐应用注册类型化配置。

#### 搜索应用隔离与配置缓存读回 {#search-runtime-cached-consumers}

从冻结候选 `fa485da85` 接续。WSL2 以 Rust 1.99.0、`redis,s3` 和锁定依赖构建 `search_write_sync`、`workflow_config`、`queue_boot`。基础候选通过 22 项，追加隔离消费者后全部 23 项通过。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 通过实际 TCP HTTP 搜索写入、查询、失败与事务回滚、驱动延迟初始化、原始参数借用、错类型拒绝、独立 Artisan Worker 以及索引命令。工作流 8 项，队列启动 6 项，覆盖最终 `booted` 设置、错误类别和命令启动拒绝。

新增消费者从应用配置仓储取出搜索 JSON，按实际缓存布局写入第二个应用的隔离根。第二个应用启动时从缓存恢复驱动、前缀和参数，原配置加载回调未运行。两个应用分别在首个 HTTP 请求初始化同名驱动，记录互相隔离。显式重注册在初始化后被拒绝，两侧原查询均可继续执行。本项直接验证应用的缓存读取与运行时注册，完整 `config:cache` 命令沿用候选二进制回归。Windows x64 对同一源文件通过 `cargo clippy --locked --offline -p openrust-framework --features redis,s3 --test search_write_sync -- -D warnings`，格式及差异空白检查通过。原始记录为 `target/tmp/artisan-db-sqlsrv/search-startup-latest/` 的 `linux-tests-{frozen,current}.log` 和 `windows-clippy.log`。

### LR-03 搜索同步去重保留期

关联 LR-04：对照固定框架 `queue/debounce.rs` 的 `get::<JobId>`，通用 Worker 与搜索同步按 UUID 值比较。搜索记录还要求正保留期。损坏记录告警并忽略；缓存读取故障时通用任务继续，搜索同步仍传播错误供重试。派发失败时通用任务清理自身标记的错误不再静默丢弃。[Worker 缓存故障与 UUID 验收](#rel-v01-search-debounce-retention)

对照 7837d40d8 crates/queue/src/queue/debounce.rs 与 crates/search/src/search/sync.rs，搜索与通用队列共用保留期计算，Worker 开始执行只清除等待起点。替换任务不缩短既有保留期，派发失败恢复原记录。[长窗口与失败恢复实测](#rel-v01-search-debounce-retention)

### LR-03 Redis 命名连接

开发中，未验收。对照固定框架 7837d40d8 的 `crates/core/src/config/redis.rs` 与 `crates/redis/src/redis.rs`，新增类型化单机和集群配置、凭据脱敏、URL 选库及显式覆盖、默认连接选择、运行时替换和移除。沿用本地 Environment 与 Result 接口，转换为 database.redis 结构。骨架仍按 context.md 保留缓存库回退，类型化默认库为 0 和 1。普通连接的默认建连超时由 5 秒改为 1 秒，响应仍为 5 秒。

对照固定框架 Redis connection.rs、subscription.rs 和队列 redis.rs，单机及集群阻塞传输沿用连接超时，由 Worker 控制 BLPOP 等待期限，集群重定向沿用原请求的响应超时策略。单机订阅将确认过程纳入建连时限，断线后恢复频道或模式订阅，重连窗口 30 秒。保留 next() 并实现 Stream。

待集中验收：配置缓存、HTTP 与 Artisan 读写、旧句柄与 purge、无效选库、超时、Unix 套接字、集群重定向、缓存与 Worker、阻塞等待长于命令超时、订阅重连及超时终止、三语示例。

对照固定版 redis.rs、connection.rs、pending.rs、message.rs，新增类型化 redis::connection 和 default_connection，复用 Facade 连接并保留既有二参数 command 与原生 Pipeline 接口。类型化连接实现 ConnectionLike、闭包管道与事务、独占连接、发布和消息流。待实际消费者验证参数编码、结果解码、错误传播、消息恢复和集群限制。

对照 commands.rs 补充默认连接的字符串、哈希、列表、集合、有序集合和多键操作，沿用 Facade 键前缀；原生命令仍按原样发送。启用 redis 1.8.0 的 script 功能，使用客户端 EVALSHA 和 NOSCRIPT 加载流程。待验证脚本首次加载、缓存命中、权限失败和多键前缀。

迁移裁决：固定版 commands.rs 的模块级 ttl 返回 IntegerReplyOrNoOp，原整数调用者可改用 Redis::ttl，Facade 和底层连接维持 i64。仓内 tests/cache_facade.rs 的 /redis-native-time 改为按枚举核对剩余秒数、永久键与缺失键，保留整数接口断言。set_ex 与 expire 接受 ToSingleRedisArg 并共享秒数换算。三语迁移说明已更新，实际 HTTP 待验。

### LR-03 类型化搜索配置

基点 `52f5bc8da`，本机开发验收见[亚秒窗口与重复导入](#rel-v01-search-subsecond-imports)。对照固定版 `7837d40d8` 的 crates/search/src/search/config.rs 和 tests/search_engines.rs，新增 config::search 的 Search、EngineConfig、内置引擎及自定义驱动设置。应用 config/search.rs 改用类型化加载，仅解析选定驱动。依照本仓数据库与工作流配置约定，from_env 返回 Result，自定义设置须可序列化。运行时 EngineDefinition 不在 Debug 输出设置。

搜索自动同步保留整数秒配置，亚秒窗口用 Duration 序列化；通过应用时钟记录首条更新，连续派发按剩余等待时间截断延迟。实际执行仍受驱动精度和 Worker 轮询限制。

对照固定框架 `crates/search/src/search/sync.rs` 的 `SyncRows::debounce_id`，手动同步与导入按带前缀索引、连接和有序主键列表去重，不等待静默窗口。事务内经 `Db::after_commit` 延后占位和派发。

配置解析、缓存重载、自定义驱动、搜索 Artisan 与 Worker、重复导入、事务回滚和亚秒边界见[本机复验](#rel-v01-search-subsecond-imports)。零等待、派发失败恢复和三语文档按各自证据核对。

## LR-03 查询作用域与读写路由

基于 OpenRust `4a3f535f21ced5bc4644a7b9acf7b88cc0215615` 接手续查。固定 Laravel Rust v0.1.3 的 `Builder` 提供 `scope`、`when`、`when_some` 和 `use_write_connection`。分别核对 `builder.rs` 的构造行为、`builder/execute.rs` 的执行路由，以及查询教程的条件子句和写库说明。`openrust-v0.x` 的 `6d1a8192` 未提供这组入口。 [上游 Builder](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L690-L755) · [上游执行路径](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs) · [上游教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#conditional-clauses)

| 公开入口 | OpenRust 对齐 |
| --- | --- |
| `Builder::scope` | 传入当前构建器调用一次闭包，可复用同一组条件。连接、事务及已有绑定沿用原构建器。 |
| `Builder::when` | 布尔值为真时调用闭包，为假时原样返回构建器。 |
| `Builder::when_some` | `Some` 时把值传给闭包，`None` 时原样返回构建器。 |
| `Builder::use_write_connection` | 复用已有写连接标志和 SELECT／游标执行路径，`use_write_pdo` 保留为兼容入口。事务通过本身的物理连接执行。 |

WSL2 Linux x86_64／Rust 1.95.0，用隔离 Git 归档、原 `Cargo.lock` 和构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query query_scopes_apply_selected_filters_and_keep_the_transaction -- --exact`。用 `QUERY_SCOPE_DRIVER` 和独立连接依次验证 SQLite 3.54.1、PostgreSQL 18.7、MySQL 8.4.13，三组均通过。核对未选中的闭包未执行、选中子句的绑定顺序、事务内未提交行和回滚后的持久状态。额外运行 `database_query` 测试目标作 SQLite 和方言编译回归，环境变量控制的其他外部库用例未执行数据库路径。

`cargo test --locked --offline -p openrust-framework --test database_sql db_facade_reads_sqlite_through_real_http_and_artisan -- --exact --nocapture` 通过，覆盖两个实际 TCP 应用、SQLite 主库／副本和独立 Artisan 子进程。首轮普通 `/database` 请求在执行到读写库断言前返回 500。为 HTTP 夹具补上 `app.locale=en` 后完整用例通过。首次失败保存在 `runtime.log`，复验见 `http-runtime.log`。

三语文档在 `cargo test --locked --offline -p openrust-framework --test query_clauses_docs` 的隔离应用中逐个运行原样示例，三项 SQLite 用例均通过。`npm --prefix docs run build`、Chrome 两个站点前缀下的 12 组通用检查及 6 组新片段检查通过。日志位于 `target/tmp/rel-v01-wsl/lr03-query-clauses/`。

WSL2 工作区 `cargo fmt --all --check`、定向 Rust 格式与 `git diff --check` 通过。全仓 Clippy 首轮在独占 ext4 验收镜像中耗尽空间，见 `workspace-clippy-first.log`。确认构建退出后将专用镜像从 20 GiB 增至 24 GiB，项目所在磁盘剩余约 42 GiB。复跑在根应用的集成测试目标再次因镜像空间终止。持 Cargo 锁清理本批 Clippy 的两个增量目录，镜像回收约 2.1 GiB。定向严格 Clippy 用 `CARGO_INCREMENTAL=0 cargo clippy -p openrust-framework --lib --test database_query --test database_sql --locked --offline -- -D warnings` 通过，见 `targeted-clippy.log`。全仓日志见 `image-growth.log`、`workspace-clippy.log` 和 `clippy-cache-cleanup.log`。

具名连接在现有代码通过 `Db::connection` 或 `DatabaseManager::connection` 明确选定，再用 `Connection::table` 绑定连接及查询语法。固定版 `Builder::connection(name)` 保存名称，执行时解析应用连接，缺失的名称在执行时报告错误。下一批须核对 `get_connection`／`get_grammar`、跨库子查询和事务绑定的现有调用约束，并覆盖具名连接未知名称和作用域隔离。聚合表达式及事务在任务间的作用域继续按 LR-03 核对。macOS 本机及 REL-V01 最终组合验收仍开放。 [上游具名连接用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1911-L1944)

## LR-03 聚合投影

从 `caf11e463` 接续。固定上游允许在一条 SELECT 中组合 `col` 的计数、去重计数、求和、平均值和极值，并在投影处显式指定结果别名。OpenRust 现有 `Builder::count/sum` 等方法立即执行单个聚合，已有 `select_expression` 可嵌入可信 SQL。新增结构化列仍接受现有 `select`、`add_select` 和模型入口。枚举匹配应用需增加 `Column::Computed` 分支，原有 `Identifier`、`Raw` 与立即执行入口继续可用。 [固定表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1087-L1145) · [固定聚合消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L977-L994)

`Column` 支持 `count`、`count_distinct`、`sum`、`avg`、`min`、`max` 与 `alias`。适配现有构建器的统一 `Column` 入参，`alias` 生成的列在 SELECT 投影之外会被 SQL 编译拒绝。编译投影时统一引用标识符、保留表前缀与绑定顺序。模型限定递归应用于表达式的列，`COUNT(*)` 保留星号。聚合投影返回数据库原始值。空结果的计数为零，求和为 SQL `NULL`。

WSL2 Linux x86_64／Rust 1.95.0 通过构建守卫，以固定 `Cargo.lock` 执行 `cargo test --locked --offline -p openrust-framework --test database_query --test database_sql --test eloquent_scopes --test aggregate_projection_docs --no-run`，随后运行选定消费者。SQLite 3.54.1、PostgreSQL 18.7 和 MySQL 8.4.13 均验证重复值、空值、限定列、特殊字符别名、原始操作数的绑定顺序及非法空别名。`database_query` 的默认 SQLite／方言编译回归、Eloquent 作用域消费者、实际 TCP 与独立 Artisan 通过。默认回归中依赖其他数据库变量的分支按既有条件跳过。

三语教程原样提取为 `aggregate_projection_docs` 测试，三个 SQLite 示例均通过。`npm --prefix docs run build`、Chrome 在 `/` 和 `/docs/` 的 6 组聚合锚点和 12 组通用检查通过。WSL2 工作区格式、定向格式及 `git diff --check` 通过。`CARGO_INCREMENTAL=0 cargo clippy -p openrust-framework --lib --test database_query --test database_sql --test eloquent_scopes --locked --offline -- -D warnings` 通过，见 `targeted-clippy.log`。

首次编译的借用错误已修复。第二轮原生镜像仅剩 34 MiB，Eloquent 链接中断。确认构建退出后将专用镜像从 24 GiB 扩至 26 GiB，项目所在磁盘剩余约 40 GiB。单任务重新链接后，测试矩阵和数据库退出均成功。证据目录 `target/tmp/rel-v01-wsl/lr03-aggregate-projections/`，包括 `runtime-first.log`、`runtime-link-retry.log`、`image-growth.log`、`runtime.log`、`docs-build.log` 和 `docs-browser.log`。

## LR-03 投影与排序的方言编译

从本地主分支 `master` 的 `6a069c954579adec14299a24cee44dcdea67163d` 接续。固定 Laravel Rust 将随机函数、别名和标量子查询保存为表达式，在语句编译时使用目标驱动生成 SQL。旧版 `6d1a8192` 未找到同类表达式组装。本地保留现有链式入口，在 `Column` 内复用已有结构化投影。 [固定表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs) · [固定 SQL 编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs)

- `query::random()` 进入查询构建器的 `order_by(column, direction)` 和结构化投影。`order_by` 接受 `Column` 及既有字符串入参，`in_random_order` 继续保留 MySQL／MariaDB 可选种子的行为。
- `select_expression`、`select_sub`、`order_by_sub` 和关系存在投影在生成最终 SQL 时引用别名与编译表达式。`get_columns` 对带别名的投影返回别名文本。带点或引号的别名按一个标识符引用。显式子查询连接仍检查原有来源限制和 MySQL 跨数据库规则。子查询的 SQL 编译错误由外层 `to_sql` 或执行入口返回，配置调用仍处理无效别名和连接来源错误。
- 本批使用已有连接解析方式。`Db::table` 的执行期连接解析、Eloquent 持有的连接与方言访问器、其他子查询形态和隐式事务仍作为后续依赖跟踪。

WSL2 Linux x86_64／Rust 1.95.0 用构建守卫和当前 `Cargo.lock` 执行 `cargo test --locked --offline -p openrust-framework --test database_query --test database_sql --test eloquent_scopes --no-run`，再运行对应消费者。新投影与排序用例在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 分别通过，覆盖随机函数、MySQL 种子、字面别名、子查询绑定顺序及回调仅一次。`database_query` 的 38 项默认回归、4 项 Eloquent 作用域、SQLite 的回环 HTTP 和独立 Artisan 通过。SQLite 的 `eloquent_relationships::relationship_keys_and_eager_loading_on_sqlite` 另验收关系存在投影、计数和延迟加载。默认回归中由其他数据库变量控制的分支沿用原有条件。

实际 MySQL 8.4.13 的 `database_query_writes::mysql_qualifies_subqueries_from_another_schema_without_executing_the_inner_connection` 通过。`select_sub` 保留内层库名及前缀，夹具同时验证用外层连接执行跨数据库查询和事务回滚。

三语排序示例与实际 HTTP／Artisan 消费者的代码一致。VitePress 构建、两种站点前缀的 6 项小节检查和 12 项桌面／移动浏览器检查通过。`cargo fmt --all --check`、`git diff --check` 和框架库、`database_query`、`database_sql`、`eloquent_scopes` 的定向严格 Clippy 通过。源文件、锁文件及三语站点输入已按字节核对，日志位于 `target/tmp/rel-v01-wsl/lr03-query-projection-compilation/`。macOS 本机及最终 REL-V01 组合仍待复验。

## LR-03 组合子查询的语句编译

从本地主分支 `master` 的 `6519e6333c7e3d901083bb386d6dfeed2522c911` 接续。固定 Laravel Rust 的派生表、联结、联合与子查询谓词保存 Select 结构，再由外层编译器生成 SQL。OpenRust 复用已有 `Subselect`，保留显式连接检查、MySQL 跨库限定、查询回调和绑定位次。旧版 `6d1a8192` 的 `DeferredChild` 借用共享构造器且另存绑定计划。本批沿用固定 Rust 的持有语句方式，复用前序已核对的旧版连接校验规则。 [固定分支编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs) · [固定子查询结构](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs)

- `from_sub`、联结子查询及 `union`／`union_all` 保存语句结构。`from` 和 `from_raw` 替换来源时仍保留原有绑定，手动覆盖及后续绑定依现有类别规则生效。LATERAL 的构建时方言检查保留，SQL 关键字在编译时生成。
- 基础查询器和 Eloquent 的 EXISTS、IN、列与标量子查询比较以及标量子查询与值比较共用结构化谓词。保留 OR、取反、NULL、SQL Server 的空值安全比较和原有全局作用域分组。内层 SQL 编译错误由查询预览或执行入口返回，连接来源错误仍在组装时返回。
- 具名关系过滤、变形计数和部分写入的 SQL 片段仍由内部表达式接口组装。执行期默认／具名连接、隐式事务和这些内部入口继续跟踪。

WSL2 Linux x86_64／Rust 1.95.0 用构建守卫和当前 `Cargo.lock` 构建 `database_query`、`database_sql` 和 `eloquent_scopes`。新组合用例在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 分别通过，覆盖 FROM 绑定替换、各子句绑定位次、实际结果、无效子查询列及 NULL 比较运算符。PostgreSQL 和 MySQL 的 Eloquent LATERAL，以及 MySQL 的 `straight_join_sub` 通过。默认 `database_query` 的 39 项、Eloquent 4 项、SQLite 回环 HTTP 和独立 Artisan 通过。默认回归中的其他外部数据库分支按原有条件运行。

`query_bindings` 两项通过，覆盖绑定分类、替换顺序、聚合、写入和分页。MySQL 8.4.13 的实际跨库用例通过，保留绑定顺序与库名限定，验证内层连接未被单独执行，并覆盖事务回滚和不同服务端的拒绝路径。

三语示例与真实 HTTP／Artisan 消费者一致。VitePress 构建及两种站点前缀下 6 项小节检查和 12 项桌面／移动浏览器检查通过。工作区 `cargo fmt --all --check`、`git diff --check` 和框架库及三个主要测试目标的定向严格 Clippy 通过。测试快照中的变更源码、锁文件及三语站点输入已逐字节核对，日志位于 `target/tmp/rel-v01-wsl/lr03-subquery-composition/`。macOS 本机和 REL-V01 最终组合仍待复验。

## LR-03 查询执行时解析连接

从 `0d8ad97e6ccbcbee69ea1012bc1e528951bd0ea8` 接续。固定 Laravel Rust 的 `Builder::On` 区分默认、具名与显式连接，执行与 SQL 预览解析当时的连接。OpenRust 保留 `Db::table` 的返回类型，创建查询时保存连接选择，开始读写、游标和分页时解析并在该次操作内固定连接。预览调用保留原构造器的选择。查询内部子查询可继承外层连接，显式选库的子查询沿用连接相容性和 MySQL 库名限定。旧版 `DeferredChild` 只覆盖子查询来源，连接选择按固定 Rust 接线。 [固定公开入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L199-L219) · [固定执行入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L1050-L1095)

- 基础构造器的 `get_connection`／`get_grammar` 改为返回可失败的拥有型值，应用 UserService、验证 PresenceVerifier 和模型消费者随之迁移。Eloquent 的 `from_query` 与 `set_query` 同时解析模型与底层查询依赖的连接。`Model::new_eloquent_builder` 接收已装配的模型构造器供定制。
- 显式事务仍使用原有借用连接。在事务查询上指定不同名称会返回连接错误。仍需按固定 Rust 另行实现隐式事务传播，并继续核对模型默认查询与具名关系内部实现。
- WSL2 Ubuntu 24.04 x86_64 使用项目最低 Rust／Cargo 1.95.0 和固定 `Cargo.lock`。守卫以 `cargo test --locked --offline -p openrust-framework --test database_query --test database_sql --test eloquent_scopes --test database_seeding --test query_bindings --no-run` 构建独立消费者。`deferred_queries_follow_the_application_and_explicit_connection` 分别在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测。主库、具名库和另一应用各有不同表前缀或数据。覆盖跨作用域重用、默认及具名解析、解析失败、子查询继承、游标、写入、分页与显式事务同名／异名分支。
- TCP HTTP 与独立 Artisan 通过 `db_facade_reads_sqlite_through_real_http_and_artisan`。Query Builder、Eloquent 作用域和绑定的测试目标通过，Query Builder 的外部数据库专项在这次目标执行中按环境跳过。三语数据库与 Eloquent 示例内容、站点构建、根路径和 `/docs` 的 18 项浏览器检查通过。验收记录在 `target/tmp/rel-v01-wsl/lr03-execution-connection/`，macOS 本机复验待执行。
- `cargo fmt --all --check` 和 `cargo clippy -p openrust-framework --lib --test database_query --test database_sql --test eloquent_scopes --test database_seeding --test query_bindings --locked --offline -- -D warnings` 通过。最终测试夹具的单文件 `rustfmt --check` 通过。
- `cargo check -p openrust --lib --test webhooks_app --features webhook-client,webhook-server --locked --offline` 通过，编译了根应用 UserService 和启用 Webhook 两个扩展后的批量清理夹具。
- `cargo test --locked --offline -p openrust-framework --test database_vectors --test validation_database_exclusion --no-run` 构建通过。定向运行 `database_vectors` 的方言与绑定编译、无效输入、嵌套谓词三项通过。`database_rules_use_current_guard_and_share_real_route_binding` 在三库各通过一轮实际 TCP HTTP 验证，覆盖当前守卫、路由模型和无效输入。

## LR-03 模型默认查询的执行连接

从 `809007531d24230f59c4fc219ed51e698470dc50` 接续。固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 的模型查询保存具名或默认连接选择，由底层 Builder 在执行时解析。基线 SQLite 独立消费者在主库作用域先构造查询，随后在报表库作用域读取，实际读到 11，预期为 22。 [固定模型查询源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs)

- `Model::query` 延后调用公开的 `Model::get_connection`，保留自定义连接解析。显式 `query_on` 和已加载实例继续使用各自具体连接。模型 Builder、底层 SQL 执行和行还原共用解析后的连接，具名关系过滤可以在外层最终连接上编译。
- WSL2 Ubuntu 24.04 x86_64 使用 Rust／Cargo 1.95.0，`Cargo.lock` SHA-256 为 `3ccbc8486edfa4bf3bf26ecfec57179d50ce90a9c61da63ab59ffa43d9910f94`。通过 `cargo test --locked --offline -p openrust-framework --features sanctum --test eloquent_connection_scope --test eloquent_scopes --test eloquent_relationships --test database_sql --test sanctum_authentication --no-run` 构建隔离候选。`model_query_uses_execution_scope_and_loaded_models_keep_their_connection` 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 实测，覆盖在应用作用域外构造查询、两库间切换、显式及声明具名连接、自定义连接解析、具名关系、事务读取和回滚以及已加载实例保存。
- `db_facade_reads_sqlite_through_real_http_and_artisan` 通过 TCP HTTP 和独立 Artisan 实测作用域切换前创建的模型查询。Eloquent 作用域 4 项、关系 6 项通过，另用独占 MySQL 逐项运行关系键、查询数和关联 upsert。Sanctum 的 SQLite、独占 PostgreSQL 和独占 MySQL 实际 HTTP 通过。
- 三语 Eloquent 示例通过 VitePress 构建与站点根路径、`/docs/` 下共 18 项浏览器检查。验证日志和隔离输入清单位于 `target/tmp/rel-v01-wsl/lr03-model-default-query/`。
- `cargo fmt --all --check` 通过。隔离候选通过 `cargo clippy -p openrust-framework --features sanctum --lib --test database_sql --test eloquent_connection_scope --test eloquent_scopes --test eloquent_relationships --test sanctum_authentication --locked --offline -- -D warnings`。根应用通过 `cargo check -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation --locked --offline`。
- macOS 本机复验、框架类型化 SQL、需异步识别别名的关系操作、显式关系描述器及变形计数的契约仍随对应批次推进。

## LR-03 类型化关系预加载

- 从 `master` 的 `c2718fd7d` 接续。固定 Laravel Rust 的关系方法以父模型与返回类型约束加载对象，接受单个方法和最多八项的元组，并在同一关系多次声明时合并其子关系。改动前，独立消费者的显式名称与描述器入口可编译，方法值传给 `Builder::with` 得到参数数量错误。复核 `origin/v0.x` 后沿用当前具名注册、批量匹配、关系缓存和事务。 [固定关系实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs) · [固定关系文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/model-relationships.md) · [固定关系测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs)
- `Builder::with`、模型和集合的 `load` 接受已注册的类型化方法、元组或 `Eager` 声明。通过 `openrust::model::Relation` 或 prelude 追加子关系，合并重复声明，保留查询分组和显式事务。当前模型通过 `NamedRelations::nested_method` 或 `morph_to_method` 绑定方法与关系工厂。编译负例覆盖把其他模型的方法传给父查询和嵌套子关系。
- 按发布前 API 约定，原 `Builder::with(name, relation)` 迁到 `with_named(name, relation)`，原模型及集合 `load(name, relation)` 迁到 `load_named(name, relation)`。同步迁移框架测试、Telescope 消费者和三语示例。默认加载器容器 `EagerLoads::with` 与按字符串路径调用保持原契约。
- WSL2 Ubuntu 24.04 x86_64，Rust／Cargo 1.95.0。守卫下使用 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test eloquent_relationships --test api_resources --test eloquent_events --test eloquent_morph_aggregates --test pagination --no-run` 构建，再用真实三库执行测试。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP 和 PostgreSQL 独立 Artisan `db:typed-eager` 的 5 项通过。覆盖父模型顺序、嵌套及元组合并、查询数量、空关系和多态目标、事务中未提交的关系、加载失败不替换缓存。PostgreSQL 覆盖原生和模拟预备两种模式。
- 既有关系、资源、事件、分页、三库多态和 Telescope 调用方追踪共 33 项通过。事件套件原来标记忽略的两项 PostgreSQL 验收已在专用数据库单独执行。
- API Resource 的两个测试应用原先缺少 `app.locale`，默认 HTTP 语言中间件返回 500。测试应用显式配置 `en` 后，SQLite、MySQL 和两个应用的 Resource 包装隔离均通过。
- 三语文档站点的 VitePress 构建和根路径、`/docs/` 下 18 项浏览器检查通过。Windows 严格 Clippy 与 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用特性组合编译通过。全仓 Rust 格式和差异检查通过。运行日志、编译正反例和快照位于 `target/tmp/rel-v01-wsl/lr03-relation-contracts/` 及同级回归目录。
- 继续核对模型宏生成关系方法、类型化查询约束、`load_missing`、聚合和存在条件，以及多态按类型筛选、异步别名发现和变形计数。macOS 本机和 REL-V01 随组合验收。

## LR-03 类型化关系补载

- 从 `master` 的 `f442c82a2` 接续。固定 Laravel Rust 的实例和集合 `load_missing` 逐层处理尚未加载的关系，也对父关系已经缓存的关联模型执行子层补载。基线消费者复现实例 E0599 和集合 E0061。复核 `origin/v0.x` 的批量路径代码后复用当前关系匹配、具名路径和缓存安装。 [固定关系实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L2073) · [固定关系测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs#L906)
- `Model::load_missing` 和集合的 `load_missing` 接受单个方法、关系元组或包含子关系的声明。每一层仅补缺失项，保留已有筛选结果及缓存的空关系。按共享实例去重，并仅替换有新关系的子模型快照及受影响的输出，持有中的 `Arc` 仍能读取原快照。失败的子层保留原有缓存。支持反向多态方法的直接补载，按目标添加类型化子关系仍待对应契约。
- 原集合 `load_missing(name, relation)` 迁到 `load_missing_named(name, relation)`，三语教程和 Telescope 调用方已同步。路径入口继续用 `load_missing_paths`，具名路径复用同一快照遍历。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0。守卫下用 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test eloquent_relationships --test api_resources --test eloquent_morph_aggregates --no-run` 构建。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP `GET /api/authors/missing` 和 PostgreSQL 独立 Artisan `db:typed-eager` 均通过。覆盖部分缓存、重复加载零查询、筛选后的父子集合、空和多态结果、失败时的缓存保护。PostgreSQL 覆盖原生与模拟预备模式。
- 原有关系、API Resource、多态聚合及实际 Telescope 调用方追踪共 14 项通过。三语 VitePress 构建和根路径、`/docs/` 下 18 项浏览器检查通过。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合编译及全仓格式通过。日志位于 `target/tmp/rel-v01-wsl/lr03-load-missing/` 和同级回归目录。
- 继续推进类型化关系的查询约束、存在条件、聚合、变形计数与异步别名发现。macOS 和 REL-V01 随最终组合验收。

## LR-03 类型化关系查询约束

- 从 `master` 的 `c21844704` 接续。独立消费者复现关系方法及 `Eager` 声明的 `query` 缺失。固定 Laravel Rust 在声明时以 `FnOnce` 配置关联 Builder，重复声明使用最后一组查询约束并累积子关系。复核旧版关系路径后复用当前查询快照、执行连接、匹配键和分组分页。 [固定关系实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L380) · [固定关系测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs#L381)
- 公开 `Relation::query` 和 `Eager::query`。回调运行一次，保存查询结构与绑定。运行时使用关联模型和父模型解析出的连接，回调返回显式连接时使用该连接。已有关系工厂约束与匹配结构继续应用。下一次同名声明若带查询约束会替换前一次约束，所有声明的子关系保持合并。补载时条件只筛选尚未有结果的父模型。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0。通过守卫构建 `database_typed_eager`、`eloquent_relationships`、`api_resources`、`eloquent_morph_aggregates` 和 Telescope `watchers`。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP `GET /api/authors/ranked` 和 PostgreSQL 独立 Artisan `db:typed-eager` 的 5 项通过。回归覆盖消费型回调、同名声明顺序、普通、联结及穿透关系的每父分页、继承和显式连接、事务内未提交数据、部分补载及失败缓存保护。首轮 SQLite 将未限定的缺失列名当成字符串，故障用例改用带父表限定符的缺失列并在三库复验。
- 既有关系、API Resource、三库多态及 Telescope 调用方回归共 14 项。三语教程通过 VitePress 构建和 18 项浏览器检查。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合及全仓格式通过。日志见 `target/tmp/rel-v01-wsl/lr03-relation-query/` 及同级回归目录。
- 继续核对关系的类型化存在条件、聚合、异步别名与变形计数、模型宏生成和按多态目标指定类型化查询。第三方自定义关系如需接受查询模板，需要实现对应的描述器钩子。macOS 本机及 REL-V01 随组合验证。

## LR-03 类型化关系存在条件

- 从 `master` 的 `027e6959c` 接续。独立消费者复现 `has` 拒绝关系方法和 `Relation::exists` 缺失。核对固定 Laravel Rust 的 `IntoHas`、方法值条件和构建器筛选。旧版关系代码提供描述符查询，沿用本版相关子查询、工厂作用域和事务执行。 [固定关系契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L258)
- `has`、`has_where`、`doesnt_have` 和 `doesnt_have_where` 接受已注册的关系方法。`exists` 和 `exists_where` 支持多层嵌套及条件组合。编译时使用查询实际的连接、父表别名和表前缀。原先传描述符的 `has`、`doesnt_have` 调用可迁至现有 `where_has`、`where_doesnt_have`。直接反向多态关系可用 `has` 和 `doesnt_have` 检查已登记类型及目标记录。独立编译消费者确认正确调用通过，其他模型的关系方法及未缩窄的多态方法带列条件分别报 E0631 和 E0277。
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。守卫构建 `database_typed_eager`、`eloquent_relationships`、`api_resources`、`eloquent_morph_aggregates` 和 Telescope `watchers`。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP `GET /api/authors/with-comment`、PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项通过，覆盖条件嵌套、组合及取反、同表别名、运行时默认连接、事务内未提交记录、缺失列错误和多态空类型、未知类型与孤立目标。
- 既有关系、API Resource、三库多态及 Telescope 回归共 14 项。VitePress 三语构建及 18 项浏览器检查通过。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合编译及全仓格式通过。日志见 `target/tmp/rel-v01-wsl/lr03-relation-exists/` 及同级回归目录。
- 待继续核对多态方法值条件和 `of::<R>()`、类型化计数及聚合、关系宏与异步别名。macOS 本机与 REL-V01 组合实测仍开放。

## LR-03 反向多态方法条件

- 从 `master` 的 `6eb59977f` 接续。独立消费者确认缺少 `of::<R>()`。核对固定 Laravel Rust 的 `MorphRelation`、`MorphOf` 和缩窄分支的缺失条件。旧版关系路径可提供加载参考，当前复用已有反向多态目标映射、关联查询和编译期父表限定符。 [固定反向多态契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/morph.rs#L669) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L531)
- 通过 `morph_to_method` 注册的方法支持 `MorphRelation::{exists, is, of}`。`MorphOf::{exists, exists_where}` 可组合为查询条件，`has` 和 `doesnt_have` 等构建器方法也接受缩窄描述。缩窄后的缺失条件只考虑指定类型。`is` 按注册别名及各自的 owner key 匹配，空外键不会匹配。独立编译消费者确认公开导入和调用可用，传给其他父模型查询时得到 E0277。既有手工注册在查询时报告未注册类型，宏生成的 `Variant<N>` 编译约束随模型宏交付。
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP `GET /api/sources/with-post`、PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项通过，覆盖指定类型的正反条件、嵌套存在和跨类型组合、孤立及空目标、多别名、自定义目标键、父表别名和失败路径。
- 既有关系、API Resource、三库多态及 Telescope 回归共 14 项。VitePress 三语构建及 18 项浏览器检查通过。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合编译及全仓格式通过。日志见 `target/tmp/rel-v01-wsl/lr03-morph-methods/` 及同级回归目录。
- 多态目标的类型化预加载与查询模板、`#[model]`／`#[morph]` 生成的静态约束、类型化计数及聚合仍在 LR-03 后续范围。macOS 本机及 REL-V01 组合实测仍开放。

## LR-03 按多态目标预加载

- 从 `master` 的 `2ebc43b77` 接续。独立消费者确认反向多态方法缺少 `morph_with` 和 `query`。核对固定 Laravel Rust 的 `MorphRelation`、`MorphEager` 及预加载、重复声明与补载消费者。旧版具名关系加载仅提供路径参考。 [固定多态预加载](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/morph.rs#L813) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L348)
- 公开 `MorphRelation::{morph_with, query}` 和 `MorphEager`。回调在声明时运行，按目标模型合并子关系，查询使用最后提供的约束。手工注册的同一模型多个别名共享该类型的配置，目标匹配仍按各别名的目标键分批。模型和集合的 `load_missing` 保留已加载目标及缓存中的空结果，只为缓存缺失的子关系发出查询，全部成功后更新关联缓存。未注册的目标模型在查询时返回错误。
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP `GET /api/sources/with-relations`、PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项。覆盖目标类型隔离、多别名、混合缓存、零查询补载、选库、事务及错误后缓存保护。独立消费者核对公开类型、错误的父模型及子关系的编译约束。
- 既有关系、API Resource、三库多态及 Telescope 回归共 14 项。VitePress 三语构建及 18 项浏览器检查通过。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合编译及全仓格式通过。日志见 `target/tmp/rel-v01-wsl/lr03-morph-eager/` 及同级回归目录。
- `#[model]`／`#[morph]` 生成的 `Variant<N>` 编译约束、类型化关系计数与聚合仍开放。macOS 本机及 REL-V01 组合实测仍开放。

## LR-03 类型化关系计数和排序

- 从 `master` 的 `0d29779a8` 接续。独立消费者确认关系方法缺少 `count_where`。按固定 Laravel Rust 核对 `RelationCount` 的比较、表达式和排序契约。旧版关系路径未提供同类表达式，复用本版相关子查询、计数投影及语法编译。 [固定关系计数契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/aggregate.rs#L24) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs#L484)
- 公开 `Relation::{count, count_where}` 和 `RelationCount`。计数可比较、组合、投影，也可按 `asc` 和 `desc` 排序。查询构建器与模型构建器的 `order_by` 接受列名、排序表达式或计数，直接传计数时默认升序。原两参数形式迁为 `order_by_column(column, direction)`，同步更新框架、扩展和三语文档。名称相同的 Scout 搜索入口保留原契约。普通查询的现有 `scalar_subquery()` 可先转换为比较表达式。
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP `GET /api/authors/by-post-count`、PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项。覆盖嵌套及同表计数、中间表条件、运行时选库、失败路径和筛选／投影／排序的绑定顺序。外部 crate 编译正例通过，文本计数操作数用例返回 E0277。
- 既有查询、模型写入、关系、API Resource、三库多态及 Telescope 回归共 26 项，另有 1 项模型显式加载和 2 项模型搜索消费者。修正 SQLite／MySQL 仅给出偏移量时的旧测试预期，保留现有自动添加无上限 `LIMIT` 的方言行为。迁移历史模型与 Sanctum 测试的显式加载入口。VitePress 三语构建及 18 项浏览器检查通过。Windows 严格 Clippy、五扩展应用组合及 14 个涉及包的库、二进制与本批集成测试定向编译通过，另检查了 `sanctum` 测试。全目标检查在 `request_facade_full` 的 Send 推导遇到 E0275，日志见 `target/tmp/rel-v01-wsl/lr03-relation-count/`。格式和差异检查通过。
- 搜索 HTTP 夹具补齐缺失的应用语言配置，保留已有分页和搜索行为。类型化 `with_count`、`with_exists`、其他关系聚合与模型关系宏仍开放。macOS 本机及 REL-V01 组合实测仍开放。

## LR-03 类型化关系计数和存在加载

- 从 `master` 的 `28369c9eb` 接续。固定 Laravel Rust 的 `IntoCount` 接受关系方法、约束声明和元组，执行器读取父模型后按关联键分批聚合。反向 `MorphTo` 在编译期拒绝。旧版 `6d1a81924` 未找到同类入口，复用本版的 Eloquent 作用域、关联键字典、关系连接和既有中间表查询。 [固定声明和构建器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L471) · [固定批量执行器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L1965) · [固定文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/model-relationships.md#counting-related-rows)
- 类型化 `with_count`、`with_exists` 和模型、集合的 `load_count`、`load_exists` 使用同一执行链。分组遵从关系约束和实际连接，忽略仅用于加载记录的排序、分页与子预加载。结果进入模型原始属性，空结果为 `0` 或 `false`，已有关系缓存和其他待保存属性继续按原行为处理。已有显式描述符和自定义别名迁到对应的 `*_named` 方法。
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP `GET /api/authors/with-aggregates` 和 PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项。覆盖跨连接、事务未提交数据、中间表和通过关系、嵌套补载、独立缓存及查询失败。外部 crate 编译正例和错误父模型、反向多态负例验证类型约束。数值聚合两参数调用的编译基线仍为 E0061。
- 关系、模型事件、API Resource、三库多态和 Telescope 共 18 项既有回归。Windows 严格 Clippy、五扩展应用组合定向检查、三语站点构建、18 项浏览器检查、工作区格式和差异检查通过。证据目录为 `target/tmp/rel-v01-wsl/lr03-relation-projections/`。数值与有序列聚合、上游 `ModelList` 切片入口、模型宏关系字段读取、macOS 本机与 REL-V01 仍在跟踪。

## LR-03 模型切片关系加载

- 从 `master` 的 `ac9ef6951` 接续。固定 Laravel Rust 通过 `ModelList<M>` 为 `[M]` 暴露 `keys` 及批量关系加载，`Vec` 可直接调用。OpenRust 的 `load`、`load_missing`、`load_count`、`load_exists` 复用现有 Eloquent 类型化加载器。`keys` 沿用当前模型的 `Value` 主键表示，未设置的主键返回 `Null`，并保留切片顺序。列聚合和模型宏生成的主键与关系字段继续跟踪。 [固定切片契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L924)
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP 和 PostgreSQL 独立 Artisan 共 5 项定向用例。三库及 Artisan 消费者核对切片范围、键顺序、计数和存在结果、直接加载与补载。Windows 严格 Clippy、五扩展应用组合检查、工作区格式、三语构建与 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr03-model-list/`。macOS 本机与 REL-V01 继续跟踪。

## LR-03 类型化关系列聚合

- 从 `master` 的 `7e3c4eb99` 接续。独立消费者确认原三参数构建器及 `ModelList` 缺少固定 Rust 的两参数列聚合。旧版 `6d1a81924` 无同类入口。公开 `IntoAggregate`、`QueryTable`、`Numeric`、`Ordered` 及 `with_sum`、`with_avg`、`with_min`、`with_max`，模型、集合与切片使用同名的 `load_*`。显式描述符仍经 `*_named` 入口。复用关联连接和父键分组，保留已有属性与关系缓存语义。 [固定关系契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L487) · [固定列类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/aggregate.rs#L125)
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP `GET /api/authors/with-column-aggregates` 与 PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项。覆盖无行和全空、整数与十进制总和、平均值、日期最值、`Newtype`、中间表列、连接、事务和错误列。独立 crate 编译正例通过，错误列类型、错误所属模型和反向多态负例被拒绝。
- 既有数据库标量派生、关系与模型事件、三库多态和 Telescope 共 19 项通过。Windows 严格 Clippy、五扩展应用组合检查、格式及差异检查和三语站点 18 项浏览器检查通过。证据目录 `target/tmp/rel-v01-wsl/lr03-typed-relation-aggregates/`。中间表当前显式声明 `QueryTable`。独立消费者确认 `#[join_row]` 和 `JoinRow` 仍缺少导出（E0432）。模型关系字段读回和序列化，以及 macOS 和 REL-V01 仍在跟踪。

## LR-03 类型化多对多中间表

- 从 `master` 的 `0fd4e519b` 接续。独立消费者原报 E0432。对照固定 Rust `#[join_row]`、`JoinRow`、`Joined`、`joined!`，复用旧版 `6d1a81924` 的 Pivot 值及读写思路，并接入当前的关联键、范围条件、事务和列别名。生成默认蛇形表名、重命名列、可空／默认列、类型化列与写入构建器。通过显式 `with_join_row` 把声明接入当前模型关系注册。 [固定声明与宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/join_row.rs) · [固定 JoinRow 与 Joined](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/join_row.rs)
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP `GET /api/authors/with-memberships` 与 PostgreSQL 独立 Artisan `db:typed-eager` 共 5 项。核对类型化列过滤、聚合、原生行映射、预加载和 `join` 序列化。写入覆盖附加、更新、同步失败回滚、切换、解除、必填值和显式时间戳，另实测重复链接各自保留列值及多态类型隔离。独立 crate 验证宏、读取签名与写入为合法消费者，错误字段值和重复列声明被拒绝。
- 关系、标量派生、模型事件、三库多态和 Telescope 共 19 项既有回归通过。Windows 严格 Clippy、五扩展组合检查、工作区格式、三语站点和 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr03-join-row/`。下游 `#[model]` 消费者仍报 E0432，继续对齐字段自动接入、`MorphKey` 列生成和结构体输入派生展开。macOS 本机及 REL-V01 仍在跟踪。

## LR-03 声明式模型和关系字段

- 从 `master` 的 `d69dd5b6a` 接续。固定 Rust `#[model]` 生成列、列解码、关系方法和加载字段。旧版 `6d1a81924` 未找到同类模型宏，复用本版模型元数据、查询水合、关系注册、列聚合和已有的类型化中间表。宏使用项目已有的 `pluralizer` 版本生成默认表名，锁文件只增加这条依赖边。 [固定模型宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L130) · [固定聚合字段](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/loaded.rs)
- WSL2 Ubuntu 24.04 x86_64／Rust 1.95.0，在 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite TCP `GET /api/authors/with-declared-models` 和 PostgreSQL 独立 Artisan `db:typed-eager` 通过 5 项验收。覆盖完整列读取、缺列错误、可空与必需回指、类型化中间表、读回计数和总和、读取与刷新缓存以及已加载模型上的字段保存。独立消费者验证正常声明，重复列和错误关系字段类型被拒绝。
- 关系、数据库标量派生、模型事件、三库多态、事务写入、模型执行时选库、路由绑定及 Telescope 等 25 项既有回归通过。连接作用域用例在基线 `d69dd5b6a` 和本批均出现默认测试线程栈溢出，两版均在 8 MiB 测试栈通过。其余用例使用默认栈。Windows 严格 Clippy、五扩展组合、工作区格式、差异检查及三语站点 18 项浏览器检查通过。使用现有的 Eloquent `ModelState` 保存列和关系缓存，模型原型中缺失的列使用 Rust 默认值，实际查询严格水合。独立消费者确认原生 `select_one_as::<Entry>()` 仍缺 `FromRow`（E0277）。多态宏、输入写入构建器与序列化往返亦在跟踪。日志见 `target/tmp/rel-v01-wsl/lr03-declared-models/`。macOS 本机及 REL-V01 仍开放。

## LR-03 声明式模型的 SQL 行读取

- 从 `master` 的 `d6dbeb3c3` 接续。此前独立消费者用 `select_one_as::<Entry>()` 得到 E0277。固定 Rust 的模型宏实现 `FromRow`，查询在成功解码后记录来源连接。当前在 SQL 单条、列表、游标以及三类类型化写入返回中共享映射逻辑。模型的状态保存框架已有的连接实例，后续写入可沿用该连接。手写行解码和标量沿用 `from_row`。旧版 `6d1a81924` 未找到同类 `FromRow` 接口。 [固定行解码契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/neutral/row.rs#L65) · [固定模型宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L629)
- Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 的 `database_query_template` 通过 6 项。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 实测列重命名、SQL NULL、空结果、缺列、类型不符、额外列、游标、回滚和读后保存。SQLite 使用两个独立连接验证保存只更新读取来源。SQLite 和 PostgreSQL 各验证插入、更新与删除的单条和批量 `RETURNING`。既有标量及派生读行消费者一并回归。
- `database_typed_eager` 的三库、真实 SQLite TCP HTTP 和 PostgreSQL 独立 Artisan 5 项回归通过。三语站点和 18 项浏览器检查通过，正文中的 `load_model_note` 由独立消费者在最低工具链编译。Windows 严格 Clippy、五扩展组合和工作区格式通过。另一个独立消费者以 E0061 和 E0599 复现模型 `create()` 和实例 `update()` 的生成式写入缺口。macOS 本机及 REL-V01 继续开放。日志见 `target/tmp/rel-v01-wsl/lr03-sql-models/` 和 `target/tmp/rel-v01-wsl/lr03-sql-models-regressions/`。


## LR-03 声明式模型的创建与更新

- 从 `master` 的 `0d2a336ea` 接续。固定 Rust 模型宏生成 `create()` 和实例 `update()` 的字段方法。创建返回数据行，实例更新失败保留尝试值。复用当前 `Assignments`、`Fill`、事件生命周期和实例持久化。已声明模型的 `create!` 共用创建路径，手写模型的属性映射入口仍可用。实测 SQLite 和 PostgreSQL 的 `RETURNING`，MySQL 在同一事务内从写连接按主键读回。类型校验通过后提交插入，读回错误会回滚。 [固定模型写入宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L699) · [固定创建回读](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L818) · [固定实例更新](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L219)
- 使用 Rust 1.95.0 和 WSL2 Ubuntu 24.04 x86_64，`database_typed_eager` 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 通过 5 项。定向用例覆盖延期执行、缺失列、事件取消、数据库默认值、显式和自动主键、字段覆盖、`create!`、事件补齐、安静写入、唯一约束失败保留、刷新及事务回滚。
- SQL 模板 6 项、手写模型类型化填充 1 项与强制填充 5 项通过。强制填充的 MySQL HTTP 用例初次返回 500，调试响应定位到夹具缺少 `app.locale`。补齐测试配置后用 MySQL 8.4.13 重新执行，覆盖真实 HTTP 哈希保存、失败响应和恢复。Windows 严格 Clippy、五扩展组合、工作区格式、三语站点和 18 项浏览器检查通过。独立消费者在最低工具链编译三语文档示例，错误字段类型被拒绝。查询批量 `update()` 的生成式调用仍报 E0061 和 E0599。继续跟踪查询批量写入、模型行与批量创建、算术和关系赋值、多态及序列化。macOS 本机及 REL-V01 仍开放。日志见 `target/tmp/rel-v01-wsl/lr03-write-builders/`、`target/tmp/rel-v01-wsl/lr03-write-builder-sql-regression/` 和 `target/tmp/rel-v01-wsl/lr03-write-builder-mysql-regression/`。


## LR-03 声明式模型的批量更新

- 从 `master` 的 `7a0f1b9d6` 接续。此前独立消费者调用 `Note::query().update().score(...)` 报 E0061 和 E0599。固定 Rust 允许复用查询，提供各模型的字段方法，并把排序、联结和分页移入主键子查询。当前声明式模型的 `query()` 返回 `DeclaredBuilder`，共享 Eloquent 查询、作用域和既有的 `update_values` 主键选择流程。手写模型的 `Builder::update(attributes)` 入口保留，声明式模型可用 `into_builder()` 把同一查询交给该接口或现有扩展。旧版 `6d1a81924` 未找到声明式批量写入构建器。 [固定查询批量更新](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L521) · [固定写入目标](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L423)
- 在 Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 上通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 5 项验收。用例覆盖延迟执行、空更新、命名连接、分页和联结选行、`Fill` 覆盖、整数和小数算术、约束失败无部分写入、拒绝 HAVING 以及批量更新不触发模型事件。首轮 PostgreSQL 在两个无类型绑定相加时报运算符歧义。对第一个算术操作指定数值类型后，原生和模拟预备模式均通过，独立 Artisan 一并复验。
- 原生 SQL 模板 6 项、手写模型类型化填充 1 项及强制填充 5 项回归通过，其中包括真实 MySQL HTTP 写入。Windows 严格 Clippy、五扩展组合、工作区格式、三语站点及 18 项浏览器检查通过。最低工具链独立编译三语示例，类型错误被拒绝。独立消费者仍以 E0432 复现 `update!` 缺口，继续核对关系查询的批量写入、实例算术、批量创建、多态及序列化。macOS 本机和 REL-V01 仍开放。WSL 隔离验收镜像扩容 3 GiB。日志见 `target/tmp/rel-v01-wsl/lr03-mass-update/` 与 `target/tmp/rel-v01-wsl/lr03-mass-update-regressions/`。


## LR-03 声明式更新宏和实例算术

- 从 `master` 的 `fdb7264c3` 接续，远程 `master` 为 `f22baccc9b17`。固定 Rust 支持实例、查询和关系的结构体式 `update!`，先求值 `Fill` 和字段表达式，再借用更新目标。此前独立编译消费者以 E0432 复现宏缺失。旧版 `6d1a81924` 无同类宏。本批沿用现有字段赋值、模型事件和批量主键选择逻辑。生成的实例和查询字段方法仍接受既有 `FillValue`；`Newtype` 在底层类型支持时提供自身的填充转换，算术仍要求对应的 `Add` 或 `Sub`。手写模型的属性映射入口保留。 [固定宏语义](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/write.rs#L116) · [固定实例构建器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L129)
- Rust 1.95.0 的 WSL2 Ubuntu 24.04 x86_64 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 通过 `database_typed_eager` 的 5 项验收。覆盖 `Fill` 优先级和字段求值顺序、简写与可空列、实例与数据库分别增减、观察者改写、唯一约束失败后的数据库回滚与实例尝试值、无字段零查询、类型化包装值和三库 Decimal。关系验收覆盖 `HasMany`、`HasOne`、`BelongsTo`、带类型化中间表的 `BelongsToMany` 及空外键无查询。批量更新关联模型时，中间表内容保持原值。
- 最低 Rust 版本独立编译通过三语示例，拒绝错误算术类型、同字段重复、空展开、展开后继续赋值和必填列 `None`。守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_typed_eager --test validation_model_fill --test eloquent_force_fill --no-run`，各测试二进制从构建清单按名取得。SQL 模板 6 项、类型化填充 1 项、强制填充 5 项通过，后者包括真实 MySQL HTTP。Windows Rust 1.95.0 严格 Clippy 与 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用编译组合通过。工作区格式、三语文档站构建、两种根路径的文档链接及 18 项浏览器检查通过。
- 继续核对关系字段赋值、链式关系查询写入、更新表达式、多态声明和批量创建。`quietly()` 沿用本地既有模型事件抑制，固定 Rust 在静默更新中仍运行独立的 `updating` 钩子，该钩子契约待接续。独立消费者以 E0432 复现 `row!` 未导出。macOS 本机和 REL-V01 仍待验收。日志位于 `target/tmp/rel-v01-wsl/lr03-update-macro/` 和 `target/tmp/rel-v01-wsl/lr03-update-macro-regressions/`。


## LR-03 声明式模型行与批量写入

- 从 `master` 的 `be6d6b432` 接续。该提交的独立消费者以 E0432 记录 `row!` 缺失。旧版 `origin/v0.x` 没有 `row!` 与 `IntoRow`，底层查询构建器已有插入和更新。固定 Rust 对 `row!` 数组、类型化 `IntoRow` 和 `Columns`、相邻同形状记录、时间戳、空批次和失败原子性有明确契约。本批复用既有 `Assignments`、声明式模型填充及各驱动查询构建器。手写模型和原有查询构建器的属性映射写入保持原入口。 [固定模型写入契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L756) · [固定写入分组](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L768)
- 在 Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项。验收覆盖同形状行单语句、`Fill` 和 `..input`、默认值与显式空值、空批次与缺必填列均无查询、异形状写入失败全批回滚、具名连接在等待时选定、外层事务回滚、冲突更新列及驱动行数、`created_at` 保留和 `updated_at` 更新，以及跳过模型事件。外部 Rust 消费者编译三语示例并拒绝错字段值、异模型记录、异模型列、空宏数组及单行创建构建器。
- 守卫下用 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_typed_eager --test validation_model_fill --test eloquent_force_fill --no-run` 构建并从产物清单执行二进制。SQL 模板 6 项、类型化填充 1 项、强制填充 5 项回归通过，后者包括真实 MySQL HTTP。最低版本 Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合、工作区格式、三语内容与 18 项浏览器检查通过。
- 批量模型创建和关系创建的钩子、嵌套关系、回读及异步输入仍开放。SQL Server 原生和 macOS 本机未在本批运行，REL-V01 仍开放。日志见 `target/tmp/rel-v01-wsl/lr03-model-rows/` 及 `target/tmp/rel-v01-wsl/lr03-model-rows-regressions/`。


## LR-03 声明式模型的批量创建

- 从 `master` 的 `cb3e45e1c` 接续。独立消费者以 `expected identifier` 复现 `create!([...])` 缺口。旧版没有对应的声明式批量创建构建器，现有手写关系批量创建继续沿用原接口。本批对齐固定上游的同类型数组、`IntoCreate`、`CreateMany`、有序逐行创建和整个批次共用事务，复用本地声明式创建的模型事件、主键及回读逻辑。 [固定宏入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/write.rs#L60) · [固定批量创建流程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L696)
- 声明式模型的单条 `create!` 现在返回该模型生成的构建器，可以继续设置字段、调用 `quietly()` 和传给接受 `IntoCreate` 的入口。原有 `.await` 调用继续可用。需要 `Future` 的调用方可以使用 `IntoFuture::into_future`。手写模型通过 `Model` 的通用创建路径继续返回原有 Future。静默创建沿用本地模型事件抑制，固定 Rust 中独立创建钩子的保留仍随钩子契约接续。
- 最低 Rust 1.95.0、WSL2 Ubuntu 24.04 下通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 的 5 项消费者验收。覆盖输入顺序、`Fill` 展开与覆盖、生成主键、数据库默认值、具名连接、单条与批次静默保存、唯一约束失败、取消创建以及插入后模型事件报错时回滚。跨模型、错字段类型和空数组由外部消费者验证编译拒绝，三语示例与单条 Future 转换独立编译通过。
- 守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test database_query_template --test validation_model_fill --test eloquent_force_fill --test database_typed_encryption --test typed_credentials --no-run`，按产物清单运行 23 项用例，覆盖手写加密模型、类型化字段和凭据创建。最低版本 Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合、`cargo fmt --all --check` 和 18 项三语浏览器检查通过。关系目标 `create!` 已由独立消费者复现解析失败。查询及关系创建、嵌套关系、独立创建钩子、macOS 本机与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-create-many/` 和 `target/tmp/rel-v01-wsl/lr03-create-many-regressions/`。


## LR-03 声明式查询与普通关系创建

- 从 `master` 的 `02f919d46` 接续。前轮外部消费者以 `expected ','` 复现关系目标解析失败。固定 Rust 用表达式表示查询或关系目标，并把关系的写入连接和父键传入创建构建器。既有手写关系的建模、公共属性映射接口、父键设置及模型事件流程均被复用。声明式查询新增接受 `IntoCreate` 的 `create_many`。本地查询和关系保留已有显式参数的 `create` 方法，类型化单条通过 `create!` 进入。旧版无声明式 `create!` 关系目标。 [固定关系目标展开](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/write.rs#L145) · [固定查询创建入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L789)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖绑定父键优先于输入、关系约束的默认属性、关系变量加括号、`HasMany` 和 `HasOne` 混合批次、明确查询默认值、查询 `Fill` 批量创建、保留已绑定输入的父键、具名关系写入、缺失父键、重复主键及混用连接导致的整批回滚。声明式查询使用实际写入连接，`where` 筛选保持查询条件的用途。
- 最低工具链独立编译三语示例并拒绝字段类型、重复字段和错误展开。守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test database_query_template --test validation_model_fill --test eloquent_force_fill --test database_typed_encryption --test typed_credentials --no-run` 并运行 23 项。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合、工作区格式和 18 项三语浏览器检查通过。独立消费者继续以 E0599 复现 `create!` 的已有声明关系字段嵌套语法。直接类型化创建方法、多对多及多态关系写入、嵌套关系、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-relation-create/` 与 `target/tmp/rel-v01-wsl/lr03-relation-create-regressions/`。


## LR-03 声明式多对多创建与关联

- 从 `master` 的 `79e3dbf85` 接续。固定 Rust 的 `ManyToMany` 用创建前的关系查询上下文选库，关联模型插入后用其主键插入中间表，单条和批量都共用事务。本批将普通和类型化中间表的多对多关系接入 `create!`，并给类型化 `JoinRelation` 提供 `create`、`create_with`、`create_many` 和 `with_create_values`。复用本地中间表列校验、默认值、时间戳、端点更新时间、一致性检验和实际插入。手写 `BelongsToMany` 的显式父模型及属性映射接口仍可使用。 [固定多对多创建与关联](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L107)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖回读生成主键后写中间表、显式列、可空列、类型化默认值、普通中间表约束、批量顺序、缺少必填列时整批回滚，以及实际数据库拒绝中间表插入导致回滚。回读中间表验证真实列值，失败后检查关联模型与中间表均没有残留行。
- 三语示例及 `Fill` 批量输入由独立 Rust 消费者编译，错误列名和错误列类型被拒绝。守卫下用最低版本构建并运行 23 项，其中包含 `database_typed_eager`、`database_query_template`、`validation_model_fill`、`eloquent_force_fill`、`database_typed_encryption`、`typed_credentials`。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合、工作区格式、三语站点和 18 项浏览器检查通过。多态与嵌套关系创建、其余直接类型化入口、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-pivot-create/` 和 `target/tmp/rel-v01-wsl/lr03-pivot-create-regressions/`。


## LR-03 声明式所属模型嵌套创建

- 从 `master` 的 `a05383a61` 接续。固定 Laravel Rust 的创建构建器接受已有所属模型或待创建的构建器，通过同一事务保存所属模型和子记录，并在持久化外键匹配时保留已加载的所属关系。本批将该契约接入声明式 `belongs_to`、普通和查询目标的 `create!`，以及生成的关联设置器。宏按上游约定将裸结构体字面量解析为嵌套创建。作为普通列值的结构体字面量需加括号，原有手写模型的普通列写入由数据库加密回归覆盖。 [固定创建构建器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L127)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。实际读回两层所属模型、生成主键和外键，验证借用已有模型、后调用的设置器或 `Fill` 覆盖同一外键，以及具名连接继承和跨连接拒绝。单条和批量均触发数据库唯一约束并检查未残留新父记录或部分子记录。
- 独立 Rust 消费者编译三语示例和括号包裹的普通列结构体，拒绝错误的所属模型、嵌套字段类型，以及在 `row!` 中设置所属关系。守卫下用最低版本构建并运行 23 项，覆盖 `database_typed_eager`、`database_query_template`、`validation_model_fill`、`eloquent_force_fill`、`database_typed_encryption`、`typed_credentials`。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合编译、工作区格式、三语站点构建和 18 项浏览器检查通过。子记录嵌套创建、多态关系、其余直接类型化入口、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-owner-create/` 和 `target/tmp/rel-v01-wsl/lr03-owner-create-regressions/`。
- 后续独立消费者复现子记录嵌套创建缺口。相同声明模型通过已绑定关系创建单条记录可编译，`create!(Writer { profile: Profile { ... }, drafts: [Draft { ... }] })` 因单个和批量关系字段均缺少写入入口被拒绝。证据见 `target/tmp/rel-v01-wsl/lr03-child-create/nested-gap.log`。 [固定文档中的关联创建契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/models.md#creating-related-models-together)


## LR-03 声明式子关系嵌套创建

- 从 `master` 的 `36ced6f19` 接续。固定 Rust 先写父记录，再通过绑定关系写入单个或多个子记录。它按父模型具体类型和外键列查找反向所属关系，并回填不带关系的父模型副本。本批在 `create!` 的声明模型、查询与绑定关系目标中复用现有关系写入上下文，在生成的构建器中开放关系设置器。关系绑定优先设置外键，覆盖已有显式值和同列延迟所属模型。 [固定关联创建文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/models.md#creating-related-models-together) · [固定子关系写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L214)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。实际读回单个和多个子记录、父键与记录顺序，检查多层嵌套、空集合、重复构建器设置、双向加载、绑定关系中继续嵌套创建、具名连接和指定事务连接不匹配时拒绝写入。数据库唯一约束导致后一个图写入失败时，先前整图与失败图中已插入的子记录一同回滚。
- 独立 Rust 消费者编译三语示例、查询目标、空列表与手写模型关系声明，拒绝错误模型、错误关系基数和在 `row!` 中嵌套写入。守卫下以最低版本运行 23 项数据库及现有消费者回归，Windows 严格 Clippy 和应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。工作区格式、三语站点构建与 18 项浏览器检查通过。多对多嵌套、多态创建、其余直接类型化入口以及 macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-child-create/` 和 `target/tmp/rel-v01-wsl/lr03-child-create-regressions/`。
- 独立消费者确认 `create!(article.tags() { ... })` 可编译，父模型的 `tags: [Tag { ... }]` 缺少写入入口，证据见 `target/tmp/rel-v01-wsl/lr03-nested-pivot/nested-gap.log`。


## LR-03 声明式多对多嵌套创建

- 从 `master` 的 `697b5504b` 接续。固定 Rust 先写父记录，再经多对多关系创建模型和中间表行。普通字段回填新建模型，类型化字段需要重载才能读取已写入的中间表值，显式空列表立即回填为空集合。本批将关系字段和构建器设置器接入现有中间表验证、默认值和事务写入。 [固定子关系写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L214) · [固定类型化中间表加载契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/loaded.rs#L1128)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖生成主键、两个中间表、回填顺序、重复构建器设置、显式空列表、类型化重载、数据库默认值和具名连接隔离。单图和批量均实际触发中间表唯一约束，随后比较父表、关联模型表和两个中间表的行数，确认整笔回滚。
- 独立 Rust 消费者编译三语示例、查询和构建器入口，拒绝错误关联模型、错误基数和通过 `row!` 嵌套写入。守卫下以最低版本运行 23 项数据库及已有消费者回归，Windows 严格 Clippy 和应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。工作区格式、三语站点构建与 18 项浏览器检查通过。多态创建、其余直接类型化入口、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-nested-pivot/` 和 `target/tmp/rel-v01-wsl/lr03-nested-pivot-regressions/`。
- 固定文档的类型化多态声明已由独立消费者复现缺口。公开 `model` 入口缺少 `morph`、`MorphType` 和声明式关系字段，证据见 `target/tmp/rel-v01-wsl/lr03-morph-declarations/typed-gap.log`。 [固定多态声明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/model-relationships.md#declaring-polymorphic-relationships)


## LR-03 声明式多态枚举与类型列

- 从 `master` 的 `17606ebef` 接续。固定 Rust 用 `#[morph]` 声明模型集合和共享主键类型，`MorphType` 只接受枚举列出的别名，`find` 根据别名和主键查目标。新增的声明式模型默认以蛇形模型名作为类型列别名，`#[model(morph = "...")]` 指定存储别名。类型列复用现有中立查询编解码、列比较及 `FillValue` 写路径。模型草稿使用枚举首个别名提供字段初始值，持久化仍校验必填列。 [固定多态类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/morph.rs#L34) · [固定未知类型回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L672)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。验证创建、更新、可空列、按类型筛选、实际文本别名、同主键按别名路由、自定义文本主键、缺失记录、未知别名读库及 JSON 拒绝。枚举实例输出底层模型 JSON。
- 独立 Rust 消费者编译三语示例，拒绝重复别名、不同键类型和未声明模型。守卫下以最低版本运行 23 项数据库及已有消费者回归，Windows 严格 Clippy 和应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。工作区格式、三语站点构建与 18 项浏览器检查通过。声明式 `morph_to`、`morph_one`、`morph_many` 和多态中间表字段及关系写入、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-morph-types/` 和 `target/tmp/rel-v01-wsl/lr03-morph-types-regressions/`。
- 用相同的独立消费者复查剩余声明缺口，`morph` 和 `MorphType` 已可导入，`model::MorphTo` 与 `model::MorphMany` 仍缺少声明式字段入口。证据见 `target/tmp/rel-v01-wsl/lr03-morph-fields/typed-gap.log`。


## LR-03 声明式多态所属关系查询

- 从 `master` 的 `e1f5ab163` 接续。固定 Rust 按 `<字段>_type` 和 `<字段>_id` 声明 `morph_to`，目标来自 `#[morph]` 枚举。必填字段与可选字段各自校验两列类型，单条查询返回可选枚举值，批量预加载校验必填目标。OpenRust 的声明式字段复用现有多态关联注册、按目标分组加载、关系缓存及查询绑定。生成的 `first()` 使用当前列值与模型连接，类型化方法的目标筛选检查枚举成员。 [固定关系声明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/relation.rs#L578) · [固定所属模型查找](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/morph.rs#L582)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖同主键异类型的关系分组、单条查询读取内存更新后的列值、类型限定筛选、主键匹配、可空关系列映射、模型 JSON、卸载关系和必填目标缺失。
- 独立 Rust 消费者编译三语示例、可选字段及类型化筛选，拒绝缺少关系列、可空类型不一致和筛选未声明模型。守卫下以最低版本运行 23 项数据库及已有消费者回归，Windows 严格 Clippy 和应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。工作区格式、三语站点构建与 18 项浏览器检查通过。声明式 `morph_one`、`morph_many`、多态关系赋值及创建、类型化中间表多态关系、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-typed-morph-to/` 和 `target/tmp/rel-v01-wsl/lr03-typed-morph-to-regressions/`。
- 独立消费者复现 `create!(Comment { subject: article, ... })` 的关系赋值缺口及 `#[morph_many]` 声明缺口，证据见 `target/tmp/rel-v01-wsl/lr03-typed-morph-edges/`。关联槽可变访问和多段预加载配置的类型约束仍待核对。


## LR-03 声明式多态子关系与嵌套创建

- 从 `master` 的 `f3a2ff6cd` 接续。固定 Rust 让 `morph_one` 和 `morph_many` 引用子模型的 `morph_to`，以其列定义及所属枚举约束父模型类型。新增声明复用原有多态查询、类型条件及创建事务，覆盖 `latest_of_many`、`oldest_of_many` 和 `of_many`。嵌套创建缓存反向所属模型的无关系副本；通过已绑定关系直接创建会设置类型列和外键。 [固定多态反向声明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/relation.rs#L810) · [固定嵌套写入回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L628)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。验证同主键和不同类型的数据隔离、自定义关系列、三种选行、通过绑定关系创建、单条与批量子记录嵌套创建、双侧加载，以及数据库拒绝后续子记录导致的父记录与先前子记录回滚。
- 独立 Rust 消费者编译三语示例、声明式构建器与绑定关系入口，拒绝不在枚举内的父模型、错误的所属方法、多条关系的单条选行条件。守卫下以最低版本运行 23 项数据库及已有消费者回归，Windows 严格 Clippy 和应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。工作区格式、三语站点构建与 18 项浏览器检查通过。声明式 `morph_to` 的已有所属模型赋值及所属模型嵌套创建、多态中间表字段、直接类型化创建入口、macOS 和 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-morph-inverse/` 和 `target/tmp/rel-v01-wsl/lr03-morph-inverse-regressions/`。
- 同一独立消费者把显式类型与主键改为 `subject: video` 时，`create!` 因缺少所属关系赋值入口被拒绝，证据见 `target/tmp/rel-v01-wsl/lr03-morph-owner-write/typed-gap.log`。


## LR-03 声明式多态所属关系写入

- 从 `master` 的 `b91e41697` 接续。固定 Rust 支持枚举所列模型的引用和枚举值的引用，创建时支持嵌套的所属模型构建器，实例和查询更新写入同一对列。OpenRust 用 `create!`、`update!` 和声明式字段设置器接入已有写入构建器。可选关系的 `None` 沿用 OpenRust 的可空列写入形式，一起清空类型与外键。前序验证确认 `origin/v0.x` 无相同的 `IntoMorphParent` 写入契约，复用当前所属关系来源检查、键比较、关联缓存和创建事务。 [固定创建契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L169-L204) · [固定实例更新契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L125-L134) · [固定嵌套回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L979)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖同主键异类型、可空自定义关系列、实例缓存和批量列写入、嵌套创建与回读、手工覆盖列、绑定关系覆盖所属输入、跨连接拒绝、具名连接继承，以及子记录冲突后两个新建所属模型同时回滚。MySQL 实测触发有符号外键和无符号主键的比较差异，关系缓存已改用关联键归一比较。
- 独立 Rust 消费者使用 `rustc --edition=2024 --crate-type=lib --emit=metadata -D warnings` 编译三语教程及批量字段设置器，拒绝未声明模型、必填关系赋 `None`、错误的方法路径和不适用的选行条件。数据库和消费者回归、Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、工作区格式、三语站点构建及 18 项浏览器检查通过。工厂输入、多态中间表字段、其余直接类型化创建入口、macOS 和 REL-V01 待验。证据见 `target/tmp/rel-v01-wsl/lr03-morph-owner-write/` 和 `target/tmp/rel-v01-wsl/lr03-morph-owner-write-regressions/`。
- 对可选关系的清空，固定 Laravel PHP 同时清空两列并将载入关系设为空，Rust 接口沿用本仓的 `None` 赋值方式。仓内 `Morph` 实现均由 `#[morph]` 生成，新增的写入桥接由该宏生成。另有 18 项数据库及消费者回归通过，工厂参数的独立消费者复现记录在 `pending-factory.log`。 [固定 Laravel PHP 清空关系契约](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Relations/MorphTo.php#L249-L256)


## LR-03 声明式所属模型工厂输入

- 从 `master` 的 `8fe2551d0` 接续。固定 Laravel Rust 的 `Factory` 同时实现普通和多态的所属模型输入，创建被引用时才展开，可复用已回收的模型，后续显式外键可取消展开。旧版 `origin/v0.x` 的同名 `query/factory.rs` 只构造查询状态，未找到可复用的模型工厂输入。OpenRust 复用现有工厂状态、回调、回收池和声明式创建事务，加入普通与多态所属字段。工厂配置的所属、子模型和中间表写入通过已有事务作用域共享连接，拒绝向其它连接写入。 [固定普通工厂输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L198-L219) · [固定多态工厂输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/morph.rs#L1052-L1056) · [固定多态工厂回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L979)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖普通模型工厂、同模型多态别名、按相同连接复用、排除其它连接的回收模型、状态与生命周期、显式外键覆盖、具名连接、直接和嵌套的跨连接拒绝，以及子记录冲突时整个工厂链回滚。另有 21 项查询、模型和工厂消费者回归通过，含实际 SQLite 与 MySQL 的已有工厂关系。完整工厂套件在默认测试线程栈上遇到种子 HTTP 夹具栈溢出，单独设 `RUST_MIN_STACK=16777216` 后通过，应用设置未调整。
- 独立 Rust 消费者编译三语的普通与多态工厂示例，拒绝枚举外的模型工厂。工作区格式、Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、三语站点构建及 18 项浏览器检查通过。`create!((factory) { ... })` 的目标缺口已由独立消费者复现。该目标、声明式关系的批量工厂入口、多态中间表字段、macOS 与 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-morph-factory-owner/` 和 `target/tmp/rel-v01-wsl/lr03-morph-factory-owner-regressions/`。


## LR-03 声明式工厂创建目标

- 从 `master` 的 `4db6f3e9d` 接续。固定 Laravel Rust 的 `create!` 将表达式目标转为创建构建器，单条工厂先应用定义和状态，再使用调用处字段覆盖。显式多态所属模型会替换延迟生成的工厂所属模型。旧版 `origin/v0.x` 的 `query/factory.rs` 是查询构建器，并无声明式模型工厂目标。OpenRust 复用 `CreateTarget` 和声明式持久化路径，工厂的读写回调及关联写入共用创建事务。声明式多态工厂取枚举注册的别名，现有映射式描述符仍按其映射工作。 [固定创建宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/write.rs#L145-L167) · [固定单条工厂构建](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L192-L239) · [固定工厂覆盖回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L979-L1001)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST 和 PostgreSQL 独立 Artisan 共 5 项通过。覆盖工厂状态顺序、显式及链式字段覆盖、工厂所属模型延迟、具名连接与枚举别名、双侧关系回读、新建子模型、工厂回调失败后的整组回滚。另有 21 项查询、模型和工厂消费者回归通过。实际 HTTP 回归首轮在默认测试线程栈上溢出，拆分普通创建和工厂创建的异步路径后，核心 5 项在默认栈上通过。独立工厂回归沿用 `RUST_MIN_STACK=16777216` 的测试线程栈设置。
- 独立 Rust 消费者编译三语工厂创建目标示例、带多态所属赋值的工厂目标，以及普通和多态所属模型工厂示例。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语构建及 18 项浏览器检查通过。批量工厂入口、创建构建器的后置工厂复用入口、多态中间表字段、macOS 和 REL-V01 仍待处理或验证。证据见 `target/tmp/rel-v01-wsl/lr03-factory-create-target/` 和 `target/tmp/rel-v01-wsl/lr03-factory-create-target-regressions/`。


## LR-03 工厂创建构建器复用模型

- 从 `master` 的 `7a2700ce7` 接续。固定 Laravel Rust 的工厂、工厂批次和工厂创建构建器以 `IntoModels` 接收模型、引用、向量和切片。工厂的默认所属模型能在覆盖前或后获得复用候选，同次创建的父子工厂共享候选。普通声明式创建调用 `.recycle()` 会提示从工厂开始。旧版的 `query/factory.rs` 只构造查询，无模型复用契约。OpenRust 复用现有连接匹配、工厂缓存及事务作用域，声明式工厂将所属模型缓存限定在本次创建范围。 [固定构建器复用](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L1094-L1114) · [固定前后置复用回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs#L405-L460)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST、PostgreSQL 独立 Artisan 和普通创建的失败契约共 6 项通过。工厂复用覆盖显式嵌套所属模型、前后置调用、普通工厂已有缓存、同次批量子工厂、连接筛选和默认回落创建。另有 21 项查询、模型和工厂消费者回归通过，独立工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立 Rust 消费者编译三语工厂示例、工厂批次切片输入，并拒绝标量复用参数。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点构建及 18 项浏览器检查通过。独立消费者复现批量工厂的类型化 `r#for` 入口缺口，保存于 `pending-typed-factory-parent.log`。该入口、多态中间表字段、macOS 和 REL-V01 仍待处理或验证。证据见 `target/tmp/rel-v01-wsl/lr03-factory-recycle/` 和 `target/tmp/rel-v01-wsl/lr03-factory-recycle-regressions/`。


## LR-03 工厂接受声明式所属关系方法

- 从 `master` 的 `933ad4977` 接续。固定 Laravel Rust 的 `Factory::for_` 对普通及多态所属关系接收方法值，接受已有具体模型的引用或所属工厂，同一批记录共享一个所属模型。旧版的 `query/factory.rs` 无对应模型工厂。OpenRust 沿用 `r#for` 和 `for_existing` 的公开命名与按连接缓存，并为 `r#for` 接入已有具体模型及其引用。关系方法先解析为描述符，生成和关联使用同一描述符。声明式 `BelongsTo` 描述符保留关系名，使工厂关联后能回填已载入字段。声明式多态关系在编译期校验模型属于枚举。 [固定工厂方法入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L124-L141) · [固定方法和输入契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L549-L662) · [固定多态批量用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L1032-L1074)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 SQLite HTTP POST、PostgreSQL 独立 Artisan 和既有失败契约共 6 项通过。实测普通所属方法、可选与必填多态方法、类型及外键回填、模型复用、批内生成一次、每条只解析一次方法值、显式覆盖跳过默认工厂、具名连接与跨连接拒绝。另有 21 项查询、模型和工厂消费者回归通过，独立工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立 Rust 消费者编译三语工厂示例，覆盖具体模型引用和所属工厂两种输入，并拒绝枚举外模型。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点构建及 18 项浏览器检查通过。独立消费者复现了批量 `has` 的类型化子关系方法缺口，记录于 `pending-typed-factory-child.log`。该入口、多态中间表字段、macOS 和 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-factory-parent-method/` 和 `target/tmp/rel-v01-wsl/lr03-factory-parent-method-regressions/`。


## LR-03 工厂接受声明式子关系方法

- 从 `master` 的 `61dd79d448a2c910941fb16c38e01d511b96cfde` 接续。固定 Laravel Rust 在单条与批量工厂及 `CreateBuilder::has` 接收子关系方法，为每个父模型创建指定数量的子记录并回填关系，单值关系要求工厂数量为一。旧版 `query/factory.rs` 无对应模型工厂。OpenRust 复用已声明的普通和多态关系及现有嵌套事务，解析一次方法值，绑定子记录外键和多态类型，并在父工厂的创建回调前回填父侧关系。关系方法触发单条或整批事务，已有事务使用保存点。既有显式描述符入口保留顺序写入契约。子模型的反向字段沿用声明式所属关系发现。工厂构建器继续共享回收池。 [固定子关系和构建器契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L987-L1093) · [上游单条写入事务](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L465-L497) · [上游批量写入事务](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L676-L746) · [固定多态用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L1080-L1108)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite 实际 HTTP POST、PostgreSQL 独立 Artisan 和两项失败契约共 7 项通过。覆盖普通和多态关系的单值及集合入口、每父批量数量、方法只解析一次、写入时重新绑定声明的外键、双向关系缓存、显式回收模型，以及创建构建器、单条和整批直接工厂的失败回滚。已有事务内校验保存点回滚保留本次创建以外的记录。首轮 HTTP 夹具在默认线程栈溢出，拆分独立的单值工厂用例后复验通过。另有 21 项查询、模型和工厂消费者回归通过，独立工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立消费者编译三语工厂示例，反向所属关系作为子工厂被编译器拒绝。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式和三语站点构建及 18 项浏览器检查通过。固定上游允许通过普通多对多方法挂接已有模型，独立消费者确认本地仍缺该方法的 `FactoryChild` 契约，证据见 `pending-factory-join-method.log`。中间表方法、多态中间表字段、macOS 和 REL-V01 仍开放。验收文件在 `target/tmp/rel-v01-wsl/lr03-factory-child-method/` 和 `target/tmp/rel-v01-wsl/lr03-factory-child-method-regressions/`，执行 `run-native.sh`、`run-consumer-gates.sh`、`run-windows-gates.ps1` 和 `run-docs.ps1`，通过构建守卫固定源码组合。


## LR-03 工厂通过多对多关系方法挂接模型

- 从 `master` 的 `eb5bc37c0fe753720645995dc894d60a4d596fa0` 接续。固定 Laravel Rust 通过多对多关系方法接收单条或批量工厂、已有模型及列表，支持中间表共享值和每个父模型从零计算的位置值。普通关系按输入顺序回填，类型化中间表按上游显式加载。旧版没有声明式工厂多对多入口。OpenRust 复用现有中间表键、列验证、时间戳、创建事务及挂接事件；保持既有描述符 `has_attached` 入口。新的 `has` 输入按关系类型校验，既有自动推断调用继续可用。只写过 `has::<Related>(...)` 的外部调用迁至 `has(...)` 或 `has::<Related, _, _>(...)`，仓内未发现这种显式调用。 [固定工厂输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L854-L1044) · [固定工厂文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/factories.md#L347-L407) · [固定工厂多对多用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 HTTP、独立 Artisan 和两项工厂失败契约共 7 项通过。实测生成模型、按输入顺序挂接已有模型、每个父模型从零计算位置值、普通中间表查询表达式、类型化中间表的显式加载和默认值、跨连接拒绝、唯一约束失败时父子记录一起回滚。表达式可用于普通中间表，自定义中间表模型需使用能供其回调读取的绑定值。另有 21 项既有消费者回归通过，独立工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 三语示例由独立 Rust 消费者编译。生成、切片、位置值及创建构建器原缺口探针转为通过，普通子关系拒绝已有模型列表，类型化中间表拒绝错误的列值类型。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式及三语站点 18 项浏览器检查通过。多态中间表的声明式字段及输入展开、macOS 和 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-factory-join-method/` 及 `target/tmp/rel-v01-wsl/lr03-factory-join-method-regressions/`。


## LR-03 声明式多态中间表关系

- 从 `master` 的 `e56869bfdaacd3fbb004de1065aca5ff63240e00` 接续。固定 Laravel Rust 用 `MorphKey<E>` 表示多态中间表的类型和主键，为字段生成指向同一行与枚举的类型标记，并由 `morph_to_many`、`morphed_by_many` 自动设置对应类型与主键列。核对旧版中间表写入，复用现有判别列、同步、时间戳与事务规则。声明保留行类型用于写入，省略字段的第二个泛型时读取普通模型。带行类型的关系在显式加载后读取 `join`。现有类型化查询及写入沿用 `JoinRelation` 的 `get(parent)`、`attach(parent, keys, values)` 和 `sync(parent, records, detach)`。 [固定多态键](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/morph.rs#L1294-L1444) · [固定中间表声明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L1480-L1525) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L951)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 HTTP、独立 Artisan 和失败契约共 7 项通过，另有 21 项消费者回归。覆盖同主键不同别名、双向带行和普通读取、自定义关联键、工厂挂接、位置值、直接关系创建、同步和附着筛选按类型隔离、数据库默认值和时间戳、`MorphKey` 序列化往返及未知别名拒绝。独立旧工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立消费者编译三语关系示例及原缺口探针，拒绝枚举外模型、错误的中间表行类型、可空多态键及手工赋值多态键。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点构建及 18 项浏览器检查通过。macOS 和 REL-V01 仍开放。证据见 `target/tmp/rel-v01-wsl/lr03-morph-join-fields/` 及 `target/tmp/rel-v01-wsl/lr03-morph-join-fields-regressions/`。


## LR-03 多对多链式查询与中间表结果

- 从 `master` 的 `12cb32b6d2164f69a8f3d9cf411180c3092b8bd7` 接续。固定 Laravel Rust 为多对多关系提供 `query()` 和 `joined()`，后者按关联行返回 `Joined<模型, 中间表行>`，提供筛选、排序、单行、按键、分页及游标。复用旧版中间表操作中沿用至今的绑定键规则、本仓关系分页的列投影和水合，以及模型写入的主键子查询；合并父键、关系筛选、多态类型和用户查询。构造失败延迟到查询执行并保留原因。 [固定关系查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L80-L105) · [固定 JoinedQuery](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/join_row.rs#L545-L730) · [固定链式更新消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L501-L528)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 HTTP、独立 Artisan 和既有失败契约共 7 项通过。覆盖中间表条件及 OR 分支限定更新、同主键不同多态类型隔离、已选择字段和中间表列、按键和无结果错误、两种分页、游标和预加载不兼容提示、移除原始 Pivot 后的序列化，以及未绑定查询切换连接后继续拒绝。首轮实测发现查询克隆变成了分离子查询，改用保留执行连接的快照后，三库及两个真实入口复验通过。另有 21 项消费者回归，旧工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立消费者编译三语文档示例及原 `query()`、`joined()` 缺口探针。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点与 18 项浏览器检查通过。其余关系方法的链式写入、macOS 和 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-joined-query/` 及 `target/tmp/rel-v01-wsl/lr03-joined-query-regressions/`。


## LR-03 绑定子关系的链式查询与创建

- 从 `master` 的 `bd4bd024e1b4c9b883b79a65fa975b9a1bdf4a98` 接续。固定 Laravel Rust 的一对多和多态一对多关系方法返回作用域查询，按父键及多态类型筛选结果，可继续排序、批量更新、删除和创建。原缺口由两个独立 `filter` 消费者的 E0599 确认。OpenRust 参考旧版 `6d1a8192` 的 `vendor/openrust/framework/src/database/eloquent/has_many.rs` 对父键关系的处理，沿用本仓描述符连接、组内谓词、模型回读和创建事务，新增 `HasMany`／`MorphMany` 的实例 `query()`、`filter`、`order_by`。查询上的类型化 `create()`、`create!`、`create_many` 使用绑定关系的身份；低层既有的 `get(parent)` 与 `create(parent, attributes)` 调用继续可用。 [固定关系筛选](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs#L1122-L1145) · [固定多态排序](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_morphs.rs#L441-L456) · [固定创建行为](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L772-L810)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过。两类关系均验证筛选排序、`OR` 分组更新和删除、其他父键数据保留、创建时覆盖输入的父键或多态类型，另覆盖未绑定关系拒绝、批量忽略冲突的所属模型输入及唯一键冲突时整批回滚。通过项目守卫编译和运行 `database_typed_eager` 等测试目标，另有 21 项消费者回归，独立旧工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 两个独立的上游形态探针和三语文档示例使用 Rust 1.95.0 编译。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点构建及 18 项浏览器检查通过。继续核对 `HasOne`／`MorphOne` 及其他关系类型、多值子关系的直接 `count()` 和无参数终结方法，另跟踪 macOS 本机及 REL-V01。证据位于 `target/tmp/rel-v01-wsl/lr03-bound-relation-query/` 和 `target/tmp/rel-v01-wsl/lr03-bound-relation-query-regressions/`。


## LR-03 绑定关系计数、类型化取值和单选写入

- 从 `master` 的 `6c23fe44c663c6be52f58bab22172afe5f22698b` 接续。固定 Laravel Rust 的作用域模型查询支持 `count()` 和按列类型返回的 `value`，`of_many` 候选选择先于调用方筛选。两个独立消费者先确认直接及筛选后的无参统计、`HasOne` 和 `MorphOne` 的链式入口缺失。参考旧版 `6d1a8192` 的 `vendor/openrust/framework/src/database/eloquent/has_many.rs` 中单选聚合与候选过滤，沿用本仓关系查询、低层取值解码、主键子查询和公开模型写入。使用关系构建器的既有显式列统计和动态取值时，迁到 `count_column(column)` 和 `value_column(column)`。仓内无须迁移的既有调用。普通和声明式模型构建器继续使用 `count(column)`、`value(column)`。 [固定统计](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L354-L363) · [固定类型化取值](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L429-L455) · [固定单选相关子查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L1806-L1887)
- Rust 1.95.0 的 WSL2 Ubuntu 24.04 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 及实际 TCP HTTP、独立 Artisan 等 7 项通过。覆盖同父键的不同多态类型、不同父模型、分组和分页计数、已绑定查询复用、区分无记录和数据库 NULL、单选筛选排除其他候选、单选更新与删除、关联创建及保留其他候选。首轮三库实测确认完整模型水合会要求未选出的主键，改为通过绑定查询直接解码单列。排名用例改用独立父记录，隔离不同数据库的主键序列后复验。另用项目守卫执行 21 项既有回归，独立旧工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立探针及三语示例使用 Rust 1.95.0 编译。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 应用组合编译、全仓格式、三语站点构建和 18 项浏览器检查通过。继续核对 `BelongsTo` 的直接 `sole()`、穿越关系、多值子关系剩余终结方法、单选声明条件同步与最小值并列顺序、macOS 和 REL-V01。证据见 `target/tmp/rel-v01-wsl/lr03-relation-terminals/` 和 `target/tmp/rel-v01-wsl/lr03-relation-terminals-regressions/`。


## LR-03 绑定所属关系查询

- 从 `master` 的 `775d3727ec45cf18f91df6cb4c86feb85d491fcc` 接续。固定 Laravel Rust 的 `BelongsTo` 根据当前模型外键构造所属模型查询，空外键为空查询，内联 `sole()` 要求恰有一条结果。独立消费者先确认 `sole` 和链式筛选缺失。参考旧版 `6d1a8192` 的 `vendor/openrust/framework/src/database/eloquent/belongs_to.rs` 对本地外键和所属键的映射，沿用本仓连接解析、关联条件分组和模型主键写入。`create()`、`create!` 和 `create_many()` 使用所属查询的连接，新建记录由调用方明确关联和保存。继续核对关系声明中的等值筛选能否写入创建默认值。 [固定所属查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L2006-L2035) · [固定所属模型消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs#L1218-L1234)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过，另有 21 项既有回归。合跑时 HTTP 首次触发既有 5 秒请求超时，隔离执行 3.69 秒通过，串行重跑通过。为所属关系增加独立 HTTP 验收入口并保留原请求超时，再按默认并发复验。覆盖空外键、失效外键、非唯一所属键、未绑定关系、具名作用域内保持已绑定模型的连接、类型化 NULL、排序及限制条件下的更新与删除、OR 隔离、创建后原关联保留。独立旧工厂回归沿用 `RUST_MIN_STACK=16777216`。
- 独立消费者和三语示例使用 Rust 1.95.0 编译。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点及 18 项浏览器检查通过。声明式穿越关系缺口由独立消费者确认，现有低层联结能力可复用，第二跳多态类型、第一跳声明条件及查询创建失败语义仍需接续验收。macOS 与 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-bound-owner/` 及 `target/tmp/rel-v01-wsl/lr03-bound-owner-regressions/`。


## LR-03 声明式穿越关系

- 从 `master` 的 `b0c334078a69bd2e96c75a25667aa2510237b8dc` 接续。独立消费者确认两个字段类型和宏入口缺失。固定 Laravel Rust 的声明绑定两条直接或多态子关系，继承两个关系的键和筛选，允许在单条穿越关系上显式选行，并为通过穿越关系创建提供中间关系提示。旧版 `6d1a8192` 中未发现可复用的穿越关系实现；本仓复用已注册的关系描述符和已有穿越联结、模型写入与预加载。声明式类型化列携带模型表名，模型查询使用别名时重新限定列，可区分中间和目标表的同名字段。既有查询闭包与新的条件表达式均可用作声明筛选。 [固定穿越关系教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/model-relationships.md#L285-L354) · [固定宏定义](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/relation.rs#L848-L872)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过。覆盖第一跳禁用记录、多态别名与父键隔离、第二跳筛选、同名列和表别名、选行与查询筛选顺序、存在计数、预加载、更新范围、拒绝单条与批量创建、失败信息指出第二跳。首轮 MySQL 拒绝测试表的物理列名 `rank`，在驱动关键词表核对为保留字后改为显式列映射并复验。
- 28 项消费者回归通过，含 `eloquent_relationships` 的 SQLite／MySQL 与 `model_fields`，独立旧工厂回归沿用 `RUST_MIN_STACK=16777216`。三语示例与原缺口探针使用 Rust 1.95.0 独立编译，所属关系和已选行关系拒绝作为第二跳。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式及 18 项三语浏览器检查通过。继续核对关系声明筛选的创建默认值及其他直接终结方法。macOS 和 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-declared-through/` 与 `target/tmp/rel-v01-wsl/lr03-declared-through-regressions/`。


## LR-03 关系声明筛选的创建默认值

- 从 `master` 的 `b8af7e975fb8e9faaf195be8d8b962b8cd1ab13d` 接续。独立消费者先复现通过 `approved_items()` 创建时缺少必填列。固定 Laravel Rust 从 AND 路径提取列与字面值的等值比较或肯定的 `IS NULL`。声明值覆盖显式的创建属性，多对多只从明确限定到中间表的列提取挂接默认值。旧版 `6d1a8192` 的 `with_pivot_value` 采用显式写入优先的约定，本批保留该入口原有顺序，并让声明筛选走独立的赋值路径。 [固定条件提取](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1295-L1326) · [固定创建与中间表用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_filters.rs#L445-L547)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过。覆盖显式值优先级、父键、空值、取反、OR 分支、调用时筛选、批量及嵌套创建、关系工厂和查询隔离。中间表消费者验收新增时覆盖显式值、已有关联的更新和解除边界、同步隔离、相同关联键的独立行、目标模型条件和关联存在查询。
- 独立 SQLite 消费者从必填列错误复验为成功。另有 28 项 SQL 模板、字段赋值、加密、认证、工厂和关系回归通过。三语示例用 Rust 1.95.0 独立编译。Windows 严格 Clippy 与 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点及 18 项浏览器检查通过。macOS 和 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-declared-filter-defaults/` 与 `target/tmp/rel-v01-wsl/lr03-declared-filter-defaults-regressions/`。

## LR-03 声明式多值子关系查询

- 从 `master` 的 `234f65b94935685cf15af13f8f83f3c4400e5373` 接续。独立消费者在旧版声明式方法上复现 `first()` 缺失及 `sole()`、`cursor()` 要求显式父模型。固定 Laravel Rust 的普通子关系返回绑定父模型的查询构建器。参考 OpenRust 旧版 `6d1a8192` 的 `vendor/openrust/framework/src/database/eloquent/has_many.rs` 对关系键和批量加载的处理，复用当前查询构建器和描述器。声明式 `HasMany` 与 `MorphMany` 方法直接返回 `ChildQuery`，既有显式父模型调用可通过 `descriptor()` 取得原始描述器，接受 `RelationBuilder` 的代码可继续使用 `query()`。关系查询直接使用 `with_attributes` 等构建器方法。 [固定关系宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/relation.rs#L403-L426) · [固定终结方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L466-L532)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过。验收覆盖 `first`、`sole`、类型化 `value`、`find`、分页、游标与空结果，包含父键、多态类型、声明筛选隔离和多行错误。定向运行发现具名工厂依赖旧描述器的具体类型，修复后具名工厂回滚、方法项工厂、预加载、类型化聚合、穿越关系及嵌套写入均经同一套实际消费者复验。
- 另有 28 项 SQL 模板、字段赋值、加密、认证、工厂和关系回归通过。独立消费者和三语示例用 Rust 1.95.0 编译。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点及 18 项浏览器检查通过。构建器方法沿用 OpenRust 当前的所有权签名，上游查询借用及复用行为随查询构建器继续核对。单值子关系的直接 `sole` 缺口由相同独立消费者复现。macOS 和 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-bound-many-terminals/` 与 `target/tmp/rel-v01-wsl/lr03-bound-many-terminals-regressions/`。

## LR-03 声明式单值子关系查询和选行

- 从 `master` 的 `ae013aa2f9a73323259e985dd30bf6780aada20d` 接续。独立消费者复现 `HasOne` 和 `MorphOne` 的 `sole()` 要求显式传入父模型。固定上游返回已绑定的普通查询构建器，直接 `#[has_one]` 支持 `latest_of_many`、`oldest_of_many` 和 `of_many`。参考旧版 `6d1a8192` 的 `vendor/openrust/framework/src/database/eloquent/has_many.rs` 对候选约束及并列主键的处理。复用当前的 `ChildQuery` 和相关子查询。类型化声明筛选限制候选记录，调用时追加的筛选作用于已选行。直接更新沿用 OpenRust 单值关系至多一行的约定，并尊重显式的零行限制。 [固定单值关系教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/model-relationships.md#L230-L266) · [固定查询生成](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/relation.rs#L403-L426)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过。覆盖 `sole()` 的空结果和多行错误、游标、多态类型隔离、按主键或列选行、空值排除、并列规则、预加载、筛选赋值、零行和单行更新。
- 两种单值关系的独立消费者和三语示例用 Rust 1.95.0 编译，已选行的普通关系作为第二跳时由编译器拒绝。另有 28 项 SQL 模板、字段赋值、加密、认证、工厂和关系回归通过。临时验收镜像经离线计数修复和完整性检查，单次挂载下再次核对源码、`Cargo.lock` 并复跑验收。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点及 18 项浏览器检查通过。穿越关系的其余直接终结方法、查询借用语义、macOS 本机及 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-bound-one-terminals/` 与 `target/tmp/rel-v01-wsl/lr03-bound-one-terminals-regressions/`。

## LR-03 绑定穿越关系查询与选行

- 从 `master` 的 `a1ef890d53ca600e8ba35754c1820b680643776f` 接续。独立消费者复现穿越关系的 `sole()` 和 `cursor()` 要求再次传入父模型。固定 Laravel Rust 的声明式穿越实例方法返回已绑定查询，选行时应用关系声明中的筛选，模型创建失败时指出应使用的第二跳。旧版 `6d1a8192` 的模型关系目录未找到穿越描述器。本批复用当前 `ChildQuery`、两跳联结和创建拒绝入口。类型化声明筛选随中间表和目标表别名解析并参与排序候选，调用方筛选在选行后生效。 [固定穿越教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/model-relationships.md#L333-L354) · [固定选行与查询源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/relation.rs#L1861-L1899)
- Rust 1.95.0、WSL2 Ubuntu 24.04 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP、独立 Artisan 和既有失败契约共 7 项通过。覆盖直接 `sole()`、`find()`、游标、分页、显式父模型查找、两张表分别排除排名更高的候选、预加载、存在条件、更新隔离及单条和批量创建拒绝。初次并发执行的 `/api/declared-writes` 触发既有 5 秒请求超时，保留原阈值后串行复跑同一快照全部通过。
- 另有 28 项 SQL 模板、字段赋值、加密、认证、工厂和关系回归通过。独立消费者和三语示例用 Rust 1.95.0 编译，已选行的普通关系作为第二跳仍由编译器拒绝。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点及 18 项浏览器检查通过。查询借用语义、macOS 本机及 REL-V01 继续跟踪。证据见 `target/tmp/rel-v01-wsl/lr03-bound-through-terminals/` 与 `target/tmp/rel-v01-wsl/lr03-bound-through-terminals-regressions/`。

## LR-03 绑定多对多查询与中间表写入

- 从 `master` 的 `b24492afd673ac6bfed397ccee397869811fb6f1` 接续。独立消费者复现模型方法的 `get()` 要求父模型且没有直接 `count()`。固定 Laravel Rust 的多对多模型方法已绑定父模型，直接读取关联模型，通过 `joined()` 读取类型化中间表行，支持传入模型、键、列表及中间表值。复查旧版 `6d1a8192` 的 `vendor/openrust/framework/src/database/eloquent/belongs_to_many.rs`，复用当前关系的声明筛选、类型化中间表、事务和生命周期。 [固定多对多关系实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L76-L358)
- 普通及正反向多态声明方法返回 `ManyToMany`。保留静态具名装配使用的原描述器，显式父模型调用可使用 `descriptor()`。批量挂接按列形状在同一事务中写入，`update_join_row` 在空列值时不执行更新。上游 `SyncChanges` 的强类型键、普通中间表的表达式列值、直接借用查询终结方法及任意查询回调的写入范围仍待逐项核对。macOS 和 REL-V01 继续跟踪。
- WSL2 Linux x86_64、Rust 1.95.0 的 `database_typed_eager` 共 7 项通过，含 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP、独立 Artisan 和已有失败契约。覆盖模型、键及列表输入，类型化与字面值写入、声明筛选和多态类型隔离、重复键引起的跨列形状整批回滚、空更新时间戳、具名及类型化预加载和工厂。
- `eloquent_factories` 和 `eloquent_relationships` 共 9 项回归通过，含 SQLite、MySQL、写库读取及种子重现。独立消费者和三语示例用 Rust 1.95.0 编译。Windows 严格 Clippy、`sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式、三语站点及 18 项浏览器检查通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-terminals/` 和 `target/tmp/rel-v01-wsl/lr03-bound-join-terminals-regressions/`。

## LR-03 绑定多对多查询终结方法与借用键

- 从 `master` 的 `50ab3662f` 接续。独立消费者复现直接 `sole()` 仍要求父模型，`filter()` 缺少绑定入口，`detach(&key)` 缺少借用整数转换。固定上游的 `ManyToMany::query` 返回模型查询，`Deref` 允许调用借用终结方法；消耗构建器的筛选先取 `query()`。本地复用 `RelationBuilder`，在绑定入口支持筛选、排序、预加载和限额，直接读方法返回独立于原父模型借用的查询结果。旧版 `6d1a8192` 的中间表筛选继续由现有描述器提供。 [固定多对多查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L76-L124) · [固定 `sole` 和类型化列值](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L430-L475)
- 迁移绑定 `query().count("*")` 到 `query().count()`，显式列计数用 `count_column(name)`。`value()` 按模型列或中间表列的类型解码。借用 `i64`、`bool`、`String` 与 `Value` 与其拥有值共用数据库值转换。其余上游键类型绑定、泛型同步键和普通中间表表达式写入仍在待办。
- WSL2 Linux x86_64、Rust 1.95.0 的 `database_typed_eager` 共 7 项通过，含 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 及独立 Artisan。覆盖 `sole` 的零行和多行错误、声明与临时筛选交集、分页、限额计数、借用键读取及解除挂接、多态类型隔离和类型化中间表取值。独立消费者验证 `sole()` 返回的 Future 可在父模型释放后运行，三个语言版本的示例均通过编译。Windows 最低工具链严格 Clippy、扩展组合编译、全仓格式、三语站点构建和 18 项浏览器检查通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-query/`。
- `eloquent_factories` 与 `eloquent_relationships` 的 SQLite／MySQL 回归共 9 项通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-query-regressions/`。
- 下一批独立 SQLite 消费者已复现普通中间表的 `attach` 和 `update_join_row` 拒绝表达式，同一关系的字面值挂接成功。工厂已有普通中间表表达式插入实现，可用于接续。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-expressions/baseline.log`。

## LR-03 普通中间表表达式写入

- 从 `master` 的 `8402ad6e4` 接续。独立 SQLite 消费者复现普通中间表的绑定 `attach` 和 `update_join_row` 拒绝表达式。固定上游的 `Values` 随每个键传入批量插入与更新，`sync` 和 `toggle` 同样保留每键赋值。复用本地工厂表达式写入、查询写入器和中间表作用域，统一 `attach`、`update_join_row`、`sync` 与 `toggle` 的赋值路径。沿用本地中间表事务、时间戳、默认值和关系筛选。 [固定多对多写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L149-L442)
- 普通中间表由数据库计算表达式。自定义中间表模型继续应用字面值、转换和生命周期事件。受保护的所有者键、关联键和多态列不可作为赋值目标。表达式同步按实际数据库写入结果报告变更；普通字面值继续使用现有空值安全比较。
- Rust 1.95.0、WSL2 Linux x86_64 的 `database_typed_eager` 共 7 项通过，覆盖 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 和独立 Artisan。覆盖批量表达式与绑定、受保护列、另一个关系筛选范围的记录隔离、失败后的挂接与同步回滚，以及原有字面值和时间戳。独立 SQLite 消费者逐项执行四种表达式写入。Windows 严格 Clippy、扩展组合编译、全仓格式、三语示例编译、站点构建和 18 项浏览器检查通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-expressions/`。
- `eloquent_factories` 和 `eloquent_relationships` 的 SQLite／MySQL 回归共 9 项通过，包含自定义中间表模型事件、字面值赋值和工厂创建。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-expressions-regressions/`。
- 下一批已经复现声明式整型模型的 `sync(...).attached` 返回 `Vec<Value>`，固定上游使用模型的关联键类型。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-typed-keys/baseline.log`。

## LR-03 多对多同步的类型化关联键

- 从 `master` 的 `5e319e791` 接续。独立声明式消费者复现整型关联主键的 `sync(...).attached` 仍返回 `Vec<Value>`。固定上游的 `sync`、`toggle` 都返回关联主键类型的 `SyncChanges<K>`，切换的 `updated` 为空。旧版只在原生模型关系中维护数据库值变化集合。当前复用 `#[model]` 已生成的键类型和 `QueryDecode`，保持原有中间表事务、事件及字段写入顺序。 [固定同步结果与原生方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L66-L321)
- 声明式关联的调用方迁移为模型主键值，例如整型直接比较 `i64`。保留显式父模型接口和未声明类型化主键的手写模型的 `Value` 结果。整数及其借用使用与模型一致的数据库值转换。关联键在写入事务内解码，范围错误使整批回滚。编码仍由现有模型值接口提供，其余键类型输入和范围裁决继续跟踪。
- WSL2 Linux x86_64、Rust 1.95.0 的 `database_typed_eager` 共 7 项通过，覆盖 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 TCP HTTP 和独立 Artisan。实测 `i64`、借用 `i16`、保留前导零的文本键、手写模型原始键以及越界转换后的整批回滚。原负例和三语示例已用最低工具链编译，三语站点构建、18 项浏览器检查、全仓格式和 Windows 严格 Clippy 通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-typed-keys/`。
- `eloquent_factories` 与 `eloquent_relationships` 共 9 项 SQLite／MySQL 回归通过。Windows 最低工具链通过 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 扩展组合编译。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-typed-keys-regressions/` 和本批编译日志。
- 独立 SQLite 消费者复现下一批写入范围缺口。回调将查询限定为一个链接后，`sync` 仍移除了范围外的另一个链接。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-callback-scope/baseline.log`。

## LR-03 多对多查询回调的写入范围

- 从 `master` 的 `76c0795c7f20ab11a22d1ad1c4c255e7e32cc39e` 接续。固定 Laravel Rust 对有查询回调的多对多关系，以回调筛选出的关联键为现有链接集合。`sync` 与 `toggle` 据此计算变化，`detach` 与 `update_join_row` 只处理输入键和现有链接的交集。旧版 `6d1a8192` 将关联查询和中间表写入分别装配。OpenRust 在写入事务内按关联查询选键，再应用现有所有者、多态类型及中间表条件。区分同键的中间表行时使用中间表条件。`sync` 与 `toggle` 可尝试挂接范围内尚未链接的输入键，写入失败会回滚。 [固定选键和写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L366-L440)
- Rust 1.95.0、WSL2 Linux x86_64 的 `database_typed_eager` 共 7 项通过，覆盖 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 和独立 Artisan。实测回调排序与限额、范围外的更新和移除、重复键冲突回滚，以及同一写入事务读取未提交状态。独立 SQLite 消费者复验原始缺口。Windows 严格 Clippy、扩展组合编译、全仓格式、三语示例编译和 18 项浏览器检查通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-callback-scope/`。
- `eloquent_factories` 与 `eloquent_relationships` 的 SQLite／MySQL 回归共 9 项通过，覆盖自定义中间表模型的范围外链接保留、枚举转换、生命周期事件和工厂挂接。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-callback-scope-regressions/`。
- 下一批独立消费者已复现声明式 UUID 和 ULID 模型的直接及借用关联键无法传入 `attach`、`sync`、`toggle`，UUID 无法传入 `find`。证据见本批 `typed-identifier-baseline.log`。

## LR-03 多对多 UUID 与 ULID 关联键

- 从 `master` 的 `eaea4185fcef534d81637e04a130cdf832a4b9f3` 接续。固定 Laravel Rust 的模型宏为所属的具体主键及其借用生成 `IntoKeys`。旧版多对多描述器按数据库值读写关联键。OpenRust 在现有值转换入口补入 `Uuid`、`Ulid` 及其借用，复用 `IntoJoinKeys`、类型化结果解码和 SQL 参数绑定，保留既有字符串及数据库值调用。SQLite 和 MySQL 使用文本列，PostgreSQL 的 UUID 列沿用驱动原生绑定，ULID 使用文本列。 [固定模型宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L473-L489) · [固定关联键集合](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L582-L692)
- Rust 1.95.0 守卫下构建 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`，依产物清单运行 7 项。WSL2 Linux x86_64 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 和独立 Artisan 均通过。覆盖拥有与借用键、键切片、同步结果、查找、挂接、解除挂接以及无效 UUID 写入回滚。独立消费者编译覆盖 `update_join_row`，三语示例编译、站点构建、18 项浏览器检查、全仓格式、Windows 原生严格 Clippy 和扩展组合编译通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-identifier-types/`。
- `eloquent_factories` 的 3 项、`eloquent_relationships` 的 6 项及 `database_query_template` 的 6 项全部通过。实际驱动覆盖 SQLite、MySQL 和 PostgreSQL，含 MySQL 的二进制与无符号绑定，以及 PostgreSQL 的原生数组和事务内读取。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-identifier-types-regressions/`。
- 下一批独立编译复现已绑定关系的 `find_or_fail` 与 `find_many` 都落到显式父模型描述器，额外要求父模型参数。固定 Rust 通过关联查询提供两个方法。证据见本批 `bound-lookup-baseline.log`。自定义主键类型及其余直接终结方法继续核对。

## LR-03 绑定多对多主键查找

- 从 `master` 的 `776b1f7b76bd2061a50c8b7d3316e4246e0726c4` 接续。固定 Laravel Rust 通过 `ManyToMany` 对关联 Builder 的解引用提供 `first_or_fail`、`find_or_fail` 和 `find_many`。旧版多对多关系提供中间表加载和写入，未找到这三个同名入口。本地原描述器的 `find_or_fail` 和 `find_many` 要求调用者显式传入父模型。本批在绑定查询上直接提供三个入口，单条查找沿用既有模型未找到错误。批量查找在限定的关联主键列上绑定输入，沿用关系筛选和查询排序，返回本地 `Collection`。空键列表不查询数据库。需要继续传入显式父模型的调用方改用 `descriptor()`。 [固定关联查询装配](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/many_to_many.rs#L532-L538) · [固定查询方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L341-L404)
- 独立消费者及三语示例均用 Rust 1.95.0 编译通过。三语站点、18 项浏览器检查、Windows 严格 Clippy 及 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-lookups/`。
- 守卫下构建 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`，依产物清单运行 7 项。WSL2 Linux x86_64 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 和独立 Artisan 均通过。覆盖范围内外的主键、重复键、空列表、回调限额、UUID 键列表和真实 HTTP 的 404 响应。
- `eloquent_factories` 的 3 项、`eloquent_relationships` 的 6 项和 `pagination_on_` 的三库 HTTP 回归全部通过，后者复验显式传入父模型的直接与多态描述器。全仓格式通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-lookups-regressions/`。
- 下一批独立编译复现已绑定关系缺少类型化 `pluck`，且直接 `cursor_paginate` 落到显式父模型描述器。证据见本批 `bound-projections-baseline.log`。

## LR-03 多对多单列读取与游标分页

- 从 `master` 的 `99ce76525a90b3da1f9e7c301a7868fd7e7dfeee` 接续。固定 Laravel Rust 的关联查询提供类型化 `pluck`，允许读取中间表列并保留空值。游标分页默认按模型主键排序，联结表排序列单独投影以生成游标。旧版多对多关系主要提供中间表水合，未找到对应的绑定单列读取或游标方法。本批让关系直接提供 `pluck`、`cursor_paginate` 和 `cursor_paginate_with`。链式查询增加 `pluck_typed`，原有原始值 `pluck` 沿用既有返回和转换。模型游标复用既有分页和水合入口，内部携带联结排序键，返回模型时移除临时投影。原有显式父模型分页继续由 `descriptor()` 提供。 [固定单列查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L405-L454) · [固定游标查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L242-L304) · [固定联结排序投影](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L140-L158)
- Rust 1.95.0 构建 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`，依产物清单运行 7 项。WSL2 Linux x86_64 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 和独立 Artisan 均通过。覆盖关联模型列、中间表列、空值、空集合、解码错误、排序别名、中间表与模型双列排序、向前及向后翻页、临时列隐藏、零页长和空排序值。独立消费者、三语示例编译、站点与 18 项浏览器检查、全仓格式、Windows 严格 Clippy 和扩展组合编译通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-projections/`。
- `eloquent_factories` 的 3 项、`eloquent_relationships` 的 6 项及 `pagination_on_` 的三库 HTTP 回归通过，复验已有原始查询、模型查询和显式多对多游标。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-projections-regressions/`。
- 下一批消费者已复现使用 `#[derive(Newtype)]` 的声明式主键切片无法直接传给 `sync`。证据见本批 `bound-newtype-key-baseline.log`。剩余直接查询契约和其他自定义模型键继续核对。

## LR-03 声明式 Newtype 关联键

- 从 `master` 的 `fb7bf1b4a3beb6c73fcda65af9481bd71a64f2b3` 接续。固定 Laravel Rust 的模型宏为具体主键及借用生成关联键输入。旧版多对多写入基于数据库值。本批让 `#[derive(Newtype)]` 按内层类型转发 `database::Value` 转换，复用绑定关系写入和查询已有的键转换，两种输入所有权都保留 `SyncChanges<K>` 的具体主键类型。现有 `QueryParameter` 和 `QueryDecode` 实现继续适用于没有 `Value` 转换的内层类型。派生的转发依据内层字段，已为同一包装类型手写等价 `From` 转换的调用方可删除重复实现。 [固定 Laravel Rust 主键输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L473-L489)
- 原 `Newtype` 切片编译探针和三个语言的实际示例均用 Rust 1.95.0 编译通过。三语站点和 18 项浏览器检查通过。Windows 最低工具链严格 Clippy 覆盖模型、验证和 SQL 标量派生，实际应用以 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-newtype-key/`。
- 守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`，按产物清单运行 7 项。WSL2 Linux x86_64 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、TCP HTTP 及独立 Artisan 均通过。实测内层字符串的前导零保留、拥有与借用键、借用切片、同步结果、主键查找、中间表更新、解除挂接、切换及重复键冲突导致的整批挂接回滚。全仓格式通过。
- `eloquent_factories` 的 3 项、`eloquent_relationships` 的 6 项和 `database_scalar_derives` 的 4 项通过。标量回归在三库及独立 PostgreSQL Artisan 实测 `Newtype<Option<i64>>` 仍可通过类型化 SQL 绑定并解码。首轮串行 Artisan 回归中，子进程以 0 退出，`libtest` 将测试名前缀和成功标记写在同一行。改为检查行尾标记并保留子进程退出和标准错误校验后，串行回归全部通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-newtype-key-regressions/`。
- 下批已复现带字符串序列化值的声明式 `#[derive(Enum)]` 主键切片仍无法传入绑定 `sync`。证据见本批 `bound-enum-key-baseline.log`。

## LR-03 声明式枚举关联键

- 从 `master` 的 `ed4c305e1a84b893127058b4b4fa00c0bbad4c8c` 接续。固定 Laravel Rust 的声明式模型用具体主键和借用选择中间表记录，旧版关系用数据库值维护中间表。OpenRust 将枚举的可失败值转换接入绑定关系写入、查找和中间表结果查找，沿用 SQL 模板已有的字符串序列化规则。包括 Serde 重命名在内的数据库表示由序列化值决定。已有 `Into<Value>` 调用通过标准库的无失败 `TryInto` 实现继续适用。整组键先完成转换，错误向调用方返回，写入阶段随后才开始。 [固定主键输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L473-L489) · [固定枚举绑定](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/database/src/binding.rs#L83-L129)
- 原绑定枚举切片消费者和三个语言的指南示例均以 Rust 1.95.0 编译通过。全仓格式、三语站点及 18 项浏览器检查通过。Windows 严格 Clippy 和 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 扩展组合编译通过。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-enum-key/`。
- 构建命令为 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`。在 WSL2 Linux x86_64 以 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 TCP HTTP 和独立 Artisan 运行 7 项通过。覆盖 Serde 重命名、拥有键与借用切片、关联查找和 `joined()` 中间表查找、同步结果、更新、切换、解除挂接、非文本编码错误以及无效批次保留已有链接。
- `eloquent_factories` 的 3 项、`eloquent_relationships` 的 6 项和 `database_scalar_derives` 的 4 项通过，复验原有模型输入、普通值输入、类型化 SQL 对标量枚举的编解码错误，以及独立 Artisan。证据见 `target/tmp/rel-v01-wsl/lr03-bound-join-enum-key-regressions/`。
- 后续编译探针复现直接模型 `Entry::query().find_or_fail(key)` 和声明列 `Entry::id.eq(key)` 仍要求不可失败的值转换。证据见本批 `model-enum-key-baseline.log`。

## LR-03 模型枚举主键的直接查询

- 从 `master` 的 `e932f53b84ed43cde4ee01cba272bd1907417924` 接续。固定 Laravel Rust 的模型单键查找和声明列等值条件使用同一套可比较值，其中包括借用键。旧版查询构建器的比较由普通绑定值和显式 SQL 表达式区分。本批复用枚举的文本编码，让 `find`、`find_or_fail`、`find_or`、`find_or_new` 和声明列 `eq` 接受可失败转换，同时保留正确的类型约束及原有普通输入。等值条件继续返回可组合的 `Conditions`。条件错误保留原编码失败，在编译 SQL 时传播，`make` 与带无效声明筛选的中间表写入也会在持久化前拒绝。直接实现隐藏 trait `IntoColumnValue` 的实现方需让 `into_binding` 返回 `DatabaseResult<Value>`。 [固定模型查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L352-L389) · [固定列等值](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L158-L173) · [固定借用值约束](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L629-L651)

- 在守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`，从产物清单运行 7 项。WSL2 Linux x86_64 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 及独立 Artisan 均通过。验证拥有与借用键、Serde 重命名、缺失主键、编码错误不触发 `find_or` 回调、`OR` 和 `NOT` 下保留编码错误，以及无效筛选阻止构造模型、删除记录和新增链接。
- 独立模型消费者和三语指南示例使用 Rust 1.95.0 编译通过。全仓格式、三语站点及 18 项浏览器检查通过。Windows 严格 Clippy 和 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 扩展组合编译通过。证据见 `target/tmp/rel-v01-wsl/lr03-direct-enum-query/`。
- 以 `cargo test --locked --offline -p openrust-framework --test eloquent_factories --test eloquent_relationships --test database_scalar_derives --no-run` 构建后，按清单运行工厂 3 项、关系 6 项及标量派生 4 项，全部通过。证据见 `target/tmp/rel-v01-wsl/lr03-direct-enum-query-regressions/`。当批变更文件未触发品牌检查，全仓扫描仍报告其他 26 个文件的 44 条既有标记。
- 编译探针复现模型 `find_many(&[EntryKey])` 仍要求 `&[Value]`，声明列尚无上游的 `ne`。后续批量键接口须考虑已有的未标注类型空切片和混合 `Value` 调用。证据见 `model-enum-list-baseline.log`。 [固定模型批量查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L380-L389) · [固定列比较](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L175-L223)

## LR-03 声明列比较与批量模型主键

- 从 `master` 的 `34df4666e77bf9e72e2a002a5744fda501c6b2a6` 接续。固定 Laravel Rust 的声明列比较既接收类型相容的值和列，也接收查询构建器产生的标量子查询。成员条件接收相容值的迭代器或单列查询。旧版查询契约也区分绑定值、列和显式查询表达式。OpenRust 复用实际查询构建器的操作数、空值安全等值和子查询装配，保留绑定顺序、方言和连接检查。列条件在模型查询中仍可组合。 [固定列比较与成员契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L158-L223)
- 模型 `find_many` 和 `find_many_or_fail` 接收可转换为绑定值的键迭代器，保留当前查询顺序、重复键归并和自定义投影。模型查询的未标注空列表或混合 `.into()` 表达式迁移至 `find_many_values` 或 `find_many_values_or_fail`。对直接转换 `Option<MorphType<_>>` 到 `Value` 的调用方，使用 `Value::try_from` 或用 `map_or` 为 `None` 指定 `Value::Null`。声明列和现有模型更新入口继续接受多态的可空类型。 [固定批量查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L380-L389)

- 首轮三库实测发现声明式枚举模型的默认键元数据会进入整数列表优化，令枚举列表生成 `in (0, 0, 0)`。批量过滤现按声明式非自增键的实际绑定值编译。手写整数模型和声明式自增整数模型继续使用整数列表路径。初轮失败样本保存在 `runtime-before-key-type-fix.log`。
- Rust 1.95.0 在守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test eloquent_scopes --no-run`。WSL2 Linux x86_64 以 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 TCP HTTP 和独立 Artisan 运行类型化查询 7 项全部通过。覆盖借用枚举切片、批量查找的重复键和缺失键、空值比较、跨列区间、单列与标量子查询、成员条件的空列表以及无效枚举阻止删除。
- Rust 1.95.0 的 Windows 严格 Clippy 及应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译通过。三语的六个 Rust 示例和两个独立消费者编译通过，三语站点和 18 项浏览器检查通过。全仓格式通过。证据见 `target/tmp/rel-v01-wsl/lr03-column-conditions/`。
- 另经守卫构建并执行 `eloquent_factories` 3 项、`eloquent_relationships` 6 项、`database_scalar_derives` 4 项及 `eloquent_scopes` 6 项。作用域包括 SQLite 全集 4 项，以及 MySQL 和 PostgreSQL 各 1 项固定消费者回归，覆盖混合数据库值、空切片、主键缺失和自定义投影。19 项全部通过，见 `target/tmp/rel-v01-wsl/lr03-column-conditions-regressions/`。本批变更文件未触发品牌检查，全仓扫描仍报告其他 26 个文件的 44 条既有标记。
- WSL 首次生成归档时隔离 ext4 卷空间不足。核对项目归属和进程占用并持 Cargo 锁后，只回收该卷内 14 个已过期的测试可执行文件，可用空间实测从 541,802,496 字节增至 3,399,417,856 字节。锁 inode 保留，见 `storage-recovery.log`。
- 后续独立探针复现声明列仍缺少 `count`、`count_distinct`、`sum`、`avg`、`min`、`max` 投影入口。证据见 `windows-model-column-aggregate-probe.log`。 [固定声明列聚合](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L257-L285)

## LR-03 声明列聚合与模型单列子查询

- 从 `master` 的 `ed2add726afa2cffde4874a006618766f736e413` 接续。固定 Laravel Rust 的声明列将 `expr`、`count`、`count_distinct`、`sum`、`avg`、`min`、`max` 作为查询表达式，并用 `select_column` 将模型查询变成列比较或成员测试的子查询。旧版子查询使用共享查询节点和附加绑定。本批沿用现有方言编译器、别名限定和绑定顺序。 `select_column` 应用模型作用域后替换投影为单列，作用域错误通过现有 `DatabaseResult` 返回。 [固定声明列表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L252-L285) · [固定模型单列入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L476-L490) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_queries.rs#L40-L75)

- Rust 1.95.0 在守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test database_query --no-run`。WSL2 Linux x86_64 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 TCP HTTP 和独立 Artisan 的 7 项模型运行时测试通过。覆盖六种模型聚合、重复值与空值、别名和表前缀、作用域、成员子查询、替换原投影、空集结果和非法别名。已有底层聚合投影分别在三库运行 1 项通过。
- 三语实际示例及独立模型消费者均以 Rust 1.95.0 编译通过。三语站点构建、两种站点前缀的 6 项片段验证及 12 项通用浏览器检查通过。Windows 最低工具链严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译和全仓格式通过。证据见 `target/tmp/rel-v01-wsl/lr03-declared-column-projections/` 及其 `-regressions` 目录。
- 独立编译探针确认声明式查询的 `value` 和 `pluck` 仍返回数据库原始值，`Db` 缺少接受多个模型查询的 `union` 与 `union_all`，现有链式合并入口仍可用。后续核对合并后的类型化单列读取、排序和分页。证据见 `model-union-projection-baseline.log`。 [固定模型 UNION 消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_queries.rs#L78-L105)

## LR-03 模型 UNION 与类型化单列读取

- 从 `master` 的 `c4ae47e43784abd3f2693283f2c3f205f5c5e621` 接续。固定 Laravel Rust 的 `union`、`union_all` 接收同类查询列表，保留分支内的排序、限制和偏移。外层子句作用于合并结果，模型结果按第一条查询的预加载配置读取。旧版以共享查询节点和冻结绑定处理 UNION。本批在 `Db` 公开入口复用现有子查询来源校验与 UNION 编译器，为合并结果建立外层查询，各模型分支先应用各自作用域。空输入及装配错误在返回 `DatabaseResult` 时报告。已有链式 UNION 入口继续使用既有契约。 [固定 UNION 入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L76-L127)
- 声明式模型查询的 `value` 和 `pluck` 对声明列使用 `QueryDecode`，以 `Some(None)` 表示可空列的 SQL NULL。原始列名或查询表达式继续使用模型访问器、转换和回调。原先将声明列作为原始值读取的调用使用 `value_column` 或 `pluck_values`，自定义的原始列转换可先显式转换为查询列。已有绑定关系的类型化入口保持原签名。 [固定单列读取](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L404-L449) · [固定模型消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_queries.rs#L78-L105)

- 首轮三库消费者触发声明模型的原始单值读取错误。单字段默认投影缺少水合所需的主键。读取声明列原始值时默认选择限定后的模型字段，再由模型访问器取值。调用方的显式投影依现有规则处理。首轮失败保存在 `runtime-before-raw-value-fix.log`。
- Rust 1.95.0 在守卫下执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test database_query --test eloquent_scopes --no-run`。WSL2 Linux x86_64 以 SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 TCP HTTP 和独立 Artisan 运行 7 项模型测试全部通过。覆盖 UNION 去重、UNION ALL 保留重复行、分支限制、外层排序与偏移、各模型作用域、第一分支的关联预加载、空列表、可空列、无匹配行、零限制以及原始值读取。三库另运行 3 项底层聚合和 6 项模型作用域回归，全部通过。
- 三语示例和独立模型消费者编译通过。三语站点构建、两种站点前缀的 6 项片段检查和 12 项浏览器通用检查通过。Windows 严格 Clippy、应用 `sanctum,webhook-client,webhook-server,content-moderation,telescope` 组合编译、全仓格式与差异检查通过。证据见 `target/tmp/rel-v01-wsl/lr03-model-union-projections/` 及其 `-regressions` 目录。
- 后续独立编译探针复现分组聚合入口的签名差异。当前 `group_by` 需要字符串列切片，`having` 仍需列名、运算符和值三个参数。固定上游接收分组表达式和组合条件。证据见 `grouped-aggregate-baseline.log`。 [固定分组与聚合条件](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L516-L529)

## LR-03 分组表达式与组合 HAVING

- 从 `master` 的 `815e4025f5f754ea495364bf5aabbaad166b8380` 接续。固定 Laravel Rust 允许表达式分组和组合 HAVING 条件，支持可选条件，分组后的 `exists` 和 `count()` 使用结果行语义。旧版按受信列分组并提供等值 HAVING。本批在底层与模型构建器复用原有列表达式、条件树和独立的 GROUP BY／HAVING 绑定。三参数的列名比较迁移到 `having_column`，原有 OR、嵌套和原始 SQL 入口保留。 [固定分组和 HAVING](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L516-L529) · [固定可选条件](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1410-L1444)
- 分组查询的隐式存在性投影以常量表示每个分组，避免从联结表选取未分组的列。声明式模型的 `count()` 统计返回行或分组，指定列使用 `count_column`。手写模型的结果行计数可显式使用 `count_rows`。模型行计数沿用聚合方言和执行回调，并消除普通查询的重复查询前回调。 [固定计数与存在性](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L339-L366) · [固定分组模型消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_queries.rs#L146-L185)
- Rust 1.95.0 在 WSL2 Linux x86_64 通过构建守卫运行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse --test database_typed_eager --test database_query --test eloquent_scopes --test query_bindings --test query_parity --test storage --no-run`。SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 TCP HTTP 和独立 Artisan 的 7 项模型用例通过，覆盖组合谓词优先级、绑定次序、分页边界、分组联结和查询前回调只执行一次。另有 17 项底层聚合、Eloquent 作用域、旧 HAVING 与绑定回归及 3 项实际 Pulse SQLite 存储用例通过。
- Windows Rust 1.95.0 严格 Clippy 和全仓格式检查通过。应用 `cargo check` 覆盖默认关闭、单独启用 `pulse` 和六项 feature 组合 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse`。六处三语示例及独立查询消费者用 Rust 1.95.0 编译通过。三语站点构建及两种站点前缀的 18 项浏览器检查通过。变更文件无品牌检查新增项，全仓仍有 26 个既有文件的 44 项发现。验收证据位于 `target/tmp/rel-v01-wsl/lr03-grouped-aggregate-conditions/` 及同级 `lr03-grouped-aggregate-conditions-regressions/`。
- 精确快照复验期间宿主盘触及 32 GB 停线。构建守卫等待构建退出，锁定 9 个 Cargo profile，保持锁文件 inode 并保留数据库、源码和验收日志。实测可用空间从 31.84 GB（29.65 GiB）恢复至 53.40 GB（49.74 GiB），净释放 21.57 GB（20.08 GiB）。记录见 `target/tmp/build-guard-events.jsonl`。
- 底层查询的无参数 `count()` 仍缺少公开入口。SQLite 消费者复现尝试复用模型计数时，联结后隐式 `DISTINCT` 查得 2 行却计为 1 行。撤回该候选入口，接续时按通配投影的完整结果行计数，并核对限量、分页、分组存在性和事务作用域。另一个编译探针确认结构化联结仍缺少 `sub` 来源、二参数 `left_join` 和底层列表达式之间的等值条件。证据见 `raw-count-contract.log`、`raw-distinct-count-runtime.log` 和 `structured-join-contract.log`。 [固定聚合执行](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L1106-L1156) · [固定子查询来源](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L61-L75) · [固定结构化联结](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L460-L490)

## LR-03 底层查询行计数

- 从 `master` 的 `45c24af49c245454d9713f5abd9bfa498f075d44` 接续。固定上游的 `Builder::count(&self)` 统计去重、分组、HAVING 和分页后的结果行。旧版 `6d1a8192` 在克隆的查询上运行一次查询前回调，并从同一个连接或事务执行。本批新增借用式 `count()`。原显式 SQL 聚合调用迁移到 `count_column`，包括框架、应用测试和扩展消费者。 [固定计数入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L351-L366) · [固定聚合执行](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L1106-L1156)
- 普通查询复用聚合快路径，组合查询从结果行计数。原查询保留执行条件和回调，查询 Future 持有构建时的查询快照，显式事务计数仍受原事务生命周期约束。SQLite 的无显式 GROUP BY 的 HAVING 查询在隐式投影中放入聚合表达式。MySQL 联结后展开通配列并为重名投影指定唯一输出名，整个投影参与去重。
- WSL2 Linux x86_64 以 Rust 1.95.0 在构建守卫下执行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse --test database_query --test database_typed_eager --test storage --no-run`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 共 9 项底层用例，另有 7 项模型、真实 TCP HTTP 和独立 Artisan 用例、3 项 Pulse 存储用例通过。覆盖显式列的 NULL、通配和重名投影、联结去重、HAVING、UNION 外层分页、构建器释放后的普通计数 Future 和显式事务回滚。逃逸事务的 Future 由编译器以 E0515 拒绝。
- 三语示例独立编译，VitePress 三语构建和 18 项浏览器检查通过。Windows Rust 1.95.0 严格 Clippy、应用与 17 个相关包的定向库、二进制、示例和测试编译通过。应用额外通过 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse,pay` 组合编译。全仓格式、差异和品牌增量检查均通过。SQL Server 与 MariaDB 的本批实库验证、macOS 组合回归和 REL-V01 保持开放。
- Windows 广泛目标编译复现既有 `request_facade_full` 注册验证路由时类型推导 E0275。此前同类证据见 [类型化关系计数和排序](#lr-03-类型化关系计数和排序)。本批证据位于 `target/tmp/rel-v01-wsl/lr03-raw-count-shape/` 和同级 `lr03-raw-count-shape-consumers/`。

## LR-03 结构化联结

- 从 `master` 的 `b6bcfbf50635f69ecbf398992d6917549f8eb5ab` 接续。固定上游的表与联结接收 `Source`，内联结、左联结和右联结接收组合 ON 条件，交叉联结只接收来源。旧版以列名和子查询构造联结，本批复用现有来源编译、条件树、联结语法和跨连接校验。原四参数入口迁到 `join_columns`、`left_join_columns` 和 `right_join_columns`。 [固定来源与派生表](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L54-L75) · [固定联结契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L460-L497)
- `Db::sub` 和 `query::sub` 接收表查询或模型查询。模型应用默认计数和全局作用域，构建失败保留原始错误。来源可传给联结、`Db::table`、`Connection::table` 与 `Transaction::table`。默认选库的内层表查询随外层解析，模型选库和显式异源检查沿用现有规则。底层列比较接受另一列、带绑定的表达式或普通值。借用表名通过 `AsRef<str>` 保留 `Arc<str>` 和 `Cow<str>` 的旧用法。
- 最终快照在守卫下使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse --test database_query --test database_typed_eager --test database_query_writes --test query_parity --test eloquent_scopes --test storage --no-run`。WSL2 Linux x86_64 实际 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 执行 17 项联结、绑定、旧子查询、模型作用域和写入用例，另通过 7 项模型、真实 TCP HTTP 与独立 Artisan 用例。覆盖外联结空行、参数顺序、事务可见性和回滚、跨连接拒绝、模型条件及派生查询错误。九处三语 Rust 示例与固定签名的独立消费者编译通过，三语文档构建及 18 项浏览器检查通过。
- Windows Rust 1.95.0 严格 Clippy 通过，覆盖框架和 7 个直接受影响的测试入口。AI Gateway、内容审核及 Webhook Client／Server 四个包的库独立编译通过。应用使用 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse,pay` 组合编译，覆盖 `webhooks_app`。全仓格式和差异检查通过，品牌检查沿用既有的 44 项记录。
- 原验收夹具在并行启动时对同一 ext4 镜像建立了重复挂载。各消费者退出后镜像离线，只读检查仅发现空闲块和 inode 计数不符。安全修复计数后五阶段只读检查通过。两份数据库夹具启动脚本现统一复用带锁的单挂载入口。见 `target/tmp/rel-v01-wsl/lr03-structured-joins/native-image-repair.log`。
- Windows 应用组合构建触及 32 GB 停线。守卫停止构建后持锁回收宿主盘 21.43 GB，恢复至 53.42 GB 可用。离线修复并重新挂载的 WSL2 镜像另回收 3 个 Cargo profile 的 6.21 GB 镜像内空间。源码、测试库、日志和下载缓存保留。记录位于 `target/tmp/build-guard-events.jsonl` 及本批的 `native-build-cleanup.json`。最终复验通过单次 WSL2 启动依次执行，数据库夹具共用同一镜像挂载。
- 对照同一上游联结示例的投影用法，独立消费者确认本地 `select` 仍拒绝包含列名与表达式的异构元组，编译器返回 E0277。后续一起核对 `select` 与 `add_select` 并保留现有迭代器入口。证据见 `target/tmp/rel-v01-wsl/lr03-structured-joins/tuple-select-contract.log`。 [固定投影参数](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1816-L1890)

## LR-03 异构元组投影

- 从 `master` 的 `50d404c2de7a9a4f740634383f49d73ba9974942` 接续。固定 Laravel Rust 的 `select` 和 `add_select` 接受同类型集合或 1 至 12 项的混合元组。旧版 `6d1a8192` 的 `query/builder.rs` 只接受字符串切片。复用现有 `Column`、投影编译和绑定路径，让列名、结构化列、原始表达式及其借用值可组合。公开 `IntoSelections<Kind>` 由调用推断输入类别，保留原有 `IntoIterator` 与显式元素类型参数。OpenRust 的 Eloquent 投影和 `add_select` 对同名标识符的去重也继续适用。 [固定投影参数](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1816-L1890) · [固定方法与模型范围](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L305-L342) · [固定三库聚合形态](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_aggregates.rs#L71-L87)
- 守卫下以 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test database_query --test database_typed_eager --test query_parity --test eloquent_scopes --no-run`，随后在 WSL2 Linux x86_64 执行 21 项用例。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 均覆盖元组列顺序、替换旧投影绑定、追加去重、无效别名和既有聚合行为。模型投影经真实 TCP HTTP 和独立 Artisan 执行。独立 Rust 消费者编译固定混合元组、借用集合、迭代器和泛型调用。
- Windows Rust 1.95.0 严格 Clippy、四个受影响扩展的库独立编译均通过。应用及 `webhooks_app` 使用 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse,pay` 组合编译通过。三语示例编译、三语站点内容与构建、18 项浏览器检查、全仓格式及差异检查通过。品牌扫描原有 44 项记录与上批相同。日志位于 `target/tmp/rel-v01-wsl/lr03-tuple-projections/`。
- 固定上游可直接将 `posts.alias("posts_count")` 传给 `select` 或 `add_select`。当前独立消费者以 E0599 复现查询构建器缺少该别名入口。后续一并核对首次追加标量子查询时保留来源通配列、绑定及事务连接。macOS 本机与 REL-V01 组合验收继续开放。 [固定标量子查询消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1645-L1674)

## LR-03 具名标量子查询

- 从 `master` 的 `573664c97d9cdc20a072e3c17363e93cf9ea4d5a` 接续。比对固定基线的 `alias`、`asc`、`desc`、投影追加条件及旧版 `6d1a8192` 的 `query/subqueries.rs` 捕获和绑定逻辑。新方法复用原有 `Column` 与子查询编译，首次追加标量子查询时保留外层来源通配列，显式投影继续按原有顺序追加。旧的 `select_sub` 只追加标量列，`add_select_sub` 使用同一套通配列规则。SQLite SQL 将通配列限定到表名，`FROM` 仍保留附加库名。其他实测方言保留模式与表名，正确给表段加前缀。Pulse 聚合生产查询已使用具名投影。 [固定方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L418-L452) · [固定追加行为](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L321-L342) · [固定示例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#L378-L410)
- Rust 1.95.0 下以守卫执行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse --test database_query --test database_typed_eager --test query_parity --test eloquent_scopes --test database_query_writes --test storage --no-run`，随后在 WSL2 Linux x86_64 通过 29 项运行用例。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 执行具名投影、子查询排序和 Pulse 聚合窗口查询。框架用例覆盖原始来源、别名、带库名的表、派生表和 UNION 来源，验证绑定顺序、非法别名和回调失败、异源连接拒绝、事务内读和回滚，三库均回归旧写入路径。MySQL 另验证同服务跨库投影。真实 TCP HTTP 与独立 Artisan 运行模型投影。
- Windows Rust 1.95.0 严格 Clippy、四个受影响扩展的库独立编译，以及启用 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse,pay` 的应用和 `webhooks_app` 组合编译均通过。三语 Rust 示例、固定签名与独立排序消费者编译通过。三语站点内容与构建、18 项浏览器检查、全仓格式和差异检查通过。品牌扫描沿用原有 44 项记录。日志位于 `target/tmp/rel-v01-wsl/lr03-scalar-projections/`。
- 另用独立消费者确认查询直接作为值传入时仍缺 `query::expr`，编译器返回 E0432。本批未覆盖 SQL Server 原生运行、macOS 本机及 REL-V01 组合验收。 [固定标量值转换](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1589-L1598) · [固定表达式入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L27-L47)

## LR-03 查询值表达式

- 从 `master` 的 `7abed39054b7d906f36e68888ed3c4ebc1387e82` 接续。固定 Laravel Rust 允许值、列、可信 SQL、条件、可选表达式及查询进入值位置。核对旧版 `6d1a8192` 的 `query/subqueries.rs` 准备与连接校验。复用现有 `Column` 和 `ValueOperand`，公开 `Expr`、`IntoExpr`、`query::expr` 和 `Db::expr`。添加底层区间、非空和相异条件，比较右侧可直接接收单值查询，模型子查询在转换时应用作用域。显式条件可作为投影或谓词。SQL Server 的条件投影以三值 CASE 保留 NULL。 [固定表达式入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L27-L47) · [固定转换](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1549-L1598) · [固定比较用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L333-L343)
- PostgreSQL 首次实测中，`abs(?)` 的整数输入返回错误的比较结果。独立 `PREPARE` 探针确认服务器将该参数推断为 `double precision`。驱动现在按准备语句的 `FLOAT4` 和 `FLOAT8` 类型编码，最终 PostgreSQL 实测覆盖两个类型及原失败路径。独立表达式的 PostgreSQL 参数加上所需类型转换，避免没有列上下文时按文本推断。证据见 `postgres-binding-before.log` 和 `postgres-binding-inference.log`。
- Rust 1.95.0 下以构建守卫执行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse --test database_query --test database_typed_eager --test query_parity --test eloquent_scopes --test database_query_writes --test storage --no-run`，随后在 WSL2 Linux x86_64 通过 33 项测试。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证表达式与相关子查询、绑定顺序、NULL 与取反、事务回滚、跨连接拒绝及 Pulse 回归。真实 TCP HTTP 与独立 Artisan 覆盖模型值表达式。SQL Server 验证 SQL 文本与绑定顺序。
- Windows Rust 1.95.0 严格 Clippy、四个扩展独立编译和 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse,pay` 应用组合及 `webhooks_app` 编译均通过。三语示例、固定签名及自定义 `IntoExpr` 的独立消费者编译通过。三语站点构建、18 项浏览器检查、全仓格式和差异检查通过。品牌扫描沿用原有 44 项记录。日志位于 `target/tmp/rel-v01-wsl/lr03-value-expressions/`。
- 独立消费者以 E0599 确认底层表达式的 `is_in` 缺口，下一批同时核对 `is_not_in`、集合、空列表和返回多行的子查询。SQL Server 原生运行、macOS 本机与 REL-V01 组合验收继续开放。 [固定成员条件](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L731-L756)

## LR-03 查询成员条件

- 从 `master` 的 `88f79ec6e859b2b8ea2015b8828bfa92ebdeea8e` 接续。固定 Laravel Rust 的 `is_in` 与 `is_not_in` 可接收值列表和单列多行查询。核对旧版 `6d1a8192` 的 `query/subqueries.rs` 及当前的 `where_in_sub`、声明列成员条件。复用已有绑定、连接解析和查询捕获，公开 `IntoList`，统一编译列表及子查询成员谓词。空列表生成恒真或恒假 SQL，左侧表达式无需绑定。借用列表、NULL 及 JSON 成员遵循各方言的原生比较规则。 [固定成员条件与列表类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L731-L756) · [固定 SQL 编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L496-L524)
- Rust 1.95.0 下以构建守卫执行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse -p openrust-telescope --test database_query --test database_typed_eager --test query_parity --test eloquent_scopes --test database_query_writes --test storage --no-run`，随后在 WSL2 Linux x86_64 通过 39 项测试。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 覆盖借用列表、空列表、NULL、JSON 数字与布尔成员、含重复行的单列子查询、绑定顺序、跨连接拒绝、回调错误与事务回滚。真实 TCP HTTP 与独立 Artisan 执行模型子查询。SQL Server 完成既有条件 SQL 与绑定回归。
- Telescope 真实存储查询的标签列表和 UUID 子查询均使用新成员条件，三库执行标签联合筛选、分页和存储回归。单独启动存储夹具曾因缺少语言配置在迁移前退出，已补入 BCP 47 合法语言 `en` 和回退语言并重新验收。诊断和最终结果分别见 `telescope-fixture-before.log` 与 `runtime.log`。
- Windows Rust 1.95.0 严格 Clippy、五个扩展的独立编译、Telescope 存储测试编译以及 `sanctum,webhook-client,webhook-server,content-moderation,telescope,pulse,pay` 应用组合编译通过。三语 Rust 示例、固定签名和独立成员消费者编译通过。三语站点内容与构建、18 项浏览器检查、全仓格式和差异检查通过。品牌扫描与原有 44 项记录一致。日志位于 `target/tmp/rel-v01-wsl/lr03-membership/`。
- 独立消费者以 E0432 确认仍缺可组合的 `query::exists`。下一批结合条件组合入口复核。SQL Server 原生运行、macOS 本机与 REL-V01 组合验收继续开放。 [固定存在条件](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L281-L292)

## LR-03 可组合查询条件

- 从 `master` 的 `96bcc8a89ce3f691d57d1b34c6c2a2f45ced5696` 接续。固定 Laravel Rust 通过 `exists`、`all`、`any` 组合子查询和谓词。核对旧版 `6d1a8192` 的 `query/subqueries.rs` 捕获与校验，复用当前的 `Subselect`、存在谓词、绑定和条件分组。查询模块与 `Db` 门面提供三个构造入口，`IntoCondition` 用于底层和 Eloquent 的 `filter`、`having`。条件组合跳过 `None`，空 `all` 和空 `any` 分别编译成真和假，保留混合分组及参数顺序。直接否定存在条件编译成 `NOT EXISTS`。 [固定组合入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L281-L324) · [固定条件类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L1402-L1439) · [固定组合用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L218-L247)
- Rust 1.95.0 下在构建守卫内执行 `cargo test --locked --offline -p openrust-framework -p openrust-pulse -p openrust-telescope --test database_query --test database_typed_eager --test query_parity --test eloquent_scopes --test database_query_writes --test storage --no-run`。WSL2 Linux x86_64 通过 42 项回归，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证可选与空条件、相关查询、HAVING、跨连接拒绝、回调错误和事务回滚。模型条件经真实 TCP HTTP 与独立 Artisan 执行，Pulse 与 Telescope 的存储查询一起复验。
- Webhook 重放审计把两个存在条件合并为 `all`，用守卫构建 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server --test webhooks_app --no-run`。SQLite 下以 `TEST_SMS_SQLITE=1 FIXTURE_SEND_HISTORY=1` 运行 `tests/webhooks_send_acceptance.py`，通过配置与路由缓存、真实 HTTP 登记、Artisan、独立 Worker、重放审计预览、留存锁保护、并发清理和旧队列隔离。首轮在授权阶段停止，历史场景补注册了夹具专用的重放策略。相关日志为 `webhooks-fixture-before.log` 与 `webhooks-history.log`。
- Windows Rust 1.95.0 严格 Clippy、五个扩展独立编译、Telescope 测试编译及应用七个扩展组合编译通过。三语 Rust 示例、固定签名与旧 `Into<Conditions>` 泛型消费者编译通过。三语站点内容与构建、18 项浏览器检查、全仓格式和差异检查通过。品牌扫描与原有 44 项记录一致。日志位于 `target/tmp/rel-v01-wsl/lr03-exists-conditions/`。
- 独立消费者以 E0599 确认列表达式缺少 `like`，接续模式匹配、转义及大小写条件。Webhook 历史专项的本轮实测使用 SQLite。SQL Server 原生运行、macOS 本机与 REL-V01 组合验收继续开放。 [固定表达式模式匹配](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L790-L834)

## LR-03 文本模式匹配

- 在 `master` 的 `593055ebf48ba5cfcd77f73d334851ac2550f877` 上承接。对照固定上游表达式、声明列、Newtype 转发、方言编译和回归，核对 `openrust-v0.x` 的相关实现。上游表达式接受值、列或可信 SQL，声明列仅接受文本模式。旧版和本仓已有查询构建器的 `where_like` 系列，公开用法继续有效。 [固定表达式与帮助方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L795-L864) · [固定声明列](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L385-L436) · [固定回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1235-L1289)
- 补齐 `like`、`like_case_sensitive`、`starts_with`、`ends_with` 和 `contains`，覆盖可空文本列与文本 Newtype。SQLite 区分大小写查询使用 `GLOB`，拒绝动态模式并保留 `NULL`。MySQL 敏感模式先转为 `utf8mb4`，防止 `NULL` 绑定遇到二进制字符集错误。字面匹配显式指定 MySQL 转义符，原生预编译语句已验证开启 `NO_BACKSLASH_ESCAPES` 时的字面匹配。SQL Server 的括号转义及敏感排序规则覆盖 SQL 生成。 [上游方言](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L532-L583) · [SQLite 运算符](https://www.sqlite.org/lang_expr.html#the_like_glob_regexp_match_and_extract_operators) · [SQL Server 的 LIKE 与 ESCAPE](https://learn.microsoft.com/en-us/sql/t-sql/language-elements/like-transact-sql?view=sql-server-ver17)
- WSL2 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7 共通过 45 项回归。通过 `cargo test --locked --offline` 构建 `database_query`、`database_typed_eager`、`query_parity`、`eloquent_scopes`、`database_query_writes` 和 Pulse、Telescope 的 `storage`，随后按驱动运行。模式回归覆盖字面通配符、反斜线、Unicode 大小写、JSON 路径、列与可信表达式、参数绑定、否定和动态模式错误。声明式模型覆盖文本 Newtype、表别名及可空列，经真实 SQLite TCP HTTP 和独立 PostgreSQL Artisan `db:typed-eager` 执行，PostgreSQL 应用测试覆盖原生和模拟预编译。
- `cargo fmt --all --check` 在 WSL2 通过。Windows Rust 1.95.0 通过框架及受影响测试目标的严格 Clippy、五个相关扩展和 Telescope `storage` 测试目标的编译，以及应用七个 feature 的组合和 `webhooks_app` 编译。品牌扫描记录为既有 44 项，本批诊断位置无变化。
- 三语示例单独编译，文档站构建和 18 项浏览器检查通过。独立类型探针验证数值模型列不会暴露文字模式方法，以 E0599 确认底层表达式仍缺少 `date`，接续日期和时间投影及相对时钟条件。MariaDB、SQL Server 原生执行、macOS 本机与 REL-V01 组合仍待验证。 [英文文档](../../../../docs/en/database/queries.md#text-patterns) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#text-patterns) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#text-patterns) · [固定日期表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L974-L1094)

## LR-03 日期和时间表达式

- 在 `master` 的 `0ca403808e1ab5e119d27efa0608088fd6a50351` 上承接。对照固定的底层表达式、声明列约束、方言编译、参数编码和午夜时钟回归，并核对 `openrust-v0.x` 的查询实现。本仓已有的 `where_date`、`where_time` 与 `where_today` 系列继续沿用原签名，以及相对构建器方法的应用时区。 [固定表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L974-L1094) · [固定声明列](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L308-L492) · [固定午夜回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1290-L1339)
- `date`、`time`、`year`、`month`、`day` 支持组合、投影、排序及分组。声明列按字段能力公开相应方法，可空字段沿用同一约束。`is_past`、`is_future`、`is_today`、`is_before_today` 和 `is_after_today` 构造时读取应用 UTC 时钟。SQLite 比较时规范 ISO 时间文本为 UTC，并保留原文中的亚毫秒精度。PostgreSQL 为日期、时间、无时区日期时间和时间戳绑定明确类型，并按预编译语句推断的时区类型进行原生编码。按 UTC 日查询带时区列时使用 UTC 数据库会话。 [SQLite 日期与时间函数](https://www.sqlite.org/lang_datefunc.html) · [PostgreSQL 日期时间类型](https://www.postgresql.org/docs/18/datatype-datetime.html)
- WSL2 `cargo test --locked --offline` 构建相关测试目标，按 SQLite、MySQL 8.4.13、PostgreSQL 18.7 运行 53 项回归。覆盖应用配置时区与 UTC 跨日差异、冻结时钟、精确时刻与 `NULL`、取反、类型化绑定、表别名和旧日期条件。PostgreSQL 使用原生和模拟预编译。真实 SQLite TCP HTTP 和独立 PostgreSQL Artisan `db:typed-eager` 均执行声明式投影与时钟条件。SQLite 另以独立 SQL 探针验证偏移等价、ISO 文本和纳秒精度。
- WSL2 的 `cargo fmt --all --check`，以及 Windows Rust 1.95.0 的受影响目标严格 Clippy、五个相关扩展、Telescope `storage`、应用七 feature 组合与 `webhooks_app` 编译均通过。三语文档站构建、18 项浏览器检查和三语 Rust 示例编译通过。独立探针验证文本模型列缺少时钟条件，并以 E0599 确认 `cosine_distance` 仍缺，接续公开向量距离表达式。SQL Server 本批覆盖语句生成，MariaDB 与 SQL Server 原生运行、macOS 复验及 REL-V01 仍待验证。 [英文文档](../../../../docs/en/database/queries.md#date-and-time-expressions) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#date-and-time-expressions) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#date-and-time-expressions) · [固定向量距离表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L949-L972)

## LR-03 向量距离表达式

- 在 `master` 的 `877b12bf7859efd7b072eb9eae44b8bdea45b473` 上承接。核对固定上游的 `vector`、`Vector`、`cosine_distance`、`similar_to`、绑定和声明列能力，并检查 `openrust-v0.x` 的数据库实现。现有接受 `f64` 的 `where_vector_similar_to`、向量谓词和文本嵌入入口沿用原签名。 [固定向量表达式与值类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L47-L117) · [固定相似度查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L672-L690) · [固定排序规则](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L267-L297)
- 单精度向量可用于 `Values` 插入和更新、表达式绑定、原生 SQL 参数和声明式模型列。距离表达式可投影、筛选或排序，直接排序时两个方向均将 `NULL` 放在最后。PostgreSQL 的表达式参数先按文本绑定并转换为 `vector`，原生 SQL 参数使用 pgvector 二进制格式。MariaDB 的表达式使用 `vec_fromtext`，原生 SQL 参数使用小端单精度字节。隔离环境安装了经过仓库签名及哈希核验的 pgvector 0.8.7 和 MariaDB 11.8.10。 [PostgreSQL 软件包仓库](https://apt.postgresql.org/pub/repos/apt/pool/main/p/pgvector/) · [MariaDB 软件包签名](https://mariadb.com/docs/server/server-management/install-and-upgrade-mariadb/installing-mariadb/binary-packages/gpg)
- PostgreSQL 18.7 加 pgvector 0.8.7 和 MariaDB 11.8.10 均执行了原生向量查询及真实 TCP HTTP 应用测试。应用查询使用声明式模型列排序，并实际走过空向量错误路径。数据库测试覆盖升降序 `NULL` 位置、负相似度阈值、新旧向量查询、`Values` 写入、`query!` 原生绑定及 `raw!` SQL 片段的绑定顺序。MariaDB 验收使用 `mariadb://`，连接 URL 的协议会决定查询方言。
- Windows Rust 1.95.0 通过框架和受影响测试目标的严格 Clippy，以及应用七 feature 与五个相关扩展的组合 `cargo check`，编译了 `webhooks_app` 和 Telescope `storage`。三语文档站构建与 18 项浏览器检查通过。 [英文文档](../../../../docs/en/database/queries.md#vector-expressions) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#vector-expressions) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#vector-expressions)
- WSL2 `cargo fmt --all --check`、`cargo test --locked --offline` 构建和 64 项回归通过，包括向量、文本嵌入、SQLite／MySQL／PostgreSQL 的原始 SQL 模板、SQL Server 的不支持路径，以及既有查询和消费者回归。三语 Rust 示例及独立向量消费者编译通过。类型探针确认文本列没有 `cosine_distance`，并以 E0432 定位 `query::search` 的公开缺口，接续全文检索与相关度排序。macOS 本机和 REL-V01 组合验收继续跟踪。 [固定全文检索表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L129-L205)

## LR-03 全文检索表达式

- 在 `master` 的 `bf38ee694a4bf7563057b59f9e7c76e14524e44b` 上承接，已确认包含方案提交 `bd980e1c4`。对照固定上游的 `search`、`Search`、相关度表达式、条件组合和降序排序，以及方言编译、GIN 索引和原生回归。旧版可复用的模式和预计算向量入口已由当前 `where_full_text_with` 覆盖。 [固定查询文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#full-text-search) · [固定表达式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs#L129-L265) · [固定方言](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L1021-L1074) · [固定索引](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/schema/compile.rs#L521-L535) · [固定原生回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L2001-L2063)
- `search` 可筛选行、组合条件、读取相关度和排序，`Db::search` 提供同一入口。PostgreSQL 自然语言、短语和网页模式与 MySQL／MariaDB 自然语言、布尔和查询扩展模式使用原生语法。无全文检索实现的方言和不匹配的模式返回明确错误，检索词始终作为参数绑定。PostgreSQL 文本查询和 GIN 索引共用 `coalesce` 表达式，使可空列按空文本处理。旧版表达式索引如果缺少 `coalesce`，需要重建以匹配新版查询。本仓应用及扩展生产迁移无相应的旧索引声明，已有 `tsvector` 入口继续适用。 [PostgreSQL 检索控制](https://www.postgresql.org/docs/18/textsearch-controls.html) · [MySQL 全文索引与相关度](https://dev.mysql.com/doc/refman/8.4/en/fulltext-natural-language.html)
- WSL2 的 PostgreSQL 18.7、MySQL 8.4.13、MariaDB 11.8.10 均通过原生查询和真实 TCP HTTP。查询验证相关度顺序、分数投影、`NULL` 文本和各方言检索模式。HTTP 使用带别名的声明式模型，防止条件或排序绑定到原表名。PostgreSQL `EXPLAIN` 确认执行 `Bitmap Index Scan on query_search_words`，并覆盖旧 `where_full_text` 消费者。SQLite 的执行入口验证不支持错误。
- WSL2 `cargo fmt --all --check` 和 `cargo test --locked --offline` 通过，实际运行 75 项定向回归。旧的 PostgreSQL 序列化回归改用另一个任务发起并发写入，使其使用独立连接并触发真实重试。Windows Rust 1.95.0 的框架严格 Clippy、应用七 feature 和五扩展组合 `cargo check` 通过，覆盖 `webhooks_app` 和 Telescope `storage` 编译。品牌扫描的既有 44 项位置无变化。
- 三语 Rust 示例及独立消费者编译通过，文档站构建与 18 项浏览器检查通过。类型探针以 E0432 和 E0308 确认 `query::excluded` 及 `Values` 形式的 upsert 缺口，同一探针确认既有切片及 `None`／`Some` 调用可编译。接续 upsert 中传入行的值表达式。macOS 本机复验和 REL-V01 组合验收继续跟踪。 [英文文档](../../../../docs/en/database/queries.md#full-text-search-expressions) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#full-text-search-expressions) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#full-text-search-expressions) · [固定 upsert 文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#upserts)

## LR-03 Upsert 传入行表达式

- 在 `master` 的 `11077137f208180780fc19288bf7487d6f0666cd` 上承接。对照固定查询文档、`Builder::upsert`、`IntoUpdates`、`excluded` 以及原生写入编译。旧版 `v0.x` 的列复制入口用于核对既有调用，传入行与表达式以固定 Rust 上游为准。 [固定查询文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#upserts) · [固定写入入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L707-L763) · [固定更新参数](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L1306-L1337) · [固定 SQL 编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L1313-L1334)
- 查询构建器的 `upsert` 接受单条 `Values`、数组或向量，更新可复制整列，也可使用 `values!` 组合现有列、绑定值和 `excluded` 传入列。`Db::excluded`、`database::excluded` 和 `database::query::excluded` 公开同一表达式。用行参数的关联类型保留已有 `Record` 切片、`None` 及 `Some(&[...])` 的参数推断，`upsert_with` 和声明式模型的写入仍调用相同的冲突赋值编译。旧形态的空赋值行为继续适用，新形态按固定契约拒绝非空批次上的空赋值。类型化模型的 `upsert` 仍按所属模型范围继续核对。
- PostgreSQL、SQLite 使用相应的冲突目标与 `excluded` 引用，MySQL 依 `use_upsert_alias` 使用现有行别名或 `values()`，MariaDB 使用 `values()`。SQL Server 沿用 `MERGE` 路径，使用语句预览验证目标列、传入列和参数次序，原生运行仍待验证。
- SQLite、PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 经真实 TCP HTTP 执行 Facade 和查询构建器。原生回归覆盖初次插入、批量冲突与插入混合、列顺序不同、驱动报告的影响行数、参数次序、空更新、空冲突列、列集合不一致及回滚后的可见值。MySQL 的行别名和 `values()` 两条路径分别跑过相同消费者。三语文档站构建和 18 项浏览器检查通过。 [英文文档](../../../../docs/en/database/queries.md#upsert-incoming-values) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#upsert-incoming-values) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#upsert-incoming-values)
- WSL2 `cargo fmt --all --check`、`cargo test --locked --offline` 构建及 84 项定向回归通过。最终快照重跑 9 项写入测试，包括四种数据库的空批次回归。既有 `UpsertUpdate` 混合赋值、MySQL 影响行数和查询及扩展消费者随批复验。Windows Rust 1.95.0 通过框架严格 Clippy，以及应用七 feature 和五个相关扩展的组合 `cargo check`，编译了 `webhooks_app` 与 Telescope `storage` 测试目标。品牌扫描保持既有 44 项诊断位置。
- 三语事务与传入行示例、独立 `Values` 消费者及既有 `Record` 调用均编译通过。探针以 E0599 确认 `unordered` 缺失，并以 E0308 确认 `in_order_of` 无法接收固定上游示例的值数组，接续排序契约。macOS 本机与 REL-V01 组合验收继续跟踪。 [固定排序文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#ordering-grouping-limit-and-offset)

## LR-03 列表排序与排序重置

- 在 `master` 的 `2a6ddf709cd924e022b46e2b7a9f93e0d8cce112` 上承接。对照固定查询指南、排序入口、列表匹配与类型约束、`CASE` 编译和固定回归。旧版 `v0.x` 未提供同名列表排序，本仓已有的 `reorder` 已能清除查询和 UNION 的排序。 [固定排序指南](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#ordering-grouping-limit-and-offset) · [固定公开入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder.rs#L532-L597) · [固定 SQL 编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L698-L706) · [固定排序回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L106-L167)
- 查询构建器和 Eloquent 均公开 `unordered()`，也支持既有的 `reorder()`。两者清除排序绑定及 UNION 的外层排序。`latest` 与 `oldest` 接受列或表达式，Eloquent 通过 `OrderColumn` 接受声明列及既有的可选表达式。传入 `None` 时沿用模型的创建时间列。
- `in_order_of` 接受数组、向量或其他迭代器。`InOrderOfColumn` 对声明列检查值类型。`None` 匹配 SQL `NULL`，未列出的行排在最后，空迭代器不添加排序。既有 `Vec<Value>` 输入继续可用，裸 `Vec::new()` 或仅由 `.into()` 构造的向量需指定元素类型。列表排序仍不用于游标分页。保留 MySQL 已验的 UNION 列表排序能力，跨数据库的 UNION 查询可先包装为派生表。
- SQLite 消费者复现了带表别名的旧式 `pluck` 在准备 SQL 时失败。默认投影原先在模型表名重绑定后才加入。`pluck` 和 `pluck_keyed` 现于重绑定前添加默认投影，使条件、排序和投影同时使用当前别名，也沿用调用方显式投影。
- SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实际执行了空值优先、并列行的次序、值表达式及其绑定、清除普通和 UNION 排序、游标拒绝列表排序，以及带别名的 `pluck` 和 `pluck_keyed`。Scout 的搜索结果流在三库消费 `unordered()` 和列表排序。Scout 测试夹具配置应用语言后，同一测试的 HTTP 内核入口和游标流均通过。
- Windows Rust 1.95.0 的框架严格 Clippy 及应用八 feature 和六个相关扩展的组合 `cargo check` 通过，覆盖 Scout `integration`、`webhooks_app` 和 Telescope `storage` 编译。三语站点构建与 18 项浏览器检查通过。 [英文文档](../../../../docs/en/database/queries.md#value-ranges-and-ordering) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#value-ranges-and-ordering) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#value-ranges-and-ordering)
- WSL2 `cargo fmt --all --check`、`cargo test --locked --offline` 构建和 92 项定向回归通过。三语列表排序和时间排序示例及独立消费者编译通过。类型探针确认数值模型列拒绝文本列表，并以 E0599 确认查询构建器缺少 `into_query`，接续 `AnyQuery` 转换及其连接、绑定和读写路由的契约。品牌扫描保持既有 44 项诊断位置。macOS 本机与 REL-V01 组合验收继续跟踪。 [固定原生查询转换](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L1064-L1071)

## LR-03 构建器原生查询转换

- 在 `master` 的 `8e7a019097d1df9827826d1e47be1788fbaa3a09` 上承接。核对固定上游 `Builder::into_query`、连接解析和延迟错误语义，并检查旧版 `v0.x` 的查询入口。采用框架已有的 `AnyQuery` 和原生驱动结果类型。 [固定入口与连接解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L1064-L1093)
- 底层 `Builder::into_query()` 在转换时解析连接、应用 `before_query` 并依原有顺序编译 SELECT 和位置参数。模型构建器经 `to_base()` 应用默认关联计数和全局作用域。查询执行时报告转换错误，保留写连接标记和锁的路由。事务构建器返回借用原事务的 `AnyQuery`。原生行由 `AnyQuery` 读取，`after_query` 由构建器的 `Row` 读取入口处理。`AnyQuery::bind` 和 `bind_visible` 可以为原始 SQL 剩余的占位符追加绑定，诊断保留对应的参数可见性。
- PostgreSQL 重用既有位置参数编号、服务端参数类型推断、模拟预编译及事务游标。SQLite、MySQL 和 MariaDB 使用既有 SQLx 参数编码。SQL Server 的构建器读取仍通过其原驱动，转换沿用 `AnyQuery` 的驱动边界。
- SQLite、PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 实测表和模型查询转换，覆盖带别名模型的全局作用域、作用域错误、追加绑定的诊断可见性，以及事务游标读取未提交值和回滚后的原值。PostgreSQL 的原生和模拟预编译均通过 UUID、日期、空值、整数及 JSON 运算符回归。SQLite 的独立读、写文件证明转出应用作用域后仍使用捕获的连接，并验证转换前后的写连接标记及查询诊断。SQL Server 覆盖转换错误路径。
- 独立 HTTP 消费者经回环 TCP 请求读取带作用域的声明式模型，`select_as` 解码结果为 `[2]`，状态码为 200。未配置连接在执行转换所得查询时报告错误，HTTP 状态码为 500。
- 以同一源码和 `Cargo.lock` 快照验收。WSL2 Linux x86_64 使用 Rust 1.95.0 运行 95 项定向回归，0 失败、0 忽略，`cargo fmt --all --check` 通过。Windows Rust 1.95.0 通过框架严格 Clippy、应用八 feature 和六个相关扩展的组合 `cargo check`。三语 Rust 示例及独立消费者编译通过，事务借用反例得到预期编译错误。文档站通过 18 项浏览器检查，品牌扫描保持既有 44 项位置。 [英文文档](../../../../docs/en/database/queries.md#compiled-select-query) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#compiled-select-query) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#compiled-select-query)
- 接续偏移与键集分块流。固定 Rust 入口以轮询拉取下一批并解码为 `Vec<T>`，`lazy_by_id` 逐行输出。独立消费者复现了表与声明模型的 `chunk::<T>(size)`、表的 `chunk_by_id::<T>(size, key)` 和 `lazy_by_id::<T>(size, key)` 签名缺口。现有回调入口有分页、Passport、会话清理、Scout 和 Telescope 消费者，迁移时须保留各调用方的停止和错误行为。 [固定 Rust 分块入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L470-L653) · [固定 Rust 查询文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#chunking-and-streaming)

## LR-03 查询构建器类型化分块流

- 承接 `master` 上的 `08597374d52f86a00b9797230bbcd81a948472eb`。固定 Rust 源码和测试定义了单页轮询、原有偏移及限制、整数边界、联结中的同名键和首错终止。旧版 `origin/v0.x` 只有回调入口，本仓保留已验证的回调、模型装配和事务读取实现。 [固定 Rust 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L470-L669) · [固定查询文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queries.md#chunking-and-streaming)
- 表与模型构建器采用固定上游的 `chunk::<T>(size)`、`chunk_by_id::<T>(size, key)`、`lazy_by_id::<T>(size, key)`。连接在创建流时解析，模型作用域通过 `to_base()` 应用，每页沿用原生 `AnyQuery` 的参数、读写路由及解码。偏移分块需要排序，按键分块替换原排序并识别显式别名和通配投影中的限定键。联结使用实际列位置取边界，传给 `FromRow` 的投影保持一致。
- Rust 固有方法不能按参数个数重载。原表和模型上的 `chunk`、`chunk_by_id` 回调迁移至 `chunk_with`、`chunk_by_id_with`，原三参数 `lazy_by_id` 迁移至 `lazy_by_id_column`。显式借用事务的查询沿用回调入口。Passport 的令牌撤销、数据库会话的载荷清理、Scout 的导入和 Telescope 查询追踪继续使用其各自所需的回调语义，关系对象上的同名入口沿用父模型参数。
- 通配列位置暂由现有 Schema 元数据和结构化投影推导。联结含原始 SQL 投影时，可显式为分页键指定别名。继续核对上游通过驱动预备语句获取列描述的公开入口，以及直接类型化读取 `get::<T>`、`first::<T>`、`sole::<T>`、`cursor::<T>`，独立消费者已复现这四处签名缺口。 [固定读取入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L144-L198)
- Linux x86_64 WSL2、Rust 1.95.0、锁定 `Cargo.lock` 的快照通过 40 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13、MariaDB 11.8.10 覆盖按需查询、排序和上限、条件变化、同名联结键、原始投影加显式键别名、投影缺键及解码失败。SQLite、PostgreSQL 和 MySQL 的真实 HTTP 验证分页结果和无排序时的 500，SQLite 另验证跨应用作用域读取时仍选择写连接。
- Scout 的 HTTP 导入和 Artisan 导入、Telescope 的查询归因、SQLite 和 MySQL 的会话认证以及 Passport 在 MySQL 上的四类撤销路径均通过。Passport 夹具显式设置 `app.locale = en` 以满足 BCP 47 配置要求，并验证跨 1000 行批次、模型事件次序及保存失败传播。Windows Rust 1.95.0 的严格 Clippy 和应用与扩展组合检查、格式检查、三语示例编译及 18 项文档浏览器检查通过。品牌检查保持既有 44 项位置。 [英文文档](../../../../docs/en/database/queries.md#chunking-results) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#chunking-results) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#chunking-results)
- 首轮链接耗尽隔离 WSL 验收盘空间，待构建停止并取得 Cargo 锁后，回收 16 个闲置的旧测试可执行文件，文件合计 2.72 GiB，验收盘恢复 2.69 GiB 可用。按受影响的七个测试目标以两路并发重建，保留依赖缓存和数据库，复验通过后验收盘约余 1.7 GiB，宿主 D 盘 38.47 GB。

## LR-03 分块流驱动列描述

- 承接 `master` 上的 `5d6231029023425d9d6a6cdb3b05bcdd017c46f6`。固定 Rust 的 `Query::column_names` 和 `AnyQuery::column_names` 均服务于 crate 内消费。驱动用预备语句返回列名，分块流用真实投影顺序定位联结中的限定键。OpenRust 沿用内部可见性，查询预备进入已有绑定、事务、读写选择和诊断路径。旧版未提供对应列描述入口。 [固定 Query 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/query.rs#L369-L380) · [固定 AnyQuery 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/neutral/query.rs#L246-L248)
- 通配元数据现在读取驱动返回的实际列，包含派生来源的原始 SQL 列与别名。原始投影也通过预备读取实际列数，允许多个表达式出现在限定键之前。原查询投影继续交给 `FromRow`。直接类型化读取的 `get::<T>`、`first::<T>`、`find::<T>`、`sole::<T>`、`cursor::<T>`、`value::<T>`、`pluck::<T>` 签名由后续批次处理。 [固定分块消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L50-L94) · [固定联结分页测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1569-L1599)
- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖，通过 21 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13、MariaDB 11.8.10 验证带绑定的多列原始投影、同名联结键、分组、派生来源以及预备失败后停止。PostgreSQL 在原生与模拟预编译两种模式下用序列验证列描述不求值；SQLite、PostgreSQL 和 MySQL 的真实 HTTP 返回正确的联结分块结果。Windows Rust 1.95.0 的严格 Clippy 与应用及扩展组合检查通过，格式、三语示例编译和 18 项浏览器检查通过。独立消费者确认上述七个类型化读取签名仍待对齐。 [英文文档](../../../../docs/en/database/queries.md#chunking-results) · [简体中文文档](../../../../docs/zh-Hans/database/queries.md#chunking-results) · [繁体中文文档](../../../../docs/zh-Hant/database/queries.md#chunking-results)

## LR-03 类型化查找与游标

- 承接 `master` 上的 `dee56b64ab8e474f027b7044c9d5943aee7e1acf`。固定查询构建器的 `find::<T>`、`sole::<T>` 和 `cursor::<T>` 借用构建器并在创建结果时捕获连接。模型查询另有 `cursor(&self)`，逐行装配模型，并拒绝显式关系预加载。旧版的批次游标没有相同的通用读取接口。 [固定查找与唯一行契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L160-L198) · [固定类型化游标](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L445-L468) · [固定模型游标](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L517-L533) · [固定查找与唯一行消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1081-L1106) · [固定流式消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1760-L1767)
- 表查询重用 `AnyQuery` 的驱动绑定、读写路由和 `FromRow`。`find::<T>` 返回可选记录，`sole::<T>` 区分零行和多行，`cursor::<T>` 与 `AnyQuery::cursor_as` 在第一次查询或解码错误时结束。模型游标保留作用域、属性转换和 `Retrieved` 事件，并在创建游标时解析模型查询的连接。关系装配沿用原有入口。
- 既有框架行入口迁移至 `find_row`、`sole_row` 和 `cursor_rows`，保留回调、任意驱动动态 `Row` 以及显式事务的借用语义。AI 会话历史与网关成本汇总继续使用同一 `cursor_rows` 实现。需在显式事务中从原生行解码时，使用 `into_query().cursor_as::<T>()`。
- SQLx 与模型游标沿用创建时选定的连接。轮询时只恢复仍有效的容器作用域，移除已关闭的上下文，避免查询监听误读过期的请求级绑定。
- WSL2 x86_64 用 Rust 1.95.0 和锁定的 `Cargo.lock` 构建七个框架测试目标，在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 通过 44 项定向回归。SQLite、PostgreSQL、MySQL 的实际 HTTP 验证类型化结果、模型水合、拒绝显式预加载和失败传播。SQLite 与 PostgreSQL 的独立 Artisan 子进程通过。回归另覆盖读写路由、作用域退出后读取、解码失败终止、提前释放、监听器重入和事务快照。
- 独立借用式消费者及 6 个三语示例编译通过，站点根路径与 `/docs/` 共 24 项浏览器检查通过。全仓格式检查、Windows Rust 1.95.0 定向严格 Clippy，以及根应用和受影响扩展的组合编译通过。品牌扫描的 44 处既有结果未变化。AI 扩展本批覆盖组合编译，外部供应商联调、macOS 本机复验与 REL-V01 继续跟踪。
- 接续表查询借用式 `get`、`first`、`value` 和 `pluck`。标量入口须区分别名、限定列、可空投影和无匹配行，并保留旧版动态列回调。模型的借用式 `get`、`first`、`find` 和 `sole` 另有接收者差异，模型 `get` 的集合返回值需要核对实际消费者。 [固定表查询执行入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L131-L291) · [固定限定取列消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1608-L1616) · [固定模型批量读取](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L175-L205) · [固定模型查找和唯一行](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L312-L472)

## LR-03 类型化批量与首行读取

- 从 `master` 的 `7715e98b589746304106d8ecc78ce5744dffd32a` 接续。固定 Laravel Rust 的 `get::<T>(&self)` 与 `first::<T>(&self)` 在调用时编译查询并捕获连接，返回不借用构建器的 Future。旧版的借用式缓冲读取返回动态行。当前 Query Builder 复用 `AnyQuery` 和 `FromRow`，覆盖多行、首行、无匹配行及解码失败。 [固定读取源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L131-L160) · [固定类型化读取消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1064-L1093)
- 既有动态消费者迁移到 `get_rows` 与 `first_row`，继续使用原有行映射、结果回调、SQL Server 路径及显式事务借用。需要在显式事务中获得原生类型化结果时，可用 `into_query().select_as::<T>()`。三语查询构建器及受影响的 OIDC、Socialite 和 AI SDK 示例已同步。
- 全工作区检查同时复现两个验证接入问题。HTTP 验证在既有装箱处使用 `ValidationFuture`，避免路由处理器展开驱动 Future。可空数值字段沿用同一组兼容数值列类型。实际请求验证具名错误包、预验证和模型列查找。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 67 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 覆盖借用式读取、读写路由和事务。前三库通过实际 HTTP，SQLite 与 PostgreSQL 通过独立 Artisan。验证路由与类型化数据库规则另按实际驱动复跑。独立借用式消费者和三语读取示例编译通过，三语站点在根路径与 `/docs/` 共通过 36 项浏览器检查。
- 根应用启用 Webhook Client 和 Webhook Server，在 SQLite 完成出站历史、重放审计、留存保护、并发清理与旧队列隔离验收。Fortify 单独启用 Sanctum，在 SQLite 验证挑战绑定、过期、事务读取和并发单次消费。Windows Rust 1.95.0 的默认工作区全目标编译、定向严格 Clippy，以及根应用、框架、Fortify 和内容审核的扩展组合编译通过。
- 调用方扫描触及 32 GB 停线后，守卫停止构建并持锁清理。Windows 卷释放 20.90 GB（19.47 GiB），可用 52.89 GB（49.26 GiB）。WSL ext4 挂载内释放 9.26 GB（8.62 GiB）。锁文件 inode 保留，后续从清理后的缓存重新编译。证据位于 `target/tmp/rel-v01-wsl/lr03-typed-read/`。

## LR-03 类型化取列

- 承接 `master` 的 `769d5621a5e3ac45d46f4d52d293991436464c9e`。固定 Laravel Rust 的 `value::<T>` 和 `pluck::<T>` 借用构建器并在调用时捕获连接。`value` 将无匹配行与 SQL `NULL` 都报告为 `None`，`pluck::<Option<T>>` 保留空值的位置。旧版已有借用式取列，但投影只在缺省时切换，无法保证限定列在联结中的位置。 [固定取列源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L210-L299) · [固定别名与限定列消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs#L1608-L1616)
- 已返回的列名或别名沿用原 SELECT。没有匹配投影时改选指定列。限定列按序号读取，前置通配符和原始 SQL 多列投影由驱动预备描述列宽，保留联结、去重和 UNION 的结果形状。动态值与结果回调调用方迁移到 `value_untyped` 和 `pluck_values`，`implode` 沿用动态取列路径。显式事务继续使用这些方法或先转换为原生查询。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 67 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13、MariaDB 11.8.10 覆盖空值、解码失败、限定列重名、通配符与原始投影展开、别名及 UNION。SQLite 核对作用域退出后仍使用捕获的读写连接。前三库通过实际 HTTP，SQLite 和 PostgreSQL 的独立 Artisan 消费者通过。三语查询构建器与具名连接文档共通过 24 项浏览器检查。
- 根应用单独组合启用 Webhook Client 与 Webhook Server，在 SQLite 通过出站历史、重放审计、留存保护、并发清理和旧队列隔离验收。Windows Rust 1.95.0 使用相关扩展组合通过全工作区全目标编译，框架定向严格 Clippy 与全仓格式检查通过。独立消费者通过借用式 `value` 和 `pluck` 的编译检查，并重新复现借用式 Eloquent `get`、`first`、`find` 和 `sole` 的签名差异。

## LR-03 借用式模型读取

- 从 `master` 的 `e93122acf6431db18f85d14d41c705bab660777d` 接续。固定 Laravel Rust 的 `get` 返回 `Vec<M>`，`first`、`find`、`sole` 及相邻缺失报错方法借用查询并捕获连接。独立消费者复现了此前的集合返回类型和查询所有权差异。旧版 `6d1a81924` 已有借用式底层行读取，未发现对应的 Eloquent 模型入口。 [固定模型查询源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L189-L475)
- 当前查询在调用时捕获连接与作用域结果，复用既有的模型水合、`retrieved` 事件和预加载。需要自定义集合键、集合操作或原有延迟执行路径的调用方使用 `get_collection`。查询只返回一条记录时，`sole` 继续执行既有模型回调；记录数不符时在关系预加载前报告错误。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 67 项定向回归。SQLite 核对作用域退出后的读写连接。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的实际 HTTP 覆盖重复读取、模型及其预加载关系、空结果、按键查找和多行错误。SQLite 与 PostgreSQL 的独立 Artisan 消费者通过。MariaDB 11.8.10 通过原生表达式回归。
- 另通过 SQLite、PostgreSQL 和 MySQL 的 28 项模型关系、事件、持久化及主键回归，包含 PostgreSQL 的两项独立事件测试。主键回归中两个用例复用同名表，在各驱动的新建测试库中先运行会清理表的单值用例，其余用例随后通过。
- 独立消费者确认公开读取 future 无需借用构造器。英语、简体中文、繁体中文的模型、集合和关系示例可独立编译，三语站点在根路径和 `/docs/` 通过 18 项浏览器检查。
- Windows Rust 1.95.0 的全工作区全目标编译覆盖 Sanctum、Fortify、Webhook、AI 网关、Scout 等可选扩展组合，框架及受影响测试的严格 Clippy 通过。WSL2 全仓格式检查通过，品牌检查与基准的 44 处既有记录一致。
- `find` 及 `find_or_fail` 目前沿用数据库值主键转换。另用独立消费者确认整数主键仍接受文本，以及 `find_many` 仍返回集合。继续核对固定上游的 `Model::Key`、主键类型约束和借用式 `find_many`。

## LR-03 模型主键与借用式批量查找

- 从 `master` 的 `edc9ee5f834c7e2726416b16af8fd58b89b7f629` 接续。固定 Laravel Rust 用 `Model::Key` 约束模型的直接查找与查询构建器的查找，`find_many` 借用查询并接受拥有或借用的模型键，返回 `Vec<M>`。上一批独立消费者确认本地错误类型可以编译、批量结果无法赋给 `Vec<M>`。旧版 `6d1a81924` 未发现相同的模型查询入口。 [固定模型查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L369-L404)
- 手写模型与生成模板需要声明 `Model::Key`。声明宏沿用已提取的主键字段类型，多态关系复用同一关联类型。查询复用声明列的类型比较、主键限定、模型水合、关系预加载及连接捕获。接收数据库动态值的认证、队列、扩展和仓储路径使用 `find_value` 或 `find_value_or_fail`。保留 `find_many_values`、`find_many_collection` 和既有要求每个键都命中的集合接口。
- Rust 1.95.0 的独立消费者核对声明式整数主键、列比较、借用切片、可脱离构造器的批量 future，并确认文本键在模型直接查询和 Builder 上均由编译器拒绝。三语示例独立编译，文档站根路径与 `/docs/` 共通过 18 项浏览器检查。实际 `make:model` 生成代码后独立编译，配套的模型分层验证通过 11 项。
- WSL2 x86_64 使用锁定依赖通过 81 项定向回归。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 检查枚举主键、借用批量结果及已有全局作用域。SQLite 与 PostgreSQL 通过实际 Artisan，三库使用实际 HTTP 检查查询和预加载。MariaDB 11.8.10 通过原生表达式回归。默认连接覆盖调用在 `Db::using_connection` 作用域内外的两种行为，独立 SQLite Worker 验证从写库恢复模型、加载关系和处理缺失模型。
- Passport 依据配置使用 UUID 或自增整数，模型主键声明为动态 `Value`。MySQL 的客户端键类型切换、事务及连接 HTTP 消费者、管理端撤销实际请求通过。动态配置错误在读查询时检查。完整 SQLite Worker 套件通过模型恢复阶段，在随后 `queue:failed --json` 列表断言处失败，列入 LR-04 复核。
- Windows Rust 1.95.0 全工作区全目标编译及框架严格 Clippy 通过。品牌检查与上一批的 44 处既有结果一致。

## LR-03 声明式模型静态读取

- 从 `master` 的 `4a3493b71a218d554a394dbaeb9346498b6c75fb` 接续。固定 Laravel Rust 的 `#[model]` 为声明模型生成固有的 `all`、`find`、`find_or_fail`、`find_many` 和 `first_where`。接续前在独立消费者里只导入模型宏，五个入口均报 E0599。旧版 `6d1a81924` 未发现可复用的同类公开查询入口。 [固定模型宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L637-L671)
- 固有方法将读取交给同一个声明式 Builder。批量结果直接返回 `Vec`，条件入口接收结构化谓词，查询沿用调用时捕获连接和模型作用域。通用或手写模型仍可经 `Model` trait 使用原集合入口，查询需要集合键时使用 `get_collection`。邻接的静态 `destroy`、`first_or_create`、`update_or_create` 及实例读取按各自契约继续复核。
- Rust 1.95.0 的独立消费者在未导入 `Model` trait 的情况下编译全部五个入口，并确认单键和批量入口拒绝不兼容的键。三语示例独立编译，三语站点在根路径和 `/docs/` 通过 18 项浏览器检查。
- WSL2 x86_64 在 Rust 1.95.0 和锁定依赖下通过 81 项定向回归。`database_typed_eager` 覆盖 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的匹配、空列表、缺失模型和数据库错误。SQLite 真实 HTTP 检查正常响应及缺失模型的 404，PostgreSQL 还经独立 Artisan 子进程执行同一模型查询。`database_raw_expression` 检查在应用作用域内建查询、离开作用域后执行以及副本选择。MariaDB 11.8.10 通过原生表达式回归。数据库错误用带表名的缺失列验证，避开 SQLite 将未限定的双引号名称解释为字符串的行为。
- Windows Rust 1.95.0 的 `cargo check --workspace --all-targets --locked` 及相关扩展 feature 组合通过，框架库和五个相关测试目标的 `cargo clippy -- -D warnings` 通过。`cargo fmt --all --check` 和 `git diff --check` 通过。品牌检查与上一批的 44 处既有记录一致。

## LR-03 声明式模型按主键批量删除

- 从 `master` 的 `4be7e1052618994295875d64500e2de03146d708` 接续。固定 Laravel Rust 的声明式 `destroy` 接受借用或拥有主键的迭代器，先加载模型，再逐条执行删除并返回影响行数。上游测试覆盖借用字符串主键、缺失主键及删除钩子错误。本地独立消费者只导入模型宏时得到 E0599，旧版 `6d1a81924` 未找到同类声明式接口。 [固定删除实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L526-L540) · [借用主键](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/models.rs#L426-L460) · [删除钩子](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_lifecycle.rs#L682-L689)
- 固有 `destroy` 从声明式 `find_many` 继承模型作用域和查询连接，再沿用既有逐模型删除路径、观察者和软删除处理。保留 `<M as Model>::destroy(keys)` 的动态主键入口及 `force_destroy`。现有仓内标量调用使用手写模型。独立消费者继续确认静态 `first_or_create` 和 `update_or_create` 缺失，且 `FindOrCreate`、`FoundOrCreated` 无法导入。创查需要实现条件默认值、创建结果类型及唯一索引冲突恢复。 [固定创查实现及结果类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L555-L700)
- Rust 1.95.0 独立消费者编译借用整数、借用字符串、拥有 UUID 及动态 trait 键入口，并确认声明为整数的模型拒绝字符串键。三个语言版本的示例均独立编译，站点内容与构建通过，根路径和 `/docs/` 共通过 18 项浏览器检查。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 84 项定向回归。`database_typed_eager` 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证借用切片、重复和缺失主键、空迭代器、取消及钩子错误。SQLite HTTP 验证删除数量和删除后的查询，PostgreSQL 独立 Artisan 执行相同生命周期。`eloquent_events` 在三库复验手写模型逐行删除、取消及软删除，PostgreSQL 显式执行隔离用例 `model_delete_events_on_postgres`。MariaDB 11.8.10 运行底层原生表达式回归。
- Windows Rust 1.95.0 使用锁定依赖通过全工作区全目标及相关扩展 feature 组合的 `cargo check`，框架库和六个相关测试目标的严格 Clippy 通过。`cargo fmt --all --check` 和 `git diff --check` 通过。品牌扫描仍报告基线中的 44 处记录。

## LR-03 声明式模型查找、更新与创建

- 从 `master` 的 `89a6e574f7f7137c687ccc5388af950689a24e2a` 接续。固定 Laravel Rust 的 `first_or_create` 和 `update_or_create` 接收结构化条件及 `IntoCreate` 输入。直接等待返回模型，`found_or_created()` 另返回插入状态。独立消费者确认旧入口报 E0599、结果类型导入报 E0432。固定 Rust 同时定义显式输入优先、唯一冲突后回读及事务内用保存点恢复，旧版 `6d1a81924` 未发现同类声明式实现。 [固定实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L555-L699) · [固定并发用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/models.rs#L1666-L1736)
- 复用声明式关系的等值条件提取、类型化创建与实例更新。创建采用直接相连的本模型等值及空值条件再覆盖显式输入，更新只应用显式输入。先查询原连接，唯一冲突后沿同一条件从写连接加锁回读。更新已有模型可关联已存在的所属模型；同时新建关联记录的更新或创建路径保留数据库冲突错误。现有动态 Builder 入口的签名和行为沿用。
- Rust 1.95.0 独立消费者在未导入 `Model` trait 的情况下编译两个固有入口、`FindOrCreate` 和 `FoundOrCreated`，并独立编译三语文档示例。最终三语站点在根路径和 `/docs/` 通过 18 项浏览器检查。
- WSL2 x86_64 用 Rust 1.95.0 和锁定依赖通过 84 项定向回归。`database_typed_eager` 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证条件初始值、显式更新、创建结果、无匹配冲突、关联模型和并发写入。PostgreSQL 和 MySQL 用独立物理连接抢先插入，分别在两个事务中检查找到竞争记录及更新竞争记录，验证保存点回滚后外层仍可写入并提交。SQLite TCP HTTP 及 PostgreSQL 独立 Artisan 均实际执行创查。关系回归验证关联已有所属模型、创建新所属模型及拒绝在已有记录上创建所属模型。
- Windows Rust 1.95.0 使用锁定依赖通过 `cargo check --workspace --all-targets` 及相关扩展 feature 组合，框架库和六个相关测试目标通过严格 Clippy。`cargo fmt --all --check` 和 `git diff --check` 通过，品牌检查维持基线的 44 处记录。
- 接续核对实例读取时，独立消费者确认声明式 `fresh` 和 `refresh` 都需从现有 trait 引入。固定 Rust 把两个入口生成在模型上，`fresh` 的 future 可脱离原模型，`refresh` 返回 `()`，并在成功后替换实例及已加载关系。 [固定实例读取定义](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L821-L848)

## LR-03 声明式模型实例回读

- 从 `master` 的 `1ea997fd11ef759b7816cdfba560929532926bda` 接续。固定 Laravel Rust 通过模型读入的连接和当前类型化主键执行 `fresh`、`refresh`。前者返回脱离模型借用的可选实例，后者重载已加载的声明式关系并在成功后整体替换，返回 `()`。旧工作树的独立调用报 E0599，旧版 `6d1a81924` 未找到对应模型方法。 [回读查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L542-L553) · [已加载关系回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_relations.rs#L1745-L1759)
- 声明式入口复用模型查询构建器的连接、读写路由和查询作用域。当前主键优先用类型化查询的数据库绑定转换，保留转换错误。`refresh` 在临时实例上加载原声明式关系，查询、解码或关系加载失败均保留原实例。`Model::fresh`、`Model::refresh` 和锁定刷新沿用原主键、写连接及动态模型契约，使用完全限定的 trait 调用可保有此行为。
- Rust 1.95.0 独立消费者在未导入 `Model` 时编译两种固有调用，确认创建 `fresh` future 后可释放原实例，`refresh` 的结果类型为 `()`。另一独立消费者使用仅提供序列化的已有主键类型编译模型并实际验证绑定值。三语示例分别编译，最终站点在根路径和 `/docs/` 共通过 18 项浏览器检查。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 86 项定向回归。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 覆盖当前主键、独立实例、已加载关系及未加载关系、枚举键绑定错误、缺失记录和关系加载失败。SQLite 真实 HTTP 验证正常回读及缺失记录的 404，PostgreSQL 独立 Artisan 执行同一回读用例。SQLite 读写分离验证声明式回读从读库取值，显式 trait 回读从写库取值。SQLite、MySQL 8.4 的手写模型回归验证原主键、软删除和锁定刷新路径。
- Windows Rust 1.95.0 使用锁定依赖通过全工作区全目标及相关扩展 feature 组合检查，框架库和七个相关测试目标通过严格 Clippy。首次 Clippy 复用了旧过程宏，宏源码哈希校验后刷新隔离快照的文件时间，重编过程宏并通过。`cargo fmt --all --check` 和 `git diff --check` 通过，品牌扫描维持基线的 44 处记录。
- 邻接的 `update_values`、`load`、`load_missing`、`load_count`、`load_exists` 和 `without_relations` 在同类独立消费者中仍报 E0599，接续按固定实例 API 核对。 [固定实例写入和关系方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L854-L923)

## LR-03 声明式模型直接更新和关系加载

- 从 `master` 的 `1d5ee94db7119b9ebca192fc9e918b56b825bc15` 接续。固定 Laravel Rust 在声明式模型上生成 `update_values`、`without_relations`、两个关系加载入口及六个关系聚合入口。独立消费者在改动前需要将 `Model` trait 引入作用域。旧版 `6d1a81924` 没有同类声明式入口。 [固定模型宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L854-L932) · [固定更新用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/models.rs#L2315-L2346)
- 固有 `update_values` 沿用模型查询的表达式更新、时间戳和类型化当前键，再经固有 `refresh` 加载现有关系。直接写入不派发更新事件。回读失败返回错误，调用方可用外层事务控制已完成的写入。原主键及写入回读共同回滚的既有契约可经显式 `Model::update_values` 调用。固有关系方法委托切片 `ModelList` 执行。实例副本保留业务字段、连接、列的原始值和已有 Pivot 写入身份，清理关联与额外投影。
- Rust 1.95.0 的独立消费者编译直接更新、副本清理及八个加载和聚合方法，示例无需引入 `Model` trait。三种语言的更新和关系示例分别编译，站点根路径和 `/docs/` 的 18 项浏览器检查均通过。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 91 项定向回归。`database_typed_eager` 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证当前主键定位、数据库计算表达式、显式及自动时间戳、更新观察者计数、回读失败后数据库写入已完成且内存实例保留、缺失关系补载、六种聚合与副本清理。SQLite TCP HTTP 实际执行实例直接更新和关系加载，PostgreSQL 独立 Artisan 执行同一模型消费者。`database_model_write_values` 的三库、HTTP 及 Artisan 共五项验收复核手写模型的 JSON 路径更新、原主键和回读失败回滚。
- Windows Rust 1.95.0 使用锁定依赖通过全工作区全目标及相关扩展 feature 组合检查。框架库和八个相关测试目标通过严格 Clippy。首次构建缺少集成测试的 `Relation` 导入，补齐后重跑通过。`cargo fmt --all --check` 和 `git diff --check` 通过，品牌扫描维持基线的 44 处记录。
- 接续核对实例身份、复制和删除。独立消费者确认 `is`、`is_not`、`replicate`、`delete_quietly` 和 `delete` 在未导入 `Model` 时均报 E0599，`Replica` 报 E0432。固定基线的 `is` 比较同类型的当前键和连接，`Replica` 作为创建输入，删除接收所有权并返回 `Result<()>`。 [固定实例方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L811-L903) · [固定复制输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L577-L615)

## LR-03 声明式模型实例身份比较

- 从 `master` 的 `26fc57540ece9dd476da0a2ee7e6bd78edbb9123` 接续。固定 Laravel Rust 比较相同模型类型的当前主键和有效连接。修改非主键字段不影响身份，反序列化模型按其有效默认连接比较。本地旧版 `6d1a81924` 没有同类声明式入口。 [固定实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/query.rs#L70-L85) · [固定用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/models.rs#L522-L559)
- 固有 `is` 优先使用主键的 `PartialEq`。对旧有仅支持序列化的主键，复用既有声明式列值转换，转换失败时比较结果为 `false`。加载的连接、模型指定的连接和当前应用默认连接依次参与解析。`is_not` 反转比较结果。跨类型比较继续通过显式 `Model::is` 调用。
- Rust 1.95.0 独立消费者直接调用两个固有方法，并编译显式的跨模型类型比较。跨类型固有调用按预期报 E0308，旧版非 `PartialEq` 主键的运行示例通过。三语页已更新，VitePress 根路径和 `/docs/` 的 18 项浏览器检查通过。
- WSL2 x86_64 使用 Rust 1.95.0 和锁定依赖通过 91 项定向回归。`database_typed_eager` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证当前主键、已修改的普通列、跨连接同名同键及反序列化模型对默认连接的解析。实际 SQLite HTTP `/api/authors/with-declared-models` 和 PostgreSQL 独立 Artisan `db:typed-eager` 执行同一身份比较用例。首轮身份测试与关系测试复用了同一暂存表，改为独立测试连接后整组重跑通过。
- Windows Rust 1.95.0 通过 `cargo check --workspace --all-targets --locked --offline` 及 17 项相关 feature 的组合检查。框架库和八个相关测试目标通过 `cargo clippy -- -D warnings`，品牌扫描维持基线的 44 处记录。
- 接续处理作为创建输入的 `Replica`、`replicate` 及实例删除。固定 `delete_quietly` 仍运行 `Hooks::deleting`，本地 `Model::without_events` 会静默已注册的 `Deleting` 观察者。需在删除验收中覆盖独立钩子错误及静默事件。 [固定生命周期接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/lifecycle.rs#L53-L96) · [固定静默写入用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_lifecycle.rs#L722-L751)

## LR-03 声明式模型复制

- 从 `master` 的 `efe4c0000a1cf74f0c7ee3aea0bd792100011044` 接续。固定 Laravel Rust 的 `Replica` 是借用模型的创建输入，支持按类型化列排除，并由创建入口重新分配主键和时间戳。原仓同名 `Model::replicate` 返回可修改的未保存实例，沿用源连接并触发复制事件。独立基线消费者缺少固有方法和 `Replica`。旧版 `6d1a81924` 未找到同类创建输入。 [固定复制类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L577-L615) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/models.rs#L1510-L1602)
- 声明式 `replicate()` 以当前字段填充既有 `create!` 和创建构建器，保留外键列，省略主键、时间戳和关联槽。类型化列优先走正常 `FillValue` 写入，旧有自定义列保留未修改时的存储值。显式 `Model::replicate` 保留原契约。类型化 UUID 和 ULID 主键含 `Newtype` 包装，通过现有生成器填充，手工字符串键照常要求输入。
- Rust 1.95.0 独立消费者编译三语复制示例，跨模型类型的 `fill` 按预期报 E0277。自定义列运行示例验证旧有存储表示和未保存字段修改。VitePress 根路径和 `/docs/` 的 18 项浏览器检查通过。
- WSL2 x86_64 在 Rust 1.95.0 和锁定依赖下通过 91 项定向回归。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 `database_typed_eager` 覆盖 `create!` 覆盖字段、构建器 `fill`、数组和元组排除列、别名的必填错误、二进制内容、关联与外键、重新分配整数／UUIDv7／包装 ULID 主键和自定义字符串主键。实际 SQLite HTTP `POST /api/declared-writes` 与 PostgreSQL 独立 Artisan `db:typed-eager` 执行相同复制用例。首次测试编译缺少 `Blueprint::string` 的长度参数，按本地签名补齐后通过。
- Windows Rust 1.95.0 使用锁定依赖通过 `cargo check --workspace --all-targets` 及 17 项相关 feature 的组合检查，框架库和八个定向目标通过 `cargo clippy -- -D warnings`。`cargo fmt --all --check` 和 `git diff --check` 通过，品牌扫描维持基线的 44 处记录。
- 后续独立消费者核对确认 `Hooks`、`Draft` 和 `Changes` 的公开导入报 E0432，`#[model(hooks)]` 的标志语法尚不接受。删除验收需要同时覆盖钩子返回错误、事件抑制和批量删除的实际影响行数。固定复制用例中的声明式 `PasswordHash` 列在本地仍缺 `QueryDecode`，由声明式敏感类型契约补齐后复核复制。 [固定钩子类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/lifecycle.rs#L53-L134) · [固定删除实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L504-L542)
- 新增主键生成签名的 `Option` 使用完整路径。遮蔽 `Option` 的独立编译探针仍在既有 `Newtype::nested_value` 展开报 E0053，归入输入派生宏的标识符解析问题。

## LR-03 声明式模型实例删除

- 从 `master` 的 `818de8c0ae5815cf6ec3bb3abde6b58314318ba3` 接续。固定 Laravel Rust 的实例删除消耗所有权，按当前键和已有连接选行，删除语句的返回值参与 `destroy` 的计数。`Hooks::deleting` 的错误会先于删除语句返回。静默删除仍执行该钩子。旧版 `6d1a81924` 未找到这组声明式方法。 [固定删除实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L503-L542) · [固定钩子测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_lifecycle.rs#L657-L751)
- 新增声明式 `delete`、`delete_quietly` 和 `#[model(hooks)]` 的删除钩子。`destroy` 复用相同删除路径，合计 SQL 实际影响行数。保留既有 `Deleting` 观察者的取消语义、`Deleted` 派发和显式 `Model::delete` 的借用调用。已绑定中间表实例复用原有复合键约束。
- Rust 1.95.0 的独立消费者编译拥有式删除、显式借用删除、默认钩子及三语示例。缺少 `Hooks` 实现的模型报 E0277，删除后复用原实例报 E0382。VitePress 根路径和 `/docs/` 的 18 项浏览器检查通过。
- WSL2 x86_64 在 Rust 1.95.0 和锁定依赖下通过 91 项定向回归。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 `database_typed_eager` 验证修改当前主键后的选行、常规 `Deleted`、静默删除无事件且仍传播钩子错误、实际零影响行数以及批量钩子失败时保留已删除结果。SQLite 实际 HTTP `DELETE /api/declared-deletions` 和 PostgreSQL 独立 Artisan `db:typed-eager` 执行同一消费者。现有观察者取消、错误和 `eloquent_events` 回归也通过。
- `cargo test --locked --offline -p openrust-routing-macros --lib` 的四项宏回归通过。
- Windows Rust 1.95.0 使用锁定依赖通过工作区全目标与 17 项相关 feature 的组合检查，框架库和八个定向目标通过 `cargo clippy -- -D warnings`。`cargo fmt --all --check` 和 `git diff --check` 通过，品牌扫描维持基线的 44 处记录。
- 创建和更新的钩子契约继续跟踪。固定创建在生成主键和时间戳前向 `Draft` 提供待写字段，更新在写入前将变更快照交给 `Hooks::updating`，还要保留钩子修改或撤销普通列与算术更新的结果。显式直接写入继续沿已验的无钩子路径。 [固定创建路径](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L405-L445) · [固定更新路径](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L455-L507)

## LR-03 声明式模型创建钩子

- 从 `master` 的 `dd3585cbff0b12531d220f39bc61beae35babc7a` 接续。固定 Laravel Rust 在创建流程解析关联键及显式输入后，把 `Draft` 传给 `Hooks::creating`，然后生成自动主键及时间戳并执行 SQL。类型化等值条件可读，普通列表达式提供的默认值只用于插入。旧版 `6d1a81924` 未见同类公开草稿类型。 [固定创建实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L399-L469) · [固定草稿类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/lifecycle.rs#L99-L144) · [固定条件用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_lifecycle.rs#L892-L917)
- `Draft::get` 提供声明类型的借用，区分缺省和显式 NULL。`Draft::set` 使用现行 `FillValue` 写入转换，并把转换错误交给创建调用方。已解析的等值条件保持类型来源，显式字段与最终关联键按创建优先级覆盖默认值。声明式普通创建、绑定关联、批量创建、查找或创建及声明式工厂创建接入钩子。行级 `insert` 和 `upsert` 沿直接写入路径。
- 关联创建自行开启事务时，整个创建过程进入同一事务范围。钩子及同步观察者通过同一连接发起的查询共享正在使用的会话，新增夹具覆盖钩子读回尚未提交的父记录及失败后的关联行和观察者写入回滚。
- Rust 1.95.0 独立消费者编译三语创建示例和默认草稿，使用别的模型列写入草稿按预期报 E0308。VitePress 根路径和 `/docs/` 的 18 项浏览器检查通过。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖构建定向测试并运行 91 项，全部通过。SQLite TCP `POST /api/declared-writes`、PostgreSQL 18.7 独立 Artisan `db:typed-eager` 及 MySQL 8.4.13、PostgreSQL、SQLite 的声明式模型测试验证同一夹具。该夹具覆盖显式 NULL、类型化与普通条件、静默事件、已有记录跳过钩子、关联与工厂、回滚及直接插入。MariaDB 11.8.10 执行原始表达式回归。
- Rust 1.95.0 格式、Windows x64 17 项可选 feature 组合下的 `cargo check --workspace --all-targets --locked --offline`，以及框架库和 8 个受影响测试目标的 `cargo clippy -- -D warnings` 通过。品牌扫描的既有 44 项记录未增加，`git diff --check` 通过。macOS 本机与最终 REL-V01 待验。
- `Factory::create` 和计数工厂的直接入口见下一节。更新钩子、`Changes` 及更新事件仍待实现和验收。 [工厂创建钩子和事务](#lr-03-工厂创建钩子和事务)

## LR-03 工厂创建钩子和事务

- 从 `master` 的 `f1cb1d665c9edf45897dfcfc8c865144514da3c0` 接续。固定 Laravel Rust 的 `Factory::create` 构建单行创建，`Many::create` 在同一事务按顺序创建所有模型。`after_creating` 失败时回滚关联写入。旧版 `6d1a81924` 的查询工厂只提供查询构建能力，现行模型工厂已有顺序状态、关联解析和事务装配，可直接复用。 [单个工厂入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L187-L197) · [计数工厂入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L345-L355) · [固定回滚用例](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs#L504-L538)
- 声明式模型的工厂直接创建与 `create!` 工厂入口共用创建草稿投影。现行 `Factory::create().await` 的调用与返回类型保留，列覆盖仍可使用工厂状态、`create_one` 或 `create!` 构建器。工厂事务覆盖声明式计数、显式多条记录及涉及关联或创建后回调的单行写入。已有手写模型保留其工厂保存和事务行为。通过同一工厂重试时按新事务重新解析回滚的所属模型。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖运行 94 项定向回归，全部通过。声明式工厂由 SQLite 实际 `POST /api/declared-writes`、PostgreSQL 独立 Artisan `db:typed-eager`、SQLite／PostgreSQL／MySQL 原生测试执行同一场景，包含正常与静默创建、工厂构造和直接插入、所属模型生成失败后原工厂重试、第二条记录钩子或回调失败时整批回滚。另通过手写模型工厂在 SQLite、MySQL 和 HTTP 种子消费者的回归。
- Rust 1.95.0 的格式检查、Windows x64 工作区全目标和 17 项可选 feature 组合检查、框架及工厂消费者的严格 Clippy 通过。独立编译三语工厂示例和草稿正反例，VitePress 构建及两种路径下的 18 项浏览器检查通过。品牌扫描维持 44 项基线记录。macOS 本机和最终 REL-V01 待验。
- 工厂直接插入的关联及回调边界见 [直接批量插入](#lr-03-工厂直接批量插入)。工厂构建器的公开入口与迁移见 [单条创建](#lr-03-工厂单条创建构建器)。更新钩子和事件继续跟踪。

## LR-03 声明式模型更新钩子

- 从 `master` 的 `50f18b376e367e2a4690a63bcb9f760720526aa1` 接续。固定 Laravel Rust 在解析实例更新输入后保存前后快照，执行 `Hooks::updating`，判断钩子是否撤销全部变更，再生成时间戳和写入。钩子修改了算术列的最终值时保存该值，其余算术列保留 SQL 表达式。旧版 `6d1a81924` 无对应的模型更新快照类型。 [固定更新流程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L447-L507) · [固定快照契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/lifecycle.rs#L168-L353) · [固定类型化消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_lifecycle.rs#L412-L470)
- 模型声明列携带字段访问器，`Changes::old` 和 `Changes::new` 借用原始 Rust 字段类型，`Change` 提供有顺序的数据库值。构造快照时沿用本仓声明列、原始属性及转换等价性，转换失败交给调用方。实例更新、更新宏和 `update_or_create` 的已有记录分支使用同一个钩子。静默更新仍执行钩子，批量和直接值更新沿现有直接写入入口。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖运行 94 项定向回归，全部通过。SQLite 实际 `POST /api/declared-writes`、PostgreSQL 独立 Artisan `db:typed-eager` 和 SQLite／PostgreSQL／MySQL 原生声明模型测试执行同一夹具，覆盖类型化新旧值及顺序、显式时间戳、钩子失败、撤销时无 UPDATE、算术表达式、静默事件和批量／直接写入绕过钩子。
- Rust 1.95.0 格式检查、Windows x64 工作区全目标及 17 项可选 feature 组合检查和定向严格 Clippy 通过。独立编译三语钩子示例和 `Changes` 正例，跨模型列按预期报 E0308。三语 VitePress 构建、两种站点路径的 18 项浏览器检查通过，品牌扫描维持 44 项基线记录。macOS 本机和最终 REL-V01 待验。
- 本批复用既有模型观察者和脏字段持久化。快照从套用本次输入前的实例开始。更新事件与 Worker 快照见后续记录，更新开始前已有脏字段的持久化语义继续跟踪。 [声明式模型类型化更新事件](#lr-03-声明式模型类型化更新事件)

## LR-03 声明式模型类型化更新事件

- 从 `master` 的 `b2107f5c3676a36b6f4d15670536da2af4d681df` 接续。固定 Laravel Rust 在实例写入后派发 `Updated<M>`，同步监听器读取模型和新旧值，排队时仅保存模型标识与变更列名，Worker 重新加载模型。旧版没有对应的类型化更新事件与快照恢复。本仓已有 Eloquent 观察者、派发器及 `ModelIdentifier`，复用这些入口。 [固定事件](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/lifecycle.rs#L380-L391) · [固定队列格式](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/queue/src/queue/models.rs#L139-L176)
- 声明式实例更新在写入和刷新后形成快照，通过 `Updated::<M>::event_name()` 暴露类型化事件，沿用既有模型观察者的派发顺序。普通 Serde 事件继续用同一队列注册入口。类型化更新事件复用模型标识恢复机制，保留实际连接，略过已加载关系，并在没有显式覆盖时选择提交后派发。
- 复核完整 SQLite Worker 套件已登记的失败列表断言。实测 `RUST_TEST_THREADS=1` 时 Rust 测试运行器会把用例名写到 `queue:failed --json` 的 JSON 行之前。命令独立读取失败表可返回完整列表，按常规并发设置复跑完整套件可越过此处。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖通过 96 项定向回归。SQLite、PostgreSQL 和 MySQL 使用真实 HTTP 触发类型化事件，用独立 `queue:work` 验收工作进程读到更新后的最新记录、仅恢复列名、略过加载的关联、模型缺失失败。HTTP 夹具还验证同步新旧值、时间戳、静默及相同输入无额外事件、事务提交及回滚。现有 Serde 事件通过独立 Worker 回归。
- Windows x64 工作区全目标、17 项可选 feature 组合检查及定向严格 Clippy 通过。独立消费者编译三语注册示例，跨模型列按预期被拒绝。VitePress 构建与 18 项浏览器检查通过，品牌检查维持基线。macOS 本机和最终 REL-V01 待验。
- 静默、批量和直接值更新沿现有边界。已有脏字段的持久化语义见后续记录。 [声明式实例更新的写入范围](#lr-03-声明式实例更新的写入范围)

## LR-03 声明式实例更新的写入范围

- 从 `master` 的 `32d273d3127177c28696ffbff606ba1ceb7993ec` 接续。固定 Laravel Rust 在套用字段前捕获当前主键和模型快照，持久化本次操作与钩子实际改变的字段，并按更新前的主键定位记录。此前本仓构建器保存时直接读取相对原始数据库快照的所有脏字段，可能写入不属于本次更新的改动。旧版脏字段入口按数据库原始值比较，可继续用于显式 `Model::save`。 [固定更新输入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L224-L252) · [固定写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs#L457-L507)
- 实例 `update()`、`update!` 和 `update_or_create` 的命中分支按实例快照计算 SQL 列。无本次变更时跳过写入和更新事件。保留原子算术表达式和观察者修改，数据库原始快照按已写入及回读的值同步。普通声明模型使用本次更新前的当前主键，已有中间表实例继续按原复合身份约束。未写入的本地编辑继续保持为脏字段，可由显式 `Model::save` 保存。
- WSL2 Linux x86_64 使用 Rust 1.95.0 与锁定依赖通过 96 项定向回归。三库声明式模型测试、SQLite 真实 HTTP 和 PostgreSQL 独立 Artisan 验证同一实例夹具，覆盖此前未保存的字段、无操作更新、算术更新、当前主键和显式 `Model::save` 行为。三库真实 HTTP 和独立 `queue:work` 验证同步监听器能看到内存待保存值，队列 Worker 读取数据库保留的值。
- Windows x64 工作区全目标和 17 项可选 feature 组合检查、定向严格 Clippy、Rust 格式检查及独立三语示例编译通过。VitePress 构建和 18 项浏览器检查通过，品牌检查与基线一致。macOS 本机和最终 REL-V01 待验。
- HTTP 和 Worker 消费者分别检查请求中已有的待保存草稿仍可在同步事件的模型快照中读取，数据库和队列列名快照只反映本次写入。

## LR-03 工厂直接批量插入

- 从 `master` 的 `966c8dacf03fff98b24f438163c9b16d8a419735` 接续。固定 Laravel Rust 的 `Many::insert()` 返回实际影响行数，无模型钩子或事件。已有父记录可直接关联或从回收池获取，未覆盖的待创建父记录、子关系及 `after_creating` 会在写入前拒绝。按连续同形列和参数上限分批；缺必需列在开始插入前报错。旧版 `6d1a81924` 的查询工厂未定义模型批量插入关系或回调语义，复用现有模型工厂的延迟解析和 Query 影响行数入口。 [固定签名和分批](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L357-L391) · [固定行准备](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L390-L403) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs#L544-L595)
- 公开调用迁移把 `count(n).insert(attributes)` 改为 `count(n).state(...).insert()`，空覆盖直接 `.insert()`。显式连接及父状态上下文继续由对应入口接受覆盖属性。原先通过 `after_making` 改写的插入值迁移到 `state`，需要模型回调或关联写入的消费者改用 `create`。回归与三语文档随实现更新。

- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖通过 27 项定向用例。SQLite、PostgreSQL、MySQL、真实 HTTP 和独立 Artisan 执行同一声明模型夹具，验证复用已有父记录、状态覆盖、缺列、关联和回调拒绝，以及 6,001 条同形行分成两条语句。不同列分开写入，验证数据库独立语句失败时已写行的行为，且无模型事件。应用 db:seed 和手写模型投影通过 SQLite 和 MySQL 相关消费者验证。
- Windows x64 工作区全目标和 17 项可选 feature 的组合、定向严格 Clippy、Rust 格式检查通过。六个三语公开示例独立编译通过，VitePress 构建和两种路径下共 18 项浏览器检查通过。品牌检查与基线一致。macOS 本机和最终 REL-V01 待验。

## LR-03 工厂单条创建构建器

- 从 `master` 的 `529f67cde6aef3dba390f1e52cf09d597180db69` 接续。固定 `Factory::create(self)` 返回模型自己的 `Model::Create`，支持类型化列 setter、父关系、静默以及等待创建。固定消费者在工厂状态之后用 setter 覆盖同一列。旧版 `6d1a81924` 的查询工厂没有对应的模型创建入口。本仓已在 `create!((factory) { ... })` 接入同一套创建构建器与关联事务。 [固定创建签名](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L184-L198) · [固定模型关联类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/mod.rs#L110-L122) · [实际 setter 消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs#L187-L197)
- 公开迁移将 `create()` 交给模型的类型化构建器。手写 `Model` 实现和生成模板声明默认的 `CreateBuilder<Self>`，声明式宏选择自身的构建器。需要借用并重复执行同一个工厂时沿用 `create_one`、`create_on` 或显式状态入口。原有动态模型保存及连接规则须通过真实 Seeder 和数据库消费者复验。
- 此批仍在等待时解析连接并生成草稿。后续变更见[工厂构造求值时机](#lr-03-工厂构造求值时机)与[计数工厂创建](#lr-03-计数工厂创建构建器)。

- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖通过 36 项定向回归。三库、真实 HTTP 和独立 Artisan 执行同一声明模型消费者，验证状态覆盖、显式父记录覆盖、静默时钩子和事件边界，以及回调失败后父子和审计记录回滚。Seeder 实测手写模型的默认构建器和显式连接，Passport 经真实 MySQL 和 HTTP 验证客户端工厂状态与写入。
- Windows x64 工作区全目标和 17 项可选 feature 的组合、定向严格 Clippy、全仓 Rust 格式检查通过。三语的 15 个公开示例独立编译通过，拒绝无效 setter；Artisan 生成的新手写模型及其工厂消费者独立编译通过。VitePress 构建和两种路径下共 18 项浏览器检查通过。品牌检查与基线一致。验收日志保存在 `target/tmp/rel-v01-wsl/lr03-factory-create-builder/`。macOS 本机和最终 REL-V01 待验。

## LR-03 计数工厂创建构建器

- 从 `master` 的 `9e6beae1906996e8955ba289e6b95fafd3c40bb2` 接续。固定 Laravel Rust 的 `Many::create(self)` 返回 `CreateMany<M>`，等待后返回按输入顺序排列的 `Vec<M>`。`quietly()` 抑制模型事件并保留钩子，逐条完成写入、关系和创建回调，其中任一失败回滚整批。旧版 `6d1a81924` 的同名查询工厂没有模型批量创建行为。 [固定计数入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L345-L355) · [固定创建执行](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L696-L749)
- 直接 `count(n).create()` 消费计数工厂，复用已有逐条创建和所属模型缓存，扩展到手写模型的整批事务。需要保留工厂或接收 Eloquent 集合的调用方使用借用式 `create_with` 或 `create_on`。`create!` 与查询及关系的多条创建仍通过同一个 `CreateMany`，支持原有的逐行目标绑定。
- 零条创建仍解析连接并经过事务入口，工厂定义和回调不会执行。此批的定义与状态在等待时求值，后续变更见[工厂构造求值时机](#lr-03-工厂构造求值时机)。

- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖通过 36 项定向回归。三库、真实 HTTP 和独立 Artisan 执行同一声明模型消费者，验证 CreateMany 结果类型、逐条回调顺序、共用已生成的父记录、静默创建的钩子和事件边界，以及回调失败后的父子和审计记录回滚。SQLite 与 MySQL 的真实 Seeder 消费者验证手写模型整批回滚。
- Windows x64 工作区全目标和 17 项可选 feature 的组合检查通过。空批次调整后，最终源码通过定向严格 Clippy 和全仓 Rust 格式检查。三个语言的计数示例独立编译，错误地接收为 Eloquent `Collection` 时按预期拒绝。VitePress 构建和两种路径下共 18 项浏览器检查通过。品牌检查与基线一致。验收日志保存在 `target/tmp/rel-v01-wsl/lr03-factory-counted-create/`。macOS 本机和最终 REL-V01 待验。

## LR-03 工厂构造求值时机

- 从 `master` 的 `2da7988a9ad4852475ef8403b4bc2902fe6b14f1` 接续。固定 Laravel Rust 在单条工厂、工厂作为 `create!` 目标、计数创建和计数插入的构造阶段执行定义与状态。Faker 由应用作用域提供。所属模型工厂等到外键需要解析时才运行，以便 setter 或回收模型覆盖。旧版 `6d1a81924` 的查询工厂只负责查询状态构造。 [单条与所属模型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L184-L241) · [计数创建与插入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L345-L405) · [上游宏与父模型覆盖测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs#L250-L278)
- OpenRust 复用工厂定义、状态、Faker 和所属关系描述，构造时保存每行求值结果，等待时沿用连接选择、模型钩子、创建回调及事务。非空工厂在应用作用域外构造时 panic，空插入返回零。可返回错误的 OpenRust 工厂定义保存错误并在等待时返回。借用式工厂入口仍可在执行时明确指定连接、父模型和额外状态。

- WSL2 Linux x86_64 使用 Rust 1.95.0 和 Cargo.lock 通过 37 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13、真实 TCP HTTP 和独立 Artisan 运行同一声明式模型消费者，验证 Faker 与顺序状态、等待前零 SQL、宏和链式 setter 覆盖、无应用作用域、无效连接和定义错误、共享父记录及失败回滚。SQLite 与 MySQL 的独立 Seeder 验证手写模型，Passport 经真实 MySQL 和 HTTP 验证客户端工厂。
- 九段三语创建、宏和插入示例使用 `rustc` 独立编译通过。把计数创建接收为 `Collection` 时按预期拒绝。三语 VitePress 构建和 18 项双路径浏览器检查通过。Linux、文档与编译契约的日志归入 `target/tmp/rel-v01-wsl/lr03-factory-evaluation/`。
- Windows x64 工作区全目标加 17 项可选 feature、定向严格 Clippy 和全仓 Rust 格式检查通过。品牌检查与既有结果一致。macOS 本机与最终交付 REL-V01 待验。
- 固定上游的异步 `after_creating` 契约随[工厂异步创建后回调](#lr-03-工厂异步创建后回调)继续核对。

## LR-03 工厂异步创建后回调

- 从 `master` 的 `5451830c2f61a34760403ed181ebd8b89499528f` 接续。固定 Laravel Rust 的 `Factory::after_creating` 和计数工厂的同名入口接收 `Fn(M) -> Future`，在保存模型及关联后以模型副本执行回调，并在返回错误时回滚。子模型的回调可访问已关联的父模型，下一条子记录在本条回调完成后保存。旧版 `6d1a81924` 的查询工厂没有模型创建回调。 [单条契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L152-L180) · [计数契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L331-L355) · [子记录执行顺序](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L215-L257) · [固定事务与关联回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs#L503-L539)
- 单条与计数工厂的异步回调要求 `M: Clone`。已有 `#[model]` 生成 `Clone`，手写模型可自行实现。迁移原有同步可变借用回调到 `after_creating_mut`，读取外层父模型的同步回调使用 `after_creating_with_parent`。同一模型按登记顺序执行，`without_after_creating()` 清除创建后回调，直接插入拒绝需要运行这些回调的工厂。
- 声明式构建器、工厂目标宏、计数批次、生成所属模型及子关系复用已有创建事务。手写模型登记异步回调时进入同一连接的事务，包含配置时已知的父工厂、子工厂和多对多附加。异步子工厂在保存当前子模型和中间表后等待回调。纯同步批次使用原有的整批保存后回调顺序。

- WSL2 Linux x86_64 用 Rust 1.95.0 和 `cargo test --locked --offline` 构建并通过 37 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13、真实 TCP HTTP 和独立 Artisan 验证已加载父子关联、逐行等待和事务内读写。回调失败会回滚模型、子记录、中间表和同连接的审计行。SQLite 与 MySQL 的手写模型消费者覆盖单条创建、所属模型、子工厂及附加模型。直接插入拒绝异步回调，静默创建仍等待回调。Passport 的 MySQL 和 HTTP 消费者通过。
- 三语 VitePress 构建和 18 项双路径浏览器检查通过。用 `rustc` 独立编译 15 段创建、插入及回调示例，错误的计数返回类型以及将同步回调传给异步入口时均按预期拒绝。品牌扫描与既有 44 条结果一致。日志保存在 `target/tmp/rel-v01-wsl/lr03-factory-async-callbacks/`。
- Windows x64 用 Rust 1.95.0 通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合，以及 `cargo clippy -- -D warnings` 定向检查。全仓 Rust 格式检查通过。macOS 本机与最终交付 REL-V01 待验。
- 下一项核对固定 Laravel Rust 的 `#[factory]`、返回 `IntoCreate` 的类型化定义及接收模型创建构建器与 Faker 的状态方法。本地对照范围包括 `HasFactory`、`FactoryDefinition`、`make:factory` 模板、骨架模型与实际 Seeder。 [固定宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/factory.rs#L1-L55) · [固定类型化状态](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L62-L94)

## LR-03 类型化工厂定义与状态

- 从 `master` 的 `01d041d2f162863d4c009d14e11e27709f39cdf2` 接续。固定 Laravel Rust 的 `#[factory(Model)]` 生成 `Model::factory()` 和具名工厂类型，`definition(&mut Faker)` 通过 `IntoCreate` 生成模型的实际创建输入。`state` 接收模型的类型化构建器，`count().sequence` 按从零开始的位置设置字段。工厂用作所属模型时按需生成，覆盖字段可跳过待创建的所属模型。旧版 `6d1a81924` 的查询工厂缺少模型配置入口。 [固定工厂宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/factory.rs#L7-L61) · [固定定义执行与所属模型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L189-L240) · [固定计数状态](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L277-L305)
- `openrust::model` 下的具名工厂保留 `create!` 和模型字段设置器产生的类型化输入。`create!` 的显式字段合并到工厂草稿并覆盖相同列。Faker 的可变句柄共享应用生成器的随机状态和唯一值记录。所属模型解析复用创建事务，批量插入允许已有或可复用的所属模型，拒绝需要生成所属模型和运行创建后回调的输入。
- WSL2 Linux x86_64、Rust 1.95.0 和 Cargo.lock 通过 37 项定向回归。SQLite、PostgreSQL、MySQL、真实 TCP HTTP 和独立 Artisan 验证具名定义、宏目标覆盖、计数序列、延迟所属模型、复用、已有属性覆盖和事务回滚。直接插入支持已有或可复用的所属模型。Passport 与手写旧工厂的现有消费者通过。
- Windows x64 用 Rust 1.95.0 通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合和定向严格 Clippy。全仓 Rust 格式检查通过，品牌扫描与既有结果一致。具名宏单元测试和三语 18 段独立 `rustc` 示例通过，错误的工厂结构及类型契约按预期拒绝。三语 VitePress 构建和 18 项浏览器检查通过。日志保存在 `target/tmp/rel-v01-wsl/lr03-typed-factory/`。macOS 本机与最终 REL-V01 待验。
- 下一批继续核对具名工厂在 `for_` 和 `has` 中作为输入时的共享所属记录、子关系与中间表行为，以及生成模板和骨架中具名工厂的采用。现有 `FactoryDefinition` 及其 Artisan 生成入口继续提供基于属性的工厂。

## LR-03 具名工厂的关系写入

- 从 `master` 的 `4d79abf77d441e89e380ea7d9dd3f3710cab3448` 接续。固定 Laravel Rust 的 `for_` 接收所属关系方法、已有模型或所属工厂。同一次创建共享工厂生成的所属模型，并可由回收模型满足关系。`has` 在构造操作时求值子工厂草稿，在父模型事务中按顺序写入及等待回调。单值关系拒绝计数工厂，多对多可接收已有模型及中间表值。旧版 `6d1a81924` 的查询工厂只构造查询状态。 [固定工厂接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L97-L149) · [固定所属模型共享](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L479-L533) · [固定事务写入顺序](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/create.rs#L215-L257) · [固定回归消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/model_factories.rs)
- `#[factory]` 生成的类型及其计数操作提供 `for_` 和 `has`，复用当前声明关系的键约束、关系回填和原有事务。共享记录随创建操作隔离，显式设置可覆盖并跳过待生成的所属模型，批量插入可从同连接的回收模型取得所属记录。创建构建器追加的具名子工厂与已有工厂步骤共享创建作用域。多对多复用中间表行约束、现有值表达式及挂接事件，并直接使用父写入的事务。
- WSL2 Linux x86_64 用 Rust 1.95.0 和锁定依赖通过 37 项定向回归。SQLite、MySQL 8.4.13、PostgreSQL 18.7、实际 TCP HTTP 和独立 Artisan 验证计数共享、每次创建隔离、已有模型复用、批量插入、普通与多态关系、显式独立连接上的多态中间表、逆向关系回填、回调顺序及写入失败后的整批回滚。手写工厂、Passport 和 Seeder 消费者通过。通过构建守卫执行 `verify-native.sh`，并比较工作区与 Linux 快照的 Rust 源码、模板及 `Cargo.lock`。
- 三语文档新增具名关系示例。独立 `rustc` 编译 21 段示例，子关系传给 `for_`、所属关系传给 `has`、无效工厂结构及错误回调类型均按预期拒绝。宏单元测试、三语 VitePress 构建及 18 项浏览器检查通过。验收日志保存在 `target/tmp/rel-v01-wsl/lr03-typed-factory-relations/`。macOS 本机与最终 REL-V01 待验。
- Windows x64 用 Rust 1.95.0 通过 `check-windows.ps1` 的 `cargo check --workspace --all-targets` 与 17 项可选 feature 组合，以及数据库消费者的严格 Clippy。WSL2 通过 `cargo fmt --all --check`。品牌扫描与上一批的 44 条记录一致。
- 固定 v0.1.2 骨架已核对 `src/models/user.rs` 与 `database/seeders/mod.rs`。`UserFactory` 与 `User` 同模块，Seeder 通过 `create!` 覆盖种子属性。本地生成模板和默认骨架采用具名工厂的工作仍开放，继续核对手写模型、现行生成入口和 Seeder 的选库行为。 [固定骨架模型](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/models/user.rs) · [固定骨架 Seeder](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/database/seeders/mod.rs)

## LR-03 Artisan 具名工厂生成

- 从 `master` 的 `db10d01b7a0fc12a1033922f46ec0d8dd5db7534` 接续。固定 Rust 工厂文档及骨架使用 `#[factory(Model)]` 和返回 `IntoCreate<Model>` 的定义。固定 Rust 文档、框架及测试未定义 `make:factory`。固定 Laravel PHP 补充了命令名称、`-m`／`--model`、`database/factories` 和优先读取项目模板的约定。旧版应用的 `User` 源码采用认证适配，旧版 CLI 未提供同义工厂生成入口。 [固定 Rust 工厂文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/factories.md) · [固定 Rust 骨架](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/models/user.rs) · [PHP 命令补充](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Console/Factories/FactoryMakeCommand.php)
- `make:factory --typed` 生成具名工厂及模型自己的创建构建器，沿用嵌套模型解析、覆盖控制和 `build.rs` 模块装配。`stub:publish` 提供独立的 `factory.typed.rs.stub`，手写模型通过默认命令生成 `FactoryDefinition` 模板。三语文档说明生成、补齐必填字段和自定义模板的入口。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和锁定依赖运行 `cargo test --locked --offline -p openrust --test startup` 构建出的两项定向 Artisan 回归，验证发布模板、自定义模板、嵌套目录、模型别名及覆盖条件。`run-consumers.sh` 经实际 Artisan 生成嵌套工厂，以应用 `build.rs` 产出的模块声明独立编译该工厂，接着在 SQLite 验证缺列失败后仍可通过 `create!` 和计数工厂写入三行。
- 三语站点构建和 18 项浏览器检查通过，21 段三语工厂示例经独立 `rustc` 编译。验收日志保存在 `target/tmp/rel-v01-wsl/lr03-typed-factory-generator/`。
- Windows x64 用 Rust 1.95.0 通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合及框架严格 Clippy。WSL2 全仓 Rust 格式检查通过，品牌扫描与上一批一致。macOS 本机与最终 REL-V01 待验。
- 默认骨架的具名 `UserFactory` 继续跟踪。`check-stock-user.sh` 按固定骨架编译声明式用户探针，确认当前 `PasswordHash` 和 `RememberToken` 缺声明式查询解码，密码文本缺对应写入契约，字段标注 `#[serde(skip)]` 后内部变更检测仍要求序列化。迁移须保留现有密码哈希、隐藏字段、邮箱验证以及 Fortify 安装器的隐藏列维护。

## LR-03 声明式凭据列

- 从 `master` 的 `f4c326b79a64c77fff2b9f6efa44b0d3ed98715d` 接续。固定 Laravel Rust 将 `PasswordHash` 和 `RememberToken` 作为可读写的文本列类型，调试输出脱敏。密码文本在执行写入时经过应用哈希，并与已构造的 `PasswordHash` 分开处理。固定骨架在凭据字段保留 `#[serde(skip)]`。旧版的 `EncodedPasswordHash` 及认证 Provider 使用配置的哈希驱动，现行仓库可复用 `Password` 的清零缓冲区、Hasher 和既有属性转换。 [固定凭据写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/write.rs#L187-L227) · [固定密码哈希类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/hash/mod.rs#L175-L226) · [固定骨架用户模型](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/models/user.rs)
- 创建、计数工厂、批量记录及类型化更新使用同一套待写入字段。明文在绑定到目标连接所属应用后完成哈希，字段覆盖后只处理最终输入。隐藏列可使用数据库值检测变更。`#[serde(skip)]` 或 `#[serde(skip_serializing)]` 将物理列纳入模型的默认隐藏列表。当前哈希复用于同一具名工厂操作；上游跨操作的应用级缓存另行核对。手工调用隐藏辅助方法 `Assignments::__attributes()` 时需处理其 `DatabaseResult`，应用的创建、更新及 `IntoRow` 调用形状沿用原入口。
- WSL2 Linux x86_64 用 Rust 1.95.0 和 `cargo test --locked --offline` 构建并通过 39 项定向回归。SQLite、PostgreSQL 18.7、MySQL 8.4.13、SQLite 真实 TCP HTTP 和 PostgreSQL 独立 Artisan 覆盖凭据写入与读取。普通明文、哈希样式的明文和现成哈希按各自契约处理；超长密码令批次回滚，读取投影保留数据库类型，JSON 及模型数组隐藏两种凭据。套件还覆盖现有 `Hashed` cast、模型行写入、Passport 和 Artisan Seeder。
- 三语 VitePress 构建、18 项双路径浏览器检查及 24 段独立 Rust 示例通过。固定骨架的凭据字段形状可编译，未隐藏的密码哈希字段按预期拒绝编译。Windows x64 用 Rust 1.95.0 通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合及框架定向 `cargo clippy -- -D warnings`。WSL2 全仓格式检查及 `git diff --check` 通过，品牌扫描与基线的 44 条既有结果一致。验收日志保存在 `target/tmp/rel-v01-wsl/lr03-typed-credentials/`。macOS 本机及最终 REL-V01 待验。
- 默认骨架迁移继续跟踪。独立消费者读取固定骨架原始 `User`，实测安装器的 `with_clone()` 与 `with_hidden()` 均拒绝声明式模型，现有手写模型的隐藏列接入保持幂等。需接续处理声明式模型元数据、Fortify 安装器及认证适配，再经真实 Artisan Seeder 和认证消费者验收。现有认证消费者会依赖模型的密码重置、邮箱验证和动态认证属性，迁移时须同步覆盖这些接口。

## LR-03 声明式模型的 Fortify 安装接入

- 从 `master` 的 `33e57b6519acfb5a5e625d94287f0aca9c8eb6a1` 接续。固定 Laravel Rust 的模型宏生成 `Clone`，声明式凭据用字段级 `#[serde(skip)]`。固定 Laravel PHP 支持把数据库属性按名称合并到模型隐藏列表，Fortify 的双因素动作从属性读取密文。OpenRust 的资源安装器沿用这些行为，在声明式用户模型上补两项动态隐藏列。旧版 `6d1a81924` 已有双因素动作和模板，采用手写的认证接入。 [固定 Rust 派生](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs#L1376-L1415) · [固定骨架用户模型](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/models/user.rs) · [PHP 模型隐藏列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Concerns/HidesAttributes.php#L24-L70) · [Fortify 双因素属性](https://github.com/laravel/fortify/blob/v1.43.0/src/TwoFactorAuthenticatable.php#L14-L52)
- `#[model(hidden = [...])]` 以物理数据库列名补充默认序列化隐藏列表，包含已经声明的列及扩展加载的附加列。显式派生 `Serialize` 时，命中的声明字段也会从其输出隐藏。安装器识别已导入和完整路径形式的 OpenRust 模型宏，更新可解析的隐藏列数组并保留已有条目、字段标注和源码布局。手写模型仍通过现有元数据接入路径处理。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和 `cargo test --locked --offline -p openrust-framework -p openrust-fortify --test installer_user_model --test install` 构建并通过 22 项回归。独立消费者把固定骨架的原始用户模型接入 OpenRust，在真实 Artisan 上安装两次并核对源码和迁移数。无法识别的隐藏列表表达式在资源发布前被拒绝。安装后的模型以 `fortify` 配置独立编译，通过 SQLite 写入并重新读取扩展属性，JSON 只公开非凭据字段。测试覆盖手写模型、显式派生、别名导入、行尾保留及既有模板幂等安装。
- 三语序列化与 Fortify 安装文档已更新。VitePress 构建与 18 项浏览器检查通过，分站点根路径及 `/docs/` 验证三语安装页链接和隐藏列页面。固定骨架的认证派生仍缺现有应用消费的动态认证属性、密码重置及邮箱验证适配，继续随 `UserFactory` 迁移验收。
- Windows x64 用 Rust 1.95.0 通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合，以及框架和 Fortify 安装测试的 `cargo clippy -- -D warnings`。全仓格式与差异检查通过，品牌扫描维持基线 44 条既有结果。验收日志保存在 `target/tmp/rel-v01-wsl/lr03-declared-user-installer/`。macOS 本机与最终 REL-V01 待验。
- 骨架迁移的独立编译探针确认 `#[factory]` 当前不能直接以 `DatabaseResult<UserCreate>` 传播唯一邮箱和令牌生成错误。现有 `db:seed --database` 通过连接管理器在任务作用域设置选库，迁移后需使用实际双数据库消费者复验这条调用链。

## LR-03 工厂定义错误与应用级密码哈希

- 从 `master` 的 `fa5399854002c294a7ca82a4c2f30351d5c520a3` 接续。固定 Laravel Rust 的具名工厂定义返回 `IntoCreate`，在工厂定义及状态求值期间按应用复用同一密码的哈希。旧版 `6d1a81924` 的查询工厂没有应用级凭据缓存。本地通过 `Factory::try_with_faker` 已支持有错误的传统工厂定义，默认 `UserFactory` 用它传播唯一邮箱和令牌格式化器的失败。 [固定 Rust 工厂宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/factory.rs#L28-L40) · [固定 Rust 工厂哈希](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/factory.rs#L705-L745)
- `#[factory]` 接受直接创建输入或 `DatabaseResult` 包装的创建输入，跳过失败行的后续状态，并保留 Faker 原始错误供调用方处理。密码写入在求值时确认是否来自工厂定义或状态，写入时使用所选连接所属应用的缓存。索引保存独立应用密钥生成的摘要，单次求值的所属工厂缓存维持原有作用域。显式覆盖与普通模型写入分别哈希。
- 独立程序以 Rust 1.95.0 编译固定骨架形状的具名工厂，通过真实 `db:seed --database=selected` 运行函数式 Seeder。两个 SQLite 连接验证选库，两次播种验证密码哈希重用。Faker 耗尽时 Artisan 以状态 1 返回原始错误，并回滚失败调用先前写入的标记行。上一批被拒绝的 `DatabaseResult<UserCreate>` 消费者已能独立编译。
- WSL2 Linux x86_64 使用 Rust 1.95.0 和 `cargo test --locked --offline -p openrust-framework` 构建 `database_typed_eager`、`eloquent_hashed_casts`、`eloquent_factories` 与 `database_model_write_values`，定向执行 20 项通过。SQLite、MySQL 8.4.13、PostgreSQL 18.7、真实 HTTP 和独立 Artisan 覆盖错误批次、成功行状态调用、跨工厂调用哈希复用及显式覆盖。并发 SQLite 消费者比较同一应用的哈希，并对照不同应用的哈希隔离。
- 三语工厂文档采用可失败的具名工厂示例。VitePress 构建、18 项浏览器检查、21 段工厂示例及 3 段凭据示例的独立编译通过。具名工厂的剩余迁移集中在默认应用用户模型的认证适配及默认 Seeder 验收。
- Windows x64 使用 Rust 1.95.0 通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合及框架定向 `cargo clippy -- -D warnings`。全仓格式和差异检查通过。WSL 独占 Cargo 目录清理了 1.3 GiB 的 Fortify 与 Passport 旧编译产物以完成构建。日志保存在 `target/tmp/rel-v01-wsl/lr03-factory-definition/`。macOS 本机与最终 REL-V01 待验。

## LR-03 Faker 原生日期区间

- 从 `ba4c5cd8f65dcf060f46064526282ce42e9d7e28` 接续，补齐 `past`、`future`、`between`、`past_date`、`future_date` 和 `date_between`。复用现有 Faker 随机序列及整秒采样，采用应用 UTC 时钟和日历运算，倒序区间和越界遵循固定 Rust 的 panic 契约。 [固定 Faker 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/faker.rs)
- Rust 1.95.0／WSL2 的 `cargo test --locked --offline -p openrust-framework --no-default-features --test eloquent_factories test_seed_keeps_http_fake_and_persisted_factory_values_reproducible -- --exact` 通过。实际 TCP HTTP 验证冻结时间下的相对日期区间，SQLite 工厂写入验证随机序列及持久化结果，另覆盖时间和日期相同端点及倒序 panic。三语站点构建及六项浏览器检查通过。首次编译的验收卷空间不足，持有 Cargo 锁清理三个已验证的旧测试可执行文件后复验通过。日志见 `target/tmp/rel-v01-wsl/lr03-native-faker-dates/`。

## LR-03 Faker 原生网络样本 {#faker-native-internet-fixtures}

以 `f1e8cbdad` 为本地基线。固定 Laravel Rust v0.3.0 的类型化 Faker 以 `String` 返回保留域名的邮箱和 HTTPS URL，以及文档网段的 IPv4、IPv6。OpenRust 原同名方法使用 FakerPHP Provider 模板，可能生成普通服务商域名或其他网段，且邮件与 URL 返回 `Result`。本次将旧模板迁至 `provider_email`、`provider_url`、`provider_ipv4`、`provider_ipv6`，具名 formatter 保持地区契约。Passport 测试客户端工厂使用原生 HTTPS URL。 [固定版 Faker 源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/faker.rs)

保留 OpenRust 的共享生成器和 `&self` 调用方式。原生及对应 Provider 的类型化方法共用去重记录，具名 formatter 使用自己的历史。修复前在 Windows x64、Rust 1.99.0 以固定种子复现原生唯一邮箱使用邮箱服务商域名，以及原生 IPv4 落在文档网段之外。

构建守卫内运行 `cargo test --locked --offline -p openrust-framework --test faker_identity`，119 项通过，覆盖保留域名、文档网段、全部 762 个原生 IPv4 候选耗尽、历史重置以及具名 formatter 的地区种子重放。实际 HTTP 与 SQLite 工厂用例 `eloquent_factories::test_seed_keeps_http_fake_and_persisted_factory_values_reproducible` 和 Passport HTTP 消费者 `client_lookup::client_factory_states_keep_model_assignment_and_connection` 均通过。Passport 断言工厂生成的默认重定向 URL 为保留域名的 HTTPS URL。

根应用 `seeding` 的网络地址、地区 URL 与邮件模板三项通过，验证旧 Provider 入口仍按原有范围和模板采样。SQLite 工厂用例同时验证不同整数类型共用唯一值记录、整数区间耗尽、定长字符串与历史重置。框架、Passport 和根应用相关库及四个定向测试目标的严格 Clippy、全仓格式、三语文档内容和差异检查通过。

## LR-03 Faker 原生虚构电话号码 {#faker-native-phone-fixtures}

以 `a1b8db103` 为本地基线。固定 Rust 版的 `phone_number()` 生成 `555-0100` 至 `555-0199` 的虚构号码。原地区展示模板迁至 `provider_phone_number()`，具名 `phoneNumber` 继续调用地区 Provider。原生与 Provider 的类型化唯一值入口共用历史。 [固定版电话号码生成](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/faker.rs#L454-L457)

在 Windows x64、Rust 1.99.0 的隔离基线上，从 `zh-Hans-CN` 的原生入口复现地区展示号码，保留号段断言失败。复跑命令为 `cargo test --locked --offline -p openrust-framework --test faker_identity native_phone_numbers_use_the_reserved_range_and_share_unique_history -- --exact`。

修复后，框架 `faker_identity` 的 120 项和根应用 `seeding` 的 3 项定向用例通过。覆盖保留号段、原生和可失败唯一入口共享历史、有限重试、从 `x2` 开始编号、具名 formatter 的地区样本、地区电话号码及种子重放。相关库和测试目标的严格 Clippy、全仓格式与三语文档检查通过。

## LR-03 默认用户模型、工厂与 Seeder

- 从 `master` 的 `13161700bbe2462fd11d39f670a11f414620ceda` 接续。固定 Rust 骨架用 `#[model]`、`#[derive(Authenticatable)]`、`#[factory(User)]` 和 `#[seeder(default, without_events)]`，默认示例以类型化创建写入已验证用户。旧版 `6d1a81924` 的 `User` 包装认证属性和共享 Provider。当前应用保留该 Provider 界面所需的动态属性、密码重置与邮箱验证能力。 [固定用户与工厂](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/models/user.rs) · [固定默认 Seeder](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/database/seeders/mod.rs)
- 应用 `User` 改用类型化密码哈希、令牌和时间戳，原始属性消费者通过模型的 `fillable` 和 `casts` 保留批量赋值及转换行为。`#[auth(manual_contract)]` 保留类型化认证派生并由应用实现动态认证契约。工厂沿用应用的 `database/factories` 自动发现目录、安全邮箱、十位令牌及未验证状态，对外提供 `User::factory()`。默认 `db:seed` 按 `--database` 选定连接执行 `database()`，原 `DatabaseSeeder` 类名委托同一函数。`model:fields` 遇到声明式模型会在写入前报告其类型化列由声明生成。
- 密码哈希可空，覆盖 Fortify Passkeys 的无密码账户。创建和更新时间按当前数据库的可空时间戳读取。默认工厂继续写入密码哈希及已验证时间。
- 默认 Artisan 播种和实际 Fortify 注册均复现了异步哈希转换后的密码列为空。异步属性写入现在同步对应声明式字段，使模型读取及后续持久化使用转换后的值。
- WSL2 Ubuntu 24.04 x86_64 使用 Rust 1.95.0，以 `cargo test --locked --offline -p openrust -p openrust-fortify --features openrust-fortify/sanctum --test install --test completion_artisan --test starter_ui --test seeding --test application_data_services --test email_verification_persistence --test typed_auth_configuration --test password_reset_http --no-run` 构建。应用的 18 项定向运行通过。实际 `db:seed` 在 SQLite 和 MySQL 8.4.13 写入已验证示例账号，并覆盖重复执行、显式旧类名及 `model:fields` 拒绝写入。应用数据服务和具名连接验证覆盖 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。真实 TCP HTTP 覆盖密码重置与邮箱确认，Mailpit 1.34.1 另验证实际 SMTP 邮件。 [Mailpit 固定验收版本](https://github.com/axllent/mailpit/releases/tag/v1.34.1)
- Fortify 安装器 16 项、密码重置 Artisan 行为、真实注册登录及无密码账户通过 Passkey 设置密码均已通过。扩展运行 `starter_ui` 得到 101 项通过、2 项失败。两个失败在启动时由空 API 前缀下的 `PUT /user/profile-information` 重复路由触发，冲突的 API 和 Web 定义均已存在于本批基线，路由装配随 LR-05 接续。
- Windows x64 使用 Rust 1.95.0，通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合及应用、Fortify 定向 `cargo clippy -- -D warnings`。三语 VitePress 构建及 18 项浏览器检查、全仓 Rust 格式和差异检查均通过。WSL 独占编译卷回收 11.6 GiB 的应用、框架及 Fortify 旧构建产物，保留数据和验收记录。日志位于 `target/tmp/rel-v01-wsl/lr03-stock-user/`。macOS 本机与最终 REL-V01 待验。

## LR-03 分页结果与链接

- 从 `master` 的 `0b97a55b9` 接续。固定 Laravel Rust 用 `Paginator<T>` 表示带总数的结果，用 `SimplePaginator<T>` 表示只探测下一页的结果。`current_page()` 读取请求首个 `page` 值并限制页码。结果提供 `into_items`，并用消费式 `with_path`、`with_query_string`、`appends` 配置链接。旧版 `6d1a81924` 只有随依赖保留的 SeaORM 分页器，没有对应应用公开入口。 [固定分页模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/mod.rs) · [固定游标结果](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs) · [固定分页测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/pagination.rs)
- 现有的带总数结果采用 `Paginator`，`LengthAwarePaginator` 仍可用于引用该类型。原五参数构造迁移到 `Paginator::with_options`，原简易 `Paginator` 迁移到 `SimplePaginator`。三个类型均可取出当前页记录，消费式链接接受 Serde 键值并保留重复查询参数。仍需原地更新的资源集合与 Scout 使用 `append_query`、`append_request_query` 或已有设置方法。分页响应、模型集合键、Blade、Head 和 Inertia 继续使用原有序列化与渲染机制。
- 固定示例当前仍缺 `Paginate<P>` 延迟选页、底层查询的 `FromRow` 分页及 `IntoCursor`；独立消费者已复现公开导入和调用失败。游标文本、带作用域的分页执行、关系入口以及分页 JSON 字段继续按类型和实际消费者逐项核对。
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 使用 `cargo test --locked --offline -p openrust-framework -p openrust-scout --features openrust-framework/inertia --test pagination --test api_resources --test inertia_scroll --test integration --no-run` 构建，四套实际消费者共 28 项通过。分页与真实 TCP HTTP 覆盖 SQLite、MySQL 8.4.13、PostgreSQL 18.7，核对重复 `page` 取首值、无效页码及上限、重复筛选键和三种分页结果。资源序列化使用 SQLite 和 MySQL，Inertia 实际响应验证滚动元数据及游标失败，Scout 使用 SQLite 实测搜索分页与索引流程。
- Windows x64 使用 Rust 1.95.0，分页类型迁移的首轮快照通过 `cargo check --workspace --all-targets` 的 17 项可选 feature 组合。最终分页窗口的整数边界改动随 WSL 快照复跑。三语 VitePress 构建、双挂载路径的 36 项浏览器检查、全仓 Rust 格式及差异检查通过。品牌扫描维持既有 44 条结果。证据位于 `target/tmp/rel-v01-wsl/lr03-pagination-alignment/`。macOS 本机及最终 REL-V01 待验。

## LR-03 链式选页与类型化查询

- 从 `master` 的 `44c8518ac` 接续，确认包含对齐方案 `bd980e1c4`。固定 Laravel Rust 的 `Paginate<P>` 在等待时读取请求，支持显式页码、游标和参数名。底层查询从 `FromRow` 获取标量或结构体，Eloquent 沿用模型水合。 [固定分页模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/mod.rs) · [固定游标模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs) · [固定分页教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/pagination.md)
- Query Builder、Eloquent 及已绑定的多对多查询可使用链式选页，带中间表记录的分页也接受页码与参数名。查询保留创建时的构造条件，并在执行时选择默认连接。动态 `Row`、已注册结果回调和借用显式事务的调用迁移到 `paginate_rows`、`simple_paginate_rows` 或 `cursor_paginate_rows`。使用应用级页码与游标解析器的消费者继续从 `*_with` 选项入口执行。链式入口默认取请求首值，显式选择优先。每页条数传零时按一条处理，越界偏移返回空页。无效游标文本或排序列名不匹配时从首页开始。
- WSL2 Ubuntu 24.04 x86_64、最低 Rust 1.95.0 使用 `cargo test --locked --offline -p openrust-framework -p openrust-scout --features openrust-framework/inertia --test pagination --test api_resources --test inertia_scroll --test integration --test database_query --test database_typed_eager --test database_seeding --test query_bindings --no-run` 构建。19 次运行共 43 项通过。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 均通过真实 TCP HTTP 的重复参数、改名与显式页码、无效游标、越界空页和标量解码失败。三库还覆盖多对多分页、排序、分组和绑定回归。Inertia 滚动响应、Scout 搜索及显式事务分页均通过各自的真实消费者。
- 独立 Rust 1.95.0 消费者通过 `Paginate` 与 `IntoCursor` 的公开导入，验证声明式模型链式等待、底层标量分页和借用输入。三语 VitePress 构建和根路径、`/docs/` 下的 18 项浏览器检查通过。Rust 格式、差异检查通过，品牌扫描与上一批一致，仍有 44 条既有结果。证据位于 `target/tmp/rel-v01-wsl/lr03-pagination-pending/`。
- 独立消费者复现了游标文本和上一页／下一页 URL 的四处签名差异。Windows x64 最低 Rust 1.95.0 的 `cargo check --workspace --all-targets` 通过 17 项可选 feature 组合，源码快照与此批 Rust 文件和 `Cargo.lock` 一致。macOS 本机与最终 REL-V01 待验。

## LR-03 游标结果与链接

- 从 `master` 的 `eb716edba` 接续。固定 Laravel Rust 的 `CursorPaginator` 将上一页和下一页的游标及 URL 都公开为 `Option<String>`。独立 Rust 消费者在改动前复现四处类型差异。 [固定游标模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs) · [固定分页测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/pagination.rs)
- 四个固有方法采用上游签名。旧 `CursorOptions` 和泛型分页契约仍可读取借用的 `Cursor`，具体调用改用 `next_cursor_value` 与 `previous_cursor_value`。统一复用页边界的编码结果。Head 会省略超长游标对应的链接，JSON、Blade、Inertia 及原有分页 trait 仍能返回编码错误。AI 对话记录继续使用可在下一次请求直接提交的字符串游标。
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 通过 `cargo test --locked --offline -p openrust-framework -p openrust-ai --features openrust-framework/inertia --test pagination --test api_resources --test inertia_scroll --test head_rendering --test eloquent_scopes --test database_typed_eager --test conversations --no-run` 后运行九组实际消费者，共 27 项通过。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的真实 TCP HTTP 验证首屏、前翻、回退及 JSON 文本一致。资源响应、Head、Inertia、Eloquent 作用域及多对多查询通过回归，AI 对话历史的默认与自定义表两种应用入口通过。
- 独立 Rust 消费者复验四个返回类型通过。三语 VitePress 构建和根路径、`/docs/` 下的 18 项浏览器检查通过。全仓 Rust 格式及差异检查通过，品牌扫描维持原 44 条结果。证据位于 `target/tmp/rel-v01-wsl/lr03-cursor-result-contract/`。
- 固定上游允许带填充的 Base64，按排序列均可取值认定游标，并将已接受的原始文本交给 Inertia。当前输入边界及日期、时间、十进制数、UUID、ULID 游标标签继续核对。独立消费者另行复现三种结果的 `Clone` 和页码／条数取值方法的 `const` 差异。搜索扩展的分页回调和剩余关系入口仍在范围内。

## LR-03 分页结果的 Clone 与常量访问器

- 从 `master` 的 `8c6e6eaa3` 接续。固定 Laravel Rust 的三种结果均在记录类型实现 `Clone` 时可复制，页码和每页条数等数值可在常量上下文中读取。独立消费者在本批改动前复现复制和常量访问失败。 [固定偏移分页模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/mod.rs) · [固定游标分页模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs)
- `Paginator` 提供固有的 `current_page`、`per_page` 和 `total` 常量访问器。`SimplePaginator` 的 `current_page`、`per_page` 和 `has_more_pages`，以及 `CursorPaginator` 的 `per_page` 也可在常量上下文调用。副本保留记录及游标数据，链接配置各自独立。
- WSL2 Ubuntu 24.04 x86_64、最低 Rust 1.95.0 下，独立消费者编译验证三种结果的 `Clone`、常量读取及 `Paginator` 的固有调用。`cargo test --locked --offline -p openrust-framework --features inertia --test pagination --test api_resources --test inertia_scroll --no-run` 后运行 20 项消费者测试。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的真实 TCP HTTP 均验证副本使用独立路径和查询值，原页链接与游标可继续前后翻页。资源响应和 Inertia 回归均通过。三语 VitePress 构建、18 项浏览器检查、全仓 Rust 格式及差异检查通过。品牌扫描维持原 44 条结果。证据位于 `target/tmp/rel-v01-wsl/lr03-pagination-result-traits/`。
- Windows 严格全仓 Clippy 首轮发现 Scout 查询排序和流式结果排序各有一处多余借用。两处改为直接传入列名，WSL2 的 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration` 通过 8 项，包括搜索分页、HTTP 和队列消费者。全仓复核随后触及 32 GB 磁盘停线，由守卫中止并清理。在 `2c068cad2` 干净快照以 Windows x64、Rust 1.95.0 重跑 `cargo clippy --workspace --all-targets --locked --offline --keep-going -- -D warnings`，退出码为 0。日志为 `target/tmp/rel-v01-wsl/lr03-pagination-result-traits/workspace-clippy-clean-retry.log`。

## LR-03 游标请求文本

- 从 `master` 的 `2c068cad2` 接续。固定 Laravel Rust 接受带或不带填充的 URL 安全 Base64。只要游标能为每个排序列提供值，链式分页就用它定位。Inertia 的当前页元数据使用已接受的原始文本，返回第一页时仍按首页语义处理。 [固定游标模块](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs) · [固定分页测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/pagination.rs)
- Query Builder 和 Eloquent 的链式入口只读取参与排序的键，缺少排序键回退至首页。显式 `CursorOptions` 沿用排序键精确匹配。生成链接继续使用无填充的编码，分页器保留现有输入长度上限。日期、时间、十进制数、UUID 和 ULID 的类型标签及其驱动绑定继续核对。
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 以 `cargo test --locked --offline -p openrust-framework --features inertia --test pagination --test inertia_scroll --no-run` 构建，随后运行 17 项测试。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 TCP HTTP 消费者验证带填充游标、额外键、缺失键、前后翻页及显式选项拒绝不匹配的键。Inertia 验证当前页保留原始填充文本和超长游标失败。三语 VitePress 构建及 18 项浏览器检查通过，品牌扫描维持原 44 条诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-cursor-request/`。
- MySQL 8.4.13 独立探针使用两条仅在最后一位小数有差异的 `DECIMAL(65,30)` 记录。预备语句中传入文本边界和显式 `CAST` 的对照都只返回大于边界的记录。待结合框架游标线协议验收实际驱动绑定。

## LR-03 原生游标排序键

- 从 `master` 的 `30eb4876a` 接续。固定 Laravel Rust 对原生日期、时间、无时区与带时区的时间戳、十进制数及 UUID 写入对应游标标签，并读取 ULID 标签。SQLite 使用数据库返回的整数、浮点或文本类型。固定实现也检查预读行的排序键。 [固定游标编解码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs) · [固定原生行读取](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/neutral/row.rs)
- 原生查询和 Eloquent 水合复用已有的行值解码与驱动绑定，并在游标边界保留类型标签。显式 `CursorOptions` 继续支持既有标量游标。MySQL 维持预备语句绑定，PostgreSQL 依服务端推断类型转换参数。链式分页核对预读行的排序键，预读行不会解码成分页结果类型。
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-framework --features inertia --test pagination --test inertia_scroll --no-run`，两个测试二进制共 17 项通过。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 TCP HTTP 验证 Query Builder 和 Eloquent 生成相同游标、前后翻页、有效和无效的 ULID 标签、拒绝缺少偏移量的时间戳标签，以及拒绝预读行的空排序键。MySQL 和 PostgreSQL 使用仅末位小数有差异的记录，游标能精确定位。PostgreSQL DECIMAL 的返回刻度与 MySQL 不同，回归按精确数值比较。Windows x64 的两个测试目标通过 Rust 1.95.0 严格 Clippy。三语 VitePress 构建及 18 项浏览器检查通过。证据位于 `target/tmp/rel-v01-wsl/lr03-typed-cursor-keys/`。

## LR-03 限定列名与分组游标

- 从 `master` 的 `c51a14a50224a2f306aec5c501601fbba53451ca` 接续。固定 Laravel Rust 将排序名称用作游标键，按投影解析结果列，并通过源列或别名表达式比较。联结的限定键从投影定位，分组查询在 `HAVING` 应用翻页边界。旧版 `openrust-v0.x` 未找到可直接复用的游标分页。 [固定排序与分组实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/pagination/cursor.rs#L417-L666) · [固定投影定位](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/execute.rs#L300-L339) · [固定分页消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/pagination.rs#L603-L658)
- 链式分页按完整限定名发出并读取游标。类型化查询复用分批读取的联结投影定位，保留交给 `FromRow` 的列序及内容。Eloquent 使用模型结果列和联结排序的隐藏投影。链式入口接受受信任的 `select_raw` 别名及结构化投影别名，并保留原投影、筛选和手动绑定。用旧的短键请求限定排序时，链式入口按缺失键回到首页。无分组的 `CursorOptions` 入口继续按结果列名精确匹配。
- WSL2 Ubuntu 24.04 x86_64、最低 Rust 1.95.0 下以 `cargo test --locked --offline -p openrust-framework --features inertia --test pagination --test inertia_scroll --no-run` 构建并运行 17 项测试。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 TCP HTTP 消费者验证限定名、同名通配投影的正确来源、Eloquent 联结、结构化及原始别名、分组 `HAVING` 绑定和前后翻页。三个驱动均拒绝投影来源不匹配及未选出的排序列。两个测试目标通过 Windows x64、Rust 1.95.0 严格 Clippy。三语内容检查、VitePress 构建及 18 项浏览器检查通过，品牌扫描维持原 44 条诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-cursor-projections/`。
- 已保留排序键为 `NULL` 的运行时校验。模型可空类型的提前校验见[后续验收](#lr-03-可空模型排序列)。搜索回调和其余关系分页入口继续按各自消费者核对。

## LR-03 可空模型排序列

- 从 `master` 的 `894d25657` 接续。固定上游的 `Decode::NULLABLE` 进入模型列的升降序和直接 `Order` 转换，并由游标排序校验在发出 SQL 前拒绝。现有泛型 `From<T: Into<Column>> for Order` 在转换时擦除模型列类型。保留现有内置列、字符串和表达式转换，应用自定义的查询表达式需要先显式转换为查询 `Column`，或直接实现 `Into<Order>`。声明式列排序采用与固定 Rust 一致的解码 trait 约束。 [固定类型化列排序](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs) · [固定查询前拒绝消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/pagination.rs#L874-L901)
- `QueryDecode::NULLABLE` 默认关闭，`Option<T>` 启用。模型列的直接转换、借用转换和 `asc`／`desc` 保留该信息。Query Builder 和 Eloquent 的链式游标在执行 SQL 前返回 `PaginationError::NullableCursorOrder`。字符串及普通表达式排序沿用预读行的实际值校验。无分组的显式 `CursorOptions` 仍按实际行值处理。
- WSL2 Ubuntu 24.04 x86_64、最低 Rust 1.95.0 下以 `cargo test --locked --offline -p openrust-framework --features inertia --test pagination --test inertia_scroll --no-run` 构建并运行 17 项测试。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的真实 TCP HTTP 使用未创建的表验证提前拒绝，包含 `Option` 类型别名、直接及借用转换、升序和降序。非空的声明排序列通过前后翻页，未参与排序的可空列可正常读取。三语内容和站点构建及 18 项浏览器检查通过，品牌扫描维持原 44 条诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-nullable-cursor-order/`。
- Windows x64、Rust 1.95.0 的 `cargo clippy --workspace --all-targets --locked --offline --keep-going -- -D warnings` 通过，核对框架及工作区构建目标的排序调用。

## LR-03 数据库搜索分页

- 从 `master` 的 `d9535695d5ae352cd295fe9eed20e574190a7e64` 接续。固定 Rust 搜索查询的 `paginate(&self, per_page)` 和 `simple_paginate(&self, per_page)` 均返回可链式配置的 `Paginate<P>`，翻页链接默认保留完整请求查询串。普通分页读取总数，简易分页读取一条预读记录。旧版 `6d1a81924` 的查询构建器已有偏移分页，未发现可直接复用的模型搜索分页。 [固定搜索查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs#L406-L482) · [固定搜索文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/search.md#pagination) · [固定 HTTP 测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search.rs#L472-L489)
- 本地 `SearchBuilder` 在创建分页时取得当前搜索查询快照，复用 Eloquent 的排序、总数、预读和模型装配逻辑。调用方可用 `.page()` 和 `.page_name()`，链接保留搜索词及重复筛选值。直接 `.await` 的用法继续适用，要求 `Future` 的泛型使用 `.into_future()`。`paginate_with(PageOptions)` 沿用显式选项。扩展的搜索回调及其余关系分页入口继续独立核对。
- 同一个独立消费者在基线上对 `.page_name()` 和 `.page()` 均产生 E0599，在本批的 Rust 1.95.0 编译产物上通过。WSL2 Ubuntu 24.04 x86_64 运行 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --no-run` 后，在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 运行 25 项回归。真实 TCP HTTP 验证默认及显式页码、改名后的重复页码输入、保留重复筛选、跟随链接、越界空页与数据库错误。通过连接查询日志核对普通分页读取总数，简易分页只读取匹配行。MySQL 验证模型简易分页，PostgreSQL 验证链式页码及全文排序。两种部署路径下的三语 VitePress 构建和 24 项浏览器检查通过，品牌扫描维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-pagination/`。
- Windows x64、Rust 1.95.0 的 `cargo clippy -p openrust-framework --all-targets --features inertia --locked --offline -- -D warnings` 通过。

## LR-03 数据库搜索结果读取

- 从 `master` 的 `62ff725658c0312956cad49e13822f8d261df9cf` 接续。固定搜索查询以借用方式提供 `get`、`first` 和 `keys`，让执行任务持有查询快照。`limit` 约束列表及主键读取，`first` 固定读取一条，分页按全部匹配结果选页。数据库引擎对 `raw` 返回不支持。旧版 `6d1a81924` 未发现可直接复用的模型搜索读取入口。 [固定搜索结果方法](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs#L285-L409) · [固定结果测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search.rs#L350-L415)
- `get` 返回有序 `Vec<M>`，保留模型装配和结果回调。需要自定义集合工厂及键的调用方改用 `get_collection`。`keys` 复用已应用模型作用域的类型化查询，只解码主键，不装配模型。主键使用现有 `QueryDecode`。直接转换为 Eloquent 查询时应用 `limit`，使用链式或显式选项分页时以匹配总数为准。
- Rust 1.95.0 独立消费者验证借用读取返回的静态 Future、`Vec<M>`、`Vec<M::Key>` 及原模型集合入口。WSL2 Ubuntu 24.04 x86_64 通过 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --no-run` 构建，在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 执行 26 项回归。真实 TCP HTTP 覆盖空搜索结果、带限制的模型读取、键查询只投影主键、查询错误及页码跨过直接读取上限。SQLite 验证声明的文本主键和数据库 `raw` 提前返回错误。MySQL 与 PostgreSQL 验证主键顺序、首条记录及带限制的分页总数，PostgreSQL 保留全文相关性排序。三语内容、站点构建及 24 项浏览器检查通过，品牌扫描维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-result-reads/`。
- `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration` 在 SQLite 通过 8 项扩展回归，包含真实 HTTP、原始结果回调、分页和队列消费者。
- Windows x64、Rust 1.95.0 的 `cargo clippy --workspace --all-targets --locked --offline --keep-going -- -D warnings` 通过。
- 下一批核对模型和搜索索引的可筛选、可排序字段声明。独立消费者复现 `order_by(Order)`、`filter` 和 `when_some` 的入口差异。固定版本在执行前校验字段归属、声明标记和比较表达式。 [固定搜索字段规则](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/filter.rs#L64-L135)

## LR-03 模型搜索字段规则

- 从 `master` 的 `339108b06869497f8a029df17bf9fc81f069fe8f` 接续。固定上游用模型字段的 `#[search]` 标记提取文本匹配方式和筛选／排序权限。搜索请求只能筛选主键或标记为 `filterable` 的自有字段，并按主键或标记为 `sortable` 的字段排序。每次 `filter` 只接收一个字段的值比较、空值或值列表条件。`order_by` 接收一个 `Order`，`latest`、`oldest` 和条件控制复用同一规则。旧版 `6d1a81924` 未找到可直接复用的模型搜索字段声明。 [固定字段声明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/search.rs#L116-L186) · [固定字段规则](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/filter.rs#L64-L135) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search.rs#L350-L458)
- 本地模型宏将文本、前缀、全文、筛选与排序标记写入 `ModelMetadata`，沿用列重命名的实际 SQL 列名。手工实现的模型可以显式写入同样的元信息，已有文本搜索列配置继续生效。双参数排序调用迁为 `order_by_column(column, direction)`。新链式入口保留查询构建器的条件和排序表达式，在查询或返回原始结果前报告校验错误。文档索引、搜索权重、语义模式和远程引擎按后续搜索契约继续核对。
- 同一个独立 Rust 消费者在基线上复现 `order_by(Order)`、`filter` 和 `when_some` 的编译缺口，在本批 Rust 1.95.0 产物上通过。独立编译拒绝重复和空搜索标记。WSL2 Ubuntu 24.04 x86_64 用 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --no-run` 构建并执行 27 项三库回归。SQLite 的真实 HTTP 和连接查询日志验证字段标记、重命名、空值判断、链式筛选与排序，以及拒绝跨表字段、复合条件和表达式排序时不发送 SQL。MySQL 8.4.13 与 PostgreSQL 18.7 验证声明式全文字段、类型化主键条件及排序。SQLite 的 Scout 集成通过 8 项，包含 HTTP、原始结果回调和队列。三语内容、站点构建及两类部署路径下 24 项浏览器检查通过，品牌扫描维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-query-controls/`。
- Windows x64、Rust 1.95.0 首轮全工作区严格 Clippy 通过。补充单列取反空值条件后，最终快照通过 `cargo clippy -p openrust-framework --features inertia --test search --test pagination --locked --offline -- -D warnings`。

## LR-03 数据库搜索范围与关系预加载

- 从 `master` 的 `a6590a23856e2b1806b295eefa8f7aaf3e62aba2` 接续。固定上游在搜索构建器初始化时使用 `Searchable::indexed`，允许限定候选记录并设置预加载。`with` 复用模型关系描述符。`options` 接受 JSON 对象并累积引擎设置，数据库引擎在执行查询前拒绝非空设置。旧版 `6d1a81924` 未找到可直接复用的模型搜索选项和预加载接口。 [固定范围契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/mod.rs#L55-L65) · [固定查询接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs#L285-L314) · [固定数据库校验](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs#L610-L619) · [固定搜索测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search.rs#L350-L467)
- 本地两种搜索连接入口都在确定方言前应用 `indexed`，使用 Eloquent 的关联元组、作用域和查询快照。匹配模型与分页数据加载关系，主键读取只投影主键。数据库构建器只需记录是否收到过非空设置，空对象不会取消之前的设置。非对象在链式方法中立即 panic，字段校验错误仍先于引擎选项错误。向数据库的 `raw` 请求保留这两类校验的优先级。
- Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 用 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --no-run` 构建，通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 31 次测试执行。三库验证租户和归档隔离、单个及元组关系的加载结果、首页和后续页、主键仅查询一条语句、无 SQL 的失败路径、重复空设置和字段错误优先级。SQLite 真实 HTTP 验证模型默认连接、关系结果和数据库选项错误。SQLite 的 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration` 通过 8 项扩展回归。
- 独立 Rust 消费者验证三项公开入口。三语内容、站点构建与两类部署路径共 24 项浏览器检查通过。Windows x64、Rust 1.95.0 的 `cargo clippy -p openrust-framework --features inertia --test search --test pagination --locked --offline -- -D warnings` 通过。品牌扫描维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-query-options/`。
- 原独立探针在基线复现 `with`、`options` 和 `#[model(searchable)]` 的缺口，在本批构建产物上只报告模型级标记错误。固定上游的模型级标记还注册索引、生成公开搜索入口并关联文档声明。具名索引、自定义 `Document`、权重、语义搜索以及与可插拔 Scout 引擎的统一契约继续单独核对。 [固定索引声明生成](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/search.rs#L280-L383)

## LR-03 声明式搜索索引与文档

- 从 `master` 的 `397475110efad6efd1f0b38538f6e7aa8448859d` 接续。独立消费者复现具名索引、自定义 `Document` 和 `openrust::search` 公开模块缺失。固定 Laravel Rust 以模型级 `searchable` 声明注册索引并生成延迟解析连接的查询入口。数据库按模型列匹配、筛选及排序，忽略只存在于文档中的文本，拒绝按计算文档字段筛选或排序。旧版 `6d1a81924` 未找到可直接复用的声明宏。 [固定索引宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/search.rs#L273-L451) · [固定索引类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/index.rs#L14-L112) · [固定数据库查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engine.rs#L442-L519) · [固定文档失败路径](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search_engines.rs#L1792-L1815)
- 声明支持索引名、类型化字段、文本权重、文档映射、向量维数元数据及应用前缀。应用启动检查静态索引名冲突。原有手工 Eloquent 搜索继续使用其字段配置，声明式模型的显式选库入口也读取同一份索引字段。声明式查询复用模型查询、分页及全文表达式，SQLite 对全文标记使用字面子串。外部引擎、模型写入同步和语义执行继续登记在搜索契约下。
- Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 通过 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --test search_duplicate_registration --no-run` 构建并执行 33 次测试。MySQL 8.4.13 和 PostgreSQL 18.7 的真实 HTTP 验证全文排序、分页、显式排序和应用索引前缀。SQLite 的真实 HTTP 验证自定义文档、带空白的搜索词、字面通配符以及文档字段失败时不发送 SQL，显式连接验证空搜索词和计算字段排序错误。应用启动拒绝两个模型共用一个索引名。独立 Rust 消费者编译通过，三个失败用例分别证实缺少 `Searchable`、缺少文本和文档主键文本的拒绝行为。通过项目的独立 `tests/configuration.rs` 消费者实际读取 `.env`，3 项配置测试通过。
- SQLite 的 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration` 通过 8 项已有扩展回归。Windows x64、Rust 1.95.0 的 `cargo clippy -p openrust-framework --locked --offline --features inertia --test search --test pagination --test search_duplicate_registration -- -D warnings` 通过。三语文档内容、站点构建、两类部署路径共 24 项浏览器检查通过。品牌扫描维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-index-declarations/`。

## LR-03 模型写入与手动索引同步

- 从 `master` 的 `a07e521bccb64fbf85f1bf51625ad3608a776c12` 接续。独立 Rust 消费者复现 `needs_reindex`、`without_syncing` 和 `sync` 缺失。固定 Laravel Rust 按主键、声明字段、自定义文档、索引范围和嵌入输入决定是否重建索引。模型事件提交后重读 `indexed` 查询，更新匹配的文档并删除范围外的主键，失败通过异常报告，显式同步返回错误。旧分支 `6d1a81924` 未找到可直接复用的声明式同步实现。本仓 Scout 已有模型观察器和提交后回调，本批复用同一事务事件机制。 [固定变更判定](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/mod.rs#L68-L115) · [固定同步 API](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/sync.rs#L80-L176) · [固定事务回调和行锁](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/sync.rs#L293-L396)
- 自定义驱动通过应用服务注册器 `search().extend` 注入，从配置节反序列化驱动设置并延迟初始化。固定驱动接口支持文档写入、删除和索引管理，当前框架调用链已接入文档同步。自动写入使用索引及主键专属缓存锁，显式同步接受模型、列表和查询。数据库文本搜索由模型表直接应答。引擎读取、索引管理命令、队列同步和嵌入存储继续核对。 [固定驱动接口与注册](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engine.rs#L26-L153)
- Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 用 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --test search_duplicate_registration --test search_write_sync --no-run` 构建后执行 37 次测试。真实 HTTP 接入用户注册的驱动，在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证自动写入、回滚与保存点、提交后重读最新值、范围移除、删除、无关字段更新、延迟工厂初始化、嵌套暂停同步和手动补发。三库首轮均复现声明式创建通过环境事务执行 SQL 时观察器提前触发，回调改为按连接寻找当前事务后通过。自动驱动失败时数据库记录仍可读，手动同步向调用方返回错误并可重试成功。
- 独立消费者在最终源码上编译通过，覆盖声明式查询参数、重建判定和暂停入口。SQLite 的 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration` 通过 8 项已有扩展回归。Windows x64、Rust 1.95.0 的 `cargo clippy -p openrust-framework --locked --offline --features inertia --test search --test pagination --test search_duplicate_registration --test search_write_sync -- -D warnings` 通过。三语内容检查、站点构建与两类部署路径共 24 项浏览器验收通过。品牌检查维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-write-sync/`。

## LR-03 自定义搜索引擎读取

- 从 `master` 的 `7a235666eca33edb62d86a0f4940a38b8eb4141b` 接续。基线的声明式查询在配置自定义引擎时直接报不支持。固定 Laravel Rust 将类型化比较、空值、列表和排序转为引擎请求，按调用顺序合并引擎选项。`get`、`first` 和分页按引擎给出的顺序回读仍在索引范围内的模型，`keys` 和 `raw` 直接读取响应。旧分支 `6d1a81924` 未发现可直接复用的声明式引擎查询。 [固定字段翻译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/filter.rs#L72-L135) · [固定终结入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs#L298-L468) · [固定模型回读](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs#L695-L735)
- 按应用配置选择数据库、自定义或丢弃引擎。自定义引擎从已验证的字段构造请求，数据库路径继续应用同一批类型化条件和排序。外部模型回读保留索引范围、主键顺序、模型集合与关系预加载。长度分页请求引擎总数，简易分页只请求多一条。直接引擎错误保留来源。现有公共 SQL 专用入口仍可用于数据库搜索，外部引擎遇到这类链式操作会在发送请求前拒绝，可将 SQL 约束移入 `indexed`。
- Rust 1.95.0、WSL2 Ubuntu 24.04 x86_64 用 `cargo test --locked --offline -p openrust-framework --features inertia --test search --test pagination --test search_duplicate_registration --test search_write_sync --no-run` 构建并执行 37 次测试。SQLite、MySQL 8.4.13、PostgreSQL 18.7 的实际 HTTP 调用通过注册的测试引擎验证长度分页的总数、请求参数、分页链接和关系预加载。应用作用域内另验证文本数字主键解码、保留引擎顺序、过滤缺失与失效记录、类型化比较及时间列表转换、选项合并、简易分页、显式分页大小回调、错误传播，以及 `keys` 和 `raw` 不发送 SQL。独立 Rust 消费者验证 `discard` 无数据库配置时的读取与分页。SQLite 的 Scout 集成 8 项通过。
- Windows x64、Rust 1.95.0 的 `cargo clippy -p openrust-framework --locked --offline --features inertia --test search --test pagination --test search_duplicate_registration --test search_write_sync -- -D warnings` 通过。三语文档内容、站点构建和 24 项浏览器检查通过。品牌检查维持 44 条既有诊断。证据位于 `target/tmp/rel-v01-wsl/lr03-search-engine-reads/`。

## LR-03 搜索索引队列同步

- 从 `master` 的 `47005a25c6b34754bbd38c87989e61e63fbd6031` 接续。固定 Laravel Rust 通过 `SEARCH_QUEUE` 切换同步方式，自动写入在事务提交后入队，同一索引和主键的待执行任务可被后续写入替代。手动同步每批最多 500 个主键。Worker 从当前数据库查询重读记录，并按模型索引范围更新或删除文档。 [固定队列同步实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/sync.rs#L562-L634) · [固定队列同步说明](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/search.md#L781-L807)
- 本地复用现有队列注册、Worker 重试、事务回调和缓存锁。任务保存索引、连接名和主键，沿用自定义驱动的同步链路。自动任务使用搜索专用缓存键协调等待中的派发，到达最长等待时间后立即可执行。索引命令、内置外部引擎、嵌入及生产共享缓存组合仍须独立验收。
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 执行 38 次搜索与分页测试，涵盖 SQLite、MySQL 8.4.13、PostgreSQL 18.7。SQLite 数据库队列和应用内存缓存通过 `queue:work database --queue=search --once` 验证回滚不入队、提交后派发、重复任务合并、达到最长等待时间的任务执行、引擎故障重试时读到最新记录、删除同步和手动批量同步。3 项应用配置测试验证 `SEARCH_QUEUE` 装载，8 项 Scout 集成回归通过。三语站点构建及 24 项浏览器检查通过。Rust 1.95.0 严格 Clippy 通过，品牌扫描输出与基线一致。证据位于 `target/tmp/rel-v01-wsl/lr03-search-queue/`。

## LR-03 Artisan 搜索索引命令

- 在 `master` 的 `9e9b30ea373a90bc5da21f092091b46a4b214e6f` 上用实际 Artisan 入口复现四条 `search:*` 命令缺失。对照固定 Laravel Rust 的命令注册、模型匹配、主键分批导入、`--fresh` 和无独立索引时的退出行为。 [固定命令实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/commands.rs) · [固定命令测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search.rs#L619-L675)
- 使用既有模型注册、Eloquent 主键游标、驱动接口和搜索队列接入 `search:import`、`search:flush`、`search:index`、`search:delete-index`。导入每批最多 500 条，应用 `Searchable::indexed`，队列模式由 Worker 按主键重读。索引命令支持模型名、索引名和已加前缀的名称。删除命令接受停用索引名并在索引缺失时返回成功。
- WSL2 Ubuntu 24.04 x86_64 和 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test search_write_sync --no-run`，编译后的 6 项用例在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 下通过。Artisan 覆盖命令发现、501 条有效记录跨批导入、范围过滤、`--fresh`、单项和全部索引同步、停用索引名、未知模型、驱动故障以及 `database` 和 `discard` 的空操作。SQLite 队列导入由 `queue:work database --queue=search --once` 实际消费。启用 Scout 后，8 项扩展集成回归通过。Rust 1.95.0 全仓格式、Windows 严格 Clippy、三语站点构建及 24 项浏览器检查通过。品牌扫描与基线的 44 项诊断一致。日志位于 `target/tmp/rel-v01-wsl/lr03-search-commands/`。
- 本批验证自定义驱动消费索引命令。内置外部引擎、嵌入及向量模型导入在对应能力接入后继续验收。

## LR-03 Meilisearch 文本搜索

- 从本地 `master` 的 `18be01b3bc8800c7d767e2735dd120f6e8e08ee4` 接续。对照固定 Laravel Rust 的内置驱动配置、全文查询、字段权重、筛选、排序、设置任务和索引管理。旧版 `origin/v0.x` 的框架和配置未找到 Meilisearch 适配器。本批复用框架 HTTP 客户端、现有 `Engine` 入口、索引命令和队列。 [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/meilisearch.rs) · [固定驱动测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search_engines.rs#L319)
- `SEARCH_ENGINE=meilisearch` 选择内置驱动，`MEILISEARCH_HOST` 和 `MEILISEARCH_KEY` 由骨架装载。索引设置依字段标记生成，权重较高的文本字段排在前面。`search:index` 等待服务完成创建与设置任务，自动同步及导入沿用 Meilisearch 的异步文档任务。当前接入文本搜索，Meilisearch 嵌入、语义及混合搜索仍登记在 LR-03。
- WSL2 Ubuntu 24.04 x86_64 和 Rust 1.95.0 使用经发布校验和核对的 Meilisearch 1.15.2 进行实测。`search_meilisearch` 通过应用 HTTP 内核、Artisan 和数据库队列 Worker 验证实际排名、筛选、排序、精确分页总数、原始响应、索引创建、导入、更新、删除、清空、重复删除、请求参数错误及无效密钥。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 6 项同步回归、3 项应用配置测试、8 项 Scout 集成测试均通过。Rust 1.95.0 全仓格式、Windows 严格 Clippy、三语构建与 24 项浏览器检查通过。品牌扫描仍为基线的 44 项诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-search-meilisearch/`。 [Meilisearch 1.15.2](https://github.com/meilisearch/meilisearch/releases/tag/v1.15.2)

## LR-03 Typesense 文本搜索

- 从本地 `master` 的 `b89eb9d691e637b6569c12d07d737da3f09e8ce5` 接续。固定上游使用文本 `id` 保存模型主键，首次写入创建缺失集合，`search:index` 为已有集合添加可选字段。旧版 `origin/v0.x` 的框架和配置未找到 Typesense 适配器。本批复用框架 HTTP 客户端、字段权重、索引命令和同步接口。 [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/typesense.rs) · [固定驱动测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search_engines.rs#L677)
- WSL2 Ubuntu 24.04 x86_64 和 Rust 1.95.0 使用发布包附带校验和核对过的 Typesense 29.0。`search_typesense` 的 2 项回归经应用 HTTP 内核、Artisan 和真实服务验证。覆盖首次写入、集合加字段、权重排序、带逗号的筛选值、文本主键、262 条结果跨请求分页、原始结果、文档删除、清空、重复删除、HTTP 200 的逐条导入失败及密钥错误。 [Typesense 29.0 发布说明](https://github.com/typesense/typesense/releases/tag/v29.0)
- 真实 Meilisearch 回归、6 项 SQLite／MySQL 8.4.13／PostgreSQL 18.7 同步回归、3 项应用配置和 8 项 Scout 回归通过。Rust 1.95.0 全仓格式、Windows 严格 Clippy、三语文档构建及 24 项浏览器检查通过。品牌扫描与基线的 44 项诊断一致。日志位于 `target/tmp/rel-v01-wsl/lr03-search-typesense/`。Typesense 的嵌入、语义和混合搜索继续跟踪。

## LR-03 Turbopuffer 文本搜索

- 从本地 `master` 的 `0a290030dcd8c5cfaedcf9c43f5329c2b6274193` 接续。固定上游使用模型主键作为 `id`，按字段权重和末词前缀计算 BM25，分页通过独立聚合计数。旧版 `origin/v0.x` 的框架和配置未找到对应驱动。本批沿用现有 `Engine`、框架 HTTP 客户端、索引命令和搜索模型同步。 [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/turbopuffer.rs) · [固定驱动测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/search_engines.rs#L796) · [服务查询契约](https://turbopuffer.com/docs/query)
- WSL2 Ubuntu 24.04 x86_64 和 Rust 1.95.0 下使用本地 TCP HTTP 服务验证应用 HTTP、模型生命周期和 Artisan 发出的请求。断言 Bearer 认证、结构声明、加权查询与筛选、独立计数、10,000 条边界、原始结果、重新导入、文档删除、重复删除、缺失命名空间、HTTP 202、拒绝无效密钥和非法名称。
- SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 6 项回归、3 项应用配置、8 项 Scout、真实 Meilisearch 1.15.2 与 Typesense 29.0 回归均通过。Rust 1.95.0 全仓格式、Windows 严格 Clippy、三语文档构建及 24 项浏览器检查通过。品牌扫描保持基线的 44 项诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-search-turbopuffer/`。
- 当前环境缺少 Turbopuffer 托管测试密钥。LR-03 接续者取得能在测试区域创建、查询和删除独立命名空间的凭据后，执行实服务写入、索引设置、排名、计数和清理验收。嵌入、语义及混合搜索继续跟踪。

## LR-03 应用向量与 Meilisearch 语义搜索

- 从本地 `master` 的 `fa509bf89b7c5a9d3c3eccfc6d757c4993fe8f78` 接续。按固定 Laravel Rust 接入 `services.search().embed_with(...)` 和 `semantic`、`hybrid`、`min_similarity`、`weights`。模型同步与导入按批次生成向量，校验数量、维数和有限值。应用注册的嵌入函数沿用框架服务容器。 [固定嵌入契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/semantic.rs) · [固定检索契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs)
- 在 WSL2 Ubuntu 24.04 x86_64 和 Rust 1.95.0 下使用 Meilisearch 1.15.2，经 Artisan 创建向量索引并导入，经应用 HTTP 查询最近向量，经分页验证混合排名。通过模型保存验证空文本清除旧向量。失败路径覆盖错误维数、非有限向量、语义查询显式排序和不合法的排名参数。Meilisearch、Typesense、Turbopuffer 文本回归、三库的 6 项同步回归与 Scout 的 8 项回归通过。
- Rust 1.95.0 全仓格式、Windows 严格 Clippy、三语文档构建及 24 项浏览器检查通过。品牌扫描保持基线的 44 项诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-search-semantic/`。数据库向量存储和排名、Typesense 和 Turbopuffer 向量检索、引擎原生嵌入及独立自定义向量引擎消费者仍待验收。

## LR-03 数据库向量存储与排名

- 从 `master` 的 `610337282efd9ecd2c7592d9553a1d8737e15b8a` 接续。按固定 Laravel Rust 将应用嵌入写入模型的 `embedding` 列，空文本清除向量。模型提交后同步、手动同步、Artisan 导入及队列使用现有查询和向量参数绑定。 [固定存储契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/sync.rs#L434) · [固定查询契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engine.rs#L527)
- 语义搜索使用原生余弦距离及默认 `0.4` 阈值。混合搜索按权重融合两组各最多 1,000 条候选的倒数排名，按主键降序处理同分，再沿用模型查询装配结果。支持模型与主键读取、分页和简易分页。
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 下通过 PostgreSQL 18.7／pgvector 0.8.7 和 MariaDB 11.8.10 实测。应用 HTTP、Artisan `search:import` 和 `queue:work` 覆盖提交后写入、范围过滤、混合顺序、分页、清除和队列恢复。SQLite 验证向量查询及导入的错误，三库同步 6 项、Meilisearch 2 项和 Scout 8 项回归通过。全仓格式、Windows 严格 Clippy、三语构建及 24 项浏览器检查通过。品牌扫描保持基线的 44 项诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-db-search-vectors/`。

## LR-03 Typesense 向量与原生嵌入

- 从 `master` 的 `76821bee7826aa4f27ef4ac13d7727cb56ec4a42` 接续。Typesense 接受应用提供的向量，也可使用 `TYPESENSE_EMBEDDING_MODEL` 从模型的可搜索文本生成嵌入。语义和混合请求通过 `multi_search` 发送，使用余弦距离阈值及向量排名权重。模型清空文本时同步移除旧向量。 [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/typesense.rs) · [Typesense 向量协议](https://typesense.org/docs/29.0/api/vector-search.html)
- WSL2 Ubuntu 24.04 和 Rust 1.95.0 下使用真实 Typesense 29.0 执行 4 项回归。通过应用 HTTP、Artisan 和模型写入覆盖应用向量、原生模型、语义及混合排名、向量清除、集合不存在、无效向量查询和文本搜索。服务直连 Hugging Face 超时，验收在项目临时目录预置了按模型配置 MD5 核对的 `ts/all-MiniLM-L12-v2` 权重和词表。 [Typesense 模型缓存实现](https://github.com/typesense/typesense/blob/v29.0/src/embedder_manager.cpp)
- 三库同步 6 项、骨架配置 3 项、全仓格式、Windows 严格 Clippy、三语构建和 24 项浏览器检查通过。品牌扫描保持基线 44 项诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-typesense-vectors/`。

## LR-03 Turbopuffer 向量与原生嵌入

- 从 `master` 的 `dd96ce27345b6a9f3f3d5acd53773035f00b5065` 接续。按固定 Laravel Rust 支持应用向量与 `TURBOPUFFER_EMBEDDING_MODEL`，使用余弦距离、ANN 和加权倒数排名融合。语义分页从服务端取到所需排名位置，再截取当前页。向量查询明确拒绝 `min_similarity`。 [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/turbopuffer.rs) · [服务查询契约](https://turbopuffer.com/docs/query) · [原生嵌入契约](https://turbopuffer.com/docs/embedding)
- WSL2 Ubuntu 24.04 和 Rust 1.95.0 下经本地 TCP HTTP 服务验证 2 项 Turbopuffer 回归。应用模型搜索和 Artisan 覆盖向量结构、应用向量及空文档零向量、原生文本输入、ANN、混合查询权重、嵌套响应、分页及阈值错误。托管服务仍待能创建、查询和删除测试命名空间的密钥。三库同步 6 项、骨架配置 3 项、三语构建与 24 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr03-turbopuffer-vectors/`。
- Meilisearch 1.15.2 的 2 项回归、Windows 严格 Clippy 和全仓格式检查通过。品牌扫描保持基线的 44 项诊断。

## LR-03 Meilisearch 原生嵌入

- 从 `master` 的 `77339b1d5eb2069ada3dae1d8144b50f2d13fb5b` 接续。核对固定 Laravel Rust 的命名嵌入器、配置校验、索引设置同步和语义请求。保留四个环境变量入口。框架管理的服务端名称按项目品牌约定使用 `application`，模型自带向量时沿用 `embedding`。 [固定配置](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/config.rs) · [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/meilisearch.rs)
- WSL2 Ubuntu 24.04 和 Rust 1.95.0 下构建 `cargo test --locked --offline -p openrust-framework --features inertia --test search_meilisearch --no-run`。4 项消费者通过。真实 Meilisearch 1.15.2 连接本地 REST 嵌入器，覆盖 Artisan 同步和导入、保留手动配置、移除受管理名称、HTTP 语义检索、混合分页，以及应用向量、文本和 Worker 回归。独立本地 HTTP 服务验证 OpenAI 设置、文档模板、重复同步、切换和启动失败。直接连接 OpenAI 需要获授权的嵌入 API 密钥，Hugging Face 验收需要 Meilisearch 可用的模型权重。 [REST 嵌入协议](https://www.meilisearch.com/blog/meilisearch-1-10)
- 三库同步 6 项、骨架配置 3 项、全仓格式、Windows 严格 Clippy、三语文档构建及 24 项浏览器检查通过。品牌扫描保持基线 44 项诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-meilisearch-embedders/`。

### Meilisearch 管理的 Hugging Face 嵌入消费者 {#meilisearch-hugging-face-consumer}

2026-12-27 从 `65b834a8f` 接续。对照 Laravel Rust v0.3.0 的公开配置与设置请求，Meilisearch 根据 `huggingFace` 和模型名称在服务端生成向量。OpenRust 使用保留名称 `application`，与前批记录一致。初次直接运行测试发现三个外部引擎的测试目标可在关闭 `search` 时误运行，驱动注册已由 feature 控制。三个目标均增加了明确的 Cargo feature 要求。 [固定 Rust 配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/search/src/search/config.rs) · [固定 Rust 驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/search/src/search/engines/meilisearch.rs)

原生 Windows x64 使用 Rust 1.99.0，按 `cargo test --locked --offline -p openrust-framework --no-default-features --features search --test search_meilisearch --test search_typesense --test search_turbopuffer --no-run` 构建。实际验证独立 Windows Meilisearch 1.15.2 与同版本 Docker Linux amd64 服务。缓存的 `all-MiniLM-L6-v2` 固定在 `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`，配置、分池配置、词元表与模型权重分别核对上游摘要。两条文档由服务端产生不同的 384 维非零向量，真实回环 HTTP 的语义分页首条返回账号恢复文档，Artisan 删索引后查询得到 404。 [固定模型](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/tree/1110a243fdf4706b3f48f1d95db1a4f5529b4d41) · [Meilisearch 模型读取](https://github.com/meilisearch/meilisearch/blob/v1.15.2/crates/milli/src/vector/hf.rs)

Windows 服务上的 Meilisearch 五项全部通过，包含具名 REST 嵌入、应用向量、Worker 与 OpenAI 设置的本地替身。另通过 Docker 的 Hugging Face 独立用例、Turbopuffer 的两个本地协议用例，以及 Typesense 缺密钥拒绝用例。首次 TCP 夹具未引导 HTTP 内核而返回 503，修复夹具后重跑通过。Cargo 关闭 `search` 时明确拒绝三个驱动目标，单开时发现 11 项。879 个 Cargo 目标的格式检查、三个驱动测试目标的严格 Clippy、品牌与三语正文检查通过。日志位于 `target/tmp/search-native5af/` 的 `search-consumers-retry.log`、`search-checks.log` 和 `docs-brand.log`。OpenAI 真实嵌入与 Turbopuffer 托管命名空间仍需要各自授权凭据。

## LR-03 自定义向量引擎

- 从 `master` 的 `ab97420715a81e1d454f3b9c432c81fc6f8027a1` 接续。对照固定 Laravel Rust 的 `Ranking`、`Search`、`Document` 与嵌入写入流程。独立编译的集成消费者通过 `services.search().extend` 和 `embed_with` 接入自定义引擎。模型同步通过 `embedding_input` 生成文档向量，清空后覆盖旧文档并省略向量。实际 HTTP 验证混合查询传入向量、阈值与权重并按引擎排序返回。由引擎嵌入的模型提供原始搜索词，应用嵌入失败会在调用引擎前返回。 [固定引擎接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engine.rs) · [固定文档同步](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/sync.rs#L437-L475)
- WSL2 Ubuntu 24.04 和 Rust 1.95.0 下使用 `cargo test --locked --offline -p openrust-framework --features inertia --test search_write_sync --no-run` 构建并执行 6 项，覆盖 SQLite、MySQL 8.4.13、PostgreSQL 18.7，以及 Artisan 启动、索引注册和 Worker 回归。全仓格式、Windows 严格 Clippy、三语文档构建与 24 项浏览器检查通过，品牌扫描保持 44 项既有诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-search-custom-vectors/`。

## LR-03 和 LR-05 Scout 模型分页

- 从 `master` 的 `f3416f00451665bdeb4814cd0aa8d25e3506c3ab` 接续。固定 Laravel Rust 提供声明式核心搜索，Scout 的映射回调使用固定 PHP Scout 补充。模型分页以引擎原始结果作为计数依据。映射仍使用 `with_raw_results` 返回的数据。长度感知分页设置 `query(callback)` 后通过模型查询计数，必要时再向引擎取主键并遵循 `take`。 [固定 Laravel Rust 搜索](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs) · [固定 Scout 分页和计数](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Builder.php#L439-L597)
- 新消费者在基线复现原始总数 2 被回调改为 0。WSL2 Ubuntu 24.04 和 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 8 项通过，覆盖三库实际模型分页、HTTP 响应、Worker 回归以及原始结果和模型查询回调。全仓格式、Windows 严格 Clippy、三语文档构建和 30 项浏览器检查通过，品牌扫描维持 44 条既有诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-scout-composition/`。
- 根应用用 `cargo build --locked --offline --no-default-features --bin main` 分别构建 Scaffold 默认关闭、单独启用 `scout` 和组合启用 `scout,inertia`。实际 Artisan 验证核心搜索命令、Scout 命令、包发现、配置缓存、显式发布及保留已定制配置。启用 Scout 的组合同时覆盖未知模型导入失败。

## LR-05 Scout 原始分页

- 从 `master` 的 `12f06494d1f654eeb95b207ad37b3dbcdb5a051b` 接续。固定 Laravel Rust 的核心搜索只有模型分页，Scout 的原始分页按固定 PHP 补充。旧版 `6d1a81924` 无 Scout 独立实现。公开 `paginate_raw`、`simple_paginate_raw` 及使用原生分页选项的两个 `_with` 入口。引擎响应由 `RawPage::results` 提供，JSON 的 `data` 保留回调处理后的提供方结构。原生分页元数据按返回主键计算当前页的起止序号。长度感知分页采用经过 `with_raw_results` 的结果计数，应用 `query(callback)` 时复用模型查询计数。简单分页用调整后的总数确定下一页。 [固定核心搜索查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs) · [固定 Scout 原始分页](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Builder.php#L468-L597)
- WSL2 Ubuntu 24.04、Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 9 项通过。HTTP 验证具名页码、链接及提供方 JSON，独立消费者验证回调改写总数、模型查询计数、空页、非法页尺寸和回调错误。相同工具链执行 `cargo test --locked --offline -p openrust-framework --features inertia --test pagination` 三库 15 项，验证既有分页 HTTP、链接和序列化。严格 Clippy、全仓格式、三语文档构建及 30 项浏览器检查通过，品牌检查维持 44 条既有诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-scout-raw-pagination/`。

## LR-05 Scout 模型引擎选择

- 从 `master` 的 `474b1782a299162c64f8a4a7be4cf71ab6e1bb2f` 接续。固定 Laravel Rust 的应用级驱动注册用于核心搜索。Scout 的模型级选择按固定 PHP 的 `searchableUsing` 补充。查询、同步、导入、清空和 Worker 统一调用已有 `Searchable::searchable_using`。默认实现沿用 `scout_driver`，显式 Builder 与事件处理按其关联应用解析注册表。队列删除以主键恢复模型，选择器可依赖模型类型、连接和主键。 [固定核心驱动注册](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engine.rs) · [固定 Scout 模型方法](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Searchable.php) · [固定队列删除](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Jobs/RemoveFromSearch.php#L36-L61)
- WSL2 Ubuntu 24.04 和 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各 10 项通过。应用消费者通过模型覆盖方法使用自定义引擎，验证 HTTP 查询、提交后更新、`scout:import --fresh` 清空和导入、Worker 删除以及未知引擎失败。全仓格式、Windows 严格 Clippy、三语文档构建和 30 项浏览器检查通过，品牌检查维持 44 条既有诊断。日志位于 `target/tmp/rel-v01-wsl/lr03-scout-engine-resolution/`。
- 根应用通过 `cargo build --locked --offline --no-default-features --bin main` 分别构建 Scout 关闭、单独启用 `scout` 及组合启用 `scout,inertia`。三组实际 Artisan 核对命令、包发现、配置缓存、显式资源发布及保留自定义配置。

## LR-05 Scout 数据库文本引擎

- 从 `master` 的 `2ac1b25c9aabf408552f87799cafcd782e3ffbf2` 接续。固定 Laravel Rust 的核心搜索在模型所在数据库应用搜索字段、SQL 条件、相关度排序及分页。Scout 的驱动装配、搜索列和回调按固定 PHP 补充。选择 `scout.driver=database` 后，文本匹配、筛选、软删除、相关度排序和分页走模型连接。复用框架的 `SearchColumn`、绑定词项匹配和全文语法。整数主键使用精确匹配，SQLite 全文列采用子串匹配。文本索引命令保留模型行。 [固定 Rust 搜索](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs) · [固定 Scout 数据库驱动](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/DatabaseEngine.php)
- WSL2 Ubuntu 24.04 和 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各 11 项通过，覆盖数据库全文及前缀查询、主键、字面通配字符、分页计数、原始分页、回调、软删除、HTTP 及 Artisan 重新导入。全仓格式、Windows 严格 Clippy、三语文档构建与 30 项浏览器检查通过，品牌诊断维持 44 条。日志位于 `target/tmp/rel-v01-wsl/lr03-scout-database/`。
- Scout 数据库语义、混合排名和向量更新仍待接入框架现有向量能力。PHP 的 PostgreSQL trigram 扩展选项仍待逐项裁决。

## LR-05 Scout 数据库向量引擎

- 从 `ad842ba354923056755ccdb4525aee9dee5a66aa` 接续。Scout 数据库引擎复用固定 Laravel Rust 核心搜索的应用嵌入、余弦检索、默认阈值 `0.4` 和候选上限 1,000 的加权倒数排名融合。模型按固定 PHP Scout 的入口提供文本或预计算向量，并可覆盖向量列名。空输入按 Rust 核心行为清除列。MariaDB 二进制向量在原始分页中用框架解码器转换为 JSON 数组。 [固定 Rust 搜索查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs) · [固定 Scout 向量契约](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/Concerns/PerformsDatabaseVectorSearch.php)
- WSL2 Ubuntu 24.04、Rust 1.95.0 和固定锁文件运行 Scout 集成消费者。PostgreSQL 18.7 配 pgvector 和 MariaDB 11.8.10 实测语义及混合排名、过滤、分页、向量清除、原始 JSON、Artisan 导入和 Worker 写入。核心两库向量及 SQLite 不支持向量的回归通过，SQLite、MySQL 和 PostgreSQL 的 Scout 常规回归也通过。严格 Clippy、全仓格式、三语站点构建和 30 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr03-scout-vectors/`。

## LR-05 Scout 全文选项和 trigram

- 从 `5130050f1` 接续。固定 Laravel Rust 的全文查询提供模式和语言。Scout 按固定 PHP 增补 `trigram`、`trigram_mode`、`rank` 及查询级选项。PostgreSQL 复用框架的标识符引用、tsquery 和全文相关度编译。默认 fallback 检查完整筛选集合，使超出范围的页沿用同一查询策略。blend 使用全文相关度加最大 trigram 相似度的四分之一，显式排序优先。 [固定 Scout 数据库驱动](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/DatabaseEngine.php#L290-L487) · [固定 Rust 搜索查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/query.rs)
- WSL2 Ubuntu 24.04、Rust 1.95.0 下的 PostgreSQL 18.7 实测覆盖扩展缺失、拼写近似、两种模式、相关度及显式排序、存储的 tsvector、非法选项和具名 HTTP 消费者的分页响应。MySQL 8.4.13 实测布尔模式和查询扩展。SQLite、MySQL、PostgreSQL 的 Scout 常规回归通过。全仓格式、严格 Clippy、三语构建和 30 项浏览器检查通过，品牌诊断保持 44 条。日志位于 `target/tmp/rel-v01-wsl/lr03-scout-trigram/`。

## LR-05 Scout 索引管理命令

- 从 `master` 的 `555b16f64af306692d106fb6a9a3b696b6709abb` 接续。固定 Laravel Rust 的 `search:index` 和 `search:delete-index` 管理核心声明式索引。Scout 按固定 PHP 补齐独立的 `scout:index NAME [-k|--key]` 和 `scout:delete-index NAME`，使用默认 Scout 驱动。模型别名调用 `Searchable::indexable_as`，直接传入索引名称时最多添加一次 `SCOUT_PREFIX`。Rust 自定义引擎按模型类型注册，由 `EngineManager::manage_indexes_using` 为驱动绑定直接传入索引名时的引擎。命令复用既有的 `Engine::create_index` 和 `Engine::delete_index`，引擎错误使用 Artisan 非零退出状态。 [固定 Rust 索引命令](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/commands.rs) · [固定 Scout 创建索引](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Console/IndexCommand.php) · [固定 Scout 删除索引](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Console/DeleteIndexCommand.php)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和固定锁文件运行 `cargo test --locked --offline -p openrust-scout --features openrust/inertia --test integration`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各 14 项通过。实际 Artisan 配合应用注册的自定义引擎验证模型别名、索引前缀、主键选项、默认驱动优先、删除失败及本地引擎无独立索引。全仓格式、严格 Clippy、三语文档构建及 30 项浏览器检查通过。品牌扫描保留基线的 44 处诊断。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-index/`。
- 根应用以 `cargo build --locked --offline --no-default-features --bin main` 验证 Scout 关闭、单独启用 `scout` 和组合启用 `scout,inertia`。三组实际 Artisan 核对命令注册、包发现、配置缓存和配置发布。启用时运行索引创建、删除和缺少参数的失败路径。
- Scout 内置远程驱动、驱动设置同步和软删除过滤设置仍待接入。后续从核心已有的 Meilisearch、Typesense 和 Turbopuffer 复用协议实现并用服务验收。

## LR-05 Scout Meilisearch 文本搜索

- 从 `master` 的 `517bf996d6b20e9db8dbcde7b832fe4feee99aac` 接续。复用固定 Rust 核心的 Meilisearch HTTP、文档批量增删、索引创建及任务等待。Scout 按固定 PHP 补充驱动配置、索引管理、模型软删除、筛选和原始分页。索引设置按索引名优先、注册别名其次解析。写入使用 `indexable_as`，读取使用 `searchable_as` 或 `within`。响应的提供方内容保留，映射使用模型公开主键。Scout 原有 SQL 搜索回调在远程驱动明确报错，模型加载仍可使用 `query`。框架新增共享 Meilisearch 客户端入口，Scout `Error::RemoteSearch` 保留原因，穷举 Scout 错误的调用方需处理新变体。 [固定 Rust Meilisearch](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/meilisearch.rs) · [固定 Scout Meilisearch](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/MeilisearchEngine.php)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和真实 Meilisearch 1.15.2 下 Scout 集成消费者 15 项、核心 Meilisearch 4 项通过。实测模型别名和裸索引的创建、主键与索引设置、HTTP 具名原始分页、筛选与排序、模型加载回调、软删除与恢复、Artisan 导入及清空、数据库 Worker 删除、索引删除和 API 密钥失败。
- 独立 MySQL 8.4.13 与 PostgreSQL 18.7 跑通 Scout 常规回归，远程消费者单独在 SQLite 与 Meilisearch 组合运行。全仓格式、严格 Clippy、三语文档构建和 30 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-meilisearch/`。
- 根应用构建 Scout 默认关闭、单独启用、与 Inertia 组合启用，三组实测 Artisan 命令、包发现、配置缓存和发布。启用的组合核对 `MEILISEARCH_HOST` 和 `MEILISEARCH_KEY` 进入 Scout 的缓存配置。
- 继续核对 Meilisearch 的语义和混合搜索、应用向量、命中元数据及批量 `scout:sync-index-settings`。Typesense、Turbopuffer 及 PHP 独有的远程驱动仍待逐项裁决与验收。 [固定 Scout 批量设置命令](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Console/SyncIndexSettingsCommand.php)

## LR-05 Scout Meilisearch 语义搜索与批量索引设置

- 从 `master` 的 `a8006fa94a11c4798d6a86cec53355ea0934c3eb` 接续。按固定 Laravel Rust 复用应用嵌入注册、向量维数验证和 Meilisearch 客户端。按固定 Scout 补齐逐模型嵌入设置、显式查询向量、权重比例、相似度阈值和 `scout:sync-index-settings --driver=meilisearch`。应用嵌入默认调用 `services.search().embed_with`，服务生成模式使用 Meilisearch 的命名嵌入器。按完整 Rust 类型名配置模型，批量索引设置沿用注册别名与索引前缀。 [固定 Rust Meilisearch](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/meilisearch.rs) · [固定 Scout Meilisearch](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/MeilisearchEngine.php) · [固定 Scout 批量设置命令](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Console/SyncIndexSettingsCommand.php)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和真实 Meilisearch 1.15.2 下 Scout 集成消费者 16 项、框架 Meilisearch 回归 4 项通过。实测 Artisan 的默认驱动拒绝及显式驱动同步、数据库 Worker 写入应用向量、显式查询向量、非法维数及选项、HTTP 混合分页和排序分数、真实 REST 嵌入器调用。MySQL 8.4.13 和 PostgreSQL 18.7 的 Scout 常规回归通过。严格 Clippy、三语构建和 30 项浏览器检查通过，品牌扫描维持 44 处既有诊断。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-semantic/`。
- 命中元数据已随原始响应返回。继续核对将元数据附加到普通和流式模型结果的公开契约，以及其余远程驱动。
- 根应用通过 Scout 关闭、单独启用及与 Inertia 组合启用验收。实际 Artisan 验证批量设置命令注册、无配置时的输出、包发现、配置缓存与配置发布。

## LR-05 Scout 模型命中元数据

- 从 `master` 的 `c7880949c4adddb810121f35520a01106e29b801` 接续。固定 Laravel Rust 的核心搜索以模型主键回读。Scout 按固定 PHP 的 `scoutMetadata`、`withScoutMetadata`、`pushSoftDeleteMetadata` 和 Meilisearch 的 `map`、`lazyMap` 补齐模型 API。通过类型化临时模型扩展状态保存元数据。普通映射和流式映射按模型主键应用下划线开头的字段，采用原始回调处理后的数据。显式模型元数据进入 Meilisearch 文档，软删除与主键字段仍由模型状态决定。 [固定 Scout 模型契约](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Searchable.php#L441-L471) · [固定 Meilisearch 映射](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/MeilisearchEngine.php#L389-L443)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和真实 Meilisearch 1.15.2 下，Scout 集成 16 项、框架 Meilisearch 4 项通过。HTTP 模型分页验证排序分数、自定义元数据和模型 JSON 隔离。模型查询及游标验证主键映射、原始回调、克隆和重新读取。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-hit-metadata/`。
- MySQL 8.4.13 与 PostgreSQL 18.7 的 Scout 常规回归通过。根应用通过 Scout 关闭、单独启用及与 Inertia 组合启用的 Artisan 验收。全仓格式、严格 Clippy、三语构建和 30 项浏览器检查通过，品牌扫描维持 44 处既有诊断。

## LR-05 Scout Typesense 文本搜索

- 从 `master` 的 `5195ed7c2ad67c9d50c2ab44acf7819a61d8a858` 接续。复用框架 Typesense 客户端的认证、集合创建、JSONL 导入结果验证、搜索和删除。Scout 对照固定 PHP 增加逐模型集合结构和查询参数、字符串 `id` 映射、软删除及首次同步建集合。模型可覆写 `typesense_collection_schema` 与 `typesense_search_parameters`。文档查询使用模型的 `searchable_as` 或 `within`，索引写入使用 `indexable_as`。字符串主键的排序由其他可排序字段承担。 [固定 Rust Typesense](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/typesense.rs) · [固定 Scout Typesense](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/TypesenseEngine.php)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0、固定锁文件和真实 Typesense 29.0，实测 Artisan 导入自动建集合、HTTP 具名原始分页、列选择保留主键、跨 250 条请求、原生模型读回、软删除、队列 Worker、集合删除和无效密钥。Scout 套件、框架 Typesense 与 Meilisearch 各 4 项回归、MySQL 8.4.13 和 PostgreSQL 18.7 常规回归通过。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-typesense/`。
- Scout Typesense 的语义与混合搜索、多节点故障转移、非根路径配置、分组和两个模型覆写入口的独立行为验收仍开放。PHP 独有的远程驱动与 Turbopuffer 按所属契约继续核对。
- 根应用 Scout 关闭、单独启用及与 Inertia 组合启用均通过实际 Artisan 验收。启用组合核对 Typesense 端口和导入操作进入缓存配置。全仓格式、严格 Clippy、三语文档构建和 30 项浏览器检查通过，品牌扫描维持 44 处既有诊断。

## LR-05 Scout Typesense 向量与混合搜索

- 从 `master` 的 `0033288577228068659239f12523bcfa55fb6ce3` 接续。复用固定 Laravel Rust 的应用嵌入分批生成及 Typesense 多查询客户端。按固定 Scout 对齐逐模型的向量字段、应用与服务嵌入选择、显式查询向量、混合搜索权重及余弦阈值换算。应用模式以配置的维数创建或校验集合向量字段。原生模式使用集合结构指定的服务嵌入器，混合模式按字段配置保留关键词前缀。 [固定 Rust Typesense](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/typesense.rs) · [固定 Scout Typesense](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/TypesenseEngine.php#L479-L603) · [Typesense 29.0 向量搜索](https://typesense.org/docs/29.0/api/vector-search.html)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和真实 Typesense 29.0 下，Scout 集成 18 项、框架 Typesense 4 项通过。数据库 Worker 写入应用向量，HTTP 验证混合分页和原始命中距离，应用消费者验证显式向量、维数和阈值失败。Artisan 导入后以本地 `ts/all-MiniLM-L12-v2` 实测服务端嵌入、语义模型映射和混合分页。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-typesense-vectors/`。
- 多节点故障转移、服务路径、分组结果和模型覆写入口仍待实际消费者验收。
- MySQL 8.4.13 和 PostgreSQL 18.7 的 Scout 常规回归通过。根应用 Scout 关闭、单独启用及与 Inertia 组合启用均通过实际 Artisan 验收。全仓格式、严格 Clippy、三语文档构建和 30 项浏览器检查通过，品牌扫描维持 44 处既有诊断。

## LR-05 Scout Typesense 节点与分组

- 从 `master` 的 `21a77fb5435bf0c1114d2e3a99fc4d45382a4338` 接续。按固定 Scout 节点配置和固定 Rust 客户端接缝实现首选节点、备用节点、连接超时、重试间隔、健康检查冷却和 HTTP 路径前缀。Scout 应用共享节点状态，配置变化后重建客户端。可安全重放的请求在 408、5xx 和传输失败后重试，非幂等导入只在明确尚未建立连接时切换。4xx 认证错误直接返回。Rust 使用配置顺序优先选择健康节点。 [固定 Scout 配置](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/config/scout.php#L160-L211) · [Typesense PHP 客户端](https://github.com/typesense/typesense-php/blob/master/src/ApiCall.php) · [Typesense 29.0 搜索](https://typesense.org/docs/29.0/api/search.html)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和真实 Typesense 29.0 下，Scout 集成 19 项、框架 Typesense 4 项通过。实际反向代理验证路径、503 与连接拒绝后的切换、冷却期间复用备用节点、重新探测恢复节点、401 和非幂等导入。Artisan 和原生查询实测两个模型覆写入口、分组原始分页、组首模型和游标。代理端点共享真实 Typesense 服务。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-typesense-nodes/`。
- MySQL、PostgreSQL 常规回归、根应用三种 Scout 功能组合、全仓格式、严格 Clippy 和三语文档检查通过。启用组合验证 `TYPESENSE_PATH` 进入配置缓存，30 项浏览器检查通过。品牌扫描维持 44 处既有诊断。

## LR-05 Scout Turbopuffer 文本搜索

- 从 `master` 的 `38c4c025cb27c3bfe1c8b03f3650c70561c22ae3` 接续。复用框架 Turbopuffer 的认证、命名空间请求、构建中状态和筛选编码。按固定 Scout 补齐首次同步创建、模型配置、加权 BM25、原始与原生模型分页、软删除及 Artisan 命名空间删除。分页结合固定 Rust 的服务端偏移和文本匹配计数，原生筛选与 Scout 条件合并。 [固定 Scout 驱动](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/TurbopufferEngine.php) · [Turbopuffer 查询协议](https://turbopuffer.com/docs/query)
- WSL2 Ubuntu 24.04 x86_64 与 Rust 1.95.0 下，Scout 集成 20 项、框架 Turbopuffer HTTP 契约 2 项通过。应用与 Artisan、Worker 经本地 HTTP 夹具验证鉴权、命名空间、写入 schema、软删除、命名原始页码、原生筛选、分页计数、索引删除及认证失败。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-turbopuffer/`。
- 托管服务需授权密钥。Scout 向量与混合查询、距离元数据及客户端重试策略仍待接入和验收。
- MySQL、PostgreSQL 常规回归、根应用三种 Scout 功能组合、全仓格式、严格 Clippy 和三语文档检查通过。启用组合验证 `TURBOPUFFER_BASE_URL` 进入配置缓存，30 项浏览器检查通过。品牌扫描维持 44 处既有诊断。

## LR-05 Scout Turbopuffer 向量、混合查询与重试

- 从 `master` 的 `ca6910333a691d99ac1b2fc217afcf1d294bee28` 接续。复用框架应用嵌入、HTTP 请求重试和 Turbopuffer 命名空间客户端。通过模型配置选择应用向量或服务原生嵌入。混合查询把 BM25 与 ANN 两路结果交给服务按权重执行 RRF。查询结果的 `$dist` 按主键附加为模型的 `_turbopuffer_dist` 元数据。超时及重试次数通过 Scout 配置读取。 [固定 Scout 驱动](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/TurbopufferEngine.php) · [固定 Scout HTTP 配置](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Services/Turbopuffer/TurbopufferClient.php) · [Turbopuffer 查询协议](https://turbopuffer.com/docs/query)
- WSL2 Ubuntu 24.04 x86_64 与 Rust 1.95.0 下，SQLite 的 Scout 集成 20 项、框架 Turbopuffer 回归 2 项通过。实际 Artisan、模型分页及游标通过本地 HTTP 夹具验证向量写入、显式查询向量、原生 `Embed`、混合查询的根参数与子查询、距离元数据、非法维数及阈值，以及 429 后重发同一查询。托管服务验收需授权密钥。MySQL 8.4.13 和 PostgreSQL 18.7 的 Scout 集成各 20 项通过。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-turbopuffer-vectors/`。
- 根应用关闭 Scout、单独启用 Scout、与 Inertia 组合启用三种配置均通过 Artisan、包发现、配置缓存和资源发布探针。启用时验证 `TURBOPUFFER_RETRIES` 进入配置缓存。全仓格式、Scout 严格 Clippy、三语 VitePress 构建和 30 项浏览器检查通过，品牌扫描维持 44 处既有诊断。

## LR-05 Scout Algolia 文本搜索

- 从 `master` 的 `5b77bfa2e` 接续。固定 Rust 搜索没有 Algolia 驱动，按固定 Scout 的 Algolia 4 契约实现鉴权、批量索引、写入时创建、清空、删除、索引设置、分面筛选及原始响应映射。Rust 使用已有 `within(...)` 选择预设排序的 Algolia 副本索引，使用 `query(callback)` 修改数据库模型加载。 [固定 Rust 搜索引擎](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/search/src/search/engines/mod.rs) · [固定 Scout Algolia 4](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/Algolia4Engine.php) · [固定 Scout 消费者测试](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/tests/Integration/AlgoliaSearchableTest.php) · [Algolia Search API](https://www.algolia.com/doc/rest-api/search)
- WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 Scout 集成各 21 项通过。用本地 HTTP 契约夹具实测鉴权、原始响应及具名分页、模型顺序及排名元数据、Artisan 设置同步、Worker 删除、空筛选、索引缺失和认证失败。根应用三种 Scout 功能组合、三语站点构建及 30 项浏览器检查通过。
- Rust 格式、Scout 严格 Clippy 通过，品牌扫描维持 44 处既有诊断。多主机回退及连接、读写超时配置待对齐。托管服务验收需有权限的 Algolia 应用与密钥。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-algolia/`。

## LR-05 Scout Algolia 主机回退与超时

- 从 `master` 的 `5375aee63` 接续。固定 Laravel Rust 没有 Algolia 驱动，旧版 `origin/v0.x` 的 `6d1a81924` 也未包含对应包。按固定 Scout 的连接、读、写超时入口和 Algolia PHP SDK 4.55.1 的主机策略补齐。读写各优先使用对应服务主机，自动打乱官方备用主机的顺序。自定义端点使用显式配置的备用地址。应用级客户端共享主机状态，配置变更时重建。429 按 `Retry-After` 在同一主机重试，认证失败直接返回。 [固定 Scout 超时配置](https://github.com/laravel/scout/blob/6f6560dbcda3ec99d9ba90bd6eebed5e0f16e363/src/Engines/Algolia4Engine.php#L33-L52) · [Algolia PHP 重试实现](https://github.com/algolia/algoliasearch-client-php/blob/7a3786a9c7266fc7dc17ff7d6a4927ca17389ec1/lib/RetryStrategy/ApiWrapper.php) · [Algolia 主机协议](https://www.algolia.com/doc/rest-api/search#retry-strategy)
- 本地双端点夹具经实际模型搜索及 Artisan 验证同主机重试、读超时、独立写超时、认证失败、5xx 回退和全部节点失败后的恢复。托管服务验收需有权限的 Algolia 应用与密钥。日志位于 `target/tmp/rel-v01-wsl/lr05-scout-algolia-transport/`。
- WSL2 Ubuntu 24.04 x86_64 的 Rust 1.95.0 下，SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 Scout 集成各通过 22 项。根应用关闭 Scout、单独启用、与 Inertia 组合启用均通过 Artisan、包发现、配置缓存和资源发布检查。启用组合核对备用地址、超时和限流控制进入配置缓存。Scout 格式、严格 Clippy、三语站点构建与 30 项浏览器检查通过，品牌扫描维持 44 处既有诊断。

## LR-05 Pennant 并发首次解析

- 从 `master` 的 `494311961` 接续。固定 Rust 的 `FeatureStore::add` 要求同一特性和作用域并发解析时共同采用先存入的值。复用现有 Pennant 存储，修正数组驱动在异步解析完成后覆盖已有值的问题。数据库驱动冲突后在写连接上读取先写入的值。PostgreSQL 用忽略冲突的写入保留外层事务，MySQL 和 SQLite 继续区分唯一键冲突与其他写入错误。 [固定 Rust 存储契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/store.rs)
- 受控并发测试覆盖单项读取、批量中重复及独立作用域，以及 PostgreSQL 同一外层事务在冲突后的写入和提交。四个消费夹具补齐应用语言配置，使鉴权、错误上报、HTTP 中间件与迁移可实际运行。SQLite 的 Pennant 测试通过 20 项，MySQL 与 PostgreSQL 的特性套件各通过 7 项，包含 Worker 回归的 SQLite 套件及严格 Clippy 通过。日志位于 `target/tmp/rel-v01-wsl/lr05-pennant-typed/`。
- 根应用关闭 Pennant、单独启用、与 Inertia 组合启用均通过 Artisan、包发现和配置缓存检查。启用组合通过资源发布、清理命令和特性类生成。Rust 1.95.0 格式、三语站点构建及 36 项浏览器检查通过，品牌扫描维持 44 处既有诊断。
- 下一批按固定 Rust 的 `ScopeKey`、`HasFeatures` 和 `#[flag]` 收口类型化声明。继续核对借用式作用域、全局与游客默认值、测试替身和缓存隔离。 [固定 Rust 特性 API](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/mod.rs) · [固定 Rust 消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)

## LR-05 Pennant 类型化声明和作用域

- 从 `master` 的 `54858bb2e` 接续。公开 `openrust::feature`、`#[flag]`、`ScopeKey`、`HasFeatures`、`OptionalFeatures` 及类型化读写操作。作用域可按引用借用，支持游客及全局特性。布尔和丰富值可使用异步解析、容器依赖及 `before` 覆盖。启用 Pennant 后沿用现有数据库驱动及原子首次写入，再用应用级内存支持类型化 `array` 存储。类型化 API 继续使用现有中立全局及游客存储键。 [固定 Rust 特性 API](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/mod.rs) · [固定 Rust 存储和消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)
- Rust 1.95.0 的 WSL2 Ubuntu 24.04 x86_64 环境通过 SQLite 的 Pennant 套件 22 项，MySQL 和 PostgreSQL 的特性套件各 9 项。真实 HTTP 消费者验证注入的默认值、跨请求保持及跨应用隔离。三库验证借用作用域、游客默认、临时覆盖、旧丰富值修复、写入操作、依赖错误及已有值跳过依赖解析。日志位于 `target/tmp/rel-v01-wsl/lr05-pennant-flags/`。
- 根应用关闭 Pennant、单独启用、与 Inertia 组合启用均通过 Artisan、包发现及配置缓存检查。启用组合通过资源发布、清理命令和特性类生成。相关 Rust 文件格式、扩展及宏严格 Clippy、三语站点构建和 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。
- 类型化测试替身、上下文记忆、批量加载、按名发现、批量修改、对应中间件与公开存储注册仍待对齐。启动时重复标识检查及配置段注入本批仅有编译覆盖，后续加入独立消费者。

## LR-05 Pennant 替身、上下文缓存和批量加载

- 从 `master` 的 `3ccc41472` 接续。按固定 Rust 顺序读取特性替身、`before`、游客默认、当前上下文缓存和存储。应用单例保存 `fake` 和 `fake_using`，执行上下文保存持久值缓存。类型化写入成功后更新当前缓存，删除成功后清除，禁止对仅接受具名作用域的特性写入游客值。 [固定 Rust 检查与写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/check.rs)
- `load` 为单个特性批量读取尚需检查的作用域，使用一个绑定查询并保留已有原子首次写入。三库的实际查询日志验证重复作用域去重、跳过临时覆盖及替身、后续检查直接使用当前缓存。HTTP 验证应用之间的替身隔离和同一应用跨请求可见。Rust 1.95.0 WSL2 的 SQLite 套件通过 23 项，MySQL 和 PostgreSQL 的特性套件各通过 10 项。严格 Clippy、三语站点构建和 36 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr05-pennant-fakes/`。
- 根应用关闭 Pennant、单独启用、与 Inertia 组合启用，均通过 Artisan、包发现与配置缓存检查。启用组合通过资源发布、清理命令及特性类生成。相关 Rust 文件格式检查通过，品牌扫描维持 44 处既有诊断。
- 接续按名发现、批量修改、类型化中间件与公开存储注册。继续补启动重复标识检查和配置段注入的独立消费者。

## LR-05 Pennant 按名查找和批量修改

- 从 `master` 的 `2f80ee89e` 接续。增加 `AnyFlag`、`defined`、`find`、作用域 `all` 与 `everyone`。按名得到的编译期特性复用类型化的替身、临时覆盖、缓存和存储。按名修改时校验作用域及值类型。为自定义存储接入既有驱动的外部特性查询入口。 [固定 Rust 按名特性 API](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/any.rs) · [固定 Rust 消费者测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)
- HTTP 验证按保存名称查询全局特性。三库查询日志验证 `all()` 一次读取同一作用域的多项特性。批量启用、停用和清除覆盖已有值、新作用域默认值、缓存失效及形状错误。Rust 1.95.0 WSL2 的 SQLite 套件通过 24 项，MySQL 与 PostgreSQL 的特性套件各通过 11 项。扩展及宏严格 Clippy、三语站点构建和 36 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr05-pennant-discovery/`。
- 根应用关闭 Pennant、单独启用、与 Inertia 组合启用均通过 Artisan、包发现和配置缓存检查。启用组合另通过资源发布、清理命令及特性类生成。相关文件格式检查通过，品牌扫描维持 44 处既有诊断。
- 外部存储声明路径本批完成编译核对，实测随公开 `FeatureStore` 注册入口接续。类型化中间件、独立重复名称与配置段注入消费者仍待补齐。

## LR-05 Pennant 公开存储注册与外部特性

- 从 `master` 的 `574521e32` 接续。公开 `FeatureStore`、`StoredValues`、`Drivers` 和 `Registrar::features()`。按 `FEATURE_STORE` 读取内存、数据库和自定义存储，名称不区分大小写。只在应用启动时运行选中的工厂，工厂可访问应用容器。选中的实例供所有请求和任务复用。`DB_FEATURE_CONNECTION` 和 `DB_FEATURE_TABLE` 配置数据库存储。既有 `PENNANT_STORE` 继续作为类型化入口的回退。 [固定 Rust 存储](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/store.rs) · [固定 Rust 配置](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/config/features.rs) · [固定 Rust 消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)
- HTTP 消费者验证自定义工厂只运行一次、外部名称查找、批量读取、缺值不触发解析或插入、清除、显式启用和跨作用域更新。错误工厂和未知名称通过应用启动失败路径验收。另验证新内存存储的跨请求与应用实例隔离、命名数据库连接及选择优先级。
- WSL2 Linux x86_64 使用 Rust 1.95.0。Pennant 组合 Inertia 的 SQLite 扩展套件通过 27 项，MySQL 8.4.13 和 PostgreSQL 18.7 的定向套件各通过 14 项。根应用关闭 Pennant、单独启用及组合 Inertia 均通过 Artisan 包发现、配置缓存和命令检查。启用组合通过资源发布、特性类生成，并核对缓存的 `features.store` 在环境改变后仍生效。全仓格式检查、定向严格 Clippy、三语文档构建及 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-store/`。
- `RequireFeature`、`ShareFeatures`、独立重复名称与配置段注入消费者继续对齐。固定 Rust 的类型化 `config::features` 公开读取，以及 Artisan 消费者使用同一类型化存储的契约，仍待核对。

## LR-05 Pennant 类型化路由守卫

- 从 `master` 的 `7419c0c32` 接续。`RequireFeature::new` 支持全局特性和当前用户的特性，复用应用当前的认证守卫、特性作用域与缓存。其他作用域由应用 middleware 解析。停用默认返回 HTTP 400，调试模式的 JSON 包含存储名称。`otherwise` 使用原生路由处理器，因此复用原始 HTTP 请求、输入提取和依赖注入。 [固定 Rust 中间件](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/middleware.rs) · [固定 Rust 消费者测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)
- 实际 HTTP 验证登录和游客、可选用户作用域、全局富值、同一路由的多个守卫、调试与生产文案、POST 备用处理器的原正文和注入服务，以及保留解析器返回的 422。独立 Rust 消费者可以挂载全局守卫，尝试挂载团队特性时得到预期的 E0277 提示。WSL2 Linux x86_64 和 Rust 1.95.0 的 Pennant 组合 Inertia 套件共 29 项通过，含原有认证和 Worker 回归。
- 根应用关闭 Pennant、单独启用及组合 Inertia 均通过包发现、配置缓存和 Artisan 命令检查。启用组合还验证了资源发布及特性类生成。定向严格 Clippy、三语站点构建、36 项浏览器检查及全仓格式检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-require/`。继续实现 `ShareFeatures`、模板消费及其余配置与命令契约。

## LR-05 Pennant 请求共享与 Blade 消费

- 从 `master` 的 `cf9abc0fc` 接续。`ShareFeatures::<User>` 用当前请求身份同时读取用户和全局特性，游客使用访客作用域。跨作用域的批量读取复用已有类型化解析、替身、外部名称和缓存。模板接入 OpenRust 的 Blade `feature(name)`，响应保留布尔值和 JSON 富值。 [固定 Rust 中间件与模板契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/middleware.rs)
- 实际 Artisan 建表及 HTTP Blade 消费验证登录和游客请求。每个请求对特性表只有一次批量查询，绑定同时包含全局与用户或游客作用域。后续检查复用结果。覆盖缺少中间件、未知名称建议和其他作用域错误。WSL2 Linux x86_64 使用 Rust 1.95.0，SQLite 扩展套件 30 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 的存储回归各 14 项通过。
- 根应用关闭 Pennant、单独启用及组合 Inertia 均通过包发现、配置缓存和 Artisan 检查。定向严格 Clippy、全仓格式、三语站点构建和 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-share/`。类型化配置读取和注入、重复名称的独立消费者，以及 Artisan 与类型化存储的一致性继续对齐。

## LR-05 Pennant Artisan 类型化清理

- 从 `master` 的 `ae4d1d156` 接续。`feature:purge` 通过应用容器解析与类型化读写相同的存储。无名称时使用存储现有名称。显式名称去重并识别已编译及已存储的名称。支持重复 `--except`、`--except-defined`、未知名称的拼写提示和内存驱动的进程范围提示。原有 Pennant 类式命令 `pennant:purge` 继续使用其命令选项和存储语义。 [固定 Rust 命令实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/feature/provider.rs) · [固定 Rust 消费者测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)
- 实际 Artisan 清理后从下一个 HTTP 请求核对值。自定义存储覆盖 `stored_names`、具名及无参清理、重复名称、未知名称、两个排除选项和已有外部值。内存覆盖警告和清理后重新解析。Rust 1.95.0 WSL2 的 SQLite 扩展套件通过 30 项。MySQL 8.4.13 和 PostgreSQL 18.7 的定向套件各通过 14 项。
- 根应用关闭 Pennant、单独启用及组合 Inertia 均通过 Artisan 包发现、配置缓存及命令可见性检查。启用组合执行了 `feature:purge --except-defined`。全仓格式、定向严格 Clippy、三语站点构建和 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-purge/`。接续类型化配置读取与注入、重复声明的独立启动消费者。

## LR-05 Pennant 类型化配置与重复声明

- 从 `master` 的 `aea6135c7` 接续。公开 `config::features::{Features, Store}` 及 `Section<Features>`，与 Provider 复用同一类型化存储配置。显式配置和环境选择使用同一反序列化契约，旧 Pennant 默认驱动仍可从类型化配置读取。`#[flag]` 登记完整的 Rust 类型名，启动时按存储名称识别重复并报告两处声明。 [固定 Rust 配置](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/config/features.rs) · [固定 Rust Provider](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/feature/provider.rs)
- HTTP 消费者在特性解析器注入配置，核对显式内存和既有数组驱动。命名数据库通过配置断言及真实读写验收。独立测试程序验证同一 crate 内两个模块的重名特性导致启动失败，错误输出包含两处声明路径。Rust 1.95.0 WSL2 的 SQLite 扩展套件通过 31 项，MySQL 8.4.13 和 PostgreSQL 18.7 的定向套件各通过 14 项。
- 根应用在关闭 Pennant、单独启用和组合 Inertia 时通过 Artisan 包发现、配置缓存、资源发布和命令检查。全仓格式、定向严格 Clippy、三语站点构建和 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-config/`。

## LR-05 Pennant 公开读取与按名错误

- 从 `master` 的 `9e19a6077` 接续。`openrust::prelude::*` 公开 `HasFeatures`，并将可选作用域的 `OptionalFeatures` 方法带入作用域。`Features<'_, S>` 对齐固定版本的 `Debug`、`Clone`、`Copy` 派生。 [固定 Rust prelude](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/prelude.rs) · [固定 Rust Features](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/mod.rs)
- `AnyFlag` 具名修改的输入类型错误在写入存储前返回 422，错误包含存储名称。直接作用域和 `Everyone` 共用此解码。实际 HTTP 验证已登录用户的 `Option<User>`、访客的 `Option<&User>`、合法富值、错误 JSON 类型、保留值 `false` 和后续读取原值。 [固定 Rust AnyFlag](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/feature/src/feature/any.rs)
- Rust 1.95.0 WSL2 的 SQLite 扩展套件通过 33 项，MySQL 8.4.13 和 PostgreSQL 18.7 的定向套件各通过 14 项。根应用关闭 Pennant、单独启用及组合 Inertia 均通过 Artisan 包发现、配置缓存、资源发布和命令检查。全仓格式、定向严格 Clippy、三语站点构建和 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-api/`。
- 仍缺 `feature::table!()` 的编译期应用迁移入口。现有包迁移承担默认建表，新增应用入口需防止双重注册并核对历史迁移。上游测试环境默认用内存存储，本仓定向用例目前显式选择 `FEATURE_STORE=memory` 或 `PENNANT_STORE=array`，隐式选择规则仍需核对。 [固定 Rust 迁移与测试文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/feature-flags.md)

## LR-05 Pennant 应用建表与测试默认存储

- 从 `master` 的 `420f06097` 接续。`feature::table!()` 向应用编译迁移登记标准 `features` 表和回滚，复用包迁移的栏位及 `(name, scope)` 唯一索引。应用可以用自己的迁移文件名，已记账的包迁移继续覆盖同一表。包条目仍参与历史查询与回滚。[固定 Rust 存储与建表](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/feature-flags.md#the-features-table)
- 在 `testing` 环境中，未指定类型化或既有 Pennant 存储时默认使用应用实例内存。显式数据库、内存或自定义驱动按原配置优先级装配。实际 HTTP 验证测试默认存储与 `Section<Features>` 一致。[固定 Rust 测试契约](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/feature-flags.md#testing)
- SQLite 消费者通过实际 Artisan 迁移、读取特性、切换到应用迁移、重跑、回滚历史记录及使用宏重新建表。Rust 1.95.0 WSL2 的 SQLite 扩展套件通过 35 项，MySQL 8.4.13 和 PostgreSQL 18.7 的定向套件各通过 14 项。根应用关闭 Pennant、单独启用及与 Inertia 组合通过 Artisan 包发现、配置缓存、资源发布和命令检查。全仓格式、定向严格 Clippy、三语站点构建及 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-table/`。

## LR-05 Pennant 注入失败与重试

- 从 `master` 的 `fd99c55f2` 接续。`#[flag]` 在解析注入参数时附加存储名称。应用错误即使由容器工厂包装，仍保留状态码和响应头。测试覆盖缺失服务的具名诊断、实际 HTTP 503 与 `Retry-After`、后续解析重试，以及成功后跨请求复用存储结果。 [固定 Rust 消费者测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/feature.rs)
- Rust 1.95.0 WSL2 的 SQLite 扩展套件通过 36 项，MySQL 8.4.13 和 PostgreSQL 18.7 的定向套件各通过 14 项。根应用关闭 Pennant、单独启用及与 Inertia 组合通过 Artisan 包发现、配置缓存、资源发布和命令检查。全仓格式、定向严格 Clippy、三语站点构建及 36 项浏览器检查通过。品牌扫描维持 44 处既有诊断。日志见 `target/tmp/rel-v01-wsl/lr05-pennant-injection/`。

## LR-05 Socialite 的 Inertia 授权跳转

- 从 `master` 的 `9888b448706132c37f5356cf27085bbb510f8476` 接续。核对固定 Laravel Rust v0.1.3 的 `auth::social::redirect`、`PendingRedirect::redirect`、请求访问标记和 `Redirect::into_response`。普通访问得到 `302`，有 `X-Inertia` 请求头时得到带 `X-Inertia-Location` 和 `Location` 的 `409`。OpenRust 在现有 `Socialite::driver` 和 `SocialiteManager` 下的 OAuth2 与 OAuth1 授权响应复用已验证的跳转目标。调用方通过 `RedirectResponse` 修改片段或回退目标时同步更新两种响应头。 [固定 Rust 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/mod.rs) · [固定 Rust 消费者测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/social.rs)
- 三语站点构建通过。在 `/` 和 `/docs/` 下使用 Chromium 核对三语 Socialite 章节和通用站点的桌面、移动入口，共 18 项。新增两条 TCP HTTP 回归，分别串接 GitHub OAuth2 的 state、S256 与交换以及 Twitter OAuth1 的临时凭据与签名交换，并检查跨应用会话及回调重放。
- WSL2 Linux x86_64 和 Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --no-fail-fast`。51 项非外部数据库测试通过。为现有 HTTP 夹具补齐 `app.locale`，请求记录回归核对 `Host` 与敏感字段脱除。变更文件格式及差异检查通过，品牌扫描仍为基线的 44 个诊断位置。日志见 `target/tmp/rel-v01-wsl/lr05-socialite-location/`。
- 独立 MySQL 8.4.13 运行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --test local_login`，从实际 HTTP 验证已绑定用户登录、数据库会话与 CSRF 轮换、两应用隔离、未绑定账户与失败回调。正式应用分别构建关闭扩展、`socialite` 与 `socialite,inertia`，三组均通过 Artisan `package:discover`、`config:cache`、`vendor:publish --provider=openrust-socialite` 无可发布资产和 `route:list --json`。
- 上游 `auth::social` 原生入口、`Provider`、`Drivers`／`Driver`、`Profile`／`Tokens`／`Token` 和凭据密文存储仍待分别接入。Microsoft OIDC、按供应商隔离 state 与强制 PKCE、保留参数、取消和失败状态、测试替身与真实供应商验收单列复核。现有 Socialite 的 `services.<driver>` 和显式请求借用是这一批消费者入口。

## LR-05 Socialite 类型化 OAuth 客户端配置

- 从 `master` 的 `793f02a5357dcbd82616ef5d7910f2c375b1edeb` 接续。按固定 `config::social::{Social, Credentials}` 加入成对环境变量、按名称查找、可选回调、GitHub URL、Microsoft 租户以及 `Debug` 隐藏密钥。Socialite Provider 将应用环境快照的结果装配到 `social` 段，显式应用配置和缓存优先。应用通过 `Section<Social>` 使用类型化配置。现有 `Socialite::driver` 从 `services.<driver>` 取得参数。 [固定 Rust 配置实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/config/social.rs)
- WSL2 Linux x86_64、Rust 1.95.0 下，`cargo test --locked --offline -p openrust-socialite --features openrust/inertia --test configuration --test github --test oauth1` 通过 15 项。HTTP 消费者覆盖不同应用的配置隔离、缺少配对字段、默认值、自定义回调、显式段优先和 Debug 隐藏密钥。根应用 `socialite,inertia` 通过 `package:discover`、`config:cache`、`config:show social.clients.github_enterprise.client_id`、资源发布检查与 `route:list --json`，更换环境值后确认读到缓存值。三语构建和两个站点前缀下 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr05-socialite-config/`。

## LR-05 Socialite 的类型化供应商名称

- 从 `master` 的 `2b3174cb3ae338305a83d0c350345d987bc86d04` 接续。新增固定 Rust 的 `auth::social::Provider`，含 Google、GitHub 和 Microsoft 名称常量、自定义名称、文本比较和 Serde。数据库使用现有运行时中立 `Value`、`QueryParameter`、`QueryDecode` 与 `JsonElement`。原生授权与回调入口及驱动注册仍在接续范围。 [固定 Rust 类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/mod.rs)
- WSL2 Linux x86_64 和 Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --test provider_name --test configuration`，两项通过。HTTP 路由以 `Params<Provider>` 读取自定义名称，写入 SQLite 文本列后读回，同时验收 SQL NULL、JSON 集合及三种固定名称。三语文档构建和两个站点前缀下 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr05-socialite-provider/`。

## LR-05 Socialite 原生 OAuth2 授权与回调

- 从 `master` 的 `fa2c82f80f39c5b5aa200e0a41e8378b80bcd838` 接续。接入 `auth::social::{redirect, provider, user}`、`PendingRedirect`、`Driver`、`Drivers`、`Profile`、`Tokens`、`Email`、`Token`、`User` 和 `Registrar::social()`。驱动工厂在启动时读取应用配置，自定义驱动与 GitHub 共用授权、令牌交换和应用 HTTP 客户端。Session 按供应商保存 state、64 字符 PKCE verifier 和回调地址。回调先消费状态再发请求。凭据与供应商错误正文按现有 HTTP 脱敏机制处理。 [固定 Rust 授权流程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/mod.rs) · [固定 Rust 驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/drivers.rs)
- 在 WSL2 Linux x86_64、Rust 1.95.0 运行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --no-fail-fast`。54 项实际执行通过，依赖独立 MySQL 的既有条件用例本批未运行。HTTP 内核经 TCP 访问本地供应商，覆盖 GitHub 和应用注册的驱动、同一会话按供应商隔离、PKCE 验证、Inertia 与普通跳转、注册工厂一次执行、已验证邮箱、取消、回放、未知供应商和远端失败脱敏。三语站点与 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr05-socialite-flow/`。
- 正式应用关闭扩展、单独启用 `socialite` 和组合 `socialite,inertia` 均通过构建与 Artisan 包发现、配置缓存、资源发布和路由清单验收。自定义驱动工厂接收本仓的 `&dyn Repository`，可用 `section::<Social>()` 读取类型化配置。供应商回调出现重复 `state`、`code` 或 `error` 参数时拒绝处理。
- 原生 Fake、令牌专用加密持久化回归、真实供应商账号及 macOS 本机验收继续开放。Google／Microsoft 的后续对齐见下节。

## LR-05 原生 Google 与 Microsoft OIDC

- 从 `master` 的 `9c42379878073228160cb61bdb9df65a2841bb0c` 接续。原生 `Provider::GOOGLE` 和 `Provider::MICROSOFT` 接入现有授权、Session 和 HTTP 客户端。Google 核对 issuer 并以 `sub` 识别用户。Microsoft 核对租户、issuer 与密钥的 issuer 限制，以 `oid` 识别用户，并保留固定 Rust 基线的邮箱验证规则。自定义驱动通过 `Tokens::id_token()` 从直接 HTTPS 交换读取声明和核对 audience。内置驱动增加供应商公钥验签与时间边界检查，复用工作区已有的 `jsonwebtoken` 版本。 [固定 Rust 供应商](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/providers.rs) · [OpenID Connect 校验契约](https://openid.net/specs/openid-connect-core-1_0.html#IDTokenValidation) · [Microsoft 个人账户发现文档](https://login.microsoftonline.com/consumers/v2.0/.well-known/openid-configuration)
- WSL2 Linux x86_64 和 Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --test native_oidc --test native_flow --test google`。7 项测试通过，原生 OIDC 用例从应用 HTTP 路由进入，以应用 HTTP 客户端替身和 RSA 签名夹具验证 15 种回调。覆盖成功、错误签名和公钥、错误受众和签发方、租户不符、缺少令牌、过期、尚未生效和自定义驱动的明文交换拒绝。`socialite,inertia` 正式应用通过包发现、配置缓存、资源发布与路由清单，三语站点与 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr05-socialite-oidc/`。
- 真实 Google 与 Microsoft 账号尚待验收。本批的正式应用构建覆盖组合 feature，历史关闭与单独启用证据见上一节，最终功能组合随 REL-V01 重跑。

## LR-05 Socialite 原生测试替身

- 从 `master` 的 `627c3613b8af152beeef2043d74d597bc2d1b0be` 接续。核对 `social::fake()`、`SocialFake`、`User::fake()` 和 `FakeUser`。应用容器持有替身栈，句柄释放时撤销本次登记。授权跳转与回调先校验供应商注册，再读取当前替身。 [固定 Rust 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/fake.rs) · [固定 Rust 消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/social.rs)
- WSL2 Linux x86_64 和 Rust 1.95.0 下运行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --test native_fake --test native_flow --test native_oidc`，3 项通过。应用 HTTP 测试覆盖无凭据和 Session 的正常及 Inertia 跳转、已验证和未验证邮箱、取消、未注册供应商、断言失败、嵌套及跨应用隔离、释放后恢复。正式应用组合 `socialite,inertia` 通过 Artisan 包发现、配置缓存、资源发布和路由清单。三语站点构建与 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr05-socialite-fake/`。

## LR-05 Socialite 令牌加密持久化

- 从 `master` 的 `e73f43d43fa5de09b06b35011c1f960831c94f91` 接续。固定 Laravel Rust 的 `Token` 支持 JSON 加密及隐藏 `Debug` 凭据。OpenRust 的 `Token` 已接入框架的类型化 JSON 加密；应用通过 `Encrypted<social::Token>` 及 `encrypted_cast()` 保存回调返回的令牌。 [固定 Rust 实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/auth/social/mod.rs#L225-L250)
- WSL2 Linux x86_64 与 Rust 1.95.0 下执行 `cargo test --locked --offline -p openrust-socialite --features openrust/inertia --test native_flow`，在 SQLite 内存库、MySQL 8.4.13 与 PostgreSQL 18.7 各通过一次。应用 HTTP 内核通过本地 TCP 供应商完成 GitHub 授权码交换，回调写入访问令牌、刷新令牌、过期时间和权限，再通过类型化模型列读回。检查数据库列不含明文凭据，模型序列化省略加密列，损坏密文返回对应的列错误。
- 三语站点构建与 18 项浏览器检查通过，日志见 `target/tmp/rel-v01-wsl/lr05-socialite-token/`。品牌检查的 44 项告警与基线逐项一致。正式账号验收由本专项在部署方提供已授权的供应商测试账号及回调配置后执行。

## 历史对齐记录

对照固定 Laravel 13.x 的[联结](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#joins)、[UNION](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#unions)、[子查询](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#advanced-where-clauses)、[写入](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#insert-statements)和[悲观锁](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#pessimistic-locking)。核对 [Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)、通用及 MySQL/SQLite Grammar 和[上游回归](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php)。参考固定  复用事务连接。提取旧版 `6d1a8192` 的 `query/subqueries.rs` 来源校验和 `query/insert_id.rs`、`query/insert_id_tests.rs` 的同连接生成 ID 与回滚回归。

- 新增联结和 ON 条件、MySQL LATERAL、派生表、相关 EXISTS、IN 和标量子查询、UNION 和 UNION ALL。Rust 用独立方法承载 PHP 重载，嵌入查询校验来源并将 SQL 和绑定一起交给外层构造器，事务内无需第二次借用连接。
- 新增批量插入、忽略冲突、INSERT SELECT、同次执行返回主键、upsert、条件更新与删除、原子增减、`updateOrInsert`、JSON 更新和清空表。批量 `Record` 使用有序键，SQLite 冲突目标来自调用参数，MySQL 使用表唯一索引，并支持 `use_upsert_alias`。SQLite 的带联结或限制的写入通过 rowid 子查询确定目标。
- MySQL 排他锁和共享锁由同一事务会话持有。SQLite 按固定语法省略行锁子句。SQLite `truncate` 在写连接上原子清空表并重置序列，可回滚并处理同名临时表。MySQL `truncate` 使用原生语句，Rust 在显式事务内拒绝会隐式提交的调用。
- 剩余契约包括向量查询和其他数据库方言。MySQL 全文谓词见 [07-06 验收](../07-06/README.md)，PostgreSQL 全文随对应驱动跟踪。MySQL 的影响行数保留 SQLx 驱动语义。SQLx 在当前版本启用 FOUND_ROWS，匹配但未改变的行数与 PDO 默认值有差异。

## 验收

macOS arm64、Rust 1.94.0。隔离副本 `/private/tmp/openrust-02-04.OlQOOE` 以 02-03 验收副本为前置，本批源码、测试和文档与工作区逐文件核对。

- `cargo +1.94.0 fmt --all --check`、`cargo +1.94.0 test --workspace --locked --offline`、`cargo +1.94.0 clippy --workspace --all-targets --locked --offline -- -D warnings` 通过。340 项通过，0 项忽略。测试启用 `OPENRUST_REQUIRE_MYSQL=1`，专用 MySQL 8.4.13 实际执行。
- SQLite 和 MySQL 验证 SQL、绑定顺序、联结和子查询、UNION 排序和分页、写入、upsert、JSON、生成主键、事务回滚及序列重置。额外覆盖 SQLite 同名临时表与事务内清空回滚，MySQL 竞争事务在共享锁及排他锁下得到错误 1205，持锁事务提交后可写。
- 8 次真实回环 HTTP 请求覆盖两应用读写隔离、事务查询、请求级 sticky 以及通过构造器原子写入。Artisan 子进程 `db:probe` 通过构造器执行事务查询。`RUSTUP_TOOLCHAIN=1.94.0 ./artisan inspire` 正常退出。
- 6 个新三语示例分别在 SQLite 和 MySQL 上执行，共 12 次通过。`npm run build` 成功。12 项既有浏览器检查和 6 项查询正文、代码块及侧栏访问通过，覆盖 `/` 和 `/docs/`。主工作区锁定依赖解析和 `git diff --check` 通过。

下一批 02-05 Schema 表、列、索引及外键，以 02-01 的 SQLite 和 MySQL 连接为前置。

## JSON WHERE 子句补验

- 对照固定 Laravel 的 `whereJsonContains`、`whereJsonContainsKey`、`whereJsonLength` 及其否定和 OR 变体。复用旧版 `6d1a8192` 的 JSON 条件、箭头路径拆分和数组索引处理方式，保留同一条件树用于嵌套、查询和写入。 [Laravel JSON WHERE 子句](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#json-where-clauses) · [Laravel MySQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/MySqlGrammar.php#L286-L336)
- 路径与候选值按各驱动的占位符顺序绑定。MySQL 使用原生 JSON 包含、路径存在和长度函数。SQLite 使用 `json_each`、`json_type`、`json_array_length`，包含条件接受标量，浮点参数保留 Rust 数值类型。`whereJsonLength` 显式接收比较符，使用 `"="` 进行等值比较。
- macOS arm64，Rust 1.94.0。`cargo test -p openrust-framework --test database_query --locked --offline` 六项通过。使用独立 MySQL 8.4.13 数据库和 SQLite，验证标量与 MySQL 数组包含、否定、嵌套和 OR、JSON null 与缺失路径、带点号及引号的键、多级数组索引、绑定顺序、拒绝非法比较符，以及更新、事务读取和回滚。其余数据库按发布前矩阵验收。
- 定向严格 Clippy 和 `git diff --check` 通过。三语示例均独立编译，运行 SQLite 查询并检查返回值。VitePress 构建通过，保留现有包体积提示。

## upsert 冲突赋值

对照固定 Laravel [Builder::upsert](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4448)、[MySQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/MySqlGrammar.php#L430) 与 [SQLite Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SQLiteGrammar.php#L362)。旧版已有按列名更新及插入列校验，本次复用当前构建器的插入、参数绑定和连接执行路径。

- `upsertWith` 用 `UpsertUpdate` 表达 Laravel 的混合更新数组。支持复制插入列、绑定固定值和执行可信表达式，表达式的绑定按照更新项顺序追加到批量插入参数之后。固定值和表达式可以更新插入记录未包含的列。沿用现有 `upsert` 列名接口、空批处理和显式空更新退回普通插入的行为。
- Rust 1.94.0，SQLite 和真实 MySQL 8.4.13。MySQL 分别开启和关闭 `use_upsert_alias`。验证批量写入、冲突与新记录、表默认值、带引号的固定值、SQL 表达式绑定、显式 NULL、事务回滚与非法输入。63 项定向回归、严格 Clippy 和变更文件格式检查通过。1 个子进程夹具由父测试启动。
- 三语共用示例在实际 SQLite 和 MySQL Artisan 命令中运行，原生 `main artisan inspire` 通过。三语 VitePress 构建、12 项站点浏览器组合及 6 项 upsert 小节检查通过。

## JSON 重叠谓词

对照固定 Laravel [Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L2384)、[MySQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/MySqlGrammar.php#L300) 及 [DatabaseQueryBuilderTest](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L7472)。旧版未找到重叠谓词，用现有 JSON 路径和参数绑定接入同一条件树。

- `whereJsonOverlaps`、`whereJsonDoesntOverlap` 及两种 OR 变体在 MySQL 编译为 `JSON_OVERLAPS`。根文档直接传入，嵌套路径用 `JSON_EXTRACT`，先绑定路径，再绑定 JSON 值或可信 SQL 表达式的参数。SQLite 对这组谓词返回不支持，符合固定 Laravel Grammar 的方言边界。
- Rust 1.94.0、MySQL 8.4.13 与 SQLite。验证标量、数组及对象、JSON null 与缺失路径、SQL NULL、取反和嵌套 OR、表达式的参数顺序、非法 JSON 路径、带前缀的别名、事务更新与回滚，以及 SQLite 的显式错误。63 项定向回归、严格 Clippy 与变更文件格式检查通过。1 个子进程夹具由父测试启动。
- 实际 Artisan 运行三语共用示例，校验 MySQL 命中记录与 SQLite 的方言错误。原生 `main artisan inspire`、三语 VitePress 构建、12 项站点浏览器组合和 6 项 JSON 重叠小节检查通过。

## MySQL 跨库子查询

对照固定 Laravel [Builder::parseSub 与 prependDatabaseNameIfCrossDatabaseQuery](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L426)。旧版保留了连接来源校验，未找到自动加库名的实现。本批沿用子查询 SQL 与绑定合并以及同会话执行。

- 同端点 MySQL 的跨库构建器自动限定内层主表。已限定的主表保持原样，保留表前缀及别名。编译不修改原构建器，数据查询与写入仍由外层连接执行。额外的 JOIN 表和预先构建的派生查询需显式限定。
- Rust 通过当前连接池的 TCP 或 Unix socket 端点配置核对两侧来源，端点配置不一致时返回错误。两侧需要明确数据库。SQLite 的其他连接仍走既有来源限制。
- Rust 1.94.0，MySQL 8.4.13 验证查阅另一库、绑定顺序、已限定表、别名和前缀、同库独立连接、其他端口拒绝、内层账号不参与执行、事务内 INSERT SELECT 及回滚。MySQL 与 SQLite 共 64 项定向回归、严格 Clippy 和变更文件格式检查通过。1 个子进程夹具由父测试启动。
- 三语共用示例通过实际 Artisan 在同一 MySQL 实例的两个独立库中运行。原生 `main artisan inspire`、三语站点构建、12 项站点浏览器组合和 6 项小节检查通过。

## 值范围与指定顺序

- 对照固定 Laravel 的 `whereValueBetween`、否定及 OR 形式、`inOrderOf` 和 `DatabaseQueryBuilderTest`。复核 `v0.x` 的 `query/between_columns.rs` 和绑定回归，沿用固定两端边界、可信表达式和原有编译路径。 [Laravel 查询构造器](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#additional-where-clauses) · [固定 Laravel 回归](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php)
- Rust 用现有 `Column` 表达列名和可信表达式，用 `ValueOperand` 表达绑定值或可信表达式。范围包含端点。指定顺序使用上游的 `CASE` 表达式，空列表保留原排序，未匹配值归入末位。重复使用表达式时按 SQL 出现顺序拷贝其绑定，复用现有 UNION 排序及标识符引用。
- 隔离基线 `11b7692dd`。使用 `python3 -B tests/mysql_acceptance.py -- cargo +1.94.0 test -p openrust-framework --test database_query --locked --offline mysql -- --test-threads=1` 验证真实 MySQL 8.4.13 五项。覆盖前缀、包含端点的范围、否定和 OR、表达式绑定、空列表、NULL 与列表外值、次级排序、UNION 绑定及无效标识符。
- 三语示例提取后在独立 MySQL 执行。独立 `./artisan inspire`、全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。临时 MySQL、文档和隔离 Cargo 产物已回收。日志保留于 `/private/tmp/openrust-02-04-order-ranges.OHYXbP3W`。
- 02-02 的剩余 PostgreSQL 独立直连及池化路由仍随该驱动验收。02-04 继续核对公开分组限额接口及向量等方言能力。

## 公开分组限额

- 对照固定 Laravel 的 `Builder::groupLimit` 与 `Grammar::compileGroupLimit`。按分区生成 `row_number()`，先绑定窗口排序的参数，再绑定后续条件与排名边界。公开方法复用已有 Eloquent 分组限额编译路径。没有可直接复用的同名实现。 [Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3258) · [Laravel 查询文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#limit-and-offset)
- MySQL 8.4.13 的 6 项查询回归和 1 项 Eloquent 关系回归通过。验证 SQL 预览与执行的绑定顺序、每组排序及偏移、零限额、计数、游标隐藏排名列和关联预加载。为避免直接组合时丢失 UNION 分支，同层组合返回错误，已实测用 `fromSub` 包住 UNION 后再排名。分组查询拒绝更新和删除，实测拒绝后原表依然保留全部记录。
- 三语示例在同一真实 MySQL 夹具上分别执行通过。Rust 1.94.0 全仓格式与严格 Clippy、真实 Artisan、三语站点和 18 项浏览器检查通过。其他数据库方言及向量能力随对应驱动验收。临时 MySQL、本批 3.1 GiB 隔离 Cargo 产物和文档缓存已回收。项目磁盘可用 64.26 GB（59.85 GiB），周额度剩余 48%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-group-limit.I7Wj6OIb`。

## 向量相似度查询

- 对照固定 Laravel v13.40.0 的向量相似度查询。旧版未找到可复用的向量谓词或驱动语法。Query Builder 提供 `whereVectorSimilarTo`、`selectVectorDistance`、`whereVectorDistanceLessThan`、`orWhereVectorDistanceLessThan`、`orderByVectorDistance`。组合调用按 `distance <= 1 - minSimilarity` 过滤，可关闭默认升序。 [固定 Laravel 查询](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#vector-similarity-clauses) · [固定 Laravel 构建器](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L1214)
- Rust 接收数值切片和显式相似度／排序参数。继续使用投影、谓词和排序的参数绑定。PostgreSQL 用 `<=>`，SQLx 的文本参数先绑定为文本，再由服务器转换为 vector。MariaDB 用 `vec_distance_cosine` 与 `vec_fromtext`。默认投影中 PostgreSQL 向量解码为文本，MariaDB 保留驱动字节值。查询构建器的 Eloquent 转发、嵌套向量谓词、Schema 扩展与向量列方法，以及文本自动嵌入另行跟踪。 [pgvector 0.8.2](https://github.com/pgvector/pgvector/tree/v0.8.2) · [MariaDB 余弦距离](https://mariadb.com/docs/server/reference/sql-functions/vector-functions/vec_distance_cosine)
- 真实 PostgreSQL 18.4／pgvector 0.8.2 和 MariaDB 11.8.9 共四项定向测试。验证距离投影、阈值等号、OR 谓词、自定义顺序、接近度排序、NULL 排除及默认投影。SQL 编译测试另验证跨子句和 UNION 排序绑定顺序、无效输入及不支持驱动。根应用实际 HTTP 在两种驱动均返回相同文档顺序和距离，独立 `./artisan inspire` 通过。
- MySQL 8.4.13 原有 Query Builder 定向回归、Rust 1.94.0 全仓格式及严格 Clippy、三语站点、12 项通用和 6 项向量章节浏览器检查通过。核心账本维持 62/66。临时 PostgreSQL、MariaDB 及 MySQL 验收容器和本批 Cargo／文档产物已回收。项目卷可用空间增加 3.04 GB（2.83 GiB），剩余 104.84 GB（97.64 GiB）。周额度剩余 45%，第二窗口无读数。验收脚本与日志保留在 `/private/tmp/openrust-02-04-vector.PEGt57i5`。

## Eloquent 向量查询与嵌套条件

- 固定 Laravel 的 Eloquent Builder 将向量调用转发给底层 Query Builder，并在应用作用域时对含 OR 的条件分组。旧版未找到可复用的向量谓词。OpenRust 显式暴露同名的投影、距离过滤、组合相似度及排序方法。距离过滤沿用 Eloquent 谓词组，投影和排序委托现有 Query Builder。嵌套条件中的列名、向量和最大距离保持为结构化谓词，在外层查询的方言中编译。 [固定 Laravel Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L2162) · [固定 Laravel 向量查询](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#vector-similarity-clauses)
- `database_vectors` 五项，含 PostgreSQL 18.4／pgvector 0.8.2 与 MariaDB 11.8.9 的真实运行。两种驱动均验证括号内的 AND／OR 绑定顺序、距离投影和模型结果、作用域外匹配被排除。SQL 编译另验证不支持的方言。两个隔离 HTTP 实例用实际 Eloquent 路由返回相同的文档 ID 与距离，两个实例均通过独立 `./artisan inspire`。
- MySQL 8.4.13 的模型持久化及全局作用域回归、Rust 1.94.0 格式与严格 Clippy、三语站点构建和 18 项浏览器检查通过。Schema 向量列和索引、文本自动嵌入继续跟踪。核心账本维持 62/66。本批临时数据库及隔离 Cargo 和文档产物已回收，项目卷可用空间增加 3.04 GB（2.84 GiB），剩余 105.06 GB（97.85 GiB）。周额度剩余 45%，第二窗口无读数。验收脚本和日志位于 `/private/tmp/openrust-02-04-eloquent-vector.ycbGZhVB`。

## 文本嵌入与向量查询

- 对照固定 Laravel 的字符串向量参数、AI SDK 的 Provider 与 30 天缓存。旧版未找到可复用的文本嵌入。Query Builder 和 Eloquent 各提供五个带 `Text` 后缀的异步入口，嵌入在组装 SQL 前解析，数值方法继续同步。复用原有向量投影、谓词、排序及 Eloquent 作用域。 [固定 Laravel 向量查询](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#vector-similarity-clauses) · [固定 Laravel 嵌入缓存](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/ai-sdk.md#caching-embeddings)
- 应用通过容器注册 `Embeddings`，内置 OpenAI 兼容 HTTP 适配器复用现有客户端。缓存使用当前应用的默认存储，缓存键区分 Provider、端点、模型、凭据、维度和原文。无效响应和 Provider 失败不写入缓存。文本入口按需启用，完整 Laravel AI SDK 仍独立跟踪。
- 两项回归使用真实本地 TCP 嵌入端点，验证重复调用、跨应用隔离、模型切换、错误维度、503 后重试、未配置 Provider 以及拒绝不支持的驱动。真实 PostgreSQL 18.4／pgvector 0.8.2 和 MariaDB 11.8.9 的独立二进制通过 Eloquent 文本距离投影、OR 与作用域、结果排序和缓存重用，实际 Artisan 通过。两种数据库五项原有向量回归通过。Provider 验收使用隔离的兼容协议服务，商业端点另行验证。
- MySQL 8.4.13 定向回归、Rust 1.94.0 格式与严格 Clippy、三语站点构建及 18 项浏览器检查通过。核心账本维持 62/66。已回收临时数据库和本批隔离 Cargo／文档产物，项目卷可用空间增加 3.24 GB（3.01 GiB），剩余 105.27 GB（98.04 GiB）。周额度剩余 44%，第二窗口无读数。验收脚本和日志位于 `/private/tmp/openrust-02-04-text-vector.2RSOzEDe`。

## PostgreSQL JSON WHERE 谓词

- 对照固定 Laravel v13.40.0 的 PostgreSQL Grammar。复用旧版 `6d1a81924` 的 `json_contains.rs`、`json_contains_key.rs` 中 JSONB 包含、对象成员存在及数组长度判定的思路，沿用本版已支持生成列的 PostgreSQL 选择器。把 `whereJsonContains`、`whereJsonContainsKey`、`whereJsonLength` 接入既有条件树，保留否定、OR、嵌套及写入条件。 [固定 Laravel PostgreSQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L267-L323)
- PostgreSQL 的包含与长度使用原生 JSONB 运算。对象成员使用 PostgreSQL 原生操作符 `?`，键值独立绑定并用既有 `??` 重写约定区分操作符和占位符。数组索引用长度判断，缺失路径和 SQL NULL 文档的键存在检查返回 false；JSON null 成员仍存在。路径选择器保留转义过的 JSON 键和类型化下标。
- 隔离基线 `6cf1472a0` 使用真实 PostgreSQL 18.6。对 `json` 和 `jsonb` 各测试原生预备及模拟预备，覆盖对象与数组包含、长度、嵌套 OR、否定、带点号／引号／反斜杠／问号的键、负数组索引、超大下标、SQL NULL 和 JSON null、事务更新及回滚。真实 PostgreSQL 生成列回归通过。同一个三语示例用实际 HTTP 返回 200、独立 Artisan `db:postgres-json` 返回 0，均只读到预期的用户。
- MySQL 8.4.13 环境下 `database_query` 套件 15 项通过，含 SQLite 本地回归，PostgreSQL 真实连接另由前述夹具验收。独立 `./artisan inspire`、Rust 1.94.0 全仓格式及严格 Clippy、三语站点和 18 项浏览器检查通过。核心账本维持 63/66。临时数据库和本批隔离编译与文档产物已回收，项目磁盘可用空间净增 8.76 GB（8.16 GiB），剩余 101.72 GB（94.73 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-postgres-json.rIaM7Zeq`。

## PostgreSQL JSON 路径更新与限额写入

- 对照固定 Laravel v13.40.0 PostgreSQL Grammar 的 `jsonb_set`、联结及限额写入。旧版 `6d1a81924` 没有可直接复用的 `jsonb_set` 写入代码，本批复用当前 PostgreSQL 选择器的路径拆分与既有写入编译。路径的每个文本段与 JSON 值分别绑定。同一列的多路径更新在一个赋值中嵌套 `jsonb_set`，避免 PostgreSQL 拒绝对同一列重复赋值，按 `Record` 键顺序应用。联结或限额更新及删除使用原生 `ctid` 子查询。 [固定 Laravel JSON 更新](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L492) · [固定 Laravel 限额写入](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L608)
- 隔离基线 `ebf1a0d13`，真实 PostgreSQL 18.6。对 `json` 和 `jsonb` 各使用原生与模拟预备，验证多路径、别名、普通列混合写入、负下标、含点号和引号的键、JSON null、SQL NULL、缺失中间对象和非法路径。验证联结与限额组合更新、事务回滚、已有行的 `updateOrInsert` 和限额删除。两项 PostgreSQL 查询回归及三语共用示例的实际 HTTP 200、独立 Artisan 退出 0 通过。
- MySQL 8.4.13 环境下查询与写入套件共 22 项通过，含 SQLite 本地回归及驱动条件用例。独立 `./artisan inspire`、Rust 1.94.0 全仓格式及严格 Clippy、三语站点和 18 项浏览器检查通过。PostgreSQL `truncate` 与 SQL Server JSON 查询等仍按方言跟踪，账本维持 63/66。临时数据库和本批隔离编译与文档产物已回收，磁盘空间净增 8.55 GB（7.96 GiB），剩余 101.68 GB（94.69 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-postgres-json-update.P2CJgEDY`。

## PostgreSQL 原生清空表与序列重置

- 对照固定 Laravel v13.40.0 的 PostgreSQL Grammar，默认走原生 `TRUNCATE … RESTART IDENTITY CASCADE`。旧版 `6d1a81924` 未发现可复用的 PostgreSQL 原生截断实现，沿用当前表名限定、前缀和写入执行路径。Laravel 的级联开关保存在静态 Grammar 上，OpenRust 通过 PostgreSQL 连接选项 `cascade_on_truncate` 保留可关闭的行为，并按应用和连接隔离。有事务句柄时继续借用其物理会话执行。 [固定 Laravel 编译](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L678) · [PostgreSQL 官方语义](https://www.postgresql.org/docs/18/sql-truncate.html)
- 隔离基线 `675c717e1` 用真实 PostgreSQL 18.6 核对限定 schema 和前缀、同名表隔离、默认外键级联、带起始值的主子表序列、关闭级联后的 SQLSTATE 0A000 及数据保留、事务回滚恢复数据和序列、别名拒绝。查询日志核对实际发送的原生语句。三语文档示例通过真实 HTTP POST 和独立 Artisan `db:postgres-truncate`，两者都复核关联表为空及 identity 起始值。
- MySQL 8.4.13 环境的查询与写入套件 23 项通过，含 SQLite 本地回归及驱动条件用例。独立 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 继续跟踪 SQL Server 等方言差异，核心账本维持 63/66。临时实例和本批隔离编译与文档产物已回收，项目磁盘可用空间净增 8.59 GB（8.00 GiB），剩余 101.63 GB（94.65 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-postgres-truncate.V7257JOh`。

## SQL Server JSON WHERE 谓词

- 对照固定 Laravel v13.40.0，SQL Server 使用 `OPENJSON` 实现标量包含、键存在及长度，保留布尔值的 JSON 文本语义。旧版 `6d1a81924` 无可复用的 `OPENJSON` 实现。沿用现有路径解析，单独绑定标量、键和路径。末级数组下标经十进制规范化后与 `OPENJSON` 文本键比较，兼顾大小写敏感对象键和超出整数范围的下标。 [固定 Laravel SQL Server Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SqlServerGrammar.php#L174-L232) · [Microsoft OPENJSON](https://learn.microsoft.com/en-us/sql/t-sql/functions/openjson-transact-sql)
- 隔离基线 `284c07975` 在 Apple Silicon 的 Linux amd64 兼容容器中用真实 SQL Server 2022 Developer 16.0.4325.4 和验证 CA 的 TLS 连接验收。覆盖嵌套条件、参数绑定顺序、布尔与数值、键大小写、数组下标、含点号与单引号的键、JSON null 与 SQL NULL、事务写入和回滚。三语共享示例通过真实 HTTP 及独立 Artisan `db:sqlserver-json` 查询同一批数据。
- MySQL 8.4.13 环境的查询与写入套件 24 项通过，含 SQLite 回归及其他驱动的条件用例。独立 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 继续跟踪 SQL Server JSON 路径更新与原生截断，核心账本维持 63/66。临时实例和本批隔离编译与文档产物已回收，项目磁盘可用空间净增 8.56 GB（7.97 GiB），剩余 101.58 GB（94.60 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-sqlsrv-json.xRO50O8g`。

## SQL Server 原生清空表与 JSON 路径写入边界

- 固定 Laravel v13.40.0 的 SQL Server Grammar 继承通用 `TRUNCATE TABLE`。保留表名前缀和 Schema 限定，使用现有事务句柄连接。固定 Laravel 文档的 JSON 路径更新范围为 MariaDB、MySQL 和 PostgreSQL，SQL Server Grammar 未实现 JSON 路径赋值。Rust 在执行前返回 `UnsupportedOperation`，可继续按列名绑定 `Value::Json` 替换整份文档。旧版 `6d1a81924` 应用及框架未找到相应的 SQL Server 实现。 [通用 Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/Grammar.php#L1447-L1450) · [固定 Laravel JSON 更新文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#updating-json-columns) · [SQL Server 官方语义](https://learn.microsoft.com/en-us/sql/t-sql/statements/truncate-table-transact-sql)
- 隔离基线 `37b4fd0e4` 在 Apple Silicon 的 Linux amd64 兼容容器中使用真实 SQL Server 2022 Developer 16.0.4325.4，带 CA 验证的 TLS。定向 `database_query_writes` 用例覆盖 Schema、表前缀、同名表隔离、别名拒绝、标识列起始值、事务回滚、外键错误 4712、JSON 路径提前报错与整列 JSON 写入。查询日志核对原生语句。三语共享 `reset_events` 示例通过真实 HTTP POST 和独立 Artisan `db:sqlserver-truncate`，两者都核对空表和标识列起始值。
- MySQL 8.4.13 查询和写入套件共 25 项通过，含 SQLite 回归和其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点及 18 项浏览器检查通过。02-04 仍跟踪 SQL Server 联结与限额写入，核心账本维持 63/66。临时实例与本批隔离编译和文档产物已回收，项目磁盘可用空间净增 7.73 GB（7.20 GiB），剩余 101.54 GB（94.57 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-sqlsrv-writes.rNPdrejz`。

## SQL Server 联结与限额写入

- 对照固定 Laravel v13.40.0 的 SQL Server Grammar，联结写入通过 `FROM` 使用目标表或别名，普通限额写入使用 `TOP`，带排序时由派生表选定目标行。保持联结、正数偏移和零限额时省略 `TOP` 的行为。SQL 按占位符顺序绑定赋值、联结、谓词和排序参数。Rust 按目标列名生成 `SET` 左侧，右侧保留递增表达式的限定名。旧版 `6d1a81924` 的 `sqlite_write_target.rs` 与测试提供联结与绑定隔离参考，未发现可复用的 SQL Server 编译器。 [固定 Laravel SQL Server Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SqlServerGrammar.php#L271-L290) · [固定 Laravel 限额更新](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SqlServerGrammar.php#L398-L447) · [固定 Laravel 回归](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L4213-L4228)
- 在隔离基线 `319446741` 用真实 SQL Server 2022 Developer 16.0.4325.4、Apple Silicon 上的 Linux amd64 兼容容器和带 CA 验证的 TLS 执行。定向测试验证别名、Schema 与前缀、联结增量更新和删除、顺序限额、绑定顺序、纯限额、正数偏移和零限额、事务内删除及回滚。三语共享示例通过真实 HTTP POST 和独立 Artisan `db:sqlserver-bounded`，两者都核对实际选中的目标行。
- MySQL 8.4.13 查询与写入套件共 26 项通过，含 SQLite 回归与其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 继续跟踪 SQL Server 的 `CROSS APPLY`／`OUTER APPLY` 及 PostgreSQL 的 `LATERAL`。核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 11.84 GB（11.03 GiB），可用 101.48 GB（94.51 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-sqlsrv-bounded.esdlKc38`。

## PostgreSQL 与 SQL Server 关联子查询联结

- 对照固定 Laravel v13.40.0 的 `joinLateral`、`leftJoinLateral` 公开契约和两种驱动语法。PostgreSQL 使用 `JOIN LATERAL … ON TRUE`，SQL Server 使用 `CROSS APPLY` 或 `OUTER APPLY`。复用现有子查询来源、别名与绑定规则，SQLite 和 MariaDB 维持方言限制。事务子查询继续沿用同一事务句柄。旧版 `6d1a81924` 未找到可直接复用的关联联结实现。 [固定 Laravel 文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#lateral-joins) · [PostgreSQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L481-L484) · [SQL Server Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SqlServerGrammar.php#L512-L517) · [固定 Laravel 测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L3442)
- 隔离基线 `aed43a9ac` 在真实 PostgreSQL 18.6 和 SQL Server 2022 Developer 16.0.4325.4 上定向测试。SQL Server 运行在 Apple Silicon 的 Linux amd64 兼容容器，连接使用验证 CA 的 TLS。覆盖内联结和左联结、前缀与别名、外层引用、投影及子查询参数绑定顺序、无匹配行的 NULL、不同连接拒绝以及读取事务内写入与回滚。三语共享 `latest_posts` 示例在两个驱动上均通过实际 HTTP 和独立 Artisan `db:lateral`。
- MySQL 8.4.13 环境的查询与写入套件 27 项通过，含真实 MySQL LATERAL 和 SQLite 回归及其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 继续跟踪 PostgreSQL `updateFrom`。核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 7.71 GB（7.18 GiB），可用 101.43 GB（94.46 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-lateral.zdx5f1J3`。

## PostgreSQL 联结来源更新

- 对照固定 Laravel v13.40.0 的 `Builder::updateFrom`、PostgreSQL Grammar 和上游回归。使用原生 `UPDATE … FROM`，将联结来源放在 `FROM`，将联结条件按原有布尔顺序接在查询条件之后。保留上游忽略排序、限额和偏移的行为，其他驱动返回不支持。Rust 复用 `Record` 和 `ValueOperand` 绑定普通值、JSON 路径和显式 SQL 表达式。派生来源可能在 `FROM` 中含占位符，按实际 SQL 顺序绑定赋值、来源、查询条件和联结条件。JSON 路径赋值用目标表或别名限定读取列，避免与来源同名列冲突。旧版 `6d1a81924` 未发现可直接复用的 `updateFrom`。 [固定 Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4062-L4081) · [PostgreSQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L509-L599) · [固定 Laravel 回归](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L4401-L4423)
- 隔离基线 `73041f3a2` 在真实 PostgreSQL 18.6 上验收。覆盖 Schema、前缀、别名、派生来源与多来源、绑定顺序、普通值和表达式、两条同列 JSON 路径、联结起始 OR、事务回滚、无来源更新以及空赋值拒绝。三语共享示例通过实际 HTTP POST 与独立 Artisan `db:update-from`，只更新有已付款记录的订单。
- MySQL 8.4.13 环境的查询与写入套件共 28 项通过，含 SQLite 不支持边界及驱动条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 继续核对固定 Laravel 的 `crossJoinSub` 与 `straightJoin` 系列。核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 7.73 GB（7.20 GiB），可用 101.38 GB（94.42 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-pg-update-from.aMUvV0ol`。

## 交叉联结与固定顺序联结

- 对照固定 Laravel v13.40.0 的 `crossJoinSub`、`straightJoin`、`straightJoinWhere` 和 `straightJoinSub`。复用派生来源、连接校验、前缀及 SQL 绑定，交叉联结只编译派生来源。按 MySQL Grammar 和 MariaDB 继承关系生成原生 `STRAIGHT_JOIN`，其余驱动在查询编译时返回不支持。Rust 用同一体系的 `straightJoinWith` 表达 Laravel 的闭包重载。旧版 `6d1a81924` 未找到可直接复用的实现。 [固定 Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L764-L821) · [固定 Laravel 测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L3406-L3441) · [MySQL 8.4 联结语法](https://dev.mysql.com/doc/refman/8.4/en/join.html)
- 隔离基线 `e76840bb8` 在真实 MySQL 8.4.13 与 MariaDB 11.8.9 验证前缀、别名、笛卡尔配对、列联结、值与闭包条件、派生查询和绑定顺序。SQLite 真实执行交叉联结，并在 SQL 预览和发出查询前验证 `STRAIGHT_JOIN` 不支持。三语共享 `label_paid_orders` 示例在 MySQL 和 MariaDB 都通过实际 HTTP 和独立 Artisan `db:join-variants`。
- MySQL 8.4.13 环境的查询与写入套件共 29 项通过，含 SQLite 回归和其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 继续核对索引提示。核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 7.71 GB（7.18 GiB），可用 101.35 GB（94.39 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-join-variants.TcnQglPp`。

## 查询索引提示

- 对照固定 Laravel v13.40.0 的 `useIndex`、`forceIndex` 和 `ignoreIndex`，保留最后一次提示及方言边界。MySQL 与 MariaDB 接受逗号列表。SQLite 对单个非 `PRIMARY` 的强制提示生成 `INDEXED BY`，包括带联结或限额的写入子查询。SQL Server 对单个索引生成 `INDEX`，与行锁选项合并在同一个 `WITH` 中以符合 T-SQL。PostgreSQL 忽略提示。实际生成 SQL 的索引名按固定 Laravel 的字符范围验证。旧版 `6d1a81924` 未找到可直接复用的实现。 [MySQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/MySqlGrammar.php#L148-L164) · [SQLite Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SQLiteGrammar.php#L164-L182) · [SQL Server Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/SqlServerGrammar.php#L108-L120) · [T-SQL 表提示](https://learn.microsoft.com/en-us/sql/t-sql/queries/hints-transact-sql-table)
- 隔离基线 `7f21dc4e1` 用真实 MySQL 8.4.13、MariaDB 11.8.9、SQL Server 2022 Developer 16.0.4325.4、SQLite 内存库核对提示、替换、索引列表和非法名称。SQL Server 在 Apple Silicon 上通过 Linux amd64 兼容容器与带 CA 验证的 TLS 运行并验证事务行锁与索引选项组合。SQLite 验证带限额的实际写入包含提示，PostgreSQL 的省略行为通过 SQL 预览核对。三语共享 `indexed_items` 示例在 MySQL、MariaDB、SQL Server 都通过实际 HTTP 与独立 Artisan `db:index-hints`。
- MySQL 8.4.13 环境的查询与写入套件 31 项通过，含 SQLite 回归和其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。下一批对照固定 Laravel 与交付计划核对 02-04 整单元验收条件。核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 7.73 GB（7.20 GiB），可用 101.31 GB（94.35 GiB）。提交前周额度剩余 40%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-index-hints.2ZJjpX0H`。

## 查询原生锁定子句

- 按固定 Laravel v13.40.0 的 `lock`、`lockForUpdate`、`sharedLock` 对账。Rust 的 `lock` 接收布尔值或应用定义的 SQL 字符串，所有锁定读取走写连接。MySQL 与 PostgreSQL 在查询尾部编译子句，SQL Server 编译到表来源，SQLite 省略行锁子句。SQL Server 同时使用 `forceIndex` 时，将受信任的 `WITH (...)` 锁定选项与索引放在同一个列表。复用旧版 `6d1a81924` 在 `tests/server/database/connection.rs` 的双事务验收思路。 [固定 Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3139-L3173) · [固定 Laravel 锁定测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L5257-L5300) · [固定 Laravel 悲观锁文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queries.md#pessimistic-locking)
- 隔离基线 `8cf2bac9b` 在真实 MySQL 8.4.13、PostgreSQL 18.6 与 SQL Server 2022 Developer 16.0.4325.4 验证。两条事务连接持锁和跳过，先取到第 2 行，回滚释放后再次取到第 1 行。核对布尔模式、替换行为、绑定顺序、SQLite 子句省略、SQL Server 组合索引提示及非法组合。在三种驱动通过实际 HTTP 和独立 Artisan `db:query-locks` 运行三语示例。
- MySQL 8.4.13 环境查询与写入套件共 32 项通过，含真实共享与排他锁竞争回归、SQLite 与其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。02-04 整单元核对发现 Laravel `update` 的表达式与标量子查询赋值仍待补齐。核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 7.71 GB（7.18 GiB），可用 101.26 GB（94.30 GiB）。提交前周额度剩余 39%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-query-locks.kUXXSf7B`。

## 更新表达式与标量子查询

- 固定 Laravel v13.40.0 的 `update` 接收普通值、可信表达式和标量子查询。Rust 保留现有 `update(Record)` 的参数和类型推导，用 `updateWith` 表达扩展赋值。普通值与显式 `Expression` 复用现有赋值编译，标量 Builder 复用子查询来源校验，SQL 和绑定在赋值位置一起插入。MySQL、MariaDB、PostgreSQL 支持 JSON 路径表达式，SQLite 合并补丁保留字面值分组，SQL Server 支持整列赋值。旧版 `6d1a81924` 有子查询连接边界与写入绑定回归，未找到可直接复用的标量赋值入口。 [固定 Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4032-L4060) · [表达式和子查询测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseQueryBuilderTest.php#L4424-L4443)
- 隔离基线 `22ff533e5` 用真实 MySQL 8.4.13、MariaDB 11.8.9、PostgreSQL 18.6、SQL Server 2022 Developer 16.0.4325.4 与 SQLite 内存库验证关联赋值、参数顺序、带排序的限额、事务回滚、空标量及跨连接拒绝。三种支持驱动验证 JSON 路径表达式。四种外部驱动的实际 HTTP POST 与独立 Artisan `db:update-values` 均运行三语共享示例。
- MySQL 8.4.13 环境查询与写入套件共 33 项通过，含 SQLite 回归及其他驱动的条件用例。根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。下一批核对 02-04 整单元回归，核心账本维持 63/66。临时实例和本批隔离产物已回收。项目盘净增 7.71 GB（7.18 GiB），可用 101.22 GB（94.27 GiB）。提交前周额度剩余 39%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-04-update-values.wtbf9Ngy`。

## 插入冲突与返回主键

- 固定 Laravel v13.40.0 的 PostgreSQL 忽略冲突使用 `ON CONFLICT DO NOTHING`，涵盖普通插入与 `INSERT SELECT`。PostgreSQL 和 SQLite 的 `insertOrIgnoreReturning` 只返回实际插入的行，显式指定冲突目标后，其他约束冲突仍报错。SQL Server 不支持这些忽略冲突接口，MySQL 和 MariaDB 支持普通忽略冲突。 [固定 Laravel 写入接口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3922-L3996)
- Rust 用 `insertGetIdFor(record, column)` 表达命名返回列，并复用旧版 `insert_id.rs`、`insert_id_tests.rs` 的同连接执行和回滚契约。PostgreSQL 返回值保留数据库类型，文本 ID 不做 PHP `is_numeric` 转换。返回行在写连接或固定事务上读取，仅实际插入行会启用 sticky。 [Laravel PostgreSQL Processor](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Processors/PostgresProcessor.php)
- 真实 PostgreSQL 18.6 数据库和 SQLite 文件库均通过 HTTP 写入和独立 Artisan `db:insert-results`。回归覆盖别名、命名主键、重复与其他约束冲突、选取插入、写连接、sticky、事务回滚和不支持方言。实际 MySQL 8.4.13 与 SQLite 回归包括 34 项查询和写入，以及 3 项 Eloquent 模型用例。
- Rust 1.94.0 工作区格式和严格 Clippy、`./artisan inspire`、三语构建及 12 项通用、6 项章节浏览器检查通过。本批临时数据库及隔离产物已回收，日志保留于 `/private/tmp/openrust-02-04-insert-results.RM1Ntmi1`。
- 联结、子查询、锁、upsert 和主键返回的已验收范围见上述分批记录。PostgreSQL 全文已由 [07-06](../07-06/README.md#postgresql-全文索引排序和分页) 真实验收。MySQL 影响行数的核心差异仍在跟踪，SQLx 0.9.0 在握手中启用 `CLIENT_FOUND_ROWS` 并只公开服务端计数，匹配但未改动的行会计入结果。完整驱动及外部服务验证单独列于[发布验收](../database-dialects.md#发布验收)。

## MySQL 和 MariaDB 影响行数与整单元验收

- 固定 Laravel 的 `Connection::affectingStatement` 返回 PDO 语句得到的影响行数。MySQL／MariaDB 默认统计实际变化的行数。OpenRust 锁定的 SQLx 0.9.0 默认在握手中启用 `CLIENT_FOUND_ROWS`，已合并的上游配置接口尚未进入该发行版。旧版 `openrust-v0.x` 未找到这个开关，复用当前连接工厂和查询执行器。 [Laravel Connection](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connection.php) · [Laravel MySQL Connector](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connectors/MySqlConnector.php) · [SQLx #4334](https://github.com/transact-rs/sqlx/pull/4334)
- 校验原始发布归档后，仅将 `sqlx-mysql` 放入工作区并回移上游两个驱动源码文件的改动，原许可证及来源说明随驱动保留。SQLx 自身保留原默认行为，OpenRust 在应用连接上默认关闭该标志，连接配置 `found_rows: true` 可选用匹配行数。这是握手选项，查询、事务和连接池不增加往返或补发 SQL。Cargo 锁定的其余依赖保持原版本。支持的 SQLx 发行版包含该接口后，移除工作区补丁。 [MySQL ROW_COUNT](https://dev.mysql.com/doc/refman/8.4/en/information-functions.html#function_row-count)
- 在隔离基线 `c2eb93ca7` 用实际 MySQL 8.4.13 与 MariaDB 11.8.9 测试匹配但未变化／未匹配返回 0，实际变化返回 1，upsert 插入／不变／变化分别返回 1、0、2。覆盖显式匹配行模式、原生 SQL、事务中的计数和回滚。两个驱动的实际 HTTP POST 与独立 Artisan 均验证 Query Builder 的默认计数，根应用 `./artisan inspire` 通过。
- MySQL 8.4.13 夹具环境下，Query Builder 查询与写入、数据库 SQL、Eloquent 和迁移共 78 项定向回归通过，包含 SQLite 和按各自环境执行的条件用例。Rust 1.94.0 全仓格式、严格 Clippy、三语构建和两种部署路径下 18 项浏览器检查通过。验收日志保留于 `/private/tmp/openrust-02-04-affected-rows.qnIsVXmO`。
- 对照计划的联结、UNION、子查询、写入、悲观锁与事务要求。现有真实证据包含[首批查询与写入](#验收)、[upsert 冲突赋值](#upsert-冲突赋值)、[跨方言联结](#postgresql-与-sql-server-关联子查询联结)、[原生锁](#查询原生锁定子句)、[更新表达式](#更新表达式与标量子查询)及[命名主键返回](#插入冲突与返回主键)。本批关闭默认行数差异，02-04 核心范围闭合。完整数据库版本、原生 Linux x86_64 和商业嵌入服务仍由[发布验收](../database-dialects.md#发布验收)跟踪。项目卷净增 9.15 GB（8.52 GiB），剩余 100.85 GB（93.92 GiB）。周额度剩余 38%，第二窗口无读数。
