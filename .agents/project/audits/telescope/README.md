# Telescope 诊断扩展

## 慢查询阈值与标签 {#telescope-query-slow-threshold}

2026-12-28 从 `d9adaba77` 接续。固定 Telescope 从启动配置读取 `slow`，阈值非空时用同一次比较决定 `slow` 和 `slow` 标签。PHP 8.6.1、Laravel 13.49.0 和 SQLite 的真实 `QueryExecuted` 事件验证整数零、数字文本、前后空白、科学计数法、较高阈值、空值、两种布尔值及普通文本。OpenRust 基线只把数值类型中的零标为慢查询。比较现在复用框架的 PHP 规则，标记和标签共用比较结果。 [固定 QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php#L27-L56)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo test --locked --offline -p openrust-telescope --test provider`，SQLite 48 项通过。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `slow_query_threshold_accepts_the_fixed_configuration_values`。每项配置在应用启动前经独立配置和迁移生效，再由实际 HTTP 内核查询数据库并核对仓储中的标记和标签。库和 Provider 目标严格 Clippy、所涉 Rust 格式及三语正文通过。基线、上游和复验日志位于 `target/tmp/telescope-query-threshold/`。

## 独立诊断域名的请求采集 {#request-domain-policy}

2026-12-28 从 `ad7cd7d94` 接续。固定 Telescope 使用 Laravel 从请求解析的主机名。PHP 对照验证端口、字母大小写、结尾点、其他主机和代理信任。OpenRust 基线直接比较 `Host` 字段，带端口、含大写字母或由可信代理提供的诊断主机仍会写入请求和处理器事件。现在采集开始和结束共用有效主机判断，优先采用内核解析的 URI 主机，普通请求回退到 `Host` 的 authority。比较小写主机名，端口不参与，结尾点仍参与。 [固定 Telescope 域名准入](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Telescope.php#L221-L225)

Windows x64、Rust 1.99.0。测试通过实际 HTTP 内核传入 origin-form 请求，保留真实 `Host` 与可信代理的处理。SQLite Provider 47 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `domain_policy_matches_the_effective_host_before_recording`。三库经 Artisan 迁移，核对七类请求的原响应、诊断记录和处理器事件。Telescope 库和 Provider 目标严格 Clippy、范围格式、三语正文均通过。依赖图核对默认关闭、单开以及与 Pulse 组合启用，锁文件无变化。日志位于 `target/tmp/telescope-domain-filter/`。

## 请求路径的采集范围 {#request-path-policy}

2026-12-28 从 `2378f89cf` 接续。固定 Telescope `39a8ea8ad79915df6c3ac9b4e72659ade808eba3` 在 PHP 8.6.1 中按 Laravel 的 `Request::is` 匹配解码后的应用路径。八项对照覆盖根路径、尾斜杠、百分号编码、加号与空格，以及允许清单的优先级。旧版 OpenRust 经实际 HTTP 复现五项差异。部分应忽略的请求连同处理器事件写入仓储，另有允许规则内的请求未记录。请求开始和结束现在共用相同规则，保留 `/` 根路径，先移除两端斜杠，再对路径进行一次百分号解码。 [固定 Telescope 路径准入](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Telescope.php#L231-L250)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 运行 `cargo test --locked --offline -p openrust-telescope --test provider`，默认 SQLite 46 项通过。MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `path_policy_matches_decoded_application_paths_for_all_request_entries`。三库经 Artisan 迁移，实际 HTTP 返回原响应，仓储核对请求条目和处理器事件各自写入或忽略。Telescope 库和 Provider 目标严格 Clippy、所涉 Rust 格式及三语正文通过。日志位于 `target/tmp/telescope-response-boundary/`。

## HTTP 响应大小上限的布尔配置 {#boolean-response-size-limits}

2026-12-27 对照固定 Telescope 的两个 HTTP Watcher。PHP 8.2.9 实测布尔 `false` 只接受比较值为零的内容，`true` 接受任意长度，`null` 采用默认上限。入站按千字符整除，出站保留小数。SQLite 基线将 `false` 当作缺省值，错误保留了 1,000 个字符的入站正文。共享解析入口现在为两个 Watcher 处理程序化布尔选项，环境数值入口继续使用原有校验。 [固定入站上限](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L211-L216) · [固定出站上限](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ClientRequestWatcher.php#L92-L97)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo test --locked --offline -p openrust-telescope --test provider --test watchers`。SQLite Provider 45 项和 Watchers 34 项通过，隔离 MySQL 8.4.13 与 PostgreSQL 18.7 分别通过 `request_and_client_watchers_honor_boolean_response_limits`。实际 HTTP 内核、回环出站服务和诊断仓储核对 999／1,000 个入站字符、0／1 个出站字符，以及 65,000 个字符下的 `true` 和 `null`。原始日志为 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/telescope-boolean-{limit-php8-reference,confirmed-baseline,fixed-retry}.log`。

Telescope 库及两个测试目标的严格 Clippy 退出 0。Rust 格式和三语正文检查通过。

## 采集开关与面板状态 {#recording-switch-values}

2026-12-27 从 `8ea706bf5` 接续。固定 Telescope 用 PHP 真值读取全局开关，Watcher 选项缺失或为 `null` 时默认开启。SQLite 实际 HTTP 基线把 `RequestWatcher.enabled="0"` 报告为 `enabled`。修改后 Provider、独立 Watcher 注册与面板使用统一判定。全局空值关闭采集，Watcher 选项空值保留默认开启，合法开启项仍正常写入。 [固定启动开关](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Telescope.php#L126-L145) · [固定 Watcher 注册](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/RegistersWatchers.php#L29-L45)

Windows x64、Rust 1.99.0。SQLite 的 Provider 44 项、Watchers 34 项及敏感请求 1 项通过。隔离 MySQL 8.4.13、PostgreSQL 18.7 通过 `recording_switches_agree_with_the_authorized_dashboard` 的九组配置，核对实际 HTTP、面板状态和仓储计数。多应用夹具首次在共享数据库读到前一应用的记录，复跑为每个应用增加独立表和索引前缀，同时隔离 MySQL 外键名称。库和三个测试目标通过严格 Clippy。日志为 `target/tmp/artisan-db-sqlsrv/telescope-recording-switch-{baseline,shared-database,unprefixed-mysql-fk,final}.log`。

## 诊断 URL 中的查询参数脱敏 {#request-uri-query-redaction}

2026-12-27 从 `4104cd7b0` 接续。固定 Telescope 的 RequestWatcher 单独记录完整 URI 和脱敏输入。OpenRust 的 SQLite 实际 HTTP 对照显示，已配置隐藏的字段会在 URI 中以原值入库。诊断 URI、重定向目标及记录的 `Location`、`Referer` 头现在使用请求参数脱敏名单。按字段名遮盖每次出现的值，保留其他查询参数的顺序和编码。省略数组下标时，带下标规则保守遮盖匹配路径的追加项。该规则应用于新诊断记录。 [固定 RequestWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L34-L53)

Windows x64、Rust 1.99.0。隔离 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 通过 `request_diagnostics_hide_configured_query_values_without_changing_http`。实际应用 GET、回环接收端、两个 302 目标和数据库内容覆盖重复字段、编码名、嵌套路径、数组和普通值，确认线上请求与重定向值保留。SQLite 的 Provider 43 项、Watchers 34 项、Storage 9 项和敏感请求 1 项通过。库及四个测试目标通过严格 Clippy，改动范围通过格式、三语正文和品牌检查。日志为 `target/tmp/artisan-db-sqlsrv/telescope-query-redaction-{baseline,final}.log`。

## Schema 会话关闭的查询来源 {#schema-session-close-callers}

2026-12-27 从 `1510a9bea` 接续。固定 Telescope 的 `QueryWatcher` 从 `QueryExecuted` 读取 SQL 和应用调用位置，固定 Laravel Rust 的普通查询在公开入口保存调用位置。SQLite 的真实 HTTP 回归中，原版 `SchemaSession::close` 删除了会话临时表，查询条目缺少 `close()` 的应用行号。临时表创建及其他 Schema SQL 的条目均出现。基线见 `target/tmp/artisan-db-sqlsrv/schema-session-close-callers-baseline.log`。 [固定 Telescope QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php#L18-L47) · [固定 Laravel Rust 查询入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/connection.rs#L280-L289)

显式关闭 Schema 会话时，记录成功执行的临时表清理与外键状态恢复语句。物理连接在查询通知前归还，使监听器可以继续使用同一个连接池。查询事件使用 `close()` 的请求作用域，逐条保存清理发生的位置和实际用时。

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-telescope --test watchers`，默认 SQLite 环境报告 34 项通过。SQLite 和 MySQL 8.4.13 的实际 HTTP 核对临时表创建及关闭行号，框架的 `*_temporary_tables_stay_on_the_leased_session_and_are_cleaned` 各通过一项，验证同名持久表、会话隔离和清理后连接归还。PostgreSQL 18.7 的同一 HTTP 消费者复验其适用的 Schema 查询与约束时机。框架和 Telescope 库、`watchers` 及 `database_schema` 通过严格 Clippy。改动范围格式、三语内容和 Git 差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/schema-session-close-callers-final.log`。

## 集合批次下一层查询的调用位置 {#nested-related-batch-callers}

2026-12-27 从 `130b636e5` 接续。固定 Laravel Rust 的关系批量加载在公开入口保存调用位置，固定 Telescope 的 QueryWatcher 据此标出 SQL 来源。OpenRust 的 `RelatedBatch::related_models` 和 `RelatedBatch::morph_models` 继续加载下一层时，基线的 Telescope 实际存储中应用文件为空。两个入口现在在构造 Future 时保存调用位置，并复用既有查询作用域。 [固定批量关联加载](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/relation.rs#L1106-L1125) · [固定 Telescope QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php#L28-L47)

Windows x64、Rust 1.99.0，经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test eloquent_relationships --test watchers`，分别 9 项与 34 项通过。独占 MySQL 8.4.13 与 PostgreSQL 18.7 各定向通过 `query_watcher_attributes_collection_navigation_to_the_public_entry`。三库核对 11 条实际 HTTP 查询及各自应用行、共享对象去重、重复访问的缓存复用和未知别名拒绝。首次外部夹具命令未正确传入驱动选择，已在父进程设置变量重跑。框架及 Telescope 相关严格 Clippy、范围格式及三语正文检查通过。日志 `target/tmp/artisan-db-sqlsrv/telescope-nested-batch-{baseline,regressions,mysql,pgsql}.log`。

## 多态类型发现查询的调用位置 {#morph-discovery-callers}

2026-12-27 从 `bc4cef1de` 接续。固定 Laravel PHP 的通配多态关系在拼接筛选前读取表中实际使用的类型，固定 Telescope 从调用链中读取 SQL 的应用位置。OpenRust 的通配多态筛选和具名关系路径通过内部异步查询发现类型。SQLite 旧版经实际 HTTP 复现 SQL 条目的文件为空。现在十个公开入口在构造 Future 时捕获调用位置，由现有查询作用域传给类型发现 SQL。 [固定通配多态关系](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Concerns/QueriesRelationships.php#L239-L249) · [固定 Telescope QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php#L28-L47)

Windows x64、Rust 1.99.0 的 SQLite Watchers 34 项通过。独占 MySQL 8.4.13 和 PostgreSQL 18.7 使用同一测试程序运行 `query_watcher_attributes_polymorphic_type_discovery_to_the_public_entry`，均核对实际 HTTP 与仓储的 11 条发现 SQL 以及对应的文件和调用行。覆盖存在、缺失、计数、关联列筛选、预加载、两个 Future 反序等待和未知别名拒绝。框架关系套件、框架与 Telescope 相关目标的严格 Clippy、修改文件格式、三语正文和差异检查通过。日志见 `target/tmp/artisan-db-sqlsrv/morph-discovery-callers-baseline.log` 和 `morph-absence-{watchers-mysql,watchers-pgsql,and-telemetry-default,and-telemetry-clippy}.log`。PostgreSQL 方言缺口单独登记。 [缺失筛选](../02-04/README.md#postgres-named-morph-absence)

## 查询构建器直接写入的调用位置 {#direct-query-write-callers}

2026-12-27 从 `1ae0d3531` 接续。固定 Laravel Rust 在查询构建器的公开入口开始执行插入、子查询插入、冲突更新及主键回读。OpenRust 曾在部分直接写入入口执行成功，但 Telescope 仓储的应用文件为空。现复用已有查询作用域，从公开入口记录生成主键、子查询插入与忽略冲突、返回列插入、显式赋值、批量增减、冲突更新和 `UPDATE FROM` 的调用位置。 [固定 Laravel Rust 写入入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs#L695-L862)

Windows x64、Rust 1.99.0 经实际 HTTP 和诊断仓储核对 SQLite 九条、MySQL 8.4.13 八条、PostgreSQL 18.7 十条 SQL 的应用文件与调用行，覆盖主键读回、最终字段值、重复子查询插入和不支持的写入。SQLite、PostgreSQL 实测返回列插入，PostgreSQL 实测带关联来源的 `UPDATE FROM`。SQLite Watchers 套件 33 项通过，框架 `database_query_writes` 默认回归报告 31 项，依赖实库的验证以对应隔离夹具为准。框架和 Telescope 库及所涉测试目标通过严格 Clippy、修改文件格式和三语正文检查。日志前缀为 `target/tmp/artisan-db-sqlsrv/telescope-direct-query-write-`。

## 复合查询分支的调用位置 {#compound-query-callers}

2026-12-27 从 `06533f08b` 接续。固定 Laravel PHP 的 `existsOr`、`doesntExistOr` 仅在存在性条件不成立时执行回调。`updateOrInsert` 先查询记录存在性，再调用赋值回调并选择写入路径。OpenRust 旧版实际 HTTP 应用返回预期结果，但部分查询记录的应用文件为空。现由这两组公开入口保存调用位置，回调内部查询继续优先使用自身的应用来源。 [固定 Laravel 查询条件](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4039-L4058) · [固定 Laravel 更新或插入](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4414-L4445)

Windows x64、Rust 1.99.0 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证十条 SQL 及八行应用调用位置。实际 HTTP 核对两种存在性条件的满足及回调路径、回调自身查询行、更新与插入分支及最终数据。SQLite 的 Watchers 套件 32 项通过，框架 `query_parity` 的存在性回调及 `database_query_writes` 的高级写入定向用例通过。框架和 Telescope 库及所涉测试目标通过严格 Clippy、修改文件格式和三语正文检查。日志前缀为 `target/tmp/artisan-db-sqlsrv/telescope-compound-query-`。

## 集合关联浏览与预加载的调用位置 {#collection-navigation-callers}

2026-12-27 从 `ac9ad11c1` 接续。固定 Laravel PHP 的集合 `fresh` 重新读取当前模型并加载指定关系。OpenRust 另提供借用式的普通与多态关联浏览，以及构建器的显式预加载。旧版 SQLite 通过 HTTP 返回正确的模型及关联，但 Telescope 仓储的应用文件为空。各公开入口现将创建 Future 的应用位置传给已有查询作用域。 [固定 Laravel 集合重读](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Collection.php#L420-L438)

Windows x64、Rust 1.99.0 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 上经实际 HTTP 和诊断仓储核对八条 SQL 及同一应用文件的七个调用行。覆盖根模型和关联模型的普通与多态浏览、已加载关系的缓存复用、下标越界、未知别名、集合重读与显式预加载。SQLite 的 Watchers 套件 31 项通过，框架 `eloquent_relationships` 的八项回归通过。框架和 Telescope 库及所涉测试目标通过严格 Clippy、修改文件格式和三语正文检查。日志前缀为 `target/tmp/artisan-db-sqlsrv/telescope-collection-navigation-`。

## Eloquent 单值读取的调用位置 {#model-value-callers}

2026-12-27 从 `0dcf68bb1` 接续。固定 Laravel Rust 的模型单值入口经过同一查询构建器。Laravel PHP 的 `value`、`soleValue`、`valueOrFail` 另明确首条、唯一和缺失语义。OpenRust 的旧 SQLite 基线通过 HTTP 返回原有值和错误，但查询记录的应用文件为空。动态及声明式 Eloquent 单值入口现复用已有查询调用位置作用域，在创建 Future 时登记应用位置。 [固定 Laravel Rust 查询](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/query.rs#L429-L455) · [固定 Laravel PHP 查询](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L811-L855)

Windows x64、Rust 1.99.0 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的 HTTP 消费者检查六份实际 SQL 记录。覆盖普通值、SQL NULL、无记录、多个匹配、声明式列和两份 Future 以相反顺序等待。SQLite 的 Watchers 套件共 30 项通过，框架 `eloquent_key_values` 的六项回归亦通过，其中包含与固定 Laravel PHP 的 181 个已录制样例对照。框架和 Telescope 库及相关测试目标通过严格 Clippy、修改文件格式和三语正文检查。隔离构建和实测经 `artisan-db-sqlsrv` 守卫运行，日志前缀为 `target/tmp/artisan-db-sqlsrv/pennant-store-telescope-value-`，旧版日志为 `telescope-model-values-baseline.log`。

## 模型工厂延迟写入的调用位置 {#factory-lazy-callers}

2026-12-27 从 `d0a4dffdb` 接续。固定 Laravel Factory 的 `lazy` 只创建回调，调用回调时才创建模型。OpenRust 保留可重复调用的异步回调，并在等待返回的 Future 时解析连接和执行写入。SQLite HTTP 基线可正确完成延迟写入，诊断仓储中的文件却为空。现由 `lazy` 或 `lazy_with_parent` 保存回调的应用创建位置，回调返回的 Future 在执行时把该位置交给查询作用域。 [固定 Laravel Factory](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Factories/Factory.php#L365-L374)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test eloquent_factories --test watchers`。Watchers 套件报告 29 项，工厂套件报告 4 项，数据库条件用例按夹具执行。独立 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `query_watcher_attributes_factory_lazy_writes_to_the_callback_definition`，MySQL 另复验实际关联工厂。三库从 HTTP 和仓储核对四处回调创建位置、七条插入 SQL、同一回调重复调用及丢弃未等待 Future 后零写入。框架、Telescope 库及两个测试目标严格 Clippy、修改文件的格式和三语正文检查通过。

## 模型工厂父模型与状态创建的调用位置 {#factory-state-callers}

2026-12-27 从 `600630fdb` 接续。固定 Laravel Rust 的工厂状态复用公开创建构建器，Laravel PHP 另支持传入父模型和静默创建。OpenRust 的这些直接创建入口与批量工厂的部分转发入口，执行 SQL 时只保留了框架内部位置，SQLite HTTP 基线复现诊断文件为空。现在公开入口把调用位置传给现有查询作用域。父模型、最终属性转换、静默事件和默认连接解析继续沿用相同的作用域和执行顺序。 [固定 Laravel Rust 工厂创建](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/factory.rs#L264-L327) · [固定 Laravel Factory](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Factories/Factory.php#L299-L336)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test eloquent_factories --test watchers`。Watchers 套件报告 28 项，工厂套件报告 4 项，另使用独立 MySQL 8.4.13 和 PostgreSQL 18.7 各运行 `query_watcher_attributes_factory_states_to_the_public_entry`，MySQL 也复验关联工厂。三库通过实际 HTTP 核对父模型身份、最终状态覆盖、单条和批量静默创建，以及在八个调用位置写入的 12 条 SQL。框架、Telescope 库及两个测试目标严格 Clippy、修改文件的格式和三语正文检查通过。

## 模型工厂单条与批量创建的调用位置 {#factory-create-callers}

2026-12-27 从 `ecbc0bc40` 接续。固定 Laravel Rust 的批量 `create` 在公开入口构造创建操作，Laravel PHP 的工厂沿用同一创建路径支持单条、批量和静默创建。OpenRust 已为创建构建器保留调用位置，SQLite HTTP 基线复现工厂的直接创建入口在诊断仓储中写入空文件。`create_on`、`create_one`、`create_many`、最终状态和静默变体现在沿公开入口把位置传给查询作用域。批次默认数量依旧在等待时消耗，静默变体沿用模型事件作用域。 [固定 Laravel Rust 批量创建](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/factory.rs#L316-L327) · [固定 Laravel 工厂创建](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Factories/Factory.php#L247-L297)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test eloquent_factories --test watchers`。Watchers 套件报告 27 项，工厂套件报告 4 项，数据库条件用例按夹具执行。独立 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `query_watcher_attributes_factory_creates_to_the_public_entry`，MySQL 验证关联工厂的实际数据库路径。三库从实际 HTTP 回读 11 行，核对覆盖属性、最终状态以及八个源码位置的 11 条插入 SQL。先创建显式连接的静默 Future，再先等待另一个 Future，得到两条和一条写入，确认批次默认数量在等待时消耗。框架、Telescope 库和两个测试目标的严格 Clippy、修改文件的格式及三语正文检查通过。

## 模型工厂直接插入的调用位置 {#factory-insert-callers}

2026-12-27 从 `93d1d8043` 接续。固定 Laravel Rust 的 `count(n).insert()` 在创建 Future 时保存调用位置。OpenRust 此入口已采集位置，额外的单条写入、显式连接和带父模型写入入口在内部执行 SQL 时缺少应用调用点，SQLite HTTP 基线复现仓储中的诊断文件为空。补齐这些入口后，生成属性、解析连接、关联上下文及执行 SQL 仍按原流程在等待时完成。 [固定 Laravel Rust 工厂插入](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/factory.rs#L335-L373) · [固定 Laravel Factory](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Factories/Factory.php#L453-L471)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test eloquent_factories --test watchers`。SQLite 的 Watchers 套件报告 26 项，工厂套件报告 4 项，数据库专用用例另按夹具运行。独立 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `query_watcher_attributes_factory_inserts_to_the_public_entry`，MySQL 另在 `REQUIRE_ELOQUENT_MYSQL=1` 下通过关联工厂回归。实际 HTTP 回读 12 行数据，核对默认与显式连接、父模型状态及空批次，并在仓储验证八条插入 SQL 的应用文件、对应行号和条数。框架、Telescope 库和两个测试目标的严格 Clippy、修改文件的格式及三语正文检查通过。

## 连接诊断查询的调用位置 {#connection-diagnostic-callers}

2026-12-27 从 `874de5840` 接续。固定 Laravel Rust 的 `server_version()` 每次读取写库，Laravel PHP 的 `db:monitor` 从连接查询会话数。OpenRust 的两个连接诊断入口经过内部写库查询，SQLite 的 HTTP 回归复现实际版本 SQL 的诊断文件为空。现在两个入口在构造 Future 时采集调用位置，经现有查询作用域传递。保留每次读取写库的行为和 SQLite 无会话统计的结果。 [固定 Laravel Rust 版本查询](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/connection.rs#L290-L305) · [固定 Laravel 连接监控](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Console/MonitorCommand.php#L74-L88) · [固定 QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php#L28-L47)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test database_monitor --test watchers`。SQLite 套件报告 Watchers 25 项及 `db:monitor` 错误路径通过，驱动专用用例按各自环境执行。独立 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `query_watcher_attributes_connection_diagnostics_to_the_public_entry` 和显式执行的 `server_connections_emit_one_alert_for_duplicate_targets`。三库从实际 HTTP 请求核对版本 SQL 的文件、行号及条数。有服务端会话统计的两库另核对并发会话计数 SQL 的独立调用行，以及 Artisan 正常计数、重复目标只发出一次告警。修改文件的格式、两库与测试目标的严格 Clippy 及三语正文检查通过。MariaDB 和 SQL Server 归对应数据库矩阵。

## 邮件观察器的空地址和无 ID 回执 {#mail-addresses-and-receipts}

2026-12-27 从 `cd5848d26` 接续。固定 Telescope 把邮件地址列表映射为电子邮件地址到名称的关联数组。Symfony 提供空地址列表时，诊断 JSON 为 `[]`。OpenRust 的 HTTP 邮件消费者复现 `replyTo` 被写成 `{}`。观察器现在对所有空地址字段输出 `[]`，有地址时保留电子邮件地址到名称的映射。 [固定 MailWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/MailWatcher.php#L27-L45) · [固定 Symfony 地址列表](https://github.com/symfony/mime/blob/v7.4.0/Email.php#L121-L218)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-telescope --test provider`，SQLite 通过 42 项。`native_mail_records_empty_address_lists_and_no_id_receipts` 在独立 MySQL 8.4.13 和 PostgreSQL 18.7 也通过。HTTP 消费者分别调用按值模块接口和借用式门面，核对 `SentMessage` 与 `DeliveredMessage` 的无 ID 回执、独立投递 ID、应用邮件头和仓储中的完整 MIME。诊断保留实际发件人和收件人，空 Reply-To、抄送和密送各为 `[]`。既有即时和排队邮件的预览、下载与标签回归随套件通过。Telescope 库及 Provider 测试目标严格 Clippy、修改文件的格式和三语正文检查通过。

## 入站响应上限的环境配置 {#request-response-limit-environment}

2026-12-27 从 `a15251284` 接续。固定 Telescope 配置将 `TELESCOPE_RESPONSE_SIZE_LIMIT` 传给入站 RequestWatcher，缓冲响应仍按每千字符整除后与上限比较。OpenRust 已支持程序化配置小数，但从环境传入 `1.5` 会在应用创建时触发 `ConfigurationFailed`。配置加载现接受有限非负数，保留默认值 `64`、整数类型及无效值的诊断。环境变量只设置入站观察器，出站 ClientRequestWatcher 继续使用自己的配置。 [固定 Telescope 配置](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/config/telescope.php#L183-L188) · [固定 RequestWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L205-L215)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-telescope --test provider`，SQLite 通过 41 项。`request_watcher_reads_fractional_response_limit_from_application_environment` 在独立 MySQL 8.4.13 和 PostgreSQL 18.7 也通过。两条实际 HTTP 路由均完整返回原正文，仓储保留 1,999 个字符的诊断正文并清除 2,000 个字符的诊断正文。配置回归另外核对默认值、整数、科学计数法、负值与无效值。Telescope 库和 Provider 测试目标的严格 Clippy、修改文件的格式及三语正文检查通过。Cargo 依赖图核对默认关闭、单独启用及与 Pulse 组合启用。

## 集合关联批次的 SQL 调用位置 {#collection-relationship-batch-callers}

2026-12-27 从 `26a5c9729` 的源码接续。固定 Laravel Rust 的模型列表从公开加载入口将位置交给异步关系加载器。OpenRust 的 `Collection::related_models` 和 `Collection::morph_models` 由内部加载方法报告位置，两个入口在 SQLite HTTP 回归的查询条目中均复现 `file` 为空。现在由集合入口捕获调用位置并传入现有查询作用域。实际加载和缓存仍由原关系方法负责。 [固定 Laravel Rust 关系加载](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/relation.rs#L1106-L1125) · [固定 Telescope QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php)

Windows x64、Rust 1.99.0 经守卫 `artisan-db-sqlsrv`，使用 `cargo +1.99.0 test --locked --offline -p openrust-telescope --features tokio/test-util --test watchers`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过两个 HTTP 用例，仓储分别记录普通批次的一条查询和多态批次的两条查询，三条查询均保留对应的应用文件和行号。再次打开已加载批次不增加查询。`watchers` 报告 24 项通过，框架 `eloquent_relationships` 报告 8 项通过。Cargo 依赖图确认默认应用关闭 Telescope，单开及与 Pulse 同开均接入。两个包的库及相关测试目标严格 Clippy、全仓格式和三语正文检查通过。

## 类型化中间表写入的调用行 {#typed-join-write-callers}

2026-12-26 从 `a445a5129` 接续。固定 Laravel Rust 的多对多 `sync` 和 `toggle` 从公开入口保留调用位置，固定 Telescope 从调用链筛选 SQL 来源。OpenRust 的 `JoinRelation::sync` 和 `JoinRelation::toggle` 先经过未捕获位置的异步包装，观察器只收到框架内部调用位置。现在使用现有查询调用位置作用域，保留外层应用调用行。[固定 Laravel Rust 多对多写入](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/many_to_many.rs#L269-L334) · [固定 Telescope QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php)

Windows x64、Rust 1.99.0 的旧实现通过实际 HTTP 和 SQLite 仓储复现 SQL 条目的文件字段为 `null`。修复后经守卫 `artisan-db-sqlsrv` 运行 `cargo +1.99.0 test --locked --offline -p openrust-telescope --test watchers`，报告 24 项通过。回归核对普通与类型化中间表的查询和写入数量、应用文件和精确行号，并从关联读取新写入的列值。

同一测试二进制在隔离 MySQL 8.4.13 和 PostgreSQL 18.7 上分别运行 `query_watcher_attributes_pivot_writes_to_the_public_entry`，各通过 1 项。针对框架库、Telescope 库及 `watchers` 的严格 Clippy、全仓 878 个 Cargo 目标格式及三语正文检查通过。

## 空参数的正文回退与重试 {#client-request-original-parameters}

2026-12-26 从 `02bcaa58d` 接续。固定 Laravel 请求使用非空的原始参数，原始参数为空时按当前请求的媒体类型解码缓冲正文。固定 Telescope 的 `ClientRequestWatcher` 对非 multipart 请求调用 `Request::data()`。OpenRust 之前把空 JSON 对象和空表单当作可用的原始数据，并在每次重试中重新提取结构化 JSON。现于执行入口捕获一次原始参数，发送事件和响应事件在参数为空时按请求中间件交给传输层的 JSON 或表单解码。连接失败仍沿用实际请求的缓冲正文。真实录制器仍可读取线上请求。 [固定 Request](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Client/Request.php) · [固定 PendingRequest](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Client/PendingRequest.php) · [固定 ClientRequestWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ClientRequestWatcher.php)

Windows x64、Rust 1.99.0 的回环 HTTP 服务核对真实线上媒体类型和正文，Telescope Provider 用例读取实际入库的出站条目。修复前复现空 JSON、空表单和表单切换 JSON 时无诊断数据，以及重试误用替换后的参数。用例同时验证嵌套顺序数字键、字段遮盖、整段载荷遮盖、纯文本和非空原始载荷，重试服务端实际返回 422 和 200。

构建守卫 `artisan-db-sqlsrv` 在隔离源码运行 `cargo +1.99.0 test --locked --offline -p openrust-framework -p openrust-telescope --test provider`，SQLite 39 项通过。隔离 MySQL 8.4.13 与 PostgreSQL 18.7 各通过 `client_rewrites_fall_back_to_buffered_input_and_retries_keep_original_parameters`。同一功能组合的 `--test http_client` 通过 43 项，标记忽略的全局追踪夹具由父测试实际启动。Windows 首次全套遇到文件上传夹具偶发连接重置。夹具现在先读取并断言线上 PDF 正文及媒体类型，再发出 307，继续检查跳转目标未收到请求。框架和 Telescope 库与两套测试目标的严格 Clippy 及三语内容检查通过。

原生 Windows 的 `cargo fmt --all --check` 遇到命令行长度限制。守卫内从锁定的 Cargo metadata 读取工作区目标，按 edition 分组分批执行 `rustfmt +1.99.0 --check`，878 个目标全部通过。全仓严格 Clippy 和发布候选按当前顺序集中验收。

## 路由关联绑定与身份查询来源 {#relationship-binding-and-identity-callers}

2026-12-26 从 `5de55ea30` 接续。固定 Laravel Rust 的路由支持作用域绑定，固定 Telescope 从查询调用链选择来源。OpenRust 的 `HasMany::resolve_route_binding` 和 `HasOne`、`MorphOne`、`HasOneThrough` 的身份判断此前经过未捕获调用位置的异步入口，仓储中的关系查询来源为空。现复用查询位置栈捕获这些公开调用，保留已有关系筛选、绑定和无 SQL 快路径。[固定路由](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/routing.md) · [固定 QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php)

Windows x64、Rust 1.99.0 通过真实 HTTP 路由和 Telescope 仓储核对绑定、聚合身份匹配、多态类型隔离、中间表归属与精确文件行号。修复前两个新增消费者均复现空来源。修复后 `cargo +1.99.0 test --locked --offline -p openrust-telescope --test watchers` 报告 24 项通过，驱动专属 DDL 分支仍按原条件运行。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 `query_watcher_attributes_relationship` 的五项。三语内容及差异空白检查通过。

## 2026-12-17 模型刷新来源与同步队列

`43b35127a` 修复模型和集合刷新时 SQL 来源为空的问题。macOS 通过构建守卫运行 `cargo test --locked -p openrust-telescope --test watchers query_watcher_attributes_pagination`，SQLite 文件、MySQL 8.4.13、PostgreSQL 18.7 均通过。后两库用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 设置 `TELESCOPE_TEST_DRIVER=mysql` 或 `pgsql` 并要求对应数据库。HTTP 入口核对 `fresh`、`fresh_with_paths`、`refresh`、`refresh_for_update` 的主表和关联 SQL 文件、行号与条数。默认 Watchers 套件报告 22 项通过，其中三项专属 DDL 路径按环境条件返回。

`44c300afa` 在同步驱动上降低 `ProcessPendingUpdates` 嵌套派发的栈占用。原默认线程栈在缺失条目重试时溢出并中止进程。修复后 `cargo test --locked -p openrust-telescope --test provider` 默认 37 项通过，含已存在条目更新和缺失条目重试。工作区格式和严格 Clippy 通过。

2026-11-21：O03 原生诊断链路已实现并完成下列定向验收。该结果不代表完整 Vue 面板、所有上游公开 Watcher 类或最终全扩展组合已经等价；尚存差异列于末节。保留共享工作区其他扩展及核心改动，本轮未暂存、提交或推送。

## 固定来源与复用

- 官方 Laravel Telescope 固定提交 `39a8ea8ad79915df6c3ac9b4e72659ade808eba3`，源码位于项目 `tmp/openrust-ecosystem-20261121/upstream/laravel-telescope`。核对 Entry、Repository、18类Watcher、配置、迁移、路由、安装器、命令与输出格式，保留MIT许可证。
- 本轮再次请求官方GitHub网页与raw入口，web工具没有返回可读正文；使用已取得的固定官方源码归档核对，不宣称核实实时热门榜或Star排名。缓存问题另通过官方raw入口取得 Laravel Framework 固定提交 `1449bf241017087fbd38c118ecaabef3f6797fdc` 的 `Illuminate/Cache/DatabaseStore.php`，确认 `forever` 使用315360000秒。
- `v0.x` 固定参考 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 无独立Telescope包。内部复用当前数据库Query Builder／迁移、应用作用域、原生defer、日志观察、事件分发、队列／Worker、缓存、Redis、HTTP路由／会话／防伪与SourceInstallation；未另造观测总线、任务执行器、RESP解析器或通用安装框架。

## 已实现与语言适配

- 18种EntryType、UUIDv7、主机名、标签、已解析认证身份快照、异常family与occurrences、对象／数组content、公开存储契约及自定义仓储覆盖。三张原生迁移表；UUID前缀查找、序号游标、tag／batch／family过滤、监控、合并更新、异常合并、prune与clear。
- 原生HTTP／Artisan／Worker执行作用域隔离；共享回调配置，defer刷新；filters／batch filters／tags／暂停恢复／监控标签／脱敏。抑制守卫支持取消恢复；不使用进程全局当前用户。硬终止不保证刷新。
- RequestReceived在中间件前加载记录状态；RequestHandled记录真实元数据、耗时和已解码输入，绝不读取未消费正文。请求／响应参数支持点路径脱敏。
- LogManager只观察实际格式化后的消息；异常使用原生错误快照，未知Rust源码位置保持null并使用独立family，不伪造堆栈。
- JobQueueing在实际入队前、唯一锁准入后触发；批次bulk同样触发。整个Worker attempt隔离于queue:work命令，处理前与终态事件共享作用域。已有Horizon投递后事件保留。缺失EntryUpdate通过原生队列处理，最多重试三次。
- 原生邮件记录真实收件地址、原始mailable、排队标识、HTML／文本与MIME；同步／排队通知保留实际通知类型、notifiable及响应。通知复用PreparedMail时显式传入queued状态。
- Eloquent在原生typed监听后发出真实模型生命周期快照，保留事务上下文、取消及事件抑制；hydration按模型累计。应用事件通过显式 `Event::properties()` 提供可序列化诊断；不反射任意Rust字段。
- 调度使用after-hooks结束位置的ScheduledTaskCompleted，避免后台启动误计完成；保留命令、表达式、实际时区和非append输出。回调失败但after-hooks执行时仍记录，schedule:run原生退出码保持0。
- 视图复用Factory composer，记录名称、文件路径与数据键；不持有Factory强引用形成循环。Gate记录实际结果与可表示参数。Redis通过原生redis::Cmd迭代参数，在成功命令后记录耗时和连接，无启动联网副作用。
- `support::dump`仅格式化一次并在原生事件被捕获时抑制标准输出；页面启用4秒缓存开关或always配置。IncomingDumpEntry关联首个Request／Job／Command入口。同步dbg／println／LazyCollection dump不被拦截。
- 授权Web API、Nonce CSP诊断面板、自定义path／domain、会话防伪、监控标签及暂停／恢复；页面用textContent呈现不可信存储内容。邮件预览使用上游sandbox策略，下载固定MIME类型并以解析后UUID构造文件名。`Sec-Fetch-Site: same-origin`按框架默认防伪机制允许；缺可信metadata及token的写请求拒绝419。
- 八条Artisan命令。list按类型列出关键字段；show支持latest、前缀、batch类型筛选、JSON与Unicode安全截断；`--full`实际取消内容截断。安装器复用单源码锁登记编译型配置／Provider，重复执行保留定制。

## 验收环境与证据

所有Cargo使用Rust1.94.0，原生增量与并发。独占快照 `tmp/openrust-extensions-20261121/source`、target `tmp/openrust-extensions-20261121/target`、TMPDIR `tmp/openrust-extensions-20261121/runtime`。不在活跃工作树编译，不在构建中同步快照。

| 实际验证 | 结果／证据（相对项目tmp/openrust-extensions-20261121） |
|---|---|
| 包默认测试 | `telescope-current-tests.log`：custom_storage1、entries3、installation1、provider15、storage6，共26项通过；Redis1明确ignored，单独实机运行 |
| PostgreSQL18.7 | `telescope-postgres.log`：storage6通过；`telescope-worker-pgsql.log`：原生HTTP派送→database Worker→批次完成／失败／日志与作用域通过 |
| MySQL8.4.13 | `telescope-mysql.log`：storage6通过；`telescope-worker-mysql.log`：同一原生Worker行为通过 |
| Redis8.10.3 | `telescope-redis.log`：隔离Redis8原生命令参数／连接／耗时1项、Redis缓存生命周期1项通过；复用Horizon Redis夹具，不复制造轮子 |
| database缓存三库 | `telescope-cache-pgsql.log`、`telescope-cache-mysql.log`、`telescope-cache-sqlite.log`：永久值、读写、暂停恢复、过期、删除及两owner互斥锁均通过；file同一函数在默认包测试通过 |
| 核心回归 | `telescope-core-regression.log`：console_observation1、eloquent_events2、events8、http_observation4、mail_notifications31、queue_worker6、scheduling17；子进程夹具单独运行1。数据库／外部服务条件缺失导致的提前返回不计为该服务验收；外部数据库采用上面的REQUIRE隔离夹具结果 |
| 真实源码安装 | `telescope-install.log`：原生root binary安装、模块与Provider只登记一次、重复安装／发布保留定制通过 |
| 原生HTTP／Chrome | `telescope-browser.log`：桌面1440×900、手机375×812授权、CSRF、XSS、详情、监控／暂停恢复、布局通过；自定义路径／域名、disabled不写入通过，子进程已收尾 |
| 根应用配置与骨架 | `telescope-root-tests.log`：默认骨架2项＋配置发布／覆盖保留／无效环境不穿透缓存1项通过 |
| 已认证身份与出站HTTP | 包provider实际验证已解析身份无二次认证、无密码与跨请求泄漏；真实本地TCP HTTP验证JSON／form与query合并、双向脱敏、网络耗时及原生SELECT诊断；三库分别见`telescope-client-pgsql.log`、`telescope-client-mysql.log`与默认包日志 |
| 严格lint／Rustdoc | `telescope-clippy.log`：framework＋telescope全部targets通过；`telescope-workspace-clippy.log`：全workspace全部targets、`-D warnings`通过，修正Pulse测试未检查读取量的一行lint；`telescope-rustdoc.log`：Telescope `RUSTDOCFLAGS=-D warnings --no-deps`通过；第三方patch依赖既有警告不冒充本包警告 |
| 三语文档 | `telescope-docs-content.log`及`--prefix docs run build`通过；`telescope-docs-browser.log`12组通用，`telescope-docs-scope.log`6组全导航通过，支持状态页数量由英文正文声明计算，三语一致（当前20篇，含并行Pulse正文） |

常用复现入口：

```sh
cargo +1.94.0 test --locked --offline --manifest-path tmp/openrust-extensions-20261121/source/Cargo.toml -p openrust-telescope --tests
TELESCOPE_TEST_DRIVER=pgsql python3 -B tests/postgres_acceptance.py -- <storage-test-binary> --nocapture
TELESCOPE_TEST_DRIVER=mysql python3 -B tests/mysql_acceptance.py -- <storage-test-binary> --nocapture
python3 -B vendor/openrust-telescope/tests/install_acceptance.py <root-binary>
python3 -B vendor/openrust-telescope/tests/http_acceptance.py <telescope-acceptance-binary>
```

运行前设置上述项目内TMPDIR、独占CARGO_TARGET_DIR；HTTP夹具设置已安装的DOCS_PLAYWRIGHT_MODULE和DOCS_BROWSER_PATH。Provider的三库函数每次用新夹具数据库精确筛选，不让多TestApp争用固定表。Redis明确要求TELESCOPE_TEST_REDIS_URL，调用ignored函数时必须通过隔离Redis8夹具。

## 本轮发现的核心缓存缺陷

database缓存此前把引擎毫秒时间戳及i64::MAX永久哨兵直接写入Laravel标准integer expiration列。SQLite容纳了这些值，但PG18报integer parameter错误、MySQL8拒绝写入。修复在DatabaseBackend边界以Unix秒持久化、读取恢复引擎毫秒；永久记录按固定Laravel使用十年，亚秒租约向上取整，防止立即过期。公开API仍按原TTL单位使用，三语缓存正文已明确数据库精度与十年边界。新验收使用标准integer列，不能通过改成bigInteger掩盖错误。现有毫秒格式缓存不是新存储格式的兼容目标，应用升级时应按自身维护窗口清除旧缓存。

## 完整上游对齐仍需单列的边界

- 面板为原生安全诊断UI，未使用上游Vue前端或avatar；列表、过滤、详情、监控标签、暂停恢复均已实际验收。18类公开Watcher已在下节补齐独立注册，内部共用格式化帮助器，不再用私有总监听器替代公开结构。
- Gate 已覆盖授权入口及同应用嵌套授权。Query 已覆盖核心数据库、分页、模型写入、直接关系读取、关联写入、模型与集合关系加载、多对多中间表和常规 Schema。查询和授权可显式登记异步包装器的外层位置。普通异步调用链的自动回溯受 Rust 语言限制。关系变体和驱动特有的 Schema 操作继续核对。EventWatcher 默认忽略框架事件，应用内共享的 ignoreFrameworkEvents 开关已在下节补齐。 [异步包装器来源](../extension-parity.md#telescope-异步包装器的应用调用行) [发布构建的源码路径重映射](../extension-parity.md#发布构建的源码路径重映射)
- 服务端已捕获已知缓冲正文及实际处理器／控制器、已解析路由中间件类型；不透明Body／流仍不读取。HTTP 客户端记录构建器提供的 multipart 元数据，来源边界见下文。View的闭包composer名称为null。通知Mail响应为实际收件人快照；不冒充PHP SentMessage对象反射。
- 命令以原生表格输出，18 类条目详情、批次统计、UTC 相对时间及列表和详情的 ANSI 字段颜色已通过专项验收。`--full`、JSON与查询语义已经验证。保留时间的应用时钟和小时选项见[截止时间审计](#prune-命令的截止时间)。
- 正式托管服务、其他操作系统和最终全扩展组合／完整API导出未由本批通过结果覆盖。

缓存保留供后续验收复用；未到32GB停线时不清热target。夹具只回收本批标签容器和子进程，不删除任何数据卷。后续开发应按本节真实差异接续，不能把包测试通过等同完整上游移植。

### 多态关联查询的公开调用行

固定 Laravel Framework 与 Telescope 在 PHP 8.5.12、SQLite 上实际查询多态关联。直接访问触发 1 条查询，按两个目标类型加载关联和子关系计数触发 2 条，事务内加载同一关联触发 2 条。每组条目记录对应应用调用行，分组的目标类型同时返回 `children_count=2`。 [固定 MorphTo](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Relations/MorphTo.php) [固定 QueryWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/QueryWatcher.php)

OpenRust 经实际 HTTP、Eloquent 关系、SQL 和 Telescope 仓储在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 核对上述结果、条目数量及调用行，并验证原生流式游标的单条查询归因。SQLite 的 Watchers 20 项和 Eloquent 关系 6 项、两库专项、隔离快照格式及相关严格 Clippy 均通过。证据为 `target/tmp/observability-parity/query-polymorphic-reads-{upstream,macos-retry}.log`。

### Dumps 面板的采集与轮询

固定 PHP 8.5.12 的原生授权 HTTP 在数组缓存上返回 `wrong-cache`，文件缓存上返回 `enabled`。固定发布页面在 Chrome 通过两秒轮询发现实际新 Dump 并加载完整列表，轮询收到 HTTP 403 后停止。上游返回 Symfony 的 HTML 初始化片段，OpenRust 的面板直接显示 Rust Debug 文本。 [固定 DumpController](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Http/Controllers/DumpController.php) [固定 Dumps 页面](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/resources/js/screens/dumps/index.vue)

OpenRust 的 Dumps 打开时刷新四秒采集租约，以两秒列表探测更新状态，发现新记录后重新读取列表。离开页面取消计时及在途请求。真实桌面与移动浏览器在原生 HTTP 上验证 Debug 内容作为文本显示、授权拒绝停止轮询、手动刷新恢复及离开页面后无后续轮询。数组缓存的具名别名在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的授权入口复验。Telescope Provider 35 项、Watchers 20 项、Pulse Provider 30 项、Telescope 全目标严格 Clippy、隔离快照格式及三语文档桌面与移动六组通过。证据为 `target/tmp/observability-parity/telescope-http-reference/dump-{status,browser}.log` 与 `target/tmp/observability-parity/telescope-dumps-{baseline,macos-retry,browser-macos,docs}.log`。

### 普通列表的新条目加载

固定 Telescope 页面以 2.5 秒检查普通列表。空列表自动展示首条记录。已有条目时，默认保留当前列表并提示加载新条目。启用自动加载后，新条目直接进入列表，偏好保存在浏览器。固定 PHP 8.5.12、Laravel 13.40.0、SQLite 和实际发布页面验证事件列表的手动加载及重新打开页面后的自动加载。OpenRust 的老版本经过浏览器仍无加载提示，新版本在真实原生 HTTP 的桌面与手机浏览器通过新记录、手动加载、自动加载、偏好保留和 Dumps 切换回归。快照格式、Telescope 全目标严格 Clippy 和三语文档六组通过。证据为 `target/tmp/observability-parity/telescope-http-reference/index-refresh-browser.log` 与 `target/tmp/observability-parity/telescope-list-refresh-{baseline,macos,docs}.log`。 [固定 IndexScreen](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/resources/js/components/IndexScreen.vue)

固定 PHP 发布页面实际通过事件与任务验收族哈希行为。普通列表在每页为同一族展示第一条记录，无族记录各自展示。指定 `family_hash` 后展开匹配条目，任务列表始终逐条显示。OpenRust 的旧版真实页面忽略了带标签的直达链接并显示重复的族条目。修复在公开列表保留原始分页序列，渲染时分组，支持带标签及族哈希的直达链接和浏览器前进、后退。真实桌面和移动浏览器、快照格式、全目标严格 Clippy、三语正文六组通过。证据为 `target/tmp/observability-parity/telescope-http-reference/family-index-browser.log` 与 `target/tmp/observability-parity/telescope-family-{baseline,macos-verified,docs}.log`。

固定 PHP 的实际数据库 Worker 完成一个可见的待处理任务后，浏览器用任务 UUID 请求更新，保留原记录并显示 `processed`。OpenRust 单独轮询可见的待处理任务，按 UUID 更新原行，复用现有列表授权及响应边界。旧实现执行同一真实 Worker 后没有状态刷新请求。新版本在 SQLite 根应用的桌面和手机浏览器验证队列入库、Artisan Worker 执行、同一 UUID 与同一 DOM 行的状态更新。快照格式、全目标严格 Clippy、三语正文六组通过。证据为 `target/tmp/observability-parity/telescope-http-reference/pending-job-browser.log` 与 `target/tmp/observability-parity/telescope-pending-job-{baseline,macos,docs}.log`。


## 公开 Watcher 与缓冲响应补齐（2026-11-21）

复查固定上游 Watcher／EventWatcher／RequestWatcher／ClientRequestWatcher 源码，重新通过官方 raw 取得 Watcher.php，证据为项目 tmp/openrust-telescope-followup-20261121/upstream-watcher.php。新增公开 Watcher trait 和全部18类同名结构，持有公开 options，new(options)／register(app).await? 可由应用 Provider 独立使用；包自身也使用这些入口登记监听器，非仅添加空壳导出。只订阅各自原生事件，日志和视图复用既有 LogManager／Factory 接口。生命周期准入独立登记一次。options.enabled=false 不登记；手动登记前须关闭对应默认配置避免重复采集。过滤模式接受上游的字符串或数组。

Telescope.ignoreFrameworkEvents 使用应用共享 Arc<AtomicBool>，默认 true，提供与PHP静态字段职责对应的公开设置；跨请求共享但跨应用隔离，不引入进程全局状态。EventWatcher 的手动 ignore 即使开启框架事件仍生效。明确序列化事件字段继续使用原生 Event::properties，无任意Rust字段反射。

核心 Response::getContent／setContent 保存已知缓冲字节，JSON／文本构造共享 Bytes，不复制内容；未知Body／文件／流保持None。为了不扩大现有Response内联枚举体积，快照持有一个可选Box；不会改写LimiterResponse等既有公共枚举。take_body、HEAD、空响应、缓存验证器及文件准备维护快照一致性。RequestHandled.responseContent 分享字节；观察事件不轮询、消费或缓冲流。RouteMetadata补充实际解析中间件类型，Telescope读取已有action，避免额外反射或虚构字段。RequestWatcher按固定intdiv字符长度限制处理JSON／text/plain并应用响应脱敏；ClientRequestWatcher保留其不同的除法比较边界。

新增 tests/watchers.rs 的两个真实HTTP用例：独立注册／禁用／自带选项、框架事件开关／手动ignore／应用隔离，以及JSON嵌套脱敏／999与1000个中文字符边界／不透明正文／真实路由元数据。在SQLite、PG18.7、MySQL8.4.13分别实际运行通过；远端每个函数使用单独包装器数据库，避免夹具互相污染。原包26项保持通过，新增2项，Redis1明确ignored后用独立Redis8.10.3实际通过。

证据：tmp/openrust-telescope-followup-20261121/tests.log、watchers-postgres.log、watchers-mysql.log、redis-final.log；core-tests.log覆盖HTTP观察4／核心扩展契约3与原生分页，http-response-regression.log另有23个真实HTTP输入／响应／缓存验证／文件／流／下载回归。分页日志中的MySQL条件函数未提供连接时提前返回，不计为MySQL验收；Scout同组真实三库另有专用结果。

同目录http-browser-final.log覆盖真实服务器桌面／手机授权、防伪、XSS、详情、监控、暂停恢复、自定义路径／域名及disabled；docs-build.log、docs-telescope.log专项12、docs-check_browser.log通用12、docs-check_scope.log导航6均通过。三语正文与生命周期说明同步了Watcher和已缓冲响应的使用及支持限制。全workspace/all-features/all-targets严格Clippy、fmt、API与全部扩展组合见[最终组合记录](../extension-final.md)。

本节关闭公开Watcher、框架事件开关及已知缓冲响应／路由字段的实现缺口。原生UI布局与PHP反射、调用源码过滤、multipart元数据及CLI装饰仍按上节明确支持边界描述，不冒充完整Laravel逐API或像素级等价。没有联系其他对话，没有替代性通用事件／观测内核。

### 暂停采集时的任务状态更新

固定 PHP 8.5.12 验证 `recordUpdate` 在 `withoutRecording`、`afterRecording` 回调以及显式暂停期间不入队，恢复后写入正常状态。Rust 前态关于暂停回调的判断遗漏更新队列，`after_storing` 能把更新推入下一次存储。修复复用既有采集状态，涵盖抑制范围和储存作用域。 [固定 Telescope::recordUpdate](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Telescope.php#L349-L362)

实际 SQLite、PostgreSQL 18.7、MySQL 8.4.13 写入同一 Job，抑制回调、录制与存储回调均保留待处理状态，恢复后更新为已处理。Telescope Provider 35 项、存储 8 项、快照格式及相关严格 Clippy 通过。独立 Redis Provider 用例按环境跳过。证据为 `target/tmp/observability-parity/telescope-suppressed-update-{upstream,macos-baseline}.log` 和 `pulse-server-sort-telescope-updates-macos-verified.log`。

### 暂停状态的缓存值

固定 PHP 8.5.12 实跑采集启动、两个 Artisan 命令处理器与面板切换控制器。原有非布尔缓存值依 PHP 真值判断，例如整数 `1` 和字符串 `"false"` 暂停采集，字符串 `"0"` 和空数组允许采集。已暂停时再运行 `telescope:pause` 保留原值，`telescope:resume` 只清除表示暂停的值。Rust 将采集、Artisan 与面板切换统一到同一缓存判定。 [固定 PauseCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/PauseCommand.php) [固定 RecordingController](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Http/Controllers/RecordingController.php)

macOS 通过真实应用事件、授权列表、面板切换和实际 Artisan 核对 11 组值。驱动覆盖文件缓存、SQLite／PostgreSQL 18.7／MySQL 8.4.13 数据库缓存及隔离 Redis 8.10.3。Telescope Provider 默认 36 项、存储 8 项、Watcher 21 项和相关严格 Clippy 通过，Redis 观察用例单独通过。证据为 `target/tmp/observability-parity/telescope-pause-values-{upstream,macos-baseline,macos-verified}.log`。

## prune 命令的截止时间

固定 Telescope `PruneCommand::handle` 通过应用时钟计算截止时间。PHP 8.5.12 实际调用该命令、使用固定时钟和可观察的 PrunableRepository，确认默认 24 小时、半小时、小数、负值、可转换的科学计数法和微秒舍入。`--keep-exceptions` 原样传给仓储。非数值和无法转换成 Carbon 区间的值在调用仓储前失败。证据为 `target/tmp/observability-parity/telescope-prune-{hour-options-upstream,fraction-precision-upstream}.log`。 [固定 PruneCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/PruneCommand.php)

Rust 前态忽略应用冻结时间并限制非负整数。当前复用框架应用时钟和 PHP 数值格式，构造带正负号的小时区间并以微秒舍入。真实 Artisan 经自定义仓储核对截止时间、边界输入、异常保留选项和无效输入的退出码。SQLite、PostgreSQL 18.7、MySQL 8.4.13 用实际命令验证半小时以前的普通记录被删除，恰在截止时间的记录及受保护的异常保留。自定义仓储、Provider 和存储回归通过，独占 Redis 用例沿用环境条件。隔离快照全仓格式、相关严格 Clippy、三语站点构建和六组浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-prune-hour-options-{macos-baseline,macos-final,docs}.log`。

## 管理命令的仓储绑定

固定 Laravel Telescope 分别绑定 `EntriesRepository`、`ClearableRepository` 和 `PrunableRepository`。PHP 8.5.12 调用两个实际命令，确认可向 `clear` 和 `prune` 各自注入只实现所需接口的对象，并把保留异常选项交给 PrunableRepository。证据为 `target/tmp/observability-parity/telescope-management-repositories-upstream.log`。 [固定 TelescopeServiceProvider](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/TelescopeServiceProvider.php#L145-L168)

Rust 前态的两个 Artisan 命令都直接解析 EntriesRepository，调用会成功但绕过各自已绑定的仓储。现在命令各自解析对应契约，确有独立绑定时使用它，默认通过当前 EntriesRepository 提供同一存储。已发布的 Rust EntriesRepository 继续组合三项存储能力。实际 Artisan 用三个独立实例确认清除和修剪各调用一次，记录仓储不承担这两项操作。默认仓储路径经 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 复验。仓储和 Provider 回归、相关严格 Clippy、快照全仓格式、三语站点构建及六组桌面／移动浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-management-repositories-{macos-baseline,macos-final,docs}.log`。

## list 命令的纯文本字段

固定 `ListCommand::tableColumns` 的 PHP 8.5.12 探针读取实际列和值。入站 Request 缺状态时显示 `0`，出站 ClientRequest 缺状态时显示 `N/A`，已有数值文本按整数输出。缓存动作显示 `HIT`、`MISS`、`SET` 和 `FORGET`，未知值原样保留。41 列以上的宽字符 URI 按显示宽度截断后追加省略号。证据为 `target/tmp/observability-parity/telescope-list-cells-upstream.log`。 [固定 ListCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/ListCommand.php#L110-L208)

Rust 复用框架的字符串宽度截断及标量整数转换。用真实 Artisan 和已存条目在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 验证八种行。Provider、仓储、快照全仓格式、相关严格 Clippy、三语站点构建及六组桌面／移动检查通过。证据为 `target/tmp/observability-parity/telescope-list-cells-{macos-baseline,macos-final,docs}.log`。

### 列表筛选与游标

PHP 8.5.12 以固定 Telescope Artisan、EntryModel 和 SQLite 验证，空筛选值和单独的文本 `0` 会略过，逗号标签列表仍可查找标签 `0`。游标文本 `00` 会实际应用序号小于零的条件。超大纯数字 `--limit` 在整数上限处饱和。命令标签只去除 PHP `trim` 默认字符，默认 HTTP `TrimStrings` 会先将标签两侧的非换行空格去除。证据为 `target/tmp/observability-parity/telescope-list-filter-options-upstream.log`。 [固定 ListCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/ListCommand.php) [固定 EntryModel](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Storage/EntryModel.php)

旧实现实际执行 `telescope:list 0 --json` 返回状态 1。当前列表、授权 JSON 入口和 SQL 仓储共享有效筛选条件，正确保留普通索引的隐藏标志。原生整数游标构建器仍将零视为无游标，Artisan 和 HTTP 入口保留文本 `00` 的显式零上界。真实 Artisan 和 HTTP 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过正向和边界条件。Telescope Provider 33 项、Pulse Provider 27 项、快照格式、Telescope 全目标严格 Clippy、三语文档桌面和移动 6 组通过。Telescope 独立 Redis 项按环境条件跳过。证据为 `target/tmp/observability-parity/telescope-list-filter-options-{baseline,verified-final,docs-retry}.log`。

固定 PHP 8.5.12 Telescope 使用其自身迁移和 PDO 实际查询三库。文本游标 `2garbage` 在 SQLite 返回可见条目、MySQL 按数值前缀筛选、PostgreSQL 返回 SQLSTATE `22P02`，超出有符号 64 位整数上限时 PostgreSQL 返回 `22003`。大写 UUID 在固定 MySQL 默认排序规则与 PostgreSQL 原生 UUID 中匹配，SQLite 按原文本比较。紧凑 UUID 和带花括号的格式仅在这三库的 PostgreSQL 中匹配。 [固定 EntryModel](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Storage/EntryModel.php)

OpenRust 的 Artisan 和授权 HTTP 把批次与游标原文作为绑定参数交给仓储。PostgreSQL 使用数据库的 UUID 与整数转换，适配 OpenRust 已存在的规范文本 UUID 列。公开原生类型构建器沿用 UUID 与整数，替代仓储可自行实现原文筛选。旧命令对前后含空白的游标在查询前失败，新版本的三库专项覆盖该输入、小数、科学计数、无效文本、溢出及批次 UUID 表示，核对 PostgreSQL 的失败状态与驱动 SQLSTATE。Telescope Provider 34 项、Watcher 20 项、两包仓储 10 项、Pulse Provider 30 项、快照格式、相关严格 Clippy 和三语文档桌面及移动 6 组通过。证据为 `target/tmp/observability-parity/telescope-list-raw-options-{upstream-sqlite,upstream-mysql,upstream-pgsql,baseline,macos-final,docs-retry}.log`。

固定 Telescope 经 Laravel 13.40.0 的原生应用装配后，以真实 HTTP 验证 `uuids` 的数组和对象输入可进入列表，内置 SQL 仓储仍返回普通索引条目。非容器输入返回 500。参数 `take` 按 PHP 弱整数转换接受布尔值、数值文本、小数和科学计数，负数取消上限，默认中间件把空字符串转为空值并采用默认 50。返回分页错误的输入包括非数值、容器和文本整数溢出。OpenRust 的授权列表在三库按该行为处理，原生仓储 `get` 仍提供类型化 UUID 集合筛选。Rust 前态在回归中把列表的数组条件误用于 SQL 并返回空列表。修复后 Telescope Provider 34 项、Watchers 20 项、两包仓储 10 项、Pulse Provider 30 项、三库专项、快照格式与严格 Clippy 通过。证据为 `target/tmp/observability-parity/telescope-http-reference/request-matrix.log` 及 `target/tmp/observability-parity/telescope-http-options-{baseline,macos}.log`。 [固定 EntryController](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Http/Controllers/EntryController.php)

固定 PHP Telescope 的族哈希条件使用数据库列的比较规则。真实迁移和 PDO 在 SQLite、PostgreSQL 18.7 的默认规则下区分大小写，MySQL 8.4.13 的验收排序规则会匹配大写输入。OpenRust 旧仓储强制逐字节比较，实际 MySQL Artisan 回归查不到这组记录。修复后 Artisan 和授权 HTTP 复用数据库比较，族筛选覆盖普通索引隐藏的记录。三库专项、Telescope Provider 35 项、Pulse Provider 32 项、两包仓储 10 项、快照格式和 Telescope 全目标严格 Clippy 通过。证据为 `target/tmp/observability-parity/telescope-list-family-collation-upstream-{sqlite,pgsql,mysql}.log` 及 `target/tmp/observability-parity/telescope-family-collation-{baseline,macos}.log`。

### 调度条目的默认时区

PHP 8.5.12 使用固定 Laravel Kernel 及 Schedule 构造任务。任务显式时区优先，其余任务读 `app.schedule_timezone`，缺少配置时继承 `app.timezone`，显式为 `null` 时保留空值。Telescope 固定 `ScheduleWatcher` 读取任务的 `timezone` 字段。原生前态只记录任务显式时区。框架现将调度时确定的字段传给完成事件，并在手动与后台任务的执行入口取得对应配置。 [固定 Laravel Kernel](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/Kernel.php#L294-L311) [固定 ScheduleWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ScheduleWatcher.php)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 用实际 `schedule:run` 和 `telescope:show --json` 验证上述字段。核心调度及测试时钟 22 项通过，Redis 8.10.3 实际复验进程协调、互斥和清理。Pulse Provider 27 项、Telescope Provider 31 项、隔离快照格式、相关严格 Clippy、三语文档和六组浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-schedule-zone-{upstream,macos-baseline,macos,redis,docs}.log`。系统用户行为见下节。

### 调度任务的系统用户

在 PHP 8.5.12 用固定 Framework 和 Telescope 的实际调度回调核对 `user`。回调、前台进程、后台进程分别记录各自配置的用户，未配置项为 `null`。回调仍在本进程执行。Linux 隔离容器用实际 `sudo` 确认前台命令及输出文件使用目标用户，后台命令和 `schedule:finish` 也都以目标用户运行。Windows 命令生成器沿用当前身份。证据为 `target/tmp/observability-parity/telescope-schedule-user-upstream-real.log`。 [固定调度命令生成](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/CommandBuilder.php) [固定 ScheduleWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ScheduleWatcher.php)

OpenRust 的任务与任务组提供 `user`。Unix 使用非交互式 `sudo`，让目标用户打开输出文件并执行命令。后台进程以该用户运行结束钩子并释放共享缓存锁。前台 Artisan 子进程沿用调度器环境文件，命令自己的 `--env` 优先，`--` 后的字面量仍传给命令。回调继续在调度器进程运行。完成事件增加 `user: Option<String>`，Telescope 将它写入调度条目。

macOS ARM64 用实际 `sudo`、Redis 8.10.3 和 SQLite 连续两次执行 `schedule:run`。验证目标用户与文件所有者、前台 Artisan、后台钩子、同步回调、拒绝未知用户、Redis 互斥锁释放、显式与继承环境及条目的 `user` 和 `output`。开发构建的 Mach-O SHA-256 为 `b8a4f63012087c438b9ddd4110602d021c72ec2dcbaef830b88967c84cc4cfa5`。调度元数据在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过。macOS 调度与 Provider 等 95 项、严格 Clippy 通过，三语文档构建及六组视口通过。证据为 `target/tmp/observability-parity/horizon-cluster-reference/telescope-scheduled-user-{macos-process-retry,environment-macos,postgres,mysql,docs}.log`。原生 Linux 构建先遇磁盘停线，清理后 Docker Engine 持续超时，Linux 实际身份切换继续验收。

Windows 11 ARM64 虚机用 Rust 1.94.0 和 HostARM64 链接器编译 Microsoft x64 开发测试程序，再在兼容层运行三个定向用例。配置不存在的 Unix 用户名后，真实 `cmd.exe` 仍执行，SQLite 条目保留所配用户及输出。调度时区和用户元数据、手动试跑过滤也通过。测试程序 SHA-256 为 `bfc4c291e0814f953f004210383a3921abdc6cbc17700af02c6f2fd993348a0b`，证据为 `target/tmp/observability-windows/telescope-scheduled-user-windows-x64-retry.log`。物理 Windows x64 继续按发布条件验收。

### 调度作业的诊断名称

固定 Laravel `Schedule::job` 注册 `CallbackEvent`，默认以作业展示名填充描述。固定 ScheduleWatcher 将该事件的 `command` 写为 `Closure`。Rust 前态成功执行两项同步作业，但调度条目的默认描述为空，`command` 被填为作业处理器名或显式标题。 [固定 Schedule::job](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Console/Scheduling/Schedule.php) [固定 ScheduleWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ScheduleWatcher.php)

原生调度完成事件现在记录 `Closure`，描述优先使用显式标题，否则使用作业展示名。原有调度互斥键沿用原输入。macOS 的实际 `schedule:run` 与 SQLite 上的 `telescope:show --json` 验证作业成功、默认描述、显式标题和配置用户。相关 92 项回归通过，交接时复跑定向用例也通过。Docker Engine 超时，PostgreSQL 18 与 MySQL 8.4 的持久化复验保留在待办。证据为 `target/tmp/observability-parity/horizon-cluster-reference/telescope-scheduled-jobs-{baseline,fixed,handoff-commit}.log`。

### Artisan 启动与自定义仓储

Artisan 注册表新增启动事件后，Telescope 的通配事件监听器会在正式命令执行前解析作用域实例。macOS 通过 `Application::handle_command` 复现，普通命令的开始和结束事件均已送达，命令成功退出，自定义仓储的标签加载、写入和终止计数仍全为零。固定上游在应用终止时存储，启动时用命令行第一个参数判断是否采集。原生执行入口在收到已解析的命令开始事件后应用采集过滤。 [固定 Telescope 生命周期](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/ListensForStorageOpportunities.php) [固定 Telescope 命令过滤](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Telescope.php)

原生 Telescope 在第一次收到可采集事件时补登记同一执行作用域的终止回调，沿用 Provider 主动解析时的登记入口。登记状态和操作共用一把锁，同一实例只登记一次。原有初始化命令过滤仍先于监控标签加载，仓储写入失败由应用报告并保留命令退出码。

macOS 开发构建的三扩展默认 159 项和全目标严格 Clippy 通过。隔离 PostgreSQL 18.7 和 MySQL 8.4.13 每个 Provider 用例使用各自数据库，两库各 36 项通过，隔离 Redis 8.10.3 专项 1 项通过。最初并行共用数据库引发迁移冲突。重新隔离后发现 PostgreSQL 按插入顺序返回邮件标签，固定上游和原生查询均无排序约束，改为核对标签成员。证据为 `target/tmp/observability-parity/horizon-cluster-reference/telescope-{storage-diagnosis,artisan-lifecycle-final,artisan-lifecycle-clippy,artisan-lifecycle-postgres-final,artisan-lifecycle-mysql-final,artisan-lifecycle-redis}.log`。

固定上游同时读取历史键 `telescope.ignoreCommands` 和现行键 `telescope.ignore_commands`。原生前态实际执行历史键列出的命令时仍调用仓储。当前两种键共同生效，命令都实际执行并保留退出状态，监控标签加载、写入及终止计数均为零。普通命令和初始化命令继续通过。macOS 自定义仓储 4 项、Pulse Provider 33 项、Telescope Provider 36 项及严格 Clippy 通过，独立 Redis 用例按条件跳过。证据为 `target/tmp/observability-parity/horizon-cluster-reference/telescope-legacy-ignore-commands{,-baseline}.log`。 [固定命令过滤契约](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Telescope.php#L174-L194)

### 手动调度试跑的记录范围

固定 PHP 8.5.12 调用实际 `ScheduleWatcher::recordCommand`。`schedule:run` 和 `schedule:finish` 各登记一个完成回调，`schedule:test` 不登记。原生前态的手动试跑生成调度条目。原生调度器沿用公开完成事件，通过派发上下文携带启动命令。Telescope 跳过 `schedule:test` 的调度条目，同时保留 CommandWatcher 的命令条目。 [固定 ScheduleWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ScheduleWatcher.php)

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 的实际 Artisan 验证先手动试跑再正常调度，手动命令仍可查询，两条正常调度条目保留。核心调度与时钟 22 项、Pulse Provider 27 项、Telescope Provider 32 项、快照格式、相关严格 Clippy、三语文档和六组浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-schedule-test-{upstream,macos-baseline,macos-retry,docs}.log`。

### list 命令的终端颜色

固定 PHP 8.5.12 使用 Telescope 样式方法和 Symfony Console 8.0.6 核对 34 个普通与装饰输出的单元格。原生 `list` 通过框架现有 ANSI 开关显示 HTTP 方法、状态码、慢查询、任务状态、缓存动作和日志级别。慢标记采用固定上游的 PHP 真值规则。诊断内容中的标签以文字呈现，原始控制字符在表格中清理。 [固定输出样式方法](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/Concerns/FormatsOutput.php#L97-L176)

真实 Artisan 在 SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 核对 `--ansi` 的颜色及重置字节、`--no-ansi` 的纯文本与 `--json` 的原始内容。Pulse Provider 25 项、Telescope Provider 29 项、隔离快照全仓格式、Telescope 全目标严格 Clippy、三语站点和六组浏览器检查通过。独占 Telescope Redis 用例沿用环境条件。证据为 `target/tmp/observability-parity/telescope-console-colors-{upstream,macos-baseline,macos-retry,docs}.log`。

## list 与 show 的相对时间

固定 PHP 8.5.12 调用 Telescope 的 `FormatsOutput::humanTime`，以 Carbon 实际输出核对 UTC 过去及未来、亚秒、星期、月底和闰日。Rust 以应用时钟显示最大的完整单位，在 `show` 中同时显示原始 UTC 时间戳。自定义仓储提供无法解析的时间文本时保留该文本。当前对照覆盖原生 UTC 存储和默认英文相对时间，Carbon 自定义语言和夏令时本地时间另计。 [固定 Telescope 时间格式化](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/Concerns/FormatsOutput.php#L54-L63) [PHP 日历区间](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/tm2unixtime.c)

实际 Rust 格式化函数和 3,016 组固定 PHP UTC 结果一致。SQLite、PostgreSQL 18.7、MySQL 8.4.13 的真实 Artisan 在冻结时钟下验证 14 组 `list`、`show` 和原始 JSON 时间戳。首轮前态构建触及磁盘停线，自动清理后重跑确认原先只显示绝对时间。Pulse Provider 25 项、Telescope Provider 28 项通过，独占 Telescope Redis 用例沿用环境条件。隔离快照全仓格式、Telescope 全目标严格 Clippy、三语文档及六组浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-console-time-{upstream,rust-probe,macos-baseline,macos-baseline-retry,macos,docs}.log`。

### show 命令的终端颜色

固定 `ShowCommand` 与 Symfony Console 8.0.6 分别验证普通输出和 9 处装饰输出，覆盖绝对时间、异常解决状态和代码行、任务与出站 HTTP 状态、慢查询、批次重复查询、缓存动作和日志级别。Rust 应用同一配色，继续使用原生表格，诊断文本先清理控制字符再写入。 [固定 ShowCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/ShowCommand.php)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 的实际 Artisan 核对 `--ansi`、`--no-ansi` 和 `--json`。Pulse Provider 25 项、Telescope Provider 30 项、隔离快照全仓格式、严格 Clippy、三语文档和六组浏览器检查通过。独占 Telescope Redis 用例沿用环境条件。证据为 `target/tmp/observability-parity/telescope-show-colors-{upstream,macos-baseline,macos,docs}.log`。

## 出站 multipart

固定 `ClientRequestWatcher::input` 使用结构化字段，普通字段保留原值，文件或流使用文件名、十进制 KB 长度与部件头部，同名字段取请求中最后一项。Laravel `PendingRequest::parseHttpOptions` 先加入普通字段，再追加登记的附件。OpenRust 调整线上的字段顺序，通过 `RecordedRequest.multipart` 将原值和 `attach_body` 元数据传给 Watcher。未知流长度记为 `null`，流只由 HTTP 传输消费。字段、部件头部和整个载荷复用既有脱敏开关。

`attach` 读取随仓 reqwest `Part` 的构造类型及配置。原生文本和可解码为 UTF-8 的缓冲字节保留字段值，流和其他字节记录文件名、已知长度及配置头部。流即便由缓冲字节构造，也只记录元数据。快照复用现有 `RecordedRequest.multipart`，同时保留部件的线上编码、原请求中的顺序、末项覆盖和脱敏。中间件保留原 multipart 边界但替换正文时，快照仍对应构建参数。

固定 Laravel HTTP Client 与 Telescope 的 PHP 8.5.12 探针验证了预格式化数组。Guzzle 生成的正文包含文本、具名和无名流及非 UTF-8 字节。发送及响应诊断均保留普通文本和有效 UTF-8 字节，即便文本配置了文件名。流与无法编码为 JSON 的字节字段只记录名称、十进制 KB 长度和部件头部。重复字段取末项，未提供头部时输出空数组。证据为 `target/tmp/observability-parity/multipart-native-equivalent-upstream.log`。Rust 通过原生 `Part` 对齐这些部件类型。

直接预格式化入口的固定探针确认，列表保留提交顺序及重复部件，普通对象中可嵌入 `name`／`contents` 描述项。有效的布尔与数字保留原诊断类型。普通字段允许空值，空值描述项及嵌套数组会被 Guzzle 拒绝。证据为 `target/tmp/observability-parity/multipart-descriptor-shapes-upstream.log`。

固定补充探针核对了字符串名称与文件名、显式 `Content-Disposition`、文件名去目录及空列表。自定义 disposition 能改写线上的字段名，诊断仍使用描述项原名称；显式空列表发送结束边界，诊断为空数组。Rust 的 `as_multipart` 接入描述项列表和混合对象，保留描述项顺序、标量诊断和既有 `attach` 追加规则。普通字段与描述项的非空正文均按编码字节数默认补上部件级 `Content-Length`，显式提供的长度仍由调用方控制。证据为 `target/tmp/observability-parity/multipart-descriptor-extra-upstream.log`。

命名为 `0`、`1`、`0` 的上游探针得到 `["last","one"]`，倒序、稀疏和带前导零的名称得到 JSON 对象。脱敏键 `1` 可遮盖连续数组的第二项，`01` 只匹配同名对象字段。Rust 保留既有 multipart 字段映射，通过新的 `RecordedRequestDataSource::Multipart` 携带字段首次出现顺序。Telescope 先按原字段名脱敏，再将顺序连续的数字字段呈现为数组。公开诊断来源的穷尽匹配需处理新增变体。证据为 `target/tmp/observability-parity/multipart-numeric-{fields,redaction}-upstream.log`。

PHP 浮点字段在发送时按字符串转换精度编码，并在诊断中保留原数字。固定探针观察到默认 `precision=14`，`1.0` 发送为 `1`，`1e20` 为 `1.0E+20`。舍入后指数小于 -4 或达到 14 时进入科学计数法，负零发送为 `-0`。独立 Rust 原型与 PHP 的 4105 个相同二进制浮点输入逐字节一致。真实 HTTP 普通字段与预格式化部件共用固定默认精度编码，录制数据继续携带原始数字值。证据为 `target/tmp/observability-parity/multipart-float-{fields,precision}-upstream.log` 和 `target/tmp/observability-parity/float-comparison/{php,rust}.tsv`。

固定的中间件矩阵核对成功及连接失败各 10 组。发送前回调替换媒体类型时，成功诊断仍使用回调前的 multipart 参数。请求中间件换成 JSON、表单或纯文本时，成功诊断随事件媒体类型返回原始部件描述列表。保留 multipart 类型时，边界变化仍保留原字段诊断。连接失败依据实际上线请求的媒体类型，解码 JSON／表单，multipart 与纯文本为空。Rust 已接入对应的事件分支，现有 `Http::recorded` 仍反映实际请求的快照。证据为 `target/tmp/observability-parity/multipart-middleware-types-upstream.log`。

原描述列表为空时，经过请求中间件改写的 JSON 和表单由实际上线正文解码。原列表非空时，保留重复项及附加字段，并在清单末尾追加登记附件。流序列化为空对象，非 UTF-8 字节采用替换字符，诊断不消费流。Rust 在此分支继续对配置的部件头部和参数脱敏。公开诊断来源增加 `MultipartDescriptors` 变体，穷尽匹配需涵盖。固定探针为 `target/tmp/observability-parity/multipart-middleware-{empty,attachments,binary}-upstream.log`。

macOS 的回环 HTTP 同时核对线上字节、重复字段、敏感部件头部、完全脱敏、302 后原始字段、307 重放及重试。未知长度的原生流在发送前未被轮询，传输中消费一次。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的专项入库通过。框架 HTTP 客户端 23 项、Telescope Provider 15 项及独立 Redis 8.10.3 的观察和 Redis 缓存用例通过。

Linux 7.0.14 ARM64 同源码通过框架 HTTP 客户端 23 项、Telescope Provider 15 项，独立 Redis 用例按条件忽略。Windows 11 ARM64 通过两项 multipart 真实传输和一项 Telescope SQLite 入库。macOS 严格 Clippy、快照全仓格式、随仓 reqwest 模块格式、三语文档构建及浏览器检查通过。证据为 `target/tmp/observability-parity/multipart-native-part-{macos,macos-redis,linux,windows,fmt,docs}.log`。

预格式化入口在 macOS 和 Linux ARM64 各通过 HTTP 客户端 24 项、Telescope Provider 15 项，Windows 11 ARM64 通过三项 multipart 真实传输及一项 Telescope SQLite 入库。macOS 另通过 PostgreSQL 18.7、MySQL 8.4.13 和 Redis 8.10.3 缓存专项。实测涵盖发送顺序、部件头部、空边界、非法数据在发送前被拒绝、重复字段末项入库和敏感字段脱敏。首次 macOS 构建触及磁盘停线，空间恢复后用相同隔离目录重新构建。相关目标严格 Clippy、隔离快照格式、三语文档构建及浏览器检查均通过。证据为 `target/tmp/observability-parity/multipart-descriptors-{macos,macos-final,macos-redis,linux,windows,docs,fmt}.log`。

数字名称专项通过真实出站请求验证重复覆盖、按字段名脱敏、连续数组、倒序对象、稀疏对象及前导零对象。macOS 和 Linux ARM64 各通过客户端 24 项和 Provider 15 项，Windows 11 ARM64 通过三项 multipart 真实传输和一项 Telescope SQLite 入库。macOS 的 PostgreSQL 18.7、MySQL 8.4.13、Redis 8.10.3 缓存专项及独立 Redis 观察通过。相关目标严格 Clippy、隔离快照格式、三语文档构建和浏览器检查均通过。证据为 `target/tmp/observability-parity/multipart-numeric-{macos,macos-redis,linux,windows,docs}.log`。

浮点专项通过两种真实输入验证 12 个发送样例和对应部件字节长度，覆盖正负零、舍入后的指数切换、极大值和次正规数。框架录制核对原浮点位值，Telescope 入库核对长小数诊断。macOS 和 Linux ARM64 各通过客户端 25 项、Provider 15 项，Windows 11 ARM64 通过四项 multipart 真实传输和一项 Telescope SQLite 入库。macOS 另通过 PostgreSQL 18.7、MySQL 8.4.13 和 Redis 8.10.3 缓存专项。相关目标严格 Clippy、隔离快照格式及三语站点构建和浏览器检查通过。证据为 `target/tmp/observability-parity/multipart-float-{macos,macos-redis,linux,windows,docs}.log`。

中间件回归在实际回环传输和拒绝连接上逐项验证 23 条入库记录，其中 10 条为失败，另有 3 条空列表回退。断言覆盖线上媒体类型和正文、原始描述顺序和重复项、附件、字节替换及嵌套脱敏。macOS 与 Linux ARM64 各通过客户端 25 项和 Provider 16 项，Windows 11 ARM64 通过客户端 multipart 四项及 23 条记录的 SQLite 回归。macOS 另通过 PostgreSQL 18.7、MySQL 8.4.13 及 Redis 8.10.3 缓存专项。相关目标严格 Clippy、隔离快照全仓格式、三语站点构建和浏览器检查通过。证据为 `target/tmp/observability-parity/multipart-media-{macos,macos-redis,linux,windows,docs}.log`。

### Show 命令的同批次统计

固定 PHP 8.5.12 调用实际 `ShowCommand::renderBatchContext` 核对详细分组。查询汇总包含总耗时、慢查询及重复组，按 `hash` 或 SQL 分组，耗时在半值时远离零舍入。缓存命中率只统计读取命中及未命中，写入和删除仍显示在明细。查询最多显示 20 行，异常、缓存和日志各最多 10 行，其余分类最多 5 行。显式类型筛选没有匹配项时有提示。证据为 `target/tmp/observability-parity/telescope-show-batch-upstream.log`。 [固定 ShowCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/ShowCommand.php#L365-L490)

原生 Artisan 已按这些规则输出批次统计和分类表格，包括批次短标识、慢查询与重复标记、宽度截断以及 `--full`。框架现有 PHP 数值转换和中点舍入算法供批次统计复用。SQLite、PostgreSQL 18.7、MySQL 8.4.13 使用已存记录验收汇总、筛选、超限提示、长 SQL 和完整 JSON。Pulse Provider 24 项、Telescope Provider 21 项、仓储 14 项和框架日期区间单元测试 12 项通过。独占 Redis 用例沿用环境条件。隔离快照全仓格式、三扩展相关目标严格 Clippy、三语构建与六组文档浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-show-batch-{macos-baseline,macos-final,docs}.log`。

### Show 命令的请求、异常和任务详情

固定 PHP 8.5.12 通过实际 `ShowCommand::renderEntry` 核对请求的控制器、中间件与用户标识，异常的默认发生次数、未解决状态、代码行标记，以及失败任务消息。异常和失败任务分别显示最多 15 和 10 个调用栈帧。原生 Artisan 以原生表格显示这些字段，保留本地时间戳、UUID、批次及标签。请求响应与任务数据按照显示宽度截断，`--full` 保留正文，`--json` 继续返回完整记录和调用栈。可用数据由各 Watcher 的实际捕获能力决定。

真实 Artisan 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 读取已存的请求、异常和任务夹具。Pulse Provider 24 项、Telescope Provider 22 项及仓储 14 项通过。格式、严格 Clippy、三语站点构建和六组浏览器检查通过，另一个 Telescope 用例沿用独占 Redis 条件。首轮 Rust 测试发现仓储会以进程主机名替换夹具指定的主机名，复跑按存入的主机名验收。证据为 `target/tmp/observability-parity/telescope-show-primary-{upstream,macos-baseline,macos-final,macos-retry,docs}.log`。 [固定 ShowCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/ShowCommand.php#L128-L216)

### RequestWatcher 的请求完成字段

固定 PHP 8.5.12 实际 `RequestWatcher::recordRequest` 使用请求结束时的客户端 IP、会话数据和整毫秒耗时。探针通过可信代理链、不可信来源伪造头、IPv6、无对端及会话脱敏。Rust 复用 `Request::ip`，在框架请求结束事件中附加已加载会话的快照，有事件观察者时才构造该快照。Watcher 在条目持久化前，对请求载荷和会话应用同一套点路径脱敏。无会话返回空数组。原生耗时使用单调时钟的整毫秒。PHP 分配器峰值无对应的原生单请求读数，Rust 保留缺省内存字段。 [固定 RequestWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L41-L62)

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用实际 HTTP 内核、Web 会话和请求数据库记录验证地址来源、敏感字段遮罩、会话空值和耗时。Telescope Provider 23 项、Pulse Provider 24 项、仓储 14 项、框架 HTTP 观察 4 项及客户端地址 11 项通过。独占 Telescope Redis 用例沿用环境条件。隔离快照全仓格式、三扩展相关严格 Clippy、三语文档构建及六组浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-request-session-{upstream,macos-baseline,macos-retry,docs}.log`。

### RequestWatcher 的筛选与响应分类

2026-12-17 SQLite 复现入站 `size_limit` 设为字符串 `"1.5"` 时误用默认值，导致 2000 字符完整入库。入站与出站现共用数值解析，入站按千字符整除，出站保留小数。`openrust-telescope` 的 `provider` 测试在 SQLite 通过 37 项。MySQL 8.4.13、PostgreSQL 18.7 各通过 `request_watcher_applies_fixed_filters_and_buffered_response_rules` 和 `real_client_responses_preserve_php_body_shape_and_configured_size_limit`，核对入站 1999／2000 和出站 40／41 字符边界。工作区格式与严格 Clippy 通过。

固定 PHP 8.5.12 探针确认方法选项大小写不敏感且按字面匹配，状态码选项可使用数值字符串。缓冲纯文本按千字符整除比较，配置为 1 时保留 1999 字符、清除 2000 字符。带 JSON 或纯文本的 302 记录缓冲正文，实际重定向记录目标，304 返回空响应提示。Rust 已对齐这些规则，并复用出站 HTTP 的关联数组形状转换处理入站响应 JSON。未知正文或流仍标记为 `Not Captured`。 [固定 RequestWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L69-L233)

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用实际 HTTP 内核验证方法字面匹配、数字状态码、两侧字符边界、302 和 304，以及路由元数据与敏感响应遮罩。Pulse Provider 24 项、Telescope Provider 24 项、Watchers 19 项和仓储 14 项通过，独占 Redis 用例沿用环境条件。框架 HTTP 观察 4 项、URL 与重定向 7 项、隔离快照格式、三扩展相关严格 Clippy、三语构建和六组浏览器检查通过。首轮新增夹具使用框架默认 HTML 响应类型，改为显式纯文本后重新完成整套验收。证据为 `target/tmp/observability-parity/telescope-request-options-{upstream,macos-baseline,macos-final,macos-retry,docs}.log`。

### RequestWatcher 的渲染视图

固定 PHP 8.5.12 使用实际 `Illuminate\Http\Response` 渲染视图，随后返回模板路径、显式绑定与该视图组合器写入的数据。固定探针同时提供用于渲染的共享变量和对象的诊断投影。Rust 复用响应已保留的视图信息，从实际渲染入口记录根模板来源，通过显式绑定键提取同一份最终数据。对象输出 Rust 类型和已有的只读属性投影。框架内嵌模板使用逻辑路径；应用可用 `data.token` 等响应脱敏路径遮盖绑定值。 [固定视图诊断提取](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L203-L255)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过实际 Blade 响应及 Telescope 入库。页面读取共享变量，诊断仅保存显式绑定、组合器值和投影，脱敏字段在写入前遮盖。Telescope Provider 25 项、Watchers 19 项、仓储 14 项、Pulse Provider 24 项、框架 HTTP 观察与 Blade／模板定位共 15 项通过。独占 Redis 用例沿用环境条件。隔离快照全仓格式、三扩展相关严格 Clippy、三语构建与六组文档浏览器检查通过。证据为 `target/tmp/observability-parity/telescope-request-view-{upstream,macos-baseline,macos-final,docs}.log`。

### RequestWatcher 的文本正文与入站上传

固定 PHP 8.5.12 探针确认，`text/plain` 使用原始正文；multipart 将同字段的上传信息递归写入请求参数。上传保存客户端文件名和十进制 KB 字符串，空文件为 `0KB`，同数组现有中间项保留。Rust 使用既有原始正文缓存和上传字段树，纯文本记录限于已读取且可解码的 UTF-8。文件诊断沿用请求参数脱敏，未读取的正文流保留空值。 [固定 RequestWatcher 输入](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php#L156-L181)

前态只读取已转换的表单参数。定向探针进一步发现，语言中间件更新请求扩展时会丢弃已解析的上传，读取文件的处理器又会从已有正文重建上传状态。框架现在用专用入口更新语言、路由和终结扩展，保留已解析的数据与通用 `parts_mut` 的失效契约。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的实际 HTTP 验证两种处理器都记录嵌套上传名与字节大小，文件值覆盖同键字段，异步未读流及时返回，缓冲纯文本保留换行。Pulse Provider 24 项、Telescope Provider 26 项、Watchers 19 项、仓储 14 项和框架 HTTP、Locale、Request 及路由共 55 项通过。独占 Redis 用例沿用环境条件。隔离快照全仓格式、相关严格 Clippy、三语构建和六组文档浏览器检查通过。磁盘停线持锁清理后重新构建通过。证据为 `target/tmp/observability-parity/telescope-request-inbound-payload-{upstream,macos-baseline,diagnose-caller,macos-resolved,docs}.log`。

### Show 命令其余条目的分类详情

固定 PHP 8.5.12 对查询、缓存、日志、邮件、事件、命令、调度、出站请求、Gate、模型、通知、View、Redis、Dump 和 Batch 十五类运行实际 `ShowCommand::renderEntry`。对账结果包含零值、源位置、联系人、监听器、组合器、正文分区及兜底内容。日志消息与 SQL 属于详情字段，单独的正文区块按 `--full` 控制。Rust 使用原生详情表格呈现同样的分类和字段，保留捕获内容中的实际值。 [固定 ShowCommand](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Console/ShowCommand.php#L217-L355)

SQLite、PostgreSQL 18.7、MySQL 8.4.13 经实际 Artisan 验证十五类详情和长日志消息。Unicode 回归区分列表摘要、完整消息和可截断的上下文区块，同时验证 `--full` 和 JSON。Telescope Provider 27 项、Pulse Provider 24 项、仓储 14 项、隔离快照全仓格式、三扩展相关严格 Clippy、三语构建及六组浏览器检查通过。实际 Redis 专项见[三扩展检查点](../extension-parity.md#2026-11-26-三扩展检查点)。证据为 `target/tmp/observability-parity/telescope-show-generic-{upstream,macos-baseline,macos-final,docs}.log`。

### Query 事务和保存点的调用来源

固定 PHP 8.5.12 以真实 SQLite、Laravel 事务及 QueryWatcher 探针验证。过滤定义了查询回调的助手文件后，Facade 事务、连接事务及嵌套事务分别回退到各自的调用行。后续独立查询继续使用自己的调用行。PHP 也能通过调用栈取得普通函数包装器的外层位置。证据为 `target/tmp/observability-parity/query-transaction-upstream.log`。 [固定 FetchesStackTrace](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/FetchesStackTrace.php)

Rust 真实 HTTP 挂起并恢复事务内的查询。修复前忽略助手文件时，三个事务查询均被省略。事务入口现在与已有查询入口一样，在构造 Future 时捕获位置，在轮询时传播，覆盖 Facade、连接、业务服务的默认事务实现及保存点。回滚与重试继续走原事务执行路径。修复前的结果为 `target/tmp/observability-parity/query-transaction-baseline.log`。

Rust 1.94.0 的独立双次轮询探针在含调试信息的构建中可以看到普通异步包装器及外层源文件行号，同一代码经优化且无调试信息时收不到这些位置。普通应用异步包装器的透明来源仍开放。证据为 `target/tmp/observability-parity/query-ordinary-async-probe-{debug,release}.log`。

macOS 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各用真实 HTTP 验证五条 SQL 的精确文件与行号。默认 Watcher 17 项及框架数据库 32 项通过，涵盖事务事件、保存点和取消测试。隔离快照全仓格式及所涉目标严格 Clippy 通过。Linux 7.0.14 ARM64 使用 Rust 1.94.0 的 Release 构建通过 SQLite 上全部 17 项 Watcher 回归，包括同样的事务调用来源测试。其他目标平台继续验收。证据为 `target/tmp/observability-parity/query-transaction-{macos-final,linux-release}.log`。

### MySQL 批量清理的查询来源

固定 PHP 8.5.12 的实际 Laravel Schema Facade 和 Telescope QueryWatcher 使用真实 MySQL 8.4.13。批量删视图记录目录查询和删除。批量删表记录目录查询、停用外键检查、删除以及恢复外键检查。空目录只记录相应的目录查询，每条 SQL 归到实际调用行。探针通过 Laravel 的 UUID 生成覆盖点使用 Symfony UUID，保留固定 QueryWatcher 和 Schema 实现。证据为 `target/tmp/observability-parity/query-mysql-cleanup-upstream.log`。 [固定 MySqlBuilder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Schema/MySqlBuilder.php#L12-L46)

修复前，Rust 通过物理连接直接批量清理，实际 HTTP 回归中缺少这些查询条目。现复用 `SchemaSession`、MySQL 目录读取和 DDL 入口，在同一独占写会话保留外键初始状态。后台任务继承查询来源和有效应用作用域。空结果只查询目录。

最终 macOS 隔离快照使用真实 MySQL 8.4.13，Telescope HTTP 验证四个调用点、八条 SQL 的文件与行号以及清理后约束状态。原生 Schema 回归确认跨库隔离、前缀与无前缀对象、独立视图保留及单写连接外键恢复。SQLite 默认 Watchers、隔离快照全仓格式及相关严格 Clippy 通过。证据为 `target/tmp/observability-parity/query-mysql-cleanup-{baseline,final}.log`。

真实 MySQL 回归在停用外键后、发送批量删除前挂起操作。取消调用方 Future 后放行后台任务，单写连接池的下一条查询确认外键检查已恢复且两张表已删除。两项批量清理和严格 Clippy 通过。证据为 `target/tmp/observability-parity/query-mysql-cleanup-cancellation.log`。目标平台继续验收。

### PostgreSQL 约束包装的查询来源

固定 PHP 8.5.12 使用实际 Laravel Schema 和 Telescope QueryWatcher，在 PostgreSQL 18.7 上验证事务内外的包装。成功回调生成两条 `SET CONSTRAINTS`，采集到同一调用行。事务外插入仍立即失败。事务内先写子行再补齐父行成功，未补齐时切回立即模式报 `23503` 并回滚。失败命令无需产生成功查询条目。证据为 `target/tmp/observability-parity/query-pgsql-constraints-upstream.log`。 [固定 PostgreSQL Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Schema/Grammars/PostgresGrammar.php#L732-L745) [PostgreSQL 18 约束时机](https://www.postgresql.org/docs/18/sql-set-constraints.html)

修复前，PostgreSQL 包装错误地读取 MySQL 会话变量。Rust 的 `SchemaSession` 现走 PostgreSQL 约束语句。显式事务通过 `Transaction::without_foreign_key_constraints` 在同一事务运行回调，回调结束时执行立即检查。SQLite 和 MySQL 继续恢复各自的会话初始设置。

macOS 用 PostgreSQL 18.7 的真实 HTTP 分别验证外层调用行、回调写入行、事务内补齐和失败回滚、事务外约束仍生效以及非延迟约束始终立即检查。默认 SQLite Watchers、MySQL 8.4.13 的 Schema HTTP 专项、隔离快照全仓格式、相关严格 Clippy、三语站点构建与六个正文视口通过。证据为 `target/tmp/observability-parity/query-pgsql-constraints-{baseline,verified,docs}.log`。

Rust 独有的 Future 取消路径也用 PostgreSQL 18.7 实测。前态在已推迟外键检查并写入待检查数据后取消包装，仍可通过同一事务查询。现关闭该活跃事务，拒绝继续 SQL 或提交，丢弃租约并回滚未提交的父行和子行。单连接池下一次取得的连接可以正常查询，即时外键检查仍生效。两个 PostgreSQL HTTP 来源回归、默认 Watchers、全仓格式、相关严格 Clippy、三语站点和六个正文视口复跑通过。证据为 `target/tmp/observability-parity/query-pgsql-constraints-cancellation-{baseline,verified,docs}.log`。

### 出站重定向的 Host

固定 Laravel HTTP Client、Guzzle 7.10.0 和 PSR-7 2.8.0 的实际请求构建覆盖同源与跨源、非默认端口、默认端口和 IPv6。首跳读取应用指定的 `Host`，下一跳根据目标地址重新生成。证据为 `target/tmp/observability-parity/telescope-redirect-host-upstream.log`。Rust 前态在同源回环请求中继续发送首跳的自定义主机，证据为 `telescope-redirect-host-baseline.log`。 [固定重定向中间件](https://github.com/guzzle/guzzle/blob/7.10.0/src/RedirectMiddleware.php) [固定 PSR-7 请求重建](https://github.com/guzzle/psr7/blob/2.8.0/src/Utils.php#L159-L193)

重定向现在清除旧的 `Host`，由原有传输根据目标地址生成。诊断快照同步保存已有或根据 URL 得到的 `Host`，固定地址校验仍检查实际请求的头部。真实回环 HTTP 通过 63 组跳转，验证线上目标、响应事件和显式主机头的更新。Telescope 用 SQLite、PostgreSQL 18.7、MySQL 8.4.13 读取同源与跨源条目的头部。框架客户端、选项和 Sink 合计 39 项，Telescope Provider 32 项通过，独立 Redis 观察项按环境条件跳过。隔离快照格式、相关库与测试的严格 Clippy、三语文档构建及桌面和移动视口通过。证据为 `target/tmp/observability-parity/observability-host-and-{pulse-ignore-macos,ignore-docs}.log`。

### 出站请求的原始 JSON 形状

固定 PHP 8.5.12 的 Laravel HTTP Client 和 Telescope `ClientRequestWatcher::input` 验证，`withBody` 和连接失败都按关联数组解码原始 JSON。空对象或键从 0 开始按顺序连续的对象表现为数组，逆序数字键和带前导零的键保留。结构化请求可携带显式的嵌套对象，保留其对象形状。上游探针为 `target/tmp/observability-parity/telescope-client-request-shape-upstream.log`。 [固定 Laravel Request](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Client/Request.php#L160-L196) [固定 Telescope Watcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ClientRequestWatcher.php#L194-L230)

Rust 前态在真实 HTTP 发送后仍把原始正文中的连续数字键和空容器写成对象。当前仅在用实际缓冲正文生成诊断载荷时复用响应已有的 PHP 数组形状转换，在转换前按原键路径脱敏。结构化 JSON 继续保留显式对象。实际回环检查两条请求上线的字节一致，在 SQLite 中分别核对原始 JSON、结构化对象、连接失败诊断及嵌套键脱敏。macOS Provider 18 项通过，隔离快照格式、相关严格 Clippy、三语站点构建及六组桌面／移动通过。Docker Engine 短时无响应，恢复后用同一测试二进制在 PostgreSQL 18.7、MySQL 8.4.13 分别通过相同入库用例，Redis 8.10.3 观察回归通过。证据为 `target/tmp/observability-parity/telescope-client-request-shape-{macos-baseline,macos-local,matrix,docs}.log`。其他平台和发布组合另行验收。

### 出站响应内容形状与大小限制

固定 PHP 8.5.12 的真实 PSR 响应和 `ClientRequestWatcher::response` 确认，`0` 在 HTML 和 JSON 标量回退时为 `Empty Response`，`text/plain` 保留字符串，302 优先报告目标地址。关联式 JSON 解码会把空对象以及从 0 开始且按顺序排列的数字键对象变成数组。逆序和带前导零的对象键保留。上限按千字符比较，整数、带小数的数字和数值文本均可设置。证据为 `target/tmp/observability-parity/telescope-client-response-shape-upstream.log`。 [固定 ClientRequestWatcher](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ClientRequestWatcher.php)

Rust 响应诊断先按原始键脱敏，再递归保持上游 JSON 输出形状。真实回环 HTTP 与 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各验证 11 项入库，包含 40 个字符时保留、41 个字符时清除及多字节对照。默认 Provider 回归 17 项通过，独占 Redis 项按条件跳过。隔离快照全仓格式与相关严格 Clippy 通过。其他平台与 Release 继续验收。最终夹具修改后同一三库矩阵复跑通过。证据为 `target/tmp/observability-parity/{telescope-client-response-shape-macos-verified,telescope-client-response-shape-final,observability-response-restart-verified}.log`。

#### 含引号参数的纯文本媒体类型 {#plain-response-media-type}

以 `a8a1cce70` 所含的数据库诊断改动和 `fa485da85` 的隔离源码核对响应分类。固定 Telescope 的入站与出站观察器对 `text/plain` 使用忽略大小写的前缀判断。PHP 8.2.8 的字节探针确认带非 ASCII 引号参数仍能识别。OpenRust 旧版在实际入站请求和回环出站 HTTP 中均把这类响应记为 `HTML Response`。两侧现共享原始媒体类型前缀的比较，相关回归覆盖 JSON、HTML、重定向和正文大小上限。 [固定入站观察器](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/RequestWatcher.php) · [固定出站观察器](https://github.com/laravel/telescope/blob/39a8ea8ad79915df6c3ac9b4e72659ade808eba3/src/Watchers/ClientRequestWatcher.php) · [HTTP 字段值与参数](https://www.rfc-editor.org/rfc/rfc9110.html#section-5.5)

Rust 1.99.0 的 Docker Desktop Linux x86_64 `openrust-telescope` Provider 目标发现 48 项。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的实际应用 HTTP、出站 TCP 和诊断仓储分别通过三项，核对入站和出站的纯文本、原有大小限制、HTML 对照及布尔上限。Windows x64 严格 Clippy、Rust 格式、三语站点和双前缀的 12 项桌面和移动浏览器检查通过。日志位于 `target/tmp/artisan-db-sqlsrv/telescope-content-type/`。

### Linux 前台调度用户

以 27e4bb00c 为基线，Rust 1.95.0 在 Windows x64 Docker 的 Linux AMD64 Debian 容器通过真实 schedule:run。非交互 sudo 1.9.13p3 以 nobody 执行 /usr/bin/id，输出文件内容为 nobody，真实文件 UID 与该账户相同。定向 scheduling Clippy 和格式通过。日志位于 target/tmp/scheduler-linux-user。后台钩子、Redis、命令环境和同一进程场景下的 Telescope 持久化继续验收。

同一 Linux AMD64 环境再以 SQLite 实测 Telescope。已有用例核对有效时区、显式时区和空值；新增用例从真实 schedule:run 以 nobody 启动 /usr/bin/id，并确认 Telescope 实际存储 user 与 output 均为 nobody。复验首轮因归档文件时间触发旧二进制而执行零项，刷新隔离源码时间后定向通过 1 项，provider 严格 Clippy 通过。同一框架测试二进制连隔离 Redis 8.12.0 实际通过双进程重叠、选举和中断用例。后台用户钩子与环境传播仍待 Linux 联合复验。

### Linux 后台调度用户与 Redis 锁

以 27e4bb00c 隔离源码构建独立应用探针，Rust 1.95.0、Linux AMD64 Debian、sudo 1.9.13p3 与 Redis 8.12.0。真实 schedule:run 派生 schedule:finish。外部命令与完成钩子均以 nobody 执行，两个输出文件的 UID 都与该账户一致。钩子从显式 --env=matrix 加载 .env.matrix，读到区分于默认环境的值。命令在门闩等待时 Redis 中存在互斥键，第二个调度进程跳过任务。解除门闩后钩子执行，Redis 键归零。探针、复跑脚本及日志位于 target/tmp/scheduler-linux-user，验收容器退出。

### Windows 视图路径回归

固定源码 `ddf6b905cd64d063ada5339a3b2df9b1e4427f93` 的 Windows x64 原生 Provider 回归发现，测试把视图路径限定为 Unix 分隔符。固定 Telescope 的 ViewWatcher 保留原路径分隔符，夹具改为使用平台原生路径核对实际入库值。Rust 1.95.0 复验通过 38 项，独占 Redis 观察用例仍需专用环境，本次跳过 1 项。首次复跑因磁盘停线退出，随后复用原验收工作流完成。日志为 `target/tmp/telescope-win/provider-windows-native-path-retry.log`。

同一 Windows x64 Provider 二进制在独占 Redis 8.12.0 容器补验先前跳过的观察用例。定向运行 `--ignored --exact native_redis_commands_preserve_connection_parameters_and_elapsed_time`，实际 HTTP 触发 SET、GET 和 DEL，验证命令参数、连接名和耗时均写入。验收通过 1 项，临时容器已停止。日志为 `target/tmp/telescope-win/provider-windows-redis.log`。

同一 Windows x64 Provider 二进制在隔离 PostgreSQL 18.7、MySQL 8.4.13 各完成三项出站 HTTP 观察复验。每个用例使用新建数据库，分别核对原始请求 JSON 的 PHP 数组形状、真实响应的形状与大小上限，以及 JSON／表单／查询参数脱敏和 SQL 观察。部分启动因磁盘停线中止，空间恢复后定向补验，六项均通过。日志为 `target/tmp/telescope-win/client-watchers-*.log`。

同一 Windows x64 Provider 二进制在隔离 PostgreSQL 18.7 与 MySQL 8.4.13 各通过 `native_event_gate_notification_model_view_and_dump_sources_are_observed`。两库均验证实际渲染的视图路径使用 Windows 分隔符入库，并通过事件、授权、通知、模型与 Dump 的观察回归。日志为 `target/tmp/telescope-win/view-watcher-postgres.log` 和 `view-watcher-mysql.log`。

同一 Windows x64 Provider 二进制在 PostgreSQL 18.7 和 MySQL 8.4.13 各通过请求视图与路由绑定、身份快照两项专项。各用例使用独立数据库，验证请求诊断保留实际渲染视图和显式绑定，身份快照复用当前请求已经解析的身份，并验证请求间隔离。日志为 `target/tmp/telescope-win/request-watchers-*.log`。

同一 Windows x64 Provider 二进制在 PostgreSQL 18.7 和 MySQL 8.4.13 各通过数据库 Worker 与批量派发、同步任务与终态更新两项验收。每项使用独立数据库，核对 Worker 尝试与 Artisan 记录的隔离，以及同步任务在原批次内记录载荷和终态。首轮调用了正在修改的工作树数据库包装器，测试因缺少旧环境变量而退出。改用同一固定快照的包装器后四项通过。日志为 `target/tmp/telescope-win/job-watchers-fixed-*.log`。

同一 Windows x64 Provider 二进制使用数据库缓存时，在隔离 PostgreSQL 18.7 与 MySQL 8.4.13 各通过两项暂停与恢复验收。SQLite 搭配独占 Redis 8.12.0 缓存同样通过两项。实际 Artisan 和 HTTP 核对缓存标记变化、暂停期间抑制记录及恢复后写入。Redis 临时容器已回收。日志为 `target/tmp/telescope-win/pause-*.log`。

同一 Windows x64 Provider 二进制在 PostgreSQL 18.7 和 MySQL 8.4.13 各通过三项 Artisan 验收。每项使用独立数据库，验证小数小时保留期的记录清理、异常记录保留、list 与 show 的 UTC 相对时间，以及批次和游标过滤。日志为 `target/tmp/telescope-win/prune-console-*.log`。

Windows x64、Rust 1.95.0 补验 PostgreSQL 扩展 DDL 的 QueryWatcher 来源。实际 HTTP 路由经公开 Schema Builder 调用 ensure_extension_exists，验证采集的 SQL 指向应用文件与调用方法的精确行号。watchers 默认环境报告 21 项通过，PostgreSQL 18.7 专项通过。首次 PostgreSQL 专项发现测试的行号取到了格式化后的接收者行，拆开 Future 创建和等待后通过。日志位于 target/tmp/moderation-win-02f9871d9/telescope-schema-extension-*.log。

Windows x64、Rust 1.95.0 在 PostgreSQL 18.7 的隔离 schema 补验类型清理归因。QueryWatcher 将目录读取和 DROP TYPE 两条 SQL 归到 drop_all_types 调用行，将随后确认类型已清空的目录读取归到 get_types 调用行。首轮漏列后续目录读取的预期行，补齐后 PostgreSQL 专项通过。Windows 默认 Watchers 套件报告 21 项通过，真实 MySQL 8.4.13 批量清理专项通过。日志位于 target/tmp/moderation-win-02f9871d9/telescope-schema-types-*.log。

Windows x64、Rust 1.95.0 补验 Eloquent chunk_map 的 SQL 来源。真实 HTTP 路由读取两个模型，三条分批查询均归到公开调用行，映射回调各自执行的一条查询归到回调内的调用行。原有 each_by_id 的三条跨批 SQL 归因继续通过。Watchers 默认套件报告 21 项通过，独立 PostgreSQL 18.7 与 MySQL 8.4.13 各通过 1 项专项。日志位于 target/tmp/moderation-win-02f9871d9/telescope-chunk-map-*.log。

Windows x64、Rust 1.95.0 补验 Eloquent lazy_by_id_desc。实际 HTTP 路由按主键降序逐页读取两条记录，两次读取和结束探测共三条 SQL 均归到游标创建行。穿插在两次轮询之间的独立查询归到自身调用行。Watchers 默认套件报告 21 项通过，真实 PostgreSQL 18.7 与 MySQL 8.4.13 各通过 1 项专项。日志位于 target/tmp/moderation-win-02f9871d9/telescope-descending-*.log。

### Windows x64 Release 的数据库调用来源复验

复用 `97c136144` 批次中采用 Cargo Git checkout 路径重映射的 Windows x64 Release Watchers 制品。SQLite 执行 19 项适用用例，全部通过。PostgreSQL 18.7 的事务约束时机和 MySQL 8.4.13 的批量 Schema 清理各通过一项真实数据库专项，包含重映射后调用来源的文件与行号检查。首轮夹具漏传历史构建要求的 PostgreSQL 环境变量，MySQL 夹具的库名也与该构建约定不符。补齐变量并在独占 MySQL 实例建立预期数据库后通过。日志见 `target/tmp/telescope-release-win-97c136144/watchers-release-git-full-sqlite.log` 和同目录的 `watchers-release-git-ddl-*.log`。最终交付快照按发布矩阵复验。

同一 Windows x64 Release Watchers 制品进一步连接隔离 PostgreSQL 18.7 和 MySQL 8.4.13。每库执行 20 项适用用例，全部通过。覆盖请求脱敏、HTTP Client 流、Gate 调用来源、Watcher 应用隔离，以及 Eloquent 模型写入、分页、分批、关系与 Schema 的 SQL 归因。每库仅排除另一数据库专属的 DDL 用例。MySQL 首轮夹具的建库命令受 PowerShell 参数引号影响，改用标准输入传递 SQL 后整组通过。日志为 `target/tmp/telescope-release-win-97c136144/watchers-release-git-full-{pg,mysql}.log`。

## Worker 控制缓存键

框架 `queue/worker_control.rs` 的重启通知、全局暂停和指定队列暂停分别采用 `framework/queue/restart`、`framework/queue/paused` 和 `framework/queue/paused:{connection}:{queue}`，去掉原 `openrust:queue:restart`、`openrust:queues:paused` 和 `openrust:queue:paused:…` 中的品牌段。这三项是框架内部缓存协议。运行中的命令和 Worker 使用同一套键，按未发布项目规则无需转换历史值。Telescope 的 CacheWatcher 同步使用新重启键，保留其上游互操作过滤键和必要的包路径识别。

Windows x64、Rust 1.95.0 的 Telescope Provider 定向测试从 HTTP 路由写入并回读重启信号，同时核对 CacheWatcher 只记录夹具业务缓存。SQLite 队列的独立 Artisan 进程通过指定队列及全局暂停与恢复、优雅重启验收。品牌检查通过并记录 51 处必要保留项。日志位于 target/tmp/moderation-win-02f9871d9/worker-cache-branding-*.log。

## 验收夹具命名

HTTP 和安装脚本的临时目录名、Windows 调度夹具的用户值和上传夹具的 multipart 边界移除旧品牌段。这些值由夹具自行创建和消费。采集器识别第一方依赖时保留真实 `openrust-*` 包名，安装保留实际迁移路径和 crate 导入，容器验收保留用于确认资源归属的共享标签。

Windows x64、Rust 1.95.0 的 Provider 套件通过 38 项，外部 Redis 专项按定义忽略。实际根应用的 `telescope:install` 和 `telescope:publish` 通过，重复安装保留应用自定义。Chrome 158 的桌面和手机视口通过真实服务和 Worker 的仪表板验收，禁用模式未写入 HTTP 条目。首轮浏览器报错掩盖了 Worker 栈溢出。夹具同步等待 Worker 和浏览器轮询，并按正式入口使用 16 MiB MSVC 栈后通过。两个 Python 入口在项目内创建临时目录。品牌检查通过，日志位于 target/tmp/moderation-win-02f9871d9/telescope-fixture-branding-*.log。

同一批次的 Windows Provider 二进制补验隔离 Redis 8.12.0，命令参数与耗时采集、两项暂停与恢复检查、缓存观察与采集器生命周期共四项通过。生命周期测试通过 HTTP 写入和读取新队列重启键，CacheWatcher 记录仍仅包含业务键。首轮共用 Redis 逻辑库，暂停测试留下的状态导致后续生命周期用例采集零条。复验每项使用独立逻辑库，两轮容器均已回收。日志位于 target/tmp/moderation-win-02f9871d9/telescope-provider-redis-{current,isolated}.log。

## PostgreSQL 扩展 DDL 来源

Windows x64 和 Rust 1.95.0 使用项目验收脚本启动隔离 PostgreSQL 18.7。真实 HTTP 路由调用 `Schema::connection("test").ensure_extension_exists("plpgsql", None)`，Telescope 仓储记录实际 `CREATE EXTENSION IF NOT EXISTS` 语句及应用调用的文件和行号。首轮迁移因测试应用缺少 `app.locale` 失败，补入 `en` 后扩展 DDL 和已有事务约束时机两项通过。日志位于 `target/tmp/validation-date-width/telescope-postgres-extension-final.log`。此项使用 PostgreSQL 自带的 PL/pgSQL 扩展。[固定 Schema Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Schema/Builder.php#L700)

Windows x64、Rust 1.95.0 的完整 Watcher 测试组复验发现，出站客户端边界用例的独立测试应用也缺少 `app.locale`，导致三库迁移均在启动时失败。补入 `en` 后，SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 分别执行 19、21 和 20 项适用用例，全部通过。测试运行器每库报告 22 项，其中仅针对其他数据库的用例按条件提前返回。日志位于 `target/tmp/validation-date-width/telescope-watchers-*-final.log`。

复用 `f61af25af` 的 Linux AMD64 Release 应用，在独立 Artisan 进程中运行 `inspire`，随后从 SQLite 读取 Telescope 命令记录的 UUID 和内容。真实 HTTP 请求在路由缓存前后均返回同一 UUID 和完整命令内容，退出码为 0。无授权规则的生产环境对同一 UUID 返回 403，响应未包含记录 UUID 或命令。日志见 `target/tmp/pulse-telescope-linux-release/release-telescope-command.log`。

同一 Linux AMD64 Release 应用在独立 SQLite 库通过保留期清理验收。用真实 Artisan 生成两条命令记录，将其中一条和一条异常夹具回填为历史时间。`telescope:prune --hours=.5 --keep-exceptions` 删除一条历史命令，近期命令与历史异常均保留。随后缓存路由并启动新 HTTP 进程，近期命令详情返回 200，已清理命令详情返回 404，无授权的生产请求仍返回 403。日志见 `target/tmp/pulse-telescope-linux-release/release-telescope-prune.log`。

同一 Linux AMD64 Release 应用在 PostgreSQL 18.7 与 MySQL 8.4.13 上通过独立 Artisan 清理验收。两库分别从空库迁移，以 `inspire` 生成近期命令，再写入历史命令和历史异常及各自标签。`telescope:prune --hours=.5 --keep-exceptions` 删除一条历史命令并级联删除其标签，近期命令和历史异常及异常标签均保留。第二次执行报告删除零条。日志见 `target/tmp/pulse-telescope-linux-release/release-telescope-prune-{pgsql,mysql}.log`。

复用 `f61af25af` 的 Linux AMD64 Release 制品，在 Debian Bookworm 容器内对隔离应用源码执行 `telescope:install` 和 `telescope:publish`。检查配置模块与 Provider 各注册一次，重复安装和普通发布保留应用定制。`telescope:publish --force` 恢复内嵌配置模板，定制 Provider 和注册文件逐字节保留。验收覆盖源码脚手架和配置发布，安装后重新编译的目标应用仍按交付矩阵验收。日志见 `target/tmp/pulse-telescope-linux-release/release-telescope-install.log`。

在 `f61af25af` 的隔离源码上实际执行 `telescope:install`，用 Rust 1.95.0 重新构建 Linux AMD64 Release 应用。新制品 SHA-256 为 `8101157252d7810aa8d388e680f21bc056fb7a56407ac2b7989792958864ec84`。从空 SQLite 执行六项迁移。生成的 Provider 在本地记录 `inspire`，生产环境按默认筛选规则不记录同一成功命令。路由缓存前后，本地 HTTP 详情均读到 SQLite 中同一条记录，无授权的生产请求均返回 403。日志见 `target/tmp/pulse-telescope-linux-release/release-telescope-installed-{build,runtime}.log`。

安装后重建的 Linux AMD64 Release 制品使用独立 SQLite 和 Redis 8.12.0 缓存，通过多次独立 Artisan 进程验证 `telescope:pause` 与 `telescope:resume`。首次 `inspire` 写入一条记录，两次暂停后执行 `inspire` 的累计记录均为一条，两次恢复后累计记录分别为两条和三条。日志见 `target/tmp/pulse-telescope-linux-release/release-telescope-pause.log`。
