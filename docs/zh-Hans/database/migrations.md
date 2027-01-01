# 迁移

用 `openrust::db::Migrations::default()` 创建集合，通过 `migrations.add(entries())` 合并编译期迁移组。应用可将集合传给 `with_migrations`，扩展可调用 `registrar.migrations().add(entries())`。这些迁移共用名称空间，即使目录不同，去掉扩展名后的文件名也不能重复。

## 生成迁移

默认应用已包含队列和会话表。旧应用缺少某组表时，可以单独生成对应迁移。生成后重新编译应用，再运行 `./artisan migrate`。命令会拒绝重复的迁移名称和默认应用中已有的建表声明。

| 命令 | 别名 | 数据表 |
| --- | --- | --- |
| `make:queue-table` | `queue:table` | `jobs` |
| `make:queue-batches-table` | `queue:batches-table` | `job_batches`、`job_batch_jobs` |
| `make:queue-failed-table` | `queue:failed-table` | `failed_jobs` |
| `make:session-table` | `session:table` | `sessions` |

用 `make:migration` 在 `database/migrations` 生成带时间戳的 Rust 源文件。可以用 `--create=flights` 或 `--table=flights` 显式选择模板。

```sh
./artisan make:migration create_flights_table
```

`make:migration` 的内置模板生成接收 `&mut Transaction` 的前向迁移函数。需要支持回滚时，编写相同签名的撤销函数，再用 `openrust::migration!(transaction migrate, rollback)` 注册。需要撤销生产库变更时，编写新的前向迁移。

可用 `./artisan stub:publish` 发布当前模板。使用 `MigrationContext` 的自定义模板可继续使用 <code v-pre>{{registration}}</code> 和 <code v-pre>{{rollback}}</code>。使用 `Transaction` 的模板可用 <code v-pre>{{transaction_registration}}</code> 和 <code v-pre>{{transaction_rollback}}</code>。

默认应用在 `bootstrap/app.rs` 中声明迁移目录。

```rust
openrust::db::migrations!(pub(crate) fn migrations = "database/migrations");
```

集成测试通过 `app::testing::migrations()` 取得宿主已编译的迁移清单。直接在测试 crate 中重复编译迁移会改变 `crate::` 的含义，导致引用 `crate::app::models::User` 的通行密钥迁移找不到应用模型。

路径相对于 Cargo 清单。宏负责发现和排序迁移文件。`bootstrap/app.rs` 将 `migrations()` 返回的清单传给 `with_migrations`。迁移文件使用 `YYYY_MM_DD_HHMMSS_name.rs` 命名，并提供实现 `Migration` 的 `Definition`。文件名决定迁移账本名称，`--path` 从已编译的条目中选择。运行 `make:migration` 后重新构建应用。自定义目录可另行声明函数，并在 `build.rs` 中用 `cargo:rerun-if-changed` 跟踪目录，使增删文件后 Cargo 能重新构建。

多次调用 `with_migrations` 会追加迁移组。不同目录中的应用迁移若文件名去掉扩展名后相同，`try_create()` 会返回 `StartupError::Migrations`，列出所有重名项。`create()` 在这项预检失败时触发 panic。服务提供者和路由检查在异步 `boot()` 阶段执行。注册服务提供者时发现迁移冲突，也会返回同一错误变体，并包含服务提供者名称。

### 压缩迁移 {#squashing-migrations}

用 `schema:dump` 保存 MySQL 表定义、视图、例程、触发器和迁移账本。转储不包含业务数据，并重置表的自增计数。PATH 中需有 MySQL 8.4 的 `mysqldump` 和 `mysql` 客户端。

对 MariaDB 执行 `./artisan schema:dump --database=mariadb`。导出和恢复使用 MariaDB 11.4 或更新版本的 `mariadb-dump` 与 `mariadb`，工具会启用 TLS 验证。默认的 `required` 模式下，服务器和认证插件支持时，使用 MariaDB 的自动验证。需要验证服务器 CA 和主机名时，配置 `verify_identity` 并提供服务器 CA。连接配置为 `verify_ca` 时，执行快照命令前请改用 `verify_identity` 并填写正确的服务器名称。

对 PostgreSQL 执行 `./artisan schema:dump --database=pgsql`，由 `pg_dump` 导出 SQL 定义和迁移账本。恢复 SQL 文件用 `psql`，恢复 PostgreSQL 归档用 `pg_restore`。自定义转储路径使用 `.sql` 扩展名，并将相应客户端加入 PATH。配置直连端点时，工具使用该端点，默认文件名取配置中的连接名。

对 SQLite 执行 `./artisan schema:dump --database=sqlite`。快照保存表、索引、视图、触发器、虚拟表和迁移账本，排除业务行、SQLite 内部表和虚拟表影子表。影子表由 SQLite 在恢复时重建。OpenRust 用内置 SQLite 连接导出和恢复，支持恢复到内存库。恢复由框架开启事务，自定义快照脚本应由框架统一控制事务。

```sh
./artisan schema:dump --database=mysql
./artisan migrate --database=mysql
```

默认文件是 `database/schema/<connection>-schema.sql`。用 `--database` 选择连接，用 `--path` 指定输出文件。账本没有迁移记录时，`migrate` 先加载快照，再运行待执行的编译期迁移。`--schema-path` 可指定输入文件，预演模式跳过加载。

默认应用在 Cargo 构建二进制时嵌入 Schema 快照。自定义应用可在应用构建器中登记同一个目录。

```rust
use openrust::{database::schema, foundation::Application};

let builder = Application::configure_at(base_path)
    .with_schema(schema!("database/schema"));
```

Cargo 跟踪快照文件，默认应用的构建脚本也跟踪目录内的增删。自定义应用在 `build.rs` 中输出 `cargo:rerun-if-changed=database/schema`。写入新快照后重新构建。运行时优先使用编译嵌入的快照，其次查找默认磁盘文件。同一来源中 `.dump` 优先于 `.sql`。需要恢复指定文件时，用 `--schema-path` 显式传入路径。

`--without-migration-data` 仅导出定义，包括账本表定义。压缩迁移时保留账本数据，迁移器才能跳过快照已覆盖的迁移。`--prune` 在写入转储后删除 `database/migrations/` 中的已编译应用迁移源文件。清理后重新构建应用。

## 迁移结构

定义接收 `&mut Transaction` 的异步函数，并用 `openrust::migration!(transaction migrate)` 注册。数据库支持事务型 DDL 且迁移与账本使用同一连接时，Schema 变更和 SQL 与账本在同一事务中执行。Artisan 支持预演 SQL。可用 `openrust::migration!(transaction migrate, rollback)` 一并注册撤销函数。现有 `MigrationContext` 回调仍使用 `openrust::migration!(migrate)` 或实现 `Migration` trait。

```rust
use openrust::database::{DatabaseResult, Transaction};

pub async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction.get_schema_builder().create("posts", |table| {
        table.id();
        table.string("title", None);
        table.timestamps();
    }).await
}

openrust::migration!(transaction migrate);
```

框架维护默认数据库缓存和队列的表结构。在对应迁移文件使用 `openrust::cache::tables!()` 或 `openrust::queue::tables!()`。`make:cache-table` 生成相同的缓存声明。

## 运行迁移

第一次连接前先创建 SQLite 数据库文件，或配置 MySQL 数据库和凭据。`migrate` 按文件名顺序执行待运行的迁移，并将每项成功记录到配置的账本。

```sh
./artisan migrate --pretend
./artisan migrate
./artisan migrate:status
```

用 `--database` 选择账本连接，用 `--step` 为每个迁移单独分配批次。在空库上，`--pretend` 会准备账本并输出 SQL，迁移本身不执行，账本也不增加记录。需要重建表的 SQLite 变更依赖实际目录元数据，在预演中会返回错误。

生产环境中改变结构的命令会要求确认。部署流程已确认变更时可传 `--force`。MySQL 和 MariaDB 的 DDL 可能隐式提交，任一语句失败时，之前成功的语句可能已生效。PostgreSQL 和 SQLite 在迁移和账本使用同一连接时，默认[使用事务](#migration-transactions)。

### 禁止破坏性命令 {#prohibiting-destructive-commands}

在服务提供者的 `boot` 钩子中设置策略。下例在生产环境禁用 `db:wipe`、`migrate:fresh`、`migrate:refresh`、`migrate:reset` 和 `migrate:rollback`。即使传入 `--force`，被禁用的命令也会在连接数据库前以状态码 1 退出。该策略作用于当前应用，仍可运行 `migrate` 和 `migrate:status`。

```rust
impl ServiceProvider for AppServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            use openrust::support::facades::Db;

            let production = app.environment(Some("production".into()))?;
            Db::prohibit_destructive_commands(bool::from(&production))?;
            Ok(())
        })
    }
}
```

### 迁移事务 {#migration-transactions}

PostgreSQL、SQLite 和 SQL Server 在迁移与账本使用同一连接时，将结构变更和账本记录放入同一个事务。MySQL 和 MariaDB 的 DDL 可能隐式提交。迁移与账本分属两个连接时，结构先提交，账本随后写入。

SQLite 重建表需要专用 Schema 会话，可用 `within_transaction_on` 仅对 SQLite 退出迁移事务。其他需要自动提交的操作可覆盖 `within_transaction`，或使用 `MigrationDefinition::without_transaction`。后续失败仍可能留下已提交的变更。`--pretend` 显示 SQL，无需启动迁移事务。

### 在事务外执行迁移 {#non-transactional-migration}

PostgreSQL 并发创建索引或分批提交的回填可以使用 `&Connection`，通过 `openrust::migration!(connection migrate)` 注册。若提供接收相同连接类型的撤销函数，使用 `openrust::migration!(connection migrate, rollback)`。迁移语句使用写连接。某条语句失败后，已提交的改动仍生效，Artisan 会在下次执行时从头运行迁移。可用 `IF NOT EXISTS` 等写法使各步骤可重复执行。

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn migrate(connection: &Connection) -> DatabaseResult<()> {
    connection.statement(
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS posts_title_idx ON posts (title)",
        &[],
    ).await?;
    Ok(())
}

openrust::migration!(connection migrate);
```

### 检查待执行迁移 {#checking-pending-migrations}

使用 `--pending` 只列出待执行的迁移。使用 `--pending=17` 时，有待执行迁移则返回 17，列表为空则返回 0。显式退出码范围为 0 到 255，迁移账本不存在时返回 1。可通过 `--path` 和 `--database` 限定检查范围。

```sh
./artisan migrate:status --pending=17
```

遇到第一个待执行迁移前，`should_run` 返回 false 的迁移显示为 `Skipped`。此后的未登记迁移显示为 `Pending`，因为前序迁移可能改变后续条件所依赖的数据库状态。

### 以警告报告迁移失败 {#graceful-migrations}

使用 `--graceful` 时，迁移或 Seeder 的执行错误显示为警告，命令退出码为 0。失败的迁移仍处于待执行状态，此前成功的迁移仍保留在账本中。生产环境确认仍然生效。

```sh
./artisan migrate --graceful
```

### 排除指定的待执行迁移 {#excluding-pending-migrations}

在服务提供者中调用当前应用迁移器的 `without_migrations`，可按名称从实际执行和预演中排除待执行迁移。可以传迁移名或 `.rs` 路径。再次调用会替换名单，传空切片可清空。状态仍根据账本和迁移条件显示，回滚仍按账本批次执行。

```rust
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::migrations::Migrator,
    foundation::Application,
    support::ProviderResult,
};

fn configure_migrations(app: &Application) -> ProviderResult {
    let migrator = app.container().get::<Migrator>("migrator")?;
    migrator.without_migrations(&["database/migrations/0001_create_first.rs"]);
    Ok(())
}
```

### 创建缺失的数据库 {#creating-a-missing-database}

配置的 MySQL、MariaDB 或 PostgreSQL 数据库不存在时，`migrate` 会在创建前提示确认。拒绝确认不会创建数据库。`--no-interaction`（`-n`）只关闭交互，不授权建库。要跳过确认并创建数据库，请使用 `--force`。选定的写库账号需要有权创建数据库。对于 MySQL 和 MariaDB，Artisan 先通过 TLS 连接选定的写入端点，再选用新建的数据库执行迁移。PostgreSQL 会使用选定的迁移端点，包括已配置的直连端点，并临时连接 `postgres` 管理库。

对于 SQLite，`migrate` 会询问是否在配置的路径创建缺失的数据库文件。无人值守时使用 `--force`。未指定该选项时，`--no-interaction` 会保留文件缺失状态。数据库文件的父目录需已存在。已有文件和只读连接不参与自动创建。

```sh
./artisan migrate --database=sqlite --force
./artisan migrate --database=mysql --force
./artisan migrate --database=pgsql --force
```

### 隔离迁移执行 {#isolating-migration-execution}

用 `--isolated` 在迁移前通过默认缓存获取原子锁。参与部署的进程需共享缓存后端和键前缀。首次迁移可用 Redis 提供锁。使用数据库缓存时，锁表须已存在。

```sh
CACHE_STORE=redis ./artisan migrate --isolated
CACHE_STORE=redis ./artisan migrate --isolated=12
```

其他进程持锁时，命令会提示迁移已在执行，并以状态码 0 退出。可用 `--isolated=12` 将竞争时的状态码设为 12，参数接受整数。锁或缓存出错时命令会停止。执行结束后释放锁，进程异常退出时锁在一小时后过期。

## 回滚迁移

选中的迁移中只要有一项仅支持向前执行，Artisan 会在开始回滚前拒绝整组操作。可按需用 `--path` 选择支持回滚的迁移。

`migrate:rollback` 默认在写库中只选取账本里最近记录的一批，再按迁移逆序回滚。用 `--step` 指定条数，或用 `--batch` 指定批次。

```sh
./artisan migrate:rollback --pretend
./artisan migrate:rollback --step=1
```

用 `migrate:reset` 回滚全部迁移，用 `migrate:refresh` 回滚后重新执行。账本存在时，`migrate:fresh` 删除所选数据库中的所有表，包括使用其他前缀的表，然后重新迁移。传入 `--drop-views` 可同时删除视图。

### 重新运行 MySQL 迁移 {#refreshing-mysql-migrations}

运行 `migrate:refresh` 可回滚已执行的迁移并重新运行。正整数 `--step` 限定回滚的迁移数。迁移账本为空时，迁移阶段会加载所选连接已有的默认 Schema 快照。开始回滚前，数据库必须可连接。

```sh
./artisan migrate:refresh --database=mysql --step=1
```

### 重建数据库 {#rebuilding-mysql-with-fresh}

通过生产环境确认后，`migrate:fresh` 可以用选定的写库账号创建缺失的 MySQL 或 PostgreSQL 数据库。数据库已存在且没有迁移账本时，命令直接执行迁移，保留已有表。用 `--schema-path` 选择要恢复的快照。

在 PostgreSQL 中，`db:wipe` 和 `migrate:fresh` 从写连接实际生效的 `search_path` 选择清理对象，并保留扩展拥有的对象。`dont_drop` 接受物理表名或带 Schema 的表名，默认为 `["spatial_ref_sys"]`。迁移账本存在时，`migrate:fresh` 还会清除应用视图、物化视图、外部表、例程、自定义类型和域，以及独立序列。`db:wipe` 可用 `--drop-views` 一并清除视图和物化视图，并用 `--drop-types` 一并清除自定义类型和域。PostgreSQL 级联删除可能影响其他 Schema 中的依赖对象。

```sh
./artisan migrate:fresh --database=mysql --schema-path=database/schema/custom.sql
```

## 表

用 `Schema::create("books", |table| { … }).await?` 在默认连接上建表，用 `Schema::connection("reporting")?` 选择具名连接。已持有连接时，调用 `get_schema_builder()` 获取同一套接口。

用 `table` 改表，用 `rename` 重命名，用 `drop_if_exists` 按存在条件删除。用 `has_table` 和 `get_tables` 查看数据库。Schema 操作使用写连接。

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn create_catalog(connection: &Connection) -> DatabaseResult<()> {
    let mut schema = connection.get_schema_builder();

    schema.create("authors", |table| {
        table.id();
        table.string("name", 120);
    }).await?;

    schema.create("books", |table| {
        table.id();
        table.foreign_id("author_id").constrained().cascade_on_delete();
        table.string("title", 200);
        table.unique(&["author_id", "title"], None);
        table.timestamps();
    }).await?;

    schema.table("books", |table| {
        table.string("isbn", 20).nullable();
        table.index(&["isbn"], Some("books_isbn_index"));
    }).await?;

    assert!(schema.has_columns("books", &["title", "isbn"]).await?);
    assert!(schema.has_index("books", "books_isbn_index").await?);
    Ok(())
}
```

### MySQL 表选项 {#mysql-table-options}

在 `Schema::create` 中使用 `engine`、`charset` 和 `collation` 配置表。MySQL 优先采用 Blueprint 的显式设置，其次采用连接对应的默认值。`comment` 可用于建表和改表。用 `get_tables()` 读取实际的存储引擎、排序规则和注释。 `inno_db()` 等同于 `engine("InnoDB")`。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn create_customers() -> DatabaseResult<()> {
    Schema::create("customers", |table| {
        table.inno_db();
        table.charset("utf8mb4");
        table.collation("utf8mb4_unicode_ci");
        table.comment("Customer records");
        table.id();
        table.string("code", 24).collation("utf8mb4_bin");
    })
    .await
}
```

用列级 `charset` 和 `collation` 覆盖文本编码或比较规则。SQLite 应用列级排序规则，并忽略 MySQL 专用的表设置。

### 表和字段注释 {#database-comments}

使用 `.comment(...)` 编写简明的数据库说明，例如“用户表”“用户名”“邮箱”。状态字段写明真实取值，例如“状态：0=开启，1=关闭”；金额、数字时间补充单位。下例的状态字段仅作演示，内置用户表不会因此新增状态字段。

```rust
use openrust::{
    database::{DatabaseResult, schema::Schema},
    localization::__,
};

async fn create_users() -> DatabaseResult<()> {
    Schema::create("users", |table| -> DatabaseResult<()> {
        table.comment(__("schema.tables.users", &Default::default())?);
        table.id().comment(__("schema.columns.id", &Default::default())?);
        table.string("name", None)
            .comment(__("schema.columns.username", &Default::default())?);
        table.string("email", None)
            .comment(__("schema.columns.email", &Default::default())?);
        table.integer("status").default(0)
            .comment(__("schema.columns.account_status", &Default::default())?);
        Ok(())
    }).await
}
```

多语言复用现有 `__()` 和分组 JSON 翻译文件。例如在 `lang/zh-Hans/schema.json` 中配置：

```json
{
    "tables": { "users": "用户表" },
    "columns": {
        "id": "主键",
        "email": "邮箱",
        "username": "用户名",
        "account_status": "状态：0=开启，1=关闭"
    }
}
```

翻译由现有翻译器按照 `app.locale`（`APP_LOCALE`）及 `app.fallback_locale` 选择。增加 `lang/ja/schema.json`、`lang/fr/schema.json` 或其他语言文件即可扩展语言，不需要修改 Schema API。条目缺失时使用配置的回退语言；两者均缺失则与框架一样返回翻译键。直接 `.comment("邮箱")` 则保存原样文本。语言标识的规范化与应用其他翻译保持一致。

回调返回 `DatabaseResult<()>`，以便通过 `?` 传递翻译错误；该回调中的 DDL 在配置成功后才执行。原有返回 `()` 的回调继续可用。迁移生成器保持 `id()`、`timestamps()` 骨架，按需添加注释和翻译。需要分别注释时间字段时，可将时间辅助方法展开为显式字段定义。

PostgreSQL、MySQL 和 MariaDB 会保存这些注释；当前 SQLite、SQL Server 实现不保存。每个数据库对象仅保存一条注释，其语言在迁移执行时确定。修改应用语言或已经执行过的建表迁移，不会自动更新数据库注释。更新表注释使用新迁移中的 `table.comment(...)`。通过 Schema 修改字段时，给出完整字段定义并调用 `.comment(...).change()`；PostgreSQL 仅更新元数据时，可以通过现有 `MigrationContext::statement` 执行可信的 `COMMENT ON COLUMN` 语句，无须另设 Schema API。

应用骨架包含三个初始迁移：`0001_01_01_000000_create_users_table`、`0001_01_01_000001_create_cache_table`、`0001_01_01_000002_create_jobs_table`。任务迁移统一创建和回滚 `jobs`、`job_batches`、`job_batch_jobs`、`failed_jobs`。应用专属迁移使用正常时间戳命名。Rust 以 `.rs` 文件、注册的迁移类型、异步执行和 `Result` 对应 PHP 匿名类及异常。已有数据库若使用拆分的队列迁移，须先备份并校准迁移记录，再使用合并迁移；仅重命名源码文件不能完成升级。

### 临时表 {#temporary-tables}

使用 `Blueprint::temporary()` 前先借用 Schema 会话。用会话的 Schema Builder 建表，再通过同一会话执行 SQL。`close().await?` 会清理受管理的临时表并归还连接，通过数据库查询事件报告清理语句和应用调用的文件及行号。会话被丢弃时，清理操作持有原物理连接，直到可以安全归还。

会话通过 `select` 或 `statement` 执行 SQL 时如果驱动返回错误，可用 `DatabaseError::query_error()` 读取查询的连接、语句、读写类型和应用调用位置。诊断默认隐藏绑定值，并保留数据库驱动的原始错误作为原因。

```rust
use openrust::database::{DatabaseResult, Value, schema::Schema};

async fn staged_code() -> DatabaseResult<Value> {
    let mut session = Schema::session().await?;
    session.get_schema_builder().create("import_codes", |table| {
        table.temporary();
        table.string("code", 20);
    }).await?;
    session.statement("INSERT INTO import_codes (code) VALUES (?)", &["pending".into()]).await?;
    let rows = session.select("SELECT code FROM import_codes", &[]).await?;
    session.close().await?;
    Ok(rows[0].get_at(0).cloned().unwrap_or(Value::Null))
}
```

SQLite 和 PostgreSQL 可在同一会话读取临时表元数据。PostgreSQL 中存在同名永久表时，可用 `pg_temp.import_codes` 显式访问临时表。会话清理只针对临时模式。MySQL 的 `has_table()` 可检查会话管理的临时表，详细列信息可通过会话执行 `SHOW COLUMNS` 查看。

## 列

定义闭包接收可变的 `Blueprint`。列修饰符接在列定义后，例如 `table.string("isbn", 20).nullable()`。`id()` 创建自增主键，`timestamps()` 创建允许为空的创建时间和更新时间。长度、精度和小数位数由 Rust 参数显式指定。

用 `change` 指定替换后的列定义，包括要保留的修饰符。`rename_column` 和 `drop_column` 使用驱动原生操作。`get_columns`、`get_column_listing` 和 `get_column_type` 从数据库目录读取列结构。

SQLite 对需要重建的列或外键变更执行表重建。请在活动事务之外，通过连接的 Schema Builder 发起重建。重建拥有自己的事务，并恢复连接的外键设置。会隐式提交的 MySQL DDL 也通过连接的 Schema Builder 执行。

### 更多列类型 {#additional-column-types}

用 `tiny_text`、`year`、`ip_address`、`mac_address` 和 `r#enum` 声明对应的列。`year` 配合 `use_current()` 时默认采用数据库当前年份。MySQL 使用原生 ENUM 和 SET。SQLite 用 CHECK 约束枚举值，对 SET 返回不支持。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn create_events() -> DatabaseResult<()> {
    Schema::create("incoming_events", |table| {
        table.small_increments("id");
        table.r#enum("status", &["pending", "processed"]).default("pending");
        table.year("batch_year").use_current();
        table.ip_address("source_ip").nullable();
        table.binary_with("digest", 32, true).nullable();
        table.timestamps_tz();
    })
    .await
}
```

`binary()` 声明 BLOB。`binary_with(name, length, fixed)` 在 MySQL 使用 BINARY 或 VARBINARY，在 SQLite 使用 BLOB。MySQL 的 `tiny_increments`、`small_increments`、`medium_increments` 及对应无符号整数方法采用各自的整数宽度，SQLite 使用 INTEGER。两个驱动的 `Tz` 方法沿用各自的时间类型。

### PostgreSQL 全文搜索向量列 {#postgresql-tsvector-columns}

在 PostgreSQL 上用 `tsvector` 声明原生全文搜索向量列。下例把从 `body` 生成的向量存入列，并为该列建立 GIN 索引。其他驱动会返回不支持该列类型的 Schema 错误。

```rust
table.text("body");
table
    .tsvector("search_terms")
    .stored_as("to_tsvector('english', body)");
table
    .index(&["search_terms"], Some("documents_search_terms"))
    .algorithm("gin");
```

### ULID 列长度 {#ulid-column-length}

用 `ulid_with(name, length)` 和 `foreign_ulid_with(name, length)` 为导入的标识符指定列宽。`ulid` 和 `foreign_ulid` 默认使用标准的 26 字符宽度。MySQL 和 PostgreSQL 在列定义中写入长度。SQLite 声明不带长度的 `varchar`。

在 PostgreSQL 上，ULID 列使用 `varchar`，使绑定 ULID 值的查询可以使用列索引。外键和多态关联的 ULID 列也采用这个类型。以前建成 `char` 的列可通过迁移显式转换，转换时需核对关联的外键。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_import_tables() -> DatabaseResult<()> {
    Schema::create("imports", |table| {
        table.ulid_with("id", 32).primary();
    }).await?;
    Schema::create("import_entries", |table| {
        table.id();
        table.foreign_ulid_with("import_id", 32)
            .constrained_on("imports", "id", None)
            .cascade_on_delete();
    }).await
}
```

### 检查 SQLite 列 {#inspecting-sqlite-columns}

SQLite 列声明为 `VARCHAR(32)` 时，`get_column_type(..., false)` 返回 `varchar`，`get_column_type(..., true)` 返回 `varchar(32)`。列未声明类型时，两者都返回空字符串。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn inspect_title() -> DatabaseResult<(String, String)> {
    Ok((
        Schema::get_column_type("books", "title", false).await?,
        Schema::get_column_type("books", "title", true).await?,
    ))
}
```

当整数主键是 rowid 的别名且 SQLite 能自动生成其值时，列目录的 `auto_increment` 为真。`nullable` 表示列能否储存空值。例如，普通 SQLite 复合主键可以允许空值，`NOT NULL`、`STRICT` 和 `WITHOUT ROWID` 会对此加以限制。

### 编辑 Blueprint {#editing-a-blueprint}

用 `id_with("import_id")` 指定自增主键列名，对应 `id("import_id")`。默认列名使用 `id()`。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_imports() -> DatabaseResult<()> {
    Schema::create("imports", |table| {
        table.id_with("import_id");
        table.string("source", 32);
        table.text("temporary_notes");
        table.remove_column("temporary_notes");
    })
    .await
}
```

在 Blueprint 回调里用 `remove_column()` 撤销待执行的新增列或修改列，列级修饰符随之移除。显式声明的索引和约束仍留在 Blueprint。删除数据库中已有的列时使用 `drop_column()`。

### 检查 Blueprint {#inspecting-a-blueprint}

在 Schema 回调中，`get_table()` 返回传给构建器的逻辑表名，连接表前缀在后续生成 SQL 时应用。`creating()` 区分 `Schema::create` 与 `Schema::table` 或条件式改表。

```rust
use openrust::database::schema::Blueprint;

fn prepare_status(table: &mut Blueprint) {
    if table.creating() {
        table.id();
    }

    if !table
        .get_columns()
        .any(|column| column.get_name() == "status")
    {
        table.string("status", 24).default("pending");
    }
}
```

用 `get_columns()`、`get_added_columns()` 和 `get_changed_columns()` 按声明顺序读取待执行的列定义。这些迭代器借用 Blueprint。检查数据库已有列时，使用 Schema 门面的目录方法。

### 解析 Blueprint {#resolving-a-blueprint}

在 Schema 构建器上注册解析器，可在操作回调之前加入共用定义。解析器收到可修改的 Blueprint，其中已设好逻辑表名、连接前缀和建表状态。

```rust
use openrust::database::schema::Builder;

fn use_import_defaults(schema: &mut Builder<'_>) {
    schema.blueprint_resolver(|table| {
        if table.creating() {
            table.id();
            table.string("source", 32);
        }
    });
}
```

每个 Schema 构建器各自持有解析器。在迁移、事务或会话实际使用的构建器上注册。迁移预演会用相同的定义生成 SQL。

### 读取连接的表前缀 {#reading-the-connection-table-prefix}

用 `Db::get_table_prefix()` 读取默认连接的前缀，或用 `Db::connection(Some("archive"))?.get_table_prefix()` 读取具名连接的前缀。Blueprint 回调中的 `get_prefix()` 返回该 Blueprint 所属连接的前缀。

```rust
use openrust::{database::DatabaseResult, support::facades::Db};

fn migration_prefixes() -> DatabaseResult<(String, String)> {
    let default = Db::get_table_prefix()?;
    let archive = Db::connection(Some("archive"))?;
    Ok((default, archive.get_table_prefix().to_owned()))
}
```

调用 Schema 或查询构建器时传逻辑表名，框架会自动应用前缀。迁移需要在原生 SQL 中引用物理表时，可以读取这个前缀。

### JSON 列 {#json-columns}

MySQL 的 `json()` 和 `jsonb()` 都声明为 `JSON`。SQLite 默认都声明为 `TEXT`。在 SQLite 连接配置中分别将 `use_native_json` 或 `use_native_jsonb` 设为 `true`，即可声明 `JSON` 或 `JSONB`。两个选项独立生效。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_documents() -> DatabaseResult<()> {
    Schema::create("documents", |table| {
        table.id();
        table.json("document");
        table.jsonb("snapshot");
    })
    .await
}
```

在 SQLite 中声明 `JSONB` 列不会自动把写入值编码为二进制 JSON。用 SQLite 的 `jsonb(...)` SQL 函数写入二进制值，再用 `json(...)` 读出 JSON 文本。

### 生成列 {#generated-columns}

用 `virtual_as` 声明读取时计算的列，用 `stored_as` 保存计算结果。两者都接受可信 SQL 表达式。`virtual_as_json` 和 `stored_as_json` 可使用箭头分隔的 JSON 路径。生成列需要指定类型，由数据库根据其他列计算。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn create_invoice_lines() -> DatabaseResult<()> {
    Schema::create("invoice_lines", |table| {
        table.id();
        table.integer("quantity");
        table.integer("unit_cents");
        table.integer("total_cents").stored_as("quantity * unit_cents");
        table.json("metadata").nullable();
        table.string("currency", 3).virtual_as_json("metadata->currency").nullable();
    })
    .await
}
```

`get_columns()` 返回生成模式和表达式。MySQL 和 SQLite 建表时都支持这两种模式。SQLite 原生 ALTER 可追加虚拟列。存储型生成列可在建表时定义，也可通过显式重建表的迁移添加。

#### MySQL 生成列与当前时间默认值 {#mysql-generated-columns-and-current-defaults}

MySQL 生成列默认允许 NULL。用 `nullable_with(false)` 要求生成值非空，或用 `nullable()` 显式允许 NULL。普通列默认要求非空。

在 MySQL 上，DATE、YEAR、DATETIME 和 TIMESTAMP 列的 `use_current()` 优先于显式默认值，调用顺序不影响结果。数据库提供当前日期、年份或时间戳，时间戳沿用列精度。其他列类型保留显式默认值。

```rust
use openrust::database::schema::Blueprint;

fn define_import_metrics(table: &mut Blueprint) {
    table.id();
    table.integer("quantity").nullable();
    table.integer("doubled").virtual_as("quantity * 2");
    table.integer("total")
        .stored_as("COALESCE(quantity, 0)")
        .nullable_with(false);
    table.timestamp("recorded_at", 3)
        .use_current()
        .default("2000-01-01 00:00:00");
}
```

### 空间列 {#spatial-columns}

用 `geometry` 或 `geography` 声明空间列。可选子类型对应 MySQL 的 `point`、`multipolygon` 等类型。`geometry` 的默认 SRID 为 0，`geography` 为 4326。传入 `Some(0)` 时省略 SRID 限制。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn create_places() -> DatabaseResult<()> {
    Schema::create("places", |table| {
        table.id();
        table.geography("location", Some("point"), None).spatial_index();
        table.geometry("outline", Some("polygon"), Some(4326)).nullable();
    })
    .await
}
```

MySQL 校验声明的子类型和非零 SRID。非空空间列可以通过 `spatial_index()` 声明索引。SQLite 声明 `geometry` 类型并支持存入二进制值，空间函数和空间索引需要具备空间能力的数据库。

### 向量列 {#vector-columns}

PostgreSQL 声明向量列前，先启用已安装的 `pgvector` 扩展。传入 `None` 使用默认 Schema，也可用 `Some(schema)` 指定扩展所在的 Schema。连接的搜索路径需要能解析该扩展。MariaDB 11.7 及以上版本原生支持向量列。

```rust
use openrust::support::facades::Schema;

Schema::ensure_vector_extension_exists(None).await?;
```

```rust
use openrust::support::facades::Schema;

Schema::create("documents", |table| {
    table.id();
    table.vector("embedding", Some(1536)).index();
}).await?;
```

两种驱动都支持显式维度。PostgreSQL 也接受 `None` 创建不限定维度的向量列。默认余弦索引使用固定维度。MariaDB 需要显式维度，参与索引的列须为非空。

对向量列调用 `index()` 会建立余弦索引。PostgreSQL 使用 HNSW 和 `vector_cosine_ops`，MariaDB 使用 `VECTOR INDEX`、`M=6` 和余弦距离。可用 `vector_index("embedding", Some("semantic_idx"))` 指定名称。PostgreSQL 可用 `algorithm("ivfflat")` 和 `operator_class("vector_l2_ops")` 选择其他索引方法与运算符类。查询使用的距离表达式应与运算符类匹配。

用 `drop_vector_index("semantic_idx")` 删除命名索引，或用 `drop_vector_index_columns(&["embedding"])` 删除约定名称的索引。查询方式见[向量相似度查询](./queries.md#vector-similarity-clauses)。

MariaDB 可通过 `operator_class("M=8 DISTANCE=euclidean")` 设置向量索引参数。`M` 接受 3 到 200，`DISTANCE` 接受 `cosine` 或 `euclidean`。查询构建器的向量搜索方法使用余弦距离。

需要在写入期间构建向量索引时，见 [PostgreSQL 在线索引](#postgresql-online-indexes)。

### MySQL 列修饰符

用 `invisible()` 让 `SELECT *` 省略该列，仍可按名称读取。行中的其他值发生变更时，`use_current_on_update()` 会更新 timestamp 或 datetime 列。如果插入时也要默认使用当前时间，请同时调用 `use_current()`。在已有 MySQL 表中添加或修改列时，用 `first()` 或 `after("column")` 指定位置。建表时按所需顺序声明列。

```rust
Schema::table("books", |table| {
    table.string("internal_note", 120).nullable().invisible();
    table.timestamp("reviewed_at", 6).use_current().use_current_on_update();
    table.string("edition", 20).nullable().after("title");
}).await?;
```

## 索引

用 `index`、`unique` 或 `primary` 传入列切片。可以指定名称，或传 `None` 使用约定名称。用 `get_indexes`、`has_index` 和 `rename_index` 查看或重命名索引。MySQL 支持在兼容列上建全文索引。

### 外键约束

`foreign_id("author_id").constrained()` 引用 `authors.id`。需要明确指定引用表和列时，使用 `constrained_on`。先设置列修饰符，再定义外键，最后设置 `cascade_on_delete()` 等引用动作。用 `get_foreign_keys` 查看约束。SQLite 目录提供约束列，`drop_foreign_columns` 可按这些列删除表级外键。

#### 默认列长度与时间精度 {#default-column-length-and-time-precision}

`Schema::default_string_length` 和 `Schema::default_time_precision` 设置当前应用后续列定义的默认值。初始默认值为 255 字符和 0 位小数秒。单列传入 `None` 使用应用默认值，也可以传入显式长度或精度。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_entries() -> DatabaseResult<()> {
    Schema::default_string_length(120)?;
    Schema::default_time_precision(Some(3))?;

    Schema::create("entries", |table| {
        table.id();
        table.string("label", None);
        table.timestamps();
        table.soft_deletes_datetime(Some("removed_at"), 6);
    })
    .await
}
```

`timestamps()` 和 `timestamps_tz()` 使用配置的精度。用 `timestamps_with` 或 `timestamps_tz_with` 指定精度。`datetimes` 创建可空的 `created_at` 和 `updated_at` DATETIME 列。`soft_deletes_datetime` 创建可空的 DATETIME 软删除列。SQLite 使用原生列声明。

#### MySQL 列长度与更新表达式 {#mysql-column-lengths-and-update-expressions}

在 MySQL 上用 `char(name, 0)` 创建长度为零的定长字符列。CHAR 最多支持 255 个字符。`binary_with` 长度为零时与 `binary` 一样创建 BLOB，正数长度则按 `fixed` 参数创建 BINARY 或 VARBINARY。

向二进制列的 `default` 传入 `openrust::db::Value::Bytes(bytes)` 即可设置默认值。BLOB 默认值需要 MySQL 8.0.13 或更新版本。使用 MySQL 5.7 时，可为指定长度的二进制列设置默认值，或在插入时提供 BLOB 值。

通过 `on_update` 为 TIMESTAMP 或 DATETIME 列指定可信 SQL 表达式。表达式的小数秒精度应与列一致。两个更新修饰符同时指定时，`use_current_on_update` 按列精度生成表达式并优先使用。

```rust
use openrust::database::{query::Expression, schema::Blueprint};

fn define_import_status(table: &mut Blueprint) {
    table.id();
    table.char("flag", 0).nullable();
    table.binary_with("payload", 0, false).nullable();
    table.date_time("changed_at", 3)
        .use_current()
        .on_update(Expression::new("NOW(3)"));
}
```

#### 浮点精度与原生列定义 {#float-precision-and-raw-columns}

`float()` 使用框架默认的 53 位精度。用 `float_with(name, precision)` 显式设置精度。MySQL 的 1–24 位对应 FLOAT，25–53 位对应 DOUBLE。用 0 声明不带精度参数的原生 FLOAT。SQLite 按原生浮点规则存储，精度参数不改变存储行为。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_measurements() -> DatabaseResult<()> {
    Schema::create("measurements", |table| {
        table.id();
        table.float("value");
        table.float_with("device_value", 24);
        table.raw_column("sample_count", "smallint").default(0);
    })
    .await
}
```

迁移中用 `raw_column(name, definition)` 传入可信的 SQL 列定义。Schema 负责引用列名并追加常规修饰符，数据库解释传入的定义。

#### 列组与删除别名 {#column-groups-and-drop-aliases}

`morphs()` 和 `nullable_morphs()` 使用应用配置的多态键类型。可用 `numeric_morphs`、`uuid_morphs`、`ulid_morphs` 及允许空值的变体显式选定 ID 类型。需要指定索引名或 MySQL 列位置时，可向类型专用方法、`morphs_with` 或 `nullable_morphs` 传入对应参数。 可直接用 `Schema::drop_columns(table, columns)` 删除指定列。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_attachments() -> DatabaseResult<()> {
    Schema::create("attachments", |table| {
        table.id();
        table.nullable_morphs("attachable", Some("attachments_attachable"), None);
        table.remember_token();
        table.nullable_timestamps();
    })
    .await
}

async fn remove_attachment_metadata() -> DatabaseResult<()> {
    Schema::table("attachments", |table| {
        table.drop_morphs("attachable", Some("attachments_attachable"));
        table.drop_remember_token();
        table.drop_timestamps();
    })
    .await
}

async fn remove_legacy_columns() -> DatabaseResult<()> {
    Schema::drop_columns("attachments", &["legacy_name", "legacy_rank"]).await
}
```

`drop_morphs` 先删复合索引，再删两列。创建时指定索引名的，删除时传入同一名称。`drop_constrained_foreign_id` 先删外键，再删列。`drop_soft_deletes(None)` 和 `drop_soft_deletes_tz(None)` 删除默认 `deleted_at`，传 `Some(name)` 可指定列名。

在 `Schema::table` 中用 `table.after("title", |table| { … })`，可把多列按声明顺序放到 MySQL 已有列之后。PostgreSQL、SQLite 和 SQL Server 忽略 `first()` 和 `after()` 排序提示，新增列保留数据库默认的追加顺序。

#### 默认值表达式 {#default-expressions}

通过 `Db::raw()` 或 `Expression::new()` 把可信的 SQL 表达式传给 `default()`。插入数据时省略该列，数据库会求值。普通字符串会作为字面量默认值。

```rust
use openrust::{database::DatabaseResult, support::facades::{Db, Schema}};

async fn create_flights() -> DatabaseResult<()> {
    Schema::create("flights", |table| {
        table.id();
        table.json("movies").default(Db::raw("(JSON_ARRAY())"));
    })
    .await
}
```

默认值表达式不支持参数绑定。按数据库要求编写表达式，在需要时加上括号。数据库会检查该列类型和 Schema 操作是否支持此表达式。

#### MySQL 即时列变更与锁模式 {#instant-column-operations}

新增列或通过 `change()` 修改列时，可用 `instant()` 请求即时算法。用 `lock()` 指定列操作的锁模式，支持 `none`、`shared`、`exclusive` 和 `default`。算法与锁能否组合由 MySQL 判断。操作不兼容时返回数据库错误，框架不会改用其他算法重试。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn prepare_imports() -> DatabaseResult<()> {
    Schema::create("imports", |table| {
        table.id().from(500);
        table.string("name", 100);
    })
    .await?;

    Schema::table("imports", |table| {
        table.string("note", 100).nullable().instant().lock("default");
    })
    .await
}
```

在 MySQL 上用 `from()` 或 `starting_value()` 设置自增列的起始值。实际可用的下一个值由 MySQL 结合已有数据决定。SQLite 使用原生序列，使用 MySQL 在线 DDL 修饰符时返回方言错误。

#### 自增列与显式主键 {#auto-incrementing-columns-and-explicit-primary-keys}

`integer_increments("id")` 是 `increments("id")` 的别名，两者都创建无符号整数。`auto_increment()` 修饰符保留列类型的有符号或无符号设定。在 MySQL 中，表级 `primary` 声明决定完整的主键列。InnoDB 要求自增列是某个索引的首列。

```rust
use openrust::database::schema::Blueprint;

fn define_import_entries(table: &mut Blueprint) {
    table.integer("entry_id").auto_increment().starting_value(500);
    table.integer("import_id");
    table.primary(&["entry_id", "import_id"], None);
}
```

#### 条件式 Schema 变更 {#conditional-schema-changes}

用 `when_table_has_column`、`when_table_doesnt_have_column`、`when_table_has_index`、`when_table_doesnt_have_index`，仅在目录检查满足条件时执行 Blueprint。目录检查与随后的 Schema 语句是两次操作。

```rust
use openrust::{
    database::{DatabaseResult, schema::KeySelector},
    support::facades::Schema,
};

async fn prepare_imports() -> DatabaseResult<()> {
    Schema::when_table_doesnt_have_column("imports", "status", |table| {
        table.string("status", 24).default("pending");
    })
    .await?;

    Schema::when_table_doesnt_have_index(
        "imports",
        KeySelector::Columns(&["status", "source"]),
        |table| {
            table.unique(&["status", "source"], Some("imports_status_source"));
        },
        Some("unique"),
    )
    .await
}
```

`has_index_with` 与两个索引回调接受按名称或精确列顺序匹配的 `KeySelector`，可选类型包括 `primary`、`unique` 和 `btree`。`has_foreign_key` 使用同一选择类型匹配外键名称或本地列。

#### 创建和删除数据库 {#creating-and-dropping-databases}

`create_database` 在所选 MySQL 服务器创建数据库，并采用连接配置的字符集和排序规则。数据库同名时返回错误。`drop_database_if_exists` 删除指定数据库，数据库已不存在时仍成功。

在 PostgreSQL 中，这两个方法在事务外执行数据库级 DDL。建库时，连接配置若提供字符集，就用它指定数据库编码。创建前先连接到一个已存在的数据库。删除时，请连接到同一服务器上的另一个数据库。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn create_reporting_database() -> DatabaseResult<()> {
    Schema::create_database("reporting_staging").await?;
    Ok(())
}

async fn drop_reporting_database() -> DatabaseResult<()> {
    Schema::drop_database_if_exists("reporting_staging").await?;
    Ok(())
}
```

SQLite 使用文件路径。目标路径已存在时创建失败，原数据库保留。删除文件前应关闭使用它的连接。

#### 删除全部表或视图 {#dropping-all-tables-or-views}

`drop_all_tables()` 删除所选连接当前 Schema 中的永久表，`drop_all_views()` 删除同一 Schema 中的视图。即使配置了表前缀，方法仍处理该类全部对象。操作独立数据库时，应使用具名连接。

PostgreSQL 采用与 [`db:wipe` 相同的 Schema 范围和排除规则](#rebuilding-mysql-with-fresh)。用 `drop_all_types()` 删除用户定义的类型和域。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn clear_reporting_schema() -> DatabaseResult<()> {
    let mut schema = Schema::connection("reporting_staging")?;
    schema.drop_all_views().await?;
    schema.drop_all_tables().await
}
```

删除表会保留视图。引用了已删除表的视图可能需要删除或重建。MySQL 删除表时暂时关闭写会话的外键检查，并在操作后恢复原设置。

#### 检查表目录 {#inspecting-tables}

`get_tables(None)` 列出所有可见用户 Schema 的表。用 `Some(name)` 限定一个 Schema，或用 `get_tables_in(&[...])` 限定多个。检查清库结果时应明确指定被清理的 Schema。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn inspect_tables(schema: &str) -> DatabaseResult<()> {
    let names = Schema::get_table_listing(Some(schema)).await?;
    for name in names {
        println!("{name}");
    }
    Ok(())
}
```

`get_table_listing` 返回限定表名。需要不带 Schema 的表名时，用 `get_table_listing_with(schema, false)`。表记录返回数据库目录中的名称，并在数据库提供时附带大小和存储元数据。

#### 解析表名引用 {#parsing-table-references}

`parse_schema_and_table(reference, fallback)` 在连接添加表前缀之前拆分逻辑表名。限定名优先采用显式指定的 Schema。仅传表名时，可用 `SchemaFallback::None`、`SchemaFallback::Current` 或 `SchemaFallback::Named(name)`。用 `Schema::connection(name)` 选择连接。表名引用最多包含两个非空部分。

```rust
use openrust::{
    database::{DatabaseResult, schema::SchemaFallback},
    support::facades::Schema,
};

async fn list_tables_in_same_schema(reference: &str) -> DatabaseResult<Vec<String>> {
    let (schema, _) = Schema::parse_schema_and_table(reference, SchemaFallback::Current)?;
    Schema::get_table_listing(schema.as_deref()).await
}
```

#### 检查单列 {#inspecting-a-column}

`Schema::get_column` 返回指定列的元数据。匹配列名时忽略大小写。列不存在时 Rust 返回 `None`，数据库错误通过 `DatabaseResult` 传播。

在 PostgreSQL 中，列目录返回 identity 和 serial 标记、主键成员关系与生成表达式。未限定的表名使用服务器当前 Schema。可传入限定名检查其他 Schema 的表。

```rust
use openrust::{
    database::{DatabaseResult, schema::Column},
    support::facades::Schema,
};

async fn inspect_title() -> DatabaseResult<Option<Column>> {
    Schema::get_column("posts", "title").await
}
```

#### 检查 Schema 和视图 {#inspecting-schemas-and-views}

`get_schemas()` 列出可见的 Schema，并标记当前使用的 Schema。SQLite 还会返回各 Schema 的文件路径。在 MySQL 上，`get_views(None)` 列出所有可见用户 Schema 的视图。在 SQLite 上，它查询当前写会话中的所有 Schema。可用 `get_views(Some(name))` 指定一个，或用 `get_views_in(&[...])` 指定多个。 `get_current_schema_name()` 和 `get_current_schema_listing()` 根据写连接配置返回当前 Schema。MySQL 返回配置的数据库名，SQLite 返回 `main`。这两个方法读取连接设置，无需执行 SQL。

在 PostgreSQL 中，`get_current_schema_listing()` 按配置顺序返回 `search_path`，并将 `$user` 解析为所选端点的用户名。可以使用逗号分隔的字符串或 Schema 名称数组。`get_current_schema_name()` 返回第一项。数据库目录方法查询所选写连接，`get_schemas()` 标记服务器实际使用的当前 Schema。

`Schema::get_types(None)` 列出 PostgreSQL 用户 Schema 中的类型。可传入 `Some(schema)`，或用 `Schema::get_types_in(&[...])` 限定范围。每项包含限定名、类型、类别，以及标识自动生成数组和多范围类型的 `implicit` 字段。其他驱动返回不支持的 Schema 操作错误。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn inspect_status_view() -> DatabaseResult<()> {
    if Schema::has_view("status_report").await? {
        let current = Schema::get_current_schema_name()?;
        for view in Schema::get_views(Some(&current)).await? {
            println!("{}", view.schema_qualified_name);
        }
    }
    Ok(())
}
```

`has_view("name")` 检查当前 Schema，使用限定名称可检查其他 Schema。连接配置的表前缀作用于 `has_view`。视图记录返回数据库目录中的名称，并在可读取时提供定义。

#### 同时重命名和修改列 {#renaming-and-changing-a-column}

在 MySQL 上，将 `rename_to()` 和 `change()` 一起使用，可在同一条 ALTER 中重命名列并更新定义。列定义以当前列名开头，并显式写出要保留的修饰符。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn revise_import_labels() -> DatabaseResult<()> {
    Schema::table("imports", |table| {
        table.string("old_label", 100).nullable().rename_to("label").change();
    })
    .await
}
```

只改名时用 `rename_column`。在 SQLite 上，用 `rename_column` 改名，再单独用 `change()` 更新列定义。

#### 修改列与索引 {#changing-columns-and-their-indexes}

仅调用 `change()` 时保留索引和外键。用 `unique_with(false)` 或 `index_with(false)` 配合 `change()`，可按约定名称删除索引。同一次操作重命名列时，删除按旧列名查找索引，新索引使用新列名。

使用 `index_with("name")`、`unique_with("name")`、`full_text_with("name")` 或 `spatial_index_with("name")` 添加具名列索引。删除自定义名称的索引时，使用相应的表级删除方法。MySQL 要求保留外键依赖的索引，直到显式删除约束或提供另一个可用索引。

```rust
use openrust::database::schema::Blueprint;

fn change_region_code(table: &mut Blueprint) {
    table.string("postal_code", 30)
        .unique_with(false)
        .index_with("region_lookup")
        .rename_to("region_code")
        .change();
}
```

#### 替换 MySQL 主键 {#replacing-a-mysql-primary-key}

在同一个 MySQL 改表回调中紧接着调用 `drop_primary()` 和 `primary(...)`，结构构建器会生成一条 ALTER TABLE。自增列必须是某个可用索引的首列，例如下例的复合主键。存储引擎支持时，可在新主键声明上指定 `inplace()` 或 `lock("none")`。

```rust
use openrust::database::schema::Blueprint;

fn replace_import_key(table: &mut Blueprint) {
    table.drop_primary();
    table.primary(&["id", "tenant_id"], None);
}
```

#### 同时新增自增列和主键 {#adding-an-auto-increment-column-and-a-primary-key}

在已有 MySQL 表的同一个改表回调中，声明新自增列，随后紧接着声明包含它的主键。结构构建器会生成一条 ALTER TABLE。自增列没有其他支撑索引时，应放在主键首位。若已有主键，在声明新列前紧接着调用 `drop_primary()`。

```rust
use openrust::database::schema::Blueprint;

fn add_import_key(table: &mut Blueprint) {
    table.big_increments("id");
    table.primary(&["id", "tenant_id"], None);
}
```

列和索引同时指定锁模式时，两者必须一致。MySQL 会检查合并操作所选用的算法和锁模式。

#### 按列列表删除索引 {#dropping-indexes-by-columns}

将有序列列表传给 `drop_index_columns`、`drop_unique_columns`、`drop_full_text_columns` 或 `drop_spatial_index_columns`，可删除该类型下使用默认名称的索引。自定义名称的索引使用相应的按名称删除方法。

启用 `prefix_indexes` 后，表前缀也计入默认名称。MySQL 和 MariaDB 的自动名称超过 64 个字符、PostgreSQL 超过 63 个字节时，框架会保留开头并附上由完整名称计算的固定摘要。创建和按列删除使用相同规则。短名称、手工指定的名称和表名不变。手工指定名称时，请自行确保长度和唯一性。已有的 PostgreSQL 索引如果曾被数据库直接截断，请先查目录，再按实际名称操作。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn remove_import_lookup() -> DatabaseResult<()> {
    Schema::table("imports", |table| {
        table.drop_index_columns(&["status", "created_at"]);
    })
    .await
}
```

#### 检查 SQLite 主键索引 {#sqlite-primary-indexes}

SQLite 的 `get_indexes()` 返回主键底层索引的实际名称。基于 rowid 且没有独立索引的主键以 `primary` 显示。名为 `primary` 的普通索引可以与它同时出现。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn primary_columns() -> DatabaseResult<Vec<Option<String>>> {
    let indexes = Schema::get_indexes("deliveries").await?;
    Ok(indexes
        .into_iter()
        .find(|index| index.primary)
        .map(|index| index.columns)
        .unwrap_or_default())
}
```

用 `primary` 标志识别主键，列按主键定义顺序返回。`has_index("deliveries", "primary")` 也能识别具有实际索引名称的主键。

#### 原生索引表达式 {#raw-indexes}

`raw_index(expression, name)` 使用数据库方言的 SQL 键列表创建命名索引。MySQL 要求每个函数索引键额外包一层括号。SQLite 可直接写 `lower(label)`。SQL 由迁移代码提供。用 `drop_index(name)` 删除索引。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn index_labels() -> DatabaseResult<()> {
    Schema::table("imports", |table| {
        table.raw_index("(lower(label))", "imports_lower_label");
    })
    .await
}
```

#### 索引方法与在线删列 {#index-methods-and-online-column-drops}

在 MySQL 上，用 `algorithm("btree")` 或 `algorithm("hash")` 请求索引方法。`inplace()` 选择当前操作的 DDL 算法。MySQL 根据存储引擎判断所选选项是否受支持。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn revise_imports() -> DatabaseResult<()> {
    Schema::table("imports", |table| {
        table.index(&["status"], Some("imports_status"))
            .algorithm("btree")
            .inplace()
            .lock("none");
        table.drop_column(&["legacy_code", "legacy_note"])
            .instant()
            .lock("default");
    })
    .await
}
```

向 `drop_column` 传入多个列名，可在同一条 MySQL ALTER 语句中删除。可链式调用 `instant()` 或 `lock()` 请求在线 DDL 选项。引擎拒绝该语句时，这条语句涉及的列会保留。同一个 Blueprint 中较早的语句可能已经执行。

#### 修改 PostgreSQL 列 {#postgresql-column-changes}

用 `change()` 声明列的新类型、空值约束、默认值和注释。需要保留的修饰符要重新声明。现有索引会保留，可显式请求变更。PostgreSQL 需要显式转换时，用 `using()` 传入可信 SQL 表达式来转换现有值。旧默认值无法转换为新类型时，先移除旧默认值，再在新定义上声明所需默认值。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext, query::Expression};

async fn update_amount(cx: &mut MigrationContext) -> DatabaseResult<()> {
    cx.get_schema_builder().table("finance.fixture", |table| {
        table.decimal("amount", 7, 2)
            .using(Expression::new("amount::numeric / 100"))
            .default(1)
            .nullable()
            .comment("owner's amount")
            .change();
    }).await
}
```

#### PostgreSQL 生成列与 Identity {#postgresql-generated-and-identity}

PostgreSQL 12 及以上用 `stored_as()` 定义存储生成列，18 及以上用 `virtual_as()` 定义虚拟生成列。PostgreSQL 13 及以上可对存储生成列用 `drop_expression().change()` 移除表达式，保留当前值作为普通数据。PostgreSQL 拒绝移除虚拟生成表达式，Schema Builder 拒绝通过 `change()` 替换生成表达式。

用 `generated_as()` 定义 `BY DEFAULT` identity，追加 `always()` 则要求使用生成值。用 `generated_as_with(Expression)` 传入 `start with 10` 等可信序列选项。显式 identity 由 Blueprint 单独定义主键。在 `change()` 中显式声明会按新定义重建序列，省略 identity 修饰符可以移除 identity。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext, query::Expression};

async fn create_generated_table(cx: &mut MigrationContext) -> DatabaseResult<()> {
    cx.get_schema_builder().create("finance.fixture", |table| {
        table.big_integer("seq")
            .generated_as_with(Expression::new("start with 10"))
            .always();
        table.integer("base");
        table.integer("saved").stored_as("base * 2");
        table.integer("computed").virtual_as("base + 1");
    }).await
}
```

#### PostgreSQL JSON 选择器生成列 {#postgresql-generated-json-selectors}

用 `stored_as_json()` 或 `virtual_as_json()` 定义生成列，使用 `->` 访问嵌套键、方括号访问数组下标。PostgreSQL 将路径末项提取为文本。路径缺失或 JSON null 会返回 SQL NULL，路径可能没有值时，请声明 `nullable()`。`01` 这样的路径项是对象键，`[-1]` 选择数组最后一项。存储列和虚拟列沿用[上文的 PostgreSQL 版本要求](#postgresql-generated-and-identity)。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext};

async fn create_json_columns(cx: &mut MigrationContext) -> DatabaseResult<()> {
    cx.get_schema_builder().create("finance.fixture", |table| {
        table.integer("id");
        table.jsonb("payload");
        table.string("label", 80).stored_as_json("payload->items[0]->label").nullable().index();
        table.string("locale", 20).virtual_as_json("payload->settings->locale").nullable();
    }).await
}
```

#### PostgreSQL 索引方法与重命名 {#postgresql-index-methods}

用 `algorithm("brin")` 指定 PostgreSQL 索引访问方法。由服务器检查方法及其是否支持目标列或表达式。可以与 `online()` 组合。`rename_index()` 从带 Schema 的表名继承 Schema，也接受显式限定 Schema 的旧索引名。表名和旧索引名都没有限定 Schema 时，PostgreSQL 按 `search_path` 查找旧索引。重命名后的索引仍在原 Schema。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn index_references() -> DatabaseResult<()> {
    Schema::table("archive.documents", |table| {
        table.index(&["external_id"], Some("documents_reference_idx")).algorithm("brin");
        table.rename_index("documents_reference_idx", "documents_reference_brin");
    })
    .await
}
```

#### PostgreSQL 唯一约束 {#postgresql-unique-constraints}

用 `unique()` 创建具名 PostgreSQL 约束。PostgreSQL 15 及以上可用 `nulls_not_distinct(true)` 将 NULL 视为相等，用 `nulls_not_distinct(false)` 明确保留 NULL 相异行为。`deferrable(true).initially_immediate(false)` 将检查延迟到事务提交。`online()` 或显式 `algorithm("btree")` 会先创建支持索引，再将它附加到约束。`drop_unique()` 删除约束及其索引，也可以删除早期 OpenRust 迁移在同一张表上生成的独立唯一索引。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn require_unique_reference() -> DatabaseResult<()> {
    Schema::table("documents", |table| {
        table
            .unique(&["external_id"], Some("documents_external_unique"))
            .nulls_not_distinct(true)
            .deferrable(true)
            .initially_immediate(false);
    })
    .await
}
```

#### PostgreSQL 在线索引 {#postgresql-online-indexes}

普通索引、唯一索引、全文索引和向量索引可调用 `online()`，使用 PostgreSQL 的 `CREATE INDEX CONCURRENTLY`。构建可等待已有事务，其他会话仍能继续写入。

```rust
use openrust::support::facades::Schema;

Schema::table("documents", |table| {
    table.vector_index("embedding", Some("documents_vector_search")).online();
}).await?;
```

迁移中使用在线索引时，覆盖 [`within_transaction()`](#migration-transactions) 并返回 `false`。使用连接的 Schema 构建器。包含在线索引的 Blueprint 逐条以自动提交方式执行。需要原子应用的变更应另用一个 Blueprint。若框架管理的事务处于活动状态，这个 Blueprint 会在执行任何语句前被拒绝。并发构建失败可能留下无效索引，可删除后再试。

#### 修改和删除 SQL Server 列 {#sql-server-column-changes}

SQL Server 的 `change()` 会先移除现有默认约束，再修改列类型和空值约束。如果声明了 `default()`，构建器会在同一迁移中用单独的 `ADD DEFAULT … FOR …` 语句设置新值。省略 `default()` 会移除旧默认值。

用 `drop_column()` 删除列时，构建器会先移除这些列的默认约束和列级检查约束。引用这些列的表级约束需要先显式移除。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext};

async fn update_columns(cx: &mut MigrationContext) -> DatabaseResult<()> {
    cx.get_schema_builder().table("finance.fixture", |table| {
        table.string("label", Some(20)).nullable().change();
        table.drop_column(&["score"]);
    }).await
}
```

#### 重命名 SQL Server 的表、列和索引 {#sql-server-renaming}

在 SQL Server 上，`rename()`、`rename_column()` 和 `rename_index()` 使用 `sys.sp_rename`。表重命名在原 Schema 内完成，连接的表前缀同时应用于旧表名和新表名。索引保留原索引列和数据。应用代码和存储的 SQL 若仍引用旧名称，需要相应更新。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext};

async fn rename_fixture(cx: &mut MigrationContext) -> DatabaseResult<()> {
    let mut schema = cx.get_schema_builder();
    schema.table("finance.fixture", |table| {
        table.rename_column("score", "score_new");
        table.rename_index("ix_fixture", "ix_new");
    }).await?;
    schema.rename("finance.fixture", "finance.archive").await
}
```

#### SQL Server 计算列 {#sql-server-computed-columns}

用 `computed(name, expression)` 传入可信 SQL 表达式，由 SQL Server 推断列类型。追加 `persisted()` 会存储计算结果。对现有计算列，`persisted().change()` 开启持久化，仅调用 `change()` 会恢复为读取时计算。两种切换都沿用现有表达式，由 SQL Server 判断该表达式能否持久化。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext};

async fn persist_total(cx: &mut MigrationContext) -> DatabaseResult<()> {
    cx.get_schema_builder().table("finance.fixture", |table| {
        table.computed("twice", "quantity * 2").persisted().change();
    }).await
}
```

#### SQL Server 主键约束 {#sql-server-primary-key-constraints}

用 `primary(columns, Some(name))` 在新表或现有表上创建具名主键，再用 `drop_primary_named(name)` 删除。使用约定名称的主键可通过 `drop_primary_columns()` 传入有序列名来删除。无参 `drop_primary()` 会查询目标表上的实际主键。仍有外键引用该主键时，SQL Server 会拒绝删除。

```rust
use openrust::database::{DatabaseResult, migrations::MigrationContext};

async fn remove_primary_key(cx: &mut MigrationContext) -> DatabaseResult<()> {
    let mut schema = cx.get_schema_builder();
    schema.table("finance.child", |table| table.drop_foreign("fixture_foreign")).await?;
    schema.table("finance.fixture", |table| table.drop_primary_named("fixture_key")).await
}
```

#### SQL Server 在线索引 {#sql-server-online-indexes}

在支持在线索引操作的 SQL Server 版本上，给 `index()` 或 `unique()` 调用 `online()` 以使用 `WITH (ONLINE = ON)`。保留默认的[迁移事务](#migration-transactions)。用 `drop_foreign(name)` 按约束名删除外键。

```rust
schema.table("dbo.fixture_entries", |table| {
    table.index(&["score"], Some("fixture_search")).online();
    table.unique(&["parent_id"], Some("fixture_unique")).online();
    table.drop_foreign("fixture_parent");
}).await?;
```

#### 从模型定义外键列 {#foreign-ids-from-models}

用 `foreign_id_for::<Model>(None)` 让 Eloquent 模型提供外键列名。`constrained()` 读取模型的表名与主键名，支持自定义名称。传入 `Some(name)` 可指定引用方的列名。

示例中的 `PhotoAsset` 使用 `photo_assets` 表，主键 `photo_code` 为 UUID。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn add_photo_reference() -> DatabaseResult<()> {
    Schema::table("attachments", |table| {
        table.foreign_id_for::<PhotoAsset>(Some("photo_ref"))
            .nullable()
            .constrained()
            .null_on_delete();
    })
    .await
}

async fn drop_photo_reference() -> DatabaseResult<()> {
    Schema::table("attachments", |table| {
        table.drop_constrained_foreign_id_for::<PhotoAsset>(Some("photo_ref"));
    })
    .await
}
```

模型 ID 默认使用无符号大整数。模型为主键生成 UUID 或 ULID 时选用对应列类型。可用 `foreign_uuid_for` 和 `foreign_ulid_for` 显式选择格式。手动分配 ID 的模型可以覆盖 `Model::get_key_type`。删除没有外键约束的列时用 `drop_foreign_id_for`。

#### 外键约束命名 {#naming-foreign-keys}

用 `constrained_with(table, column, index_name)` 分别覆盖外键的引用表、引用列或约束名。省略引用表或引用列时沿用模型提供的值。未提供模型时，引用列默认是 `id`，表名根据本地列名最后一个 `_<引用列>` 之前的部分取复数。删除具名约束时，向 `drop_foreign` 传入约束名。

```rust
Schema::table("attachments", |table| {
    table.foreign_id_for::<PhotoAsset>(Some("photo_ref"))
        .nullable()
        .constrained_with(None, None, Some("attachments_photo"))
        .null_on_delete();
}).await?;
```

#### SQLite 内联约束 {#sqlite-inline-constraints}

变更 SQLite 列时，已有的内联主键、UNIQUE、CHECK 和 REFERENCES 子句会保留。重建后的表仍有自增主键时，也会恢复其自增序列。传入 `change()` 的列定义决定类型、是否可空及默认值。

SQLite 也支持重建原始 SQL 含行注释或块注释的表。重建时可能移除列或约束定义两端的注释。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn relax_owner_reference() -> DatabaseResult<()> {
    Schema::table("orders", |table| {
        table.drop_foreign_columns(&["owner_id"]);
        table.integer("owner_id").nullable().change();
    })
    .await
}
```

用 `drop_foreign_columns` 按本地列删除外键，或用 `drop_foreign` 删除有显式名称的外键。两种方法都支持内联 REFERENCES 和表级外键。用 `drop_primary` 删除内联或表级主键。其余内联约束继续生效。

#### PostgreSQL 外键 {#postgresql-foreign-keys}

用 Schema 限定名添加跨 Schema 外键。PostgreSQL 默认验证已有行。`not_valid()` 跳过这次扫描，后续插入或修改外键值时仍会检查。`deferrable(true).initially_immediate(false)` 将检查推迟到提交事务。`initially_immediate(true)` 默认在每条语句结束时检查。用 `drop_foreign(name)` 删除命名外键，或用 `drop_foreign_columns(&[...])` 删除按约定命名的外键。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn constrain_books() -> DatabaseResult<()> {
    Schema::table("library.books", |table| {
        table
            .foreign(&["author_id"], Some("books_author_foreign"))
            .references("id")
            .on("authors.records")
            .deferrable(true)
            .initially_immediate(false)
            .not_valid();
    })
    .await
}
```

#### 检查外键 {#inspecting-foreign-keys}

用 `get_foreign_keys` 查看本地列、目标 Schema 和表、目标列以及更新和删除动作。复合外键的列按约束定义顺序返回。

在 PostgreSQL 中，外键目录返回约束名和引用的 Schema。复合外键的本地列和目标列按约束顺序配对，也适用于跨 Schema 引用。

```rust
use openrust::{database::DatabaseResult, support::facades::Schema};

async fn author_schema() -> DatabaseResult<Option<String>> {
    Ok(Schema::get_foreign_keys("books")
        .await?
        .into_iter()
        .find(|key| key.columns == ["author_id"])
        .and_then(|key| key.foreign_schema))
}
```

SQLite 返回约束所在的 Schema，例如 `main` 或附加数据库名。它的目录不提供约束名称。声明省略目标列名时，相应条目为 `None`，SQLite 使用目标表的主键。

#### 切换外键检查 {#toggling-foreign-key-constraints}

在 SQLite 和 MySQL 上，用 `Schema::without_foreign_key_constraints` 在同一写会话中暂停外键检查。通过传入的会话执行 SQL，通过它的 `get_schema_builder()` 操作 Schema。作用域结束时会恢复进入前的设置。

```rust
use openrust::database::{DatabaseResult, schema::Schema};

async fn import_order() -> DatabaseResult<()> {
    Schema::without_foreign_key_constraints(|session| {
        Box::pin(async move {
            session
                .statement(
                    "INSERT INTO orders (id, customer_id) VALUES (?, ?)",
                    &[1.into(), 42.into()],
                )
                .await?;
            Ok(())
        })
    })
    .await
}
```

需要手动切换时，调用 `Schema::session().await?` 或具名连接构建器的 `session().await?` 获取写会话，再在此会话上调用 `disable_foreign_key_constraints` 或 `enable_foreign_key_constraints`，最后用 `close().await?` 归还。SQLite 表重建继续使用连接的 Schema Builder，由它管理重建所需的会话和事务。

在 PostgreSQL 上，入口在回调前执行 `SET CONSTRAINTS ALL DEFERRED`，结束时执行 `SET CONSTRAINTS ALL IMMEDIATE`。这两条语句只影响事务内的约束检查时机。需要在事务内推迟检查时，调用当前 PostgreSQL 事务的 `transaction.without_foreign_key_constraints(...)`，并通过回调收到的事务执行 SQL。只有可延迟约束会推迟检查，退出时会立即验证仍待检查的写入。取消已开始的包装会关闭事务并回滚未提交写入。

## 事件 {#events}

在服务提供者中注册监听器。批次事件为 `MigrationsStarted` 和 `MigrationsEnded`。单项执行触发 `MigrationStarted` 和 `MigrationEnded`。迁移主动跳过时触发 `MigrationSkipped`，执行或回滚没有待处理项时触发 `NoPendingMigrations`。预演触发批次事件，跳过单项执行事件。

`MigrationEnded` 在迁移方法成功后、更新账本前触发。订阅 `contracts::database::events::MigrationEvent::NAME` 可接收迁移生命周期事件。`SchemaDumped`、`MigrationsPruned` 和 `SchemaLoaded` 各自订阅。 `DatabaseRefreshed` 在 `migrate:fresh` 或 `migrate:refresh` 完成迁移后、可选的数据填充前触发。

```rust
use std::sync::Arc;

use openrust::{
    contracts::events::Event as EventPayload,
    database::events::MigrationEnded,
    events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
    support::facades::Event,
};

fn record_migration<'a>(
    event: &'a dyn EventPayload,
    _: &'a mut EventContext<'_>,
) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        if let Some(ended) = event.downcast_ref::<MigrationEnded>() {
            println!("{:?} {}", ended.method, ended.name);
        }
        Ok(None)
    })
}

fn register_migration_listener() -> EventResult<()> {
    Event::listen(MigrationEnded::NAME, Arc::new(record_migration), Delivery::Sync)
}
```
