# Upgrade Guide

## Native Rust API names

Update application and extension Rust calls to native names such as `with_routing`, `handle_command`, `get_facade_root`, `Db`, and `Url`. Current pre-release sources use one set of names rather than permanent camelCase aliases. Rebuild generated Rust code and custom trait implementations. JSON keys, queue payloads, event strings, CLI names, database contents, and existing template expressions keep their contracts; do not apply a text replacement to stored data. See [API naming and checks](../reference/api.md).

## Moving from the v0.x source line

When migrating code that matches `http::RequestValue`, handle `RequestValue::Number` for JSON numeric fields read through `Request::all`, `Request::only`, or `Request::field`. Use `as_number()` to access the exact number and its integer or floating-point conversions. [Request input](../the-basics/requests.md#retrieving-all-input-data)

Custom validation rules that match `validation::InputValue` must also handle its `Number` variant. Call `as_exact_number()` when the rule needs the submitted digits. [Custom validation rules](../the-basics/validation.md)

For PostgreSQL query results, update any `String` fields that read UUID, numeric, or temporal columns to the corresponding Rust type. If a caller needs a textual projection, cast the column with `::text` in SQL. [Database queries](../database/getting-started.md#sql-templates)

Prepare a new checkout and compare its `.env.example` with the application's settings. Move the application's route, provider and configuration code into the current bootstrap layout. Map `APP_SERVER_HOST` to `APP_HOST` and `SERVER_PORT` to `APP_PORT`, and check the public `APP_URL`. Build and deploy the new `main` executable. Source commands run through `./artisan`, and deployed commands run through `./main artisan`. [Application lifecycle](../architecture-concepts/lifecycle.md)

## Preserve application state

Back up the database and persistent storage. Keep the production application key when existing data depends on it. Validate encrypted data, cookies and sessions using a copy of the old environment. Verify the database schema and migration ledger against the current migrations before running them on production data. Run migrations and application-specific data conversions against the copy first. [Migrations](../database/migrations.md) · [Encryption](../security/encryption.md)

## Validate the deployment

Build the new artifact from its lockfile, start it with staging configuration and verify `/up`, application routes, Artisan commands and any queue workers. Check view, translation and public files at their deployed paths. Keep the previous binary and deployment settings available. If a migration is incompatible with the old binary, coordinate rollback with a database restore or a tested reverse migration. [Deployment](../getting-started/deployment.md)
