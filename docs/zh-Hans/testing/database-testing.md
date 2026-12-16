# 数据库测试

## 隔离数据库

用 `TestApp::sqlite` 为每个测试应用创建自己的 SQLite 文件。夹具在 Provider 注册阶段替换数据库连接并选择 SQLite。文件位于测试根目录内，并行测试使用各自的数据。

检查临时目录是否已删除前，先调用 `test.close().await?`，等待应用连接池关闭和 SQLite 工作线程释放文件句柄。直接丢弃测试应用不会等待工作线程退出。

### 自动迁移 SQLite 测试数据库 {#automatic-sqlite-refresh}

默认应用测试工厂通过构建器调用 `refresh_database()`。应用引导时，已注册的迁移在该应用的私有 SQLite 内存数据库上执行。使用 `#[openrust::test]` 声明的应用测试在事务内运行，测试结束时回滚写入。

自动刷新在应用的 Provider 启动后、装配路由和执行 `booted` 回调前运行。包在 Provider 的 `boot` 中登记的迁移也会执行。框架在这些迁移完成后运行 `seed_once`。

```rust
use openrust::{Application, support::facades::{Db, Schema}};

#[openrust::test]
async fn starts_with_the_users_table(_app: Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    assert!(Schema::has_table("users").await?);
    assert_eq!(Db::connection(None)?.table("users").count().await?, 0);
    Ok(())
}
```

自动迁移仅在测试环境使用默认的内存 SQLite 连接。迁移若指定其他连接，会在执行前失败。托管 MySQL 可使用下文的夹具和事务接口。

### 使用文件型 SQLite 测试库 {#automatic-file-sqlite-refresh}

文件型 SQLite 的测试应用使用独立的可写文件。迁移有编译标识且 Provider 尚未解析连接时，框架可复用该测试文件，并在使用期间持有独占文件锁。迁移、所选 Schema 快照或数据库配置变更时重建测试库。槽位缺少已完成的基线记录时会先重建，再运行测试。原配置指向的数据库文件保持原样。

```rust
use openrust::{Application, support::{ProviderResult, facades::{Db, Schema}}, testing::MakesHttpRequests};

fn file_sqlite_application() -> Application {
    app::testing::configure()
        .with_env("DB_DATABASE", "database/database.sqlite")
        .create()
        .unwrap()
}

#[openrust::test(app = file_sqlite_application)]
async fn starts_with_a_writable_test_file(app: Application) -> ProviderResult {
    let connection = Db::connection(None)?;
    assert!(std::path::Path::new(connection.get_database_name()).is_file());
    assert!(Schema::has_table("users").await?);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

### 在测试事务中播种 {#seeding-test-transaction}

在测试中调用 `app.seed(函数).await?` 写入数据。在应用测试构建器注册 `seed(函数)`，可在测试主体前运行夹具。多个夹具按声明顺序运行。播种函数返回 `ProviderResult`，使用当前应用的数据库连接。测试结束时一并回滚夹具数据和测试写入。

```rust
use openrust::{Application, support::{ProviderResult, facades::Db}, testing::MakesHttpRequests};

async fn add_author() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO users (name, email, password) VALUES (?, ?, ?)",
            &["Author".into(), "author@example.test".into(), "fixture".into()],
        )
        .await?;
    Ok(())
}

fn application_with_author() -> Application {
    app::testing::configure().seed(add_author).create().unwrap()
}

#[openrust::test(app = application_with_author)]
async fn starts_with_an_author(app: Application) -> ProviderResult {
    assert_eq!(Db::connection(None)?.table("users").count().await?, 1);
    app.get("/up").await.assert_ok();
    Ok(())
}

#[openrust::test]
async fn seeds_an_author_on_demand(app: Application) -> ProviderResult {
    app.seed(add_author).await?;
    assert_eq!(Db::connection(None)?.table("users").count().await?, 1);
    Ok(())
}
```

构建器要求启用 `refresh_database()`。播种在应用启动和迁移完成后进入测试事务执行。在事务外调用 `Application::seed` 会返回错误。若构建器夹具失败，测试主体不会运行，事务会回滚。

### 一次性播种基线数据 {#seed-once}

启用 `refresh_database()` 后，把标记了 `#[seeder]` 的函数传给构建器的 `seed_once(函数)`。播种在迁移之后执行，数据在测试事务开启前提交。多次调用 `seed_once` 时，以最后一次为准。应用测试工厂当前为每个应用创建独立的 SQLite 内存数据库。

```rust
use openrust::{Application, database::seeder, support::{ProviderResult, facades::Db}, testing::MakesHttpRequests};

#[seeder]
async fn baseline_author() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO users (name, email, password) VALUES (?, ?, ?)",
            &["Author".into(), "author@example.test".into(), "fixture".into()],
        )
        .await?;
    Ok(())
}

fn application_with_baseline() -> Application {
    app::testing::configure()
        .seed_once(baseline_author)
        .seed(baseline_author)
        .create()
        .unwrap()
}

#[openrust::test(app = application_with_baseline)]
async fn starts_from_seeded_baseline(app: Application) -> ProviderResult {
    app.seed(baseline_author).await?;
    assert_eq!(Db::connection(None)?.table("users").count().await?, 1);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

同一测试内，基线和先前成功的 `seed` 已运行的注册函数会跳过。每次新增的播种调用独立使用保存点，失败的写入会回滚，函数也不会计为已完成。未标记的普通夹具函数保留原有调用方式，可以执行多次。

## 迁移与填充

在 Builder 回调中按应用的装配方式注册迁移和 Seeder，再运行 `test.artisan(["migrate", "--seed"]).await.assert_successful()`。在同一夹具内重新建表和填充时使用 `migrate:fresh --seed`。新夹具从空数据库文件开始，通过各自的数据库文件实现隔离。

### 运行 Seeder {#running-seeders}

调用 `test.seed().await?` 执行已注册的 `DatabaseSeeder`。用 `seed_with` 传入一个或多个 Seeder 名称，按列表顺序执行。空列表直接返回成功。用 `seed_on("reports", None)` 在具名连接上运行默认 Seeder，或传入 `Some(&[...])` 选择指定的 Seeder。

每个 Seeder 都通过关闭交互的 Artisan `db:seed` 执行。命令失败时立即返回错误并停止列表。处于测试事务时，选中连接上的写入随该事务回滚。其他连接按各自的事务边界提交。

```rust
use openrust::testing::TestApp;

async fn populate(
    test: &mut TestApp,
    seeders: &[&str],
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.seed().await?;
    test.seed_with(seeders).await
}
```

## 托管 MySQL 测试库 {#managed-mysql-test-schemas}

用 `TestApp::mysql` 在专用 MySQL 测试服务器上分配独立库。在 Builder 中注册迁移和 Seeder，再通过 Artisan 执行。账号需要创建及删除测试库、创建归属标记例程，以及读取 `performance_schema` 中服务活动表的权限。

受管 MySQL 测试库的创建、应用查询和 `TestApp::recover_mysql` 回收均使用 `mysql_async`。请从管理 URL 和连接配置中移除 `native_driver=false`。可使用 TCP，或在 Unix 上指定 UTF-8 套接字路径并设置 `ssl_mode=disabled`。

```rust
use openrust::testing::TestApp;

async fn run_migrations(
    admin_url: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::mysql(admin_url, |builder| builder).await?;
    test.artisan(["migrate"]).await.assert_successful();
    test.close().await
}
```

调用 `close().await` 等待清理。它先关闭应用连接池，再核验管理租约、归属标记及其他活动连接。核验失败时，错误会提供保留的库名以便检查。夹具被丢弃时，会在仍运行的 Tokio runtime 上尝试清理。

### 在应用测试中使用 MySQL {#application-tests-mysql}

将测试应用的默认连接设为 MySQL，并提供带数据库名的 URL。应用启动时，`refresh_database()` 在所配服务器上准备独立 Schema。请使用专用测试服务器和有权限创建测试 Schema、存储过程及查看 `performance_schema` 活动的角色。

迁移具有编译标识且默认连接尚未解析时，应用可在文件锁和服务器租约下复用测试槽位。复用前校验服务器身份和 Schema 所有权存储过程，有活跃连接时跳过该槽位。测试事务回滚普通写入，并拒绝可能隐式提交的 DDL。如果事务保护之外的数据库操作使基线记录失效，下次测试会重建槽位。若 Provider 提前解析了连接，仍使用原独立 Schema，测试结束后回收。可复用槽位在两次运行之间保留在测试服务器。

```rust
use openrust::{Application, support::{ProviderResult, facades::Schema}, testing::MakesHttpRequests};

fn mysql_test_application() -> Application {
    app::testing::configure()
        .with_env("DB_CONNECTION", "mysql")
        .with_env("DB_URL", std::env::var("TEST_MYSQL_URL").unwrap())
        .create()
        .unwrap()
}

#[openrust::test(app = mysql_test_application)]
async fn starts_from_a_separate_mysql_schema(app: Application) -> ProviderResult {
    assert!(Schema::has_table("users").await?);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

### 在引导时准备托管 MySQL 库 {#managed-mysql-on-boot}

在 `TestApp::mysql` 创建的夹具上，用 `ApplicationBuilder::refresh_database()` 在应用引导时准备默认库。`seed_once` 提交基线，`database_transaction` 为测试开启回滚事务，并读取基线的播种调用图。执行迁移前会核对数据库归属。

```rust
use openrust::{
    database::{migrations::MigrationEntry, seeder},
    support::{ProviderResult, facades::Db},
    testing::TestApp,
};

#[seeder]
async fn baseline_author() -> ProviderResult {
    Db::connection(None)?
        .statement(
            "INSERT INTO users (name, email, password) VALUES (?, ?, ?)",
            &["Author".into(), "author@example.test".into(), "fixture".into()],
        )
        .await?;
    Ok(())
}

async fn check_baseline(
    admin_url: &str,
    migrations: &'static [MigrationEntry],
) -> ProviderResult {
    let mut test = TestApp::mysql(admin_url, |builder| {
        builder
            .with_migrations(migrations)
            .refresh_database()
            .seed_once(baseline_author)
    }).await?;

    test.database_transaction(|test| Box::pin(async move {
        test.app().seed(baseline_author).await?;
        test.assert_database_count("users", 1).await?;
        Ok(())
    })).await?;

    test.close().await
}
```

### 恢复遗留的 MySQL 测试库 {#recovering-mysql-test-schemas}

要在测试进程被终止后恢复，使用 `TestApp::mysql_with_recovery` 或 `TestApp::mysql_connections_with_recovery`。传入夹具临时根目录之外、已存在的本地私有目录。Unix 上使用权限 `0700`。每个库在创建前写入一份 `test_db_<id>.json` 归属记录。记录包含服务器标识和归属令牌，需私下保存。连接 URL 和凭据另行保管。

在新进程中传入归属记录路径和原专用测试服务器的管理连接 URL。删除库之前，恢复流程会核验服务器 UUID、取得库租约，再检查归属例程及会话活动。租约仍被持有、库仍被占用或无法验证归属时，恢复返回错误并保留记录。清理成功后删除记录，重复恢复直接成功。

```rust
use std::path::Path;
use openrust::testing::TestApp;

async fn recover_test_schema(admin_url: &str, receipt: &Path) -> std::io::Result<()> {
    TestApp::recover_mysql(admin_url, receipt).await
}
```

## PostgreSQL 应用测试 {#application-tests-postgres}

将 PostgreSQL 设为测试应用的默认连接，并提供带数据库名的 URL。使用专用测试服务器，以及有权限创建和管理测试数据库的角色。每个测试应用在该服务器上使用独立数据库。

`refresh_database()` 仅使用原生 PostgreSQL 驱动。请从连接配置和 URL 中移除 `native_driver=false`。框架会在每个新建原生会话上核对数据库身份，并在释放测试槽位前关闭连接。逐语句保存点也覆盖流式查询。

迁移具有编译标识且 Provider 尚未解析连接时，`refresh_database()` 可复用 PostgreSQL 测试槽位。槽位使用期间，框架持有文件锁，并通过原生 PostgreSQL 专用管理连接持有咨询锁。复用前会核对已分配数据库的 OID 和所有权标记，并跳过仍有活跃连接的数据库。测试写入在结束后回滚，缺失或过期的基线在下次测试前重建。Provider 提前解析连接时，测试继续使用原本的独立库，结束后回收。可复用槽位在两次运行之间保留在测试服务器。

在 PostgreSQL 测试事务中，预备执行的 `ALTER TABLE` 可能使缓存查询失效。查询失败时返回 PostgreSQL 原始 SQLSTATE。框架回滚该语句的保存点并清理失效语句，下一条查询按更新后的结构重新预备。测试结束时仍会回滚本次改动。

```rust
use openrust::{Application, support::{ProviderResult, facades::Schema}, testing::MakesHttpRequests};

fn postgres_test_application() -> Application {
    app::testing::configure()
        .with_env("DB_CONNECTION", "pgsql")
        .with_env("DB_URL", std::env::var("TEST_POSTGRES_URL").unwrap())
        .create()
        .unwrap()
}

#[openrust::test(app = postgres_test_application)]
async fn starts_from_a_separate_postgres_database(app: Application) -> ProviderResult {
    assert!(Schema::has_table("users").await?);
    app.get("/up").await.assert_ok();
    Ok(())
}
```

## 刷新数据库 {#refreshing-the-database}

在托管 MySQL 夹具上调用 `refresh_database`。它在首次回调前运行 `migrate:fresh`，后续回调沿用同一组选项时复用迁移后的基线。每次回调都有独立的回滚事务。具名 Seeder 优先于 `seed`。

```rust
use openrust::testing::{RefreshDatabaseOptions, TestApp};

async fn check_baseline(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let options = RefreshDatabaseOptions { seed: true, ..Default::default() };
    test.refresh_database(options, |test| Box::pin(async move {
        test.assert_database_count("items", 1).await
    })).await
}
```

迁移或 Seeder 失败会直接返回错误，可以再次调用来重试准备。回调返回错误且回滚成功时保留基线。事务中断或选项变化后，下次调用会重新准备。调用在迁移期间被取消时，下一次刷新先等待正在运行的迁移结束。

将 `without_migration_events` 设为 `true`，可在准备期间抑制所选连接的查询等连接事件。迁移生命周期事件、查询日志和其他连接的事件仍可使用。测试回调和准备阶段之外的命令会正常分发连接事件。

## 重建与回滚迁移 {#database-migrations}

需要在测试中自行提交事务时，使用 `run_database_migrations`。它在夹具的受管默认 MySQL 连接上先执行 `migrate:fresh`，回调结束后再执行 `migrate:rollback`。回调返回错误或 panic 时也会回滚同一个测试库。

设置 `drop_views` 可在重建时一并删除视图。设置 `seed` 可运行默认 Seeder，也可通过 `seeder` 指定名称。取消该 Future 后，调用 `close().await` 或启动下一次数据库重置，完成待处理的回滚。

```rust
use openrust::testing::{DatabaseMigrationsOptions, TestApp};

async fn check_empty_items(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.run_database_migrations(DatabaseMigrationsOptions::default(), |test| {
        Box::pin(async { test.assert_database_empty("items").await })
    }).await
}
```

## 测试之间清空表 {#database-truncation}

每次测试前，在受管夹具上调用 `truncate_database_tables`。首次调用在默认连接执行 `migrate:fresh`。后续调用清空所选连接中有数据的表，并按选项重新填充默认连接。用 `drop_views` 控制首次重建时是否删除视图，用 `seed` 或 `seeder` 选择填充方式。

`connections_to_truncate` 为空时使用默认连接。`tables` 提供共享过滤规则，`tables_by_connection` 为具名连接指定规则。过滤项使用目录中的实际表名，可带库名限定。`only` 非空时只清空列出的表，否则保留 `except` 中的表和迁移记录表。

清表在独占写会话中关闭并恢复外键检查。MySQL 清表会隐式提交，应在测试事务外调用。取消 Future 后，下一次数据库重置或 `close().await` 会等待仍在执行的清表。

```rust
use openrust::testing::{DatabaseTruncationOptions, TestApp};

async fn reset_items(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.truncate_database_tables(DatabaseTruncationOptions {
        seed: true,
        ..Default::default()
    }).await?;
    test.assert_database_count("items", 1).await
}
```

## MySQL 事务隔离 {#mysql-transaction-isolation}

为测试应用配置专用的 MySQL 测试库。先运行迁移和基础填充，再调用 `test.database_transaction`。回调中，使用默认连接的 HTTP 请求、进程内 Artisan 命令和数据库断言共用一个会话。成功和失败都会回滚，应用事务使用保存点。

```rust
use openrust::testing::TestApp;

async fn check_seeded_items(test: &mut TestApp) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.database_transaction(|test| Box::pin(async move {
        test.artisan(["db:seed"]).await.assert_successful();
        test.assert_database_has("items", &[("name", "seeded".into())]).await
    })).await
}
```

使用 InnoDB 表。结构变更在回调外执行。同一会话上的操作应逐个等待完成。另行启动的任务、外部进程和其他具名连接有各自的事务边界。

## 多个测试连接 {#multiple-test-connections}

调用 `TestApp::mysql_connections`，为每个具名服务器 URL 创建独立的托管库。第一个名称成为默认连接。`refresh_database` 通过 `migrate:fresh` 准备默认连接。在回调前用 `migrate --database=<名称>` 准备次级库。

```rust
use openrust::testing::{RefreshDatabaseOptions, TestApp};

async fn run_test(
    url: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::mysql_connections(&[("mysql", url), ("reports", url)], |builder| {
        builder
    }).await?;
    test.artisan(["migrate", "--database=reports"]).await.assert_successful();
    let options = RefreshDatabaseOptions {
        connections_to_transact: vec!["mysql".into(), "reports".into()],
        ..Default::default()
    };
    test.refresh_database(options, |_| Box::pin(async { Ok(()) })).await?;
    test.close().await
}
```

用 `connections_to_transact` 选择每次回调结束后回滚的连接，空列表选择默认连接。夹具已经准备好时，`database_transaction_on` 可直接运行同样的回滚流程。

## 模型工厂 {#model-factories}

发起请求或检查数据库前，可用模型工厂创建测试记录。模型工厂使用应用的 Eloquent 连接，写入遵循同一夹具的事务规则。工厂定义与状态见 [Eloquent 工厂](../eloquent/factories.md)。

## 数据库断言

在测试中导入 `openrust::testing::prelude::*`，即可在 `Application` 上使用 `InteractsWithDatabase`。等待 `app.assert_database_has("items", json!({"name": "fixture", "description": null}))`，在当前测试事务中检查行值。在等待前链式调用 `.connection("reports")` 可选用具名连接。断言从写库读取，失败时报告调用位置。模型断言使用模型的连接和主键，包含软删除的记录。

### 夹具上的数据库断言

用 `assert_database_has` 和 `assert_database_missing` 检查行值，支持空值。用 `assert_database_count` 核对行数，用 `assert_database_empty` 检查空表。对应的 `On` 方法接受可选的连接名称。

```rust
use openrust::{database::query::Record, testing::TestApp};

#[tokio::test]
async fn keeps_records_in_the_test_database() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::sqlite(|builder| builder)?;
    let db = test.database().await?;
    db.get_schema_builder()
        .create("items", |table| {
            table.id();
            table.string("name", 40);
        })
        .await?;
    db.table("items")
        .insert(&[Record::from([("name".into(), "fixture".into())])])
        .await?;
    test.assert_database_has("items", &[("name", "fixture".into())]).await?;
    test.assert_database_count("items", 1).await?;
    Ok(())
}
```

### 软删除与模型断言 {#soft-deletion-and-model-assertions}

`assert_soft_deleted` 要求匹配行的 `deleted_at` 非空。`assert_not_soft_deleted` 要求存在匹配行，且其 `deleted_at` 为空。需要指定列名或连接时，使用 `assert_soft_deleted_on` 或 `assert_not_soft_deleted_on`。

将 Eloquent 模型传给 `assert_model_exists` 或 `assert_model_missing`，按模型连接和主键查询。软删除的行仍计为存在。`assert_soft_deleted_model` 和 `assert_not_soft_deleted_model` 还会使用模型配置的软删除列。

```rust
use openrust::{database::eloquent::Model, testing::TestApp};

async fn assert_archived(
    test: &mut TestApp,
    model: &impl Model,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.assert_model_exists(model).await?;
    test.assert_soft_deleted_model(model).await
}
```

### 数据库查询次数 {#expects-database-query-count}

在需要统计的代码前调用 `expects_database_query_count(expected, None)`。它统计当前测试应用所有连接产生的查询。传入 `Some("reports")` 可限定为具名连接。计入 `pretend` 模式生成的查询。执行失败的 SQL 和夹具准备期关闭数据库事件时的查询不计入。

调用 `close().await` 核对次数并等待测试库清理。次数不符会返回错误，夹具仍会清理测试库。夹具正常离开作用域时，次数不符会使测试失败。

```rust
use openrust::testing::TestApp;

async fn count_queries(
    mut test: TestApp,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test.expects_database_query_count(1, None).await?;
    test.database().await?.select("SELECT 1", &[]).await?;
    test.close().await
}
```
