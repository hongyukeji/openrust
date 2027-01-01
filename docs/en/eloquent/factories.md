# Eloquent: Factories

## Defining Model Factories

Use `Factory::new` to define the model’s default attributes. Implement `HasFactory` on the model if you want to call `Flight::factory()`. Generate a factory under `database/factories` with the command below, then supply the definition and rebuild.

See [Using Model Factories in Seeders](../database/seeding.md#using-model-factories) for the application entry point and selected database connection.

```sh
./artisan make:factory FlightFactory --model=Flight
```

### Typed Factory Definitions {#typed-factory-definition}

For a `#[model]` type, generate a named factory with `--typed`.

```sh
./artisan make:factory DeliveryFactory --model=Delivery --typed
```

Artisan writes `database/factories/delivery_factory.rs`. Fill in `definition` with the required model fields and rebuild. If you publish stubs, edit `stubs/factory.typed.rs.stub` to customize this template.

Apply `#[factory(Delivery)]` to a unit struct to generate `Delivery::factory()`. Its definition receives the application’s Faker and returns a typed creation input. States use the model’s own setters. Each row evaluates its definition and states when its creation or insertion operation is constructed.

Return `DatabaseResult<impl IntoCreate<Delivery>>` when a Faker formatter can fail. A definition error skips the row’s states and reaches the caller when it awaits the operation. The failed batch leaves no rows behind.

Within an application, `openrust::model::Faker::seed(42)` restarts the default locale’s model factory sequence. Each application has its own sequence. The `fake()` generator and the factory’s uniqueness history keep their existing state. Without an explicit seed, `#[openrust::test]` derives the seed from the test name. An explicit seed takes precedence.

Outside an application, `Faker::seed` panics. Use `Faker::seed_factory(42)?` to handle configuration errors explicitly.

Generate quantities with `fake.number(1_u16..=3)`, prices with `fake.decimal(10..=500, 2)` and ratings with `fake.float(1.0..=5.0)`. Decimal ranges require both endpoints and support up to 18 decimal places. Use `fake.pick(&states)` for a nonempty slice, `fake.alphanumeric(12)` for a code and `fake.postal_code()` for a localized postal code.

`fake.unique().number(1..=3)` and `fake.unique().word()` return values directly. Generation failure or an exhausted integer range causes a panic. Use `unique_with_reset(false)` to handle errors, or `unique_with_reset(true)` to clear the shared history.

`fake.unique_with_reset(false).number(1..=3)?` shares integer history across types and overlapping ranges. After repeated collisions it checks the remaining values and returns an error if the range is exhausted. `fake.unique_with_reset(false).alphanumeric(12)?` retries without extending the code. `postal_code()` shares its history with `postcode()`.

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

Use `count(n).sequence` to vary each row by its zero-based position. Await `create()` to run hooks and callbacks, or use `insert()` for a batch with existing or recycled owners. A typed factory passed as an owner in `create!` is evaluated only when the owner is needed.

Factory definitions and states reuse the same `PasswordHash` for a given password within one application. Explicit password overrides supplied after factory evaluation and ordinary model writes hash independently.

### Relationships in Typed Factories {#typed-factory-relationships}

Pass a belongs-to or morph-to method and an existing owner or owner factory to `for_`. A counted creation shares one owner produced by the factory. Another creation evaluates the owner factory again unless an existing or recycled owner satisfies the relationship.

Use `has` to create children in the parent’s transaction. Pass a single factory to a one-to-one relationship and a single or counted factory to a collection. A many-to-many relationship also accepts existing records and a tuple with shared or position-based join values. Each child’s async creation callback completes before the next child is written. A callback error rolls back the creation.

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

### Binding a Model to Its Factory {#factory-model-binding}

The attribute-based factory template implements `FactoryDefinition`. Its associated `Model` binds the factory to a model at compile time. `build.rs` generates module declarations for Rust factory files in `database/factories/` and its subdirectories. Subdirectories form nested modules, so a factory generated as `Fleet/FlightFactory` is available as `crate::database::factories::fleet::flight_factory::FlightFactory`. Implement `HasFactory` on the model to delegate `Flight::factory()` to the chosen factory. You can also call `FlightFactory::factory()` directly. The `configure` hook runs on each fresh builder before call-site states, which can override its defaults.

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

Use `FlightFactory::new(attributes)` or `FlightFactory::new_with_state(callback)` to register the initial state before `configure`. `FlightFactory::times(2)` starts a configured batch of two. On either builder, `model_name()` returns the bound Rust type name. `new_model(attributes)` constructs an unsaved model using its normal mass-assignment rules, without evaluating the factory definition or states.
Use `Factory::<Flight>::factory_for_model()` to obtain the factory bound by the model’s `HasFactory` implementation. The binding is explicit and uses the compiled model type.

For a nested factory such as `Fleet/FlightFactory`, Artisan infers the model in the corresponding `app::models::fleet` module. Pass `--model` or `-m` to choose another model. Declare the generated modules before compiling. The compiled association remains explicit through `FactoryDefinition::Model` and `HasFactory`.

Declare the generated modules before compiling. Make the model modules visible within the crate when a generated factory imports them, for example with `pub(crate) mod fleet;` and `pub(crate) mod flight;` in the respective module files. Write the `HasFactory` implementation alongside the generated factory if its module is private to `database`.

### Creating a declared model from a factory {#factory-create-target}

Call `create()` on a factory for a `#[model]` type to get the model’s typed creation builder. You can also pass the factory as the target of `create!`. The factory definition and states supply defaults. The explicit setters apply afterward, including relation setters. An explicit owner replaces a factory owner before it is generated. Add `quietly()` to suppress model events while keeping model hooks and factory callbacks.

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

The factory’s selected connection is used for the model and its relationships. The model, related writes, and factory callbacks run within the creation transaction.

`create()` takes ownership of the factory for one creation. Use `create_one(attributes)` or `create_on(connection)` to execute an operation while retaining the factory. A hand-written `Model` can select `openrust::database::eloquent::CreateBuilder<Self>` as its `Create` type.

Call `create()` inside the application scope. It evaluates the definition, including Faker, and applies the registered states immediately. The `create!` macro also evaluates a factory target when it builds the operation. Awaiting either builder resolves related rows, runs hooks and callbacks, and writes to the database. Fluent setters can still override generated attributes before the write.

Call `.recycle(carrier)` before awaiting the factory-backed builder to reuse the existing carrier, even when the carrier factory was provided inside `create!`. Pass a model, a model reference, a vector, or a slice. Nested factories use the same recycle pool and select models from their own connection.

### Factory Extensions {#factory-extensions}

Define an extension trait for reusable factory methods and import it where you build the factory. Rust resolves the method at compile time. In this example, `scheduled()` adds a state before `count(2)`, and the model chooses its factory through `HasFactory`. The table needs a `status` column.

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

### Localized Fake Data {#localized-fake-data}

The catalog below lists the supported formatters.

The [upstream Faker catalog](https://github.com/FakerPHP/Faker/tree/v1.24.1) is the reference for the formats described below.

Use `Factory::with_faker` to define generated model attributes. It reads `app.faker_locale` from the application owning the selected connection. Use `fake(Some("fr-FR"))` to select a locale explicitly, or `fake(None)` to use the current application. The Rust generator uses fake-rs data and exposes `name`, `safe_email`, `city`, and `sentence`. Unsupported locales use English data.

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


Within an application, `fake()` returns an `Arc<Faker>` shared by calls with the same normalized locale. Its `unique_with_reset(false)` history and timezone override carry across those calls. `unique_with_reset(true)` clears the shared history. Factories use a separate generator owned by the selected connection’s application, and batches and subsequent factory calls on that application share its history. If a formatter exhausts its values while constructing a batch, the batch returns an error before saving those models. Outside an application, `fake()` creates a fresh generator. Use `Faker::new` for an independent generator.

Use `reseed(2026)` to restart the random sequence on a generator. Reuse the locale, formatter order, and arguments to replay the same sequence. Supply fixed bounds to date formatters that otherwise use the current time. In concurrent code, give each task its own `Faker::new` if the sequence must be independent of task scheduling.

Pass `None` to reseed from fresh entropy. Seeded values use Rust’s random generators. Seeding leaves uniqueness history intact, so use `unique_with_reset(true)` separately when the history also needs to restart.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::Faker};

fn seeded_names() -> DatabaseResult<Vec<String>> {
    let faker = Faker::new("en-US")?;
    faker.reseed(2026);
    Ok((0..3).map(|_| faker.name()).collect())
}
```
Other built-in formatters include `first_name`, `last_name`, `free_email`, `user_name`, `street_name`, `postcode`, `phone_number`, `company`, and `word`. The same methods are available through `unique`. The selected locale supplies sample data where fake-rs has it.

Use `number_between(first, second)` for an inclusive integer range in either order. `random_digit()` returns 0 through 9, and `random_digit_not_null()` returns 1 through 9. `date_time_between(start, end)` takes explicit UTC date-times, samples at whole-second precision including both endpoints, and returns an error when the start second follows the end second. All four formatters support `unique`. The native `past(1.month())`, `future(1.day())`, `past_date(1.month())` and `future_date(1.day())` sample relative to the application UTC clock. Import `openrust::time::ToSpan` for the intervals. Use `between(start, end)` for whole-second timestamps and `date_between(start, end)` for calendar dates, including both endpoints. Invalid or reversed native ranges panic.

Timestamp sampling with `between`, `past`, and `future` stays within the requested interval. When the interval contains no whole second, the method returns its lower endpoint with fractional seconds preserved.

`random_digit_not(except)` excludes the supplied digit. `random_number(digits, strict)` uses a random width from one to nine when given `None`. Strict mode requires exactly the selected width. Non-strict mode also accepts zero digits and returns zero. Explicit widths above nine and strict zero digits return errors. Both methods support `unique`.

`random_float(decimals, min, max)` samples between the bounds and then rounds to the requested decimal place, with ties away from zero. Use `None` to choose a precision from zero to nine or to generate an upper bound. Reversed bounds are accepted. Rounding can move the result outside the original interval. Non-finite bounds return an error. Like PHP 8.5, the formatter keeps the sampled value when positive precision exceeds 308 or rescaling would overflow. Precision below −308 yields zero. `unique` treats positive and negative zero as the same result.

Use `unix_time(max)` to sample Unix seconds between the epoch and the specified endpoint, or `date_time(max)` to return a UTC date-time. With `None`, the endpoint is the current time. `date(format, max)` and `time(format, max)` accept Jiff format strings, default to `%Y-%m-%d` and `%H:%M:%S`, and return an error for invalid formats. `iso8601(max)` includes the effective time-zone offset. All five methods support `unique`.

To reuse a PHP DateTime format from the framework, call `date_with_php_format(format, max)` or `time_with_php_format(format, max)`. Both render in the effective time zone. For example, `Y-m-d` uses PHP tokens and `%Y-%m-%d` uses Jiff tokens. Each PHP variant shares `unique` history with its corresponding Jiff method.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn php_date_sample() -> DatabaseResult<String> {
    fake(None)?.date_with_php_format(r"Y-m-d\TH:i:sP", Some(jiff::Timestamp::UNIX_EPOCH))
}
```

Use `date_time_in_interval(date, interval)` to sample whole seconds between a UTC instant and that instant plus a signed Jiff `SignedDuration`. A negative duration samples backward. `None` defaults to 30 years ago for the instant and five days forward for the duration. Use `date_time_this_century(max)`, `date_time_this_decade(max)`, or `date_time_this_month(max)` to start 100 years, 10 years, or one month before now. `date_time_this_year(max)` starts at midnight on January 1 in the application time zone. The other calendar lookbacks and the omitted start of `date_time_in_interval` also use that time zone. When both interval inputs are omitted, the default five days are local calendar days. An explicit `SignedDuration` is elapsed time. All four use now when `max` is `None`, reject an end before the start, and normalize calendar overflow as upstream Faker does. All five methods support `unique`. Supply typed dates and durations in Rust. For an application-defined calendar interval, compute its endpoint and use `date_time_between`.

Use `am_pm(max)`, `day_of_month(max)`, `day_of_week(max)`, `month(max)`, `month_name(max)`, and `year(max)` to format parts of a sampled date in the effective time zone. The numeric month is zero-padded. The numeric day is also zero-padded except in `cs-CZ`. Czech, Turkish, Simplified Chinese, Traditional Chinese, and Georgian use local weekday and month names. Turkish and both Chinese locales also localize `am_pm`. `date_time_ad(max)` samples from upstream Faker’s 64-bit AD lower bound. These methods use the current time when `max` is `None`. `century()` samples Roman numerals from I through XXI. All support `unique`.

With `cs-CZ`, use `month_name_genitive(max)` for the genitive month and `formatted_date()` for a display string such as `16. listopadu 2003`. The day, month, and year are sampled independently, so the result may fall outside the calendar. Both methods support `unique` and return an error in other locales. Named Czech date calls use the same local date parts. `format("formattedDate", &[])` expands the three component formatters, including application overrides. The qualified `DateTimeExtension` retains its core English date parts and calendar-period defaults.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_date_sample() -> DatabaseResult<String> {
    fake(Some("cs-CZ"))?.unique_with_reset(false).formatted_date()
}
```

Use `timezone(country_code)` to sample an IANA time-zone identifier. Pass `None` for the full list, or a country code such as `Some("TW")` to restrict the candidates. Country codes are case-sensitive. Unknown codes return `None`. The data is bundled with the framework and uses IANA 2025b. The formatter also supports `unique`. You can parse the returned identifier and use it to convert a UTC date.

Date strings use the generator’s `set_default_timezone(Some(zone))` override, then `app.timezone` from the application or factory connection, then UTC. Pass `None` to clear the override and use `get_default_timezone()` to inspect it. Use `date_time_in_timezone(max, timezone)` for a typed zoned result, with `Some(zone)` taking precedence for that call. The date-time methods continue to return UTC instants. The generator override controls output formatting and leaves the application’s calendar boundaries in effect. Use `format("setDefaultTimezone", &[zone])` with IANA text or null to clear it. `format("getDefaultTimezone", &[])` returns the override as text or null. Both operate on the current generator. Named date-time results use RFC 3339.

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

Use the `InTimezone` variants of `date_time_ad`, `date_time_between`, `date_time_in_interval`, and the four `dateTimeThis…` methods when the result needs to retain its output zone. The two expression-based range methods have zoned variants too. An explicit zone controls the result only. Relative expressions keep using the application time zone unless the expression specifies its own. Zoneless calls return UTC. `unique` shares history by formatter and distinguishes named output zones, even when their UTC offsets match. A repeated local time in the same zone during a daylight-saving rollback counts as a repeat.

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

Use `date_time_between_expressions(start, end)` for PHP-style date expressions, such as `"-30 years"` and `"now"`. Both bounds use one reference time and the application time zone. An explicit zone in an expression takes precedence. A numeric end string is a Unix timestamp, and `"@-1"` is an explicit timestamp expression. When an endpoint fails to parse, this method uses Unix second zero, matching upstream Faker’s numeric use of PHP’s `false`. A start later than the end still returns an error. This method shares `unique` history with `date_time_between`.

For named zones in date expressions, use PHP’s spelling rules. For example, `America/New_York` and `Us/Eastern` are accepted. An uppercase first segment such as `US/Eastern` fails parsing. To select a fixed numeric offset in an expression, write it directly, such as `-05:00`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn date_expression_sample() -> DatabaseResult<i64> {
    let date = fake(None)?.resolve_date_max("2024-01-01 12:34:56 America/New_York")?;
    Ok(date.as_second())
}
```

Use `date_time_in_interval_expressions(date, interval)` for a PHP-style relative interval, such as `Some("+1 month")` or `Some("5 days ago")`. The end is calculated in the starting date’s time zone, using civil time across daylight-saving changes. The sampled instant is returned in UTC. Omitting the date uses 30 years ago, and omitting the interval uses five calendar days. The interval string accepts relative expressions and rejects absolute dates, times, and zone identifiers. It shares `unique` history with `date_time_in_interval`.

Use `resolve_date_max(expression)` to pass a PHP-style upper bound to any date formatter that takes `max`. Resolve once to share the same bound across calls, then pass it as `Some(max)`. Decimal and exponent-form numeric strings are truncated toward zero as Unix seconds. An empty string uses the current time. Date text uses the application time zone unless it specifies a zone. Invalid or out-of-range values return an error.

Use `unix_time_expression(max)` to sample Unix seconds directly from a string bound, including timestamps and expanded years outside Jiff’s date range. It shares `unique` history with `unix_time`. A malformed bound uses Unix second zero. Use `resolve_date_max` to validate an input before sampling. Parser limits and out-of-range values still return errors. Finite numeric strings beyond the signed 64-bit range saturate, and numeric strings that overflow to infinity resolve to zero, following PHP’s integer cast. Date-returning methods still require a bound representable by Jiff.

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

### Custom Faker Providers {#custom-faker-providers}

Build a `FakerProvider` with named Rust callbacks and install it with `add_provider`. Registration applies to that generator. A newer provider wins for a matching name regardless of ASCII case. `get_formatter` returns the callback resolved at the time of lookup. Later calls to `format` resolve again. Custom callbacks receive the active generator and a slice of `Value` arguments, and any error they return propagates to the caller.

Use `parse` to expand tokens such as `{{ code }}` from zero-argument scalar formatters. Unknown names return `UnknownFakerFormatter`. The named call supports registered formatters and the built-in defaults `address`, `city`, `company`, `company_en`, `email`, `first_name`, `free_email`, `last_name`, `name`, `phone_number`, `postcode`, `safe_email`, `user_name`, and `uuid`. The generator methods `parse`, `mime_type`, `file_extension`, `blood_type`, and `blood_rh` take precedence over providers in named calls. Typed calls such as `faker.name()` continue to use the built-in implementation. Use the generator you intend to customize, since `fake()` and factory definitions use separate generators.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::{Faker, FakerProvider}};

fn sample_provider() -> DatabaseResult<String> {
    let faker = Faker::new("en-US")?;
    faker.add_provider(FakerProvider::new().formatter("code", |_, _| Ok("sample".into())));
    faker.add_provider(FakerProvider::new().formatter("Code", |_, _| Ok("demo".into())));
    faker.parse("account-{{ code }}")
}
```

Use `unique_with_reset(reset).format(name, arguments)` to require a distinct result. As in upstream Faker, the caller’s spelling identifies the history, so `code` and `Code` have separate histories even when both resolve to the same formatter. Changing arguments or replacing the provider keeps the history for that spelling. Values retain their Rust types, so the integer `7` and the text `"7"` are distinct. Named and typed calls keep separate histories. `unique_with_reset(true)` clears both on that generator. Use the existing `optional` and `valid` closures to call `format` with a default or a predicate. A skipped optional call does not look up the formatter.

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


### Numeric and Pattern Formatter Arguments {#numeric-pattern-formatter-arguments}

Pass positional arguments to `format` or a callback from `get_formatter`. The numeric generator methods `number_between`, `random_digit`, `random_digit_not`, `randomDigitNotZero`, `random_number`, and `random_float` take precedence over providers. `boolean`, `latitude`, `longitude`, `random_digit_not_null`, `random_letter`, `random_ascii`, `numerify`, `lexify`, `bothify`, `asciify`, and `regexify` are provider defaults.

Omitted arguments use upstream Faker defaults. An explicit `Value::Null` retains the formatter’s null behavior where it differs from omission. For example, `number_between(7, null)` samples from zero through seven, and `numerify(null)` returns null. Use integer values for counts and percentages, boolean values for strict mode, numeric values for float bounds, and text values for patterns. Rust validates these types and rejects extra arguments for parameterized formatters.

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

### Formatter Extensions {#formatter-extensions}

Register extension methods with `add_extension` and resolve them with `ext(id)` or `format("Vendor\Package->method", args)`. Extension identifiers are case-sensitive. Method lookup ignores ASCII case. Qualified lookup goes directly to the extension. An unknown extension returns `UnknownFakerExtension`. A missing method on a registered extension returns `UnknownFakerFormatter`.

Built-in identifiers under `Faker\Extension\` cover `BarcodeExtension`, `BloodExtension`, `ColorExtension`, `FileExtension` (`mime_type`, `extension`, and `file_path`), `NumberExtension`, and `UuidExtension` (`uuid3`). Replacing an identifier replaces its method set. The named generator methods for numbers, barcodes, blood groups, and files use the registered extension. Typed Rust methods continue to use their built-in implementations. A handle or formatter obtained before replacement retains its resolved callbacks.

The qualified name also works in `parse` and `unique_with_reset(false).format(name, args)`. Pass it to `format` inside the existing `optional` and `valid` closures.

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

### Date, Version, and Temporary File Extensions {#date-version-file-extensions}

Use `DateTimeExtension` for `date`, `time`, `unix_time`, `date_time`, `date_time_ad`, `iso8601`, `am_pm`, `day_of_month`, `day_of_week`, `month`, `month_name`, `year`, `century`, and `timezone`. Date and time formats use PHP tokens. Bounds accept Unix seconds or supported date expressions. The named `date_time` and `date_time_ad` methods return RFC 3339 text with the chosen IANA time zone offset. Invalid zones return an error.

`VersionExtension` supports `semver(pre_release, build)`. Both flags default to false. Each true flag enables optional metadata. The prerelease label may include a numeric identifier. Build metadata uses a seven-character hash or a timestamp. `FileExtension->filePath` and `file_path()` create an empty temporary file and return its path. The caller removes the file when finished. File creation uses OS randomness and remains independent of the Faker seed.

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

The named date extension also exposes `date_time_between`, `date_time_in_interval`, and `dateTimeThisWeek`, `date_time_this_month`, `date_time_this_year`, `date_time_this_decade`, and `date_time_this_century`. Intervals accept relative date expressions and can run backward. Period methods start at the upstream calendar boundary and accept an optional end. These methods return RFC 3339 text. Date expressions use the application time zone, and the optional IANA time zone selects the output offset.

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

### Text Generation {#text-generation}

`words(count)` joins words with spaces. `sentence()` generates 4 to 10 words, `paragraph()` generates 3 to 6 sentences, and `paragraphs(count)` separates paragraphs with blank lines. `slug()` joins three lowercase words with hyphens.

Use `word_list(count)`, `sentences(count)`, and `paragraph_list(count)` for vectors of exactly that size. Their `AsText` variants join words or sentences with spaces and paragraphs with blank lines. Use `sentence_with_word_count(count, variable)` and `paragraph_with_sentence_count(count, variable)` for a fixed count or the same count variation rule as upstream Faker. The range-based `sentence_in(words)` remains available. `text(max)` uses a UTF-8 byte limit. Values below five or a limit that cannot fit a generated unit return an error. These methods support `unique`. Vocabulary comes from fake-rs and varies by locale.

Use `format` with `word`, `words`, `sentence`, `sentences`, `paragraph`, `paragraphs`, `text`, `real_text`, and `real_text_between`. The plural methods return JSON arrays, or join the samples as text when the second argument is true. Pass false as the second argument to `sentence`, `paragraph`, or `slug` to keep the count fixed. `password` accepts minimum and maximum lengths. Named Internet and user-agent methods reuse the existing generators.

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_named_text() -> DatabaseResult<(Value, Value)> {
    let faker = Faker::new("en-US")?;
    let sentence = faker.format("sentence", &[2.into(), false.into()])?;
    let slug = faker.format("slug", &[2.into(), false.into()])?;
    Ok((sentence, slug))
}
```

### Pattern Formatters {#pattern-formatters}

Use `numerify(Some(pattern))` to replace `#` with digits and `%` with nonzero digits. `lexify` replaces `?` with lowercase ASCII letters. `bothify` expands all three and replaces each `*` with a digit or lowercase letter, with equal probability for the two classes. `asciify` replaces `*` with printable ASCII from `!` through `~`. Other characters are preserved. Pass `None` to use the upstream Faker default pattern. `random_letter()` and `random_ascii()` return individual Rust characters. All six methods support `unique`.

Use `regexify(pattern)?` to generate a sample from a basic regular expression. It accepts optional slash delimiters and outer anchors, literals, ASCII classes and ranges, `\d`, `\w`, dots, ordinary groups, alternatives and bounded repeats. As in upstream Faker, `*` and `+` choose a per-pattern upper bound from one through nine. Invalid syntax, unsupported features such as lookarounds and backreferences, and oversized generation return errors. `unique_with_reset(false).regexify(pattern)?` deduplicates generated strings.

### Collection Sampling {#collection-sampling}

Use `random_element(values)` to borrow one item or get `None` from an empty slice. `random_key(values)` returns its zero-based position. To choose from map keys or enum variants, pass a slice of the keys or variants to `random_element`. With `random_elements(values, count, allow_duplicates)?`, use `Some(n)` for a fixed count or `None` for a random count from one through the slice length. With replacement disabled, each position is selected at most once. Equal values at different positions can still appear together. A zero count returns an empty vector. A nonzero sample requires a nonempty slice, and sampling without replacement rejects counts above its length.

Use `shuffle_array(values)` to return a shuffled clone and `shuffle_string(value)` to shuffle Unicode scalar values. `boolean(None)` uses a 50% chance of true. Pass `75` or `Some(75)` for a 75% chance. These methods support `unique`, which compares JSON-serialized values for generic samples and shuffled arrays. Percentages above 100 count as 100%.

Named `random_element`, `random_elements`, `random_key`, `shuffle`, `shuffle_array`, and `shuffle_string` accept runtime values through `format`. Supply `Value::Json` arrays or objects for collections. Sampling values and shuffling collections return JSON arrays for multi-value results. `random_key` returns a numeric array index or a JSON object’s key as text. An empty `random_element` or `random_key` returns null. Omitting the count for `random_elements` selects one element, while an explicit null selects a random positive count from a nonempty collection. `shuffle_string` uses UTF-8 code points. `passthrough` returns the supplied `Value` with its type intact.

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

### Locale, Country and Currency Samples {#locale-and-code-samples}

Use `country_code()` for an owned two-letter ISO country code from the built-in Faker catalog. For the older catalog or a borrowed `&'static str`, use `provider_country_code()`. These two typed methods share uniqueness history. The named `format("countryCode", &[])` uses the provider catalog and follows the named formatter’s separate uniqueness rules.

Use `language_code()`, `country_iso_alpha3()`, `currency_code()`, and `emoji()` for fixture values from the pinned Faker catalog. The sample catalog includes historical identifiers. `random_locale()` samples a locale identifier such as `en-GB` or `zh-Hant` and corresponds to the upstream `locale` formatter. `faker.locale()` reads the configured generator locale. These catalogs support unique generation and named formatting.

Use `toLower` and `toUpper` through `format` to convert UTF-8 text with Unicode case rules. An omitted argument yields an empty string.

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

### Digest Samples {#digest-samples}

Use `md5()`, `sha1()`, and `sha256()` to generate lowercase hexadecimal fixture values of 32, 40, and 64 characters. Like upstream Faker, each formatter hashes the decimal text of a random integer from 0 through 2,147,483,647. All three support `unique` and are intended for test and seed data.

### Network Address Samples {#network-address-samples}

`ipv4()` samples hosts 1 through 254 in `192.0.2.0/24`, `198.51.100.0/24`, or `203.0.113.0/24`. `ipv6()` uses the `2001:db8::/32` documentation range and returns eight uncompressed lowercase groups. Use `provider_ipv4()` for the FakerPHP ranges `1.0.0.0`–`127.255.255.255` and `128.0.0.0`–`255.255.255.254`, which include private and special-use addresses, and `provider_ipv6()` for the full IPv6 range. `local_ipv4()` selects among `10/8`, `172.16/12`, and `192.168/16`. `mac_address()` returns six uppercase two-digit octets separated by colons. These formatters also work through `unique_with_reset(false)`.

### Domains, URLs and Slugs {#domain-url-slug-samples}

`url()` returns a `String` such as `https://dolor.example.com`. Use `provider_url()?` for the FakerPHP HTTP and HTTPS templates with optional `www`, slug and `.html`. `domain_word()?` transliterates a surname to lowercase ASCII, and `domain_name()?` joins it with a suffix from `tld()`. Locale data and transliteration can differ from FakerPHP's ICU or fallback mappings. If the surname yields no usable characters, the domain and provider URL formatters return an error. `slug_with_word_count(count, variable)` joins generated words with hyphens. Pass `None` for six base words, `Some(0)` for an empty result, or `false` for an exact count.

### Email and Password Samples {#email-and-password-samples}

`email()` returns a `String` with two name components at `example.com`, `example.org`, or `example.net`. Use `provider_email()?` for general addresses from the locale's FakerPHP templates, or `company_email()?` for an address on a generated domain. The simplified Chinese provider uses its free-provider list. `safe_email()` pairs a username with a reserved domain, and `free_email()` uses a localized provider domain. Use `safe_email_domain()` or `free_email_domain()` for just the domain. `password(min, max)?` samples printable ASCII from `!` through `~`, with inclusive bounds in either order and defaults of 6 and 20.

Named calls such as `format("email", &[])` retain the FakerPHP provider behavior for `email`, `url`, `ipv4`, and `ipv6`. The corresponding typed native and provider methods share uniqueness history through `unique_with_reset(false)`.

### Regional URL Templates {#regional-url-templates}

`provider_url()` with `ne-NP` uses the pinned HTTP templates, which can add a `www` prefix, a `.np` suffix, or a path. `company_url()` with `uk-UA` returns the original Cyrillic company label with an optional hyphenated suffix. The label has no scheme or domain suffix. Both formatters support `unique_with_reset(false)`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_url_sample() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("ne-NP"))?.provider_url()?, fake(Some("uk-UA"))?.company_url()?))
}
```

### Regional Domains and Email {#regional-domains-and-email}

Use `tld()` and `free_email_domain()` to sample the pinned Internet catalogs. Repeated entries retain their upstream weight. `domain_name()` uses the Romanized surname catalog in Saudi Arabia, Jordan, Egypt, Iran, Korea, and Japan. Other locales use `domain_word()` followed by a suffix. General email in Nepal uses two company, one free-provider, and three company-with-`.np` template slots. Direct `company_email()` uses the ordinary domain there.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_email_sample() -> DatabaseResult<String> {
    fake(Some("ne-NP"))?.unique_with_reset(false).provider_email()
}
```

### Regional Usernames {#regional-usernames}

`user_name()` uses upstream Faker’s romanized name catalogs in Saudi Arabia, Jordan, Egypt, Iran, Korea, and Japan. Lithuanian templates pair names and surnames from the same gender group. Simplified Chinese uses the pinned Lorem word list and includes an underscore template. The same generator supplies the local part for `safe_email()` and `free_email()`. The general path uses Rust transliteration. When transliteration leaves only separators, it generates a letter so the username and email APIs remain infallible.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn username_sample() -> DatabaseResult<String> {
    fake(Some("lt-LT"))?.unique_with_reset(false).user_name()
}
```

The same six regional Internet providers expose `first_name_ascii()` and `last_name_ascii()` for direct sampling from their name catalogs. They preserve the stored spellings and share those catalogs with usernames and domains. These formatters support `unique()` and return an error for other locales.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ascii_name_sample() -> DatabaseResult<(&'static str, &'static str)> {
    let faker = fake(Some("ar-EG"))?;
    Ok((faker.unique_with_reset(false).first_name_ascii()?, faker.last_name_ascii()?))
}
```

### Phone and IMEI Samples {#phone-and-imei-samples}

`phone_number()` returns a fictional number such as `(412) 555-0187`, with the local number in `555-0100` through `555-0199`. Use `provider_phone_number()` or `format("phoneNumber", &[])` for the pinned Faker regional display templates. Locales without a PhoneNumber provider use the US display templates. Bangladesh uses Bangla digits, and Vietnamese subscriber length follows the selected area code. Use `unique().phone_number()` for a distinct fictional sample. The fallible `unique_with_reset(false)` modifier also exposes `provider_phone_number()`; the two typed methods share their history.

Brazil provides `phone_number_cleared()` for digits-only samples. `e164_phone_number()` uses the pinned international templates and regional overrides to return a plus sign followed by digits. `imei()` returns 15 digits, including the Luhn check digit. These methods support the fallible uniqueness modifier.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn display_phone_sample() -> DatabaseResult<(String, String)> {
    let bangladesh = fake(Some("bn-BD"))?;
    let brazil = fake(Some("pt-BR"))?;
    Ok((bangladesh.provider_phone_number(), brazil.unique_with_reset(false).phone_number_cleared()?))
}
```

### Regional mobile, landline, and extension samples {#regional-phone-samples}

Use `mobile_number()` and `fixed_line_number()` for the regions that expose those formatters. Malaysia also provides `mobile_number_with_options(country_code_prefix, formatting)` and `fixed_line_number_with_options(country_code_prefix, formatting)`. Its default includes the country prefix and separators. Brazil provides `cellphone_number(formatted)` and `landline_number(formatted)`, with formatting enabled by default. Hong Kong provides `landline_number(None)`, Korea uses `cell_phone_number()`, and Greece retains `mobile_phone_number()`.

Use `phone_number_with_extension()` for the US or Canadian PhoneNumber provider. The same US extension and E.164 behavior applies when the chosen locale lacks a PhoneNumber provider and falls back to `en-US`. Regional methods return an error when unavailable. Each supports `unique()`.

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

Use the same formatter names with `format` or `unique().format`. Malaysian mobile, fixed-line, and VoIP formatters accept the country-prefix and formatting flags in that order, both enabled by default. Brazilian cellphone, landline, and subscriber formatters accept one formatting flag. Named calls take booleans, and a supplied null disables that option. Provider availability follows the corresponding typed method.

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

### Toll-free, service, and VoIP samples {#phone-service-samples}

Use `toll_free_phone_number()` for US, Canadian, German, and Romanian formats. Locales without a PhoneNumber provider inherit the US formatter. Greece, New Zealand, South Africa, and Spain use `toll_free_number()`. Singapore provides `toll_free_line_number()`, `toll_free_international_number()`, and `premium_phone_number()`. France provides `service_number()`, Romania provides `premium_rate_phone_number()`, and Greece provides `personal_number()`, `shared_cost_number()`, and `premium_rate_number()`.

Singapore and Malaysia provide `voip_number()`. Malaysia also supports `voip_number_with_options(country_code_prefix, formatting)`. Its default includes the country prefix and separators. The formatters support `unique()` and return an error when the selected provider lacks the method.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn phone_service_sample() -> DatabaseResult<(String, String)> {
    Ok((
        fake(Some("en-SG"))?.unique_with_reset(false).toll_free_line_number()?,
        fake(Some("ms-MY"))?.voip_number_with_options(false, false)?,
    ))
}
```

### Regional phone components {#regional-phone-components}

Use `area_code()`, `exchange_code()`, and `toll_free_area_code()` to sample supported phone components. The values are strings, so leading zeros are preserved. Finland provides local and international area code variants. Its `number_format()` returns a mask with placeholders. Brazil provides `cellphone(formatted)`, `landline(formatted)`, and `phone(formatted)` for subscriber numbers without an area code. These formatters also support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn phone_component_sample() -> DatabaseResult<(String, String)> {
    Ok((
        fake(Some("en-CA"))?.unique_with_reset(false).toll_free_area_code()?,
        fake(Some("pt-BR"))?.cellphone(Some(false))?,
    ))
}
```

### Barcodes and ISBNs {#barcode-samples}

Use `ean8()`, `ean13()`, `isbn10()`, and `isbn13()` for checksum-valid sample codes. The returned strings preserve leading zeros. ISBN-10 can end in `X`; ISBN-13 starts with `978` or `979`. Each formatter has its own `unique` history.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn catalog_codes() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en"))?;
    Ok((faker.ean13(), faker.unique_with_reset(false).isbn13()?))
}
```

### File Samples {#file-samples}

`uuid()` now generates UUID v4. Use `uuid3()` for the previous version 3 samples. `ulid()` combines the application clock in milliseconds with 80 random bits. To reproduce a ULID, fix both the clock and the seed. All three support `unique_with_reset(false)`.

`mime_type()` samples a MIME type from the pinned Faker catalog. `file_extension()` samples a MIME group and returns one of its extensions without a dot. Both support `unique`, as does the version 3 `uuid3()` formatter. `file(source_directory, target_directory, full_path)` copies a readable file from the top level of an existing directory to another existing directory. Its generated name retains the source extension. Rust uses explicit paths and returns an I/O error if copying fails.

```rust
use std::{io, path::{Path, PathBuf}};
use openrust::database::eloquent::factories::Faker;

fn copy_sample(faker: &Faker, source: &Path, target: &Path) -> io::Result<PathBuf> {
    faker.file(source, target, false)
}
```

Use `format("file", arguments)` for the same copy through named dispatch. Pass source path, target path, and whether to return the target path or just the basename. Paths are UTF-8 text. Omitted paths use the system temporary directory. The source and target must resolve to different existing directories. File errors propagate through `DatabaseResult`.

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn copy_named_sample(source: &str, target: &str) -> DatabaseResult<Value> {
    let faker = Faker::new("en-US")?;
    faker.format("file", &[source.into(), target.into(), false.into()])
}
```

### Placeholder Images {#placeholder-images}

`format("imageUrl", arguments)` accepts width, height, category, randomize, word, grayscale, and format in that order. `get_formats` and `get_format_constants` return JSON. Use `format_async("image", arguments).await` to download. It accepts directory, width, height, category, full path, randomize, word, grayscale, and format. A remote failure returns null, and a local I/O failure returns an error.


Use `image_url(&ImageOptions)` to build a upstream Faker placeholder URL. The defaults are 640 × 480 PNG with randomized text and background. JPG and JPEG are also supported. `image(directory, full_path, options).await` downloads from the provider, using the system temporary directory when omitted. A failed HTTP request or interrupted response returns no path. Invalid options and local write failures return an I/O error.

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

### Regional Identity Samples {#regional-identity-samples}

Named identity methods accept civil dates as `YYYY-MM-DD` text and keep the locale-specific argument order. For example, `pesel` accepts a birth date followed by sex, and `nik` accepts gender followed by a birth date. Named checks such as `tc_no_is_valid` accept the identifier as text.

Named `cnp` accepts gender, a full or partial birth date, county, and residency. The second `my_kad_number` argument accepts a formatting flag or a custom separator. Taiwanese `vat` returns an integer, and `calculate_modulus97` returns a two-digit string.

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


Use `ssn()` with `en-US`, `nino()` with `en-GB`, and `personal_identity_number(gender)` with `zh-TW` or `zh-Hant`. The US and British methods use the pinned Faker ranges and prefix rules. The Taiwanese method computes the check digit and accepts `Some("male")`, `Some("female")`, or `None` for a random gender code. These methods generate test data, return an error for unsupported locales, and support `unique`.

The `ssn()` formatter also supports `th-TH`, `de-AT`, and `is-IS`. Thai uses the same upstream Faker format as US English. Austria and Iceland generate a date within the past 100 years and calculate the check digit. With `de-AT`, use `ssn_with_birthdate(Some(date))` to pass a `jiff::civil::Date`, or `None` to sample a date. Both SSN methods share the `unique` history.

`personal_identity_number(gender)` also supports `lt-LT`, `lv-LV`, `fi-FI`, `nb-NO`, `sv-SE` and `pl-PL`. The first five accept a civil date through `personal_identity_number_with_birthdate(birthdate, gender)`. Lithuania accepts a serial prefix through `personal_identity_number_with_serial(birthdate, gender, serial)`. Poland uses the identity card format. The pinned Norwegian provider generates two random trailing digits.

For `pl-PL`, use `pesel(birthdate, sex)` for an 11-digit PESEL. Pass a `jiff::civil::Date` from 1800 through 2299, or `None` to sample a birth date. `Some("F")` selects an even sex digit. `Some("M")` and `None` select an odd digit as in upstream Faker. `taxpayer_identification_number()` generates a 10-digit NIP. Both methods calculate check digits and support `unique`.

For `pt-BR`, use `cpf(formatted)`, `rg(formatted)`, and `cnpj(formatted)`. Pass `None` for the default punctuation or `Some(false)` for digits only. RG follows the pinned São Paulo provider, with a numeric check digit. CNPJ uses branch `0001`. All three methods support `unique`.

Use `dni()` with `es-ES` for eight digits and a modulo-23 check letter, or with `es-PE` for eight digits. The Peruvian `ruc(is_natural_person)` defaults to the `20` prefix and uses `10` for `Some(true)`. The pinned provider appends nine random digits. Use `licence_code()` for a driving licence category from `es-ES` or `en-ZA`. These methods support `unique`.

Use `id_number()` with `nl-NL`, `en-ZA`, `ar-SA`, or `mn-MN`. South Africa also accepts a civil date, citizenship flag and gender through `id_number_with_birthdate(birthdate, citizen, gender)`. With `ar-SA`, `national_id_number()` fixes prefix `1` and `foreigner_id_number()` fixes prefix `2`. With `ar-EG`, use `national_id_number_with_gender(gender)` to control the registration parity, or `national_id_number()` for the default. The Egyptian provider generates its last digit randomly. The Mongolian `alphabet()` returns one Cyrillic character. The Egyptian `governorate_id()` returns a two-character code. These methods support `unique`.

Use `passport_number()` with `lt-LT` for eight digits or `lv-LV` for two lowercase letters followed by seven digits. `tc_no()` samples the pinned Turkish formatter. The generator permits a leading zero and preserves the upstream signed remainder, which can produce a minus sign in the suffix. `Faker::tc_no_checksum(prefix)` requires nine ASCII digits. `Faker::tc_no_is_valid(number)` compares a two-character suffix and returns an error for malformed prefixes. Both generators support `unique`.

Use `ein()` with `en-US` for a two-digit provider prefix and a seven-digit suffix. With `ru-RU`, `inn10(area)` and its legacy name `inn(area)` generate a ten-digit INN. Pass `None`, an empty string, or zero to sample an area from 01 to 91. An explicit area must represent a number from 1 to 99 using ASCII digits. `kpp(inn)` uses the first four digits of an INN and appends `01001`. A missing or short input samples a fresh INN. Use `Faker::inn10_checksum` on a nine-digit prefix and `Faker::inn10_is_valid` on a complete number. All four generators support `unique`.

Use `siret(None)` with `fr-FR` for a French establishment identifier formatted as 3–3–3–5 digits. Pass `Some(false)` for the compact form. The nine-digit SIREN prefix and the full fourteen-digit identifier each have a Luhn check digit. With `pl-PL`, `regon()` generates a nine-digit business register number and `regon_local()` extends a valid REGON prefix to fourteen digits. Both use a weighted modulo-11 check digit, mapping a remainder of 10 to zero. All three generators support `unique`.

Use `ico()` with `cs-CZ` for an eight-digit Czech business number with a check digit. With `da-DK`, `cvr()` returns eight digits and `p()` returns ten. With `is-IS`, `vsk()` returns five digits. The Danish and Icelandic formats start with a nonzero digit and follow the upstream sample masks. All four generators support `unique`.

With `ar-SA`, `company_id_number()` generates a ten-digit Saudi company ID beginning with `700`. With `ar-EG`, `company_tax_id_number()` returns ten digits and `company_trade_register_number()` returns seven. The Egyptian formats may start with zero. All three append a Luhn check digit and support `unique`.

With `kk-KZ`, `business_identification_number(date)` returns a twelve-digit BIN. Pass a civil registration date to set its year and month, or `None` to sample a date from the start of this year through now. With `en-ZA`, `company_number()` samples a registration year from the last fifty years through now and returns `YYYY/NNNNNN/TT`. Both support `unique`.

With `zh-Hant`, `taiwan_vat()` returns the Taiwanese eight-digit sample as an integer. The existing `vat(...)` interface also accepts this locale and returns those digits as a string, without a country prefix. With `el-GR`, `doy()` samples one of 21 tax offices and `object()` samples one of 19 business activities. Each formatter supports `unique`.

For `en-US`, `fr-FR`, `it-IT`, and `pl-PL`, `company()` follows the upstream Faker name templates and `company_suffix()` samples the corresponding suffix list. Polish company names also use the pinned Polish surname lists and organization prefixes. The other three use the pinned Person surname catalogs. Locales without a pinned company template use the existing fake-rs company data and fallback. Both methods support `unique`.

For `zh-Hans`, `zh-Hant`, `ja-JP`, and `ko-KR`, `company()` follows the corresponding upstream Faker templates. `company_prefix()` samples a prefix in these four locales and `pl-PL`. Use `company_modifier()` or `company_en_suffix()` with `zh-Hant` to sample a Taiwanese company modifier or English suffix. These three methods return an error for unsupported locales and support `unique`. Japanese company names use the pinned Japanese surname catalog. Japanese `company_suffix()` returns the inherited `Ltd`, while the company name template uses a prefix.

With `ar-EG`, `ar-JO`, and `ar-SA`, company names use the pinned Arabic prefixes, regional surnames and suffixes. The Egyptian templates also use city names. The generators preserve spaces in the suffix catalog. All three locales support `company_prefix()` and `company_suffix()` with `unique`.

With `de-DE`, `de-AT`, `de-CH`, and `cs-CZ`, `company()` uses the pinned regional surnames, templates, and suffixes. Czech names always include a suffix and can join two surnames with a space, hyphen, or `a`. The three German-language providers also generate names consisting of a surname alone. `company_suffix()` supports `unique` and preserves the original suffix spellings and sampling weights.

With `da-DK`, `is-IS`, `fi-FI`, `sv-SE`, and `nb-NO`, `company()` uses the pinned regional name and suffix catalogs. The templates retain their original conjunctions, punctuation, and sampling weights. Use `company_suffix()` to sample just the suffix. Both methods support `unique`.

For `es-AR`, `es-ES`, `es-PE`, `es-VE`, `pt-BR`, and `pt-PT`, `company()` uses the pinned regional surnames and company templates. `company_suffix()` uses the corresponding suffix catalog, including `Ltda.` in Brazil and `Lda.` in Portugal. `company_prefix()` also supports Spain and Venezuela. All three methods support `unique`.

With `nl-NL`, `company()` combines product and shop terms or a trade followed by a surname. It can append a Dutch company suffix. With `nl-BE`, it uses a Belgian surname with an optional Belgian suffix. Dutch surnames retain their original capitalization, including particles such as `van`. Both locales support `company_suffix()` and `unique`.

With `hr-HR`, `sk-SK`, and `hu-HU`, `company()` uses the pinned regional name lists and templates. Croatian names can use a trade prefix or a suffix, and `company_prefix()` returns a Croatian trade prefix. Slovak templates retain the hyphen and the literal `and`. Hungarian names can consist of a surname alone. All three support `company_suffix()` and `unique`.

With `el-GR`, `company()` uses a Greek surname followed by a legal suffix. With `me-ME`, it combines names and legal types from the pinned Montenegrin catalogs. Use `company_name()` and `company_type()` to sample those components. Montenegrin `company_suffix()` returns the inherited `Ltd`. All four methods support `unique`.

With `en-GB` or `en-ZA`, `company()` combines a regional surname with the inherited `Ltd` suffix. With `el-CY`, it combines a surname with a Cypriot legal suffix or joins two surnames with a hyphen. `company_suffix()` and `unique` are available in all three locales.

With `fr-BE`, `fr-CA`, `fr-CH`, and `it-CH`, `company()` uses the pinned regional surnames and templates. French Canada inherits the French company suffixes. The two Swiss providers use their own suffixes, including `Sàrl` in French and `Sarl` in Italian. Both `company()` and `company_suffix()` support `unique`.

For `lt-LT`, `sl-SI`, and `tr-TR`, `company()` uses the pinned regional templates. Lithuanian legal designations precede the name, Slovenian sole-proprietor names end in `s.p.`, and Turkish templates can include a business field. Use `company_field()` with `tr-TR` for a field on its own. It also supports `unique`.

With `ru-RU` and `kk-KZ`, company names combine a legal prefix with name elements and an optional name ending. Use `company_name_element()` and `company_name_suffix()` to sample those parts. `company_suffix()` still returns the inherited `Ltd`. With `uk-UA`, `company_name()` samples the base name, and `company()` can add a prefix, quoted name, or hyphenated suffix. The regional formatters support `unique`.

With `fa-IR`, `he-IL`, `hy-AM`, and `ka-GE`, `company()` uses the pinned regional templates and catalogs. Iranian companies can include a prefix and a business field. In this locale, `contract()` samples an employment contract type. Georgian company names use a prefix, name elements, and a name ending, which can also be sampled individually. These methods support `unique`.

With `bn-BD`, `company()` combines a catalog name and type, also available from `company_name()` and `company_type()`. Indonesian companies (`id-ID`) use a legal prefix and one or two surnames, with an optional suffix. Malaysian companies (`ms-MY`) use a catalog name or an industry and a regional name. The suffix sampler preserves the upstream weights. Use `company_name()` and `industry()` independently. Thai companies (`th-TH`) use a local surname and the inherited `Ltd` suffix. Use `slogan()` for a three-part Thai slogan. These formatters support `unique`.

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

### Taiwanese English Company Names {#taiwanese-english-company-names}

With `zh-TW` or `zh-Hant`, `company_en()` looks up `lastNameEn` on the same generator. Register a formatter that returns text to enable it. Without a registration, the default missing formatter error is preserved. Use `company_en_with_last_name` to supply a fallible Rust closure for the surname formatter. The closure runs once per surname in the selected template. The `unique` variants share the `company_en` history.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn taiwanese_company_sample() -> DatabaseResult<String> {
    fake(Some("zh-Hant"))?
        .unique_with_reset(false)
        .company_en_with_last_name(|| Ok("Lin".into()))
}
```

### Job Titles {#job-titles}

Use `job_title()` for a profession from the locale’s Company provider. Dedicated lists are available for `de-DE`, `en-US`, `fr-FR`, `id-ID`, `nb-NO`, `nl-NL`, `ru-RU`, `sv-SE`, `tr-TR`, and `uk-UA`. Belgium, Canada, and Switzerland use the French catalog for their French locales. A locale whose Company provider inherits the base job format yields a single Lorem word. A locale without a Company provider uses the US catalog. Use `unique_with_reset(false).job_title()` to avoid repeats.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn job_title_sample() -> DatabaseResult<String> {
    fake(Some("id-ID"))?.unique_with_reset(false).job_title()
}
```

### Biased Sampling and Modifiers {#faker-biased-and-modifiers}

Use `biased_number_between(min, max, function)?` to sample an inclusive integer range. Pass `None` for the defaults of 0, 100, and a square-root curve. A custom curve takes a number in [0, 1) and returns a probability between 0 and 1. Reversed ranges, invalid probabilities, and exhausted sampling return errors. The formatter supports `unique`. For a named `biased_number_between` call, supply the minimum and maximum and optionally the string `"sqrt"`. Pass custom curves as closures to the typed method.

Use `optional(weight, default, generate)?` to call a typed formatter or return the optional default. The default weight is 0.5. Values above one use upstream Faker percentage interpretation. Use `valid(predicate, max_retries, generate)?` to reject samples until the predicate passes. The default retry limit is 10,000. Both closures propagate formatter errors. Use `unique_with_retries(reset, max_retries)` to set the attempt limit on a handle that shares the Faker formatter history.

After ten consecutive repeats, `unique_with_reset(false)` numbers the next sample for names, usernames, email addresses, words, slugs, companies, phone numbers and URLs. For example, the first numbered word ends in `2`, and an email gets `.2` before `@`. `unique_with_retries` keeps the explicit limit and does not add numbers.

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

### Corpus-Based Text {#corpus-text-samples}

Use `real_text(max_nb_chars, index_size)?` or `real_text_between(min_nb_chars, max_nb_chars, index_size)?` to generate text from the pinned Faker corpus with a weighted Markov chain. Use `None` for the default maximum of 200, minimum of 160, or context size of two, respectively. The context size accepts one through five. For `real_text_between`, the output has more than the minimum and at most the maximum number of Unicode characters. Unsupported locales, including Simplified Chinese, use the upstream English fallback. Traditional Chinese and Japanese sample by character. Persian `real_text` uses the upstream byte limit. Its `real_text_between` returns a retry error because the corpus has no uppercase starting words. Both methods support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn corpus_sample() -> DatabaseResult<String> {
    fake(Some("zh-Hant"))?.real_text_between(Some(80), Some(120), Some(2))
}
```

### Sample HTML {#html-samples}

Use `random_html(max_depth, max_width)?` to generate an HTML document with a title, a sample login form and a random body subtree. Pass `None` for either limit to use four. A depth of one or less produces only the title and form. Width bounds each random sibling draw. The generated form and links use reserved example domains. Numeric IDs are unique within each document, and `unique` tracks entire documents separately.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn html_sample() -> DatabaseResult<String> {
    let faker = fake(None)?;
    faker.random_html(Some(3), None)
}
```

### Blood Group Samples {#blood-group-samples}

Use `blood_type()` for A, AB, B or O, `blood_rh()` for the Rh sign, and `blood_group()` to sample both independently and join them without a separator. The same sample values are available in every locale. All three formatters support `unique` with separate histories.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn blood_samples() -> DatabaseResult<(&'static str, &'static str, String)> {
    let faker = fake(None)?;
    Ok((faker.blood_type(), faker.blood_rh(), faker.unique_with_reset(false).blood_group()?))
}
```

### Color Samples {#color-samples}

Use `hex_color()` for six-digit RGB hex, or `safe_hex_color()` for the pinned Faker range `#000000` through `#00ffff` with paired hex digits. `rgb_color()` and `hsl_color()` return comma-separated values, and their `AsArray` variants return three integers. `rgb_css_color()` and `rgba_css_color()` produce CSS strings. `safe_color_name()` and `color_name()` use the upstream Faker catalog for the resolved locale when available and fall back to the default catalog. All ten formatters support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn color_samples() -> DatabaseResult<(String, [u8; 3], &'static str)> {
    let faker = fake(Some("zh-Hant"))?;
    let unique = faker.unique_with_reset(false);
    Ok((faker.rgba_css_color(), unique.rgb_color_as_array()?, unique.color_name()?))
}
```

The same ten names work through `format` with the generator’s locale. Calling the built-in `ColorExtension` explicitly uses the default English name catalogs. Named RGB and HSL array methods return JSON arrays with three integer channels.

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

### Browser User Agents {#browser-user-agent-samples}

Use `user_agent()?` for a random browser sample. Select a specific format with `firefox()?`, `chrome()`, `internet_explorer()`, `opera()`, `safari()` or `msedge()`. The samples use the pinned Faker browser versions and platform tokens. Firefox samples a Gecko date in the application time zone. Use `mac_processor()`, `linux_processor()`, `windows_platform_token()`, `mac_platform_token()`, `linux_platform_token()` and `ios_mobile_token()` for individual tokens. All formatters support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn browser_samples() -> DatabaseResult<(String, String)> {
    let faker = fake(None)?;
    Ok((faker.user_agent()?, faker.unique_with_reset(false).msedge()?))
}
```

### Bank Identifiers {#bank-identifier-samples}

Use `iban(country_code, prefix, length)` for IBAN samples with a modulo 97 checksum. Pass `None` for a random country or supply a two-letter code. Known countries use the pinned Faker layouts. An unlisted code uses a numeric account body with the requested length, defaulting to 24 digits. The prefix replaces the beginning of that body and preserves leading zeros. Rust accepts uppercase ASCII letters and digits in the prefix and caps the account body at 30 characters. `swift_bic_number()` returns an 8- or 11-character sample. Both methods support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn bank_samples() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en"))?;
    let unique = faker.unique_with_reset(false);
    Ok((unique.iban(Some("DE"), "0012", None)?, unique.swift_bic_number()?))
}
```

### Regional Bank Accounts {#regional-bank-account-samples}

Use `bank_account_number(prefix, country_code, length)` to select the account format for the Faker locale. The supported IBAN aliases default to their own country and accept explicit overrides. The Egyptian provider always generates an Egyptian IBAN. US English, Malaysian Malay and Nepali generate domestic formats. For these four providers, pass `("", None, None)`. `bank_routing_number()` generates a nine-digit routing sample for `en-US`. `Faker::calculate_routing_number_checksum` reads the first eight digits and returns the check digit. Both generators support `unique`.

If a locale lacks a local Payment provider, it uses the US provider for domestic accounts and routing numbers. A local Payment provider that lacks either method returns an error for that method. Use `("", None, None)` for a fallback bank account. The legacy `at-AT` alias uses Austrian account and VAT formats.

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

### Financial Institutions {#institution-samples}

`bank()` uses the fixed locale catalog for `de-DE`, `el-CY`, `ka-GE`, `kk-KZ`, `ms-MY`, `pl-PL`, `pt-BR`, `ru-RU`, `th-TH`, `uk-UA`, and `zh-Hans`. Malaysian Malay also provides `local_bank`, `foreign_bank`, `government_bank`, `insurance`, and `currency_symbol`. Nepali provides `commercial_bank`, `development_bank`, `finance_company`, `micro_finance`, and `digital_wallet`. Both provide `swift_code()` from their respective catalogs. These formatters support `unique` and return errors for unsupported locales.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn institution_samples() -> DatabaseResult<(&'static str, String)> {
    let faker = fake(Some("ms-MY"))?;
    Ok((faker.foreign_bank()?, faker.unique_with_reset(false).swift_code()?))
}
```

### VAT Samples {#vat-samples}

Use `vat(None)` for the locale default and `vat(Some(false))` for compact output where the upstream provider accepts spacing. Supported locales are `bg-BG`, `de-AT`, `es-ES`, `fr-BE`, `nl-BE`, `fr-FR`, `en-GB`, `it-IT`, and `nl-NL`. For the UK, `vat_with_type` accepts `branch`, `gov`, and `health`; other values use the standard format. French VAT uses `siren`, and the Italian `vat_id` and Dutch `btw` aliases follow their own providers. The generators support `unique` and preserve their upstream sample rules.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn vat_samples() -> DatabaseResult<(String, String)> {
    let french = fake(Some("fr-FR"))?;
    let uk = fake(Some("en-GB"))?;
    Ok((french.unique_with_reset(false).vat(None)?, uk.vat_with_type(Some("branch"))?))
}
```

### Credit Card Samples {#credit-card-samples}

The credit card formatters generate vendor names, numbers with Luhn check digits, expiration dates and card details. Formatted numbers default to hyphen-separated groups. The `pt-BR` locale uses Brazilian vendor masks. Pass `true` for an expiration between now and 36 months ahead, or `false` for a date between 36 months ago and 36 months ahead. `credit_card_expiration_date_string` accepts Jiff directives and defaults to `%m/%y`; invalid formats return an error. All five formatters support `unique`.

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

### Postal Addresses and Titles {#address-and-title-samples}

Named address, person, and payment formatters use the generator’s locale. For example, use `prefecture` with Japanese, `postcode` with a Malaysian state key, or `last_name` with a gender on a provider that supports it. Region-specific methods return an error when their provider is unavailable. `credit_card_number` accepts type, formatting flag, and separator. `credit_card_details` returns a JSON object. `credit_card_expiration_date_string` accepts PHP format tokens, and `iban` accepts a country code, account prefix, and account length.

```rust
use openrust::database::{DatabaseResult, Value, eloquent::factories::Faker};

fn sample_named_regional() -> DatabaseResult<(Value, Value)> {
    let japanese = Faker::new("ja-JP")?;
    let prefecture = japanese.format("prefecture", &[])?;
    let iban = japanese.format("iban", &["DE".into(), "123".into(), 18.into()])?;
    Ok((prefecture, iban))
}
```


Use `street_address()` for a street line and `address()` for a complete address sample. The US, French, simplified Chinese and traditional Chinese forms follow their respective upstream Faker layouts. US English, Simplified Chinese, and Traditional Chinese use the pinned Faker city and street templates and address catalogs. Other locales may still use fake-rs components. Use `building_number()`, `secondary_address()`, `postcode()`, `state()`, and `state_abbr()` for individual fields. `title(Some("male"))` and `title(Some("female"))` select an honorific group. Use `title(None)` to sample either group. `title_male()` and `title_female()` select directly. These methods support `unique`.

Use `area()` with Simplified Chinese to sample a district, and `street()` with Traditional Chinese to sample the street stem. Taiwanese city samples combine a county or municipality with one of its own districts. Both direct formatters support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn taiwan_address_sample() -> DatabaseResult<String> {
    fake(Some("zh-Hant-TW"))?.unique_with_reset(false).address()
}
```

The `fr-FR` formatter uses the pinned city and street templates and country vocabulary. `street_prefix()` and `region()` sample the French catalogs. `department()` returns a pair of strings for the code and name, preserving leading zeroes and codes such as `2A`. `department_number()` and `department_name()` sample the corresponding field independently. For `zh-Hant-TW`, `random_chinese_number()` returns a digit from 一 to 九, and `random_number2()` and `random_number3()` return integers in the inclusive ranges 1–100 and 1–1000. All these methods support `unique`. The three Taiwanese number components also accept their method names through `format` and need no arguments.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn french_department_sample() -> DatabaseResult<(&'static str, &'static str)> {
    fake(Some("fr-FR"))?.unique_with_reset(false).department()
}
```

Belgian, Swiss, and Canadian French use their regional city, street, and postal layouts. Use `city_name()` for Belgium or Switzerland, `province()` for Belgium, and `canton()` for a Swiss code/name pair. `canton_short()` and `canton_name()` sample their field independently. The three providers inherit the French country, region, and department catalogs, while Swiss street prefixes override the inherited list.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn swiss_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("fr-CH"))?;
    Ok((faker.address(), faker.unique_with_reset(false).canton_short()?))
}
```

Canadian, Australian, and New Zealand English reuse the US Address catalogs where the pinned providers inherit them. Canada uses `province()`, `province_abbr()`, and a restricted postcode alphabet exposed by `random_postcode_letter()`. Australia uses its own state and postcode catalogs and offers `building_letter()`. New Zealand uses `region()` and four-digit postcodes. The regional methods support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn canadian_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("en-CA"))?;
    Ok((faker.address(), faker.unique_with_reset(false).province_abbr()?))
}
```

British English uses the fixed `en-GB` postcode catalog, city and street templates. The street line starts with a building number or with a separate `Flat` or `Studio` line. Use `county()` to sample the British county catalog. Both `postcode()` and `county()` support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn british_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("en-GB"))?;
    Ok((faker.address(), faker.unique_with_reset(false).county()?))
}
```

South African English uses its own province names, abbreviations, city suffixes, and four-digit postcodes. Ugandan English offers `city_name()`, `district()`, and `region()` and samples one- to five-digit postcodes. Nigerian English offers `county()` and `region()` and supports both spaced and unspaced five-digit postcodes. All these regional formatters support `unique`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ugandan_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("en-UG"))?;
    Ok((faker.address(), faker.unique_with_reset(false).district()?))
}
```

Singapore English uses inherited surname-based street names, local street suffixes, and six-digit postcodes. Full addresses use a street number or a block number and unit line. The pinned Faker provider returns literal patterns from `floor_number()` and `apartment_number()`, including in the full address. The regional formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn singapore_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en-SG"))?;
    Ok((faker.address(), faker.block_number()?))
}
```

Indian English uses local city, state, and locality catalogs. A full address ends with a six-digit postcode starting with 1–5. The street line uses a building and locality, optionally with a housing society. `area_suffix()` preserves leading spaces in the catalog, and the five locality and society formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn indian_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("en-IN"))?;
    Ok((faker.address(), faker.unique_with_reset(false).society_name()?))
}
```

Philippine English uses local provinces, cities and municipalities, with a four-digit postcode and optional apartment or suite. Use `municipality()` and `barangay()` for local fields. The independent `state()` and `state_abbr()` retain their inherited U.S. catalogs. Hong Kong English uses a street, village or estate on the first line, then the town and city. The inherited five-digit `postcode()` formatter is available separately. The regional formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn philippine_and_hong_kong_address_samples() -> DatabaseResult<(String, String)> {
    let philippines = fake(Some("en-PH"))?;
    let hong_kong = fake(Some("en-HK"))?;
    Ok((philippines.address(), hong_kong.address()))
}
```

Japanese addresses start with a seven-digit postcode, followed by two spaces, then the prefecture, city, ward, and street. A building name and number may follow. `postcode1()` and `postcode2()` return the three- and four-digit components. `prefecture()`, `ward()`, and `area_number()` are also available separately. These regional formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn japanese_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("ja-JP"))?;
    Ok((faker.address(), faker.unique_with_reset(false).prefecture()?))
}
```

Korean full addresses use a metropolitan city and borough, or a province and city, followed by the street name and building number. The inherited `street_address()` formatter puts the building number first. `postcode()` samples five digits separately. The regional `metropolitan_city()`, `province()`, and `borough()` formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn korean_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("ko-KR"))?;
    Ok((faker.address(), faker.unique_with_reset(false).metropolitan_city()?))
}
```

Vietnamese addresses use either a street, ward, and district within a city or province, or a building number and hamlet within a province. The second line names the city or province. The pinned ward templates can start with a hamlet prefix. The hamlet, ward, and district names and prefixes support `unique()`. `postcode()` generates the separate five-digit, six-digit, or 5–4 digit form.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn vietnamese_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("vi-VN"))?;
    Ok((faker.address(), faker.unique_with_reset(false).district_name()?))
}
```

Thai addresses use two lines. The first contains the building number and a road name made from a road prefix and a catalog entry. The second contains a name-based city followed by a comma and five-digit postcode. Building numbers can include a slash and leading zeroes. Sample a province separately with `province()`. The road prefixes and provinces support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn thai_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("th-TH"))?;
    Ok((faker.address(), faker.unique_with_reset(false).province()?))
}
```

Indonesian addresses place `No.` before the building number, use a five-digit postcode with a nonzero first digit, and end with a state abbreviation. Malaysian addresses keep the town, postcode, and state in the same region. Use `postcode_with_state("perlis")` for a specific upstream Faker state key. `postcode()` samples a region, and postcodes preserve leading zeroes. Malaysian building and township formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn indonesian_and_malaysian_address_samples() -> DatabaseResult<(String, String, String)> {
    let indonesia = fake(Some("id-ID"))?;
    let malaysia = fake(Some("ms-MY"))?;
    Ok((indonesia.address(), malaysia.address(), malaysia.postcode_with_state("perlis")?))
}
```

Bengali addresses use Bengali digits for the street number. The independent `postcode()` formatter uses ASCII digits with an optional four-digit extension. Nepali addresses join the city and one- or two-digit ward with a hyphen, then add the street name, district, and five-digit postcode. These regional formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn bengali_and_nepali_address_samples() -> DatabaseResult<(String, String)> {
    let bengali = fake(Some("bn-BD"))?;
    let nepali = fake(Some("ne-NP"))?;
    Ok((bengali.address(), nepali.address()))
}
```

Egyptian, Jordanian, and Saudi Arabic addresses place the street and city on separate lines. An apartment or building detail is optional. Jordanian city names can have a directional prefix, and the independent state formatters use the pinned U.S. state names and abbreviations. Egypt provides `governorate()` and `governorate_id()`, and Saudi Arabia provides `governorate()` and `subdivision()`. These regional formatters support `unique()`. The pinned Saudi provider has no city-prefix catalog, so a standalone `city_prefix()` uses the existing Rust fallback.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn arabic_address_samples() -> DatabaseResult<(String, String, String)> {
    Ok((fake(Some("ar-EG"))?.address(), fake(Some("ar-JO"))?.address(), fake(Some("ar-SA"))?.address()))
}
```

Persian addresses combine a city, street, and building name. A labeled ten-digit postcode can follow. Building and postcode prefix formatters can be called separately and support `unique()`. Hebrew addresses use two lines and five- or seven-digit postcodes. The street line ends with a space when the optional apartment or floor is absent.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn persian_and_hebrew_address_samples() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("fa-IR"))?.address(), fake(Some("he-IL"))?.address()))
}
```

Turkish addresses put the building number after the street name. The second line starts with a five-digit postcode, followed by a city from the 81-entry catalog. Street names use the pinned given-name and surname weights. Use `city_name()` to sample the city catalog directly, including through `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn turkish_address_sample() -> DatabaseResult<(String, &'static str)> {
    let faker = fake(Some("tr-TR"))?;
    Ok((faker.address(), faker.unique_with_reset(false).city_name()?))
}
```

Russian addresses use six-digit postcodes and sample cities and regions independently. Ukrainian addresses use five-digit postcodes and keep the city and region paired. Use `city_and_region()` to sample the pair, including through `unique()`. Kazakh addresses start with a six-digit postcode whose first digit is zero and put the street suffix after the street name.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ukrainian_address_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("uk-UA"))?;
    Ok((faker.address(), faker.unique_with_reset(false).city_and_region()?))
}
```

Polish postcodes use two digits, a hyphen, and three digits. Czech addresses may include a region line or a country line, and the building number can be omitted. Slovak postcodes use a space after the first three digits. The fixed Slovak address template emits the literal characters `\n` as separators.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn central_european_address_samples() -> DatabaseResult<(String, String, String)> {
    Ok((fake(Some("pl-PL"))?.address(), fake(Some("cs-CZ"))?.address(), fake(Some("sk-SK"))?.address()))
}
```

German, Austrian, and Swiss German addresses put the building number after the street name and the postcode before the city on the second line. Austria samples complete postcodes from its catalog. Swiss German street names can use a city stem. Use `street_suffix_short()` and `street_suffix_long()` for the regional suffixes. Swiss German `canton()` returns the abbreviation and German name from the same entry.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn swiss_german_address_sample() -> DatabaseResult<(String, (&'static str, &'static str))> {
    let faker = fake(Some("de-CH"))?;
    Ok((faker.address(), faker.unique_with_reset(false).canton()?))
}
```

Dutch addresses in the Netherlands and Belgium join a surname and street suffix, followed by the building number. Both locales sample complete postcodes from their own catalogs. Belgian Dutch preserves a leading space before the postcode on the second line. `city_name()` and `state()` sample the local city and province catalogs.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn dutch_address_samples() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("nl-NL"))?.address(), fake(Some("nl-BE"))?.address()))
}
```

Norwegian and Swedish addresses put the building number after the street name. Letter suffixes on building numbers are uppercase. Norwegian postcodes use four digits and may start with zero. Swedish postcodes use five digits with an optional space after the third digit. `street_suffix_word()` samples each locale’s standalone street suffix and supports `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn norwegian_and_swedish_address_samples() -> DatabaseResult<(String, String)> {
    Ok((fake(Some("nb-NO"))?.address(), fake(Some("sv-SE"))?.address()))
}
```

Danish addresses can append a floor and building side. Use `building_level()`, `building_side()`, and `kommune()` for the individual fields, including through `unique()`. Finnish addresses can include a three-digit apartment number and a region. Icelandic addresses use a three-digit postcode and can put an uppercase letter after the building number.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn nordic_address_samples() -> DatabaseResult<(String, String, String)> {
    Ok((fake(Some("da-DK"))?.address(), fake(Some("fi-FI"))?.address(), fake(Some("is-IS"))?.address()))
}
```

The Spanish Address providers cover Spain, Argentina, Peru, and Venezuela. Argentina uses province abbreviations in complete addresses. Peru preserves the literal ` # ` before the building number and the final space when the secondary address is absent. Venezuela can omit the postcode. The four locales share the country and autonomous community catalogs inherited from Spain. Use `community()` to sample a community, including through `unique()`.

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

Brazilian addresses place the postcode first and include the state abbreviation on the second line. Use `region()` and `region_abbr()` for the five Brazilian regions, including through `unique()`. Portuguese addresses use the pinned city list, four- or seven-digit postcodes, and optional building and floor details.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn portuguese_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("pt-BR"))?.address(), fake(Some("pt-PT"))?.address()])
}
```

Italian addresses include a five-digit postcode and province fields. The province name and abbreviation are sampled independently, as in upstream Faker. Swiss Italian addresses use four-digit postcodes, a fixed city list, and may use a lowercase letter in the building number. `canton()` returns the canton abbreviation and Italian name as a pair.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn italian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("it-IT"))?.address(), fake(Some("it-CH"))?.address()])
}
```

Greek addresses preserve two postcode formats, optional hyphenated building numbers, and the prefecture catalog available through `prefecture()`. Street names sample the masculine and feminine surname forms. Cypriot Greek addresses use four-digit postcodes and one of four city names. Their upstream street suffix is absent and appears as an empty string in Rust.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn greek_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("el-GR"))?.address(), fake(Some("el-CY"))?.address()])
}
```

Romanian and Moldovan Romanian addresses preserve four street layouts, including optional block, stairwell, floor, and apartment fields. Romanian addresses include a county and a six-digit postcode. Moldovan Romanian addresses use a four-digit postcode. The numeric floor and apartment fields can contain a leading zero. Use `block()`, `block_segment()`, `floor()`, and `apartment_number()` to sample these fields individually. `street_plain_name()` returns a street name without its prefix, and `county()` samples a Romanian county.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn romanian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("ro-RO"))?.address(), fake(Some("ro-MD"))?.address()])
}
```

Croatian addresses sample street and city names from local catalogs and use five-digit postcodes. The Croatian `street()` formatter also exposes the street catalog. Slovenian postcodes have four digits and end in zero. Slovenian full addresses preserve the two literal `\n` separators from upstream Faker.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn croatian_slovenian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("hr-HR"))?.address(), fake(Some("sl-SI"))?.address()])
}
```

Lithuanian addresses use the `LT-` postcode prefix and three address layouts, including one with a hyphenated building and unit number. Use `municipality()` to sample a Lithuanian municipality. Latvian addresses begin with an `LV-` postcode followed by the region and city. Both locales expose their local region label through `region_suffix()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn lithuanian_latvian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("lt-LT"))?.address(), fake(Some("lv-LV"))?.address()])
}
```

Armenian addresses place the region first and end with a four-digit postcode beginning with `00`. Georgian addresses preserve eight layouts with optional country and region fields. Use `region_genitive_form()` to sample the Georgian region name used with the region suffix.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn armenian_georgian_address_samples() -> DatabaseResult<impl IntoIterator<Item = String>> {
    Ok([fake(Some("hy-AM"))?.address(), fake(Some("ka-GE"))?.address()])
}
```

Serbian addresses use Cyrillic for `sr-RS` and `sr-Cyrl-RS`, and Latin for `sr-Latn-RS`. Montenegrin addresses use their own city and street catalogs. The Montenegrin street prefix is empty, so the prefixed street template preserves a leading space.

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

Hungarian addresses begin with a four-digit postcode and use weighted capital, large city, and smaller city templates. Use `capital()`, `big_city()`, or `smaller_city()` to select a tier explicitly. For locales without a upstream Faker Address provider, `address()` uses the US address layout and address catalogs. Person fields within the address still use the requested locale when its Person provider exists.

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

Address generation uses the 71 local Address providers from the pinned Faker version. Address samples follow the local format and catalogs. Rust and PHP use independent random streams, so the same seed can produce different sample values.

### Given Names by Gender {#given-names-by-gender}

Use `first_name_male()` or `first_name_female()` to draw from the corresponding upstream Faker catalog. `first_name_with_gender(Some("male"))` and `name_with_gender(Some("female"))` select a catalog explicitly. Pass `None` to sample both groups. Unrecognized group strings follow the same rule. Full names use the regional templates and existing surname data. Traditional Chinese given names combine one or two sampled characters. Missing region catalogs use English given names and templates.

With `en-US`, `fr-FR`, `it-IT`, and `ja-JP`, `name()`, `first_name()`, and `last_name()` use the pinned Person templates and catalogs. The Company templates use the same surnames. `first_name_with_gender` and `name_with_gender` share their corresponding `unique` history with the no-argument methods.

The same Person behavior also applies to `ar-SA`, `de-DE`, `fa-IR`, `nl-NL`, `pt-BR`, `pt-PT`, `tr-TR`, `zh-Hans`, and `zh-Hant`. Dutch Person and Company formatters share the pinned surname categories, weighted 1:10:5:10 for long, common Dutch, common foreign, and general Dutch surnames.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn person_name_sample() -> DatabaseResult<String> {
    fake(Some("nl-NL"))?.unique_with_reset(false).name()
}
```

### Nordic Names {#nordic-names}

Danish and Icelandic templates can include a middle name. Use `middle_name()` with `da-DK` or `is-IS`. In Icelandic, `last_name()` returns the patronymic stem, and `last_name_male()` and `last_name_female()` append the respective endings. Finnish names may include a local honorific. Swedish and Norwegian Bokmål names use a given name followed by a surname.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn nordic_name_sample() -> DatabaseResult<String> {
    fake(Some("is-IS"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### Polish and Lithuanian Names {#polish-and-lithuanian-names}

Use `last_name_with_gender(Some("male"))` or `last_name_with_gender(Some("female"))` with `pl-PL` and `lt-LT` to select a surname catalog. `last_name_male()` and `last_name_female()` sample the same catalogs. In the pinned Lithuanian provider, the no-argument `last_name()` samples given names, while full names use gendered surnames. `last_name_with_gender` and `last_name` share uniqueness history.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn gendered_surname_sample() -> DatabaseResult<String> {
    fake(Some("lt-LT"))?.unique_with_reset(false).last_name_with_gender(Some("female"))
}
```

### British, South African, Cypriot, and Regional French and Italian Names {#additional-regional-names}

The Person catalogs for `en-GB`, `en-ZA`, `el-CY`, `fr-BE`, `fr-CA`, `fr-CH`, and `it-CH` provide local first names, surnames, and effective full-name templates. Swiss French and Italian inherit their respective full-name templates and honorifics with Swiss name lists. Person and Company share the surname catalogs.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn regional_person_sample() -> DatabaseResult<String> {
    fake(Some("fr-CH"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### Spanish-Language Names {#spanish-language-names}

The Person catalogs for `es-AR`, `es-ES`, `es-PE`, and `es-VE` use the pinned given names, surnames, and honorifics. Full names preserve each locale’s optional name suffixes and template weights. Venezuelan templates can combine multiple given names or surnames. Company names share the surname catalogs.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn spanish_name_sample() -> DatabaseResult<String> {
    fake(Some("es-VE"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### Central European Names {#central-european-names}

The `de-AT`, `de-CH`, `cs-CZ`, `sk-SK`, `hu-HU`, and `hr-HR` name formatters use the pinned Person templates and share surname catalogs with Company. Czech and Slovak surnames support `last_name_with_gender`, `last_name_male`, and `last_name_female`. Hungarian templates preserve surname-first order and married-name forms. Use `first_name_male_ne()` and `last_name_female_married()` to sample those forms directly.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn central_european_name_sample() -> DatabaseResult<String> {
    fake(Some("cs-CZ"))?.unique_with_reset(false).last_name_with_gender(Some("female"))
}
```

### Greek, Bulgarian, and Slovenian Names {#balkan-names}

The `el-GR` and `bg-BG` providers use gender-specific surname catalogs and full-name templates. Use `last_name_with_gender`, `last_name_male`, or `last_name_female` to select the catalog. In `sl-SI`, both surname methods use the common catalog. Slovenian `title(gender)` uses the same local catalog for any gender, while `title_male()` and `title_female()` use the inherited title lists.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn balkan_name_sample() -> DatabaseResult<String> {
    fake(Some("bg-BG"))?.unique_with_reset(false).name_with_gender(Some("female"))
}
```

### Egyptian and West Asian Names {#egyptian-and-west-asian-names}

The `ar-EG`, `ar-JO`, `he-IL`, `hy-AM`, and `ka-GE` Person providers use the pinned regional first names, surnames, and honorifics. Egyptian full-name templates can include an abbreviated prefix. Armenian and Georgian full names follow their given-name-and-surname templates.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn west_asian_name_sample() -> DatabaseResult<String> {
    fake(Some("ka-GE"))?.unique_with_reset(false).name()
}
```

### Russian, Ukrainian, and Kazakh Names {#russian-ukrainian-and-kazakh-names}

The `ru-RU`, `uk-UA`, and `kk-KZ` Person providers use pinned regional name catalogs and full-name templates. With Russian and Ukrainian, `middle_name()` samples both patronymic groups, while `middle_name_with_gender`, `middle_name_male()`, and `middle_name_female()` select a group. Russian surnames also support gender selection and keep the fixed feminine ending. Kazakh PHP uses numeric gender constants. Rust uses the shared `"male"` and `"female"` selectors to select the corresponding templates.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn patronymic_sample() -> DatabaseResult<&'static str> {
    fake(Some("uk-UA"))?.unique_with_reset(false).middle_name_with_gender(Some("female"))
}
```

### South and Southeast Asian and Korean Names {#south-southeast-asian-and-korean-names}

The Person catalogs for `bn-BD`, `id-ID`, `ms-MY`, `ko-KR`, `th-TH`, and `vi-VN` use local spellings and full-name templates. Indonesian surnames support gender selection. Korean full names put the surname first and omit the space. Vietnamese `middle_name()` draws from the given-name catalogs, while `middle_name_with_gender(Some("male"))` and its female counterpart use the middle-name catalogs. Malaysian `name()` uses Malay, Chinese, and Indian templates. Malaysian `first_name()` also includes Christian given names. Its explicit male and female first-name formatters inherit `John` and `Jane` from the pinned provider.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn vietnamese_middle_name_sample() -> DatabaseResult<&'static str> {
    fake(Some("vi-VN"))?.unique_with_reset(false).middle_name_with_gender(Some("female"))
}
```

The `ms-MY` provider also exposes its template parts directly. Use `first_name_male_malay`, `first_name_female_malay`, `last_name_malay`, `muhammad_name`, `nur_name`, `haji`, `hajjah`, and `title_male_malay` for Malay name components. The other formatters are `last_name_chinese`, `first_name_male_chinese`, `first_name_female_chinese`, `first_name_male_christian`, `first_name_female_christian`, `initial_indian`, `first_name_male_indian`, `first_name_female_indian`, and `last_name_indian`. Optional components can be empty and preserve their trailing space when present. These template parts also work by name with `format(name, &[])`.

`my_kad_number(gender, formatted, separator)` generates sample data. It emits 12 digits when `formatted` is false. When true, it inserts a hyphen or the supplied separator between the six-, two-, and four-digit groups. The last digit is odd for `"male"`, even for `"female"`, and unrestricted otherwise. The month and day are sampled independently. All these formatters support `unique()` and return an error outside `ms-MY`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn malaysian_person_sample() -> DatabaseResult<(String, String)> {
    let faker = fake(Some("ms-MY"))?;
    let unique = faker.unique_with_reset(false);
    Ok((unique.first_name_male_malay()?, unique.my_kad_number(Some("male"), true, None)?))
}
```

### Romanian and Serbian Names {#romanian-and-serbian-names}

The `ro-RO` and `ro-MD` providers share Romanian name and title catalogs. `sr-RS` and `sr-Cyrl-RS` use separate Cyrillic catalogs, while `sr-Latn-RS` uses its Latin catalog.

Use `cnp(gender, date_of_birth, county, is_resident)` with `ro-RO` to generate a sample 13-digit identifier. The optional birth date accepts `YYYY`, `YYYY-MM`, or `YYYY-MM-DD` within 1800–2099. A partial date draws missing fields from a random day in that year. When the sampled day does not exist in the supplied month, the call returns an error. County codes are case-sensitive. The method calculates the checksum and supports `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn romanian_cnp_sample() -> DatabaseResult<String> {
    fake(Some("ro-RO"))?.unique_with_reset(false).cnp(Some("female"), Some("1981-06-16"), Some("B1"), true)
}
```

### Estonian, Latvian, and Montenegrin Names {#estonian-latvian-and-montenegrin-names}

The `et-EE`, `lv-LV`, and `me-ME` providers use their own given names and surnames with the base given-name-first template. Latvian `driver_licence()` emits two lower-case ASCII letters followed by six digits. Its passport formatter uses seven digits. Use `personal_identity_number_with_birthdate` to supply a civil birth date. These identity formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn latvian_driver_licence() -> DatabaseResult<String> {
    fake(Some("lv-LV"))?.unique_with_reset(false).driver_licence()
}
```

### Indian English and Nepali Names {#indian-english-and-nepali-names}

The `en-IN` and `ne-NP` providers use regional given names, surnames, and full-name templates. Indian English exposes `middle_name_male()`. Nepali exposes both `middle_name_male()` and `middle_name_female()`. Use these methods directly or pass the corresponding gender to `middle_name_with_gender`. The no-argument `middle_name()` returns an unsupported-locale error for these providers. The gendered methods support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn nepali_middle_name() -> DatabaseResult<&'static str> {
    fake(Some("ne-NP"))?.unique_with_reset(false).middle_name_female()
}
```

### Nigerian and Ugandan English Names {#nigerian-and-ugandan-english-names}

The `en-NG` and `en-UG` providers use regional names and templates. Nigerian full names can include one or two given names, followed by a surname. Ugandan templates can put either the given name or the surname first. Ugandan `last_name()` samples the general surname catalog. Use `last_name_male()`, `last_name_female()`, or `last_name_with_gender` with an explicit gender for the corresponding catalog. The formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn ugandan_surname() -> DatabaseResult<String> {
    fake(Some("en-UG"))?.unique_with_reset(false).last_name_female()
}
```

### Mongolian Names {#mongolian-names}

For `mn-MN`, full names use one Cyrillic initial, a period, and a given name without an intervening space. `name_prefix()` samples the set of 30 initials. `alphabet()` samples the separate set of 35 letters used by `id_number()`. Both return a Rust `char` and support `unique()`. The standalone surname formatter inherits `Doe` from the base provider.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn mongolian_initial() -> DatabaseResult<char> {
    fake(Some("mn-MN"))?.unique_with_reset(false).name_prefix()
}
```

### Singapore English Names and Identity Samples {#singapore-english-names-and-identity-samples}

The `en-SG` provider inherits the base names `John Doe` and `Jane Doe`. Use `nric(birth_date)` or `fin(issue_date)` to generate a sample identifier, or `singapore_id(issue_date, foreigner)` to select the type explicitly. Dates are optional civil dates. Omitting the date uses the same date range as `date_time_this_century()`. The prefix changes at 2000. NRICs use the year’s last two digits from 1968 onward and sample `00` or `01` for earlier dates. Each formatter calculates the final checksum letter and supports `unique()`.

For `format("singaporeId", args)`, pass a civil date as `YYYY-MM-DD` or null, followed by the optional `foreigner` boolean.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn singapore_identity_sample() -> DatabaseResult<String> {
    fake(Some("en-SG"))?.unique_with_reset(false).nric(jiff::civil::Date::new(2000, 1, 1).ok())
}
```

### Belgian Dutch Names and RRN Samples {#belgian-dutch-names-and-rrn-samples}

The `nl-BE` provider uses Belgian Dutch given-name and surname catalogs with the base given-name-first template. `rrn(gender)` generates an 11-digit sample from a birth date drawn by `date_time_this_century()`. The three-digit serial is odd for `"male"`, even for `"female"`, and unrestricted otherwise. The final two digits are a modulo-97 checksum that accounts for birth years from 2000 onward. The formatter supports `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn belgian_rrn_sample() -> DatabaseResult<String> {
    fake(Some("nl-BE"))?.unique_with_reset(false).rrn(Some("female"))
}
```

### Person Name Prefixes and Suffixes {#person-name-prefixes-and-suffixes}

Use `prefix()` and `suffix()` with a locale that provides those formatters. The default `en-US` provider supports `suffix()` and uses the same suffix catalog in full names. Italian `it-IT` and `it-CH` return `None` for the upstream null. Armenian and Taiwanese Mandarin return `Some("")`. Unsupported locales return an error. Both methods support `unique()`, including the null or empty result once per uniqueness history.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn person_affixes() -> DatabaseResult<(&'static str, Option<&'static str>)> {
    Ok((fake(Some("fr-FR"))?.prefix()?, fake(None)?.suffix()?))
}
```

### Japanese Kana Names {#japanese-kana-names}

Use `kana_name(gender)` with `ja-JP` to generate a katakana surname followed by a space and a given name. `first_kana_name(gender)` returns a given name, and `last_kana_name()` returns a surname. Pass `Some("male")`, `Some("female")`, or `None` for either given-name catalog. `first_kana_name_male()` and `first_kana_name_female()` select a catalog directly. All five formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn japanese_kana_name() -> DatabaseResult<String> {
    fake(Some("ja-JP"))?.unique_with_reset(false).kana_name(Some("female"))
}
```

### Swiss AHV and AVS Samples {#swiss-ahv-and-avs-samples}

Use `avs13()` with `de-CH`, `fr-CH`, or `it-CH` to generate a Swiss social security sample in the form `756.####.####.##`. Swiss German also provides `ahv13()`, with the same format and EAN check digit. Both formatter names support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn swiss_avs_sample() -> DatabaseResult<String> {
    fake(Some("fr-CH"))?.unique_with_reset(false).avs13()
}
```

### Czech Birth Numbers and Danish CPR {#czech-birth-numbers-and-danish-cpr}

Use `birth_number(gender, min_age, max_age, slash_probability)` with `cs-CZ` to sample a Czech birth number. The numeric arguments specify age bounds and the percent chance of a slash. `birth_number_male()` and `birth_number_female()` use ages 0 to 100 and a 50% slash probability. The formatter applies the female month offset, the additional month offset available from 2004, and the check digit from 1954. Inverted age bounds return an error. With `da-DK`, `cpr()` samples a civil birth date and a four-digit serial whose first digit is nonzero. Both providers support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn czech_birth_number() -> DatabaseResult<String> {
    fake(Some("cs-CZ"))?.unique_with_reset(false).birth_number(Some("female"), 18, 65, 100)
}
```

### French NIR and Italian Tax ID Samples {#french-nir-and-italian-tax-id-samples}

Use `nir(gender, formatted)` with `fr-FR` or `fr-CH`. Pass `Some("male")` or `Some("female")` to select the first digit, or `None` to sample it. The NIR uses the French department catalog and a modulo-97 check key. The compact form has 15 characters. The formatted form separates the same characters as 1–2–2–2–3–3–2. Use `tax_id()` with `it-IT` or `it-CH` for the uppercase 16-character sample mask used by upstream Faker. Both formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn french_nir_sample() -> DatabaseResult<String> {
    fake(Some("fr-FR"))?.unique_with_reset(false).nir(Some("female"), true)
}
```

### Iranian National Codes and Indonesian NIK Samples {#iranian-national-codes-and-indonesian-nik-samples}

Use `national_code()` with `fa-IR` to generate a ten-digit sample with a nonzero area code and a modulo-11 check digit. Use `nik(gender, birth_date)` with `id-ID` to generate a 16-digit sample. It starts with a code from the pinned birthplace catalog and includes the birth date. For female samples the day is increased by 40. Pass `None` for the date to sample from the past 30 years, or pass a `jiff::civil::Date` to choose a civil date. Both formatters support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn indonesian_nik_sample() -> DatabaseResult<String> {
    fake(Some("id-ID"))?.unique_with_reset(false).nik(Some("female"), jiff::civil::Date::new(2000, 2, 29).ok())
}
```

### Kazakh IIN and Venezuelan National ID Samples {#kazakh-iin-and-venezuelan-national-id-samples}

Use `individual_identification_number(birth_date, gender)` with `kk-KZ`. Birth dates are optional civil dates in 1800–2099. The default is a date from the past 30 years and male gender. `Faker::check_sum(prefix)` takes eleven ASCII digits and returns the control value. When both checksum passes yield 10, the generator retries with another serial. Use `national_id(separator)` with `es-VE` to select the separator after the `V` or `E` prefix. Both generators support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn kazakh_iin_sample() -> DatabaseResult<String> {
    fake(Some("kk-KZ"))?.unique_with_reset(false)
        .individual_identification_number(jiff::civil::Date::new(2000, 2, 29).ok(), Some("female"))
}
```

For Venezuelan RIF samples, use `taxpayer_identification_number()` with `es-VE`. The format has one of six prefixes (`J`, `G`, `V`, `E`, `P`, `C`), eight body digits and a final random digit. Use `taxpayer_identification_number_with_separator(Some("-"))` to insert a separator on both sides of the body. Both calls share the `unique()` formatter history.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn venezuelan_rif_sample() -> DatabaseResult<String> {
    fake(Some("es-VE"))?
        .unique_with_reset(false)
        .taxpayer_identification_number_with_separator(Some("-"))
}
```

### Portuguese NIF and Taiwanese Name Pools {#portuguese-nif-and-taiwanese-name-pools}

Use `taxpayer_identification_number()` with `pt-PT` for a nine-digit NIF sample. `Faker::dv_calc_mod11(number)` computes the check digit from ASCII digits, preserving leading zeros in the input. With `zh-TW`, `random_name(pool, count)` concatenates independent draws from a slice of strings. Entries can repeat. An empty pool or a count of zero yields an empty string. Both generators support `unique()`. For `format("randomName", args)`, pass a JSON array or object of text values and an integer count. Nonpositive counts yield an empty string.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn taiwanese_name_sample() -> DatabaseResult<String> {
    fake(Some("zh-TW"))?.random_name(&["明", "安"], 2)
}
```

### Baltic Driving Licence and Passport Samples {#baltic-driving-licence-and-passport-samples}

Use `driver_licence()` and `passport_number()` with `lt-LT` or `lv-LV`. Lithuanian samples for both methods contain eight ASCII digits and can start with zero. Latvian samples start with two lower-case ASCII letters followed by six digits for a driving licence or seven digits for a passport. Both methods support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn baltic_driver_licence() -> DatabaseResult<String> {
    fake(Some("lt-LT"))?.unique_with_reset(false).driver_licence()
}
```

### Malaysian registration plates {#malaysian-registration-plates}

Use `jpj_number_plate()` with `ms-MY` to sample Malaysian registration plates. The weighted prefix catalogs, mixed-case special prefixes, and optional empty letters follow the pinned Faker provider. The provider also exposes `peninsular_prefix()`, `sarawak_prefix()`, `sabah_prefix()`, `special_prefix()`, `valid_alphabet()`, and `number_sequence()`. All support `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn malaysian_plate_sample() -> DatabaseResult<String> {
    fake(Some("ms-MY"))?.unique_with_reset(false).jpj_number_plate()
}
```

### Polish registration plates {#polish-registration-plates}

Use `license_plate()` with `pl-PL` for ordinary Polish plates. `license_plate_with_options(special, voivodeships, counties)` also accepts province and county names. When you enable special plates, include `army` or `services` in the province filter to select military or agency plates. A filter that matches no available name falls back to the available choices at that level. The generator selects the provider by locale. Upstream Faker requires registering the Polish LicensePlate provider explicitly. Both Rust methods share the same `unique()` history.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn polish_plate_sample() -> DatabaseResult<String> {
    fake(Some("pl-PL"))?.unique_with_reset(false).license_plate_with_options(
        false, Some(&["dolnośląskie"]), Some(&["Wrocław"]),
    )
}
```

Use `format("licensePlate", args)` for the Polish provider. The positional arguments are a boolean followed by two JSON collections of text names. Omit either filter or pass null to use all available choices. JSON arrays and objects both use their values as names. The Malaysian plate and component names use `format` without arguments.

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

### Person Locale Fallback {#person-locale-fallback}

When a locale has no Person provider, name formatters, `suffix()`, and `ssn()` use the `en-US` Person provider. A locale with its own Person provider uses that provider’s formatters, including the ones it inherits. For example, `en-CA` falls back to the US Person provider, while `en-SG` has its own provider and returns an unsupported-locale error for `ssn()`. The Person fallback applies only to Person formatters.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn person_fallback_sample() -> DatabaseResult<String> {
    fake(Some("en-CA"))?.unique_with_reset(false).ssn()
}
```

### Company slogans and business phrases {#company-slogans-and-business-phrases}

Use `catch_phrase()` for company slogans and `bs()` for business phrases. Both use the selected Company provider. A locale without a Company provider falls back to `en-US`. If a locale has its own provider but it lacks the formatter, the call returns an error. For `ar-SA`, `ar-JO`, and `hy-AM`, `bs()` returns an empty string. Armenian `catch_phrase()` also returns an empty string. In `zh-TW`, `bs()` joins words without spaces.

French and Czech Company providers also expose `catch_phrase_noun()`, `catch_phrase_verb()`, and `catch_phrase_attribute()`. This includes the French providers for Belgium, Canada, and Switzerland. French slogans filter out repeated occurrences of `sécurité` and `simpl`. All five formatters work with `unique()`.

```rust
use openrust::database::{DatabaseResult, eloquent::factories::fake};

fn company_phrase_sample() -> DatabaseResult<(String, String)> {
    let french = fake(Some("fr-CA"))?;
    let taiwanese = fake(Some("zh-TW"))?;
    Ok((french.unique_with_reset(false).catch_phrase()?, taiwanese.bs()?))
}
```

Use the Company formatter names with `format(name, &[])` for slogans, business phrases, and regional name components.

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

### Coordinates {#coordinate-samples}

Use `latitude(None, None)?` and `longitude(None, None)?` for signed decimal degrees, rounded to six decimal places. Pass `Some(value)` for either bound. The defaults are −90 to 90 and −180 to 180, respectively. Reversed bounds are accepted and non-finite bounds return an error. `local_coordinates()?` returns a serializable `Coordinates` with `latitude` and `longitude` fields. It uses the pinned Hungarian and Montenegrin ranges, with global ranges elsewhere. For Taiwan bounds, use the separate `local_latitude()?` and `local_longitude()?` methods with `zh-Hant`. All five methods support `unique`. Use `format("localLatitude", &[])` and `format("localLongitude", &[])` with `zh-Hant-TW` for the two Taiwanese coordinate formatters.

### Soft-deleted State {#trashed-state}

Use `trashed(None)?` on a factory or counted batch for a model configured with `soft_deletes`. It appends the model’s deletion column as a state, using the previous calendar day in the selected connection’s application time zone. Use `Some(value)` for an explicit deletion date. Later states and explicit creation attributes can override it. Unsupported models return an error. The factory creates a new model in this state through its ordinary creation lifecycle.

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

### Conditional States {#conditional-states}

Use `when(condition, transform)` to transform a factory when a boolean is true, or `unless(condition, transform)` when it is false. `when_else` and `unless_else` take a fallback transformation as the third argument. The selected closure runs once when configuring the factory and returns it for chaining. These methods work before or after `count`.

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

## Creating Models Using Factories

Apply `state` in declaration order. Each `sequence` starts at zero and retains its index across operations on the same builder. A fresh builder starts again at zero. Concurrent operations receive distinct indices, with assignment following execution order. `make` builds the model and runs `after_making`. `create` saves the model and creates its declared children before running the post-creation callbacks. Factory attributes bypass mass-assignment filtering and still pass through the model’s setters and casts.

Register an asynchronous callback with `after_creating` on a single or counted factory. Each callback owns a copy of the saved model with its loaded relations and runs before the transaction commits. Queries on the model’s connection join that transaction. Returning an error rolls back the factory writes and the callback’s database writes on that connection. With an asynchronous callback registered, each model completes its callbacks before the next model is saved. The `#[model]` macro supplies `Clone`. A hand-written model needs `Clone` to use this callback.

The example assumes a `factory_audit` table with a `table_name` column.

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

Use `after_creating_mut` for an existing synchronous callback taking `&mut Model`. It can update the model returned by the factory. Use `after_creating_with_parent` when a synchronous callback also needs the enclosing parent. The factory runs these callbacks in registration order per model.

Use `prepend_state` to run a transformation before all currently registered states. Each transformation sees the attributes produced so far. Use `set(name, value)` to append a single attribute override. Both work before or after `count`. Attributes passed directly to a creation method are applied after the registered states.

`count(n).create()` evaluates the definition and states for every row before returning a `CreateMany` builder. Construct a nonempty batch inside the application scope. Await the builder to get an ordered `Vec` of saved models. It finishes each model and its relations and callbacks before moving to the next model in the same transaction. Any failure rolls back the batch. Add `.quietly()` to suppress model events while still running model hooks and factory callbacks.

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, factories::Factory}};

async fn create_counted<M: Model>(factory: Factory<M>) -> DatabaseResult<Vec<M>> {
    let pending = factory.count(2).create().quietly();
    pending.await
}
```

Use `create_with(attributes)` or `create_on(connection)` to borrow the counted factory and receive an Eloquent collection. These paths construct the batch before its `after_making` callbacks and run `after_creating` after the writes.

Use `raw()` or `raw_on(connection)` to get expanded attributes before model setters and casts. A counted factory returns a vector of attribute maps. Raw expansion skips the target factory’s callbacks and child relationships. It can still persist a declared parent to resolve its key. Use `create_quietly()` or `create_quietly_on(connection)` to persist models and relationships while suppressing Eloquent model events. Factory callbacks still run.

Use `raw_with(attributes)` or `raw_with_state(callback)` to append a state for one call. The callback receives the accumulated attributes for each row before relationship keys are resolved. A foreign-key override, including null, skips resolution for that key. Use the corresponding `On` methods to select a connection.

Use `raw_with_parent(parent, callback)` or `raw_with_parent_on(connection, parent, callback)` on either builder to supply a borrowed parent. Matching `state_with_parent` callbacks and the final callback can read it. Supplying the parent adds no relationship attributes by itself.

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

Use `make_with_state`, `create_with_state`, or `create_quietly_with_state` to apply a final state for one operation. Counted factories also accept an attribute map through `make_with`, `create_with`, or `create_quietly_with`. For one model, the map forms are `make_one`, `create_one`, and `create_one_quietly`. The corresponding `On` forms select a connection.

The callback receives the attributes accumulated for each model before deferred attributes and parent keys are resolved. The final state applies only to that call.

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

Use `create_one(attributes)` to create one model even on a counted factory. Use `create_many(records)` to create records one at a time, in order. Pass `FactoryRecords::Default` for the configured count (one on an uncounted factory), `FactoryRecords::Count(n)` for an explicit count, or `FactoryRecords::Attributes(vec![…])` for per-record overrides. The overrides apply after factory states. Each record runs both factory callbacks before the next one starts. If a later record fails, earlier writes can remain. Use `create_one_quietly` and `create_many_quietly` to suppress model events, or the corresponding `On` methods to select a connection.

Use `make_one(attributes)` to build one unsaved model, or `make_many(records)` to build unsaved models in order. Both run `after_making` and accept explicit attributes. Use the same `FactoryRecords` variants with `make_many`. A zero count yields an empty collection. Both `make_many` and `create_many` consume the configured default count. This also applies to explicit input, zero records, and errors during model generation. Subsequent calls default to one model, and Rust batch methods continue to return collection-shaped results. The make methods leave the returned models unsaved. Resolving a declared parent can still write that parent. The `On` variants take a connection. `lazy(attributes)` returns an async callback. Await a call to create the model or counted batch using the connection resolved at that time. Calling it again creates a fresh result.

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

`make_one` leaves the configured batch count available for the next `make_many` call. In the example, the two default batch calls return two models and then one. Use a separate counted factory for `lazy` when the preview has consumed its count. Preparing or invoking the callback leaves the target table untouched until the returned future is awaited. Each awaited invocation on the factory below writes two new models. A `lazy` callback from an uncounted factory returns one model per successful call. The example checks that per-model overrides preserve input order and that both forms of the callback return saved models. Dropping an unpolled future leaves the target table unchanged.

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

Factories suspend default relationship autoloading during model construction. Factory batches, including `make_many` and `create_many`, leave it disabled on the result. Counted `make` and `create` still use the model’s custom collection keys. To opt in for that batch, call `with_relationship_autoloading()`. Later queries still use the model’s configured default.

```rust
use openrust::database::eloquent::{Collection, Model};

fn factory_relationship_loading_sample<M: Model>(models: Collection<M>) -> Collection<M> {
    models.with_relationship_autoloading()
}
```

Use `for_each_sequence(states)` to apply one attribute map per model and set the batch count to the number of maps. `cross_join_sequence(sequences)` combines the maps from each input sequence in order, with the last sequence changing fastest. Later maps override earlier maps on matching keys. Set the count separately to select how many combinations to use. The sequence repeats if the count exceeds the number of combinations. An empty input sequence returns an error.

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

Use `sequence_with_state` to read the zero-based index and the attributes assembled so far. `sequence_with_parent` also receives an optional reference to a typed parent supplied by the enclosing relationship or an explicit parent entry point. Both run at their declaration position, after earlier states and before deferred attributes and late overrides. They keep the configured batch size. Each sequence advances across operations on the same factory. An explicit parent supplies context. Set the foreign key separately when needed.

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

Use `sequence_entries` to mix attribute maps and `FactorySequence::resolve` callbacks in one cycle. The selected callback receives the absolute zero-based `position.index`, the entry count as `position.count`, the current attributes, and the optional typed parent. `for_each_sequence_entries` sets the batch size to the number of entries. `sequence_entries` keeps the existing size. An empty list leaves the states unchanged and sets the size to zero only when passed to `for_each_sequence_entries`.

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

Call `count(n).insert()` inside the application scope to evaluate a nonempty batch. Await the returned future to write the generated rows and get the number inserted. An empty insert returns zero without requiring an application scope. Use `state` or `set` for overrides and `insert_on(connection, attributes)` when you need an explicit connection. A single factory accepts overrides through `insert(attributes)`.

Direct insertion sets model timestamps and generated keys. It skips model hooks, model events, and `after_making`. Supply existing parents with `r#for` or `recycle`, or provide the foreign key in the state. A missing required column, an association that would create rows, or a registered `after_creating` callback returns an error before insertion. Use `create` when you need related writes or creation callbacks.

Rows with different columns are written separately so omitted columns can use database defaults. Large runs are split at the binding limit. Each insert statement can succeed independently, so a database failure can leave rows from earlier statements in place. Hand-written models retain their accessors and serialization projection, including hidden attributes allowed by the visible list and excluding appended attributes.

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, factories::Factory}};

async fn insert_projected<M: Model>(factory: Factory<M>) -> DatabaseResult<u64> {
    let pending = factory.count(2).insert();
    pending.await
}
```

Use `make_with_parent(parent, attributes)` and `insert_with_parent(parent, attributes)` to supply the parent to matching `state_with_parent` callbacks on a single or counted factory. The `On` variants accept an explicit connection. The parent is state context. Set the foreign key in the state or call attributes when the row should reference it.

Use `create_with_parent(parent, attributes)`, `create_quietly_with_parent(parent, attributes)`, or `lazy_with_parent(parent, attributes)` on a single or counted factory. The borrowed parent is available to matching `state_with_parent` and `after_creating_with_parent` callbacks. Use the `On` variants for immediate creation on a particular connection. The lazy callback uses the connection resolved when awaited. The parent alone adds no foreign key.

Use `make_with_parent_state`, `create_with_parent_state`, or `create_quietly_with_parent_state` when the final state needs both the accumulated attributes and the borrowed parent. These methods support single and counted factories, with `On` forms for an explicit connection. The callback runs before deferred attributes and owner keys are resolved.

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

Use `without_after_making()` or `without_after_creating()` on a single or counted factory to clear the corresponding callbacks already registered on that factory. `without_after_creating()` clears asynchronous and synchronous post-creation callbacks. You can register new callbacks afterward. The other callback phase and Eloquent model events still run. This includes callbacks added in the named factory’s `configure` hook.

Use `connection(Some("archive"))` to select a named connection on a factory or counted batch. `get_connection_name()` returns the configured override, and `connection(None)` clears it. Operations resolve the override first, then the model connection, then the current application or Seeder default. The `On` methods use the connection supplied for the target factory. Nested factories use their own override or model connection before inheriting the enclosing connection. Relationship connection checks still apply.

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

### Deferred Factory Attributes {#deferred-factory-attributes}

Use `attribute` to compute one value after factory states and explicit overrides have been applied. Register dependent attributes in evaluation order. Use `parent_attribute_with` to build a related factory from the current values. An explicit value for the same key takes precedence, including a null foreign key. Parent exclusion also applies to `parent_attribute_with`.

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

Use `model_attribute("owner_id", &owner)` to capture an existing model’s primary key for a factory attribute. A model without a key yields null. Explicit attributes take precedence. During creation, after saving a model and before creating its children, the factory clears cached empty relation collections. Nonempty collections and single relations, including cached nulls, remain available.

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn from_owner<M: Model, R: Model>(owner: &R) -> Factory<M> {
    Factory::new(Attributes::new).model_attribute("owner_id", owner)
}
```

## Factory Relationships

Counted factories can still configure states, sequences, callbacks, and relationships. `count(n)` replaces the pending size, and `for_each_sequence(states)` sets it to the sequence length. Other configuration methods preserve the pending size. Pass a factory directly to `has` or `has_named` to create one child per parent. A counted child factory uses its explicit count, including zero. The single-child path uses the model’s construction callbacks and skips the batch collection hook.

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


### Parent Context for States and Callbacks {#factory-parent-context}

Use `state_with_parent::<Parent>` and `after_creating_with_parent::<Parent>` when a child factory needs to read the model that creates it through `has` or `has_attached`. The callback receives `Some(&Parent)` for the matching type and `None` for standalone creation or a different parent type. Construction callbacks registered with `after_making` still receive the child only.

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

`has` accepts a `HasOne`, `HasMany`, `MorphOne`, or `MorphMany` descriptor. `has_attached` accepts a `BelongsToMany` or `MorphToMany` descriptor and writes the pivot attributes. When a factory uses these descriptors directly, writes are sequential by default. If a later relationship fails, earlier writes can remain.

#### Creating children with relationship methods {#factory-typed-children}

Pass a declared `HasMany`, `HasOne`, `MorphMany`, or `MorphOne` method to `has`. Each parent gets its own child records, and the created models are available through the relationship field. Supply one child for a single-record relationship. A single factory, a factory batch, and a `create!` builder commit their parent and child factory writes together. A failed create inside a transaction rolls back to its savepoint.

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

#### Attaching models through relationship methods {#factory-join-children}

With a declared `BelongsToMany` method, `has` can create related records from a factory or attach existing models. It accepts a model reference, an array, a vector, or a slice of models. Pass `(models, values)` to use the same pivot values for every link, or `(models, |index| ...)` to compute values from each model’s zero-based position. The index starts over for every parent. Use `Values` for untyped pivots and `joined!` for a declared join row. The returned untyped relationship field follows the input order. Call `load` before reading the fields of a typed join row. Untyped pivot values can include query expressions. A custom pivot model requires bound values so its model callbacks can read the input.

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

If a call supplied only the related type explicitly as `has::<Member>(...)`, let Rust infer the types with `has(...)` or write `has::<Member, _, _>(...)`.

The same `has` inputs work with [polymorphic many-to-many relationships](./relationships.md#many-to-many-polymorphic-relationships). The relation writes the morph type and key. Use `joined!` for extra columns even if the relation returns plain models.

#### Using a relationship method to assign an owner {#factory-typed-owners}

Pass a declared `BelongsTo` or `MorphTo` method to `r#for`, with an existing owner by reference or a factory. A batch shares one resolved owner. A `MorphTo` method accepts models listed in its enum and supplies their declared aliases. You can still pass an explicit relationship descriptor. A `MorphTo` descriptor supplies its registered target and mapped alias.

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

When you reuse the same factory builder, the generated owner is shared for each pair of child and owner connections. A fresh builder resolves its own owner.

#### Changing the owner with states or explicit fields

For `BelongsTo` and `MorphTo`, the last `r#for` or `for_existing` targeting a foreign key replaces the definition of that key. A state or explicit operation attribute can then replace it, including with `Value::Null`. In that case the owner is neither created nor associated. A `MorphTo` declaration still supplies its type as a separate default, which a state can also replace.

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

For a named `MorphTo` descriptor, the owner model’s `get_morph_class()` must match one of the descriptor’s targets. Register custom aliases with the application’s `MorphMap` before seeding.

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

Child factories apply relation query defaults after the definition and before explicit states. Direct and polymorphic child relations then supply the foreign key and discriminator before `after_making`. Attached model factories also see the relation query defaults before their explicit states.

Use `has_named`, `for_named`, or `has_attached_named` to resolve a relationship by name. The factory uses a descriptor registered through `Model::named_relations` or the application’s `resolve_relation_using`. Pass the Rust descriptor type explicitly, for example `for_named::<_, MorphTo<Comment>>("subject", posts)`. Unknown names and incompatible descriptor types return errors. Use `for_existing_named` to associate an existing owner through a registered relationship.

Use `has_inferred` when a relationship follows the related Rust model’s name. It tries the plural camel-case name first and falls back to the singular when the plural is absent from the model’s registered relationships. `has_attached_inferred` uses the plural name. `for_inferred` and `for_existing_inferred` use the owner’s camel-case name. The descriptor type is explicit. For a custom relationship name, use the corresponding named method.

Pass a child factory configured with `for_each_sequence(child_states)` to `has_inferred` to apply one state per child. The sequence length determines how many children each parent creates, in the order supplied.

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

Use `parent_attribute("owner_id", owners)` to declare a foreign-key attribute backed by another factory. It expands to a saved model key and can reuse a matching recycled model. An explicit value from the definition, a state, or the operation takes precedence. `without_parents(vec![])` disables all factory-valued attributes. Pass `FactoryParentSelector::attribute("owner_id")` or `FactoryParentSelector::model::<Owner>()` to disable specific ones. Disabled attributes expand to null. Explicit `for` and `for_existing` relationships still resolve.

The process-wide default starts enabled. `Factory::<Owner>::dont_expand_relationships_by_default()` disables expansion for factories built afterward, across model types. `expand_relationships_by_default()` or `flush_state()` restores the default. Existing factories retain the setting they were built with. A later selective `without_parents` call keeps full suppression in effect.

```rust
use openrust::database::eloquent::{Attributes, Model, factories::Factory};

fn factory_without_parent_expansion<Owner: Model>() -> Factory<Owner> {
    Factory::<Owner>::dont_expand_relationships_by_default();
    let factory = Factory::<Owner>::new(Attributes::new);
    Factory::<Owner>::expand_relationships_by_default();
    factory
}
```

After a successful `has_attached_named` write, the factory reloads the named relationship if it was already loaded or if the pivot change touches the related models. The refreshed collection is available to `after_creating` and includes custom Pivot models when configured.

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

### Recycling Existing Models {#recycling-existing-models}

Call `recycle` with a saved model or `recycle_many` with an iterable of saved models of one type. Call either method before or after `count`. The pool follows nested factory relationships. For each generated owner, the factory randomly selects a matching model of the requested type on the same connection, or creates one if the pool has no match.

Repeated calls can add models of different types to the same builder. An empty input adds no candidates. A declared `has` child still creates a new model and leaves any existing child in the pool with its original owner.

Use `get_random_recycled_model::<Owner>()` on a single or batch builder to inspect its pool by model type. It returns a borrowed model or `None` without querying the database. Relation resolution still filters candidates by the owner connection.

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

Pass a vector of attribute maps to `has_attached` or `has_attached_named` to apply pivot attributes in related-model order. The sequence cycles when the related factory count exceeds its length. Use `FactoryPivot::resolve` to compute attributes for each attachment from the saved parent model. An attribute map applies the same values to all attachments. The pivot sequence also continues across parents and repeated calls on the same builder.

With a nonempty pivot sequence and an uncounted related factory, the sequence length determines the number of related models. An explicit `count(n)` takes precedence, including zero. Shared attributes and empty sequences default to one generated related model.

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

Pivot maps can include structured values. For JSON columns, pass `Value::Json` in the shared map or in the maps for individual attachments. To read the column through a custom Pivot model, include it in `with_pivot` and declare its JSON cast.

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

Pass an existing model, a vector of models, or an Eloquent collection to attach them without creating new related rows. The models must be persisted, have the related key, and belong to the connection used by the relationship. Invalid targets fail before any pivot row for that attachment is written.
