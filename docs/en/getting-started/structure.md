# Directory Structure

## Application directories

The root `main.rs` connects Tokio to `app::configure().try_create()`. The `app` library entry in `lib.rs` shares that assembly with the test factory in `testing.rs`. `Cargo.toml` and `Cargo.lock` define the application, workspace and locked dependencies. Application code is in `app/`, compiled configuration loaders in `config/`, and Web, API and channel declarations in `routes/`.

The framework lives in `vendor/openrust-framework/`. Views are in `resources/views/`, website files in `public/`, and the public storage disk in `storage/app/public/`. Tests belong in the root application's or the owning crate's `tests/` directory.

## Models, persistence and services

`app/models/model.rs` exposes the Eloquent `Model` trait for application models. Implement it as `User` does to define mappings, casts and relationships, and override its defaults where needed. Keep generated table and column constants near the top of the model.

`app/repositories/repository.rs` exposes `EloquentRepository<M>` and `Repository`. Use `EloquentRepository::<M>::new()` for standard CRUD. For custom queries, implement `Repository` with `type Model = M` and override `query` or the individual operation. `UserRepository` shows how to add a named query. Pass a filtered builder to `paginate`. A query filter does not populate attributes on `create`. `update` and `delete` act on the model supplied by the caller, so first select it within the authorized scope.

`app/services/service.rs` exposes `TransactionalService`. Implement `connection` to choose the connection for the workflow and call `transaction` to run related writes on that connection. `UserService` shows constructor injection and an update inside a transaction on the model's connection. A controller, command or job can call the same service after checking authorization and validating input.

## The Bootstrap Directory

The application’s `bootstrap/` directory contains the declarations used to construct the application.

`bootstrap/app.rs` declares configuration, routes and middleware. `bootstrap/mod.rs` exposes the application factory to the library entry point. `bootstrap/providers.rs` lists the application’s [service providers](../architecture-concepts/providers.md#registering-providers).

Use `with_routing` for Web, API, channels and the health path. Put application commands in `app/console/commands/` and define the schedule in `app/console/mod.rs`.

For the order in which the framework uses these declarations, see the [request lifecycle](../architecture-concepts/lifecycle.md).
## Application Builder Hooks

`Application::configure` accepts `with_bindings::<T, _>`, `with_singletons::<T, _>`, and `with_scoped_singletons::<T, _>` factories. Chain one registration per Rust type; factories return `Result<Arc<T>, BindingResolutionError>`. Transient bindings resolve every time, singletons belong to the application, and scoped singletons belong to the current request or queue task.

`registered`, `booting`, and `booted` run in that order around provider boot, and successful application boot is idempotent. If a caller stops waiting for `app.boot()`, the next caller resumes the same startup. A failed hook stops subsequent phases and makes boot fail. If a hook panics during `app.boot()`, the startup error retains the panic location in its source. `with_schedule` receives the final application configuration and registers tasks during startup. The scheduler executes those tasks separately. `prefers_json_responses(true)` enables JSON preference at the booted phase for broad Accept headers. An explicit exception JSON policy keeps priority.

Use `booted(|container| async move { ... })` to initialize shared services after providers boot. The callback receives the application's shared container and may return `()` or `openrust::Result<()>`. Existing synchronous callbacks that receive an Application reference use `booted_sync`.
