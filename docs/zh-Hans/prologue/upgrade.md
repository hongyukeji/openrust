# 升级指南

## 升级到指定源码版本 {#source-upgrade}

记录应用当前源码提交并选定要升级到的 OpenRust 源码提交，在独立检出目录准备目标源码。应用使用 `vendor/openrust-framework/` 中的框架，同一检出目录附带升级指南和 `CHANGELOG.md`。核对起始提交到目标提交之间的变化及中间迁移，迁移时保留应用启用的功能和配置。

在 PATH 中配置 Node.js 和 Cargo，然后从目标检出的应用根目录运行以下命令，定位其文档目录。

```sh
node .agents/skills/upgrading-openrust/scripts/docs-path.mjs
```

打开返回目录下的 `zh-Hans/prologue/upgrade.md`。英文和繁体中文分别位于 `en` 和 `zh-Hant`。使用编码代理时，可要求它按 `upgrading-openrust` 技能将应用升级到指定提交。对于早期检出，从目标检出将该技能的整个目录复制到 `.agents/skills/`，并在应用的 `AGENTS.md` 中登记。

应用迁移后，按预定功能组合检查格式、Clippy 和测试。运行 `./artisan route:list`，Windows 使用 `artisan.bat route:list`，核对路由后通过 HTTP 验证。

## 原生 Rust API 命名

应用与扩展的 Rust 调用统一使用 `with_routing`、`handle_command`、`get_facade_root`、`Db`、`Url` 等原生命名。当前预发布源码只维护一套名称，不长期保留 camelCase 别名。同步重建生成的 Rust 代码和自定义 trait 实现。JSON 键、队列载荷、事件字符串、CLI 名称、数据库内容与既有模板表达式保持契约，不对存量数据做文本替换。见 [API 命名与检查](../reference/api.md)。

## 从 v0.x 源码迁移

将[默认事务](../database/getting-started.md)回调和返回值的显式类型标注从 `DatabaseResult<T>` 改为 `openrust::Result<T>`。显式返回数据库错误时使用 `Err(error.into())`，通过 `error.downcast_ref::<DatabaseError>()` 检查具体错误。`Connection::transaction` 仍返回 `DatabaseResult<T>`。

在应用作用域内，使用 `queue::manager()` 直接取得 `Inject<QueueManager>`，移除调用后的 `?`。需要 `Arc` 或处理解析错误时，使用 `queue::QueueFacade::manager()?`。`default_connection()` 现返回 `&str`，要在管理器释放后保留名称可调用 `.to_owned()`。自定义[队列](../digging-deeper/queues.md)驱动构造 `QueueMetrics` 时须填写 `approximate`，精确计数可用 `..Default::default()`。

原先向 `queue::validate` 传入配置仓储的代码，请改传 `openrust::config::queue::Queue` 的引用。依赖自动启动检查的应用无需显式调用。请核对 `booted` 中的修改，确保默认连接存在、驱动已注册且表名有效。

将 Artisan 测试结果的显式类型标注从 `TestCommand` 改为 `TestCommandResult`。`TestCommand` 现在用于在执行前配置测试命令、应答和信号。 [控制台测试](../testing/console-tests.md)

在 `assert_json_matches` 的具名回调中导入 `openrust::testing::AssertableJson`，去掉类型的生命周期参数。给 `assert_json_with` 的可变回调标注类型或用 `from_value`、`from_response` 创建夹具时，导入 `openrust::testing::PhpAssertableJson`。 [JSON 断言](../testing/http-tests.md#native-json-matches)

在集成测试中导入 `MakesHttpRequests` 或测试 Prelude，在 `Application` 上调用 `app.get(path).await`。按服务键解析时，将 `app.get::<T>(key).await` 改为 `app.make_named::<T>(key).await`。 [HTTP 测试](../testing/http-tests.md)

原来通过 `view_data(Some(key))` 或 `view_data(None)` 读取的原生视图数据，改用 `response.view_snapshot(Some(key))` 或 `response.view_snapshot(None)`。用 `response.view_data(key)` 借用视图自身绑定中的 JSON 值。 [HTTP 测试](../testing/http-tests.md#native-view-assertions)

原来传入可选参数的 `assert_cookie(name, expected)` 和 `assert_download(expected)` 调用，分别改用 `assert_encrypted_cookie(name, expected)` 和 `assert_download_php(expected)`。原生 `assert_cookie` 和 `assert_download` 接收字符串切片。 [HTTP 测试](../testing/http-tests.md)

原来通过 `assert_redirect_to_route(name, parameters)` 按路由名断言重定向的调用，改用 `assert_redirect_to_named_route(name, parameters)`。`assert_redirect_to_route` 接收已登记的处理器。 [HTTP 测试](../testing/http-tests.md#native-handler-redirect-assertions)

将匹配 `app.encrypter()` 错误的 Rust 代码迁移到 `openrust::encryption::KeyError`。`APP_KEY` 和 `APP_PREVIOUS_KEYS` 中以 `base64:` 开头的密钥须使用标准 Base64，并在需要时保留填充字符。修正编码时应保留已有数据使用的解码后密钥字节。 [应用加密](../security/encryption.md#application-encrypter)

应用 Builder 的 `with_schedule` 现在接收调度对象与最终配置。已有接收单个参数且返回 `Result` 的回调改用 `with_schedule_fallible`。 [任务调度](../digging-deeper/scheduling.md)

已有接收应用和 Artisan 输出的 `schedule.call(|app, output| …)` 改用 `schedule.call_with_output(|app, output| …)`。使用类型化依赖注入的异步函数或闭包由 `schedule.call` 登记。 [任务调度](../digging-deeper/scheduling.md)

已有接收应用和控制台输出的调度钩子改用 `before_io`、`after_io`、`on_success_io` 和 `on_failure_io`。对应的类型化完成钩子接收 `Event<TaskResult>`。 [任务钩子](../digging-deeper/scheduling.md#task-hooks)

需要沿用进程内 Artisan 调度时，改用 `schedule.command_args(name, args)`。用 `schedule.command(line).args(args)` 调度命令，测试环境之外会启动独立进程。将 `schedule.exec(program, args)` 改为 `schedule.exec(program).args(args)`。

已有接收 `&Application` 的同步调度条件改用 `when_app` 和 `skip_app`。`when` 和 `skip` 现在接收异步谓词。

手工构造的载荷从 `schedule.job(payload, queue, connection)` 迁移到 `schedule.job_payload(payload, queue, connection)`。类型化任务用 `schedule.job(job)`，需要覆盖路由时链式调用 `on_queue` 或 `on_connection`。

部署前，将 `APP_URL` 设置为公开 URL。默认主机策略接受该 URL 的主机及其子域。应用服务于其他域名时，请配置 `trust_hosts`，并通过 HTTP 验证反向代理和健康检查使用的主机名。 [可信主机](../the-basics/requests.md#configuring-trusted-hosts)

应用骨架在 `app/models/user.rs` 中将 `User.id` 声明为 `u64`。采用该模型时，引用其主键的 Rust 参数和字段也使用 `u64`。自定义输入提供的有符号值应先通过 `u64::try_from` 转换，再用作用户 ID。

迁移匹配 `http::RequestValue` 的代码时，为 `Request::all`、`Request::only` 或 `Request::field` 读取的 JSON 数值字段处理 `RequestValue::Number` 分支。使用 `as_number()` 读取精确数字并进行整数或浮点转换。 [请求输入](../the-basics/requests.md#retrieving-all-input-data)

匹配 `validation::InputValue` 的自定义验证规则也需要处理其 `Number` 分支。规则需要读取提交的数位时，使用 `as_exact_number()`。 [自定义验证规则](../the-basics/validation.md)

对于 PostgreSQL 查询结果，将读取 UUID、数值或日期时间列的 `String` 字段改为对应的 Rust 类型。调用方需要文本时，在 SQL 中用 `::text` 转换结果列。 [数据库查询](../database/getting-started.md#sql-templates)

表查询和模型查询的 `to_sql()` 返回 `Sql`。需要 SQL 文本时使用 `to_sql()?.text()`，需要拥有所有权的字符串时再调用 `.to_owned()`。将 `to_sql_with_bindings()` 改为 `to_sql()`，通过 `Sql::bindings()` 读取绑定值。SQL 快照改用对应连接的占位符。 [SQL 预览](../database/queries.md#binding-categories)

PostgreSQL 默认使用原生驱动。池化连接默认使用无名语句。使用原生驱动处理 PostgreSQL 服务端错误时，从 `DatabaseError::Postgres` 读取 SQLSTATE。 [PostgreSQL 连接](../database/getting-started.md#direct-connection-alias)

池化 PostgreSQL 连接不再因显式设置 `native_driver=true` 而启用具名语句。只有在连接池支持具名语句时，才将 `statement_cache_capacity` 设为正数。

MySQL 和 MariaDB 使用 `mysql_async`，PostgreSQL 使用 `tokio-postgres`。请从连接配置、URL 和 `read`、`write`、`direct` 覆盖项移除 `native_driver=false`。框架会在创建连接池前拒绝该选项。

框架运行时不再依赖 SQLx。通过 `Row` 读取结果，使用 `DatabaseError::as_server_error()` 获取服务端诊断。断连检测器不再识别外部 SQLx 错误。

类型化查询的 `update()` 或 `delete()` 影响零行时，不会让后续读取切换到写库，也不会清除之前写入产生的粘性状态。请直接使用框架的 `QueryResult`，不再转换 SQLx 驱动结果。

导出和恢复 Schema 快照要求使用原生写连接。MySQL 和 MariaDB 跨连接子查询的两端都要使用原生驱动，且服务器端点必须匹配。

请从 PostgreSQL 连接配置和 URL 中删除 `emulate_prepares`。设置为 `true` 会返回配置错误。需要无名语句时，使用原生驱动并设置 `statement_cache_capacity=0`，参数仍单独绑定。启用 `pooled=true` 时须移除 `native_driver=false`，否则连接配置会被拒绝。

请从应用环境中移除 `DB_MYSQL_NATIVE_DRIVER`。MySQL 和 MariaDB 默认使用原生驱动。

MySQL / MariaDB: Unix 套接字连接必须使用原生驱动、UTF-8 路径并显式设置 `ssl_mode=disabled`。需要 TLS 时请使用 TCP。

SQLite 仅使用 `rusqlite`。请移除 `DB_SQLITE_NATIVE_DRIVER` 和 SQLite 连接配置及 URL 中的 `native_driver`。原生 SQLite 错误可通过 `DatabaseError::Sqlite` 处理，常见约束错误可用与驱动无关的判断方法。 [SQLite 配置](../database/getting-started.md#configuration)

将 `transaction.typed_query::<DB>(sql)` 改为 `transaction.query(sql)`，通过框架 `QueryParameter` 绑定参数。PostgreSQL 整数范围可用 `int4range($1, $2)` 和两个 `i32` 参数构造。

已移除 `TypedConnection::native_pool`。`connection.close().await` 阻止所有副本借出新连接并等待已借连接归还。`connection.disconnect()` 允许下次查询重建连接池，但不能撤销管理器关停。

`DatabaseError` 的 `Driver`、`Postgres`、`Mysql` 和 `Sqlite` 变体新增 `server` 字段。模式匹配请使用 `..`，通过 `error.as_server_error()` 读取诊断，替代驱动类型向下转换。

请直接匹配 `DatabaseError::Encode { .. }` 和 `DatabaseError::Decode { .. }`，不再从 `Driver.source` 拆解 SQLx 转换错误。

请从 `openrust::db` 而非 SQLx 导入 `AssertSqlSafe`、`SqlSafeStr` 和 `SqlStr`。连接与事务查询、`initialize` 和 `escape` 现在使用框架 SQL 类型。

Windows 用户请移除 `unix_socket` 并配置 TCP 主机和端口。MySQL、MariaDB 和 PostgreSQL 现在会在构造连接时拒绝非空的 Unix 套接字路径。

`Driver.source` 改为装箱的标准错误，不再公开 `sqlx::Error`。服务端错误码请用 `as_server_error()` 获取，I/O 失败请匹配 `DatabaseError::Io { source, .. }`。

原生 `Query` 现在与其他驱动一样，需要显式开启断连重试。请检查依赖自动重放的调用。

将 `Transaction::native` 和 `NativeConnection` 替换为 `Transaction::query`，托管语句参与查询日志和事务回滚。

将 `TypedConnection<DB>` 替换为 `Connection`，移除 `.typed::<DB>()`。将 `TypedQuery<DB>` 替换为 `Query`，删除 `TypedQueryBackend` 约束。

`Query::select` 和 `select_one` 现在返回 `Vec<Row>` 和 `Option<Row>`。请将 `row.get::<T, _>(name)` 改为 `row.try_get::<T>(name)?`。

使用 `Query::scalar::<T>()` 读取单列结果，并为自定义结果类型实现 `QueryDecode`。调用 `scalar::<Option<T>>()` 时，无记录返回 `None`，SQL `NULL` 返回 `Some(None)`。结果行包含多列时返回 `DatabaseError::InvalidScalar`。

`Query` 的 `cursor`、`each` 和所有 `RETURNING` 方法均使用框架 `Row`。请在 SQL 中显式转换 PostgreSQL 专有类型：范围使用 `bounds::text AS bounds`，含空值的整数数组使用 `to_jsonb(numbers) AS numbers`，分别通过 `row.try_get::<String>("bounds")?` 和 `row.try_get::<serde_json::Value>("numbers")?` 读取。

在 `Connection::query` 或 `Transaction::query` 中使用 `PgTextArray(&tags)` 绑定 PostgreSQL `text[]`。普通字符串列表仍绑定为 JSON。`None::<PgTextArray>` 表示带类型的 SQL `NULL`，与空数组不同。SQLite 和 MySQL 不接受 `PgTextArray`。

移除 `TypedQuery::select_result_sets` 和 `TypedResultSet<DB>`。改用 `connection.query(sql).select_result_sets().await?`，事务上也使用相同写法。每个 `ResultSet` 提供 `rows` 和 `result`，通过 `row.try_get::<T>(name)?` 读取列，通过 `result.rows_affected()` 获取影响行数。

`Query` 的 `statement`、`insert` 和 `unprepared` 现在返回框架的 `QueryResult`。用 `rows_affected()` 读取影响行数，用 `last_insert_id()?` 读取 SQLite 或 MySQL 生成的 ID。PostgreSQL 在此处返回 `None`，请使用 `RETURNING`。

SQLite 可通过 `ConnectionConfig::sqlite` 接收类型化的 `SqliteOptions`。将连接转换为配置值，放入 `database.connections`。 [SQLite 配置](../database/getting-started.md#configuration)

PostgreSQL 可使用 `ConnectionConfig::postgres` 和 `PostgresOptions` 配置连接。将结果转换为连接配置值后放入 `database.connections`。 [PostgreSQL 配置](../database/getting-started.md#configuration)

MySQL 和 MariaDB 的 TCP 连接默认使用 `mysql_async`，适用于 Artisan 迁移和托管 MySQL 测试库。原生驱动错误可通过 `DatabaseError::Mysql` 处理，常见约束错误可用与驱动无关的判断方法。 [MySQL 和 MariaDB 配置](../database/getting-started.md#configuration)

已移除 `TypedConnection::acquire`。通过 `Db::default_connection()` 或 `Db::connection(Some(name))` 取得连接后调用 `query` 或 `begin`。 [托管会话](../database/getting-started.md#native-sqlx-access)

向托管查询的 `Query::bind_visible` 传入自定义 `QueryParameter` 时，该类型须实现 `Debug`。参数的调试文本可记录时，可为该类型实现 `Debug`。使用 `bind` 时只记录 Rust 类型。 [SQL 模板](../database/getting-started.md#sql-templates)

`DatabaseError` 的 `Driver`、`Postgres`、`Mysql` 和 `Sqlite` 变体含有可选的查询诊断。只读取 `operation` 和 `source` 的匹配模式需加上 `..`。用 `DatabaseError::query_error()` 读取查询诊断。 [SQL 模板](../database/getting-started.md#sql-templates)

将原有四参数的 `before_executing` 回调迁移到 `before_executing_with_transaction`。`before_executing` 回调现接收 `&QueryInfo`，`Db::before_executing` 向应用的所有连接注册该回调。 [查询回调](../database/getting-started.md#before-executing)

普通 SQL 游标现在在首次成功响应时派发一次 `QueryExecuted`，包括空结果。依赖读取全部数据的代码应在游标读取结束后再执行下一步。 [查询事件](../database/getting-started.md#listening-for-query-events)

按枚举变体匹配托管查询的 `DatabaseError` 时，请使用 `error.original()`。框架错误现在可同时携带原始错误和查询位置。 [数据库诊断](../database/getting-started.md#listening-for-query-events)

原生 SQLite 调用 `Query::insert_returning_id` 时，在插入语句添加 `RETURNING id`。需要 SQLite 连接最近一次插入行号的代码可调用 `insert()` 并读取 `QueryResult::last_insert_id()`。 [SQL 模板](../database/getting-started.md#sql-templates)

准备新的检出目录，对照当前的 `.env.example` 逐项迁移应用设置。按现有启动结构接入应用路由、Provider 和配置。将 `APP_SERVER_HOST` 迁移为 `APP_HOST`，将 `SERVER_PORT` 迁移为 `APP_PORT`，并核对公开的 `APP_URL`。重新构建并部署 `main`。源码命令使用 `./artisan`，部署后使用 `./main artisan`。 [应用生命周期](../architecture-concepts/lifecycle.md)

升级后的应用可用 `DATABASE_URL` 配置默认数据库。更新部署环境中冲突的 `DB_URL`，迁移前用 Artisan 核对所选连接。 [配置](../database/getting-started.md)

调度任务现在默认并发运行。如果后续任务依赖上一个任务的结果，请先登记前置任务并对其调用 `blocking()`。[按顺序运行任务](../digging-deeper/scheduling.md#running-tasks-in-order)

`schedule:run` 遇到任务失败时会先执行其余到期任务，再以状态码 1 退出。请更新依赖该退出码的脚本和监控。独立的 `schedule:work` 每分钟启动新的 Artisan 进程。[运行调度器](../digging-deeper/scheduling.md)

## 保留应用数据

备份数据库和持久化存储。现有数据依赖生产密钥时保留该密钥。用旧环境的副本验证加密数据、Cookie 和会话。对照当前迁移核对数据库结构和迁移账本，在副本先执行迁移及应用自己的数据转换。 [迁移](../database/migrations.md) · [加密](../security/encryption.md)

## 验证部署

使用锁文件构建新产物，在预发布环境验证 `/up`、应用路由、Artisan 和启用的队列 worker。核对部署后的视图、翻译和公共文件路径。保留上一版二进制和部署设置。旧二进制无法读取新数据库结构时，回滚应用须配合数据库恢复或已验证的逆向迁移。 [部署](../getting-started/deployment.md)
