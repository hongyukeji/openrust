# Upgrade Guide

## Upgrade from a selected source revision {#source-upgrade}

Record the application's current source revision and choose the OpenRust source revision to upgrade to. Prepare the target in a separate checkout. The application uses the framework under `vendor/openrust-framework/`, and the same checkout supplies its upgrade guide and `CHANGELOG.md`. Review changes from the starting revision through the target, including any intermediate migrations, and carry forward the application's enabled features and settings.

With Node.js and Cargo on your PATH, run this command from the target checkout's application root to locate its documentation directory.

```sh
node .agents/skills/upgrading-openrust/scripts/docs-path.mjs
```

Open `en/prologue/upgrade.md` in the returned directory. The `zh-Hans` and `zh-Hant` directories contain the two Chinese editions. To use a coding agent, ask it to upgrade the application to the selected revision using the `upgrading-openrust` skill. For an older checkout, copy that skill's entire directory from the target checkout into `.agents/skills/` and list it in the application's `AGENTS.md`.

After applying the changes, check formatting, Clippy and tests with the intended features. Run `./artisan route:list` or `artisan.bat route:list` on Windows to inspect the application's routes before checking them over HTTP.

## Native Rust API names

Update application and extension Rust calls to native names such as `with_routing`, `handle_command`, `get_facade_root`, `Db`, and `Url`. Current pre-release sources use one set of names rather than permanent camelCase aliases. Rebuild generated Rust code and custom trait implementations. JSON keys, queue payloads, event strings, CLI names, database contents, and existing template expressions keep their contracts; do not apply a text replacement to stored data. See [API naming and checks](../reference/api.md).

## Moving from the v0.x source line

Update explicit `DatabaseResult<T>` annotations on [default transaction](../database/getting-started.md) callbacks and their results to `openrust::Result<T>`. Use `Err(error.into())` for an explicit database error and `error.downcast_ref::<DatabaseError>()` to inspect it. `Connection::transaction` still returns `DatabaseResult<T>`.

Within the application scope, use `queue::manager()` without `?` to get `Inject<QueueManager>`. Use `queue::QueueFacade::manager()?` when you need an `Arc` or want to handle a resolution error. `default_connection()` now returns `&str`. Call `.to_owned()` to retain the name beyond the manager’s lifetime. Custom [queue](../digging-deeper/queues.md) drivers constructing `QueueMetrics` must set `approximate` or use `..Default::default()` for exact counts.

If you called `queue::validate` with a configuration repository, pass a reference to the typed `openrust::config::queue::Queue` instead. Applications that rely on automatic startup checks need no explicit call. Check changes made in `booted` for missing default connections, unknown drivers and invalid table names.

Change explicit Artisan test result type annotations from `TestCommand` to `TestCommandResult`. The `TestCommand` type now configures a command before it runs, including prompt answers and test signals. [Console testing](../testing/console-tests.md)

Import `openrust::testing::AssertableJson` in named `assert_json_matches` callbacks and remove any lifetime argument from the type. For explicit type annotations on the mutable `assert_json_with` callback and for fixtures created with `from_value` or `from_response`, import `openrust::testing::PhpAssertableJson`. [JSON assertions](../testing/http-tests.md#native-json-matches)

In integration tests, import `MakesHttpRequests` or the testing prelude and call `app.get(path).await` on `Application`. For named service lookups, replace `app.get::<T>(key).await` with `app.make_named::<T>(key).await`. [HTTP tests](../testing/http-tests.md)

Use `response.view_snapshot(Some(key))` or `response.view_snapshot(None)` to read native data previously accessed via `view_data(Some(key))` or `view_data(None)`. Use `response.view_data(key)` to borrow a JSON value from the local view data. [HTTP tests](../testing/http-tests.md#native-view-assertions)

Rename optional-argument calls from `assert_cookie(name, expected)` to `assert_encrypted_cookie(name, expected)` and from `assert_download(expected)` to `assert_download_php(expected)`. Pass a string slice to the native `assert_cookie` and `assert_download` methods. [HTTP tests](../testing/http-tests.md)

Replace `assert_redirect_to_route(name, parameters)` calls that pass a route name with `assert_redirect_to_named_route(name, parameters)`. Pass a registered route handler to `assert_redirect_to_route`. [HTTP tests](../testing/http-tests.md#native-handler-redirect-assertions)

Update code that matches errors from `app.encrypter()` to use `openrust::encryption::KeyError`. For `APP_KEY` and `APP_PREVIOUS_KEYS` values prefixed with `base64:`, use standard Base64 with padding where required. Correct malformed encodings without changing the decoded key bytes used by existing data. [Application encryption](../security/encryption.md#application-encrypter)

The application builder now calls `with_schedule` with the schedule and final configuration. Rename existing one-argument callbacks that return `Result` to `with_schedule_fallible`. [Task scheduling](../digging-deeper/scheduling.md)

Replace `schedule.call(|app, output| …)` with `schedule.call_with_output(|app, output| …)` when the callback uses the application or Artisan's output. Use `schedule.call` for async functions and closures with typed dependency injection. [Task scheduling](../digging-deeper/scheduling.md)

Scheduling hooks that take the application and console output move to `before_io`, `after_io`, `on_success_io`, and `on_failure_io`. The corresponding typed completion hooks accept `Event<TaskResult>`. [Task hooks](../digging-deeper/scheduling.md#task-hooks)

Use `schedule.command_args(name, args)` to retain the previous in-process scheduled Artisan call. Use `schedule.command(line).args(args)` for a scheduled command that runs in its own process outside the testing environment. Replace `schedule.exec(program, args)` with `schedule.exec(program).args(args)`.

Synchronous scheduler predicates that take `&Application` move from `when` and `skip` to `when_app` and `skip_app`. The `when` and `skip` methods now accept async predicates.

Replace `schedule.job(payload, queue, connection)` with `schedule.job_payload(payload, queue, connection)` for a manually constructed payload. Typed jobs use `schedule.job(job)` and chain `on_queue` or `on_connection` when needed.

Before deploying, set `APP_URL` to the public URL. The default host policy accepts its host and subdomains. For other domains served by your application, configure `trust_hosts` and verify the proxy and health-check hostnames over HTTP. [Trusted hosts](../the-basics/requests.md#configuring-trusted-hosts)

The starter application's `app/models/user.rs` declares `User.id` as `u64`. When adopting the starter model, use `u64` for Rust parameters and fields that reference its primary key. Convert signed values from custom inputs with `u64::try_from` before using them as user IDs.

When migrating code that matches `http::RequestValue`, handle `RequestValue::Number` for JSON numeric fields read through `Request::all`, `Request::only`, or `Request::field`. Use `as_number()` to access the exact number and its integer or floating-point conversions. [Request input](../the-basics/requests.md#retrieving-all-input-data)

Custom validation rules that match `validation::InputValue` must also handle its `Number` variant. Call `as_exact_number()` when the rule needs the submitted digits. [Custom validation rules](../the-basics/validation.md)

For PostgreSQL query results, update any `String` fields that read UUID, numeric, or temporal columns to the corresponding Rust type. If a caller needs a textual projection, cast the column with `::text` in SQL. [Database queries](../database/getting-started.md#sql-templates)

Table and model builders now return `Sql` from `to_sql()`. Use `to_sql()?.text()` where the caller needs SQL text, and call `.to_owned()` when it needs an owned string. Replace `to_sql_with_bindings()` with `to_sql()` and read the values with `Sql::bindings()`. Update SQL snapshots to use the connection's placeholders. [SQL previews](../database/queries.md#binding-categories)

PostgreSQL now uses the native driver by default. Pooled connections use unnamed statements by default. When handling PostgreSQL-specific server errors with the native driver, read the SQLSTATE from `DatabaseError::Postgres`. [PostgreSQL connections](../database/getting-started.md#direct-connection-alias)

For pooled PostgreSQL connections, `native_driver=true` no longer enables named statements by itself. Set a positive `statement_cache_capacity` only if the pooler supports named statements.

MySQL and MariaDB use `mysql_async`; PostgreSQL uses `tokio-postgres`. Remove `native_driver=false` from connection settings, URLs and `read`, `write` or `direct` overrides. The framework rejects this option before creating a pool.

The framework no longer depends on SQLx at runtime. Read results through `Row` and inspect `DatabaseError::as_server_error()` for server diagnostics. The connection loss detector no longer classifies external SQLx errors.

A typed `update()` or `delete()` that affects zero rows does not switch later reads to the writer or clear an earlier sticky write. Use the framework’s `QueryResult` directly instead of converting SQLx driver results.

Schema dumps and restores require native writers. For MySQL and MariaDB subqueries across connections, use native drivers on both connections with matching server endpoints.

Remove `emulate_prepares` from PostgreSQL connection settings and URLs. The value `true` is rejected. Use the native driver with `statement_cache_capacity=0` for unnamed statements with bound parameters. With `pooled=true`, remove `native_driver=false` or the connection configuration will be rejected.

Remove `DB_MYSQL_NATIVE_DRIVER` from the application environment. MySQL and MariaDB now use the native driver by default.

MySQL / MariaDB: On Unix, socket connections require the native driver, a UTF-8 path and explicit `ssl_mode=disabled`. Use TCP for TLS.

SQLite uses `rusqlite` exclusively. Remove `DB_SQLITE_NATIVE_DRIVER` and the SQLite `native_driver` setting from connection options and URLs. Handle native SQLite errors through `DatabaseError::Sqlite` or use the driver-independent error predicates for common constraints. [SQLite configuration](../database/getting-started.md#configuration)

Replace `transaction.typed_query::<DB>(sql)` with `transaction.query(sql)`. Bind framework `QueryParameter` values. For PostgreSQL ranges, use `int4range($1, $2)` with two `i32` parameters.

`TypedConnection::native_pool` was removed. Use `connection.close().await` to stop checkouts on all clones and wait for borrowed connections. `connection.disconnect()` allows new pools on the next query unless the manager has shut down.

The `Driver`, `Postgres`, `Mysql` and `Sqlite` variants of `DatabaseError` gained a `server` field. Use `..` in patterns and replace driver downcasts with `error.as_server_error()`.

Match `DatabaseError::Encode { .. }` and `DatabaseError::Decode { .. }` instead of unpacking SQLx conversion errors from `Driver.source`.

Import `AssertSqlSafe`, `SqlSafeStr` and `SqlStr` from `openrust::db` instead of SQLx. Connection and transaction queries, `initialize` and `escape` now use framework SQL types.

On Windows, remove `unix_socket` and configure a TCP host and port. MySQL, MariaDB and PostgreSQL now reject nonempty Unix socket paths when constructing a connection.

`Driver.source` now holds a boxed standard error instead of `sqlx::Error`. Use `as_server_error()` for server codes and `DatabaseError::Io { source, .. }` for I/O failures.

Native `Query` now honors the same opt-in retry policy as other drivers. Review calls that relied on automatic replay after a disconnect.

Replace `Transaction::native` and `NativeConnection` with `Transaction::query`. Managed statements participate in query logging and transaction rollback.

Replace `TypedConnection<DB>` with `Connection` and remove `.typed::<DB>()`. Use `Query` instead of `TypedQuery<DB>` and remove `TypedQueryBackend` bounds.

`Query::select` and `select_one` now return `Vec<Row>` and `Option<Row>`. Replace `row.get::<T, _>(name)` with `row.try_get::<T>(name)?`.

Use `Query::scalar::<T>()` for a single-column result and implement `QueryDecode` for custom result types. With `scalar::<Option<T>>()`, no row returns `None` and a SQL `NULL` returns `Some(None)`. A result row with multiple columns returns `DatabaseError::InvalidScalar`.

`Query` now yields framework `Row` values for `cursor`, `each` and all `RETURNING` methods. Project PostgreSQL driver-specific types explicitly: use `bounds::text AS bounds` for a range or `to_jsonb(numbers) AS numbers` for an integer array containing nulls. Read these columns with `row.try_get::<String>("bounds")?` and `row.try_get::<serde_json::Value>("numbers")?`.

Bind PostgreSQL `text[]` with `PgTextArray(&tags)` in `Connection::query` or `Transaction::query`. Ordinary string vectors still bind as JSON. `None::<PgTextArray>` binds a typed SQL `NULL`, not an empty array. SQLite and MySQL reject `PgTextArray`.

Replace `TypedQuery::select_result_sets` and `TypedResultSet<DB>` with `connection.query(sql).select_result_sets().await?` or the same call on a transaction. Each `ResultSet` exposes `rows` and `result`. Read columns with `row.try_get::<T>(name)?` and the affected count with `result.rows_affected()`.

`Query::statement`, `insert` and `unprepared` now return the framework’s `QueryResult`. Use `rows_affected()` for the affected count and `last_insert_id()?` for SQLite or MySQL generated IDs. PostgreSQL returns `None` for this field; use `RETURNING` instead.

The SQLite connection accepts typed `SqliteOptions` via `ConnectionConfig::sqlite`. Convert the connection to a configuration value and insert it under `database.connections`. [SQLite configuration](../database/getting-started.md#configuration)

PostgreSQL connection configuration can use `ConnectionConfig::postgres` and `PostgresOptions` instead of a driver-specific options type. Convert the result to a connection value under `database.connections`. [PostgreSQL configuration](../database/getting-started.md#configuration)

MySQL and MariaDB TCP connections now use `mysql_async` by default, including Artisan migrations and managed MySQL test databases. Use `DatabaseError::Mysql` for native driver errors or the driver-independent predicates for common constraints. [MySQL and MariaDB configuration](../database/getting-started.md#configuration)

`TypedConnection::acquire` was removed. Use `Db::default_connection()` or `Db::connection(Some(name))` and call `query` or `begin`. [Managed sessions](../database/getting-started.md#native-sqlx-access)

Managed `Query::bind_visible` requires `Debug` for custom `QueryParameter` types. Implement `Debug` when the parameter’s debug output can be logged, or use `bind` to record only its Rust type. [SQL templates](../database/getting-started.md#sql-templates)

The `Driver`, `Postgres`, `Mysql`, and `Sqlite` variants of `DatabaseError` include an optional query diagnostic. Add `..` to patterns that read only `operation` and `source`. Use `DatabaseError::query_error()` to read the diagnostic. [SQL templates](../database/getting-started.md#sql-templates)

Move four-argument `before_executing` callbacks to `before_executing_with_transaction`. The `before_executing` callback now takes `&QueryInfo`, and `Db::before_executing` registers it for all application connections. [Query callbacks](../database/getting-started.md#before-executing)

Ordinary SQL cursors now emit `QueryExecuted` once at the first successful response, including an empty result. Code that depends on reading every row should wait for the cursor to finish before taking its next action. [Query events](../database/getting-started.md#listening-for-query-events)

When matching a managed query's `DatabaseError` by variant, match on `error.original()`. Framework failures can now carry a query location alongside their original error. [Database diagnostics](../database/getting-started.md#listening-for-query-events)

When calling `Query::insert_returning_id` on native SQLite, add `RETURNING id` to the insert. Code that needs SQLite’s connection-level last insert row ID can call `insert()` and read `QueryResult::last_insert_id()`. [SQL templates](../database/getting-started.md#sql-templates)

Prepare a new checkout and compare its `.env.example` with the application's settings. Move the application's route, provider and configuration code into the current bootstrap layout. Map `APP_SERVER_HOST` to `APP_HOST` and `SERVER_PORT` to `APP_PORT`, and check the public `APP_URL`. Build and deploy the new `main` executable. Source commands run through `./artisan`, and deployed commands run through `./main artisan`. [Application lifecycle](../architecture-concepts/lifecycle.md)

Set `DATABASE_URL` in the upgraded application to configure the default database. Update any conflicting `DB_URL` in the deployment environment and verify the selected connection with Artisan before migrating. [Configuration](../database/getting-started.md)

Scheduled tasks now run concurrently by default. If a later task depends on an earlier one, register the earlier task first and call `blocking()` on it. [Running tasks in order](../digging-deeper/scheduling.md#running-tasks-in-order)

`schedule:run` now returns exit status 1 after running the remaining due tasks if any task fails. Update scripts and monitors that use its exit status. The standalone `schedule:work` starts a fresh Artisan process each minute. [Running the scheduler](../digging-deeper/scheduling.md)

## Preserve application state

Back up the database and persistent storage. Keep the production application key when existing data depends on it. Validate encrypted data, cookies and sessions using a copy of the old environment. Verify the database schema and migration ledger against the current migrations before running them on production data. Run migrations and application-specific data conversions against the copy first. [Migrations](../database/migrations.md) · [Encryption](../security/encryption.md)

## Validate the deployment

Build the new artifact from its lockfile, start it with staging configuration and verify `/up`, application routes, Artisan commands and any queue workers. Check view, translation and public files at their deployed paths. Keep the previous binary and deployment settings available. If a migration is incompatible with the old binary, coordinate rollback with a database restore or a tested reverse migration. [Deployment](../getting-started/deployment.md)
