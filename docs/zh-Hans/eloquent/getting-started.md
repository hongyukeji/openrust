# Eloquent 入门

## 生成模型类

运行 `./artisan make:model Flight` 生成 `app/models/flight.rs`。在 `app/models/mod.rs` 声明 `mod flight;`，并在 `app/mod.rs` 导出 `models` 模块后重新构建。使用 `--force` 可覆盖生成的文件。Rust 模型在 `ModelMetadata` 中声明数据表，每个实例持有一个 `ModelState`。

```rust
use openrust::database::eloquent::{Model, ModelMetadata, ModelState};

pub struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("flights")
            .fillable(&["name", "active"])
            .soft_deletes("deleted_at");
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}
```

`get_fillable()` 和 `get_guarded()` 返回模型声明的批量赋值名单。`Model::is_unguarded()` 查询当前绕过保护的作用域；`Model::unguarded(future)` 在完成、失败或取消时恢复保护，不影响其他任务。`get_deleted_at_column()` 返回配置的软删除列 `Option<&str>`，未启用软删除时为 `None`。

## 模型约定

默认主键为自增的 `id`，并维护 `created_at` 和 `updated_at`。在 `ModelMetadata` 中通过 `primary_key`、`incrementing`、`timestamps` 或 `connection` 配置模型。使用 `fillable` 声明可批量赋值的字段。

### UUID 与 ULID 主键 {#uuid-and-ulid-keys}

使用 `UniqueId::Uuid` 生成 UUIDv7，或使用 `UniqueId::Ulid` 生成小写 ULID。默认生成主键，并将其作为非自增字符串。使用 `unique_ids` 指定生成列。插入时，Eloquent 在 `Saving` 之后、`Creating` 之前填充空值，保留已提供的非空值。复制时排除这些列，新记录插入时重新生成标识符。这些列的路由模型绑定遇到格式错误会返回 404。

```rust
use openrust::database::eloquent::{ModelMetadata, UniqueId};

static TICKET: ModelMetadata = ModelMetadata::new("tickets")
    .unique_id(UniqueId::Uuid)
    .unique_ids(&["id", "reference"]);
```

### 写入后刷新属性 {#refreshing-attributes-after-writes}

通过 `ModelMetadata::refreshes` 声明由数据库管理的列。插入或实际更新后，Eloquent 从写连接读取这些列，再调用 `Created` 或 `Updated` 监听器。显式事务在同一事务内回读。复制模型时排除这些列，由数据库为新行计算值。

```rust
use openrust::database::eloquent::ModelMetadata;

static ARTICLE: ModelMetadata = ModelMetadata::new("articles")
    .fillable(&["title"])
    .refreshes(&["title_length"]);
```

## 声明类型化模型字段 {#declared-model-fields}

用 `#[model]` 声明数据库列和关系字段的 Rust 类型。默认表名采用复数蛇形命名，可通过 `table` 指定。`#[column("...")]` 用于重命名列，`#[key]` 用于标注非常规主键。返回声明式模型的查询应选出所有声明列，缺列或类型不匹配会返回查询错误。

声明式模型默认按列名读取模型表或当前别名中的声明列。迁移新增未声明的列时，已预备的 PostgreSQL 模型查询仍返回相同结构。需要在模型属性中读取额外列时，请显式选择该列。

```rust
use openrust::database::DatabaseResult;
use openrust::model::{HasMany, model};

#[model]
struct Author {
    id: i64,
    #[has_many]
    posts: HasMany<Post>,
}

#[model]
struct Post {
    id: i64,
    author_id: i64,
    score: Option<i64>,
}

async fn author_scores(id: i64) -> DatabaseResult<(u64, i64)> {
    let author = Author::query()
        .with_count(Author::posts)
        .with_sum(Author::posts, Post::score)
        .find_or_fail(id)
        .await?;
    Ok((author.posts.count(), author.posts.sum(Post::score)))
}
```

将关系方法传给 `with` 或 `with_count`，从同名字段读取结果。关联可能尚未加载时，可先调用 `is_loaded` 或 `try_loaded`。读取聚合结果无需加载关联记录。已加载模型的普通字段可直接修改，再调用 `save()` 持久化。

## 查询模型

在 `#[model]` 声明的模型上，调用 `query()` 开始查询，调用 `all().await?` 将符合模型作用域的记录读入 `Vec`，也可以用 `find(id).await?` 查找一个主键，或用 `find_many(keys).await?` 查找多个主键。模型不存在时，`find_or_fail` 返回 `DatabaseError::ModelNotFound`。这些方法可直接通过模型调用。手写 `Model` 时，导入 `Model` trait 后使用 `Flight::query()?` 或 `Flight::query_on(connection)`。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model(table = "flights")]
pub struct ScheduledFlight {
    pub id: i64,
    pub active: bool,
}

pub async fn selected_flights(ids: &[i64]) -> DatabaseResult<Vec<ScheduledFlight>> {
    ScheduledFlight::find_many(ids).await
}

pub async fn first_active_flight() -> DatabaseResult<Option<ScheduledFlight>> {
    ScheduledFlight::first_where(ScheduledFlight::active.eq(true)).await
}
```

### 复用模型查询 {#reusing-a-model-query}

查询方法 `get`、`first`、`find`、`find_many` 和 `sole` 借用同一个构造器。每次查找应用各自的筛选条件，保留已配置的预加载。`get` 和 `find_many` 按查询顺序返回 `Vec<M>`。需要 [Eloquent 集合操作](./collections.md)或自定义集合键时，使用 `get_collection`。`sole` 要求恰好匹配一条记录。

`find` 和 `find_or_fail` 接受与 `Model::Key` 兼容的值或表达式，`find_many` 接受模型主键的迭代器或借用切片。`#[model]` 从主键字段生成键类型，手写 `Model` 时须声明 `type Key`。收到动态数据库 `Value` 时，使用 `find_value` 或 `find_value_or_fail`。用 `find_many_values` 查询数据库值切片，或用 `find_many_collection` 查询可转换为数据库值的迭代器。两个批量方法均保留模型的集合键。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub async fn find_within_window<M: Model<Key = i64>>(
    key: i64,
) -> DatabaseResult<(Vec<M>, Option<M>)> {
    let mut query = M::query()?;
    query.where_key([1, 2, 3]);
    let found = query.find(key).await?;
    let selected = [1_i64, 3];
    let models = query.find_many(selected.as_slice()).await?;
    Ok((models, found))
}
```

### 选择模型连接 {#model-query-connection}

`get`、`first`、`find`、`find_many` 和 `sole` 在调用时解析连接。需要用临时默认连接时，在传给 `Db::using_connection` 的 future 内调用读取方法。模型配置了连接名称时，从当前应用解析该名称。已加载的模型使用原连接执行写入，未单独配置连接的关联模型也沿用该连接。

```rust
use openrust::database::{DatabaseResult, Db, eloquent::Model};

pub async fn reporting_count<M: Model>() -> DatabaseResult<u64> {
    let query = M::query()?;
    Db::using_connection("reporting", query.count("*")).await
}
```

### 比较声明式模型列 {#comparing-declared-model-columns}

`eq`、`ne`、`lt`、`le`、`gt`、`ge` 和 `between` 接受值、兼容列或标量子查询。`is_in` 和 `is_not_in` 接受列表或单列查询。空列表在 `is_in` 中匹配零行，在 `is_not_in` 中匹配所有行。

对可空列使用 `eq(None)` 匹配 NULL，使用 `ne(None)` 匹配有值的行。需要把 NULL 作为一个独立值比较时，使用 `is_distinct_from`。对它取反可让两个 NULL 比较为相等。

```rust
use openrust::{
    database::{DatabaseResult, Db},
    model::model,
};

#[model]
pub struct InventoryItem {
    pub id: i64,
    pub quantity: i64,
    pub capacity: i64,
    pub warehouse_id: Option<i64>,
}

pub async fn available_items() -> DatabaseResult<Vec<InventoryItem>> {
    let enabled_warehouses = Db::table("warehouses")?
        .select(["id"])
        .r#where("enabled", "=", true);

    InventoryItem::query()
        .filter(InventoryItem::quantity.between(1, InventoryItem::capacity))
        .filter(InventoryItem::warehouse_id.is_in(enabled_warehouses))
        .get()
        .await
}
```

### 比较模型身份 {#comparing-model-identity}

使用 `item.is(&other)` 或 `item.is_not(&other)` 判断同一种声明式模型的两个实例是否指向同一条记录。比较采用当前主键和连接名，其他列可有不同值。反序列化后的实例使用当前默认连接，模型明确指定的连接优先。需要比较不同模型类型时，调用 `Model::is(&item, &other)`。

### 选择模型列或聚合表达式 {#selecting-declared-model-columns}

使用 `select_column` 将模型查询投影为单列查询，用于比较或成员判断。查询保留筛选条件并应用模型作用域。可以直接选择声明列，也可以用 `count`、`count_distinct`、`sum`、`avg`、`min` 或 `max` 构造投影。需要带表限定的列表达式时使用 `expr`。

```rust
pub async fn above_average_stock() -> DatabaseResult<Vec<InventoryItem>> {
    let average = InventoryItem::query()
        .select_column(InventoryItem::quantity.avg())?;

    InventoryItem::query()
        .filter(InventoryItem::quantity.gt(average))
        .get()
        .await
}

pub async fn items_with_room() -> DatabaseResult<Vec<InventoryItem>> {
    let ids = InventoryItem::query()
        .filter(InventoryItem::quantity.lt(InventoryItem::capacity))
        .select_column(InventoryItem::id)?;

    InventoryItem::query()
        .filter(InventoryItem::id.is_in(ids))
        .get()
        .await
}
```

### 统计模型查询的分组数 {#counting-model-groups}

用声明列作为分组依据，在 `having` 中传入聚合条件。声明式模型查询的 `count()` 统计返回的行或分组。统计指定列的非空值时使用 `count_column`。

```rust
pub async fn busy_warehouse_count() -> DatabaseResult<u64> {
    InventoryItem::query()
        .group_by([InventoryItem::warehouse_id])
        .having(InventoryItem::id.count().ge(2))
        .count()
        .await
}
```

### 合并模型查询并读取类型化列 {#combining-model-queries}

用 `Db::union` 合并同一模型的查询并去重，用 `Db::union_all` 保留重复行。各分支保留自己的筛选、排序和限制。合并后追加的子句作用于合并结果。

将声明列传给 `pluck`，结果会按列的 Rust 类型逐条解码。将列传给 `value` 会读取第一条匹配记录。对可空列，`Some(None)` 表示匹配行的列值为 SQL NULL，`None` 表示没有匹配行。需要沿用模型访问器和转换来读取数据库值时，使用 `pluck_values` 或 `value_column`。

```rust
pub async fn warehouse_ids_for_review() -> DatabaseResult<Vec<Option<i64>>> {
    let selected = Db::union([
        InventoryItem::query().filter(InventoryItem::quantity.lt(5)),
        InventoryItem::query().filter(InventoryItem::warehouse_id.is_null()),
    ])?
    .order_by(InventoryItem::id.asc())
    .limit(10);

    selected.pluck(InventoryItem::warehouse_id).await
}
```

### 查询模型的 JSON 字段 {#querying-json-model-fields}

为模型的 JSON 字段声明类型化 `Column`。用 `path` 读取嵌套键（`notifications->email`）或数组位置（`languages[0]`）。用 `json_contains` 判断是否包含指定内容，用 `json_length` 构造可用于筛选、投影或排序的表达式。这些方法会加上模型表名。

示例的 `Account` 存有支持 `#[derive(serde::Serialize, serde::Deserialize, openrust::database::Json)]` 的偏好结构体和可空的角色数组。用 `Column::new` 将 `Account::PREFERENCES` 声明为 `Column<Account, Preferences>`，将 `Account::ROLES` 声明为 `Column<Account, Option<Vec<String>>>`。

具名字段的结构体也可以组合 `#[openrust::input]` 与 `#[derive(serde::Serialize, openrust::database::Json)]`。输入宏提供反序列化，并逐字段执行声明的规则，包括嵌套字段。数据库按该结构体的 Serde 序列化结果存储。

在类型化 `query!` 中，用 `database::Json(number)` 绑定 `validation::InputNumber`，也可以把它作为派生 `database::Json` 的结构体字段。绑定时使用数字原文写入 JSON。读入 `database::Json<InputNumber>` 或派生结构体时，使用数据库返回的数字文本。SQLite 文本列保留原文，原生 JSON 列遵循各自数据库的数字表示，MySQL JSON 可能会舍入小数。

```rust
use openrust::database::{eloquent::Model, query::Conditions};

fn dark_email_subscribers() -> Conditions {
    Account::PREFERENCES.path("theme").eq("dark")
        & Account::PREFERENCES.path("notifications->email").eq(true)
        & Account::PREFERENCES.path("languages[0]").eq("en")
        & Account::ROLES.json_contains(["editor", "reviewer"])
        & Account::ROLES.json_length().gt(1)
}

let count = Account::query()?.filter(dark_email_subscribers()).count("*").await?;
```

SQLite 支持检查单个标量或一组标量是否包含在 JSON 字段中。PostgreSQL 和 MySQL 也支持匹配部分 JSON 对象。`json_has_key` 检查键或数组元素是否存在，键值为 JSON null 时也视为存在。比较路径值时使用实际的 JSON 值类型。

### 查看模型声明 {#inspecting-a-model}

运行 `./artisan model:show User` 或 `./artisan model:show Admin/User --json`，查看 `app/models` 下已编译模型的列、转换、具名关系、全局作用域、具名作用域和持久化设置。命令读取 `#[model]` 或 `model_fields!` 模型块登记的声明，无需加载数据行或重新生成源码。要核对当前数据库结构，请使用 `db:table`。

### 模型字段引用（扩展） {#model-field-references}

声明式模型由 `#[model]` 生成类型化列引用。模型属性中的 `fillable` 和 `casts` 为使用原始属性的调用方配置批量赋值和属性转换。类型化列在模型声明中维护。

从已有数据库表自动生成模型字段引用，不需要逐个声明字段。先执行应用迁移，再选择新建或刷新模型：

```sh
./artisan make:model User --fields
# 已有模型只刷新字段，保留模型业务代码
./artisan model:fields User
# 自定义表、连接和嵌套模型目录
./artisan model:fields Admin/User --table=accounts --database=pgsql
```

生成字段使用宏内部元信息 `#[generated(command = "artisan model:fields User")]`，由现有 `model_fields!` 宏消费；它不是编译器属性，也不会执行其中的命令。生成器通过 Rust 语法定位整个宏、校验模型归属并刷新该项，保留外部业务代码。不再生成 begin/end 注释或大段说明块；旧标记和旧块注释布局会在刷新时升级。

新模型仍需按 `make:model` 提示在父 `mod.rs` 中声明模块。重新构建后，`model:fields` 从空模型的 `get_table()` 和 `resolve_connection_name()` 读取表名与连接，无需反复传参。单模型的 `--table`、`--database` 可覆盖本次读取。刷新会将标准 `metadata()` 静态初始化中的表名字面量替换为 `User::TABLE`，其余模型配置保持原文；显式 `--table` 会更新生成的表名常量，重新构建后标准模型使用该表。自定义 `get_table()`、动态表达式和非标准初始化不会被重写。创建时 `--table` 与 `--database` 会同时保存到新模型元数据，后者须搭配 `--fields`；已发布的自定义模型模板使用 `{{connection}}` 占位符接收连接配置。

新模型生成后尚未重新构建时，刷新会复用生成区内已保存的 `TABLE`。首次刷新尚未登记的旧模型时，优先读取标准 `metadata()` 初始化中的表名字面量，否则按模型名转下划线并取复数推断；连接使用应用默认值，自定义连接及动态表名需显式指定。随后重新构建，后续同步便可读取模型配置。修改模型表名、连接或模块声明后，应先重新构建命令程序；源码表名字面量与已编译模型不一致时，命令拒绝隐式同步，需重新构建或显式指定 `--table`。自定义动态配置仍以已编译模型为准。

只删除生成的说明时，只要字段宏完整保留，再运行 `./artisan model:fields User` 即可恢复。删除整个宏会同时移除模型正在引用的常量；`./artisan` 通过 `cargo run` 先编译应用，因此会在命令执行前失败。若保留了本项目已编译的应用，可直接执行它恢复生成区（例如保留的二进制名为 `main` 时使用 `./main artisan model:fields User`），然后重新构建。设置 `APP_BASE_PATH` 指向源码项目目录。旧产物中的模型配置须与当前目标一致，必要时显式指定 `--table`、`--database`；没有可用产物时，先从版本控制恢复声明。脚本不会在编译失败后静默改用旧程序。

```sh
# 明确选择多个模型
./artisan model:fields User Admin/User
# 同步全部已编译且启用自动字段同步的应用模型
./artisan model:fields --all
# CI 检查：结果相同返回 0，过期返回 1，不修改模型源码
./artisan model:fields --all --check
```

`--all` 只包含 `app/models/` 约定目录中已编译并携带自动生成区域的模型，不扫描全部数据库表，也不自动发现任意 trait 实现或包模型。首次接入、旧生成区域升级或新增模型后，先逐个刷新、声明模块并构建。批量同步使用各模型自己的配置，不接受共用的表或连接覆盖。命令先预检全部模型，再逐个原子替换；预检失败不写入模型，写入阶段的磁盘错误可能留下部分已完成结果，修复后可重复执行。`--check` 不创建源码锁或源码临时文件；缺表、无效连接、损坏的生成分区也返回非零并说明错误，应用启动自身的日志或缓存仍沿用原行为。

生成后即可使用 IDE 补全：

```rust
let mut query = User::query()?;
query.r#where(User::NAME, "=", "张三");
let users = query.order_by_column(User::ID, "asc").get().await?;
```

数据库当前列结构是生成集合的来源，`fillable` 和 `casts` 仍各自控制批量赋值与属性转换。命令将自动生成字段区放在模型文件的导入之后、类型定义之前，使用宏内部生成元信息和简洁声明 `openrust::model_fields! { User { TABLE = "users"; NAME = "name"; } }`。刷新时自动将旧标记区域迁移到新布局，保留模型业务代码；旧区域混入普通业务项、附加宏属性或其他模型声明时拒绝覆盖；将生成源码一起纳入版本管理，普通构建、请求和部署无需连接数据库。不要手改生成区域；迁移新增、删除或重命名列后，重新运行同步命令、修复受影响引用并构建。没有同步时，编译器不会自动感知外部数据库变更。无需该能力的动态模型和字符串查询保持原用法；普通 `make:model` 不访问数据库，也不生成表名和字段常量。

生成顺序固定为表名 `TABLE` 在前，其后保留数据库实际列顺序，不按名称排序，也不单独提前主键。`User::TABLE` 可传给已有查询入口，模型元数据通过 `ModelMetadata::new(User::TABLE)` 复用表名；表别名仍由现有查询接口处理。`TABLE` 保存模型配置中的逻辑表名（可含 schema），连接前缀继续由现有机制应用，不会重复写入常量。

列名转换为大写下划线常量，保留实际数据库列名，例如 `display-name` → `DISPLAY_NAME`、`1st` → `COLUMN_1ST`。`TABLE` 保留给表名，数据库的 `table` 列生成 `COLUMN_TABLE`；它与真实 `column_table` 列重名时预检失败。转换后重名、非 ASCII 列名或无法形成标识时，命令失败并保留原文件；缺表、缺连接或生成分区损坏也不会覆盖模型。特殊列可继续用字符串，或使用高级 `model_fields!` 宏做显式映射。由旧手写声明迁移时先移除重复声明；自动生成不会替你删除手写常量。生成区外已有手写 `TABLE` 时也会拒绝写入，请先消除重复定义。

常量实际类型是 `&'static str`。不存在或同步后已删除的常量引用会编译失败；**不检查查询模型归属、查询值类型或构建时的数据库结构**。NULL、数值、日期、JSON、自定义 cast 和表达式沿用现有规则，没有新增值类型保证。

列名不自动附带表名。选择字段使用 `select([User::NAME])`；更新使用 `[(User::NAME.into(), value)].into()` 作为属性映射；关系键直接传常量。联表或表别名可用 `format!("u.{}", User::NAME)`，再传给已有查询接口。列名仍由语法器作为标识符处理，值继续参数绑定；不要把常量拼入 `where_raw` 等原始 SQL。动态字段和原始表达式保持原入口。数据库访问与生成逻辑位于框架模块，模型仅保存映射声明和自身行为；跨模型的业务流程仍由应用服务组织。

数据库列注释会生成为 Rust 文档注释 `///`（需要转义控制字符时使用 `#[doc = "…"]`），IDE 悬停即可查看字段描述。MySQL、PostgreSQL 通过现有结构接口提供列注释；SQLite 不保存原生列注释。缺失或空白注释时不生成描述。修改列注释后也需刷新，`--check` 会检测这类变化。描述直接取自数据库，不根据字段名猜测，也不在生成时翻译。

`TABLE` 上方直接显示数据库表注释，不添加前缀；没有注释或注释为空白时使用当前语言的默认说明，例如“表名”。表注释变更后也需同步，`--check` 会检测这类变化。

`where` 是 Rust 关键字，因此方法调用写作 `r#where`。原始标识符保留现有方法名；`query.where(...)` 会在 Rust 解析阶段报错。

重复声明、无效生成元信息、模型归属错误或旧区域有歧义时，拒绝修改源码。业务方法请放在生成宏之外。

`DB_PREFIX` 由配置的连接应用。例如 `DB_PREFIX=tenant_` 时，`User::TABLE` 仍为 `"users"`，结构读取和查询实际使用 `tenant_users`；不要再把前缀写入常量。

Artisan 提示和 `TABLE` 的默认说明通过统一译器和 `lang/<locale>/console.json` 读取；`model_fields.table` 控制无表注释时的说明。生成元信息键与命令语法不随语言变化；数据库描述保持原文。

### 刷新模型 {#refreshing-models}

对使用 `#[model]` 声明的模型，`fresh()` 按当前主键从写连接读取独立实例，保留查询作用域。找不到匹配记录时返回 `None`。`refresh()` 从写连接读回记录和已加载的声明式关系后替换当前实例，并返回 `()`。记录缺失时返回 `ModelNotFound`。普通查询可用 `use_write_connection()` 让模型和预加载关系一起从写连接读取。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model(table = "release_notes")]
pub struct ReloadableNote {
    pub id: i64,
    pub title: String,
}

pub async fn read_latest_note(note: ReloadableNote) -> DatabaseResult<Option<ReloadableNote>> {
    let read = note.fresh();
    drop(note);
    read.await
}

pub async fn refresh_declared_note(note: &mut ReloadableNote) -> DatabaseResult<()> {
    note.refresh().await
}
```

`Model` trait 提供从写连接按原主键回读的入口，也能读取被全局作用域排除的记录。用 `Model::fresh` 获取独立实例，或用 `Model::refresh` 获取更新后的可变引用。`fresh_with_paths(&["posts.comments"])` 会预加载已登记路径。这些 trait 入口支持已登记关系及中间表 Pivot 投影。对未保存的模型，两个 trait 方法分别返回 `None` 和原模型的可变引用。关系重载失败时，当前属性采用刚读到的值，原始快照保留此前的值。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub async fn reload<M: Model>(model: &mut M) -> DatabaseResult<Option<M>> {
    let copy = model.fresh().await?;
    model.refresh().await?;
    Ok(copy)
}
```

用 `refresh_for_update(&mut transaction)` 在事务内刷新模型。MySQL 行锁由调用方的事务持有，提交或回滚时释放。事务须从模型所属连接开启。同连接的已加载关系及其读取事件可以看到事务内尚未提交的改动。跨连接关系使用各自的连接。自定义关系可实现 `match_results_in_transaction` 参与事务内加载。SQLite 在事务内读取，遵循 SQLite 的事务锁规则。

```rust
use openrust::database::{DatabaseResult, Transaction, eloquent::Model};

pub async fn reload_locked<M: Model>(
    model: &mut M,
    transaction: &mut Transaction,
) -> DatabaseResult<()> {
    model.refresh_for_update(transaction).await?;
    Ok(())
}
```

#### 加载声明式模型实例的关系 {#declared-instance-relations}

用 `load` 将关系读入实例，用 `load_missing` 补载尚未加载的关系及子路径。`load_count`、`load_exists`、`load_sum`、`load_avg`、`load_min` 和 `load_max` 用于填充聚合结果。用 `without_relations()` 复制模型字段和连接，副本的关系与聚合结果为空。

```rust
use openrust::{database::DatabaseResult, model::{HasMany, model}};

#[model]
pub struct LibraryAuthor {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub books: HasMany<LibraryBook>,
}

#[model]
pub struct LibraryBook {
    pub id: i64,
    pub author_id: i64,
    pub pages: i64,
}

pub async fn author_summary(author: &mut LibraryAuthor) -> DatabaseResult<(LibraryAuthor, i64)> {
    author.load_missing(LibraryAuthor::books).await?;
    author.load_sum(LibraryAuthor::books, LibraryBook::pages).await?;
    Ok((author.without_relations(), author.books.sum(LibraryBook::pages)))
}
```

### 在显式事务中读取模型 {#explicit-transactions}

需要将水合模型纳入已有写事务时，使用 `get_in_transaction(&mut transaction)`。它保留 Scope、属性转换、retrieved 事件和预加载；连接不匹配时在查询前拒绝，不会悄悄改用另一条池连接。`lock_for_update()` 使用数据库行锁。SQLite 的读改写操作须先取得写锁，不能依赖被忽略的 `SELECT FOR UPDATE`。

```rust
let connection = Db::connection(None)?;
let mut transaction = connection.begin_transaction().await?;
let users = User::query_on(&connection)
    .lock_for_update()
    .get_in_transaction(&mut transaction)
    .await?;
transaction.commit().await?;
```


### 游标 {#cursors}

调用 `cursor()` 可在轮询时逐行水合模型。模型作用域、属性转换与 `Retrieved` 事件仍然生效。模型游标在创建时捕获连接和作用域。显式预加载会使游标返回错误，需要预加载关系时请使用分批查询。读取期间游标占用一个数据库连接。如果读取事件监听器还要查询，需要另一个可用连接。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};
use openrust::stream::TryStreamExt as _;

pub async fn first_model<M: Model>() -> DatabaseResult<Option<M>> {
    let mut models = M::query()?.cursor();
    models.try_next().await
}
```

### 分批读取结果 {#chunking-results}

Eloquent 查询的 `chunk_with(count, callback)` 将每页作为模型集合交给异步回调。没有指定排序时按主键排序。回调执行前，每批都会触发模型读取事件、预加载关系并调用模型集合工厂。参见[查询构建器的分批规则](../database/queries.md#chunking-results)。

Eloquent 也支持 `chunk_by_id` 和 `chunk_by_id_desc`。传入 `None` 时以模型主键分批。后续查询的边界值取自 SQL 投影，请保留分批列或其投影别名。每批仍会执行 Eloquent 的读取事件及预加载。

Eloquent 的 `each` 将模型及其当前批次中的 `ArrayKey` 传给回调，保留自定义集合键。`each_by_id` 将批次偏移加到整数集合键上。集合键无法表示为有符号整数时返回错误。

Eloquent 的惰性方法在返回模型前按批水合并预加载。每批在消费模型前释放数据库连接。`chunk_map` 限制每次读取的输入模型数量，返回的集合包含全部映射结果。

## 插入和更新模型

`create` 按批量赋值规则保存新模型。`set_attribute` 设置单个属性，`save` 用原主键写入已变更的属性。写入成功后同步模型快照。构造器的 `update` 和 `delete` 返回受影响行数。

### 创建和更新声明式模型 {#declared-model-writes}

用 `#[model]` 声明的模型提供带字段设置方法的 `create()` 和实例 `update()` 构建器。等待构建器时才执行写入。创建会返回数据库中的模型，包括生成的主键和数据库默认值。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model]
pub struct ReleaseNote {
    pub id: i64,
    pub title: String,
    pub summary: Option<String>,
    #[default]
    pub status: String,
}

pub async fn revise() -> DatabaseResult<ReleaseNote> {
    let mut note = ReleaseNote::create().title("Initial draft").await?;
    note.update().title("Revised draft").await?;
    Ok(note)
}
```

为必填字段提供值。用 `#[default]` 标记由数据库提供默认值的列，用 `Option<T>` 表示可空列。也可以用 `fill(input)` 传入实现了 `Fill` 的类型化输入，或用 `create!` 按结构体语法赋值。字段设置方法会覆盖前一次 `fill` 给该字段的值。调用 `quietly()` 可抑制本次写入的模型事件。

更新会沿用模型的连接。更新钩子或数据库拒绝写入时，实例保留更新前的值。约束冲突解决后，可以用同一实例重试。连接中断后，重试前先从写库确认记录。非事务更新写入成功后，即使 `Updated` 监听器报错，实例也保留已写入的值。

需要传入属性映射时，可以调用 `<ReleaseNote as Model>::create(attributes)` 或 `Model::update(&mut note, attributes)`。

#### 创建钩子 {#model-creation-hooks}

通过 `#[model(hooks)]` 和 `Hooks::creating` 在插入前检查或修改待写列。`Draft::get` 借用类型化值，`Draft::set` 可以补齐必填列。草稿包含显式输入、关联创建解析出的外键，以及类型化相等条件提供的默认值。普通 SQL 条件也可以提供插入默认值，`Draft::get` 只读取类型化输入。自动主键和时间戳在钩子之后生成。

```rust
use openrust::{
    database::{DatabaseError, DatabaseResult, eloquent::{Attributes, factories::Factory}},
    model::{Draft, Hooks, create, model},
};

#[model(hooks)]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub slug: String,
}

impl Hooks for Article {
    async fn creating(draft: &mut Draft<Self>) -> DatabaseResult<()> {
        let title = draft.get(Self::title)
            .ok_or(DatabaseError::InvalidQuery("文章标题不能为空"))?;
        let slug = title.trim().to_lowercase().replace(' ', "-");
        draft.set(Self::slug, slug);
        Ok(())
    }
}

pub async fn publish_article(title: &str) -> DatabaseResult<Article> {
    create!(Article { title }).quietly().await
}

pub async fn publish_article_from_factory() -> DatabaseResult<Article> {
    Factory::<Article>::new(|| Attributes::from([("title".into(), "工厂文章".into())]))
        .create()
        .await
}
```

`Factory::create()` 和 `Factory::count(n).create()` 都会为每个模型执行创建钩子。计数工厂在一个事务中创建整批模型。钩子或 `after_creating` 回调返回错误时，整批写入回滚。`Factory::make()` 和 `Factory::insert()` 跳过模型创建钩子。

返回错误会阻止插入。静默创建仍运行钩子，并抑制模型事件。`insert` 和 `upsert` 直接写入记录，跳过实例钩子。

#### 查找、更新或创建模型 {#declared-find-or-create}

调用 `first_or_create(condition, values)` 返回首条匹配记录，缺失时创建模型。`update_or_create` 会把输入值写入已有的匹配记录。创建时，用 `&` 相连的模型列等值和空值条件提供初始值，显式输入优先。 这两种操作都需要查询条件。在模型查询构建器上，查找属性为空时可以使用已有筛选条件。

```rust
use openrust::model::FoundOrCreated;

pub async fn locate_note(title: &str) -> DatabaseResult<ReleaseNote> {
    ReleaseNote::first_or_create(ReleaseNote::title.eq(title), ReleaseNote::create()).await
}

pub async fn write_note(
    title: &str,
    summary: &str,
) -> DatabaseResult<FoundOrCreated<ReleaseNote>> {
    ReleaseNote::update_or_create(
        ReleaseNote::title.eq(title),
        ReleaseNote::create().summary(summary),
    )
    .found_or_created()
    .await
}
```

等待前调用 `.found_or_created()`，可区分 `Created(model)` 和 `Found(model)`。为标识单条记录的键添加唯一索引。并发请求先插入时，操作会用同一条件从写连接回查。冲突涉及其他记录时，返回原数据库错误。`update_or_create` 同时创建关联记录时，遇到唯一键冲突也返回数据库错误。更新已有模型时，传入已有的所属模型或其键，新关联记录可单独写入。

#### 用字段设置方法批量更新匹配行 {#declared-model-mass-update}

在声明式模型的查询上调用 `update()` 开始批量更新。用字段设置方法赋值，等待构建器即可取得受影响的行数。原查询可以继续使用。排序、页大小、偏移和联结共同决定要更新的模型主键。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model]
pub struct ScoredNote {
    pub id: i64,
    pub status: String,
    pub score: i64,
}

pub async fn publish(note_id: i64) -> DatabaseResult<u64> {
    ScoredNote::query()
        .filter(ScoredNote::id.eq(note_id))
        .update()
        .status("published")
        .increment(ScoredNote::score, 2)
        .await
}
```

增减由数据库计算。同一字段同时有赋值与增减时，从赋值结果开始计算，多次增减按声明顺序执行。空更新返回 `0`，也不会发出 SQL。批量更新跳过模型水合和模型事件。

手写模型的 `Model::query()` 仍可使用属性映射更新。已有集成接收 `Builder<'static, ScoredNote>` 时，调用 `ScoredNote::query().into_builder()` 可传入当前查询及其约束。

#### 使用 `update!` 更新模型 {#declared-model-update-macro}

`update!` 接受声明式模型实例、声明式模型的查询，或从模型实例取得的关系。使用 `字段: 值` 赋值，同名局部变量可以简写为字段名，使用 `None` 清空可空字段。将 `..输入` 放在末尾可先应用 `Fill` 输入，再由显式字段覆盖同名值。输入和字段表达式先求值，宏随后才借用模型实例。

```rust
use openrust::{database::DatabaseResult, model::{model, update}};

#[model]
pub struct Vote {
    pub id: i64,
    pub score: i64,
    pub note: Option<String>,
}

pub async fn revise(vote: &mut Vote) -> DatabaseResult<()> {
    update!(vote { score += 2, note: None }).await
}

pub async fn clear(vote_id: i64) -> DatabaseResult<u64> {
    update!(Vote::query().filter(Vote::id.eq(vote_id)) { note: None }).await
}
```

`+=` 和 `-=` 会对数据库中每条匹配记录执行增减。实例也会对内存中的字段值执行增减，并触发模型的保存和更新事件。如果数据库中的原值与实例不同，可调用 `refresh()` 读取实际保存的结果。算术更新事务回滚时，实例保留更新前的值。查询和关系更新返回受影响的行数并跳过模型事件。多对多关系更新关联模型的记录。更新中间表请使用[中间表记录接口](./relationships.md#typed-join-rows)。

#### 更新钩子 {#model-update-hooks}

在声明式模型上使用 `#[model(hooks)]` 并实现 `Hooks::updating`，可以在更新写入前检查变更。`Changes::old` 和 `Changes::new` 借用字段的类型化值。使用 `has` 判断列是否改变，或通过 `columns` 和 `iter` 按模型声明顺序读取变更。

```rust
use openrust::{
    database::{DatabaseError, DatabaseResult},
    model::{Changes, Hooks, model, update},
};

#[model(hooks)]
pub struct CappedVote {
    pub id: i64,
    pub score: i64,
}

impl Hooks for CappedVote {
    async fn updating(&mut self, changes: &Changes<Self>) -> DatabaseResult<()> {
        if changes.has(Self::score) {
            let score = *changes.new(Self::score);
            if score < 0 {
                return Err(DatabaseError::InvalidQuery("分数不能为负"));
            }
            self.score = score.min(100);
        }
        Ok(())
    }
}

pub async fn add_vote(vote: &mut CappedVote, amount: i64) -> DatabaseResult<()> {
    update!(vote { score += amount }).quietly().await
}
```

钩子可以修改最终写入的字段，也可以恢复所有变更，此时不执行 `UPDATE`。返回错误会阻止写入，实例保留更新前的值。`quietly()` 抑制模型事件，更新钩子仍会执行。查询批量更新和 `update_values` 跳过钩子。

#### 类型化更新事件 {#model-updated-event}

实例更新写入变更时会发出 `Updated<M>`。同步监听器收到保存后的模型和 `Changes` 快照。更新时间戳发生变化时也会出现在快照中。使用 `Updated::<M>::event_name()` 注册监听器。

```rust
use std::sync::Arc;

use openrust::{
    contracts::events::{Event, Listener},
    events::{Delivery, EventResult, ListenerRegistry, QueuedListenerOptions},
    model::{Updated, model},
};

#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
}

pub fn register_updates(
    registry: &mut ListenerRegistry,
    audit: Arc<dyn Listener>,
    worker: Arc<dyn Listener>,
) -> EventResult<()> {
    let name = Updated::<Article>::event_name();
    registry.listen(name, audit, Delivery::Sync)?;
    registry.listen_queued::<Updated<Article>>(
        name,
        worker,
        QueuedListenerOptions {
            listener_id: "articles.refresh_index".into(),
            connection: None,
            queue: Some("search".into()),
            delay: None,
            after_commit: None,
            fail_when_missing_models: false,
        },
    )
}

pub fn titles(event: &dyn Event) -> Option<(&str, &str)> {
    let event = event.downcast_ref::<Updated<Article>>()?;
    event.changes.has(Article::title).then(|| {
        (
            event.changes.old(Article::title).as_str(),
            event.changes.new(Article::title).as_str(),
        )
    })
}
```

队列监听器收到 Worker 执行时从数据库重新读取的模型。载荷保存模型标识和变更列名，监听器可按需加载关系。Worker 可以通过 `changes` 调用 `has`、`columns` 和 `is_empty`，需要读取新旧值时使用同步监听器。队列更新监听器默认在事务提交后派发。静默更新和直接写入跳过此事件。

#### 实例更新的写入范围 {#model-update-write-scope}

声明式实例更新会比较应用本次输入和更新钩子前后的模型，只写入这次调用改变的字段。其他字段先前的改动仍留在内存中并保持为脏字段。可调用 `Model::save` 保存这些改动。

```rust
use openrust::{database::DatabaseResult, model::{Model, model}};

#[model]
pub struct ArticleDraft {
    pub id: i64,
    pub title: String,
    pub note: String,
}

pub async fn publish_title(article: &mut ArticleDraft, note: &str) -> DatabaseResult<()> {
    article.note = note.into();
    article.update().title("Published title").await
}

pub async fn save_remaining_edits(article: &mut ArticleDraft) -> DatabaseResult<bool> {
    Model::save(article).await
}
```

实例更新使用套用本次输入前的模型主键定位记录。`Updated<M>::changes` 包含本次更新改变的字段，以及本次生成的时间戳。

#### 在同一事务中创建多个模型 {#declared-model-create-many}

将非空的声明式模型字面量数组传给 `create!`，可以按输入顺序创建多个模型。每条记录应用模型的字段设置规则和保存事件。结果包含保存后的模型、生成的主键和数据库默认值。任一条记录创建失败时，事务会回滚整个批次。

```rust
use openrust::{database::DatabaseResult, model::{create, model}};

#[model]
pub struct Reading {
    pub id: i64,
    pub device: String,
    pub value: i64,
}

pub async fn create_readings() -> DatabaseResult<Vec<Reading>> {
    let value = 12;
    create!([
        Reading { device: "east", value },
        Reading { device: "west", value: 9 },
    ]).await
}
```

同一个数组接受一种模型类型。单条和数组形式都可以在 `.await` 前调用 `quietly()` 来抑制模型事件。单条形式还可以调用生成的字段设置方法。当组合器需要 `Future` 时，对构建器调用 `IntoFuture::into_future`。

#### 通过查询或关系创建模型 {#declared-model-create-through}

`create!` 可以接受查询，或模型的 `HasMany`、`HasOne` 关系方法。传入查询或关系变量时用括号包起来，例如 `create!((query) { ... })`。关系从父模型取得外键，优先于字段或 `Fill` 输入中提供的值。查询提供写入连接。使用 `with_attributes` 可以指定默认属性，输入可以覆盖这些默认值。

```rust
use openrust::{database::DatabaseResult, model::{HasMany, create, model}};

#[model]
pub struct Author {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub articles: HasMany<Article>,
}

#[model]
pub struct Article {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
}

pub async fn draft(author: &Author) -> DatabaseResult<Article> {
    create!(author.articles() { title: "First draft" }).await
}

pub async fn publish(author_id: i64) -> DatabaseResult<Vec<Article>> {
    Article::query().create_many([create!(Article { author_id, title: "Release notes" })]).await
}
```

声明式模型的查询方法 `create_many` 接受 `Fill` 输入或创建构建器。数组形式的 `create!` 也可以为不同父模型创建同一种关联模型。整批写入共用一个事务，目标连接不一致时整批失败并回滚。

#### 创建模型及其所属模型 {#declared-model-create-owner}

在 `create!` 中为 `BelongsTo` 字段提供嵌套模型字面量，框架会先创建所属模型。返回的子模型包含外键，并已加载所属模型。整个所属链和子模型共用一个事务，任一步失败都会回滚新写入的记录。传入已有模型的引用可以复用其主键。

也可在关系字段中传入 `Factory<Writer>`，让所属模型按工厂状态生成并执行回调。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::factories::Factory},
    model::{BelongsTo, create, model},
};

#[model]
pub struct Writer {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Draft {
    pub id: i64,
    pub title: String,
    pub writer_id: i64,
    #[belongs_to]
    pub writer: BelongsTo<Writer>,
}

pub async fn publish() -> DatabaseResult<Draft> {
    create!(Draft {
        title: "First draft",
        writer: Writer { name: "Morgan" },
    }).await
}

pub async fn draft_for(writer: &Writer) -> DatabaseResult<Draft> {
    Draft::create().title("Second draft").writer(writer).await
}

pub async fn draft_with_factory(writer: Factory<Writer>) -> DatabaseResult<Draft> {
    create!(Draft { title: "Factory draft", writer }).await
}
```

后续设置同一个外键会覆盖所属关系赋值，并跳过原先待执行的所属模型创建。将普通结构体字面量作为标量字段值时，用括号将它括起来。

#### 创建模型及其子记录 {#declared-model-create-child}

为 `HasOne` 字段传入一个嵌套模型字面量，为 `HasMany` 字段传入字面量列表。框架先插入父模型，再用父键填充子记录的外键。返回的父模型按输入顺序加载新建子记录，子记录匹配的 `BelongsTo` 字段也已加载父模型。即使使用 `create!` 批量创建父模型，所有写入也共用一个事务。

```rust
use openrust::{database::DatabaseResult, model::{BelongsTo, HasMany, HasOne, create, model}};

#[model]
pub struct Writer {
    pub id: i64,
    pub name: String,
    #[has_one]
    pub profile: HasOne<Profile>,
    #[has_many]
    pub drafts: HasMany<Draft>,
}

#[model]
pub struct Profile {
    pub id: i64,
    pub writer_id: i64,
    pub bio: String,
}

#[model]
pub struct Draft {
    pub id: i64,
    pub writer_id: i64,
    pub title: String,
    #[belongs_to]
    pub writer: BelongsTo<Writer>,
}

pub async fn register_writer() -> DatabaseResult<Writer> {
    create!(Writer {
        name: "Morgan",
        profile: Profile { bio: "Editor" },
        drafts: [Draft { title: "First draft" }, Draft { title: "Second draft" }],
    }).await
}

pub async fn register_with_builder() -> DatabaseResult<Writer> {
    Writer::create()
        .name("Morgan")
        .profile(Profile::create().bio("Editor"))
        .drafts([Draft::create().title("First draft")])
        .await
}
```

#### 创建并关联多对多模型 {#declared-model-create-pivot}

将 `BelongsToMany` 关系作为 `create!` 的目标，可以在同一事务中创建关联模型并写入中间表。使用[类型化中间表行](./relationships.md#typed-join-rows)时，可以通过 `joined!` 提供关系的默认列值，也可以为单次创建提供列值。

也可以直接给多对多字段传入嵌套字面量列表。父模型、关联模型和中间表行在同一事务中写入。普通关系按输入顺序持有新建的关联模型。创建完成后加载类型化关系，即可读取中间表行及数据库默认值。显式传入空列表时，返回的模型已加载空集合。 对于嵌套创建时省略的必填中间表列，请设置数据库默认值并在中间表行上用 `#[default]` 标记该字段。

```rust
use openrust::{database::DatabaseResult, model::{BelongsToMany, create, join_row, joined, model}};

#[model]
pub struct Article {
    pub id: i64,
    #[belongs_to_many(table = "article_labels", foreign_join_key = "article_id", related_join_key = "tag_id")]
    pub labels: BelongsToMany<Tag>,
    #[belongs_to_many(foreign_join_key = "article_id", related_join_key = "tag_id")]
    pub tags: BelongsToMany<Tag, ArticleTag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[join_row(table = "article_tag")]
pub struct ArticleTag {
    pub tag_id: i64,
    #[default]
    pub weight: i64,
}

pub async fn article_with_tags() -> DatabaseResult<Article> {
    create!(Article {
        labels: [Tag { name: "News" }, Tag { name: "Releases" }],
        tags: [Tag { name: "Rust" }],
    }).await
}

pub async fn tag(article: &Article) -> DatabaseResult<Tag> {
    let tags = article.tags().with_create_values(joined!(ArticleTag { weight: 1 }))?;
    create!((tags) { name: "Rust" }).await
}

pub async fn featured_tag(article: &Article) -> DatabaseResult<Tag> {
    article.tags().create_with(joined!(ArticleTag { weight: 10 })).name("Featured").await
}
```

类型化关系的 `create_many` 接受 `Fill` 输入或创建构建器。每个新模型及其中间表行都在同一批次事务中写入。任一插入或关联操作失败时，两张表的写入都会回滚。

#### 插入和更新类型化记录 {#declared-model-rows}

用 `row!` 为声明式模型准备一条记录或一个记录数组。字段支持同名变量简写和可空字段的 `None`，最后可以用 `..输入` 展开 `Fill` 结构体。也可以把 `Fill` 输入直接交给 `insert` 或 `upsert`。

```rust
use openrust::{database::DatabaseResult, model::{model, row}};

#[model]
pub struct Reading {
    pub id: i64,
    pub device: String,
    pub value: i64,
}

pub async fn save_readings() -> DatabaseResult<(u64, u64)> {
    let inserted = Reading::insert(row!([
        Reading { device: "east", value: 12 },
        Reading { device: "west", value: 9 },
    ])).await?;

    let affected = Reading::upsert(
        [row!(Reading { device: "east", value: 15 })],
        [Reading::device],
        (Reading::value,),
    ).await?;

    Ok((inserted, affected))
}
```

为冲突列声明唯一索引。MySQL 会匹配任一唯一索引上的冲突，发生变更的冲突行计为两行。更新列可以用同类型的列数组，也可以用最多六列的异类型元组。模型定义了 `updated_at` 时，`upsert` 也会更新冲突行的时间戳。

两种方法均返回受影响的行数，跳过逐个模型的保存和事件。空批次无需执行查询。连续且设置相同列的记录共用一条语句。一个批次需要多条语句时，它们在同一事务内执行，后续失败会回滚较早的写入。插入时省略的列使用数据库默认值。

### 更新模型值与 JSON 路径 {#updating-model-values}

并发编辑时，给表增加非空整数版本列，例如初始值为 `0` 的 `lock_version`。在声明式模型上调用 `post.update_if_version("lock_version", expected, values! { title: "新标题" }).await?`。当前主键和预期版本同时匹配时，数据库在一条语句中更新并递增版本，然后回读实例。返回 `false` 表示未命中，实例保留原状，请重新查询并处理冲突。所有写入方须遵守同一版本规则。该入口与 `update_values` 一样跳过模型钩子，赋值只接受简单列名，不能指定主键或版本列。回读出错不代表写入已回滚。

使用 `update_values` 和 `values!` 让数据库计算赋值或更新 JSON 路径。查询的 `scalar_subquery()` 可作为单值表达式参与赋值。用箭头分隔嵌套对象的键，用 `[n]` 指定数组元素。SQLite、MySQL 和 PostgreSQL 支持这些 JSON 路径赋值。

```rust
use openrust::{database::{DatabaseResult, Value, query::col, values}, model::model};

#[model]
pub struct Document {
    pub id: i64,
    pub preferences: openrust::config::Value,
    pub score: i64,
}

pub async fn update_document(document: &mut Document) -> DatabaseResult<()> {
    document.update_values(values! {
        "preferences->theme": "dark",
        "preferences->settings->alerts": true,
        "preferences->settings->note": Value::Null,
        "preferences->languages[1]": "de",
        score: (col("score") * 2) + 3,
    }).await
}
```

声明式模型的 `update_values` 按当前主键写入，再调用 `refresh()`。直接写入跳过模型更新的生命周期钩子和事件。回读失败时会返回读取错误，内存中的实例保留此前状态。在调用方事务之外，已成功的写入会保留。需要按原主键更新并在回读失败时回滚写入时，可调用 `Model::update_values(&mut document, values)`。加密明文仍通过模型的类型化字段赋值保存。

#### 更新查询选中的行 {#updating-selected-model-rows}

查询更新返回受影响的行数。联结、筛选、排序和分页决定要更新的模型主键。未显式赋值时，框架会补上模型的 `updated_at`。空赋值集合不执行 UPDATE。

```rust
use openrust::database::{query::col, values};
use openrust::model::Model;

let affected = Document::query()?
    .join("write_tags", "write_documents.id", "=", "write_tags.document_id")
    .filter(col("write_tags.label").eq("selected"))
    .order_by_column("write_documents.id", "asc")
    .offset(1)
    .limit(1)
    .update_values(values! { score: col("score") + 7 })
    .await?;
```

### 更新计数器 {#updating-counters}

使用 `increment`、`decrement`、`increment_each` 或 `decrement_each` 原子更新数值属性。多列方法接收列名与步长的映射，返回受影响的行数。已持久化的模型会触发 `Updating` 和 `Updated`，并回读写入的属性。未持久化的实例将操作应用于带作用域的查询。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model}};

pub async fn record_visit<M: Model>(model: &mut M) -> DatabaseResult<u64> {
    model.increment_each(
        Attributes::from([("visits".into(), 1.into()), ("views".into(), 2.into())]),
        Attributes::new(),
    ).await
}
```

实例更新时使用带 `Quietly` 后缀的方法可抑制模型事件。Eloquent Builder 提供同名的四个运算方法，按查询作用域批量更新。批量更新会写入模型的更新时间，调用方可以显式提供时间戳。批量更新不会派发逐模型事件。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model}};

pub async fn count_visit_quietly<M: Model>(model: &mut M) -> DatabaseResult<u64> {
    model.increment_quietly("visits", 1_i64, Attributes::new()).await
}
```

在 Eloquent 查询上使用 `fill_and_insert(rows)`，批量插入前会应用模型默认值、查询预设属性、修改器和转换。构造器补齐缺失的唯一标识和时间戳，保留显式时间戳，并绕过批量赋值保护和模型持久化事件。`fill_and_insert_or_ignore(rows)` 使用驱动的忽略插入语义，`fill_and_insert_get_id(row)` 返回单条记录由数据库生成的 ID。`fill_for_insert(rows)` 仅返回准备好的属性。

模型查询的 `upsert_values(rows, keys, updates)` 接收 `db::IntoRows`，更新项可以是列名列表或 `db::Values`。同一批次使用同一时刻补齐缺失的时间戳。冲突时默认复制传入的更新时间，显式更新赋值优先。原 `Vec<Attributes>` 配合可选更新列的调用改用 `upsert`。

## 删除模型

将主键传给声明式模型的 `destroy` 方法会加载匹配实例，逐条执行删除，并返回实际影响的行数。缺失记录和观察者取消的删除计为零。钩子或数据库错误会停止本次批量操作，已删除的记录由调用方的外层事务决定是否回滚。动态主键或手写模型可使用 `<Flight as Model>::destroy(keys)`。

```rust
pub async fn remove_selected_flights(ids: &[i64]) -> DatabaseResult<u64> {
    ScheduledFlight::destroy(ids).await
}
```

### 删除钩子 {#model-deletion-hooks}

`delete().await?` 消耗声明式实例并删除当前主键对应的记录。启用的 `Hooks::deleting` 在执行 SQL 前运行，返回错误可阻止删除。`delete_quietly()` 仍运行钩子，并抑制模型事件。需要按已持久化的主键删除并保留可变借用时，使用 `Model::delete(&mut instance)`。

```rust
use openrust::{database::{DatabaseError, DatabaseResult}, model::{Hooks, model}};

#[model(hooks)]
pub struct Reservation {
    pub id: i64,
    pub confirmed: bool,
}

impl Hooks for Reservation {
    async fn deleting(&self) -> DatabaseResult<()> {
        if self.confirmed {
            return Err(DatabaseError::InvalidQuery("已确认的预订无法删除"));
        }
        Ok(())
    }
}

pub async fn quietly_remove_reservation(reservation: Reservation) -> DatabaseResult<()> {
    reservation.delete_quietly().await
}
```

使用 `soft_deletes("deleted_at")` 启用软删除。模型查询默认排除软删除记录，可用 `with_trashed` 或 `only_trashed` 查询它们，用 `restore` 清除删除时间，用 `force_delete` 永久删除。

声明式模型使用 `#[model(soft_deletes = "deleted_at")]` 并声明 `deleted_at: Option<openrust::time::Timestamp>`。选项指定主键以外的可空列，迁移中需创建对应列。启用搜索同步时，软删除会移除索引记录，恢复时会重新检查索引条件。

## 清理模型 {#pruning-models}

在记录所属的服务中实现 `openrust::database::eloquent::ModelPruner`，并在服务提供者用 `app.make::<ModelPruners>().await?.register("app::models::Archive", "app/models/archive.rs", &ArchivePruner)?` 注册。用 `count` 统计符合条件的记录，实现 `prune_batch` 以指定上限做分批删除并返回实际删除数量。

运行 `./artisan model:prune --pretend` 预演注册在 `app/models` 下的模型。可用 `--model=<name>` 精确选择，也可用 `--path=<directory>` 和 `--except=<name>` 按源目录和名称筛选。实际清理会派发 `ModelPruningStarting`、带累计计数的 `ModelsPruned` 和 `ModelPruningFinished`。

需要逐条清理时，在模型上实现 `Prunable`，并调用 `ModelPruners::register_prunable::<Archive>(name, source_file)` 注册。用 `prunable()` 提供候选查询，可选的 `pruning()` 钩子在每条模型删除前运行。支持软删除的模型会包含已软删除的记录，并永久删除符合条件的记录。钩子报错会阻止该条删除。应用报告单条错误后，扫描继续处理后续主键。可直接调用 `Archive::prune_all(app, chunk)`，也可以对已加载的一条模型调用 `prune()`。逐实例进度统计未报错的调用，也包含模型观察者取消删除的记录。

需要在数据库中批量删除时，实现 `MassPrunable`，并通过 `ModelPruners::register_mass_prunable::<Archive>(name, source_file)` 注册。查询设置的正数上限优先于 `--chunk`，进度按实际删除条数累计。批量清理跳过模型实例化和逐条回调。支持软删除的模型走永久删除路径，使用显式查询条件。需要的范围限制应直接写在 `prunable()` 的查询中，预演仍应用全局作用域。可直接调用 `<Archive as MassPrunable>::prune_all(app, chunk)`。

## 复制模型 {#replicating-models}

将声明式模型的 `source.replicate()` 传给 `create!` 或 `ModelName::create().fill(...)`。复制当前列值时省略主键、时间戳和已加载的关系。`create!` 中的显式字段或 `fill` 之后的设置器会覆盖复制值。向 `except` 传入模型列的数组或元组可省略这些列，由数据库填入默认值或 NULL。数据库连接由创建操作决定。必填的字符串主键需要提供新值，整数以及类型化 UUID、ULID 主键按正常规则生成。

```rust
use openrust::{database::DatabaseResult, model::{create, model}};

#[model]
pub struct ProjectNote {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
}

pub async fn copy_project_note(source: &ProjectNote) -> DatabaseResult<ProjectNote> {
    create!(ProjectNote { title: "Copy", ..source.replicate().except([ProjectNote::subtitle]) }).await
}
```

需要创建保留源连接和已加载关系的未保存副本时，调用 `Model::replicate`。该方法会触发 `Replicating` 生命周期事件。使用 `Model::replicate_quietly` 跳过该事件，调用 `save` 插入副本。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

async fn copy_without_secret<M: Model>(source: &M) -> DatabaseResult<M> {
    source.replicate(&["secret"]).await
}
```

### 严格属性策略

在应用启动时通过 `Flight::should_be_strict(&app, true)?` 为模型开启严格策略，也可分别调用 `prevent_lazy_loading(&app, enabled)`、`prevent_silently_discarding_attributes(&app, enabled)`、`prevent_accessing_missing_attributes(&app, enabled)`。默认关闭，配置属于当前应用和模型类型；脱离应用的模型需要通过 `new_instance_on` 关联应用连接，或在当前应用上下文中使用策略。

严格批量赋值遇到被丢弃字段时返回 `DatabaseError::MassAssignment`，此前已赋值的字段保留在实例上。`force_fill`、`force_fill_async` 和 `unguarded` 继续绕过保护。可覆盖 `handle_discarded_attribute_violation_using` 处理被丢弃字段，返回成功表示允许丢弃。

使用 `get_attribute_value` 读取需要检查的属性。开启防护后，已检索模型缺少属性时返回 `DatabaseError::MissingAttribute`；显式读取到的 SQL NULL、访问器、未保存模型和刚创建模型仍按其正常行为处理。可覆盖 `handle_missing_attribute_violation_using` 为未知属性提供值；原生或枚举转换器在处理钩子成功后继续按空值转换。`get_attribute` 和 `get_raw_original` 保留底层 `Option` 读取。懒加载策略在水合多模型结果时保存到实例，由隐式关系读取检查；切换默认值影响后续水合，模型显式覆盖的 `prevents_lazy_loading` 仍然生效。

### 临时禁用关联时间戳更新

`Owner::without_touching(work).await` 在 Future 执行期间抑制该模型类型作为关联目标的时间戳更新。导入 `std::any::TypeId` 后，可用 `Owner::without_touching_on(&[TypeId::of::<Owner>(), TypeId::of::<Team>()], work).await` 指定多个类型。`is_ignoring_touch()` 查询是否禁用关联时间戳更新；没有更新时间戳的模型也返回 true。保存子模型仍写入其自身属性并派发模型事件，关联 Saved 事件和后续关联遍历保持正常行为。嵌套作用域在成功、错误、恐慌或取消后恢复此前设置，不影响其他任务。

## 查询作用域

实现 `Scope<Model>` 可复用查询约束。用 `with_scope` 应用它，或在模型的 `global_scopes` 注册全局作用域。使用 `without_global_scope` 移除指定作用域。以下示例使用上面的 `Flight` 模型，数据表需包含已声明字段和时间戳。

`with_global_scope(name, scope)` 为当前查询注册或替换作用域，接收 `Scope<M>` 实现或返回 `DatabaseResult<()>` 的 `Send + Sync + 'static` 闭包。作用域的 `extend` 钩子在注册时执行，`apply` 在应用作用域时执行。`without_global_scopes()` 移除当前已注册的作用域，之后重新注册的仍会生效；`without_global_scopes_except(&["tenant"])` 仅保留指定名称。`removed_scopes()` 保留移除调用的顺序和重复名称。注册表属于当前查询，不会改变其他查询或模型类型。

软删除使用同一注册表。移除其他作用域时需要保留软删除过滤，可导入 `eloquent::SoftDeletingScope` 并将 `std::any::type_name::<SoftDeletingScope>()` 加入保留名单。`only_trashed()` 或 `without_trashed()` 显式添加的条件不会因移除全部已注册作用域而消失。

`apply_scopes()` 消费模型查询构造器并返回已应用作用域的构造器，重复调用会再次应用当前注册项。`get_query()` 消费模型查询构造器并返回当前底层查询，不自动应用尚未执行的作用域；需要这些约束时调用 `apply_scopes()?.get_query()`。`set_query(query)?` 替换底层查询及其旧条件，保留模型作用域与预加载配置。`get_eager_loads()` 借用类型化的 `EagerLoads<M>`，可用 `names()` 读取关系名称；`set_eager_loads(loads)` 替换配置，也可设置为空。覆盖 `Model::new_eloquent_builder(query)` 可定制框架传入的类型化构造器。`Builder::from_query(base)?` 从既有底层查询创建模型构造器，并解析用于水合模型的连接。工厂返回框架的类型化 Builder，额外业务方法使用 Rust trait 或包装类型扩展，不使用运行期类名。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Attributes, Builder, Scope},
};

struct Active;

impl Scope<Flight> for Active {
    fn apply(&self, query: &mut Builder<'_, Flight>) -> DatabaseResult<()> {
        query.r#where("active", "=", true);
        Ok(())
    }
}

pub async fn save_flight(connection: &Connection) -> DatabaseResult<()> {
    let mut flight = Flight::query_on(connection)
        .create(Attributes::from([
            ("name".into(), "Flight 42".into()),
            ("active".into(), true.into()),
        ]))
        .await?;
    flight.set_attribute("name", "Flight 42A");
    flight.save().await?;

    let mut flights = Flight::query_on(connection);
    flights.with_scope(&Active)?;
    assert_eq!(flights.get().await?.len(), 1);

    flight.delete().await?;
    assert!(flight.trashed());
    flight.restore().await?;
    Ok(())
}
```

## 在事务中写入模型 {#model-transactions}

将同一可变事务传给 `save_in_transaction`、`update_in_transaction`、`delete_in_transaction`、`force_delete_in_transaction` 或 `restore_in_transaction`。由调用方提交或回滚。已有来源连接的模型必须使用该连接的事务。监听器的 SQL 若要加入同一事务，应实现 `ModelEventListener::handle_in_transaction` 并通过收到的事务执行。现有基于连接的回调继续接收池化连接。回滚撤销数据库写入。已反映本次写入的模型实例应丢弃或重新查询。

```rust
use openrust::database::{Connection, DatabaseResult, eloquent::Model};

async fn save_in_transaction<M: Model>(
    connection: &Connection,
    model: &mut M,
) -> DatabaseResult<bool> {
    let mut transaction = connection.begin_transaction().await?;
    match model.save_in_transaction(&mut transaction).await {
        Ok(true) => {
            transaction.commit().await?;
            Ok(true)
        }
        Ok(false) => {
            transaction.roll_back(None).await?;
            Ok(false)
        }
        Err(error) => {
            transaction.roll_back(None).await?;
            Err(error)
        }
    }
}
```

## 模型事件 {#model-events}

应用启动时用 `Model::register_model_event` 注册类型化监听器。监听器可以在写入前修改模型，也可返回 `ModelEventResponse::Cancel` 取消写入。成功保存会触发 `Saved`，包括属性没有变化的情况。查询构造器的批量更新和删除不派发实例事件。使用 `save_quietly`、`delete_quietly`、`force_delete_quietly`、`restore_quietly` 或 `Model::without_events` 在当前异步调用链内抑制模型事件。写入后监听器的错误会返回给调用方，此时数据库写入已执行。

```rust
use openrust::{
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{
            Model,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
        },
    },
    foundation::Application,
};

struct RequireTitle;

impl<M: Model> ModelEventListener<M> for RequireTitle {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        model: &'a mut M,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            Ok(match model.get_attribute("title") {
                Some(openrust::database::Value::Text(title)) if !title.trim().is_empty() => {
                    ModelEventResponse::Continue
                }
                _ => ModelEventResponse::Cancel,
            })
        })
    }
}

fn register<M: Model>(app: &Application) -> DatabaseResult<()> {
    M::register_model_event(app, ModelEvent::Saving, RequireTitle)
}
```

### 映射模型事件 {#mapping-model-events}

实现 `dispatches_events`，根据模型当前的生命周期阶段构造事件，通过[应用派发器](../digging-deeper/events.md)注册相应监听器。写前监听器可返回 `ListenerResponse::Value(Box::new(false))` 取消写入。没有响应时回退到普通模型监听器及观察者，已处理的响应优先。事务写入会将当前事务传给派发器。提交后监听器收到生命周期事件触发时构造的自有载荷。

```rust
use std::sync::Arc;
use openrust::{
    contracts::events::Event,
    database::{Value, eloquent::{Model, ModelMetadata, ModelState, concerns::ModelEvent}},
    events::NamedEvent,
};

struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("flights").fillable(&["name"]);
        &META
    }

    fn from_state(state: ModelState) -> Self { Self(state) }
    fn state(&self) -> &ModelState { &self.0 }
    fn state_mut(&mut self) -> &mut ModelState { &mut self.0 }
    fn dispatches_events(&self, event: ModelEvent) -> Option<Arc<dyn Event>> {
        let (ModelEvent::Saved, Some(Value::Text(name))) = (event, self.get_attribute("name")) else {
            return None;
        };
        Some(Arc::new(NamedEvent::new("flight.saved", name.clone())))
    }
}
```

### 观察者 {#observers}

运行 `./artisan make:observer FlightObserver --model=Flight`，在 `app/observers/flight_observer.rs` 生成五个写入后生命周期方法。声明模块，并在服务提供者启动时注册观察者。省略 `--model` 会生成普通结构体，使用 `--force` 可覆盖已有文件。通过 `./artisan stub:publish` 发布并自定义 `observer.rs.stub` 和 `observer.plain.rs.stub`。

用 `Observer<M>` 集中实现模型生命周期方法，在服务提供者启动时调用 `M::observe` 注册。通过 `EVENTS` 指定要注册的生命周期方法。方法接收模型及本次操作的数据库连接，写前方法可以返回 `ModelEventResponse::Cancel` 取消写入。注册表归当前应用所有。

```rust
use openrust::{
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{Model, Observer, concerns::{ModelEvent, ModelEventResponse}},
    },
    foundation::Application,
};

struct NormalizeTitle;

impl<M: Model> Observer<M> for NormalizeTitle {
    const EVENTS: &'static [ModelEvent] = &[ModelEvent::Saving];

    fn saving<'a>(
        &'a self,
        model: &'a mut M,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            if let Some(openrust::database::Value::Text(title)) = model.get_attribute("title") {
                let title = title.trim().to_owned();
                model.set_attribute("title", title);
            }
            Ok(ModelEventResponse::Continue)
        })
    }
}

fn register<M: Model>(app: &Application) -> DatabaseResult<()> {
    M::observe(app, NormalizeTitle)
}
```

#### 观察者与数据库事务 {#observers-and-database-transactions}

实现 `ShouldHandleEventsAfterCommit` 并通过 `Model::observe_after_commit` 注册。使用显式模型事务时，六个写前回调仍即时执行，可取消写入。其他回调等待最外层提交成功。事务或保存点回滚时丢弃相应回调。无事务时即时执行。Rust 要求模型可克隆，并在事件触发时保存模型状态。延后回调失败时，提交返回 `DatabaseError::AfterCommit`，数据库写入已经提交。

```rust
use openrust::{
    contracts::events::ShouldHandleEventsAfterCommit,
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{Model, Observer, concerns::{ModelEvent, ModelEventResponse}},
    },
    foundation::Application,
};

struct ArticleCommitted;

impl ShouldHandleEventsAfterCommit for ArticleCommitted {}

impl<M: Model> Observer<M> for ArticleCommitted {
    const EVENTS: &'static [ModelEvent] = &[ModelEvent::Created];

    fn created<'a>(
        &'a self,
        _model: &'a mut M,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            connection.insert("INSERT INTO article_audit (action) VALUES (?)", &["created".into()]).await?;
            Ok(ModelEventResponse::Continue)
        })
    }
}

fn register<M: Model + Clone>(app: &Application) -> DatabaseResult<()> {
    M::observe_after_commit(app, ArticleCommitted)
}
```

## 主键与单值查询 {#keys-and-single-values}

`where_key`、`where_key_not`、`or_where_key`、`or_where_key_not` 接收单值、`Vec` 或数组。整数主键列表使用整数条件，字符串主键列表使用绑定值；正向空列表不匹配任何行，反向空列表匹配全部行。主键列带模型表限定，OR 条件仍受全局作用域约束。字符串主键模型应覆盖 `get_key_type()` 返回 `ModelKeyType::String`，此时单值主键按字符串转换。传模型实例时，显式传入其 `get_key()` 的值。动态条件可以用 `eloquent::Key` 表示单值或列表。

```rust
let mut query = User::query()?;
query.where_key([1, 2, 3]).or_where_key_not(4);
let users = query.get().await?;
```

`value(column)` 返回首个模型的属性，无结果返回 `Value::Null`。`value_or_fail(column)` 在无结果时返回模型不存在错误。`sole()` 和 `sole_value(column)` 要求恰好一行：零行返回模型不存在错误，多行返回 `DatabaseError::MultipleModelsFound`。这些接口经过模型水合，保留访问器、类型转换、检索事件与全局作用域。已选列不会被覆盖；只选择 `id` 后查询其他属性，不会自动补查。实际行的字段为 SQL NULL 时，`value_or_fail` 仍返回 `Value::Null`。

## 保存与删除变体 {#write-variants}

`save_or_fail()` 在模型连接上开启事务。`update_or_fail(attributes)` 先填充已存在的模型，再在事务中保存；`delete_or_fail()` 在事务中删除已存在的模型。事件取消返回 `false`，SQL 或监听器错误回滚写入并向上传播；异步任务取消也经现有机制释放并回滚事务。数据库回滚不会恢复模型内存中的属性或存在标记，应丢弃或重新读取受影响实例。需要共用外层事务时，将同一个可变事务传给 `save_in_transaction`、`update_in_transaction` 或 `delete_in_transaction`；自定义事务保存逻辑也在这些类型化钩子中实现。

`update_quietly(attributes)` 先填充已存在的模型，再抑制实例事件保存。两个更新变体对不存在的模型在填充前返回 `false`；`delete_or_fail` 此时也不会开启事务。

`save_or_ignore(None)` 插入新模型并忽略唯一冲突，`Some(&["email"])` 指定冲突列。发生冲突返回 `false`，不标记模型已存在，也不触发 `Created` / `Saved`；插入成功会取得生成主键并发出正常创建事件。对已存在模型调用会报错。该方法复用驱动的插入忽略并返回能力：PostgreSQL、SQLite 支持；MySQL、SQL Server 对非空插入明确返回不支持错误。该方法不会自动开启事务，也不会吞掉监听器错误。关闭时间戳且没有属性的空模型可能返回 `true` 而不插入行。

`original` 只在保存后事件与关联触碰成功后，同步最终模型属性；保存后监听器失败时保留待保存变化，监听器成功修改的属性也纳入同步。
