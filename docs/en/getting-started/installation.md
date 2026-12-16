# Installation

## Requirements

Install Rust 1.99.0 or newer with Cargo. OpenRust uses the Rust 2024 edition. The application and the framework crate under `vendor/openrust-framework/` are built together. The first build downloads the dependencies recorded in `Cargo.lock`.

Cargo stores build output in each checkout's `target/` directory by default. Give each checkout its own build directory if you override Cargo's directory settings.

## Full initialization {#complete-initialization}

Before installing the web starter kit or enabling passkeys in a user starter kit, set `API_PREFIX` to a nonempty path such as `api` or `api/admin`. The installer checks the selected environment before registering routes and exits before making source changes if the prefix is empty.

With an existing MySQL database and Redis service, export the connection settings or put them in the application environment file. Supply `DB_URL` or `DB_DATABASE` and `DB_USERNAME`, plus `REDIS_URL` or `REDIS_HOST`. Set host, port, password and TLS configuration as required by your services.

```sh
./artisan install:full --dry-run
./artisan install:full
cargo run --locked
```

`install:full` is non-interactive and checks configuration before writing files. It enables the complete preset with the web and API starter kit, installs package resources, builds the application and runs migrations and HTTP, Artisan and Redis worker checks. It uses Redis for cache, sessions and queues. Provide your own MySQL and Redis services. The command does not require Docker Compose. Configure third-party credentials only for services you use. Process-injected credentials stay in the process environment, so supply them to the application as well. Existing conflicting driver settings require explicit adjustment. `--force` on `install:full` authorizes production migration while preserving existing source customizations. Use `./artisan install:init` for interactive selection.

`install:full` enables the [machine translation package](../packages/translate.md) through package discovery. Configure a named service and supply its credentials when your application needs machine translation.

Single hosts and replicas use the same application configuration. All roles in one deployment share the configured MySQL and Redis services and application key. Deployment tooling coordinates process roles, migrations and shared files.

## Starting the application

Run these commands from the application root. Copy the environment template when creating a new local environment.

```sh
cp .env.example .env
touch database/database.sqlite
cargo +1.99.0 build --locked
./artisan key:generate
./artisan migrate
./artisan inspire
cargo +1.99.0 run --locked
```

The template uses SQLite for application data, sessions, cache and queues. Create the database file and run the migrations before using these services.

The HTTP listener defaults to `127.0.0.1:8000`. Visit `http://localhost:8000/` for the welcome page or `/up` for the health check. Stop the service with Ctrl+C.

The application can also start without an environment file. To choose a different port in `.env`, set `APP_PORT=9081`. With the template’s default listener host, `APP_URL` expands to `http://127.0.0.1:9081`. An explicit process environment value overrides its file value. For example, `APP_PORT=9081 cargo +1.99.0 run --locked` selects port 9081. See [configuration](configuration.md) for URL overrides and environment selection.

On Windows, copy the template with `copy .env.example .env` and run `artisan.bat inspire`. Use an MSVC Rust toolchain for the target architecture. For a release without Cargo, use the Windows standalone steps. [Windows standalone deployment](deployment.md#windows-standalone)

### Local PostgreSQL with Docker {#local-postgresql}

Use the same database engine in development and production when you want to exercise the same SQL and migrations. For PostgreSQL development, copy `.env.example` to `.env` and set the following values. The password in this example is for local development.

```dotenv
DB_CONNECTION=pgsql
DB_HOST=127.0.0.1
DB_PORT=15433
DB_DATABASE=app
DB_USERNAME=app
DB_PASSWORD=app-local-password
POSTGRES_PORT=15433
```

Run these commands from the application root. Compose starts the PostgreSQL 18 service and waits for its health check. The database files are stored in `docker/data/postgres`.

```sh
docker compose --env-file .env -f docker/docker-compose.yml up -d --wait postgres
./artisan key:generate
./artisan migrate
./artisan migrate:status
```

When using `DB_URL`, set its host, port, database and credentials to match the PostgreSQL service. If port 15433 is in use, choose a free port and set both `DB_PORT` and `POSTGRES_PORT` to that value. On Windows, use `artisan.bat` for the Artisan commands.

## Building a standalone application

```sh
cargo +1.99.0 build --release --locked --features standalone
```

Place `target/release/main` in the deployment root and include `resources/views/welcome.blade.html`. Also include any website files in `public/` and public disk files in `storage/app/public/`. The executable reads `.env` from its own directory. Set the absolute process environment value `APP_BASE_PATH` when the application root is elsewhere. Run `./main artisan inspire` from that directory, or use an absolute executable path. See [request lifecycle](../architecture-concepts/lifecycle.md) for source and standalone root resolution.

A locked offline build uses `--offline` after dependencies have been downloaded. It still requires the complete application and framework sources.
