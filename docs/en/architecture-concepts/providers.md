# Service Providers

## Registering Providers

`bootstrap/providers.rs` lists the application service providers shared by HTTP and Artisan. It registers the default `AppServiceProvider` from `app/providers/app_service_provider.rs`. This provider supplies the application’s `register` and `boot` hooks.

The selected kernel loads configuration, runs all eager providers’ `register` methods, and then runs their `boot` methods. See the [request lifecycle](lifecycle.md).

Use `with_providers_config` to register providers in a Builder closure. Call `add` for a concrete provider and `extend` for boxed instances. You can also pass an existing vector directly to `with_providers`. Calls append providers in order.

```rust
let builder = builder.with_providers_config(|providers| {
    providers.add(ReportServiceProvider);
});
```

## Generating Providers {#generating-providers}

From a source checkout, generate a provider and add it to the application’s compiled provider list.

```sh
./artisan make:provider Reports/ReportServiceProvider
```

The command creates `app/providers/reports/report_service_provider.rs`, declares the modules, and appends the provider to `bootstrap/providers.rs`. It recognizes the standard provider list in both single-line and multiline form. Rebuild the application before using it. The generated hooks are ready for your service bindings and initialization.

Use `-f` or `--force` to replace the provider source. If Artisan cannot locate the provider list in a custom bootstrap, it reports where to register the provider. Use `stub:publish` to publish and customize `stubs/provider.rs.stub`.

## Writing Service Providers

Implement `openrust::support::ServiceProvider` and list the provider in `bootstrap/providers.rs`. Override `register` to bind services and `boot` to initialize them after every provider has registered. Both hooks have successful no-op defaults; implement only the hooks your provider needs. `register` and `boot` return asynchronous futures, allowing registration dependencies and initialization to await I/O.

Providers are deduplicated by their concrete Rust type, retaining the first registration. Successful bootstrap is idempotent. If registration or boot fails, later stages do not run, and the same application cannot retry a partially completed bootstrap. The error identifies the provider and phase while preserving the original source for reporting. Construct a new application to retry initialization.

Provider hooks run inside their application's facade scope. HTTP and Artisan share the same provider lifecycle, while their execution scopes and containers remain separate between applications. See [container bindings](container.md#binding) and [facades](facades.md#how-facades-work).

## Deferred Providers

Startup configuration runs in provider registration order before the application callbacks. On a configuration cache hit, the application uses the cached values. For a factory-backed provider, declare startup settings with `DeferredProvider::new(factory).with_config(|config, env| { ... })`. The callback receives the configuration repository and selected environment. The provider factory runs when the service loads.

Implement `openrust::contracts::support::DeferrableProvider` and declare exact service keys in `provides()`. Register a `DeferredProvider::new(factory)` in the existing provider list. The compiled factory replaces PHP class-name construction; static metadata does not instantiate the provider. Type deduplication uses the underlying provider type. HTTP leaves unused providers unloaded; the Console Kernel calls `load_deferred_providers()` before registering commands.

`Application::make::<T>().await` and `get::<T>(key).await` wait for a deferred provider. Container callers use `make_async` / `get_async`; facades offer `get_facade_root_async`. Synchronous lookups of an uninitialized deferred service return `DeferredServiceRequiresAsync` rather than blocking Tokio. Synchronous binding factories must receive already initialized dependencies; they cannot await another provider. Both `register` and `boot` return futures, so a registration hook can await `app.make()` for another provider.

Use an [asynchronous factory](container.md#asynchronous-factories) to resolve deferred dependencies automatically inside construction.

```rust
use std::{error::Error, sync::Arc};
use openrust::{
    container::ServiceKey,
    contracts::{container::Container as _, events::Dispatcher as _, foundation::Application as _, support::DeferrableProvider},
    events::{Dispatcher, EventContext, NamedEvent},
    foundation::Application,
    http::HttpFuture,
    support::{DeferredProvider, ProviderResult, ServiceProvider},
};

struct Client;
struct ClientProvider;
impl DeferrableProvider for ClientProvider {
    fn provides() -> Vec<ServiceKey> {
        vec![ServiceKey::typed::<Client>()]
    }

    fn when() -> Vec<&'static str> {
        vec!["reports.opened"]
    }
}
impl ServiceProvider for ClientProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container().singleton_async::<Client, _>(|_| Box::pin(async {
                tokio::task::yield_now().await;
                Ok(Arc::new(Client))
            })).await?;
            Ok(())
        })
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut app = Application::configure_at(std::env::current_dir()?)
        .with_providers(vec![Box::new(DeferredProvider::new(|| ClientProvider))])
        .try_create()?;
    app.boot().await?;
    assert!(app.is_deferred_service(ServiceKey::typed::<Client>()));
    let events = app.make::<Dispatcher>().await?;
    events.dispatch(Arc::new(NamedEvent::new("reports.opened", ())), &mut EventContext::new()).await?;
    let client = app.make::<Client>().await?;
    assert!(Arc::ptr_eq(&client, &app.make::<Client>().await?));
    Ok(())
}
```

An existing explicit instance bypasses an unused loader. Aliases are normalized before loading. Concurrent callers share registration and wait for boot; declared services remain inaccessible to other callers while boot is pending. The owner may resolve its own registered service during boot. A failed or cancelled boot leaves an explicit failure gate; create a new application to retry it. This concurrent readiness protection is a Rust adaptation beyond PHP’s sequential execution. Already contributed container values are retained.

Loading consumes the trigger key only. Sibling keys remain in the deferred directory until `load_deferred_providers()` completes. Registration errors retain contributions and consume that key; a later unconsumed key retries with a fresh compiled factory instance. Registering an already constructed deferred provider with `is_deferred()` and `provides()` reuses that object on retries; use `DeferredProvider` when constructor behavior matters.

When a service key triggers a provider before boot, the provider joins both the booting callbacks and the registered provider list, so its boot hook runs twice. Before boot, an event trigger instead joins the normal provider list at its registration position and boots once. Providers first used during a boot hook join the boot tail. After application boot, the trigger waits for registration and boot to finish.

### Loading Providers on Events {#loading-providers-on-events}

Declare event names in `DeferrableProvider::when()`. The application installs these listeners before registering application providers. An event that registers the provider preserves its deferred service keys and concurrent service and event triggers share the same registration. The dispatcher returns the registered provider’s Rust type name as a listener value, so `until` can stop at that listener. A failed registration may be retried by another event. A failed boot retains the normal deferred provider failure gate.

The application builds its provider directory from compiled metadata when it is created.

Register compiled constructor metadata in `register` when a concrete type should support automatic injection without a service factory. This does not mark the type bound or instantiate it. See [automatic constructor injection](container.md#automatic-constructor-injection).

## Checking Loaded Providers

Use `app.providers().names()` to inspect the configured Provider types. The list is available before startup and follows registration order, with package Providers first. Each type appears once. Deferred Providers appear as soon as they are configured. Framework Providers are internal.

Call `app.provider_is_loaded(std::any::type_name::<MyProvider>())` to check a provider's compiled class identity. The result becomes true after `register` succeeds, before `boot`; a failed or cancelled registration is not marked. A later boot failure retains the successful registration. Merely declaring a deferred provider does not load it. A custom diagnostic `name()` does not change its class identity. Each application owns its own loaded-provider set. Rust's `type_name` replaces PHP's `MyProvider::class` expression.
