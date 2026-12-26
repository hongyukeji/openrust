# Seeding

## Writing Seeders

Use `make:seeder` to generate a Rust seeder in `database/seeders/`. The generator writes a named `ENTRY: SeederEntry` into the file. Handwritten seeders expose the same constant. During a build, OpenRust discovers these files, including files in subdirectories, and passes their entries to `with_seeders` in `bootstrap/app.rs`. Each Rust file in that tree supplies one entry, with `mod.rs` reserved for module declarations. The `run` method receives a `SeederContext` with the selected connection and access to application services.

Artisan temporarily disables Eloquent mass-assignment protection while a seeder and its child seeders run. Methods such as `Model::create` and `fill` can assign guarded attributes and still apply setters and casts. The scope ends on success or failure. Independent Tokio tasks, including tasks started with `tokio::spawn`, keep their own protection.

```sh
./artisan make:seeder CatalogSeeder
```

### Calling Additional Seeders

`DatabaseSeeder` is the default entry point. Use `call` to run child seeders in order. `call_silent` suppresses child progress output. `call_once` skips a seeder that already completed in the current invocation. Use `call_with` to pass values that the child reads from `parameters()`.

Use `call_with_many(names, parameters)` to pass the same values to multiple seeders in order. Use `call_silent_with(names, parameters)` to suppress their progress lines, or `call_once_with(names, silent, parameters)` to skip previously successful seeders and choose whether to show progress. Each seeder reads the values with `parameters()`. An error stops the list. A failed seeder can be retried because it has yet to complete successfully.

The following seeder assumes a `plans` table with a unique `code` column and a `label` column. Its upsert makes repeat execution update the same row.

Put the child seeder in `database/seeders/catalog_seeder.rs`.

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

In `database/seeders/database_seeder.rs`, call it by its registered name.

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

## Compiled seeder functions {#compiled-seeders}

The default application runs `database()` in `database/seeders/mod.rs`. It calls the typed `UserFactory` on the connection selected by `db:seed`. The `DatabaseSeeder` class name also invokes the same seed logic.

Use `#[seeder]` on a safe, non-generic async function with no arguments. Its crate must be included in `ApplicationBuilder::discover_services`. The application skeleton already includes the application crate. Mark one function `#[seeder(default)]` to select it for `db:seed`. Select any registered function by name with the positional argument or `--class`.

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

Run the migrations for the required tables before seeding. Artisan runs compiled seeder functions in a transaction on the selected connection. Use prepared transactional statements on that connection. Each nested seeder function runs once per invocation. A failure rolls back the run. Add `without_events` to the attribute to mute model events for that function and its nested calls.

Artisan displays each compiled function and its elapsed time as it finishes. The command prints its completion message after the transaction commits. Use `migrate --seeder=initial_data` to run a named seeder after migration. If the seeder name is unknown, Artisan lists the registered names and rejects the command before applying migrations or dropping tables.

### Configure function discovery {#compiled-seeder-discovery}

`with_compiled_seeders` receives the final configuration after the providers register. Use it to discover functions in another linked crate or to select the crates from configuration. Calling `Seeders::discover` again with the same crate keeps one registration. Repeated builder callbacks add to the selection. The existing `with_seeders` call still accepts class entries.

Duplicate function names, multiple default functions, and conflicts with class entries return `openrust::foundation::StartupError::Seeders`. Discovery via `discover_services` checks these conflicts during `try_create()`. Discovery via `with_compiled_seeders` checks them during `boot()`, after the selection is configured.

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

## Running Seeders

Without a default compiled seeder, `db:seed` runs the `DatabaseSeeder` class. Specify a class with `--class` or the positional class argument. For a seeder generated as `Admin/CatalogSeeder`, use `--class='Admin\CatalogSeeder'`. Use `--database` to select a connection. Within the seeder, `Db` resolves that connection by default without changing other tasks' connection selection.

```sh
./artisan db:seed
./artisan db:seed --class=CatalogSeeder
./artisan migrate:fresh --seed --seeder=CatalogSeeder
```

You can also seed after `migrate --seed` or `migrate:refresh --seed`. Use `--seeder` to choose a specific class. A seeder error stops the remaining calls and returns a failing exit code.

### Forcing Seeders to Run in Production

Production runs prompt for confirmation. Use `--force` when the deployment has already approved the data changes.

```sh
./artisan db:seed --force
```

## Using Model Factories {#using-model-factories}

See [Eloquent Factories](../eloquent/factories.md#factory-model-binding) for model binding, states, callbacks and relationship factories.

The application ships a default `UserFactory` in `database/factories`. After migrating an empty database, `./artisan db:seed` uses it to create the verified sample account `test@example.com` with the password `password`. The model hashes the password using the selected application configuration. The default seeder uses the selected database and mutes model events during the run. Repeating the default seeder against the same account returns a duplicate-email error.

Pass the seeder’s selected connection to `create_on`, including when running `db:seed --database=…`. The following function can be called from a seeder’s `run` method.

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

## Muting Model Events {#muting-model-events}

Call `without_model_events()` on the file's `ENTRY` to mute Eloquent model events while it runs. Child seeders called from it inherit the scope. Model events resume when it returns, including on error. Seeder progress output and factory callbacks still run.

```rust
use openrust::database::seeder::SeederEntry;

pub(super) const ENTRY: SeederEntry =
    SeederEntry::new("DatabaseSeeder", &DatabaseSeeder).without_model_events();
```
