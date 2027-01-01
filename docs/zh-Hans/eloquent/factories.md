# Eloquent 工厂

## 定义模型工厂

用 `Factory::new` 定义模型的默认属性。若希望通过 `Flight::factory()` 调用，在模型上实现 `HasFactory`。运行下方命令在 `database/factories` 生成文件，填写属性定义后重新构建。

应用入口及数据库连接选择见 [Seeder 中使用模型工厂](../database/seeding.md#using-model-factories)。

```sh
./artisan make:factory FlightFactory --model=Flight
```

### 类型化工厂定义 {#typed-factory-definition}

为 `#[model]` 声明的模型使用 `--typed` 生成具名工厂。

```sh
./artisan make:factory DeliveryFactory --model=Delivery --typed
```

Artisan 会写入 `database/factories/delivery_factory.rs`。在 `definition` 中填写模型必需字段后重新构建。发布模板后，可在 `stubs/factory.typed.rs.stub` 中定制生成内容。

将 `#[factory(Delivery)]` 用于单元结构体，生成 `Delivery::factory()`。定义接收应用的 Faker 并返回类型化创建输入。状态使用模型自己的字段设置器。构造创建或插入操作时会求值各行的定义和状态。

Faker 格式化器可能失败时，定义返回 `DatabaseResult<impl IntoCreate<Delivery>>`。定义失败的行跳过状态处理，等待操作时会收到该错误。失败批次不会留下记录。

在应用作用域内调用 `openrust::model::Faker::seed(42)`，可重置默认语言下模型工厂的随机序列。每个应用各自维护序列，独立的 `fake()` 生成器和工厂去重记录保留原有状态。未显式设种时，`#[openrust::test]` 根据测试名称生成种子。显式种子优先。

缺少应用上下文时，`Faker::seed` 会触发 panic。需要显式处理配置错误时使用 `Faker::seed_factory(42)?`。

用 `fake.number(1_u16..=3)` 生成数量，`fake.decimal(10..=500, 2)` 生成价格，`fake.float(1.0..=5.0)` 生成评分。定点小数需要指定上下界，最多支持 18 位小数。用 `fake.pick(&states)` 从非空切片中选取一项，`fake.alphanumeric(12)` 生成字母数字编码，`fake.postal_code()` 生成本地化邮编。

`fake.unique().number(1..=3)` 和 `fake.unique().word()` 直接返回值。生成失败或整数区间耗尽时会触发 panic。使用 `unique_with_reset(false)` 处理错误，使用 `unique_with_reset(true)` 清空共享历史。

`fake.unique_with_reset(false).number(1..=3)?` 在不同整数类型和重叠范围间共享去重记录。连续碰撞后会检查剩余值，范围耗尽时返回错误。`fake.unique_with_reset(false).alphanumeric(12)?` 重试时不会增加编码长度。`postal_code()` 和 `postcode()` 共享去重记录。

```rust
use openrust::{
    database::DatabaseResult,
    model::{Faker, IntoCreate, create, factory, model},
};

#[model]
pub struct Delivery {
    pub id: i64,
    pub label: String,
    pub priority: i64,
}

#[factory(Delivery)]
pub struct DeliveryFactory;

impl DeliveryFactory {
    fn definition(fake: &mut Faker) -> DatabaseResult<impl IntoCreate<Delivery>> {
        let label = fake.unique_with_reset(false).regexify("[A-Z]{3}[0-9]{6}")?;
        Ok(create!(Delivery { label, priority: 0_i64 }))
    }

    pub fn urgent(self) -> Self {
        self.state(|row, _| row.priority(10_i64))
    }
}

pub async fn create_deliveries() -> DatabaseResult<Vec<Delivery>> {
    Delivery::factory().urgent().count(2).create().await
}
```

用 `count(n).sequence` 按从零开始的位置设置各行。等待 `create()` 会运行钩子和回调。批量写入可使用 `insert()`，直接传入或复用已有的所属模型。在 `create!` 中将类型化工厂传作所属模型时，只有需要创建该所属模型才会运行其定义。

在同一应用中，工厂定义和状态为相同密码复用同一个 `PasswordHash`。工厂求值后传入的显式密码覆盖及普通模型写入各自进行哈希。

### 类型化工厂关系 {#typed-factory-relationships}

将所属或多态所属关系的方法与已有模型或所属工厂传给 `for_`。一次计数创建共享工厂生成的同一条所属记录。再次创建时，已有或回收模型可以满足关系，否则会重新求值所属工厂。

使用 `has` 在父模型的事务中创建子模型。一对一关系使用单个工厂，集合关系可使用单个或计数工厂。多对多关系也接收已有记录，以及带共享值或按位置计算中间表值的元组。每条子记录的异步创建后回调完成后才写入下一条。回调失败会回滚本次创建。

```rust
use openrust::{
    database::DatabaseResult,
    model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model},
};

#[model]
pub struct Dispatch {
    pub id: i64,
    pub reference: String,
    #[has_many]
    pub parcels: HasMany<Parcel>,
}

#[model]
pub struct Parcel {
    pub id: i64,
    pub label: String,
    pub dispatch_id: i64,
    #[belongs_to]
    pub dispatch: BelongsTo<Dispatch>,
}

#[factory(Dispatch)]
pub struct DispatchFactory;

impl DispatchFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Dispatch> {
        create!(Dispatch { reference: fake.uuid().to_string() })
    }
}

#[factory(Parcel)]
pub struct ParcelFactory;

impl ParcelFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Parcel> {
        create!(Parcel { label: fake.uuid().to_string() })
    }
}

pub async fn create_parcel_batch() -> DatabaseResult<Vec<Parcel>> {
    Parcel::factory()
        .count(3)
        .for_(Parcel::dispatch, Dispatch::factory())
        .create()
        .await
}

pub async fn create_dispatch_with_parcels() -> DatabaseResult<Dispatch> {
    Dispatch::factory()
        .has(Dispatch::parcels, Parcel::factory().count(3))
        .create()
        .await
}
```

### 模型与工厂绑定 {#factory-model-binding}

基于属性的工厂模板实现 `FactoryDefinition`，通过关联类型 `Model` 在编译期绑定模型。`build.rs` 为 `database/factories/` 和子目录中的 Rust 工厂文件生成模块声明。子目录对应嵌套模块，例如用 `Fleet/FlightFactory` 生成的工厂可通过 `crate::database::factories::fleet::flight_factory::FlightFactory` 访问。在模型上实现 `HasFactory`，把 `Flight::factory()` 委托给选定工厂。也可直接使用 `FlightFactory::factory()`。每次创建工厂时先运行 `configure`，调用处追加的状态可以覆盖其默认值。

```rust
use openrust::database::eloquent::{
    Attributes, Model, ModelMetadata, ModelState,
    factories::{Factory, FactoryDefinition, HasFactory},
};

struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("flights");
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

struct FlightFactory;

impl FactoryDefinition for FlightFactory {
    type Model = Flight;

    fn definition() -> Attributes {
        Attributes::from([("name".into(), "Flight".into())])
    }

    fn configure(factory: Factory<Flight>) -> Factory<Flight> {
        factory.set("name", "Scheduled flight")
    }
}

impl HasFactory for Flight {
    fn factory() -> Factory<Self> {
        FlightFactory::factory()
    }
}

fn factory_shortcuts() -> openrust::database::DatabaseResult<()> {
    let factory = FlightFactory::new(Attributes::from([("name".into(), "Initial".into())]));
    assert_eq!(factory.model_name(), std::any::type_name::<Flight>());
    assert!(!factory.new_model(Attributes::new())?.state().exists());
    let _batch = FlightFactory::times(2);
    Ok(())
}
```

用 `FlightFactory::new(attributes)` 或 `FlightFactory::new_with_state(callback)` 在 `configure` 之前登记初始状态。`FlightFactory::times(2)` 创建配置好的两条批次。单条和批量构建器的 `model_name()` 返回绑定的 Rust 类型名。`new_model(attributes)` 按模型的批量赋值规则构造未保存的模型，不执行工厂定义和状态。
用 `Factory::<Flight>::factory_for_model()` 取得模型通过 `HasFactory` 绑定的工厂。绑定以编译期模型类型为准。

生成 `Fleet/FlightFactory` 等嵌套工厂时，Artisan 会推断对应的 `app::models::fleet` 模型。用 `--model` 或 `-m` 可选择其他模型。编译前声明生成的模块，模型与工厂仍通过 `FactoryDefinition::Model` 和 `HasFactory` 显式绑定。

编译前声明生成的模块。生成的工厂需要导入模型模块时，应让模块在 crate 内可见，例如在相应模块文件中添加 `pub(crate) mod fleet;` 和 `pub(crate) mod flight;`。如果工厂模块只在 `database` 内可见，可以在生成的工厂文件中编写模型的 `HasFactory` 实现。

### 通过工厂创建声明式模型 {#factory-create-target}

对 `#[model]` 类型的工厂调用 `create()` 可取得模型的类型化创建构建器。也可以把工厂作为 `create!` 的目标。工厂定义和状态先提供默认值，再应用显式字段与关系赋值。显式指定所属模型时，会跳过工厂中尚未生成的默认所属模型。调用 `quietly()` 可抑制模型事件，模型钩子和工厂回调照常执行。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Attributes, factories::Factory}},
    model::{BelongsTo, create, model},
};

#[model]
pub struct Carrier {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct ScheduledFlight {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub carrier_id: i64,
    #[belongs_to]
    pub carrier: BelongsTo<Carrier>,
}

pub async fn schedule_directly(
    factory: Factory<ScheduledFlight>,
    carrier: &Carrier,
) -> DatabaseResult<ScheduledFlight> {
    factory.create().status("confirmed").carrier(carrier).await
}

pub async fn schedule_flight(carrier: &Carrier) -> DatabaseResult<ScheduledFlight> {
    let factory = Factory::<ScheduledFlight>::new(|| {
        Attributes::from([
            ("name".into(), "Scheduled flight".into()),
            ("status".into(), "draft".into()),
        ])
    });
    let owner = Factory::<Carrier>::new(|| {
        Attributes::from([("name".into(), "Default carrier".into())])
    });
    create!((factory) { name: "Morning service", carrier: owner })
        .status("confirmed")
        .recycle(carrier)
        .await
}
```

模型及其关联写入使用工厂选定的连接。模型写入、关联写入和工厂回调都在本次创建的事务内执行。

`create()` 取得工厂的所有权，用于创建一条记录。需要保留工厂以便复用时，使用 `create_one(attributes)` 或 `create_on(connection)`。手写 `Model` 可把 `openrust::database::eloquent::CreateBuilder<Self>` 声明为 `Create` 类型。

在应用作用域内调用 `create()`。调用时立即计算工厂定义和已登记的状态，包括 Faker 生成的值。以工厂为目标的 `create!` 宏也在构建操作时求值。等待构建器时解析关联、运行钩子和回调并执行写入。写入前仍可用链式字段设置覆盖生成值。

等待工厂创建构建器前调用 `.recycle(carrier)`，可复用已有承运方，即使承运方工厂是在 `create!` 中提供的。参数支持模型、模型引用、向量或切片。嵌套工厂共享复用池，按各自使用的连接选择模型。

### 工厂扩展 {#factory-extensions}

用扩展 trait 定义可复用的工厂方法，在构造工厂的位置导入该 trait。Rust 在编译期解析方法。这个示例先用 `scheduled()` 添加状态，再用 `count(2)` 设置数量，模型通过 `HasFactory` 选择工厂。对应的表需要 `status` 字段。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Model, factories::{Factory, HasFactory}},
};

trait FlightFactoryExt {
    fn scheduled(self) -> Self;
}

impl<M: Model> FlightFactoryExt for Factory<M> {
    fn scheduled(self) -> Self {
        self.set("status", "scheduled")
    }
}

async fn seed_scheduled<M: HasFactory>() -> DatabaseResult<()> {
    M::factory().scheduled().count(2).create().await?;
    Ok(())
}
```

### 本地化测试数据 {#localized-fake-data}

下文列出已支持的生成器。

下文涉及的上游格式以[上游 Faker 词库与生成器](https://github.com/FakerPHP/Faker/tree/v1.24.1)为准。

使用 `Factory::with_faker` 定义生成的模型属性。它读取所选连接所属应用的 `app.faker_locale`。使用 `fake(Some("fr-FR"))` 显式指定语言，或用 `fake(None)` 读取当前应用配置。Rust 生成器使用 fake-rs 的数据，提供 `name`、`safe_email`、`city` 和 `sentence`。未支持的语言使用英文数据。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

pub fn profile_factory<M: Model>() -> Factory<M> {
    Factory::with_faker(|faker| {
        Attributes::from([
            ("name".into(), faker.name().into()),
            ("email".into(), faker.safe_email().into()),
        ])
    })
}
```


在应用内，`fake()` 返回 `Arc<Faker>`，同一规范化语言的调用共享生成器。`unique_with_reset(false)` 的历史和时区覆盖会跨调用保留，`unique_with_reset(true)` 会清空共享历史。工厂使用由所选连接所属应用持有的独立生成器，同一应用内的批次和后续工厂调用共享其历史。生成器在构造批次时耗尽会在写入该批模型前返回错误。应用之外的 `fake()` 每次创建新生成器。用 `Faker::new` 可单独创建生成器。

用 `reseed(2026)` 重置某个生成器的随机序列。保持语言、formatter 调用顺序和参数一致，就可重放同一序列。日期 formatter 默认使用当前时间时，重放时应传入固定边界。并发任务需要各自稳定复现时，用 `Faker::new` 为每个任务创建独立生成器。

传入 `None` 可从新的熵源重新设种子。带种子的值使用 Rust 随机生成器。设置种子会保留去重历史，需要同时重置历史时，另行调用 `unique_with_reset(true)`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::Faker};

fn seeded_names() -> DatabaseResult<Vec<String>> {
    let faker = Faker::new("en-US")?;
    faker.reseed(2026);
    Ok((0..3).map(|_| faker.name()).collect())
}
```
内置生成方法还包括 `first_name`、`last_name`、`free_email`、`user_name`、`street_name`、`postcode`、`phone_number`、`company` 和 `word`。这些方法也可通过 `unique` 调用。样本取自 fake-rs 中相应语言的数据集。

用 `number_between(first, second)` 生成整数，包含两个端点，端点可以任意排序。`random_digit()` 返回 0 至 9，`random_digit_not_null()` 返回 1 至 9。`date_time_between(start, end)` 接收显式 UTC 日期时间，按整秒取样并包含两端，起始秒晚于结束秒时返回错误。四种方法都支持 `unique`。原生的 `past(1.month())`、`future(1.day())`、`past_date(1.month())` 和 `future_date(1.day())` 按应用 UTC 时钟取样。导入 `openrust::time::ToSpan` 构造区间。用 `between(start, end)` 按整秒取样时间戳，用 `date_between(start, end)` 按日取样日历日期，两种方法均包含端点。无效或倒序的原生区间会触发 panic。

`between`、`past` 和 `future` 返回的时间戳都在指定区间内。区间内没有整秒时返回区间起点，并保留小数秒。

`random_digit_not(except)` 排除指定数字。`random_number(digits, strict)` 的位数传入 `None` 时随机选择一至九位。严格模式生成确切位数，非严格模式也接受零位并返回零。显式位数超过九位或严格模式指定零位时返回错误。两种方法均支持 `unique`。

`random_float(decimals, min, max)` 先在区间取样，再按指定小数位舍入，中点远离零。传入 `None` 可随机选择零至九位精度或生成上界。上下界可逆序，舍入结果可能超出原区间。非有限边界返回错误。与 PHP 8.5 一样，正精度超过 308 或舍入后的数值溢出时保留取样值。精度小于 −308 时返回零。`unique` 将正零与负零视为同一个值。

用 `unix_time(max)` 在 Unix 纪元与指定端点之间取样整秒，或用 `date_time(max)` 返回 UTC 日期时间。传入 `None` 时使用当前时间。`date(format, max)` 和 `time(format, max)` 接收 Jiff 格式，默认分别为 `%Y-%m-%d` 和 `%H:%M:%S`，格式无效时返回错误。`iso8601(max)` 包含实际使用的时区偏移量。五种方法均支持 `unique`。

从框架复用 PHP DateTime 格式时，调用 `date_with_php_format(format, max)` 或 `time_with_php_format(format, max)`。两者都以实际使用的时区渲染。`Y-m-d` 使用 PHP 格式符，`%Y-%m-%d` 使用 Jiff 格式符。两个 PHP 入口分别与对应的 Jiff 方法共享 `unique` 历史。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn php_date_sample() -> DatabaseResult<String> {
    fake(None)?.date_with_php_format(r"Y-m-d\TH:i:sP", Some(jiff::Timestamp::UNIX_EPOCH))
}
```

用 `date_time_in_interval(date, interval)` 在 UTC 起点和该时间加上带符号的 Jiff `SignedDuration` 之间按整秒取样。负时长向过去取样。起点和时长传入 `None` 时，分别默认取 30 年前和向后五天。`date_time_this_century(max)`、`date_time_this_decade(max)` 和 `date_time_this_month(max)` 分别从当前时间往前 100 年、10 年和一个月开始。`date_time_this_year(max)` 从应用时区当年 1 月 1 日零点开始。其他日历回溯和 `date_time_in_interval` 的缺省起点也采用应用时区。两个区间参数都省略时，默认五天按本地日历计算。显式传入的 `SignedDuration` 表示实际经过的时长。这四个方法在 `max` 为 `None` 时以上述当前时间为终点，拒绝早于起点的终点，日历溢出按上游 Faker 规则归一化。五个方法均支持 `unique`。Rust 使用有类型的日期和时长。需要自定义日历区间时，可计算终点后调用 `date_time_between`。

用 `am_pm(max)`、`day_of_month(max)`、`day_of_week(max)`、`month(max)`、`month_name(max)` 和 `year(max)` 按实际使用的时区格式化随机日期的各个部分。数字月份补零，数字日期除 `cs-CZ` 外也补零。捷克语、土耳其语、简体中文、繁体中文和格鲁吉亚语使用对应的星期和月份名称。土耳其语和两种中文还会本地化 `am_pm`。`date_time_ad(max)` 从上游 Faker 的 64 位公元日期下界开始取样。这些方法在 `max` 为 `None` 时使用当前时间。`century()` 随机返回 I 至 XXI 的罗马数字。所有方法均支持 `unique`。

在 `cs-CZ` 中，`month_name_genitive(max)` 返回月份属格，`formatted_date()` 生成 `16. listopadu 2003` 这样的显示文本。日、月、年独立抽样，结果可能超出有效日期范围。两种方法均支持 `unique`，在其他地区调用时返回错误。 捷克日期的具名调用沿用地区日期字段。`format("formattedDate", &[])` 展开三个字段格式化器，也会调用应用注册的覆盖项。显式调用 `DateTimeExtension` 保留核心英语日期字段和日历周期默认值。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_date_sample() -> DatabaseResult<String> {
    fake(Some("cs-CZ"))?.unique_with_reset(false).formatted_date()
}
```

用 `timezone(country_code)` 随机获取 IANA 时区标识。传入 `None` 从完整列表取样，也可传入 `Some("TW")` 等国家或地区代码来限定范围。代码区分大小写，未知代码返回 `None`。框架内置与 `IANA 2025b` 同版的 IANA 数据。该方法支持 `unique`。返回的标识可用于将 UTC 日期转换到目标时区。

日期字符串优先使用 `set_default_timezone(Some(zone))` 为当前生成器指定的时区，其次读取应用或工厂连接所属应用的 `app.timezone`，缺省为 UTC。传入 `None` 可清除覆盖，`get_default_timezone()` 可查看覆盖值。`date_time_in_timezone(max, timezone)` 返回带时区的日期时间，传入 `Some(zone)` 可覆盖本次调用。日期时间方法仍返回 UTC 时刻。生成器的时区覆盖用于输出格式化，日历边界继续按应用时区计算。 通过 `format("setDefaultTimezone", &[zone])` 接收 IANA 时区文本，传入 null 清除覆盖。`format("getDefaultTimezone", &[])` 返回时区文本或 null。两者只操作当前生成器。具名日期时间结果使用 RFC 3339。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn named_date_samples() -> DatabaseResult<impl IntoIterator<Item = Value>> {
    let faker = Faker::new("cs-CZ")?;
    faker.format("setDefaultTimezone", &["Asia/Tokyo".into()])?;
    Ok([
        faker.format("monthNameGenitive", &[0_i64.into()])?,
        faker.format("formattedDate", &[])?,
        faker.format("dateTime", &[0_i64.into()])?,
    ])
}
```

需要让结果携带输出时区时，使用 `date_time_ad`、`date_time_between`、`date_time_in_interval` 和四个 `dateTimeThis…` 方法的 `InTimezone` 变体。两个日期表达式区间方法也有带时区的版本。显式时区只作用于返回值。相对表达式沿用应用时区，也可在表达式内指定时区。原方法返回 UTC。`unique` 按对应方法共享历史，并区分名称不同但 UTC 偏移相同的时区。夏令时回拨时，同一时区重复出现的本地时间按重复值处理。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn zoned_date_sample() -> DatabaseResult<String> {
    let epoch = jiff::Timestamp::UNIX_EPOCH;
    let tokyo = openrust::support::Date::timezone("Asia/Tokyo").expect("known IANA time zone");
    Ok(fake(None)?
        .date_time_between_in_timezone(epoch, epoch, Some(tokyo))?
        .strftime("%Y-%m-%dT%H:%M:%S%:z").to_string())
}
```

用 `date_time_between_expressions(start, end)` 传入 PHP 风格的日期表达式，例如 `"-30 years"` 和 `"now"`。两个端点共用同一参考时刻，并按应用时区解析。表达式中的显式时区优先。数字终点字符串按 Unix 时间戳解析，`"@-1"` 则是显式时间戳表达式。端点解析失败时按上游 Faker 的数值转换规则使用 Unix 零秒。起点晚于终点仍返回错误。此方法与 `date_time_between` 共享 `unique` 历史。

日期表达式中的命名时区遵循 PHP 拼写规则。例如，`America/New_York` 和 `Us/Eastern` 可以解析，首段全大写的 `US/Eastern` 解析失败。要使用固定偏移，直接写 `-05:00` 这类数值偏移。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn date_expression_sample() -> DatabaseResult<i64> {
    let date = fake(None)?.resolve_date_max("2024-01-01 12:34:56 America/New_York")?;
    Ok(date.as_second())
}
```

用 `date_time_in_interval_expressions(date, interval)` 传入 PHP 风格的相对区间，例如 `Some("+1 month")` 或 `Some("5 days ago")`。终点按起始日期所在时区的本地时间计算，跨夏令时也遵循该规则。取样结果返回 UTC。省略日期时从 30 年前开始，省略区间时使用五个日历日。区间字符串接受相对表达式，拒绝绝对日期、时间和时区标识。此方法与 `date_time_in_interval` 共享 `unique` 历史。

用 `resolve_date_max(expression)` 解析 PHP 风格的日期上界，再以 `Some(max)` 传给任何接受 `max` 的日期生成方法。解析一次即可在多个调用中共用同一上界。小数和科学计数法的数字字符串向零截断为 Unix 秒。空字符串使用当前时间。日期文本默认按应用时区解释，文本中的显式时区优先。无效或超出范围的值返回错误。

用 `unix_time_expression(max)` 从字符串上界直接取样 Unix 秒，支持 Jiff 日期范围之外的时间戳和扩展年份。它与 `unix_time` 共用 `unique` 历史。语法无效的上界使用 Unix 零秒。需要在取样前验证输入时，用 `resolve_date_max`。超过解析限制或数值范围时仍返回错误。有限数字字符串超出有符号 64 位范围时饱和到端点，溢出为无穷大时按 PHP 整数转换规则取零。返回日期的接口仍要求上界可由 Jiff 表示。

```rust
use jiff::{Timestamp, SignedDuration};
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Attributes, Model, factories::Factory},
};

pub fn activity_factory<M: Model>() -> Factory<M> {
    Factory::try_with_faker(|faker| -> DatabaseResult<Attributes> {
        let start = Timestamp::UNIX_EPOCH;
        let end = Timestamp::from_second(86_400).unwrap();
        let happened_at = faker.date_time_between(start, end)?;
        let reviewed_at = faker.date_time_in_interval(Some(happened_at), Some(SignedDuration::from_hours(120)))?;
        let sampled_this_year = faker.date_time_this_year(None)?;
        let historical = faker.date_time_between_expressions("-30 years", "now")?;
        let archived_at = faker.date_time_in_interval_expressions(Some("2024-01-31"), Some("+1 month"))?;
        let cutoff = faker.resolve_date_max("2024-12-31 23:59:59 UTC")?;
        let published_at = faker.iso8601(Some(cutoff));
        let epoch_seconds = faker.unix_time_expression("+1000000-01-01 UTC")?;
        Ok(Attributes::from([
            ("score".into(), faker.number_between(1, 100).into()),
            ("ratio".into(), Value::Real(faker.random_float(Some(2), 0.0, Some(1.0))?)),
            ("description".into(), faker.text(200)?.into()),
            ("reference".into(), faker.bothify(Some("FL-??-%%##")).into()),
            ("ticket".into(), faker.regexify(r"FL-[A-Z]{2}-\d{4}")?.into()),
            ("happened_at".into(), happened_at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string().into()),
            ("reviewed_at".into(), reviewed_at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string().into()),
            ("sampled_this_year".into(), sampled_this_year.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string().into()),
            ("historical".into(), historical.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string().into()),
            ("archived_at".into(), archived_at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string().into()),
            ("published_at".into(), published_at.into()),
            ("epoch_seconds".into(), epoch_seconds.into()),
            ("weekday".into(), faker.date_time_in_timezone(Some(Timestamp::UNIX_EPOCH), None).strftime("%A").to_string().into()),
            ("timezone".into(), faker.timezone(Some("TW")).unwrap_or("UTC").into()),
            ("category".into(), faker.random_element(&["launch", "review"]).copied().unwrap_or("launch").into()),
            ("active".into(), faker.boolean(75).into()),
            ("sample_locale".into(), faker.random_locale().into()),
            ("currency".into(), faker.currency_code().into()),
            ("sample_digest".into(), faker.sha256().into()),
            ("sample_ip".into(), faker.local_ipv4().into()),
            ("website".into(), faker.url().into()),
            ("contact".into(), faker.safe_email().into()),
            ("phone".into(), faker.e164_phone_number().into()),
            ("address".into(), faker.address().into()),
            ("display_name".into(), faker.name_with_gender(Some("female")).into()),
            ("latitude".into(), openrust::database::Value::Real(faker.latitude(None, None)?)),
        ]))
    })
}
```

### 自定义 Faker 提供器 {#custom-faker-providers}

用具名 Rust 回调构建 `FakerProvider`，再用 `add_provider` 安装到当前生成器。名称按 ASCII 大小写无关的方式匹配，同名时后注册者优先。`get_formatter` 返回本次查到的回调，后续 `format` 会重新查找。回调接收当前生成器和 `Value` 参数切片，返回的错误直接传播。

用 `parse` 展开 `{{ code }}` 等标记，调用无参且返回标量的 formatter。未知名称返回 `UnknownFakerFormatter`。按名称可调用自定义 formatter 和内置的 `address`、`city`、`company`、`company_en`、`email`、`first_name`、`free_email`、`last_name`、`name`、`phone_number`、`postcode`、`safe_email`、`user_name`、`uuid`。生成器自身的 `parse`、`mime_type`、`file_extension`、`blood_type`、`blood_rh` 优先。类型化调用如 `faker.name()` 继续使用内置实现。`fake()` 和工厂定义分别使用独立的生成器，注册时选用需要扩展的实例。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::{Faker, FakerProvider}};

fn sample_provider() -> DatabaseResult<String> {
    let faker = Faker::new("en-US")?;
    faker.add_provider(FakerProvider::new().formatter("code", |_, _| Ok("sample".into())));
    faker.add_provider(FakerProvider::new().formatter("Code", |_, _| Ok("demo".into())));
    faker.parse("account-{{ code }}")
}
```

用 `unique_with_reset(reset).format(name, arguments)` 取得不重复的结果。与上游 Faker 一样，去重历史按调用时的拼写区分。`code` 和 `Code` 可解析到同一个 formatter，各自保留历史。更换参数或提供器会沿用同一拼写的历史。结果保留 Rust 类型，整数 `7` 与文本 `"7"` 可分别返回。按名称调用和类型化调用各有独立历史，`unique_with_reset(true)` 会清空当前生成器的两类历史。通过已有的 `optional` 和 `valid` 闭包调用 `format`，可提供默认值或校验条件。`optional` 决定返回默认值时跳过 formatter 查找。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::factories::{Faker, FakerProvider},
};

fn sample_named_modifiers() -> DatabaseResult<(Value, Option<Value>, Value)> {
    let faker = Faker::new("en-US")?;
    faker.add_provider(FakerProvider::new().formatter("code", |_, _| Ok("demo".into())));

    let distinct = faker.unique_with_reset(true).format("code", &[])?;
    let fallback = faker.optional(Some(0.0), Some("skip".into()), |faker| {
        faker.format("code", &[])
    })?;
    let valid = faker.valid(
        |value| matches!(value, Value::Text(text) if text.starts_with('d')),
        Some(2),
        |faker| faker.format("code", &[]),
    )?;
    Ok((distinct, fallback, valid))
}
```


### 数字与模式 formatter 参数 {#numeric-pattern-formatter-arguments}

将位置参数传给 `format` 或 `get_formatter` 返回的回调。生成器的 `number_between`、`random_digit`、`random_digit_not`、`randomDigitNotZero`、`random_number` 和 `random_float` 优先于提供器。`boolean`、`latitude`、`longitude`、`random_digit_not_null`、`random_letter`、`random_ascii`、`numerify`、`lexify`、`bothify`、`asciify` 和 `regexify` 是提供器默认值。

省略参数时沿用上游 Faker 默认值。显式传入 `Value::Null` 时保留该 formatter 对空值的行为。例如 `number_between(7, null)` 从零至七取样，`numerify(null)` 返回空值。次数和概率百分比用整数，严格模式用布尔值，浮点上下界用数值，模式用文本。Rust 校验这些类型，并拒绝有参数的 formatter 收到多余参数。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_named_arguments() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("en-US")?;
    let number = faker.format("numberBetween", &[7.into(), 7.into()])?;
    let pattern = faker.get_formatter("regexify")?;
    let code = pattern(&["^X{2}$".into()])?;
    Ok((number, code))
}
```

### Formatter 扩展 {#formatter-extensions}

用 `add_extension` 注册扩展方法，再通过 `ext(id)` 或 `format("Vendor\Package->method", args)` 查找。扩展标识区分大小写，方法查找忽略 ASCII 大小写。限定名直接查找扩展。未知扩展返回 `UnknownFakerExtension`，已注册扩展缺少方法时返回 `UnknownFakerFormatter`。

`Faker\Extension\` 下的内置标识包括 `BarcodeExtension`、`BloodExtension`、`ColorExtension`、`FileExtension`（`mime_type`、`extension` 和 `file_path`）、`NumberExtension` 以及 `UuidExtension`（`uuid3`）。再次注册同一标识会替换其方法集。数字、条码、血型和文件的生成器具名方法使用已注册扩展。Rust 类型化方法继续使用内置实现。替换前取得的扩展句柄或 formatter 保留已解析的回调。

限定名也可用于 `parse` 和 `unique_with_reset(false).format(name, args)`，或在现有 `optional` 和 `valid` 闭包中传给 `format`。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::factories::{Faker, FakerProvider},
};

fn sample_extension() -> DatabaseResult<(Value, String)> {
    let faker = Faker::new("en-US")?;
    faker.add_extension(
        r"App\Faker\Code",
        FakerProvider::new().formatter("value", |_, _| Ok("demo".into())),
    );
    let value = faker.unique_with_reset(true).format(r"App\Faker\Code->value", &[])?;
    let label = faker.parse(r"account-{{ App\Faker\Code->value }}")?;
    Ok((value, label))
}
```

### 日期、版本与临时文件扩展 {#date-version-file-extensions}

用 `DateTimeExtension` 调用 `date`、`time`、`unix_time`、`date_time`、`date_time_ad`、`iso8601`、`am_pm`、`day_of_month`、`day_of_week`、`month`、`month_name`、`year`、`century` 与 `timezone`。日期和时间采用 PHP 格式标记，时间上界可用 Unix 秒或受支持的日期表达式。具名 `date_time` 和 `date_time_ad` 返回带指定 IANA 时区偏移的 RFC 3339 文本，无效时区返回错误。

`VersionExtension` 提供 `semver(pre_release, build)`，两个开关默认关闭。开启对应开关后，有概率添加预发行或构建标记。预发行标记可含数字标识，构建标记使用七位哈希或时间戳。`FileExtension->filePath` 和 `file_path()` 创建空临时文件并返回路径，调用者用完后删除。文件由操作系统随机命名，独立于 Faker 的种子。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::factories::Faker,
};

fn sample_core_extensions() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("en-US")?;
    let date = faker.ext(r"Faker\Extension\DateTimeExtension")?;
    let epoch = date.format("date", &[Value::Null, 0.into()])?;
    let version = faker.format(r"Faker\Extension\VersionExtension->semver", &[])?;
    Ok((epoch, version))
}
```

具名日期扩展也提供 `date_time_between`、`date_time_in_interval`、`dateTimeThisWeek`、`date_time_this_month`、`date_time_this_year`、`date_time_this_decade` 和 `date_time_this_century`。区间方法接受相对日期表达式，可以向过去取样。周期方法以上游的日历边界为起点，可传入结束时间。这些方法返回 RFC 3339 文本。日期表达式使用应用时区，可选 IANA 时区参数决定输出偏移。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_date_ranges() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("en-US")?;
    let dates = faker.ext(r"Faker\Extension\DateTimeExtension")?;
    let range = dates.format(
        "dateTimeBetween",
        &["@0".into(), 0.into(), "Asia/Shanghai".into()],
    )?;
    let interval = dates.format("dateTimeInInterval", &["@0".into(), "+0 seconds".into()])?;
    Ok((range, interval))
}
```

### 文本生成 {#text-generation}

`words(count)` 返回空格分隔的单词。`sentence()` 生成 4 至 10 个单词，`paragraph()` 生成 3 至 6 个句子，`paragraphs(count)` 用空行分隔段落。`slug()` 用连字符连接三个小写单词。

用 `word_list(count)`、`sentences(count)` 和 `paragraph_list(count)` 生成指定数量的列表。对应的 `AsText` 方法用空格连接单词或句子，用空行分隔段落。`sentence_with_word_count(count, variable)` 和 `paragraph_with_sentence_count(count, variable)` 支持固定数量或按上游 Faker 规则浮动。原有按范围取样的 `sentence_in(words)` 也可以继续使用。`text(max)` 以 UTF-8 字节为上限。上限不足五字节或无法容纳生成项时返回错误。这些方法均支持 `unique`。词库由 fake-rs 按语言提供。

用 `format` 调用 `word`、`words`、`sentence`、`sentences`、`paragraph`、`paragraphs`、`text`、`real_text` 和 `real_text_between`。复数方法返回 JSON 数组，第二个参数为 true 时合并为文本。`sentence`、`paragraph` 和 `slug` 的第二个参数传 false 时固定数量。`password` 接收最短和最长长度。网络和 User Agent 的具名方法复用现有生成器。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_named_text() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("en-US")?;
    let sentence = faker.format("sentence", &[2.into(), false.into()])?;
    let slug = faker.format("slug", &[2.into(), false.into()])?;
    Ok((sentence, slug))
}
```

### 占位符格式化 {#pattern-formatters}

用 `numerify(Some(pattern))` 将 `#` 替换为数字、将 `%` 替换为非零数字。`lexify` 将 `?` 替换为 ASCII 小写字母。`bothify` 处理这三种占位符，并以相同概率将每个 `*` 替换为数字或小写字母。`asciify` 将 `*` 替换为 `!` 至 `~` 的可打印 ASCII 字符。其余字符按原样保留。传入 `None` 使用上游 Faker 默认模板。`random_letter()` 和 `random_ascii()` 返回单个 Rust 字符。六个方法均支持 `unique`。

用 `regexify(pattern)?` 从基本正则表达式生成样本。支持可选的斜杠分隔符和外层锚点、字面量、ASCII 字符类和区间、`\d`、`\w`、点号、普通分组、分支和有限重复。与上游 Faker 一样，`*` 和 `+` 分别为当前模板选取一至九的重复上限。语法错误、环视和反向引用等未支持特性以及超出生成限制的模式均返回错误。`unique_with_reset(false).regexify(pattern)?` 可对结果去重。

### 集合采样 {#collection-sampling}

用 `random_element(values)` 借用一个元素，空切片返回 `None`。`random_key(values)` 返回从零开始的位置。要从映射键或枚举变体中选择，将键或变体的切片传给 `random_element`。`random_elements(values, count, allow_duplicates)?` 接受 `Some(n)` 固定抽取数量，或用 `None` 在一到切片长度之间随机选择数量。不放回时每个位置最多抽一次，不同位置上的相同值仍可同时出现。零条返回空向量。非零采样要求切片非空，不放回采样的数量不能超过切片长度。

用 `shuffle_array(values)` 返回打乱后的副本，或用 `shuffle_string(value)` 按 Unicode 标量值打乱字符串。`boolean(None)` 有 50% 的概率返回 true，传入 `75` 或 `Some(75)` 可设为 75%。这些方法均支持 `unique`，泛型采样和数组打乱按 JSON 序列化结果判断重复。超过 100 的百分比按 100% 处理。

具名 `random_element`、`random_elements`、`random_key`、`shuffle`、`shuffle_array` 和 `shuffle_string` 通过 `format` 接收运行时参数。集合使用 `Value::Json` 数组或对象。多项抽样和集合洗牌返回 JSON 数组。`random_key` 返回数组的数字索引或 JSON 对象的文本键。空集合的 `random_element` 与 `random_key` 返回空值。`random_elements` 省略数量时取一项，显式传入空值时从非空集合随机决定正数数量。`shuffle_string` 按 UTF-8 码点洗牌。`passthrough` 保留传入的 `Value` 和类型。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};
use serde_json::json;

fn sample_named_collections() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("en-US")?;
    let input = Value::Json(json!({"score": 9}));
    let key = faker.format("randomKey", std::slice::from_ref(&input))?;
    let values = faker.format("randomElements", &[input, 2.into(), true.into()])?;
    Ok((key, values))
}
```

### 语言、国家和货币样本 {#locale-and-code-samples}

`country_code()` 从内置 Faker 样本目录生成两个字母的 ISO 国家或地区代码，返回 `String`。需要原样本目录或借用值 `&'static str` 时使用 `provider_country_code()`。两个类型化方法共享唯一值历史。具名调用 `format("countryCode", &[])` 使用 Provider 目录，并按具名 formatter 的规则独立去重。

用 `language_code()`、`country_iso_alpha3()`、`currency_code()` 和 `emoji()` 从固定上游 Faker 目录生成测试值。样本目录包含历史标识。`random_locale()` 抽取 `en-GB`、`zh-Hant` 等语言环境标识，对应上游 `locale` formatter。`faker.locale()` 读取生成器的配置。这些目录支持唯一值生成及具名调用。

通过 `format` 调用 `toLower` 和 `toUpper`，按 Unicode 规则转换 UTF-8 文本的大小写。省略参数返回空字符串。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn named_miscellaneous_samples() -> DatabaseResult<impl IntoIterator<Item = Value>> {
    let faker = Faker::new("en-US")?;
    Ok([
        faker.format("locale", &[])?,
        faker.format("toUpper", &["Straße".into()])?,
        faker.format("biasedNumberBetween", &[7_i64.into(), 7_i64.into()])?,
    ])
}
```

### 摘要样本 {#digest-samples}

用 `md5()`、`sha1()` 和 `sha256()` 生成 32、40 和 64 个字符的小写十六进制样本。每个生成器遵循上游 Faker 的做法，从 0 到 2,147,483,647 抽取整数，再对其十进制文本计算摘要。三个方法均支持 `unique`，用于测试和填充数据。

### 网络地址样本 {#network-address-samples}

`ipv4()` 从 `192.0.2.0/24`、`198.51.100.0/24` 或 `203.0.113.0/24` 抽取主机号 1 至 254。`ipv6()` 使用 `2001:db8::/32` 文档网段，返回八组未压缩的小写十六进制数。`provider_ipv4()` 使用 FakerPHP 的 `1.0.0.0`–`127.255.255.255` 和 `128.0.0.0`–`255.255.255.254` 范围，包含私有和特殊用途地址。`provider_ipv6()` 使用完整的 IPv6 范围。`local_ipv4()` 从 `10/8`、`172.16/12` 和 `192.168/16` 选取地址。`mac_address()` 返回六组以冒号分隔的两位大写十六进制数。以上方法也可通过 `unique_with_reset(false)` 去重。

### 域名、URL 和 slug {#domain-url-slug-samples}

`url()` 直接返回 `String`，例如 `https://dolor.example.com`。用 `provider_url()?` 使用 FakerPHP 的 HTTP 和 HTTPS 模板，可带 `www`、slug 和 `.html`。`domain_word()?` 将姓氏转写为小写 ASCII，`domain_name()?` 将其与 `tld()` 抽取的后缀连接。语言数据和转写规则可能与 FakerPHP 的 ICU 或回退映射不同。姓氏无法转写出可用字符时，域名和 Provider URL 生成器返回错误。`slug_with_word_count(count, variable)` 用连字符拼接生成的词。传入 `None` 使用六个基准词，`Some(0)` 返回空字符串，`false` 固定词数。

### 邮件和密码样本 {#email-and-password-samples}

`email()` 直接返回 `String`，用两段姓名和 `example.com`、`example.org` 或 `example.net` 组成地址。用 `provider_email()?` 使用地区 FakerPHP 模板，或用 `company_email()?` 生成使用随机域名的地址。简体中文 Provider 使用本地区免费邮箱列表。`safe_email()` 使用用户名和保留域名，`free_email()` 使用地区邮箱服务域名。只需域名时用 `safe_email_domain()` 或 `free_email_domain()`。`password(min, max)?` 使用从 `!` 到 `~` 的可打印 ASCII 字符，长度包含两端，接受反向边界，默认值为 6 和 20。

`format("email", &[])` 等具名入口的 `email`、`url`、`ipv4` 和 `ipv6` 沿用 FakerPHP Provider 行为。通过 `unique_with_reset(false)` 调用相应的原生和 Provider 类型化方法时，使用同一份去重历史。

### 地区 URL 模板 {#regional-url-templates}

`ne-NP` 的 `provider_url()` 使用固定 HTTP 模板，按模板添加 `www`、`.np` 或路径。`uk-UA` 的 `company_url()` 返回原始西里尔字母公司标签，可附加连字符和公司后缀。标签没有协议和域名后缀。两个生成器均支持 `unique_with_reset(false)`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_url_sample() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("ne-NP"))?.provider_url()?, fake(Some("uk-UA"))?.company_url()?))
}
```

### 地区域名与邮箱 {#regional-domains-and-email}

`tld()` 和 `free_email_domain()` 从固定 Internet 词表抽样，重复条目保留原权重。沙特、约旦、埃及、伊朗、韩国和日本的 `domain_name()` 使用罗马字姓氏词表。其他地区组合 `domain_word()` 和域名后缀。尼泊尔的通用邮箱模板包含两个公司域名、一个免费域名、三个附加 `.np` 的公司域名。直接调用 `company_email()` 使用普通域名。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_email_sample() -> DatabaseResult<String> {
    fake(Some("ne-NP"))?.unique_with_reset(false).provider_email()
}
```

### 地区用户名 {#regional-usernames}

`user_name()` 在沙特、约旦、埃及、伊朗、韩国和日本使用指定版本的 Faker 罗马字姓名词表。立陶宛模板从同一性别分组取名字和姓氏。简体中文使用固定 Lorem 词表和含下划线的模板。`safe_email()` 和 `free_email()` 共用此生成器作为邮箱本地部分。通用路径使用 Rust 音译，音译后只剩分隔符时生成一个字母，保留用户名和邮箱的无错误签名。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn username_sample() -> DatabaseResult<String> {
    fake(Some("lt-LT"))?.unique_with_reset(false).user_name()
}
```

上述六个地区的 Internet Provider 提供 `first_name_ascii()` 和 `last_name_ascii()`，可直接从用户名和域名使用的词表中抽取，保留词表原有拼写。这两个方法支持 `unique()`，其他地区调用时返回错误。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ascii_name_sample() -> DatabaseResult<(&'static str, &'static str)> {
    let faker = fake(Some("ar-EG"))?;
    Ok((faker.unique_with_reset(false).first_name_ascii()?, faker.last_name_ascii()?))
}
```

### 电话号码和 IMEI 样本 {#phone-and-imei-samples}

`phone_number()` 返回 `(412) 555-0187` 等虚构号码，本地号在 `555-0100` 至 `555-0199` 之间。用 `provider_phone_number()` 或 `format("phoneNumber", &[])` 生成固定版 Faker 的地区展示号码。没有 PhoneNumber Provider 的地区使用美国展示模板。孟加拉国使用孟加拉数字，越南按所选区号决定用户号码长度。`unique().phone_number()` 生成不重复的虚构号码。`unique_with_reset(false)` 也提供 `provider_phone_number()`，两种类型化方法共用去重历史。

巴西提供仅含数字的 `phone_number_cleared()`。`e164_phone_number()` 使用固定的国际号模板和地区覆盖，返回以加号开头的数字字符串。`imei()` 返回 15 位数字，包含 Luhn 校验位。以上方法均支持可返回错误的去重修饰器。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn display_phone_sample() -> DatabaseResult<(String, String)> {
    let bangladesh = fake(Some("bn-BD"))?;
    let brazil = fake(Some("pt-BR"))?;
    Ok((bangladesh.provider_phone_number(), brazil.unique_with_reset(false).phone_number_cleared()?))
}
```

### 地区手机、座机和分机号样本 {#regional-phone-samples}

支持相应接口的地区可用 `mobile_number()` 和 `fixed_line_number()`。马来西亚还支持 `mobile_number_with_options(country_code_prefix, formatting)` 和 `fixed_line_number_with_options(country_code_prefix, formatting)`，默认带国家前缀和分隔符。巴西的 `cellphone_number(formatted)` 和 `landline_number(formatted)` 默认带格式。香港提供 `landline_number(None)`，韩国使用 `cell_phone_number()`，希腊保留 `mobile_phone_number()`。

用 `phone_number_with_extension()` 生成美国或加拿大的分机号。地区没有 PhoneNumber Provider 时回退至 `en-US`，沿用美国分机号及 E.164 规则。地区不提供相应接口时返回错误。各接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_phone_sample() -> DatabaseResult<(String, String)> {
    let malaysia = fake(Some("ms-MY"))?;
    let canada = fake(Some("en-CA"))?;
    Ok((
        malaysia.mobile_number_with_options(false, false)?,
        canada.unique_with_reset(false).phone_number_with_extension()?,
    ))
}
```

通过 `format` 或 `unique().format` 使用相同的格式化器名称。马来西亚手机、座机和 VoIP 方法依次接受国家前缀和格式化两个标记，默认均开启。巴西手机、座机及用户号码方法接受一个格式化标记。具名调用接受布尔值，显式传入 null 会关闭对应选项。地区可用范围与对应的类型化方法一致。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn named_phone_samples() -> DatabaseResult<impl IntoIterator<Item = Value>> {
    let malaysia = Faker::new("ms-MY")?;
    let canada = Faker::new("en-CA")?;
    Ok([
        malaysia.format("mobileNumber", &[false.into(), false.into()])?,
        canada.unique_with_reset(false).format("phoneNumberWithExtension", &[])?,
    ])
}
```

### 免费电话、服务号与 VoIP 样本 {#phone-service-samples}

美国、加拿大、德国和罗马尼亚使用 `toll_free_phone_number()`。没有 PhoneNumber Provider 的地区继承美国格式。希腊、新西兰、南非和西班牙使用 `toll_free_number()`。新加坡提供 `toll_free_line_number()`、`toll_free_international_number()` 和 `premium_phone_number()`。法国提供 `service_number()`，罗马尼亚提供 `premium_rate_phone_number()`，希腊提供 `personal_number()`、`shared_cost_number()` 和 `premium_rate_number()`。

新加坡和马来西亚提供 `voip_number()`。马来西亚也支持 `voip_number_with_options(country_code_prefix, formatting)`，默认包含国家前缀和分隔符。各方法均支持 `unique()`，当前地区的 Provider 缺少对应接口时返回错误。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn phone_service_sample() -> DatabaseResult<(String, String)> {
    Ok((
        fake(Some("en-SG"))?.unique_with_reset(false).toll_free_line_number()?,
        fake(Some("ms-MY"))?.voip_number_with_options(false, false)?,
    ))
}
```

### 地区号码组成 {#regional-phone-components}

使用 `area_code()`、`exchange_code()` 和 `toll_free_area_code()` 生成支持的号码组成。返回字符串以保留前导零。芬兰提供本地区号和国际区号变体，`number_format()` 返回含占位符的模板。巴西的 `cellphone(formatted)`、`landline(formatted)` 和 `phone(formatted)` 生成不含区号的用户号码。这些接口也支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn phone_component_sample() -> DatabaseResult<(String, String)> {
    Ok((
        fake(Some("en-CA"))?.unique_with_reset(false).toll_free_area_code()?,
        fake(Some("pt-BR"))?.cellphone(Some(false))?,
    ))
}
```

### 条码与 ISBN {#barcode-samples}

使用 `ean8()`、`ean13()`、`isbn10()` 和 `isbn13()` 生成带校验位的样本。返回字符串保留前导零。ISBN-10 的末位可以是 `X`，ISBN-13 以 `978` 或 `979` 开头。各生成器独立维护 `unique` 历史。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn catalog_codes() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en"))?;
    Ok((faker.ean13(), faker.unique_with_reset(false).isbn13()?))
}
```

### 文件样本 {#file-samples}

`uuid()` 现在生成 UUID v4。需要原来的版本 3 样例时使用 `uuid3()`。`ulid()` 使用应用时钟的毫秒时间戳和 80 位随机数。重放 ULID 时要同时固定时钟和种子。三者均支持 `unique_with_reset(false)`。

`mime_type()` 从指定版本的 Faker 目录选择 MIME 类型。`file_extension()` 先选 MIME 分组，再返回不带点的扩展名。两种方法及版本 3 的 `uuid3()` 均支持 `unique`。`file(source_directory, target_directory, full_path)` 从现有目录的顶层选取可读文件，复制到另一个现有目录，生成的文件名保留源扩展名。Rust 使用显式路径，失败时返回 I/O 错误。

```rust
use std::{io, path::{Path, PathBuf}};
use openrust::database::eloquent::factories::Faker;

fn copy_sample(faker: &Faker, source: &Path, target: &Path) -> io::Result<PathBuf> {
    faker.file(source, target, false)
}
```

也可用 `format("file", arguments)` 复制文件。参数依次为源目录、目标目录、是否返回含目标目录的路径。路径使用 UTF-8 文本，省略目录时使用系统临时目录。源和目标必须解析到不同的现有目录。文件错误通过 `DatabaseResult` 返回。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn copy_named_sample(source: &str, target: &str) -> DatabaseResult<Value> {
    let faker = Faker::new("en-US")?;
    faker.format("file", &[source.into(), target.into(), false.into()])
}
```

### 占位图片 {#placeholder-images}

`format("imageUrl", arguments)` 依次接收宽、高、类别、随机文字开关、指定文字、灰度开关和格式。`get_formats` 和 `get_format_constants` 返回 JSON。下载使用 `format_async("image", arguments).await`，参数依次为目录、宽、高、类别、是否返回完整路径、随机文字开关、指定文字、灰度开关和格式。远端请求失败返回空值，本地 I/O 失败返回错误。


用 `image_url(&ImageOptions)` 生成上游 Faker 占位图片 URL。默认是 640 × 480 的 PNG，随机生成文字和背景，也支持 JPG 和 JPEG。`image(directory, full_path, options).await` 下载图片，省略目录时使用系统临时目录。HTTP 请求失败或响应中断时返回空路径，无效选项及本地写入失败返回 I/O 错误。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::{ImageOptions, fake}};

fn placeholder_sample() -> DatabaseResult<String> {
    fake(None)?.image_url(&ImageOptions {
        width: 320,
        height: 200,
        gray: true,
        randomize: false,
        ..ImageOptions::default()
    })
}
```

### 地区身份编号样本 {#regional-identity-samples}

具名身份标识方法接受 `YYYY-MM-DD` 文本日期，参数顺序按地区提供器确定。例如 `pesel` 先接收出生日期再接收性别，`nik` 先接收性别再接收出生日期。`tc_no_is_valid` 等具名校验方法接收文本标识。

具名 `cnp` 接收性别、完整或部分出生日期、县代码和是否为居民。`my_kad_number` 的第二个参数可传格式化开关或自定义分隔符。台湾 `vat` 返回整数，`calculate_modulus97` 返回两位文本。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_named_identity_and_image() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("pl-PL")?;
    let identity = faker.format("pesel", &["2000-02-29".into(), "F".into()])?;
    let url = faker.format(
        "imageUrl",
        &[64.into(), 48.into(), Value::Null, false.into(), "demo".into(), true.into()],
    )?;
    Ok((identity, url))
}
```


用 `en-US` 的 `ssn()`、`en-GB` 的 `nino()`，以及 `zh-TW` 或 `zh-Hant` 的 `personal_identity_number(gender)` 生成测试数据。美国和英国编号沿用指定版本 Faker 的范围与前缀规则。台湾编号计算校验位，性别可传 `Some("male")`、`Some("female")` 或 `None` 随机生成。三个方法均支持 `unique`，不支持的语言会返回错误。

`ssn()` 也支持 `th-TH`、`de-AT` 与 `is-IS`。泰语使用和美国英语相同的上游 Faker 格式。奥地利和冰岛格式从最近 100 年内采样日期并计算校验位。使用 `de-AT` 时，可调用 `ssn_with_birthdate(Some(date))` 传入 `jiff::civil::Date`，或用 `None` 采样日期。两个 SSN 方法共用 `unique` 历史。

`personal_identity_number(gender)` 也支持 `lt-LT`、`lv-LV`、`fi-FI`、`nb-NO`、`sv-SE` 和 `pl-PL`。前五种可通过 `personal_identity_number_with_birthdate(birthdate, gender)` 传入出生日期。立陶宛可用 `personal_identity_number_with_serial(birthdate, gender, serial)` 指定序号前缀。波兰采用身份证格式。固定版挪威 provider 的最后两位随机生成。

使用 `pl-PL` 时，`pesel(birthdate, sex)` 生成 11 位 PESEL。可传入 1800 至 2299 年的 `jiff::civil::Date`，或传入 `None` 采样出生日期。`Some("F")` 使用偶数性别位，`Some("M")` 和 `None` 沿用上游 Faker 的奇数性别位。`taxpayer_identification_number()` 生成 10 位 NIP。两个方法均计算校验位并支持 `unique`。

使用 `pt-BR` 时，可用 `cpf(formatted)`、`rg(formatted)` 和 `cnpj(formatted)`。传入 `None` 使用默认标点，传入 `Some(false)` 只返回数字。RG 沿用固定的圣保罗 provider，校验位为数字。CNPJ 使用分支号 `0001`。三个方法均支持 `unique`。

`dni()` 在 `es-ES` 生成八位数字和模 23 校验字母，在 `es-PE` 生成八位数字。秘鲁的 `ruc(is_natural_person)` 默认使用 `20` 前缀，传入 `Some(true)` 则使用 `10`，固定版生成器随后添加九位随机数字。`licence_code()` 按 `es-ES` 或 `en-ZA` 采样驾驶证类别。上述方法均支持 `unique`。

`id_number()` 支持 `nl-NL`、`en-ZA`、`ar-SA` 和 `mn-MN`。南非可用 `id_number_with_birthdate(birthdate, citizen, gender)` 指定出生日期、公民身份和性别。沙特的 `national_id_number()` 固定使用前缀 `1`，`foreigner_id_number()` 固定使用前缀 `2`。埃及可用 `national_id_number_with_gender(gender)` 控制登记序号奇偶，或用 `national_id_number()` 采用默认规则。埃及生成器的末位随机生成。蒙古语的 `alphabet()` 返回一个西里尔字母，埃及的 `governorate_id()` 返回两位省份代码。上述方法均支持 `unique`。

`passport_number()` 在 `lt-LT` 返回八位数字，在 `lv-LV` 返回两个小写字母和七位数字。`tc_no()` 沿用固定土耳其生成器，允许前导零，并保留可能在后缀产生负号的上游带符号余数。`Faker::tc_no_checksum(prefix)` 接收九位 ASCII 数字，`Faker::tc_no_is_valid(number)` 比较两字符后缀，前缀无效时返回错误。两个生成方法均支持 `unique`。

`en-US` 的 `ein()` 返回两位前缀、连字符和七位后缀。`ru-RU` 的 `inn10(area)` 和旧名 `inn(area)` 生成十位 INN。传入 `None`、空字符串或零时，从 01 至 91 抽样地区编号。显式地区编号须用 ASCII 数字表示 1 至 99。`kpp(inn)` 取 INN 前四位并附加 `01001`，缺省或不足四字节时生成新 INN。`Faker::inn10_checksum` 根据九位前缀计算校验位，`Faker::inn10_is_valid` 验证完整号码。四个生成方法均支持 `unique`。

`fr-FR` 的 `siret(None)` 按 3–3–3–5 分组生成法国机构编号，传入 `Some(false)` 可取得无空格形式。九位 SIREN 前缀和十四位完整编号分别通过 Luhn 校验。`pl-PL` 的 `regon()` 生成九位企业登记号，`regon_local()` 以有效的 REGON 为前缀生成十四位本地登记号。两者采用加权模 11 校验，余数为 10 时校验位为零。三个生成方法均支持 `unique`。

`cs-CZ` 的 `ico()` 生成带校验位的八位捷克企业编号。`da-DK` 的 `cvr()` 返回八位数字，`p()` 返回十位数字。`is-IS` 的 `vsk()` 返回五位数字。丹麦和冰岛的格式沿用上游样本规则，首位为非零数字。四个方法均支持 `unique`。

`ar-SA` 的 `company_id_number()` 生成以 `700` 开头的十位沙特企业编号。`ar-EG` 的 `company_tax_id_number()` 返回十位企业税号，`company_trade_register_number()` 返回七位商业登记号。埃及两种编号允许前导零。三种格式都附加 Luhn 校验位并支持 `unique`。

`kk-KZ` 的 `business_identification_number(date)` 返回十二位 BIN。可以传入登记日期指定年月，或传入 `None` 从本年年初至当前时间取样。`en-ZA` 的 `company_number()` 从过去五十年至当前时间取样登记年份，返回 `YYYY/NNNNNN/TT`。两者均支持 `unique`。

`zh-Hant` 的 `taiwan_vat()` 返回八位台湾税号样本，类型为整数。现有 `vat(...)` 在该地区返回相同格式的数字字符串，不加国家前缀。`el-GR` 的 `doy()` 从 21 个税务办公室抽样，`object()` 从 19 种经营类别抽样。每个方法均支持 `unique`。

`en-US`、`fr-FR`、`it-IT` 和 `pl-PL` 的 `company()` 采用上游 Faker 公司名称模板，`company_suffix()` 从相应的后缀列表抽样。波兰公司名称还使用固定版上游的波兰姓氏和机构前缀，其余三个地区使用固定 Person 姓氏词表。没有固定公司模板的地区沿用 fake-rs 的公司数据和回退规则。两个方法均支持 `unique`。

`zh-Hans`、`zh-Hant`、`ja-JP` 和 `ko-KR` 的 `company()` 使用对应的上游 Faker 模板。这四个地区及 `pl-PL` 可用 `company_prefix()` 抽样机构前缀。用 `zh-Hant` 的 `company_modifier()` 或 `company_en_suffix()` 抽样名称修饰词或英文后缀。这三个方法对不支持的地区返回错误，并支持 `unique`。日本公司名使用固定日本姓氏词表，`company_suffix()` 返回继承的 `Ltd`，公司名称模板使用前缀。

`ar-EG`、`ar-JO` 和 `ar-SA` 的公司名称使用固定上游的阿拉伯语前缀、地区姓氏与后缀。埃及模板还会使用城市名称。生成器保留后缀词表中的空格。三个地区的 `company_prefix()` 和 `company_suffix()` 均支持 `unique`。

`de-DE`、`de-AT`、`de-CH` 和 `cs-CZ` 的 `company()` 使用固定上游的地区姓氏、模板和后缀。捷克名称始终带后缀，可以用空格、连字符或 `a` 连接两个姓氏。三个德语地区也会生成仅含姓氏的公司名称。`company_suffix()` 支持 `unique`，保留后缀拼写及原有抽样权重。

`da-DK`、`is-IS`、`fi-FI`、`sv-SE` 和 `nb-NO` 的 `company()` 使用固定上游的地区姓名与后缀词表，保留模板中的连接词、标点和抽样权重。可用 `company_suffix()` 单独抽样后缀。两个方法均支持 `unique`。

`es-AR`、`es-ES`、`es-PE`、`es-VE`、`pt-BR` 和 `pt-PT` 的 `company()` 使用固定上游的地区姓氏和公司模板。`company_suffix()` 使用相应的后缀词表，例如巴西的 `Ltda.` 和葡萄牙的 `Lda.`。`company_prefix()` 新增西班牙和委内瑞拉。三个方法均支持 `unique`。

`nl-NL` 的 `company()` 组合商品和店铺类型，或在行业名称后接姓氏，并可附加荷兰公司后缀。`nl-BE` 使用比利时姓氏，可附加当地后缀。荷兰姓氏保留原有大小写，包括 `van` 等词。两个地区都支持 `company_suffix()` 和 `unique`。

`hr-HR`、`sk-SK` 和 `hu-HU` 的 `company()` 使用固定上游的地区姓名与模板。克罗地亚名称可使用行业前缀或后缀，`company_prefix()` 可单独抽样行业前缀。斯洛伐克模板保留连字符和原有的 `and`。匈牙利名称可以仅由姓氏组成。三地均支持 `company_suffix()` 和 `unique`。

`el-GR` 的 `company()` 将希腊姓氏与法定后缀组合。`me-ME` 从固定黑山词表组合企业名称和法定类别，可用 `company_name()` 与 `company_type()` 分别抽样。黑山 `company_suffix()` 返回继承的 `Ltd`。四个方法都支持 `unique`。

`en-GB` 和 `en-ZA` 的 `company()` 组合地区姓氏与继承的 `Ltd` 后缀。`el-CY` 使用姓氏加塞浦路斯法定后缀，或用连字符连接两个姓氏。三地均支持 `company_suffix()` 和 `unique`。

`fr-BE`、`fr-CA`、`fr-CH` 和 `it-CH` 的 `company()` 使用固定上游的地区姓氏和模板。加拿大法语继承法国公司后缀，瑞士法语和意大利语分别使用自己的后缀，例如 `Sàrl` 和 `Sarl`。`company()` 和 `company_suffix()` 均支持 `unique`。

`lt-LT`、`sl-SI` 和 `tr-TR` 的 `company()` 使用固定上游的地区模板。立陶宛将法定类别放在名称前，斯洛文尼亚个体经营名称以 `s.p.` 结尾，土耳其模板可包含经营领域。`tr-TR` 的 `company_field()` 可单独抽样经营领域，并支持 `unique`。

`ru-RU` 和 `kk-KZ` 的公司名组合了法定前缀、名称词素和可选的名称尾部。可用 `company_name_element()` 与 `company_name_suffix()` 单独抽样，`company_suffix()` 仍返回继承的 `Ltd`。`uk-UA` 的 `company_name()` 抽样基础名称，`company()` 可加入前缀、引号或连字符后缀。这些地区方法支持 `unique`。

`fa-IR`、`he-IL`、`hy-AM` 和 `ka-GE` 的 `company()` 使用固定上游的地区模板和词表。伊朗公司名称可包含前缀和经营领域，该地区的 `contract()` 抽样劳动合同类型。格鲁吉亚公司名称由前缀、词素和名称尾部组成，也可分别抽样。这些方法支持 `unique`。

`bn-BD` 的 `company()` 组合名称和类别，也可通过 `company_name()` 和 `company_type()` 分别抽样。印度尼西亚（`id-ID`）公司名称由法定前缀和一到两个姓氏组成，部分模板附带后缀。马来西亚（`ms-MY`）使用公司名称词表，或组合行业与地区姓名，并保留上游后缀权重。可单独调用 `company_name()` 和 `industry()`。泰国（`th-TH`）使用本地姓氏和继承的 `Ltd` 后缀，`slogan()` 组合三段泰语词组。这些方法支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn identity_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    let birthdate = jiff::civil::Date::new(2000, 2, 29).unwrap();
    let polish = fake(Some("pl-PL"))?;
    let brazilian = fake(Some("pt-BR"))?;
    let russian = fake(Some("ru-RU"))?;
    let inn = russian.inn10(Some("77"))?;
    let kpp = russian.kpp(Some(&inn))?;
    let danish = fake(Some("da-DK"))?;
    let egypt = fake(Some("ar-EG"))?;
    let greek = fake(Some("el-GR"))?;
    let taiwan = fake(Some("zh-Hant"))?;
    let montenegrin = fake(Some("me-ME"))?;
    Ok([
        fake(Some("fa-IR"))?.contract()?.to_owned(),
        fake(Some("ka-GE"))?.company_name_element()?.to_owned(),
        fake(Some("he-IL"))?.company(),
        fake(Some("ru-RU"))?.company_name_element()?.to_owned(),
        fake(Some("kk-KZ"))?.company_name_suffix()?.to_owned(),
        fake(Some("uk-UA"))?.company_name()?.to_owned(),
        fake(Some("lt-LT"))?.company(),
        fake(Some("tr-TR"))?.unique_with_reset(false).company_field()?.to_owned(),
        fake(Some("ms-MY"))?.unique_with_reset(false).industry()?.to_owned(),
        fake(Some("th-TH"))?.unique_with_reset(false).slogan()?,
        fake(Some("fr-CA"))?.company(),
        fake(Some("it-CH"))?.company_suffix(),
        fake(Some("en-GB"))?.company(),
        fake(Some("el-CY"))?.company_suffix(),
        greek.company(),
        montenegrin.company_name()?.to_owned(),
        montenegrin.company_type()?.to_owned(),
        fake(Some("hr-HR"))?.company_prefix()?.to_owned(),
        fake(Some("hu-HU"))?.company(),
        fake(Some("nl-NL"))?.company(),
        fake(Some("nl-BE"))?.unique_with_reset(false).company_suffix()?,
        fake(Some("es-VE"))?.company_prefix()?.to_owned(),
        fake(Some("pt-PT"))?.company(),
        fake(Some("is-IS"))?.company(),
        fake(Some("nb-NO"))?.unique_with_reset(false).company_suffix()?,
        fake(Some("cs-CZ"))?.company(),
        fake(Some("de-AT"))?.unique_with_reset(false).company_suffix()?,
        egypt.company(),
        fake(Some("ar-JO"))?.company_prefix()?.to_owned(),
        fake(Some("ko-KR"))?.company(),
        taiwan.company_modifier()?.to_owned(),
        taiwan.company_en_suffix()?.to_owned(),
        polish.company(),
        fake(Some("fr-FR"))?.company_suffix(),
        fake(Some("zh-Hant"))?.taiwan_vat()?.to_string(),
        greek.doy()?.to_owned(),
        greek.object()?.to_owned(),
        fake(Some("kk-KZ"))?.business_identification_number(Some(birthdate))?,
        fake(Some("en-ZA"))?.company_number()?,
        fake(Some("ar-SA"))?.company_id_number()?,
        egypt.company_tax_id_number()?,
        egypt.company_trade_register_number()?,
        fake(Some("cs-CZ"))?.ico()?,
        danish.cvr()?,
        danish.p()?,
        fake(Some("is-IS"))?.vsk()?,
        fake(Some("fr-FR"))?.siret(None)?,
        polish.regon()?,
        polish.unique_with_reset(false).regon_local()?,
        fake(Some("en-US"))?.ein()?,
        inn,
        kpp,
        fake(Some("tr-TR"))?.tc_no()?,
        fake(Some("lt-LT"))?.passport_number()?,
        fake(Some("lv-LV"))?.passport_number()?,
        fake(Some("mn-MN"))?.id_number()?,
        fake(Some("en-ZA"))?.id_number_with_birthdate(Some(birthdate), Some(false), None)?,
        fake(Some("ar-SA"))?.foreigner_id_number()?,
        fake(Some("es-ES"))?.dni()?,
        fake(Some("es-PE"))?.dni()?,
        fake(Some("es-PE"))?.ruc(Some(true))?,
        fake(Some("en-ZA"))?.licence_code()?.to_owned(),
        brazilian.cpf(None)?,
        brazilian.rg(Some(false))?,
        brazilian.unique_with_reset(false).cnpj(None)?,
        polish.pesel(Some(birthdate), Some("F"))?,
        polish.unique_with_reset(false).taxpayer_identification_number()?,
        fake(Some("en-US"))?.ssn()?,
        fake(Some("de-AT"))?.ssn_with_birthdate(Some(birthdate))?,
        fake(Some("is-IS"))?.ssn()?,
        fake(Some("fi-FI"))?.personal_identity_number_with_birthdate(Some(birthdate), None)?,
        fake(Some("en-GB"))?.nino()?,
        fake(Some("zh-Hant"))?.unique_with_reset(false).personal_identity_number(None)?,
    ])
}
```

### 台湾英文公司名称 {#taiwanese-english-company-names}

使用 `zh-TW` 或 `zh-Hant` 时，`company_en()` 在同一生成器查找 `lastNameEn`。注册返回文本的 formatter 即可启用。没有注册时沿用默认的缺失错误。通过 `company_en_with_last_name` 传入可返回错误的 Rust 闭包，模板每需要一个姓氏就调用一次。两个方法的 `unique` 版本共用 `company_en` 历史。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn taiwanese_company_sample() -> DatabaseResult<String> {
    fake(Some("zh-Hant"))?
        .unique_with_reset(false)
        .company_en_with_last_name(|| Ok("Lin".into()))
}
```

### 职业名称 {#job-titles}

调用 `job_title()` 从当前地区的 Company provider 生成职业名称。`de-DE`、`en-US`、`fr-FR`、`id-ID`、`nb-NO`、`nl-NL`、`ru-RU`、`sv-SE`、`tr-TR` 和 `uk-UA` 有独立词表。比利时、加拿大和瑞士的法语地区继承法国词表。Company provider 继承基础职业模板时返回单个 Lorem 词，缺少 Company provider 时使用美国词表。可通过 `unique_with_reset(false).job_title()` 去重。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn job_title_sample() -> DatabaseResult<String> {
    fake(Some("id-ID"))?.unique_with_reset(false).job_title()
}
```

### 偏置采样与生成器修饰器 {#faker-biased-and-modifiers}

用 `biased_number_between(min, max, function)?` 在包含端点的整数范围内采样。传入 `None` 分别使用默认下限 0、上限 100 和平方根曲线。自定义曲线接收 [0, 1) 内的数并返回 0 至 1 的概率。范围反向、概率无效或采样耗尽时返回错误。该方法支持 `unique`。 通过名称调用 `biased_number_between` 时可传入下限、上限及可选字符串 `"sqrt"`。自定义曲线通过类型化方法接收 Rust 闭包。

用 `optional(weight, default, generate)?` 按概率调用类型化生成闭包，或返回可选默认值。默认权重为 0.5，大于 1 时按上游 Faker 的百分数规则解释。用 `valid(predicate, max_retries, generate)?` 重试直到满足谓词，默认重试上限为 10,000。两者都会传播生成错误。用 `unique_with_retries(reset, max_retries)` 为共享去重历史的句柄设置尝试上限。

连续抽到十个重复值后，`unique_with_reset(false)` 会为下一个姓名、用户名、邮箱、单词、短标识、公司名、电话号码或网址样本加编号。例如单词从末尾加 `2` 开始，邮箱在 `@` 前加 `.2`。`unique_with_retries` 遵守显式重试上限，不加编号。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn modified_samples() -> DatabaseResult<(Option<i64>, i64)> {
    let faker = fake(None)?;
    let sample = faker.optional(Some(0.75), Some(0), |faker| {
        faker.biased_number_between(Some(1), Some(100), Some(&|x| x))
    })?;
    let even = faker.valid(|value| value % 2 == 0, None, |faker| {
        Ok(faker.number_between(0, 100))
    })?;
    Ok((sample, even))
}
```

### 基于语料的文本 {#corpus-text-samples}

用 `real_text(max_nb_chars, index_size)?` 或 `real_text_between(min_nb_chars, max_nb_chars, index_size)?` 从指定版本的 Faker 语料按加权 Markov 链生成文本。分别传入 `None` 可使用默认最大长度 200、最小长度 160 或上下文长度 2。上下文长度支持 1 至 5。 `real_text_between` 的 Unicode 字符数大于最小值，且不超过最大值。简体中文等未提供上游词库的语言回退至英语。繁体中文和日语按字符采样。波斯语 `real_text` 使用上游的字节长度。该语料没有大写开头的词，`real_text_between` 会返回重试耗尽错误。两个方法均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn corpus_sample() -> DatabaseResult<String> {
    fake(Some("zh-Hant"))?.real_text_between(Some(80), Some(120), Some(2))
}
```

### HTML 样本 {#html-samples}

用 `random_html(max_depth, max_width)?` 生成 HTML 文档，其中包含标题、示例登录表单和随机正文子树。两个参数分别传入 `None` 时默认取四。深度小于或等于一时只生成标题和表单。宽度限制每次随机生成的同级节点数。表单和链接使用保留的示例域名。数字 ID 在单份文档内唯一，`unique` 单独记录完整文档。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn html_sample() -> DatabaseResult<String> {
    let faker = fake(None)?;
    faker.random_html(Some(3), None)
}
```

### 血型样本 {#blood-group-samples}

用 `blood_type()` 生成 A、AB、B 或 O，`blood_rh()` 生成 Rh 正负号。 `blood_group()` 独立采样两部分并直接拼接。各语言使用相同的取值。三个方法均支持 `unique`，并分别记录去重历史。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn blood_samples() -> DatabaseResult<(&'static str, &'static str, String)> {
    let faker = fake(None)?;
    Ok((faker.blood_type(), faker.blood_rh(), faker.unique_with_reset(false).blood_group()?))
}
```

### 颜色样本 {#color-samples}

用 `hex_color()` 生成六位 RGB 十六进制颜色。 `safe_hex_color()` 沿用指定版本 Faker 的范围 `#000000` 至 `#00ffff`，每一对十六进制数字相同。 `rgb_color()` 和 `hsl_color()` 返回逗号分隔值，对应的 `AsArray` 方法返回三个整数。 `rgb_css_color()` 和 `rgba_css_color()` 生成 CSS 字符串。 `safe_color_name()` 和 `color_name()` 按解析后的语言选择上游 Faker 词表，缺少对应词表时使用默认词表。十个方法均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn color_samples() -> DatabaseResult<(String, [u8; 3], &'static str)> {
    let faker = fake(Some("zh-Hant"))?;
    let unique = faker.unique_with_reset(false);
    Ok((faker.rgba_css_color(), unique.rgb_color_as_array()?, unique.color_name()?))
}
```

这十个名称也可通过 `format` 按当前生成器的地区调用。显式调用内置 `ColorExtension` 时，颜色名称使用默认英语词表。具名 RGB 和 HSL 数组方法返回含三个整数分量的 JSON 数组。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn named_color_samples() -> DatabaseResult<impl IntoIterator<Item = Value>> {
    let faker = Faker::new("zh-Hant-TW")?;
    let colors = faker.ext(r"Faker\Extension\ColorExtension")?;
    Ok([
        faker.format("colorName", &[])?,
        colors.format("colorName", &[])?,
        faker.format("rgbColorAsArray", &[])?,
    ])
}
```

### 浏览器 User-Agent {#browser-user-agent-samples}

用 `user_agent()?` 随机生成浏览器样本，也可用 `firefox()?`、`chrome()`、`internet_explorer()`、`opera()`、`safari()` 或 `msedge()` 指定格式。样本沿用指定版本 Faker 的浏览器版本和平台标识。Firefox 按应用时区采样 Gecko 日期。用 `mac_processor()`、`linux_processor()`、`windows_platform_token()`、`mac_platform_token()`、`linux_platform_token()` 和 `ios_mobile_token()` 单独生成标识。以上格式化方法均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn browser_samples() -> DatabaseResult<(String, String)> {
    let faker = fake(None)?;
    Ok((faker.user_agent()?, faker.unique_with_reset(false).msedge()?))
}
```

### 银行标识 {#bank-identifier-samples}

用 `iban(country_code, prefix, length)` 生成带模 97 校验位的 IBAN 样本。传入 `None` 随机选择国家，或指定两字母代码。已收录国家使用指定版本的 Faker 格式，未收录代码使用指定长度的数字账号，默认 24 位。前缀替换账号开头并保留前导零。Rust 接受由 ASCII 大写字母和数字组成的前缀，账号部分最长 30 个字符。`swift_bic_number()` 生成 8 或 11 个字符的样本，两者均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn bank_samples() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en"))?;
    let unique = faker.unique_with_reset(false);
    Ok((unique.iban(Some("DE"), "0012", None)?, unique.swift_bic_number()?))
}
```

### 地区银行账号 {#regional-bank-account-samples}

用 `bank_account_number(prefix, country_code, length)` 按 Faker 地区生成账号。支持 IBAN 别名的地区默认使用本国代码，可显式覆盖参数。埃及地区固定生成埃及 IBAN。美国英语、马来西亚马来语和尼泊尔语生成本地账号。这四种地区传入 `("", None, None)`。`bank_routing_number()` 为 `en-US` 生成九位路由号样本。`Faker::calculate_routing_number_checksum` 读取前八位并返回校验位。两种生成方法均支持 `unique`。

地区缺少本地 Payment 提供器时，美国提供器负责生成本地账号和路由号。本地提供器缺少某项方法时，该方法返回错误。回退账号使用 `("", None, None)`。旧版 `at-AT` 别名使用奥地利账号和 VAT 格式。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_bank_samples() -> DatabaseResult<(String, String)> {
    let uk = fake(Some("en-GB"))?;
    let us = fake(Some("en-CA"))?;
    Ok((
        uk.bank_account_number("BANK", None, None)?,
        us.unique_with_reset(false).bank_routing_number()?,
    ))
}
```

### 金融机构 {#institution-samples}

`bank()` 在 `de-DE`、`el-CY`、`ka-GE`、`kk-KZ`、`ms-MY`、`pl-PL`、`pt-BR`、`ru-RU`、`th-TH`、`uk-UA` 和 `zh-Hans` 使用固定地区目录。马来西亚马来语还提供 `local_bank`、`foreign_bank`、`government_bank`、`insurance` 和 `currency_symbol`。尼泊尔语提供 `commercial_bank`、`development_bank`、`finance_company`、`micro_finance` 和 `digital_wallet`。两个地区的 `swift_code()` 使用各自的目录。这些生成器支持 `unique`，不支持的地区返回错误。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn institution_samples() -> DatabaseResult<(&'static str, String)> {
    let faker = fake(Some("ms-MY"))?;
    Ok((faker.foreign_bank()?, faker.unique_with_reset(false).swift_code()?))
}
```

### VAT 样本 {#vat-samples}

用 `vat(None)` 采用地区默认格式。对支持空格选项的地区，可用 `vat(Some(false))` 生成紧凑格式。支持 `bg-BG`、`de-AT`、`es-ES`、`fr-BE`、`nl-BE`、`fr-FR`、`en-GB`、`it-IT` 和 `nl-NL`。英国的 `vat_with_type` 接受 `branch`、`gov` 和 `health`，其他值使用标准格式。法国 VAT 复用 `siren`，意大利 `vat_id` 和荷兰 `btw` 沿用各自的生成规则。各生成器支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn vat_samples() -> DatabaseResult<(String, String)> {
    let french = fake(Some("fr-FR"))?;
    let uk = fake(Some("en-GB"))?;
    Ok((french.unique_with_reset(false).vat(None)?, uk.vat_with_type(Some("branch"))?))
}
```

### 信用卡样本 {#credit-card-samples}

信用卡生成器提供品牌、带 Luhn 校验位的卡号、到期日和完整样本。卡号格式化时默认用连字符分组。`pt-BR` 使用巴西品牌格式。到期日期传入 `true` 时从现在到未来 36 个月取样，传入 `false` 时从过去 36 个月到未来 36 个月取样。`credit_card_expiration_date_string` 接受 Jiff 格式指令，默认 `%m/%y`，无效格式返回错误。五个方法均支持 `unique`。

`credit_card_type()` · `credit_card_number(type, formatted, separator)` · `credit_card_expiration_date(valid)` · `credit_card_expiration_date_string(valid, format)` · `credit_card_details(valid)`

```rust
use openrust::database::{DatabaseResult, eloquent::factories::{CreditCardDetails, fake}};

fn card_samples() -> DatabaseResult<(CreditCardDetails, String)> {
    let faker = fake(Some("pt-BR"))?;
    let details = faker.unique_with_reset(false).credit_card_details(true)?;
    let number = faker.credit_card_number(Some("Elo"), true, None)?;
    Ok((details, number))
}
```

### 邮寄地址和称谓 {#address-and-title-samples}

具名地址、姓名和支付方法沿用当前生成器的语言。例如日语可用 `prefecture`，马来西亚 `postcode` 可传入州键，支持性别后缀的地区可向 `last_name` 传入性别。缺少地区提供器时返回错误。`credit_card_number` 接收卡种、格式化开关和分隔符。`credit_card_details` 返回 JSON 对象。`credit_card_expiration_date_string` 接收 PHP 格式标记，`iban` 接收国家代码、账户前缀和账户长度。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_named_regional() -> DatabaseResult<(Value, Value)> {
    let japanese = Faker::new("ja-JP")?;
    let prefecture = japanese.format("prefecture", &[])?;
    let iban = japanese.format("iban", &["DE".into(), "123".into(), 18.into()])?;
    Ok((prefecture, iban))
}
```


用 `street_address()` 生成街道行，或用 `address()` 生成完整地址样本。美国、法国、简体中文和繁体中文使用各自的上游 Faker 排列规则。美国英语、简体中文和繁体中文使用指定版本 Faker 的城市、街道模板和地址词表。其他地区仍可能使用 fake-rs 组件。单独字段可用 `building_number()`、`secondary_address()`、`postcode()`、`state()` 和 `state_abbr()`。`title(Some("male"))` 和 `title(Some("female"))` 指定称谓组，`title(None)` 在两组中随机选择，也可直接调用 `title_male()` 和 `title_female()`。这些方法均支持 `unique`。

简体中文可用 `area()` 抽取区名，繁体中文可用 `street()` 抽取街道词干。台湾城市样本先抽取县市，再从该县市的区乡镇词表取样。两个入口均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn taiwan_address_sample() -> DatabaseResult<String> {
    fake(Some("zh-Hant-TW"))?.unique_with_reset(false).address()
}
```

`fr-FR` 使用固定的城市和街道模板及国家词表。`street_prefix()` 和 `region()` 从法国词表取样。`department()` 返回行政区编号与名称的字符串对，保留前导零和 `2A` 等编号。`department_number()` 和 `department_name()` 分别独立抽样。对 `zh-Hant-TW`，`random_chinese_number()` 返回一至九的汉字，`random_number2()` 和 `random_number3()` 分别返回 1 到 100、1 到 1000 的整数，含端点。以上入口均支持 `unique`。 这三个台湾数字组件也可用对应方法名通过 `format` 调用，无需传入参数。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn french_department_sample() -> DatabaseResult<(&'static str, &'static str)> {
    fake(Some("fr-FR"))?.unique_with_reset(false).department()
}
```

比利时、瑞士和加拿大法语采用各自的城市、街道和邮编模板。`city_name()` 用于比利时和瑞士，`province()` 用于比利时，`canton()` 返回瑞士州代码与名称的字符串对。`canton_short()` 和 `canton_name()` 分别独立抽样。三地继承法国的国家、大区和行政区词表，瑞士使用自己的街道前缀。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn swiss_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("fr-CH"))?;
    Ok((faker.address(), faker.unique_with_reset(false).canton_short()?))
}
```

加拿大、澳大利亚和新西兰英语地址按上游规则沿用美国词表并应用地区覆盖。加拿大提供 `province()`、`province_abbr()` 和邮编专用字母 `random_postcode_letter()`。澳大利亚使用自己的州、邮编词表，并提供 `building_letter()`。新西兰使用 `region()` 和四位邮编。地区入口支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn canadian_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("en-CA"))?;
    Ok((faker.address(), faker.unique_with_reset(false).province_abbr()?))
}
```

英国英语使用固定 `en-GB` 邮编词表以及城市和街道模板。街道以楼号开始，也可以在街道名前单独输出 `Flat` 或 `Studio` 行。用 `county()` 抽取英国郡名。`postcode()` 和 `county()` 均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn british_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("en-GB"))?;
    Ok((faker.address(), faker.unique_with_reset(false).county()?))
}
```

南非英语使用本地省份、简称、城市后缀和四位邮编。乌干达英语提供 `city_name()`、`district()` 和 `region()`，邮编为一至五位。尼日利亚英语提供 `county()` 和 `region()`，五位邮编可以带空格。上述地区方法均支持 `unique`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ugandan_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("en-UG"))?;
    Ok((faker.address(), faker.unique_with_reset(false).district()?))
}
```

新加坡英语沿用基于姓氏的街名，并使用当地街道后缀与六位邮编。完整地址可使用门牌号，也可使用楼栋号和单元行。固定版上游 Faker 的 `floor_number()` 和 `apartment_number()` 返回原始模板字符串，完整地址也保留这些字符串。地区方法支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn singapore_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en-SG"))?;
    Ok((faker.address(), faker.block_number()?))
}
```

印度英语使用当地城市、邦和街区词表。完整地址末尾是以 1–5 开头的六位邮编。街道地址由门牌和街区组成，也可包含住宅小区。`area_suffix()` 保留词表中的前导空格。街区和小区的五个方法均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn indian_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en-IN"))?;
    Ok((faker.address(), faker.unique_with_reset(false).society_name()?))
}
```

菲律宾英语地址使用当地省份、城市和市镇，邮编为四位，也可包含公寓或套房编号。`municipality()` 和 `barangay()` 提供当地字段，独立的 `state()` 和 `state_abbr()` 沿用美国词表。香港英语地址首行为街道、村落或屋苑，其后依次为地区和城市。继承的五位 `postcode()` 可单独调用。地区方法支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn philippine_and_hong_kong_address_samples() -> DatabaseResult<(String, String)> {
    let philippines = fake(Some("en-PH"))?;
    let hong_kong = fake(Some("en-HK"))?;
    Ok((philippines.address(), hong_kong.address()))
}
```

日语地址以七位邮编开头，空两格后依次拼接都道府县、市、区和街道，也可包含楼栋名称和编号。`postcode1()` 和 `postcode2()` 返回三位和四位的邮编组件。`prefecture()`、`ward()` 和 `area_number()` 也可单独调用。这些地区方法支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn japanese_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("ja-JP"))?;
    Ok((faker.address(), faker.unique_with_reset(false).prefecture()?))
}
```

韩语完整地址先写特别市或广域市及其区，或写道及市，随后是街道名和门牌号。基础 `street_address()` 则把门牌号排在前面。`postcode()` 单独生成五位邮编。`metropolitan_city()`、`province()` 和 `borough()` 支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn korean_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("ko-KR"))?;
    Ok((faker.address(), faker.unique_with_reset(false).metropolitan_city()?))
}
```

越南语地址可列出街道、坊和县，也可在门牌号后加入村组。第二行是城市或省。固定版坊名模板也可使用村组前缀。村组、坊和县的名称及前缀支持 `unique()`。`postcode()` 单独生成五位、六位或五位加连字符和四位的邮编。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn vietnamese_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("vi-VN"))?;
    Ok((faker.address(), faker.unique_with_reset(false).district_name()?))
}
```

泰语地址分两行。第一行是门牌号和道路名，道路名由前缀与词表条目组成。第二行是由人名生成的城市名、逗号及五位邮编。门牌号可以含斜杠和前导零。`province()` 可单独生成省名。道路前缀和省名支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn thai_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("th-TH"))?;
    Ok((faker.address(), faker.unique_with_reset(false).province()?))
}
```

印尼语地址在门牌号前加 `No.`，五位邮编首位非零，末尾使用州名简称。马来语地址的城镇、邮编和州名取自同一地区。可用 `postcode_with_state("perlis")` 按上游 Faker 的州键生成邮编。`postcode()` 随机选择地区，邮编保留前导零。马来语楼栋和社区方法支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn indonesian_and_malaysian_address_samples() -> DatabaseResult<(String, String, String)> {
    let indonesia = fake(Some("id-ID"))?;
    let malaysia = fake(Some("ms-MY"))?;
    Ok((indonesia.address(), malaysia.address(), malaysia.postcode_with_state("perlis")?))
}
```

孟加拉语地址的街号使用孟加拉数字。独立的 `postcode()` 使用 ASCII 数字，可带四位扩展。尼泊尔语地址用连字符连接城市和一位或两位选区编号，再拼接街名、县和五位邮编。地区方法支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn bengali_and_nepali_address_samples() -> DatabaseResult<(String, String)> {
    let bengali = fake(Some("bn-BD"))?;
    let nepali = fake(Some("ne-NP"))?;
    Ok((bengali.address(), nepali.address()))
}
```

埃及、约旦和沙特的阿拉伯语地址将街道和城市分两行，可附公寓或楼栋信息。约旦城市名可带方位前缀，单独的州名和简称沿用固定版的美国词表。埃及提供 `governorate()` 和 `governorate_id()`，沙特提供 `governorate()` 和 `subdivision()`。地区方法均支持 `unique()`。固定版沙特提供器缺少城市前缀词表，单独调用 `city_prefix()` 时沿用 Rust 的现有回退。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn arabic_address_samples() -> DatabaseResult<(String, String, String)> {
    Ok((fake(Some("ar-EG"))?.address(), fake(Some("ar-JO"))?.address(), fake(Some("ar-SA"))?.address()))
}
```

波斯语地址由城市、街道和楼栋组成，末尾可加带标签的十位邮编。楼栋和邮编的前缀可单独调用，并支持 `unique()`。希伯来语地址分两行，邮编为五位或七位。没有公寓或楼层时，街道行末尾保留一个空格。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn persian_and_hebrew_address_samples() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("fa-IR"))?.address(), fake(Some("he-IL"))?.address()))
}
```

土耳其语地址把门牌号放在街名后面。第二行以五位邮编开头，随后是 81 个城市词表中的一个。街名沿用固定版名字与姓氏的抽样权重。可用 `city_name()` 直接抽取城市，也支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn turkish_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("tr-TR"))?;
    Ok((faker.address(), faker.unique_with_reset(false).city_name()?))
}
```

俄语地址使用六位邮编，城市和地区独立抽样。乌克兰语地址使用五位邮编，城市与州成对抽样，可通过 `city_and_region()` 单独获取配对，也支持 `unique()`。哈萨克语地址以首位为零的六位邮编开头，街道后缀放在街名后。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ukrainian_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("uk-UA"))?;
    Ok((faker.address(), faker.unique_with_reset(false).city_and_region()?))
}
```

波兰语邮编由两位数字、连字符和三位数字组成。捷克语地址可另含一行地区或国家，也可能省略门牌号。斯洛伐克语邮编在前三位后加空格，固定版完整地址使用字面字符 `\n` 分隔。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn central_european_address_samples() -> DatabaseResult<(String, String, String)> {
    Ok((fake(Some("pl-PL"))?.address(), fake(Some("cs-CZ"))?.address(), fake(Some("sk-SK"))?.address()))
}
```

德国、奥地利和瑞士的德语地址把门牌号放在街名后，第二行先写邮编再写城市。奥地利从词表抽取完整邮编，瑞士德语街名可以用城市名作为词干。`street_suffix_short()` 和 `street_suffix_long()` 提供当地街道后缀。瑞士德语的 `canton()` 返回同一条记录中的州简称和德语州名。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn swiss_german_address_sample() -> DatabaseResult<(String, (&'static str, &'static str))> {
    let faker = fake(Some("de-CH"))?;
    Ok((faker.address(), faker.unique_with_reset(false).canton()?))
}
```

荷兰和比利时的荷兰语地址将姓氏与街道后缀直接拼接，随后加门牌号。两地分别从自己的词表抽取完整邮编。比利时荷兰语保留第二行邮编前的一个空格。`city_name()` 和 `state()` 从当地城市和省名词表抽样。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn dutch_address_samples() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("nl-NL"))?.address(), fake(Some("nl-BE"))?.address()))
}
```

挪威语和瑞典语地址把门牌号放在街名之后，门牌末尾的字母使用大写。挪威邮编为四位，可用零开头。瑞典邮编为五位，可在第三位后加空格。`street_suffix_word()` 从当地独立街道后缀词表抽样，并支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn norwegian_and_swedish_address_samples() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("nb-NO"))?.address(), fake(Some("sv-SE"))?.address()))
}
```

丹麦语地址可附楼层和住户方位，也可用 `building_level()`、`building_side()` 和 `kommune()` 单独生成字段，并通过 `unique()` 抽样。芬兰语地址可附三位公寓编号和地区名。冰岛语地址使用三位邮编，门牌号可附大写字母。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn nordic_address_samples() -> DatabaseResult<(String, String, String)> {
    Ok((fake(Some("da-DK"))?.address(), fake(Some("fi-FI"))?.address(), fake(Some("is-IS"))?.address()))
}
```

西语地址提供器覆盖西班牙、阿根廷、秘鲁和委内瑞拉。阿根廷完整地址使用省级缩写。秘鲁门牌号码前保留字面量 ` # `，无补充地址时保留末尾空格。委内瑞拉完整地址可省略邮编。四个地区共享从西班牙继承的国家和自治区词表。用 `community()` 抽取自治区，也支持通过 `unique()` 调用。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn spanish_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([
        fake(Some("es-ES"))?.address(),
        fake(Some("es-AR"))?.address(),
        fake(Some("es-PE"))?.address(),
        fake(Some("es-VE"))?.address(),
    ])
}
```

巴西地址以邮编开头，第二行包含州缩写。可用 `region()` 和 `region_abbr()` 抽取巴西五大区及其缩写，也支持 `unique()`。葡萄牙地址使用固定城市词表，邮编有四位和七位两种格式，门牌和楼层可选。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn portuguese_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("pt-BR"))?.address(), fake(Some("pt-PT"))?.address()])
}
```

意大利地址包含五位邮编及省级字段。省名和缩写按上游 Faker 的行为独立抽样。瑞士意大利语地址使用四位邮编、固定城市词表，门牌号码可以带小写字母。`canton()` 返回州缩写和意大利语州名组成的元组。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn italian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("it-IT"))?.address(), fake(Some("it-CH"))?.address()])
}
```

希腊地址保留两种邮编格式、可带连字符的门牌号，以及可通过 `prefecture()` 获取的地区词表。街道名称抽取男性或女性姓氏形式。塞浦路斯希腊语地址使用四位邮编及四个城市之一。上游没有街道后缀，Rust 以空字符串表示。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn greek_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("el-GR"))?.address(), fake(Some("el-CY"))?.address()])
}
```

罗马尼亚与摩尔多瓦罗马尼亚语地址保留四种街道布局，可包含楼栋、楼梯单元、楼层和公寓号。罗马尼亚地址包含县名和六位邮编。摩尔多瓦罗马尼亚语地址使用四位邮编。楼层和公寓号可带前导零。可用 `block()`、`block_segment()`、`floor()` 和 `apartment_number()` 分别抽取这些字段。`street_plain_name()` 返回省略前缀的街名，`county()` 抽取罗马尼亚县名。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn romanian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("ro-RO"))?.address(), fake(Some("ro-MD"))?.address()])
}
```

克罗地亚地址从当地词表抽取街名和城市，使用五位邮编，也可通过 `street()` 单独抽取街名。斯洛文尼亚邮编为四位，末位固定为零。斯洛文尼亚完整地址保留上游 Faker 中两处字面的 `\n` 分隔符。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn croatian_slovenian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("hr-HR"))?.address(), fake(Some("sl-SI"))?.address()])
}
```

立陶宛邮编使用 `LT-` 前缀，地址有三种布局，其中一种用连字符连接门牌和单元号。可用 `municipality()` 抽取立陶宛市镇。拉脱维亚地址以 `LV-` 邮编开头，后接地区和城市。两地均可用 `region_suffix()` 获取当地的地区后缀。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn lithuanian_latvian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("lt-LT"))?.address(), fake(Some("lv-LV"))?.address()])
}
```

亚美尼亚地址以地区开头，以 `00` 开头的四位邮编结尾。格鲁吉亚地址保留八种布局，国家和地区字段可选。可用 `region_genitive_form()` 抽取与地区后缀连用的格鲁吉亚语属格地区名。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn armenian_georgian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("hy-AM"))?.address(), fake(Some("ka-GE"))?.address()])
}
```

塞尔维亚地址在 `sr-RS` 和 `sr-Cyrl-RS` 使用西里尔字母，在 `sr-Latn-RS` 使用拉丁字母。黑山地址使用当地城市和街道词表。黑山的街道前缀为空，选中带前缀的模板时保留前导空格。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn serbian_montenegrin_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([
        fake(Some("sr-RS"))?.address(),
        fake(Some("sr-Cyrl-RS"))?.address(),
        fake(Some("sr-Latn-RS"))?.address(),
        fake(Some("me-ME"))?.address(),
    ])
}
```

匈牙利地址以四位邮编开头，按权重抽取首都、大城市和小城市模板。可用 `capital()`、`big_city()` 或 `smaller_city()` 指定城市类别。地区缺少上游 Faker Address 提供器时，`address()` 使用美国地址布局和地址词表。地址中的人名仍采用请求地区已有的 Person 提供器。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn hungarian_and_fallback_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([
        fake(Some("hu-HU"))?.address(),
        fake(Some("bg-BG"))?.address(),
        fake(Some("cy-GB"))?.address(),
        fake(Some("zz-ZZ"))?.address(),
    ])
}
```

地址生成器支持指定版本 Faker 的全部 71 个本地 Address 提供器。地址样本遵循当地格式和词表。Rust 和 PHP 使用独立的随机序列，因此相同种子可能生成不同的样本值。

### 按性别生成名字 {#given-names-by-gender}

用 `first_name_male()` 或 `first_name_female()` 从对应的上游 Faker 词库抽取名字。`first_name_with_gender(Some("male"))` 和 `name_with_gender(Some("female"))` 显式选择分组。传入 `None` 或未识别的分组会在两组抽样。全名按地区模板组合现有姓氏数据，繁体中文名字由一个或两个抽取字符组成。缺少地区词库时使用英文名字及模板。

`en-US`、`fr-FR`、`it-IT` 和 `ja-JP` 的 `name()`、`first_name()` 与 `last_name()` 使用固定 Person 模板和词表。公司模板共享同一套姓氏。`first_name_with_gender` 和 `name_with_gender` 与对应的无参方法共享 `unique` 历史。

`ar-SA`、`de-DE`、`fa-IR`、`nl-NL`、`pt-BR`、`pt-PT`、`tr-TR`、`zh-Hans` 和 `zh-Hant` 也使用对应的 Person 模板和词表。荷兰 Person 与 Company 使用同一套姓氏抽样规则，长姓、常见荷兰姓、常见外来姓和一般荷兰姓的权重依次为 1:10:5:10。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn person_name_sample() -> DatabaseResult<String> {
    fake(Some("nl-NL"))?.unique_with_reset(false).name()
}
```

### 北欧姓名 {#nordic-names}

丹麦和冰岛的姓名模板可以包含中间名。可用 `middle_name()` 单独生成。`is-IS` 的 `last_name()` 返回父名词干，`last_name_male()` 和 `last_name_female()` 添加对应后缀。芬兰姓名可包含本地称谓。瑞典语和挪威书面语姓名使用名字加姓氏。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn nordic_name_sample() -> DatabaseResult<String> {
    fake(Some("is-IS"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### 波兰和立陶宛姓名 {#polish-and-lithuanian-names}

`pl-PL` 和 `lt-LT` 可通过 `last_name_with_gender(Some("male"))` 或 `last_name_with_gender(Some("female"))` 选择姓氏词表。`last_name_male()` 和 `last_name_female()` 使用相同词表。固定版立陶宛的无参 `last_name()` 从名字抽样，全名则使用对应性别的姓氏。`last_name_with_gender` 和 `last_name` 共享去重历史。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn gendered_surname_sample() -> DatabaseResult<String> {
    fake(Some("lt-LT"))?.unique_with_reset(false).last_name_with_gender(Some("female"))
}
```

### 英国、南非、塞浦路斯与法语及意大利语地区姓名 {#additional-regional-names}

`en-GB`、`en-ZA`、`el-CY`、`fr-BE`、`fr-CA`、`fr-CH` 和 `it-CH` 使用地区 Person 的名字、姓氏和实际生效的全名模板。瑞士法语和意大利语沿用各自基类的模板和称谓，使用瑞士本地姓名词表。Person 与 Company 共用姓氏词表。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_person_sample() -> DatabaseResult<String> {
    fake(Some("fr-CH"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### 西语地区姓名 {#spanish-language-names}

`es-AR`、`es-ES`、`es-PE` 和 `es-VE` 使用固定 Person 的名字、姓氏和称谓。全名保留各地区的可选姓名后缀和模板权重。委内瑞拉模板可以组合多个名字或姓氏。Company 共用姓氏词表。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn spanish_name_sample() -> DatabaseResult<String> {
    fake(Some("es-VE"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### 中欧地区姓名 {#central-european-names}

`de-AT`、`de-CH`、`cs-CZ`、`sk-SK`、`hu-HU` 和 `hr-HR` 使用固定 Person 模板，并与 Company 共用姓氏词表。捷克和斯洛伐克支持 `last_name_with_gender`、`last_name_male` 和 `last_name_female`。匈牙利模板保留姓氏在前和婚后姓名格式，可通过 `first_name_male_ne()` 与 `last_name_female_married()` 单独抽样。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn central_european_name_sample() -> DatabaseResult<String> {
    fake(Some("cs-CZ"))?.unique_with_reset(false).last_name_with_gender(Some("female"))
}
```

### 希腊、保加利亚和斯洛文尼亚姓名 {#balkan-names}

`el-GR` 和 `bg-BG` 使用对应性别的姓氏词表和全名模板。可用 `last_name_with_gender`、`last_name_male` 或 `last_name_female` 选择姓氏。斯洛文尼亚两种姓氏方法使用同一词表。`title(gender)` 使用统一的本地称谓，`title_male()` 与 `title_female()` 沿用基类称谓。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn balkan_name_sample() -> DatabaseResult<String> {
    fake(Some("bg-BG"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### 埃及及西亚地区姓名 {#egyptian-and-west-asian-names}

`ar-EG`、`ar-JO`、`he-IL`、`hy-AM` 和 `ka-GE` 使用固定 Person 的本地名字、姓氏和称谓。埃及全名模板可包含缩写前缀。亚美尼亚和格鲁吉亚按名字加姓氏的模板生成全名。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn west_asian_name_sample() -> DatabaseResult<String> {
    fake(Some("ka-GE"))?.unique_with_reset(false).name()
}
```

### 俄语、乌克兰语和哈萨克语姓名 {#russian-ukrainian-and-kazakh-names}

`ru-RU`、`uk-UA` 和 `kk-KZ` 使用固定 Person 的地区词表和全名模板。俄语和乌克兰语的 `middle_name()` 从两组父名取样，`middle_name_with_gender`、`middle_name_male()` 和 `middle_name_female()` 可选择分组。俄语姓氏支持性别选择并保留固定的女性后缀。哈萨克语 PHP provider 使用数字性别常量。Rust 沿用统一的 `"male"` 和 `"female"` 选择对应模板。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn patronymic_sample() -> DatabaseResult<&'static str> {
    fake(Some("uk-UA"))?.unique_with_reset(false).middle_name_with_gender(Some("female"))
}
```

### 南亚、东南亚和韩国姓名 {#south-southeast-asian-and-korean-names}

`bn-BD`、`id-ID`、`ms-MY`、`ko-KR`、`th-TH` 和 `vi-VN` 使用各地的姓名词表及全名模板。印度尼西亚姓氏支持性别选择。韩文全名姓氏在前，中间无空格。越南语 `middle_name()` 从名字词表抽样，显式传入性别的 `middle_name_with_gender` 使用对应的中间名词表。马来西亚 `name()` 使用马来、华人和印度裔全名模板，`first_name()` 还包含基督教名字。显式选择男性或女性名字时，沿用固定 provider 继承的 `John` 和 `Jane`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn vietnamese_middle_name_sample() -> DatabaseResult<&'static str> {
    fake(Some("vi-VN"))?.unique_with_reset(false).middle_name_with_gender(Some("female"))
}
```

`ms-MY` 可直接生成姓名模板的各个成分。马来姓名使用 `first_name_male_malay`、`first_name_female_malay`、`last_name_malay`、`muhammad_name`、`nur_name`、`haji`、`hajjah` 和 `title_male_malay`。其余接口包括 `last_name_chinese`、`first_name_male_chinese`、`first_name_female_chinese`、`first_name_male_christian`、`first_name_female_christian`、`initial_indian`、`first_name_male_indian`、`first_name_female_indian` 和 `last_name_indian`。可选成分可以为空，非空时保留词表原有的末尾空格。 这些模板组件也可通过 `format(name, &[])` 按名称调用。

`my_kad_number(gender, formatted, separator)` 生成样本号码。关闭格式化时输出 12 位数字，开启后用连字符或指定分隔符分为六位、两位和四位三组。末位在 `"male"` 时为奇数，`"female"` 时为偶数，其余情况不限制。月、日分别抽样。以上接口均支持 `unique()`，在 `ms-MY` 以外的地区返回错误。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn malaysian_person_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("ms-MY"))?;
    let unique = faker.unique_with_reset(false);
    Ok((unique.first_name_male_malay()?, unique.my_kad_number(Some("male"), true, None)?))
}
```

### 罗马尼亚语和塞尔维亚语姓名 {#romanian-and-serbian-names}

`ro-RO` 和 `ro-MD` 共享罗马尼亚语姓名及称谓词表。`sr-RS` 与 `sr-Cyrl-RS` 使用各自的西里尔文字词表，`sr-Latn-RS` 使用拉丁文字词表。

在 `ro-RO` 调用 `cnp(gender, date_of_birth, county, is_resident)` 可生成 13 位样本号码。出生日期可省略，也可在 1800–2099 年内使用 `YYYY`、`YYYY-MM` 或 `YYYY-MM-DD`。日期缺少的字段取自该年随机一天。抽到的日若超出指定月份的天数，调用返回错误。县代码区分大小写。该方法计算校验位并支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn romanian_cnp_sample() -> DatabaseResult<String> {
    fake(Some("ro-RO"))?.unique_with_reset(false).cnp(Some("female"), Some("1981-06-16"), Some("B1"), true)
}
```

### 爱沙尼亚、拉脱维亚和黑山姓名 {#estonian-latvian-and-montenegrin-names}

`et-EE`、`lv-LV` 和 `me-ME` 使用各地的名字和姓氏词表，沿用名字在前的基础模板。拉脱维亚 `driver_licence()` 输出两个小写 ASCII 字母和六位数字。护照号码使用七位数字。可用 `personal_identity_number_with_birthdate` 传入公历出生日期。这些身份格式化器均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn latvian_driver_licence() -> DatabaseResult<String> {
    fake(Some("lv-LV"))?.unique_with_reset(false).driver_licence()
}
```

### 印度英语和尼泊尔语姓名 {#indian-english-and-nepali-names}

`en-IN` 和 `ne-NP` 使用各地的名字、姓氏和全名模板。印度英语提供 `middle_name_male()`，尼泊尔语同时提供 `middle_name_male()` 和 `middle_name_female()`。可直接调用，或向 `middle_name_with_gender` 传入对应性别。两个地区调用无参 `middle_name()` 都会返回该地区不支持此接口的错误。按性别生成的接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn nepali_middle_name() -> DatabaseResult<&'static str> {
    fake(Some("ne-NP"))?.unique_with_reset(false).middle_name_female()
}
```

### 尼日利亚和乌干达英语姓名 {#nigerian-and-ugandan-english-names}

`en-NG` 和 `en-UG` 使用各地的姓名词表和模板。尼日利亚全名可含一个或两个名字，姓氏在后。乌干达模板既可将名字放在前面，也可将姓氏放在前面。乌干达无参 `last_name()` 从通用姓氏词表抽样。可用 `last_name_male()`、`last_name_female()` 或向 `last_name_with_gender` 传入明确的性别，从对应词表抽样。这些接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ugandan_surname() -> DatabaseResult<String> {
    fake(Some("en-UG"))?.unique_with_reset(false).last_name_female()
}
```

### 蒙古语姓名 {#mongolian-names}

`mn-MN` 全名使用一个西里尔首字母、句点和名字，句点后没有空格。`name_prefix()` 从 30 个姓名首字母中抽样。`alphabet()` 使用 `id_number()` 的独立 35 字母词表。两个接口均返回 Rust `char`，并支持 `unique()`。单独调用姓氏生成接口会返回基础 provider 的 `Doe`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn mongolian_initial() -> DatabaseResult<char> {
    fake(Some("mn-MN"))?.unique_with_reset(false).name_prefix()
}
```

### 新加坡英语姓名和证件样本 {#singapore-english-names-and-identity-samples}

`en-SG` 沿用基础姓名 `John Doe` 和 `Jane Doe`。用 `nric(birth_date)` 或 `fin(issue_date)` 生成证件样本，也可用 `singapore_id(issue_date, foreigner)` 指定类型。日期接受可选的公历日期，省略时使用 `date_time_this_century()` 的日期范围。前缀以 2000 年为分界。NRIC 从 1968 年起取年份后两位，更早的日期从 `00` 和 `01` 抽样。三个接口均计算末尾校验字母并支持 `unique()`。

通过 `format("singaporeId", args)` 调用时，日期用 `YYYY-MM-DD` 或 null 表示，第二个参数是可选的 `foreigner` 布尔值。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn singapore_identity_sample() -> DatabaseResult<String> {
    fake(Some("en-SG"))?.unique_with_reset(false).nric(jiff::civil::Date::new(2000, 1, 1).ok())
}
```

### 比利时荷兰语姓名和 RRN 样本 {#belgian-dutch-names-and-rrn-samples}

`nl-BE` 使用当地名字和姓氏词表，并沿用名字在前的基础模板。`rrn(gender)` 使用 `date_time_this_century()` 抽取出生日期并生成 11 位样本。三位序号在 `"male"` 时为奇数，`"female"` 时为偶数，其他情况不限。末尾两位按模 97 计算，2000 年起的出生日期使用对应的世纪偏移。该接口支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn belgian_rrn_sample() -> DatabaseResult<String> {
    fake(Some("nl-BE"))?.unique_with_reset(false).rrn(Some("female"))
}
```

### 姓名前缀和后缀 {#person-name-prefixes-and-suffixes}

在提供对应格式化器的地区使用 `prefix()` 和 `suffix()`。默认 `en-US` 提供 `suffix()`，与全名模板共用后缀词表。意大利语 `it-IT` 和 `it-CH` 的上游空值以 `None` 返回，亚美尼亚语和台湾华语返回 `Some("")`。不支持该接口的地区返回错误。两个方法均支持 `unique()`，每次去重历史中空值或空字符串各只能返回一次。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn person_affixes() -> DatabaseResult<(&'static str, Option<&'static str>)> {
    Ok((fake(Some("fr-FR"))?.prefix()?, fake(None)?.suffix()?))
}
```

### 日语假名姓名 {#japanese-kana-names}

在 `ja-JP` 上调用 `kana_name(gender)` 可生成片假名全名，姓氏在前，以一个空格分隔。`first_kana_name(gender)` 生成名字，`last_kana_name()` 生成姓氏。可传入 `Some("male")`、`Some("female")` 或 `None`，分别选择男性、女性或任一名字词表。`first_kana_name_male()` 和 `first_kana_name_female()` 直接选择对应词表。五个接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn japanese_kana_name() -> DatabaseResult<String> {
    fake(Some("ja-JP"))?.unique_with_reset(false).kana_name(Some("female"))
}
```

### 瑞士 AHV 和 AVS 样本 {#swiss-ahv-and-avs-samples}

用 `de-CH`、`fr-CH` 或 `it-CH` 的 `avs13()` 生成 `756.####.####.##` 格式的瑞士社会保险号码样本。瑞士德语还提供 `ahv13()`，格式和 EAN 校验位相同。两个接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn swiss_avs_sample() -> DatabaseResult<String> {
    fake(Some("fr-CH"))?.unique_with_reset(false).avs13()
}
```

### 捷克出生号码和丹麦 CPR {#czech-birth-numbers-and-danish-cpr}

在 `cs-CZ` 上调用 `birth_number(gender, min_age, max_age, slash_probability)` 生成捷克出生号码样本，数值参数指定年龄上下限和出现斜杠的百分比。`birth_number_male()` 和 `birth_number_female()` 默认使用 0 到 100 岁及 50% 的斜杠概率。生成器保留女性月份偏移、2004 年起的额外月份偏移和 1954 年起的校验位。年龄上下限倒置时返回错误。`da-DK` 的 `cpr()` 抽取公历出生日期及首位非零的四位序号。两地接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn czech_birth_number() -> DatabaseResult<String> {
    fake(Some("cs-CZ"))?.unique_with_reset(false).birth_number(Some("female"), 18, 65, 100)
}
```

### 法国 NIR 和意大利税号样本 {#french-nir-and-italian-tax-id-samples}

在 `fr-FR` 或 `fr-CH` 中使用 `nir(gender, formatted)`。用 `Some("male")` 或 `Some("female")` 选择首位，或用 `None` 随机选择。NIR 使用法国省级行政区代码和模 97 校验位。紧凑格式有 15 个字符，带空格格式按 1–2–2–2–3–3–2 分组。在 `it-IT` 或 `it-CH` 中使用 `tax_id()` 生成上游 Faker 的 16 位大写税号样本。两个接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn french_nir_sample() -> DatabaseResult<String> {
    fake(Some("fr-FR"))?.unique_with_reset(false).nir(Some("female"), true)
}
```

### 伊朗国民号码和印度尼西亚 NIK 样本 {#iranian-national-codes-and-indonesian-nik-samples}

在 `fa-IR` 用 `national_code()` 生成十位样本，包含非零地区代码和模 11 校验位。在 `id-ID` 用 `nik(gender, birth_date)` 生成 16 位样本，开头取自固定出生地代码词表，号码内包含出生日期。女性样本的出生日期日数加 40。日期传入 `None` 时从过去 30 年抽样，也可传入 `jiff::civil::Date` 指定公历日期。两个接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn indonesian_nik_sample() -> DatabaseResult<String> {
    fake(Some("id-ID"))?.unique_with_reset(false).nik(Some("female"), jiff::civil::Date::new(2000, 2, 29).ok())
}
```

### 哈萨克斯坦 IIN 和委内瑞拉身份证号样本 {#kazakh-iin-and-venezuelan-national-id-samples}

在 `kk-KZ` 中使用 `individual_identification_number(birth_date, gender)`。生日接受 1800–2099 年的可选公历日期，默认从过去 30 年抽样，性别默认男性。`Faker::check_sum(prefix)` 接收 11 位 ASCII 数字并返回校验值，两轮均得到 10 时，生成器会重新抽取序号。在 `es-VE` 中用 `national_id(separator)` 设置 `V` 或 `E` 后的分隔符。两个生成器均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn kazakh_iin_sample() -> DatabaseResult<String> {
    fake(Some("kk-KZ"))?.unique_with_reset(false)
        .individual_identification_number(jiff::civil::Date::new(2000, 2, 29).ok(), Some("female"))
}
```

使用 `es-VE` 的 `taxpayer_identification_number()` 生成委内瑞拉 RIF 样本。格式由六种前缀之一（`J`、`G`、`V`、`E`、`P`、`C`）、八位主体数字和一位随机尾数组成。用 `taxpayer_identification_number_with_separator(Some("-"))` 在主体两侧加入分隔符。两个入口共用 `unique()` 的去重记录。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn venezuelan_rif_sample() -> DatabaseResult<String> {
    fake(Some("es-VE"))?
        .unique_with_reset(false)
        .taxpayer_identification_number_with_separator(Some("-"))
}
```

### 葡萄牙 NIF 和台湾华语名字词表 {#portuguese-nif-and-taiwanese-name-pools}

在 `pt-PT` 中用 `taxpayer_identification_number()` 生成九位 NIF 样本。`Faker::dv_calc_mod11(number)` 接收 ASCII 数字字符串计算校验位，可保留前导零。在 `zh-TW` 中，`random_name(pool, count)` 从字符串切片独立抽样后拼接，可以重复抽到同一项。词表为空或抽样数为零时返回空字符串。两个生成器均支持 `unique()`。 通过 `format("randomName", args)` 调用时，依次传入由文本值组成的 JSON 数组或对象及整数数量。数量小于或等于零时返回空字符串。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn taiwanese_name_sample() -> DatabaseResult<String> {
    fake(Some("zh-TW"))?.random_name(&["明", "安"], 2)
}
```

### 波罗的海驾驶执照和护照样本 {#baltic-driving-licence-and-passport-samples}

`lt-LT` 和 `lv-LV` 均支持 `driver_licence()` 与 `passport_number()`。立陶宛两种样本都是八位 ASCII 数字，可保留前导零。拉脱维亚样本以两个小写 ASCII 字母开头，驾驶执照后接六位数字，护照后接七位数字。两个接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn baltic_driver_licence() -> DatabaseResult<String> {
    fake(Some("lt-LT"))?.unique_with_reset(false).driver_licence()
}
```

### 马来西亚车牌 {#malaysian-registration-plates}

使用 `ms-MY` 的 `jpj_number_plate()` 生成马来西亚车牌。带权重的前缀、特殊前缀的大小写及可为空的字母均沿用固定版上游 Faker。也可单独调用 `peninsular_prefix()`、`sarawak_prefix()`、`sabah_prefix()`、`special_prefix()`、`valid_alphabet()` 和 `number_sequence()`。这些方法均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn malaysian_plate_sample() -> DatabaseResult<String> {
    fake(Some("ms-MY"))?.unique_with_reset(false).jpj_number_plate()
}
```

### 波兰车牌 {#polish-registration-plates}

使用 `pl-PL` 的 `license_plate()` 生成普通波兰车牌。`license_plate_with_options(special, voivodeships, counties)` 可按省和县名称筛选。启用特殊车牌后，可在省级筛选中指定 `army` 或 `services` 生成军用或机构车牌。筛选没有匹配项时，从该级可用项中抽取。生成器按地区选择提供器，上游 Faker 需显式注册波兰 LicensePlate 提供器。两个 Rust 方法共用 `unique()` 历史。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn polish_plate_sample() -> DatabaseResult<String> {
    fake(Some("pl-PL"))?.unique_with_reset(false).license_plate_with_options(
        false, Some(&["dolnośląskie"]), Some(&["Wrocław"]),
    )
}
```

使用 `format("licensePlate", args)` 调用波兰提供器，依次传入布尔值和两个由文本名称组成的 JSON 集合。任一筛选可省略或传入 null，此时使用全部可用项。JSON 数组和对象都按值读取名称。马来西亚车牌及组件也支持无参 `format` 调用。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};
use serde_json::json;

fn named_regional_plate_samples() -> DatabaseResult<impl IntoIterator<Item = Value>> {
    let taiwan = Faker::new("zh-Hant-TW")?;
    let malaysia = Faker::new("ms-MY")?;
    let poland = Faker::new("pl-PL")?;
    Ok([
        taiwan.format("localLatitude", &[])?,
        malaysia.format("jpjNumberPlate", &[])?,
        poland.format("licensePlate", &[
            false.into(),
            Value::Json(json!(["dolnośląskie"])),
            Value::Json(json!(["Wrocław"])),
        ])?,
    ])
}
```

### Person 地区回退 {#person-locale-fallback}

当指定地区没有 Person provider 时，姓名接口、`suffix()` 和 `ssn()` 使用 `en-US` Person provider。已有 Person provider 的地区使用自身和继承的接口。例如，`en-CA` 会回退到美国英语 Person，`en-SG` 有自己的 Person provider，调用 `ssn()` 返回不支持错误。此回退仅适用于 Person 接口。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn person_fallback_sample() -> DatabaseResult<String> {
    fake(Some("en-CA"))?.unique_with_reset(false).ssn()
}
```

### 公司标语与商业短语 {#company-slogans-and-business-phrases}

用 `catch_phrase()` 生成公司标语，用 `bs()` 生成商业短语。两者均使用当前地区的 Company Provider。地区没有 Company Provider 时回退至 `en-US`。地区有自己的 Provider 但缺少相应接口时返回错误。`ar-SA`、`ar-JO` 和 `hy-AM` 的 `bs()` 返回空字符串。`hy-AM` 的 `catch_phrase()` 也返回空字符串。`zh-TW` 的商业短语直接拼接词组，不加空格。

法语和捷克语 Company Provider 还提供 `catch_phrase_noun()`、`catch_phrase_verb()` 和 `catch_phrase_attribute()`，比利时、加拿大和瑞士的法语 Provider 也支持这些入口。法语标语会过滤重复出现的 `sécurité` 和 `simpl`。五个接口均支持 `unique()`。

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn company_phrase_sample() -> DatabaseResult<(String, String)> {
    let french = fake(Some("fr-CA"))?;
    let taiwanese = fake(Some("zh-TW"))?;
    Ok((french.unique_with_reset(false).catch_phrase()?, taiwanese.bs()?))
}
```

公司标语、商业短语及地区公司名称组件可通过 `format(name, &[])` 按原方法名调用。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};
use serde_json::json;

fn named_person_and_company_samples() -> DatabaseResult<impl IntoIterator<Item = Value>> {
    let malaysia = Faker::new("ms-MY")?;
    let taiwan = Faker::new("zh-Hant-TW")?;
    Ok([
        malaysia.format("firstNameMaleChinese", &[])?,
        malaysia.format("industry", &[])?,
        taiwan.format("randomName", &[Value::Json(json!(["明"])), 2_i64.into()])?,
    ])
}
```

### 坐标 {#coordinate-samples}

用 `latitude(None, None)?` 和 `longitude(None, None)?` 生成有符号十进制度数，舍入到小数点后六位。任一边界可传入 `Some(value)`，默认范围分别为 −90 到 90 和 −180 到 180。接受反向边界，非有限边界返回错误。`local_coordinates()?` 返回含 `latitude` 和 `longitude` 字段的可序列化 `Coordinates`。匈牙利和黑山采用固定上游地区范围，其他地区采用全球范围。台湾范围在 `zh-Hant` 下由独立的 `local_latitude()?` 和 `local_longitude()?` 提供。五个方法均支持 `unique`。 在 `zh-Hant-TW` 下，可用 `format("localLatitude", &[])` 和 `format("localLongitude", &[])` 调用台湾坐标格式化器。

### 软删除状态 {#trashed-state}

对已配置 `soft_deletes` 的模型，在工厂或批量工厂上使用 `trashed(None)?`。它追加模型所声明的删除列状态，以选定连接的应用时区计算前一日同一时间。传入 `Some(value)` 可指定删除日期。后续状态和显式创建属性可以覆盖该值。未开启软删除的模型会返回错误。工厂按普通创建生命周期生成处于此状态的新模型。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::Factory},
    seeder::SeederContext,
};

async fn seed_trashed<M: Model>(context: &SeederContext<'_>) -> DatabaseResult<()> {
    Factory::<M>::new(|| Attributes::from([("name".into(), "Archived".into())]))
        .count(2)
        .trashed(None)?
        .create_on(context.connection())
        .await?;
    Ok(())
}
```

### 条件状态 {#conditional-states}

用 `when(condition, transform)` 在布尔条件为真时转换工厂，或用 `unless(condition, transform)` 在条件为假时转换。`when_else` 和 `unless_else` 的第三个参数是备用转换。选中的闭包在配置工厂时运行一次，并返回工厂以继续链式调用。这些方法可在 `count` 前后使用。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn conditional_factory<M: Model>(featured: bool, draft: bool) {
    let _batch = Factory::<M>::new(Attributes::new)
        .when(featured, |factory| factory.set("featured", true))
        .count(2)
        .unless_else(
            draft,
            |batch| batch.set("status", "published"),
            |batch| batch.set("status", "draft"),
        );
}
```

## 使用工厂创建模型

`state` 按声明顺序叠加。`sequence` 从零开始，同一构建器上的各次调用接续其索引。新构建器重新从零开始。并发调用获得不同索引，按实际执行顺序分配。`make` 创建内存模型并运行 `after_making`。`create` 保存模型并创建已声明的子关系，然后运行创建后回调。工厂属性绕过批量赋值过滤，并继续执行模型修改器与属性转换。

在单条或计数工厂上用 `after_creating` 注册异步回调。回调在事务提交前运行，拥有包含已加载关联的已保存模型副本。通过模型连接发出的查询加入该事务。回调返回错误时，工厂写入和回调在该连接上的写入均会回滚。登记异步回调后，同一批次中每个模型完成回调后才保存下一条。`#[model]` 宏提供 `Clone`。手写模型使用该回调时须实现 `Clone`。

示例使用带 `table_name` 字段的 `factory_audit` 表。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn record_factory_creation<M: Model + Clone>(factory: Factory<M>) -> Factory<M> {
    factory.after_creating(|model| async move {
        let row = Attributes::from([("table_name".into(), model.get_table().into())]);
        model.get_connection()?.table("factory_audit").insert(&[row]).await?;
        Ok(())
    })
}
```

原有接收 `&mut Model` 的同步回调改用 `after_creating_mut`，可修改工厂返回的模型。同步回调需要读取外层父模型时使用 `after_creating_with_parent`。同一模型的回调按登记顺序运行。

用 `prepend_state` 将转换放到当前所有已登记状态之前。每个转换都能读取前面生成的属性。用 `set(name, value)` 在末尾追加一个属性覆盖。两种方法都能在 `count` 前后使用。直接传给创建方法的属性在已登记状态之后应用。

`count(n).create()` 在返回 `CreateMany` 构建器前计算所有行的工厂定义和状态。非空批次须在应用作用域内构建。等待后按顺序得到已保存模型的 `Vec`。同一事务内逐个完成模型、关联写入和回调，再处理下一个模型。任一步失败都会回滚整批。追加 `.quietly()` 可抑制模型事件，模型钩子和工厂回调照常执行。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, factories::Factory}};

async fn create_counted<M: Model>(factory: Factory<M>) -> DatabaseResult<Vec<M>> {
    let pending = factory.count(2).create().quietly();
    pending.await
}
```

使用 `create_with(attributes)` 或 `create_on(connection)` 可借用计数工厂并取得 Eloquent 集合。这两种入口先构造整批模型，再运行 `after_making`，写入结束后运行 `after_creating`。

使用 `raw()` 或 `raw_on(connection)` 获取应用模型修改器和转换前的展开属性。指定数量时返回属性映射列表。原始属性展开跳过目标工厂的回调和子关系，仍可能保存声明的上级以解析关联键。使用 `create_quietly()` 或 `create_quietly_on(connection)` 可保存模型及关系，同时抑制 Eloquent 模型事件。工厂回调照常执行。

用 `raw_with(attributes)` 或 `raw_with_state(callback)` 追加仅本次生效的状态。闭包接收每条记录在解析关系键前的属性。覆盖外键时会跳过该键的解析，包括显式设为 null。对应的 `On` 方法可指定连接。

单条和批量构建器都可用 `raw_with_parent(parent, callback)` 或 `raw_with_parent_on(connection, parent, callback)` 借用父模型。类型匹配的 `state_with_parent` 和本次闭包都可以读取父模型。传入父模型本身不会添加关系属性。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, factories::{Factory, HasFactory}}};

async fn preview_with_state<M: Model + HasFactory>() -> DatabaseResult<Attributes> {
    Factory::<M>::factory_for_model()
        .raw_with_state(|_| Attributes::from([("name".into(), "Preview".into())]))
        .await
}

async fn preview_for_parent<M: HasFactory, P: Model>(parent: &P) -> DatabaseResult<Attributes> {
    Factory::<M>::factory_for_model()
        .raw_with_parent(parent, |_, parent| {
            Attributes::from([("parent_key".into(), parent.get_key().cloned().unwrap_or(openrust::database::Value::Null))])
        })
        .await
}
```

用 `make_with_state`、`create_with_state` 或 `create_quietly_with_state` 为本次操作追加末尾状态。计数工厂也可以用 `make_with`、`create_with` 或 `create_quietly_with` 接收属性映射。单条模型的映射入口为 `make_one`、`create_one` 和 `create_one_quietly`。对应的 `On` 方法可以指定连接。

回调按模型读取已累积的属性，此时尚未解析延迟属性和父模型键。末尾状态只作用于当前调用。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, factories::Factory}};

async fn seed_with_final_state<M: Model>() -> DatabaseResult<()> {
    let name = |value: &str| Attributes::from([("name".into(), value.into())]);
    let batch = Factory::<M>::new(move || name("Flight")).count(2);

    let drafts = batch.make_with(name("Preview")).await?;
    assert!(drafts.iter().all(|model| !model.state().exists()));

    let saved = batch.create_with_state(|attributes| {
        assert_eq!(attributes["name"], "Flight".into());
        name("Scheduled")
    }).await?;
    assert_eq!(saved.len(), 2);

    let seed = batch.lazy(name("Evening flight"));
    assert_eq!(seed().await?.len(), 2);
    assert_eq!(seed().await?.len(), 2);
    Ok(())
}
```

用 `create_one(attributes)` 创建单个模型，即使工厂已指定批次数量。用 `create_many(records)` 逐条按顺序创建。传入 `FactoryRecords::Default` 使用工厂数量，未指定时创建一条。传入 `FactoryRecords::Count(n)` 指定数量，或用 `FactoryRecords::Attributes(vec![…])` 为每条记录指定覆盖属性。覆盖值在工厂状态之后应用。每条记录完成两个工厂回调后才开始下一条。后续记录失败时，先前写入可能保留。用 `create_one_quietly` 和 `create_many_quietly` 抑制模型事件，或用对应的 `On` 方法指定连接。

用 `make_one(attributes)` 构造一个未保存的模型，或用 `make_many(records)` 按顺序构造多个未保存的模型。两者都接受显式属性并执行 `after_making`。`make_many` 使用同样的 `FactoryRecords` 选项，数量为零时返回空集合。`make_many` 和 `create_many` 都会消耗已配置的默认数量。显式指定记录、零条及模型生成失败时同样生效。后续调用默认处理一条记录，Rust 批量接口仍返回集合形状。两种方法均不保存返回的模型，解析已声明的上级关系时仍可能写入上级模型。对应的 `On` 方法可指定连接。`lazy(attributes)` 返回异步回调，调用并等待后才解析连接并创建单个模型或指定数量的批次。重复调用会重新创建。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::{Factory, FactoryRecords}},
};

async fn consume_factory_count<M: Model>() -> DatabaseResult<()> {
    let batch = Factory::<M>::new(Attributes::new).count(3);
    assert_eq!(batch.make_many(FactoryRecords::Default).await?.len(), 3);
    assert_eq!(batch.make_many(FactoryRecords::Default).await?.len(), 1);
    Ok(())
}
```

`make_one` 保留已配置的批量数量，供下一次 `make_many` 使用。示例中的两次默认批量调用依次返回两个模型和一个模型。预构造消耗数量后，用独立的批量工厂配置 `lazy` 的写入数量。创建或调用回调后，目标表在等待返回的 Future 前没有写入。下面每次调用并等待都会写入两个新模型。未设置批量数量的工厂返回的 `lazy` 回调，每次成功执行会创建并返回一个模型。示例验证逐条覆盖保留输入顺序，并检查两种回调返回的模型均已保存。 直接丢弃还未开始轮询的 Future，目标表不会写入记录。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{
        Attributes, Model,
        factories::{Factory, FactoryRecords},
    },
};

async fn preview_and_seed<M: Model>() -> DatabaseResult<()> {
    let factory = || Factory::<M>::new(|| {
        Attributes::from([("name".into(), "Flight".into())])
    });
    let previews = factory().count(2);

    let one = previews.make_one(Attributes::new()).await?;
    assert!(!one.state().exists());
    let many = previews.make_many(FactoryRecords::Default).await?;
    assert_eq!(many.len(), 2);
    assert!(many.iter().all(|model| !model.state().exists()));
    assert_eq!(previews.make_many(FactoryRecords::Default).await?.len(), 1);
    assert!(previews.make_many(FactoryRecords::Count(0)).await?.is_empty());

    let names = FactoryRecords::Attributes(vec![
        Attributes::from([("name".into(), "Morning flight".into())]),
        Attributes::from([("name".into(), "Evening flight".into())]),
    ]);
    let custom = previews.make_many(names).await?;
    assert_eq!(custom.len(), 2);
    assert!(custom.iter().all(|model| !model.state().exists()));
    assert_eq!(custom[0].get_attribute("name"), Some(&"Morning flight".into()));
    assert_eq!(custom[1].get_attribute("name"), Some(&"Evening flight".into()));

    let batch = factory().count(2);
    let seed = batch.lazy(Attributes::new());
    drop(seed());
    let pending_batch = seed();

    let single = factory();
    let seed_one = single.lazy(Attributes::new());
    let pending_one = seed_one();

    let created = pending_batch.await?;
    assert_eq!(created.len(), 2);
    assert!(created.iter().all(|model| model.state().exists()));
    assert_eq!(seed().await?.len(), 2);
    assert!(pending_one.await?.state().exists());
    assert!(seed_one().await?.state().exists());
    Ok(())
}
```

工厂在构造模型时暂停默认的关系自动加载，批量结果保持关闭，包括 `make_many` 和 `create_many`。带计数的 `make` 和 `create` 仍使用模型定义的集合键。要为该批次显式启用自动加载，可调用 `with_relationship_autoloading()`。之后的查询仍遵循模型配置的默认行为。

```rust
use openrust::database::eloquent::{Collection, Model};

fn factory_relationship_loading_sample<M: Model>(models: Collection<M>) -> Collection<M> {
    models.with_relationship_autoloading()
}
```

用 `for_each_sequence(states)` 为每个模型应用一组属性，并按属性组数确定批次数量。`cross_join_sequence(sequences)` 按声明顺序组合各序列，最后一个序列变化最快，同名属性以后面的序列为准。单独设置批次数量，超过组合数时从头循环。传入空序列会返回错误。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, factories::Factory}};

async fn sequence_lifecycle<M: Model>() -> DatabaseResult<()> {
    let factory = Factory::<M>::new(Attributes::new)
        .sequence(|index| Attributes::from([("label".into(), index.to_string().into())]));
    assert_eq!(factory.raw().await?["label"], "0".into());
    assert_eq!(factory.raw().await?["label"], "1".into());
    Ok(())
}
```

用 `sequence_with_state` 读取从零开始的索引和当前已合并的属性。`sequence_with_parent` 还接收可选的类型化父模型借用，来源是外层关系或显式父模型入口。两个方法按声明位置执行，可读取前序状态，延迟属性和调用处覆盖随后处理。它们保留已设定的批次数量。同一工厂跨操作继续推进各自的序列。显式父模型作为上下文，需要关联时另行设置外键。

```rust
use openrust::database::{
    Connection, DatabaseResult, Value,
    eloquent::{Attributes, Model, factories::Factory},
};

async fn contextual_sequence<M: Model, P: Model>(
    connection: &Connection,
    parent: &P,
) -> DatabaseResult<()> {
    let batch = Factory::<M>::new(Attributes::new)
        .set("label", "earlier")
        .count(2)
        .sequence_with_state(|index, attributes| {
            assert_eq!(attributes["label"], Value::from("earlier"));
            Attributes::from([("label".into(), format!("item-{index}").into())])
        })
        .sequence_with_parent::<P>(|_, attributes, parent| {
            let suffix = if parent.is_some() { "parent" } else { "standalone" };
            let Value::Text(label) = &attributes["label"] else {
                panic!("earlier sequence must set a label");
            };
            Attributes::from([("label".into(), format!("{label}-{suffix}").into())])
        });

    let models = batch
        .create_with_parent_on(connection, parent, Attributes::new())
        .await?;
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].get_attribute("label"), Some(&"item-0-parent".into()));
    assert_eq!(models[1].get_attribute("label"), Some(&"item-1-parent".into()));
    Ok(())
}
```

用 `sequence_entries` 在同一循环中混合属性映射和 `FactorySequence::resolve` 闭包。选中的闭包接收从零累计的 `position.index`、条目数 `position.count`、当前属性及可选的类型化父模型。`for_each_sequence_entries` 将批次数量设为条目数，`sequence_entries` 保留原数量。空列表不会添加状态，传给 `for_each_sequence_entries` 时批次数量为零。

```rust
use openrust::database::{
    Connection, DatabaseResult, Value,
    eloquent::{Attributes, Model, factories::{Factory, FactorySequence}},
};

async fn mixed_sequence<M: Model, P: Model>(
    connection: &Connection,
    parent: &P,
) -> DatabaseResult<()> {
    let batch = Factory::<M>::new(Attributes::new)
        .set("label", "earlier")
        .for_each_sequence_entries(vec![
            Attributes::from([("label".into(), "fixed".into())]).into(),
            FactorySequence::resolve::<P>(|position, attributes, parent| {
                assert_eq!(position.count, 2);
                assert_eq!(attributes["label"], Value::from("earlier"));
                let suffix = if parent.is_some() { "parent" } else { "standalone" };
                Attributes::from([(
                    "label".into(),
                    format!("{}-{suffix}", position.index).into(),
                )])
            }),
        ]);
    let models = batch.create_with_parent_on(connection, parent, Attributes::new()).await?;
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].get_attribute("label"), Some(&"fixed".into()));
    assert_eq!(models[1].get_attribute("label"), Some(&"1-parent".into()));
    Ok(())
}
```

在应用作用域内调用 `count(n).insert()` 立即计算非空批次，等待返回的 Future 时写入各行并取得写入数量。空批次可在应用作用域外执行并返回零。通过 `state` 或 `set` 覆盖属性，需要明确指定连接时使用 `insert_on(connection, attributes)`。单条工厂通过 `insert(attributes)` 接受覆盖属性。

直接插入自动设置时间戳和生成键，跳过模型钩子、模型事件和 `after_making`。用 `r#for` 或 `recycle` 提供已有父记录，也可在状态中直接提供外键。缺少必需列、需要生成关联记录或已注册 `after_creating` 回调时，会在插入前报错。需要写入关联或执行创建回调时使用 `create`。

列集合不同的行分开写入，省略的列可使用数据库默认值。大量同形行按参数上限分批。每条插入语句独立执行，数据库在后续语句报错时，先前写入的行可能保留。手写模型沿用访问器及序列化投影，包含可见列表允许的隐藏属性，并略过追加属性。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, factories::Factory}};

async fn insert_projected<M: Model>(factory: Factory<M>) -> DatabaseResult<u64> {
    let pending = factory.count(2).insert();
    pending.await
}
```

单条和批量工厂都可以用 `make_with_parent(parent, attributes)` 和 `insert_with_parent(parent, attributes)` 把父模型交给匹配的 `state_with_parent` 闭包。对应的 `On` 方法可指定连接。父模型作为状态上下文传入，需要建立关联时，由状态或调用属性赋予外键。

单条或批量工厂可以调用 `create_with_parent(parent, attributes)`、`create_quietly_with_parent(parent, attributes)` 或 `lazy_with_parent(parent, attributes)`。类型匹配的 `state_with_parent` 和 `after_creating_with_parent` 可以读取借用的父模型。即时创建的 `On` 变体可指定连接，延迟回调在等待时解析连接。父模型本身不会添加外键。

如果末尾状态同时需要累积属性和借用的父模型，可用 `make_with_parent_state`、`create_with_parent_state` 或 `create_quietly_with_parent_state`。这些方法支持单条和计数工厂，`On` 变体可指定连接。回调在解析延迟属性和父键之前执行。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::{Attributes, Model, factories::Factory}};

async fn seed_with_parent_state<P: Model, C: Model>(parent: &P) -> DatabaseResult<()> {
    let children = Factory::<C>::new(|| {
        Attributes::from([("name".into(), "Flight".into())])
    }).count(2);
    let named = |attributes: &Attributes, parent: &P| {
        let (Some(Value::Text(prefix)), Some(Value::Text(name))) =
            (parent.get_attribute("name"), attributes.get("name"))
        else {
            return Attributes::new();
        };
        Attributes::from([("name".into(), format!("{prefix} {name}").into())])
    };

    let drafts = children.make_with_parent_state(parent, named).await?;
    assert!(drafts.iter().all(|model| !model.state().exists()));
    let saved = children.create_with_parent_state(parent, named).await?;
    assert_eq!(saved.len(), 2);
    Ok(())
}
```

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, factories::Factory}};

async fn create_for_parent<M: Model, P: Model>(
    factory: &Factory<M>,
    parent: &P,
    attributes: Attributes,
) -> DatabaseResult<M> {
    let create = factory.lazy_with_parent(parent, attributes);
    create().await
}
```

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::FactoryBatch},
};

async fn insert_for_parent<M: Model, P: Model>(
    factory: &FactoryBatch<M>,
    parent: &P,
    attributes: Attributes,
) -> DatabaseResult<u64> {
    factory.insert_with_parent(parent, attributes).await
}
```

在单模型或批量工厂上使用 `without_after_making()` 或 `without_after_creating()`，清除该工厂已登记的对应回调。`without_after_creating()` 同时清除异步和同步的创建后回调。随后可以重新登记回调。另一阶段的回调及 Eloquent 模型事件照常执行。具名工厂在 `configure` 中添加的回调也适用。

在单模型或批量工厂上使用 `connection(Some("archive"))` 指定命名连接。`get_connection_name()` 返回工厂配置的覆盖值，`connection(None)` 清除该值。执行时依次查找工厂覆盖、模型连接和当前应用或 Seeder 的默认连接。`On` 方法对目标工厂使用显式传入的连接。嵌套工厂优先使用自身覆盖或模型连接，再继承外层连接。关系连接校验照常执行。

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

### 延迟计算的工厂属性 {#deferred-factory-attributes}

用 `attribute` 在应用工厂状态和显式覆盖后计算单个属性。按依赖顺序登记属性。用 `parent_attribute_with` 根据当前属性构建关联工厂。同名显式值优先，包括设为 null 的外键。上级关系排除规则也适用于 `parent_attribute_with`。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn deferred_factory<M: Model>() -> Factory<M> {
    Factory::new(Attributes::new)
        .set("name", "Flight 1")
        .attribute("display_name", |attributes| {
            Ok(attributes["name"].clone())
        })
}
```

用 `model_attribute("owner_id", &owner)` 将现有模型的主键用作工厂属性。没有主键的模型产生 null，显式属性优先。创建时，工厂在保存模型之后、创建子关系之前清除已缓存的空关系集合。非空集合和单值关系继续保留，包括已缓存的 null。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn from_owner<M: Model, R: Model>(owner: &R) -> Factory<M> {
    Factory::new(Attributes::new).model_attribute("owner_id", owner)
}
```

## 工厂关系

设置数量后仍可继续配置状态、序列、回调和关系。`count(n)` 替换待处理数量，`for_each_sequence(states)` 将数量设为序列长度。其他配置方法保留待处理数量。 直接向 `has` 或 `has_named` 传入工厂时，每个父模型创建一条子记录。若子工厂设了数量，则使用该数量，零条也有效。 单条子记录会执行模型构造回调，跳过批量集合钩子。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::Factory, relations::HasMany},
    seeder::SeederContext,
};

async fn seed_counted_relationships<P: Model, C: Model>(
    context: &SeederContext<'_>,
    parents: Factory<P>,
    children: Factory<C>,
    relation: HasMany<P, C>,
) -> DatabaseResult<()> {
    parents
        .count(2)
        .has(relation, children)
        .sequence(|index| Attributes::from([("name".into(), format!("Batch {index}").into())]))
        .after_creating_mut(|parent| {
            assert!(parent.state().exists());
            Ok(())
        })
        .create_on(context.connection())
        .await?;
    Ok(())
}
```


### 状态与回调的父模型 {#factory-parent-context}

当子工厂需要读取通过 `has` 或 `has_attached` 创建它的模型时，使用 `state_with_parent::<Parent>` 和 `after_creating_with_parent::<Parent>`。类型匹配时回调接收 `Some(&Parent)`，独立创建或父模型类型不同时接收 `None`。`after_making` 构造回调仍只接收子模型。

```rust
use openrust::database::eloquent::{
    Attributes, Model,
    factories::{Factory, FactoryBatch},
};

fn children_with_parent<P: Model, C: Model>() -> FactoryBatch<C> {
    Factory::<C>::new(Attributes::new)
        .count(2)
        .state_with_parent::<P>(|_, parent| {
            parent
                .and_then(|model| model.get_attribute("name"))
                .map(|name| Attributes::from([("label".into(), name.clone())]))
                .unwrap_or_default()
        })
        .after_creating_with_parent::<P>(|_, _| Ok(()))
}
```

`has` 接收 `HasOne`、`HasMany`、`MorphOne` 或 `MorphMany` 描述符。`has_attached` 接收 `BelongsToMany` 或 `MorphToMany` 描述符，并写入中间表属性。工厂直接使用这些描述符时，写入默认按顺序执行，后续关联失败时，之前的写入可能保留。

#### 通过关系方法创建子模型 {#factory-typed-children}

向 `has` 传入声明式 `HasMany`、`HasOne`、`MorphMany` 或 `MorphOne` 的关系方法。每条父记录分别创建子记录，返回模型会回填对应的关系字段。单条关系的工厂须生成一条记录。单条工厂、批量工厂和 `create!` 构建器都会在同一事务中提交父记录和子工厂的写入。在已有事务中创建失败时，会回滚到本次创建的保存点。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Attributes, factories::Factory}},
    model::{BelongsTo, HasMany, create, model},
};

#[model]
pub struct Dispatch {
    pub id: i64,
    pub title: String,
    #[has_many]
    pub shipments: HasMany<Shipment>,
}

#[model]
pub struct Shipment {
    pub id: i64,
    pub dispatch_id: i64,
    #[belongs_to]
    pub dispatch: BelongsTo<Dispatch>,
}

pub async fn dispatch_batch() -> DatabaseResult<Vec<Dispatch>> {
    Factory::<Dispatch>::new(|| Attributes::from([("title".into(), "Scheduled".into())]))
        .count(2)
        .has(Dispatch::shipments, Factory::<Shipment>::new(Attributes::new).count(3))
        .create()
        .await
}

pub async fn dispatch_one() -> DatabaseResult<Dispatch> {
    create!(Dispatch { title: "Express" })
        .has(Dispatch::shipments, Factory::<Shipment>::new(Attributes::new))
        .await
}
```

#### 通过关系方法挂接模型 {#factory-join-children}

向 `has` 传入声明式 `BelongsToMany` 方法，可以通过工厂生成关联记录，也可以挂接已有模型。已有模型可通过引用、数组、向量或切片传入。用 `(models, values)` 为每条关联写入相同的中间表列值，或用 `(models, |index| ...)` 按关联模型从零起算的位置赋值。每个父模型的位置都从零重新开始。普通中间表使用 `Values`，声明式中间表使用 `joined!`。返回模型的普通关系字段按输入顺序排列。读取类型化中间表字段前调用 `load`。普通中间表列值可以使用查询表达式。使用自定义中间表模型时须传入绑定值，供模型回调读取。

```rust
use openrust::{
    database::{DatabaseResult, Values, eloquent::factories::Factory},
    model::{BelongsToMany, create, join_row, joined, model},
};

#[model]
pub struct Project {
    pub id: i64,
    pub name: String,
    #[belongs_to_many]
    pub members: BelongsToMany<Member>,
    #[belongs_to_many]
    pub reviewers: BelongsToMany<Member, ProjectReviewer>,
}

#[model]
pub struct Member { pub id: i64 }

#[join_row(table = "project_reviewers")]
pub struct ProjectReviewer { pub rank: i64 }

pub async fn create_project(members: &[Member], reviewer: &Member) -> DatabaseResult<Project> {
    let mut project = create!(Project { name: "Atlas" })
        .has(Project::members, (members, |index| Values::new().set("lead", index == 0)))
        .has(Project::reviewers, (reviewer, joined!(ProjectReviewer { rank: 1 })))
        .await?;
    project.load(Project::reviewers).await?;
    Ok(project)
}

pub fn with_generated_members(projects: Factory<Project>, members: Factory<Member>) -> Factory<Project> {
    projects.has(Project::members, members.count(2))
}
```

原先只显式指定关联模型类型的 `has::<Member>(...)` 调用，改用自动推断的 `has(...)` 或 `has::<Member, _, _>(...)`。

[多态多对多关系](./relationships.md#many-to-many-polymorphic-relationships)也接受这些 `has` 输入。关系会写入多态类型和主键。即使关系直接返回模型，也可用 `joined!` 给附加列赋值。

#### 通过关系方法指定所属模型 {#factory-typed-owners}

向 `r#for` 传入声明式 `BelongsTo` 或 `MorphTo` 的关系方法，并提供已有模型的引用或所属模型工厂。同一批记录共享一个所属模型。`MorphTo` 方法接收枚举中声明的模型，写入该模型的声明别名。也可直接传入关系描述符，`MorphTo` 描述符使用其注册的目标模型和映射别名。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Attributes, factories::Factory}},
    model::{MorphTo, MorphType, model, morph},
};

#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
}

#[morph]
pub enum Subject {
    Article(Article),
}

#[model]
pub struct Activity {
    pub id: i64,
    pub subject_type: MorphType<Subject>,
    pub subject_id: i64,
    #[morph_to]
    pub subject: MorphTo<Subject>,
}

pub async fn activity_for(article: &Article) -> DatabaseResult<Vec<Activity>> {
    Factory::<Activity>::new(Attributes::new)
        .count(3)
        .r#for(Activity::subject, article)
        .create()
        .await
}

pub async fn activity_with_article(
    articles: Factory<Article>,
) -> DatabaseResult<Vec<Activity>> {
    Factory::<Activity>::new(Attributes::new)
        .count(2)
        .r#for(Activity::subject, articles)
        .create()
        .await
}
```

同一工厂构建器按子模型与所属模型的连接组合复用已生成的所属模型。新构建器独立解析。

#### 通过状态或显式字段覆盖所属模型

对 `BelongsTo` 和 `MorphTo`，同一外键以最后一次 `r#for` 或 `for_existing` 声明覆盖工厂定义。随后可以用状态或操作参数覆盖外键，包括传入 `Value::Null`。此时不会创建或关联上级模型。`MorphTo` 仍单独提供类型默认值，状态也可以覆盖类型。

```rust
use openrust::database::{Value, eloquent::{Model, factories::Factory, relations::BelongsTo}};

fn override_factory_owner<Child: Model, Owner: Model>(
    children: Factory<Child>,
    owners: Factory<Owner>,
) -> Factory<Child> {
    children
        .r#for(BelongsTo::new("owner_id", "id"), owners)
        .set("owner_id", Value::Null)
}
```

使用具名 `MorphTo` 描述符时，所属模型的 `get_morph_class()` 必须匹配描述符的目标之一。使用自定义别名时，在播种前通过应用的 `MorphMap` 注册别名。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Model, factories::Factory, relations::MorphTo},
    seeder::SeederContext,
};

pub async fn seed_comments<C: Model, P: Model>(
    context: &SeederContext<'_>,
    comments: Factory<C>,
    posts: Factory<P>,
    subject: &str,
) -> DatabaseResult<()> {
    comments.for_named::<_, MorphTo<C>>(subject, posts).count(3)
        .create_on(context.connection()).await?;
    Ok(())
}
```

子工厂先读取工厂定义，再应用关系查询的默认属性和显式状态。直接及多态子关系随后补入外键和类型字段，再执行 `after_making`。附加模型工厂也会在应用显式状态前读取关系查询的默认属性。

用 `has_named`、`for_named` 或 `has_attached_named` 按名称解析关系。工厂使用 `Model::named_relations` 或应用 `resolve_relation_using` 登记的描述符。显式传入 Rust 描述符类型，例如 `for_named::<_, MorphTo<Comment>>("subject", posts)`。名称不存在或类型不匹配时返回错误。 使用 `for_existing_named` 通过已注册的关系名关联已有父模型。

当关系遵循相关 Rust 模型的命名时，可用 `has_inferred`。它先查找小驼峰复数关系，模型未注册该复数名称时回退到单数。`has_attached_inferred` 使用复数，`for_inferred` 和 `for_existing_inferred` 使用父模型的小驼峰名称。关系描述符仍显式指定。自定义关系名使用对应的命名方法。

把配置了 `for_each_sequence(child_states)` 的子工厂传给 `has_inferred`，即可按顺序为每条子记录应用一个状态。序列长度决定每个父模型创建的子记录数量。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, factories::Factory, relations::HasMany},
    seeder::SeederContext,
};

async fn seed_inferred_children<P: Model, C: Model>(
    context: &SeederContext<'_>,
    parents: Factory<P>,
    children: Factory<C>,
    child_states: Vec<Attributes>,
) -> DatabaseResult<()> {
    parents
        .count(2)
        .has_inferred::<_, HasMany<P, C>>(children.for_each_sequence(child_states))
        .create_on(context.connection())
        .await?;
    Ok(())
}
```

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Model, factories::Factory, relations::BelongsTo},
    seeder::SeederContext,
};

async fn seed_existing_owner<M: Model, R: Model>(
    context: &SeederContext<'_>,
    factory: Factory<M>,
    relation: &str,
    owner: R,
) -> DatabaseResult<M> {
    factory
        .for_existing_named::<_, BelongsTo<M, R>>(relation, owner)
        .create_on(context.connection())
        .await
}
```

用 `parent_attribute("owner_id", owners)` 声明由另一工厂生成的外键属性。它展开为已保存模型的键，也可复用匹配的模型。定义、状态或调用传入的显式值优先。`without_parents(vec![])` 禁用所有工厂外键属性。传入 `FactoryParentSelector::attribute("owner_id")` 或 `FactoryParentSelector::model::<Owner>()` 可按属性名或模型类型禁用。禁用的属性展开为 null，显式 `for` 和 `for_existing` 关系仍会解析。

进程默认开启展开。`Factory::<Owner>::dont_expand_relationships_by_default()` 会禁用随后构造的工厂的展开，适用于所有模型类型。`expand_relationships_by_default()` 或 `flush_state()` 可恢复默认值。已有工厂保留构造时的设置。完全禁用后，再调用带选择器的 `without_parents` 仍保持完全禁用。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn factory_without_parent_expansion<Owner: Model>() -> Factory<Owner> {
    Factory::<Owner>::dont_expand_relationships_by_default();
    let factory = Factory::<Owner>::new(Attributes::new);
    Factory::<Owner>::expand_relationships_by_default();
    factory
}
```

`has_attached_named` 成功写入后，如果该命名关系已加载，或者中间表变更会触碰关联模型，工厂会重新加载该关系。`after_creating` 可以读取更新后的集合。配置自定义 Pivot 时，集合中的关联模型带有对应的 Pivot 模型。

```rust
use openrust::database::eloquent::{
    Attributes, Model,
    factories::Factory,
    relations::BelongsToMany,
};

fn attach_named<M: Model, R: Model>(related: R) -> Factory<M> {
    Factory::new(Attributes::new)
        .has_attached_named::<R, BelongsToMany<M, R>>(
            "members", vec![related], Attributes::new(),
        )
}
```

### 复用已有模型 {#recycling-existing-models}

用 `recycle` 传入一个已保存的模型，或用 `recycle_many` 传入同类型模型的迭代器。这两个方法可在 `count` 前后调用。模型池会传给嵌套关系工厂。解析上级时，工厂在同一连接和类型的候选模型中随机选取一个，缺少匹配项时创建新上级。

可多次调用，把不同类型的模型加入同一个构建器的回收池。空集合不会加入候选项。`has` 声明的子模型仍会新建，池中已有的子模型保留原归属。

单条或批量构建器都可用 `get_random_recycled_model::<Owner>()` 按模型类型查询复用池，无需访问数据库。返回模型借用或 `None`。关系解析仍按上级模型的连接筛选候选。

```rust
use openrust::database::eloquent::{Model, factories::Factory};

fn recycled_model<Child: Model, Owner: Model>(factory: &Factory<Child>) -> Option<&Owner> {
    factory.get_random_recycled_model::<Owner>()
}
```

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model, factories::Factory, relations::BelongsTo},
    seeder::SeederContext,
};

pub async fn reuse_owner<C: Model, P: Model>(
    context: &SeederContext<'_>,
    children: Factory<C>,
    owner: P,
    relation: BelongsTo<C, P>,
    owners: Factory<P>,
) -> DatabaseResult<Collection<C>> {
    children.r#for(relation, owners).count(3).recycle(owner)
        .create_on(context.connection()).await
}
```

向 `has_attached` 或 `has_attached_named` 传入属性映射列表，即可按关联模型顺序设置中间表属性。关联工厂数量超过列表长度时会循环。用 `FactoryPivot::resolve` 根据已保存的父模型计算每次附加的属性。单个属性映射会应用于全部关联。 中间表序列也会在同一构建器的不同父模型和重复调用之间接续。

传入非空中间表属性序列时，未指定数量的关联工厂按序列长度生成模型。显式 `count(n)` 优先，包括零。共享属性和空序列默认生成一个关联模型。

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory, relations::BelongsToMany};

fn attach_with_pivot_count<P: Model, R: Model>(
    parents: Factory<P>,
    relation: BelongsToMany<P, R>,
    related: Factory<R>,
) -> Factory<P> {
    parents.has_attached(relation, related, vec![
        Attributes::from([("active".into(), true.into())]),
        Attributes::from([("active".into(), false.into())]),
    ])
}
```

中间表属性映射可以包含结构化值。JSON 字段可在共享映射或逐条映射中传入 `Value::Json`。通过自定义 Pivot 模型读取此字段时，在 `with_pivot` 中选择该列，并为它声明 JSON 转换。

```rust
use openrust::database::{
    Value,
    eloquent::{Attributes, Model, factories::Factory, relations::BelongsToMany},
};
use serde_json::json;

fn attach_json_pivots<P: Model, R: Model>(
    owners: Factory<P>,
    members: Factory<R>,
    relation: BelongsToMany<P, R>,
) -> Factory<P> {
    owners.has_attached(
        relation.with_pivot(["meta"]),
        members,
        vec![
            Attributes::from([("meta".into(), Value::Null)]),
            Attributes::from([("meta".into(), Value::Json(json!({"roles": ["editor"]})))]),
        ],
    )
}
```

可以传入已有模型、模型列表或 Eloquent 集合，直接附加这些模型。模型必须已持久化、具有关系所需的键，并属于该关系使用的连接。目标无效时，在写入本次附加的中间表记录前返回错误。
