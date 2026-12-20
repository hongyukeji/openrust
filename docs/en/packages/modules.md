# Modular development

Keep each business domain in a separate package under `modules/<name>/`, with its own resources and migrations. Enable [CMS](cms.md), [Blog](blog.md) and [Forum](forum.md) independently or together. Each brings in `admin-api`. Enable [Admin](admin.md#installation) separately for the built-in UI.

## Installation and access {#installation}

From the application root, configure an application key and a database first. This example adds Blog, Forum and the UI to the default build. Run just the relevant install command for a single module. On Windows use `.\artisan.bat`.

```sh
./artisan install:admin
./artisan install:blog
./artisan install:forum
cargo build --locked
./artisan module:list
./artisan migrate
./artisan admin:user --create
cargo run --locked
```

For an existing user, replace the creation command with `./artisan admin:user 42` using their ID. This updates the shared administrator role. Sign in, create records at `/admin/blog-articles` and `/admin/forum-topics`, then read them through the [session API](admin.md#api) as the same user. Management endpoints default to the `/api/admin/v1` prefix. Grant other roles only the abilities they need.

For a one-off run use `cargo run --locked --features admin,blog,forum`. Use the same features for migrations, authorization and startup. When using `./artisan`, keep the required features alongside existing ones in `[features].default` in the root `Cargo.toml`.

## Create a module {#create}

For a local module named Catalog, the generator creates `modules/catalog/` and registers the optional dependency `module-catalog` and feature `catalog` in the root manifest. The package already declares `openrust-admin`. Import it as `openrust_admin` in Rust.

```sh
./artisan make:module Catalog
cargo tree --features catalog
./artisan module:enable Catalog --dry-run
./artisan module:install Catalog
cargo build --locked
./artisan module:list
```

`cargo tree` updates the lockfile. Either `module:enable` without `--dry-run` or `module:install` runs preflight checks and enables the local module. Compare the manifest with the running binary using `module:list`. Rebuild and restart long-running processes after changes.

## Discovery, migrations and seeding {#providers}

`src/lib.rs` exports `package_providers()`. Register migrations in `src/providers/mod.rs` as in Blog. Each migration exposes a `Definition` to its parent module. Files run in name order. Use distinct timestamps, table names and a module prefix. The generated `build.rs` tracks the directory. Recompile when adding or removing files.

```rust
openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/blog");
```

Run the global `./artisan migrate` first for shared tables. From a source checkout, `./artisan module:migrate Catalog` selects only registered migrations under `modules/catalog/database/migrations/`. Define a `#[openrust::database::seeder(default)]` function in the package before calling `./artisan module:seed Catalog`.

## Models, controllers and services {#code}

```sh
./artisan make:model Product --module=Catalog
./artisan make:controller ProductController --module=Catalog
```

The commands write to `src/models` and `src/http/controllers`. A module controller cannot also generate a host model or request. Declare child modules in a new module’s `src/lib.rs`, merging with existing declarations as needed.

```rust
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
```

The generated model includes only `id`. Add fields, writable attributes and a migration. Rebuild and check the table with `./artisan model:show Product --module=Catalog --json`. Use Forum’s reply routes as a controller example. Put multi-record operations in `src/services/`, as Blog does with `reviews::publish_due`.

## Routing, configuration and assets {#resources}

Follow the provider in `modules/blog/src/providers/mod.rs` to integrate with the application.

1. Merge configuration under a dedicated key with `merge_startup_config` in `config`. In `register`, use `app.register_services` to attach `routing().web(...)` and optionally `routing().api(...)`. Scope visitor access separately.

2. Register bundled templates with `views().namespace("blog", openrust::embed!("resources/views"))`. In `boot`, expose selected configuration files with `publishes` and load `lang/<locale>/admin.json` through `load_bundled_translations_from`. Set the resource’s `TRANSLATIONS` to a key such as `blog::admin.articles`. Rebuild after changing embedded files.

## Admin integration and module boundaries {#admin}

Once the table exists, [generate a resource](admin.md#generate) with `./artisan make:admin-resource Product --module=Catalog --generate`. For a handwritten resource, register it once using `register_resource!`. Follow `modules/blog/src/admin/resources/articles.rs` for a unique `PATH`, `ABILITY`, label and fields. Scope queries in `scope` and assign ownership from the session in `creating`. See `modules/forum/src/admin/resources/topics.rs` for options and filters. Review writable fields and [write hooks](admin.md#write-hooks). Test CRUD with one account and denied access with a second.

Communicate through public types and services. When [sharing resources across modules](admin.md#cross-module-select), declare a direct package dependency, enable both modules in the host and check permissions. Keep optional integrations in the consuming module and avoid cycles.

To refresh local state after another module writes a record, subscribe to [resource changes](admin.md#write-hooks). Depend only on the Admin event type and filter by path. A disabled producer sends no events.

## Disable and restore {#disable}

Check dependencies with `./artisan module:disable Catalog --dry-run`. Stop producers and schedulers, drain pending and in-flight jobs, then stop all replicas and workers before running `./artisan module:disable Catalog --offline`. Source files and tables remain available. Verify existing data after reactivation. Rebuild, restart and check `module:list` after each change.
