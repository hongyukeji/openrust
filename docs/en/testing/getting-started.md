# Getting Started With Testing

`try_create()` checks explicit environment settings and `refresh_database()` before boot. Invalid explicit settings can return `StartupError::Env`. A configuration load failure while preparing startup callbacks returns `StartupError::ConfigurationFailed`. Refreshing outside `testing` returns `StartupError::RefreshDatabase`. `create()` runs the same checks and panics if construction fails. When configuration is inherited and no early load is required, `boot()` loads it so Artisan can select an environment.

The application checks the final search, queue and workflow settings after providers and `booted` callbacks have run. A change made in a callback takes effect for startup validation. Missing drivers return `StartupError::Search`, `StartupError::Queue` or `StartupError::Workflow`. Supply search settings as an object. When set, the engine name must be nonempty, the prefix must be a string and the queue flag must be a boolean. Startup also checks `search.debounce_for` and `search.max_wait` using the same duration parser as job dispatch.

## Running tests {#running-tests}

Place integration tests under the application's `tests/` directory or in the relevant crate. Run the workspace tests with the committed lockfile.

Run the application’s tests with Artisan or run every workspace member with Cargo. From Artisan, use Cargo options before the test filter and use `--` after the filter to pass options to Rust’s test harness. An initial `--` immediately after `test` forwards options that overlap with Artisan, such as Cargo’s `--help`.

```sh
./artisan test --locked --test feature artisan_inspire_prints_an_attributed_quote -- --exact
cargo +1.99.0 test --workspace --locked
```

Artisan runs Cargo from the application root, streams its output and returns its exit status. It uses the `CARGO` executable from the environment when set, otherwise `cargo` from the executable search path.

## Parallel Tests {#parallel-tests}

```sh
./artisan test --parallel --processes=4 --locked --test feature
./artisan test --parallel --processes=2 --test feature health -- --exact
./artisan test --parallel --test feature -- --list
```

Cargo builds the test artifacts once. The native runner lists matching libtest cases and runs each case in its own child process, with `--processes` limiting concurrent children. Each child receives a distinct string `TEST_TOKEN`. A failed case makes the command return 1; Ctrl+C returns 130. Listing does not run the cases. Filters, `--exact`, `--skip name`, `--ignored`, `--include-ignored`, `--nocapture`, and `--show-output` are supported; unsupported harness options return an error. Ordinary `artisan test` keeps forwarding to Cargo.

Register hooks in a testing Provider's boot method, where the application facade context is active:

```rust
use openrust::{
    contracts::foundation::Application as _,
    support::facades::ParallelTesting,
    testing::ParallelTestError,
};

pub fn register_parallel_hooks() -> Result<(), ParallelTestError> {
    ParallelTesting::set_up_process(|app, token| Box::pin(async move {
        app.config()?.set("testing.token", token)?;
        Ok(())
    }))
}
```

Use `set_up_test_case` / `tear_down_test_case` for callbacks receiving the actual mutable `TestApp`; process and database hooks receive the actual application and token. `set_up_test_database_before_migrating` and `set_up_test_database` run around the first migration preparation of a managed MySQL fixture. Repeated refreshes do not repeat them. A callback or migration failure does not turn the existing database into a newly created one on retry.

Generated feature tests use `TestApp::run_parallel_test`. Wrap existing feature-test bodies with it to run the test-case hooks and, in a native parallel child, the process hooks. The wrapper runs teardown after a returned error or panic. `ParallelTesting::run_process` is available for a custom runner; the six `call_*_callbacks` methods can also be invoked explicitly. Do not wrap the native child in a second process lifecycle.

`option` and `token` preserve false versus string values. `resolve_options_using(Some(Arc::new(...)))` and `resolve_token_using` install application-local resolvers; None restores the captured process environment. Resolver errors propagate. Native callbacks receive typed application/fixture arguments and may resolve other services through the application. They run outside registration locks and may reenter registration.

Default application services prepare a global cache prefix of `original_prefix + test_<token>_` before test-case callbacks. `--without-cache` preserves the configured prefix. Existing store rules remain: store-level prefixes take precedence, file-cache paths are unchanged, and a repository resolved before setup keeps its prefix until explicitly purged. String prefixes retain their original base across repeated setup; explicit null follows the fixed recapture behavior, so prefer a string prefix.

When `view.compiled` is enabled, the process creates `original_path/test_<token>`. Setup updates both the configuration and any already resolved View or Blade compiler; retained view instances also use the new directory. Normal process teardown removes only that token's directory, preserving its parent and other tokens. A missing or disabled compiled path is left alone. An explicitly null path can be recaptured after configuration changes. Custom tokens used in paths reject separators and reserved characters before filesystem changes.

The application binding enables these defaults. A standalone `testing::ParallelTesting::new` remains a bare lifecycle service; use `with_default_isolation()` when creating a custom replacement that should retain the standard isolation behavior.

The current native adapter uses an isolated process per test, rather than keeping a worker alive across multiple cases. Existing owned MySQL fixtures still create and clean their own databases. Automatic database-testing strategy integration, asynchronous hook/database cleanup on cancellation, and native Linux/Windows process acceptance remain separate open items; they are not provided by the lifecycle API alone.

Test-case teardown invokes registered cleanup callbacks without preparing cache prefixes or compiled-view paths again; configuration changes made by the test remain visible to those callbacks.

### Reusable parallel databases

Declare database use with `TestApp::with_parallel_database()` before `run_parallel_test`. In parallel children, the default connection switches to `<original_database>_test_<token>`; an existing database is reused and is kept by default. A missing database is created, then the two database hooks run once. SQLite `:memory:` is left unchanged. Existing owned MySQL fixtures already have their own databases and cannot combine the two ownership modes.

```sh
./artisan test --parallel --recreate-databases --drop-databases --test feature
./artisan test --parallel --without-databases --test feature
```

`--recreate-databases` drops the token database during process setup; `--drop-databases` drops it during normal process teardown. `--without-databases` disables switching, creation and both drop options. The original database is preserved by these operations. Connection URLs, read/write candidates and PostgreSQL direct endpoints all follow the selected token database; credentials and other connection options are retained.

The marker declares database use; it does not automatically select a migration or reset strategy. Run the required migrations through `test.artisan(["migrate", "--force"]).await.assert_successful()` inside `run_parallel_test`. Explicit migration and repeated migration are supported on SQLite, MySQL and PostgreSQL. Automatic migration/transaction/reset wiring for every database-testing strategy remains open; do not assume the owned-MySQL reset helpers accept reusable databases.

## Test environment {#test-environment}

Artisan sets `APP_ENV=testing` for the Cargo child process. When the application boots with that setting, it selects `.env.testing` if present and otherwise reads `.env`. The bootstrap supplies `array` for `CACHE_STORE` and `SESSION_DRIVER` when neither the process environment nor the selected file defines them. Keep test database settings in the test environment and clear any application configuration cache with `./artisan config:clear` before changing its settings.

## Creating a test application

Use `TestApp` to create an application with its own temporary root and service container. Create local fixtures under `test.root()` before boot. The callback receives the normal application builder and can register the providers, routes and configuration required by the test.

```rust
use openrust::{contracts::foundation::Application as _, testing::TestApp};

#[tokio::test]
async fn boots_a_test_application() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| builder)?;
    std::fs::write(test.root().join("fixture.txt"), "test data")?;
    test.boot().await?;
    assert_eq!(test.app().config()?.get("app.env"), Some("testing".into()));
    Ok(())
}
```

`boot` runs the application bootstrap without binding a port. The default configuration uses the `testing` environment. A custom configuration loader supplies its own settings. Each fixture removes its temporary directory when dropped. The helper leaves the process environment and working directory alone.

Write `.env.testing` under `test.root()` before the first `boot`, HTTP request or Artisan command. A configuration loader can read the fixture’s values from its environment argument. The fixture gives the loader `APP_ENV=testing` and ignores inherited `APP_CONFIG_CACHE`, `APP_PACKAGES_CACHE`, `APP_ROUTES_CACHE` and `APP_EVENTS_CACHE` paths. To use a custom route cache in a fixture, set `APP_ROUTES_CACHE` in its `.env.testing`.

## Test attribute {#test-attribute}

Use `#[openrust::test]` for synchronous or asynchronous tests. A test with no arguments runs without an application. Use `app = path::to::factory` to boot an application and run the test inside its service container. A named factory also sets the scope when the test takes no argument. The factory returns a fresh `Application` for each test.

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn checks_rust_values() {
    assert_eq!("42".parse::<u32>().unwrap(), 42);
}

fn test_application() -> Application {
    Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([("app".into(), serde_json::json!({"locale": "en"}))].into())
        })
        .with_route_files(openrust::foundation::configuration::Routing::default().health("/up"))
        .create()
}

#[openrust::test(app = test_application)]
async fn health_check(app: Application) {
    app.get("/up").await.assert_ok();
}
```

The application skeleton supplies `app::testing::create`, so application tests can take an `Application` without naming a factory. The default factory shares the application assembly and runs on a fresh in-memory SQLite database per application. The factory runs registered migrations during boot and rolls back writes after each application test. Use `app::testing::configure()` to customize the factory. If your project only builds a binary, use an explicit factory.

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn health_check(app: Application) {
    app.get("/up").await.assert_ok();
}
```

### Configuring an application factory {#application-test-environment}

`for_testing` uses the supplied directory as the application root and reads `.env.testing`, falling back to `.env` when the test file is absent. Process environment values take precedence over the file. Missing settings use local test defaults, including in-memory cache and sessions, a synchronous queue and a fresh encryption key when the key is blank.

```rust
use openrust::{Application, foundation::configuration::Routing, support::facades::Config};
use openrust::testing::MakesHttpRequests;

fn test_application() -> Application {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    Application::configure_at(root.clone())
        .for_testing(&root)
        .with_env("APP_NAME", "Billing")
        .with_config(|_, env| {
            Ok([("app".into(), serde_json::json!({
                "name": env.get_utf8("APP_NAME")?,
                "env": env.get_utf8("APP_ENV")?,
                "locale": "en",
            }))].into())
        })
        .with_route_files(Routing::default().health("/up"))
        .create()
}

#[openrust::test(app = test_application)]
async fn configured_application(app: Application) {
    assert_eq!(Config::string("app.name").unwrap(), "Billing");
    assert_eq!(Config::string("app.env").unwrap(), "testing");
    app.get("/up").await.assert_ok();
}
```

`with_env` and `with_envs` apply to one application and take precedence over the loaded values. `replace_env(Env::from_iter(...))` starts from only the supplied values. These builder options load configuration directly so a previous configuration cache cannot hide the override. Use the names `array` for cache and sessions and `null` for discarded broadcasts.

### Repeatable test data {#test-faker-seed}

The application test macro seeds Faker from the fully qualified test name. Repeating the same test with the same inputs and call order produces the same random sequence. Each application and locale keeps its own generator. Call `reseed` on the Faker instance when a fixture needs a fixed sequence independent of the test name.

```rust
use openrust::{Application, database::eloquent::factories::fake};

#[openrust::test]
fn same_seed_repeats_the_sequence(_app: Application) {
    let faker = fake(Some("en")).unwrap();
    faker.reseed(42);
    let first = faker.uuid();
    faker.reseed(42);
    assert_eq!(faker.uuid(), first);
}
```

## Creating tests {#creating-tests}

Artisan generates feature tests in `tests/feature/` and unit tests in `tests/unit/`. A generated feature test boots a temporary application and checks its health route. A generated unit test uses Rust’s standard test harness.

```sh
./artisan make:test HealthTest
./artisan make:test GreetingTest --unit
```

Declare `mod health_test;` in `tests/feature/main.rs` and `mod greeting_test;` in `tests/unit/main.rs` so Cargo can discover the files. For nested names, declare each parent module too. Then run the selected tests.

```sh
cargo +1.99.0 test --locked --test feature test_health_test
cargo +1.99.0 test --locked --test unit test_greeting_test
```

For tests that need private application modules, place the file in `tests/unit/` and declare it in `tests/unit/mod.rs`. The root `lib.rs` includes this module only for tests. Run these tests with `cargo test --locked -p openrust --lib`. Avoid declaring them again in the separate `tests/unit/main.rs` test crate.

Use `-f` or `--force` to replace a generated file. To customize the templates, add `stubs/test.rs.stub` or `stubs/test.unit.rs.stub` at the application root. The generator substitutes `{{test}}` with the Rust function name.
