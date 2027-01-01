# 数据库

## 配置 {#configuration}

应用骨架从 `DATABASE_URL` 读取默认连接地址。两个变量都已设置时，默认连接优先使用 `DATABASE_URL`。现有配置可继续使用 `DB_URL`。默认连接也读取 `DB_MAX_CONNECTIONS`、`DB_TIME_PRECISION`、`DB_STICKY`、`DB_READ_HOSTS` 和 `DB_WRITE_URL`。用 `DB_CONNECTION` 选择具名连接。未设置时，非空 `DATABASE_URL` 使用 `postgres` 作为连接名，无 URL 的应用使用 SQLite。

`artisan install:init` 在更新文件前跳过配置缓存，重新加载应用配置并检查默认连接的写库。设置了 `DB_WRITE_URL` 时，该地址必须可用。

未设置 `DB_DATABASE` 时，MySQL、MariaDB、PostgreSQL 和 SQL Server 从应用名称派生默认库名。配置中的 `database_name` 方法复用 ASCII 转写，将字母转为小写，并将连续空格或特殊字符合并为下划线。去掉开头的数字及下划线，例如 `123 Store` 转为 `store`；结果为空时返回配置错误，提示显式设置 `DB_DATABASE`。显式 `DB_DATABASE` 或非空 `DB_URL` 优先于默认库名派生。结果最多保留 63 个 ASCII 字节，并移除尾部下划线。例如，`ExampleStore` 转为 `examplestore`，`My Shop-V2` 转为 `my_shop_v2`。显式 `DB_DATABASE` 原样使用。SQLite 继续使用文件路径默认值。连接前创建对应数据库，已有数据库可用 `DB_DATABASE` 明确指定。

应用从 `config/database.rs` 读取数据库配置，默认连接为 `sqlite`。请先创建 `database/database.sqlite`，也可设定 `DB_DATABASE=:memory:` 使用临时数据库。相对 SQLite 路径以应用根目录为基准。内存库使用单个物理连接，默认使用私有缓存，可在 URL 中显式启用共享缓存。

应用内置 SQLite 3.54.1。可写 SQLite 文件默认使用 WAL。SQLite 连接默认使用 `synchronous=NORMAL`，锁等待超时为 5 秒，并启用外键约束。URL 支持 `journal_mode`、`synchronous`、以毫秒计的 `busy_timeout`、`foreign_keys` 和 `statement_cache_capacity`。例如，`sqlite://database/app.sqlite?mode=rwc&busy_timeout=1500` 允许 SQLite 创建文件，锁等待上限为 1.5 秒。这些 URL 参数优先于对应的连接配置。用 `mode=ro` 以只读方式打开已有文件。

SQLite 统一通过 `rusqlite` 执行框架查询、事务和迁移。 未指定数据库 URL 时，`artisan install:init` 会在更新应用配置前创建缺失的父目录，并打开或创建指定的 SQLite 文件。显式设置 `DATABASE_URL` 时，按 URL 指定的模式打开数据库。

在代码中配置 SQLite 时，从 `openrust::config::database` 导入 `ConnectionConfig` 和 `SqliteOptions`。将结果转换为 `openrust::config::Value`，放入 `database.connections`。相对文件名以应用根目录为基准。`SqliteOptions::new()` 使用私有内存数据库。用 `create_if_missing(true)` 允许连接创建文件，用 `read_only(true)` 以只读方式打开文件。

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

MySQL 使用 `DB_CONNECTION=mysql`，并配置 `DB_HOST`、`DB_PORT`、`DB_DATABASE`、`DB_USERNAME` 和 `DB_PASSWORD`。应用配置通过 `DB_URL` 设置连接的 `url`，由其提供驱动和连接凭据。应用的 MySQL 连接默认要求 TLS。可用 `MYSQL_ATTR_SSL_CA` 启用证书与主机名验证，也可在连接配置中指定 `ssl_mode` 和 `ssl_ca`。 `verify_identity` 校验证书链和服务器名称。`verify_ca` 校验证书链。

MySQL 和 MariaDB 默认通过 `mysql_async` 在 TCP 连接上执行框架查询、事务和迁移。Unix 套接字连接必须使用原生驱动、UTF-8 路径并显式设置 `ssl_mode=disabled`。需要 TLS 时请使用 TCP。

MySQL 和 MariaDB 使用 `mysql_async`，PostgreSQL 使用 `tokio-postgres`。请从连接配置、URL 和 `read`、`write`、`direct` 覆盖项移除 `native_driver=false`。框架会在创建连接池前拒绝该选项。

框架运行时不再依赖 SQLx。通过 `Row` 读取结果，使用 `DatabaseError::as_server_error()` 获取服务端诊断。断连检测器不再识别外部 SQLx 错误。

导出和恢复 Schema 快照要求使用原生写连接。MySQL 和 MariaDB 跨连接子查询的两端都要使用原生驱动，且服务器端点必须匹配。

在非 Unix 平台上，MySQL、MariaDB 和 PostgreSQL 不接受非空 `unix_socket`。

### MariaDB {#mariadb}

设置 `DB_CONNECTION=mariadb`，主机、数据库、凭据及 TLS 设置与 MySQL 相同。通过 `DB_URL` 配置时使用 `mariadb://`。为校验服务端证书和名称，将 `MYSQL_ATTR_SSL_CA` 指向服务端 CA 证书，`DB_HOST` 使用证书所覆盖的名称或地址。

MariaDB 方言支持 JSON 列更新和从 JSON 生成列。`uuid()` 在 10.7 之前使用 `char(36)`，从 10.7 起使用原生 `uuid`。数据库队列从 10.6 起使用 `SKIP LOCKED`。实测版本见[发布矩阵](../prologue/releases.md)。

### SQL Server {#sql-server}

设置 `DB_CONNECTION=sqlsrv`，并配置 `DB_HOST`、`DB_PORT`、`DB_DATABASE`、`DB_USERNAME` 和 `DB_PASSWORD`。连接 URL 使用 `sqlsrv://`。数据库驱动使用 Rust TDS 客户端，要求 TLS 并校验服务端证书。使用私有 CA 时，将 `DB_SSL_CA` 指向签发证书，并使用服务端证书覆盖的主机名或地址。

实测安装使用 SQL Server 2017 或 2022 上已创建的数据库。在启动 HTTP 和数据库队列 Worker 前执行 `artisan migrate --force`。实测构建见[发布矩阵](../prologue/releases.md)。

通过 IPv6 连接时，`DB_HOST` 使用 `::1` 等字面地址，端口单独设置在 `DB_PORT`。URL 中的地址用方括号包裹，例如 `sqlsrv://user:password@[::1]:1433/app`。

### MySQL 5.7 TLS {#mysql-57-tls}

MySQL 5.7.44 需要能通过 ECDHE 协商 TLS 1.2 的服务端构建。Oracle 通用 Linux 归档使用 RSA 服务端证书和以下 `mysqld` 配置。通过 `ssl-ca`、`ssl-cert` 和 `ssl-key` 配置 CA、服务端证书及私钥。

```ini
[mysqld]
require_secure_transport=ON
tls_version=TLSv1.2
ssl_cipher=ECDHE-RSA-AES128-GCM-SHA256:ECDHE-RSA-AES256-GCM-SHA384
```

应用的 `MYSQL_ATTR_SSL_CA` 指向 CA 证书，`DB_HOST` 使用服务端证书中的名称或地址。

#### Oracle Linux 7 镜像 {#mysql-57-oracle-linux-7}

原版 `mysql:5.7` 镜像缺少 MySQL 客户端所需的服务端 ECDHE 设置。从仓库根目录构建派生镜像。它为固定的 MySQL 5.7.44 服务端启用临时曲线选择，并应用上面的 TLS 配置。

```sh
docker build --platform linux/amd64 -t openrust/mysql57-ecdhe docker/mysql57-ecdhe
```

使用 `openrust/mysql57-ecdhe` 时沿用原镜像的数据库挂载和环境变量。挂载 RSA 服务端证书和私钥，并为 `--ssl-ca`、`--ssl-cert` 和 `--ssl-key` 传入容器内路径。应用通过 `MYSQL_ATTR_SSL_CA` 和 `DB_HOST` 校验证书与服务端名称。见[发布矩阵](../prologue/releases.md)。

### 读写连接

在 `config/database.rs` 的具名连接中配置 `read` 和 `write`。每个角色继承公共配置，并覆盖自己的字段。MySQL 在建立池配置时打乱主机列表，主机不可用时尝试下一个。密码由环境提供。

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

查询默认走读库。写入和事务走写库。`sticky` 默认为 `true`，同一次 HTTP 请求或 Artisan 执行中，修改数据后的查询走写库。设为 `false` 可关闭此行为。Eloquent 的 `first_or_create` 和 `update_or_create` 始终从写库开始查找，包括关闭 `sticky` 时。直接使用 `DatabaseManager` 时，连接克隆共享路由状态，可用 `forget_record_modification_state` 清除。用 `select_from_write_connection` 将单次查询发往写库。

类型化查询的 `update()` 或 `delete()` 影响零行时，不会让后续读取切换到写库，也不会清除之前写入产生的粘性状态。请直接使用框架的 `QueryResult`，不再转换 SQLx 驱动结果。

需要让同一会话的后续请求读到最近写入的数据时，在 `web` 组的 `StartSession` 后追加 `openrust::http::middleware::PreventStaleDatabaseReads::default()`。默认连接写入后两秒内，读取走写库。只读请求不会延长窗口。用 `PreventStaleDatabaseReads::new(std::time::Duration::from_secs(5))` 改为五秒，传入 `Duration::ZERO` 则关闭。


MySQL 或 PostgreSQL 拒绝连接时，通过 `error.original()` 匹配 `DatabaseError::ConnectionRefused { endpoint, .. }` 获取主机和端口或套接字路径。原生驱动直接报告拒绝结果。连接池已满时，仍在 `acquire_timeout` 内等待可用连接。

通过 `error.original()` 匹配 `DatabaseError::Pool { reason, .. }`，无需检查 SQLx 错误。`PoolError::TimedOut` 表示获取连接超时，`PoolError::Closed` 表示连接池已关闭。

使用 SQLite、MySQL 或 PostgreSQL 时，可将 `openrust::Error` 传给 `db::is_unique_violation(&error)`、`db::is_foreign_key_violation(&error)` 或 `db::is_check_violation(&error)`，分别判断唯一、外键或 CHECK 约束冲突。拿到 `DatabaseError` 时可直接调用同名方法，如 `error.is_foreign_key_violation()`。

引擎报错时 `error.as_server_error()` 返回 `Some(&ServerError)`，连接池超时则返回 `None`。`kind` 是统一的 `ErrorKind`，`code` 是 SQLSTATE 或 SQLite 扩展码，`mysql_errno` 是 MySQL 错误编号。PostgreSQL 还可能提供 `constraint` 和 `routine`。

参数转换失败会返回 `DatabaseError::Encode`。`ColumnDecode` 标明出错的列，内部可能包含 `DatabaseError::Decode`。可沿错误链查看原始转换错误。

`DatabaseError::Io` 的 `source` 提供原始 `std::io::Error`。包含端点信息的连接拒绝错误使用 `ConnectionRefused`。

用 `db::is_lost_connection(&error)` 判断应用错误是否来自断开或无法继续服务的连接。`Query` 默认不重放失败语句。仅在事务外且语句可安全重复执行时调用 `retry_on_lost_connection()`。

MySQL、MariaDB 在借出复用连接时执行探活。原生 PostgreSQL 检查空闲至少一分钟的连接，系统挂起时间也计入空闲时间。单次探活最多使用 `acquire_timeout` 内的五秒。探活失败时，连接池丢弃该连接，并在剩余时间内获取健康连接。

PostgreSQL、MySQL、MariaDB 和文件型 SQLite 可在具名连接或连接 URL 中按秒配置 `idle_timeout` 和 `max_lifetime`，默认分别为 600 秒和 1800 秒。在连接配置中将字段设为 `null` 即可关闭对应限制。内存 SQLite 始终保留连接以保存数据库内容。

原生驱动将主机休眠的时间计入这两项限制。活动事务会保留连接，直到事务结束。

在 PostgreSQL、MySQL、MariaDB 或 SQLite 的连接配置中设置 `init_sql`，可在每次建立物理连接时运行可信 SQL。按执行顺序提供 SQL 字符串数组。所有语句成功后，连接池才会借出连接。等待连接、建立连接和执行这些语句共用同一个 `acquire_timeout`。

## 查看数据库结构 {#inspecting-the-database}

运行 `./artisan db` 打开默认连接的命令行客户端，或用 `./artisan db pgsql` 指定连接。请将对应的 `sqlite3`、`mysql`、`mariadb`、`psql` 或 Go 版 `sqlcmd` 放入 `PATH`。SQLite 需要已有的数据库文件。PostgreSQL 配置直连时默认使用直连，`--pooled` 选择连接池端点。`--read` 和 `--write` 分别选择读、写连接，不能同时使用。客户端退出码会传回调用方。

SQL Server 连接配置数据库登录凭据后可运行 `./artisan db sqlsrv`。Artisan 通过子进程环境传递密码。客户端要求加密连接，并使用系统信任库。连接设置了自定义 `ssl_ca` 时，Artisan 会拒绝启动客户端。需要使用私有 CA 时，请配置系统信任库并省略该连接的 `ssl_ca` 设置。[安装 sqlcmd](https://learn.microsoft.com/en-us/sql/tools/sqlcmd/sqlcmd-download-install)

用 `db:show` 列出表和视图，用 `db:table` 查看单表的列、索引和外键。两者默认使用应用的数据库连接，传入 `--database` 可选择已配置的具名连接。

```sh
./artisan db:show
./artisan db:table users --database=pgsql
./artisan db:table public.users --database=pgsql --json
```

命令读取结构元数据，不扫描数据行。表名遵循 Schema API 的前缀和可选 schema 限定规则。脚本可传入 `--json`。连接未知、表缺失或查询失败时返回退出码 1。

### 监控连接数

运行 `./artisan db:monitor` 查看默认连接写库所在服务器的连接数。要同时检查多个具名连接并设置告警阈值，可运行 `./artisan db:monitor --databases=mysql,pgsql --max=100`。

MySQL 和 MariaDB 读取 `Threads_connected`，PostgreSQL 统计整个实例的客户端连接，SQL Server 统计当前账号可见的用户会话。统计包括监控连接本身。SQLite 无服务端统计，命令返回退出码 1。

当连接数达到或超过指定的正整数阈值时，命令显示 `ALERT`，并为每个连接名派发一次 `openrust::database::events::DatabaseBusy` 事件，包含 `connection_name` 和 `connections`。检查成功时即使触发告警也返回退出码 0。省略 `--max` 时只报告连接数。

## 执行 SQL

在应用生命周期内使用 `Db::select`、`Db::select_one`、`Db::scalar`、`Db::insert`、`Db::update`、`Db::delete` 和 `Db::statement`。SQL 使用 `?` 占位符，参数单独传入。`select_one` 返回可选行，`scalar` 在无匹配行时返回 SQL null，有结果时必须只有一列。`update` 和 `delete` 返回受影响的行数。`unprepared` 执行原始 SQL，应传入由应用控制的文本。

`Db::connection(Some("name"))` 解析具名连接并共享应用内的连接池。查询异步执行，参数使用带类型的值。MySQL 的无符号整数和定点小数保留完整精度，定点小数结果以文本表示。

SQLite 查询返回 `REAL` 时，读取为 `Decimal` 会舍入到 15 位有效数字并移除尾随零，避免 `0.1 + 0.2` 等结果携带二进制浮点误差。SQLite 文本和整数保留其十进制精度。

`Decimal` 在输出符合解析位数上限时使用普通十进制文本。带小数位的零保留其位数，例如 JSON 中的 `"0.00"`。MySQL 和 PostgreSQL 保留定点列在数据库中存储的小数位。SQLite 需要原样保留写入的小数位时，使用 `TEXT` 列。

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

### 查询多个结果集 {#selecting-multiple-result-sets}

使用 `Db::select_result_sets` 执行可返回多个结果集的 MySQL 预处理语句，例如存储过程调用。结果按返回顺序排列，并保留空结果集。MySQL 的 `CALL` 还会在最后返回一个空的状态结果集。

传入 `true` 时遵循正常的读连接路由，传入 `false` 时使用写连接。在事务中通过事务对象调用该方法，查询会在事务所在连接上执行。SQLite 对该接口返回 `DatabaseError::UnsupportedOperation`。

```rust
use openrust::database::{Connection, DatabaseResult, Row};

async fn find_active_users(db: &Connection, active: bool) -> DatabaseResult<Vec<Vec<Row>>> {
    db.select_result_sets("CALL find_active_users(?)", &[active.into()], true).await
}
```

### 使用命名绑定 {#using-named-bindings}

使用 `:name` 占位符，并通过 `Bindings::Named` 传入对应的值。键可以带前导冒号，键的排列顺序无需与 SQL 一致。

为每个命名参数绑定值，每条语句使用一种占位符。SQLite 允许重复使用同一个名称。使用 MySQL 原生预处理时，每处占位符使用不同名称。

```rust
use openrust::{database::{Bindings, DatabaseResult, Row}, support::facades::Db};

async fn find_user(id: i64) -> DatabaseResult<Option<Row>> {
    Db::select_one(
        "SELECT * FROM users WHERE id = :id",
        Bindings::Named(&[("id", id.into())]),
    ).await
}
```

### 使用多个数据库连接

用 `Db::connection(Some("reporting"))` 按名称选择连接。用 `::read` 和 `::write` 后缀直接选择对应角色，例如 `Db::connection(Some("reporting::read"))`。

#### 作用域内的默认连接 {#scoped-default-connection}

用 `Db::using_connection` 为一个 Future 内的查询、模型和新事务统一选择具名默认连接。显式指定的连接优先。Future 返回、发生 panic 或被丢弃后，恢复外层默认连接。连接在操作需要时解析。

在应用作用域内，`db::using_connection` 可原样返回任意异步结果，例如 `db::using_connection("reporting", async { db::manager().default_connection_name() }).await` 直接返回连接名。

```rust
use openrust::database::Db;

let total = Db::using_connection("reporting", async {
    Db::table("reports")?.count().await
}).await?;
```

`openrust::task::spawn` 和 `openrust::task::spawn_blocking` 会把当前选择带入新任务。原生 Tokio 任务可通过显式传入的数据库管理器使用其配置默认值。新建的 `Application::scope` 从配置中的默认连接开始。已开启的事务继续使用原连接。

#### 执行时选择连接 {#execution-time-connection}

`Db::table` 在查询执行时解析当前应用的默认连接。通过 `connection("reporting")` 可选择已配置的具名连接。`to_sql()` 和 `get_bindings()` 使用当前连接生成诊断信息，同一个构造器随后可在另一应用作用域执行并重新解析连接。`Connection::table` 使用显式连接，`Transaction::table` 使用所绑定的事务。

```rust
use openrust::database::Db;

let named = Db::table("execution_routes")?.connection("reporting");
let marker = named.value::<String>("marker").await?;
```

#### 直连别名 {#direct-connection-alias}

对 MySQL 和 SQLite，`Db::connection(Some("mysql::direct"))` 会让读写操作都使用该连接的写端点。将 `mysql` 替换为实际连接名。查询日志和事件记录为 `QueryRole::Direct`。未配置独立直连端点时也回退到写端点。

PostgreSQL 的 `direct` 配置非空时，`Db::connection(Some("pgsql::direct"))` 选择独立端点。按需设置 `DB_DIRECT_HOST`、`DB_DIRECT_PORT`、`DB_DIRECT_USERNAME`、`DB_DIRECT_PASSWORD` 和 `DB_DIRECT_SSLMODE`。具名连接的 `direct` 选项继承其基础配置。迁移和账本操作默认走该端点。显式的 `::read`、`::write`、`::direct` 后缀按调用方指定的角色执行。

PgBouncer 事务池使用 `max_prepared_statements=0` 时，选用原生驱动并将 `statement_cache_capacity` 设为 `0`。查询构建器、`Connection::query` 和 `query!` 在事务内外均使用无名预备语句。设置 `sslmode=verify-full` 可校验服务器证书和主机名。使用私有证书颁发机构时，以 `sslrootcert` 指定 CA 证书路径。

PostgreSQL 的 `SslMode::Allow`（`allow`）先尝试明文连接。旧版类型化配置将 `allow` 解析为 `prefer`。需要优先尝试 TLS 时，请显式使用 `SslMode::Prefer`（`prefer`）。两种模式都允许明文连接。

使用 `Connection::query` 或 `query!` 时，PostgreSQL 会保留可空基础类型和 `Decimal` 的参数类型。例如，`None::<i32>` 是 `integer` 参数，`None::<Decimal>` 是 `numeric` 参数。同一类型参数在 `Some` 和 `None` 间切换时可复用缓存的预备语句。

PostgreSQL 根据所在表达式或目标列推断字符串、ULID、JSON 和向量参数的 SQL 类型。表达式存在类型歧义时，在 SQL 中显式转换占位符，例如 `concat($1::text, $2::text)`。

当 PostgreSQL 推断出 `uuid` 或 `inet` 时，`Connection::query` 和 `query!` 可以绑定 UUID 字符串以及带可选网络前缀的 IPv4 或 IPv6 地址。PostgreSQL 也接受 `cidr`、`numeric` 等由 SQL 上下文确定类型的字符串值。具名和无名语句均可混用文本格式的字符串参数和二进制格式的类型化参数。

PostgreSQL 默认使用原生驱动。直连的语句缓存容量默认为 100，每个物理连接按 SQL 文本和参数类型缓存语句。

在代码中使用 `openrust::config::database` 的 `ConnectionConfig::postgres(PostgresOptions::new())` 构造 PostgreSQL 连接。可在 `PostgresOptions` 中配置地址、数据库、TLS 凭据及启动参数。启用双向 TLS 时同时设置客户端证书和私钥。将连接转换为 `openrust::config::Value` 后加入 `database.connections`。证书的相对路径以应用根目录为基准。显式使用 Unix 套接字时，传入套接字所在目录。

Artisan 将所选连接的 TLS 凭据传给 PostgreSQL 客户端。`schema:dump` 调用 `pg_dump`，加载 SQL 快照时调用 `psql`，加载自定义归档时调用 `pg_restore`。请在运行 Artisan 的主机上安装这些 PostgreSQL 客户端程序。

在事务外，如果 PostgreSQL 在执行前拒绝缓存的结果列结构，或报告预备语句已释放，驱动会重新预备并重试一次。在事务内，调用方会收到 PostgreSQL 错误。

PostgreSQL 查询结果可以将文本类型、枚举标签、`citext`、`json` 和 `jsonb` 解码为 Rust 的 `String`。UUID 使用 `Uuid` 读取，精确小数使用 `Decimal`。如需将其他列读取为文本，在 SQL 中转换结果，例如对 `inet` 列使用 `SELECT host::text AS host`。

`DB_POOLED=true` 或配置 `direct` 端点时，默认原生连接在池化端点使用无名语句。池化端点不接受 `native_driver=false`。设置正数 `statement_cache_capacity`，连接使用具名语句，需启用 PgBouncer 的具名语句跟踪。保持应用和服务器的 `search_path` 一致，迁移使用直连端点。

#### 设置连接的时间精度 {#database-connection-time-precision}

将 `ConnectionConfig::time_precision` 设为 `0` 到 `6`，可控制小数秒位数。类型化连接默认使用 `6`。调用 `Database::apply_env` 时，`DB_TIME_PRECISION` 覆盖默认连接的精度。

当 `SUM` 返回 PostgreSQL `NUMERIC` 或 MySQL `DECIMAL` 时，`scalar::<i64>()` 可以读取 `42.00`，但会拒绝 `42.01` 和超出 `i64` 范围的值。文本列不做此转换。派生 `Newtype` 的类型沿用内部类型的解码规则。

使用 `db::Value::json(value)` 显式按 JSON 绑定可序列化值。例如 `db::Value::json(vec![1_u8, 2])` 绑定的是 `[1,2]`，而非二进制数据。序列化失败时，执行查询会返回错误。

SQLite 类型化 SQL 将时间戳转为 UTC 并显式写入 `+00:00`，例如 `2024-02-29T23:30:00.120+00:00`。本地日期时间保留原值，不附加时区偏移。原生驱动在格式化前按配置截断小数秒。

PostgreSQL 二进制解码会拒绝无限日期和时间戳、超出支持范围的日期时间以及 `TIME '24:00:00'`。使用 `try_get` 处理列解码错误；如需保留字面值，请在 SQL 中显式转换为文本。

MySQL 和 MariaDB 的 `TIME` 可以表示时长。负值和达到或超过 24 小时的时长应按文本读取，不应作为一天中的时间读取。二进制协议中的全零日期解码为 `NULL`，午夜仍是有效时间。

将 SQLite 结果读为 Jiff `DateTime` 或 `Timestamp` 时，整数表示 Unix 秒，浮点数表示儒略日。对于文本，`DateTime` 保留当地日期和时间，`Timestamp` 按偏移量换算，未指定偏移量时使用 UTC。

框架查询在编码前按配置精度截断类型化时间和日期时间参数。Schema 时间列省略精度时使用连接精度。显式指定的列精度优先用于列定义。

#### 配置读写端点 {#typed-database-endpoints}

使用 `ConnectionConfig::read` 和 `ConnectionConfig::write` 指定 `Endpoint`。类似 `replica:5432` 的地址继承来源连接的数据库、凭据和选项。完整 URL 为同一数据库驱动提供独立的连接设置。读写端点共用连接池限制和会话初始化。

用 `DB_READ_HOSTS` 设置逗号分隔的地址或完整 URL 列表，用 `DB_WRITE_URL` 设置写库 URL。配置读库后，如果所有读库候选均连接失败，读取会返回读库错误。事务及写入成功后的黏滞读取使用写库。

#### 定义数据库配置段 {#typed-database-configuration-section}

应用可在 `#[openrust::config::section(key = "database")]` 函数中返回 `Database`，并通过 `add_connection` 添加具名连接。`Database::from_env` 从 `DB_CONNECTION` 读取默认连接名，变量缺失时使用 `postgres`。添加连接后调用 `apply_env`，即可用 `DATABASE_URL`、`DB_MAX_CONNECTIONS` 和 `DB_STICKY` 覆盖默认连接中的对应设置。

启用[托管平台模式](../the-basics/requests.md#configuring-trusted-hosts)时，类型化配置将 PostgreSQL、MySQL 或 MariaDB 的 `DATABASE_URL` 凭据中直接写出的 `+` 解释为空格。凭据中的加号用 `%2B` 表示。

HTTP 与数据库共用此开关。值不区分大小写。`1`、`true`、`(true)`、`yes`、`on` 启用，未设置、空值、`0`、`false`、`(false)`、`no`、`off`、`null`、`(null)`、`empty`、`(empty)` 关闭。其他值会导致配置错误。仅在受信任的平台代理后启用此开关，避免客户端伪造转发信息。

#### 连接池超时和会话初始化 {#database-pool-timeouts-and-initialization}

SQLite、PostgreSQL、MySQL 和 MariaDB 可通过 `ConnectionConfig` 的 `acquire_timeout`、`idle_timeout` 和 `max_lifetime` 设置时长，例如 `Duration::from_millis(250)`。获取超时涵盖等待连接和建立会话。将 `idle_timeout` 或 `max_lifetime` 字段设为 `None` 可关闭对应限制。

使用 `initialize` 在每次建立物理连接时依次执行可信 SQL。初始化失败的连接无法用于查询。传入 SQL 字面量或通过 `AssertSqlSafe` 显式声明为可信的语句。

`openrust::db::SqlStr::from_static` 保存静态 SQL 时无需分配内存。对已审查的运行时 SQL，可导入 `openrust::db::SqlSafeStr` 并使用 `AssertSqlSafe(sql).into_sql_str()`。这个包装不会校验或转义输入，用户提供的值应作为参数绑定。

#### 配置 MySQL 和 MariaDB {#mysql-and-mariadb-connection-options}

使用 `openrust::config::database` 的 `ConnectionConfig::mysql(MySqlOptions::new())` 或 `ConnectionConfig::mariadb(MySqlOptions::new())`。将配置转换为 `openrust::config::Value` 后加入 `database.connections`。可配置每个物理连接的字符集和语句缓存容量，容量为零时关闭预备语句缓存。使用显式 Unix 套接字时，向 `socket` 传入套接字文件路径。

`MySqlOptions` 默认使用 `SslMode::Prefer`。使用 `SslMode::VerifyFull` 验证服务器身份。启用双向 TLS 时同时设置客户端证书和私钥。证书的相对路径以应用根目录为基准。Artisan 运行 MySQL 和 MariaDB 快照客户端时也会传递这些凭据。

#### 断开、重连及清除连接 {#reconnecting-database-connections}

`Db::disconnect` 退役当前读写连接池，下一次异步操作按当前配置建立新池。`Db::reconnect` 立即刷新连接池，保留逻辑连接和查询日志。`Db::purge` 同时清除缓存的连接，下次解析会创建新的逻辑连接。

`Db::purge` 保留活动事务和读写路由状态。旧句柄继续使用原连接池，后续解析的句柄使用新池。如需立即停用原池，请先调用 `Db::disconnect` 再调用 `Db::purge`。

进行中的事务继续使用原会话直到结束。已取得会话的操作可以完成，新操作使用替换后的连接池。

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

#### 恢复丢失的数据库连接 {#recovering-lost-connections}

事务外执行语句时，驱动报告连接丢失后会刷新连接池并重试一次语句。重试成功只派发一次 `QueryExecuted`。最外层 `BEGIN` 期间丢失连接也可重试一次。

活动事务的断线错误交给调用方。池化游标可在返回首行前重试。如果服务器在响应丢失前已完成写入，重试可能再次执行该写入。

### 预演查询 {#previewing-queries}

用 `Db::pretend` 或指定连接的 `pretend` 收集 SQL。预演只记录 SQL，读操作返回空结果，写操作按方法返回成功或零影响行。查询前回调和查询事件照常运行。返回的条目包含渲染后的 SQL 和原始绑定值，预演日志独立于实时查询日志。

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

预演作用于当前异步作用域中的指定连接。独立启动的任务进入自己的作用域。用 `pretending()` 检查当前是否在预演，用 `without_pretending` 在预演中显式执行真实操作。事务的开始、提交和回滚需要真实执行作用域。

### 查询执行前回调 {#before-executing}

用 `Db::before_executing` 或 `DatabaseManager::before_executing` 向所有连接注册，也可以在指定连接上调用 `before_executing`。回调收到耗时为零的 `&QueryInfo`。先运行管理器回调，再按注册顺序运行连接回调。回调返回错误会中止本次查询及后续回调。游标首次轮询时运行回调。驱动层重放同一次查询时跳过回调。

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

需要在异步回调中访问 SQL、绑定、连接和活动事务句柄时，使用 `before_executing_with_transaction`。通过门面调用时会注册到默认连接。

### 连接建立事件 {#connection-established}

通过 `ConnectionEstablished` 初始化应用连接。连接解析返回惰性句柄，首次异步操作会在使用连接池前等待事件完成。也可通过 `establish().await` 显式触发。每个具名连接在每次创建连接池时派发一次。监听器可直接在事件携带的连接上等待 SQL 执行。 派发返回监听器错误时，由发起操作接收该错误。如果派发在监听器执行期间被取消，下一次操作会重试派发。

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

### 监听查询事件 {#listening-for-query-events}

`db::listen` 和 `DatabaseManager::listen` 为管理器下的所有连接注册同步 `QueryInfo` 回调。`connection.listen` 只对该连接及其克隆生效。管理器回调先执行。游标只在首次成功响应时通知一次。原先接收 `QueryExecuted` 事件的 `connection.listen(listener)?` 改用 `connection.listen_event(listener)?`，`Db::listen` 不变。

同步监听器也接收执行成功的事务控制语句，包括创建、释放和回滚保存点。这些通知没有绑定参数。需要当前事务层级时，请订阅事务生命周期事件。

通过 `Db`、连接或事务调用 `scalar`、`insert`、`update` 或 `delete` 时，`QueryInfo` 和驱动执行错误的查询详情都会记录应用调用位置。`Db` 在执行操作时解析连接，在进入作用域前创建的 Future 也会使用该作用域的默认连接。

游标在首次响应前失败时，不会发送成功通知。后续取行失败时，监听器已经执行过一次，不会重复通知。即使 PostgreSQL 分批取行，也可通过 `error.query_error()` 查看原始查询和调用位置。

事务和保存点控制语句成功执行后，框架在释放会话锁后通知监听器。嵌套回滚及其保存点释放合并为一次通知。丢弃事务触发的自动清理不发送通知。

管理器和连接的 `before_starting_transaction` 回调接收连接名和当前层级（最外层事务开始前为零）。返回错误可阻止开启事务或保存点。连接的异步钩子改用 `before_starting_transaction_with_context`，`Db` 门面保留异步接口。

使用 `Db::listen` 监听应用连接的成功查询。`QueryExecuted` 包含原始 SQL、绑定参数、读写角色、连接和 `Duration` 耗时。游标在首次成功响应时派发一次，包括空结果。耗时截至该响应。等待连接池连接的监听器可在游标释放连接后继续执行，包括调用方提前丢弃游标时。

### 监控累计查询耗时 {#monitoring-cumulative-query-time}

使用 `Db::when_querying_for_longer_than` 监控默认连接，也可在具名连接上注册。累计耗时超过阈值后，每个处理器执行一次。`reset_total_query_duration` 清零耗时。`allow_query_duration_handlers_to_run_again` 允许处理器再次执行。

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

### 查看查询日志 {#inspecting-query-logs}

`QueryExecuted::to_raw_sql()` 将原始语句及绑定值渲染为诊断 SQL。渲染保留引号文本、标识符及注释里的占位符。数据库仍用预处理语句和独立绑定执行查询。

查询日志默认关闭。可在连接上开启，也可通过 `Db` 为默认连接开启。`get_query_log` 返回 SQL 和绑定值，`get_raw_query_log` 返回嵌入值的 SQL。`disable_query_log` 停止记录，`flush_query_log` 清除已记录的条目。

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

## 数据库事务

单次事务使用 `connection.transaction(async |tx| { ... })`，最多尝试三次使用 `connection.transaction_with_attempts(3, async |tx| { ... })`。同一连接上的查询和模型共享事务。不可重复的副作用应放在重试回调之外。原有装箱回调迁移到 `connection.transaction_boxed(callback, attempts)`。`Db::transaction` 门面仍接收两个参数。

MariaDB 启用 InnoDB 快照隔离时，`first_or_create` 或 `update_or_create` 的锁定回读遇到快照之后提交的记录，可能返回错误 `1020`。MariaDB 会回滚整个事务。有剩余尝试次数时，数据库驱动会开启新的外层事务并重跑回调。仅配置一次尝试时会返回原始数据库错误。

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

手动控制时调用 `begin_transaction().await?`，然后在返回的句柄上调用 `commit` 或 `roll_back(None)`。在句柄上再次调用 `begin_transaction` 会创建保存点。`roll_back(Some(level))` 回滚至指定层级，层级零回滚整个事务。丢弃活动句柄会回滚尚未提交的操作。MySQL 的 DDL 等语句可能隐式提交，请放在要求原子性的事务之外。

用 `transaction.scope(...)` 让普通查询加入手动事务。在同一连接上嵌套调用 `Db::transaction` 会创建保存点。嵌套事务失败后回滚自身的写入，外层可继续。使用事务的工作须在开启事务的任务中等待，保存点分支须依次执行。需要独立会话时，通过 `connection.outside_transaction()` 使用连接池。

### 事务内的流式读取 {#transaction-cursors}

PostgreSQL 对可以声明游标的查询使用服务端游标，每批读取 1000 行。两次取数之间可在同一连接上执行其他查询。游标使用声明时的快照，批次间写入的数据不会出现在该游标的结果中。首批结果返回时，查询日志记录一次原始 SQL。

下例在同一个 PostgreSQL 事务中将符合条件的 ID 从 `cursor_sources` 写入 `cursor_copies`。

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

SQLite、MySQL 以及 PostgreSQL 中无法声明游标的语句（例如修改数据的 CTE）会在流式读取期间占用连接。读完或丢弃游标后再执行其他查询。MySQL 或 MariaDB 原生游标在返回一行后被丢弃时，下一条命令会在原事务连接上清理剩余结果。读取期间发生断线会中断事务。提前丢弃的 PostgreSQL 服务端游标会在下次声明时清理。保存点结束后，在该保存点中打开的游标无法继续取数。

在数据库响应前取消取数会中断事务。

### SQL 模板 {#sql-templates}

托管查询的 `bind` 在查询诊断中记录参数的 Rust 类型。`bind_visible` 还会记录原始参数的 `Debug` 文本。敏感值使用 `bind`。

监听器通过 `QueryExecuted::query_info()` 获取托管查询及连接、事务和 Schema 会话中普通 SQL 的执行信息，包括连接名、驱动、带占位符的 SQL、参数诊断和调用位置。普通位置参数和命名参数的值在 `QueryInfo` 中隐藏。托管查询的驱动执行失败时，`DatabaseError::query_error()` 返回的 `query` 字段提供同样的信息。错误文本显示连接名、驱动和 SQL。可以通过 `source()` 读取原始驱动错误。

`QueryInfo.driver` 现为 `db::Driver`。可分别匹配 `db::Driver::MariaDb` 和 `db::Driver::MySql`，或用 `info.driver.as_str()` 取得配置名。绑定诊断类型为 `db::Binding`。普通连接及事务语句在驱动执行失败时也会附带查询信息，包括 SQL Server。请使用占位符，直接写入 SQL 的字面量仍然可见。

`QueryInfo::read` 表示使用读取方法，包括显式走写库的读取。`joined_transaction` 标记通过连接加入已有事务的查询，直接在事务上创建的查询取值为 `false`。`elapsed` 统计驱动执行耗时，排除连接池等待和应用处理游标结果的时间。

托管查询的 `DatabaseError::query_location()` 指向查询构造处，也覆盖查询前回调拒绝、获取连接失败和框架校验错误。可对 `DatabaseError::original()` 匹配原始数据库错误。转换为 `openrust::Error` 时，应用诊断会使用查询位置。

SQLite 和 PostgreSQL 上的 `Query::insert_returning_id` 从单列整数 `RETURNING` 读取 ID。语句没有返回行时得到 `None`。MySQL 和 MariaDB 省略 `RETURNING`，由驱动读取生成的自增 ID。

托管查询可绑定 `u8`、`u16`、`u32`、`u64` 和 `usize` 无符号参数。PostgreSQL 按 `bigint` 绑定这些类型及其类型化 `NULL`。PostgreSQL 和 SQLite 在执行查询前拒绝超过 `i64::MAX` 的值。MySQL 和 MariaDB 接受完整的 `u64` 范围。

托管的 `Connection::query`、`Transaction::query` 和 `query!` 可绑定 `openrust::time::civil::{Date, Time, DateTime}`、`Timestamp` 和 `ZonedDateTime`。`ZonedDateTime` 按其 UTC 时刻绑定。可选值为空时绑定对应参数类型的 SQL `NULL`，连接精度适用于小数秒。

`Connection::query`、`Transaction::query` 以及在托管连接或事务上调用的 `database::query!` 返回 `Query`。`statement`、`insert` 和 `unprepared` 返回 `QueryResult`。用 `rows_affected()` 读取影响行数，用 `last_insert_id()` 读取驱动返回的 ID。PostgreSQL 用 `RETURNING` 读取插入的 ID。`select_result_sets()` 为每组结果返回一个 `ResultSet`，包括空结果集。用 `each_as` 流式读取实现了 `FromRow` 的记录。

`database::query!` 接收 SQL 字符串字面量。宏按所选驱动将 `{id}`、`{user.profile.email}` 等捕获值绑定为参数。只传入 SQL 字面量时，构造查询会保留应用当时的默认连接。需要明确选库时，将连接作为第一个参数传入。

```rust
use openrust::database::{self, DatabaseResult};

pub async fn load_note(id: i64) -> DatabaseResult<Option<String>> {
    database::query!("SELECT note FROM template_records WHERE id = {id}")
        .scalar::<String>()
        .await
}
```

在 `IN` 中用 `{...ids}` 展开列表，在 `INSERT` 中用 `{...records(id, profile.note)}` 展开多行。列表或行集合至少要有一个元素。字面花括号用 <code v-pre>{{</code> 和 <code v-pre>}}</code> 表示，SQL 引号和注释中的字面花括号也使用这个写法。查询结果使用框架 `Row`。

对运行时选择驱动的查询，在具名字段结构体上派生 `database::FromRow`，再通过 `select_as` 或 `select_one_as` 读取。列名与字段名不同时用 `#[db(rename = "column")]` 指定列名，用 `#[db(json)]` 将 JSON 列解码为字段类型。

SQL 模板可以绑定 `Uuid`、`Ulid`、`IpAddr`、`Ipv4Addr` 和 `Ipv6Addr`，也可以通过 `scalar` 或 `FromRow` 读取这些类型。`Uuid` 在 PostgreSQL 使用 `uuid` 列，在 MySQL 和 SQLite 使用文本列。ULID 和 IP 地址在三个驱动上均使用文本列。可空的标识符和地址用 `Option<T>` 表示。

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

应用类型可派生 `database::Json`，随后在 `query!` 中绑定为 JSON，或通过 `scalar` 和 `FromRow` 解码。绑定使用 Serde 的 `Serialize`，读取使用 `Deserialize`。支持的向量、切片和数组可直接绑定为 JSON 集合。读取集合时使用 `database::Json<T>` 或带 `#[db(json)]` 的字段。`Vec<u8>` 绑定为二进制数据。`Option::None` 绑定为 SQL `NULL`，`serde_json::Value::Null` 绑定为 JSON `null`。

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

#### 枚举与新类型参数 {#scalar-derive-parameters}

无字段 `Enum` 将 Serde 序列化名称绑定为文本，读取文本列时也接受声明的别名。PostgreSQL 托管 SQL 查询也支持原生枚举。插入或比较原生枚举列时，绑定派生后的 Rust 枚举。读取时可用 `String` 获取标签，也可解码为 Rust 枚举。未知标签会导致 Rust 枚举解码失败。

单字段 `Newtype` 按内部类型绑定和解码，包括可空参数。下面的例子使用 `BIGINT` 标识符和可空的 `TEXT` 状态列。行不存在或列值为 SQL `NULL` 时，函数返回 `None`。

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

#### 使用 SQL 读取模型 {#sql-model-rows}

用 `#[model]` 声明的模型会自动实现 `FromRow`。查询应包含每个已声明的列，设置了 `#[column]` 时使用该列名。可空列声明为 `Option<T>`。通过 SQL 读取的模型关系处于未加载状态。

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

模型保留实际读取它的连接。修改字段后调用 `Model::save()` 会写入该连接。通过 `cursor_as`、事务或支持该语法的驱动返回的类型化 `RETURNING` 结果读取模型时，也会保留连接。

### 类型化 SQL 查询 {#typed-sql-queries}

`Connection::query`、`Transaction::query` 和 `query!` 均返回 `Query`。参数使用 `QueryParameter`，标量结果使用 `QueryDecode`。`bind` 只记录 Rust 类型，仅对可写入日志的值使用 `bind_visible`。

。

`Query` 的 `cursor`、`each` 和所有 `RETURNING` 方法均使用框架 `Row`。请在 SQL 中显式转换 PostgreSQL 专有类型：范围使用 `bounds::text AS bounds`，含空值的整数数组使用 `to_jsonb(numbers) AS numbers`，分别通过 `row.try_get::<String>("bounds")?` 和 `row.try_get::<serde_json::Value>("numbers")?` 读取。

在 `Connection::query` 或 `Transaction::query` 中使用 `PgTextArray(&tags)` 绑定 PostgreSQL `text[]`。普通字符串列表仍绑定为 JSON。`None::<PgTextArray>` 表示带类型的 SQL `NULL`，与空数组不同。SQLite 和 MySQL 不接受 `PgTextArray`。

```rust
use openrust::database::{Connection, DatabaseResult, PgTextArray};

pub async fn read_tags(db: &Connection) -> DatabaseResult<Option<Vec<String>>> {
    db.query("SELECT $1::text[]")
        .bind(PgTextArray(&["read", "write"]))
        .scalar::<Vec<String>>()
        .await
}
```

按驱动语法使用占位符。PostgreSQL 使用 `$1`，SQLite 和 MySQL 使用 `?`。读取遵循连接的读写配置，需要从写库读取时调用 `use_write_connection`。`cursor` 和 `each` 按需读取。PostgreSQL 服务端游标可以在批次之间释放事务连接，其他驱动的流持有连接直到读取完成或流被丢弃。

类型化游标在首个驱动响应时记录查询，空结果也会记录。即使提前丢弃游标，等待流归还池连接的监听器也会在连接归还后继续执行。

### 托管会话 {#native-sqlx-access}

通过框架 `QueryParameter` 绑定参数。PostgreSQL 整数范围可用 `int4range($1, $2)` 和两个 `i32` 参数构造。

使用 `transaction.query(sql)` 访问当前会话。在事务外查询时使用 `connection.clone().outside_transaction().query(sql)`。



下例使用 PostgreSQL，假设 `native_access_probe` 表包含 `tags text[]` 列。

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



### 共用连接接口 {#connection-interface}

同一段 SQL 或构建器代码需要同时支持池化 `Connection` 和绑定物理会话的 `Transaction` 时，可使用 `&mut dyn ConnectionInterface`。显式传入命名或位置 `Bindings`。`select`、`select_one`、`scalar` 和 `cursor` 的读角色参数传入 `false` 时，池化连接走写库。事务中的查询始终使用事务自己的会话。事务的开始、提交和回滚由具体的连接与事务句柄管理。

```rust
use openrust::database::{Bindings, ConnectionInterface, DatabaseResult, Value};

pub async fn answer(connection: &mut dyn ConnectionInterface) -> DatabaseResult<Value> {
    connection
        .scalar("SELECT :answer AS answer", Bindings::Named(&[("answer", 42.into())]), false)
        .await
}
```

### SQL Server 自动回滚 {#sql-server-automatic-rollback}

SQL Server 在语句失败时可能自动撤销整条事务。事务回调返回该错误时，数据库驱动会先检查服务端事务状态。服务端已回滚时，回调返回原始语句错误，事务句柄关闭。剩余事务无法回滚到保存点时，数据库驱动会回滚整条事务。确认回滚后，执行相应的 `after_roll_back()` 回调。

### 事务事件 {#transaction-events}

通过应用事件分发器订阅。`TransactionBeginning` 在事务或保存点建立后触发。`TransactionCommitting` 在最外层提交前触发。`TransactionCommitted` 在事务层级下降并执行该层应运行的提交回调后触发。`TransactionRolledBack` 在显式回滚或事务回调失败引发的回滚完成后触发一次。

仍有活动层级时，监听器可通过事件上下文使用当前事务。最外层提交或回滚后，事件携带连接及层级 0。最外层提交后监听失败时返回 `DatabaseError::AfterCommit`，已提交数据保留。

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

`db::default_connection()` 和 `db::connection("reporting")` 从当前应用取得连接。调用连接或事务的 `driver()` 可以区分 SQL 方言，包括 `Driver::MySql` 和 `Driver::MariaDb`。

`db::manager().connection_names()` 按名称排序列出已注册的连接，包括尚未使用的连接。`db::manager().connect(config)?` 根据 `ConnectionConfig` 创建独立连接，不注册名称，也不改变默认连接。

`manager.default_connection_name()` 返回当前 `using_connection` 作用域的默认连接名。`manager.connection("reporting")?.name()` 返回解析后的连接名。管理器的 `connection`、`disconnect` 和 `purge` 接受 `&str` 或 `Option<&str>`。持有 `String` 时请传 `name.as_str()`，不要传 `Some(&name)`。

用 `manager.add_connection("reporting", config)?` 在运行时注册或替换连接。旧句柄保留原来的连接池，新句柄沿用同一注册项的事务身份。即使替换项使用不同驱动，在活动事务内构建的查询仍采用事务原有的方言、表前缀和参数设置。`manager.remove_connection("reporting")` 移除名称，之后重新注册会获得独立的事务身份。变更只对当前管理器生效。

`manager.configuration("reporting")?` 返回已注册的 `ConnectionConfig` 副本，不创建连接池。修改副本不会改变原有注册项，需调用 `add_connection` 才能替换。能读取配置不代表数据库 URL 有效。

`connection.close().await` 停止所有克隆借出新连接，并等待已借出的连接归还。请先归还自己持有的连接。`connection.disconnect()` 允许下次查询重建连接池，但不能撤销管理器关闭。`configuration()` 返回创建时的配置快照，可能含凭据。`driver_name()` 返回底层驱动名（MariaDB 使用 MySQL），`server_version().await?` 每次都查询写库。

优先使用绑定参数。对于列默认值等不接受占位符的位置，`connection.escape(value)?` 将 `db::Literal` 转为当前方言的 `SqlStr`，无需打开连接。可传入字符串、字节切片、数字、布尔值和 `Option`。含 NUL 的文本和非有限浮点数会被拒绝。不要用它处理表名或列名。

调用 `let closing = manager.shutdown();` 后，管理器立即停止借出新连接。先结束活动事务并归还借出的连接，再执行 `closing.await`。丢弃等待任务不会重新打开连接池，可再次调用 `manager.shutdown().await` 继续等待。需要稍后重连时请使用 `disconnect`。

`Application::start` 等所有伴随服务停止后才关闭数据库。Artisan 的 `run_terminal` 在命令终止后关闭数据库。两者都只使用 `server.shutdown_timeout` 的剩余时间，跳过从未创建的管理器。自行托管 `into_router()` 时，请在请求和后台任务结束后自行关闭管理器。

`db::transaction(async |tx| { ... })` 在成功时提交，失败时回滚。使用 `db::after_commit` 注册提交后的操作。遇到可重试的并发错误时，`db::transaction_with_attempts(3, async |tx| { ... })` 最多执行三次，包含首次执行。嵌套事务只执行一次。

`db::transaction` 和 `db::transaction_with_attempts` 的回调及返回值使用 `openrust::Result<T>`。可以直接用 `job.dispatch().await?` 传播错误。回调失败时事务回滚，并返回原始错误。如果提交后派发失败，数据库修改已经生效。应先核对投递结果，再按需单独重试任务。

事务开始阶段失败也计入尝试次数。只有当前数据库驱动识别的并发错误才可重试。提交后的回调失败不会重放已提交的事务。

使用 `openrust::db::begin().await?` 在默认连接上开启事务，或使用 `connection.begin().await?` 指定连接。根事务的 `level()` 为 1。`let mut nested = tx.begin().await?;` 借用父事务并创建保存点。`nested.commit().await?` 仅释放保存点，不提交父事务。`nested.rollback().await?` 撤销这一层的修改。直接丢弃未提交的句柄时，框架会在下一次操作前回滚保存点。

### 事务回调 {#transaction-callbacks}

`Db::before_starting_transaction` 在默认连接注册钩子，在最外层事务或保存点开始前运行。钩子收到连接，嵌套开始时还可借用活动事务。钩子返回错误会中止本次开始操作。

`Db::after_commit(|| async { … }).await?` 在当前事务中注册回调。最外层事务提交成功、会话释放后执行。没有活动事务时立即运行。保存点回滚时丢弃在该保存点中注册的回调。提交后回调失败会返回 `DatabaseError::AfterCommit`，此时数据已经保存。

用 `tx.scope(async |tx| { ... }).await?` 让普通查询加入手动事务。用 `tx.after_commit(|| async { Ok(()) }).await?` 登记提交后的工作。已关闭或中断的事务会拒绝登记。已有装箱回调可改用 `scope_boxed` 和同步登记入口 `after_commit_boxed`。

调用 `tx.observe()`，或在事务作用域内调用 `openrust::db::observe_transaction()`，即可观察本次事务尝试，观察器不占用连接。作用域外后者返回 `None`。结果未定时 `observer.outcome()` 返回 `None`。请在事务外等待 `observer.wait()`，结果为 `TransactionOutcome::Committed`、`RolledBack` 或数据库未能确认结果时的 `Unknown`。释放保存点后仍需等待外层事务结束。提交后回调失败时，结果仍为 `Committed`。

`Transaction::after_roll_back` 为当前层级注册回调。`Transaction::after_commit_at_level` 可以在仍打开的父级登记提交回调。事务已关闭或中断时，两个入口都返回错误。保存点提交后，回滚回调保留在父事务，直到最外层事务结束。确认回滚后执行被撤销层级的回调。最外层回滚回调在会话归还后运行。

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
