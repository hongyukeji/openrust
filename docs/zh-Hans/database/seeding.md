# 数据填充

## 编写 Seeder

用 `make:seeder` 在 `database/seeders/` 生成 Rust Seeder。生成器会写入带名称的 `ENTRY: SeederEntry`，手写 Seeder 也提供同样的常量。OpenRust 构建时自动发现该目录及子目录中的文件，并通过 `bootstrap/app.rs` 的 `with_seeders` 接入清单。此目录中的每个 Rust 文件提供一个条目，`mod.rs` 用于模块声明。`run` 接收 `SeederContext`，可以获取所选连接和应用服务。

Artisan 执行 Seeder 及其子 Seeder 时会临时关闭 Eloquent 的批量赋值保护。`Model::create` 和 `fill` 等方法可以设置受保护的属性，仍会应用修改器和类型转换。命令成功或失败时都会恢复保护。独立的 Tokio 任务（包括通过 `tokio::spawn` 创建的任务）保留各自的保护。

```sh
./artisan make:seeder CatalogSeeder
```

### 调用其他 Seeder

`DatabaseSeeder` 是默认入口。用 `call` 按顺序运行子 Seeder。`call_silent` 隐藏子项的进度输出。`call_once` 跳过本次执行中已经成功的 Seeder。`call_with` 可传入参数，子项用 `parameters()` 读取。

用 `call_with_many(names, parameters)` 按顺序给多个 Seeder 传入相同的值。用 `call_silent_with(names, parameters)` 隐藏这些 Seeder 的进度行，或用 `call_once_with(names, silent, parameters)` 跳过已成功的 Seeder 并选择是否显示进度。各 Seeder 通过 `parameters()` 读取参数。发生错误时停止执行列表，失败的 Seeder 可以重试。

以下示例要求 `plans` 表有唯一的 `code` 列和一个 `label` 列。重复运行时，upsert 更新同一行。

将子 Seeder 放在 `database/seeders/catalog_seeder.rs`。

```rust
use openrust::database::{
    DatabaseFuture, DatabaseResult, query::Record,
    seeder::{Seeder, SeederContext, SeederEntry},
};

pub(super) const ENTRY: SeederEntry = SeederEntry::new("CatalogSeeder", &CatalogSeeder);

pub struct CatalogSeeder;

impl Seeder for CatalogSeeder {
    fn run<'a>(
        &'a self,
        context: &'a mut SeederContext<'_>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let label = context.parameters().get("label").cloned()
                .unwrap_or_else(|| "Standard".into());
            let row = Record::from([
                ("code".into(), "standard".into()),
                ("label".into(), label),
            ]);
            context.connection().table("plans")
                .upsert(&[row], &["code"], Some(&["label"]))
                .await?;
            Ok(())
        })
    }
}
```

在 `database/seeders/database_seeder.rs` 中按登记名称调用它。

```rust
use openrust::database::{
    DatabaseFuture, DatabaseResult, query::Record,
    seeder::{Seeder, SeederContext, SeederEntry},
};

pub(super) const ENTRY: SeederEntry = SeederEntry::new("DatabaseSeeder", &DatabaseSeeder);

pub struct DatabaseSeeder;

impl Seeder for DatabaseSeeder {
    fn run<'a>(
        &'a self,
        context: &'a mut SeederContext<'_>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(context.call_once_with(
            &["CatalogSeeder"],
            true,
            Record::from([("label".into(), "Standard plan".into())]),
        ))
    }
}
```

## 编译期播种函数 {#compiled-seeders}

默认应用运行 `database/seeders/mod.rs` 中的 `database()`，它通过 `db:seed` 选定的连接调用类型化 `UserFactory`。指定 `DatabaseSeeder` 类名也会执行同一套播种逻辑。

在无参数、无泛型的安全异步函数上添加 `#[seeder]`。函数所在的 crate 需要通过 `ApplicationBuilder::discover_services` 装配，项目骨架已接入应用 crate。用 `#[seeder(default)]` 标记一个默认函数，也可以用位置参数或 `--class` 指定已注册的函数名。

```rust
use openrust::{database::seeder, support::{ProviderResult, facades::Db}};

#[seeder]
async fn roles() -> ProviderResult {
    Db::connection(None)?
        .statement("INSERT INTO roles (name) VALUES (?)", &["viewer".into()])
        .await?;
    Ok(())
}

#[seeder(default)]
async fn initial_data() -> ProviderResult {
    roles().await
}
```

先迁移播种所需的表。Artisan 在选中连接的事务内执行编译期播种函数。在所选连接上使用支持事务的预处理语句。同一次命令调用的子播种函数只执行一次，失败会回滚。属性参数添加 `without_events` 可以静默该函数及其嵌套调用的模型事件。

Artisan 在每个编译期函数结束时显示名称和耗时，事务提交后显示完成。用 `migrate --seeder=initial_data` 在迁移后运行具名播种器。名称无效时，Artisan 会列出已注册的名称，并在执行迁移或删除表前拒绝命令。

### 配置函数发现 {#compiled-seeder-discovery}

`with_compiled_seeders` 在 Provider 注册后读取最终配置。可用它发现其他已链接 crate 的播种函数，或按配置选择 crate。重复调用 `Seeders::discover` 只登记一次。多次声明构建器回调会合并发现的范围。现有 `with_seeders` 继续接收类注册清单。

播种函数同名、登记多个默认函数或与类条目同名时，框架返回 `openrust::foundation::StartupError::Seeders`。通过 `discover_services` 发现的冲突在 `try_create()` 时检查，通过 `with_compiled_seeders` 发现的冲突在 `boot()` 读取最终配置后检查。

```rust
use openrust::foundation::configuration::ApplicationBuilder;

fn discover_fixtures(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_compiled_seeders(|seeders, config| {
        if config.get("app.env").is_some_and(|env| env == "testing") {
            seeders.discover(env!("CARGO_CRATE_NAME"));
        }
    })
}
```

## 运行 Seeder

未注册默认编译期播种函数时，`db:seed` 运行 `DatabaseSeeder` 类。用 `--class` 或位置参数指定类。用 `Admin/CatalogSeeder` 生成的 Seeder 可通过 `--class='Admin\CatalogSeeder'` 执行。用 `--database` 选择连接。Seeder 内通过 `Db` 门面访问时默认使用所选连接，其他任务各自保留自己的连接选择。

```sh
./artisan db:seed
./artisan db:seed --class=CatalogSeeder
./artisan migrate:fresh --seed --seeder=CatalogSeeder
```

也可以在 `migrate --seed` 或 `migrate:refresh --seed` 后填充数据。用 `--seeder` 选择指定类。Seeder 失败会停止后续调用，并返回失败退出码。

### 在生产环境中强制运行 Seeder

生产环境会提示确认。部署流程已经确认数据变更时，使用 `--force`。

```sh
./artisan db:seed --force
```

## 使用模型工厂 {#using-model-factories}

模型绑定、状态、回调和关联工厂见 [Eloquent 工厂](../eloquent/factories.md#factory-model-binding)。

应用在 `database/factories` 提供默认 `UserFactory`。迁移空数据库后，`./artisan db:seed` 使用它创建已验证的示例账号 `test@example.com`，密码为 `password`。模型按应用配置哈希密码。默认 Seeder 使用当前选定的数据库，运行期间静默模型事件。对同一账号重复执行默认 Seeder 会收到邮箱重复错误。

将 Seeder 选中的连接传给 `create_on`，即可沿用 `db:seed --database=…` 的连接选择。可在 Seeder 的 `run` 中调用下面的函数。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::Factory},
    seeder::SeederContext,
};

async fn seed_flights<M: Model>(context: &SeederContext<'_>) -> DatabaseResult<()> {
    Factory::<M>::new(|| Attributes::from([("name".into(), "Flight".into())]))
        .sequence(|index| Attributes::from([("name".into(), format!("Flight {index}").into())]))
        .count(3)
        .create_on(context.connection())
        .await?;
    Ok(())
}
```

## 静默模型事件 {#muting-model-events}

在文件的 `ENTRY` 上调用 `without_model_events()`，可在执行期间静默 Eloquent 模型事件。它调用的子 Seeder 继承该范围。成功返回或报错后都会恢复模型事件。Seeder 进度输出与工厂回调照常执行。

```rust
use openrust::database::seeder::SeederEntry;

pub(super) const ENTRY: SeederEntry =
    SeederEntry::new("DatabaseSeeder", &DatabaseSeeder).without_model_events();
```
