# Package Development

## Installation and service providers

Add the package as a Cargo dependency. OpenRust discovers packages declared for the active target and features. For a manual registration, add the provider in `bootstrap/providers.rs`.

Use `config(&self, config, env)` for startup defaults and `register` for service bindings. Call `merge_startup_config(config, defaults, key)` to preserve application keys at the top level. Call `replace_startup_config_recursively(config, defaults, key)` to also preserve nested keys and array indices. The defaults must be a JSON object or array. Configuration cache hits skip the provider’s synchronous configuration hook. Put startup defaults in a regular provider when the service itself uses a deferred provider.

## Managing official extensions {#managing-official-extensions}

Use `./artisan install:list` in the application source tree to compare Cargo's default features with the executable you are running. Changes to the source manifest take effect after you rebuild the application and restart its long-running processes.

```sh
./artisan install:sms --dry-run
./artisan install:sms --no-interaction
./artisan uninstall:sms --dry-run
./artisan uninstall:sms --offline --no-interaction
```

Stop every application replica, scheduler, job producer and worker before confirming `--offline`. Application jobs can also use extensions for rendering or encoding. Include other queues the application has used with `--queue-connection=<name>`, including connections selected by your code or a Horizon supervisor. The check covers database job tables and standalone Redis queue keys, and rejects remaining jobs, retryable failures, or an unverified backend. Resolve pending work with the previous build before retrying. Clustered Redis and other unsupported queue backends are refused when selected for inspection. Keep the deployment stopped until you have rebuilt and verified the configuration.

Check any work held by an external service before stopping the deployment. For example, wait for an upstream AI batch and retrieve its results while the gateway is still running. The local queue check cannot establish the state of such a batch.

The installer preflights Cargo changes in an isolated source copy. A dependency conflict or a build failure leaves the manifest intact. Uninstalling disables the Cargo feature while preserving your configuration, application code, published resources, migration history, and data. Reinstall with the same install command. The extension may still need its regular setup commands or configuration after the build. A preview makes no source edits. There is no purge option.

## Package discovery {#package-discovery}

A package opts in through its Cargo manifest and exports `package_providers() -> Vec<Box<dyn openrust::support::ServiceProvider>>`. This example also exports a typed Rust alias.

Optional dependencies enter the compiled catalog when their feature is enabled. To check both builds, run `package:discover` and `vendor:publish --tag=<tag>` with the feature enabled and disabled. Each command uses the package providers linked into that executable.

```toml
[package.metadata.openrust.discovery]
version = 1
providers = true
aliases = { ExampleFacade = "facades::Example" }
```

OpenRust applications run `openrust_package_discovery::generate()` from `build.rs` and install the generated catalog through `with_packages`. The application compiles the factories and aliases. An executable can start from the linked catalog in a deployment without Cargo.

`bootstrap/packages.rs` exposes the compiled catalog through `manifest()`. The application entry point calls `.with_packages(super::packages::manifest())`; register application providers separately in `bootstrap/providers.rs`. Do not edit generated files or manually list discovered packages. Compiled Rust aliases are available through `crate::bootstrap::packages::package_aliases`; their availability follows the selected features and discovery exclusions.

Add `dont-discover = ["example-package"]` under the application’s `[package.metadata.openrust.discovery]` with `version = 1`. Use `["*"]` to opt out of all discovery. A package can also declare package names to exclude. A manually registered provider still runs when its package is excluded.

HTTP and Artisan startup use the linked catalog directly. To inspect the packages linked into a build, run `./artisan package:discover` to list their names and export the catalog to `bootstrap/cache/packages.json`. Set `APP_PACKAGES_CACHE` to choose a different export path. Run `./artisan clear-compiled` to remove the exported file. Rebuild the executable after changing dependencies, features, or exclusions.

After the application resolves its environment, `get_cached_packages_path()` returns the export path. The directory of deferred service providers is linked into the executable.

## Resources

In the provider's `boot` hook, register resources with the application.

| Method | Resource |
| --- | --- |
| `load_routes_from` | A compiled function that declares routes with `Route`. The application registers these routes after its own routes. |
| `load_views_from` | A view directory and namespace. For `probe::welcome`, the app's `resources/views/vendor/probe/welcome.html` takes precedence over the package view when using the default view root. |
| `load_translations_from` | A translation directory and namespace. For `probe::messages.title`, `lang/vendor/probe/en/messages.json` can override the English title while other keys still fall back to the package. |
| `load_json_translations_from` | An anonymous JSON translation root. The application’s locale JSON overrides matching package keys. |
| `load_view_components_as` | A compiled component registered by prefix and alias. For example, prefix `probe` and alias `badge` render as `<x-probe-badge />`. Anonymous components under a package’s `views/components` are available as `<x-probe::badge />`. |
| `load_migrations_from` | A static slice of compiled `MigrationEntry` values. Artisan applies and rolls back those entries using the application's migration ledger. |
| `commands` | A compiled function that registers commands with `Artisan` when the console kernel boots. |

Register package HTTP routes from an eager provider so they are available during route assembly. Ship the view and translation files with the application and pass their deployed directories to the provider. For a runnable host and provider, see the [independent crate fixture](https://github.com/hongyukeji/openrust/tree/master/vendor/openrust-framework/tests/fixtures/package).

### Compiled package assets {#compiled-package-assets}

Register a directory of static files when assembling the application's routing. The macro resolves its directory from the crate's Cargo manifest.

```rust
use openrust::foundation::configuration::Routing;

let routing = Routing::default().assets("theme", openrust::embed!("resources/assets"));
```

The files are available at `/vendor/theme/<path>` for GET and HEAD. An explicit application route has priority. For unmatched paths, `public/vendor/theme/<path>` can override a package file. Registering the namespace again replaces its directory.

The embedded response includes an ETag. A matching version in the [asset URL](../the-basics/urls.md#package-asset-urls) enables immutable caching. With `APP_DEBUG=true`, edits in the original directory take effect while it exists. A build without the source directory available at runtime serves its embedded bytes.

## Publishing assets

Use `publishes` for embedded files with application-relative destinations. Use `publishes_paths` for file or directory mappings with application-relative or explicitly configured absolute destinations, such as `app.lang_path("vendor/package")`. Run `./artisan vendor:publish` and start typing to filter providers, tags, or all assets. Move with ↑ and ↓, confirm with Enter, or cancel with Esc. Choose directly with `--provider`, `--tag`, or `--all`. Directory publishing preserves relative file paths. Existing files are preserved by default. Use `--force` to overwrite them or `--existing` to update only files already present.

Combine `--provider` with one or more `--tag` options to select assets by source path. `--all` publishes across providers and tags. `--existing` limits the selection to files already present even when combined with `--force`. Relative source paths resolve within the application. A provider can supply absolute paths for resources installed elsewhere. Within the application, publishing refuses symbolic links in source and destination paths, including during migration name lookup.
