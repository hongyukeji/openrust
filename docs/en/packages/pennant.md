# Pennant

Pennant checks every application migration group for `feature::table!()`. Declare it at most once across all groups. Invalid typed store configuration is reported as `StartupError::Features`.

## Installation {#installation}

Enable the `pennant` feature in the application Cargo.toml. To use `./artisan`, add `"pennant"` to `[features].default`, preserving existing features. Package discovery loads `PennantServiceProvider`; the default application needs no extra Provider registration.

## Configuration {#configuration}

The default store is `database`, selected with `PENNANT_STORE`; `array` keeps states within the current lifecycle. The database table is `features` with a unique feature name and scope. Publish configuration when customization is needed:

```sh
./artisan vendor:publish --tag=pennant-config
./artisan migrate
```

Configuration belongs to the package. Published Rust configuration must be registered using the compiled configuration loader, then rebuilt; publishing alone does not execute a new Rust file. Cached configuration uses its stored values and skips package environment reads. The Provider registers the default table migration without querying the database during startup. For a custom table or connection, supply the matching application migration.

## Defining features {#defining-features}

Register definitions in an application Provider after Pennant has booted. A resolver receives an owned `Scope` and returns a JSON value. `define_value` defines a constant. Definitions are shared within the application; resolved values belong to the current HTTP request, Artisan call or queue job.

```rust
let store = app.make::<openrust_pennant::FeatureManager>().await?.store(None)?;
store.define_value("new-api", serde_json::json!(true))?;
store.define("theme", std::sync::Arc::new(|scope| Box::pin(async move {
    Ok(serde_json::json!(if scope == openrust_pennant::Scope::Null { "default" } else { "blue" }))
})))?;
```

## Checking features {#checking-features}

Only JSON `false` is inactive. `null`, zero, empty strings and arrays are active values. An unknown feature resolves to false and emits `UnknownFeatureResolved`; this fallback is not persisted. `all_are_active` requires every feature in every scope; `some_are_active` requires at least one matching feature in each scope.

When two operations resolve the same feature and scope concurrently, both use the first value saved. A later explicit activation can still replace that value.

```rust
let user = store.r#for("user-42");
let enabled = user.active("new-api").await?;
let theme = user.value("theme").await?;
user.load_missing(&["new-api", "theme"]).await?;
let both = user.all_are_active(&["new-api", "theme"]).await?;
```

## Scopes {#scopes}

Use an explicit scope with `for`, `Scope::from_model` for an Eloquent model, or `globally` for a single global scope. Global and anonymous scopes are distinct. Models use the concrete Rust class and primary key; `use_morph_map(true)` switches the class portion to its configured morph alias. `FeatureScopeSerializeable` and `Scope::from_serializable` support custom serialization; `FeatureScopeable` and `for_scopeable` select an identifier for the chosen store.

The default scope reads the identity already resolved by native authentication. For a lazy guard, call `Feature::for_request(request).await?` before checking features, or run authentication middleware first. `EnsureFeaturesAreActive` resolves the default guard itself. Outside HTTP, use an explicit scope or configure `FeatureManager::resolve_scope_using`.

## Typed flags {#typed-flags}

With the `pennant` feature enabled, use `openrust::feature::flag` to declare a typed flag. Pass `&Scope` for authenticated or named scopes, `Option<&Scope>` to resolve for guests, or omit the scope for an application-wide flag. Implement `HasFeatures` with a stable `ScopeKey` on custom scope types. Types implementing `Authenticatable` get scope keys from their IDs.

```rust
use openrust::feature::{self, flag};

#[flag(name = "checkout-preview")]
fn checkout_preview() -> bool {
    false
}

async fn preview_enabled() -> openrust::Result<bool> {
    feature::active(checkout_preview).await
}
```

Return `bool` or `Option<T>` for a rich value. The function can be asynchronous and return `openrust::Result`. `Inject<T>` and `Section<T>` are resolved when the default function runs. Use `before = function` for an override on each check. The override is temporary. With the `array` store, typed flags persist in memory for the application instance.


Use `feature::fake(flag, value)` or `feature::fake_using(flag, |scope| ...)` in an application context. A fake overrides the `before` hook and the stored value for that application instance. `feature::load(flag, scopes)` reads the remaining scopes together and keeps the results in the current request or job context. The next context reads the store again.

When concurrent checks first resolve a typed flag, a valid value already written for the same scope wins. If the stored JSON is malformed or no longer matches the flag type, a typed check can resolve and save a replacement. The database store checks the current value on the primary connection and updates only the invalid value it inspected. If another request saves a valid value during repair, the check uses that value. A successful repair logs a warning.

Use `feature::find(name)` to discover a compiled flag and `scope.features().find(name).await?` to include flags declared by the active store. `feature::defined()` lists compiled flags by stored name. `scope.features().all().await?` reads the values for the scope. For a named flag, `is_for::<Scope>()` checks its scope and `is_rich()` identifies flags that accept a rich value. `feature::everyone()` changes or clears stored values across scopes. A scope without a value still uses the flag's resolver.

`openrust::prelude::*` brings `.features()` into scope for user models, `Option<User>`, and `Option<&User>`. When `activate_with` receives JSON for a flag found by name, an invalid value returns HTTP 422 and leaves the stored value intact.

For a gradual rollout, call `openrust::lottery::Lottery::odds(1, 10).draw()` in the scoped flag resolver. The first result is stored for each scope, and repeated checks reuse it until the flag is forgotten. Application-level lottery test controls affect new resolutions.

## Typed feature stores {#typed-feature-stores}

When a typed flag resolves an injected service, a failure names the flag in the diagnostic. Application errors from the service retain their HTTP status and headers. A failed resolution leaves the flag unset, so the next check can retry.

Read the effective configuration with `Section<openrust::config::features::Features>`. It exposes `store`, `connection`, and `table`. The `Store` enum represents `Memory`, `Database`, or `Custom(name)`. A flag resolver can take this section as an injected argument. Duplicate stored names prevent startup, and the error identifies both Rust declarations.

Set `FEATURE_STORE=memory` for application-local memory or `FEATURE_STORE=database` for database storage. `DB_FEATURE_CONNECTION` selects the database connection and `DB_FEATURE_TABLE` defaults to `features`. Apply a migration for a custom table or connection. Existing applications can continue to choose the typed store through `PENNANT_STORE` when `FEATURE_STORE` and the database settings are absent.

In the `testing` environment, typed flags default to memory when the application supplies no store settings. An explicit store selection takes precedence.

To manage the standard table from the application, put `openrust::feature::table!();` in a Rust migration under `database/migrations/` and run `./artisan migrate`. It creates `features` with a unique index on `(name, scope)` and supports rollback. When the package migration already created the table, its existing migration record continues to cover the table.

Implement `openrust::feature::FeatureStore` to read and write JSON text keyed by feature name and `ScopeKey`. Register the factory with `services.features().extend("remote", factory)` inside `with_services`, then set `FEATURE_STORE=remote`. Names are case-insensitive. The selected factory receives the application container and runs once during startup. A factory error prevents startup.

Have `FeatureStore::defined_for` return names defined by the store. A scoped `find` or `all` includes those flags, and a missing stored value reads as inactive. An explicit activation writes a value. `feature::everyone()` updates existing rows or clears values across scopes.

## Requiring a typed flag on a route {#require-feature}

Attach `RequireFeature::new(checkout_preview)` with `.middleware(...)` on a route. The middleware checks a global flag or resolves the current user for a user-scoped flag. Guests get the inactive value for a flag that takes `&User`. A flag that takes `Option<&User>` can define a result for guests. Add multiple instances when the route requires several flags.

An inactive flag returns HTTP 400 by default. Debug responses include the stored flag name. Use `RequireFeature::new(checkout_preview).otherwise(upgrade)` to run an alternative route handler that can receive the original request's arguments and injected services. For scopes such as teams, resolve the scope in application middleware and call `scope.features().active(flag).await?`.

## Sharing flags with Blade {#share-features}

Attach `openrust::feature::ShareFeatures::<User>::new()` to a route or web middleware group. Each request loads the current user's flags, or their guest values, together with global flags in one batch. Later typed checks in the same request reuse the stored values already loaded.

A custom `FeatureStore::get_many` receives unique flag names in lexicographic order. External flags with the same name are still read separately by scope key.

```blade
@if(feature('checkout-preview'))
    <a href="/checkout">Try the checkout preview</a>
@endif
```

`feature(name)` returns `false` for an inactive flag and the JSON value for an active flag. Use the stored name. Rendering fails if the route is missing `ShareFeatures`, the flag is unknown, or its scope belongs to another type.

## Feature classes {#feature-classes}

Implement `FeatureDefinition`, then register an asynchronous factory with `define_class`. The factory may resolve container dependencies. `name` supplies a custom name; `accepts_null_scope` explicitly replaces PHP parameter reflection. A non-null result from `before` overrides stored values without persisting it. Values already cached take precedence; `flush_cache` lets the hook run again. Returning `None` from `before` delegates to the driver.

```rust
use openrust_pennant::{FeatureDefinition, FeatureFuture, Scope};
use serde_json::Value;
use std::sync::Arc;

struct NewApi;
impl FeatureDefinition for NewApi {
    fn name() -> &'static str { "new-api" }
    fn resolve<'a>(&'a self, _scope: &'a Scope) -> FeatureFuture<'a, Value> {
        Box::pin(async { Ok(Value::Bool(true)) })
    }
}
// Application Provider:
store.define_class(|| Box::pin(async { Ok(Arc::new(NewApi)) }))?;
```

Rust modules and factories are registered at compile time. Runtime PHP class discovery, reflection and macros are not available. Enums can pass their explicit string representation. Factories are lazy; defining a feature does not resolve its dependencies.

`store.discover` accepts compiled registration functions. Use `store.instance::<NewApi>().await?` to obtain a typed class instance with application-specific methods. `is_valid_for_scope` controls which definitions `all` and `load_all` include. Eloquent models gain `features(store)` by importing `openrust_pennant::concerns::HasFeatures`. `define_lottery` reuses the native `Lottery` and stores the first resolved result like other definitions.

## Updating values {#updating-values}

Activation writes to the selected scopes. `activate_for_everyone` updates existing stored scopes; newly encountered scopes still use their resolver. `forget` deletes a state so it can resolve again. The array driver clears its resolved states with `flush_cache`; the database driver retains stored states.

```rust
user.activate("new-api").await?;
user.activate_with_value(&["theme"], serde_json::json!("green")).await?;
user.deactivate("new-api").await?;
user.forget(&["theme"]).await?;
store.activate_for_everyone("new-api", serde_json::json!(true)).await?;
```

## Middleware {#middleware}

Add `EnsureFeaturesAreActive::using(["new-api"])` to a native route group using `Arc::new(...)`. Inactive features return HTTP 400. `when_inactive` accepts a per-instance asynchronous response callback. Configure authentication/session middleware appropriate to the route.

## Commands {#commands}

`pennant:feature` creates a Rust class under `app/features`; declare its module and register the factory in your Provider. `stubs/feature.rs.stub` overrides the template. Existing files are preserved unless `--force` is supplied. Purge commands delete stored values while retaining definitions; `pennant:clear` aliases `pennant:purge`. Use deployed commands through `./main artisan`.

For typed flags, run `./artisan feature:purge` to clear the values in the active feature store. Pass stored names to clear selected flags. Use `--except=name` repeatedly to keep individual flags, or `--except-defined` to keep all flags declared in code. With `FEATURE_STORE=memory`, each process holds its own values.

```sh
./artisan pennant:feature NewApi
./artisan pennant:purge new-api theme
./artisan pennant:purge --except=new-api --except=theme
./artisan pennant:purge --except-registered --store=database
./artisan pennant:clear
```

## Custom drivers and events {#drivers-and-events}

Use `FeatureManager::extend` to register a creator for a configured driver. Implement the native `Driver` contract, including bulk loading. `stored` is optional and reports an unsupported operation by default; enable `supports_set_all` only when implementing a bulk writer. Otherwise updates run one by one with an event after each write. Creators must not recursively resolve their own store. Events use the native Dispatcher: `FeatureResolved`, `FeatureRetrieved`, `UnknownFeatureResolved`, `UnexpectedNullScopeEncountered`, `FeatureUpdated`, `FeatureUpdatedForAllScopes`, `FeatureDeleted`, `FeaturesPurged` and `AllFeaturesPurged`. Retrieval events include cache hits; listener failures propagate to the caller.
