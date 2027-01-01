# Database

## Configuration {#configuration}

The application skeleton reads `DATABASE_URL` for its default connection. When both URL variables are set, `DATABASE_URL` takes precedence on the default connection. `DB_URL` remains available for existing configurations. The same default connection also reads `DB_MAX_CONNECTIONS`, `DB_TIME_PRECISION`, `DB_STICKY`, `DB_READ_HOSTS` and `DB_WRITE_URL`. Set `DB_CONNECTION` to choose a named connection. Without it, a nonempty `DATABASE_URL` selects the `postgres` name, and an application without a URL starts with SQLite.

Before updating files, `artisan install:init` reloads application configuration without the configuration cache and checks the default connection’s write endpoint. When `DB_WRITE_URL` is set, that endpoint must be reachable.

When `DB_DATABASE` is omitted, MySQL, MariaDB, PostgreSQL and SQL Server derive the database name from the application name. The configuration’s `database_name` helper reuses ASCII transliteration, lowercases letters and replaces runs of spaces or special characters with an underscore. Leading digits and underscores are removed, so `123 Store` becomes `store`; an empty result returns a configuration error asking you to set `DB_DATABASE`. An explicit `DB_DATABASE` or non-empty `DB_URL` takes precedence over deriving a default database name. The result is limited to 63 ASCII bytes and has no trailing underscore. For example, `ExampleStore` becomes `examplestore`, and `My Shop-V2` becomes `my_shop_v2`. Explicit `DB_DATABASE` values are used verbatim. SQLite keeps its file-path default. Provision the chosen database before connecting, or set `DB_DATABASE` to the name of an existing database.

The application reads `config/database.rs`. The default connection is `sqlite`. Create `database/database.sqlite` before opening it, or set `DB_DATABASE=:memory:` for a temporary database. Relative SQLite paths resolve from the application root. An in-memory connection uses one physical connection and a private cache unless its URL explicitly requests a shared cache.

The application bundles SQLite 3.54.1. Writable SQLite files use WAL by default. SQLite connections use `synchronous=NORMAL`, a 5-second busy timeout, and foreign key enforcement by default. A URL can set `journal_mode`, `synchronous`, `busy_timeout` in milliseconds, `foreign_keys`, and `statement_cache_capacity`. For example, `sqlite://database/app.sqlite?mode=rwc&busy_timeout=1500` allows SQLite to create the file and wait up to 1.5 seconds on a lock. These URL options override the corresponding connection settings. Use `mode=ro` to open an existing file read-only.

SQLite uses `rusqlite` for all managed queries, transactions and migrations. When using SQLite without a database URL, `artisan install:init` creates missing parent directories and opens or creates the configured file before updating application settings. An explicit `DATABASE_URL` follows the URL opening mode.

For programmatic SQLite configuration, import `ConnectionConfig` and `SqliteOptions` from `openrust::config::database`. Convert the result to `openrust::config::Value` and place it under `database.connections`. Relative filenames resolve from the application root. `SqliteOptions::new()` selects a private in-memory database. Call `create_if_missing(true)` to let the connection create a file and `read_only(true)` to open a file for reads.

```rust
use openrust::config::{
    ConfigError, Value,
    database::{ConnectionConfig, SqliteOptions},
};

fn reporting_connection() -> Result<Value, ConfigError> {
    ConnectionConfig::sqlite(
        SqliteOptions::new()
            .filename("database/reporting.sqlite")
            .create_if_missing(true),
    )
    .try_into()
}
```

For MySQL, set `DB_CONNECTION=mysql` and configure `DB_HOST`, `DB_PORT`, `DB_DATABASE`, `DB_USERNAME` and `DB_PASSWORD`. A connection's `url`, populated by `DB_URL` in the application configuration, can supply the driver and credentials. The application’s MySQL connection requires TLS by default. Set `MYSQL_ATTR_SSL_CA` for certificate and host verification, or configure `ssl_mode` and `ssl_ca` on the connection. `verify_identity` checks the certificate chain and server name. `verify_ca` checks the certificate chain.

MySQL and MariaDB use `mysql_async` by default for framework queries, transactions and migrations over TCP. On Unix, socket connections require the native driver, a UTF-8 path and explicit `ssl_mode=disabled`. Use TCP for TLS.

MySQL and MariaDB use `mysql_async`; PostgreSQL uses `tokio-postgres`. Remove `native_driver=false` from connection settings, URLs and `read`, `write` or `direct` overrides. The framework rejects this option before creating a pool.

The framework no longer depends on SQLx at runtime. Read results through `Row` and inspect `DatabaseError::as_server_error()` for server diagnostics. The connection loss detector no longer classifies external SQLx errors.

Schema dumps and restores require native writers. For MySQL and MariaDB subqueries across connections, use native drivers on both connections with matching server endpoints.

On other platforms, a nonempty `unix_socket` is invalid for MySQL, MariaDB and PostgreSQL.

### MariaDB {#mariadb}

Set `DB_CONNECTION=mariadb` and use the same host, database, credential and TLS settings as MySQL. Use `mariadb://` when supplying `DB_URL`. To verify the server certificate and name, set `MYSQL_ATTR_SSL_CA` to the server CA certificate and use a `DB_HOST` covered by the server certificate.

The MariaDB grammar supports JSON column updates and generated JSON values. `uuid()` uses `char(36)` before MariaDB 10.7 and the native `uuid` type from 10.7. The database queue uses `SKIP LOCKED` from MariaDB 10.6. See the [release matrix](../prologue/releases.md) for tested versions.

### SQL Server {#sql-server}

Set `DB_CONNECTION=sqlsrv` with `DB_HOST`, `DB_PORT`, `DB_DATABASE`, `DB_USERNAME` and `DB_PASSWORD`. A connection URL uses `sqlsrv://`. OpenRust uses a Rust TDS client with TLS and server certificate verification. Set `DB_SSL_CA` to the issuer certificate when using a private CA, and use a host name or address covered by the server certificate.

Create the database on SQL Server 2017 or 2022 before connecting. Run `artisan migrate --force` before starting HTTP and the database queue worker. Check the [release matrix](../prologue/releases.md) for the tested SQL Server builds.

For an IPv6 address, set `DB_HOST` to a literal such as `::1` and specify the port in `DB_PORT`. In a URL, enclose the address in brackets, as in `sqlsrv://user:password@[::1]:1433/app`.

### MySQL 5.7 TLS {#mysql-57-tls}

MySQL 5.7.44 needs a server build that can negotiate TLS 1.2 with ECDHE. For the Oracle generic Linux archive, use an RSA server certificate and the following `mysqld` settings. Supply the CA, server certificate and private key through `ssl-ca`, `ssl-cert` and `ssl-key`.

```ini
[mysqld]
require_secure_transport=ON
tls_version=TLSv1.2
ssl_cipher=ECDHE-RSA-AES128-GCM-SHA256:ECDHE-RSA-AES256-GCM-SHA384
```

Set the application's `MYSQL_ATTR_SSL_CA` to the CA certificate and use a `DB_HOST` present in the server certificate.

#### Oracle Linux 7 image {#mysql-57-oracle-linux-7}

The original `mysql:5.7` image lacks the server-side ECDHE setup required by the MySQL client. Build the derived image from the repository root. It enables ephemeral curve selection for the pinned MySQL 5.7.44 server and applies the TLS settings above.

```sh
docker build --platform linux/amd64 -t openrust/mysql57-ecdhe docker/mysql57-ecdhe
```

Use `openrust/mysql57-ecdhe` with the original image's database mount and environment variables. Mount the RSA server certificate and key and pass `--ssl-ca`, `--ssl-cert` and `--ssl-key` with their container paths. The application verifies the certificate and server name using `MYSQL_ATTR_SSL_CA` and `DB_HOST`. See the [release matrix](../prologue/releases.md).

### Read and Write Connections

Set `read` and `write` inside a named connection in `config/database.rs`. Each role inherits the common options and overrides its own values. For MySQL, a host list is shuffled when the pool is configured, and acquisition tries the next host when a host is unavailable. Supply the password from your environment.

```json
{
  "driver": "mysql",
  "database": "app",
  "username": "app",
  "read": { "host": ["replica-1", "replica-2"] },
  "write": { "host": "primary" },
  "sticky": true
}
```

Selects normally use the reader. Writes and transactions use the writer. The default `sticky: true` also routes subsequent selects to the writer after a modifying statement in the same HTTP request or Artisan execution. Set `sticky: false` to disable that behavior. Eloquent's `first_or_create` and `update_or_create` always start their lookup on the writer, including when sticky reads are disabled. With a standalone `DatabaseManager`, routing state is shared by clones of the logical connection until you clear it with `forget_record_modification_state`. Use `select_from_write_connection` to run a single select on the writer.

A typed `update()` or `delete()` that affects zero rows does not switch later reads to the writer or clear an earlier sticky write. Use the framework’s `QueryResult` directly instead of converting SQLx driver results.

For reads in later requests from the same session, append `openrust::http::middleware::PreventStaleDatabaseReads::default()` to the `web` group after `StartSession`. A write on the default connection directs reads to its writer for two seconds. Read-only requests do not extend the window. Use `PreventStaleDatabaseReads::new(std::time::Duration::from_secs(5))` for five seconds or `Duration::ZERO` to disable it.


When MySQL or PostgreSQL refuses a connection, match `error.original()` against `DatabaseError::ConnectionRefused { endpoint, .. }` to read the host and port or socket path. Native drivers report the refusal directly. A busy pool waits for a lease within `acquire_timeout`.

Match `error.original()` against `DatabaseError::Pool { reason, .. }` instead of inspecting SQLx errors. `PoolError::TimedOut` means the acquisition deadline elapsed; `PoolError::Closed` means the pool was closed.

For SQLite, MySQL and PostgreSQL, use `db::is_unique_violation(&error)`, `db::is_foreign_key_violation(&error)` or `db::is_check_violation(&error)` with an `openrust::Error`. On a `DatabaseError`, call the corresponding method directly, for example `error.is_foreign_key_violation()`.

`error.as_server_error()` returns `Some(&ServerError)` for engine errors and `None` for pool timeouts. Inspect `kind` for the normalized `ErrorKind`, `code` for SQLSTATE or the SQLite extended code, and `mysql_errno` for the MySQL error number. PostgreSQL may also supply `constraint` and `routine`.

`DatabaseError::Encode` reports a parameter conversion failure. A `ColumnDecode` error identifies the column and can wrap `DatabaseError::Decode`. Inspect the error chain for the original conversion error.

`DatabaseError::Io` exposes the underlying `std::io::Error` in `source`. Connection refusals with endpoint information use `ConnectionRefused`.

`db::is_lost_connection(&error)` checks an application error for a failed or unusable connection. A `Query` does not replay a failed statement by default. Outside a transaction, call `retry_on_lost_connection()` only when the statement is safe to repeat.

MySQL and MariaDB check reused connections when borrowing them. Native PostgreSQL checks connections that have been idle for at least one minute, including time spent suspended. Each check has up to five seconds within `acquire_timeout`. The pool discards a connection whose check fails and uses the remaining time to get a healthy one.

For PostgreSQL, MySQL, MariaDB, and file-backed SQLite, set `idle_timeout` and `max_lifetime` in seconds in a named connection or its URL. The defaults are 600 and 1800 seconds. Set either key to `null` in the connection configuration to disable that limit. In-memory SQLite keeps its connection open to preserve the database.

Native drivers count elapsed time during host sleep toward both limits. An active transaction keeps its connection until it finishes.

Use `init_sql` in a PostgreSQL, MySQL, MariaDB, or SQLite connection configuration to run trusted SQL on each new physical connection. Provide an array of SQL statements in execution order. The pool lends the connection after all statements succeed. The same `acquire_timeout` covers waiting for a connection, connecting, and running these statements.

## Inspecting the Database {#inspecting-the-database}

Run `./artisan db` to open the default connection's client or `./artisan db pgsql` to select a named connection. Put the corresponding `sqlite3`, `mysql`, `mariadb`, `psql`, or Go-based `sqlcmd` executable on `PATH`. SQLite requires an existing database file. PostgreSQL uses the direct endpoint when configured. Use `--pooled` to select the pool instead. Use either `--read` or `--write` to select a connection role. Artisan returns the client's exit code.

For SQL Server, run `./artisan db sqlsrv` with SQL Server credentials configured on the connection. Artisan passes the password in the child process environment. The client requires an encrypted connection and uses the system trust store. If the connection specifies a custom CA in `ssl_ca`, Artisan refuses to launch the client. To use this command with a private CA, configure the system trust store and omit that per-connection setting. [Install sqlcmd](https://learn.microsoft.com/en-us/sql/tools/sqlcmd/sqlcmd-download-install)

Use `db:show` to list tables and views, and `db:table` to inspect a table's columns, indexes and foreign keys. Both use the configured default connection unless you pass `--database` with a configured connection name.

```sh
./artisan db:show
./artisan db:table users --database=pgsql
./artisan db:table public.users --database=pgsql --json
```

The commands read schema metadata without scanning table rows. Table names follow the Schema API, including configured prefixes and optional schema qualification. Pass `--json` for machine-readable output. An unknown connection, missing table or query error exits with status 1.

### Monitoring Connections

Run `./artisan db:monitor` to sample the default connection's write server. To check multiple configured connections and raise alerts, run `./artisan db:monitor --databases=mysql,pgsql --max=100`.

MySQL and MariaDB report `Threads_connected`. PostgreSQL counts client backends across databases. SQL Server counts user sessions visible to the login. The count includes the monitoring connection. SQLite has no server count and returns exit code 1.

When the count reaches or exceeds the positive threshold, the command prints `ALERT` and dispatches `openrust::database::events::DatabaseBusy` once per connection name with `connection_name` and `connections`. A successful check exits with code 0 even on alert. Omit `--max` to report counts without sending events.

## Running SQL Queries

Inside an application lifecycle, use `Db::select`, `Db::select_one`, `Db::scalar`, `Db::insert`, `Db::update`, `Db::delete` and `Db::statement`. Use `?` placeholders and pass values separately. `select_one` returns an optional row, and `scalar` returns SQL null when no row matches. A scalar query must return one column. `update` and `delete` return the affected row count. `unprepared` executes raw SQL and should only receive application-controlled text.

A named connection from `Db::connection(Some("name"))` shares an application-local pool. Queries are asynchronous and take typed values. MySQL unsigned integers and decimals preserve their full precision. Decimal results use text.

When a SQLite query returns a `REAL` value, reading the column as `Decimal` rounds it to 15 significant digits and removes trailing zeros. This avoids binary floating-point artifacts in results such as `0.1 + 0.2`. SQLite text and integer values retain their decimal precision.

`Decimal` displays and serializes as plain decimal text when the result fits the parser’s digit limit. A zero with a positive scale retains its decimal places, for example `"0.00"` in JSON. MySQL and PostgreSQL preserve the stored scale of fixed-point columns. Use SQLite `TEXT` when the written scale must survive a round trip.

```rust
use openrust::{config::Repository, database::{DatabaseManager, Value}};
use std::sync::Arc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Repository::new([(
        "database".into(),
        serde_json::json!({
            "default": "sqlite",
            "connections": {
                "sqlite": {"driver": "sqlite", "database": ":memory:", "max_connections": 1}
            }
        }),
    )].into());
    let manager = DatabaseManager::new(
        Arc::new(config),
        std::env::current_dir()?,
    );
    let connection = manager.connection(None)?;
    connection.statement("CREATE TABLE IF NOT EXISTS notes (body TEXT)", &[]).await?;
    connection.insert("INSERT INTO notes VALUES (?)", &["A bound value".into()]).await?;
    let value = connection.scalar("SELECT body FROM notes WHERE body = ?", &["A bound value".into()]).await?;
    assert_eq!(value, Value::from("A bound value"));
    Ok(())
}
```

### Selecting Multiple Result Sets {#selecting-multiple-result-sets}

Use `Db::select_result_sets` for a prepared MySQL statement that returns several result sets, such as a stored procedure call. The results preserve their order and include empty sets. MySQL also returns an empty final status set for `CALL`.

Pass `true` to use normal read routing or `false` to use the write connection. Inside a transaction, call the method on the transaction to keep the query on its connection. SQLite returns `DatabaseError::UnsupportedOperation` for this API.

```rust
use openrust::database::{Connection, DatabaseResult, Row};

async fn find_active_users(db: &Connection, active: bool) -> DatabaseResult<Vec<Vec<Row>>> {
    db.select_result_sets("CALL find_active_users(?)", &[active.into()], true).await
}
```

### Using Named Bindings {#using-named-bindings}

Use `:name` placeholders and pass the matching values with `Bindings::Named`. Keys can include the leading colon. The order of the keys is independent of the SQL.

Bind every named parameter, and use one placeholder style per statement. SQLite allows a name to appear more than once. With native MySQL prepares, use a different name for each occurrence.

```rust
use openrust::{database::{Bindings, DatabaseResult, Row}, support::facades::Db};

async fn find_user(id: i64) -> DatabaseResult<Option<Row>> {
    Db::select_one(
        "SELECT * FROM users WHERE id = :id",
        Bindings::Named(&[("id", id.into())]),
    ).await
}
```

### Using Multiple Database Connections

Use `Db::connection(Some("reporting"))` to select a configured connection by name. The `::read` and `::write` suffixes select the corresponding physical role, such as `Db::connection(Some("reporting::read"))`.

#### Scoped Default Connection {#scoped-default-connection}

Use `Db::using_connection` when queries, models, and transactions started in a future should share a named default. Explicitly named connections still take precedence. The previous default applies again when the future returns, panics, or is dropped. Connection lookup occurs when the operation needs the connection.

Use `db::using_connection` in an application scope to return any future output unchanged, including a plain value such as `db::using_connection("reporting", async { db::manager().default_connection_name() }).await`.

```rust
use openrust::database::Db;

let total = Db::using_connection("reporting", async {
    Db::table("reports")?.count().await
}).await?;
```

`openrust::task::spawn` and `openrust::task::spawn_blocking` carry the selected default into the new task. Pass a database manager into a raw Tokio task to use its configured default. A fresh `Application::scope` starts with the configured default. An open transaction continues on its original connection.

#### Choosing a connection at execution {#execution-time-connection}

`Db::table` resolves the application's default connection when the query runs. Chain `connection("reporting")` to select a configured connection. `to_sql()` and `get_bindings()` use the current connection for inspection. You can run the same builder later in another application scope, and it will resolve the connection again. `Connection::table` keeps its explicit connection, and `Transaction::table` keeps its transaction.

```rust
use openrust::database::Db;

let named = Db::table("execution_routes")?.connection("reporting");
let marker = named.value::<String>("marker").await?;
```

#### Direct Connection Alias {#direct-connection-alias}

On MySQL and SQLite, `Db::connection(Some("mysql::direct"))` (using your configured connection name) selects the write endpoint for both reads and writes. Query logs and events identify the role as `QueryRole::Direct`. Without a separate direct endpoint, the framework also uses the write endpoint.

For PostgreSQL, a nonempty `direct` configuration selects a separate endpoint for `Db::connection(Some("pgsql::direct"))`. Set `DB_DIRECT_HOST`, `DB_DIRECT_PORT`, `DB_DIRECT_USERNAME`, `DB_DIRECT_PASSWORD`, and `DB_DIRECT_SSLMODE` as needed. A named connection’s `direct` options inherit its base configuration. Migrations select that endpoint by default, including ledger access. Explicit `::read`, `::write`, and `::direct` suffixes preserve the caller’s choice.

For PgBouncer in transaction mode with `max_prepared_statements=0`, use the native driver with `statement_cache_capacity=0`. The query builder, `Connection::query`, and `query!` use unnamed prepared statements inside and outside transactions. Use `sslmode=verify-full` to verify the server certificate and hostname. For a private certificate authority, set `sslrootcert` to the CA certificate path.

PostgreSQL `SslMode::Allow` (`allow`) tries plaintext first. Earlier typed configurations parsed `allow` as `prefer`. Use `SslMode::Prefer` (`prefer`) to try TLS first. Both modes permit plaintext.

PostgreSQL retains the parameter types of nullable primitives and `Decimal` when using `Connection::query` or `query!`. For example, `None::<i32>` is an `integer` parameter and `None::<Decimal>` is a `numeric` parameter. Cached statements can be reused when the same typed parameter alternates between `Some` and `None`.

PostgreSQL infers the SQL type of string, ULID, JSON, and vector parameters from the surrounding expression or target column. When the expression leaves the type ambiguous, cast the placeholder in SQL, for example `concat($1::text, $2::text)`.

`Connection::query` and `query!` accept UUID strings and IPv4 or IPv6 addresses, with optional network prefixes, when PostgreSQL infers `uuid` or `inet`. PostgreSQL also accepts strings for contextually typed values such as `cidr` and `numeric`. Named and unnamed statements can mix text-format string parameters with binary-format typed parameters.

PostgreSQL uses the native driver by default. Direct connections default to a statement cache capacity of 100. Each physical connection caches statements by SQL and parameter types.

Use `ConnectionConfig::postgres(PostgresOptions::new())` from `openrust::config::database` to build a PostgreSQL connection in code. Configure the address, database, TLS credentials, and startup settings on `PostgresOptions`. For mutual TLS, set both the client certificate and the client key. Convert the connection to `openrust::config::Value` and put it under `database.connections`. Relative certificate paths resolve from the application root. For an explicit Unix socket connection, supply the socket directory.

Artisan passes the selected connection's TLS credentials to `pg_dump` for `schema:dump`, to `psql` when loading a SQL snapshot, and to `pg_restore` when loading a custom archive. Install the PostgreSQL client programs on the host that runs Artisan.

Outside a transaction, the PostgreSQL driver prepares a cached statement again and retries once if PostgreSQL rejects its result shape or reports that the prepared statement has been deallocated before execution. In a transaction, the caller receives the PostgreSQL error.

PostgreSQL query results can decode text types, enum labels, `citext`, `json`, and `jsonb` as Rust `String`. Read UUIDs as `Uuid` and exact decimals as `Decimal`. To read any other column as text, cast the result in SQL, for example `SELECT host::text AS host` for an `inet` column.

`DB_POOLED=true` or a configured `direct` endpoint makes the default native connection use unnamed statements on the pooled endpoint. The pooled endpoint rejects `native_driver=false`. A positive `statement_cache_capacity` enables named statements. Configure PgBouncer’s named statement tracking in that case. Keep the application and server `search_path` settings aligned and use the direct endpoint for migrations.

#### Setting Connection Time Precision {#database-connection-time-precision}

Set `ConnectionConfig::time_precision` to `0` through `6` to control fractional seconds. Typed connections default to `6`. `DB_TIME_PRECISION` overrides the default connection when using `Database::apply_env`.

When `SUM` returns PostgreSQL `NUMERIC` or MySQL `DECIMAL`, `scalar::<i64>()` accepts `42.00` but rejects `42.01` and values outside the `i64` range. Text columns are not converted. A derived `Newtype` follows the decoding rules of its inner type.

Use `db::Value::json(value)` to bind a serializable value explicitly as JSON. For example, `db::Value::json(vec![1_u8, 2])` binds `[1,2]` instead of binary data. Serialization failures are reported when the query executes.

SQLite typed SQL stores instants in UTC with an explicit `+00:00` offset, for example `2024-02-29T23:30:00.120+00:00`. Local date-time values keep their wall time without an offset. The native driver truncates fractional seconds before formatting.

PostgreSQL binary decoding rejects infinite dates and timestamps, values outside the supported calendar range, and `TIME '24:00:00'`. Use `try_get` to handle the column error or cast the value to text in SQL if you need its literal representation.

MySQL and MariaDB `TIME` can represent a duration. Read negative values and durations of 24 hours or more as text, not as a time of day. Binary all-zero dates decode as `NULL`; midnight remains a valid time.

When decoding SQLite results into Jiff `DateTime` or `Timestamp`, integers are Unix seconds and floating-point values are Julian days. For text, `DateTime` preserves local clock fields while `Timestamp` applies the offset, assuming UTC if none is given.

Framework queries truncate typed time and date-time parameters to the configured precision before encoding them. Schema time columns use the connection precision when they omit a width. An explicit column width takes precedence for the column definition.

#### Configuring Read and Write Endpoints {#typed-database-endpoints}

Use `ConnectionConfig::read` and `ConnectionConfig::write` with an `Endpoint`. An address such as `replica:5432` inherits the source connection’s database, credentials, and options. A complete URL supplies its own connection settings for the same database driver. Read and write endpoints share pool limits and session initialization.

Set `DB_READ_HOSTS` to a comma-separated list of addresses or complete URLs, and `DB_WRITE_URL` to the writer URL. When a reader is configured, a read that exhausts its candidates returns the reader error. Transactions and sticky reads after a successful write use the write endpoint.

#### Defining a Database Configuration Section {#typed-database-configuration-section}

A custom application can return `Database` from a `#[openrust::config::section(key = "database")]` function. Add named connections using `add_connection`. `Database::from_env` reads the default name from `DB_CONNECTION` and uses `postgres` when the variable is absent. Call `apply_env` after adding connections so `DATABASE_URL`, `DB_MAX_CONNECTIONS` and `DB_STICKY` can override settings on the default connection.

When [managed hosting mode](../the-basics/requests.md#configuring-trusted-hosts) is enabled, the typed configuration interprets a literal `+` in the credentials of a PostgreSQL, MySQL or MariaDB `DATABASE_URL` as a space. Use `%2B` for a plus sign in a credential.

HTTP and database configuration share this flag. Values are case-insensitive. Use `1`, `true`, `(true)`, `yes` or `on` to enable it. An unset or empty value, `0`, `false`, `(false)`, `no`, `off`, `null`, `(null)`, `empty` or `(empty)` disables it. Other values cause a configuration error. Enable it only behind a trusted platform proxy to prevent spoofed forwarding headers.

#### Pool Timeouts and Session Initialization {#database-pool-timeouts-and-initialization}

For SQLite, PostgreSQL, MySQL, and MariaDB, set `acquire_timeout`, `idle_timeout`, and `max_lifetime` on a `ConnectionConfig` using durations such as `Duration::from_millis(250)`. The acquire timeout covers both checkout and opening a session. Set `idle_timeout` or `max_lifetime` to `None` to disable that limit.

Use `initialize` to run trusted SQL in order whenever the pool opens a physical connection. A failed initializer prevents the connection from serving queries. Pass a SQL literal or an explicitly trusted `AssertSqlSafe` statement.

`openrust::db::SqlStr::from_static` stores a literal without allocating. For reviewed runtime SQL, use `AssertSqlSafe(sql).into_sql_str()` with `openrust::db::SqlSafeStr` in scope. This wrapper does not validate or escape input. Bind user values as parameters.

#### Configuring MySQL and MariaDB {#mysql-and-mariadb-connection-options}

Use `ConnectionConfig::mysql(MySqlOptions::new())` or `ConnectionConfig::mariadb(MySqlOptions::new())` from `openrust::config::database`. Convert the configuration to `openrust::config::Value` and add it to `database.connections`. Use `charset` and `statement_cache_capacity` to configure each physical connection. A cache capacity of zero disables prepared statement caching. Use `socket` with the Unix socket file path.

`MySqlOptions` defaults to `SslMode::Prefer`. Use `SslMode::VerifyFull` to verify the server’s identity. For mutual TLS, set the client certificate and private key together. Relative certificate paths resolve from the application root. Artisan also passes those credentials to the MySQL and MariaDB snapshot clients.

#### Reconnecting and Purging Connections {#reconnecting-database-connections}

`Db::disconnect` retires the current read and write pools. The next asynchronous operation opens fresh pools. `Db::reconnect` refreshes them immediately from the current configuration, preserving the logical connection and its query log. `Db::purge` also removes the cached connection. The next lookup creates a new logical connection.

`Db::purge` preserves active transactions and read routing state. Existing handles keep their original pools, while later lookups get new pools. To retire the original pools immediately, call `Db::disconnect` before `Db::purge`.

An in-flight transaction remains on its original session until it ends. Connections that already hold a session can finish their work while new operations use the replacement pools.

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

async fn refresh_database() -> DatabaseResult<()> {
    Db::disconnect(None)?;
    let connection = Db::reconnect(None).await?;
    assert_eq!(connection.scalar("SELECT 1", &[]).await?, 1.into());
    Db::purge(None)?;
    Ok(())
}
```

#### Recovering Lost Database Connections {#recovering-lost-connections}

When the driver reports a lost connection while executing a statement outside a transaction, the connection refreshes its pools and retries the statement once. A successful retry produces one `QueryExecuted` event. A connection loss during the outermost `BEGIN` can also retry once.

An active transaction reports a disconnect to its caller. A pooled cursor can retry until it yields its first row. A write may execute twice if the server applied it before the response was lost.

### Previewing Queries {#previewing-queries}

Use `Db::pretend` or a named connection’s `pretend` to collect SQL without sending it to the server. Reads return an empty result, writes report success or zero affected rows according to the method, and query hooks and events still run. The returned entries contain rendered SQL and the original bindings. The preview keeps its own log and leaves the ordinary query log available for live operations.

```rust
use openrust::{
    database::{DatabaseResult, QueryLogEntry},
    support::facades::Db,
};

async fn preview_settings_update() -> DatabaseResult<Vec<QueryLogEntry>> {
    Db::pretend(|connection| {
        Box::pin(async move {
            connection
                .update("UPDATE settings SET enabled = ? WHERE id = ?", &[1.into(), 42.into()])
                .await?;
            Ok(())
        })
    })
    .await
}
```

The preview applies to the connection in the current async scope. Independently spawned tasks start outside that scope. Use `pretending()` to inspect the active mode, and `without_pretending` to explicitly run live operations within a preview. Transaction lifecycle operations require a live scope.

### Callbacks Before Query Execution {#before-executing}

Register `Db::before_executing` or `DatabaseManager::before_executing` for all connections, or call `before_executing` on one connection. The callback receives `&QueryInfo` with zero elapsed time. Manager callbacks run first, followed by connection callbacks in registration order. A returned error stops the query and the remaining callbacks. A cursor runs the callbacks on its first poll. Driver-level replay of the same query skips them.

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

async fn read_value() -> DatabaseResult<Option<i64>> {
    Db::before_executing(|query| {
        if query.sql == "SELECT ? AS n" {
            assert!(query.read);
            assert_eq!(query.bindings.len(), 1);
        }
        Ok(())
    })?;

    Db::default_connection()?.query("SELECT ? AS n").bind(42_i64).scalar().await
}
```

Use `before_executing_with_transaction` for an async callback that needs the SQL, bindings, connection, and active transaction handle. The facade version registers on the default connection.

### Connection Established Event {#connection-established}

Register for `ConnectionEstablished` to initialize an application connection. Resolving a connection returns a lazy handle. Its first asynchronous operation awaits the event before using the database pool. Use `establish().await` to deliver it explicitly. Each named connection delivers the event once per pool generation. A listener can await SQL on the event's connection directly. If dispatch returns a listener error, the initiating operation receives that error. If the dispatch is canceled while a listener is running, the next operation retries it.

```rust
use std::{error::Error, sync::Arc};
use openrust::{
    contracts::events::Event as EventPayload,
    database::events::ConnectionEstablished,
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::{Db, Event},
};

fn connected<'a>(
    payload: &'a dyn EventPayload,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        let event = payload.downcast_ref::<ConnectionEstablished>()
            .ok_or(EventError::InvalidPayload)?;
        println!("Established {}", event.connection.get_name());
        Ok(None)
    })
}

async fn subscribe() -> Result<(), Box<dyn Error + Send + Sync>> {
    Event::listen(ConnectionEstablished::NAME, Arc::new(connected), Delivery::Sync)?;
    Db::connection(None)?.establish().await?;
    Ok(())
}
```

### Listening for Query Events {#listening-for-query-events}

`db::listen` and `DatabaseManager::listen` register synchronous `QueryInfo` callbacks across managed connections. `connection.listen` applies only to that connection and its clones. Manager callbacks run first. A cursor reports its first successful response once. For the original `QueryExecuted` event API, replace `connection.listen(listener)?` with `connection.listen_event(listener)?`; `Db::listen` is unchanged.

The synchronous listeners also receive successful transaction control statements, including savepoint creation, release, and rollback. These notifications have no bindings. Subscribe to the transaction lifecycle events for the current transaction depth.

Calling `scalar`, `insert`, `update`, or `delete` through `Db`, a connection, or a transaction reports the application call site in `QueryInfo` and in the query details of a driver error. `Db` resolves its connection when the operation runs, so the scoped default also applies to a Future created before entering that scope.

A cursor that fails before its first response sends no success notification. If a later fetch fails, the listener has already run once. Inspect `error.query_error()` for the original query and its call site, including when PostgreSQL fetches rows in batches.

Listeners also receive successful transaction and savepoint commands after the session lock is released. A nested rollback and its savepoint release form one notification. Automatic cleanup of a dropped transaction is not reported.

On a manager or connection, `before_starting_transaction` takes a callback receiving the connection name and current depth (zero before the outer transaction). Returning an error prevents the start. Rename asynchronous connection hooks to `before_starting_transaction_with_context`; the `Db` facade retains its asynchronous API.

Use `Db::listen` to observe successful queries on the application's connections. `QueryExecuted` carries the original SQL and bindings, the read or write role, the connection and the elapsed `Duration`. A cursor emits once at the first successful response, including an empty result. The event measures time up to that response. A pooled listener waiting for a connection can resume when the cursor releases its connection, including when the caller drops the cursor early.

### Monitoring Cumulative Query Time {#monitoring-cumulative-query-time}

Use `Db::when_querying_for_longer_than` to monitor the default connection, or register on a named connection. Each handler runs once after the connection's cumulative query time exceeds the threshold. `reset_total_query_duration` clears the elapsed time. `allow_query_duration_handlers_to_run_again` rearms the handlers.

```rust
use std::{sync::Arc, time::Duration};
use openrust::{
    contracts::events::Event as EventPayload,
    database::{DatabaseResult, events::QueryExecuted},
    events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::Db,
};

fn report_query<'a>(
    payload: &'a dyn EventPayload,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        let query = payload.downcast_ref::<QueryExecuted>()
            .ok_or(EventError::InvalidPayload)?;
        println!("Query on {} took {:?}", query.connection.get_name(), query.time);
        Ok(None)
    })
}

fn subscribe() -> DatabaseResult<()> {
    Db::listen(Arc::new(report_query))
}

fn monitor_cumulative_time() -> DatabaseResult<()> {
    Db::when_querying_for_longer_than(Duration::from_millis(500), Arc::new(report_query))
}
```

### Inspecting Query Logs {#inspecting-query-logs}

`QueryExecuted::to_raw_sql()` renders the original statement with its bindings for diagnostics. The renderer preserves placeholders inside quoted text, identifiers and comments. The database still executes prepared statements with separate bindings.

Query logging is disabled by default. Enable it for a connection or through `Db` for the default connection. Use `get_query_log` for SQL and bindings, and `get_raw_query_log` for SQL with values embedded. Use `disable_query_log` to stop recording and `flush_query_log` to clear stored entries.

```rust
use openrust::{database::{DatabaseResult, RawQueryLogEntry}, support::facades::Db};

async fn inspect_value() -> DatabaseResult<Vec<RawQueryLogEntry>> {
    Db::enable_query_log()?;
    let result = Db::select("SELECT ? AS inspected", &[42.into()]).await;
    Db::disable_query_log()?;
    result?;
    let log = Db::get_raw_query_log()?;
    Db::flush_query_log()?;
    Ok(log)
}
```

## Database Transactions

Use `connection.transaction(async |tx| { ... })` for one attempt or `connection.transaction_with_attempts(3, async |tx| { ... })` for up to three. Queries and models on the same connection join the transaction. Keep non-repeatable side effects outside retryable callbacks. Migrate existing boxed callbacks to `connection.transaction_boxed(callback, attempts)`. The `Db::transaction` facade still accepts two arguments.

MariaDB with InnoDB snapshot isolation can return error `1020` when the locking read in `first_or_create` or `update_or_create` encounters a row committed after the transaction's snapshot. MariaDB rolls back the whole transaction. With attempts remaining, the database driver starts a new outer transaction and reruns the callback. A single attempt returns the original database error.

```rust
use openrust::database::{Connection, DatabaseResult, Value};

pub async fn add_note(connection: &Connection) -> DatabaseResult<Value> {
    connection
        .transaction_with_attempts(3, async |transaction| {
            transaction
                .insert("INSERT INTO notes (body) VALUES (?)", &["hello".into()])
                .await?;
            connection
                .scalar(
                    "SELECT COUNT(*) FROM notes WHERE body = ?",
                    &["hello".into()],
                )
                .await
        })
        .await
}
```

For manual control, call `begin_transaction().await?`, then call `commit` or `roll_back(None)` on the returned handle. Calling `begin_transaction` on the handle creates a savepoint. `roll_back(Some(level))` rolls back to the given nesting level. Level zero aborts the whole transaction. Dropping an active handle rolls back its pending work. MySQL statements such as DDL can implicitly commit, so keep them outside transactions that require atomicity.

Use `transaction.scope(...)` to join ordinary queries to a manual transaction. A nested `Db::transaction` on the same connection creates a savepoint. When it fails, its writes roll back and the parent can continue. Await transaction work in the owning task and run savepoint branches in sequence. Use `connection.outside_transaction()` to access a separate pooled session.

### Streaming inside a transaction {#transaction-cursors}

PostgreSQL reads eligible queries through a server-side cursor in batches of 1000. The connection is available for other queries between fetches. The cursor uses the snapshot from when it opened, so writes made between batches do not appear in its results. The query log records the original SQL once, when the first batch arrives.

This example copies matching IDs from `cursor_sources` to `cursor_copies` within the same PostgreSQL transaction.

```rust
use futures_util::TryStreamExt as _;
use openrust::database::{Connection, DatabaseError, DatabaseResult};

pub async fn copy_rows(connection: &Connection, minimum: i64) -> DatabaseResult<()> {
    connection
        .transaction(async |_| {
            let query = connection
                .table("cursor_sources")
                .r#where("id", ">", minimum)
                .order_by_column("id", "asc");
            let mut rows = query.cursor_rows();
            while let Some(row) = rows.try_next().await? {
                let id = row.get("id").ok_or(DatabaseError::InvalidScalar)?;
                connection
                    .statement(
                        "INSERT INTO cursor_copies VALUES ($1)",
                        std::slice::from_ref(id),
                    )
                    .await?;
            }
            Ok(())
        })
        .await
}
```

SQLite, MySQL and queries that PostgreSQL cannot declare as a cursor, such as a data-modifying CTE, keep the connection while streaming. Finish or drop that cursor before issuing another query. When a native MySQL or MariaDB cursor is dropped after yielding a row, the next command drains the remaining results on the same transaction connection. A read that loses its connection interrupts the transaction. If a PostgreSQL cursor was dropped early, the next declaration cleans it up. A cursor opened in a savepoint cannot fetch again after that savepoint ends.

Canceling a fetch before the database replies interrupts the transaction.

### SQL templates {#sql-templates}

In managed queries, `bind` records the argument’s Rust type in query diagnostics. `bind_visible` also records the original argument’s `Debug` output. Use `bind` for sensitive values.

Listeners can read `QueryExecuted::query_info()` for managed queries and ordinary SQL on a connection, transaction, or schema session. It includes the connection, driver, SQL with placeholders, binding diagnostics, and the source location. Ordinary positional and named binding values are hidden in `QueryInfo`. For managed queries, a driver failure exposes the same information in the `query` field of `DatabaseError::query_error()`. The formatted error shows the connection, driver and SQL. The underlying driver error is available through `source()`.

`QueryInfo.driver` is a `db::Driver`. Match `db::Driver::MariaDb` separately from `db::Driver::MySql`, or use `info.driver.as_str()` for the configuration key. Binding diagnostics are available as `db::Binding`. Ordinary connection and transaction statements also attach query details on driver execution failures, including SQL Server. Use placeholders: SQL literals remain visible.

`QueryInfo::read` describes the operation even when it uses the writer. `joined_transaction` identifies queries that enter an active transaction through a connection. Queries created directly on a transaction use `false`. `elapsed` measures driver work without time spent waiting for a pool connection or processing cursor rows in application code.

For a managed query, `DatabaseError::query_location()` points to where the query was built. It also covers guard rejections, connection acquisition failures and framework validation errors. Match on `DatabaseError::original()` to handle the underlying database error. Converting the error to `openrust::Error` carries the query location into application diagnostics.

Use `Query::insert_returning_id` with a single integer `RETURNING` column on SQLite and PostgreSQL. The method returns `None` when the statement returns no row. On MySQL and MariaDB, omit `RETURNING` to read the generated auto-increment ID.

Managed queries accept `u8`, `u16`, `u32`, `u64`, and `usize` as unsigned parameters. PostgreSQL binds these as `bigint`, including typed `NULL` values. PostgreSQL and SQLite reject values above `i64::MAX` before executing the query. MySQL and MariaDB accept the full `u64` range.

Managed `Connection::query`, `Transaction::query`, and `query!` accept `openrust::time::civil::{Date, Time, DateTime}`, `Timestamp`, and `ZonedDateTime` as parameters. `ZonedDateTime` binds its UTC instant. Optional values bind SQL `NULL` with the corresponding parameter type, and configured connection precision applies to fractional seconds.

`Connection::query`, `Transaction::query`, and `database::query!` on a managed connection or transaction return `Query`. `statement`, `insert`, and `unprepared` return `QueryResult`. Call `rows_affected()` for the count and `last_insert_id()` for the driver-supplied ID. On PostgreSQL use `RETURNING` to read an inserted ID. `select_result_sets()` returns a `ResultSet` for each set, including empty sets. Use `each_as` to stream records that implement `FromRow`.

Use `database::query!` with a SQL string literal. The macro binds captures such as `{id}` and `{user.profile.email}` as parameters for the selected driver. With only the SQL literal, the query captures the application's current default connection when you construct it. Pass a connection as the first argument to select it explicitly.

```rust
use openrust::database::{self, DatabaseResult};

pub async fn load_note(id: i64) -> DatabaseResult<Option<String>> {
    database::query!("SELECT note FROM template_records WHERE id = {id}")
        .scalar::<String>()
        .await
}
```

Use `{...ids}` for an `IN` list and `{...records(id, profile.note)}` for rows in an `INSERT`. Lists and row collections must contain at least one item. Double literal braces as <code v-pre>{{</code> and <code v-pre>}}</code>, including within quoted SQL text and comments. The query returns framework `Row` values.

For a query on a runtime-selected driver, derive `database::FromRow` on a named-field struct and read it with `select_as` or `select_one_as`. Use `#[db(rename = "column")]` for a different column name and `#[db(json)]` to decode a JSON column into the field type.

SQL templates can bind `Uuid`, `Ulid`, `IpAddr`, `Ipv4Addr`, and `Ipv6Addr`, and read these types through `scalar` or `FromRow`. Use a PostgreSQL `uuid` column for `Uuid` and a text column on MySQL and SQLite. Use text columns for ULIDs and IP addresses on all three drivers. Use `Option<T>` for nullable identifiers and addresses.

```rust
use openrust::database::{Connection, DatabaseResult, query};
use ulid::Ulid;
use uuid::Uuid;

pub async fn load_contact_id(
    connection: &Connection,
    reference: Ulid,
) -> DatabaseResult<Option<Uuid>> {
    query!(
        connection,
        "SELECT id FROM neutral_contacts WHERE reference = {reference}"
    )
    .scalar::<Uuid>()
    .await
}
```

Derive `database::Json` to bind an application type as JSON in `query!` or decode it with `scalar` and `FromRow`. Binding uses Serde `Serialize`, and reading uses `Deserialize`. Supported vectors, slices, and arrays bind directly as JSON collections. Read a collection with `database::Json<T>` or a `#[db(json)]` field. `Vec<u8>` binds as binary data. `Option::None` binds as SQL `NULL`, and `serde_json::Value::Null` binds as JSON `null`.

```rust
use openrust::database::{self, Connection, DatabaseResult, query};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, database::Json)]
pub struct Preferences {
    #[serde(alias = "language")]
    pub locale: String,
}

pub async fn load_preferences(
    connection: &Connection,
    id: i64,
) -> DatabaseResult<Option<Preferences>> {
    query!(
        connection,
        "SELECT preferences FROM neutral_profiles WHERE id = {id}"
    )
    .scalar::<Preferences>()
    .await
}
```

#### Enum and newtype parameters {#scalar-derive-parameters}

A fieldless `Enum` binds its serialized Serde name as text. Reading a text column also accepts declared Serde aliases. PostgreSQL also supports native enums in managed SQL queries. Bind the derived Rust enum when inserting or comparing a native enum column. Read the label as a `String` or decode it as the Rust enum. An unknown label fails Rust enum decoding.

A single-field `Newtype` uses the wrapped type for binding and decoding, including nullable parameters. This example uses a `BIGINT` identifier and a nullable `TEXT` status column. The function returns `None` when the row is missing or the column is SQL `NULL`.

```rust
use openrust::{Enum, Newtype, database::{Connection, DatabaseResult, query}};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, PartialEq, Serialize, Enum)]
#[serde(rename_all = "snake_case")]
enum ContactStatus {
    PendingReview,
    #[serde(rename = "enabled", alias = "old-active")]
    Active,
}

#[derive(Debug, PartialEq, Newtype)]
struct ContactId(i64);

async fn contact_status(
    connection: &Connection,
    id: &ContactId,
) -> DatabaseResult<Option<ContactStatus>> {
    let result = query!(
        connection,
        "SELECT status FROM neutral_scalar_bindings WHERE id = {id}"
    )
    .scalar::<Option<ContactStatus>>()
    .await?;
    Ok(result.flatten())
}
```

#### Reading models with SQL {#sql-model-rows}

A model declared with `#[model]` implements `FromRow` automatically. Select every declared column, using the column name from `#[column]` where one is set. Define nullable columns as `Option<T>`. SQL leaves model relations unloaded.

```rust
use openrust::{database::{Connection, DatabaseResult, query}, model::model};

#[model(table = "template_model_notes")]
pub struct TemplateNote {
    pub id: i64,
    #[column("note")]
    pub text: Option<String>,
}

pub async fn load_model_note(
    connection: &Connection,
    id: i64,
) -> DatabaseResult<Option<TemplateNote>> {
    query!(connection, "SELECT id, note FROM template_model_notes WHERE id = {id}")
        .select_one_as::<TemplateNote>()
        .await
}
```

The model keeps the connection that read it. Changing a field and calling `Model::save()` writes to that connection. The same connection is kept when reading through `cursor_as`, from a transaction, or from a typed `RETURNING` result on drivers that support it.

### Typed SQL queries {#typed-sql-queries}

`Connection::query`, `Transaction::query` and `query!` return `Query`. Use `QueryParameter` for bindings and `QueryDecode` for scalar results. `bind` records only the Rust type; use `bind_visible` only for values safe to log.

lar`.

`Query` now yields framework `Row` values for `cursor`, `each` and all `RETURNING` methods. Project PostgreSQL driver-specific types explicitly: use `bounds::text AS bounds` for a range or `to_jsonb(numbers) AS numbers` for an integer array containing nulls. Read these columns with `row.try_get::<String>("bounds")?` and `row.try_get::<serde_json::Value>("numbers")?`.

Bind PostgreSQL `text[]` with `PgTextArray(&tags)` in `Connection::query` or `Transaction::query`. Ordinary string vectors still bind as JSON. `None::<PgTextArray>` binds a typed SQL `NULL`, not an empty array. SQLite and MySQL reject `PgTextArray`.

```rust
use openrust::database::{Connection, DatabaseResult, PgTextArray};

pub async fn read_tags(db: &Connection) -> DatabaseResult<Option<Vec<String>>> {
    db.query("SELECT $1::text[]")
        .bind(PgTextArray(&["read", "write"]))
        .scalar::<Vec<String>>()
        .await
}
```

Use the driver's placeholder syntax, such as `$1` for PostgreSQL and `?` for SQLite or MySQL. Reads follow the connection's read/write configuration. Call `use_write_connection` for a read that needs the writer. `cursor` and `each` read rows as needed. A PostgreSQL server-side cursor can release the transaction connection between batches. Other driver streams hold the connection until the stream finishes or is dropped.

A typed cursor records its query on the first driver response, including an empty result. A listener waiting for the stream's pooled connection resumes once the connection is returned, even if you drop the cursor early.

### Managed sessions {#native-sqlx-access}

Bind framework `QueryParameter` values. For PostgreSQL ranges, use `int4range($1, $2)` with two `i32` parameters.

Use `transaction.query(sql)` for the current session. To query outside the transaction, use `connection.clone().outside_transaction().query(sql)`.



This example assumes PostgreSQL and a `native_access_probe` table with a `tags text[]` column.

```rust
pub async fn write_native_tags(tags: Vec<String>) -> openrust::Result<()> {
    use openrust::database::{Db, PgTextArray};

    let mut transaction = Db::default_connection()?.begin_transaction().await?;
    transaction.query("INSERT INTO native_access_probe (tags) VALUES ($1)")
        .bind(PgTextArray(&tags))
        .insert()
        .await?;
    transaction.commit().await?;
    Ok(())
}
```



### Shared connection interface {#connection-interface}

Use `&mut dyn ConnectionInterface` when the same SQL or builder code runs on a pooled `Connection` or a pinned `Transaction`. Pass named or positional `Bindings` explicitly. For `select`, `select_one`, `scalar`, and `cursor`, passing `false` requests the writer on a pooled connection. A transaction always runs the query on its own session. Create, commit, and roll back transactions through the concrete connection and transaction handles.

```rust
use openrust::database::{Bindings, ConnectionInterface, DatabaseResult, Value};

pub async fn answer(connection: &mut dyn ConnectionInterface) -> DatabaseResult<Value> {
    connection
        .scalar("SELECT :answer AS answer", Bindings::Named(&[("answer", 42.into())]), false)
        .await
}
```

### SQL Server Automatic Transaction Rollback {#sql-server-automatic-rollback}

SQL Server can roll back an entire transaction when a statement fails. When a transaction callback returns that error, the database driver checks the server’s transaction state before it issues a rollback. If the server already rolled back, the callback returns the original statement error and the transaction handle closes. If the remaining transaction cannot roll back to a savepoint, the database driver rolls back the whole transaction. On a confirmed rollback, applicable `after_roll_back()` callbacks run.

### Transaction Events {#transaction-events}

Subscribe through the application event dispatcher. `TransactionBeginning` fires after a transaction or savepoint starts. `TransactionCommitting` fires immediately before the outer commit. `TransactionCommitted` fires after the transaction level decreases and the applicable commit callbacks have run. `TransactionRolledBack` fires once after an explicit rollback or the rollback of a failed transaction callback.

A listener can use the transaction in its event context while a level is active. After an outer commit or rollback, the event carries the connection and level zero. A listener failure after the outer commit returns `DatabaseError::AfterCommit` and the committed data remains.

```rust
use std::sync::Arc;
use openrust::{
    contracts::events::{Event as EventPayload, Listener},
    database::events::TransactionCommitted,
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::Event,
};

struct ReportCommit;

impl Listener for ReportCommit {
    fn handle<'a>(
        &'a self,
        payload: &'a dyn EventPayload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = payload.downcast_ref::<TransactionCommitted>()
                .ok_or(EventError::InvalidPayload)?;
            if event.level == 0 {
                println!("Committed on {}", event.connection.get_name());
            }
            Ok(None)
        })
    }
}

fn register() -> EventResult<()> {
    Event::listen(TransactionCommitted::NAME, Arc::new(ReportCommit), Delivery::Sync)
}
```

`db::default_connection()` and `db::connection("reporting")` resolve connections in the current application. Call `driver()` on a connection or transaction to distinguish SQL dialects, including `Driver::MySql` and `Driver::MariaDb`.

`db::manager().connection_names()` lists registered names in sorted order, even before the first query. `db::manager().connect(config)?` creates a separate connection from a `ConnectionConfig` without registering it or changing the default.

`manager.default_connection_name()` follows the current `using_connection` scope. `manager.connection("reporting")?.name()` returns the resolved name. The manager’s `connection`, `disconnect` and `purge` methods accept `&str` or `Option<&str>`. For a `String`, pass `name.as_str()` instead of `Some(&name)`.

Use `manager.add_connection("reporting", config)?` to register or replace a connection at runtime. Existing handles retain their pools. A replacement shares the previous registration’s transaction identity. Queries built in the active transaction keep the original dialect, table prefix and parameter settings, even if the replacement uses another driver. `manager.remove_connection("reporting")` removes the name. Registering it again creates a new identity. These changes are local to the manager.

`manager.configuration("reporting")?` returns a copy of the registered `ConnectionConfig` without opening a pool. Editing the copy leaves the registration unchanged until you pass it to `add_connection`. A successful lookup does not validate the database URL.

`connection.close().await` stops new checkouts across all clones and waits for borrowed connections. Release your own leases first. `connection.disconnect()` permits new pools on the next query, but cannot undo manager shutdown. `configuration()` returns the original configuration snapshot, which may contain credentials. `driver_name()` reports the backend (MySQL for MariaDB); `server_version().await?` queries the writer on every call.

Use bound parameters whenever possible. For values where SQL rejects placeholders, such as a column default, `connection.escape(value)?` converts a `db::Literal` into a dialect-specific `SqlStr` without opening a connection. It accepts strings, byte slices, numbers, booleans and `Option`. It rejects text containing NUL and non-finite floats. Do not use it for table or column names.

Calling `let closing = manager.shutdown();` stops the manager from lending new connections immediately. Finish active transactions and release borrowed connections before `closing.await`. Dropping the future does not reopen the pools. Call `manager.shutdown().await` again to resume waiting. Use `disconnect` instead when you need to reconnect later.

`Application::start` waits for companion services to stop before closing the database. Artisan's `run_terminal` closes it after command termination. Both use the remaining `server.shutdown_timeout` budget and skip managers that were never built. When hosting `into_router()` yourself, close the manager after draining requests and background work.

`db::transaction(async |tx| { ... })` commits on success and rolls back on error. Register follow-up work with `db::after_commit`. For retryable concurrency errors, `db::transaction_with_attempts(3, async |tx| { ... })` allows three attempts including the first. Nested transactions run only once.

The callback and return value of `db::transaction` and `db::transaction_with_attempts` use `openrust::Result<T>`. You can propagate `job.dispatch().await?` directly. If the callback fails, the transaction rolls back and the original error is returned. If an after-commit dispatch fails, the database changes remain committed. Check delivery before retrying just the job.

Retry limits include attempts that fail while starting the transaction. Only concurrency errors recognized by the current database backend qualify. An error from an after-commit callback does not replay a committed transaction.

Use `openrust::db::begin().await?` on the default connection or `connection.begin().await?` on a named connection. The root transaction has `level() == 1`. `let mut nested = tx.begin().await?;` borrows the parent and creates a savepoint. `nested.commit().await?` releases the savepoint without committing the parent. `nested.rollback().await?` undoes the nested changes. Dropping the handle without committing rolls back the savepoint before the next operation.

### Transaction Callbacks {#transaction-callbacks}

`Db::before_starting_transaction` registers a hook on the default connection. It runs before an outer transaction or savepoint starts. The hook receives the connection and, for a nested start, the active transaction. Returning an error stops that start.

`Db::after_commit(|| async { … }).await?` registers work in the current transaction. It runs after the outermost successful commit and session release, or immediately when no transaction is active. Rolling back a savepoint discards callbacks registered in that savepoint. Callback failure after commit returns `DatabaseError::AfterCommit` after the data has been saved.

Use `tx.scope(async |tx| { ... }).await?` to join ordinary queries to a manual transaction. Register work with `tx.after_commit(|| async { Ok(()) }).await?`. Registration fails on a closed or interrupted transaction. Existing boxed callbacks can use `scope_boxed` and synchronous registration via `after_commit_boxed`.

Call `tx.observe()` or use `openrust::db::observe_transaction()` inside a transaction scope to observe a single attempt without holding its connection. The scoped function returns `None` outside a transaction. `observer.outcome()` returns `None` while pending. Await `observer.wait()` outside the transaction to get `TransactionOutcome::Committed`, `RolledBack`, or `Unknown` if the database did not confirm the result. A released savepoint follows its parent. A failed after-commit callback still leaves the outcome `Committed`.

`Transaction::after_roll_back` registers a callback for the current level. `Transaction::after_commit_at_level` can register a commit callback on an open ancestor. Both return an error if the transaction is closed or interrupted. Rollback callbacks from a committed savepoint remain attached to its parent until the outer transaction finishes. A confirmed rollback runs callbacks for the discarded levels. Outer rollback callbacks run after the session has been released.

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

async fn run_with_callbacks() -> DatabaseResult<()> {
    Db::before_starting_transaction(|connection, active| {
        Box::pin(async move {
            match active {
                Some(transaction) => transaction.scalar("SELECT 1", &[]).await?,
                None => connection.scalar("SELECT 1", &[]).await?,
            };
            Ok(())
        })
    })?;

    let mut transaction = Db::begin_transaction().await?;
    transaction.after_roll_back(|| Box::pin(async {
        println!("Transaction rolled back");
        Ok(())
    }))?;
    transaction.roll_back(None).await
}
```
