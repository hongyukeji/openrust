# 02-02 多连接、读写路由和事务

核对固定 Laravel 13.x 的[读写连接](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/database.md#read-and-write-connections)、[多连接](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/database.md#using-multiple-database-connections)和[事务](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/database.md#database-transactions)。对照 [ConnectionFactory](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connectors/ConnectionFactory.php)、[DatabaseManager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/DatabaseManager.php)、[ManagesTransactions](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/ManagesTransactions.php)和[连接回归](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseConnectionTest.php)。装配沿用 02-01 参考的应用级连接管理器。

- `ConnectionFactory` 合并 `read`、`write` 与公共配置，MySQL 接受主机列表。读操作优先使用读池，具名连接允许 `::read` 和 `::write`。`selectFromWriteConnection` 强制单次查询走写库。`sticky` 和强制走写库状态以逻辑连接为单位，由当前 HTTP/Artisan 作用域保管。独立管理器以逻辑连接的克隆共享状态。
- 事务借用一个写库物理连接，支持回调、手动提交和回滚、任意层级保存点回退及并发错误重试。参考旧版 `6d1a8192` 的 `src/database/mod.rs` 中事务回调显式传入句柄，以及 `src/database/sqlite/provider_tests.rs` 的保存点隔离回归。SQLx 的事务管理器跟踪物理层级。MySQL 中断或死锁的租约关闭后重新取连接，SQLite 通过 worker 排队回滚，并校验归还后的事务深度。
- Rust 的回调通过借用 `Transaction` 独占会话，异步返回 `DatabaseFuture`。调用方显式设置总尝试次数，零次返回配置错误。上层仍以 `Result` 传播驱动错误。
- 读库空闲连接丢失时池可换用新物理连接。运行中断线重放、`::direct`、查询事件及跨 Query Builder／Schema 的 `ConnectionInterface` 见[整单元验收](#连接接口与-02-02-整单元验收)。初版事务 SQL 通过显式句柄发送，当前行为见[事务作用域](#lr-03-事务作用域与普通查询)。MySQL 隐式提交语句沿用数据库本身的行为。

## LR-03 类型化 SQL 和表达式的本机证据 {#rel-v01-lr03-local-sql-contracts}

2027-01-02 对账 `d86bfbae5` 的 LR-03。重复使用 WSL2 实库的 `raw!` 构建器、UUID／ULID／IP、JSON 及枚举和新类型消费者。固定 Laravel Rust 的类型化模板、结果映射及列上下文以实际调用核对。早期中立 JSON 的绑定、集合、`FromRow` 和编码失败已有后续三库证据。 [原始表达式](#lr-03-查询构建器原始表达式) · [中立标识符](#lr-03-中立标识符和-ip-地址) · [中立 JSON](#lr-03-中立-json-sql-参数和列值) · [标量派生](#lr-03-枚举与新类型的-sql-绑定)

现行原生 SQLite、MySQL、PostgreSQL 再验显式与默认选库、事务归属、回滚后重试和类型化错误。离散 JSON 值、包装、集合及派生类型实测保留编码错误来源，并隐藏绑定内容。查询指南实际执行五库的适用表达式，核对列与别名、原始绑定、排序、子查询、JSON 和写入。原生 macOS 及新增表达式进入相应运行与方言矩阵。 [类型化诊断](../02-04/README.md#rel-v01-transaction-pagination-and-typed-diagnostics) · [JSON 参数诊断](../02-04/README.md#rel-v01-union-and-json-parameters) · [三语查询指南](../laravel-rust-navigation.md#lr06-query-builder-write-examples) · [实机条件](../02-04/README.md#rel-v01-connection-platform-boundaries)

## LR-03 事务作用域与普通查询

从 `master` 的 `a9d4bd2bb8aa374d4a71de0095e25082a20c59f4` 接续。固定 Laravel Rust 让回调中使用同一逻辑连接的普通查询进入事务。手动事务通过 `scope` 开启作用域，同连接可创建保存点。跨任务访问活动事务返回错误，`outside_transaction` 选择池内的独立会话。固定版以任务上下文、活动保存点和物理连接锁控制这些边界。旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 的 `vendor/openrust/framework/src/database/transaction_context_mysql_tests.rs` 验证显式借用与同连接隔离，作用域传播以固定 Rust 为准。 [固定事务文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/database.md#transactions) · [固定物理事务](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/transaction.rs) · [固定作用域](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/db/callbacks.rs) · [固定回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_joining.rs)

- 现有 `Db::transaction(callback, attempts)`、`Connection::transaction` 与借用型句柄继续可用。普通 SQL、查询构建器及模型按实际连接身份共享已开启的写会话。普通并行语句排队执行，活动流式游标和其他分支的保存点分别有独立错误。具名连接保持隔离。手动事务提供 `Transaction::scope`，事务作用域内手动开启的保存点可由同一分支的普通查询使用。显式 `outside_transaction` 请求独立的池会话。
- `Db::after_commit` 依当前应用选取事务层级，根提交确认并释放会话后运行回调。根提交进入独立任务，原调用方停止等待后仍可完成确认及回调。事务查询事件提供当前层级的句柄。测试事务的物理会话和测试事件抑制上下文随提交任务恢复。
- 基线 SQLite 用例让显式事务写入后执行普通查询，等待会话达到 5 秒，Cargo 退出 101。最终候选在 WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 和锁定依赖上运行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_seeding --test database_testing --test eloquent_scopes --test testing_refresh_database --no-run`。实际 SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过同连接读写、保存点回滚、并行普通查询、分支隔离、任务边界及提交回调的应用隔离。SQLite 另验收手动保存点丢弃、独立池会话和调用方停止等待后继续提交回调。实际 TCP HTTP 和独立 Artisan 的 `db:probe` 读取事务写库，Eloquent 使用同一会话。
- MySQL 的锁等待和嵌套死锁重试、事务事件与回调各实际复验。`mysql_test_transaction_shares_http_artisan_and_nested_writes` 在独立 MySQL 8.4.13 数据库通过，覆盖同一测试事务下的 HTTP、Artisan、嵌套写入、取消及回滚。`database_testing` 和 `testing_refresh_database` 的其他需外部 URL 分支维持原有验收范围。`cargo fmt --all --check` 通过，三语共享 `add_note` 与实际独立测试一致并通过 SQLite。站点构建及根路径、`/docs/` 下的 18 项浏览器检查通过。源码、Cargo.lock 及站点输入与最终候选逐字节核对。日志保留在 `target/tmp/rel-v01-wsl/lr03-implicit-transaction/`，最终实库结果见 `runtime-verified.log`。
- 框架库及五个定向测试目标的 `cargo clippy --locked --offline -- -D warnings` 通过。根应用 `cargo check -p openrust --lib --test webhooks_app --features webhook-client,webhook-server,content-moderation --locked --offline` 通过。
- PostgreSQL 服务端游标读写交错已在[续批](#lr-03-postgresql-事务游标)验收。继续核对原生驱动句柄及查询事件专用事务元数据。队列和事件的自动提交后派发、缓存锁跨提交追踪与关停排空按 LR-04 和 REL-V01 联验。macOS 本机、Windows 原生发布矩阵与 SQL Server 真机回归待执行。

## LR-03 PostgreSQL 事务游标

从 `master` 的 `e81b1e578353ee2bc1d7a27eeb9e90c31548d991` 接续。固定 Laravel Rust 的 `Query::cursor` 和 `each` 在 PostgreSQL 事务中通过服务端游标每次取 1000 行，批次之间释放物理连接。首批结果记一次原始查询事件，游标保持打开时的快照。事务外和声明不支持的 SQL 使用流式连接。旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 未发现对应的 PostgreSQL `DECLARE` 实现，当前复用事务会话和 PostgreSQL 参数编码。 [固定文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/database.md#streaming-results) · [固定查询实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/query.rs) · [固定事务游标回归](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_joining.rs)

- 普通 `Connection::cursor`、查询构建器和 `Transaction::cursor` 复用事务游标路径。声明使用内部保存点，原生绑定复用 PostgreSQL 推断的参数类型，模拟模式沿用同一绑定渲染器。服务端拒绝声明时先回到内部保存点再执行流式回退。`DECLARE`、`FETCH` 与 `CLOSE` 不单独出现在应用查询日志。
- 批次借用校验当前保存点的实际身份。祖先游标能够在有效后代中取数，同深度的新保存点不能接管旧游标。提前丢弃的游标在下次声明或事务结束时收尾。SQLite、MySQL 与 PostgreSQL 流式回退持有写会话，首个驱动响应前取消会中断事务，已应答的结果可随游标丢弃。
- PostgreSQL 18.7 的直接服务端验证通过 2101 行快照、读写交错、修改型 CTE 拒绝声明和参数化 `DECLARE` 跨内部保存点。Rust 框架候选在 WSL2 Ubuntu 24.04 x86_64、Rust 1.95.0 上以 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_seeding --test database_query --no-run` 编译，运行 SQLite 基础回归及 PostgreSQL 18.7 和 MySQL 8.4.13 定向实库用例。PostgreSQL 验证原生与模拟预备、单次原始查询事件、修改型 CTE 和 `SELECT INTO` 回退、门户回收、保存点失效和首个驱动响应前取消。真实 TCP HTTP 与独立 Artisan 均在 PostgreSQL 游标打开时交错写入并正常完成。
- `database_seeding`、`database_sql` 和 `database_query` 的默认配置分别通过 8、33、39 项报告用例，依赖实库 URL 的分支仅以对应定向实跑为准。事务作用域另在 PostgreSQL 与 MySQL 实跑。SQLite 与实际 MySQL 验证首行后丢弃允许事务继续，首个响应前取消会阻止提交并回滚已写入的数据。三语共享 `copy_rows` 示例使用已实测的公开接口。VitePress 构建以及根路径和 `/docs/` 下 18 项浏览器检查通过。日志与隔离验收路径为 `target/tmp/rel-v01-wsl/lr03-transaction-cursors/`，包括 `runtime-final.log`、`server-contract.log`、`protocol-contract.log` 和 `docs-browser-exact.log`。
- 同一候选另在 MySQL 实测池化游标首行前断线重放、首行后错误传播以及后续连接恢复，在 PostgreSQL 实测丢弃失败事务后单连接池仍可读写，见 `pool-replay.log`。`cargo fmt --all --check` 和 `cargo clippy -p openrust-framework --lib --test database_sql --test database_seeding --test database_query --locked --offline -- -D warnings` 通过。
- 根应用 `cargo check -p openrust --lib --test webhooks_app --features webhook-client,webhook-server,content-moderation --locked --offline` 通过。改动的 Rust 源码、`Cargo.lock` 和三语页面与隔离验收输入逐字节一致。另核对 4805 份本地和候选的构建输入，内容一致。macOS 本机复验、PgBouncer 部署组合及 SQL Server 真机留在相应验收项。

## LR-03 原生 SQLx 访问

从 `master` 的 `222b38b693e23d689b6910ccb99f15d746d29177` 接续。固定 Laravel Rust 的中立连接提供 `typed`，门面提供按类型取默认和具名连接的入口。类型化连接能借用标准 SQLx 写池租约，事务原生守卫独占当前写会话。旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 没有可直接复用的原生池和守卫。项目保留既有动态 `Connection` 接口，公开 `TypedConnection<DB>` 适配类型化池访问，并由 `Transaction::native::<DB>()` 借用现有事务。 [固定文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/database.md#native-sqlx-access) · [固定连接](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/connection.rs) · [固定事务](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/transaction.rs)

- `Connection::typed`、`Db::default_connection_for` 和 `Db::connection_for` 校验 SQLite、MySQL／MariaDB 或 PostgreSQL 的实际驱动。`acquire` 返回标准 `PoolConnection<DB>`，框架与原生借用复用 MySQL 主机回退。活动事务内借用独立池须显式调用 `outside_transaction`。原生事务守卫持有期间，其他加入事务的查询立即返回错误。直接驱动调用按固定契约绕过查询事件和 sticky 跟踪。持有原生 SQLx 句柄的调用方须自行遵守事务边界。
- 普通池与原生池在世代切换时可重新取连接，当前世代被显式关闭时返回驱动错误。回滚型测试作用域保留 SQL 校验，拒绝通过原生池或事务守卫绕过校验。SQL Server 使用 TDS，不能通过本入口取得 SQLx 连接。
- WSL2 Ubuntu 24.04 x86_64 和 Rust 1.95.0 使用 `cargo test --locked --offline -p openrust-framework --test database_seeding --test database_sql --test database_testing --no-run` 编译独立消费者。SQLite 实测活动游标拒绝原生借用、关闭池后及时报错和重新建池。PostgreSQL 18.7 实测 `text[]` 绑定、同事务和独立连接的可见性、守卫冲突、提交与回滚，实际 TCP HTTP 与独立 Artisan 也通过。MySQL 8.4.13 实测原生写入回滚、回滚型测试作用域拒绝裸驱动访问及原池化游标断线重试。PostgreSQL 事务游标定向回归通过。
- 三语 `write_native_tags` 与通过实测的源码一致。VitePress 构建和根路径及 `/docs/` 的 18 项浏览器检查通过。日志保留在 `target/tmp/rel-v01-wsl/lr03-native-database/`，实库用例见 `runtime-extended.log`。框架类型化 SQL 查询与原生借用分别验收。独立编译已复现 `TypedConnection<Sqlite>::query(...)` 缺失，见 `typed-query-baseline.log`。后续需覆盖原生行、绑定、读写路由、事务加入和查询监听。
- `cargo fmt --all --check` 和 `cargo clippy -p openrust-framework --lib --test database_sql --test database_seeding --test database_testing --locked --offline -- -D warnings` 通过。根应用 `cargo check -p openrust --lib --test webhooks_app --features webhook-client,webhook-server,content-moderation --locked --offline` 通过。涉及的 Rust 源码、锁文件和三语验收输入与工作树逐字节核对。

## LR-03 框架类型化 SQL 查询

从 `cf45c041bb9ea6db9e937a57b0fbd42a71b5a475` 接续。固定 Laravel Rust 在类型化连接和事务提供 `Query<DB>`，通过原生 SQLx 参数与驱动行保留数组、二进制等类型。基线独立消费者无法编译 `TypedConnection::<Sqlite>::query`。OpenRust 以 `TypedConnection::query` 和 `Transaction::query::<DB>` 接入现有连接池、读写路由、活动事务、回滚型测试校验与查询诊断。SQL Server 使用另行维护的 TDS 动态入口。 [固定查询实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/query.rs)

- `bind` 在日志及回调保留绑定类型，`bind_visible` 额外记录调试值。原生参数由 SQLx 编码。现有 `Bindings` 与 `QueryBindings` 增加 `Typed` 分支，使用穷举匹配的调用方需适配，类型化 SQL 的诊断原文保留占位符。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0 使用 `cargo test --locked --offline -p openrust-framework --features sanctum --test database_typed_query --test database_sql --no-run` 构建消费者。SQLite 实测读写库差异、强制写库、零行更新与 sticky、事务加入、流式租约冲突和绑定诊断。PostgreSQL 18.7 实测数组与 1001 行事务游标，首批处理期间可交错读取。MySQL 8.4.13 实测二进制参数和带空末项的存储过程结果集。MySQL 验收用文本协议清理测试过程，数据库直接复现预备协议拒绝该命令。
- `postgres_transaction_cursor_runs_through_http_and_artisan` 通过独立的 TCP HTTP 和 Artisan 入口实测 PostgreSQL 数组。三语 `read_tags` 示例与通过实测的消费者一致，VitePress 构建及站点根路径和 `/docs/` 共 18 项浏览器检查通过。`cargo fmt --all --check` 和 `cargo clippy -p openrust-framework --features sanctum --lib --test database_sql --test database_typed_query --locked --offline -- -D warnings` 通过。日志在 `target/tmp/rel-v01-wsl/lr03-typed-query/`。
- 根应用 `cargo check -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation --locked --offline` 通过。
- SQL 模板、运行时驱动无关查询、备用流式游标的首个响应诊断及 macOS 本机复验继续按固定参考核对。

## LR-03 SQL 模板与行映射

从 `7ebb87d98` 接续。固定 Rust 的 `query!` 支持显式连接与默认连接，后者在构造时选定连接。模板在编译时解析标量、字段路径、列表和行字段，运行时通过驱动占位符绑定。复用固定解析与行派生代码并保留 MIT 许可。OpenRust 从 `database::query!` 导出，根请求属性 `#[query]` 继续独立使用。显式 `TypedConnection` 保留原生驱动行，运行时驱动连接返回 `AnyQuery`。 [固定解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/database/src/query.rs) · [固定驱动无关查询](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/neutral/query.rs) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_neutral.rs)

- 基线独立编译复现显式和默认宏入口均缺失。使用候选工件验证五项编译负例，包括混用编号占位符、引号与嵌套注释中的绑定、动态 SQL 及元组行派生。`cargo test --locked --offline -p openrust-routing-macros --lib` 的三个用例通过。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0 使用 `cargo test --locked --offline -p openrust-framework --features sanctum --test database_query_template --test database_sql --no-run`。SQLite 实测构造时捕获连接、标量和列表、多行与嵌套字段、空列表返回错误、双花括号、带类型的空值、列改名和可空 JSON。PostgreSQL 18.7 实测原生数组、重复捕获、编号连续、事务多行写入和无符号范围错误。MySQL 8.4.13 实测二进制和完整 `u64`。同一快照通过独立 PostgreSQL TCP HTTP 与 Artisan，`database_sql` 默认环境报告 33 项通过，外部连接分支以各自实跑为准。
- 独立真实三库消费者使用同一框架工件，验证精确 Decimal、日期、微秒时间与时间戳、带时区的 Unix 纪元前时间及结构化 JSON。三语 `load_note` 与通过实库的消费者一致，VitePress 构建和根路径及 `/docs/` 共 18 项浏览器检查通过。`cargo fmt --all --check` 通过。日志保留在 `target/tmp/rel-v01-wsl/lr03-query-template/`。
- 严格检查 `cargo clippy -p openrust-framework --features sanctum --lib --test database_sql --test database_query_template --locked --offline -- -D warnings` 和根应用 `cargo check -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation --locked --offline` 通过。候选 Rust 源码、锁文件及三语站点输入与工作树逐字节核对。
- 继续核对 `raw!`、其他中立值及自定义参数扩展。备用游标独立 SQLite 消费者复现首行后查询日志为 0 条，读完后才记 1 条。固定 Rust 在首个成功驱动响应时记录。继续验证事件时序、取消及异步监听重入。

## LR-03 类型化游标首个响应观测

从 `faa58258b` 接续。固定 Laravel Rust 在流式读取收到第一个成功驱动响应时记录原始查询，空结果也记录。OpenRust 的 SQLite 独立消费者在首行后只观察到零条日志，读完整个流才记一条。该差异在 SQLite、MySQL 的流式路径及 PostgreSQL 门户声明失败后的备用路径修正。 [固定游标实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/query.rs)

- 首个成功响应记录一次原始查询、SQL 调用位置和物理读写角色。池中异步监听器在游标归还租约后继续派发，正常完成时监听错误由流返回，提前丢弃游标时监听器在捕获的应用作用域内继续，失败写入日志。事务内监听器仍获得事务上下文，持有流式租约时再次使用同一事务按既有规则报错。PostgreSQL 门户成功声明时继续复用批次间可释租约的路径。
- WSL2 Ubuntu 24.04 x86_64 和 Rust／Cargo 1.95.0 实测五项。SQLite 覆盖首行与空结果、单连接池监听重入、读完和提前丢弃时等待中的监听完成、事务内监听和弃读后继续查询。MySQL 8.4.13 实测首行后弃读仍已记录且连接池可继续执行。PostgreSQL 18.7 实测 `INSERT ... RETURNING` 的备用游标在事务内首行记账，弃读后读到全部写入。`postgres_transaction_cursor_runs_through_http_and_artisan` 实际 TCP HTTP／独立 Artisan 通过。
- 与原始表达式组合候选使用 `cargo test --locked --offline -p openrust-framework --test database_raw_expression --test database_query --test database_typed_cursor_observation --test database_sql --no-run` 构建。原有 `database_query` 默认环境报告 39 项通过，需外部连接的用例以实际对应运行记录为准。验收日志在 `target/tmp/rel-v01-wsl/lr03-raw-expressions/`。
- 使用首轮实库候选的已编译工件验证提前丢弃游标，SQLite 单连接监听器等待 2 秒后超时，见 `abandoned-listener-baseline.log`。三语数据库入门复用已实测的 `read_tags` 消费者，VitePress 构建与根路径及 `/docs/` 下共 18 项浏览器检查通过。格式检查与 `cargo clippy -p openrust-framework --features sanctum --lib --test database_sql --test database_query --test database_raw_expression --test database_typed_cursor_observation --locked --offline -- -D warnings` 通过。
- 根应用 `cargo check -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation --locked --offline` 通过。Rust 源码、`Cargo.lock` 和三语数据库入门页面均与隔离验收输入逐字节核对。

## LR-03 查询构建器原始表达式

从 `faa58258b` 的模板解析器接续。固定 Laravel Rust 的 `raw!` 支持值、值列表和经 `SqlSafeStr` 明确确认的原生表达式。旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 未发现可直接复用的实现。基线用独立消费者编译复现 `database::raw!` 缺失，见 `baseline.log`。 [固定解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/database/src/query.rs) · [固定表达式实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/expr.rs) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_query_builder.rs)

- `database::raw!` 复用 SQL 模板解析和现有 `Expression`。表达式可用于具名投影、排序、布尔条件、子查询、写入及无绑定的 DDL 默认值。保留 `order_by(column, direction)` 的现有调用形式。空值列表在语句编译时返回错误，行列表继续经 `query!` 展开。
- PostgreSQL 的可信原生运算符沿用可移植 SQL 的 `??` 转义。`to_sql` 保留可移植占位模板，`to_raw_sql` 展开转义和绑定。原生和模拟预备均恢复运算符，不消耗绑定。动态 PostgreSQL SQL 在零绑定时也会把 `??` 恢复为 `?`，与有绑定的执行方式一致。类型化 SQLx 查询继续直接使用驱动占位符。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0 的 SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 定向实库测试三项通过。覆盖值和列表、布尔组合、参数顺序、排序和表达式写入。SQLite 实测可执行的 DDL 默认表达式及含绑定默认值拒绝。PostgreSQL 实测原生及模拟预备模式下混合原生 `?` 运算符、绑定和空绑定，实际 TCP HTTP 与独立 Artisan 通过。同一候选的原有 `database_query` 默认环境报告 39 项通过。
- 公开编译负例验证拒绝普通动态 SQL、行列表与含歧义的 `?`，宏 crate 4 项通过。三语 `selected_scores` 使用同一实库消费者，VitePress 构建及根路径和 `/docs/` 下共 18 项浏览器检查通过。同一候选通过工作区格式检查、[严格 Clippy 和根应用组合检查](#lr-03-类型化游标首个响应观测)。源码、锁文件和三语页面与隔离输入逐字节核对，日志见 `target/tmp/rel-v01-wsl/lr03-raw-expressions/`。
- 继续核对中立值和自定义参数、其余构建器表达式及 macOS 本机验收。独立模板编译已复现 UUID、ULID 和 IP 参数或行解码缺失，见 `neutral-identifier-baseline.log`。

## LR-03 中立标识符和 IP 地址

从 `master` 的 `859392c8f93f36effa3e6b086676fd4e3c2f20a7` 接续。固定 Laravel Rust 为模板定义原生 PostgreSQL UUID 和可空参数，ULID 与 IP 地址使用文本。旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 有模型属性转换，未提供对应 SQL 模板接口。基线独立消费者报告九项 `QueryParameter` 或 `QueryDecode` 缺失，涵盖模板参数、可空 UUID 及列解码。 [固定值类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/neutral/value.rs) · [固定绑定](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/neutral/query.rs) · [固定消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_neutral.rs)

- `query!` 和中立查询支持 `Uuid`、`Ulid`、`IpAddr`、`Ipv4Addr` 和 `Ipv6Addr`。`Option<T>` 保留对应的绑定类型。现有动态行通过文本表示 PostgreSQL `uuid`，中立行也可读取为 `Uuid`。动态 PostgreSQL 预备查询在服务端推断参数为 `uuid` 时按 UUID 编码，包括来自 `raw!` 的参数。锁文件仅为现有 SQLx 包补充同一版本的 UUID 依赖关系。
- Artisan 复跑捕获同一条 `SELECT $1` 先绑定文本、再绑定 UUID 时的 PostgreSQL `insufficient data left in message`，见 `runtime-cache-failure.log`。SQLx 0.9 按 SQL 文本查找物理连接的预备语句。类型化 PostgreSQL 查询在发送给驱动的 SQL 注释中附加实际编码类型的签名，应用查询日志仍记录原始 SQL。独立 SQLx 消费者在同一物理连接复现 SQL 文本命中错误，并验证带类型签名的重复查询，见 `native-cache-probe.log`。框架回归覆盖文本、UUID、`i32`、`i64` 交替绑定及流式读取。 [SQLx 预备语句缓存](https://github.com/launchbadge/sqlx/blob/v0.9.0/sqlx-postgres/src/connection/executor.rs#L160)
- WSL2 Ubuntu 24.04 x86_64 和 Rust／Cargo 1.95.0 的独立消费者通过四项。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 覆盖绑定、`FromRow`、`scalar`、NULL、无效标识符及地址解码，PostgreSQL 另外检查 `pg_typeof`、原生和模拟预备模式下带 UUID 列的 `raw!` 条件，以及独立 Artisan 进程 `db:neutral-identifiers`。Artisan 和其他 PostgreSQL 用例使用各自数据库。
- 三语 `load_contact_id` 与实库消费者逐字一致。VitePress 构建通过，根路径和 `/docs/` 的 6 项小节检查与 12 项站点浏览器检查通过。仓库根 `cargo fmt --all --check` 通过，生产源码、测试、锁文件及三语页面逐字节核对。日志见 `target/tmp/rel-v01-wsl/lr03-neutral-identifiers/`。
- `cargo clippy --locked --offline -p openrust-framework --lib --test database_neutral_identifiers -- -D warnings` 和 `cargo check --locked --offline -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation` 通过。候选 `Cargo.lock` SHA-256 为 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。
- 无列上下文的中立表达式参数仍需核对。独立编译已复现 `database::Json` 派生、应用类型和 JSON 集合直接绑定与解码的缺口，见 `neutral-json-baseline.log`。macOS 本机复验随 LR-03 组合执行。

## LR-03 中立 JSON SQL 参数和列值

从 `master` 的 `3307e5f2b8e5cff6ca2d56a992830703be7b7f5a` 接续。固定 Rust 源码把 `Json` 派生分为数据库绑定、应用类型解码、JSON 集合元素、请求投影、模型列和加密。读集合沿用 `Json<T>`、`#[db(json)]` 或 `serde_json::Value`。旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 的动态模型 JSON 转换和加密转换保留，本批复用现有查询模板绑定器和 `Json<T>` 解码。 [固定派生](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/database/src/binding.rs) · [固定行解码与 JSON 集合消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_neutral.rs#L1239)

- `database::Json` 为可序列化应用类型提供 `query!` 参数绑定及 `JsonElement`，为支持反序列化为自有值的应用类型提供 `scalar` 和 `FromRow` 解码。直接绑定支持的向量、切片和固定长度数组。单层 `Vec<u8>` 继续绑定二进制，显式 `Json<Vec<u8>>` 可绑定为 JSON 数组。派生支持借用型只序列化值和泛型字段。SQL `NULL` 与 JSON `null` 各自保留。
- WSL2 Ubuntu 24.04 x86_64 使用 Rust／Cargo 1.95.0，SQLite、MySQL 8.4.13、PostgreSQL 18.7 和 PostgreSQL 独立 Artisan 命令 `db:neutral-json` 的四项回归通过。三库实测应用类型绑定、行映射、JSON 集合、二进制以及 NULL。序列化失败返回 SQLx `Encode`，原错误消息可读，且同一事务继续查询并确认失败写入未落库。Artisan 独立进程使用单独的 PostgreSQL 数据库。
- 英文、简体中文和繁体中文的 `load_preferences` 与实库消费者逐字一致。VitePress 构建通过，根路径与 `/docs/` 合计 6 项教程浏览器检查及 12 项站点检查通过。仓库根 `cargo fmt --all --check` 通过。品牌检查登记新增两处源码来源，变更文件无发现，全仓仍有 26 个基线文件的 44 处既有发现。证据在 `target/tmp/rel-v01-wsl/lr03-neutral-json/`。
- `cargo clippy --locked --offline -p openrust-framework --lib --test database_neutral_json -- -D warnings` 通过。应用的 `cargo check --locked --offline -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation` 通过。交付源码、测试、三语页面及锁文件与各验收快照一致。`Cargo.lock` 的 SHA-256 是 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。
- 真 HTTP 已复现 Serde 将 `language` 解码为 `locale` 后，依赖该 JSON 字段的 `required_if` 未触发，返回 200 而预期 422。现有合并保留了原对象的别名键。接续验证投影时对照固定上游的整值 JSON 投影，覆盖缺少确认、提供确认、原始字段名与别名的等价输入。回归消费者和失败日志见 `target/tmp/rel-v01-wsl/lr03-neutral-json/consumer-http-projection.rs`、`runtime-http-json-projection-gap.log`。 [固定 JSON 投影](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/decoded.rs#L1670)
- 独立编译已确认类型化模型 JSON 列缺少 `path`、`json_contains` 和 `json_length`。SQLite 的固定包含契约支持标量与标量数组，PostgreSQL 和 MySQL 还需核对缺失路径在否定谓词下的结果。另复现 `Enum`、`Newtype` 的 SQL 绑定／解码和 `Enum` 的集合元素标记缺失。类型化加密后续核对当前／旧密钥轮换、密文重写及模型持久化。证据见同目录 `model-json-baseline.log` 和 `scalar-bindings-baseline.log`。 [固定 JSON 列](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L495) · [固定方言编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs) · [固定类型化加密](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/crypt/encrypted.rs)

## LR-03 JSON 请求条件投影

从 `master` 的 `f22baccc9b176dd71864ee68c4446dbbb3030583` 接续。固定 Rust 的 `Json` 派生先用 Serde 重新序列化已解码值，再按完整 JSON 处理条件。标量布尔与数值沿用规则转换，整值 JSON 内部的数组与对象逐项保留 JSON 类型，包含整数和浮点数的区别。Rust 列表和映射中的独立 JSON 值分别按各自的标量或整值规则比较。检索旧版 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 的验证实现，未发现可直接复用的整值投影。 [固定投影与条件行为](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/decoded.rs#L638) · [固定比较实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/decoded.rs#L818)

- 在已有请求验证数据合并流程中按已解码字段标记整值 JSON 投影。已提交字段仍由存在规则识别，包括可选字段收到的显式 `null`。Serde 别名及忽略字段按解码后的序列化结果进入条件比较。普通结构体和未投影字段继续由现有条件规则处理。
- WSL2 Ubuntu 24.04 x86_64 使用 Rust／Cargo 1.95.0。`cargo test --locked --offline -p openrust-framework --test validation_json_projection --test typed_conditional_rules --test typed_presence_rules -- --nocapture` 的 4 项实际 TCP HTTP 回归全部通过。覆盖正名和 Serde 别名、嵌套与列表值、整值 JSON 的类型比较、Rust 列表中的标量转换、显式 `null` 的存在性与 SQLite 参数往返。GET 用无回退字段的 `prohibited_if` 实测返回 400 和 200。三语教程的根路径和 `/docs/` 检查合计 18 项通过。详细日志见 `target/tmp/rel-v01-wsl/lr03-json-validation/`。
- `cargo fmt --all --check`、差异空白检查及 `cargo clippy --locked --offline -p openrust-framework --lib --test validation_json_projection --test typed_conditional_rules --test typed_presence_rules -- -D warnings` 通过。源码、回归用例、三语页面与对应验收快照逐字节一致。`Cargo.lock` 的 SHA-256 为 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。本批变更文件通过品牌差异检查，仓库基线仍记录 26 个文件中的 44 处发现。
- 应用组合通过编译检查 `cargo check --locked --offline -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation`。
- 验收期间将本项目独占的 WSL 构建镜像从 31 GiB 在线扩至 33 GiB。扩容后镜像剩余 3,010,272 KiB，宿主盘剩余 33,165,572 KiB，高于构建守卫的 31,250,000 KiB 停线阈值。

## LR-03 枚举与新类型的 SQL 绑定

从 `master` 的 `b47ff39fc5ee4336359298cb52a751d1f5c80f61` 接续。固定 Rust 的 `Enum` 使用 Serde 字符串名绑定文本，并通过 Serde 从文本列解码。`Newtype` 转发内部类型的绑定、类型化空值与解码，支持具名单字段和元组单字段。旧版支持动态属性的枚举映射。当前公开派生此前已服务输入验证和路由，SQL 模板的绑定与解码缺口已由消费程序编译复现。 [固定派生](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/database/src/binding.rs) · [固定中立绑定测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/database_neutral.rs)

- 复用现有 `QueryParameter`、`QueryDecode`、`QueryValue` 和编码／解码错误。派生补齐可用的 SQL trait 实现，`Enum` 同时成为 JSON 集合元素。仓库内的派生使用处没有手写同名 SQL trait 实现。应用在同一类型上手写这些 trait 时，升级应选择派生生成或手写其中一种。模型键来源与模型栏位类型运算仍由模型接口批次验收。
- WSL2 Ubuntu 24.04 x86_64 使用 Rust／Cargo 1.95.0。独立 SQLite、MySQL 8.4.13、PostgreSQL 18.7 数据库和独立 PostgreSQL Artisan 命令 `db:neutral-scalars` 的 4 项回归通过。覆盖 Serde 正式存储名、旧别名读取、单字段类型的借用绑定、`FromRow`、类型化 `NULL`、枚举数组以及绑定和解码失败。现有 `typed_choices`、`typed_input_transforms`、`typed_nested_validation` 的 18 项实际消费者回归通过。三语 SQL 示例包含同一验收消费者的 `contact_status`，根路径和 `/docs/` 的 18 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr03-scalar-bindings/`。
- `cargo fmt --all --check`、`git diff --check`、`cargo clippy --locked --offline -p openrust-framework --lib --test database_scalar_derives --test typed_choices --test typed_input_transforms --test typed_nested_validation -- -D warnings` 和 `cargo check --locked --offline -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation` 通过。候选与交付源码逐文件比对一致，`Cargo.lock` SHA-256 为 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。品牌检查在本批文件中无发现，仓库基线仍有 26 个文件的 44 项记录。macOS 本机及 REL-V01 随最终组合复验。

## LR-03 模型 JSON 条件与投影

- 从 `master` 的 `0c23611cffe764ccf3bd6a6f373cf7fcbb29b576` 接续。固定 Rust 的 `Column::path` 以模型表名限定字段，支持嵌套键与数组索引。`json_contains`、`json_has_key`、`json_length` 返回可组合的条件和表达式。旧版提供可复用的方言处理，SQLite 字符串入口仅接受标量。现行类型化入口复用查询条件、绑定、方言和投影，按固定 Rust 契约支持 SQLite 标量数组，并在 PostgreSQL 和 MySQL 中让取反条件匹配缺失路径。已有字符串条件方法沿用各自契约。 [固定模型列](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/column.rs#L493) · [固定方言编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs#L906)
- 首轮真实 MySQL 8.4.13 的 `JSON_UNQUOTE(JSON_EXTRACT(...))` 投影带 `BINARY` 标志，连接仍报告 UTF-8 排序规则。复用 SQLx 的字符串类型兼容判定来识别文本，实测投影得到字符串，真正的二进制值仍按字节读取。HTTP 夹具改用项目内 SQLite 文件，经过独立的 Kernel 启动和 TCP 调用。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP 和 PostgreSQL 独立 Artisan `db:model-json` 的 5 项回归通过。覆盖前缀表、多个路径条件、标量和数组包含、空数组、JSON null 键存在、缺失路径取反、投影别名和排序、方言类型比较与失败条件。SQLite 拒绝对象和嵌套数组候选。三语示例复用 `dark_email_subscribers` 消费者，根路径和 `/docs/` 的 18 项浏览器检查通过。运行证据见 `target/tmp/rel-v01-wsl/lr03-model-json/`。
- Windows 的 `cargo clippy --locked --offline -p openrust-framework --lib --test database_model_json -- -D warnings` 和 `cargo check --locked --offline -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation` 通过。WSL2 的两个变更包 `cargo fmt --check` 通过。任意 SQL 表达式作为 JSON 来源、模型路径更新、类型化加密、macOS 本机及 REL-V01 仍待相应批次核对。
- 既有 `database_query` 的 SQLite、MySQL 和 PostgreSQL 3 项 JSON 谓词回归通过。PostgreSQL 回归覆盖原生和模拟预备两种模式，以及 `json` 和 `jsonb` 两种列类型。类型化加密消费者确认 `openrust::encryption::Encrypted` 缺失，编译诊断见当批的 `encrypted-model-baseline.log`。
- 根工作区 `cargo fmt --all --check` 和 `git diff --check` 通过。Windows 与 WSL2 消费者源码和变更文件逐文件与工作区比对，`Cargo.lock` 保持 SHA-256 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。品牌检查在本批文件中无发现，仓库基线有 26 个文件的 44 项记录。

## LR-03 类型化模型列加密

- 从 `master` 的 `9f6d2b5eb` 接续。固定 Rust 的 `Encrypted<T>` 使用应用密钥，区分实际命中的当前或旧密钥，类型化赋值接受明文，当前密钥下的同值赋值复用已存密文。固定模型宏提供类型化字段装配。当前应用沿用显式 `Column::encrypted_cast` 注册模型转换，复用 `create!`、`Fill`、`update_filled`、SQL 模板和应用加密服务。复核旧版动态 `EncryptedCast`，保留其独立的转换和比较契约。 [固定加密类型](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/crypt/encrypted.rs) · [固定模型测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/models.rs#L2628)
- 模型通过 `Column::read` 显式取得加密列。保存检查类型化列的密文，查询在水合选中字段时报告列名及错误，部分投影沿用现有模型规则。`to_array` 与 JSON 投影省略类型化加密列。`Encrypted` 的调试输出脱敏。已有 `Encrypter` 自定义实现可继续使用原有解密方法，配置旧密钥并接入类型化列时，通过 `decrypt_string_with_key_status` 提供命中状态。
- WSL2 Ubuntu 24.04 x86_64 与 Rust／Cargo 1.95.0 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP 及 PostgreSQL 独立 Artisan `db:rotate-vaults` 的 5 项验收通过。CBC 和 GCM 均验证旧密钥读取、未修改时保留原密文、明确赋值后轮换及当前密钥下同值赋值无 UPDATE。另覆盖 `NULL`、列表与 JSON 派生、密文绑定、缺少加密声明、无效密文和无效 JSON 类型。编译负例确认列拒绝明文比较且包装拒绝隐式序列化。
- 既有 `encryption`、`eloquent_encrypted_casts`、`database_neutral_json` 与 `validation_model_fill` 共 12 项回归通过，覆盖 HTTP、Artisan 与三库。三语文档站点根路径和 `/docs/` 的 18 项浏览器验收通过。Windows Rust 1.95.0 的严格 Clippy 与 `sanctum,webhook-client,webhook-server,content-moderation` 应用组合编译通过。日志见 `target/tmp/rel-v01-wsl/lr03-typed-encryption/` 和同级回归目录。
- `cargo fmt --all --check` 和 `git diff --check` 通过。交付源码与 Windows、WSL2 验收快照逐文件比对一致，`Cargo.lock` SHA-256 保持 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。品牌检查在本批文件中无发现，仓库基线仍有 26 个文件的 44 项记录。
- Socialite 凭据的类型化接入随可选扩展核对。macOS 本机及 REL-V01 仍待组合验收。

## LR-03 模型值与 JSON 路径更新

- 从 `master` 的 `8654e7c32` 接续。固定 Laravel Rust 的模型实例和查询均支持 `update_values`。在改动前以实际 Rust 消费者复现两个入口缺失，编译诊断为 E0599。复核 `origin/v0.x` 后复用当前的更新编译、事务和关系刷新。 [固定模型查询写入](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/model/update.rs) · [固定模型宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/model/src/model.rs) · [固定查询编译](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/database/src/db/builder/compile.rs)
- 公开 `database::Values`、`values!`、查询构建器的 `scalar_subquery`，以及查询构建器、Eloquent 构建器和模型实例的 `update_values`。有序赋值接受绑定值、列运算、原始表达式、标量子查询与 JSON 路径。同一 JSON 字段按赋值顺序提交，SQLite 保留 JSON null 和数组索引，已有 `update_with` 沿用 JSON 补丁语义。公开枚举 `ValueOperand` 新增 `Column`，下游若穷举匹配须补充该分支。
- 模型查询在执行前回调应用后按联结、筛选、排序和分页选取主键，批量成功返回数据库影响行数，空赋值跳过 SQL。实例在同一事务中写入并重载已加载关系，成功后替换属性和原始值，刷新失败会回滚并保留调用方状态。两种入口补齐未显式赋值的更新时间戳，跳过模型更新生命周期。加密列通过类型化模型赋值写入。
- WSL2 Ubuntu 24.04 x86_64、Rust／Cargo 1.95.0。守卫下运行 `cargo test --locked --offline -p openrust-framework --test database_model_write_values --test database_query_writes --test database_model_json --no-run`，随后用隔离数据库运行对应测试二进制。SQLite、MySQL 8.4.13、PostgreSQL 18.7、SQLite TCP HTTP 和 PostgreSQL 独立 Artisan `db:update-model-values` 的 5 项验收通过。覆盖联结和同表子查询的更新范围、仅设置偏移量、回调单次执行、PostgreSQL 两种预备模式、关系刷新、空更新、加密列拒绝明文、失败回滚和外层事务。既有 JSON 查询与写入通过 10 项定向回归。
- Windows Rust 1.95.0 的 `cargo clippy --locked --offline -p openrust-framework --lib --test database_model_write_values -- -D warnings` 和 `cargo check --locked --offline -p openrust --lib --test webhooks_app --features sanctum,webhook-client,webhook-server,content-moderation` 通过。三语教程实际示例通过 VitePress 构建与根路径、`/docs/` 共 18 项浏览器检查。日志见 `target/tmp/rel-v01-wsl/lr03-model-write-values/` 和同级回归目录。
- 交付源码与 Windows、WSL2 快照逐文件核对，`Cargo.lock` SHA-256 保持 `06e7306569f85b3c0d969c34a771c2aa2dcd2e1e21c0f50619dd37c3a6b2d9ba`。全仓格式及差异检查通过。本批改动通过品牌差异检查，仓库基线仍有 26 个文件的 44 项记录。SQL Server、MariaDB 的实际方言复验、macOS 本机和 REL-V01 仍待相应验收。

## 验收

macOS arm64、Rust 1.94.0。候选目录 `/private/tmp/openrust-02-01.mS5Z18` 复用 02-01 独立源码和缓存，仅叠加本批变更。门面导出按本批补丁应用，排除其他模块在同一文件中的工作区修改。

- `cargo +1.94.0 fmt --all --check`、`cargo +1.94.0 test --workspace --locked --offline`、`cargo +1.94.0 clippy --workspace --all-targets --locked --offline -- -D warnings` 通过。333 项通过，0 项忽略。启用 `OPENRUST_REQUIRE_MYSQL=1` 并连接专用 MySQL 8.4.13。
- 实际 SQLite 验证提交、回调失败回滚、3 层保存点回退和丢弃活动事务后的内存库复用。MySQL 验证读写会话分离、写后 sticky、零行更新、强制写读、`KILL CONNECTION` 后读库换连接、锁等待超时重试、真实 1213 嵌套死锁后外层重试，以及事务查询取消后换连接且写入回滚。
- 7 次回环 HTTP 请求验证两应用独立的写库事务、读库与 sticky 作用域。Artisan 子进程 `db:probe` 通过事务读取实际 SQLite，`RUSTUP_TOOLCHAIN=1.94.0 ./artisan inspire` 正常退出。
- 三语数据库正文闭合读写连接、多连接和事务。每种语言 2 个 Rust 示例实际编译执行。`npm run build` 生成三语数据库页面，`node tests/check_browser.mjs` 在 `/` 与 `/docs/` 共 12 项通过，使用本机 Playwright 驱动和 Chromium。工作区 `cargo +1.94.0 tree --workspace --locked --offline` 和 `git diff --check` 通过。

下一批 02-03 接 Query Builder 基础查询，依赖 02-01 参数化 SQL，验收 SQL 生成、绑定及真实 SQLite 和 MySQL。

## 事务生命周期事件

对照固定 Laravel 13.40.0 的 [ManagesTransactions](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/ManagesTransactions.php) 与[事务章节](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/database.md#database-transactions)。旧版已经区分提交前监听失败和提交后监听失败。当前沿用这一区别，通过既有应用事件分发器交付 Laravel 对应的四个类型。

- `TransactionBeginning` 在开始事务或保存点后触发。`TransactionCommitting` 仅在最外层物理提交之前触发。`TransactionCommitted` 在层级下降并执行适用的提交回调后触发。`TransactionRolledBack` 在回滚操作成功后按最终层级发一次。回滚目标等于当前层级时无事件。
- 事件包含应用连接和快照层级。活动事务通过事件上下文借用，最外层结束后使用普通事件上下文。提交前监听失败时，受管事务按原失败路径回滚。提交后监听失败走 `AfterCommit`，避免已提交事务被重试。未确认的驱动取消与租约回收沿用 SQLx 清理路径。
- macOS arm64、Rust 1.94.0、实际 SQLite 与独立 MySQL 8.4.13。数据库 SQL、查询、写入、Schema 和事件回归共 39 项通过，1 个现有 Artisan 夹具按设计由父测试启动。实测两应用事件隔离、嵌套提交、跨层回滚、提交前后监听失败、MySQL 锁等待失败后的回滚与再提交、实际回环 HTTP 和 Artisan 子进程。首次测试后复跑最终源码。工作区严格 Clippy 与本批文件格式检查通过。
- 全工作区测试在 `tests/startup.rs` 的 `stub:publish` 数量断言停止。用本批基线 `3fa4fa148` 单独复验同一测试，也得到实际 32、预期 28。
- 本批三语事务事件示例通过实际 Artisan 在 MySQL 和 SQLite 各运行一次，主程序 `main artisan inspire` 成功退出。VitePress 构建及根路径、子路径下 12 项站点浏览器检查和 6 项事务事件小节检查通过。
- `ConnectionEstablished` 见下方续批。剩余查询事件、连接重连，以及 `beforeStartingTransaction` 和 `afterRollBack` 回调继续按 02-02 验收。02-02 仍在研。

## 连接建立事件

固定 Laravel [DatabaseManager::connection](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/DatabaseManager.php#L94) 在缓存逻辑连接后派发 `ConnectionEstablished`。旧版无同名事件可直接复用，当前复用应用事件分发器与惰性连接池。

- Rust 同步获取惰性句柄。该句柄首次异步使用前向所属应用派发事件，也可通过 `Connection::establish().await` 显式等待。事件先于读写池选择和借用，因此监听器可直接等待同一连接的 SQL。并行首查等待该连接的初始化，连接缓存仍按应用与名称划分。
- 已完成的派发只执行一次。监听器返回的错误交给发起操作，后续操作继续使用已缓存的连接。派发被取消时，后续异步操作重新初始化。连接池替换物理会话沿用现有机制。
- 隔离 SQLite 与 MySQL 8.4.13 实测首次并发查询、监听器同连接初始化、应用隔离、派发错误及取消后的恢复。两套实际 HTTP 应用和 Artisan 子进程实测各自只收到一次。42 项定向回归通过，1 个现有子进程夹具按设计由父测试启动。工作区严格 Clippy 与变更文件格式检查通过。
- 三语文档示例均通过实际 Artisan 分别在 SQLite 和 MySQL 运行。实际 `main artisan inspire` 退出成功。VitePress 构建、12 项站点浏览器组合和 6 项连接事件小节检查通过。全工作区测试的既有 `stub:publish` 断言问题见上批。
- 查询事件与累计耗时见下方续批。02-02 继续处理显式重连及事务前置与回滚回调。

## 查询事件与累计耗时

对照固定 Laravel 的[查询监听](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/database.md#listening-for-query-events)和[累计查询耗时](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/database.md#monitoring-cumulative-query-time)。旧版无同名查询事件或累计回调可直接复用。沿用已有应用事件分发器、绑定参数、读写路由和事务上下文。

- `DB::listen` 与 `Connection::listen` 订阅应用的 `QueryExecuted`。事件记录成功 SQL 的原始文本和绑定、执行耗时、实际读写角色及逻辑连接。事务内回调通过上下文访问当前事务。池化查询先归还借用连接，回调可在单连接池继续查询。SQL 驱动失败时无查询事件和计时增量。
- 使用 Rust `Duration` 和单调时钟；时间覆盖池等待及 SQL 执行，排除连接建立监听与查询监听耗时。流式游标在成功耗尽后派发，计时排除调用方处理行的时间。这是 SQLx 继续向调用方流式交付并释放行流借用所需的时序调整。未耗尽或失败游标没有成功事件。
- `whenQueryingForLongerThan` 在逻辑连接的累计用时超过阈值时调用一次处理器，支持 `totalQueryDuration`、`resetTotalQueryDuration` 和 `allowQueryDurationHandlersToRunAgain`。并发或监听器重入共享该处理器的执行状态。
- Rust 1.94.0、实际 SQLite 与 MySQL 8.4.13。44 项定向回归验证命名绑定、读写池和具名读连接、失败 SQL、流式游标、监听器重入、事务上下文、累计与重置、并发重新启用、真实 HTTP 以及 Artisan 子进程。1 个现有夹具由父测试启动。工作区严格 Clippy、变更文件格式检查通过。
- 三语 Artisan 示例在两种数据库上用实际连接池等待触发 500 毫秒累计阈值。原生 `main artisan inspire` 通过。VitePress 构建、12 项站点浏览器组合和 6 项小节检查通过。
- SQL 渲染与查询日志见下方续批。02-02 仍需显式重连与剩余事务回调验收。

## 查询诊断与日志

对照固定 Laravel 的 [QueryExecuted::toRawSql](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Events/QueryExecuted.php) 与 [Connection 查询日志](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connection.php#L1730)。旧版无对应入口可直接复用。本批复用已验收的命名绑定解析以及当前查询事件。

- `QueryExecuted::toRawSql` 与 `getRawQueryLog` 使用同一个诊断渲染器。普通注释、字符串和引号标识符的占位符保留原样。按 MySQL 与 SQLite 规则处理引号、反斜杠、字节、空值、布尔值及 SQLite 编号绑定。带空字符的文本返回诊断错误，原始绑定和日志条目仍可读取。
- 查询日志默认关闭，按逻辑连接保存。支持经 Connection 或 DB 开启、读取、关闭和清空，关闭后仍可读取已记录条目。成功事件监听完毕后记录当前查询。失败查询不增加条目。诊断渲染保持在应用主动调用的路径，SQL 执行仍使用预处理绑定。
- Rust 1.94.0，实际 SQLite 与 MySQL 8.4.13。46 项定向回归通过，1 个现有子进程夹具由父测试启动。真实数据库对照了原始绑定和诊断结果、SQLite 编号及混合参数、逻辑连接隔离、启停清空与监听顺序。工作区严格 Clippy、变更文件格式检查通过。
- 六次三语示例执行覆盖两种驱动，经实际 Artisan 校验读取和清空。原生 `main artisan inspire` 成功。三语 VitePress 构建、12 项站点浏览器组合与 6 项查询日志小节检查通过。
- 显式重连见下方续批。通用 `pretend`、查询前回调与剩余事务回调待按固定 Laravel 验收。当前迁移的 Schema 预演继续使用独立路径。

## 断开、重连及清除缓存

核对固定 Laravel [DatabaseManager 的连接生命周期](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/DatabaseManager.php#L307)。旧版未找到可直接复用的同名入口。本批复用连接配置解析、读写池构建及既有连接建立事件。

- `disconnect` 退役已缓存连接的当前读写池，保留逻辑连接。`reconnect` 用当前配置刷新池，旧句柄仍共享同一逻辑连接、查询日志及耗时。`purge` 再清除缓存，下一次解析创建新逻辑连接。驱动变化通过 `purge` 重新建立相应的逻辑方言。
- SQLx 按池管理物理会话。等待旧池的查询在实际执行 SQL 前切换到新池。已经借出的会话仍可完成原操作或事务，并在归还后关闭。每次建立替换池时派发一次 `ConnectionEstablished`。
- Rust 1.94.0，实际 SQLite 与 MySQL 8.4.13。SQLite 用两个数据库文件验收重读配置、旧句柄及日志保留、原事务提交和清除缓存。MySQL 通过会话 ID 验证读写池刷新、单连接池等待切换、事务留在原会话、租约归还后服务端会话关闭和事件计数。50 项定向回归通过，含真实 HTTP 的模型绑定回归。1 个现有子进程夹具由父测试启动。工作区严格 Clippy 和变更文件格式检查通过。
- 两种驱动分别通过实际 Artisan 运行三语示例，原生 `main artisan inspire` 成功。VitePress 构建、12 项站点浏览器组合与 6 项重连小节检查通过。
- 事务回调见下方续批。02-02 仍需核对运行中连接丢失的语句重放、`::direct`、通用查询预演和查询前回调。

## 事务开始前及回滚回调

对照固定 Laravel [ManagesTransactions](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/ManagesTransactions.php) 与 [DatabaseTransactionsManager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/DatabaseTransactionsManager.php)。旧版未找到可直接复用的同名入口。当前沿用现有事务和提交回调，保存每层的父子关系。

- `beforeStartingTransaction` 在每次根事务和保存点开始前执行。根事务钩子在借用连接前运行，嵌套钩子可借用当前事务。错误中止本次开始。连接克隆共享注册，门面注册到默认逻辑连接。
- `Transaction::afterRollBack` 的作用域是显式事务句柄。回滚时按保存点父子关系处理，包括已提交到父事务的保存点。根回滚依层级从深至浅执行，已提交的根事务丢弃回滚回调。确认回滚后的回调错误返回 `AfterRollback`。未确认的租约中断继续走驱动清理。
- 真正的 MySQL 死锁确认事务已撤销，退役旧会话后执行该次回滚回调，再按现有策略重试。SQLite 表重建的外层事务在回调前恢复会话设置及归还连接，回调可继续查询单连接池。
- Rust 1.94.0、SQLite 与真实 MySQL 8.4.13 上 53 项定向回归通过。覆盖开始钩子、中止、已提交子保存点、部分回滚、根回滚、回调错误、真实锁等待和死锁重试、SQLite 表重建恢复，以及事件的 HTTP 与 Artisan 回归。1 个现有子进程夹具由父测试启动。工作区严格 Clippy 和变更文件格式检查通过。
- 两种驱动分别通过实际 Artisan 运行三语示例，原生 `main artisan inspire` 成功。VitePress 构建、12 项站点浏览器组合与 6 项事务回调小节检查通过。执行中连接丢失见下方续批。

## 执行中断线与语句重放

对照固定 Laravel [Connection 的断线处理](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connection.php#L1017)。旧版未提供对应的通用语句重放。本批复用现有的结构化断线检测及连接池换代。

- 事务外语句遇到驱动确认的连接丢失时，退役该语句使用的池并重放一次。并发失败共享替换池。成功后只记录一次查询事件和日志。执行写入后丢失响应时，重放可能重复写入。
- 已开始的事务维持原会话和断线错误。最外层 `BEGIN` 支持断线重试，实际驱动注入覆盖已执行语句及活动事务。游标在首行交付前可重放，交付首行后的断线通过流返回。连接建立监听器内的语句沿用单次执行，避免递归刷新。
- Rust 1.94.0。独立 MySQL 8.4.13 在服务器已执行 SQL 时终止会话，验证读写重放、一次上限、并发共享一次刷新、活动事务回滚及游标首行前后。SQLite 和 MySQL 等 55 项定向回归通过，含真实 HTTP 与事件回归。1 个既有子进程夹具由父测试启动。严格 Clippy 与变更文件格式检查通过。
- 真正 Artisan 命令在执行 MySQL 查询期间断线并成功重放，原生 `main artisan inspire` 通过。三语 VitePress 构建、12 项站点浏览器组合及 6 项断线小节检查通过。
- 02-02 继续处理 `::direct`、通用预演和查询前回调。

## 直连别名的写连接回退

对照固定 Laravel [DatabaseManager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/DatabaseManager.php) 与 [ConfiguresPooledConnections](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connectors/Concerns/ConfiguresPooledConnections.php)。旧版数据库模块未找到对应实现。

- MySQL 与 SQLite 的 `name::direct` 读写都落在写端点。连接名保留后缀，查询日志和事件识别 `QueryRole::Direct`。别名沿用独立的逻辑缓存键及现有重连机制。
- Laravel 的独立直连端点限于 PostgreSQL。本批覆盖当前驱动的写端点回退。PostgreSQL 独立端点、连接池配置及自动选用直连的迁移行为随该驱动验收。
- Rust 1.94.0，真实 MySQL 8.4.13 和 SQLite 共 56 项定向回归通过，含真实 HTTP 和事件回归。1 个子进程夹具由父测试启动。工作区严格 Clippy 和变更文件格式检查通过。
- MySQL Artisan 验收让常规读连接进入 `information_schema`，校验别名读写走应用库、日志角色、重连和清除逻辑缓存。原生 `./artisan inspire` 成功。三语 VitePress 构建、12 项浏览器组合和 6 项直连小节检查通过。
- 02-02 仍待通用预演、查询前回调及 PostgreSQL 独立直连。

## 查询执行前回调

对照固定 Laravel [Connection 的 `run` 与 `beforeExecuting`](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connection.php#L806) 和 [DatabaseConnectionTest](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseConnectionTest.php#L661)。旧版数据库代码未发现同名实现。

- `Connection::beforeExecuting` 与 `DB::beforeExecuting` 按注册顺序传入原始 SQL 和绑定值。回调返回错误时停止执行及后续回调。回调在获取普通查询会话与开始计时前执行，游标在首次轮询时执行，驱动内部重放沿用同一次逻辑执行。
- Rust 的异步回调额外接收当前显式事务句柄，事务里的回调可在同一会话读取尚未提交的数据。连接克隆共享已注册的回调。应用容器作用域覆盖回调执行。
- Rust 1.94.0，真实 MySQL 8.4.13 与 SQLite 共 58 项定向回归通过。覆盖原始命名绑定、注册顺序、回调拒绝写入、不写成功日志、游标懒执行、单连接池事务内重入与回滚、MySQL 实际断线后同一查询只调用一次，以及既有 HTTP 和事件回归。1 个子进程夹具由父测试启动。严格 Clippy 与变更文件格式检查通过。
- 三语文档共用的代码示例由实际 Artisan 命令分别在 SQLite 和 MySQL 运行，原生 `main artisan inspire` 通过。三语 VitePress 构建、12 项站点浏览器组合和 6 项回调小节检查通过。
- 02-02 继续处理通用查询预演，PostgreSQL 独立直连随驱动接入验收。

## 通用查询预演

对照固定 Laravel [Connection::pretend、withoutPretending 与 withFreshQueryLog](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connection.php#L682) 及 [DatabaseConnectionTest](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Database/DatabaseConnectionTest.php#L685)。旧版数据库代码未发现可复用的通用预演。既有迁移预演可记录 Schema 语句，本批覆盖通用连接、Facade、查询构建器和显式事务里的 SQL 执行入口。

- 预演收集渲染后的 SQL、原始绑定、读写角色与零执行耗时，保留查询前回调和查询事件。读取返回空结果，语句写入返回成功，影响行数为零，生成 ID 为无值。预演 SQL 不进入实时查询日志。
- Rust 将状态绑定到逻辑连接与当前异步作用域。嵌套预演有独立日志，错误或取消后恢复原状态。显式 `withoutPretending` 允许真实查询写入实时日志，并将同一查询纳入本次预演报告。事务的开始、提交、回滚与需要物理会话的 Schema 操作在实时作用域执行。
- Rust 1.94.0，真实 MySQL 8.4.13 与 SQLite 共 61 项定向回归通过。覆盖同一任务内并发隔离、写入不落库、预演事件、嵌套、错误和取消、原始绑定、游标、事务内预演、不可用 SQLite 数据库预演，以及既有 HTTP、迁移和事件相关回归。1 个子进程夹具由父测试启动。严格 Clippy 和变更文件格式检查通过。
- 两种驱动均通过实际 Artisan 执行三语共用示例并核对更新前后状态和查询事件。原生 `main artisan inspire`、VitePress 构建、12 项站点浏览器组合和 6 项预演小节检查通过。
- 02-02 继续跟踪 PostgreSQL 独立直连及池化路由，随该驱动接入验收。本批保留该单元待闭合状态。

## PostgreSQL 直连端点选择

- 对照固定 Laravel 的 `ConfiguresPooledConnections`、`Connection::hasDirectConnection` 和 `Migrator::resolveConnection`。OpenRust 按具名连接缓存独立的直连池，`::direct` 从连接基础配置合并 PostgreSQL 直连选项，无独立配置时回退到写端点。迁移上下文和账本访问默认选择独立端点，显式角色仍优先。旧版未找到可复用的直连配置。 [Laravel 连接配置](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connectors/Concerns/ConfiguresPooledConnections.php) · [Laravel 迁移连接](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Migrations/Migrator.php)
- 隔离基线 `37ef76c7c`。无网络配置回归验证普通连接保留写端点、迁移默认路由至独立端点、显式角色优先、前缀继承、错误驱动拒绝和默认连接名不变。首轮发现空 `direct` URL 误走基础端点，调整后回退至写端点，最终快照通过。
- 真实 MySQL 8.4.13 的读写路由与断线恢复、`::direct` 回退、独立 Artisan 的迁移账本回归均通过。PostgreSQL 独立端点连通性、`pooled` 的事务池兼容及运行验收仍待发布矩阵。
- Rust 1.94.0 全仓格式、严格 Clippy、`main artisan inspire`、三语站点及 18 项浏览器检查通过。本批临时 MySQL、3.3 GiB Cargo 产物及文档缓存已回收。磁盘可用 63.22 GB（58.88 GiB），周额度剩余 47%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-02-direct-route.Arix2t9P`。

## 真实 PostgreSQL 直连与 PgBouncer 事务池

- 沿用固定 Laravel 的连接角色和迁移选择机制。隔离 PostgreSQL 18.6 配合 PgBouncer 1.26.1 使用 SCRAM、`pool_mode=transaction`、单条后端连接及 `max_prepared_statements=64`。将池端点的同名连接映射到另一物理数据库，24 个并发 HTTP 请求以实际数据库名与整数绑定区分普通查询和显式直连。迁移只在直连数据库写入账本。 [Laravel 直连配置](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connectors/Concerns/ConfiguresPooledConnections.php) · [PgBouncer 语句跟踪](https://www.pgbouncer.org/config.html#max_prepared_statements)
- 验证应用与服务器的搜索路径一致时，池化连接使用预期 Schema，直连可使用独立路径。夹具的 HTTP Web 路由需要有效 `APP_KEY`。SQLx 使用原生预备语句，本次通过 PgBouncer 的具名语句跟踪获得兼容。Laravel 的 PDO 模拟预备策略和未启用语句跟踪的事务池仍待验收。
- 三语连接文档已列出 PgBouncer 配置和迁移直连要求。隔离站点 12 项通用和 6 项连接文档浏览器检查通过。
- 验收脚本、日志和快照保留在 `/private/tmp/openrust-02-05-postgres-types.ZYsFwGbc`。

## PgBouncer 关闭预备语句跟踪

- 对照固定 Laravel v13.40.0 的 `ConfiguresPooledConnections`。PostgreSQL 的 `pooled=true` 或独立 `direct` 配置使池化读写默认模拟预备。直连默认采用原生预备。Rust 允许在连接及各端点用 `emulate_prepares` 显式覆盖。复核旧版 `6d1a81924`，未找到可复用的事务池模拟预备实现。 [固定 Laravel 连接配置](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Connectors/Concerns/ConfiguresPooledConnections.php)
- 模拟模式使用 PostgreSQL 简单查询协议。框架解析命名、位置和原生编号绑定，按类型编码值，避开 SQL 引号和嵌套注释中的占位符。扩展和用户自定义类型按服务器返回的文本读取。框架诊断继续使用原 SQL 和独立绑定，模拟模式关闭 SQLx 对已展开语句的日志。 [PgBouncer 具名语句跟踪](https://www.pgbouncer.org/config.html#max_prepared_statements)
- 真实 PostgreSQL 18.6 和 PgBouncer 1.26.1，事务池、两个后端并轮换，`max_prepared_statements=0`。通过文字、整型、浮点、布尔、NULL、二进制、JSON、自定义枚举、命名绑定、重复编号、流式读取、重复事务及失败回滚后的查询回归。24 个并发实际 HTTP 请求跨两个后端，验证池化和直连各自的数据库及绑定值。独立 Artisan 迁移只写直连账本，`artisan inspire` 通过。
- 框架查询回归、MySQL 8.4.13 表目录与限定 Schema 清库、Rust 1.94.0 全仓格式、严格 Clippy、三语站点及 18 项浏览器检查通过。本批临时容器、隔离产物和临时镜像标签已回收，磁盘空间净增 3.66 GB（3.41 GiB），可用 104.90 GB（97.70 GiB）。提交前周额度剩余 43%，第二窗口无读数。日志保留于 `/private/tmp/openrust-02-02-pgbouncer-untracked.HOsPMhtp`。

## SQL Server 自动回滚保留原始错误

- 固定 Laravel 在最外层回滚前通过 PDO 检查服务器事务状态。Rust TDS 在回滚批次中检查 `XACT_STATE()`，服务器已经撤销的事务直接清理本地句柄，仍可提交的事务按保存点回滚，无法提交的嵌套事务执行整条回滚。确认整条回滚时清空各层状态并运行相关回滚回调。旧版 `v0.x` 未找到对应 TDS 状态处理。 [固定 Laravel 事务](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/ManagesTransactions.php) · [SQL Server XACT_STATE](https://learn.microsoft.com/en-us/sql/t-sql/functions/xact-state-transact-sql)
- SQL Server 2022 Developer 16.0.4325.4 在 Apple Silicon 的 Linux amd64 兼容容器中通过七项 Schema／TDS 和一项迁移事务回归。嵌套事务实测服务器撤销整条事务后保留原始错误，内外层回滚回调各一次，原句柄关闭，连接池可继续承接新事务。普通保存点回滚与外层提交仍通过。另在真实 SQL Server 的 TRY/CATCH 批次由重复主键错误 2627 触发 `XACT_STATE() = -1`，执行框架生成的嵌套回滚 SQL 后回到状态 0，原事务未留下写入。
- 实际 Artisan 与 HTTP 使用无效的限定外键目标复验，保留原始 SQL Server 错误 1767，失败写入未提交、迁移账本无新增。迁移重试、回滚和后续请求通过。MySQL 8.4.13 的事务事件、保存点回调和嵌套死锁重试回归及全仓格式、严格 Clippy、三语站点构建和 18 项浏览器检查通过。
- 原生 Linux x86_64 及 SQL Server 2017 留待发布复验，核心账本维持 62/66。临时数据库和本批产物已回收，复验清理后项目盘可用空间净增 2.27 GB（2.12 GiB），剩余 101.88 GB（94.88 GiB）。提交前周额度剩余 41%，第二窗口无读数。日志和夹具位于 `/private/tmp/openrust-02-02-sqlsrv-rollback.lFm05PkI`。

## 连接接口与 02-02 整单元验收

- 对照固定 Laravel v13.40.0 的 `ConnectionInterface`。旧版 `6d1a81924` 没有同名 trait 可直接复用，本批沿用当前连接、事务、Query Builder、Schema Builder 和驱动绑定。普通 `Connection` 与 `Transaction` 实现同一接口，可通过 `&mut dyn ConnectionInterface` 调用。查询方法沿用 Laravel 命名，显式 `Bindings` 支持位置与命名参数。PHP 连接管理事务层级，Rust 由 `Transaction` 持有物理会话，事务开始、提交、回滚与预演沿用现有具体类型 API。 [固定 Laravel 接口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/ConnectionInterface.php)
- 隔离基线 `49adae04a`，真实 MySQL 8.4.13。通过实际会话 ID 验证 `scalar` 和流式 `cursor` 的读写选择，以及事务里的读取仍走同一写会话。事务内通过 Schema Builder 验证表存在，命名参数插入与带别名的 Query Builder 读取通过，回滚后行数为零。同一三语示例编入实际二进制，HTTP 返回 200，独立 Artisan `db:interface` 退出 0，共用接口分别读取普通连接和事务。数据库 SQL 套件 32 项通过。首轮发现未知驱动回归仍使用已支持的 `sqlsrv`，已改用未知驱动名。
- 按交付计划复核读写隔离、sticky、事务提交／回滚、保存点、重试和取消后的会话恢复。当前 MySQL 回归与既有[事务生命周期](#事务生命周期事件)、[在途断线重放](#执行中断线与语句重放)、[PostgreSQL 直连](#真实-postgresql-直连与-pgbouncer-事务池)、[PgBouncer 无语句跟踪](#pgbouncer-关闭预备语句跟踪)及[SQL Server 自动回滚](#sql-server-自动回滚保留原始错误)相互补足。02-02 核心验收闭合，完整数据库版本与跨平台发布矩阵沿用[数据库方言对账](../database-dialects.md)。
- 根应用 `./artisan inspire`、Rust 1.94.0 全仓格式、严格 Clippy、三语站点和 18 项浏览器检查通过。核心账本更新为 63/66。临时 MySQL 与本批隔离编译和文档产物已回收，项目磁盘可用空间净增 8.65 GB（8.06 GiB），剩余 101.76 GB（94.77 GiB）。提交前周额度剩余 41%，第二窗口无读数。证据目录 `/private/tmp/openrust-02-02-interface.YzO4B68u`。
